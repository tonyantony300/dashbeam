//! Inbound invites to an `AgentService`. Binds real endpoints: run with `--test-threads=1`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agent::approver::{async_trait, Approver, DenyAll};
use agent::config::{AgentConfig, AuthorizedPeer, DiscoverabilitySetting};
use agent::pairing::PairOutcome;
use agent::registry::{Direction, TransferRecord, TransferStatus};
use agent::service::{AgentOptions, AgentService};
use engine::{
    AddrInfoOptions, Discoverability, EventEmitter, IdentityOptions, NodeService, SendOptions,
    SendResult,
};

const DEADLINE: Duration = Duration::from_secs(90);

#[derive(Default)]
struct Capture {
    events: Mutex<Vec<(String, Option<String>)>>,
}

impl Capture {
    fn payloads(&self, name: &str) -> Vec<serde_json::Value> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|(n, _)| n == name)
            .filter_map(|(_, p)| p.as_deref().and_then(|p| serde_json::from_str(p).ok()))
            .collect()
    }
}

impl EventEmitter for Capture {
    fn emit_event(&self, name: &str) -> Result<(), String> {
        self.events.lock().unwrap().push((name.to_string(), None));
        Ok(())
    }

    fn emit_event_with_payload(&self, name: &str, payload: &str) -> Result<(), String> {
        self.events
            .lock()
            .unwrap()
            .push((name.to_string(), Some(payload.to_string())));
        Ok(())
    }
}

struct Sender {
    node: NodeService,
    events: Arc<Capture>,
    _dir: tempfile::TempDir,
}

impl Sender {
    fn id(&self) -> String {
        self.node.device_info().endpoint_id
    }
}

/// Raw keychain-free node standing in for the desktop app.
async fn spawn_sender(name: &str, discoverability: Discoverability) -> Sender {
    let dir = tempfile::tempdir().unwrap();
    let events = Arc::new(Capture::default());
    engine::isolate_lan_discovery_for_tests();
    let node = NodeService::start_with(
        dir.path(),
        engine::build_relay_mode(None).unwrap().into(),
        engine::build_discovery_mode(None).unwrap(),
        discoverability,
        Some(events.clone()),
        IdentityOptions {
            honor_env_secret: false,
            device_type: None,
            default_display_name: None,
        },
    )
    .await
    .expect("sender start");
    node.set_device_display_name(name).unwrap();
    Sender {
        node,
        events,
        _dir: dir,
    }
}

async fn start_agent(dir: &Path, config: AgentConfig) -> Arc<AgentService> {
    start_agent_with(dir, config, false).await
}

/// `allow` = `--dangerously-allow-agent-pairing`.
async fn start_agent_with(dir: &Path, config: AgentConfig, allow: bool) -> Arc<AgentService> {
    engine::isolate_lan_discovery_for_tests();
    AgentService::start(AgentOptions {
        data_dir: dir.to_path_buf(),
        config,
        allow_agent_pairing: allow,
        discoverable_override: false,
        approver: Arc::new(DenyAll),
    })
    .await
    .expect("agent start")
}

fn authorizing(sender: &Sender) -> AgentConfig {
    let mut config = AgentConfig::default();
    config.pairing.authorized.push(AuthorizedPeer {
        endpoint_id: sender.id(),
        relay_url: None,
        trust: false,
    });
    config
}

/// Pairs via the pre-authorized path and optionally trusts the sender.
async fn pair(sender: &Sender, agent: &AgentService, trust: bool) {
    let ticket = agent.node().pairing_ticket().unwrap();
    let end = tokio::time::Instant::now() + DEADLINE;
    loop {
        match tokio::time::timeout(Duration::from_secs(30), sender.node.join_pairing(&ticket)).await
        {
            Ok(Ok(())) => break,
            other => assert!(
                tokio::time::Instant::now() < end,
                "join_pairing never succeeded: {other:?}"
            ),
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    let id = sender.id();
    wait_for("agent to store the sender", || {
        agent
            .list_devices()
            .unwrap()
            .iter()
            .any(|d| d.endpoint_id == id)
    })
    .await;
    if trust {
        agent.node().trust_paired(&id, true).unwrap();
    }
}

async fn wait_for(what: &str, check: impl Fn() -> bool) {
    let end = tokio::time::Instant::now() + DEADLINE;
    while !check() {
        assert!(tokio::time::Instant::now() < end, "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

async fn share(dir: &Path, name: &str, contents: &[u8]) -> SendResult {
    let path = dir.join(name);
    std::fs::write(&path, contents).unwrap();
    // Real senders (app and agent) publish metadata; the agent reads names from it.
    let metadata = engine::FileMetadata {
        file_name: name.to_string(),
        item_count: 1,
        size: contents.len() as u64,
        thumbnail: None,
        mime_type: None,
        items: None,
        kind: None,
        text_preview: None,
    };
    // Full dial info, as the app and agent send: an id-only ticket depends on
    // DNS discovery, which CI runners can't always reach.
    let options = SendOptions {
        ticket_type: AddrInfoOptions::RelayAndAddresses,
        ..SendOptions::default()
    };
    engine::start_share_items(vec![path], options, &None, Some(metadata))
        .await
        .expect("share")
}

/// What mDNS gives two devices on one LAN: each other's addresses. CI
/// runners block multicast, and a dial by id must not hang on n0 DNS.
async fn on_one_lan(a: &NodeService, b: &NodeService) {
    for (observer, peer) in [(a, b), (b, a)] {
        observer
            .learn_lan_addr_for_tests(peer.lan_addr_for_tests().await)
            .await
            .expect("learn the peer's LAN address");
    }
}

/// A nearby pair request, retried until delivered: right after the agent
/// starts, its address may not be discoverable yet.
async fn request_pair(sender: &Sender, agent_id: &str) {
    let end = tokio::time::Instant::now() + DEADLINE;
    loop {
        if let Ok(true) = sender.node.request_nearby_pair(agent_id).await {
            return;
        }
        assert!(
            tokio::time::Instant::now() < end,
            "pair request never delivered"
        );
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

async fn invite(sender: &Sender, agent: &AgentService, ticket: &str, size: u64) {
    let to = agent.identity().endpoint_id;
    let end = tokio::time::Instant::now() + DEADLINE;
    loop {
        if let Ok(true) = sender
            .node
            .invite_paired_device(&to, ticket, 1, size, None)
            .await
        {
            return;
        }
        assert!(tokio::time::Instant::now() < end, "invite never delivered");
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

async fn wait_single_inbound(agent: &AgentService) -> TransferRecord {
    wait_for("an inbound record", || {
        !agent
            .registry()
            .list(None, Some(Direction::Inbound))
            .is_empty()
    })
    .await;
    let recs = agent.registry().list(None, Some(Direction::Inbound));
    assert_eq!(recs.len(), 1, "{recs:?}");
    let (rec, running) = agent
        .registry()
        .wait_terminal(&recs[0].id, DEADLINE)
        .await
        .unwrap();
    assert!(!running, "transfer still running: {rec:?}");
    rec
}

fn receive_dir(agent: &AgentService) -> PathBuf {
    agent.config().receive_dir(agent.data_dir())
}

fn declined(sender: &Sender) -> bool {
    sender
        .events
        .payloads("paired-invite-response")
        .iter()
        .any(|p| p["response"] == "declined")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn trusted_invite_is_received_under_sender_folder() {
    let sender = spawn_sender("Sender Box", Discoverability::PairedOnly).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent(agent_dir.path(), authorizing(&sender)).await;
    pair(&sender, &agent, true).await;

    let src = tempfile::tempdir().unwrap();
    let shared = share(src.path(), "hello.txt", b"hello agent").await;
    invite(&sender, &agent, &shared.ticket, 11).await;

    let rec = wait_single_inbound(&agent).await;
    assert_eq!(rec.status, TransferStatus::Received, "{rec:?}");
    let expected = receive_dir(&agent).join("Sender Box").join("hello.txt");
    assert_eq!(std::fs::read(&expected).unwrap(), b"hello agent");
    assert_eq!(rec.saved_paths, vec![expected]);
    assert_eq!(rec.file_names, vec!["hello.txt".to_string()]);
    assert_eq!(rec.bytes_done, 11);
    let peer = rec.peer.unwrap();
    assert_eq!(peer.endpoint_id.as_deref(), Some(sender.id().as_str()));
    assert!(agent.list_incoming().is_empty());
    // The receive staged inside the sender folder and left nothing behind.
    assert!(agent.staged_stores().list().is_empty());
    let leftovers: Vec<_> = std::fs::read_dir(receive_dir(&agent).join("Sender Box"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|n| n != "hello.txt")
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");

    drop(shared);
    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn waiting_receive_claims_a_trusted_send() {
    let sender = spawn_sender("Sender Box", Discoverability::PairedOnly).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent(agent_dir.path(), authorizing(&sender)).await;
    pair(&sender, &agent, true).await;

    // `dashbeam receive` waiting in `here`.
    let here = tempfile::tempdir().unwrap();
    agent.claim_next_receive(here.path().to_path_buf(), DEADLINE);
    let src = tempfile::tempdir().unwrap();
    let shared = share(src.path(), "hello.txt", b"hello here").await;
    invite(&sender, &agent, &shared.ticket, 10).await;

    let rec = wait_single_inbound(&agent).await;
    assert_eq!(rec.status, TransferStatus::Received, "{rec:?}");
    let expected = here.path().join("hello.txt");
    assert_eq!(std::fs::read(&expected).unwrap(), b"hello here");
    assert_eq!(rec.saved_paths, vec![expected]);
    assert!(!receive_dir(&agent).join("Sender Box").exists());

    drop(shared);
    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn untrusted_invite_waits_and_accept_incoming_downloads() {
    let sender = spawn_sender("Laptop", Discoverability::PairedOnly).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent(agent_dir.path(), authorizing(&sender)).await;
    pair(&sender, &agent, false).await;

    let src = tempfile::tempdir().unwrap();
    let shared = share(src.path(), "notes.txt", b"pending").await;
    invite(&sender, &agent, &shared.ticket, 7).await;

    // The incoming wait wakes for the invite, not only for finished files.
    let woke = agent.wait_incoming(0, Duration::from_secs(20)).await;
    assert!(woke.transfers.is_empty(), "{woke:?}");
    assert_eq!(woke.pending.len(), 1, "{woke:?}");
    assert_eq!(woke.next_seq, woke.pending[0].seq);
    let again = agent
        .wait_incoming(woke.next_seq, Duration::from_millis(200))
        .await;
    assert!(again.pending.is_empty(), "reported once: {again:?}");
    assert_eq!(agent.list_incoming().len(), 1);
    // Held, not auto-accepted.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(agent
        .registry()
        .list(None, Some(Direction::Inbound))
        .is_empty());
    let pending = agent.list_incoming().remove(0);
    assert_eq!(pending.endpoint_id, sender.id());
    assert_eq!(pending.sender_name, "Laptop");
    assert_eq!(pending.file_count, 1);
    assert_eq!(pending.total_size, 7);
    assert!(pending.expires_at_ms > pending.received_at_ms);
    assert!(pending.expires_at.is_some());
    // Filled in from the sender's metadata shortly after the invite lands.
    wait_for("pending file names", || {
        agent.list_incoming()[0].file_names == ["notes.txt"]
    })
    .await;
    let pending = agent.list_incoming().remove(0);

    let started = agent.accept_incoming(&pending.invite_id).await.unwrap();
    assert_eq!(started.status, TransferStatus::Transferring);
    assert_eq!(
        started.file_names,
        ["notes.txt"],
        "known before the download"
    );
    assert!(agent.list_incoming().is_empty());
    assert!(agent.accept_incoming(&pending.invite_id).await.is_err());

    let rec = wait_single_inbound(&agent).await;
    assert_eq!(rec.id, started.id);
    let done = agent
        .wait_incoming(woke.next_seq, Duration::from_secs(5))
        .await;
    assert_eq!(done.transfers.len(), 1, "{done:?}");
    assert!(done.pending.is_empty(), "{done:?}");
    assert_eq!(rec.status, TransferStatus::Received, "{rec:?}");
    let expected = receive_dir(&agent).join("Laptop").join("notes.txt");
    assert_eq!(std::fs::read(&expected).unwrap(), b"pending");
    assert_eq!(rec.saved_paths, vec![expected]);

    drop(shared);
    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn untrusted_invite_decline_sends_declined() {
    let sender = spawn_sender("Laptop", Discoverability::PairedOnly).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent(agent_dir.path(), authorizing(&sender)).await;
    pair(&sender, &agent, false).await;

    let src = tempfile::tempdir().unwrap();
    let shared = share(src.path(), "notes.txt", b"nope").await;
    invite(&sender, &agent, &shared.ticket, 4).await;

    wait_for("a pending invite", || agent.list_incoming().len() == 1).await;
    let pending = agent.list_incoming().remove(0);
    agent.decline_incoming(&pending.invite_id).await.unwrap();
    assert!(agent.list_incoming().is_empty());
    assert!(agent.decline_incoming(&pending.invite_id).await.is_err());

    wait_for("the sender to see the decline", || declined(&sender)).await;
    assert!(agent
        .registry()
        .list(None, Some(Direction::Inbound))
        .is_empty());

    drop(shared);
    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

/// Forgetting a device while its invite waits means the invite can't be accepted.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn invite_from_a_forgotten_device_cannot_be_accepted() {
    let sender = spawn_sender("Laptop", Discoverability::PairedOnly).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent(agent_dir.path(), authorizing(&sender)).await;
    pair(&sender, &agent, false).await;

    let src = tempfile::tempdir().unwrap();
    let shared = share(src.path(), "notes.txt", b"nope").await;
    invite(&sender, &agent, &shared.ticket, 4).await;
    wait_for("a pending invite", || agent.list_incoming().len() == 1).await;
    let pending = agent.list_incoming().remove(0);

    agent.forget(&sender.id()).await.unwrap();
    let err = agent
        .accept_incoming(&pending.invite_id)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("no longer paired"), "{err}");
    assert!(agent
        .registry()
        .list(None, Some(Direction::Inbound))
        .is_empty());

    drop(shared);
    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn untrusted_invite_expires_with_a_decline() {
    let sender = spawn_sender("Laptop", Discoverability::PairedOnly).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let mut config = authorizing(&sender);
    config.invite_timeout_secs = 2;
    let agent = start_agent(agent_dir.path(), config).await;
    pair(&sender, &agent, false).await;

    let src = tempfile::tempdir().unwrap();
    let shared = share(src.path(), "notes.txt", b"late").await;
    invite(&sender, &agent, &shared.ticket, 4).await;

    wait_for("the sender to see the expiry decline", || declined(&sender)).await;
    assert!(agent.list_incoming().is_empty());

    drop(shared);
    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hostile_sender_name_is_sanitized() {
    let sender = spawn_sender("../../etc", Discoverability::PairedOnly).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent(agent_dir.path(), authorizing(&sender)).await;
    pair(&sender, &agent, true).await;

    let src = tempfile::tempdir().unwrap();
    let shared = share(src.path(), "passwd", b"not really").await;
    invite(&sender, &agent, &shared.ticket, 10).await;

    let rec = wait_single_inbound(&agent).await;
    assert_eq!(rec.status, TransferStatus::Received, "{rec:?}");
    let root = std::fs::canonicalize(receive_dir(&agent)).unwrap();
    assert_eq!(rec.saved_paths.len(), 1);
    let saved = std::fs::canonicalize(&rec.saved_paths[0]).unwrap();
    assert!(saved.starts_with(&root), "{saved:?} escaped {root:?}");
    assert_eq!(saved.parent().unwrap().parent().unwrap(), root);
    assert_eq!(std::fs::read(&saved).unwrap(), b"not really");

    drop(shared);
    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nearby_invite_declined_without_approval() {
    let sender = spawn_sender("Stranger", Discoverability::Everyone).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let config = AgentConfig {
        discoverability: DiscoverabilitySetting::Everyone,
        ..AgentConfig::default()
    };
    let agent = start_agent(agent_dir.path(), config).await;
    let agent_id = agent.identity().endpoint_id;

    on_one_lan(&sender.node, agent.node()).await;
    // Seeds Nearby without multicast, as the engine's nearby tests do.
    sender.node.inject_nearby_device_for_tests(&agent_id).await;
    let src = tempfile::tempdir().unwrap();
    let shared = share(src.path(), "hi.txt", b"hi").await;
    let delivered = sender
        .node
        .invite_nearby_device(&agent_id, &shared.ticket, 1, 2, None)
        .await
        .expect("nearby invite");
    assert!(delivered);

    wait_for("the sender to see the decline", || declined(&sender)).await;
    assert!(agent.list_devices().unwrap().is_empty());
    assert!(sender.node.list_paired().unwrap().is_empty());
    assert!(agent.list_incoming().is_empty());
    assert!(agent
        .registry()
        .list(None, Some(Direction::Inbound))
        .is_empty());

    drop(shared);
    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

fn knows(paired: &[engine::PairedDeviceInfo], id: &str) -> bool {
    paired.iter().any(|d| d.endpoint_id == id)
}

fn everyone(config: AgentConfig) -> AgentConfig {
    AgentConfig {
        discoverability: DiscoverabilitySetting::Everyone,
        ..config
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preapproved_nearby_pair_request_is_accepted() {
    let sender = spawn_sender("Neighbor", Discoverability::Everyone).await;
    let agent_dir = tempfile::tempdir().unwrap();
    // paired_only: only the authorized entry lets the requester in at all.
    let agent = start_agent(agent_dir.path(), authorizing(&sender)).await;
    let agent_id = agent.identity().endpoint_id;

    on_one_lan(&sender.node, agent.node()).await;
    sender.node.inject_nearby_device_for_tests(&agent_id).await;
    request_pair(&sender, &agent_id).await;

    let id = sender.id();
    wait_for("both sides to pair", || {
        knows(&agent.list_devices().unwrap(), &id)
            && knows(&sender.node.list_paired().unwrap(), &agent_id)
    })
    .await;
    assert!(!declined(&sender));

    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preapproved_nearby_invite_is_received() {
    let sender = spawn_sender("Neighbor", Discoverability::Everyone).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent(agent_dir.path(), everyone(authorizing(&sender))).await;
    let agent_id = agent.identity().endpoint_id;

    on_one_lan(&sender.node, agent.node()).await;
    sender.node.inject_nearby_device_for_tests(&agent_id).await;
    let src = tempfile::tempdir().unwrap();
    let shared = share(src.path(), "hi.txt", b"hi there").await;
    let delivered = sender
        .node
        .invite_nearby_device(&agent_id, &shared.ticket, 1, 8, None)
        .await
        .expect("nearby invite");
    assert!(delivered);

    let rec = wait_single_inbound(&agent).await;
    assert_eq!(rec.status, TransferStatus::Received, "{rec:?}");
    let expected = receive_dir(&agent).join("Neighbor").join("hi.txt");
    assert_eq!(std::fs::read(&expected).unwrap(), b"hi there");
    assert_eq!(rec.saved_paths, vec![expected]);
    let id = sender.id();
    assert!(knows(&agent.list_devices().unwrap(), &id));
    wait_for("the sender to record the pairing", || {
        knows(&sender.node.list_paired().unwrap(), &agent_id)
    })
    .await;
    assert!(agent.list_incoming().is_empty());

    drop(shared);
    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn flag_holds_nearby_invite_for_accept_incoming() {
    let sender = spawn_sender("Stranger", Discoverability::Everyone).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent_with(agent_dir.path(), everyone(AgentConfig::default()), true).await;
    let agent_id = agent.identity().endpoint_id;

    on_one_lan(&sender.node, agent.node()).await;
    sender.node.inject_nearby_device_for_tests(&agent_id).await;
    let src = tempfile::tempdir().unwrap();
    let shared = share(src.path(), "hi.txt", b"hello").await;
    let delivered = sender
        .node
        .invite_nearby_device(&agent_id, &shared.ticket, 1, 5, None)
        .await
        .expect("nearby invite");
    assert!(delivered);

    wait_for("a pending nearby invite", || {
        agent.list_incoming().len() == 1
    })
    .await;
    // The flag never auto-accepts, and DenyAll leaves it to the API.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(agent.list_incoming().len(), 1);
    assert!(agent
        .registry()
        .list(None, Some(Direction::Inbound))
        .is_empty());
    assert!(agent.list_devices().unwrap().is_empty());
    assert!(!declined(&sender));

    let pending = agent.list_incoming().remove(0);
    assert_eq!(pending.endpoint_id, sender.id());
    let started = agent.accept_incoming(&pending.invite_id).await.unwrap();
    assert_eq!(started.status, TransferStatus::Transferring);
    let rec = wait_single_inbound(&agent).await;
    assert_eq!(rec.status, TransferStatus::Received, "{rec:?}");
    // Accepting a nearby invite pairs the sender.
    let id = sender.id();
    assert!(knows(&agent.list_devices().unwrap(), &id));

    drop(shared);
    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pair_request_waits_for_a_person_not_the_flag() {
    let sender = spawn_sender("Stranger", Discoverability::Everyone).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent_with(agent_dir.path(), everyone(AgentConfig::default()), true).await;
    let agent_id = agent.identity().endpoint_id;
    let id = sender.id();

    on_one_lan(&sender.node, agent.node()).await;
    sender.node.inject_nearby_device_for_tests(&agent_id).await;
    request_pair(&sender, &agent_id).await;

    // Nobody at a terminal: it waits instead of being declined.
    wait_for("the request to wait", || {
        agent.pair_requests().incoming.len() == 1
    })
    .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!declined(&sender));
    assert!(agent.list_devices().unwrap().is_empty());
    let waiting = agent.pair_requests().incoming.remove(0);
    assert_eq!(
        (waiting.endpoint_id.as_str(), waiting.sender_name.as_str()),
        (id.as_str(), "Stranger")
    );

    // The agent flag never accepts it.
    let _ = agent.agent_pair_nearby(&id).await;
    assert!(agent.list_devices().unwrap().is_empty());

    // A person running `dashbeam pair <it>` does, once they chose it: its
    // self-picked name alone, or a yes given for another device, is refused.
    let target = agent.find_pair_target(&id).await.unwrap();
    assert!(target.waiting);
    assert!(agent.pair_nearby("Stranger", None).await.is_err());
    assert!(agent
        .pair_nearby("Stranger", Some(&agent_id))
        .await
        .is_err());
    assert_eq!(agent.pair_requests().incoming.len(), 1);
    assert!(agent.list_devices().unwrap().is_empty());
    let r = agent.pair_nearby("Stranger", Some(&id)).await.unwrap();
    assert_eq!(r.outcome, PairOutcome::Accepted);
    wait_for("both sides to pair", || {
        knows(&agent.list_devices().unwrap(), &id)
            && knows(&sender.node.list_paired().unwrap(), &agent_id)
    })
    .await;
    assert!(agent.pair_requests().incoming.is_empty());

    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn waiting_pair_request_can_be_declined() {
    let sender = spawn_sender("Stranger", Discoverability::Everyone).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent(agent_dir.path(), everyone(AgentConfig::default())).await;
    let agent_id = agent.identity().endpoint_id;

    on_one_lan(&sender.node, agent.node()).await;
    sender.node.inject_nearby_device_for_tests(&agent_id).await;
    request_pair(&sender, &agent_id).await;
    wait_for("the request to wait", || {
        agent.pair_requests().incoming.len() == 1
    })
    .await;

    let code = engine::short_fingerprint(&sender.id()).unwrap();
    let r = agent.decline_pair_request(&code).await.unwrap();
    assert_eq!(r.endpoint_id, sender.id());
    wait_for("the sender to see the decline", || declined(&sender)).await;
    assert!(agent.pair_requests().incoming.is_empty());
    assert!(agent.list_devices().unwrap().is_empty());

    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

/// `dashbeam pair <new name>` finds a device renamed after this node last
/// asked its name: resolving asks the nearby devices again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pair_target_follows_a_rename() {
    let sender = spawn_sender("Old Name", Discoverability::Everyone).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent(agent_dir.path(), everyone(AgentConfig::default())).await;
    let id = sender.id();
    on_one_lan(&sender.node, agent.node()).await;
    agent
        .node()
        .inject_identified_nearby_device_for_tests(&id)
        .await
        .unwrap();
    assert_eq!(
        agent
            .find_pair_target("Old Name")
            .await
            .unwrap()
            .endpoint_id,
        id
    );

    sender.node.set_device_display_name("new-name").unwrap();
    tokio::time::sleep(Duration::from_millis(engine::NEARBY_REFRESH_MIN_MS)).await;
    let target = agent.find_pair_target("new-name").await.unwrap();
    assert_eq!(
        (target.endpoint_id.as_str(), target.name.as_str()),
        (id.as_str(), "new-name")
    );
    assert!(agent.find_pair_target("Old Name").await.is_err());

    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

/// A pair request carries its device's current name, and that name (the one
/// `dashbeam inbox` shows) finds it while the nearby list has an older one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_waiting_request_answers_to_its_own_name() {
    let sender = spawn_sender("Old Name", Discoverability::Everyone).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent(agent_dir.path(), everyone(AgentConfig::default())).await;
    let agent_id = agent.identity().endpoint_id;
    let id = sender.id();
    on_one_lan(&sender.node, agent.node()).await;
    agent
        .node()
        .inject_identified_nearby_device_for_tests(&id)
        .await
        .unwrap();

    sender.node.set_device_display_name("new-name").unwrap();
    sender.node.inject_nearby_device_for_tests(&agent_id).await;
    request_pair(&sender, &agent_id).await;
    wait_for("the request to wait", || {
        agent.pair_requests().incoming.len() == 1
    })
    .await;
    assert_eq!(agent.pair_requests().incoming[0].sender_name, "new-name");

    let target = agent.find_pair_target("new-name").await.unwrap();
    assert_eq!(target.endpoint_id, id);
    assert!(target.waiting);

    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn both_sides_asking_pairs_them() {
    let sender = spawn_sender("Neighbor", Discoverability::Everyone).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent(agent_dir.path(), everyone(AgentConfig::default())).await;
    let agent_id = agent.identity().endpoint_id;
    let id = sender.id();

    on_one_lan(&sender.node, agent.node()).await;
    // A person here asks first; the other device asks back.
    agent.node().inject_nearby_device_for_tests(&id).await;
    let mut r = agent.pair_nearby(&id, None).await.unwrap();
    let end = tokio::time::Instant::now() + DEADLINE;
    while r.outcome != PairOutcome::Requested {
        assert!(
            tokio::time::Instant::now() < end,
            "pair request never delivered"
        );
        tokio::time::sleep(Duration::from_secs(1)).await;
        r = agent.pair_nearby(&id, None).await.unwrap();
    }
    sender.node.inject_nearby_device_for_tests(&agent_id).await;
    request_pair(&sender, &agent_id).await;

    wait_for("both sides to pair", || {
        knows(&agent.list_devices().unwrap(), &id)
            && knows(&sender.node.list_paired().unwrap(), &agent_id)
    })
    .await;
    assert!(!declined(&sender));

    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn declined_pair_request_is_reported() {
    let sender = spawn_sender("Neighbor", Discoverability::Everyone).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let agent = start_agent(agent_dir.path(), everyone(AgentConfig::default())).await;
    let agent_id = agent.identity().endpoint_id;
    let id = sender.id();

    on_one_lan(&sender.node, agent.node()).await;
    agent.node().inject_nearby_device_for_tests(&id).await;
    let end = tokio::time::Instant::now() + DEADLINE;
    while agent.pair_nearby(&id, None).await.unwrap().outcome != PairOutcome::Requested {
        assert!(
            tokio::time::Instant::now() < end,
            "pair request never delivered"
        );
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    sender
        .node
        .decline_nearby_invite(&agent_id, false)
        .await
        .unwrap();
    wait_for("the agent to see the decline", || {
        agent
            .pair_requests()
            .sent
            .iter()
            .any(|r| r.declined && r.endpoint_id == id)
    })
    .await;
    assert!(agent.list_devices().unwrap().is_empty());

    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}

/// Says yes to pairing, as a person at `dashbeam up` would, and records
/// `paired` calls.
#[derive(Default)]
struct YesToPairing {
    paired: Mutex<Vec<(String, String)>>,
}

#[async_trait]
impl Approver for YesToPairing {
    async fn approve_pairing(&self, _name: &str, _endpoint_id: &str) -> bool {
        true
    }

    async fn approve_invite(&self, _: &str, _: &str, _: u32, _: u64) -> bool {
        false
    }

    fn paired(&self, name: &str, endpoint_id: &str) {
        self.paired
            .lock()
            .unwrap()
            .push((name.to_string(), endpoint_id.to_string()));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approved_nearby_pair_request_reports_paired() {
    let sender = spawn_sender("Stranger", Discoverability::Everyone).await;
    let agent_dir = tempfile::tempdir().unwrap();
    let approver = Arc::new(YesToPairing::default());
    engine::isolate_lan_discovery_for_tests();
    let agent = AgentService::start(AgentOptions {
        data_dir: agent_dir.path().to_path_buf(),
        config: everyone(AgentConfig::default()),
        allow_agent_pairing: false,
        discoverable_override: false,
        approver: approver.clone(),
    })
    .await
    .expect("agent start");
    let agent_id = agent.identity().endpoint_id;

    on_one_lan(&sender.node, agent.node()).await;
    sender.node.inject_nearby_device_for_tests(&agent_id).await;
    request_pair(&sender, &agent_id).await;

    let id = sender.id();
    wait_for("the approver to hear of the pairing", || {
        !approver.paired.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(
        *approver.paired.lock().unwrap(),
        vec![("Stranger".to_string(), id.clone())]
    );
    assert!(knows(&agent.list_devices().unwrap(), &id));

    agent.shutdown().await.unwrap();
    sender.node.shutdown().await.unwrap();
}
