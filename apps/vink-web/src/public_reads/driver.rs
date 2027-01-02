//! Async sequencing between the pure coordinator, public HTTP transport and optional storage.
//!
//! Zero-overhead generic ports let the browser tab owner and host unit tests run the exact same
//! lease-capture, epoch-barrier, write-fencing, restore and clear ordering without toggling
//! `public_persistence::ENABLED` in production.

use super::coordinator::Effects;
use crate::freshness::{Millis, Outcome, Ticket};
use crate::public_persistence::{Envelope, RestoreRead};
use crate::public_snapshot::{PublicKey, Snapshot};

pub(super) trait PublicFetch {
    async fn fetch(&self, key: &PublicKey) -> Outcome<Snapshot>;
}

pub(super) trait StoragePort {
    type Lease: Clone;

    fn enabled(&self) -> bool;
    async fn capture(&self) -> Option<Self::Lease>;
    async fn current(&self, lease: &Self::Lease) -> Option<bool>;
    async fn read(&self, lease: &Self::Lease, key: &PublicKey, origin: &str) -> RestoreRead;
    async fn write(&self, lease: &Self::Lease, envelope: &Envelope) -> bool;
    async fn barrier(&self, work_id: Option<String>) -> bool;
}

pub(super) trait TabHost<L> {
    fn now(&self) -> Millis;
    fn wall_ms(&self) -> u64;
    fn visible(&self) -> bool;
    fn origin(&self) -> String;
    fn random(&self) -> f64;
    fn storage_generation(&self) -> u64;
    fn storage_lease(&self) -> Option<L>;
    fn install_storage_lease_if_empty(&self, lease: Option<L>);
    fn is_current(&self, key: &PublicKey, ticket: Ticket) -> bool;
    fn finish_fetch(
        &self,
        key: PublicKey,
        ticket: Ticket,
        outcome: Outcome<Snapshot>,
        at: Millis,
        random: f64,
        visible: bool,
    ) -> Effects;
    fn apply_storage_barrier(&self, at: Millis, visible: bool) -> Effects;
    fn apply_restore(
        &self,
        key: &PublicKey,
        ticket: Ticket,
        snapshot: Snapshot,
        age: Millis,
        max_display_age: Option<Millis>,
        at: Millis,
    ) -> Effects;
    // Two captures in the same durable epoch have different sequences. Only a local
    // storage barrier supersedes a revoked lease, never cancellation of an HTTP ticket.
    fn revoke_if_unchanged(&self, generation: u64) {
        if self.storage_generation() == generation {
            let effects = self.apply_storage_barrier(self.now(), self.visible());
            self.apply_effects(effects);
        }
    }
    fn record_fetch_finished(&self) {}
    fn apply_effects(&self, effects: Effects);
}

pub(super) async fn synchronize_storage<H, S>(host: &H, storage: &S)
where
    S: StoragePort,
    H: TabHost<S::Lease>,
{
    if !storage.enabled() {
        return;
    }
    if let Some(previous) = host.storage_lease() {
        let generation = host.storage_generation();
        match storage.current(&previous).await {
            Some(false) => host.revoke_if_unchanged(generation),
            // Keep the previous lease on failure for the next durable check. Replacing
            // it with a newly captured epoch here could silently miss a concurrent clear.
            Some(true) | None => return,
        }
    }
    let generation = host.storage_generation();
    let lease = storage.capture().await;
    // Never overwrite a concurrent capture or reinstall a lease from before a clear.
    if host.storage_generation() == generation {
        host.install_storage_lease_if_empty(lease);
    }
}

pub(super) async fn run_fetch<H, F, S>(
    host: &H,
    transport: &F,
    storage: &S,
    key: PublicKey,
    ticket: Ticket,
) where
    F: PublicFetch,
    S: StoragePort,
    H: TabHost<S::Lease>,
{
    let generation = host.storage_generation();
    let mut lease = storage.capture().await;
    let started_wall = host.wall_ms();
    let outcome = transport.fetch(&key).await;
    if let Some(current_lease) = &lease {
        match storage.current(current_lease).await {
            Some(false) => {
                host.record_fetch_finished();
                host.revoke_if_unchanged(generation);
                return;
            }
            // Storage failure cannot revoke an online response; skip persistence only.
            None => lease = None,
            Some(true) => {
                if host.storage_generation() == generation {
                    host.install_storage_lease_if_empty(lease.clone());
                }
            }
        }
    }
    // Keep storage writes below the authority fence. Clone only the accepted public
    // representation; no private API, no SSR seed and no control response is admitted.
    let persist = (lease.is_some() && host.is_current(&key, ticket))
        .then(|| match &outcome {
            Outcome::Fresh(snapshot) => {
                Envelope::from_origin(key.clone(), snapshot, host.origin(), started_wall)
            }
            _ => None,
        })
        .flatten();
    let effects = host.finish_fetch(
        key,
        ticket,
        outcome,
        host.now(),
        host.random(),
        host.visible(),
    );
    host.apply_effects(effects);
    if let (Some(lease), Some(envelope)) = (lease, persist) {
        let _ = storage.write(&lease, &envelope).await;
    }
}

pub(super) async fn run_restore<H, S>(
    host: &H,
    storage: &S,
    key: PublicKey,
    ticket: Ticket,
    max_display_age: Option<Millis>,
) where
    S: StoragePort,
    H: TabHost<S::Lease>,
{
    let generation = host.storage_generation();
    let Some(lease) = storage.capture().await else {
        return;
    };
    let origin = host.origin();
    let RestoreRead::Hit(envelope) = storage.read(&lease, &key, &origin).await else {
        return;
    };
    let before = host.wall_ms();
    match storage.current(&lease).await {
        Some(false) => {
            host.revoke_if_unchanged(generation);
            return;
        }
        None => return,
        Some(true) => {}
    }
    // Age at admission includes the last asynchronous transaction. A clock rollback
    // during delivery cannot make a row younger, even if still after validated_at_ms.
    let now = host.wall_ms();
    if now < before || host.storage_generation() != generation {
        return;
    }
    let Some(age) = envelope.age_ms(now) else {
        return;
    };
    let effects = host.apply_restore(
        &key,
        ticket,
        envelope.snapshot(),
        age as f64,
        max_display_age,
        host.now(),
    );
    host.apply_effects(effects);
}

pub(super) async fn run_clear_device_cache<H, S>(host: &H, storage: &S) -> bool
where
    S: StoragePort,
    H: TabHost<S::Lease>,
{
    let effects = host.apply_storage_barrier(host.now(), host.visible());
    host.apply_effects(effects);
    storage.barrier(None).await
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::future::Future;
    use std::pin::{Pin, pin};
    use std::rc::Rc;
    use std::task::{Context, Poll, Waker};

    use super::*;
    use crate::contract::{DocumentDto, DocumentFormatDto, Publication, ReaderResponse};
    use crate::freshness::{LoadError, Policy};
    use crate::public_persistence::{
        ENABLED, RETENTION_MS, StateMeta, StateOperation, state_transition,
    };
    use crate::public_reads::coordinator::{Coordinator, LoadStart};

    const ORIGIN: &str = "https://vink.test";

    fn sample_pub(id: &str, rev: &str) -> Snapshot {
        Snapshot::Publication(Publication {
            images: Box::default(),
            work_id: id.into(),
            revision_id: rev.into(),
            title: format!("Title {id}"),
            author_display_name: "Author".into(),
            author: None,
            document: DocumentDto {
                format: DocumentFormatDto::Default,
                source: format!("Body {rev}"),
            },
            published_at: "2026-11-15T00:00:00Z".into(),
            child_tags: vec![],
            tags: vec![],
        })
    }

    fn poll_step<F: Future + ?Sized>(fut: Pin<&mut F>) -> Poll<F::Output> {
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        fut.poll(&mut cx)
    }

    fn resolve_now<F: Future>(fut: F) -> F::Output {
        let mut fut = pin!(fut);
        match poll_step(fut.as_mut()) {
            Poll::Ready(out) => out,
            Poll::Pending => panic!("expected synchronous completion"),
        }
    }

    /// Manual one-shot gate to interleave async fetch/storage steps deterministically.
    struct Gate<T>(Rc<RefCell<Option<T>>>);

    impl<T> Clone for Gate<T> {
        fn clone(&self) -> Self {
            Self(self.0.clone())
        }
    }

    impl<T> Gate<T> {
        fn new() -> Self {
            Self(Rc::new(RefCell::new(None)))
        }
        fn complete(&self, value: T) {
            *self.0.borrow_mut() = Some(value);
        }
        fn wait(&self) -> impl Future<Output = T> + use<T> {
            let slot = self.0.clone();
            std::future::poll_fn(move |_| match slot.borrow_mut().take() {
                Some(value) => Poll::Ready(value),
                None => Poll::Pending,
            })
        }
    }

    /// Production-reducer-backed test storage adapter exercising `public_persistence::state`
    /// without altering `public_persistence::ENABLED` (`false`).
    struct ReducerStorage {
        enabled: Cell<bool>,
        fail_current: Cell<bool>,
        delay_current: RefCell<Option<Gate<()>>>,
        delay_capture: RefCell<Option<Gate<()>>>,
        meta: RefCell<StateMeta>,
        rows: RefCell<Vec<serde_json::Value>>,
        wall_ms: Rc<Cell<u64>>,
        writes: Cell<usize>,
        barriers: Cell<usize>,
        on_barrier_seen_ram_cleared: Cell<Option<bool>>,
        barrier_check_key: Option<PublicKey>,
        coord_for_order_check: Option<Rc<RefCell<Coordinator>>>,
    }

    impl ReducerStorage {
        fn new(enabled: bool, wall_ms: Rc<Cell<u64>>) -> Self {
            let now = wall_ms.get();
            Self {
                enabled: Cell::new(enabled),
                fail_current: Cell::new(false),
                delay_current: RefCell::new(None),
                delay_capture: RefCell::new(None),
                meta: RefCell::new(StateMeta::initial("test-incarnation", now)),
                rows: RefCell::new(Vec::new()),
                wall_ms,
                writes: Cell::new(0),
                barriers: Cell::new(0),
                on_barrier_seen_ram_cleared: Cell::new(None),
                barrier_check_key: None,
                coord_for_order_check: None,
            }
        }

        fn run_op(&self, op: StateOperation) -> Option<serde_json::Value> {
            let meta = self.meta.borrow().clone();
            let rows = self.rows.borrow().clone();
            let change = state_transition(meta, rows, op, self.wall_ms.get(), ORIGIN)?;
            let (next_meta, next_rows, result, _reset) = change.into_parts();
            *self.meta.borrow_mut() = next_meta;
            *self.rows.borrow_mut() = next_rows;
            Some(result)
        }

        fn peer_barrier(&self, work_id: Option<String>) {
            let res = self.run_op(StateOperation::Barrier { work: work_id });
            assert_eq!(res, Some(serde_json::Value::Bool(true)));
        }

        fn stored_row_count(&self) -> usize {
            self.rows.borrow().len()
        }
    }

    impl StoragePort for ReducerStorage {
        type Lease = StateMeta;

        fn enabled(&self) -> bool {
            self.enabled.get()
        }

        async fn capture(&self) -> Option<Self::Lease> {
            if !self.enabled.get() {
                return None;
            }
            let val = self.run_op(StateOperation::Capture)?;
            let gate = self.delay_capture.take();
            if let Some(gate) = gate {
                gate.wait().await;
            }
            serde_json::from_value(val).ok()
        }

        async fn current(&self, lease: &Self::Lease) -> Option<bool> {
            if self.fail_current.get() {
                return None;
            }
            let current = self
                .run_op(StateOperation::Current {
                    ticket: lease.clone(),
                })?
                .as_bool();
            let gate = self.delay_current.take();
            if let Some(gate) = gate {
                gate.wait().await;
            }
            current
        }

        async fn read(&self, lease: &Self::Lease, key: &PublicKey, origin: &str) -> RestoreRead {
            let Ok(key_json) = serde_json::to_string(key) else {
                return RestoreRead::Miss;
            };
            let Some(val) = self.run_op(StateOperation::Restore {
                ticket: lease.clone(),
                key: key_json,
            }) else {
                return RestoreRead::Unavailable;
            };
            match val.get("state").and_then(|v| v.as_str()) {
                Some("hit") => val
                    .get("text")
                    .and_then(|v| v.as_str())
                    .and_then(|text| Envelope::decode(text, origin, key))
                    .map(|e| RestoreRead::Hit(Box::new(e)))
                    .unwrap_or(RestoreRead::Miss),
                Some("expired") => RestoreRead::Expired,
                Some("miss") => RestoreRead::Miss,
                _ => RestoreRead::Unavailable,
            }
        }

        async fn write(&self, lease: &Self::Lease, envelope: &Envelope) -> bool {
            let Some(text) = envelope.encode() else {
                return false;
            };
            let ok = self
                .run_op(StateOperation::Write {
                    ticket: lease.clone(),
                    text,
                })
                .and_then(|v| v.as_bool())
                == Some(true);
            if ok {
                self.writes.set(self.writes.get() + 1);
            }
            ok
        }

        async fn barrier(&self, work_id: Option<String>) -> bool {
            if let (Some(coord), Some(key)) = (&self.coord_for_order_check, &self.barrier_check_key)
            {
                let c = coord.borrow();
                self.on_barrier_seen_ram_cleared
                    .set(Some(c.status(key).is_none() && c.store.cache().is_empty()));
            }
            if !self.enabled.get() {
                return false;
            }
            self.barriers.set(self.barriers.get() + 1);
            self.run_op(StateOperation::Barrier { work: work_id })
                .and_then(|v| v.as_bool())
                == Some(true)
        }
    }

    struct TestHost {
        coord: Rc<RefCell<Coordinator>>,
        lease: RefCell<Option<StateMeta>>,
        now: Cell<Millis>,
        wall_ms: Rc<Cell<u64>>,
        visible: Cell<bool>,
        applied_barriers: Cell<usize>,
        applied_fetches: RefCell<Vec<(PublicKey, Ticket)>>,
        applied_replies: RefCell<
            Vec<(
                crate::public_reads::coordinator::WaiterId,
                Result<Snapshot, LoadError>,
            )>,
        >,
        fetch_finishes: Cell<usize>,
    }

    impl TestHost {
        fn new(wall_ms: Rc<Cell<u64>>) -> Self {
            Self {
                coord: Rc::new(RefCell::new(Coordinator::new(Policy::V1))),
                lease: RefCell::new(None),
                now: Cell::new(10.0),
                wall_ms,
                visible: Cell::new(true),
                applied_barriers: Cell::new(0),
                applied_fetches: RefCell::new(Vec::new()),
                applied_replies: RefCell::new(Vec::new()),
                fetch_finishes: Cell::new(0),
            }
        }
    }

    impl TabHost<StateMeta> for TestHost {
        fn now(&self) -> Millis {
            self.now.get()
        }
        fn wall_ms(&self) -> u64 {
            self.wall_ms.get()
        }
        fn visible(&self) -> bool {
            self.visible.get()
        }
        fn origin(&self) -> String {
            ORIGIN.into()
        }
        fn random(&self) -> f64 {
            0.0
        }
        fn storage_generation(&self) -> u64 {
            self.coord.borrow().page_fence().storage
        }
        fn storage_lease(&self) -> Option<StateMeta> {
            self.lease.borrow().clone()
        }
        fn install_storage_lease_if_empty(&self, lease: Option<StateMeta>) {
            let mut slot = self.lease.borrow_mut();
            if slot.is_none() {
                *slot = lease;
            }
        }
        fn is_current(&self, key: &PublicKey, ticket: Ticket) -> bool {
            self.coord.borrow().store.is_current(key, ticket)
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
            self.fetch_finishes.set(self.fetch_finishes.get() + 1);
            self.coord
                .borrow_mut()
                .finish(key, ticket, outcome, at, random, visible)
        }
        fn apply_storage_barrier(&self, at: Millis, visible: bool) -> Effects {
            self.applied_barriers.set(self.applied_barriers.get() + 1);
            *self.lease.borrow_mut() = None;
            self.coord.borrow_mut().storage_barrier(at, visible)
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
            self.coord
                .borrow_mut()
                .restore(key, ticket, snapshot, age, max_display_age, at)
        }
        fn record_fetch_finished(&self) {
            self.fetch_finishes.set(self.fetch_finishes.get() + 1);
        }
        fn apply_effects(&self, effects: Effects) {
            self.applied_fetches.borrow_mut().extend(effects.fetches);
            self.applied_replies.borrow_mut().extend(effects.replies);
        }
    }

    struct QueuedFetch(RefCell<VecDeque<Outcome<Snapshot>>>);
    impl PublicFetch for QueuedFetch {
        async fn fetch(&self, _: &PublicKey) -> Outcome<Snapshot> {
            self.0
                .borrow_mut()
                .pop_front()
                .expect("queued fetch outcome")
        }
    }

    struct GatedFetch(Gate<Outcome<Snapshot>>);
    impl PublicFetch for GatedFetch {
        async fn fetch(&self, _: &PublicKey) -> Outcome<Snapshot> {
            self.0.wait().await
        }
    }

    #[test]
    fn production_persistence_gate_remains_disabled() {
        const {
            assert!(!ENABLED, "POLICY-01/02 are OPEN: ENABLED must stay false");
        }
        let wall = Rc::new(Cell::new(10_000));
        let host = TestHost::new(wall.clone());
        let storage = ReducerStorage::new(ENABLED, wall);
        let key = PublicKey::Reader("w1".into());
        let LoadStart::Wait { effects, .. } = host.coord.borrow_mut().load(&key, 10.0) else {
            panic!()
        };
        resolve_now(synchronize_storage(&host, &storage));
        assert!(host.storage_lease().is_none());
        let fetch = QueuedFetch(RefCell::new(VecDeque::from([Outcome::Fresh(sample_pub(
            "w1", "r1",
        ))])));
        resolve_now(run_fetch(
            &host,
            &fetch,
            &storage,
            key.clone(),
            effects.fetches[0].1,
        ));
        assert_eq!(storage.writes.get(), 0);
        assert_eq!(storage.stored_row_count(), 0);
        assert_eq!(
            host.coord.borrow().status(&key).and_then(|s| s.data),
            Some(sample_pub("w1", "r1"))
        );
    }

    #[test]
    fn cross_tab_barrier_mid_fetch_revokes_once_clears_lease_and_never_writes_or_double_barriers() {
        let wall = Rc::new(Cell::new(10_000));
        let host = TestHost::new(wall.clone());
        let storage = ReducerStorage::new(true, wall.clone());
        let key = PublicKey::Reader("w1".into());

        // Tab syncs initial lease at epoch 0 and starts an initial load.
        resolve_now(synchronize_storage(&host, &storage));
        assert_eq!(host.storage_lease().unwrap().epoch, 0);
        let LoadStart::Wait { id, effects } = host.coord.borrow_mut().load(&key, 10.0) else {
            panic!()
        };
        let ticket = effects.fetches[0].1;

        let gate = Gate::new();
        let fetch = GatedFetch(gate.clone());
        let mut fut = pin!(run_fetch(&host, &fetch, &storage, key.clone(), ticket));
        assert!(matches!(poll_step(fut.as_mut()), Poll::Pending));

        // Peer tab withdraws the work (durable epoch 0 -> 1) while HTTP is in flight.
        wall.set(10_500);
        storage.peer_barrier(Some("w1".into()));

        // Delayed HTTP 200 arrives after the durable barrier.
        gate.complete(Outcome::Fresh(sample_pub("w1", "stale-before-barrier")));
        assert!(matches!(poll_step(fut.as_mut()), Poll::Ready(())));

        assert_eq!(host.applied_barriers.get(), 1);
        assert_eq!(host.fetch_finishes.get(), 1);
        assert_eq!(storage.writes.get(), 0, "fenced fetch must never write");
        assert!(host.coord.borrow().status(&key).is_none());
        assert_eq!(
            *host.applied_replies.borrow(),
            vec![(id, Err(LoadError::Unavailable))]
        );
        assert!(
            host.storage_lease().is_none(),
            "stale lease must be cleared so subsequent sync does not fire a second barrier"
        );

        // Next sync captures epoch 1 cleanly without firing a spurious second barrier!
        wall.set(11_000);
        resolve_now(synchronize_storage(&host, &storage));
        assert_eq!(host.applied_barriers.get(), 1);
        assert_eq!(host.storage_lease().unwrap().epoch, 1);
    }

    #[test]
    fn late_fetch_after_sync_upgraded_epoch_does_not_wipe_newer_epoch_data() {
        let wall = Rc::new(Cell::new(10_000));
        let host = TestHost::new(wall.clone());
        let storage = ReducerStorage::new(true, wall.clone());
        let key = PublicKey::Reader("w1".into());

        resolve_now(synchronize_storage(&host, &storage));
        let LoadStart::Wait { effects, .. } = host.coord.borrow_mut().load(&key, 10.0) else {
            panic!()
        };
        let old_ticket = effects.fetches[0].1;

        let gate = Gate::new();
        let fetch = GatedFetch(gate.clone());
        let mut old_fut = pin!(run_fetch(&host, &fetch, &storage, key.clone(), old_ticket));
        assert!(matches!(poll_step(old_fut.as_mut()), Poll::Pending));

        // Peer barrier -> synchronize_storage runs FIRST and upgrades tab to epoch 1.
        wall.set(10_500);
        storage.peer_barrier(None);
        host.now.set(20.0);
        resolve_now(synchronize_storage(&host, &storage));
        assert_eq!(host.applied_barriers.get(), 1);
        assert_eq!(host.storage_lease().unwrap().epoch, 1);

        // Fresh epoch-1 read succeeds and populates RAM.
        let LoadStart::Wait {
            effects: fresh_eff, ..
        } = host.coord.borrow_mut().load(&key, 25.0)
        else {
            panic!()
        };
        let fresh_fetch = QueuedFetch(RefCell::new(VecDeque::from([Outcome::Fresh(sample_pub(
            "w1", "r-epoch1",
        ))])));
        resolve_now(run_fetch(
            &host,
            &fresh_fetch,
            &storage,
            key.clone(),
            fresh_eff.fetches[0].1,
        ));
        assert_eq!(
            host.coord.borrow().status(&key).and_then(|s| s.data),
            Some(sample_pub("w1", "r-epoch1"))
        );

        // Now the stale epoch-0 fetch finally finishes: it must NOT trigger a second barrier!
        gate.complete(Outcome::Fresh(sample_pub("w1", "r-epoch0")));
        assert!(matches!(poll_step(old_fut.as_mut()), Poll::Ready(())));
        assert_eq!(host.applied_barriers.get(), 1);
        assert_eq!(
            host.coord.borrow().status(&key).and_then(|s| s.data),
            Some(sample_pub("w1", "r-epoch1"))
        );
    }

    #[test]
    fn storage_failure_never_revokes_online_response_or_drops_saved_lease() {
        let wall = Rc::new(Cell::new(10_000));
        let host = TestHost::new(wall.clone());
        let storage = ReducerStorage::new(true, wall.clone());
        let key = PublicKey::Reader("w1".into());

        resolve_now(synchronize_storage(&host, &storage));
        let saved_lease = host.storage_lease().unwrap();

        // Storage becomes unavailable during sync: previous lease must be preserved!
        storage.fail_current.set(true);
        resolve_now(synchronize_storage(&host, &storage));
        assert_eq!(host.storage_lease(), Some(saved_lease.clone()));
        assert_eq!(host.applied_barriers.get(), 0);

        // Storage `current` also fails during fetch: online response STILL commits to RAM, no write!
        let LoadStart::Wait { effects, .. } = host.coord.borrow_mut().load(&key, 20.0) else {
            panic!()
        };
        let fetch = QueuedFetch(RefCell::new(VecDeque::from([Outcome::Fresh(sample_pub(
            "w1", "r-online",
        ))])));
        resolve_now(run_fetch(
            &host,
            &fetch,
            &storage,
            key.clone(),
            effects.fetches[0].1,
        ));
        assert_eq!(host.applied_barriers.get(), 0);
        assert_eq!(storage.writes.get(), 0);
        assert_eq!(
            host.coord.borrow().status(&key).and_then(|s| s.data),
            Some(sample_pub("w1", "r-online"))
        );

        // Control responses (Hidden / ReviewWithdrawn) commit to RAM and are NEVER written to storage.
        storage.fail_current.set(false);
        let ctl_key = PublicKey::Reader("w-hidden".into());
        let LoadStart::Wait {
            effects: ctl_eff, ..
        } = host.coord.borrow_mut().load(&ctl_key, 30.0)
        else {
            panic!()
        };
        let ctl_fetch = QueuedFetch(RefCell::new(VecDeque::from([Outcome::Fresh(
            Snapshot::Control(ReaderResponse::Hidden {
                work_id: "w-hidden".into(),
            }),
        )])));
        resolve_now(run_fetch(
            &host,
            &ctl_fetch,
            &storage,
            ctl_key.clone(),
            ctl_eff.fetches[0].1,
        ));
        assert_eq!(storage.writes.get(), 0);
        assert!(matches!(
            host.coord.borrow().status(&ctl_key).and_then(|s| s.data),
            Some(Snapshot::Control(ReaderResponse::Hidden { .. }))
        ));
    }

    #[test]
    fn restore_respects_policy_gate_24h_expiry_rollback_and_clear_clears_ram_before_durable() {
        let wall = Rc::new(Cell::new(50_000));
        let host = TestHost::new(wall.clone());
        let mut storage = ReducerStorage::new(true, wall.clone());
        storage.coord_for_order_check = Some(host.coord.clone());
        let key = PublicKey::Reader("w1".into());
        storage.barrier_check_key = Some(key.clone());

        // Persist one accepted origin response at wall = 50_000.
        let LoadStart::Wait { effects, .. } = host.coord.borrow_mut().load(&key, 10.0) else {
            panic!()
        };
        let fetch = QueuedFetch(RefCell::new(VecDeque::from([Outcome::Fresh(sample_pub(
            "w1", "r-saved",
        ))])));
        resolve_now(run_fetch(
            &host,
            &fetch,
            &storage,
            key.clone(),
            effects.fetches[0].1,
        ));
        assert_eq!(storage.writes.get(), 1);
        assert_eq!(storage.stored_row_count(), 1);

        // Simulate restart (fresh Coordinator in RAM, same durable storage).
        host.coord.borrow_mut().clear();
        wall.set(50_500);

        // 1) With production policy gate (max_display_age = None), restore stays blocked.
        let r1 = host
            .coord
            .borrow_mut()
            .store
            .begin_restore(&key, 20.0)
            .unwrap();
        resolve_now(run_restore(&host, &storage, key.clone(), r1, None));
        assert!(host.coord.borrow().status(&key).unwrap().data.is_none());

        // 2) With explicit max_display_age, valid unexpired row restores as cached_unverified.
        host.coord.borrow_mut().clear();
        let r2 = host
            .coord
            .borrow_mut()
            .store
            .begin_restore(&key, 25.0)
            .unwrap();
        resolve_now(run_restore(
            &host,
            &storage,
            key.clone(),
            r2,
            Some(60_000.0),
        ));
        assert_eq!(
            host.coord.borrow().status(&key).and_then(|s| s.data),
            Some(sample_pub("w1", "r-saved"))
        );
        assert!(host.coord.borrow().store.cached_unverified(&key));

        // 3) At 24h retention expiry, restore receives Expired (no body) and does NOT restore.
        host.coord.borrow_mut().clear();
        wall.set(50_000 + RETENTION_MS);
        let r3 = host
            .coord
            .borrow_mut()
            .store
            .begin_restore(&key, 30.0)
            .unwrap();
        resolve_now(run_restore(
            &host,
            &storage,
            key.clone(),
            r3,
            Some(f64::MAX),
        ));
        assert!(host.coord.borrow().status(&key).unwrap().data.is_none());

        // 3b) Clock rollback fails closed and fences old leases without restoring data.
        host.coord.borrow_mut().clear();
        wall.set(49_999);
        let r_rollback = host
            .coord
            .borrow_mut()
            .store
            .begin_restore(&key, 32.0)
            .unwrap();
        resolve_now(run_restore(
            &host,
            &storage,
            key.clone(),
            r_rollback,
            Some(60_000.0),
        ));
        assert!(host.coord.borrow().status(&key).unwrap().data.is_none());

        // 4) clear_device_cache clears RAM BEFORE awaiting durable barrier.
        wall.set(50_000 + RETENTION_MS + 1_000);
        host.coord
            .borrow_mut()
            .follow_seed(key.clone(), sample_pub("w1", "live"), 0.0, 40.0);
        assert!(host.coord.borrow().status(&key).is_some());
        assert!(resolve_now(run_clear_device_cache(&host, &storage)));
        assert_eq!(storage.on_barrier_seen_ram_cleared.get(), Some(true));
        assert_eq!(storage.barriers.get(), 1);
    }

    #[test]
    fn capture_returning_after_local_clear_cannot_reinstall_a_stale_lease() {
        let wall = Rc::new(Cell::new(10_000));
        let host = TestHost::new(wall.clone());
        let storage = ReducerStorage::new(true, wall);
        let gate = Gate::new();
        storage.delay_capture.replace(Some(gate.clone()));
        let mut pending = pin!(synchronize_storage(&host, &storage));
        assert!(poll_step(pending.as_mut()).is_pending());
        assert!(resolve_now(run_clear_device_cache(&host, &storage)));
        gate.complete(());
        assert!(poll_step(pending.as_mut()).is_ready());
        assert!(host.storage_lease().is_none());
        resolve_now(synchronize_storage(&host, &storage));
        assert_eq!(host.storage_lease().unwrap().epoch, 1);
        assert_eq!(host.applied_barriers.get(), 1);
    }

    #[test]
    fn late_sync_cannot_clear_the_next_epoch_twice() {
        let wall = Rc::new(Cell::new(10_000));
        let host = TestHost::new(wall.clone());
        let storage = ReducerStorage::new(true, wall);
        resolve_now(synchronize_storage(&host, &storage));
        storage.peer_barrier(None);

        let gate = Gate::new();
        storage.delay_current.replace(Some(gate.clone()));
        let mut delayed = pin!(synchronize_storage(&host, &storage));
        assert!(poll_step(delayed.as_mut()).is_pending());
        resolve_now(synchronize_storage(&host, &storage));
        let new_lease = host.storage_lease().unwrap();
        assert_eq!(new_lease.epoch, 1);
        let key = PublicKey::Reader("w1".into());
        let LoadStart::Wait { effects, .. } = host.coord.borrow_mut().load(&key, 20.0) else {
            panic!()
        };

        gate.complete(());
        assert!(poll_step(delayed.as_mut()).is_ready());
        assert!(host.is_current(&key, effects.fetches[0].1));
        assert_eq!(host.applied_barriers.get(), 1);
        assert_eq!(host.storage_lease(), Some(new_lease));
    }

    #[test]
    fn cancelled_fetch_still_reports_a_missed_peer_barrier_for_other_keys() {
        let wall = Rc::new(Cell::new(10_000));
        let host = TestHost::new(wall.clone());
        let storage = ReducerStorage::new(true, wall);
        resolve_now(synchronize_storage(&host, &storage));
        let other = PublicKey::Reader("withdrawn".into());
        host.coord.borrow_mut().follow_seed(
            other.clone(),
            sample_pub("withdrawn", "old"),
            0.0,
            1.0,
        );
        let key = PublicKey::Reader("w1".into());
        let LoadStart::Wait { id, effects } = host.coord.borrow_mut().load(&key, 2.0) else {
            panic!()
        };
        let gate = Gate::new();
        let fetch = GatedFetch(gate.clone());
        let mut pending = pin!(run_fetch(
            &host,
            &fetch,
            &storage,
            key.clone(),
            effects.fetches[0].1
        ));
        assert!(poll_step(pending.as_mut()).is_pending());
        host.coord.borrow_mut().cancel_waiter(&key, id);
        assert!(!host.is_current(&key, effects.fetches[0].1));
        storage.peer_barrier(Some("withdrawn".into()));
        gate.complete(Outcome::Fresh(sample_pub("w1", "late")));
        assert!(poll_step(pending.as_mut()).is_ready());
        assert!(host.coord.borrow().status(&other).is_none());
        assert_eq!(host.applied_barriers.get(), 1);
        assert_eq!(storage.writes.get(), 0);
    }

    #[test]
    fn restore_rechecks_age_after_the_last_storage_wait() {
        for after in [10_001, 10_101, 9_999, 10_000] {
            let wall = Rc::new(Cell::new(10_000));
            let host = TestHost::new(wall.clone());
            let storage = ReducerStorage::new(true, wall.clone());
            let key = PublicKey::Reader("w1".into());
            let lease = resolve_now(storage.capture()).unwrap();
            let row = Envelope::from_origin(
                key.clone(),
                &sample_pub("w1", "r1"),
                ORIGIN.into(),
                wall.get(),
            )
            .unwrap();
            assert!(resolve_now(storage.write(&lease, &row)));
            wall.set(10_001);
            let ticket = host
                .coord
                .borrow_mut()
                .store
                .begin_restore(&key, 2.0)
                .unwrap();
            let gate = Gate::new();
            storage.delay_current.replace(Some(gate.clone()));
            let mut pending = pin!(run_restore(
                &host,
                &storage,
                key.clone(),
                ticket,
                Some(100.0)
            ));
            assert!(poll_step(pending.as_mut()).is_pending());
            wall.set(after);
            gate.complete(());
            assert!(poll_step(pending.as_mut()).is_ready());
            assert_eq!(
                host.coord
                    .borrow()
                    .status(&key)
                    .and_then(|s| s.data)
                    .is_some(),
                after == 10_001,
                "wall={after}"
            );
        }
    }
}
