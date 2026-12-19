use std::path::PathBuf;

use iroh::endpoint::{presets, AckFrequencyConfig, QuicTransportConfig, VarInt};
use iroh::{address_lookup::pkarr::PkarrPublisher, endpoint::RelayMode, Endpoint};
use iroh_blobs::{
    provider::events::{ConnectMode, EventMask, EventSender, RequestMode},
    BlobsProtocol,
};
use protocol::{
    run_share_session, AppHandle, DiscoveryModeOption, FileMetadata, SendOptions, METADATA_ALPN,
};
use tokio::sync::mpsc;

use crate::import::canonicalize_input_paths;
use crate::storage;
use crate::types::{AutoCleanupDir, SendResult};

/// Packets the receiver may take in before it must acknowledge them. QUIC's
/// default is 1 (an ACK for every second packet); without UDP segmentation
/// offload (macOS, iOS) every ACK costs a syscall on both ends.
const ACK_ELICITING_THRESHOLD: u32 = 9;

/// Asks the receiver to acknowledge every tenth packet. Receivers without the
/// QUIC ACK frequency extension ignore the request.
fn share_transport_config() -> QuicTransportConfig {
    let mut ack_frequency = AckFrequencyConfig::default();
    ack_frequency.ack_eliciting_threshold(VarInt::from_u32(ACK_ELICITING_THRESHOLD));
    QuicTransportConfig::builder()
        .ack_frequency_config(Some(ack_frequency))
        .build()
}

/// Deprecated: prefer [`start_share_items`].
pub async fn start_share(
    path: PathBuf,
    options: SendOptions,
    app_handle: AppHandle,
    metadata: Option<FileMetadata>,
) -> anyhow::Result<SendResult> {
    start_share_items(vec![path], options, &app_handle, metadata).await
}

/// Starts sharing the provided paths (files or directories).
pub async fn start_share_items(
    paths: Vec<PathBuf>,
    options: SendOptions,
    app_handle: &AppHandle,
    metadata: Option<FileMetadata>,
) -> anyhow::Result<SendResult> {
    use anyhow::ensure;
    use protocol::{get_or_create_secret, AddrInfoOptions};

    ensure!(!paths.is_empty(), "no paths provided for sharing");

    // Ephemeral endpoint: must not reuse the node's persistent identity while
    // the control endpoint is online, or the relay rejects duplicate endpoint ids.
    let secret_key = get_or_create_secret()?;
    let relay_mode: RelayMode = options.relay_mode.clone().into();
    let builder = match &options.discovery_mode {
        DiscoveryModeOption::Custom { .. }
        | DiscoveryModeOption::Nostr { .. }
        | DiscoveryModeOption::Disabled => Endpoint::builder(presets::Minimal),
        DiscoveryModeOption::Default => Endpoint::builder(presets::N0),
    };
    let custom_infra = protocol::uses_custom_infra(&options.discovery_mode, &options.relay_mode);
    let mut builder = protocol::with_system_ca_if_custom(builder, custom_infra)
        .alpns(vec![iroh_blobs::ALPN.to_vec(), METADATA_ALPN.to_vec()])
        .secret_key(secret_key.clone())
        .relay_mode(relay_mode.clone())
        .transport_config(share_transport_config());

    match &options.discovery_mode {
        // Self-hosted discovery: publish our home relay to the custom pkarr relay so
        // peers can resolve us by endpoint id without touching n0's servers.
        DiscoveryModeOption::Custom {
            pkarr_relay_url, ..
        } => {
            builder = builder.address_lookup(PkarrPublisher::builder(pkarr_relay_url.clone()));
        }
        // Nostr discovery: publish the ephemeral sender's record unconditionally.
        // The receiver may only have the endpoint id, so "publish only when the
        // ticket omits addressing" would leave id-only tickets unresolvable.
        DiscoveryModeOption::Nostr { relays } => {
            builder = builder.address_lookup(protocol::nostr::NostrLookupBuilder::new(
                relays.clone(),
                secret_key.clone(),
            ));
        }
        DiscoveryModeOption::Default => {
            if options.ticket_type == AddrInfoOptions::Id {
                builder = builder.address_lookup(PkarrPublisher::n0_dns());
            }
        }
        DiscoveryModeOption::Disabled => {}
    }
    if let Some(addr) = options.magic_ipv4_addr {
        builder = builder.bind_addr(addr)?;
    }
    if let Some(addr) = options.magic_ipv6_addr {
        builder = builder.bind_addr(addr)?;
    }

    let blobs_data_dir = storage::new_send_blobs_dir();
    let canonical_paths = canonicalize_input_paths(paths)?;
    let blobs_data_dir2 = blobs_data_dir.clone();
    let (progress_tx, progress_rx) = mpsc::channel(64);
    let app_handle_clone = app_handle.clone();
    let is_collection = canonical_paths.len() > 1;
    let entry_type_for_progress = if is_collection {
        "collection".to_string()
    } else if canonical_paths[0].is_dir() {
        "directory".to_string()
    } else {
        "file".to_string()
    };
    let ticket_type = options.ticket_type;

    let setup = async move {
        let endpoint = builder.bind().await?;
        let store = storage::create_send_store(&blobs_data_dir2).await?;

        let blobs = BlobsProtocol::new(
            &store,
            Some(EventSender::new(
                progress_tx,
                EventMask {
                    connected: ConnectMode::Notify,
                    get: RequestMode::NotifyLog,
                    ..EventMask::DEFAULT
                },
            )),
        );

        let (temp_tag, size, payload_size, _collection) =
            crate::import::import_paths(canonical_paths, blobs.store()).await?;

        run_share_session(
            endpoint,
            store,
            blobs,
            temp_tag,
            size,
            payload_size,
            metadata,
            ticket_type,
            &app_handle_clone,
            entry_type_for_progress,
            relay_mode,
            Some(blobs_data_dir2),
            progress_rx,
        )
        .await
        .map(|outcome| SendResult {
            ticket: outcome.ticket,
            hash: outcome.hash,
            size: outcome.size,
            entry_type: outcome.entry_type,
            router: outcome.router.expect("ephemeral share router"),
            temp_tag: outcome.temp_tag,
            blobs_data_dir: AutoCleanupDir::new(outcome.cleanup_dir.expect("native cleanup dir")),
            _progress_handle: outcome.progress_handle,
            _store: outcome.store,
            completed_peers: outcome.completed_peers,
        })
    };

    Ok(setup.await?)
}
