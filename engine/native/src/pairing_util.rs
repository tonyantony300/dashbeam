use std::collections::HashMap;
use std::sync::Arc;

use iroh::endpoint::{Connection, Endpoint};
use iroh::{EndpointAddr, EndpointId, TransportAddr, Watcher};
use protocol::{apply_options, write_message, AddrInfoOptions, AppHandle, ControlMessage};

use crate::device_identity::PairedDeviceStore;

pub fn build_control_connect_addr(
    endpoint: &Endpoint,
    remote: EndpointId,
    stored_relay: Option<&str>,
) -> EndpointAddr {
    let mut addr = EndpointAddr::from(remote);
    if let Some(relay) = stored_relay {
        if let Ok(url) = relay.parse() {
            addr.addrs.insert(TransportAddr::Relay(url));
        }
    }
    let mut local = endpoint.addr();
    apply_options(&mut local, AddrInfoOptions::Relay);
    if let Some(relay) = local.relay_urls().next() {
        addr.addrs.insert(TransportAddr::Relay(relay.clone()));
    }

    addr
}

/// Longest relay hint accepted from a peer.
const MAX_RELAY_HINT_LEN: usize = 512;

/// A peer-supplied relay hint, normalized, or `None` if it isn't a usable
/// http(s) relay URL.
pub fn parse_relay_hint(relay_url: &str) -> Option<String> {
    if relay_url.len() > MAX_RELAY_HINT_LEN {
        return None;
    }
    let url: iroh::RelayUrl = relay_url.parse().ok()?;
    matches!(url.scheme(), "https" | "http").then(|| url.to_string())
}

/// Saves the home relay a paired peer announced. The caller has already
/// established that `remote_endpoint_id` is paired.
pub fn store_relay_hint(store: &PairedDeviceStore, remote_endpoint_id: &str, relay_url: &str) {
    let Some(url) = parse_relay_hint(relay_url) else {
        tracing::debug!(
            target: "dashbeam::_events::pairing::relay_hint_rejected",
            remote = %crate::node::short_remote(remote_endpoint_id),
        );
        return;
    };
    if let Ok(true) = store.set_relay_url(remote_endpoint_id, &url) {
        tracing::debug!(
            target: "dashbeam::_events::pairing::relay_hint_stored",
            remote = %crate::node::short_remote(remote_endpoint_id),
            %url,
        );
    }
}

/// Tells the paired peer on `conn` our home relay, now and whenever it
/// changes, until the connection or the endpoint goes away. Holds only a
/// weak handle, so a retired session still closes when its owner drops it.
pub fn spawn_relay_hint_announcer(endpoint: &Endpoint, conn: &Connection) {
    let mut addrs = endpoint.watch_addr();
    let conn = conn.weak_handle();
    tokio::spawn(async move {
        let mut sent: Option<String> = None;
        loop {
            let mut addr = addrs.get();
            apply_options(&mut addr, AddrInfoOptions::Relay);
            let current = addr.relay_urls().next().map(|u| u.to_string());
            if let Some(url) = current.filter(|url| sent.as_ref() != Some(url)) {
                let Some(conn) = conn.upgrade() else {
                    return;
                };
                let Ok((mut send, _recv)) = conn.open_bi().await else {
                    return;
                };
                let hint = ControlMessage::RelayHint {
                    relay_url: url.clone(),
                };
                if write_message(&mut send, &hint).await.is_err() {
                    return;
                }
                let _ = send.finish();
                sent = Some(url);
            }
            tokio::select! {
                _ = conn.closed() => return,
                updated = addrs.updated() => {
                    if updated.is_err() {
                        return;
                    }
                }
            }
        }
    });
}

/// Emit `paired-invite-received` to the frontend (shared by inbound and outbound readers).
pub fn emit_paired_invite_received(
    app_handle: &AppHandle,
    remote_endpoint_id: &str,
    blob_ticket: &str,
    file_count: u32,
    total_size: u64,
    sender_name: &str,
) {
    let payload = serde_json::json!({
        "blob_ticket": blob_ticket,
        "file_count": file_count,
        "total_size": total_size,
        "sender_name": sender_name,
        "remote_endpoint_id": remote_endpoint_id,
    });

    let Some(handle) = app_handle else {
        return;
    };
    let _ = handle.emit_event_with_payload("paired-invite-received", &payload.to_string());
}

/// Emit `device-paired` with the peer's name. The payload is additive —
/// existing listeners ignore it — and lets the shell name the device in an
/// OS notification instead of saying "a device".
pub fn emit_device_paired(app_handle: &AppHandle, display_name: &str) {
    let payload = serde_json::json!({ "display_name": display_name });

    let Some(handle) = app_handle else {
        return;
    };
    let _ = handle.emit_event_with_payload("device-paired", &payload.to_string());
}

/// Emit `nearby-pair-request-received` when an unpaired peer asks to pair (no files).
pub fn emit_nearby_pair_request(
    app_handle: &AppHandle,
    remote_endpoint_id: &str,
    sender_name: &str,
    device_type: &str,
    os: &str,
) {
    let payload = serde_json::json!({
        "remote_endpoint_id": remote_endpoint_id,
        "sender_name": sender_name,
        "device_type": device_type,
        "os": os,
    });

    let Some(handle) = app_handle else {
        return;
    };
    let _ = handle.emit_event_with_payload("nearby-pair-request-received", &payload.to_string());
}

/// Emit `paired-invite-response` so the sender UI can toast accept/decline.
///
/// `fallback_name` covers the Nearby decline case: a peer that declines never
/// becomes a `PairedDevice`, so `paired_store` has no name to resolve.
pub fn emit_paired_invite_response(
    app_handle: &AppHandle,
    paired_store: &PairedDeviceStore,
    remote_endpoint_id: &str,
    response: &str,
    fallback_name: Option<String>,
) {
    let display_name = paired_store
        .get(remote_endpoint_id)
        .ok()
        .flatten()
        .map(|d| d.display_name)
        .or(fallback_name);
    let payload = serde_json::json!({
        "endpoint_id": remote_endpoint_id,
        "display_name": display_name,
        "response": response,
    });

    let Some(handle) = app_handle else {
        return;
    };
    let _ = handle.emit_event_with_payload("paired-invite-response", &payload.to_string());
}

/// Payload for `device-unpaired` when the peer unpaired us (its signed `Forget`).
pub fn device_unpaired_remote_payload(endpoint_id: &str, display_name: &str) -> serde_json::Value {
    serde_json::json!({
        "endpoint_id": endpoint_id,
        "display_name": display_name,
        "reason": "remote",
    })
}

/// Emit `device-unpaired` for a remote unpair (the peer sent `Forget`, or refused us as unpaired).
pub fn emit_device_unpaired_remote(app_handle: &AppHandle, endpoint_id: &str, display_name: &str) {
    let payload = device_unpaired_remote_payload(endpoint_id, display_name);
    let Some(handle) = app_handle else {
        return;
    };
    let _ = handle.emit_event_with_payload("device-unpaired", &payload.to_string());
}

pub fn set_presence(
    presence: &Arc<std::sync::RwLock<HashMap<String, bool>>>,
    app_handle: &AppHandle,
    paired_store: &PairedDeviceStore,
    endpoint_id: &str,
    online: bool,
) {
    let changed = {
        let mut map = presence.write().expect("presence lock");
        let key = endpoint_id.to_lowercase();
        let prev = map.get(&key).copied();
        let changed = prev != Some(online);
        if changed {
            map.insert(key, online);
        }
        changed
    };

    if !changed {
        return;
    }
    let last_seen_at = paired_store
        .get(endpoint_id)
        .ok()
        .flatten()
        .map(|d| d.last_seen_at)
        .unwrap_or(0);
    let payload = serde_json::json!({
        "endpoint_id": endpoint_id,
        "online": online,
        "last_seen_at": last_seen_at,
    });

    if let Some(handle) = app_handle {
        let _ = handle.emit_event_with_payload("paired-device-presence", &payload.to_string());
    }
}

/// A peer-sent device type or OS label, capped at 32 chars. Empty or too long
/// falls back, so a hostile peer cannot fill the pairing UI or the record.
/// Every path that stores peer text must go through this.
pub(crate) fn peer_label(value: String, fallback: impl FnOnce() -> String) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 32 {
        fallback()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_hint_accepts_http_and_https_urls() {
        assert_eq!(
            parse_relay_hint("https://relay.example.com").as_deref(),
            Some("https://relay.example.com/")
        );
        assert!(parse_relay_hint("http://192.168.1.10:3340").is_some());
    }

    #[test]
    fn relay_hint_rejects_other_schemes_garbage_and_oversized_urls() {
        assert!(parse_relay_hint("file:///etc/passwd").is_none());
        assert!(parse_relay_hint("ftp://relay.example.com").is_none());
        assert!(parse_relay_hint("not a url").is_none());
        assert!(parse_relay_hint("").is_none());
        let long = format!("https://relay.example.com/{}", "a".repeat(600));
        assert!(parse_relay_hint(&long).is_none());
    }
}
