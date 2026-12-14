//! Probing a relay set for the settings UI (`verify_discovery`).
//!
//! Each relay is tested on its own: publish a throwaway record under a fresh
//! key and read it back. That is the only question a user actually cares about
//! ("will this relay carry my address?"), and it is the only way to find out —
//! NIP-11 cannot tell you whether a relay's write policy accepts kind 30078.
//!
//! One healthy relay is enough for discovery to work, so a partially failing
//! probe still succeeds, with the failures reported per relay.

use std::time::Duration;

use tracing::debug;
use url::Url;

use super::event::build_record_event;
use super::record::EndpointRecord;
use super::wire::{Filter, RelayClient};
use super::{accept_record, discovery_tag, KIND_ENDPOINT_RECORD};
use crate::discovery::{RelayProbeResult, VerifyDiscoveryResponse};

/// Probe timeout for one relay: connect, publish, acknowledge, look up.
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);

/// Probes every relay in parallel and summarizes the result.
pub async fn probe_relays(
    relays: &[Url],
    _deadline: Duration,
) -> Result<VerifyDiscoveryResponse, String> {
    if relays.is_empty() {
        return Err("Nostr discovery needs at least one relay".to_string());
    }
    let started = std::time::Instant::now();
    let mut handles = Vec::with_capacity(relays.len());
    for url in relays {
        let url = url.clone();
        handles.push(tokio::spawn(async move { probe_one(url).await }));
    }
    let mut results = Vec::with_capacity(handles.len());
    for handle in handles {
        match handle.await {
            Ok(result) => results.push(result),
            Err(err) => results.push(RelayProbeResult {
                url: String::new(),
                ok: false,
                latency_ms: 0,
                error: Some(format!("probe task failed: {err}")),
            }),
        }
    }
    if results.iter().all(|r| !r.ok) {
        let reasons = results
            .iter()
            .filter_map(|r| r.error.clone().map(|e| format!("{}: {e}", r.url)))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("No relay accepted a discovery record ({reasons})"));
    }
    Ok(VerifyDiscoveryResponse {
        url: None,
        latency_ms: started.elapsed().as_millis() as u64,
        relays: results,
    })
}

async fn probe_one(url: Url) -> RelayProbeResult {
    let started = std::time::Instant::now();
    let mut result = RelayProbeResult {
        url: url.to_string(),
        ok: false,
        latency_ms: 0,
        error: None,
    };
    match probe_on(&url).await {
        Ok(()) => {
            result.ok = true;
            result.latency_ms = started.elapsed().as_millis() as u64;
        }
        Err(err) => {
            debug!("nostr probe of {url} failed: {err:#}");
            result.error = Some(err.to_string());
            result.latency_ms = started.elapsed().as_millis() as u64;
        }
    }
    result
}

async fn probe_on(url: &Url) -> anyhow::Result<()> {
    // Throwaway key per probe: the record is never resolved by anyone else, and
    // a probe leaves nothing in the index that could be mistaken for a device.
    let secret = crate::types::probe_secret_key();
    let record = EndpointRecord::new(None, vec![], now_secs(), 300);
    let (event, body) = build_record_event(&secret, &record, now_secs())?;

    let mut client = RelayClient::connect(url.as_str(), PROBE_TIMEOUT).await?;
    client.publish(&event, PROBE_TIMEOUT).await?;
    client.close().await;

    let mut client = RelayClient::connect(url.as_str(), PROBE_TIMEOUT).await?;
    let filter = Filter::for_tag(KIND_ENDPOINT_RECORD, &discovery_tag(&secret.public()));
    let events = client.query(&filter, PROBE_TIMEOUT).await?;
    client.close().await;

    let Some(found) = events.iter().find(|e| e.id == event.id) else {
        return Err(anyhow::anyhow!(
            "the relay accepted the record but did not return it on lookup"
        ));
    };
    // Verify the whole envelope, the way a normal lookup does: a relay that keeps
    // the id and payload but rewrites created_at (or any other field) would
    // otherwise pass the probe and fail the real thing.
    found
        .verify()
        .map_err(|err| anyhow::anyhow!("the relay returned an altered event: {err:#}"))?;
    accept_record(
        &secret.public(),
        found.content.as_bytes(),
        found.record_signature().unwrap_or_default(),
        now_secs(),
    )?;
    if found.content.as_bytes() != body.as_slice() {
        return Err(anyhow::anyhow!("the relay returned a different record"));
    }
    Ok(())
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nostr::testing::FakeRelay;

    #[tokio::test]
    async fn healthy_relay_probes_ok() {
        let relay = FakeRelay::spawn().await;
        let response = probe_relays(&[Url::parse(&relay.url).unwrap()], PROBE_TIMEOUT)
            .await
            .expect("healthy relay must verify");
        assert_eq!(response.relays.len(), 1);
        assert!(response.relays[0].ok, "{:?}", response.relays);
        assert!(response.relays[0].error.is_none());
    }

    #[tokio::test]
    async fn one_bad_relay_still_succeeds() {
        let good = FakeRelay::spawn().await;
        let relays = vec![
            Url::parse("ws://127.0.0.1:1").unwrap(),
            Url::parse(&good.url).unwrap(),
        ];
        let response = probe_relays(&relays, PROBE_TIMEOUT)
            .await
            .expect("one healthy relay is enough");
        assert_eq!(response.relays.len(), 2);
        assert!(response.relays.iter().any(|r| r.ok));
        assert!(response.relays.iter().any(|r| !r.ok && r.error.is_some()));
    }

    #[tokio::test]
    async fn all_bad_relays_report_each_failure() {
        let relays = vec![
            Url::parse("ws://127.0.0.1:1").unwrap(),
            Url::parse("ws://127.0.0.1:2").unwrap(),
        ];
        let err = probe_relays(&relays, PROBE_TIMEOUT)
            .await
            .expect_err("nothing works");
        assert!(err.contains("No relay accepted"), "{err}");
    }

    #[tokio::test]
    async fn relay_that_rejects_writes_fails() {
        let relay = FakeRelay::spawn_with(super::super::testing::Behaviour {
            reject_writes: true,
            ..Default::default()
        })
        .await;
        let response = probe_relays(&[Url::parse(&relay.url).unwrap()], PROBE_TIMEOUT).await;
        assert!(response.is_err(), "a rejecting relay cannot verify");
    }

    #[tokio::test]
    async fn empty_relay_list_is_rejected() {
        assert!(probe_relays(&[], PROBE_TIMEOUT).await.is_err());
    }
}
