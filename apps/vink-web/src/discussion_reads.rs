//! Private read reconciliation for one Reader, never serialized, cached or persisted.
use crate::contract::{ApiError, CommentStatus, OwnComment, OwnCommentList};
use crate::discussion_state::Scope;
use std::collections::{BTreeMap, BTreeSet};

pub const LOOKUP_BATCH: usize = 20;

pub type ReadTicket = crate::read_lifecycle::ReadTicket<Scope>;
use crate::read_lifecycle::{Intent, PageChain, ReadOwner};

#[derive(Clone, Debug)]
pub struct OwnState {
    pub scope: Scope,
    reads: ReadOwner<Scope>,
    chain: PageChain,
    pub loading: bool,
    pub comments: BTreeMap<String, OwnComment>,
    /// Listing order belongs to the own cursor, independently of public pagination.
    pub listed: Vec<String>,
    pub next_cursor: Option<String>,
    pub error: Option<ApiError>,
    pub author: bool,
    pub capability_error: Option<ApiError>,
    pub capability_loading: bool,
    /// The one own comment whose removal waits for an explicit “Gỡ” (VDR-DISCUSSION-R4@r1).
    confirming: Option<String>,
    pub expanded: bool,
}

fn is_private(comment: &OwnComment) -> bool {
    matches!(
        comment.status,
        CommentStatus::Pending | CommentStatus::Rejected
    )
}

impl OwnState {
    pub fn has_private_items(&self) -> bool {
        self.comments.values().any(is_private)
    }

    pub fn summary(&self) -> String {
        let mut pending = 0;
        let mut rejected = 0;
        for c in self.comments.values() {
            match c.status {
                CommentStatus::Pending => pending += 1,
                CommentStatus::Rejected => rejected += 1,
                CommentStatus::Removed | CommentStatus::Approved => {}
            }
        }
        // The section title itself (owner choice 18/12/2026): counts only, no “Nhận xét của bạn”.
        match (pending, rejected) {
            (0, 0) => String::new(),
            (n, 0) => format!("{n} chờ duyệt"),
            (0, n) => format!("{n} bị từ chối"),
            (n, m) => format!("{n} chờ duyệt · {m} bị từ chối"),
        }
    }

    pub fn new(scope: Scope) -> Self {
        Self {
            reads: ReadOwner::new(scope.clone()),
            chain: PageChain::default(),
            scope,
            loading: false,
            comments: BTreeMap::new(),
            listed: vec![],
            next_cursor: None,
            error: None,
            author: false,
            capability_error: None,
            capability_loading: false,
            confirming: None,
            expanded: false,
        }
    }
    pub fn change_scope(&mut self, scope: Scope) {
        self.reads.change_scope(scope.clone());
        let reads = self.reads.clone();
        *self = Self::new(scope);
        self.reads = reads;
    }
    /// Explicit reconciliation supersedes a preceding read; event bursts use begin_page.
    pub fn begin(&mut self) -> Option<ReadTicket> {
        self.reads.invalidate();
        self.begin_page(false)
    }
    pub fn begin_page(&mut self, append: bool) -> Option<ReadTicket> {
        self.scope.session.as_ref()?;
        let ticket = self.reads.begin(
            if append {
                Intent::Append
            } else {
                Intent::Refresh
            },
            if append {
                self.next_cursor.clone()
            } else {
                None
            },
        )?;
        self.loading = true;
        self.error = None;
        // Reloading what the writer sees cancels a removal they had not confirmed yet.
        self.confirming = None;
        Some(ticket)
    }
    pub fn invalidate_reads(&mut self) {
        self.reads.invalidate();
        self.loading = false;
    }
    pub fn accepts(&self, ticket: &ReadTicket) -> bool {
        self.reads.accepts(ticket)
    }
    pub fn apply_list(&mut self, ticket: &ReadTicket, page: OwnCommentList, append: bool) -> bool {
        if !self.accepts(ticket)
            || page.work_id != self.scope.work_id
            || append != (ticket.intent == Intent::Append)
            || !self.chain.accept_page(
                &self.reads,
                ticket,
                page.comments.iter().map(|c| c.comment_id.clone()),
                page.next_cursor.clone(),
            )
        {
            return false;
        }
        if !append {
            self.listed.clear();
        }
        for c in page.comments {
            if !self.listed.contains(&c.comment_id) {
                self.listed.push(c.comment_id.clone());
            }
            self.comments.entry(c.comment_id.clone()).or_insert(c);
        }
        self.next_cursor = page.next_cursor;
        true
    }
    /// Exact lookup, performed after the list, wins over its older snapshot. Absence is no
    /// evidence of removal: keep the last fact but revoke that item's unconfirmed capability.
    pub fn apply_lookup(
        &mut self,
        ticket: &ReadTicket,
        ids: &[String],
        page: OwnCommentList,
    ) -> bool {
        if !self.accepts(ticket) || page.work_id != self.scope.work_id {
            return false;
        }
        for id in ids {
            if let Some(c) = self.comments.get_mut(id) {
                c.can_remove = false;
            }
        }
        for c in page.comments {
            if ids.contains(&c.comment_id) {
                self.comments.insert(c.comment_id.clone(), c);
            }
        }
        true
    }
    pub fn finish(&mut self, ticket: &ReadTicket, error: Option<ApiError>) {
        if !self.accepts(ticket) {
            return;
        }
        self.reads.finish(ticket);
        self.loading = false;
        if let Some(error) = error {
            self.author = false;
            for c in self.comments.values_mut() {
                c.can_remove = false;
            }
            if matches!(
                error,
                ApiError::Unauthenticated | ApiError::Forbidden | ApiError::NotFound
            ) {
                self.comments.clear();
                self.listed.clear();
                self.next_cursor = None;
            }
            self.error = Some(error);
        }
    }
    pub fn has_loaded_page(&self) -> bool {
        self.chain.pages > 0
    }

    pub fn can_remove(&self, id: &str) -> bool {
        self.error.is_none() && !self.loading && self.comments.get(id).is_some_and(|c| c.can_remove)
    }
    /// “Gỡ nhận xét của tôi” opens a confirmation at that item; nothing is sent yet. Asking for
    /// another item moves the single confirmation there.
    pub fn ask_remove(&mut self, id: &str) -> bool {
        let allowed = self.can_remove(id);
        self.confirming = allowed.then(|| id.to_owned());
        allowed
    }
    pub fn cancel_remove(&mut self) {
        self.confirming = None;
    }
    /// Shown only while removal is still allowed: a lost capability hides the confirmation.
    pub fn confirming(&self, id: &str) -> bool {
        self.confirming.as_deref() == Some(id) && self.can_remove(id)
    }
    /// Consumes the confirmation. Only a confirmed, still removable comment may be sent.
    pub fn take_confirmed(&mut self, id: &str) -> bool {
        let confirmed = self.confirming(id);
        if confirmed {
            self.confirming = None;
        }
        confirmed
    }
    /// Rejected first — the only items asking something of the writer — then pending; within
    /// each, listing order, then items only known from an exact ACK lookup.
    /// Approved comments belong only to the public timeline, even when off page.
    pub fn private_ids(&self) -> Vec<String> {
        let listed: BTreeSet<_> = self.listed.iter().collect();
        let mut ids: Vec<String> = self
            .listed
            .iter()
            .chain(self.comments.keys().filter(|id| !listed.contains(id)))
            .filter(|id| self.comments.get(*id).is_some_and(is_private))
            .cloned()
            .collect();
        // Stable: only the status partition changes the provider's order.
        ids.sort_by_key(|id| {
            self.comments
                .get(id)
                .is_none_or(|c| c.status != CommentStatus::Rejected)
        });
        ids
    }
}

/// Stable dedup before batching. One task awaits each batch: concurrency = 1, not N+1.
pub fn lookup_batches(ids: impl IntoIterator<Item = String>) -> Vec<Vec<String>> {
    ids.into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .chunks(LOOKUP_BATCH)
        .map(<[String]>::to_vec)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scope(s: &str) -> Scope {
        Scope {
            work_id: "33333333-3333-4333-8333-333333333333".into(),
            session: Some(s.into()),
        }
    }
    fn list() -> OwnCommentList {
        serde_json::from_str(include_str!(
            "../../../services/vink-app/contracts/http/v1/fixtures/discussion.me.get.json"
        ))
        .unwrap()
    }
    fn lookup() -> OwnCommentList {
        serde_json::from_str(include_str!(
            "../../../services/vink-app/contracts/http/v1/fixtures/discussion.me.ids.json"
        ))
        .unwrap()
    }
    #[test]
    fn delayed_reads_never_block_or_settle_a_new_principal_or_generation() {
        for sequence in [
            ["a/0", "b/1", "a/2"],
            ["a/0", "guest/1", "a/2"],
            ["a/0", "guest/1", "b/2"],
        ] {
            let mut s = OwnState::new(scope(sequence[0]));
            let old = s.begin().unwrap();
            assert!(s.apply_list(&old, list(), false));
            s.author = true;
            for actor in &sequence[1..] {
                s.change_scope(scope(actor));
                assert!(s.comments.is_empty() && !s.author && !s.loading);
                let next = s.begin().unwrap();
                assert!(!s.apply_list(&old, list(), false));
                s.finish(&old, Some(ApiError::Unavailable));
                assert!(s.loading, "old completion cannot clear new loading");
                assert!(s.apply_list(&next, list(), false));
                s.finish(&next, None);
                assert!(!s.loading);
            }
        }
    }
    #[test]
    fn lookup_wins_over_list_and_missing_id_is_never_invented_as_removed() {
        let mut s = OwnState::new(scope("a/0"));
        let t = s.begin().unwrap();
        let mut page = list();
        let id = page.comments[0].comment_id.clone();
        s.apply_list(&t, page.clone(), false);
        let mut approved = page.comments[0].clone();
        approved.status = CommentStatus::Approved;
        s.apply_lookup(
            &t,
            std::slice::from_ref(&id),
            OwnCommentList {
                work_id: t.scope.work_id.clone(),
                comments: vec![approved.clone()],
                next_cursor: None,
            },
        );
        s.apply_list(&t, page.clone(), false); // older listing snapshot cannot downgrade lookup
        assert_eq!(s.comments[&id].status, CommentStatus::Approved);
        // Approved belongs to the public list, loaded or not: never in the private tier.
        assert!(!s.private_ids().contains(&id));
        s.apply_lookup(
            &t,
            std::slice::from_ref(&id),
            OwnCommentList {
                work_id: t.scope.work_id.clone(),
                comments: vec![],
                next_cursor: None,
            },
        );
        assert_eq!(s.comments[&id].status, CommentStatus::Approved);
        assert!(!s.comments[&id].can_remove);
        page.comments[0].status = CommentStatus::Removed;
        page.comments[0].body = None;
        s.apply_lookup(&t, std::slice::from_ref(&id), page);
        assert_eq!(s.comments[&id].body, None);
        let old = t;
        let new = s.begin().unwrap();
        assert!(!s.apply_lookup(
            &old,
            std::slice::from_ref(&id),
            OwnCommentList {
                work_id: old.scope.work_id.clone(),
                comments: vec![approved],
                next_cursor: None
            }
        ));
        s.finish(&new, None);
        assert_eq!(s.comments[&id].status, CommentStatus::Removed);
    }
    #[test]
    fn authority_failure_revokes_private_facts_but_temporary_failure_preserves_text() {
        let mut s = OwnState::new(scope("a/0"));
        let t = s.begin().unwrap();
        s.apply_list(&t, list(), false);
        s.finish(&t, Some(ApiError::Unavailable));
        assert!(!s.comments.is_empty());
        assert!(s.comments.values().all(|c| !c.can_remove));
        for error in [
            ApiError::Unauthenticated,
            ApiError::Forbidden,
            ApiError::NotFound,
        ] {
            let t = s.begin().unwrap();
            s.apply_list(&t, list(), false);
            s.finish(&t, Some(error));
            assert!(s.comments.is_empty() && s.listed.is_empty() && !s.author && !s.loading);
        }
    }
    #[test]
    fn private_tier_keeps_pending_and_rejected_and_resets_on_session_change() {
        let mut s = OwnState::new(scope("a/0"));
        let t = s.begin().unwrap();
        let mut page = list();
        let statuses = [
            CommentStatus::Pending,
            CommentStatus::Rejected,
            CommentStatus::Approved,
            CommentStatus::Removed,
        ];
        page.comments.truncate(1);
        let template = page.comments[0].clone();
        page.comments = statuses
            .iter()
            .enumerate()
            .map(|(n, status)| {
                let mut c = template.clone();
                c.comment_id = format!("own-{n}");
                c.status = *status;
                c
            })
            .collect();
        s.apply_list(&t, page, false);
        assert_eq!(
            s.private_ids(),
            ["own-1", "own-0"],
            "rejected before pending"
        );
        assert_eq!(s.summary(), "1 chờ duyệt · 1 bị từ chối");
        s.comments.get_mut("own-0").unwrap().status = CommentStatus::Approved;
        assert_eq!(s.private_ids(), ["own-1"]);
        assert_eq!(s.summary(), "1 bị từ chối");
        s.comments.get_mut("own-1").unwrap().status = CommentStatus::Removed;
        assert!(!s.has_private_items());
        assert_eq!(s.summary(), "");
        s.expanded = true;
        s.change_scope(scope("b/0"));
        assert!(!s.expanded);
        assert!(s.private_ids().is_empty());
    }
    #[test]
    fn fixtures_include_unlisted_roots_rejections_and_removed_without_body() {
        let list = list();
        assert!(list.comments.iter().any(|c| matches!(
            c.placement,
            crate::contract::OwnPlacement::Reply {
                root_listed: false,
                ..
            }
        )));
        assert!(
            list.comments
                .iter()
                .any(|c| c.status == CommentStatus::Rejected && c.rejection_reason.is_some())
        );
        assert!(
            lookup()
                .comments
                .iter()
                .any(|c| c.status == CommentStatus::Removed && c.body.is_none() && !c.can_remove)
        );
        let ids = (0..81).chain(0..81).map(|n| format!("id-{n}"));
        let batches = lookup_batches(ids);
        assert_eq!(batches.len(), 5);
        assert!(batches.iter().all(|b| b.len() <= 20));
        assert_eq!(
            batches.into_iter().flatten().collect::<BTreeSet<_>>().len(),
            81
        );
    }

    #[test]
    fn r4_removal_waits_for_one_confirmation_that_any_reload_or_lost_capability_cancels() {
        let mut s = OwnState::new(scope("a/0"));
        let t = s.begin().unwrap();
        let mut page = list();
        for c in &mut page.comments {
            c.can_remove = true;
        }
        let first = page.comments[0].comment_id.clone();
        assert!(s.apply_list(&t, page.clone(), false));
        assert!(
            !s.ask_remove(&first),
            "nothing is removable while a read is open"
        );
        s.finish(&t, None);
        assert!(!s.take_confirmed(&first), "no confirmation, no DELETE");
        assert!(s.ask_remove(&first) && s.confirming(&first));
        assert!(
            !s.ask_remove("unknown-id") && !s.confirming(&first),
            "one at a time"
        );
        assert!(s.ask_remove(&first));
        s.cancel_remove();
        assert!(!s.take_confirmed(&first));
        assert!(s.ask_remove(&first));
        assert!(s.take_confirmed(&first));
        assert!(
            !s.take_confirmed(&first),
            "consumed: a double press sends once"
        );
        // A reload cancels; so does a failed read that revokes every capability.
        assert!(s.ask_remove(&first));
        let reload = s.begin().unwrap();
        assert!(!s.confirming(&first));
        assert!(s.apply_list(&reload, page.clone(), false));
        s.finish(&reload, None);
        assert!(
            !s.confirming(&first),
            "a finished reload does not resurrect it"
        );
        assert!(s.ask_remove(&first));
        let failing = s.begin_page(false).unwrap();
        s.finish(&failing, Some(ApiError::Unavailable));
        assert!(!s.confirming(&first) && !s.take_confirmed(&first));
        // Another principal starts without any pending confirmation.
        s.change_scope(scope("b/1"));
        assert!(!s.confirming(&first));
    }
}
