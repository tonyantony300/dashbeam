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

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::net::{TcpListener, TcpStream};
use tokio_websockets::{Message, ServerBuilder};

/// How the fake relay should behave towards the next client.
#[derive(Debug, Clone, Copy, Default)]
pub struct Behaviour {
    /// Reject every `EVENT` with an `OK` of `false`.
    pub reject_writes: bool,
    /// Do not answer `REQ` (forces the client's timeout path).
    pub silent: bool,
    /// Reply to `REQ` with these raw event objects instead of stored ones.
    pub canned: Option<&'static str>,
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
    #[allow(dead_code)]
    behaviour: Behaviour,
    _handle: tokio::task::JoinHandle<()>,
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
        let events_for_task = events.clone();
        let frames_for_task = frames.clone();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    return;
                };
                tokio::spawn(serve(
                    socket,
                    behaviour,
                    events_for_task.clone(),
                    frames_for_task.clone(),
                ));
            }
        });
        Self {
            url,
            events,
            frames,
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
) {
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
                if behaviour.reject_writes {
                    let reply = json!(["OK", id, false, "blocked: test"]);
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
                if behaviour.silent {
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
