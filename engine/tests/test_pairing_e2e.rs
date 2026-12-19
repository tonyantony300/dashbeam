mod common;

use std::path::Path;
use std::time::Duration;

use common::{wait_until, MockEventEmitter};
use engine::identity_store::identity_key_path;
use engine::{Discoverability, DiscoveryModeOption, NodeService, PairingStatus};
use iroh::endpoint::RelayMode;
use iroh::SecretKey;

const START_TIMEOUT: Duration = Duration::from_secs(60);
const JOIN_DEADLINE: Duration = Duration::from_secs(90);
const SETTLE_DEADLINE: Duration = Duration::from_secs(30);

/// Pre-seed `identity.key` so each node's endpoint id is known up front.
fn seed_identity(data_dir: &Path) -> String {
    std::fs::create_dir_all(data_dir).expect("create data dir");
    let secret = SecretKey::generate();
    std::fs::write(identity_key_path(data_dir), secret.to_bytes()).expect("write identity.key");
    data_encoding::HEXLOWER.encode(secret.public().as_bytes())
}

async fn start_node(data_dir: &Path, emitter: std::sync::Arc<MockEventEmitter>) -> NodeService {
    engine::isolate_lan_discovery_for_tests();
    tokio::time::timeout(
        START_TIMEOUT,
        NodeService::start(
            data_dir,
            RelayMode::Default,
            DiscoveryModeOption::Default,
            Discoverability::default(),
            Some(emitter),
        ),
    )
    .await
    .expect("node start timed out")
    .expect("node start failed")
}

fn paired_status(node: &NodeService, endpoint_id: &str) -> Option<PairingStatus> {
    node.list_paired()
        .expect("list_paired")
        .into_iter()
        .find(|d| d.endpoint_id.eq_ignore_ascii_case(endpoint_id))
        .map(|d| d.pairing_status)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e2e_pairing_lifecycle() {
    assert!(
        std::env::var_os("IROH_SECRET").is_none(),
        "IROH_SECRET overrides the seeded per-node identities; unset it first"
    );
    let host_dir = tempfile::tempdir().expect("host dir");
    let joiner_dir = tempfile::tempdir().expect("joiner dir");
    let host_id = seed_identity(host_dir.path());
    let joiner_id = seed_identity(joiner_dir.path());
    assert_ne!(host_id, joiner_id, "nodes must not share an identity");

    let host_events = MockEventEmitter::new();
    let joiner_events = MockEventEmitter::new();
    let (host, joiner) = tokio::join!(
        start_node(host_dir.path(), host_events.clone()),
        start_node(joiner_dir.path(), joiner_events.clone())
    );
    assert_eq!(host.device_info().endpoint_id, host_id);

    // Pair while the host window is open.
    let ticket = host
        .start_pairing_host(Some(300))
        .await
        .expect("open pairing window");

    // Address discovery may lag right after the endpoints come online.
    let end = tokio::time::Instant::now() + JOIN_DEADLINE;
    loop {
        match tokio::time::timeout(Duration::from_secs(30), joiner.join_pairing(&ticket)).await {
            Ok(Ok(())) => break,
            Ok(Err(err)) => {
                assert!(
                    tokio::time::Instant::now() < end,
                    "join_pairing did not succeed within {JOIN_DEADLINE:?}: {err:#}"
                );
                eprintln!("join attempt failed, retrying: {err:#}");
            }
            Err(_) => {
                assert!(
                    tokio::time::Instant::now() < end,
                    "join_pairing did not succeed within {JOIN_DEADLINE:?}: last attempt hung"
                );
                eprintln!("join attempt timed out, retrying");
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }

    assert_eq!(
        paired_status(&joiner, &host_id),
        Some(PairingStatus::Active),
        "joiner should store the host as an active paired device"
    );
    assert!(joiner_events.has_event("device-paired"));

    // The host finishes its side of the handshake asynchronously.
    wait_until(
        "host to store the joiner as paired",
        SETTLE_DEADLINE,
        || paired_status(&host, &joiner_id) == Some(PairingStatus::Active),
    )
    .await;
    wait_until("host device-paired event", SETTLE_DEADLINE, || {
        host_events.has_event("device-paired")
    })
    .await;
    // Only the host's event says the pairing came through its host window.
    let via = |events: &MockEventEmitter| {
        events
            .events_with_name("device-paired")
            .iter()
            .filter_map(|e| e.payload.as_deref())
            .filter_map(|p| serde_json::from_str::<serde_json::Value>(p).ok())
            .map(|v| v["via"].as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    assert_eq!(via(&host_events), vec![Some("host".to_owned())]);
    assert_eq!(via(&joiner_events), vec![None]);

    // With the window closed, unknown peers must be rejected.
    host.stop_pairing_host().await;

    let stranger_dir = tempfile::tempdir().expect("stranger dir");
    let stranger_id = seed_identity(stranger_dir.path());
    let stranger = start_node(stranger_dir.path(), MockEventEmitter::new()).await;
    let denied = tokio::time::timeout(START_TIMEOUT, stranger.join_pairing(&ticket))
        .await
        .expect("stranger join attempt did not resolve");
    assert!(
        denied.is_err(),
        "join must fail for an unknown peer while the pairing window is closed"
    );
    assert_eq!(
        paired_status(&host, &stranger_id),
        None,
        "host must not store the rejected peer"
    );

    // Forget propagates to the peer.
    joiner.forget_paired(&host_id).await.expect("forget host");
    assert_eq!(
        paired_status(&joiner, &host_id),
        None,
        "forgetting removes the device locally"
    );
    wait_until(
        "host to mark the joiner unpaired-remotely",
        SETTLE_DEADLINE,
        || paired_status(&host, &joiner_id) == Some(PairingStatus::UnpairedRemotely),
    )
    .await;
    wait_until("host device-unpaired event", SETTLE_DEADLINE, || {
        host_events.has_event("device-unpaired")
    })
    .await;

    let (stranger_down, joiner_down, host_down) =
        tokio::join!(stranger.shutdown(), joiner.shutdown(), host.shutdown());
    stranger_down.expect("shutdown stranger");
    joiner_down.expect("shutdown joiner");
    host_down.expect("shutdown host");
}

/// When `Forget` never arrives, the remaining side must detect the peer's
/// "not permitted for unpaired peer" close and mark `UnpairedRemotely` —
/// otherwise it keeps the peer `Active` and flaps online every reconnect tick.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn missed_forget_still_marks_unpaired_remotely() {
    assert!(
        std::env::var_os("IROH_SECRET").is_none(),
        "IROH_SECRET overrides the seeded per-node identities; unset it first"
    );
    let host_dir = tempfile::tempdir().expect("host dir");
    let joiner_dir = tempfile::tempdir().expect("joiner dir");
    let host_id = seed_identity(host_dir.path());
    let joiner_id = seed_identity(joiner_dir.path());

    let host_events = MockEventEmitter::new();
    let joiner_events = MockEventEmitter::new();
    let (host, joiner) = tokio::join!(
        start_node(host_dir.path(), host_events.clone()),
        start_node(joiner_dir.path(), joiner_events.clone())
    );

    let ticket = host
        .start_pairing_host(Some(300))
        .await
        .expect("open pairing window");

    let end = tokio::time::Instant::now() + JOIN_DEADLINE;
    loop {
        match tokio::time::timeout(Duration::from_secs(30), joiner.join_pairing(&ticket)).await {
            Ok(Ok(())) => break,
            Ok(Err(err)) => {
                assert!(
                    tokio::time::Instant::now() < end,
                    "join_pairing did not succeed within {JOIN_DEADLINE:?}: {err:#}"
                );
            }
            Err(_) => {
                assert!(
                    tokio::time::Instant::now() < end,
                    "join_pairing did not succeed within {JOIN_DEADLINE:?}: last attempt hung"
                );
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }

    wait_until(
        "host to store the joiner as paired",
        SETTLE_DEADLINE,
        || paired_status(&host, &joiner_id) == Some(PairingStatus::Active),
    )
    .await;
    host.stop_pairing_host().await;

    // Joiner drops the host without sending Forget (missed notify).
    joiner
        .forget_paired_silently_for_tests(&host_id)
        .await
        .expect("silent forget");
    assert_eq!(paired_status(&joiner, &host_id), None);

    // Host still believes the relationship is active until it learns otherwise.
    assert_eq!(
        paired_status(&host, &joiner_id),
        Some(PairingStatus::Active),
        "precondition: host has not received Forget"
    );

    // Nudge a reconnect rather than wait out backoff; the joiner accepts the
    // dial then rejects Recognition as unpaired.
    host.force_paired_reconnect_for_tests(&joiner_id).await;

    wait_until(
        "host to mark joiner unpaired-remotely after Recognition rejection",
        SETTLE_DEADLINE,
        || paired_status(&host, &joiner_id) == Some(PairingStatus::UnpairedRemotely),
    )
    .await;
    wait_until(
        "host device-unpaired event after missed Forget",
        SETTLE_DEADLINE,
        || host_events.has_event("device-unpaired"),
    )
    .await;

    let (joiner_down, host_down) = tokio::join!(joiner.shutdown(), host.shutdown());
    joiner_down.expect("shutdown joiner");
    host_down.expect("shutdown host");
}

fn stored_relay(node: &NodeService, endpoint_id: &str) -> Option<String> {
    node.list_paired()
        .expect("list_paired")
        .into_iter()
        .find(|d| d.endpoint_id.eq_ignore_ascii_case(endpoint_id))
        .and_then(|d| d.relay_url)
}

/// Paired devices tell each other their home relay over the control link, so
/// a redial doesn't depend on both sides using the same discovery server.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn paired_devices_learn_each_others_home_relay() {
    assert!(
        std::env::var_os("IROH_SECRET").is_none(),
        "IROH_SECRET overrides the seeded per-node identities; unset it first"
    );
    let a_dir = tempfile::tempdir().expect("a dir");
    let b_dir = tempfile::tempdir().expect("b dir");
    let a_id = seed_identity(a_dir.path());
    let b_id = seed_identity(b_dir.path());

    let (a, b) = tokio::join!(
        start_node(a_dir.path(), MockEventEmitter::new()),
        start_node(b_dir.path(), MockEventEmitter::new())
    );

    // Test records are seeded with no relay hint.
    a.remember_paired_device_for_tests(&b_id)
        .await
        .expect("a remembers b");
    b.remember_paired_device_for_tests(&a_id)
        .await
        .expect("b remembers a");

    wait_until("a to learn b's home relay", JOIN_DEADLINE, || {
        stored_relay(&a, &b_id).is_some()
    })
    .await;
    wait_until("b to learn a's home relay", JOIN_DEADLINE, || {
        stored_relay(&b, &a_id).is_some()
    })
    .await;

    for url in [stored_relay(&a, &b_id), stored_relay(&b, &a_id)] {
        let url = url.expect("relay hint");
        assert!(url.starts_with("https://"), "unexpected relay hint {url}");
    }

    let _ = tokio::join!(a.shutdown(), b.shutdown());
}

fn paired_name(node: &NodeService, endpoint_id: &str) -> Option<String> {
    node.list_paired()
        .expect("list_paired")
        .into_iter()
        .find(|d| d.endpoint_id.eq_ignore_ascii_case(endpoint_id))
        .map(|d| d.display_name)
}

/// When a paired device changes its own display name, the peer receives the
/// update immediately if online, or upon reconnecting if offline — while
/// preserving any local custom nickname the user explicitly set.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn paired_devices_sync_display_name_changes() {
    assert!(
        std::env::var_os("IROH_SECRET").is_none(),
        "IROH_SECRET overrides the seeded per-node identities; unset it first"
    );
    let a_dir = tempfile::tempdir().expect("a dir");
    let b_dir = tempfile::tempdir().expect("b dir");
    let a_id = seed_identity(a_dir.path());
    let b_id = seed_identity(b_dir.path());

    let a_events = MockEventEmitter::new();
    let b_events = MockEventEmitter::new();
    let (a, b) = tokio::join!(
        start_node(a_dir.path(), a_events.clone()),
        start_node(b_dir.path(), b_events.clone())
    );
    a.set_device_display_name("Alice Initial")
        .expect("set a name");
    b.set_device_display_name("Bob Initial")
        .expect("set b name");

    a.remember_paired_device_for_tests(&b_id)
        .await
        .expect("a remembers b");
    b.remember_paired_device_for_tests(&a_id)
        .await
        .expect("b remembers a");

    // Initial names sync on connect.
    wait_until("a to learn b's initial name", JOIN_DEADLINE, || {
        paired_name(&a, &b_id).as_deref() == Some("Bob Initial")
    })
    .await;
    wait_until("b to learn a's initial name", JOIN_DEADLINE, || {
        paired_name(&b, &a_id).as_deref() == Some("Alice Initial")
    })
    .await;

    // Live rename on both sides propagates immediately.
    a.set_device_display_name("Alice Renamed")
        .expect("rename a");
    wait_until("b to reflect a's new name", SETTLE_DEADLINE, || {
        paired_name(&b, &a_id).as_deref() == Some("Alice Renamed")
    })
    .await;
    assert!(b_events.has_event("paired-device-updated"));

    b.set_device_display_name("Bob Renamed").expect("rename b");
    wait_until("a to reflect b's new name", SETTLE_DEADLINE, || {
        paired_name(&a, &b_id).as_deref() == Some("Bob Renamed")
    })
    .await;
    assert!(a_events.has_event("paired-device-updated"));

    // Local custom nickname on A must not be overwritten when B renames itself.
    a.rename_paired(&b_id, "My Custom Bob")
        .expect("locally rename b on a");
    b.set_device_display_name("Bob Self Renamed")
        .expect("rename b again");
    // Give the announcement plenty of time to arrive on A.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(
        paired_name(&a, &b_id).as_deref(),
        Some("My Custom Bob"),
        "local custom nickname should not be overwritten by remote rename"
    );

    // Offline rename: shut down B, rename A, then restart B and verify it picks
    // up A's updated name on reconnect.
    b.shutdown().await.expect("shutdown b");
    a.set_device_display_name("Alice While Offline")
        .expect("rename a while b offline");

    let b2 = start_node(b_dir.path(), MockEventEmitter::new()).await;
    wait_until(
        "restarted b to learn a's offline rename",
        JOIN_DEADLINE,
        || paired_name(&b2, &a_id).as_deref() == Some("Alice While Offline"),
    )
    .await;

    let _ = tokio::join!(a.shutdown(), b2.shutdown());
}
