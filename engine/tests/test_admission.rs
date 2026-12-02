//! Admission for unpaired peers on the control ALPN under `PairedOnly`, while
//! an invite link is live (the handshake lets strangers in; each message is
//! checked on its own).
//!
//! These bind real endpoints, so run with `--test-threads=1`.

mod common;

use std::time::Duration;

use common::{spawn_node, wait_until, TestNode};
use engine::Discoverability;
use iroh::endpoint::ConnectionError;
use protocol::ControlMessage;

const DEADLINE: Duration = Duration::from_secs(30);
/// Close code the node uses when it refuses an unpaired peer's message.
const REFUSED: u32 = 403;
/// Close code for a link request whose token is bad, expired or used.
const BAD_LINK_TOKEN: u32 = 401;
/// Mirrors `rate_limit::UNPAIRED_BURST`, which is crate-private.
const UNPAIRED_BURST: u32 = 8;

/// A host that answers only its paired devices, with an invite link live.
async fn host_with_open_link() -> (TestNode, String) {
    let host = spawn_node("host").await;
    host.set_discoverability(Discoverability::PairedOnly).await;
    let link = host.create_invite_link().await.expect("create link");
    (host, link)
}

/// Sends `msg` from `stranger` and asserts the host refuses it: the connection
/// is closed with the refusal code, not handled.
async fn assert_refused(msg: ControlMessage, host: &TestNode, stranger: &TestNode) {
    assert_closed_with(msg, host, stranger, REFUSED).await;
}

/// Sends `msg` from `stranger` and asserts the host closes the connection with `code`.
async fn assert_closed_with(msg: ControlMessage, host: &TestNode, stranger: &TestNode, code: u32) {
    let conn = stranger
        .send_control_message_for_tests(&host.endpoint_id(), &msg)
        .await
        .expect("stranger reaches the host's control ALPN");
    match tokio::time::timeout(DEADLINE, conn.closed())
        .await
        .expect("host closes the refused connection")
    {
        ConnectionError::ApplicationClosed(close) => {
            assert_eq!(close.error_code, code.into(), "closed with {code}");
        }
        other => panic!("expected the host to close with {code}, got {other:?}"),
    }
}

#[tokio::test]
async fn an_unpaired_peer_cannot_send_an_invite_under_paired_only() {
    let (host, _link) = host_with_open_link().await;
    let stranger = spawn_node("stranger").await;
    let invite = ControlMessage::Invite {
        blob_ticket: "not-a-real-ticket".to_string(),
        file_count: 1,
        total_size: 1,
        sender_name: "stranger".to_string(),
    };

    assert_refused(invite, &host, &stranger).await;
    assert!(!host.events.has_event("paired-invite-received"));
}

#[tokio::test]
async fn an_unpaired_peer_cannot_send_a_pair_request_under_paired_only() {
    let (host, _link) = host_with_open_link().await;
    let stranger = spawn_node("stranger").await;
    let request = ControlMessage::PairRequest {
        sender_name: "stranger".to_string(),
        device_type: "laptop".to_string(),
        os: "linux".to_string(),
    };

    assert_refused(request, &host, &stranger).await;
    assert!(!host.events.has_event("nearby-pair-request-received"));
}

#[tokio::test]
async fn an_unpaired_peer_cannot_probe_identity_under_paired_only() {
    let (host, _link) = host_with_open_link().await;
    let stranger = spawn_node("stranger").await;

    assert_refused(ControlMessage::WhoAreYou, &host, &stranger).await;
}

#[tokio::test]
async fn a_bad_link_token_closes_with_401() {
    let (host, _link) = host_with_open_link().await;
    let stranger = spawn_node("stranger").await;
    let request = ControlMessage::LinkPairRequest {
        token: "not-a-live-token".to_string(),
        sender_name: "stranger".to_string(),
        device_type: "laptop".to_string(),
        os: "linux".to_string(),
    };

    assert_closed_with(request, &host, &stranger, BAD_LINK_TOKEN).await;
    assert!(!host.events.has_event("nearby-pair-request-received"));
}

/// Refused messages are rejected before the limiter is charged, so a stranger
/// refused more times than the burst still has its full budget afterwards.
#[tokio::test]
async fn refused_messages_do_not_spend_the_unpaired_budget() {
    let (host, _link) = host_with_open_link().await;
    let stranger = spawn_node("stranger").await;

    for _ in 0..(UNPAIRED_BURST + 4) {
        assert_refused(ControlMessage::WhoAreYou, &host, &stranger).await;
    }

    host.set_discoverability(Discoverability::Everyone).await;
    stranger
        .open_control_connection_for_tests(&host.endpoint_id())
        .await
        .expect("a probe within the budget is answered, not rate limited");
}

/// The token is the credential: a stranger holding a live link gets through
/// even though the host is `PairedOnly`.
#[tokio::test]
async fn a_peer_with_a_live_link_token_gets_through() {
    let (host, link) = host_with_open_link().await;
    let stranger = spawn_node("stranger").await;

    assert!(stranger
        .accept_invite_link(&link)
        .await
        .expect("redeem link"));
    wait_until("host to see the link request", DEADLINE, || {
        host.events.has_event("nearby-pair-request-received")
    })
    .await;
}
