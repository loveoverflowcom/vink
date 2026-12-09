//! Which read answer may still commit: the ticket owner shared by Product Web and Vink Admin
//! (#933). One [`ReadOwner`] holds at most one logical read flight for one scope. A scope is
//! whatever the caller's answer depends on (query, filter, sort, limit and, for private reads,
//! the principal/session generation). Cursor is an input, never a progress acknowledgement.
//!
//! The owner decides nothing else. Each app keeps its own page validation (Product `PageChain`,
//! Staff duplicate-tolerant append), DTOs, transport, authority and error policy, and must clear
//! private facts itself when a session or permission changes: `change_scope` only moves the fence.
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);

/// Unique across owner disposal/remount as well as A → B → A within one owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestId(u64);
impl RequestId {
    pub fn allocate() -> Self {
        Self(NEXT_REQUEST.fetch_add(1, Ordering::Relaxed))
    }
}

/// `Append` continues from a cursor; every other intent is a head read without one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Initial,
    Refresh,
    Append,
    Restart,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadTicket<S> {
    pub scope: S,
    pub generation: u64,
    pub cursor: Option<String>,
    pub intent: Intent,
    request: RequestId,
}

/// Only one logical flight per owner. A head read supersedes an append, but concurrent
/// head signals join the existing head flight. Validation remains the adapter's job.
#[derive(Clone, Debug)]
pub struct ReadOwner<S> {
    scope: S,
    generation: u64,
    flight: Option<ReadTicket<S>>,
    disposed: bool,
}
impl<S: Clone + PartialEq> ReadOwner<S> {
    pub fn new(scope: S) -> Self {
        Self {
            scope,
            generation: 0,
            flight: None,
            disposed: false,
        }
    }
    /// Any earlier ticket stops committing, even when `scope` equals the current one.
    pub fn change_scope(&mut self, scope: S) {
        self.invalidate();
        self.scope = scope;
    }
    pub fn invalidate(&mut self) {
        self.generation += 1;
        self.flight = None;
    }
    pub fn dispose(&mut self) {
        self.invalidate();
        self.disposed = true;
    }
    pub fn scope(&self) -> &S {
        &self.scope
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn flight(&self) -> Option<&ReadTicket<S>> {
        self.flight.as_ref()
    }
    pub fn is_disposed(&self) -> bool {
        self.disposed
    }
    pub fn in_flight_intent(&self) -> Option<Intent> {
        self.flight.as_ref().map(|f| f.intent)
    }
    /// `None` when disposed, when the cursor does not match the intent, or when the request
    /// joins or yields to the current flight.
    pub fn begin(&mut self, intent: Intent, cursor: Option<String>) -> Option<ReadTicket<S>> {
        if self.disposed || (intent == Intent::Append) != cursor.is_some() {
            return None;
        }
        if let Some(flight) = &self.flight {
            if intent == Intent::Append || flight.intent != Intent::Append {
                return None;
            }
            self.invalidate();
        }
        let ticket = ReadTicket {
            scope: self.scope.clone(),
            generation: self.generation,
            cursor,
            intent,
            request: RequestId::allocate(),
        };
        self.flight = Some(ticket.clone());
        Some(ticket)
    }
    pub fn accepts(&self, ticket: &ReadTicket<S>) -> bool {
        !self.disposed
            && self.scope == ticket.scope
            && self.generation == ticket.generation
            && self.flight.as_ref() == Some(ticket)
    }
    /// Close the current flight. `false` means the answer was superseded and must not commit.
    pub fn finish(&mut self, ticket: &ReadTicket<S>) -> bool {
        if !self.accepts(ticket) {
            return false;
        }
        self.flight = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aba_session_disposal_and_reverse_completion_are_fenced() {
        let mut owner = ReadOwner::new("a/0");
        let old = owner.begin(Intent::Initial, None).unwrap();
        owner.change_scope("b/1");
        owner.change_scope("a/0");
        let new = owner.begin(Intent::Initial, None).unwrap();
        assert!(!owner.finish(&old));
        assert!(owner.accepts(&new));
        owner.dispose();
        assert!(!owner.finish(&new));
        assert!(owner.begin(Intent::Initial, None).is_none());
        let mut remount = ReadOwner::new("a/0");
        remount.begin(Intent::Initial, None).unwrap();
        assert!(!remount.accepts(&old));
    }

    fn cursor(intent: Intent) -> Option<String> {
        (intent == Intent::Append).then(|| "c1".to_owned())
    }

    /// CHOICE-01 matrix: the flight rule both callers rely on. Product Web uses every row
    /// (refresh joins a running head, a head supersedes an append). Vink Admin `/thanh-vien`
    /// uses head-after-`change_scope` (search), append-on-idle and the blocked rows (one read at
    /// a time); it never issues a head without changing scope first.
    #[test]
    fn one_flight_rule_matrix_for_product_and_staff_callers() {
        use Intent::*;
        let cases = [
            (None, Initial, true),
            (None, Append, true),
            (Some(Initial), Refresh, false),
            (Some(Refresh), Restart, false),
            (Some(Initial), Append, false),
            (Some(Append), Append, false),
            (Some(Append), Refresh, true),
            (Some(Append), Initial, true),
        ];
        for (running, requested, starts) in cases {
            let mut owner = ReadOwner::new("q");
            let old = running.map(|intent| owner.begin(intent, cursor(intent)).unwrap());
            let new = owner.begin(requested, cursor(requested));
            assert_eq!(new.is_some(), starts, "{running:?} then {requested:?}");
            match (old, new) {
                (Some(old), Some(new)) => {
                    assert!(!owner.accepts(&old), "a started head supersedes the append");
                    assert!(owner.finish(&new));
                }
                (Some(old), None) => assert!(owner.finish(&old), "the running flight stays"),
                (None, Some(new)) => assert!(owner.finish(&new)),
                (None, None) => unreachable!(),
            }
        }
    }

    #[test]
    fn same_scope_change_restarts_and_cursor_must_match_intent() {
        let mut owner = ReadOwner::new(String::from("tuyết"));
        assert!(owner.begin(Intent::Append, None).is_none());
        assert!(owner.begin(Intent::Initial, Some("c".into())).is_none());
        let first = owner.begin(Intent::Initial, None).unwrap();
        // Staff submits the same query again while it loads: the earlier answer is dropped.
        owner.change_scope(String::from("tuyết"));
        let again = owner.begin(Intent::Initial, None).unwrap();
        assert!(!owner.finish(&first));
        assert_eq!(owner.scope(), "tuyết");
        assert_eq!(owner.flight(), Some(&again));
        assert!(owner.finish(&again));
        assert!(!owner.finish(&again), "a flight finishes once");
        assert_eq!(owner.in_flight_intent(), None);
        assert_eq!(owner.generation(), 1);
        assert!(!owner.is_disposed());
    }
}
