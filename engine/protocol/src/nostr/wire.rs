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

use anyhow::{anyhow, bail};
use n0_future::{
    split::{split, SplitSink, SplitStream},
    SinkExt, StreamExt,
};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_websockets::{ClientBuilder, Connector, MaybeTlsStream, Message, WebSocketStream};

use super::event::NostrEvent;

/// How many events a query asks a relay for.
pub const QUERY_LIMIT: usize = 1;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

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
    url: String,
    sink: SplitSink<Socket, Message>,
    stream: SplitStream<Socket>,
}

impl std::fmt::Debug for RelayClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RelayClient")
            .field("url", &self.url)
            .finish()
    }
}

impl RelayClient {
    /// Opens a connection. `wss://` only, except loopback `ws://` for tests.
    pub async fn connect(url: &str, timeout: Duration) -> anyhow::Result<Self> {
        validate_relay_scheme(url)?;
        install_crypto_provider();
        let connector = Connector::new().map_err(|e| anyhow!("tls connector: {e}"))?;
        let (socket, _response) = n0_future::time::timeout(
            timeout,
            ClientBuilder::new()
                .uri(url)?
                .connector(&connector)
                .connect(),
        )
        .await
        .map_err(|_| anyhow!("timed out connecting to {url}"))?
        .map_err(|e| anyhow!("could not connect to {url}: {e}"))?;
        let (sink, stream) = split(socket);
        Ok(Self {
            url: url.to_string(),
            sink,
            stream,
        })
    }

    /// Sends one `EVENT` and waits for the relay's `OK`.
    ///
    /// A relay that rejects the event, or never answers, is a publish failure
    /// for that relay only; callers fan out and take whatever succeeded.
    pub async fn publish(&mut self, event: &NostrEvent, timeout: Duration) -> anyhow::Result<()> {
        let id = event.id.clone();
        let message = json!(["EVENT", event]).to_string();
        self.sink
            .send(Message::text(message))
            .await
            .map_err(|e| anyhow!("send to {}: {e}", self.url))?;
        let wait = async {
            while let Some(frame) = self.stream.next().await {
                let frame = frame.map_err(|e| anyhow!("recv from {}: {e}", self.url))?;
                let Some(text) = frame.as_text() else {
                    continue;
                };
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
                            let reason = value.get(3).and_then(Value::as_str).unwrap_or("rejected");
                            bail!("{} rejected the event: {reason}", self.url);
                        }
                    }
                    Some("NOTICE") => {
                        let notice = value.get(1).and_then(Value::as_str).unwrap_or("");
                        bail!("{}: {notice}", self.url);
                    }
                    _ => {}
                }
            }
            bail!("{} closed before acknowledging the event", self.url)
        };
        n0_future::time::timeout(timeout, wait)
            .await
            .map_err(|_| anyhow!("{} did not acknowledge the event", self.url))?
    }

    /// Sends one `REQ` and collects matching events until `EOSE`.
    ///
    /// Malformed events are skipped: one bad event must not fail a lookup that
    /// another relay can answer correctly.
    pub async fn query(
        &mut self,
        filter: &Filter,
        timeout: Duration,
    ) -> anyhow::Result<Vec<NostrEvent>> {
        let sub_id = "dashbeam";
        let request = json!(["REQ", sub_id, filter.to_json()]).to_string();
        self.sink
            .send(Message::text(request))
            .await
            .map_err(|e| anyhow!("send to {}: {e}", self.url))?;

        let url = self.url.clone();
        let mut collected = Vec::new();
        let collect = async {
            // A relay that closes without EOSE has not answered.
            // Reporting success with zero records would read as "not found".
            let mut eose_seen = false;
            while let Some(frame) = self.stream.next().await {
                let frame = frame.map_err(|e| anyhow!("recv from {url}: {e}"))?;
                let Some(text) = frame.as_text() else {
                    continue;
                };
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
                            collected.push(event);
                        }
                    }
                    Some("EOSE") => {
                        if value.get(1).and_then(Value::as_str) == Some(sub_id) {
                            eose_seen = true;
                            break;
                        }
                    }
                    Some("CLOSED") | Some("NOTICE") => {
                        let reason = value.get(2).or_else(|| value.get(1));
                        bail!(
                            "{url}: {}",
                            reason.and_then(Value::as_str).unwrap_or("closed by relay")
                        );
                    }
                    _ => {}
                }
            }
            if !eose_seen {
                bail!("{url} closed the query before EOSE");
            }
            Ok(())
        };
        n0_future::time::timeout(timeout, collect)
            .await
            .map_err(|_| anyhow!("{url} did not finish the query in time"))??;

        // Best effort, then drop.
        let _ = self
            .sink
            .send(Message::text(json!(["CLOSE", sub_id]).to_string()))
            .await;
        Ok(collected)
    }

    /// Closes the socket cleanly, ignoring failures.
    pub async fn close(mut self) {
        let _ = self.sink.send(Message::close(None, "")).await;
        let _ = self.sink.flush().await;
    }

    /// The relay this client is connected to.
    pub fn url(&self) -> &str {
        &self.url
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

fn validate_relay_scheme(url: &str) -> anyhow::Result<()> {
    let parsed = url::Url::parse(url).map_err(|_| anyhow!("invalid relay url"))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("relay url must not embed credentials");
    }
    match parsed.scheme() {
        "wss" => Ok(()),
        "ws" if crate::nostr::relays::is_loopback_host(&parsed) => Ok(()),
        "ws" => bail!("relay url must be wss (plain ws only for loopback)"),
        other => bail!("relay scheme {other:?} is not allowed"),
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

    #[test]
    fn relay_scheme_rules() {
        for good in [
            "wss://relay.example.com",
            "wss://relay.example.com:8443/",
            "ws://127.0.0.1:8080",
            "ws://localhost:8080",
        ] {
            assert!(
                validate_relay_scheme(good).is_ok(),
                "{good} should be allowed"
            );
        }
        for bad in [
            "ws://relay.example.com",
            "http://relay.example.com",
            "wss://user:pass@relay.example.com",
            "not a url",
            "",
        ] {
            assert!(
                validate_relay_scheme(bad).is_err(),
                "{bad} should be rejected"
            );
        }
    }
}
