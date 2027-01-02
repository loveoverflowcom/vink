//! A list read page by page: the moderation queues, the feedback lanes and Nhật ký. It knows pages,
//! cursors and late answers, not what the rows are. Each feature keeps its own endpoint, filters,
//! row key and copy; the member list keeps its own rule for a refused read.

use leptos::prelude::*;
use vink_ui::{Content, EmptyKind, Phase, ProblemKind, RecoveryIntent, RegionState};

use crate::api::Failure;
use crate::session::AdminSession;

pub fn problem_kind(failure: &Failure) -> ProblemKind {
    match failure {
        Failure::Network => ProblemKind::Network,
        Failure::Unauthenticated => ProblemKind::SessionExpired,
        Failure::Ineligible | Failure::Forbidden | Failure::AccountDisabled | Failure::Recused => {
            ProblemKind::Forbidden
        }
        Failure::Reauthenticate => ProblemKind::AuthRequired,
        Failure::NotFound => ProblemKind::NotFound,
        _ => ProblemKind::Unknown,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueReadTicket {
    pub seq: u64,
    pub cursor: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadOutcome {
    Applied,
    Stale,
}

/// What the person asked of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadIntent {
    /// The first page again; the rows go.
    Refresh,
    More,
    /// The read that failed, at the same cursor.
    Retry,
}

#[derive(Clone, Debug)]
pub struct QueueTabState<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
    pub authority_key: Option<String>,
    pub pending_total: Option<i64>,
    pub authority_changed: bool,
    seq: u64,
    reading_seq: Option<u64>,
    loaded: bool,
    failed: Option<ProblemKind>,
    pub scroll_y: f64,
    pub focus: Option<String>,
}

impl<T> Default for QueueTabState<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            next_cursor: None,
            authority_key: None,
            pending_total: None,
            authority_changed: false,
            seq: 0,
            reading_seq: None,
            loaded: false,
            failed: None,
            scroll_y: 0.0,
            focus: None,
        }
    }
}

impl<T> QueueTabState<T> {
    pub fn reading(&self) -> bool {
        self.reading_seq.is_some()
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn failed(&self) -> Option<ProblemKind> {
        self.failed
    }

    /// The next page did not come, and asking again can help. The rows on screen are still good, so
    /// the page says it beside “Tải thêm”, where the person is, not above the first row.
    pub fn more_failed(&self) -> bool {
        self.loaded
            && self
                .failed
                .is_some_and(|kind| kind.allows(RecoveryIntent::Retry))
    }

    pub fn has_more(&self) -> bool {
        self.next_cursor.is_some()
    }

    pub fn begin_refresh(&mut self) -> QueueReadTicket {
        self.seq += 1;
        let seq = self.seq;
        self.items.clear();
        self.next_cursor = None;
        self.authority_key = None;
        self.pending_total = None;
        self.authority_changed = false;
        self.loaded = false;
        self.failed = None;
        self.reading_seq = Some(seq);
        self.scroll_y = 0.0;
        self.focus = None;
        QueueReadTicket { seq, cursor: None }
    }

    pub fn begin_more(&mut self) -> Option<QueueReadTicket> {
        if self.reading() || !self.loaded {
            return None;
        }
        let cursor = self.next_cursor.clone()?;
        self.seq += 1;
        let seq = self.seq;
        self.reading_seq = Some(seq);
        self.failed = None;
        Some(QueueReadTicket {
            seq,
            cursor: Some(cursor),
        })
    }

    pub fn retry(&mut self) -> Option<QueueReadTicket> {
        if self.reading() {
            return None;
        }
        if self.loaded {
            self.begin_more()
        } else {
            Some(self.begin_refresh())
        }
    }

    fn begin(&mut self, intent: ReadIntent) -> Option<QueueReadTicket> {
        match intent {
            ReadIntent::Refresh => Some(self.begin_refresh()),
            ReadIntent::More => self.begin_more(),
            ReadIntent::Retry => self.retry(),
        }
    }

    pub fn complete_page<F>(
        &mut self,
        ticket: &QueueReadTicket,
        result: Result<QueuePageData<T>, Failure>,
        key_fn: F,
    ) -> ReadOutcome
    where
        F: Fn(&T) -> &str,
    {
        if self.reading_seq != Some(ticket.seq) {
            return ReadOutcome::Stale;
        }
        self.reading_seq = None;
        match result {
            Ok(page) => {
                self.failed = None;
                self.loaded = true;
                if let Some(total) = page.pending_total {
                    self.pending_total = Some(total);
                }
                if ticket.cursor.is_some()
                    && let (Some(prev), Some(next)) =
                        (self.authority_key.as_deref(), page.authority_key.as_deref())
                    && prev != next
                {
                    // Authority changed across cursor pages: discard partial slice and replace cleanly.
                    self.authority_changed = true;
                    self.items = page.items;
                    self.authority_key = page.authority_key;
                    self.next_cursor = page.next_cursor;
                    return ReadOutcome::Applied;
                }
                if page.authority_key.is_some() {
                    self.authority_key = page.authority_key;
                }
                for item in page.items {
                    let item_key = key_fn(&item);
                    if !self
                        .items
                        .iter()
                        .any(|existing| key_fn(existing) == item_key)
                    {
                        self.items.push(item);
                    }
                }
                self.next_cursor = page.next_cursor;
            }
            Err(failure) => self.failed = Some(problem_kind(&failure)),
        }
        ReadOutcome::Applied
    }

    /// No answer will settle this read: the session that asked is gone. The rows stay and the
    /// person can ask again, where leaving the read open would block every next one.
    pub fn abandon(&mut self, ticket: &QueueReadTicket) {
        if self.reading_seq == Some(ticket.seq) {
            self.reading_seq = None;
            self.failed = Some(ProblemKind::Unknown);
        }
    }

    pub fn remove_by_key<F>(&mut self, target_key: &str, key_fn: F)
    where
        F: Fn(&T) -> &str,
    {
        self.items.retain(|item| key_fn(item) != target_key);
    }

    pub fn region(&self, visible_count: usize, no_results: bool) -> RegionState {
        let content = if !self.loaded && self.items.is_empty() {
            Content::Absent
        } else if visible_count == 0 {
            Content::Empty(if no_results {
                EmptyKind::NoResults
            } else {
                EmptyKind::FirstUse
            })
        } else {
            Content::PRESENT
        };
        let phase = if self.reading() {
            Phase::LOADING
        } else if let Some(kind) = self.failed.filter(|_| !self.more_failed()) {
            Phase::Failed(kind)
        } else if content == Content::Absent {
            Phase::LOADING
        } else {
            Phase::Idle
        };
        RegionState::new(content, phase)
    }

    /// The one line above the rows: how many are shown, with “+” while more pages remain.
    /// Empty when the region below already says there is nothing or that the read failed.
    pub fn summary(&self, noun: &str, visible_count: usize) -> String {
        if visible_count > 0 {
            let more = if self.has_more() { "+" } else { "" };
            format!("{visible_count}{more} {noun}")
        } else if self.loaded || self.failed.is_some() {
            String::new()
        } else {
            format!("Đang tải {noun}…")
        }
    }
}

pub struct QueuePageData<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
    pub authority_key: Option<String>,
    pub pending_total: Option<i64>,
}

/// One page read, tied to the list and to the Staff session that asked for it.
pub struct PageRead<T: Send + Sync + 'static> {
    session: AdminSession,
    scope: String,
    list: RwSignal<QueueTabState<T>>,
    ticket: QueueReadTicket,
}

impl<T: Send + Sync + 'static> PageRead<T> {
    /// `None` when there is nothing to send: a read is already open, no page is left, or no
    /// session may ask.
    pub fn start(
        session: AdminSession,
        list: RwSignal<QueueTabState<T>>,
        intent: ReadIntent,
    ) -> Option<Self> {
        let ticket = list.try_update(|list| list.begin(intent)).flatten()?;
        let Some(scope) = session.scope() else {
            list.update(|list| list.abandon(&ticket));
            return None;
        };
        Some(Self {
            session,
            scope,
            list,
            ticket,
        })
    }

    pub fn cursor(&self) -> Option<&str> {
        self.ticket.cursor.as_deref()
    }

    /// Settles the read. Only an answer of the current session reaches the rows; one of an
    /// earlier session, or one that ends it, only closes the read.
    pub fn commit(
        self,
        reply: Result<QueuePageData<T>, Failure>,
        key: impl Fn(&T) -> &str,
    ) -> ReadOutcome {
        let Self {
            session,
            scope,
            list,
            ticket,
        } = self;
        let ended = reply.as_ref().err().filter(|err| err.ends_session());
        let current = !list.is_disposed() && session.scope().as_ref() == Some(&scope);
        if !current || ended.is_some() {
            list.try_update(|list| list.abandon(&ticket));
            if current && let Some(failure) = ended {
                session.refused(failure);
            }
            return ReadOutcome::Stale;
        }
        list.try_update(|list| list.complete_page(&ticket, reply, key))
            .unwrap_or(ReadOutcome::Stale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_tab_state_drops_stale_reads_dedupes_and_handles_authority_change() {
        let mut q = QueueTabState::<&'static str>::default();
        assert_eq!(q.summary("tác phẩm", 0), "Đang tải tác phẩm…");
        let stale_ticket = q.begin_refresh();
        let fresh_ticket = q.begin_refresh();

        assert_eq!(
            q.complete_page(
                &stale_ticket,
                Ok(QueuePageData {
                    items: vec!["old"],
                    next_cursor: None,
                    authority_key: Some("auth-1".into()),
                    pending_total: None,
                }),
                |row| row,
            ),
            ReadOutcome::Stale
        );
        assert!(q.reading());

        assert_eq!(
            q.complete_page(
                &fresh_ticket,
                Ok(QueuePageData {
                    items: vec!["c1"],
                    next_cursor: Some("cur-2".into()),
                    authority_key: Some("auth-1".into()),
                    pending_total: None,
                }),
                |row| row,
            ),
            ReadOutcome::Applied
        );
        assert!(!q.reading());
        assert_eq!(q.items.len(), 1);
        // More pages remain, so the count is a floor; a filter without a match adds no line.
        assert_eq!(q.summary("tác phẩm", 1), "1+ tác phẩm");
        assert_eq!(q.summary("tác phẩm", 0), "");

        // A next page that fails leaves the rows alone; only its own line says so.
        let failed_ticket = q.begin_more().expect("a page that fails");
        q.complete_page(&failed_ticket, Err(Failure::Network), |row| row);
        assert!(q.more_failed() && q.items.len() == 1);
        assert_eq!(
            q.region(1, false),
            RegionState::new(Content::PRESENT, Phase::Idle)
        );

        // Page 2 with matching authority_key deduplicates overlapping item.
        let p2_ticket = q.begin_more().expect("page 2");
        assert_eq!(
            q.complete_page(
                &p2_ticket,
                Ok(QueuePageData {
                    items: vec!["c1", "c2"],
                    next_cursor: Some("cur-3".into()),
                    authority_key: Some("auth-1".into()),
                    pending_total: None,
                }),
                |row| row,
            ),
            ReadOutcome::Applied
        );
        assert_eq!(q.items, ["c1", "c2"]);
        assert!(!q.authority_changed);

        // Page 3 with changed authority_key flags authority_changed and replaces stale items.
        let p3_ticket = q.begin_more().expect("page 3");
        assert_eq!(
            q.complete_page(
                &p3_ticket,
                Ok(QueuePageData {
                    items: vec!["c3"],
                    next_cursor: None,
                    authority_key: Some("auth-2".into()),
                    pending_total: None,
                }),
                |row| row,
            ),
            ReadOutcome::Applied
        );
        assert_eq!(q.summary("tác phẩm", 1), "1 tác phẩm");
        assert!(q.authority_changed);
        assert_eq!(q.items, ["c3"]);
    }

    /// The session changed while a page was on its way: no later answer may use it, and no read
    /// may stay open for it.
    #[test]
    fn an_abandoned_read_keeps_the_rows_and_can_be_asked_again() {
        let page = |rows: &[&'static str], cursor: Option<&str>| {
            Ok(QueuePageData {
                items: rows.to_vec(),
                next_cursor: cursor.map(str::to_owned),
                authority_key: None,
                pending_total: None,
            })
        };
        let mut q = QueueTabState::<&'static str>::default();
        let first = q.begin(ReadIntent::Refresh).unwrap();
        assert_eq!(q.begin(ReadIntent::Retry), None, "one read at a time");
        q.abandon(&first);
        assert!(!q.reading() && !q.loaded());
        assert_eq!(
            q.region(0, false),
            RegionState::new(Content::Absent, Phase::Failed(ProblemKind::Unknown))
        );
        assert_eq!(
            q.complete_page(&first, page(&["of the old session"], None), |row| row),
            ReadOutcome::Stale
        );

        let again = q.begin(ReadIntent::Retry).expect("the first page again");
        q.complete_page(&again, page(&["c1"], Some("cur-2")), |row| row);
        let more = q.begin(ReadIntent::More).unwrap();
        q.abandon(&more);
        assert!(q.more_failed() && q.items == ["c1"]);
        let retry = q.begin(ReadIntent::More).expect("the same page again");
        assert_eq!(retry.cursor.as_deref(), Some("cur-2"));
        q.abandon(&more);
        assert!(q.reading(), "an old read does not close the one after it");
    }
}
