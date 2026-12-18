//! Outbound paired sends between two `AgentService`s. Binds real endpoints:
//! run with `--test-threads=1`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use agent::approver::DenyAll;
use agent::config::AgentConfig;
use agent::registry::{Direction, TransferKind, TransferRecord, TransferStatus};
use agent::service::{AgentOptions, AgentService};

const DEADLINE: Duration = Duration::from_secs(90);

struct Pair {
    a: Arc<AgentService>,
    b: Arc<AgentService>,
    _dirs: (tempfile::TempDir, tempfile::TempDir),
}

impl Pair {
    fn a_id(&self) -> String {
        self.a.identity().endpoint_id
    }

    fn b_id(&self) -> String {
        self.b.identity().endpoint_id
    }

    async fn shutdown(self) {
        self.a.shutdown().await.unwrap();
        self.b.shutdown().await.unwrap();
    }
}

fn named(name: &str, invite_timeout_secs: u64) -> AgentConfig {
    AgentConfig {
        name: Some(name.to_string()),
        invite_timeout_secs,
        ..AgentConfig::default()
    }
}

async fn start_agent(dir: &Path, config: AgentConfig) -> Arc<AgentService> {
    engine::isolate_lan_discovery_for_tests();
    AgentService::start(AgentOptions {
        data_dir: dir.to_path_buf(),
        config,
        allow_agent_pairing: false,
        discoverable_override: false,
        approver: Arc::new(DenyAll),
    })
    .await
    .expect("agent start")
}

/// A ("Alpha") and B ("Bravo") paired through the pre-authorized path;
/// `b_trusts_a` makes B auto-accept A's invites.
async fn paired(a_cfg: AgentConfig, b_cfg: AgentConfig, b_trusts_a: bool) -> Pair {
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let a = start_agent(da.path(), a_cfg).await;
    let b = start_agent(db.path(), b_cfg).await;
    let (a_id, b_id) = (a.identity().endpoint_id, b.identity().endpoint_id);
    a.node()
        .set_authorized_peers(vec![b_id.clone()])
        .await
        .unwrap();
    b.node()
        .set_authorized_peers(vec![a_id.clone()])
        .await
        .unwrap();

    let ticket = b.node().pairing_ticket().unwrap();
    let end = tokio::time::Instant::now() + DEADLINE;
    loop {
        match tokio::time::timeout(Duration::from_secs(30), a.node().join_pairing(&ticket)).await {
            Ok(Ok(())) => break,
            other => assert!(
                tokio::time::Instant::now() < end,
                "join_pairing never succeeded: {other:?}"
            ),
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    wait_for("both sides to store the pairing", || {
        knows(&a, &b_id) && knows(&b, &a_id)
    })
    .await;
    if b_trusts_a {
        b.node().trust_paired(&a_id, true).unwrap();
    }
    Pair {
        a,
        b,
        _dirs: (da, db),
    }
}

fn knows(svc: &AgentService, id: &str) -> bool {
    svc.list_devices()
        .unwrap()
        .iter()
        .any(|d| d.endpoint_id == id)
}

async fn wait_for(what: &str, check: impl Fn() -> bool) {
    let end = tokio::time::Instant::now() + DEADLINE;
    while !check() {
        assert!(tokio::time::Instant::now() < end, "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

async fn wait_terminal(svc: &AgentService, id: &str, timeout: Duration) -> TransferRecord {
    let (rec, running) = svc.registry().wait_terminal(id, timeout).await.unwrap();
    assert!(!running, "transfer still running: {rec:?}");
    rec
}

fn status(svc: &AgentService, id: &str) -> TransferStatus {
    svc.registry().get(id).unwrap().status
}

fn write(dir: &Path, name: &str, contents: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, contents).unwrap();
    path
}

fn inbound(svc: &AgentService) -> Vec<TransferRecord> {
    svc.registry().list(None, Some(Direction::Inbound))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn trusted_send_is_delivered() {
    let p = paired(named("Alpha", 600), named("Bravo", 600), true).await;
    let src = tempfile::tempdir().unwrap();
    write(src.path(), "hello.txt", b"hello bravo");

    // Relative path: resolved against the caller's cwd.
    let rec =
        p.a.send_to_device(
            "bravo",
            vec![PathBuf::from("hello.txt")],
            src.path().to_path_buf(),
        )
        .await
        .unwrap();
    assert_eq!(rec.status, TransferStatus::Starting, "{rec:?}");
    assert_eq!(rec.direction, Direction::Outbound);
    assert_eq!(rec.kind, TransferKind::Paired);
    assert_eq!(rec.file_names, vec!["hello.txt".to_string()]);
    assert_eq!(rec.total_bytes, 11);
    let peer = rec.peer.clone().unwrap();
    assert_eq!(peer.endpoint_id.as_deref(), Some(p.b_id().as_str()));
    assert_eq!(peer.name.as_deref(), Some("Bravo"));

    let done = wait_terminal(&p.a, &rec.id, DEADLINE).await;
    assert_eq!(done.status, TransferStatus::Delivered, "{done:?}");
    assert_eq!(done.bytes_done, 11);
    assert!(done.error.is_none());

    wait_for("B to record the receive", || {
        inbound(&p.b).iter().any(|r| r.status.is_terminal())
    })
    .await;
    let got = inbound(&p.b);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].status, TransferStatus::Received, "{got:?}");
    let saved =
        p.b.config()
            .receive_dir(p.b.data_dir())
            .join("Alpha")
            .join("hello.txt");
    assert_eq!(std::fs::read(saved).unwrap(), b"hello bravo");

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_right_after_fast_delivery_reports_delivered() {
    let p = paired(named("Alpha", 600), named("Bravo", 600), true).await;
    let src = tempfile::tempdir().unwrap();
    let file = write(src.path(), "tiny.txt", b"tiny");

    let rec =
        p.a.send_to_device("bravo", vec![file], src.path().to_path_buf())
            .await
            .unwrap();
    // Cancel the moment the receiver has the file, inside the 500 ms poll.
    let end = tokio::time::Instant::now() + DEADLINE;
    while !inbound(&p.b)
        .iter()
        .any(|r| r.status == TransferStatus::Received)
    {
        assert!(tokio::time::Instant::now() < end, "B never received");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let done = p.a.cancel_transfer(&rec.id).await.unwrap();
    assert_eq!(done.status, TransferStatus::Delivered, "{done:?}");

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn untrusted_send_declined() {
    let p = paired(named("Alpha", 600), named("Bravo", 600), false).await;
    let src = tempfile::tempdir().unwrap();
    let file = write(src.path(), "notes.txt", b"notes");

    let rec =
        p.a.send_to_device(&p.b_id(), vec![file], src.path().to_path_buf())
            .await
            .unwrap();
    wait_for("B to hold the invite", || p.b.list_incoming().len() == 1).await;
    wait_for("A to wait for the answer", || {
        status(&p.a, &rec.id) == TransferStatus::WaitingForAccept
    })
    .await;
    let invite = p.b.list_incoming().remove(0);
    assert_eq!(invite.endpoint_id, p.a_id());
    assert_eq!((invite.file_count, invite.total_size), (1, 5));
    p.b.decline_incoming(&invite.invite_id).await.unwrap();

    let done = wait_terminal(&p.a, &rec.id, DEADLINE).await;
    assert_eq!(done.status, TransferStatus::Declined, "{done:?}");
    assert!(inbound(&p.b).is_empty());

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn untrusted_send_expires() {
    // B outlasts A, so A's expiry is its own and B's later decline is stale.
    let a_timeout = 5;
    let p = paired(named("Alpha", a_timeout), named("Bravo", 12), false).await;
    let src = tempfile::tempdir().unwrap();
    let file = write(src.path(), "late.txt", b"late");

    let rec =
        p.a.send_to_device("Bravo", vec![file], src.path().to_path_buf())
            .await
            .unwrap();
    wait_for("A to wait for the answer", || {
        status(&p.a, &rec.id) == TransferStatus::WaitingForAccept
    })
    .await;
    let waiting = p.a.registry().get(&rec.id).unwrap();
    assert!(waiting.expires_at_ms.is_some());

    let done = wait_terminal(&p.a, &rec.id, Duration::from_secs(a_timeout + 5)).await;
    assert_eq!(done.status, TransferStatus::Expired, "{done:?}");

    wait_for("B's own expiry to clear the invite", || {
        p.b.list_incoming().is_empty()
    })
    .await;
    // B's late decline must not touch A's terminal record.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let after = p.a.registry().get(&rec.id).unwrap();
    assert_eq!(after.status, TransferStatus::Expired);
    assert_eq!(after.seq, done.seq);

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn late_decline_of_expired_invite_is_not_the_next_sends_answer() {
    // B declines invite 1 on its own expiry ~2 s after A expired it: inside
    // the lane's grace, before send 2 has been invited.
    let p = paired(named("Alpha", 3), named("Bravo", 5), false).await;
    let src = tempfile::tempdir().unwrap();
    let one = write(src.path(), "one.txt", b"first");
    let two = write(src.path(), "two.txt", b"second");
    let cwd = src.path().to_path_buf();

    let first =
        p.a.send_to_device("Bravo", vec![one], cwd.clone())
            .await
            .unwrap();
    let second = p.a.send_to_device("Bravo", vec![two], cwd).await.unwrap();
    assert_eq!(second.status, TransferStatus::Queued);

    let done = wait_terminal(&p.a, &first.id, DEADLINE).await;
    assert_eq!(done.status, TransferStatus::Expired, "{done:?}");
    let done2 = wait_terminal(&p.a, &second.id, DEADLINE).await;
    assert_eq!(done2.status, TransferStatus::Expired, "{done2:?}");

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn late_decline_of_cancelled_invite_is_not_the_next_sends_answer() {
    // A cancel never reaches B, so B can still decline the first invite
    // after A has moved on and invited the second.
    let p = paired(named("Alpha", 600), named("Bravo", 600), false).await;
    let src = tempfile::tempdir().unwrap();
    let one = write(src.path(), "one.txt", b"first");
    let two = write(src.path(), "two.txt", b"second");
    let cwd = src.path().to_path_buf();

    let first =
        p.a.send_to_device("Bravo", vec![one], cwd.clone())
            .await
            .unwrap();
    wait_for("B to hold the first invite", || p.b.list_incoming().len() == 1).await;
    wait_for("A to wait for the first answer", || {
        status(&p.a, &first.id) == TransferStatus::WaitingForAccept
    })
    .await;
    let stale = p.b.list_incoming().remove(0);
    p.a.cancel_transfer(&first.id).await.unwrap();

    let second = p.a.send_to_device("Bravo", vec![two], cwd).await.unwrap();
    wait_for("A to wait for the second answer", || {
        status(&p.a, &second.id) == TransferStatus::WaitingForAccept
    })
    .await;
    p.b.decline_incoming(&stale.invite_id).await.unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(
        status(&p.a, &second.id),
        TransferStatus::WaitingForAccept,
        "the first invite's decline was taken as the second's answer"
    );

    wait_for("B to show the second invite", || {
        p.b.list_incoming()
            .first()
            .is_some_and(|i| i.invite_id != stale.invite_id)
    })
    .await;
    let current = p.b.list_incoming().remove(0);
    p.b.decline_incoming(&current.invite_id).await.unwrap();
    let done = wait_terminal(&p.a, &second.id, DEADLINE).await;
    assert_eq!(done.status, TransferStatus::Declined, "{done:?}");

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn second_send_to_same_device_queues_and_each_gets_own_outcome() {
    let p = paired(named("Alpha", 600), named("Bravo", 600), false).await;
    let src = tempfile::tempdir().unwrap();
    let one = write(src.path(), "one.txt", b"first");
    let two = write(src.path(), "two.txt", b"second!");
    let cwd = src.path().to_path_buf();

    let first =
        p.a.send_to_device("Bravo", vec![one], cwd.clone())
            .await
            .unwrap();
    let second = p.a.send_to_device("Bravo", vec![two], cwd).await.unwrap();
    assert_eq!(first.status, TransferStatus::Starting);
    assert_eq!(second.status, TransferStatus::Queued);

    wait_for("B to hold the first invite", || {
        p.b.list_incoming().len() == 1
    })
    .await;
    let invite = p.b.list_incoming().remove(0);
    assert_eq!(invite.total_size, 5);
    assert_eq!(status(&p.a, &second.id), TransferStatus::Queued);
    p.b.decline_incoming(&invite.invite_id).await.unwrap();

    let done = wait_terminal(&p.a, &first.id, DEADLINE).await;
    assert_eq!(done.status, TransferStatus::Declined, "{done:?}");

    wait_for("B to hold the second invite", || {
        p.b.list_incoming()
            .first()
            .is_some_and(|i| i.invite_id != invite.invite_id)
    })
    .await;
    let invite2 = p.b.list_incoming().remove(0);
    assert_eq!(invite2.total_size, 7);
    p.b.accept_incoming(&invite2.invite_id).await.unwrap();

    let done2 = wait_terminal(&p.a, &second.id, DEADLINE).await;
    assert_eq!(done2.status, TransferStatus::Delivered, "{done2:?}");
    // The first record kept its own outcome.
    assert_eq!(status(&p.a, &first.id), TransferStatus::Declined);

    wait_for("B to finish the receive", || {
        inbound(&p.b).iter().any(|r| r.status.is_terminal())
    })
    .await;
    let got = inbound(&p.b);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].status, TransferStatus::Received);

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unknown_device_errors_with_candidates() {
    let p = paired(named("Alpha", 600), named("Bravo", 600), false).await;
    let src = tempfile::tempdir().unwrap();
    let file = write(src.path(), "a.txt", b"a");
    let cwd = src.path().to_path_buf();

    let err =
        p.a.send_to_device("Charlie", vec![file.clone()], cwd.clone())
            .await
            .unwrap_err();
    let msg = format!("{err:#}");
    assert!(msg.contains("Charlie"), "{msg}");
    assert!(msg.contains("Bravo"), "{msg}");
    assert!(msg.contains(&p.b_id()), "{msg}");

    // Review Focus 1: a missing path is named before anything is shared.
    let err =
        p.a.send_to_device("Bravo", vec![PathBuf::from("missing.txt")], cwd.clone())
            .await
            .unwrap_err();
    let msg = format!("{err:#}");
    assert!(msg.contains("path not found"), "{msg}");
    assert!(
        msg.contains(&cwd.join("missing.txt").display().to_string()),
        "{msg}"
    );

    assert!(p.a.registry().list(None, None).is_empty());
    assert!(p.b.list_incoming().is_empty());

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_stops_queued_and_running_sends() {
    let p = paired(named("Alpha", 600), named("Bravo", 600), false).await;
    let src = tempfile::tempdir().unwrap();
    let one = write(src.path(), "one.txt", b"one");
    let two = write(src.path(), "two.txt", b"two");
    let cwd = src.path().to_path_buf();

    let first =
        p.a.send_to_device("Bravo", vec![one.clone()], cwd.clone())
            .await
            .unwrap();
    let second =
        p.a.send_to_device("Bravo", vec![two], cwd.clone())
            .await
            .unwrap();
    assert_eq!(second.status, TransferStatus::Queued);

    let cancelled = p.a.cancel_transfer(&second.id).await.unwrap();
    assert_eq!(cancelled.status, TransferStatus::Cancelled);

    wait_for("A to wait for the answer", || {
        status(&p.a, &first.id) == TransferStatus::WaitingForAccept
    })
    .await;
    let cancelled = p.a.cancel_transfer(&first.id).await.unwrap();
    assert_eq!(cancelled.status, TransferStatus::Cancelled, "{cancelled:?}");

    // Terminal records come back unchanged.
    let again = p.a.cancel_transfer(&first.id).await.unwrap();
    assert_eq!(again.seq, cancelled.seq);
    assert!(p.a.cancel_transfer("no-such-id").await.is_err());

    // The device's queue is free again.
    let third = p.a.send_to_device("Bravo", vec![one], cwd).await.unwrap();
    assert_eq!(third.status, TransferStatus::Starting, "{third:?}");
    p.a.cancel_transfer(&third.id).await.unwrap();

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn text_messages_round_trip() {
    // B trusts A, so A's message lands directly; A does not trust B, so B's
    // reply waits in A's inbox until accepted.
    let p = paired(named("Alpha", 600), named("Bravo", 600), true).await;

    let sent = p.a.send_message("Bravo", "run scenario 2").await.unwrap();
    assert_eq!(sent.direction, Direction::Outbound);
    assert_eq!(sent.peer.endpoint_id.as_deref(), Some(p.b_id().as_str()));
    let sent_id = sent.transfer_id.clone().expect("transfer id");

    let got = p.b.messages().wait_unread(DEADLINE).await;
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].text, "run scenario 2");
    assert_eq!(got[0].direction, Direction::Inbound);
    assert_eq!(got[0].peer.endpoint_id.as_deref(), Some(p.a_id().as_str()));
    assert_eq!(got[0].sender_name.as_deref(), Some("Alpha"));
    assert!(p
        .b
        .messages()
        .wait_unread(Duration::from_millis(200))
        .await
        .is_empty());
    // Delivered as a message, not saved as a file.
    let received = wait_terminal(&p.b, got[0].transfer_id.as_deref().unwrap(), DEADLINE).await;
    assert_eq!(received.status, TransferStatus::Received, "{received:?}");
    assert!(received.saved_paths.is_empty(), "{received:?}");
    assert!(received.message, "{received:?}");
    // Messages go to wait_unread, never to the incoming-files wait.
    let (files, _) =
        p.b.registry()
            .wait_inbound_completed(0, Duration::from_millis(200))
            .await;
    assert!(files.is_empty(), "{files:?}");
    let delivered = wait_terminal(&p.a, &sent_id, DEADLINE).await;
    assert_eq!(delivered.status, TransferStatus::Delivered, "{delivered:?}");
    assert!(delivered.message, "{delivered:?}");

    // Reply by endpoint id, the way an agent answers what it just read.
    let reply = p.b.send_message(&p.a_id(), "done: declined").await.unwrap();
    wait_for("A to hold the reply", || !p.a.list_incoming().is_empty()).await;
    let pending = p.a.list_incoming();
    assert_eq!(pending[0].text_preview.as_deref(), Some("done: declined"));
    p.a.accept_incoming(&pending[0].invite_id).await.unwrap();
    let back = p.a.messages().wait_unread(DEADLINE).await;
    assert_eq!(back.len(), 1, "{back:?}");
    assert_eq!(back[0].text, "done: declined");
    let replied = wait_terminal(&p.b, reply.transfer_id.as_deref().unwrap(), DEADLINE).await;
    assert_eq!(replied.status, TransferStatus::Delivered, "{replied:?}");

    assert!(p.a.send_message("Nobody", "hi").await.is_err());
    assert!(p.a.send_message("Bravo", "   ").await.is_err());
    let too_long = "x".repeat(64 * 1024 + 1);
    assert!(p.a.send_message("Bravo", &too_long).await.is_err());
    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn send_to_offline_device_waits_and_delivers_when_it_returns() {
    let Pair { a, b, _dirs } = paired(named("Alpha", 600), named("Bravo", 600), true).await;
    let b_id = b.identity().endpoint_id;
    b.shutdown().await.unwrap();
    drop(b);

    let src = tempfile::tempdir().unwrap();
    let file = write(src.path(), "later.txt", b"held until online");
    let rec = a
        .send_to_device("Bravo", vec![file], src.path().to_path_buf())
        .await
        .unwrap();
    // A is told at once that B left, so the first invite attempt (up to ~40 s
    // against an offline device) already shows as holding.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(status(&a, &rec.id), TransferStatus::WaitingForDevice);
    let held = a.registry().get(&rec.id).unwrap();
    assert!(held.expires_at_ms.is_some(), "{held:?}");
    assert!(
        held.error.as_deref().unwrap().contains("offline"),
        "{held:?}"
    );

    // Same data dir: same identity, pairing and trust.
    let b = start_agent(_dirs.1.path(), named("Bravo", 600)).await;
    assert_eq!(b.identity().endpoint_id, b_id);
    let done = wait_terminal(&a, &rec.id, DEADLINE).await;
    assert_eq!(done.status, TransferStatus::Delivered, "{done:?}");
    assert!(done.error.is_none(), "{done:?}");
    wait_for("B to save the file", || {
        inbound(&b)
            .iter()
            .any(|r| r.status == TransferStatus::Received)
    })
    .await;
    a.shutdown().await.unwrap();
    b.shutdown().await.unwrap();
}

/// A send right after the device vanished without closing (a phone losing its
/// network), while this node still holds the dead session: the invite never
/// arrives, so the send must hold for the device, not wait for an answer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn send_into_a_dead_session_holds_for_the_device() {
    // B runs on its own runtime so it can be dropped without closing anything.
    let b_rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let a = start_agent(da.path(), named("Alpha", 600)).await;
    let b_dir = db.path().to_path_buf();
    let b = b_rt
        .spawn(async move { start_agent(&b_dir, named("Bravo", 600)).await })
        .await
        .unwrap();
    let (a_id, b_id) = (a.identity().endpoint_id, b.identity().endpoint_id);
    a.node()
        .set_authorized_peers(vec![b_id.clone()])
        .await
        .unwrap();
    let (b2, a_id2) = (b.clone(), a_id.clone());
    let ticket = b_rt
        .spawn(async move {
            b2.node().set_authorized_peers(vec![a_id2]).await.unwrap();
            b2.node().pairing_ticket().unwrap()
        })
        .await
        .unwrap();
    tokio::time::timeout(DEADLINE, a.node().join_pairing(&ticket))
        .await
        .expect("join_pairing timed out")
        .unwrap();
    wait_for("both sides to store the pairing", || {
        knows(&a, &b_id) && knows(&b, &a_id)
    })
    .await;
    let (b2, a_id2) = (b.clone(), a_id.clone());
    b_rt.spawn(async move { b2.node().trust_paired(&a_id2, true).unwrap() })
        .await
        .unwrap();
    wait_for("A to see B online", || {
        a.list_devices().unwrap().iter().any(|d| d.online)
    })
    .await;

    // Silent: B's tasks and sockets go away; A gets no close.
    b_rt.shutdown_background();
    std::mem::forget(b);
    assert!(a.list_devices().unwrap()[0].online, "A noticed too soon");

    let src = tempfile::tempdir().unwrap();
    let file = write(src.path(), "lost.txt", b"into the void");
    let rec = a
        .send_to_device("Bravo", vec![file], src.path().to_path_buf())
        .await
        .unwrap();
    wait_for("the send to hold for the device", || {
        status(&a, &rec.id) == TransferStatus::WaitingForDevice
    })
    .await;
    a.cancel_transfer(&rec.id).await.unwrap();
    a.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn send_to_offline_device_ends_unreachable_after_the_hold() {
    let a_cfg = AgentConfig {
        offline_hold_secs: 3,
        ..named("Alpha", 600)
    };
    let Pair { a, b, _dirs } = paired(a_cfg, named("Bravo", 600), true).await;
    b.shutdown().await.unwrap();
    drop(b);

    let src = tempfile::tempdir().unwrap();
    let file = write(src.path(), "never.txt", b"x");
    let rec = a
        .send_to_device("Bravo", vec![file], src.path().to_path_buf())
        .await
        .unwrap();
    let done = wait_terminal(&a, &rec.id, DEADLINE).await;
    assert_eq!(done.status, TransferStatus::Unreachable, "{done:?}");
    assert!(
        done.error.as_deref().unwrap().contains("stayed offline"),
        "{done:?}"
    );
    a.shutdown().await.unwrap();
}
