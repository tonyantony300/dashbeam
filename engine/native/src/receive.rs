use crate::download::{download_to_staging, load_staged, staged_path, StagingWriter};
use crate::export::{load_placed, move_into_place, verify_placed};
use crate::storage;
use crate::types::ReceiveResult;
use iroh::endpoint::{presets, QuicTransportConfig, VarInt};
use iroh::{
    address_lookup::{dns::DnsAddressLookup, pkarr::PkarrResolver},
    Endpoint,
};
use iroh_blobs::format::collection::Collection;
use iroh_blobs::ticket::BlobTicket;
use protocol::{
    get_or_create_secret, probe_collection, AppHandle, DiscoveryModeOption, ReceiveOptions,
};
use std::path::Path;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::select;

/// How far the sender may run ahead of what this end has read, per stream.
/// QUIC's default (1.25 MB, sized for 100 Mbit/s at 100 ms) caps a transfer at
/// window / RTT: 62 MB/s once a busy Wi-Fi link's queue lifts the RTT to
/// 20 ms. Data is read as fast as it arrives, so the window is rarely filled.
const STREAM_RECEIVE_WINDOW: u32 = 8 * 1024 * 1024;

fn receive_transport_config() -> QuicTransportConfig {
    QuicTransportConfig::builder()
        .stream_receive_window(VarInt::from_u32(STREAM_RECEIVE_WINDOW))
        .build()
}

fn emit_event_with_payload(app_handle: &AppHandle, event_name: &str, payload: &str) {
    if let Some(handle) = app_handle {
        if let Err(e) = handle.emit_event_with_payload(event_name, payload) {
            tracing::warn!("Failed to emit event {} with payload: {}", event_name, e);
        }
    }
}

pub async fn download(
    ticket_str: String,
    options: ReceiveOptions,
    app_handle: AppHandle,
    cancel_rx: tokio::sync::oneshot::Receiver<()>,
) -> anyhow::Result<ReceiveResult> {
    let ticket = BlobTicket::from_str(&ticket_str)?;
    let addr = ticket.addr().clone();
    let secret_key = get_or_create_secret()?;

    let custom_infra = protocol::uses_custom_infra(&options.discovery_mode, &options.relay_mode);
    let mut builder =
        protocol::with_system_ca_if_custom(Endpoint::builder(presets::Minimal), custom_infra)
            .alpns(vec![])
            .secret_key(secret_key.clone())
            .relay_mode(options.relay_mode.clone().into())
            .transport_config(receive_transport_config());

    if ticket.addr().relay_urls().count() == 0 && ticket.addr().ip_addrs().count() == 0 {
        builder = match &options.discovery_mode {
            DiscoveryModeOption::Custom {
                pkarr_relay_url,
                dns_origin,
            } => {
                let mut builder =
                    builder.address_lookup(PkarrResolver::builder(pkarr_relay_url.clone()));
                if let Some(origin) = dns_origin {
                    builder = builder.address_lookup(DnsAddressLookup::builder(origin.clone()));
                }
                builder
            }
            DiscoveryModeOption::Default => builder.address_lookup(DnsAddressLookup::n0_dns()),
            // Resolve only: receiving must not announce this device under its
            // ephemeral endpoint id.
            DiscoveryModeOption::Nostr { relays } => {
                builder.address_lookup(protocol::nostr::NostrLookupBuilder::resolve_only(
                    relays.clone(),
                    secret_key.clone(),
                ))
            }
            DiscoveryModeOption::Disabled => builder,
        };
    }
    if let Some(addr) = options.magic_ipv4_addr {
        builder = builder.bind_addr(addr)?;
    }
    if let Some(addr) = options.magic_ipv6_addr {
        builder = builder.bind_addr(addr)?;
    }

    let endpoint = builder.bind().await?;
    let output_dir = options.output_dir.clone().unwrap_or_else(|| {
        dirs::download_dir().unwrap_or_else(|| std::env::current_dir().unwrap())
    });
    let hash = ticket.hash();
    // Kept unless the receive completes: whatever it holds is staged file by
    // file, so a retry fetches only what is missing, and a failed placement
    // leaves the files it did not get to.
    let staging = storage::create_recv_store(&hash.to_hex(), &output_dir).await?;
    emit_event_with_payload(
        &app_handle,
        "receive-staging-path",
        &staging.to_string_lossy(),
    );
    if let Some(handle) = &app_handle {
        let _ = handle.emit_event("receive-started");
    }
    let mut cancel_rx = cancel_rx;
    let placed_stop = Arc::new(AtomicBool::new(false));
    let placed = {
        let loading = load_placed(&staging, &output_dir, placed_stop.clone());
        tokio::pin!(loading);
        select! {
            placed = &mut loading => Some(placed),
            _ = &mut cancel_rx => {
                placed_stop.store(true, Ordering::Relaxed);
                let _ = loading.await;
                None
            }
        }
    };
    let Some(placed) = placed else {
        endpoint.close().await;
        tracing::info!("Download cancelled by user - preserving partial store for resume");
        anyhow::bail!("cancelled");
    };
    let writer = StagingWriter::spawn();

    let fetch = async {
        if let Some(staged) = load_staged(&staging, hash, &placed, &writer, &app_handle).await {
            tracing::info!("payload already staged by an earlier attempt; placing it");
            return Ok(staged);
        }
        let probed = probe_collection(hash, addr, &endpoint).await?;
        download_to_staging(probed, hash, &staging, &placed, &writer, &app_handle).await
    };
    let fetched = select! {
        result = fetch => Some(result),
        _ = &mut cancel_rx => None,
    };
    if fetched.is_none() {
        writer.abort();
    }
    endpoint.close().await;
    // Every staged write is done before the staging dir is read, kept or
    // deleted.
    let written = writer.finish().await;
    let downloaded = match fetched {
        Some(Ok(downloaded)) => {
            if let Err(e) = written {
                tracing::warn!("staging writer reported an error after success: {e:#}");
            }
            downloaded
        }
        Some(Err(e)) => {
            tracing::error!("Download operation failed: {e:#}");
            anyhow::bail!("error: {e:#}");
        }
        None => {
            tracing::info!("Download cancelled by user - preserving partial store for resume");
            anyhow::bail!("cancelled");
        }
    };

    let message_text = if options.as_message {
        select! {
            text = read_message_text(&staging, &downloaded.collection) => text,
            _ = &mut cancel_rx => {
                tracing::info!("Receive cancelled while reading the message - keeping it staged");
                anyhow::bail!("cancelled");
            }
        }
    } else {
        None
    };
    let conflict_count = match &message_text {
        Some(text) => {
            // `kind` lets history tell a message from a saved file; the text
            // itself is for the UI only.
            let completion = serde_json::json!({
                "durationMs": downloaded.download_duration_ms,
                "exportMs": 0,
                "bytes": downloaded.payload_size,
                "kind": "message",
                "text": text,
            });
            emit_event_with_payload(&app_handle, "receive-completed", &completion.to_string());
            0
        }
        None => {
            if options.guard_existing_folder {
                if let Some(refusal) = unsafe_in_existing_folder(&downloaded.collection, &output_dir) {
                    anyhow::bail!("refusing to save {refusal}; save it into an empty folder");
                }
            }
            let export_start = std::time::Instant::now();
            let stop = Arc::new(AtomicBool::new(false));
            let keep_staged = !storage::stages_in_destination()
                || staging.parent() != Some(output_dir.as_path());
            let mut cancelled = false;
            let outcome = {
                let placing = move_into_place(
                    &staging,
                    &downloaded.collection,
                    &output_dir,
                    &placed,
                    keep_staged,
                    stop.clone(),
                );
                tokio::pin!(placing);
                // A cancel stops placement between files and waits for it, so no
                // file is placed after this returns.
                select! {
                    result = &mut placing => result,
                    _ = &mut cancel_rx => {
                        cancelled = true;
                        stop.store(true, Ordering::Relaxed);
                        placing.await
                    }
                }
            };
            let conflicts = match outcome {
                _ if cancelled => {
                    tracing::info!("Receive cancelled while placing - keeping the rest staged");
                    anyhow::bail!("cancelled");
                }
                Ok(conflicts) => conflicts,
                Err(e) => {
                    tracing::error!("Placing the received files failed: {e}");
                    anyhow::bail!("error: {e}");
                }
            };
            // Re-verify earlier outputs before declaring victory and removing
            // staging: if one was deleted or modified while the retry ran, keep
            // staging so the next attempt drops it from `placed` and refetches it.
            let verified = {
                let verifying = verify_placed(&output_dir, &placed, stop.clone());
                tokio::pin!(verifying);
                select! {
                    result = &mut verifying => result,
                    _ = &mut cancel_rx => {
                        stop.store(true, Ordering::Relaxed);
                        let _ = verifying.await;
                        tracing::info!(
                            "Receive cancelled while verifying prior outputs - keeping staging"
                        );
                        anyhow::bail!("cancelled");
                    }
                }
            };
            if let Err(e) = verified {
                tracing::error!("Previously placed file missing on completion: {e}");
                anyhow::bail!("error: {e}");
            }
            let export_duration_ms = protocol::duration_ms(export_start.elapsed().as_secs_f64());

            if !conflicts.is_empty() {
                let payload =
                    serde_json::to_string(&conflicts).unwrap_or_else(|_| "[]".to_string());
                emit_event_with_payload(&app_handle, "receive-conflicts", &payload);
            }

            // Writing the files out to disk is a separate cost from the
            // transfer; report them apart so both ends can compare like with
            // like. `outputDir` is where the bytes actually landed. The UI
            // cannot re-derive it once an auto-accepted transfer files itself
            // under a per-device subfolder, so "Open" would otherwise reveal
            // the wrong directory.
            let completion = serde_json::json!({
                "durationMs": downloaded.download_duration_ms,
                "exportMs": export_duration_ms,
                "bytes": downloaded.payload_size,
                "outputDir": output_dir.to_string_lossy(),
            });
            emit_event_with_payload(&app_handle, "receive-completed", &completion.to_string());
            conflicts.len()
        }
    };

    // Removed here rather than by a guard's detached drop, so a staging dir
    // that survives (Windows may hold files briefly) stays listed for the
    // launch sweep.
    remove_store_dir(staging).await;

    let (total_files, payload_size) = (downloaded.total_files, downloaded.payload_size);
    let message = if conflict_count > 0 {
        format!(
            "Downloaded {} files, {} bytes ({} name conflicts auto-resolved)",
            total_files, payload_size, conflict_count
        )
    } else {
        format!("Downloaded {} files, {} bytes", total_files, payload_size)
    };

    Ok(ReceiveResult {
        message,
        file_path: output_dir,
        text: message_text,
    })
}

/// The collection's content as message text, or `None` when it is not one
/// small UTF-8 entry — the sender's "this is a message" flag is only a hint.
async fn read_message_text(staging: &Path, collection: &Collection) -> Option<String> {
    let mut entries = collection.iter();
    let (_name, hash) = entries.next()?;
    if entries.next().is_some() {
        return None;
    }
    let path = staged_path(staging, hash);
    // Size first: a mislabelled huge file must not be loaded into memory.
    let size = tokio::fs::metadata(&path).await.ok()?.len();
    if size > protocol::MAX_MESSAGE_BYTES as u64 {
        return None;
    }
    let bytes = tokio::fs::read(&path).await.ok()?;
    String::from_utf8(bytes).ok()
}

/// Delete a finished receive's staging dir, retrying briefly while the OS releases its files.
async fn remove_store_dir(path: std::path::PathBuf) {
    const ATTEMPTS: u64 = 5;
    for attempt in 1..=ATTEMPTS {
        let p = path.clone();
        match tokio::task::spawn_blocking(move || std::fs::remove_dir_all(&p)).await {
            Ok(Ok(())) => return,
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => return,
            Ok(Err(e)) if attempt == ATTEMPTS => {
                tracing::warn!("Failed to remove receive store {:?}: {e}", path);
                return;
            }
            Ok(Err(_)) => {}
            Err(e) => {
                tracing::warn!("Receive store cleanup task failed for {:?}: {e}", path);
                return;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(200 * attempt)).await;
    }
}

/// Why `collection` can't be placed into the populated `output_dir`, if it
/// can't: a hidden top-level item, or a top-level folder that already exists
/// there (placing would merge into it). New folders and plain files are fine.
fn unsafe_in_existing_folder(collection: &Collection, output_dir: &Path) -> Option<String> {
    collection.iter().find_map(|(name, _)| {
        let (top, rest) = match name.split_once('/') {
            Some((top, rest)) => (top, Some(rest)),
            None => (name.as_str(), None),
        };
        if top.starts_with('.') {
            return Some(format!("the hidden item {top:?} into a folder that already has files"));
        }
        // `symlink_metadata`, so a link named like the folder counts as existing.
        if rest.is_some() && std::fs::symlink_metadata(output_dir.join(top)).is_ok() {
            return Some(format!("into the existing folder {top:?}"));
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::send::start_share;
    use protocol::{AddrInfoOptions, FileMetadata, RelayModeOption, SendOptions};
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn existing_folder_guard_refuses_hidden_items_and_merges() {
        let h = iroh_blobs::Hash::new(b"x");
        let out = tempfile::tempdir().unwrap();
        std::fs::create_dir(out.path().join("project")).unwrap();
        let check = |names: &[&str]| {
            let c: Collection = names.iter().map(|n| (n.to_string(), h)).collect();
            unsafe_in_existing_folder(&c, out.path())
        };
        // A new folder (hidden files inside it included) and plain files are fine.
        assert_eq!(check(&["docs/.gitignore", "report.pdf"]), None);
        assert_eq!(check(&["project"]), None, "a file named like the folder conflicts, not merges");
        assert!(check(&["a.txt", ".git/hooks/pre-commit"]).unwrap().contains(".git"));
        assert!(check(&[".bashrc"]).unwrap().contains(".bashrc"));
        let merge = check(&["project/.git/hooks/pre-commit"]).unwrap();
        assert!(merge.contains("existing folder") && merge.contains("project"), "{merge}");
    }

    #[tokio::test]
    async fn test_fetch_metadata_e2e() {
        let mut temp_file = NamedTempFile::new().unwrap();
        write!(temp_file, "metadata e2e test content").unwrap();
        let temp_path = temp_file.path().to_path_buf();

        let expected_metadata = FileMetadata {
            file_name: "test_e2e_file.txt".into(),
            item_count: 1,
            size: 25,
            thumbnail: Some("data:image/jpeg;base64,e2e_test_thumbnail=".into()),
            mime_type: Some("text/plain".into()),
            items: None,
            kind: None,
            text_preview: None,
        };

        let send_opts = SendOptions {
            relay_mode: RelayModeOption::Default,
            discovery_mode: Default::default(),
            ticket_type: AddrInfoOptions::RelayAndAddresses,
            magic_ipv4_addr: None,
            magic_ipv6_addr: None,
        };

        let result = start_share(temp_path, send_opts, None, Some(expected_metadata.clone()))
            .await
            .expect("Failed to start share");

        let recv_opts = ReceiveOptions {
            output_dir: None,
            relay_mode: RelayModeOption::Default,
            ..Default::default()
        };

        let fetched = protocol::fetch_metadata(result.ticket, recv_opts)
            .await
            .expect("Failed to fetch metadata from node");

        assert_eq!(fetched.file_name, expected_metadata.file_name);
        assert_eq!(fetched.size, expected_metadata.size);
        assert_eq!(fetched.thumbnail, expected_metadata.thumbnail);
        assert_eq!(fetched.mime_type, expected_metadata.mime_type);
    }
}
