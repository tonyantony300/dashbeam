use protocol::{
    download_to_store, get_or_create_secret, AppHandle, DiscoveryModeOption, ReceiveOptions,
};
use iroh::endpoint::{presets, QuicTransportConfig, VarInt};
use iroh::{
    address_lookup::{dns::DnsAddressLookup, pkarr::PkarrResolver},
    Endpoint,
};
use iroh_blobs::api::blobs::ExportMode;
use iroh_blobs::ticket::BlobTicket;
use std::str::FromStr;
use tokio::select;
use crate::export::export_to_directory;
use crate::storage;
use crate::types::ReceiveResult;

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

    let custom_infra =
        protocol::uses_custom_infra(&options.discovery_mode, &options.relay_mode);
    let mut builder =
        protocol::with_system_ca_if_custom(Endpoint::builder(presets::Minimal), custom_infra)
            .alpns(vec![])
            .secret_key(secret_key)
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
            DiscoveryModeOption::Default => {
                builder.address_lookup(DnsAddressLookup::n0_dns())
            }
        };
    }
    if let Some(addr) = options.magic_ipv4_addr {
        builder = builder.bind_addr(addr)?;
    }
    if let Some(addr) = options.magic_ipv6_addr {
        builder = builder.bind_addr(addr)?;
    }

    let endpoint = builder.bind().await?;
    let output_dir = options
        .output_dir
        .clone()
        .unwrap_or_else(|| dirs::download_dir().unwrap_or_else(|| std::env::current_dir().unwrap()));
    let recv_store =
        storage::create_recv_store(&ticket.hash().to_hex().to_string(), &output_dir).await?;
    // Same volume as the destination: move the blobs into place. From the temp
    // dir the volumes may differ, so copy as before.
    let export_mode = if recv_store.in_destination {
        ExportMode::TryReference
    } else {
        ExportMode::Copy
    };
    let db = recv_store.store;
    let mut cleanup_guard = storage::recv_cleanup_guard(recv_store.path);
    let db2 = db.clone();
    // Once export starts moving blobs out, the store points at the user's
    // files and cannot be resumed from; a failure past this point deletes it.
    let moved_out = std::sync::atomic::AtomicBool::new(false);
    let keep_for_resume = || !moved_out.load(std::sync::atomic::Ordering::Relaxed);

    let transfer = async {
        let downloaded =
            download_to_store(ticket, addr, &endpoint, db.as_ref(), &app_handle).await?;

        if options.as_message {
            if let Some(text) = read_message_text(&db, &downloaded.collection).await {
                // `kind` lets history tell a message from a saved file; the
                // text itself is for the UI only.
                let completion = serde_json::json!({
                    "durationMs": downloaded.download_duration_ms,
                    "exportMs": 0,
                    "bytes": downloaded.payload_size,
                    "kind": "message",
                    "text": text,
                });
                emit_event_with_payload(&app_handle, "receive-completed", &completion.to_string());
                return anyhow::Ok((
                    downloaded.total_files,
                    downloaded.payload_size,
                    downloaded.stats,
                    0,
                    Some(text),
                ));
            }
        }

        let export_start = std::time::Instant::now();
        if export_mode == ExportMode::TryReference {
            moved_out.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let conflicts = export_to_directory(&db, downloaded.collection, &output_dir, export_mode).await?;
        let export_duration_ms =
            protocol::duration_ms(export_start.elapsed().as_secs_f64());

        if !conflicts.is_empty() {
            let payload = serde_json::to_string(&conflicts).unwrap_or_else(|_| "[]".to_string());
            emit_event_with_payload(&app_handle, "receive-conflicts", &payload);
        }

        // Writing the files out to disk is a separate cost from the transfer;
        // report them apart so both ends can compare like with like.
        // `outputDir` is where the bytes actually landed. The UI cannot re-derive
        // it once an auto-accepted transfer files itself under a per-device
        // subfolder, so "Open" would otherwise reveal the wrong directory.
        let completion = serde_json::json!({
            "durationMs": downloaded.download_duration_ms,
            "exportMs": export_duration_ms,
            "bytes": downloaded.payload_size,
            "outputDir": output_dir.to_string_lossy(),
        });
        emit_event_with_payload(&app_handle, "receive-completed", &completion.to_string());

        anyhow::Ok((
            downloaded.total_files,
            downloaded.payload_size,
            downloaded.stats,
            conflicts.len(),
            None,
        ))
    };

    let (total_files, payload_size, _stats, conflict_count, text) = match select! {
        result = transfer => result,
        _ = cancel_rx => {
            if keep_for_resume() {
                tracing::info!("Download cancelled by user - preserving partial store for resume");
                cleanup_guard.disarm();
            }
            db2.shutdown().await?;
            endpoint.close().await;
            anyhow::bail!("cancelled");
        }
    } {
        Ok(values) => {
            endpoint.close().await;
            // Release the store's files before the guard deletes the directory;
            // Windows cannot remove files that are still open.
            if let Err(e) = db2.shutdown().await {
                tracing::warn!("recv store did not shut down cleanly: {e}");
            }
            values
        }
        Err(e) => {
            tracing::error!("Download operation failed: {e}");
            endpoint.close().await;
            if keep_for_resume() {
                cleanup_guard.disarm();
            }
            db2.shutdown().await?;
            anyhow::bail!("error: {e}");
        }
    };

    // Remove the store here rather than in the guard's detached drop: every store
    // handle must be gone first, and Windows may still hold its files briefly after
    // shutdown. A store that survives stays listed for the launch sweep.
    drop(db2);
    drop(db);
    let store_dir = cleanup_guard.path().to_path_buf();
    cleanup_guard.disarm();
    remove_store_dir(store_dir).await;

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
        text,
    })
}

/// The collection's content as message text, or `None` when it is not one
/// small UTF-8 entry — the sender's "this is a message" flag is only a hint.
async fn read_message_text(
    db: &iroh_blobs::api::Store,
    collection: &iroh_blobs::format::collection::Collection,
) -> Option<String> {
    let mut entries = collection.iter();
    let (_name, hash) = entries.next()?;
    if entries.next().is_some() {
        return None;
    }
    // Size first: `get_bytes` would load a mislabelled huge file into memory.
    match db.blobs().status(*hash).await {
        Ok(iroh_blobs::api::blobs::BlobStatus::Complete { size })
            if size <= protocol::MAX_MESSAGE_BYTES as u64 => {}
        _ => return None,
    }
    let bytes = db.blobs().get_bytes(*hash).await.ok()?;
    String::from_utf8(bytes.to_vec()).ok()
}

/// Delete a finished receive store, retrying briefly while the OS releases its files.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::send::start_share;
    use protocol::{
        AddrInfoOptions, FileMetadata, RelayModeOption, SendOptions,
    };
    use std::io::Write;
    use tempfile::NamedTempFile;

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
