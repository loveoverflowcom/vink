//! Pure browser-tab public read coordinator.
//!
//! Separates single-flight waiter accounting, invalidation waking, withdrawal card stripping,
//! seed/attribution/storage fencing and timer planning from Leptos, DOM, HTTP transport and
//! persistent storage adapters.

use std::collections::BTreeMap;

use crate::freshness::{
    Applied, Load, LoadError, Millis, Outcome, Policy, Status, Store, Ticket, Trigger,
};
use crate::public_snapshot::{PublicKey, READ_CACHE_BUDGET, Snapshot, snapshot_weight_bytes};
use crate::read_cache::{InMemoryCache, SnapshotCache};

pub type Reply = Result<Snapshot, LoadError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WaiterId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PageFence {
    withdrawn: u64,
    attribution: u64,
    pub(super) storage: u64,
}

impl PageFence {
    #[cfg(any(feature = "browser", test))]
    pub(crate) fn resets_pages(self, previous: Self) -> bool {
        self.withdrawn != previous.withdrawn || self.storage != previous.storage
    }
}

#[derive(Debug, Default)]
pub struct Effects {
    pub replies: Vec<(WaiterId, Reply)>,
    pub fetches: Vec<(PublicKey, Ticket)>,
    pub notify_changed: bool,
    pub reschedule: bool,
    pub purges: Vec<String>,
}

pub enum LoadStart {
    Immediate(Reply),
    Wait { id: WaiterId, effects: Effects },
}

#[derive(Clone, Copy)]
struct WithdrawnFence {
    at: Millis,
    seq: u64,
}

/// Pure browser-tab read coordinator separating waiter accounting, invalidation waking,
/// withdrawal card stripping, and timer planning from DOM/Web APIs.
pub struct Coordinator<C = InMemoryCache<PublicKey, Snapshot>> {
    pub store: Store<PublicKey, Snapshot, C>,
    waiters: BTreeMap<PublicKey, Vec<WaiterId>>,
    withdrawn: BTreeMap<String, WithdrawnFence>,
    next_waiter: u64,
    seq: u64,
    attribution_seq: u64,
    storage_seq: u64,
    seed_barrier: Millis,
    attribution_barrier: Millis,
}

impl Coordinator {
    pub fn new(policy: Policy) -> Self {
        Self::with_cache(
            policy,
            InMemoryCache::with_budget(READ_CACHE_BUDGET, snapshot_weight_bytes),
        )
    }
}

impl<C: SnapshotCache<PublicKey, Snapshot>> Coordinator<C> {
    pub fn with_cache(policy: Policy, cache: C) -> Self {
        Self {
            store: Store::with_cache(policy, cache, |snapshot| match snapshot {
                Snapshot::Works(_) => true,
                // On a new SPA Reader visit the server must confirm that the
                // publication is still accessible before its body can appear.
                Snapshot::Publication(_) => !cfg!(feature = "csr"),
                Snapshot::Control(_) => false,
            }),
            waiters: BTreeMap::new(),
            withdrawn: BTreeMap::new(),
            next_waiter: 1,
            seq: 0,
            attribution_seq: 0,
            storage_seq: 0,
            seed_barrier: Millis::NEG_INFINITY,
            attribution_barrier: Millis::NEG_INFINITY,
        }
    }

    #[cfg(test)]
    pub fn begin_reader_read(&mut self, key: &PublicKey, at: Millis) -> Ticket {
        self.store.begin_external_read(key, at)
    }

    fn alloc_waiter(&mut self) -> WaiterId {
        let id = WaiterId(self.next_waiter);
        self.next_waiter += 1;
        id
    }

    pub(crate) fn page_fence(&self) -> PageFence {
        PageFence {
            withdrawn: self.seq,
            attribution: self.attribution_seq,
            storage: self.storage_seq,
        }
    }

    fn prune_withdrawn(&mut self, at: Millis) {
        let retain = self.store.policy().retain_unobserved;
        self.withdrawn.retain(|_, f| at - f.at < retain);
        let max = self.store.policy().max_entries;
        while self.withdrawn.len() > max {
            let Some(oldest) = self
                .withdrawn
                .iter()
                .min_by(|a, b| {
                    a.1.at
                        .total_cmp(&b.1.at)
                        .then_with(|| a.1.seq.cmp(&b.1.seq))
                })
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.withdrawn.remove(&oldest);
        }
    }

    pub fn load(&mut self, key: &PublicKey, at: Millis) -> LoadStart {
        match self.store.load(key, at) {
            Load::Ready(snapshot) => LoadStart::Immediate(Ok(snapshot)),
            Load::Rejected(rejection) => LoadStart::Immediate(Err(LoadError::Invalid(rejection))),
            Load::Fetch(ticket) => {
                let id = self.alloc_waiter();
                self.waiters.entry(key.clone()).or_default().push(id);
                LoadStart::Wait {
                    id,
                    effects: Effects {
                        fetches: vec![(key.clone(), ticket)],
                        notify_changed: true,
                        reschedule: true,
                        ..Effects::default()
                    },
                }
            }
            Load::Join => {
                let id = self.alloc_waiter();
                self.waiters.entry(key.clone()).or_default().push(id);
                LoadStart::Wait {
                    id,
                    effects: Effects::default(),
                }
            }
        }
    }

    pub fn cancel_waiter(&mut self, key: &PublicKey, id: WaiterId) {
        if let Some(list) = self.waiters.get_mut(key) {
            list.retain(|existing| *existing != id);
            if list.is_empty() {
                self.waiters.remove(key);
                if self.store.observer_count(key) == 0 {
                    self.store.mark_stale(key);
                }
            }
        }
    }

    #[cfg(any(test, not(feature = "csr")))]
    pub fn follow_seed(
        &mut self,
        key: PublicKey,
        mut initial: Snapshot,
        rendered_at: Millis,
        at: Millis,
    ) {
        self.prune_withdrawn(at);
        if (self.seed_barrier.is_finite() && rendered_at <= self.seed_barrier)
            || self.store.is_removed_at(&key, rendered_at)
            || matches!((&key, &initial), (PublicKey::Reader(id), Snapshot::Publication(_))
                if self.withdrawn.get(id).is_some_and(|f| rendered_at <= f.at))
        {
            if self.seed_barrier.is_finite()
                && rendered_at <= self.seed_barrier
                && !self.store.is_removed_at(&key, rendered_at)
                && self.store.status(&key).is_none_or(|s| s.data.is_none())
            {
                self.store.remove_at(&key, at);
            }
            self.store.observe(&key, at);
            return;
        }
        // Only an invalidation seen by this document fences a seed. A back/forward
        // document (`rendered_at` = -inf) must keep the attribution its HTML rendered,
        // otherwise hydration disagrees with the server markup.
        let mut sanitized =
            self.attribution_barrier.is_finite() && rendered_at <= self.attribution_barrier;
        if sanitized {
            initial.clear_attribution();
        }
        if let Snapshot::Works(list) = &mut initial {
            let withdrawn: Vec<String> = self
                .withdrawn
                .iter()
                .filter(|(_, f)| rendered_at <= f.at)
                .map(|(id, _)| id.clone())
                .collect();
            if !withdrawn.is_empty() {
                let before = list.works.len();
                list.works
                    .retain(|card| !withdrawn.iter().any(|id| id == &card.work_id));
                sanitized |= list.works.len() != before;
            }
        }
        self.store.seed(&key, initial, rendered_at, at);
        if sanitized {
            self.store.mutation_confirmed(&key);
        }
        self.store.observe(&key, at);
    }

    pub fn release(&mut self, key: &PublicKey, at: Millis) -> Effects {
        self.store.release(key, at);
        let mut effects = Effects {
            reschedule: true,
            ..Effects::default()
        };
        // A remaining Resource waiter is still an observer in the logical sense.
        // Restart a superseded flight immediately instead of waiting for its late completion.
        self.wake_matching(|k| k == key, at, false, &mut effects);
        effects
    }

    pub fn status(&self, key: &PublicKey) -> Option<Status<Snapshot>> {
        // Starting a new request creates an empty entry; it does not restore removed text.
        if self.store.is_removed_at(key, Millis::NEG_INFINITY) {
            return None;
        }
        self.store.status(key)
    }

    pub fn check(
        &mut self,
        key: &PublicKey,
        trigger: Trigger,
        at: Millis,
        visible: bool,
    ) -> Effects {
        if trigger != Trigger::Manual && !visible {
            return Effects {
                reschedule: true,
                ..Effects::default()
            };
        }
        if let Some(ticket) = self.store.begin(key, trigger, at) {
            Effects {
                fetches: vec![(key.clone(), ticket)],
                notify_changed: true,
                reschedule: true,
                ..Effects::default()
            }
        } else {
            Effects {
                reschedule: true,
                ..Effects::default()
            }
        }
    }

    fn push_waiter_replies(&mut self, key: &PublicKey, reply: Reply, effects: &mut Effects) {
        if let Some(mut ids) = self.waiters.remove(key)
            && let Some(last) = ids.pop()
        {
            effects
                .replies
                .extend(ids.into_iter().map(|id| (id, reply.clone())));
            effects.replies.push((last, reply));
        }
    }

    fn wake_matching(
        &mut self,
        mut predicate: impl FnMut(&PublicKey) -> bool,
        at: Millis,
        visible: bool,
        effects: &mut Effects,
    ) {
        let waiting_keys: Vec<PublicKey> = self
            .waiters
            .keys()
            .filter(|k| predicate(k) && self.store.needs_fetch_when_waiting(k))
            .cloned()
            .collect();
        for key in waiting_keys {
            match self.store.load(&key, at) {
                Load::Ready(snap) => self.push_waiter_replies(&key, Ok(snap), effects),
                Load::Rejected(rej) => {
                    self.push_waiter_replies(&key, Err(LoadError::Invalid(rej)), effects);
                }
                Load::Fetch(ticket) => effects.fetches.push((key, ticket)),
                Load::Join => {}
            }
        }
        if visible {
            let observed = self.store.matching_observed(predicate);
            for key in observed {
                if let Some(ticket) = self.store.begin(&key, Trigger::Signal, at) {
                    effects.fetches.push((key, ticket));
                }
            }
        }
    }

    pub fn invalidate_author_attribution(&mut self, at: Millis, visible: bool) -> Effects {
        self.attribution_seq = self.attribution_seq.saturating_add(1);
        self.attribution_barrier = at;
        self.store.edit_matching(
            |_| true,
            |_, snapshot| {
                snapshot.clear_attribution();
                true
            },
        );
        self.store.mutation_confirmed_where(|_| true);
        let mut effects = Effects {
            notify_changed: true,
            reschedule: true,
            ..Effects::default()
        };
        self.wake_matching(|_| true, at, visible, &mut effects);
        effects
    }

    pub fn invalidate_publication(&mut self, work_id: &str, at: Millis, visible: bool) -> Effects {
        let target = PublicKey::Reader(work_id.to_string());
        let mut effects = Effects {
            notify_changed: true,
            reschedule: true,
            ..Effects::default()
        };
        self.store
            .mutation_confirmed_where(|k| k == &target || matches!(k, PublicKey::Works(_)));
        self.wake_matching(
            |k| k == &target || matches!(k, PublicKey::Works(_)),
            at,
            visible,
            &mut effects,
        );
        effects
    }

    #[cfg(test)]
    pub fn finish_reader(
        &mut self,
        key: PublicKey,
        ticket: Ticket,
        result: Result<crate::contract::ReaderResponse, LoadError>,
        at: Millis,
        random: f64,
        visible: bool,
    ) -> (Result<crate::contract::ReaderResponse, LoadError>, Effects) {
        use crate::contract::ReaderResponse;
        // Gate the resource result as well as the cache: a discarded body must never seed a view.
        if !self.store.is_current(&key, ticket) {
            return (Err(LoadError::Unavailable), Effects::default());
        }
        let outcome = match &result {
            Ok(ReaderResponse::Published(publication)) => {
                Outcome::Fresh(Snapshot::Publication(publication.clone()))
            }
            Ok(
                control @ (ReaderResponse::Hidden { .. }
                | ReaderResponse::AuthorDeleted { .. }
                | ReaderResponse::ReviewWithdrawn { .. }),
            ) => Outcome::Fresh(Snapshot::Control(control.clone())),
            Err(LoadError::NotFound) => Outcome::Removed,
            Err(LoadError::Invalid(rejection)) => Outcome::Rejected(*rejection),
            Err(LoadError::Unavailable) => Outcome::Temporary { retry_after: None },
        };
        let effects = self.finish(key, ticket, outcome, at, random, visible);
        (result, effects)
    }

    fn apply_withdrawal(
        &mut self,
        work_id: &str,
        at: Millis,
        visible: bool,
        remove_entry: bool,
        effects: &mut Effects,
    ) {
        effects.purges.push(work_id.to_owned());
        self.seq += 1;
        self.withdrawn
            .insert(work_id.to_string(), WithdrawnFence { at, seq: self.seq });
        self.prune_withdrawn(at);
        let target = PublicKey::Reader(work_id.to_string());
        if remove_entry {
            self.store.remove_at(&target, at);
        }
        if remove_entry || self.store.status(&target).is_none() {
            self.push_waiter_replies(&target, Err(LoadError::NotFound), effects);
        }
        self.store.edit_matching(
            |key| matches!(key, PublicKey::Works(_)),
            |_, snapshot| {
                let Snapshot::Works(list) = snapshot else {
                    return false;
                };
                let before = list.works.len();
                list.works.retain(|card| card.work_id != work_id);
                before != list.works.len()
            },
        );
        self.store
            .mutation_confirmed_where(|k| matches!(k, PublicKey::Works(_)));
        self.wake_matching(|k| matches!(k, PublicKey::Works(_)), at, visible, effects);
    }

    pub fn withdraw_publication(&mut self, work_id: &str, at: Millis, visible: bool) -> Effects {
        let mut effects = Effects {
            notify_changed: true,
            reschedule: true,
            ..Effects::default()
        };
        let target = PublicKey::Reader(work_id.to_owned());
        let observers = self.store.observer_count(&target);
        self.apply_withdrawal(work_id, at, visible, true, &mut effects);
        // A confirmed local withdrawal revokes text immediately, then asks the reader
        // endpoint for its typed control state. Hidden tabs defer this read until visible.
        for _ in 0..observers {
            self.store.observe(&target, at);
        }
        if observers > 0 {
            self.store.mutation_confirmed(&target);
            if visible && let Some(ticket) = self.store.begin(&target, Trigger::Signal, at) {
                effects.fetches.push((target, ticket));
            }
        }
        effects
    }

    pub fn finish(
        &mut self,
        key: PublicKey,
        ticket: Ticket,
        outcome: Outcome<Snapshot>,
        at: Millis,
        random: f64,
        visible: bool,
    ) -> Effects {
        let mut effects = Effects {
            notify_changed: true,
            reschedule: true,
            ..Effects::default()
        };
        let control = matches!(&outcome, Outcome::Fresh(Snapshot::Control(_)));
        let outcome = match outcome {
            Outcome::Fresh(snapshot) if !snapshot.valid_for(&key) => {
                Outcome::Temporary { retry_after: None }
            }
            other => other,
        };
        let had_waiter = self.waiters.get(&key).is_some_and(|ws| !ws.is_empty());
        let applied = self.store.complete(&key, ticket, outcome, at, random);
        match applied {
            Applied::Fresh { .. } => {
                if let PublicKey::Reader(id) = &key {
                    if control {
                        self.apply_withdrawal(id, at, visible, false, &mut effects);
                    } else {
                        self.withdrawn.remove(id);
                    }
                }
                if had_waiter
                    && let Some(reply) = self.store.status(&key).and_then(|s| s.data).map(Ok)
                {
                    self.push_waiter_replies(&key, reply, &mut effects);
                }
            }
            Applied::Removed => {
                self.push_waiter_replies(&key, Err(LoadError::NotFound), &mut effects);
                if let PublicKey::Reader(id) = &key {
                    self.apply_withdrawal(id, at, visible, false, &mut effects);
                }
            }
            Applied::Rejected(rejection) => {
                self.push_waiter_replies(&key, Err(LoadError::Invalid(rejection)), &mut effects);
            }
            Applied::Failed => {
                self.push_waiter_replies(&key, Err(LoadError::Unavailable), &mut effects);
            }
            Applied::Discarded => {
                if self.waiters.get(&key).is_some_and(|ws| !ws.is_empty()) {
                    match self.store.load(&key, at) {
                        Load::Ready(data) => {
                            self.push_waiter_replies(&key, Ok(data), &mut effects);
                        }
                        Load::Rejected(rejection) => {
                            self.push_waiter_replies(
                                &key,
                                Err(LoadError::Invalid(rejection)),
                                &mut effects,
                            );
                        }
                        Load::Fetch(new_ticket) => effects.fetches.push((key, new_ticket)),
                        Load::Join => {}
                    }
                }
            }
        }
        effects
    }

    pub fn tick(&mut self, at: Millis, visible: bool) -> Effects {
        let mut effects = Effects {
            reschedule: true,
            ..Effects::default()
        };
        if !visible {
            return effects;
        }
        for key in self.store.due(at) {
            if let Some(ticket) = self.store.begin(&key, Trigger::Due, at) {
                effects.fetches.push((key, ticket));
            }
        }
        effects.notify_changed = !effects.fetches.is_empty();
        effects
    }

    pub fn signal_all(&mut self, at: Millis, visible: bool) -> Effects {
        let mut effects = Effects {
            reschedule: true,
            ..Effects::default()
        };
        if !visible {
            return effects;
        }
        for key in self.store.observed() {
            if let Some(ticket) = self.store.begin(&key, Trigger::Signal, at) {
                effects.fetches.push((key, ticket));
            }
        }
        effects.notify_changed = !effects.fetches.is_empty();
        effects
    }

    #[cfg(test)]
    pub fn mark_stale_scope(
        &mut self,
        mut predicate: impl FnMut(&PublicKey) -> bool,
        at: Millis,
        visible: bool,
    ) -> Effects {
        let mut effects = Effects {
            notify_changed: true,
            reschedule: true,
            ..Effects::default()
        };
        self.store.mark_stale_where(&mut predicate);
        self.wake_matching(predicate, at, visible, &mut effects);
        effects
    }

    pub fn clear(&mut self) -> Effects {
        let mut effects = Effects {
            notify_changed: true,
            reschedule: true,
            ..Effects::default()
        };
        let all = std::mem::take(&mut self.waiters);
        for (_, ids) in all {
            for id in ids {
                effects.replies.push((id, Err(LoadError::Unavailable)));
            }
        }
        self.store.clear();
        self.withdrawn.clear();
        effects
    }

    /// Same owner accepts asynchronous restoration, with an independent local ticket.
    pub fn restore(
        &mut self,
        key: &PublicKey,
        ticket: Ticket,
        snapshot: Snapshot,
        age: Millis,
        max_age: Option<Millis>,
        at: Millis,
    ) -> Effects {
        let mut effects = Effects::default();
        if snapshot.valid_for(key)
            && self
                .store
                .restore(key, ticket, snapshot.clone(), age, max_age, at)
        {
            self.push_waiter_replies(key, Ok(snapshot), &mut effects);
            effects.notify_changed = true;
            effects.reschedule = true;
        }
        effects
    }

    /// A durable epoch changed (including a missed broadcast discovered on resume).
    /// Drop RAM before the next read; preserve mounted observers and supersede SSR seeds.
    pub fn storage_barrier(&mut self, at: Millis, visible: bool) -> Effects {
        let observed: Vec<_> = self
            .store
            .observed()
            .into_iter()
            .map(|key| {
                let n = self.store.observer_count(&key);
                (key, n)
            })
            .collect();
        let mut effects = self.clear();
        self.storage_seq = self.storage_seq.saturating_add(1);
        self.seed_barrier = at;
        for (key, n) in observed {
            self.store.remove_at(&key, at);
            for _ in 0..n {
                self.store.observe(&key, at);
            }
            self.store.mutation_confirmed(&key);
        }
        self.wake_matching(|_| true, at, visible, &mut effects);
        effects
    }

    #[cfg(test)]
    pub fn pending_waiter_count(&self, key: &PublicKey) -> usize {
        self.waiters.get(key).map_or(0, Vec::len)
    }
}
