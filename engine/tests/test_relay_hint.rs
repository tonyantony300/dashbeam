//! Paired devices on different relays, with no working discovery, must still
//! find each other through the relay hints they exchange on the control link.
//! Each device is pinned to a different public relay region and given a
//! discovery server that never answers.

mod common;

use std::path::Path;
use std::time::Duration;

use common::{wait_until, MockEventEmitter};
use engine::identity_store::identity_key_path;
use engine::{Discoverability, DiscoveryModeOption, NodeService};
use iroh::endpoint::RelayMode;
use iroh::{RelayMap, RelayUrl, SecretKey};

const START_TIMEOUT: Duration = Duration::from_secs(60);
const SETTLE_DEADLINE: Duration = Duration::from_secs(90);

// No trailing dot: custom relays use OS CA trust, which rejects it on Windows.
const RELAY_A: &str = "https://use1-1.relay.n0.iroh.link";
const RELAY_B: &str = "https://euc1-1.relay.n0.iroh.link";
const RELAY_B2: &str = "https://aps1-1.relay.n0.iroh.link";

fn relay(url: &str) -> RelayUrl {
    url.parse().expect("relay url")
}

fn relay_mode(url: &RelayUrl) -> RelayMode {
    RelayMode::Custom(RelayMap::from(url.clone()))
}

/// A discovery server nobody answers on: publishes and lookups both fail.
fn dead_discovery() -> DiscoveryModeOption {
    DiscoveryModeOption::Custom {
        pkarr_relay_url: "http://127.0.0.1:9/pkarr".parse().expect("url"),
        dns_origin: None,
    }
}

fn seed_identity(data_dir: &Path) -> String {
    std::fs::create_dir_all(data_dir).expect("create data dir");
    let secret = SecretKey::generate();
    std::fs::write(identity_key_path(data_dir), secret.to_bytes()).expect("write identity.key");
    data_encoding::HEXLOWER.encode(secret.public().as_bytes())
}

/// `Discoverability::Off` keeps mDNS out of it, so relays are the only path.
async fn start_node(data_dir: &Path, relay: &RelayUrl) -> NodeService {
    engine::isolate_lan_discovery_for_tests();
    tokio::time::timeout(
        START_TIMEOUT,
        NodeService::start(
            data_dir,
            relay_mode(relay),
            dead_discovery(),
            Discoverability::Off,
            Some(MockEventEmitter::new()),
        ),
    )
    .await
    .expect("node start timed out")
    .expect("node start failed")
}

fn paired(node: &NodeService, endpoint_id: &str) -> engine::PairedDeviceInfo {
    node.list_paired()
        .expect("list_paired")
        .into_iter()
        .find(|d| d.endpoint_id.eq_ignore_ascii_case(endpoint_id))
        .expect("paired record")
}

fn same_relay(stored: Option<&str>, expected: &RelayUrl) -> bool {
    stored
        .and_then(|s| s.parse::<RelayUrl>().ok())
        .is_some_and(|url| &url == expected)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn relay_hints_keep_paired_devices_reachable_across_relays() {
    assert!(
        std::env::var_os("IROH_SECRET").is_none(),
        "IROH_SECRET overrides the seeded per-node identities; unset it first"
    );
    let (relay_a, relay_b, relay_b2) = (relay(RELAY_A), relay(RELAY_B), relay(RELAY_B2));

    let a_dir = tempfile::tempdir().expect("a dir");
    let b_dir = tempfile::tempdir().expect("b dir");
    let a_id = seed_identity(a_dir.path());
    let b_id = seed_identity(b_dir.path());
    let (a, b) = tokio::join!(
        start_node(a_dir.path(), &relay_a),
        start_node(b_dir.path(), &relay_b)
    );

    a.remember_paired_device_for_tests(&b_id)
        .await
        .expect("a remembers b");
    b.remember_paired_device_for_tests(&a_id)
        .await
        .expect("b remembers a");

    // Only A knows where to find B. B has no hint and no discovery, so it
    // cannot dial A; A reaches B through a relay that is not A's own.
    a.set_paired_relay_for_tests(&b_id, relay_b.as_str())
        .expect("seed hint");
    a.force_paired_reconnect_for_tests(&b_id).await;

    wait_until(
        "B to learn A's relay from the hint",
        SETTLE_DEADLINE,
        || same_relay(paired(&b, &a_id).relay_url.as_deref(), &relay_a),
    )
    .await;
    wait_until("both sides to be online", SETTLE_DEADLINE, || {
        paired(&a, &b_id).online && paired(&b, &a_id).online
    })
    .await;

    // What an older app sees when it receives a relay hint: a message type
    // it can't parse. Neither side's control loop may drop the session.
    let a_session = a
        .send_unknown_control_message_for_tests(&b_id)
        .await
        .expect("a sends unknown message");
    let b_session = b
        .send_unknown_control_message_for_tests(&a_id)
        .await
        .expect("b sends unknown message");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(
        a_session.close_reason().is_none(),
        "unknown message closed a's session"
    );
    assert!(
        b_session.close_reason().is_none(),
        "unknown message closed b's session"
    );
    assert!(paired(&a, &b_id).online && paired(&b, &a_id).online);
    drop((a_session, b_session));

    // B moves to another relay. A's hint for B is now stale, so only B's
    // learned hint for A can bring the link back.
    b.reconfigure_network(relay_mode(&relay_b2), dead_discovery())
        .await
        .expect("reconfigure b");

    wait_until("A to learn B's new relay", SETTLE_DEADLINE, || {
        same_relay(paired(&a, &b_id).relay_url.as_deref(), &relay_b2)
    })
    .await;
    wait_until("both sides to be online again", SETTLE_DEADLINE, || {
        paired(&a, &b_id).online && paired(&b, &a_id).online
    })
    .await;

    let _ = tokio::join!(a.shutdown(), b.shutdown());
}
