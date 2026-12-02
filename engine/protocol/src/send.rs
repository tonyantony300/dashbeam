use crate::events;
use crate::progress::{
    EmitThrottle, ShareProgress, SpeedMeter, TransferClock, PROGRESS_MIN_BYTES, PROGRESS_MIN_SECS,
    SPEED_WINDOW_SECS,
};
use crate::time_compat::{sleep, timeout, Duration, Instant};
use crate::types::{apply_options, AddrInfoOptions, AppHandle, FileMetadata};
use iroh::protocol::{AcceptError, ProtocolHandler};
use iroh::{
    endpoint::{Connection, RelayMode},
    Endpoint,
};
use iroh_blobs::{
    api::TempTag, provider::events::ProviderMessage, ticket::BlobTicket, BlobFormat, BlobsProtocol,
};
use n0_future::{task::AbortOnDropHandle, StreamExt};
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use tokio::sync::mpsc;

// To avoid encoding thumbnail into ticket causing excessively long tickets, we use a custom metadata protocol to
// send metadata seprately from the file data. After the receive end sticks the ticket, a seprate connection will
// be made to fetch the metadata.
pub const METADATA_ALPN: &[u8] = b"sendme/metadata/1";

#[derive(Debug, Clone)]
pub struct MetadataProtocol {
    pub metadata: Option<FileMetadata>,
}

impl ProtocolHandler for MetadataProtocol {
    /// # Description
    /// Handles incoming connections on the metadata protocol.
    /// It reads a metadata request marker (1 byte) from client, responds with a length-prefixed JSON metadata payload, and waits for the client to close the connection before finishing.
    async fn accept(&self, connection: iroh::endpoint::Connection) -> Result<(), AcceptError> {
        let (mut send_stream, mut recv_stream) =
            match timeout(Duration::from_secs(30), connection.accept_bi()).await {
                Ok(Ok(streams)) => streams,
                Ok(Err(err)) => return Err(err.into()),
                Err(_) => {
                    tracing::debug!("metadata accept_bi timeout (benign)");
                    return Ok(());
                }
            };

        tracing::info!("metadata protocol bi stream accepted");

        let mut req = [0u8; 1];
        timeout(Duration::from_secs(10), recv_stream.read_exact(&mut req))
            .await
            .map_err(|_| {
                AcceptError::from_err(std::io::Error::new(
                    ErrorKind::TimedOut,
                    "metadata request read timeout",
                ))
            })?
            .map_err(AcceptError::from_err)?;

        // Validate request marker (1 means metadata request)
        if req[0] != 1 {
            return Err(AcceptError::from_err(std::io::Error::new(
                ErrorKind::InvalidData,
                format!("invalid metadata request marker: {}", req[0]),
            )));
        }

        tracing::debug!("metadata request marker received");

        let payload = self.metadata.clone().ok_or_else(|| {
            AcceptError::from_err(std::io::Error::new(
                ErrorKind::NotFound,
                "metadata unavailable",
            ))
        })?;

        let meta_bytes = serde_json::to_vec(&payload).map_err(AcceptError::from_err)?;
        const MAX_METADATA_BYTES: usize = 8 * 1024 * 1024;
        if meta_bytes.len() > MAX_METADATA_BYTES {
            return Err(AcceptError::from_err(std::io::Error::new(
                ErrorKind::InvalidData,
                format!("metadata payload too large: {} bytes", meta_bytes.len()),
            )));
        }
        let len_prefix = (meta_bytes.len() as u32).to_be_bytes();

        // Send 4 bytes of length prefix followed by the JSON metadata
        timeout(Duration::from_secs(10), send_stream.write_all(&len_prefix))
            .await
            .map_err(|_| {
                AcceptError::from_err(std::io::Error::new(
                    ErrorKind::TimedOut,
                    "metadata length write timeout",
                ))
            })?
            .map_err(AcceptError::from_err)?;
        timeout(Duration::from_secs(20), send_stream.write_all(&meta_bytes))
            .await
            .map_err(|_| {
                AcceptError::from_err(std::io::Error::new(
                    ErrorKind::TimedOut,
                    "metadata body write timeout",
                ))
            })?
            .map_err(AcceptError::from_err)?;

        send_stream.finish().map_err(AcceptError::from_err)?;

        // Wait for the client to close its receive stream (which means it got the data).
        // This prevents tearing down the QUIC connection before the data buffers are flushed.
        // We give it 30s which is more than the client's read timeout.
        let mut eof_buf = [0u8; 1];
        let _ = timeout(Duration::from_secs(30), recv_stream.read(&mut eof_buf)).await;

        tracing::info!(bytes = meta_bytes.len(), "metadata sent");

        Ok(())
    }
}

fn emit_event(app_handle: &AppHandle, event_name: &str) {
    if let Some(handle) = app_handle {
        if let Err(e) = handle.emit_event(event_name) {
            tracing::warn!("Failed to emit event {}: {}", event_name, e);
        }
    }
}

fn emit_progress_event(
    app_handle: &AppHandle,
    bytes_transferred: u64,
    total_size: u64,
    speed_bps: f64,
) {
    if let Some(handle) = app_handle {
        let payload =
            crate::progress::format_progress_payload(bytes_transferred, total_size, speed_bps);
        if let Err(e) = handle.emit_event_with_payload(events::TRANSFER_PROGRESS, &payload) {
            tracing::warn!("Failed to emit progress event: {}", e);
        }
    }
}

fn emit_active_connection_count(app_handle: &AppHandle, count: usize) {
    if let Some(handle) = app_handle {
        let event_name = "active-connection-count";
        let payload = count.to_string();

        if let Err(e) = handle.emit_event_with_payload(event_name, &payload) {
            tracing::warn!("Failed to emit active connection count event: {}", e);
        }
    }
}

/// Current route per recipient endpoint id, kept by [`RouteTracking`].
type Routes = Arc<std::sync::Mutex<HashMap<String, events::Route>>>;

/// Wraps the blobs handler to follow each recipient's selected path, so
/// per-recipient progress can say whether it's local, direct or relayed.
#[derive(Debug, Clone)]
struct RouteTracking<P> {
    inner: P,
    routes: Routes,
}

impl<P: ProtocolHandler> ProtocolHandler for RouteTracking<P> {
    async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
        n0_future::task::spawn(track_route(&connection, self.routes.clone()));
        self.inner.accept(connection).await
    }

    async fn shutdown(&self) {
        self.inner.shutdown().await
    }
}

/// Recomputes the route on every path event until the connection is gone.
/// Holds only a weak handle so tracking never keeps a connection open.
fn track_route(conn: &Connection, routes: Routes) -> impl std::future::Future<Output = ()> {
    let id = conn.remote_id().to_string();
    let mut path_events = conn.path_events();
    let weak = conn.weak_handle();
    async move {
        loop {
            let Some(conn) = weak.upgrade() else { break };
            let route = conn
                .paths()
                .iter()
                .find(|path| path.is_selected())
                .map_or(events::Route::Relay, |path| {
                    events::route_for_addr(path.remote_addr())
                });
            drop(conn);
            if let Ok(mut routes) = routes.lock() {
                routes.insert(id.clone(), route);
            }
            if path_events.next().await.is_none() {
                break;
            }
        }
    }
}

/// Shared send orchestration after blobs are imported into the store.
pub struct ShareSessionOutcome<S> {
    pub ticket: String,
    pub hash: String,
    pub size: u64,
    pub entry_type: String,
    pub router: Option<iroh::protocol::Router>,
    pub temp_tag: TempTag,
    pub store: S,
    pub progress_handle: AbortOnDropHandle<anyhow::Result<()>>,
    pub cleanup_dir: Option<PathBuf>,
    /// Peers that pulled the entire payload. A broadcast share serves many,
    /// and the count is the only way a history row can describe the session
    /// rather than just its first peer.
    pub completed_peers: Arc<AtomicUsize>,
}

/// How long a send waits for a home relay before minting its ticket. Enough to pick up a
/// reachable relay; offline (LAN, no internet) the ticket still carries direct addresses.
const RELAY_WAIT: Duration = Duration::from_secs(5);
/// Relay-only endpoints (browser build) have no direct addresses, so they keep waiting.
const RELAY_ONLY_WAIT: Duration = Duration::from_secs(30);

/// A relay timeout is never an error: the direct addresses may be all the receiver needs.
async fn ticket_after_relay_wait(
    endpoint: &Endpoint,
    relay_mode: &RelayMode,
    ticket_type: AddrInfoOptions,
    hash: iroh_blobs::Hash,
    wait: Duration,
) -> BlobTicket {
    if !matches!(relay_mode, RelayMode::Disabled) {
        let online = timeout(wait, endpoint.online()).await.is_ok()
            || (endpoint.addr().ip_addrs().next().is_none()
                && timeout(RELAY_ONLY_WAIT.saturating_sub(wait), endpoint.online())
                    .await
                    .is_ok());
        if !online {
            tracing::warn!("relay unreachable; ticket carries direct addresses only");
        }
    }
    let mut addr = endpoint.addr();
    apply_options(&mut addr, ticket_type);
    BlobTicket::new(addr, hash, BlobFormat::HashSeq)
}

pub async fn run_share_session<S>(
    endpoint: Endpoint,
    store: S,
    blobs: BlobsProtocol,
    temp_tag: TempTag,
    size: u64,
    metadata: Option<FileMetadata>,
    ticket_type: AddrInfoOptions,
    app_handle: &AppHandle,
    entry_type: String,
    relay_mode: RelayMode,
    cleanup_dir: Option<PathBuf>,
    progress_rx: mpsc::Receiver<ProviderMessage>,
) -> anyhow::Result<ShareSessionOutcome<S>>
where
    S: Send + Sync + 'static,
{
    let completed_peers = Arc::new(AtomicUsize::new(0));
    let routes = Routes::default();
    let progress_handle = n0_future::task::spawn(show_provide_progress_with_logging(
        progress_rx,
        app_handle.clone(),
        size,
        completed_peers.clone(),
        routes.clone(),
    ));

    let router = iroh::protocol::Router::builder(endpoint)
        .accept(
            iroh_blobs::ALPN,
            RouteTracking {
                inner: blobs,
                routes,
            },
        )
        .accept(METADATA_ALPN, MetadataProtocol { metadata })
        .spawn();

    let hash = temp_tag.hash();
    let ticket = ticket_after_relay_wait(
        router.endpoint(),
        &relay_mode,
        ticket_type,
        hash,
        RELAY_WAIT,
    )
    .await;

    Ok(ShareSessionOutcome {
        ticket: ticket.to_string(),
        hash: hash.to_hex().to_string(),
        size,
        entry_type,
        router: Some(router),
        temp_tag,
        store,
        progress_handle: AbortOnDropHandle::new(progress_handle),
        cleanup_dir,
        completed_peers,
    })
}

/// Build a share ticket on an already-online endpoint (node-owned router handles ALPNs).
pub async fn run_share_on_endpoint(
    endpoint: &Endpoint,
    temp_tag: TempTag,
    size: u64,
    ticket_type: AddrInfoOptions,
    app_handle: &AppHandle,
    entry_type: String,
    relay_mode: RelayMode,
    cleanup_dir: Option<PathBuf>,
    progress_rx: mpsc::Receiver<ProviderMessage>,
) -> anyhow::Result<ShareSessionOutcome<()>> {
    let completed_peers = Arc::new(AtomicUsize::new(0));
    let progress_handle = n0_future::task::spawn(show_provide_progress_with_logging(
        progress_rx,
        app_handle.clone(),
        size,
        completed_peers.clone(),
        // The node-owned router serves blobs here, so routes aren't tracked.
        Routes::default(),
    ));

    let hash = temp_tag.hash();
    let ticket =
        ticket_after_relay_wait(endpoint, &relay_mode, ticket_type, hash, RELAY_WAIT).await;

    Ok(ShareSessionOutcome {
        ticket: ticket.to_string(),
        hash: hash.to_hex().to_string(),
        size,
        entry_type,
        router: None,
        temp_tag,
        store: (),
        progress_handle: AbortOnDropHandle::new(progress_handle),
        cleanup_dir,
        completed_peers,
    })
}

/// Range specs used by receivers before the main payload download (hash-seq + child sizes).
fn is_sizes_probe_request(ranges: &iroh_blobs::protocol::ChunkRangesSeq) -> bool {
    use iroh_blobs::protocol::{ChunkRanges, ChunkRangesExt, ChunkRangesSeq};

    ranges == &ChunkRangesSeq::verified_child_sizes()
        || ranges
            == &ChunkRangesSeq::from_ranges_infinite([
                ChunkRanges::all(),
                ChunkRanges::last_chunk(),
            ])
}

/// Only treat a request as the final payload transfer once nearly all bytes were sent.
fn transfer_payload_complete(bytes_sent: u64, total_size: u64) -> bool {
    if total_size == 0 {
        return true;
    }
    // Size probes only fetch hash-seq headers and last chunks — far below payload size.
    bytes_sent.saturating_mul(100) >= total_size.saturating_mul(95)
}

/// Session-wide progress state shared by every request of one share.
struct SessionProgress {
    ledger: ShareProgress,
    speed: SpeedMeter,
    throttle: EmitThrottle,
    clock: TransferClock,
    start: Instant,
}

impl SessionProgress {
    fn new(share_size: u64) -> Self {
        Self {
            ledger: ShareProgress::new(share_size),
            speed: SpeedMeter::new(SPEED_WINDOW_SECS),
            throttle: EmitThrottle::new(PROGRESS_MIN_BYTES, PROGRESS_MIN_SECS),
            clock: TransferClock::new(),
            start: Instant::now(),
        }
    }

    fn now_secs(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// Record the aggregate byte count, returning `true` when it is due to be emitted.
    fn record(&mut self, at_secs: f64, bytes: u64) -> bool {
        self.clock.mark_activity(at_secs);
        self.speed.record(at_secs, bytes);
        self.throttle.should_emit(at_secs, bytes)
    }

    /// Time spent serving the transfer, excluding connection setup and the
    /// completion debounce.
    fn wire_duration_ms(&self) -> u64 {
        self.clock.duration_ms()
    }
}

fn emit_session_progress(app_handle: &AppHandle, session: &SessionProgress, at_secs: f64) {
    let snapshot = session.ledger.snapshot();
    emit_progress_event(
        app_handle,
        snapshot.bytes,
        snapshot.total,
        session.speed.bytes_per_sec_at(at_secs),
    );
}

/// One recipient's payload request, reported on its own so a share pulled by
/// several devices shows each device's progress and outcome apart.
struct PeerReporter {
    endpoint_id: String,
    total: u64,
    routes: Routes,
    speed: SpeedMeter,
    throttle: EmitThrottle,
    start: Instant,
}

impl PeerReporter {
    fn new(endpoint_id: String, total: u64, routes: Routes) -> Self {
        Self {
            endpoint_id,
            total,
            routes,
            speed: SpeedMeter::new(SPEED_WINDOW_SECS),
            throttle: EmitThrottle::new(PROGRESS_MIN_BYTES, PROGRESS_MIN_SECS),
            start: Instant::now(),
        }
    }

    fn payload(&self, bytes: u64, state: events::PeerState) -> events::PeerProgress {
        let at_secs = self.start.elapsed().as_secs_f64();
        events::PeerProgress {
            endpoint_id: self.endpoint_id.clone(),
            bytes,
            total: self.total,
            speed_bps: if state == events::PeerState::Sending {
                self.speed.bytes_per_sec_at(at_secs)
            } else {
                0.0
            },
            state,
            route: self
                .routes
                .lock()
                .ok()
                .and_then(|routes| routes.get(&self.endpoint_id).copied()),
        }
    }

    fn emit(&self, app_handle: &AppHandle, bytes: u64, state: events::PeerState) {
        let Some(handle) = app_handle else { return };
        let Ok(payload) = serde_json::to_string(&self.payload(bytes, state)) else {
            return;
        };
        if let Err(e) = handle.emit_event_with_payload(events::PEER_PROGRESS, &payload) {
            tracing::warn!("Failed to emit peer progress: {}", e);
        }
    }

    /// Throttled like the share-wide progress.
    fn progress(&mut self, app_handle: &AppHandle, bytes: u64) {
        let at_secs = self.start.elapsed().as_secs_f64();
        self.speed.record(at_secs, bytes);
        if self.throttle.should_emit(at_secs, bytes) {
            self.emit(app_handle, bytes, events::PeerState::Sending);
        }
    }

    /// A request that ends short of the payload is a failure for this peer.
    fn finish(&self, app_handle: &AppHandle, bytes: u64) {
        let state = if transfer_payload_complete(bytes, self.total) {
            events::PeerState::Completed
        } else {
            events::PeerState::Failed
        };
        self.emit(app_handle, bytes, state);
    }
}

fn emit_transfer_completed(app_handle: &AppHandle, session: &SessionProgress) {
    let snapshot = session.ledger.snapshot();
    let payload = serde_json::json!({
        "durationMs": session.wire_duration_ms(),
        "bytes": snapshot.bytes,
        "totalBytes": snapshot.total,
    });
    if let Some(handle) = app_handle {
        if let Err(e) = handle.emit_event_with_payload("transfer-completed", &payload.to_string()) {
            tracing::warn!("Failed to emit transfer-completed: {}", e);
        }
    }
}

async fn show_provide_progress_with_logging(
    mut recv: mpsc::Receiver<iroh_blobs::provider::events::ProviderMessage>,
    app_handle: AppHandle,
    total_collection_size: u64,
    completed_requests: Arc<AtomicUsize>,
    routes: Routes,
) -> anyhow::Result<()> {
    use n0_future::FuturesUnordered;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;
    use tokio::sync::Mutex;

    let mut tasks = FuturesUnordered::new();

    let session: Arc<Mutex<SessionProgress>> =
        Arc::new(Mutex::new(SessionProgress::new(total_collection_size)));

    let active_requests = Arc::new(AtomicUsize::new(0));
    let has_emitted_started = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let has_emitted_completed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let last_request_time: Arc<tokio::sync::Mutex<Option<Instant>>> =
        Arc::new(tokio::sync::Mutex::new(None));
    // Connection id -> recipient. Requests arrive on a connection after its
    // connect notice, and both are handled in order in this loop.
    let mut peers: std::collections::HashMap<u64, String> = Default::default();

    loop {
        tokio::select! {
            biased;
            item = recv.recv() => {
                let Some(item) = item else {
                    break;
                };

                match item {
                    iroh_blobs::provider::events::ProviderMessage::ClientConnectedNotify(msg) => {
                        if let Some(endpoint_id) = msg.endpoint_id {
                            peers.insert(msg.connection_id, endpoint_id.to_string());
                            let payload = serde_json::json!({
                                "endpoint_id": endpoint_id.to_string(),
                            });
                            if let Some(handle) = &app_handle {
                                let _ = handle.emit_event_with_payload(
                                    "share-peer-connected",
                                    &payload.to_string(),
                                );
                            }
                        }
                    }
                    iroh_blobs::provider::events::ProviderMessage::ConnectionClosed(msg) => {
                        peers.remove(&msg.connection_id);
                    }
                    iroh_blobs::provider::events::ProviderMessage::GetRequestReceivedNotify(msg) => {
                        let is_sizes_probe_request = is_sizes_probe_request(&msg.request.ranges);

                        let connection_id = msg.connection_id;
                        let request_id = msg.request_id;
                        let key = (connection_id, request_id);

                        if !is_sizes_probe_request {
                            active_requests.fetch_add(1, Ordering::SeqCst);

                            let mut last_time = last_request_time.lock().await;
                            *last_time = Some(Instant::now());
                        }

                        let app_handle_task = app_handle.clone();
                        let session_task = session.clone();
                        let active_requests_task = active_requests.clone();
                        let completed_requests_task = completed_requests.clone();
                        let has_emitted_started_task = has_emitted_started.clone();
                        let has_emitted_completed_task = has_emitted_completed.clone();
                        let last_request_time_task = last_request_time.clone();
                        let total_collection_size_task = total_collection_size;
                        let mut peer = peers
                            .get(&connection_id)
                            .map(|id| PeerReporter::new(id.clone(), total_collection_size, routes.clone()));

                        let mut rx = msg.rx;
                        tasks.push(async move {
                            if is_sizes_probe_request {
                                while let Ok(Some(_)) = rx.recv().await {}
                                return;
                            }

                            let mut transfer_started = false;
                            let mut request_completed = false;

                            while let Ok(Some(update)) = rx.recv().await {
                                match update {
                                    iroh_blobs::provider::events::RequestUpdate::Started(m) => {
                                        let active_count = {
                                            let mut session = session_task.lock().await;
                                            let at_secs = session.now_secs();
                                            session.clock.mark_start(at_secs);
                                            session.ledger.blob_started(key, m.index, m.size);
                                            session.ledger.active_requests()
                                        };

                                        if !transfer_started {
                                            emit_active_connection_count(&app_handle_task, active_count);

                                            if !has_emitted_started_task.swap(true, Ordering::SeqCst) {
                                                emit_event(&app_handle_task, "transfer-started");
                                            }

                                            transfer_started = true;
                                        }
                                    }
                                    iroh_blobs::provider::events::RequestUpdate::Progress(m) => {
                                        if !transfer_started {
                                            let active_count = {
                                                let mut session = session_task.lock().await;
                                                let at_secs = session.now_secs();
                                                session.clock.mark_start(at_secs);
                                                session.ledger.ensure_request(key);
                                                session.ledger.active_requests()
                                            };

                                            emit_active_connection_count(&app_handle_task, active_count);

                                            if !has_emitted_started_task.swap(true, Ordering::SeqCst) {
                                                emit_event(&app_handle_task, "transfer-started");
                                            }
                                            transfer_started = true;
                                        }

                                        let mut session = session_task.lock().await;
                                        session.ledger.blob_progress(key, m.end_offset);
                                        let at_secs = session.now_secs();
                                        let bytes = session.ledger.snapshot().bytes;
                                        if session.record(at_secs, bytes) {
                                            emit_session_progress(&app_handle_task, &session, at_secs);
                                        }
                                        if let Some(peer) = peer.as_mut() {
                                            peer.progress(&app_handle_task, session.ledger.request_bytes(key));
                                        }
                                    }
                                    iroh_blobs::provider::events::RequestUpdate::Completed(_m) => {
                                        if transfer_started && !request_completed {
                                            let (bytes_sent, active_count) = {
                                                let mut session = session_task.lock().await;
                                                let bytes_sent = session.ledger.request_bytes(key);
                                                // A peer that stopped far short of the payload
                                                // is dropped from the totals rather than
                                                // holding the share below 100% forever.
                                                let credited = transfer_payload_complete(
                                                    bytes_sent,
                                                    total_collection_size_task,
                                                );
                                                session.ledger.retire(key, credited);
                                                let at_secs = session.now_secs();
                                                session.clock.mark_activity(at_secs);
                                                emit_session_progress(&app_handle_task, &session, at_secs);
                                                (bytes_sent, session.ledger.active_requests())
                                            };

                                            emit_active_connection_count(&app_handle_task, active_count);

                                            request_completed = true;

                                            if !transfer_payload_complete(
                                                bytes_sent,
                                                total_collection_size_task,
                                            ) {
                                                // Not a failure: the peer asked for less (a
                                                // resume or a probe), so its outcome is left open.
                                                active_requests_task.fetch_sub(1, Ordering::SeqCst);
                                                continue;
                                            }
                                            if let Some(peer) = peer.as_ref() {
                                                peer.finish(&app_handle_task, bytes_sent);
                                            }

                                            let completed = completed_requests_task.fetch_add(1, Ordering::SeqCst) + 1;
                                            let active = active_requests_task.load(Ordering::SeqCst);

                                            // Size-probe requests are ignored above. A completed payload
                                            // request with all bytes sent indicates the end of the transfer.
                                            let min_required = 1;

                                            if completed >= active
                                                && completed >= min_required {
                                                let active_before_wait = active;

                                                sleep(Duration::from_millis(500)).await;

                                                let completed_after = completed_requests_task.load(Ordering::SeqCst);
                                                let active_after = active_requests_task.load(Ordering::SeqCst);

                                                let new_requests_arrived = active_after > active_before_wait;

                                                let has_active_transfers = {
                                                    let session = session_task.lock().await;
                                                    session.ledger.active_requests() > 0
                                                };

                                                let last_request_recent = {
                                                    let last_time = last_request_time_task.lock().await;
                                                    if let Some(time) = *last_time {
                                                        time.elapsed() < Duration::from_millis(500)
                                                    } else {
                                                        false
                                                    }
                                                };

                                                if completed_after >= active_after
                                                    && completed_after >= min_required
                                                    && !new_requests_arrived
                                                    && !has_active_transfers
                                                    && !last_request_recent {
                                                    if !has_emitted_completed_task
                                                        .swap(true, Ordering::SeqCst)
                                                    {
                                                        let session = session_task.lock().await;
                                                        emit_transfer_completed(&app_handle_task, &session);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    iroh_blobs::provider::events::RequestUpdate::Aborted(_m) => {
                                        tracing::warn!("Request aborted: conn {} req {}",
                                            connection_id, request_id);
                                        if transfer_started && !request_completed {
                                            let active_count = {
                                                let mut session = session_task.lock().await;
                                                let bytes_sent = session.ledger.request_bytes(key);
                                                let credited = transfer_payload_complete(
                                                    bytes_sent,
                                                    total_collection_size_task,
                                                );
                                                session.ledger.retire(key, credited);
                                                if let Some(peer) = peer.as_ref() {
                                                    peer.emit(&app_handle_task, bytes_sent, events::PeerState::Failed);
                                                }
                                                session.ledger.active_requests()
                                            };

                                            emit_active_connection_count(&app_handle_task, active_count);

                                            request_completed = true;

                                            let completed = completed_requests_task.fetch_add(1, Ordering::SeqCst) + 1;
                                            let active = active_requests_task.load(Ordering::SeqCst);

                                            if completed >= active {
                                                emit_event(&app_handle_task, "transfer-failed");
                                            }
                                        }
                                    }
                                }
                            }

                            if transfer_started && !request_completed {
                                let bytes_sent = {
                                    let mut session = session_task.lock().await;
                                    let bytes_sent = session.ledger.request_bytes(key);
                                    let credited = transfer_payload_complete(
                                        bytes_sent,
                                        total_collection_size_task,
                                    );
                                    session.ledger.retire(key, credited);
                                    bytes_sent
                                };
                                if let Some(peer) = peer.as_ref() {
                                    peer.finish(&app_handle_task, bytes_sent);
                                }

                                if !transfer_payload_complete(
                                    bytes_sent,
                                    total_collection_size_task,
                                ) {
                                    active_requests_task.fetch_sub(1, Ordering::SeqCst);
                                    return;
                                }

                                let completed = completed_requests_task.fetch_add(1, Ordering::SeqCst) + 1;
                                let active = active_requests_task.load(Ordering::SeqCst);

                                let min_required = 1;

                                if completed >= active
                                    && completed >= min_required {
                                    let active_before_wait = active;

                                    sleep(Duration::from_millis(500)).await;

                                    let completed_after = completed_requests_task.load(Ordering::SeqCst);
                                    let active_after = active_requests_task.load(Ordering::SeqCst);

                                    let new_requests_arrived = active_after > active_before_wait;

                                    let has_active_transfers = {
                                        let session = session_task.lock().await;
                                        session.ledger.active_requests() > 0
                                    };

                                    let last_request_recent = {
                                        let last_time = last_request_time_task.lock().await;
                                        if let Some(time) = *last_time {
                                            time.elapsed() < Duration::from_millis(500)
                                        } else {
                                            false
                                        }
                                    };

                                    if completed_after >= active_after
                                        && completed_after >= min_required
                                        && !new_requests_arrived
                                        && !has_active_transfers
                                        && !last_request_recent {
                                        if !has_emitted_completed_task
                                            .swap(true, Ordering::SeqCst)
                                        {
                                            let session = session_task.lock().await;
                                            emit_transfer_completed(&app_handle_task, &session);
                                        }
                                    }
                                }
                            }
                        });
                    }
                    _ => {
                    }
                }
            }
            Some(_) = tasks.next(), if !tasks.is_empty() => {
            }
        }
    }

    while tasks.next().await.is_some() {}

    let completed = completed_requests.load(Ordering::SeqCst);
    let active = active_requests.load(Ordering::SeqCst);

    let min_required = 1;

    if completed >= active && completed >= min_required && completed > 0 {
        if !has_emitted_completed.swap(true, Ordering::SeqCst) {
            let session = session.lock().await;
            emit_transfer_completed(&app_handle, &session);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{is_sizes_probe_request, ticket_after_relay_wait, transfer_payload_complete};
    use crate::time_compat::Duration;
    use crate::types::AddrInfoOptions;
    use iroh::endpoint::{presets, RelayMode};

    #[tokio::test]
    async fn relay_timeout_still_mints_ticket_with_direct_addresses() {
        // Nothing listens on port 1, so the relay never comes online (as on an offline LAN).
        let relay_mode = RelayMode::custom(["http://127.0.0.1:1".parse().unwrap()]);
        let endpoint = iroh::Endpoint::builder(presets::Minimal)
            .relay_mode(relay_mode.clone())
            .bind()
            .await
            .unwrap();
        let ticket = ticket_after_relay_wait(
            &endpoint,
            &relay_mode,
            AddrInfoOptions::RelayAndAddresses,
            iroh_blobs::Hash::new(b"x"),
            Duration::from_millis(500),
        )
        .await;
        assert!(
            ticket.addr().ip_addrs().next().is_some(),
            "ticket lacks direct addresses"
        );
        endpoint.close().await;
    }
    use iroh_blobs::protocol::{ChunkRanges, ChunkRangesExt, ChunkRangesSeq};

    #[test]
    fn sizes_probe_detection() {
        assert!(is_sizes_probe_request(
            &ChunkRangesSeq::verified_child_sizes()
        ));
        assert!(is_sizes_probe_request(
            &ChunkRangesSeq::from_ranges_infinite([ChunkRanges::all(), ChunkRanges::last_chunk(),])
        ));
        assert!(!is_sizes_probe_request(&ChunkRangesSeq::all()));
    }

    #[derive(Default)]
    struct Captured(std::sync::Mutex<Vec<String>>);

    impl crate::types::EventEmitter for Captured {
        fn emit_event(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn emit_event_with_payload(&self, name: &str, payload: &str) -> Result<(), String> {
            assert_eq!(name, crate::events::PEER_PROGRESS);
            self.0.lock().unwrap().push(payload.to_string());
            Ok(())
        }
    }

    #[test]
    fn peer_reporter_reports_each_recipient_outcome() {
        use crate::events::{PeerProgress, PeerState};
        let captured = std::sync::Arc::new(Captured::default());
        let app: crate::types::AppHandle = Some(captured.clone());
        let mut peer = super::PeerReporter::new("peer-a".into(), 1000, Default::default());
        peer.progress(&app, 100);
        peer.finish(&app, 100);
        peer.finish(&app, 1000);
        let states: Vec<PeerProgress> = captured
            .0
            .lock()
            .unwrap()
            .iter()
            .map(|p| serde_json::from_str(p).unwrap())
            .collect();
        assert_eq!(
            states.iter().map(|p| p.state).collect::<Vec<_>>(),
            [PeerState::Sending, PeerState::Failed, PeerState::Completed]
        );
        assert!(states
            .iter()
            .all(|p| p.endpoint_id == "peer-a" && p.total == 1000));
    }

    #[test]
    fn payload_complete_threshold() {
        assert!(transfer_payload_complete(1000, 1000));
        assert!(transfer_payload_complete(950, 1000));
        assert!(!transfer_payload_complete(100, 1000));
        assert!(transfer_payload_complete(0, 0));
    }
}
