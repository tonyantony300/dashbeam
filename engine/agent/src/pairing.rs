//! Pairing: pre-approved peers at startup (like `authorized_keys`) and the
//! pairing API used by the CLI.

use crate::devices::{id_label, names_identity, resolve_device, resolve_index, ResolveError};
use crate::service::AgentService;
use anyhow::{anyhow, bail, Result};
use engine::{PairedDeviceInfo, PairingTicket};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;

const BACKOFF_START: Duration = Duration::from_secs(5);
const BACKOFF_CAP: Duration = Duration::from_secs(300);

const AGENT_PAIRING_DISABLED: &str =
    "agent pairing is disabled; start the node with --dangerously-allow-agent-pairing";

/// How long a pair request from a nearby device can be accepted here. A
/// minute under the requester's own window ([`engine::NEARBY_INVITE_TTL`]), so
/// our accept never reaches a requester that stopped waiting for it.
const INCOMING_PAIR_TTL_MS: u64 = engine::NEARBY_INVITE_TTL.as_millis() as u64 - 60_000;
/// How long a pair request we sent counts as wanting that device.
const SENT_PAIR_TTL_MS: u64 = engine::NEARBY_INVITE_TTL.as_millis() as u64;
/// Most pair requests held at once: fresh identities cost a sender nothing,
/// so the oldest is dropped beyond this.
const MAX_WAITING_PAIR_REQUESTS: usize = 32;
/// Longest sender name or device type kept from an unpaired device.
const MAX_PEER_TEXT_CHARS: usize = 64;

/// A nearby device asked to pair and nobody has answered yet. A node without
/// a terminal keeps it here until `dashbeam pair <device>` accepts it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairRequest {
    pub endpoint_id: String,
    /// Chosen by the unpaired sender, so not proof of anything.
    pub sender_name: String,
    #[serde(default)]
    pub device_type: String,
    pub received_at_ms: u64,
    pub expires_at_ms: u64,
}

/// A pair request this node sent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SentPairRequest {
    pub endpoint_id: String,
    pub name: String,
    pub sent_at_ms: u64,
    /// The other side said no.
    pub declined: bool,
    /// Sent by a person (the CLI, not MCP): a request back from that device
    /// means both sides want it, so it is accepted without asking.
    #[serde(skip)]
    by_person: bool,
}

/// Pair requests waiting here, and those we sent.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PairRequests {
    pub incoming: Vec<PairRequest>,
    pub sent: Vec<SentPairRequest>,
}

/// What `pair_nearby` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairOutcome {
    /// Asked the device; it answers on its side.
    Requested,
    /// The device had asked us; now paired.
    Accepted,
    /// The request could not reach the device.
    NotDelivered,
}

/// The device `dashbeam pair <query>` would pair with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairTarget {
    pub endpoint_id: String,
    pub name: String,
    /// It sent us a pair request that is still waiting: pairing accepts it.
    pub waiting: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairNearbyResult {
    pub outcome: PairOutcome,
    pub endpoint_id: String,
    pub name: String,
}

/// Whether accepting `id`'s waiting pair request is a person's choice: they
/// named it by its verification code or full endpoint id, or compared its
/// code and said yes (`confirmed`).
fn person_chose(query: &str, id: &str, confirmed: Option<&str>) -> bool {
    names_identity(query, id) || confirmed.is_some_and(|c| c.eq_ignore_ascii_case(id))
}

/// Incoming and sent pair requests, keyed by lowercase endpoint id.
#[derive(Default)]
pub(crate) struct PairBook {
    incoming: Mutex<HashMap<String, PairRequest>>,
    sent: Mutex<HashMap<String, SentPairRequest>>,
}

impl PairBook {
    fn now() -> u64 {
        engine::unix_now_ms()
    }

    fn incoming(&self) -> Vec<PairRequest> {
        let now = Self::now();
        let mut map = self.incoming.lock().expect("pair requests lock");
        map.retain(|_, r| r.expires_at_ms > now);
        let mut list: Vec<_> = map.values().cloned().collect();
        list.sort_by_key(|r| r.received_at_ms);
        list
    }

    fn sent(&self) -> Vec<SentPairRequest> {
        let now = Self::now();
        let mut map = self.sent.lock().expect("sent pair requests lock");
        map.retain(|_, r| now.saturating_sub(r.sent_at_ms) < SENT_PAIR_TTL_MS);
        let mut list: Vec<_> = map.values().cloned().collect();
        list.sort_by_key(|r| r.sent_at_ms);
        list
    }

    pub(crate) fn hold(&self, endpoint_id: &str, sender_name: &str, device_type: &str) {
        let now = Self::now();
        let clip = |s: &str| s.chars().take(MAX_PEER_TEXT_CHARS).collect::<String>();
        let key = endpoint_id.to_lowercase();
        let mut map = self.incoming.lock().expect("pair requests lock");
        map.retain(|_, r| r.expires_at_ms > now);
        while map.len() >= MAX_WAITING_PAIR_REQUESTS && !map.contains_key(&key) {
            let Some(oldest) = map
                .iter()
                .min_by_key(|(_, r)| r.received_at_ms)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            map.remove(&oldest);
        }
        map.insert(
            key,
            PairRequest {
                endpoint_id: endpoint_id.to_string(),
                sender_name: clip(sender_name),
                device_type: clip(device_type),
                received_at_ms: now,
                expires_at_ms: now + INCOMING_PAIR_TTL_MS,
            },
        );
    }

    fn take_incoming(&self, endpoint_id: &str) -> Option<PairRequest> {
        self.incoming
            .lock()
            .expect("pair requests lock")
            .remove(&endpoint_id.to_lowercase())
            .filter(|r| r.expires_at_ms > Self::now())
    }

    fn note_sent(&self, endpoint_id: &str, name: &str, by_person: bool) {
        self.sent.lock().expect("sent pair requests lock").insert(
            endpoint_id.to_lowercase(),
            SentPairRequest {
                endpoint_id: endpoint_id.to_string(),
                name: name.to_string(),
                sent_at_ms: Self::now(),
                declined: false,
                by_person,
            },
        );
    }

    /// A person here asked `endpoint_id` to pair, recently enough to still count.
    pub(crate) fn wanted_by_person(&self, endpoint_id: &str) -> bool {
        self.sent()
            .iter()
            .any(|r| r.by_person && !r.declined && r.endpoint_id.eq_ignore_ascii_case(endpoint_id))
    }

    /// Records a no to our request; `false` if we had none open to that device.
    pub(crate) fn note_declined(&self, endpoint_id: &str) -> bool {
        match self
            .sent
            .lock()
            .expect("sent pair requests lock")
            .get_mut(&endpoint_id.to_lowercase())
        {
            Some(r) => {
                r.declined = true;
                true
            }
            None => false,
        }
    }

    /// Paired one way or another: nothing is waiting on either side any more.
    pub(crate) fn settled(&self, endpoint_id: &str) {
        let key = endpoint_id.to_lowercase();
        self.incoming
            .lock()
            .expect("pair requests lock")
            .remove(&key);
        self.sent
            .lock()
            .expect("sent pair requests lock")
            .remove(&key);
    }
}

impl AgentService {
    /// Starts one join task per `pairing.authorized` entry; returns their handles.
    pub(crate) fn spawn_authorized_pairing(self: &Arc<Self>) -> Vec<tokio::task::JoinHandle<()>> {
        let me = self.identity().endpoint_id.to_lowercase();
        self.config()
            .pairing
            .authorized
            .iter()
            .filter(|p| p.endpoint_id.to_lowercase() != me)
            .map(|p| {
                tokio::spawn(join_authorized(
                    Arc::downgrade(self),
                    p.endpoint_id.clone(),
                    p.relay_url.clone(),
                    self.stop_signal(),
                ))
            })
            .collect()
    }

    /// Drops ids that are no longer actively paired so a later re-pair counts as new.
    pub(crate) fn prune_paired_seen(&self) {
        let mut seen = self.paired_seen.lock().expect("paired seen lock");
        // Unreadable store: keep the baseline rather than forget a manual untrust.
        if let Some(now) = active_paired_ids(&self.node()) {
            seen.retain(|id| now.contains(id));
        }
    }

    /// Trusts peers that became actively paired since the last pass and have
    /// an authorized `trust = true` entry. Earlier pairings are never
    /// re-trusted, so a manual untrust sticks. Holds the baseline lock across
    /// the writes, which [`Self::trust`] also takes, so a manual decision is
    /// never overwritten by a pass that started before it.
    pub(crate) fn apply_authorized_trust(&self) {
        let mut seen = self.paired_seen.lock().expect("paired seen lock");
        let Some(now) = active_paired_ids(&self.node()) else {
            tracing::warn!("could not read paired devices; authorized trust not applied");
            return;
        };
        let new: HashSet<String> = now.difference(&seen).cloned().collect();
        *seen = now;
        for p in self.config().pairing.authorized.iter().filter(|p| p.trust) {
            let id = p.endpoint_id.to_lowercase();
            if !new.contains(&id) {
                continue;
            }
            if let Err(e) = self.node().trust_paired(&id, true) {
                tracing::warn!(peer = %id, error = %e, "apply authorized trust failed; will retry");
                // Not counted as seen, so the next pass tries again.
                seen.remove(&id);
            }
        }
    }

    /// Handler for `device-paired`; never blocks the event loop.
    pub(crate) fn on_device_paired(self: &Arc<Self>) {
        let svc = self.clone();
        tokio::task::spawn_blocking(move || svc.apply_authorized_trust());
    }

    /// Handler for `device-unpaired` (remote unpair); never blocks the event loop.
    pub(crate) fn on_device_unpaired(self: &Arc<Self>) {
        let svc = self.clone();
        tokio::task::spawn_blocking(move || svc.prune_paired_seen());
    }

    /// This node's pairing code, for the other side's `join`.
    pub fn pairing_code(&self) -> Result<String> {
        self.node().pairing_ticket()
    }

    /// Opens the pairing host (optionally for `ttl_secs`) and returns the code.
    pub async fn host_pairing(&self, ttl_secs: Option<u64>) -> Result<String> {
        if let Some(ttl) = ttl_secs {
            crate::config::check_secs("ttl", ttl, 1)?;
        }
        self.node().start_pairing_host(ttl_secs).await
    }

    /// Closes a pairing window opened by [`Self::host_pairing`].
    pub async fn stop_host_pairing(&self) {
        self.node().stop_pairing_host().await;
    }

    /// Pairs with the host that issued `code`.
    pub async fn join(&self, code: &str) -> Result<()> {
        self.node().join_pairing(code.trim()).await?;
        self.apply_authorized_trust();
        Ok(())
    }

    /// Pair requests waiting here for an answer, and the ones we sent.
    pub fn pair_requests(&self) -> PairRequests {
        let paired = active_paired_ids(&self.node()).unwrap_or_default();
        let unpaired = |id: &str| !paired.contains(&id.to_lowercase());
        PairRequests {
            incoming: (self.pair_book.incoming().into_iter())
                .filter(|r| unpaired(&r.endpoint_id))
                .collect(),
            sent: (self.pair_book.sent().into_iter())
                .filter(|r| unpaired(&r.endpoint_id))
                .collect(),
        }
    }

    /// What [`Self::pair_nearby`] would do with `query`, without doing it.
    pub async fn find_pair_target(&self, query: &str) -> Result<PairTarget> {
        let waiting = self.pair_requests().incoming;
        let (endpoint_id, name) = self.resolve_pair_target(query, &waiting).await?;
        let waiting = waiting
            .iter()
            .any(|r| r.endpoint_id.eq_ignore_ascii_case(&endpoint_id));
        Ok(PairTarget {
            endpoint_id,
            name,
            waiting,
        })
    }

    /// Pairs with a nearby device, for a person at the CLI: accepts its
    /// waiting pair request if it sent one, else sends ours. Both sides
    /// running `dashbeam pair <the other>` pairs them, in either order.
    ///
    /// An unpaired device picks its own name, so a waiting request is
    /// accepted only when a person chose that device: `query` is its
    /// verification code or full endpoint id, or `confirmed` is the endpoint
    /// id of the device whose code a person compared before saying yes.
    pub async fn pair_nearby(
        &self,
        query: &str,
        confirmed: Option<&str>,
    ) -> Result<PairNearbyResult> {
        let waiting = self.pair_requests().incoming;
        let (id, name) = self.resolve_pair_target(query, &waiting).await?;
        if confirmed.is_some_and(|c| !c.eq_ignore_ascii_case(&id)) {
            bail!("\"{query}\" now names a different device; run the command again");
        }
        let is_waiting = waiting
            .iter()
            .any(|r| r.endpoint_id.eq_ignore_ascii_case(&id));
        if is_waiting && !person_chose(query, &id, confirmed) {
            let code = id_label(&id);
            bail!(
                "{name} ({code}) asked to pair; to accept it without a terminal, name it by its verification code: dashbeam pair {code}"
            );
        }
        // Only a request the checks above saw: one arriving meanwhile waits.
        if is_waiting && self.pair_book.take_incoming(&id).is_some() {
            self.node().accept_nearby_invite(&id).await?;
            self.pair_book.settled(&id);
            self.apply_authorized_trust();
            return Ok(PairNearbyResult {
                outcome: PairOutcome::Accepted,
                endpoint_id: id,
                name,
            });
        }
        self.send_pair_request(id, name, true).await
    }

    async fn send_pair_request(
        &self,
        id: String,
        name: String,
        by_person: bool,
    ) -> Result<PairNearbyResult> {
        let delivered = self.node().request_nearby_pair(&id).await?;
        if delivered {
            self.pair_book.note_sent(&id, &name, by_person);
        }
        Ok(PairNearbyResult {
            outcome: if delivered {
                PairOutcome::Requested
            } else {
                PairOutcome::NotDelivered
            },
            endpoint_id: id,
            name,
        })
    }

    /// The `(endpoint id, name)` `query` names among nearby devices and
    /// devices waiting with a pair request.
    async fn resolve_pair_target(
        &self,
        query: &str,
        waiting: &[PairRequest],
    ) -> Result<(String, String)> {
        match self.match_pair_target(query, waiting).await {
            Err(ResolveError::NotFound { .. }) => {}
            found => return found.map_err(|e| anyhow!(e.for_nearby())),
        }
        // A waiting request carries the name its device had when it asked,
        // which can be newer than the one the nearby list holds.
        let refs: Vec<(&str, &str)> = waiting
            .iter()
            .map(|r| (r.endpoint_id.as_str(), r.sender_name.as_str()))
            .collect();
        match resolve_index(&refs, query) {
            Err(ResolveError::NotFound { .. }) => {}
            found => {
                return found
                    .map(|i| {
                        (
                            waiting[i].endpoint_id.clone(),
                            waiting[i].sender_name.clone(),
                        )
                    })
                    .map_err(|e| anyhow!(e.for_nearby()))
            }
        }
        // The list's names are fetched once a minute, so a device renamed
        // since then answers to its new name only after asking it again.
        self.refresh_nearby().await;
        match self.match_pair_target(query, waiting).await {
            Ok(found) => Ok(found),
            Err(ResolveError::NotFound { query }) => {
                if let Ok(d) = self.resolve_paired(&query) {
                    bail!(
                        "already paired with {} ({})",
                        d.display_name,
                        id_label(&d.endpoint_id)
                    );
                }
                Err(anyhow!("no nearby device matches \"{query}\""))
            }
            Err(other) => Err(anyhow!(other.for_nearby())),
        }
    }

    /// `query` among nearby devices, and those waiting with a pair request
    /// that the nearby list has no name for.
    async fn match_pair_target(
        &self,
        query: &str,
        waiting: &[PairRequest],
    ) -> Result<(String, String), ResolveError> {
        let mut entries: Vec<(String, String)> = self
            .list_nearby()
            .await
            .into_iter()
            .map(|d| (d.endpoint_id, d.display_name.unwrap_or_default()))
            .collect();
        for r in waiting {
            match entries
                .iter_mut()
                .find(|(id, _)| id.eq_ignore_ascii_case(&r.endpoint_id))
            {
                Some((_, name)) if name.is_empty() => name.clone_from(&r.sender_name),
                Some(_) => {}
                None => entries.push((r.endpoint_id.clone(), r.sender_name.clone())),
            }
        }
        let refs: Vec<(&str, &str)> = entries
            .iter()
            .map(|(id, name)| (id.as_str(), name.as_str()))
            .collect();
        let i = resolve_index(&refs, query)?;
        Ok(entries.swap_remove(i))
    }

    /// Says no to a waiting pair request (by name or verification code).
    pub async fn decline_pair_request(&self, query: &str) -> Result<PairRequest> {
        let waiting = self.pair_requests().incoming;
        let refs: Vec<(&str, &str)> = waiting
            .iter()
            .map(|r| (r.endpoint_id.as_str(), r.sender_name.as_str()))
            .collect();
        let i = resolve_index(&refs, query).map_err(|e| match e {
            ResolveError::NotFound { query } => {
                anyhow!("no pair request matches \"{query}\"")
            }
            other => anyhow!(other.for_nearby()),
        })?;
        let req = waiting[i].clone();
        self.pair_book.take_incoming(&req.endpoint_id);
        self.node()
            .decline_nearby_invite(&req.endpoint_id, false)
            .await?;
        Ok(req)
    }

    pub fn trust(&self, query: &str, trusted: bool) -> Result<PairedDeviceInfo> {
        let d = self.resolve_paired(query)?;
        // Serialized with `apply_authorized_trust`.
        let _seen = self.paired_seen.lock().expect("paired seen lock");
        self.node().trust_paired(&d.endpoint_id, trusted)
    }

    /// Unpairs a device. Removing it from `pairing.authorized` never unpairs.
    pub async fn forget(&self, query: &str) -> Result<()> {
        let d = self.resolve_paired(query)?;
        self.node().forget_paired(&d.endpoint_id).await?;
        self.prune_paired_seen();
        Ok(())
    }

    /// Sends a pair request for agent callers; gated by
    /// `--dangerously-allow-agent-pairing`. Unlike [`Self::pair_nearby`] it
    /// never accepts a waiting request: that takes a person.
    pub async fn agent_pair_nearby(&self, query: &str) -> Result<bool> {
        self.require_agent_pairing()?;
        let (id, name) = self.resolve_pair_target(query, &[]).await?;
        let r = self.send_pair_request(id, name, false).await?;
        Ok(r.outcome == PairOutcome::Requested)
    }

    /// `trust` for agent callers; gated by `--dangerously-allow-agent-pairing`.
    pub async fn agent_trust(&self, query: &str, trusted: bool) -> Result<PairedDeviceInfo> {
        self.require_agent_pairing()?;
        self.trust(query, trusted)
    }

    fn require_agent_pairing(&self) -> Result<()> {
        if !self.allow_agent_pairing() {
            bail!(AGENT_PAIRING_DISABLED);
        }
        Ok(())
    }

    fn resolve_paired(&self, query: &str) -> Result<PairedDeviceInfo> {
        Ok(resolve_device(&self.list_devices()?, query)?)
    }

    /// Actively paired: a row kept after the other side unpaired doesn't count.
    pub(crate) fn is_paired(&self, endpoint_id: &str) -> bool {
        self.list_devices().is_ok_and(|ds| {
            ds.iter().any(|d| {
                d.pairing_status.is_active() && d.endpoint_id.eq_ignore_ascii_case(endpoint_id)
            })
        })
    }
}

/// Lowercase ids of actively paired devices; `None` if the store can't be read.
pub(crate) fn active_paired_ids(node: &engine::NodeService) -> Option<HashSet<String>> {
    match node.list_paired() {
        Ok(ds) => Some(
            ds.into_iter()
                .filter(|d| d.pairing_status.is_active())
                .map(|d| d.endpoint_id.to_lowercase())
                .collect(),
        ),
        Err(e) => {
            tracing::warn!("could not read paired devices: {e:#}");
            None
        }
    }
}

/// Joins one authorized peer with exponential backoff until paired or shutdown.
async fn join_authorized(
    svc: std::sync::Weak<AgentService>,
    endpoint_id: String,
    relay_url: Option<String>,
    mut stop: watch::Receiver<bool>,
) {
    let code = PairingTicket {
        v: 1,
        kind: PairingTicket::KIND.to_string(),
        endpoint_id: endpoint_id.clone(),
        relay_url,
    }
    .encode();
    let code = match code {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(peer = %endpoint_id, error = %e, "invalid authorized peer; not pairing");
            return;
        }
    };
    let mut delay = BACKOFF_START;
    loop {
        {
            let Some(svc) = svc.upgrade() else { return };
            // The other side may have paired with us in the meantime.
            if svc.is_paired(&endpoint_id) {
                svc.apply_authorized_trust();
                return;
            }
            let attempt = tokio::select! {
                _ = stop.changed() => return,
                r = svc.node().join_pairing(&code) => r,
            };
            match attempt {
                Ok(()) => {
                    svc.apply_authorized_trust();
                    return;
                }
                Err(e) => {
                    tracing::warn!(peer = %endpoint_id, error = %e, "authorized pairing attempt failed")
                }
            }
        }
        tokio::select! {
            _ = stop.changed() => return,
            _ = tokio::time::sleep(delay) => {}
        }
        delay = (delay * 2).min(BACKOFF_CAP);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: usize) -> String {
        format!("{n:064x}")
    }

    #[test]
    fn only_a_person_chooses_a_waiting_pair_request() {
        let a = id(1);
        let code = engine::short_fingerprint(&a).unwrap();
        // Named by what a person copied from the device.
        assert!(person_chose(&a, &a, None));
        assert!(person_chose(&a.to_uppercase(), &a, None));
        assert!(person_chose(&code, &a, None));
        assert!(person_chose(
            &code.to_lowercase().replace('-', ""),
            &a,
            None
        ));
        // Or confirmed after comparing the code.
        assert!(person_chose("Office PC", &a, Some(&a)));
        assert!(person_chose("Office PC", &a, Some(&a.to_uppercase())));
        // A name, an id prefix, or a yes for another device is not enough.
        assert!(!person_chose("Office PC", &a, None));
        assert!(!person_chose(&a[..12], &a, None));
        assert!(!person_chose("Office PC", &a, Some(&id(2))));
    }

    #[test]
    fn waiting_requests_are_capped_and_clipped() {
        let book = PairBook::default();
        for n in 0..MAX_WAITING_PAIR_REQUESTS + 5 {
            book.hold(&id(n), &"x".repeat(500), "laptop");
        }
        let held = book.incoming();
        assert_eq!(held.len(), MAX_WAITING_PAIR_REQUESTS);
        assert!(held
            .iter()
            .all(|r| r.sender_name.chars().count() == MAX_PEER_TEXT_CHARS));
        // A repeat from a held device replaces its entry, evicting nothing.
        let last = id(MAX_WAITING_PAIR_REQUESTS + 4);
        book.hold(&last, "again", "laptop");
        assert_eq!(book.incoming().len(), MAX_WAITING_PAIR_REQUESTS);
    }

    #[test]
    fn a_decline_marks_only_a_request_we_sent() {
        let book = PairBook::default();
        assert!(!book.note_declined(&id(1)));
        book.note_sent(&id(1), "mac", true);
        assert!(book.wanted_by_person(&id(1)));
        assert!(book.note_declined(&id(1)));
        assert!(!book.wanted_by_person(&id(1)));
        book.note_sent(&id(2), "bot", false);
        assert!(!book.wanted_by_person(&id(2)));
    }
}
