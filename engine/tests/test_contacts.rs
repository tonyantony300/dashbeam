//! Contact features E2E: own-device relationship, invite links, refusal.
//!
//! These bind real endpoints, so run with `--test-threads=1`.

mod common;

use common::{spawn_node, spawn_paired_nodes, wait_until, TestNode};
use engine::{AddedVia, PairedDeviceInfo, PairingStatus, Relationship};
use std::time::Duration;

const DEADLINE: Duration = Duration::from_secs(30);

fn record(node: &TestNode, endpoint_id: &str) -> Option<PairedDeviceInfo> {
    node.list_paired()
        .expect("list_paired")
        .into_iter()
        .find(|d| d.endpoint_id.eq_ignore_ascii_case(endpoint_id))
}

/// A fresh in-person pairing is a contact; marking it as one of our own
/// devices sticks.
#[tokio::test]
async fn a_paired_device_can_be_marked_as_one_of_my_own() {
    let (host, joiner) = spawn_paired_nodes().await;
    let host_id = host.endpoint_id();

    let stored = record(&joiner, &host_id).expect("paired record");
    assert_eq!(stored.relationship, Relationship::Contact);
    assert_eq!(stored.added_via, AddedVia::InPerson);

    joiner
        .set_paired_relationship(&host_id, Relationship::Mine)
        .await
        .expect("mark mine");
    assert_eq!(
        record(&joiner, &host_id).unwrap().relationship,
        Relationship::Mine
    );
}

/// A link is redeemed once, needs the host's confirm, and both sides record
/// the pairing as made by link.
#[tokio::test]
async fn an_invite_link_pairs_both_sides_once_the_host_accepts() {
    let alice = spawn_node("alice").await;
    let bob = spawn_node("bob").await;
    let alice_id = alice.endpoint_id();
    let bob_id = bob.endpoint_id();

    let link = alice.create_invite_link().await.expect("create link");
    assert!(bob.accept_invite_link(&link).await.expect("redeem link"));

    wait_until("alice to see bob's link request", DEADLINE, || {
        alice
            .events
            .events_with_name("nearby-pair-request-received")
            .iter()
            .any(|e| {
                e.payload
                    .as_deref()
                    .is_some_and(|p| p.contains("\"via\":\"link\""))
            })
    })
    .await;
    assert!(
        record(&alice, &bob_id).is_none(),
        "nothing is stored before the confirm"
    );

    alice.accept_nearby_invite(&bob_id).await.expect("accept");
    wait_until("bob to record alice as paired", DEADLINE, || {
        record(&bob, &alice_id).is_some()
    })
    .await;
    assert_eq!(record(&alice, &bob_id).unwrap().added_via, AddedVia::Link);
    assert_eq!(record(&bob, &alice_id).unwrap().added_via, AddedVia::Link);
    assert_eq!(record(&bob, &alice_id).unwrap().display_name, "alice");

    // One-time: a third device can't reuse it, and is told so.
    let carol = spawn_node("carol").await;
    let err = carol
        .accept_invite_link(&link)
        .await
        .expect_err("a spent link is refused");
    assert_eq!(
        err.to_string(),
        "This invite link has expired or was already used"
    );
    let requests = alice
        .events
        .events_with_name("nearby-pair-request-received");
    assert_eq!(
        requests.len(),
        1,
        "a used link must not raise a second request"
    );
}

/// A contact that removed us gets the neutral refusal, not a generic failure.
#[tokio::test]
async fn sending_to_a_contact_that_removed_us_is_refused_neutrally() {
    let (host, joiner) = spawn_paired_nodes().await;
    let host_id = host.endpoint_id();
    let joiner_id = joiner.endpoint_id();
    wait_until("joiner to see the host online", DEADLINE, || {
        record(&joiner, &host_id).is_some_and(|d| d.online)
    })
    .await;

    host.forget_paired(&joiner_id).await.expect("forget");
    wait_until("joiner to learn it was removed", DEADLINE, || {
        record(&joiner, &host_id)
            .is_some_and(|d| d.pairing_status == PairingStatus::UnpairedRemotely)
    })
    .await;

    let err = joiner
        .invite_paired_device(&host_id, "ticket", 1, 1)
        .await
        .expect_err("send must be refused");
    assert_eq!(
        err.to_string(),
        "Not delivered: alice isn't accepting files from this device."
    );
}
