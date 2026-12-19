use crate::progress::{
    duration_ms, split_child_sizes, EmitThrottle, PayloadSizes, SpeedMeter, PROGRESS_MIN_BYTES,
    PROGRESS_MIN_SECS, SPEED_WINDOW_SECS,
};
use crate::send::METADATA_ALPN;
use crate::time_compat::{sleep, timeout, Duration, Instant};
use crate::types::{
    get_or_create_secret, AppHandle, DiscoveryModeOption, FileMetadata, ReceiveOptions,
};
use iroh::endpoint::presets;
#[cfg(not(target_arch = "wasm32"))]
use iroh::{
    address_lookup::{dns::DnsAddressLookup, pkarr::PkarrResolver},
    Endpoint, TransportAddr,
};
#[cfg(target_arch = "wasm32")]
use iroh::{Endpoint, TransportAddr};
use iroh_blobs::{
    api::{remote::GetProgressItem, Store},
    format::collection::Collection,
    get::{request::get_hash_seq_and_sizes, GetError, Stats},
    hashseq::HashSeq,
    ticket::BlobTicket,
};
use n0_future::StreamExt;
use std::str::FromStr;
use tokio::io::AsyncReadExt;

// Helper function to emit events through the app handle
fn emit_event(app_handle: &AppHandle, event_name: &str) {
    if let Some(handle) = app_handle {
        if let Err(e) = handle.emit_event(event_name) {
            tracing::warn!("Failed to emit event {}: {}", event_name, e);
        }
    }
}

// Helper function to emit progress events with payload
fn emit_progress_event(
    app_handle: &AppHandle,
    bytes_transferred: u64,
    total_bytes: u64,
    speed_bps: f64,
) {
    if let Some(handle) = app_handle {
        let event_name = "receive-progress";

        let payload =
            crate::progress::format_progress_payload(bytes_transferred, total_bytes, speed_bps);

        // Emit the event with appropriate payload
        if let Err(e) = handle.emit_event_with_payload(event_name, &payload) {
            tracing::warn!("Failed to emit progress event: {}", e);
        }
    }
}

// Helper function to emit events with payload
fn emit_event_with_payload(app_handle: &AppHandle, event_name: &str, payload: &str) {
    if let Some(handle) = app_handle {
        if let Err(e) = handle.emit_event_with_payload(event_name, payload) {
            tracing::warn!("Failed to emit event {} with payload: {}", event_name, e);
        }
    }
}

/// # Description
/// Receives metadata. This function will connect to the sender, request metadata, and return it without downloading
/// the file data.
/// # Returns
/// A `FileMetadata` struct containing the file name, size, thumbnail (if any), and MIME type (if any).
async fn receive_metadata<S: AsyncReadExt + Unpin>(
    stream: &mut S,
    app_handle: &AppHandle,
) -> anyhow::Result<FileMetadata> {
    // Read the length of the metadata (first 4 bytes)
    let mut len_buf = [0u8; 4];
    stream
        .read_exact(&mut len_buf)
        .await
        .map_err(|e| anyhow::anyhow!("metadata read length failed: {e}"))?;
    let meta_len = u32::from_be_bytes(len_buf) as usize;
    tracing::debug!(meta_len, "receive_metadata: length prefix received");

    const MAX_METADATA_BYTES: usize = 8 * 1024 * 1024;
    anyhow::ensure!(
        meta_len > 0 && meta_len <= MAX_METADATA_BYTES,
        "invalid metadata length: {meta_len}"
    );

    // Read the metadata JSON based on the length
    let mut meta_buf = vec![0u8; meta_len];
    stream
        .read_exact(&mut meta_buf)
        .await
        .map_err(|e| anyhow::anyhow!("metadata read body failed: {e}"))?;
    tracing::debug!(bytes = meta_buf.len(), "receive_metadata: body received");

    // Deserialize the metadata from JSON
    let metadata: FileMetadata = serde_json::from_slice(&meta_buf)
        .map_err(|e| anyhow::anyhow!("metadata json decode failed: {e}"))?;

    // Emit event with file metadata
    if let Some(emitter) = app_handle {
        if let Ok(payload) = serde_json::to_string(&metadata) {
            if let Err(e) = emitter.emit_event_with_payload("receive-file-metadata", &payload) {
                tracing::warn!("Failed to emit file metadata event: {}", e);
            }
        } else {
            tracing::warn!("Failed to serialize file metadata for event payload");
        }
    }

    Ok(metadata)
}

pub struct DownloadToStoreResult {
    pub collection: Collection,
    pub total_files: u64,
    pub payload_size: u64,
    pub stats: Stats,
    /// Wire time for the payload, excluding connection setup and disk export.
    pub download_duration_ms: u64,
}

/// A connection to the sender and the collection's verified child sizes,
/// fetched before the payload so progress has a total from the start.
pub struct ProbedCollection {
    pub connection: iroh::endpoint::Connection,
    /// Entry 0 is the collection metadata, the rest are the files.
    pub hash_seq: HashSeq,
    /// Sizes of the `hash_seq` entries, in the same order.
    pub sizes: std::sync::Arc<[u64]>,
    pub split: PayloadSizes,
}

impl ProbedCollection {
    pub fn total_files(&self) -> u64 {
        self.sizes.len().saturating_sub(1) as u64
    }
}

/// Connects to the sender of `hash` and fetches its hash seq and child sizes.
pub async fn probe_collection(
    hash: iroh_blobs::Hash,
    addr: iroh::EndpointAddr,
    endpoint: &Endpoint,
) -> anyhow::Result<ProbedCollection> {
    let connection = match endpoint
        .connect(addr.clone(), iroh_blobs::protocol::ALPN)
        .await
    {
        Ok(conn) => conn,
        Err(e) => {
            tracing::error!("Connection failed: {}", e);
            tracing::error!("Error details: {:?}", e);
            tracing::error!("Tried to connect to node: {}", addr.id);
            tracing::error!("With relay: {:?}", addr.relay_urls().collect::<Vec<_>>());
            tracing::error!(
                "With direct addrs: {:?}",
                addr.ip_addrs().collect::<Vec<_>>()
            );
            return Err(anyhow::anyhow!("Connection failed: {}", e));
        }
    };

    let (hash_seq, sizes) =
        match get_hash_seq_and_sizes(&connection, &hash, 1024 * 1024 * 32, None).await {
            Ok(found) => found,
            Err(e) => {
                tracing::error!("Failed to get sizes: {:?}", e);
                return Err(show_get_error(e).into());
            }
        };
    // `sizes` holds children only (entry 0 is the collection metadata), but
    // the get stream counts the hash-seq root and that blob too — subtract
    // them to leave the same "file bytes" the sender reports.
    let root_bytes = (hash_seq.len() as u64).saturating_mul(32);
    let split = split_child_sizes(root_bytes, &sizes);
    Ok(ProbedCollection {
        connection,
        hash_seq,
        sizes,
        split,
    })
}

/// `receive-progress` reporting for one payload download: throttled events
/// with a sliding-window speed, up to `total` bytes.
pub struct ReceiveProgress<'a> {
    app_handle: &'a AppHandle,
    total: u64,
    start: Instant,
    speed: SpeedMeter,
    last_speed_sample: f64,
    throttle: EmitThrottle,
    stopped: Option<f64>,
    /// Bytes counted as present without crossing the wire (see
    /// [`credit`](Self::credit)); kept out of the speed.
    credited: u64,
}

impl<'a> ReceiveProgress<'a> {
    /// Starts the clock and reports `already` of `total` bytes as present.
    pub fn start(app_handle: &'a AppHandle, already: u64, total: u64) -> Self {
        emit_progress_event(app_handle, already, total, 0.0);
        Self {
            app_handle,
            total,
            start: Instant::now(),
            speed: SpeedMeter::new(SPEED_WINDOW_SECS),
            last_speed_sample: f64::NEG_INFINITY,
            throttle: EmitThrottle::new(PROGRESS_MIN_BYTES, PROGRESS_MIN_SECS),
            stopped: None,
            credited: 0,
        }
    }

    /// Reports `received` bytes, counted from the start's `already`, as
    /// present besides any [`credit`](Self::credit)ed ones.
    pub fn record(&mut self, received: u64) {
        let elapsed = self.start.elapsed().as_secs_f64();
        let received = received.min(self.total);
        let present = received.saturating_add(self.credited).min(self.total);
        let emit = self.throttle.should_emit(elapsed, present);
        // Sample at ~20 Hz (and whenever emitting) so high-throughput transfers
        // with 16 KiB leaves do not bloat the sliding-window deque.
        if emit || elapsed - self.last_speed_sample >= 0.05 {
            self.speed.record(elapsed, received);
            self.last_speed_sample = elapsed;
        }
        if emit {
            emit_progress_event(
                self.app_handle,
                present,
                self.total,
                self.speed.bytes_per_sec_at(elapsed),
            );
        }
    }

    /// Counts `bytes` that became present without being received, such as a
    /// second name for a blob already fetched: they advance the progress but
    /// not the speed. Reported with the next [`record`](Self::record).
    pub fn credit(&mut self, bytes: u64) {
        self.credited = self.credited.saturating_add(bytes);
    }

    /// Ends the wire time without reporting completion, for a download that
    /// still has local checks to pass before it is complete.
    pub fn stop(&mut self) {
        self.stopped
            .get_or_insert(self.start.elapsed().as_secs_f64());
    }

    /// Reports completion and returns the wire time in milliseconds, up to
    /// [`stop`](Self::stop) when it was called.
    pub fn finish(mut self) -> u64 {
        let elapsed = self
            .stopped
            .unwrap_or_else(|| self.start.elapsed().as_secs_f64());
        let wire_total = self.total.saturating_sub(self.credited);
        self.speed.record(elapsed, wire_total);
        emit_progress_event(
            self.app_handle,
            self.total,
            self.total,
            self.speed.bytes_per_sec_at(elapsed),
        );
        duration_ms(elapsed)
    }
}

/// Download ticket payload into the blob store (no filesystem export).
pub async fn download_to_store(
    ticket: BlobTicket,
    addr: iroh::EndpointAddr,
    endpoint: &Endpoint,
    db: &Store,
    app_handle: &AppHandle,
) -> anyhow::Result<DownloadToStoreResult> {
    let hash_and_format = ticket.hash_and_format();
    let local = db.remote().local(hash_and_format).await?;

    let (stats, total_files, payload_size, download_duration_ms) = if !local.is_complete() {
        emit_event(app_handle, "receive-started");

        let probed = probe_collection(hash_and_format.hash, addr, endpoint).await?;
        let total_files = probed.total_files();
        let split = probed.split;
        let payload_size = split.payload_bytes;

        let mut progress = ReceiveProgress::start(app_handle, 0, payload_size);
        let get = db.remote().execute_get(probed.connection, local.missing());
        let mut stream = get.stream();
        let mut finished = None;

        while let Some(item) = stream.next().await {
            match item {
                GetProgressItem::Progress(offset) => {
                    progress.record(offset.saturating_sub(split.overhead_bytes));
                }
                GetProgressItem::Done(value) => {
                    finished = Some(value);
                    break;
                }
                GetProgressItem::Error(cause) => {
                    tracing::error!("Download error: {:?}", cause);
                    anyhow::bail!(show_get_error(cause));
                }
            }
        }
        let (stats, download_duration_ms) = match finished {
            Some(stats) => (stats, progress.finish()),
            None => (Stats::default(), 0),
        };
        (stats, total_files, payload_size, download_duration_ms)
    } else {
        let total_files = local.children().unwrap() - 1;
        let payload_bytes = 0;

        emit_event(app_handle, "receive-started");
        emit_event(app_handle, "receive-completed");

        (Stats::default(), total_files, payload_bytes, 0)
    };

    let collection = Collection::load(hash_and_format.hash, db).await?;

    let mut file_names: Vec<String> = Vec::new();
    for (name, _hash) in collection.iter() {
        file_names.push(name.to_string());
    }

    if !file_names.is_empty() {
        let file_names_json =
            serde_json::to_string(&file_names).unwrap_or_else(|_| "[]".to_string());
        emit_event_with_payload(app_handle, "receive-file-names", &file_names_json);
    }

    Ok(DownloadToStoreResult {
        collection,
        total_files,
        payload_size,
        stats,
        download_duration_ms,
    })
}

/// # Description
/// Fetches metadata for a given ticket without downloading the file data. This is used to display file information (name, size, thumbnail) in the UI before the user decides to download.
/// # Returns
/// A `FileMetadata` struct containing the file name, size, and preview metadata (if any).
pub async fn fetch_metadata(
    ticket_str: String,
    options: ReceiveOptions,
) -> anyhow::Result<FileMetadata> {
    // parse ticket and extract address
    let ticket = BlobTicket::from_str(&ticket_str)?;
    let addr = ticket.addr().clone();

    // Create a temporary endpoint to connect and fetch metadata
    let secret_key = get_or_create_secret()?;

    let discovery_mode = options.discovery_mode.clone();
    let builder = match &discovery_mode {
        DiscoveryModeOption::Custom { .. }
        | DiscoveryModeOption::Nostr { .. }
        | DiscoveryModeOption::Disabled => Endpoint::builder(presets::Minimal),
        DiscoveryModeOption::Default => Endpoint::builder(presets::N0),
    };
    let custom_infra = crate::tls_config::uses_custom_infra(&discovery_mode, &options.relay_mode);
    let mut builder = crate::tls_config::with_system_ca_if_custom(builder, custom_infra)
        // METADATA_ALPN only to indicate a metadata fetch
        .alpns(vec![METADATA_ALPN.to_vec()])
        .secret_key(secret_key)
        .relay_mode(options.relay_mode.into());

    #[cfg(not(target_arch = "wasm32"))]
    {
        if ticket.addr().relay_urls().count() == 0 && ticket.addr().ip_addrs().count() == 0 {
            builder = match &discovery_mode {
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
                DiscoveryModeOption::Nostr { relays } => {
                    // Resolve only: fetching metadata must not announce this
                    // device. Without the `nostr-discovery` feature there is
                    // nothing to add and nothing to announce.
                    #[cfg(feature = "nostr-discovery")]
                    let builder =
                        builder.address_lookup(crate::nostr::NostrLookupBuilder::resolve_only(
                            relays.clone(),
                            get_or_create_secret()?,
                        ));
                    #[cfg(not(feature = "nostr-discovery"))]
                    let builder = {
                        let _ = relays;
                        builder
                    };
                    builder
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
    }

    let endpoint = builder.bind().await?;

    // Attempt connection and metadata fetch up to 3 times
    let mut attempt_plan: Vec<(usize, &'static str, iroh::EndpointAddr)> = vec![
        (1, "default", addr.clone()),
        (2, "default", addr.clone()),
        (3, "default", addr.clone()),
    ];

    // Relay-only attempt if relay addresses are avaliable
    let mut relay_only_addr = addr.clone();
    relay_only_addr
        .addrs
        .retain(|transport_addr| matches!(transport_addr, TransportAddr::Relay(_)));
    if !relay_only_addr.addrs.is_empty() {
        attempt_plan[2] = (3, "relay-only", relay_only_addr);
    }

    let mut last_error: Option<anyhow::Error> = None;
    let mut attempt_errors: Vec<(usize, &'static str, String)> = Vec::new();

    for (attempt, path, target_addr) in attempt_plan {
        tracing::info!(attempt, path, "fetch_metadata: connecting to sender");

        let result: anyhow::Result<FileMetadata> = async {
            let connection = timeout(
                Duration::from_secs(15),
                endpoint.connect(target_addr, METADATA_ALPN),
            )
            .await
            .map_err(|_| anyhow::anyhow!("metadata connect timeout"))??;

            tracing::debug!(attempt, path, "fetch_metadata: connection established");

            let (mut send_stream, mut recv_stream) =
                timeout(Duration::from_secs(20), connection.open_bi())
                    .await
                    .map_err(|_| anyhow::anyhow!("metadata open_bi timeout"))??;

            tracing::debug!(attempt, path, "fetch_metadata: bi stream opened");

            // Send 1 byte as a marker to indicate metadata request
            timeout(Duration::from_secs(10), send_stream.write_all(&[1]))
                .await
                .map_err(|_| anyhow::anyhow!("metadata request write timeout"))??;

            tracing::debug!(attempt, path, "fetch_metadata: request marker sent");

            let metadata = timeout(
                Duration::from_secs(20),
                receive_metadata(&mut recv_stream, &None),
            )
            .await
            .map_err(|_| anyhow::anyhow!("metadata read timeout"))??;

            // Finish send_stream only AFTER receiving the metadata.
            // signals the server that we are safely done and it can drop the connection.
            let _ = send_stream.finish();

            Ok(metadata)
        }
        .await;

        match result {
            Ok(metadata) => {
                tracing::info!(
                    attempt,
                    path,
                    retries = attempt_errors.len(),
                    file_name = %metadata.file_name,
                    size = metadata.size,
                    "fetch_metadata: received metadata"
                );
                endpoint.close().await;
                return Ok(metadata);
            }
            Err(err) => {
                let will_retry = attempt < 3;
                tracing::debug!(
                    attempt,
                    path,
                    will_retry,
                    error = %err,
                    "fetch_metadata attempt failed"
                );
                attempt_errors.push((attempt, path, err.to_string()));
                last_error = Some(err);
                if will_retry {
                    sleep(Duration::from_millis(300)).await;
                }
            }
        }
    }

    endpoint.close().await;

    if !attempt_errors.is_empty() {
        let failure_summary = attempt_errors
            .iter()
            .map(|(attempt, path, err)| format!("#{attempt}({path}): {err}"))
            .collect::<Vec<_>>()
            .join(" | ");

        if let Some(ref err) = last_error {
            tracing::warn!(
                attempts = attempt_errors.len(),
                error = %err,
                failure_summary = %failure_summary,
                "fetch_metadata: failed to connect to sender"
            );
        }
    }

    Err(last_error.unwrap_or_else(|| anyhow::anyhow!("metadata fetch failed")))
}

fn show_get_error(e: GetError) -> GetError {
    match &e {
        GetError::InitialNext { source, .. } => {
            tracing::error!("initial connection error: {source}");
        }
        GetError::ConnectedNext { source, .. } => {
            tracing::error!("connected error: {source}");
        }
        GetError::AtBlobHeaderNext { source, .. } => {
            tracing::error!("reading blob header error: {source}");
        }
        GetError::Decode { source, .. } => {
            tracing::error!("decoding error: {source}");
        }
        GetError::IrpcSend { source, .. } => {
            tracing::error!("error sending over irpc: {source}");
        }
        GetError::AtClosingNext { source, .. } => {
            tracing::error!("error at closing: {source}");
        }
        GetError::BadRequest { .. } => {
            tracing::error!("bad request");
        }
        GetError::LocalFailure { source, .. } => {
            tracing::error!("local failure {source:?}");
        }
    }
    e
}
