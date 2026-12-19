//! Unit and loopback-network tests for [`super::NostrLookup`].

use super::*;
use crate::nostr::testing::{Behaviour, FakeRelay, LogCapture};
use crate::nostr::{build_record_event, EndpointRecord, NostrKey};
use iroh::SecretKey;
use serde_json::{json, Value};

const WAIT: Duration = Duration::from_secs(10);

fn url(raw: &str) -> Url {
    Url::parse(raw).expect("test url")
}

fn lookup_for(secret: &SecretKey, relays: &[&str], direct: bool) -> NostrLookup {
    NostrLookup::new(
        relays.iter().map(|r| url(r)).collect(),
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

fn event_for(secret: &SecretKey, record: &EndpointRecord) -> NostrEvent {
    build_record_event(secret, record, now_secs())
        .expect("build")
        .0
}

async fn resolve_first(lookup: &NostrLookup, id: EndpointId) -> Option<Item> {
    let mut stream = lookup.resolve(id)?;
    match time::timeout(WAIT, stream.next()).await {
        Ok(Some(Ok(item))) => Some(item),
        _ => None,
    }
}

// ---------------------------------------------------------------- unit tests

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
    let data = data_with(Some("https://relay.example.com"), Some("192.0.2.9:4433"));

    let lookup = NostrLookup::new(vec![], secret.clone(), false);
    let record = lookup.inner.record_from(&data).expect("record");
    assert_eq!(
        record.relay_url.as_deref(),
        Some("https://relay.example.com/"),
        "iroh relay urls carry a trailing slash"
    );
    assert!(record.addrs.is_empty(), "direct addrs are opt-in");

    let lookup = NostrLookup::new(vec![], secret, true);
    let record = lookup.inner.record_from(&data).expect("record");
    assert_eq!(record.addrs, vec!["192.0.2.9:4433".to_string()]);
}

#[test]
fn empty_endpoint_data_publishes_nothing() {
    let lookup = NostrLookup::new(vec![], SecretKey::from([8u8; 32]), true);
    assert!(lookup.inner.record_from(&EndpointData::default()).is_none());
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
fn resolve_only_lookup_does_not_publish() {
    let lookup = NostrLookup::resolve_only(vec![], SecretKey::from([10u8; 32]));
    assert!(!lookup.publishes());
    let writer = NostrLookup::new(vec![], SecretKey::from([10u8; 32]), false);
    assert!(writer.publishes());
}

#[tokio::test]
async fn publish_is_ignored_by_resolve_only_lookup() {
    let relay = FakeRelay::spawn().await;
    let lookup = NostrLookup::resolve_only(vec![url(&relay.url)], SecretKey::from([11u8; 32]));
    lookup.publish(&data_with(Some("https://relay.example.com"), None));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(relay.frames().is_empty(), "{:?}", relay.frames());
    assert!(
        !lookup.publisher_started(),
        "a resolve-only lookup never publishes"
    );
}

/// A reconfigure drops the endpoint's lookup. The publisher must not be what
/// keeps the replaced one (and its old relay list and signing key) alive: the
/// worker used to hold a strong `Arc<Inner>` and republish to removed relays
/// every 30 minutes for as long as the app ran.
#[tokio::test(start_paused = true)]
async fn a_dropped_lookup_does_not_keep_its_publisher_alive() {
    let secret = SecretKey::from([45u8; 32]);
    // No relays: this exercises the worker's lifetime, not the wire.
    let lookup = lookup_for(&secret, &[], false);
    let weak = lookup.inner_weak();
    lookup.publish(&data_with(Some("https://relay.example.com"), None));
    assert!(lookup.publisher_started());

    // Let the debounce fire so the worker is parked on its next republish.
    time::sleep(PUBLISH_DEBOUNCE + Duration::from_secs(1)).await;
    assert!(weak.upgrade().is_some(), "the live lookup is still owned");

    drop(lookup);
    assert!(
        weak.upgrade().is_none(),
        "the publisher must not retain the replaced lookup"
    );
}

fn event_frames(relay: &FakeRelay) -> usize {
    relay
        .frames()
        .iter()
        .filter(|frame| frame.get(0).and_then(Value::as_str) == Some("EVENT"))
        .count()
}

fn published_addrs(relay: &FakeRelay) -> Vec<String> {
    let stored = relay.stored();
    let content: Value =
        serde_json::from_str(stored[0].event["content"].as_str().unwrap()).unwrap();
    content["addrs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().to_string())
        .collect()
}

/// Waits until `relay` has seen at least `n` `EVENT` frames.
///
/// Counts frames rather than stored events: a republish replaces the previous
/// event with the same `d` tag, so the store would still hold exactly one.
async fn wait_for_event_frames(relay: &FakeRelay, n: usize, within: Duration) -> bool {
    time::timeout(within, async {
        while event_frames(relay) < n {
            time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .is_ok()
}

/// The end-to-end lifetime: after a reconfigure the replaced worker must stop
/// signing, however long the app stays up. Its next tick is 30 minutes out, so
/// the interval is compressed here — otherwise this could not be tested at all.
///
/// Paused time, like the ownership test: a real clock would have to outrun the
/// host's two-second thread sleeps, which a test cannot rely on.
#[tokio::test(start_paused = true)]
async fn a_replaced_publisher_stops_republishing_to_its_old_relays() {
    const EVERY: Duration = Duration::from_millis(100);
    let secret = SecretKey::from([46u8; 32]);
    let old_relay = FakeRelay::spawn().await;
    let new_relay = FakeRelay::spawn().await;

    let old = lookup_for(&secret, &[&old_relay.url], false).with_republish_interval(EVERY);
    old.publish(&data_with(Some("https://relay.example.com"), None));
    assert!(old_relay.wait_for_events(1, WAIT).await, "first publish");

    // A discovery reconfigure: the endpoint's lookup is replaced.
    drop(old);

    let new = lookup_for(&secret, &[&new_relay.url], false).with_republish_interval(EVERY);
    new.publish(&data_with(Some("https://relay.example.com"), None));
    assert!(
        new_relay.wait_for_events(1, WAIT).await,
        "replacement publish"
    );

    // Prove the compressed interval is actually in force: the live worker
    // republishes. Then the replaced worker's own tick has just passed by the
    // time it would have fired, so quiet on the old relay means stopped.
    assert!(
        wait_for_event_frames(&new_relay, 3, WAIT).await,
        "the live publisher must keep republishing"
    );
    assert_eq!(
        event_frames(&old_relay),
        1,
        "the replaced publisher must not republish to the relays it no longer owns"
    );
}

// --------------------------------------------------------- network tests

/// A resolve runs on its own task. That task used to carry a clone of the
/// lookup, whose `Drop` closed the shared shutdown — so a lookup that answered
/// one question could no longer publish for the device it still belongs to.
#[tokio::test]
async fn a_completed_resolve_does_not_stop_the_publisher() {
    let relay = FakeRelay::spawn().await;
    let peer = SecretKey::from([91u8; 32]);
    relay.inject_raw(
        serde_json::to_value(event_for(
            &peer,
            &EndpointRecord::new(
                Some("https://peer.example.com".into()),
                vec![],
                now_secs(),
                600,
            ),
        ))
        .unwrap(),
    );

    let secret = SecretKey::from([92u8; 32]);
    let lookup = lookup_for(&secret, &[&relay.url], false);
    let inner = lookup.inner.clone();

    assert!(
        resolve_first(&lookup, peer.public()).await.is_some(),
        "the record must resolve"
    );
    assert!(
        !inner.shutdown.is_closed(),
        "a finished resolve must not close the lookup's shutdown"
    );

    lookup.publish(&data_with(Some("https://relay.example.com"), None));
    assert!(
        relay.wait_for_events(1, WAIT).await,
        "the lookup must still publish after a resolve: {:?}",
        relay.frames()
    );
}

/// The abandoned form: dropping the resolve stream aborts the task, and that
/// abort drops whatever it held. It must not reach the publisher either.
#[tokio::test]
async fn an_abandoned_resolve_does_not_stop_the_publisher() {
    let relay = FakeRelay::spawn().await;
    let secret = SecretKey::from([94u8; 32]);
    let lookup = lookup_for(&secret, &[&relay.url], false);
    let inner = lookup.inner.clone();

    // Drop the stream at once: nothing has been answered, so the task is
    // aborted while it is still connecting.
    drop(lookup.resolve(SecretKey::from([95u8; 32]).public()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        !inner.shutdown.is_closed(),
        "an abandoned resolve must not close the lookup's shutdown"
    );

    lookup.publish(&data_with(Some("https://relay.example.com"), None));
    assert!(
        relay.wait_for_events(1, WAIT).await,
        "the lookup must still publish after an abandoned resolve: {:?}",
        relay.frames()
    );
}

/// The other half of the ownership split: a resolve still in flight when the
/// lookup is dropped must not keep it — or its publisher — alive.
#[tokio::test]
async fn an_in_flight_resolve_does_not_keep_the_lookup_alive() {
    let relay = FakeRelay::spawn_with(Behaviour {
        stall_handshake: true,
        ..Default::default()
    })
    .await;
    let lookup = lookup_for(&SecretKey::from([96u8; 32]), &[&relay.url], false);
    let weak = lookup.inner_weak();

    // The resolve task is parked in the relay handshake, holding only the
    // resolve state.
    let stream = lookup.resolve(SecretKey::from([97u8; 32]).public());
    tokio::time::sleep(Duration::from_millis(100)).await;

    drop(lookup);
    assert!(
        weak.upgrade().is_none(),
        "an in-flight resolve must not retain the dropped lookup"
    );
    drop(stream);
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
    let content: Value = serde_json::from_str(event["content"].as_str().unwrap()).unwrap();
    assert!(content.get("addrs").is_none(), "{content}");
    assert!(content.get("relay_url").is_some(), "{content}");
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

    let reader = lookup_for(
        &SecretKey::from([78u8; 32]),
        &["ws://127.0.0.1:1", &relay.url],
        false,
    );
    let item = resolve_first(&reader, secret.public())
        .await
        .expect("resolved");
    assert_eq!(item.endpoint_id(), secret.public());
}

#[tokio::test]
async fn fresher_record_wins_across_relays() {
    let secret = SecretKey::from([34u8; 32]);
    let now = now_secs();

    let stale = FakeRelay::spawn().await;
    let fresh = FakeRelay::spawn().await;
    let stale_record = EndpointRecord::new(None, vec!["192.0.2.1:1111".to_string()], now, 600);
    stale.inject_raw(serde_json::to_value(event_for(&secret, &stale_record)).unwrap());
    let fresh_record = EndpointRecord::new(None, vec!["192.0.2.2:2222".to_string()], now + 10, 600);
    fresh.inject_raw(serde_json::to_value(event_for(&secret, &fresh_record)).unwrap());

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
}

#[tokio::test]
async fn wrong_record_signature_is_ignored() {
    let secret = SecretKey::from([35u8; 32]);
    let relay = FakeRelay::spawn().await;
    let record = EndpointRecord::new(None, vec!["192.0.2.9:4433".to_string()], now_secs(), 600);

    // A well-formed event addressed to this endpoint whose record signature
    // belongs to another device: only the payload signature is wrong.
    //
    // The `d` tag must be *ours*, or the relay filters the event out and the
    // resolver never reaches signature validation — the test would then pass
    // even with endpoint verification deleted.
    let other = SecretKey::from([90u8; 32]);
    let (other_event, _) = build_record_event(&other, &record, now_secs()).unwrap();
    let key = NostrKey::derive_discovery(&secret.to_bytes()).unwrap();
    let forged = NostrEvent::record(
        &key,
        &discovery_tag(&secret.public()),
        other_event.record_signature().unwrap(),
        &other_event.content,
        other_event.created_at,
        other_event.expiration().unwrap(),
        now_secs(),
    )
    .unwrap();
    relay.inject_raw(serde_json::to_value(&forged).unwrap());

    let reader = lookup_for(&SecretKey::from([91u8; 32]), &[&relay.url], true);
    assert!(
        resolve_first(&reader, secret.public()).await.is_none(),
        "a record signed by another device must be rejected"
    );

    relay.clear_stored();
    relay.inject_raw(serde_json::to_value(event_for(&secret, &record)).unwrap());
    // A fresh reader: the first one cached its (correctly empty) result.
    let reader = lookup_for(&SecretKey::from([94u8; 32]), &[&relay.url], true);
    assert!(
        resolve_first(&reader, secret.public()).await.is_some(),
        "the valid record must resolve"
    );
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

    let reader = lookup_for(&SecretKey::from([92u8; 32]), &[&bad.url, &good.url], false);
    assert!(resolve_first(&reader, secret.public()).await.is_some());
}

/// Dropping the stream must close the relay connection it opened, not leave a
/// worker on a silent relay holding its socket until its own timeout.
#[tokio::test]
async fn dropping_the_stream_closes_the_relay_connection() {
    let relay = FakeRelay::spawn_with(Behaviour {
        silent: true,
        ..Default::default()
    })
    .await;
    let reader = lookup_for(&SecretKey::from([39u8; 32]), &[&relay.url], false);
    let id = SecretKey::from([40u8; 32]).public();
    let stream = reader.resolve(id).expect("stream");

    // Prove the worker really reached the relay before the drop: a `REQ` frame
    // is the relay's acknowledgement that a connection was live.
    let deadline = time::Instant::now() + WAIT;
    while !relay.frames().iter().any(|frame| frame[0] == "REQ") {
        assert!(
            time::Instant::now() < deadline,
            "the lookup never sent a REQ"
        );
        time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(relay.live_connections(), 1);

    drop(stream);
    // The ordinary query timeout is 6 s; a cancelled worker must beat it by a
    // wide margin.
    assert!(
        relay.wait_for_no_connections(Duration::from_secs(2)).await,
        "dropping the stream must close the relay connection"
    );

    // And the lookup still works afterwards: a miss is not cached.
    assert!(resolve_first(&reader, id).await.is_none());
}

#[tokio::test]
async fn direct_addresses_are_published_only_when_asked() {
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

/// A burst must reach the relays as exactly one `EVENT`. Counts frames rather
/// than stored events, which a republish replaces in place.
///
/// Paused clock: `tokio::time::sleep` follows it, so all four publishes land
/// inside the debounce window before the timer can fire.
#[tokio::test(start_paused = true)]
async fn burst_of_address_changes_publishes_once() {
    let relay = FakeRelay::spawn().await;
    let secret = SecretKey::from([43u8; 32]);
    let lookup = lookup_for(&secret, &[&relay.url], false);
    for ip in ["192.0.2.1:1", "192.0.2.2:2", "192.0.2.3:3"] {
        lookup.publish(&data_with(Some("https://relay.example.com"), Some(ip)));
    }

    // A late change before the first publish: it must join the same publish,
    // whichever address the last frame carries.
    lookup.publish(&data_with(
        Some("https://relay.example.com"),
        Some("192.0.2.4:4"),
    ));
    assert!(
        wait_for_event_frames(&relay, 1, WAIT).await,
        "first publish"
    );
    // Twice the debounce, so any second publish it could have scheduled has
    // had its turn.
    time::sleep(PUBLISH_DEBOUNCE * 2).await;
    assert_eq!(
        event_frames(&relay),
        1,
        "the burst must collapse into one publish: {:?}",
        relay.frames()
    );
}

/// A change that arrives while the publisher is already sleeping through the
/// debounce window joins that publish instead of scheduling a second one.
///
/// The change lands *inside* the sleep: the publisher is parked on the debounce
/// timer, so `notify_one()` leaves a permit in the `Notify` while the publisher
/// cannot act on it. That wake-up has to be treated as part of the snapshot
/// this publish took; otherwise the next iteration sees the stale permit and
/// publishes the same change again two seconds later.
#[tokio::test(start_paused = true)]
async fn a_change_during_the_debounce_joins_the_same_publish() {
    let relay = FakeRelay::spawn().await;
    let secret = SecretKey::from([53u8; 32]);
    // Direct addresses on, so the two values differ in the published body.
    let lookup = lookup_for(&secret, &[&relay.url], true);
    lookup.publish(&data_with(
        Some("https://relay.example.com"),
        Some("192.0.2.1:1"),
    ));

    // Step 1: the publisher wakes on the first change and starts the debounce.
    time::sleep(Duration::from_millis(100)).await;
    // Step 2: let it get into the debounce sleep, then change the address. The
    // publisher is parked on the timer, so this is a notification it has not
    // consumed yet.
    time::sleep(PUBLISH_DEBOUNCE / 4).await;
    lookup.publish(&data_with(
        Some("https://relay.example.com"),
        Some("192.0.2.2:2"),
    ));
    tokio::task::yield_now().await;

    assert!(
        wait_for_event_frames(&relay, 1, WAIT).await,
        "first publish"
    );
    time::sleep(PUBLISH_DEBOUNCE * 2).await;
    assert_eq!(
        lookup.publish_attempts(),
        1,
        "a change inside the debounce must not start a second fan-out"
    );
    assert_eq!(
        event_frames(&relay),
        1,
        "a change inside the debounce must not buy a second publish: {:?}",
        relay.frames()
    );
    assert_eq!(
        published_addrs(&relay),
        vec!["192.0.2.2:2".to_string()],
        "the single publish must carry the value from inside the debounce"
    );
}

/// A genuine change after the debounced publish must still reach the relays.
/// Only the stale wake-up from the previous snapshot is ignored.
#[tokio::test(start_paused = true)]
async fn a_change_after_a_publish_starts_another_publish() {
    let relay = FakeRelay::spawn().await;
    let secret = SecretKey::from([54u8; 32]);
    let lookup = lookup_for(&secret, &[&relay.url], true);
    lookup.publish(&data_with(
        Some("https://relay.example.com"),
        Some("192.0.2.1:1"),
    ));
    assert!(
        wait_for_event_frames(&relay, 1, WAIT).await,
        "first publish"
    );

    lookup.publish(&data_with(
        Some("https://relay.example.com"),
        Some("192.0.2.3:3"),
    ));
    assert!(
        wait_for_event_frames(&relay, 2, WAIT).await,
        "a change after the first publish must buy a second publish"
    );
    time::sleep(PUBLISH_DEBOUNCE * 2).await;
    assert_eq!(
        lookup.publish_attempts(),
        2,
        "the later change must be published exactly once"
    );
    assert_eq!(event_frames(&relay), 2, "{:?}", relay.frames());
    assert_eq!(
        published_addrs(&relay),
        vec!["192.0.2.3:3".to_string()],
        "the second publish must carry the newer value"
    );
}

/// A relay holding an older usable record and a newer addressless one must
/// still yield the usable record: both are valid events, and the addressless
/// one used to win the per-relay `ts` ranking and then be dropped.
#[tokio::test]
async fn an_addressless_newer_record_does_not_hide_the_usable_one_on_same_relay() {
    let secret = SecretKey::from([48u8; 32]);
    let relay = FakeRelay::spawn().await;
    let now = now_secs();
    let usable = EndpointRecord::new(None, vec!["192.0.2.7:1111".to_string()], now, 600);
    let addressless = EndpointRecord::new(None, vec![], now + 10, 600);
    relay.inject_raw(serde_json::to_value(event_for(&secret, &usable)).unwrap());
    relay.inject_raw(serde_json::to_value(event_for(&secret, &addressless)).unwrap());

    let reader = lookup_for(&SecretKey::from([49u8; 32]), &[&relay.url], true);
    let item = resolve_first(&reader, secret.public())
        .await
        .expect("the usable record must resolve");
    let addrs: Vec<String> = item.ip_addrs().map(|a| a.to_string()).collect();
    assert_eq!(addrs, vec!["192.0.2.7:1111".to_string()]);
}

/// A fan-out still connecting when the lookup is dropped must not deliver the
/// event afterwards. The weak publisher loop alone would not stop it: the
/// relay task used to be spawned untied and send once its connect returned.
///
/// The test keeps its own strong handle on `Inner`, so it can mimic the
/// reconfigure's teardown window: the lookup is gone, but `Inner` (and so the
/// fan-out) is not yet dropped. It is only dropped once the fan-out has left
/// its connect and is waiting on the relay, and even then the event must not
/// be sent.
#[tokio::test]
async fn a_pending_publish_does_not_send_to_its_relay_after_the_lookup_is_dropped() {
    let relay = FakeRelay::spawn_with(Behaviour {
        silent_writes: true,
        ..Default::default()
    })
    .await;
    let secret = SecretKey::from([50u8; 32]);
    let owner = lookup_for(&secret, &[&relay.url], false);
    let inner = owner.inner.clone();
    let lookup = NostrLookup::from_inner(&inner);
    lookup.publish(&data_with(Some("https://relay.example.com"), None));

    // The fan-out connects and sends EVENT; the relay swallows it without an
    // `OK`, so the task sits waiting. That is the moment a reconfigure would
    // find it.
    let deadline = time::Instant::now() + WAIT;
    while event_frames(&relay) == 0 {
        assert!(
            time::Instant::now() < deadline,
            "the publish never reached the relay"
        );
        time::sleep(Duration::from_millis(10)).await;
    }

    // Reconfigure: the endpoint's lookup is dropped while the fan-out is still
    // waiting. The fan-out must be told, even though the publisher loop's own
    // `Weak` upgrade would still succeed here.
    drop(lookup);
    time::sleep(Duration::from_millis(300)).await;
    assert!(
        inner.shutdown.is_closed(),
        "dropping the lookup must cancel its in-flight fan-out"
    );
    assert_eq!(
        event_frames(&relay),
        1,
        "nothing may be published after the drop: {:?}",
        relay.frames()
    );

    // And with `Inner` gone as well, the publisher loop cannot start another
    // fan-out.
    drop(owner);
    drop(inner);
    time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        event_frames(&relay),
        1,
        "no publish may follow the lookup's drop: {:?}",
        relay.frames()
    );
}

#[tokio::test]
async fn resolve_uses_the_cache_on_repeat_lookups() {
    let relay = FakeRelay::spawn().await;
    let secret = SecretKey::from([44u8; 32]);
    let record = EndpointRecord::new(
        Some("https://relay.example.com".into()),
        vec![],
        now_secs(),
        600,
    );
    relay.inject_raw(serde_json::to_value(event_for(&secret, &record)).unwrap());

    let reader = lookup_for(&SecretKey::from([93u8; 32]), &[&relay.url], false);
    assert!(resolve_first(&reader, secret.public()).await.is_some());
    let first = relay.frames().len();
    assert!(resolve_first(&reader, secret.public()).await.is_some());
    assert_eq!(
        relay.frames().len(),
        first,
        "the second lookup must not open a new round of relays"
    );
}

/// Runtime publish and resolve failures log only fixed codes, never the relay
/// URL or free-form text supplied by the relay.
#[tokio::test]
async fn runtime_publish_and_resolve_logs_never_echo_urls_or_relay_text() {
    const RELAY_TEXT: &str = "https://relay-sentinel.invalid/SECRET_RELAY_TEXT?token=abc";
    let capture = LogCapture::default();
    let _guard = tracing::subscriber::set_default(capture.clone());

    let rejecting = FakeRelay::spawn_with(Behaviour {
        reject_writes: true,
        reject_reason: Some(RELAY_TEXT),
        ..Default::default()
    })
    .await;
    let closing = FakeRelay::spawn_with(Behaviour {
        query_closed_reason: Some(RELAY_TEXT),
        ..Default::default()
    })
    .await;

    let secret = SecretKey::from([44u8; 32]);
    let writer = lookup_for(&secret, &[&rejecting.url], false);
    writer.publish(&data_with(Some("https://relay.example.com"), None));
    let deadline = time::Instant::now() + WAIT;
    while !capture
        .events()
        .iter()
        .any(|event| event.contains("nostr publish"))
    {
        assert!(
            time::Instant::now() < deadline,
            "the rejected publish was never logged: {:?}",
            capture.events()
        );
        time::sleep(Duration::from_millis(25)).await;
    }

    let reader = lookup_for(&SecretKey::from([45u8; 32]), &[&closing.url], false);
    let id = SecretKey::from([46u8; 32]).public();
    assert!(resolve_first(&reader, id).await.is_none());
    let logs = capture.events();
    assert!(
        logs.iter().any(|event| event.contains("nostr resolve")),
        "the failed query was never logged: {logs:?}"
    );
    let leaked = [
        rejecting.url.as_str(),
        closing.url.as_str(),
        "127.0.0.1",
        RELAY_TEXT,
        "SECRET_RELAY_TEXT",
        "relay-sentinel.invalid",
    ];
    for event in &logs {
        for needle in leaked {
            assert!(
                !event.contains(needle),
                "runtime log leaked {needle:?}: {event}"
            );
        }
    }
}
