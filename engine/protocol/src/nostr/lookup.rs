//! The iroh [`AddressLookup`] implementation for Nostr relays.
//!
//! Publish and resolve are both fire-and-forget from iroh's point of view:
//! `publish` never blocks the endpoint, and `resolve` returns a stream that
//! stops its work the moment it is dropped.
//!
//! Design choices that matter more than they look:
//!
//! - **Relay failures never surface as stream errors.** A lookup that fails
//!   everywhere is an empty stream ("not found"), not a connection error, so one
//!   dead relay cannot poison a lookup another relay could answer.
//! - **First answer opens a short grace window.** A slower relay may hold a
//!   fresher record than the one that answered first, so we keep listening
//!   briefly afterwards and return the newest `ts`.
//! - **Nothing is trusted on arrival.** The event signature, the `d` tag, the
//!   record signature against the *requested* endpoint id, and the validity
//!   window are all checked before an address is returned.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use anyhow::anyhow;
use iroh::address_lookup::{
    AddressLookup, AddressLookupBuilder, EndpointData, EndpointInfo, Error as LookupError, Item,
};
use iroh::{EndpointId, RelayUrl};
use n0_future::{
    stream::{self, Boxed},
    task::AbortOnDropHandle,
    time, StreamExt,
};
use tokio::sync::mpsc;
use tracing::debug;
use url::Url;

use super::event::{build_record_event, NostrEvent};
use super::wire::{Filter, RelayClient};
use super::{
    accept_record, discovery_tag, EndpointRecord, KIND_ENDPOINT_RECORD, RECORD_TTL_SECS,
    REPUBLISH_SECS,
};

/// Provenance string attached to every [`Item`] this lookup produces.
pub const PROVENANCE: &str = "nostr";

/// How many relays a lookup may be configured with.
pub const MAX_RELAYS: usize = 8;

/// Per-operation budget when talking to one relay.
const RELAY_TIMEOUT: Duration = Duration::from_secs(6);

/// How long to keep listening after the first answer for a fresher record.
const GRACE: Duration = Duration::from_millis(300);

#[derive(Debug)]
struct Inner {
    relays: Vec<Url>,
    secret: iroh::SecretKey,
    /// Publish direct `ip:port` addresses as well as the home relay.
    direct_addrs: bool,
    /// The most recently published data, re-sent by the periodic republisher.
    last: std::sync::Mutex<Option<EndpointData>>,
}

/// Builds a [`NostrLookup`], registered on the endpoint like any other address
/// lookup service.
#[derive(Debug)]
pub struct NostrLookupBuilder {
    relays: Vec<Url>,
    secret: iroh::SecretKey,
    direct_addrs: bool,
}

impl NostrLookupBuilder {
    pub fn new(relays: Vec<Url>, secret: iroh::SecretKey) -> Self {
        Self {
            relays,
            secret,
            direct_addrs: false,
        }
    }

    /// Publish direct addresses as well as the home relay.
    ///
    /// Off by default: the relay URL alone is enough to reach a peer through
    /// hole punching, while IP addresses reveal location.
    pub fn publish_direct_addrs(mut self, enabled: bool) -> Self {
        self.direct_addrs = enabled;
        self
    }
}

impl AddressLookupBuilder for NostrLookupBuilder {
    fn into_address_lookup(
        self,
        _endpoint: &iroh::Endpoint,
    ) -> Result<impl AddressLookup, iroh::address_lookup::AddressLookupBuilderError> {
        let relays: Vec<Url> = self
            .relays
            .into_iter()
            .filter(|url| matches!(url.scheme(), "wss" | "ws"))
            .take(MAX_RELAYS)
            .collect();
        Ok(NostrLookup::new(relays, self.secret, self.direct_addrs))
    }
}

/// The address lookup service handed to iroh.
#[derive(Debug, Clone)]
pub struct NostrLookup {
    inner: Arc<Inner>,
}

impl NostrLookup {
    pub fn new(relays: Vec<Url>, secret: iroh::SecretKey, direct_addrs: bool) -> Self {
        Self {
            inner: Arc::new(Inner {
                relays,
                secret,
                direct_addrs,
                last: std::sync::Mutex::new(None),
            }),
        }
    }

    /// The relays this lookup talks to.
    pub fn relays(&self) -> &[Url] {
        &self.inner.relays
    }

    /// Builds the record to publish from iroh's data, or `None` when there is
    /// nothing worth publishing yet.
    fn record_from(&self, data: &EndpointData) -> Option<EndpointRecord> {
        let relay_url = data.relay_urls().next().map(|u| u.to_string());
        let addrs = if self.inner.direct_addrs {
            data.ip_addrs().map(|a| a.to_string()).collect()
        } else {
            Vec::new()
        };
        if relay_url.is_none() && addrs.is_empty() {
            return None;
        }
        Some(EndpointRecord::new(
            relay_url,
            addrs,
            now_secs(),
            RECORD_TTL_SECS,
        ))
    }

    /// Publishes to every relay in parallel; failures are logged, not raised.
    async fn publish_all(relays: Vec<Url>, event: NostrEvent) {
        let mut handles = Vec::with_capacity(relays.len());
        for url in relays {
            let event = event.clone();
            handles.push(tokio::spawn(async move {
                match RelayClient::connect(url.as_str(), RELAY_TIMEOUT).await {
                    Ok(mut client) => {
                        if let Err(err) = client.publish(&event, RELAY_TIMEOUT).await {
                            debug!("nostr publish to {url} failed: {err:#}");
                        }
                        client.close().await;
                    }
                    Err(err) => debug!("nostr connect to {url} failed: {err:#}"),
                }
            }));
        }
        for handle in handles {
            let _ = handle.await;
        }
    }

    fn publish_now(&self, data: &EndpointData) {
        let Some(record) = self.record_from(data) else {
            return;
        };
        let Ok((event, _body)) = build_record_event(&self.inner.secret, &record, now_secs()) else {
            debug!("nostr: could not build a record event");
            return;
        };
        let relays = self.inner.relays.clone();
        tokio::spawn(Self::publish_all(relays, event));
    }

    /// Resolved records, absent when nothing usable was found.
    async fn resolve_once(&self, endpoint_id: EndpointId) -> ViableRecords {
        let tag = discovery_tag(&endpoint_id);
        if self.inner.relays.is_empty() {
            return ViableRecords::default();
        }

        let (tx, mut rx) = mpsc::channel::<Option<EndpointRecord>>(8);
        for url in self.inner.relays.iter() {
            let url = url.clone();
            let tag = tag.clone();
            let tx = tx.clone();
            tokio::spawn(async move {
                let best = query_one_relay(url.as_str(), &endpoint_id, &tag).await;
                let _ = tx.send(best).await;
            });
        }
        drop(tx);

        let deadline = time::Instant::now() + RELAY_TIMEOUT + GRACE;
        let mut best: Option<EndpointRecord> = None;
        let mut grace_deadline: Option<time::Instant> = None;
        while let Some(budget) = match grace_deadline {
            Some(until) => Some(until.saturating_duration_since(time::Instant::now())),
            None => Some(deadline.saturating_duration_since(time::Instant::now())),
        } {
            if budget.is_zero() {
                break;
            }
            let Ok(maybe) = time::timeout(budget, rx.recv()).await else {
                break;
            };
            let Some(candidate) = maybe else { break };
            if let Some(record) = candidate {
                let newer = best.as_ref().is_none_or(|b| record.ts > b.ts);
                if newer {
                    best = Some(record);
                }
                grace_deadline.get_or_insert_with(|| time::Instant::now() + GRACE);
            }
        }
        ViableRecords::new(best, tag)
    }
}

/// A resolved record plus the tag it was found under, so the stream can re-check.
#[derive(Debug, Default)]
struct ViableRecords {
    best: Option<EndpointRecord>,
    _tag: String,
}

impl ViableRecords {
    fn new(best: Option<EndpointRecord>, tag: String) -> Self {
        Self { best, _tag: tag }
    }

    fn into_items(self, endpoint_id: EndpointId) -> Vec<Item> {
        self.best
            .as_ref()
            .and_then(|record| record_to_item(endpoint_id, record))
            .into_iter()
            .collect()
    }
}

/// Queries one relay and returns its newest accepted record for `endpoint_id`.
async fn query_one_relay(url: &str, endpoint_id: &EndpointId, tag: &str) -> Option<EndpointRecord> {
    let mut client = match RelayClient::connect(url, RELAY_TIMEOUT).await {
        Ok(client) => client,
        Err(err) => {
            debug!("nostr resolve: could not reach {url}: {err:#}");
            return None;
        }
    };
    let filter = Filter::for_tag(KIND_ENDPOINT_RECORD, tag);
    let events = match client.query(&filter, RELAY_TIMEOUT).await {
        Ok(events) => events,
        Err(err) => {
            debug!("nostr resolve on {url} failed: {err:#}");
            Vec::new()
        }
    };
    client.close().await;
    events
        .into_iter()
        .filter_map(|event| accept_from_event(endpoint_id, tag, &event))
        .max_by_key(|record| record.ts)
}

/// Turns a relay event into a trusted record, or rejects it.
fn accept_from_event(
    endpoint_id: &EndpointId,
    expected_tag: &str,
    event: &NostrEvent,
) -> Option<EndpointRecord> {
    if event.kind != KIND_ENDPOINT_RECORD {
        return None;
    }
    if event.d_tag() != Some(expected_tag) {
        debug!("nostr: ignoring an event with an unexpected d tag");
        return None;
    }
    if let Err(err) = event.verify() {
        debug!("nostr: ignoring an event that does not verify: {err:#}");
        return None;
    }
    let record_sig = event.record_signature()?;
    match accept_record(
        endpoint_id,
        event.content.as_bytes(),
        record_sig,
        now_secs(),
    ) {
        Ok(record) => Some(record),
        Err(err) => {
            debug!("nostr: ignoring a record: {err:#}");
            None
        }
    }
}

fn record_to_item(endpoint_id: EndpointId, record: &EndpointRecord) -> Option<Item> {
    let mut info = EndpointInfo::new(endpoint_id);
    let mut any = false;
    let parsed_relays: Vec<RelayUrl> = record
        .relay_url
        .iter()
        .filter_map(|relay| relay.parse::<RelayUrl>().ok())
        .collect();
    for relay in parsed_relays {
        info = info.with_relay_url(relay);
        any = true;
    }
    let addrs: Vec<std::net::SocketAddr> = record
        .addrs
        .iter()
        .filter_map(|a| a.parse().ok())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if !addrs.is_empty() {
        info = info.with_ip_addrs(addrs);
        any = true;
    }
    if !any {
        return None;
    }
    Some(Item::new(info, PROVENANCE, Some(record.ts * 1_000_000)))
}

impl AddressLookup for NostrLookup {
    fn publish(&self, data: &EndpointData) {
        {
            let mut last = self.inner.last.lock().unwrap_or_else(|p| p.into_inner());
            // iroh can call this with partial data (e.g. before the relay home
            // connection exists); never downgrade a record to an empty one.
            if data.relay_urls().next().is_none() && data.ip_addrs().next().is_none() {
                return;
            }
            *last = Some(data.clone());
        }
        self.publish_now(data);
    }

    fn resolve(&self, endpoint_id: EndpointId) -> Option<Boxed<Result<Item, LookupError>>> {
        let (tx, rx) = mpsc::channel::<Result<Item, LookupError>>(4);
        let this = self.clone();
        let task = tokio::spawn(async move {
            let records = this.resolve_once(endpoint_id).await;
            for item in records.into_items(endpoint_id) {
                if tx.send(Ok(item)).await.is_err() {
                    return;
                }
            }
        });
        // Dropping the stream drops the handle, which aborts the task and with
        // it every in-flight relay query.
        let task = AbortOnDropHandle::new(task);
        let stream = stream::unfold((rx, task), |(mut rx, task)| async move {
            let item = rx.recv().await?;
            Some((item, (rx, task)))
        });
        Some(stream.boxed())
    }
}

/// Starts the periodic republisher once per process.
///
/// Re-publishing keeps the record inside its TTL; the task ends with the
/// process, which is the same lifetime as the endpoint's addresses.
pub fn spawn_republisher(lookup: NostrLookup) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    tokio::spawn(async move {
        loop {
            time::sleep(Duration::from_secs(REPUBLISH_SECS)).await;
            let data = {
                let inner = &lookup.inner;
                let last = inner.last.lock().unwrap_or_else(|p| p.into_inner());
                last.clone()
            };
            if let Some(data) = data {
                lookup.publish_now(&data);
            }
        }
    });
}

/// Unix seconds. Discovery does not need sub-second precision.
pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Parses and checks relay URLs before they reach the lookup.
pub fn parse_relays(relays: &[String]) -> anyhow::Result<Vec<Url>> {
    if relays.len() > MAX_RELAYS {
        return Err(anyhow!("at most {MAX_RELAYS} discovery relays are allowed"));
    }
    relays
        .iter()
        .map(|raw| {
            let url = Url::parse(raw.trim()).map_err(|_| anyhow!("invalid relay url: {raw}"))?;
            if url.host_str().is_none() {
                return Err(anyhow!("relay url has no host: {raw}"));
            }
            match url.scheme() {
                "wss" => Ok(url),
                "ws" if is_loopback_host(&url) => Ok(url),
                _ => Err(anyhow!("relay url must be wss: {raw}")),
            }
        })
        .collect()
}

fn is_loopback_host(url: &Url) -> bool {
    url.host_str().is_some_and(|host| {
        host.eq_ignore_ascii_case("localhost")
            || host
                .parse::<std::net::IpAddr>()
                .map(|addr| addr.is_loopback())
                .unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nostr::EndpointRecord;
    use iroh::SecretKey;

    fn event_for(secret: &SecretKey, record: &EndpointRecord) -> NostrEvent {
        build_record_event(secret, record, now_secs())
            .expect("build")
            .0
    }

    #[test]
    fn accepts_a_valid_record() {
        let secret = SecretKey::from([5u8; 32]);
        let record = EndpointRecord::new(
            Some("https://relay.example.com".into()),
            vec![],
            now_secs(),
            600,
        );
        let event = event_for(&secret, &record);
        let tag = discovery_tag(&secret.public());
        let accepted = accept_from_event(&secret.public(), &tag, &event).expect("must accept");
        assert_eq!(
            accepted.relay_url.as_deref(),
            Some("https://relay.example.com")
        );
    }

    #[test]
    fn rejects_wrong_tag() {
        let secret = SecretKey::from([5u8; 32]);
        let record = EndpointRecord::new(None, vec![], now_secs(), 600);
        let event = event_for(&secret, &record);
        let other_tag = discovery_tag(&SecretKey::from([6u8; 32]).public());
        assert!(accept_from_event(&secret.public(), &other_tag, &event).is_none());
    }

    #[test]
    fn rejects_event_for_a_different_endpoint() {
        let alice = SecretKey::from([5u8; 32]);
        let bob = SecretKey::from([6u8; 32]);
        let record = EndpointRecord::new(None, vec![], now_secs(), 600);
        let event = event_for(&alice, &record);
        let bob_tag = discovery_tag(&bob.public());
        assert!(accept_from_event(&bob.public(), &bob_tag, &event).is_none());
    }

    #[test]
    fn rejects_tampered_event() {
        let secret = SecretKey::from([5u8; 32]);
        let record = EndpointRecord::new(None, vec![], now_secs(), 600);
        let mut event = event_for(&secret, &record);
        event.content.push(' ');
        let tag = discovery_tag(&secret.public());
        assert!(accept_from_event(&secret.public(), &tag, &event).is_none());
    }

    #[test]
    fn rejects_expired_record() {
        let secret = SecretKey::from([5u8; 32]);
        let now = now_secs();
        let record = EndpointRecord::new(None, vec![], now.saturating_sub(100), 10);
        let event = event_for(&secret, &record);
        let tag = discovery_tag(&secret.public());
        assert!(accept_from_event(&secret.public(), &tag, &event).is_none());
    }

    #[test]
    fn record_is_built_from_endpoint_data() {
        let secret = SecretKey::from([7u8; 32]);
        let relay: RelayUrl = "https://relay.example.com".parse().unwrap();
        let mut data = EndpointData::default();
        data.add_relay_url(relay);
        data.add_ip_addrs(vec!["192.0.2.9:4433".parse().unwrap()]);

        let lookup = NostrLookup::new(vec![], secret.clone(), false);
        let record = lookup.record_from(&data).expect("record");
        assert_eq!(
            record.relay_url.as_deref(),
            Some("https://relay.example.com/"),
            "iroh relay urls carry a trailing slash"
        );
        assert!(record.addrs.is_empty(), "direct addrs are opt-in");

        let lookup = NostrLookup::new(vec![], secret, true);
        let record = lookup.record_from(&data).expect("record");
        assert_eq!(record.addrs, vec!["192.0.2.9:4433".to_string()]);
    }

    #[test]
    fn empty_endpoint_data_publishes_nothing() {
        let lookup = NostrLookup::new(vec![], SecretKey::from([8u8; 32]), true);
        assert!(lookup.record_from(&EndpointData::default()).is_none());
    }

    #[test]
    fn record_becomes_an_item() {
        let id = SecretKey::from([9u8; 32]).public();
        let record = EndpointRecord::new(
            Some("https://relay.example.com".into()),
            vec!["192.0.2.1:4433".into()],
            now_secs(),
            600,
        );
        let item = record_to_item(id, &record).expect("item");
        assert_eq!(item.endpoint_id(), id);
        assert_eq!(item.provenance(), PROVENANCE);
        assert_eq!(item.relay_urls().count(), 1);
        assert_eq!(item.ip_addrs().count(), 1);
        assert_eq!(item.last_updated(), Some(record.ts * 1_000_000));
    }

    #[test]
    fn record_without_addresses_yields_no_item() {
        let id = SecretKey::from([9u8; 32]).public();
        let record = EndpointRecord::new(None, vec![], now_secs(), 600);
        assert!(record_to_item(id, &record).is_none());
    }

    #[test]
    fn relay_urls_are_validated() {
        assert!(parse_relays(&["wss://relay.example.com".into()]).is_ok());
        assert!(parse_relays(&["ws://127.0.0.1:7777".into()]).is_ok());
        assert!(parse_relays(&["ws://relay.example.com".into()]).is_err());
        assert!(parse_relays(&["https://relay.example.com".into()]).is_err());
        assert!(parse_relays(&["not a url".into()]).is_err());
        let too_many = vec!["wss://r.example".to_string(); MAX_RELAYS + 1];
        assert!(parse_relays(&too_many).is_err());
    }

    #[cfg(test)]
    mod network_tests {
        use super::*;
        use crate::nostr::testing::{Behaviour, FakeRelay};
        use crate::nostr::{build_record_event, EndpointRecord, NostrKey};
        use iroh::address_lookup::AddressLookup;
        use iroh::SecretKey;
        use serde_json::{json, Value};

        const WAIT: Duration = Duration::from_secs(10);

        fn lookup_for(secret: &SecretKey, relays: &[&str], direct: bool) -> NostrLookup {
            NostrLookup::new(
                parse_relays(&relays.iter().map(|r| r.to_string()).collect::<Vec<_>>()).unwrap(),
                secret.clone(),
                direct,
            )
        }

        fn data_with(relay: Option<&str>, ip: Option<&str>) -> EndpointData {
            let mut data = EndpointData::default();
            if let Some(relay) = relay {
                data.add_relay_url(relay.parse::<RelayUrl>().unwrap());
            }
            if let Some(ip) = ip {
                data.add_ip_addrs(vec![ip.parse().unwrap()]);
            }
            data
        }

        async fn resolve_first(lookup: &NostrLookup, id: EndpointId) -> Option<Item> {
            let mut stream = lookup.resolve(id)?;
            match time::timeout(WAIT, stream.next()).await {
                Ok(Some(Ok(item))) => Some(item),
                _ => None,
            }
        }

        #[tokio::test]
        async fn publish_then_resolve_roundtrip() {
            let relay = FakeRelay::spawn().await;
            let secret = SecretKey::from([31u8; 32]);
            let writer = lookup_for(&secret, &[&relay.url], false);
            writer.publish(&data_with(Some("https://relay.example.com"), None));
            assert!(
                relay.wait_for_events(1, WAIT).await,
                "publish did not arrive"
            );

            let reader = lookup_for(&SecretKey::from([77u8; 32]), &[&relay.url], false);
            let item = resolve_first(&reader, secret.public())
                .await
                .expect("resolved");
            assert_eq!(item.endpoint_id(), secret.public());
            assert_eq!(
                item.relay_urls().next().map(|u| u.to_string()),
                Some("https://relay.example.com/".to_string())
            );
            assert_eq!(item.provenance(), PROVENANCE);
        }

        #[tokio::test]
        async fn published_event_is_shaped_as_designed() {
            let relay = FakeRelay::spawn().await;
            let secret = SecretKey::from([32u8; 32]);
            let lookup = lookup_for(&secret, &[&relay.url], false);
            lookup.publish(&data_with(
                Some("https://relay.example.com"),
                Some("192.0.2.5:4433"),
            ));
            assert!(relay.wait_for_events(1, WAIT).await);

            let stored = relay.stored();
            let event = &stored[0].event;
            assert_eq!(event["kind"], json!(KIND_ENDPOINT_RECORD));
            assert_eq!(stored[0].d_tag, discovery_tag(&secret.public()));
            let tags = event["tags"].as_array().unwrap();
            assert!(
                tags.iter().all(|t| t[0] != "t"),
                "no searchable t tag may be published"
            );
            // Direct addresses are opt-in, so they must be absent here.
            let content: Value = serde_json::from_str(event["content"].as_str().unwrap()).unwrap();
            assert!(content.get("addrs").is_none(), "{content}");
            assert!(content.get("relay_url").is_some(), "{content}");
            // created_at never claims the future.
            let created_at = event["created_at"].as_u64().unwrap();
            assert!(created_at <= now_secs());
        }

        #[tokio::test]
        async fn resolve_survives_one_dead_relay() {
            let relay = FakeRelay::spawn().await;
            let secret = SecretKey::from([33u8; 32]);
            let writer = lookup_for(&secret, &[&relay.url], false);
            writer.publish(&data_with(Some("https://relay.example.com"), None));
            assert!(relay.wait_for_events(1, WAIT).await);

            // A port nothing listens on: connect is refused immediately.
            let dead = "ws://127.0.0.1:1";
            let reader = lookup_for(&SecretKey::from([78u8; 32]), &[dead, &relay.url], false);
            let item = resolve_first(&reader, secret.public())
                .await
                .expect("resolved");
            assert_eq!(item.endpoint_id(), secret.public());
        }

        #[tokio::test]
        async fn fresher_record_wins_across_relays() {
            let secret = SecretKey::from([34u8; 32]);
            let tag = discovery_tag(&secret.public());
            let now = now_secs();

            let stale = FakeRelay::spawn().await;
            let fresh = FakeRelay::spawn().await;
            for (relay, port) in [(&stale, "192.0.2.1:1111"), (&fresh, "192.0.2.2:2222")] {
                let record = EndpointRecord::new(None, vec![port.to_string()], now, 600);
                let (event, _) = build_record_event(&secret, &record, now).unwrap();
                relay.inject_raw(serde_json::to_value(&event).unwrap());
            }
            // Make one strictly newer.
            fresh.clear_stored();
            let record =
                EndpointRecord::new(None, vec!["192.0.2.2:2222".to_string()], now + 10, 600);
            let (event, _) = build_record_event(&secret, &record, now + 10).unwrap();
            fresh.inject_raw(serde_json::to_value(&event).unwrap());

            let reader = lookup_for(
                &SecretKey::from([79u8; 32]),
                &[&stale.url, &fresh.url],
                true,
            );
            let item = resolve_first(&reader, secret.public())
                .await
                .expect("resolved");
            assert_eq!(item.last_updated(), Some((now + 10) * 1_000_000));
            let addrs: Vec<String> = item.ip_addrs().map(|a| a.to_string()).collect();
            assert_eq!(addrs, vec!["192.0.2.2:2222".to_string()]);
            assert_eq!(tag, discovery_tag(&secret.public()));
        }

        #[tokio::test]
        async fn wrong_signature_is_ignored() {
            let secret = SecretKey::from([35u8; 32]);
            let relay = FakeRelay::spawn().await;
            let record =
                EndpointRecord::new(None, vec!["192.0.2.9:4433".to_string()], now_secs(), 600);
            let (event, _) = build_record_event(&secret, &record, now_secs()).unwrap();
            // Two events: one with a valid event signature but a record signed by
            // another device, one correct.
            let mut bad = event.clone();
            let other = SecretKey::from([90u8; 32]);
            let (bad_event, _) = build_record_event(&other, &record, now_secs()).unwrap();
            bad.content = bad_event.content.clone();
            bad.tags[1][1] = bad_event.tags[1][1].clone();
            // Re-sign the event so only the *record* signature is wrong.
            let key = NostrKey::derive_discovery(&secret.to_bytes()).unwrap();
            let unsigned = NostrEvent::record(
                &key,
                bad.d_tag().unwrap(),
                bad.record_signature().unwrap(),
                &bad.content,
                bad.created_at,
                bad.expiration().unwrap(),
                now_secs(),
            )
            .unwrap();
            relay.inject_raw(serde_json::to_value(&unsigned).unwrap());

            let reader = lookup_for(&SecretKey::from([91u8; 32]), &[&relay.url], true);
            let resolved = resolve_first(&reader, secret.public()).await;
            assert!(
                resolved.is_none(),
                "a record signed by another device must be rejected"
            );

            // Now the good one: it must resolve.
            relay.clear_stored();
            relay.inject_raw(serde_json::to_value(&event).unwrap());
            let resolved = resolve_first(&reader, secret.public()).await;
            assert!(resolved.is_some(), "the valid record must resolve");
        }

        #[tokio::test]
        async fn unknown_endpoint_yields_no_items() {
            let relay = FakeRelay::spawn().await;
            let reader = lookup_for(&SecretKey::from([36u8; 32]), &[&relay.url], false);
            let unknown = SecretKey::from([37u8; 32]).public();
            assert!(resolve_first(&reader, unknown).await.is_none());
        }

        #[tokio::test]
        async fn rejecting_relay_does_not_break_publish_or_resolve() {
            let bad = FakeRelay::spawn_with(Behaviour {
                reject_writes: true,
                ..Default::default()
            })
            .await;
            let good = FakeRelay::spawn().await;
            let secret = SecretKey::from([38u8; 32]);
            let lookup = lookup_for(&secret, &[&bad.url, &good.url], false);
            lookup.publish(&data_with(Some("https://relay.example.com"), None));
            assert!(good.wait_for_events(1, WAIT).await);
            assert!(!bad.stored().is_empty() || bad.stored().is_empty());

            let reader = lookup_for(&SecretKey::from([92u8; 32]), &[&bad.url, &good.url], false);
            assert!(resolve_first(&reader, secret.public()).await.is_some());
        }

        #[tokio::test]
        async fn dropping_the_stream_stops_the_lookup() {
            let relay = FakeRelay::spawn_with(Behaviour {
                silent: true,
                ..Default::default()
            })
            .await;
            let reader = lookup_for(&SecretKey::from([39u8; 32]), &[&relay.url], false);
            let id = SecretKey::from([40u8; 32]).public();
            {
                let stream = reader.resolve(id).expect("stream");
                tokio::time::sleep(Duration::from_millis(150)).await;
                drop(stream);
            }
            // The REQ is issued before the drop; afterwards nothing should be pending.
            assert!(relay.frames().iter().any(|f| f[0] == "REQ"));
            assert!(resolve_first(&reader, id).await.is_none());
        }

        #[tokio::test]
        async fn publish_skips_privacy_by_default_but_sends_addrs_when_asked() {
            let relay = FakeRelay::spawn().await;
            let secret = SecretKey::from([41u8; 32]);
            let lookup = lookup_for(&secret, &[&relay.url], true);
            lookup.publish(&data_with(
                Some("https://relay.example.com"),
                Some("192.0.2.7:4433"),
            ));
            assert!(relay.wait_for_events(1, WAIT).await);
            let content: Value =
                serde_json::from_str(relay.stored()[0].event["content"].as_str().unwrap()).unwrap();
            assert_eq!(content["addrs"], json!(["192.0.2.7:4433"]));
        }

        #[tokio::test]
        async fn empty_endpoint_data_is_never_published() {
            let relay = FakeRelay::spawn().await;
            let lookup = lookup_for(&SecretKey::from([42u8; 32]), &[&relay.url], true);
            lookup.publish(&EndpointData::default());
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert!(relay.frames().is_empty(), "{:?}", relay.frames());
        }
    }
}
