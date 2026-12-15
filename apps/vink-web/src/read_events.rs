//! One lifecycle listener set per browser tab; only mounted owners subscribe.
//! This dispatches read hints, never commands or cache scans.
#[cfg(feature = "browser")]
mod browser {
    use leptos::prelude::*;
    use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
    use wasm_bindgen::{JsCast, closure::Closure};
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Hint {
        Wake,
        HistoryRestored,
    }

    type Hook = Rc<dyn Fn(Hint)>;
    struct Events {
        next: u64,
        hooks: BTreeMap<u64, Hook>,
        listener: Option<Closure<dyn FnMut(web_sys::Event)>>,
    }
    thread_local! {
        static EVENTS: RefCell<Events> = RefCell::new(Events { next: 0, hooks: BTreeMap::new(), listener: None });
    }
    #[cfg(feature = "perf-probe")]
    pub(crate) fn subscriptions() -> usize {
        EVENTS.with_borrow(|events| events.hooks.len())
    }

    pub fn now() -> f64 {
        window().performance().map(|p| p.now()).unwrap_or(0.0)
    }
    pub fn observe(hook: impl Fn() + 'static) {
        observe_lifecycle(move |_| hook());
    }
    pub fn observe_lifecycle(hook: impl Fn(Hint) + 'static) {
        let owner = Owner::current().map(|o| o.downgrade());
        let id = register(move |hint| {
            if let Some(owner) = owner.as_ref().and_then(|o| o.upgrade()) {
                owner.with(|| hook(hint));
            }
        });
        on_cleanup(move || {
            EVENTS.with_borrow_mut(|e| {
                e.hooks.remove(&id);
            })
        });
    }
    /// A new visibility cycle or persisted restore must supersede even an outstanding
    /// check from the previous visit. Ordinary visible hints can share that check.
    pub(crate) fn observe_projection(check: impl Fn(bool) + 'static) {
        // Visibility, focus and connectivity can arrive in separate tasks before
        // the same paint. Schedule only this projection, never the whole event bus.
        let queued = Rc::new(std::cell::Cell::new(false));
        let force = Rc::new(std::cell::Cell::new(!visible()));
        let check = Rc::new(check);
        let owner = Owner::current().map(|o| o.downgrade());
        observe_lifecycle(move |hint| {
            if !visible() || hint == Hint::HistoryRestored {
                force.set(true);
            }
            if !visible() || queued.replace(true) {
                return;
            }
            let (queued, force, check, owner) =
                (queued.clone(), force.clone(), check.clone(), owner.clone());
            request_animation_frame(move || {
                queued.set(false);
                if visible()
                    && let Some(owner) = owner.and_then(|o| o.upgrade())
                {
                    owner.with(|| check(force.replace(false)));
                }
            });
        });
    }

    use crate::read_lifecycle::{Intent, ReadOwner, ReadTicket};

    // Each owner is mounted for one immutable route/cursor or session scope.
    #[derive(Clone, Copy)]
    pub(crate) struct ProjectionFlight(StoredValue<ReadOwner<()>>);

    impl ProjectionFlight {
        pub(crate) fn new() -> Self {
            Self(StoredValue::new(ReadOwner::new(())))
        }

        pub(crate) fn pending(self) -> bool {
            self.0.try_with_value(|owner| owner.flight().is_some()) == Some(true)
        }

        pub(crate) fn invalidate(self) {
            self.0.update_value(ReadOwner::invalidate);
        }

        pub(crate) fn begin(self, force: bool) -> Option<ReadTicket<()>> {
            self.0
                .try_update_value(|owner| {
                    if force {
                        owner.invalidate();
                    }
                    owner.begin(Intent::Refresh, None)
                })
                .flatten()
        }

        pub(crate) fn accepts(self, ticket: &ReadTicket<()>) -> bool {
            self.0.try_with_value(|owner| owner.accepts(ticket)) == Some(true)
        }

        pub(crate) fn finish(self, ticket: ReadTicket<()>) -> bool {
            self.0.try_update_value(|owner| owner.finish(&ticket)) == Some(true)
        }
    }

    pub fn register(hook: impl Fn(Hint) + 'static) -> u64 {
        EVENTS.with_borrow_mut(|e| {
            e.next += 1;
            let id = e.next;
            e.hooks.insert(id, Rc::new(hook));
            if e.listener.is_none() {
                let listener =
                    Closure::<dyn FnMut(web_sys::Event)>::new(|event: web_sys::Event| {
                        let hint = if event.type_() == "pageshow"
                            && event
                                .dyn_ref::<web_sys::PageTransitionEvent>()
                                .is_some_and(web_sys::PageTransitionEvent::persisted)
                        {
                            Hint::HistoryRestored
                        } else {
                            Hint::Wake
                        };
                        let hooks =
                            EVENTS.with_borrow(|e| e.hooks.values().cloned().collect::<Vec<_>>());
                        for hook in hooks {
                            hook(hint);
                        }
                    });
                let callback = listener.as_ref().unchecked_ref();
                let _ = document().add_event_listener_with_callback("visibilitychange", callback);
                for event in ["online", "focus", "pageshow"] {
                    let _ = window().add_event_listener_with_callback(event, callback);
                }
                e.listener = Some(listener);
            }
            id
        })
    }
    pub fn visible() -> bool {
        document().visibility_state() != web_sys::VisibilityState::Hidden
    }
}
#[cfg(feature = "perf-probe")]
pub(crate) use browser::subscriptions;
#[cfg(feature = "browser")]
pub use browser::{Hint, now, observe, observe_lifecycle, register, visible};
#[cfg(feature = "browser")]
pub(crate) use browser::{ProjectionFlight, observe_projection};

/// Signal throttling/backoff for no-store owners. Initial/manual reads bypass the deadline;
/// automatic hints coalesce, including when a read fails before the next event in a burst.
#[derive(Clone, Debug, Default)]
pub struct WakePolicy {
    next_at: f64,
    failures: u32,
}
impl WakePolicy {
    pub fn confirmed(now: f64) -> Self {
        let mut policy = Self::default();
        policy.settled(now, true);
        policy
    }
    pub fn due(&self, now: f64) -> bool {
        now >= self.next_at
    }
    #[cfg(any(feature = "browser", test))]
    pub(crate) fn retry_in(&self, now: f64) -> f64 {
        if self.failures == 0 {
            0.0
        } else {
            (self.next_at - now).max(0.0)
        }
    }
    pub fn started(&mut self) {
        self.next_at = f64::INFINITY;
    }
    pub fn settled(&mut self, now: f64, success: bool) {
        if success {
            self.failures = 0;
            self.next_at = now + crate::freshness::Policy::V1.stale_after;
        } else {
            self.failures = self.failures.saturating_add(1);
            let p = crate::freshness::Policy::V1;
            self.next_at = now
                + (p.retry_base * 2f64.powi(self.failures.saturating_sub(1).min(16) as i32))
                    .min(p.retry_max);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn event_burst_failure_and_hidden_pause_do_not_reset_retry_deadlines() {
        let mut wake = WakePolicy::default();
        assert!(wake.due(0.0));
        wake.started();
        for time in [0.0, 1.0, 120_000.0] {
            assert!(!wake.due(time));
        }
        wake.settled(120_000.0, false);
        assert!(!wake.due(124_999.0));
        assert!(wake.due(125_000.0));
        wake.started();
        wake.settled(125_000.0, false);
        assert!(!wake.due(134_999.0));
        assert!(wake.due(135_000.0));
        wake.started();
        wake.settled(135_000.0, true);
        assert!(!wake.due(254_999.0));
        assert!(wake.due(255_000.0));
    }
}
