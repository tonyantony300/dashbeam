//! Transfer event names and completion payloads shared by the engine, the
//! native and wasm shells, and the Tauri history recorder. The names and JSON
//! keys are the wire contract with the frontend, so do not rename them.

use serde::{Deserialize, Serialize};

/// Sender started serving a payload.
pub const TRANSFER_STARTED: &str = "transfer-started";
/// Sender progress: `<bytes>:<total>:<speed x1000>`.
pub const TRANSFER_PROGRESS: &str = "transfer-progress";
/// Sender finished; payload is a [`TransferCompletion`].
pub const TRANSFER_COMPLETED: &str = "transfer-completed";
/// Sender failed. No payload.
pub const TRANSFER_FAILED: &str = "transfer-failed";
/// A peer connected to an existing share. No payload.
pub const SHARE_PEER_CONNECTED: &str = "share-peer-connected";
/// Receiver started downloading. No payload.
pub const RECEIVE_STARTED: &str = "receive-started";
/// Receiver progress: `<bytes>:<total>:<speed x1000>`.
pub const RECEIVE_PROGRESS: &str = "receive-progress";
/// Receiver metadata for the incoming ticket (JSON `FileMetadata`).
pub const RECEIVE_FILE_METADATA: &str = "receive-file-metadata";
/// Names of the files in the received collection (JSON array of strings).
pub const RECEIVE_FILE_NAMES: &str = "receive-file-names";
/// Name conflicts auto-resolved during export (JSON array).
pub const RECEIVE_CONFLICTS: &str = "receive-conflicts";
/// The files were delivered to disk; payload is a [`TransferCompletion`].
/// Emitted once per receive, after export, never before.
pub const RECEIVE_COMPLETED: &str = "receive-completed";
/// Receiver: names that already exist at the destination, before anything is
/// written (JSON array of relative names). The shell answers keep-both or replace.
pub const RECEIVE_CONFLICTS_PENDING: &str = "receive-conflicts-pending";
/// A custom relay fell back to public relays. Payload is the stage: `send` or `receive`.
pub const RELAY_FELL_BACK: &str = "relay-fell-back";
/// Sender: one recipient's own progress or outcome; payload is a [`PeerProgress`].
/// A share pulled by several devices emits one stream per device, next to the
/// share-wide `transfer-progress`.
pub const PEER_PROGRESS: &str = "peer-progress";

/// Where one recipient's download stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PeerState {
    Sending,
    Completed,
    Failed,
}

/// How one recipient's bytes travel: straight to a LAN address, straight to a
/// public address (hole punched), or through a relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Route {
    Local,
    Direct,
    Relay,
}

/// Route of a path to `addr`. Anything but an IP path counts as relay.
pub fn route_for_addr(addr: &iroh::TransportAddr) -> Route {
    match addr {
        iroh::TransportAddr::Ip(socket) => route_for_ip(socket.ip()),
        _ => Route::Relay,
    }
}

/// `Local` for private, link-local, ULA and loopback addresses; `Direct` otherwise.
pub fn route_for_ip(ip: std::net::IpAddr) -> Route {
    use std::net::IpAddr;
    let local = match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || v4.is_loopback(),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return route_for_ip(v4.into());
            }
            let first = v6.segments()[0];
            v6.is_loopback() || first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80
        }
    };
    if local {
        Route::Local
    } else {
        Route::Direct
    }
}

/// Payload of [`PEER_PROGRESS`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerProgress {
    pub endpoint_id: String,
    pub bytes: u64,
    pub total: u64,
    pub speed_bps: f64,
    pub state: PeerState,
    /// Current path to this recipient, once its connection is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<Route>,
}

/// Completion payload for `transfer-completed` and `receive-completed`.
///
/// Each emitter fills only its own keys; a key left as `None` is omitted from
/// the JSON. The history recorder reads the same struct, so a payload that
/// lacks keys still parses.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferCompletion {
    /// Time on the wire, excluding connection setup and disk export.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Receiver only: time spent writing the files out to disk.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub export_ms: Option<u64>,
    /// Payload bytes, excluding hash-seq root and collection metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    /// Sender only: total bytes in the shared collection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<u64>,
    /// Receiver only: the directory the bytes landed in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pins the exact event names and JSON keys the frontend and history rely on.
    #[test]
    fn wire_names_and_keys_are_pinned() {
        assert_eq!(TRANSFER_STARTED, "transfer-started");
        assert_eq!(TRANSFER_COMPLETED, "transfer-completed");
        assert_eq!(RECEIVE_COMPLETED, "receive-completed");
        assert_eq!(RELAY_FELL_BACK, "relay-fell-back");

        let receive = TransferCompletion {
            duration_ms: Some(10),
            export_ms: Some(3),
            bytes: Some(2048),
            output_dir: Some("/tmp/out".into()),
            ..Default::default()
        };
        let json: serde_json::Value = serde_json::to_value(&receive).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "durationMs": 10,
                "exportMs": 3,
                "bytes": 2048,
                "outputDir": "/tmp/out",
            })
        );

        let send = TransferCompletion {
            duration_ms: Some(10),
            bytes: Some(2048),
            total_bytes: Some(4096),
            ..Default::default()
        };
        let json: serde_json::Value = serde_json::to_value(&send).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "durationMs": 10, "bytes": 2048, "totalBytes": 4096 })
        );
    }

    #[test]
    fn peer_progress_wire_shape_is_pinned() {
        assert_eq!(PEER_PROGRESS, "peer-progress");
        assert_eq!(RECEIVE_CONFLICTS_PENDING, "receive-conflicts-pending");
        let json = serde_json::to_value(PeerProgress {
            endpoint_id: "abc".into(),
            bytes: 5,
            total: 10,
            speed_bps: 2.5,
            state: PeerState::Failed,
            route: None,
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "endpointId": "abc", "bytes": 5, "total": 10, "speedBps": 2.5, "state": "failed"
            })
        );
        let mut sending: PeerProgress = serde_json::from_value(json).unwrap();
        sending.route = Some(Route::Local);
        assert_eq!(serde_json::to_value(&sending).unwrap()["route"], "local");
    }

    #[test]
    fn classifies_ip_routes() {
        let route = |s: &str| route_for_ip(s.parse().unwrap());
        for local in [
            "192.168.1.20",
            "10.0.0.5",
            "172.16.4.1",
            "169.254.10.10",
            "127.0.0.1",
            "fe80::1",
            "fd12:3456::1",
            "fc00::1",
            "::1",
            "::ffff:192.168.0.2",
        ] {
            assert_eq!(route(local), Route::Local, "{local}");
        }
        for direct in [
            "8.8.8.8",
            "100.71.29.14",
            "172.32.0.1",
            "2001:db8::1",
            "::ffff:1.1.1.1",
        ] {
            assert_eq!(route(direct), Route::Direct, "{direct}");
        }
        let relay: iroh::TransportAddr =
            iroh::TransportAddr::Relay("https://relay.example".parse().unwrap());
        assert_eq!(route_for_addr(&relay), Route::Relay);
    }

    #[test]
    fn partial_payloads_parse_with_missing_keys_as_none() {
        let parsed: TransferCompletion = serde_json::from_str(r#"{"bytes":8192}"#).unwrap();
        assert_eq!(parsed.bytes, Some(8192));
        assert_eq!(parsed.duration_ms, None);
        assert_eq!(parsed.export_ms, None);
    }
}
