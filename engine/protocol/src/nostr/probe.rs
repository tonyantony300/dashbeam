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

use n0_future::time;
use tracing::debug;
use url::Url;

use super::event::build_record_event;
use super::record::EndpointRecord;
use super::wire::{deadline_after, Filter, RelayClient, RelayError, RelayTarget};
use super::{accept_record, discovery_tag, KIND_ENDPOINT_RECORD};
use crate::discovery::{RelayProbeFailure, RelayProbeResult, VerifyDiscoveryResponse};

/// Default budget for one probe when the caller does not supply one (tests).
/// Production passes the settings UI's 15 s budget from `discovery.rs`.
#[cfg(test)]
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);

/// Probes every relay in parallel and summarizes the result.
///
/// `budget` is the whole probe's budget, not per step and not per relay:
/// connect, publish, acknowledge, reconnect, query and cleanup on every relay
/// share one deadline. Relays that finish in time keep their result; the rest
/// are reported as timed out when the deadline passes.
pub async fn probe_relays(
    relays: &[Url],
    budget: Duration,
) -> Result<VerifyDiscoveryResponse, String> {
    if relays.is_empty() {
        return Err("Nostr discovery needs at least one relay".to_string());
    }
    let started = std::time::Instant::now();
    let deadline = deadline_after(budget);
    // Keyed by input position so a panicked or aborted worker still gets its
    // own row, in the order the URLs were passed.
    let mut workers = tokio::task::JoinSet::new();
    for (index, url) in relays.iter().enumerate() {
        let url = url.clone();
        workers.spawn(async move { (index, probe_one(url, deadline).await) });
    }

    let mut slots: Vec<Option<RelayProbeResult>> = vec![None; relays.len()];
    let mut expired = false;
    loop {
        let remaining = deadline.saturating_duration_since(time::Instant::now());
        if remaining.is_zero() {
            expired = true;
            break;
        }
        match tokio::time::timeout(remaining, workers.join_next()).await {
            Ok(Some(Ok((index, result)))) => slots[index] = Some(result),
            Ok(Some(Err(err))) => debug!("nostr probe task failed: {err}"),
            Ok(None) => break,
            Err(_) => {
                expired = true;
                break;
            }
        }
    }

    if expired {
        // Stop whatever is still in flight; relays that finished keep their
        // results, the rest are filled in below. A worker may have completed
        // between the deadline check and `abort_all()` (or just before the
        // parent resumed): its result is still in the join queue, so keep it
        // instead of discarding it with the cancellations.
        workers.abort_all();
        while let Some(joined) = workers.join_next().await {
            if let Ok((index, result)) = joined {
                slots[index] = Some(result);
            }
        }
    }

    let results: Vec<RelayProbeResult> = relays
        .iter()
        .enumerate()
        .map(|(index, _url)| {
            slots[index].take().unwrap_or(RelayProbeResult {
                ok: false,
                latency_ms: started.elapsed().as_millis() as u64,
                error: Some(RelayProbeFailure::TimedOut),
            })
        })
        .collect();

    if results.iter().all(|r| !r.ok) {
        let reasons = results
            .iter()
            .enumerate()
            .filter_map(|(index, r)| r.error.map(|code| format!("relay {}: {code}", index + 1)))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("No relay accepted a discovery record ({reasons})"));
    }
    Ok(VerifyDiscoveryResponse {
        latency_ms: started.elapsed().as_millis() as u64,
        relays: results,
    })
}

fn probe_failure_from_connect(err: RelayError) -> RelayProbeFailure {
    match err {
        RelayError::ConnectTimedOut => RelayProbeFailure::TimedOut,
        _ => RelayProbeFailure::ConnectFailed,
    }
}

fn probe_failure_from_publish(err: RelayError) -> RelayProbeFailure {
    match err {
        RelayError::PublishTimedOut => RelayProbeFailure::TimedOut,
        RelayError::PublishRejected => RelayProbeFailure::PublishRejected,
        _ => RelayProbeFailure::PublishFailed,
    }
}

fn probe_failure_from_query(err: RelayError) -> RelayProbeFailure {
    match err {
        RelayError::QueryTimedOut => RelayProbeFailure::TimedOut,
        RelayError::QueryClosed => RelayProbeFailure::QueryClosed,
        _ => RelayProbeFailure::QueryFailed,
    }
}

async fn probe_one(url: Url, deadline: time::Instant) -> RelayProbeResult {
    let started = std::time::Instant::now();
    // The wire calls already take `deadline`; this guard also covers the local
    // work between them so a relay can never report past the shared budget.
    let outcome = tokio::time::timeout(
        deadline.saturating_duration_since(time::Instant::now()),
        probe_on(url, deadline),
    )
    .await;
    let error = match outcome {
        Ok(Ok(())) => None,
        Ok(Err(failure)) => Some(failure),
        Err(_) => Some(RelayProbeFailure::TimedOut),
    };
    if let Some(failure) = error {
        // Fixed code only: the relay URL and relay-supplied text never reach
        // a log line.
        debug!("nostr probe failed: code={}", failure.code());
    }
    RelayProbeResult {
        ok: error.is_none(),
        latency_ms: started.elapsed().as_millis() as u64,
        error,
    }
}

async fn probe_on(url: Url, deadline: time::Instant) -> Result<(), RelayProbeFailure> {
    // Throwaway key per probe: the record is never resolved by anyone else, and
    // a probe leaves nothing in the index that could be mistaken for a device.
    let secret = crate::types::probe_secret_key();
    let record = EndpointRecord::new(None, vec![], now_secs(), 300);
    let (event, body) = build_record_event(&secret, &record, now_secs())
        .map_err(|_| RelayProbeFailure::InternalError)?;

    let target = RelayTarget::new(url);
    let mut client = RelayClient::connect(target.clone(), deadline)
        .await
        .map_err(probe_failure_from_connect)?;
    client
        .publish(&event, deadline)
        .await
        .map_err(probe_failure_from_publish)?;
    client.close(deadline).await;

    let mut client = RelayClient::connect(target, deadline)
        .await
        .map_err(probe_failure_from_connect)?;
    let filter = Filter::for_tag(KIND_ENDPOINT_RECORD, &discovery_tag(&secret.public()));
    let events = client
        .query(&filter, deadline)
        .await
        .map_err(probe_failure_from_query)?;
    client.close(deadline).await;

    let Some(found) = events.iter().find(|e| e.id == event.id) else {
        return Err(RelayProbeFailure::NotFound);
    };
    // Verify the whole envelope, the way a normal lookup does: a relay that keeps
    // the id and payload but rewrites created_at (or any other field) would
    // otherwise pass the probe and fail the real thing.
    found
        .verify()
        .map_err(|_| RelayProbeFailure::InvalidRecord)?;
    accept_record(
        &secret.public(),
        found.content.as_bytes(),
        found.record_signature().unwrap_or_default(),
        now_secs(),
    )
    .map_err(|_| RelayProbeFailure::InvalidRecord)?;
    if found.content.as_bytes() != body.as_slice() {
        return Err(RelayProbeFailure::InvalidRecord);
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
    use crate::discovery::RelayProbeFailure;
    use crate::nostr::testing::{Behaviour, FakeRelay, LogCapture};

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
        assert!(!response.relays[0].ok);
        assert!(response.relays[0].error.is_some());
        assert!(response.relays[1].ok, "{:?}", response.relays);
        assert!(response.relays[1].error.is_none());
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
        let relay = FakeRelay::spawn_with(Behaviour {
            reject_writes: true,
            ..Default::default()
        })
        .await;
        let response = probe_relays(&[Url::parse(&relay.url).unwrap()], PROBE_TIMEOUT).await;
        assert!(response.is_err(), "a rejecting relay cannot verify");
    }

    #[tokio::test]
    async fn rejecting_relay_is_reported_at_its_ordinal() {
        let bad = FakeRelay::spawn_with(Behaviour {
            reject_writes: true,
            ..Default::default()
        })
        .await;
        let good = FakeRelay::spawn().await;
        let relays = vec![
            Url::parse(&bad.url).unwrap(),
            Url::parse(&good.url).unwrap(),
        ];
        let response = probe_relays(&relays, PROBE_TIMEOUT)
            .await
            .expect("one healthy relay is enough");
        assert!(!response.relays[0].ok);
        assert_eq!(
            response.relays[0].error,
            Some(RelayProbeFailure::PublishRejected)
        );
        assert!(response.relays[1].ok);
        assert!(response.relays[1].error.is_none());
    }

    /// A rejecting relay's URL and free-form rejection text must never reach
    /// the response or a diagnostic log.
    #[tokio::test]
    async fn probe_response_and_logs_never_echo_urls_or_relay_text() {
        const RELAY_TEXT: &str = "https://relay-sentinel.invalid/SECRET_RELAY_TEXT?token=abc";
        let capture = LogCapture::default();
        let _guard = tracing::subscriber::set_default(capture.clone());

        let bad = FakeRelay::spawn_with(Behaviour {
            reject_writes: true,
            reject_reason: Some(RELAY_TEXT),
            ..Default::default()
        })
        .await;
        let good = FakeRelay::spawn().await;
        let bad_url = Url::parse(&bad.url).unwrap();
        let good_url = Url::parse(&good.url).unwrap();

        let response = probe_relays(&[bad_url.clone(), good_url.clone()], PROBE_TIMEOUT)
            .await
            .expect("one healthy relay is enough");
        let serialized = serde_json::to_string(&response).unwrap();
        let leaked = [
            bad.url.as_str(),
            good.url.as_str(),
            bad_url.as_str(),
            good_url.as_str(),
            "127.0.0.1",
            RELAY_TEXT,
            "SECRET_RELAY_TEXT",
            "relay-sentinel.invalid",
        ];
        for needle in leaked {
            assert!(
                !serialized.contains(needle),
                "probe response leaked {needle:?}: {serialized}"
            );
        }
        let logs = capture.events();
        assert!(
            logs.iter().any(|event| event.contains("nostr probe")),
            "the probe failure must have been logged at debug level: {logs:?}"
        );
        for event in &logs {
            for needle in leaked {
                assert!(
                    !event.contains(needle),
                    "probe log leaked {needle:?}: {event}"
                );
            }
        }

        let err = probe_relays(&[bad_url.clone()], PROBE_TIMEOUT)
            .await
            .expect_err("a rejecting relay cannot verify");
        for needle in leaked {
            assert!(
                !err.contains(needle),
                "probe error leaked {needle:?}: {err}"
            );
        }
    }

    #[tokio::test]
    async fn empty_relay_list_is_rejected() {
        assert!(probe_relays(&[], PROBE_TIMEOUT).await.is_err());
    }

    /// A silent relay must not stretch the probe past the caller's budget.
    /// The old code gave every step its own 15 s timeout.
    ///
    /// The deadline is checked with a real clock rather than paused time: the
    /// probe's wire calls take `n0_future::time::Instant`, which is
    /// `std::time::Instant` and does not follow Tokio's paused clock, so a
    /// paused-clock test would only measure the timeout wrapper.
    #[tokio::test]
    async fn a_silent_relay_does_not_outlive_the_caller_budget() {
        let silent = FakeRelay::spawn_with(super::super::testing::Behaviour {
            silent: true,
            ..Default::default()
        })
        .await;
        let started = std::time::Instant::now();
        let err = probe_relays(
            &[Url::parse(&silent.url).unwrap()],
            Duration::from_millis(400),
        )
        .await
        .expect_err("a silent relay cannot verify");
        let elapsed = started.elapsed();
        assert!(err.contains("No relay accepted"), "{err}");
        assert!(
            elapsed < Duration::from_secs(2),
            "probe outlived its 400 ms budget: {elapsed:?}"
        );
    }

    /// When the budget runs out, relays that already answered keep their
    /// result and the unfinished one is reported as timed out, in input order.
    #[tokio::test]
    async fn budget_expiry_keeps_finished_relays_and_marks_the_rest() {
        let good = FakeRelay::spawn().await;
        let silent = FakeRelay::spawn_with(Behaviour {
            silent: true,
            ..Default::default()
        })
        .await;
        let relays = vec![
            Url::parse(&silent.url).unwrap(),
            Url::parse(&good.url).unwrap(),
        ];
        let started = std::time::Instant::now();
        let response = probe_relays(&relays, Duration::from_millis(600))
            .await
            .expect("one healthy relay is enough even after the deadline");
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(3),
            "probe outlived its 600 ms budget: {elapsed:?}"
        );
        assert_eq!(response.relays.len(), 2, "order and count preserved");
        assert!(!response.relays[0].ok);
        assert_eq!(response.relays[0].error, Some(RelayProbeFailure::TimedOut));
        assert!(response.relays[1].ok, "{:?}", response.relays);
    }
}
