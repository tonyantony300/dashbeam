//! Minimal Nostr relay client: enough of NIP-01 to publish a record and read
//! one back.
//!
//! Deliberately not a general client library. Each operation opens its own
//! connection, sends one request, and drops the socket, which removes the need
//! for subscription bookkeeping, reconnect state, and idle management — and
//! sidesteps the per-connection subscription caps public relays enforce.
//!
//! Only text frames are produced or accepted; anything else (binary, unparseable
//! JSON, unexpected message types) is ignored rather than treated as an error.

use n0_future::{
    split::{split, SplitSink, SplitStream},
    time::Instant,
    SinkExt, StreamExt,
};
use serde_json::{json, Value};
use std::fmt;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_websockets::{
    ClientBuilder, Connector, Limits, MaybeTlsStream, Message, WebSocketStream,
};
use url::Url;

use super::event::NostrEvent;

/// How many events a query asks a relay for.
pub const QUERY_LIMIT: usize = 1;

/// Largest WebSocket message accepted from a relay. A valid record is at most
/// [`super::record::MAX_CONTENT_BYTES`] of body plus its envelope — under 8 KiB
/// once JSON-escaped — so 64 KiB leaves ample room while refusing the 64 MiB
/// the client would otherwise buffer from a hostile or broken relay.
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;

/// Largest total of text-frame bytes one query (`query`) or publish wait
/// (`publish`) will read before giving up on the relay.
pub const MAX_RESPONSE_BYTES: usize = 256 * 1024;

/// Most candidate events one query keeps. A relay is asked for one; a few are
/// tolerated (duplicate `d` tags, a stray event) before the response is refused.
pub const MAX_QUERY_EVENTS: usize = 16;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

fn web_socket_limits() -> Limits {
    Limits::default().max_payload_len(Some(MAX_MESSAGE_BYTES))
}

/// A relay URL licensed for the wire client without ever rendering in an
/// error, response, or log line. The owner keeps the URL for its own use; the
/// client sees only an opaque capability.
#[derive(Clone)]
pub struct RelayTarget {
    url: Url,
}

impl RelayTarget {
    pub fn new(url: Url) -> Self {
        Self { url }
    }

    fn as_url(&self) -> &Url {
        &self.url
    }
}

impl fmt::Debug for RelayTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RelayTarget(<redacted>)")
    }
}

/// Fixed failure codes for one relay conversation.
///
/// Deliberately carries no URL, transport message, or relay-supplied `OK` /
/// `NOTICE` / `CLOSED` text: those can hold credentials, query tokens, or text
/// a hostile relay chose to be rendered into a UI or log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayError {
    InvalidUrl,
    TlsSetupFailed,
    ConnectTimedOut,
    ConnectFailed,
    SendFailed,
    ReceiveFailed,
    PublishTimedOut,
    PublishRejected,
    PublishFailed,
    QueryTimedOut,
    QueryClosed,
    QueryFailed,
    QueryTooManyEvents,
    ResponseTooLarge,
    Cancelled,
}

impl RelayError {
    pub fn code(self) -> &'static str {
        match self {
            Self::InvalidUrl => "relay_url_invalid",
            Self::TlsSetupFailed => "tls_setup_failed",
            Self::ConnectTimedOut => "connect_timed_out",
            Self::ConnectFailed => "connect_failed",
            Self::SendFailed => "send_failed",
            Self::ReceiveFailed => "receive_failed",
            Self::PublishTimedOut => "publish_timed_out",
            Self::PublishRejected => "publish_rejected",
            Self::PublishFailed => "publish_failed",
            Self::QueryTimedOut => "query_timed_out",
            Self::QueryClosed => "query_closed",
            Self::QueryFailed => "query_failed",
            Self::QueryTooManyEvents => "query_too_many_events",
            Self::ResponseTooLarge => "response_too_large",
            Self::Cancelled => "cancelled",
        }
    }
}

impl fmt::Display for RelayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for RelayError {}

/// A fresh absolute deadline `timeout` from now.
pub fn deadline_after(timeout: Duration) -> Instant {
    Instant::now() + timeout
}

/// A NIP-01 filter subset: exactly what discovery needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    pub kinds: Vec<u64>,
    /// Values for the `#d` tag.
    pub d_tags: Vec<String>,
    pub limit: usize,
}

impl Filter {
    /// The filter for one discovery tag.
    pub fn for_tag(kind: u64, d_tag: &str) -> Self {
        Self {
            kinds: vec![kind],
            d_tags: vec![d_tag.to_string()],
            limit: QUERY_LIMIT,
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "kinds": self.kinds,
            "#d": self.d_tags,
            "limit": self.limit,
        })
    }
}

/// One short-lived connection to one relay.
pub struct RelayClient {
    target: RelayTarget,
    sink: SplitSink<Socket, Message>,
    stream: SplitStream<Socket>,
}

impl std::fmt::Debug for RelayClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RelayClient")
            .field("target", &self.target)
            .finish()
    }
}

impl RelayClient {
    /// Opens a connection before `deadline`. `wss://` only, except loopback
    /// `ws://` for tests.
    pub async fn connect(target: RelayTarget, deadline: Instant) -> Result<Self, RelayError> {
        validate_relay_scheme(target.as_url())?;
        install_crypto_provider();
        let connector = Connector::new().map_err(|_| RelayError::TlsSetupFailed)?;
        let budget = deadline.saturating_duration_since(Instant::now());
        if budget.is_zero() {
            return Err(RelayError::ConnectTimedOut);
        }
        let (socket, _response) = n0_future::time::timeout(
            budget,
            ClientBuilder::new()
                .uri(target.as_url().as_str())
                .map_err(|_| RelayError::InvalidUrl)?
                .connector(&connector)
                .limits(web_socket_limits())
                .connect(),
        )
        .await
        .map_err(|_| RelayError::ConnectTimedOut)?
        .map_err(|_| RelayError::ConnectFailed)?;
        let (sink, stream) = split(socket);
        Ok(Self {
            target,
            sink,
            stream,
        })
    }

    /// Sends one `EVENT` and waits for the relay's `OK`, all before `deadline`.
    ///
    /// A relay that rejects the event, or never answers, is a publish failure
    /// for that relay only; callers fan out and take whatever succeeded.
    pub async fn publish(
        &mut self,
        event: &NostrEvent,
        deadline: Instant,
    ) -> Result<(), RelayError> {
        let id = event.id.clone();
        let message = json!(["EVENT", event]).to_string();
        let wait = async {
            // The write is inside the deadline: a peer that stops reading used
            // to leave `send` pending with no timer running.
            self.sink
                .send(Message::text(message))
                .await
                .map_err(|_| RelayError::SendFailed)?;
            let mut bytes_read = 0usize;
            while let Some(frame) = self.stream.next().await {
                let frame = frame.map_err(|_| RelayError::ReceiveFailed)?;
                let Some(text) = frame.as_text() else {
                    continue;
                };
                bytes_read = bytes_read.saturating_add(text.len());
                if bytes_read > MAX_RESPONSE_BYTES {
                    return Err(RelayError::ResponseTooLarge);
                }
                let Ok(value) = serde_json::from_str::<Value>(text) else {
                    continue;
                };
                match value.get(0).and_then(Value::as_str) {
                    Some("OK") => {
                        let matches = value.get(1).and_then(Value::as_str) == Some(id.as_str());
                        let accepted = value.get(2).and_then(Value::as_bool).unwrap_or(false);
                        if matches && accepted {
                            return Ok(());
                        }
                        if matches {
                            // Discard the relay's free-form reason: it is
                            // untrusted text and may embed the URL or a payload.
                            return Err(RelayError::PublishRejected);
                        }
                    }
                    Some("NOTICE") => {
                        // Relay-supplied notice text is never surfaced.
                        return Err(RelayError::PublishFailed);
                    }
                    _ => {}
                }
            }
            Err(RelayError::PublishFailed)
        };
        n0_future::time::timeout(deadline.saturating_duration_since(Instant::now()), wait)
            .await
            .map_err(|_| RelayError::PublishTimedOut)?
    }

    /// Sends one `REQ` and collects matching events until `EOSE`, all before
    /// `deadline`. The `CLOSE` afterwards is best effort and only sent while
    /// budget remains; failing it never discards collected records.
    ///
    /// Malformed events are skipped: one bad event must not fail a lookup that
    /// another relay can answer correctly. The response is bounded so a relay
    /// cannot hold the client open indefinitely: see [`MAX_RESPONSE_BYTES`] and
    /// [`MAX_QUERY_EVENTS`].
    pub async fn query(
        &mut self,
        filter: &Filter,
        deadline: Instant,
    ) -> Result<Vec<NostrEvent>, RelayError> {
        let sub_id = "dashbeam";
        let request = json!(["REQ", sub_id, filter.to_json()]).to_string();
        let mut collected = Vec::new();
        let collect = async {
            // The write is inside the deadline: a peer that stops reading used
            // to leave `send` pending with no timer running.
            self.sink
                .send(Message::text(request))
                .await
                .map_err(|_| RelayError::SendFailed)?;

            // A relay that closes without EOSE has not answered.
            // Reporting success with zero records would read as "not found".
            let mut eose_seen = false;
            let mut bytes_read = 0usize;
            while let Some(frame) = self.stream.next().await {
                let frame = frame.map_err(|_| RelayError::ReceiveFailed)?;
                let Some(text) = frame.as_text() else {
                    continue;
                };
                bytes_read = bytes_read.saturating_add(text.len());
                if bytes_read > MAX_RESPONSE_BYTES {
                    return Err(RelayError::ResponseTooLarge);
                }
                let Ok(value) = serde_json::from_str::<Value>(text) else {
                    continue;
                };
                match value.get(0).and_then(Value::as_str) {
                    Some("EVENT") => {
                        if value.get(1).and_then(Value::as_str) != Some(sub_id) {
                            continue;
                        }
                        let Some(payload) = value.get(2) else {
                            continue;
                        };
                        if let Ok(event) = serde_json::from_value::<NostrEvent>(payload.clone()) {
                            if collected.len() >= MAX_QUERY_EVENTS {
                                return Err(RelayError::QueryTooManyEvents);
                            }
                            collected.push(event);
                        }
                    }
                    Some("EOSE") => {
                        if value.get(1).and_then(Value::as_str) == Some(sub_id) {
                            eose_seen = true;
                            break;
                        }
                    }
                    Some("CLOSED") => {
                        // Relay-supplied close text is never surfaced.
                        return Err(RelayError::QueryClosed);
                    }
                    Some("NOTICE") => {
                        return Err(RelayError::QueryFailed);
                    }
                    _ => {}
                }
            }
            if !eose_seen {
                return Err(RelayError::QueryClosed);
            }
            Ok(())
        };
        n0_future::time::timeout(deadline.saturating_duration_since(Instant::now()), collect)
            .await
            .map_err(|_| RelayError::QueryTimedOut)??;

        // Best effort, bounded by whatever budget is left: a relay that stops
        // reading must not hold a finished query open.
        let remaining = deadline.saturating_duration_since(Instant::now());
        if !remaining.is_zero() {
            let _ = n0_future::time::timeout(
                remaining,
                self.sink
                    .send(Message::text(json!(["CLOSE", sub_id]).to_string())),
            )
            .await;
        }
        Ok(collected)
    }

    /// Closes the socket cleanly before `deadline`, ignoring failures. If the
    /// budget is gone the socket is dropped instead of waiting on a close frame.
    pub async fn close(mut self, deadline: Instant) {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return;
        }
        let _ = n0_future::time::timeout(remaining, async {
            let _ = self.sink.send(Message::close(None, "")).await;
            let _ = self.sink.flush().await;
        })
        .await;
    }
}

/// Installs the rustls crypto provider, once per process.
///
/// Both `ring` (via iroh) and `aws-lc-rs` end up compiled into the app, and when
/// more than one is available rustls refuses to pick one: the first
/// `ClientConfig::builder()` panics with "Could not automatically determine the
/// process-level CryptoProvider". Our own tests never saw it because the test
/// binary resolves features differently from the shipped app.
///
/// Idempotent, and harmless if a provider is already installed by someone else.
pub fn install_crypto_provider() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // Err means another provider won the race; the goal is only that one is
        // set, so there is nothing to handle.
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

fn validate_relay_scheme(parsed: &Url) -> Result<(), RelayError> {
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(RelayError::InvalidUrl);
    }
    match parsed.scheme() {
        "wss" => Ok(()),
        "ws" if crate::nostr::relays::is_loopback_host(parsed) => Ok(()),
        _ => Err(RelayError::InvalidUrl),
    }
}

#[cfg(test)]
mod tests {
    /// The shipped app compiles two crypto providers and panicked on the first
    /// TLS handshake because none was installed. Build a client config the same
    /// way `tokio-websockets` does, after installing ours, so the regression
    /// cannot come back silently.
    #[test]
    fn a_crypto_provider_is_installed_before_any_client_config() {
        super::install_crypto_provider();
        let _config = rustls::ClientConfig::builder();
        assert!(
            rustls::crypto::CryptoProvider::get_default().is_some(),
            "rustls must have a process-level provider after installation"
        );
    }

    use super::*;

    #[test]
    fn filter_serializes_as_nip01() {
        let filter = Filter::for_tag(30078, "iroh:ep:abc");
        let value = filter.to_json();
        assert_eq!(value["kinds"], json!([30078]));
        assert_eq!(value["#d"], json!(["iroh:ep:abc"]));
        assert_eq!(value["limit"], json!(1));
    }

    fn scheme_check(raw: &str) -> Result<(), RelayError> {
        let url = Url::parse(raw).map_err(|_| RelayError::InvalidUrl)?;
        validate_relay_scheme(&url)
    }

    #[test]
    fn relay_scheme_rules() {
        for good in [
            "wss://relay.example.com",
            "wss://relay.example.com:8443/",
            "ws://127.0.0.1:8080",
            "ws://localhost:8080",
        ] {
            assert!(scheme_check(good).is_ok(), "{good} should be allowed");
        }
        for bad in [
            "ws://relay.example.com",
            "http://relay.example.com",
            "wss://user:pass@relay.example.com",
            "not a url",
            "",
        ] {
            assert!(scheme_check(bad).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn relay_target_debug_does_not_expose_its_url() {
        let target = RelayTarget::new(
            Url::parse("wss://user:hunter2@relay.example/SECRET_PATH?token=SECRET").unwrap(),
        );
        let rendered = format!("{target:?}");
        assert!(!rendered.contains("relay.example"), "{rendered}");
        assert!(!rendered.contains("hunter2"), "{rendered}");
        assert!(!rendered.contains("SECRET"), "{rendered}");
    }

    const RELAY_SENTINEL: &str = "https://sentinel-relay.invalid/SECRET_RELAY_TEXT?token=abc";

    #[tokio::test]
    async fn relay_errors_never_echo_the_url_or_relay_supplied_text() {
        let relay = FakeRelay::spawn_with(Behaviour {
            reject_writes: true,
            reject_reason: Some(RELAY_SENTINEL),
            ..Default::default()
        })
        .await;
        let deadline = deadline_after(Duration::from_secs(5));
        let target = RelayTarget::new(Url::parse(&relay.url).unwrap());
        let mut client = RelayClient::connect(target, deadline).await.unwrap();
        let event = event_for(&iroh::SecretKey::from([62u8; 32]));
        let err = client
            .publish(&event, deadline)
            .await
            .expect_err("a rejecting relay must fail the publish");
        assert_eq!(err, RelayError::PublishRejected);
        let rendered = format!("{err} {err:?}");
        assert!(!rendered.contains(&relay.url), "{rendered}");
        assert!(!rendered.contains("127.0.0.1"), "{rendered}");
        assert!(!rendered.contains("SECRET_RELAY_TEXT"), "{rendered}");
        assert!(!rendered.contains("sentinel-relay.invalid"), "{rendered}");
        client.close(deadline).await;

        let relay = FakeRelay::spawn_with(Behaviour {
            query_closed_reason: Some(RELAY_SENTINEL),
            ..Default::default()
        })
        .await;
        let deadline = deadline_after(Duration::from_secs(5));
        let target = RelayTarget::new(Url::parse(&relay.url).unwrap());
        let mut client = RelayClient::connect(target, deadline).await.unwrap();
        let filter = Filter::for_tag(30078, "iroh:ep:test");
        let err = client
            .query(&filter, deadline)
            .await
            .expect_err("a closed query must fail");
        assert_eq!(err, RelayError::QueryClosed);
        let rendered = format!("{err} {err:?}");
        assert!(!rendered.contains(&relay.url), "{rendered}");
        assert!(!rendered.contains("127.0.0.1"), "{rendered}");
        assert!(!rendered.contains("SECRET_RELAY_TEXT"), "{rendered}");
        assert!(!rendered.contains("sentinel-relay.invalid"), "{rendered}");
    }

    // ------------------------------------------------------- deadline tests

    use crate::nostr::testing::{Behaviour, FakeRelay};
    use crate::nostr::{build_record_event, EndpointRecord};
    use std::time::Duration;

    fn now_secs() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn event_for(secret: &iroh::SecretKey) -> NostrEvent {
        let record = EndpointRecord::new(None, vec![], now_secs(), 600);
        build_record_event(secret, &record, now_secs())
            .expect("build")
            .0
    }

    /// A relay that accepts the query but never answers must not hold the
    /// client past its deadline. The old code started the timer only after
    /// the write, and only around the collect loop.
    ///
    /// Real time, not `start_paused`: `n0_future::time::Instant` is
    /// `std::time::Instant`, which Tokio's paused clock does not move.
    #[tokio::test]
    async fn query_gives_up_at_the_deadline_on_a_silent_relay() {
        let relay = FakeRelay::spawn_with(Behaviour {
            silent: true,
            ..Default::default()
        })
        .await;
        let deadline = deadline_after(Duration::from_millis(400));
        let mut client =
            RelayClient::connect(RelayTarget::new(Url::parse(&relay.url).unwrap()), deadline)
                .await
                .unwrap();
        let filter = Filter::for_tag(30078, "iroh:ep:test");
        let started = std::time::Instant::now();
        let err = client
            .query(&filter, deadline)
            .await
            .expect_err("silent relay must time out");
        assert_eq!(err, RelayError::QueryTimedOut);
        assert!(
            started.elapsed() < Duration::from_millis(1500),
            "query outlived its deadline: {:?}",
            started.elapsed()
        );
        client
            .close(deadline_after(Duration::from_millis(200)))
            .await;
    }

    /// A relay that reads the `EVENT` but never sends `OK` and never closes:
    /// the write used to be outside the timer, so publish could hang forever.
    #[tokio::test]
    async fn publish_gives_up_at_the_deadline_when_ok_never_arrives() {
        let relay = FakeRelay::spawn_with(Behaviour {
            silent_writes: true,
            ..Default::default()
        })
        .await;
        let deadline = deadline_after(Duration::from_millis(400));
        let mut client =
            RelayClient::connect(RelayTarget::new(Url::parse(&relay.url).unwrap()), deadline)
                .await
                .unwrap();
        let event = event_for(&iroh::SecretKey::from([61u8; 32]));
        let started = std::time::Instant::now();
        let err = client
            .publish(&event, deadline)
            .await
            .expect_err("silent write must time out");
        assert_eq!(err, RelayError::PublishTimedOut);
        assert!(
            started.elapsed() < Duration::from_millis(1500),
            "publish outlived its deadline: {:?}",
            started.elapsed()
        );
        client
            .close(deadline_after(Duration::from_millis(200)))
            .await;
    }

    /// An expired deadline drops the socket instead of trying to close it.
    #[tokio::test]
    async fn close_with_no_budget_returns_immediately() {
        let relay = FakeRelay::spawn().await;
        let client = RelayClient::connect(
            RelayTarget::new(Url::parse(&relay.url).unwrap()),
            deadline_after(Duration::from_secs(2)),
        )
        .await
        .unwrap();
        let started = std::time::Instant::now();
        client.close(Instant::now()).await;
        assert!(started.elapsed() < Duration::from_millis(200));
    }

    // ------------------------------------------------------ response bounds

    /// A single WebSocket message over the payload limit is refused by the
    /// client (the limit is per frame/message, unlike the 64 MiB default).
    #[tokio::test]
    async fn an_oversized_event_frame_is_refused_by_the_client() {
        let relay = FakeRelay::spawn_with(Behaviour {
            flood: Some((1, MAX_MESSAGE_BYTES)),
            ..Default::default()
        })
        .await;
        let deadline = deadline_after(Duration::from_secs(5));
        let mut client =
            RelayClient::connect(RelayTarget::new(Url::parse(&relay.url).unwrap()), deadline)
                .await
                .unwrap();
        let filter = Filter::for_tag(30078, "iroh:ep:test");
        let err = client
            .query(&filter, deadline)
            .await
            .expect_err("oversized frame must be refused");
        assert_eq!(err, RelayError::ReceiveFailed);
    }

    /// More events than a query will keep are refused even if each one is small.
    #[tokio::test]
    async fn a_query_refuses_more_than_the_candidate_cap() {
        let relay = FakeRelay::spawn_with(Behaviour {
            flood: Some((MAX_QUERY_EVENTS + 1, 16)),
            ..Default::default()
        })
        .await;
        let deadline = deadline_after(Duration::from_secs(5));
        let mut client =
            RelayClient::connect(RelayTarget::new(Url::parse(&relay.url).unwrap()), deadline)
                .await
                .unwrap();
        let filter = Filter::for_tag(30078, "iroh:ep:test");
        let err = client
            .query(&filter, deadline)
            .await
            .expect_err("too many events must be refused");
        assert_eq!(err, RelayError::QueryTooManyEvents);
    }

    /// Few events, each large: the total byte cap stops the query well before
    /// the payload limit would.
    #[tokio::test]
    async fn a_query_refuses_more_bytes_than_the_response_cap() {
        let relay = FakeRelay::spawn_with(Behaviour {
            flood: Some((8, 48 * 1024)),
            ..Default::default()
        })
        .await;
        let deadline = deadline_after(Duration::from_secs(5));
        let mut client =
            RelayClient::connect(RelayTarget::new(Url::parse(&relay.url).unwrap()), deadline)
                .await
                .unwrap();
        let filter = Filter::for_tag(30078, "iroh:ep:test");
        let err = client
            .query(&filter, deadline)
            .await
            .expect_err("too many bytes must be refused");
        assert_eq!(err, RelayError::ResponseTooLarge);
    }
}
