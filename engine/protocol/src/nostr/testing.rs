//! Loopback Nostr relay for tests.
//!
//! Same shape as the pkarr test server in `discovery.rs`: bind an ephemeral
//! loopback port, speak the minimum protocol a client needs (NIP-01 `EVENT`,
//! `OK`, `REQ`, `EVENT`, `EOSE`, `CLOSE`), store events by tag, and record
//! every frame so tests can assert what the client actually sent.
//!
//! Nothing here touches the network beyond `127.0.0.1`, and every test runs
//! against a fresh instance on a fresh port.

#![allow(dead_code)]

use std::fmt::Write as _;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::net::{TcpListener, TcpStream};
use tokio_websockets::{Message, ServerBuilder};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

/// How the fake relay should behave towards the next client.
#[derive(Debug, Clone, Copy, Default)]
pub struct Behaviour {
    /// Reject every `EVENT` with an `OK` of `false`.
    pub reject_writes: bool,
    /// Free-form reason attached to a rejected `EVENT` (sentinel tests).
    pub reject_reason: Option<&'static str>,
    /// Free-form reason attached to a `CLOSED` reply to `REQ` (sentinel tests).
    pub query_closed_reason: Option<&'static str>,
    /// Accept `EVENT` silently: never send the `OK`, and never answer `REQ`.
    /// The peer keeps the socket open, so only the client's deadline ends it.
    pub silent_writes: bool,
    /// Accept the TCP connection but never answer the WebSocket upgrade, so
    /// the client's `connect()` stays pending until its deadline or cancellation.
    pub stall_handshake: bool,
    /// Do not answer `REQ` (forces the client's timeout path).
    pub silent: bool,
    /// Reply to `REQ` with these raw event objects instead of stored ones.
    pub canned: Option<&'static str>,
    /// Flood every `REQ` with `n` synthetic events before `EOSE`, ignoring the
    /// filter's `limit` and the store.
    pub flood: Option<(usize, usize)>,
}

#[derive(Debug, Clone)]
pub struct StoredEvent {
    pub kind: u64,
    pub d_tag: String,
    pub event: Value,
}

/// A running fake relay.
pub struct FakeRelay {
    pub url: String,
    events: Arc<Mutex<Vec<StoredEvent>>>,
    frames: Arc<Mutex<Vec<Value>>>,
    /// Client connections currently accepted, so a test can tell a cancelled
    /// lookup from one that is merely slow.
    live: Arc<std::sync::atomic::AtomicUsize>,
    #[allow(dead_code)]
    behaviour: Behaviour,
    _handle: tokio::task::JoinHandle<()>,
}

/// Marks a client connection live until `serve` returns, on every path.
struct LiveGuard(Arc<std::sync::atomic::AtomicUsize>);

impl Drop for LiveGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

impl FakeRelay {
    /// Starts a relay that accepts writes and answers queries from its store.
    pub async fn spawn() -> Self {
        Self::spawn_with(Behaviour::default()).await
    }

    pub async fn spawn_with(behaviour: Behaviour) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let url = format!("ws://{addr}");
        let events: Arc<Mutex<Vec<StoredEvent>>> = Default::default();
        let frames: Arc<Mutex<Vec<Value>>> = Default::default();
        let live = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let events_for_task = events.clone();
        let frames_for_task = frames.clone();
        let live_for_task = live.clone();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    return;
                };
                // Counted per accepted socket, decremented by `serve` on the
                // way out: a client that drops its side must show up here.
                live_for_task.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                tokio::spawn(serve(
                    socket,
                    behaviour,
                    events_for_task.clone(),
                    frames_for_task.clone(),
                    live_for_task.clone(),
                ));
            }
        });
        Self {
            url,
            events,
            frames,
            live,
            behaviour,
            _handle: handle,
        }
    }

    /// Every event the relay accepted, newest last.
    pub fn stored(&self) -> Vec<StoredEvent> {
        self.events.lock().unwrap().clone()
    }

    /// Every frame the client sent, parsed as JSON.
    pub fn frames(&self) -> Vec<Value> {
        self.frames.lock().unwrap().clone()
    }

    /// Connections the client has open right now.
    pub fn live_connections(&self) -> usize {
        self.live.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Waits until the client has no open connection, or `timeout` passes.
    pub async fn wait_for_no_connections(&self, timeout: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + timeout;
        while tokio::time::Instant::now() < deadline {
            if self.live_connections() == 0 {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        self.live_connections() == 0
    }

    /// Waits until at least `n` events have been accepted.
    pub async fn wait_for_events(&self, n: usize, timeout: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + timeout;
        while tokio::time::Instant::now() < deadline {
            if self.events.lock().unwrap().len() >= n {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        false
    }

    /// Puts a raw event object into the store, bypassing the write path.
    pub fn inject_raw(&self, event: Value) {
        let kind = event.get("kind").and_then(Value::as_u64).unwrap_or(0);
        let d_tag = event
            .get("tags")
            .and_then(Value::as_array)
            .and_then(|tags| {
                tags.iter().find_map(|tag| {
                    let tag = tag.as_array()?;
                    if tag.first()?.as_str()? == "d" {
                        Some(tag.get(1)?.as_str()?.to_string())
                    } else {
                        None
                    }
                })
            })
            .unwrap_or_default();
        self.events
            .lock()
            .unwrap()
            .push(StoredEvent { kind, d_tag, event });
    }

    pub fn clear_stored(&self) {
        self.events.lock().unwrap().clear();
    }
}

async fn serve(
    socket: TcpStream,
    behaviour: Behaviour,
    events: Arc<Mutex<Vec<StoredEvent>>>,
    frames: Arc<Mutex<Vec<Value>>>,
    live: Arc<std::sync::atomic::AtomicUsize>,
) {
    // Held for the whole task, including the handshake: a socket that never
    // completes it still counts as open.
    let _live = LiveGuard(live);
    if behaviour.stall_handshake {
        // Take the TCP connection and never answer the upgrade request, like a
        // relay that accepts the socket but hangs before the WebSocket opens.
        // The client's `connect()` waits until its deadline or it is cancelled.
        let mut stalled = socket;
        let mut buf = [0u8; 1];
        while let Ok(n) = tokio::io::AsyncReadExt::read(&mut stalled, &mut buf).await {
            if n == 0 {
                break;
            }
        }
        return;
    }
    let Ok((_request, mut ws)) = ServerBuilder::new().accept(socket).await else {
        return;
    };
    loop {
        let received = n0_future::StreamExt::next(&mut ws).await;
        let Some(received) = received else {
            return;
        };
        let Ok(frame) = received else {
            return;
        };
        let Some(text) = frame.as_text() else {
            if frame.is_close() {
                return;
            }
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            continue;
        };
        frames.lock().unwrap().push(value.clone());
        match value.get(0).and_then(Value::as_str) {
            Some("EVENT") => {
                let Some(event) = value.get(1).cloned() else {
                    continue;
                };
                let id = event
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if behaviour.silent_writes {
                    // Swallow the write: no OK now, and stay connected.
                    continue;
                }
                if behaviour.reject_writes {
                    let reason = behaviour.reject_reason.unwrap_or("blocked: test");
                    let reply = json!(["OK", id, false, reason]);
                    let _ =
                        n0_future::SinkExt::send(&mut ws, Message::text(reply.to_string())).await;
                    continue;
                }
                let kind = event.get("kind").and_then(Value::as_u64).unwrap_or(0);
                let d_tag = event
                    .get("tags")
                    .and_then(Value::as_array)
                    .and_then(|tags| {
                        tags.iter().find_map(|tag| {
                            let tag = tag.as_array()?;
                            if tag.first()?.as_str()? == "d" {
                                Some(tag.get(1)?.as_str()?.to_string())
                            } else {
                                None
                            }
                        })
                    })
                    .unwrap_or_default();
                {
                    let mut store = events.lock().unwrap();
                    store.retain(|stored| stored.d_tag != d_tag || stored.kind != kind);
                    store.push(StoredEvent {
                        kind,
                        d_tag,
                        event: event.clone(),
                    });
                }
                let reply = json!(["OK", id, true, ""]);
                let _ = n0_future::SinkExt::send(&mut ws, Message::text(reply.to_string())).await;
            }
            Some("REQ") => {
                let sub_id = value
                    .get(1)
                    .and_then(Value::as_str)
                    .unwrap_or("sub")
                    .to_string();
                if let Some(reason) = behaviour.query_closed_reason {
                    let closed = json!(["CLOSED", sub_id, reason]);
                    let _ =
                        n0_future::SinkExt::send(&mut ws, Message::text(closed.to_string())).await;
                    continue;
                }
                if behaviour.silent || behaviour.silent_writes {
                    continue;
                }
                if let Some((count, content_bytes)) = behaviour.flood {
                    for i in 0..count {
                        let event = json!({
                            "id": format!("{i:064x}"),
                            "pubkey": format!("{:064x}", i + 1),
                            "created_at": 1_700_000_000u64,
                            "kind": 30078u64,
                            "tags": [],
                            "content": "x".repeat(content_bytes),
                            "sig": "00".repeat(64),
                        });
                        let msg = json!(["EVENT", sub_id, event]);
                        if n0_future::SinkExt::send(&mut ws, Message::text(msg.to_string()))
                            .await
                            .is_err()
                        {
                            return;
                        }
                    }
                    let eose = json!(["EOSE", sub_id]);
                    let _ =
                        n0_future::SinkExt::send(&mut ws, Message::text(eose.to_string())).await;
                    continue;
                }
                let filter = value.get(2).cloned().unwrap_or(Value::Null);
                let kinds: Vec<u64> = filter
                    .get("kinds")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_u64).collect())
                    .unwrap_or_default();
                let d_tags: Vec<String> = filter
                    .get("#d")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                let limit = filter
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(u64::MAX) as usize;

                let mut matching: Vec<Value> = {
                    let store = events.lock().unwrap();
                    store
                        .iter()
                        .filter(|stored| kinds.is_empty() || kinds.contains(&stored.kind))
                        .filter(|stored| d_tags.is_empty() || d_tags.contains(&stored.d_tag))
                        .map(|stored| stored.event.clone())
                        .collect()
                };
                if let Some(canned) = behaviour.canned {
                    matching = serde_json::from_str::<Vec<Value>>(canned).unwrap_or_default();
                }
                for event in matching.into_iter().take(limit.max(1)) {
                    let msg = json!(["EVENT", sub_id, event]);
                    if n0_future::SinkExt::send(&mut ws, Message::text(msg.to_string()))
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
                let eose = json!(["EOSE", sub_id]);
                if n0_future::SinkExt::send(&mut ws, Message::text(eose.to_string()))
                    .await
                    .is_err()
                {
                    return;
                }
            }
            Some("CLOSE") => {
                // Nothing to unsubscribe from: each REQ is answered immediately.
            }
            _ => {}
        }
    }
}

/// Captures tracing events emitted on the test thread (including tasks polled
/// on the current-thread Tokio runtime) so sentinel tests can inspect logs.
#[derive(Clone, Default)]
pub struct LogCapture {
    events: Arc<Mutex<Vec<String>>>,
}

impl LogCapture {
    pub fn events(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }
}

struct EventText(String);

impl Visit for EventText {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let _ = write!(self.0, " {}={:?}", field.name(), value);
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        let _ = write!(self.0, " {}={}", field.name(), value);
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        let _ = write!(self.0, " {}={value}", field.name());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        let _ = write!(self.0, " {}={value}", field.name());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        let _ = write!(self.0, " {}={value}", field.name());
    }
}

impl Subscriber for LogCapture {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= &tracing::Level::DEBUG
    }

    fn new_span(&self, _span: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut text = EventText(format!("{} ", event.metadata().level()));
        event.record(&mut text);
        self.events.lock().unwrap().push(text.0);
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}
