//! Tests that talk to real Nostr relays.
//!
//! Ignored by default: they need the public internet, and CI should not depend
//! on three third-party relays staying up. Run them by hand before a release or
//! when changing the wire format:
//!
//! ```text
//! cargo test -p sendme-protocol --lib live_relays -- --ignored --nocapture
//! ```
//!
//! What they establish that no loopback test can: the default relays actually
//! accept and return kind 30078 events. NIP-11 cannot answer that — a write
//! policy is server-side and unpublished — so only a real publish settles it.
//!
//! Each probe generates a throwaway key and publishes a record with no relay
//! URL and no addresses: version, timestamps, expiry. Nothing identifying is
//! sent, and the event expires on its own.

use std::time::Duration;

use super::lookup::NostrLookup;
use super::wire::{deadline_after, Filter, RelayClient, RelayTarget};
use super::{accept_record, build_record_event, discovery_tag, EndpointRecord};
use crate::nostr::KIND_ENDPOINT_RECORD;

const LIVE_TIMEOUT: Duration = Duration::from_secs(20);

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn default_urls() -> Vec<url::Url> {
    crate::nostr::parse_relays(&crate::nostr::default_relays()).expect("defaults parse")
}

/// Every default relay must accept a probe publish and return it on lookup.
#[tokio::test]
#[ignore = "needs the public internet"]
async fn live_relays_accept_and_return_a_record() {
    for url in default_urls() {
        let secret = crate::types::probe_secret_key();
        let record = EndpointRecord::new(None, vec![], now_secs(), 300);
        let (event, body) = build_record_event(&secret, &record, now_secs()).expect("build");

        let deadline = deadline_after(LIVE_TIMEOUT);
        let mut client = RelayClient::connect(RelayTarget::new(url.clone()), deadline)
            .await
            .unwrap_or_else(|err| panic!("{url}: connect failed: {err:#}"));
        if let Err(err) = client.publish(&event, deadline).await {
            panic!("{url}: publish rejected: {err:#}");
        }
        client.close(deadline).await;

        let deadline = deadline_after(LIVE_TIMEOUT);
        let mut client = RelayClient::connect(RelayTarget::new(url.clone()), deadline)
            .await
            .unwrap_or_else(|err| panic!("{url}: reconnect failed: {err:#}"));
        let filter = Filter::for_tag(KIND_ENDPOINT_RECORD, &discovery_tag(&secret.public()));
        let events = client
            .query(&filter, deadline)
            .await
            .unwrap_or_else(|err| panic!("{url}: lookup failed: {err:#}"));
        client.close(deadline).await;

        let found = events
            .iter()
            .find(|candidate| candidate.id == event.id)
            .unwrap_or_else(|| panic!("{url}: accepted the record but did not return it"));
        let accepted = accept_record(
            &secret.public(),
            found.content.as_bytes(),
            found.record_signature().unwrap_or_default(),
            now_secs(),
        )
        .unwrap_or_else(|err| panic!("{url}: returned record did not verify: {err:#}"));
        assert_eq!(
            accepted.relay_url, None,
            "{url}: relay altered the record content"
        );
        assert_eq!(found.content.as_bytes(), body.as_slice());
    }
}

/// Two independent endpoints, both in Nostr mode, find each other through the
/// default relays with nothing but an endpoint id.
#[tokio::test]
#[ignore = "needs the public internet"]
async fn live_relays_carry_one_endpoint_to_another() {
    use iroh::address_lookup::AddressLookup;
    use iroh::SecretKey;

    let relays = default_urls();
    let alice = SecretKey::generate();
    let publisher = NostrLookup::new(relays.clone(), alice.clone(), false);

    // A relay URL is all a real device publishes; use a plausible iroh relay.
    let mut data = iroh::address_lookup::EndpointData::default();
    data.add_relay_url("https://use1-1.relay.n0.iroh.link./".parse().unwrap());
    publisher.publish(&data);

    // The publish is fire-and-forget and real relays need a moment to index.
    // A fresh resolver per attempt also sidesteps the 60s result cache.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    let mut resolved = None;
    while tokio::time::Instant::now() < deadline {
        let resolver = NostrLookup::resolve_only(relays.clone(), SecretKey::generate());
        let mut stream = resolver.resolve(alice.public()).expect("resolve stream");
        if let Ok(Some(Ok(item))) = tokio::time::timeout(
            Duration::from_secs(15),
            n0_future::StreamExt::next(&mut stream),
        )
        .await
        {
            resolved = Some(item);
            break;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }

    let item = resolved.expect("a live relay should carry the record within 30s");
    assert_eq!(item.endpoint_id(), alice.public());
    assert_eq!(
        item.relay_urls().next().map(|u| u.to_string()),
        Some("https://use1-1.relay.n0.iroh.link./".to_string())
    );
}
