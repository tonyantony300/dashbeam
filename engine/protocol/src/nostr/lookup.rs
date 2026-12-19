//! The iroh [`AddressLookup`] implementation for Nostr relays.
//!
//! Publish and resolve are both fire-and-forget from iroh's point of view:
//! `publish` never blocks the endpoint, and `resolve` returns a stream that
//! stops its work the moment it is dropped.
//!
//! Design choices that matter more than they look:
//!
//! - **Relay failures never surface as stream errors.** A lookup that fails
//!   everywhere is an empty stream ("not found"), not a connection error, so one
//!   dead relay cannot poison a lookup another relay could answer.
//! - **First answer opens a short grace window.** A slower relay may hold a
//!   fresher record than the one that answered first, so we keep listening
//!   briefly afterwards and return the newest `ts`.
//! - **Nothing is trusted on arrival.** The event signature, the `d` tag, the
//!   record signature against the *requested* endpoint id, and the validity
//!   window are all checked before an address is returned.
//! - **Publishing is coalesced.** iroh reports every address change; a single
//!   task debounces them into one fan-out so startup does not publish five
//!   times and a roaming laptop does not publish on every path.
//! - **Only the publisher publishes.** A lookup can be built [`resolve_only`],
//!   which is what a receiver uses: accepting a ticket should never announce
//!   this device.
//! - **A replaced publisher stops.** The publisher task holds a weak handle and
//!   exits when its lookup is dropped, so a discovery reconfigure cannot leave a
//!   worker signing and republishing to the relays the user just removed.
//! - **Only the lookup owns teardown.** `NostrLookup` is not `Clone`: a resolve
//!   carries just the shared relays and cache (`ResolveState`), so finishing or
//!   abandoning a lookup never closes the publisher it belongs to.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use iroh::address_lookup::{
    AddressLookup, AddressLookupBuilder, EndpointData, EndpointInfo, Error as LookupError, Item,
};
use iroh::{EndpointId, RelayUrl};
use n0_future::{
    stream::{self, Boxed},
    task::AbortOnDropHandle,
    time, StreamExt,
};
use tokio::sync::{mpsc, Notify};
use tracing::debug;
use url::Url;

use super::event::{build_record_event, NostrEvent};
use super::relays::MAX_RELAYS;
use super::wire::{deadline_after, Filter, RelayClient, RelayError, RelayTarget};
use super::{
    accept_record, discovery_tag, EndpointRecord, KIND_ENDPOINT_RECORD, RECORD_TTL_SECS,
    REPUBLISH_SECS,
};

/// Provenance string attached to every [`Item`] this lookup produces.
pub const PROVENANCE: &str = "nostr";

/// Per-operation budget when talking to one relay.
const RELAY_TIMEOUT: Duration = Duration::from_secs(6);

/// How long to keep listening after the first answer for a fresher record.
const GRACE: Duration = Duration::from_millis(300);

/// How long address changes are collected before one publish fan-out.
const PUBLISH_DEBOUNCE: Duration = Duration::from_secs(2);

/// How long a resolved result is reused before the relays are asked again.
const CACHE_TTL: Duration = Duration::from_secs(60);

/// Lets the lookup's drop reach work it started elsewhere.
///
/// The publisher loop already notices a dropped lookup through the failed
/// `Weak` upgrade. In-flight relay fan-out tasks cannot wait for that: they are
/// connecting or writing to a relay at the moment the endpoint is replaced, so
/// they hold a clone of this handle (not of `Inner`) and stop instead of
/// finishing a publish to a relay the lookup no longer owns.
#[derive(Debug, Default)]
struct Shutdown {
    closed: std::sync::atomic::AtomicBool,
    notify: Notify,
}

impl Shutdown {
    fn is_closed(&self) -> bool {
        self.closed.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Wakes every task waiting on this handle.
    fn close(&self) {
        self.closed.store(true, std::sync::atomic::Ordering::SeqCst);
        // `notify_waiters` wakes tasks that are registered; it leaves no permit,
        // so [`Self::closed`] re-checks `is_closed` on every poll instead of
        // relying on a permit from `notify_one`.
        self.notify.notify_waiters();
    }

    /// Resolves once the lookup this handle belongs to is gone.
    async fn closed(&self) {
        // The `notified()` future lives across polls, so a `close()` that lands
        // between two polls is caught by the `is_closed` re-check at the top of
        // the next poll rather than being lost.
        let mut registered = Box::pin(self.notify.notified());
        futures_lite::future::poll_fn(move |cx| {
            use std::future::Future;
            if self.is_closed() {
                return std::task::Poll::Ready(());
            }
            if registered.as_mut().poll(cx).is_ready() {
                return std::task::Poll::Ready(());
            }
            std::task::Poll::Pending
        })
        .await;
    }
}

/// What a resolve needs from its lookup: the relay list and the resolved-item
/// cache.
///
/// A resolve runs in its own task (`AddressLookup::resolve`), and that task used
/// to be handed a clone of `NostrLookup` — whose `Drop` closes the shared
/// shutdown. A finished or abandoned resolve then stopped the publisher of a
/// lookup that was still live. The task gets only this handle instead, so no
/// clone of the owner ever reaches the relays, and an in-flight resolve does not
/// keep the publisher's `Inner` alive after the lookup is dropped.
struct ResolveState {
    relays: Vec<Url>,
    /// Resolved items, keyed by endpoint. Stores the record's own signed expiry so a
    /// cached entry never outlives it, independent of the cache age.
    cache: std::sync::Mutex<std::collections::HashMap<EndpointId, CachedItem>>,
}

/// Wrapper so `Debug` output never prints relay URLs.
struct RelayListDebug<'a>(&'a [Url]);

impl std::fmt::Debug for RelayListDebug<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{} relay(s) redacted]", self.0.len())
    }
}

impl std::fmt::Debug for ResolveState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResolveState")
            .field("relays", &RelayListDebug(&self.relays))
            .finish_non_exhaustive()
    }
}

/// The most recent data iroh reported and a revision that advances with each
/// accepted publish. The publisher uses the revision to tell a real change
/// from a stale wake-up; `Notify` alone stores permits even for changes that
/// already made it into the last snapshot.
#[derive(Debug, Default)]
struct Latest {
    data: Option<EndpointData>,
    revision: u64,
}

#[derive(Debug)]
struct Inner {
    secret: iroh::SecretKey,
    /// The relays and the cache, shared with every resolve this lookup started.
    resolve: Arc<ResolveState>,
    /// Publish direct `ip:port` addresses as well as the home relay.
    direct_addrs: bool,
    /// `false` for a receiver: resolve only, never announce.
    publishes: bool,
    /// The most recent data iroh reported, ready for the publisher task.
    latest: std::sync::Mutex<Latest>,
    /// Wakes the publisher to start a debounce window.
    ///
    /// Shared with the publisher task so it can keep waiting while holding only
    /// a `std::sync::Weak` reference to this `Inner`; see
    /// [`NostrLookup::start_publisher`].
    dirty: Arc<Notify>,
    /// Tells in-flight relay fan-out tasks that this lookup has been dropped.
    shutdown: Arc<Shutdown>,

    /// Set once the publisher loop is running.
    publisher_started: std::sync::atomic::AtomicBool,
    /// How often the publisher republishes on its own. Production uses
    /// [`REPUBLISH_SECS`]; tests compress it so a leaked worker's next tick is
    /// observable.
    republish: Duration,
    /// How many times the publisher actually attempted a fan-out (test-only).
    #[cfg(test)]
    publish_attempts: std::sync::atomic::AtomicUsize,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Wake a parked publisher so it can observe the failed upgrade and exit
        // now instead of sleeping out the republish interval. `notify_one`
        // stores a permit when the task has not registered yet, so the wakeup
        // cannot be lost in the drop-before-first-poll race.
        self.dirty.notify_one();
        // Stop relay fan-out tasks still connecting or waiting for an OK.
        self.shutdown.close();
    }
}

impl Inner {
    /// Builds the record to publish from iroh's data, or `None` when there is
    /// nothing worth publishing yet.
    fn record_from(&self, data: &EndpointData) -> Option<EndpointRecord> {
        let relay_url = data.relay_urls().next().map(|u| u.to_string());
        let addrs = if self.direct_addrs {
            data.ip_addrs().map(|a| a.to_string()).collect()
        } else {
            Vec::new()
        };
        if relay_url.is_none() && addrs.is_empty() {
            return None;
        }
        Some(EndpointRecord::new(
            relay_url,
            addrs,
            now_secs(),
            RECORD_TTL_SECS,
        ))
    }
}

/// Builds a [`NostrLookup`], registered on the endpoint like any other address
/// lookup service.
pub struct NostrLookupBuilder {
    relays: Vec<Url>,
    secret: iroh::SecretKey,
    direct_addrs: bool,
    publishes: bool,
}

impl std::fmt::Debug for NostrLookupBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NostrLookupBuilder")
            .field("relays", &RelayListDebug(&self.relays))
            .field("direct_addrs", &self.direct_addrs)
            .field("publishes", &self.publishes)
            .finish_non_exhaustive()
    }
}

impl NostrLookupBuilder {
    /// A lookup that publishes this device's addresses and resolves peers.
    pub fn new(relays: Vec<Url>, secret: iroh::SecretKey) -> Self {
        Self {
            relays,
            secret,
            direct_addrs: false,
            publishes: true,
        }
    }

    /// A lookup that only resolves peers.
    ///
    /// Used by the receive path: a device accepting a ticket must not announce
    /// itself, and has no addresses worth publishing until it shares something.
    pub fn resolve_only(relays: Vec<Url>, secret: iroh::SecretKey) -> Self {
        Self {
            relays,
            secret,
            direct_addrs: false,
            publishes: false,
        }
    }

    /// Publish direct addresses as well as the home relay.
    ///
    /// Off by default: the relay URL alone is enough to reach a peer through
    /// hole punching, while IP addresses reveal location.
    pub fn publish_direct_addrs(mut self, enabled: bool) -> Self {
        self.direct_addrs = enabled;
        self
    }
}

impl AddressLookupBuilder for NostrLookupBuilder {
    fn into_address_lookup(
        self,
        _endpoint: &iroh::Endpoint,
    ) -> Result<impl AddressLookup, iroh::address_lookup::AddressLookupBuilderError> {
        let relays: Vec<Url> = self
            .relays
            .into_iter()
            .filter(|url| matches!(url.scheme(), "wss" | "ws"))
            .take(MAX_RELAYS)
            .collect();
        Ok(NostrLookup::new_inner(
            relays,
            self.secret,
            self.direct_addrs,
            self.publishes,
        ))
    }
}

/// The address lookup service handed to iroh.
///
/// This is the one owner of the lookup's teardown. It is deliberately not
/// `Clone`: a resolve runs on its own task with a [`ResolveState`] handle, so a
/// finished or abandoned resolve cannot close the publisher of a lookup that is
/// still live. Dropping the lookup closes it for good — `Inner` may outlive it
/// for a moment while iroh's endpoint teardown holds its own handle, and the
/// in-flight work it started must not treat that window as still alive.
#[derive(Debug)]
pub struct NostrLookup {
    inner: Arc<Inner>,
}

impl Drop for NostrLookup {
    fn drop(&mut self) {
        // A reconfigure means "this lookup is done": the publisher loop and the
        // relay fan-out stop now rather than at `Inner`'s drop.
        self.inner.shutdown.close();
        // Wake a parked publisher so it re-checks `shutdown` and exits now
        // instead of after its next republish interval, even if iroh keeps
        // `Inner` alive a moment longer than this drop.
        self.inner.dirty.notify_one();
    }
}

impl NostrLookup {
    /// A lookup that publishes and resolves.
    pub fn new(relays: Vec<Url>, secret: iroh::SecretKey, direct_addrs: bool) -> Self {
        Self::new_inner(relays, secret, direct_addrs, true)
    }

    /// A lookup that only resolves. See [`NostrLookupBuilder::resolve_only`].
    pub fn resolve_only(relays: Vec<Url>, secret: iroh::SecretKey) -> Self {
        Self::new_inner(relays, secret, false, false)
    }

    fn new_inner(
        relays: Vec<Url>,
        secret: iroh::SecretKey,
        direct_addrs: bool,
        publishes: bool,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                secret: secret.clone(),
                resolve: Arc::new(ResolveState {
                    relays,
                    cache: std::sync::Mutex::new(std::collections::HashMap::new()),
                }),
                direct_addrs,
                publishes,
                latest: std::sync::Mutex::new(Latest::default()),
                dirty: Arc::new(Notify::new()),
                shutdown: Arc::new(Shutdown::default()),

                publisher_started: std::sync::atomic::AtomicBool::new(false),
                republish: Duration::from_secs(REPUBLISH_SECS),
                #[cfg(test)]
                publish_attempts: std::sync::atomic::AtomicUsize::new(0),
            }),
        }
    }

    /// The relays this lookup talks to.
    pub fn relays(&self) -> &[Url] {
        &self.inner.resolve.relays
    }

    /// Whether this lookup announces the device.
    pub fn publishes(&self) -> bool {
        self.inner.publishes
    }

    /// Whether the publisher loop has been started (test-only introspection).
    #[cfg(test)]
    pub(crate) fn publisher_started(&self) -> bool {
        self.inner
            .publisher_started
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// How many fan-out attempts the publisher made (test-only introspection).
    #[cfg(test)]
    pub(crate) fn publish_attempts(&self) -> usize {
        self.inner
            .publish_attempts
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// A weak handle for asserting that the publisher does not retain a
    /// replaced lookup (test-only introspection).
    #[cfg(test)]
    fn inner_weak(&self) -> std::sync::Weak<Inner> {
        Arc::downgrade(&self.inner)
    }

    /// Builds a lookup around an already-shared `Inner`, so a test can drop the
    /// lookup while holding its own `Arc` — the teardown window a real
    /// reconfigure only has fleetingly (test-only).
    #[cfg(test)]
    fn from_inner(inner: &Arc<Inner>) -> Self {
        Self {
            inner: Arc::clone(inner),
        }
    }

    /// Overrides the self-republish interval. Production keeps
    /// [`REPUBLISH_SECS`]; tests compress time so a worker that outlives its
    /// lookup is caught within a test budget.
    #[cfg(test)]
    fn with_republish_interval(mut self, every: Duration) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("a lookup has no clones before its publisher starts")
            .republish = every;
        self
    }

    /// Starts the publisher loop. Only the first call per lookup does anything.
    ///
    /// The loop holds a `Weak` reference, never a strong one across its wait:
    /// a discovery reconfigure replaces the lookup, and the worker must observe
    /// the failed upgrade and exit instead of signing and publishing to the
    /// relays the user just removed. The shared `dirty` handle keeps the wakeup
    /// channel alive without keeping the lookup alive.
    fn start_publisher(&self) {
        if !self.inner.publishes {
            return;
        }
        if self
            .inner
            .publisher_started
            .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            return;
        }
        let weak = Arc::downgrade(&self.inner);
        let dirty = self.inner.dirty.clone();
        let republish_every = self.inner.republish;
        let shutdown = self.inner.shutdown.clone();
        let notify: Arc<Notify> = dirty.clone();
        tokio::spawn(async move {
            let mut republish_at = time::Instant::now() + republish_every;
            let mut published_revision = 0u64;
            loop {
                // Leave before parking if the lookup went away while we were
                // publishing; otherwise this worker would idle for a whole
                // republish interval after a reconfigure. `shutdown` covers the
                // moment iroh's teardown still holds the last strong handle.
                if weak.strong_count() == 0 || shutdown.is_closed() {
                    debug!("nostr publisher exiting: its lookup was dropped");
                    return;
                }
                // Wake on the next address change, the next republish, or the
                // lookup being dropped. `Notify` is only a hint: a permit can
                // survive a change that was already included in a snapshot, so
                // the revision decides whether there is work to debounce.
                let until_republish = republish_at.saturating_duration_since(time::Instant::now());
                let timed_out = {
                    let until_republish = time::sleep(until_republish);
                    tokio::pin!(until_republish);
                    let mut changed = Box::pin(notify.notified());
                    futures_lite::future::poll_fn(|cx| {
                        use std::future::Future;
                        if until_republish.as_mut().poll(cx).is_ready() {
                            return std::task::Poll::Ready(true);
                        }
                        if changed.as_mut().poll(cx).is_ready() {
                            return std::task::Poll::Ready(false);
                        }
                        std::task::Poll::Pending
                    })
                    .await
                };
                if !timed_out {
                    if weak.strong_count() == 0 || shutdown.is_closed() {
                        debug!("nostr publisher exiting: its lookup was dropped");
                        return;
                    }
                    let current_revision = {
                        let Some(inner) = weak.upgrade().filter(|_| !shutdown.is_closed()) else {
                            debug!("nostr publisher exiting: its lookup was dropped");
                            return;
                        };
                        let latest = inner.latest.lock().unwrap_or_else(|p| p.into_inner());
                        latest.revision
                    };
                    // A notification for data already in the last snapshot
                    // must not start another debounce and fan-out.
                    if current_revision == published_revision {
                        continue;
                    }
                    // Address changed: coalesce the burst before publishing.
                    // A drop notification wakes us too, so leave now rather
                    // than sleeping the debounce out after a reconfigure. Only
                    // the shared wake handle is held across this sleep.
                    time::sleep(PUBLISH_DEBOUNCE).await;
                }
                // Upgrade only for the work itself. Holding this handle across
                // the wait is what used to keep a replaced lookup alive forever.
                // A `shutdown` that closed while we slept means the lookup was
                // dropped even if its `Inner` is still held by endpoint teardown.
                let Some(inner) = weak.upgrade().filter(|_| !shutdown.is_closed()) else {
                    debug!("nostr publisher exiting: its lookup was dropped");
                    return;
                };
                republish_at = time::Instant::now() + republish_every;
                let (data, revision) = {
                    let latest = inner.latest.lock().unwrap_or_else(|p| p.into_inner());
                    (latest.data.clone(), latest.revision)
                };
                published_revision = revision;
                let Some(data) = data else { continue };
                Self::publish_now(&inner, &data);
            }
        });
    }

    /// Publishes to every relay in parallel; failures are logged, not raised.
    ///
    /// One deadline covers the relay's connect, publish, and close, and every
    /// relay gets the same deadline so a slow one cannot stretch the fan-out.
    /// All of it stops the moment the lookup is dropped: a task still
    /// connecting or waiting for `OK` must not deliver the event to a relay
    /// the endpoint no longer owns.
    async fn publish_all(relays: Vec<Url>, event: NostrEvent, shutdown: Arc<Shutdown>) {
        let deadline = deadline_after(RELAY_TIMEOUT);
        let mut handles = Vec::with_capacity(relays.len());
        for url in relays {
            let event = event.clone();
            let shutdown = shutdown.clone();
            handles.push(tokio::spawn(async move {
                let outcome = Self::run_until_dropped(
                    Self::publish_one(url, &event, deadline, shutdown.clone()),
                    shutdown.clone(),
                )
                .await;
                if let Err(err) = outcome {
                    // Fixed failure code only: never the URL or wire text.
                    debug!("nostr publish failed: code={}", err.code());
                }
            }));
        }
        for handle in handles {
            let _ = handle.await;
        }
    }

    /// Runs `work` until it finishes, or reports cancellation the moment the
    /// lookup is dropped — whichever comes first. Polled on every wake-up so a
    /// relay that answers *after* the drop is still not published to.
    async fn run_until_dropped<F>(work: F, shutdown: Arc<Shutdown>) -> Result<(), RelayError>
    where
        F: std::future::Future<Output = Result<(), RelayError>>,
    {
        // Both futures are pinned once, outside the closure: polling a rebuilt
        // future would restart the connect on every wake.
        let mut work = std::pin::pin!(work);
        let mut closed = std::pin::pin!(shutdown.closed());
        futures_lite::future::poll_fn(|cx| {
            use std::future::Future;
            if let std::task::Poll::Ready(result) = work.as_mut().poll(cx) {
                return std::task::Poll::Ready(result);
            }
            if closed.as_mut().poll(cx).is_ready() {
                return std::task::Poll::Ready(Err(RelayError::Cancelled));
            }
            std::task::Poll::Pending
        })
        .await
    }

    /// One relay: connect, send, wait for `OK`, close. If the lookup is dropped
    /// between the connect and the close, the socket is dropped instead of
    /// sending the event.
    async fn publish_one(
        url: Url,
        event: &NostrEvent,
        deadline: time::Instant,
        shutdown: Arc<Shutdown>,
    ) -> Result<(), RelayError> {
        let mut client = RelayClient::connect(RelayTarget::new(url), deadline).await?;
        if shutdown.is_closed() {
            return Err(RelayError::Cancelled);
        }
        client.publish(event, deadline).await?;
        if !shutdown.is_closed() {
            client.close(deadline).await;
        }
        Ok(())
    }

    /// Signs and fans out one record. The fan-out tasks carry the event, relay
    /// URLs and the shutdown handle, never a strong handle to the lookup.
    fn publish_now(inner: &Inner, data: &EndpointData) {
        let Some(record) = inner.record_from(data) else {
            return;
        };
        let Ok((event, _body)) = build_record_event(&inner.secret, &record, now_secs()) else {
            debug!("nostr: could not build a record event");
            return;
        };
        #[cfg(test)]
        inner
            .publish_attempts
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let relays = inner.resolve.relays.clone();
        tokio::spawn(Self::publish_all(relays, event, inner.shutdown.clone()));
    }
}

impl ResolveState {
    /// The best record any relay returns for `endpoint_id`, or `None`.
    ///
    /// A dead relay, a rejected event, or an expired record all collapse to the
    /// same "not found": the caller decides what to do with it.
    async fn resolve(&self, endpoint_id: EndpointId) -> Option<(Item, u64)> {
        let tag = discovery_tag(&endpoint_id);
        if self.relays.is_empty() {
            return None;
        }
        let relays = self.relays.clone();

        // One deadline for the parent and every worker. A worker must not hold
        // its socket for a fresh RELAY_TIMEOUT after the parent has stopped
        // listening; each step gets whatever budget is left.
        let deadline = deadline_after(RELAY_TIMEOUT + GRACE);
        let (tx, mut rx) = mpsc::channel::<Option<EndpointRecord>>(MAX_RELAYS);
        // All workers stop when this function returns, however it returns:
        // dropping a stream used to leave a silent relay's socket open until
        // its own timeout ran out.
        let _workers = AbortOnDropHandle::new(tokio::spawn(async move {
            let mut workers = tokio::task::JoinSet::new();
            for url in relays {
                let tag = tag.clone();
                let tx = tx.clone();
                workers.spawn(async move {
                    let best = query_one_relay(url, &endpoint_id, &tag, deadline).await;
                    let _ = tx.send(best).await;
                });
            }
            drop(tx);
            while workers.join_next().await.is_some() {}
        }));

        let mut best: Option<EndpointRecord> = None;
        let mut grace_deadline: Option<time::Instant> = None;
        loop {
            let now = time::Instant::now();
            let budget = match grace_deadline {
                Some(until) => until.saturating_duration_since(now),
                None => deadline.saturating_duration_since(now),
            };
            if budget.is_zero() {
                break;
            }
            let Ok(maybe) = time::timeout(budget, rx.recv()).await else {
                break;
            };
            let Some(candidate) = maybe else { break };
            // Only records that can actually produce an address take part in the
            // ranking: a newer record with neither a relay nor addresses would win
            // on `ts` and then yield nothing, hiding a usable one from another
            // relay.
            if let Some(record) = candidate {
                if record_to_item(endpoint_id, &record).is_some()
                    && best.as_ref().is_none_or(|b| record.ts > b.ts)
                {
                    best = Some(record);
                }
                grace_deadline.get_or_insert_with(|| time::Instant::now() + GRACE);
            }
        }
        let record = best?;
        let item = record_to_item(endpoint_id, &record)?;
        Some((item, record.exp))
    }

    /// A cached hit, if it is still both fresh and unexpired.
    ///
    /// Misses are never cached: a peer that publishes a moment after we looked
    /// would otherwise stay invisible for the whole cache TTL. The signed `exp`
    /// is checked too, so a record accepted just before it lapsed is not served
    /// from the cache long after.
    fn cache_get(&self, endpoint_id: &EndpointId) -> Option<Item> {
        let now = now_secs();
        let cache = self.cache.lock().unwrap_or_else(|p| p.into_inner());
        cache
            .get(endpoint_id)
            .filter(|cached| cached.at.elapsed() < CACHE_TTL && cached.exp > now)
            .map(|cached| cached.item.clone())
    }

    fn cache_put(&self, endpoint_id: EndpointId, item: Item, exp: u64) {
        let mut cache = self.cache.lock().unwrap_or_else(|p| p.into_inner());
        if cache.len() > 256 {
            cache.clear();
        }
        cache.insert(
            endpoint_id,
            CachedItem {
                at: time::Instant::now(),
                item,
                exp,
            },
        );
    }
}

/// A resolved item, with the record's own signed expiry for the cache.
#[derive(Debug)]
struct CachedItem {
    at: time::Instant,
    item: Item,
    /// Unix seconds; the record is not served from the cache past this.
    exp: u64,
}

/// Queries one relay and returns its newest accepted record for `endpoint_id`.
///
/// Connect and query share the caller's `deadline`, so a relay that connects
/// quickly and then goes silent cannot outlive the window the parent listens
/// for, and one that connects slowly is not then given a second full budget.
async fn query_one_relay(
    url: Url,
    endpoint_id: &EndpointId,
    tag: &str,
    deadline: time::Instant,
) -> Option<EndpointRecord> {
    let mut client = match RelayClient::connect(RelayTarget::new(url), deadline).await {
        Ok(client) => client,
        Err(err) => {
            debug!("nostr resolve failed: code={}", err.code());
            return None;
        }
    };
    let filter = Filter::for_tag(KIND_ENDPOINT_RECORD, tag);
    let events = match client.query(&filter, deadline).await {
        Ok(events) => events,
        Err(err) => {
            debug!("nostr resolve failed: code={}", err.code());
            Vec::new()
        }
    };
    client.close(deadline).await;
    // Only records that can produce an address take part in the ranking, as in
    // the cross-relay loop above: a newer record with neither a relay nor
    // addresses would otherwise win on `ts` and yield nothing while an older
    // usable record from the same relay was discarded.
    events
        .into_iter()
        .filter_map(|event| accept_from_event(endpoint_id, tag, &event))
        .filter(|record| record_to_item(*endpoint_id, record).is_some())
        .max_by_key(|record| record.ts)
}

/// Turns a relay event into a trusted record, or rejects it.
fn accept_from_event(
    endpoint_id: &EndpointId,
    expected_tag: &str,
    event: &NostrEvent,
) -> Option<EndpointRecord> {
    if event.kind != KIND_ENDPOINT_RECORD {
        return None;
    }
    if event.d_tag() != Some(expected_tag) {
        debug!("nostr: ignoring an event with an unexpected d tag");
        return None;
    }
    if event.verify().is_err() {
        debug!("nostr: ignoring an unverified event");
        return None;
    }
    let record_sig = event.record_signature()?;
    match accept_record(
        endpoint_id,
        event.content.as_bytes(),
        record_sig,
        now_secs(),
    ) {
        Ok(record) => Some(record),
        Err(_) => {
            debug!("nostr: ignoring an invalid record");
            None
        }
    }
}

fn record_to_item(endpoint_id: EndpointId, record: &EndpointRecord) -> Option<Item> {
    let mut info = EndpointInfo::new(endpoint_id);
    let mut any = false;
    let parsed_relays: Vec<RelayUrl> = record
        .relay_url
        .iter()
        .filter_map(|relay| relay.parse::<RelayUrl>().ok())
        .collect();
    for relay in parsed_relays {
        info = info.with_relay_url(relay);
        any = true;
    }
    let addrs: Vec<std::net::SocketAddr> = record
        .addrs
        .iter()
        .filter_map(|a| a.parse().ok())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if !addrs.is_empty() {
        info = info.with_ip_addrs(addrs);
        any = true;
    }
    if !any {
        return None;
    }
    Some(Item::new(info, PROVENANCE, Some(record.ts * 1_000_000)))
}

impl AddressLookup for NostrLookup {
    fn publish(&self, data: &EndpointData) {
        if !self.inner.publishes {
            return;
        }
        {
            let mut latest = self.inner.latest.lock().unwrap_or_else(|p| p.into_inner());
            // iroh can report partial data (before the home relay exists);
            // never let that blank out a record we already have.
            if data.relay_urls().next().is_none() && data.ip_addrs().next().is_none() {
                return;
            }
            latest.data = Some(data.clone());
            latest.revision = latest.revision.wrapping_add(1);
        }
        self.start_publisher();
        self.inner.dirty.notify_one();
    }

    fn resolve(&self, endpoint_id: EndpointId) -> Option<Boxed<Result<Item, LookupError>>> {
        // Only the shared resolve state crosses into the task, never a handle to
        // the lookup's owner: that drop is what stops the publisher.
        let this = Arc::clone(&self.inner.resolve);
        if let Some(cached) = this.cache_get(&endpoint_id) {
            return Some(stream::iter(std::iter::once(Ok(cached))).boxed());
        }
        // Misses are not cached, so a repeat lookup always re-queries: a peer that
        // published a moment after the previous attempt must stay findable.
        let (tx, rx) = mpsc::channel::<Result<Item, LookupError>>(4);
        let task = tokio::spawn(async move {
            if let Some((item, exp)) = this.resolve(endpoint_id).await {
                this.cache_put(endpoint_id, item.clone(), exp);
                let _ = tx.send(Ok(item)).await;
            }
        });
        // Dropping the stream drops the handle, which aborts the task and with
        // it every in-flight relay query. The cache entry is filled by any
        // resolve that runs to completion, so abandoning a lookup is cheap.
        let task = AbortOnDropHandle::new(task);
        let stream = stream::unfold((rx, task), |(mut rx, task)| async move {
            let item = rx.recv().await?;
            Some((item, (rx, task)))
        });
        Some(stream.boxed())
    }
}

/// Unix seconds. Discovery does not need sub-second precision.
pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
