//! Product read lifecycle: the shared ticket owner from `vink-read-lifecycle` (#933) plus the
//! Product page chain. Scope includes representation/query/filter/sort/limit and, for private
//! reads, the principal/session generation. Cursor is an input, never a progress acknowledgement.
//! Vink Admin consumes the same owner with its own page policy, so `PageChain` stays here.
use std::collections::BTreeSet;

pub use vink_read_lifecycle::{Intent, ReadOwner, ReadTicket, RequestId};

/// Cursor/identity validation before an adapter commits its DTO. A successful head replaces
/// the entire chain. Reject overlap instead of silently deduplicating a potentially gapped page.
#[derive(Clone, Debug, Default)]
pub struct PageChain {
    pub next_cursor: Option<String>,
    pub generation: u64,
    pub pages: usize,
    ids: BTreeSet<String>,
    cursors: BTreeSet<String>,
}
impl PageChain {
    /// Atomically accept the page's identity/cursor against the owner's current flight. Keep
    /// the ticket current until `finish` so an owner can perform its bounded follow-up lookups.
    pub fn accept_page<S: Clone + PartialEq>(
        &mut self,
        owner: &ReadOwner<S>,
        ticket: &ReadTicket<S>,
        ids: impl IntoIterator<Item = String>,
        next: Option<String>,
    ) -> bool {
        owner.accepts(ticket) && self.accept(ticket, ids, next)
    }
    pub fn accept<S>(
        &mut self,
        ticket: &ReadTicket<S>,
        ids: impl IntoIterator<Item = String>,
        next: Option<String>,
    ) -> bool {
        let append = ticket.intent == Intent::Append;
        if append && (ticket.cursor.is_none() || ticket.cursor != self.next_cursor) {
            return false;
        }
        let mut page = BTreeSet::new();
        for id in ids {
            if !page.insert(id.clone()) || (append && self.ids.contains(&id)) {
                return false;
            }
        }
        if let Some(cursor) = &next
            && (page.is_empty()
                || ticket.cursor.as_ref() == Some(cursor)
                || (append && self.cursors.contains(cursor)))
        {
            return false;
        }
        if !append {
            self.ids.clear();
            self.cursors.clear();
            self.generation += 1;
            self.pages = 0;
        }
        self.pages += 1;
        self.ids.extend(page);
        if let Some(cursor) = &next {
            self.cursors.insert(cursor.clone());
        }
        self.next_cursor = next;
        true
    }
}

#[cfg(test)]
#[path = "read_lifecycle_replay.rs"]
mod replay;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejected_append_keeps_cursor_and_refresh_replaces_chain() {
        let mut owner = ReadOwner::new("query");
        let mut chain = PageChain::default();
        let head = owner.begin(Intent::Initial, None).unwrap();
        assert!(chain.accept(&head, ["a".into()], Some("c1".into())));
        owner.finish(&head);
        let tail = owner
            .begin(Intent::Append, chain.next_cursor.clone())
            .unwrap();
        assert!(!chain.accept(&tail, ["a".into()], Some("c2".into())));
        assert_eq!(chain.next_cursor.as_deref(), Some("c1"));
        let fresh = owner.begin(Intent::Refresh, None).unwrap();
        assert!(!owner.accepts(&tail));
        assert!(owner.begin(Intent::Refresh, None).is_none());
        assert!(chain.accept(&fresh, ["b".into()], Some("new".into())));
        owner.finish(&fresh);
        let next = owner
            .begin(Intent::Append, chain.next_cursor.clone())
            .unwrap();
        assert!(
            chain.accept(&next, ["a".into()], None),
            "old head/tail IDs are discarded"
        );
    }
}
