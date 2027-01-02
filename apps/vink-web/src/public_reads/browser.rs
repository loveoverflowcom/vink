//! Browser tab owner for READ-02 public reads (`/api/v1/works` and `/api/v1/works/{id}/reader`).
//!
//! Wires the pure coordinator and async sequencing driver to Leptos reactive triggers, a single
//! tab scheduler timer, the shared `read_events` listener set, `public_transport`, and the
//! gated `public_persistence` browser adapter. Never compiled under SSR.

use std::cell::RefCell;
use std::collections::BTreeMap;

use futures_channel::oneshot;
use leptos::prelude::*;
use wasm_bindgen::{JsCast, closure::Closure};

use super::coordinator::{Coordinator, Effects, LoadStart, PageFence, Reply, WaiterId};
use super::driver::{self, PublicFetch, StoragePort, TabHost};
use crate::contract::{ReaderResponse, WorkList};
use crate::freshness::{LoadError, Millis, Outcome, Policy, Status, Ticket, Trigger};
use crate::public_persistence::{self, Envelope, RestoreRead};
use crate::public_snapshot::{PublicKey, Snapshot, reader_snapshot};
use crate::public_transport::fetch_public;

struct Owner {
    coord: Coordinator,
    channels: BTreeMap<WaiterId, oneshot::Sender<Reply>>,
    #[cfg(feature = "perf-probe")]
    fetch_starts: u64,
    #[cfg(feature = "perf-probe")]
    fetch_finishes: u64,
    timer: Option<i32>,
    tick: Option<Closure<dyn FnMut()>>,
    listener: Option<u64>,
    storage_lease: Option<public_persistence::browser::Lease>,
}

thread_local! {
    static OWNER: RefCell<Owner> = RefCell::new(Owner {
        coord: Coordinator::new(Policy::V1),
        channels: BTreeMap::new(),
        #[cfg(feature = "perf-probe")]
        fetch_starts: 0,
        #[cfg(feature = "perf-probe")]
        fetch_finishes: 0,
        timer: None,
        tick: None,
        listener: None,
        storage_lease: None,
    });
    static CHANGED: ArcTrigger = ArcTrigger::new();
}

/// Never hold the borrow across a reactive notification, a spawn or a send.
fn with<R>(f: impl FnOnce(&mut Owner) -> R) -> R {
    OWNER.with(|owner| f(&mut owner.borrow_mut()))
}

struct BrowserFetch;

impl PublicFetch for BrowserFetch {
    async fn fetch(&self, key: &PublicKey) -> Outcome<Snapshot> {
        match key {
            PublicKey::Works(_) => fetch_public::<WorkList>(&key.path())
                .await
                .map(Snapshot::Works),
            PublicKey::Reader(_) => fetch_public::<ReaderResponse>(&key.path())
                .await
                .map(reader_snapshot),
        }
    }
}

struct BrowserStorage;

impl StoragePort for BrowserStorage {
    type Lease = public_persistence::browser::Lease;

    fn enabled(&self) -> bool {
        public_persistence::ENABLED
    }

    async fn capture(&self) -> Option<Self::Lease> {
        public_persistence::browser::capture().await
    }

    async fn current(&self, lease: &Self::Lease) -> Option<bool> {
        public_persistence::browser::current(lease).await
    }

    async fn read(&self, lease: &Self::Lease, key: &PublicKey, origin: &str) -> RestoreRead {
        public_persistence::browser::read(lease, key, origin).await
    }

    async fn write(&self, lease: &Self::Lease, envelope: &Envelope) -> bool {
        public_persistence::browser::write(lease, envelope).await
    }

    async fn barrier(&self, work_id: Option<String>) -> bool {
        public_persistence::browser::barrier(work_id).await
    }
}

struct BrowserHost;

impl TabHost<public_persistence::browser::Lease> for BrowserHost {
    fn now(&self) -> Millis {
        now()
    }

    fn wall_ms(&self) -> u64 {
        js_sys::Date::now() as u64
    }

    fn visible(&self) -> bool {
        visible()
    }

    fn origin(&self) -> String {
        window().location().origin().unwrap_or_default()
    }

    fn random(&self) -> f64 {
        js_sys::Math::random()
    }

    fn storage_generation(&self) -> u64 {
        with(|owner| owner.coord.page_fence().storage)
    }

    fn storage_lease(&self) -> Option<public_persistence::browser::Lease> {
        with(|owner| owner.storage_lease.clone())
    }

    fn install_storage_lease_if_empty(&self, lease: Option<public_persistence::browser::Lease>) {
        with(|owner| {
            if owner.storage_lease.is_none() {
                owner.storage_lease = lease;
            }
        });
    }

    fn is_current(&self, key: &PublicKey, ticket: Ticket) -> bool {
        with(|owner| owner.coord.store.is_current(key, ticket))
    }

    fn finish_fetch(
        &self,
        key: PublicKey,
        ticket: Ticket,
        outcome: Outcome<Snapshot>,
        at: Millis,
        random: f64,
        visible: bool,
    ) -> Effects {
        #[cfg(feature = "perf-probe")]
        with(|owner| owner.fetch_finishes += 1);
        with(|owner| {
            owner
                .coord
                .finish(key, ticket, outcome, at, random, visible)
        })
    }

    fn apply_storage_barrier(&self, at: Millis, visible: bool) -> Effects {
        with(|owner| {
            owner.storage_lease = None;
            owner.coord.storage_barrier(at, visible)
        })
    }

    fn apply_restore(
        &self,
        key: &PublicKey,
        ticket: Ticket,
        snapshot: Snapshot,
        age: Millis,
        max_display_age: Option<Millis>,
        at: Millis,
    ) -> Effects {
        with(|owner| {
            owner
                .coord
                .restore(key, ticket, snapshot, age, max_display_age, at)
        })
    }

    fn record_fetch_finished(&self) {
        #[cfg(feature = "perf-probe")]
        with(|owner| owner.fetch_finishes += 1);
    }

    fn apply_effects(&self, effects: Effects) {
        apply_effects(effects);
    }
}

pub(super) fn page_fence() -> PageFence {
    CHANGED.with(|trigger| trigger.track());
    with(|owner| owner.coord.page_fence())
}

fn changed() {
    CHANGED.with(|trigger| trigger.notify());
}

fn now() -> Millis {
    window().performance().map(|p| p.now()).unwrap_or(0.0)
}

fn visible() -> bool {
    document().visibility_state() != web_sys::VisibilityState::Hidden
}

/// Lower bound for when the server read the snapshot this page hydrated with: the
/// navigation start (`performance.now()` = 0). A back/forward document may come from the
/// HTTP cache with unknown age, so it is treated as stale.
#[cfg(not(feature = "csr"))]
fn rendered_at() -> Millis {
    let back_forward = window()
        .performance()
        .map(|p| p.get_entries_by_type("navigation").get(0))
        .and_then(|entry| js_sys::Reflect::get(&entry, &"type".into()).ok())
        .and_then(|kind| kind.as_string())
        .is_some_and(|kind| kind == "back_forward");
    if back_forward {
        Millis::NEG_INFINITY
    } else {
        0.0
    }
}

struct WaiterGuard {
    key: PublicKey,
    id: WaiterId,
    resource: Ticket,
    settled: bool,
}

impl Drop for WaiterGuard {
    fn drop(&mut self) {
        if !self.settled {
            let id = self.id;
            let key = self.key.clone();
            with(|owner| {
                owner.channels.remove(&id);
                owner.coord.cancel_waiter(&key, id);
                owner.coord.store.release_resource(&key, self.resource);
            });
        }
    }
}

fn apply_effects(effects: Effects) {
    if public_persistence::ENABLED {
        for id in &effects.purges {
            let id = id.clone();
            leptos::task::spawn_local(async move {
                let _ = public_persistence::browser::barrier(Some(id)).await;
            });
        }
    }
    let deliveries: Vec<(oneshot::Sender<Reply>, Reply)> = if effects.replies.is_empty() {
        Vec::new()
    } else {
        with(|owner| {
            effects
                .replies
                .into_iter()
                .filter_map(|(id, reply)| owner.channels.remove(&id).map(|tx| (tx, reply)))
                .collect()
        })
    };
    for (tx, reply) in deliveries {
        let _ = tx.send(reply);
    }
    for (key, ticket) in effects.fetches {
        spawn_fetch(key, ticket);
    }
    if effects.notify_changed {
        changed();
    }
    if effects.reschedule {
        reschedule();
    }
}

pub(super) async fn load(key: PublicKey) -> Reply {
    driver::synchronize_storage(&BrowserHost, &BrowserStorage).await;
    let at = now();
    if public_persistence::ENABLED {
        let restore = with(|o| o.coord.store.begin_restore(&key, at));
        if let Some(ticket) = restore {
            spawn_restore(key.clone(), ticket);
        }
    }
    let (receive, mut guard) = {
        let (tx, rx) = oneshot::channel();
        let start = with(|owner| owner.coord.load(&key, at));
        if let LoadStart::Immediate(Err(error)) = start {
            return Err(error);
        }
        let resource = with(|owner| owner.coord.store.hold_resource(&key, at));
        let cancelled_key = key.clone();
        let pending = match &start {
            LoadStart::Immediate(_) => None,
            LoadStart::Wait { id, .. } => Some(*id),
        };
        on_cleanup(move || {
            with(|owner| {
                if let Some(id) = pending {
                    owner.channels.remove(&id);
                    owner.coord.cancel_waiter(&cancelled_key, id);
                }
                owner.coord.store.release_resource(&cancelled_key, resource);
            });
        });
        match start {
            LoadStart::Immediate(reply) => return reply,
            LoadStart::Wait { id, effects } => {
                with(|owner| owner.channels.insert(id, tx));
                apply_effects(effects);
                (
                    rx,
                    WaiterGuard {
                        key,
                        id,
                        resource,
                        settled: false,
                    },
                )
            }
        }
    };
    let reply = receive.await.unwrap_or(Err(LoadError::Unavailable));
    if reply.is_err() {
        with(|owner| {
            owner
                .coord
                .store
                .release_resource(&guard.key, guard.resource)
        });
    }
    guard.settled = true;
    reply
}

pub(super) fn follow(key: PublicKey, initial: Snapshot) -> Memo<Option<Status<Snapshot>>> {
    let at = now();
    let has_linked_attribution = initial.carries_linked_attribution();
    with(|owner| {
        #[cfg(not(feature = "csr"))]
        owner
            .coord
            .follow_seed(key.clone(), initial, rendered_at(), at);
        #[cfg(feature = "csr")]
        owner.coord.store.observe(&key, at);
    });
    listen();
    // After hydration, never during it: a refresh flag set mid-hydration would disagree
    // with the server HTML.
    let mounted = key.clone();
    Effect::new(move |_| {
        // Only a link requires an immediate authority read on reentry. Unlinked
        // labels and tombstones follow the normal public snapshot schedule.
        let trigger = if has_linked_attribution && cached_unverified(&mounted) {
            Trigger::Manual
        } else {
            Trigger::Signal
        };
        check(&mounted, trigger);
    });
    let released = key.clone();
    on_cleanup(move || {
        let effects = with(|owner| owner.coord.release(&released, now()));
        apply_effects(effects);
    });
    Memo::new(move |_| {
        CHANGED.with(|trigger| trigger.track());
        with(|owner| owner.coord.status(&key))
    })
}

pub(super) fn cached_unverified(key: &PublicKey) -> bool {
    with(|o| o.coord.store.cached_unverified(key))
}

pub(super) fn check(key: &PublicKey, trigger: Trigger) {
    let effects = with(|owner| owner.coord.check(key, trigger, now(), visible()));
    apply_effects(effects);
}

pub(super) fn invalidate_author_attribution() {
    let effects = with(|owner| owner.coord.invalidate_author_attribution(now(), visible()));
    apply_effects(effects);
}

pub(super) fn invalidate_publication(work_id: &str) {
    let effects = with(|owner| {
        owner
            .coord
            .invalidate_publication(work_id, now(), visible())
    });
    apply_effects(effects);
}

pub(super) fn invalidate_withdrawn(work_id: &str) {
    let effects = with(|owner| owner.coord.withdraw_publication(work_id, now(), visible()));
    apply_effects(effects);
}

/// Snapshot of the READ-02 owner. The lab bundle exports counts only, never keys or data.
#[cfg(feature = "perf-probe")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn public_read_counts() -> String {
    with(|owner| {
        let (observers, resources, flights) = owner.coord.store.live_counts();
        serde_json::json!({
            "observers": observers, "resource_tickets": resources, "flights": flights,
            "fetch_starts": owner.fetch_starts, "fetch_finishes": owner.fetch_finishes, "waiters": owner.channels.len(),
            "scheduler_timers": usize::from(owner.timer.is_some()),
            "read_event_subscriptions": crate::read_events::subscriptions(),
        })
        .to_string()
    })
}

fn spawn_fetch(key: PublicKey, ticket: Ticket) {
    #[cfg(feature = "perf-probe")]
    with(|owner| owner.fetch_starts += 1);
    leptos::task::spawn_local(async move {
        driver::run_fetch(&BrowserHost, &BrowserFetch, &BrowserStorage, key, ticket).await;
    });
}

pub(super) async fn clear_device_cache() -> bool {
    driver::run_clear_device_cache(&BrowserHost, &BrowserStorage).await
}

fn spawn_restore(key: PublicKey, ticket: Ticket) {
    leptos::task::spawn_local(async move {
        // Display policy intentionally absent until POLICY-01/02 exact-revision signoff.
        driver::run_restore(&BrowserHost, &BrowserStorage, key, ticket, None).await;
    });
}

/// The single scheduler timer: armed only while visible and something observed can refresh.
fn reschedule() {
    let at = now();
    let visible = visible();
    with(|owner| {
        if let Some(timer) = owner.timer.take() {
            window().clear_timeout_with_handle(timer);
        }
        if !visible {
            return;
        }
        let Some(wake) = owner.coord.store.next_wake(at) else {
            return;
        };
        let tick = owner
            .tick
            .get_or_insert_with(|| Closure::<dyn FnMut()>::new(tick));
        let delay = (wake - at).ceil().clamp(0.0, f64::from(i32::MAX)) as i32;
        owner.timer = window()
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                tick.as_ref().unchecked_ref(),
                delay,
            )
            .ok();
    });
}

fn tick() {
    let effects = with(|owner| {
        owner.timer = None;
        owner.coord.tick(now(), visible())
    });
    apply_effects(effects);
}

/// Ordinary wake hints revalidate observed stale snapshots. A restored history document
/// can have missed profile changes while frozen, so fence its attribution before refreshing
/// even if the snapshot was fresh just before leaving. Install once for the tab's lifetime.
fn listen() {
    with(|owner| {
        if owner.listener.is_some() {
            return;
        }
        public_persistence::browser::listen(|| {
            leptos::task::spawn_local(driver::synchronize_storage(&BrowserHost, &BrowserStorage));
        });
        leptos::task::spawn_local(driver::synchronize_storage(&BrowserHost, &BrowserStorage));
        let signal = crate::read_events::register(|hint| {
            leptos::task::spawn_local(driver::synchronize_storage(&BrowserHost, &BrowserStorage));
            if hint == crate::read_events::Hint::HistoryRestored {
                invalidate_author_attribution();
            } else {
                let effects = with(|owner| owner.coord.signal_all(now(), visible()));
                apply_effects(effects);
            }
        });
        owner.listener = Some(signal);
    });
}
