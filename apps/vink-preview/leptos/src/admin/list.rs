//! The Members list as an owned, versioned read model. The host keeps it across pages so Back
//! returns the same query, the pages already loaded, the scroll offset and the focused person
//! without reading again. Replies carry a [`ReadTicket`]; one for an older query is dropped.

use vink_ui::{Content, EmptyKind, Phase, ProblemKind, RegionState};

use super::backend::{Failure, Id, Member, Page};

/// The identity of one read: the query epoch, the query and the cursor it asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadTicket {
    epoch: u64,
    pub q: String,
    pub cursor: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Applied,
    /// The reply belongs to an older query or epoch and changed nothing.
    Stale,
}

/// How a read failure is shown. Session and permission failures are the gate's business.
pub fn problem_kind(failure: &Failure) -> ProblemKind {
    match failure {
        Failure::Network => ProblemKind::Network,
        Failure::SessionExpired => ProblemKind::SessionExpired,
        Failure::StaffIneligible => ProblemKind::Forbidden,
        Failure::Reauth => ProblemKind::AuthRequired,
        Failure::NotFound => ProblemKind::NotFound,
        _ => ProblemKind::Unknown,
    }
}

#[derive(Clone, Debug, Default)]
pub struct ListState {
    /// What is typed in the search box (not yet applied).
    pub input: String,
    q: String,
    items: Vec<Member>,
    next_cursor: Option<String>,
    epoch: u64,
    reading: bool,
    loaded: bool,
    failed: Option<ProblemKind>,
    /// Scroll offset of the results, restored when the list is shown again.
    pub scroll_top: i32,
    /// The person whose link had focus when the list was left.
    pub focus: Option<Id>,
}

impl ListState {
    pub fn new(q: &str) -> Self {
        Self {
            input: q.into(),
            q: q.trim().into(),
            ..Self::default()
        }
    }

    pub fn q(&self) -> &str {
        self.q.trim()
    }

    pub fn items(&self) -> &[Member] {
        &self.items
    }

    pub fn has_more(&self) -> bool {
        self.next_cursor.is_some()
    }

    pub fn reading(&self) -> bool {
        self.reading
    }

    pub fn failed(&self) -> Option<ProblemKind> {
        self.failed
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// A new query: the old cursor, rows and error are dropped and the epoch moves on, so a late
    /// reply for the previous query can no longer land.
    pub fn begin_search(&mut self, q: &str) -> ReadTicket {
        self.epoch += 1;
        self.q = q.trim().into();
        self.items.clear();
        self.next_cursor = None;
        self.loaded = false;
        self.failed = None;
        self.reading = true;
        ReadTicket {
            epoch: self.epoch,
            q: self.q.clone(),
            cursor: None,
        }
    }

    /// The next page of the current query; none while a read is open or at the end.
    pub fn begin_more(&mut self) -> Option<ReadTicket> {
        if self.reading || !self.loaded {
            return None;
        }
        let cursor = self.next_cursor.clone()?;
        self.reading = true;
        self.failed = None;
        Some(ReadTicket {
            epoch: self.epoch,
            q: self.q.clone(),
            cursor: Some(cursor),
        })
    }

    /// "Thử lại": the first page again if it never arrived, else the next page.
    pub fn retry(&mut self) -> Option<ReadTicket> {
        if self.reading {
            return None;
        }
        if self.loaded {
            self.begin_more()
        } else {
            let q = self.q.clone();
            Some(self.begin_search(&q))
        }
    }

    pub fn complete(&mut self, ticket: &ReadTicket, result: Result<Page, Failure>) -> Outcome {
        if ticket.epoch != self.epoch || !self.reading {
            return Outcome::Stale;
        }
        self.reading = false;
        match result {
            Ok(page) => {
                self.failed = None;
                self.loaded = true;
                for item in page.items {
                    if !self
                        .items
                        .iter()
                        .any(|m| m.principal_id == item.principal_id)
                    {
                        self.items.push(item);
                    }
                }
                self.next_cursor = page.next_cursor;
            }
            Err(failure) => self.failed = Some(problem_kind(&failure)),
        }
        Outcome::Applied
    }

    /// A write changed this person: the list shows the new facts when the person comes back.
    pub fn patch(&mut self, member: &Member) {
        if let Some(row) = self
            .items
            .iter_mut()
            .find(|m| m.principal_id == member.principal_id)
        {
            *row = member.clone();
        }
    }

    /// The session or the permission is gone: nothing read for the person may stay on screen.
    pub fn clear(&mut self) {
        let q = self.q.clone();
        self.begin_search(&q);
        self.reading = false;
    }

    /// Content × Phase of the results region (`shared/states.md`).
    pub fn region(&self) -> RegionState {
        let content = if !self.loaded && self.items.is_empty() {
            Content::Absent
        } else if self.items.is_empty() {
            Content::Empty(if self.q.is_empty() {
                EmptyKind::FirstUse
            } else {
                EmptyKind::NoResults
            })
        } else {
            Content::PRESENT
        };
        let phase = if self.reading {
            Phase::LOADING
        } else if let Some(kind) = self.failed {
            Phase::Failed(kind)
        } else if content == Content::Absent {
            // Before the host starts the first read, the region is already waiting for it.
            Phase::LOADING
        } else {
            Phase::Idle
        };
        RegionState::new(content, phase)
    }

    /// The polite one-line status: what the results are, never a count the person did not load.
    pub fn summary(&self) -> String {
        match (self.reading, self.loaded, self.items.len()) {
            (true, false, _) => "Đang tải thành viên".into(),
            (true, true, n) => format!("Đang tải thêm · đã tải {n} thành viên"),
            (false, true, 0) => "Không có thành viên khớp".into(),
            (false, true, n) if self.has_more() => format!("Đã tải {n} thành viên · còn nữa"),
            (false, true, n) => format!("Đã tải {n} thành viên · hết danh sách"),
            (false, false, _) if self.failed.is_some() => "Chưa tải được thành viên".into(),
            _ => "Đang tải thành viên".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::backend::{Backend, Op, Plan, Reply};
    use super::*;

    fn read(backend: &mut Backend, ticket: &ReadTicket, plan: Plan) -> Result<Page, Failure> {
        match backend.handle(
            &Op::Search {
                q: ticket.q.clone(),
                cursor: ticket.cursor.clone(),
            },
            plan,
        ) {
            Ok(Reply::Page(page)) => Ok(page),
            Ok(other) => panic!("{other:?}"),
            Err(failure) => Err(failure),
        }
    }

    #[test]
    fn pages_accumulate_and_a_failed_page_keeps_what_was_read() {
        let mut b = Backend::new(false, true);
        let mut list = ListState::default();
        let t = list.begin_search("");
        assert_eq!(
            list.complete(&t, read(&mut b, &t, Plan::Normal)),
            Outcome::Applied
        );
        assert_eq!(list.items().len(), 5);
        assert!(list.has_more());
        let more = list.begin_more().unwrap();
        assert!(list.begin_more().is_none(), "one read at a time");
        list.complete(&more, read(&mut b, &more, Plan::Disconnect));
        assert_eq!(list.items().len(), 5, "rows already read stay");
        assert_eq!(list.failed(), Some(ProblemKind::Network));
        let again = list.retry().expect("retry the same page");
        assert_eq!(again.cursor, more.cursor);
        list.complete(&again, read(&mut b, &again, Plan::Normal));
        assert_eq!(list.items().len(), 10);
        assert_eq!(list.failed(), None);
    }

    #[test]
    fn a_new_query_drops_the_old_cursor_and_a_late_reply_cannot_land() {
        let mut b = Backend::new(false, true);
        let mut list = ListState::default();
        let all = list.begin_search("");
        let late = read(&mut b, &all, Plan::Normal);
        let typed = list.begin_search("tuyết");
        assert!(!list.has_more() && list.items().is_empty());
        // The reply for the previous query arrives after the query changed.
        assert_eq!(list.complete(&all, late), Outcome::Stale);
        assert!(list.items().is_empty(), "the stale page did not show");
        assert_eq!(
            list.complete(&typed, read(&mut b, &typed, Plan::Normal)),
            Outcome::Applied
        );
        assert_eq!(list.items().len(), 1);
        // The old cursor is also refused by the server for the new query.
        let old_cursor = match read(&mut b, &all, Plan::Normal) {
            Ok(page) => page.next_cursor,
            Err(_) => None,
        };
        let forged = ReadTicket {
            epoch: list.epoch,
            q: "tuyết".into(),
            cursor: old_cursor,
        };
        assert_eq!(
            read(&mut b, &forged, Plan::Normal),
            Err(Failure::Validation("cursor"))
        );
    }

    #[test]
    fn a_reply_is_applied_only_once() {
        let mut b = Backend::new(false, true);
        let mut list = ListState::default();
        let t = list.begin_search("");
        let page = read(&mut b, &t, Plan::Normal);
        assert_eq!(list.complete(&t, page.clone()), Outcome::Applied);
        assert_eq!(list.complete(&t, page), Outcome::Stale);
        assert_eq!(list.items().len(), 5);
    }

    #[test]
    fn region_follows_content_and_phase_and_is_always_lawful() {
        let mut b = Backend::new(false, true);
        let mut list = ListState::default();
        assert!(list.region().layout().is_ok(), "before the first read");
        let t = list.begin_search("không có ai");
        assert_eq!(
            list.region(),
            RegionState::new(Content::Absent, Phase::LOADING)
        );
        list.complete(&t, read(&mut b, &t, Plan::Normal));
        assert_eq!(
            list.region(),
            RegionState::new(Content::Empty(EmptyKind::NoResults), Phase::Idle)
        );
        let t = list.begin_search("");
        list.complete(&t, read(&mut b, &t, Plan::Disconnect));
        assert_eq!(
            list.region(),
            RegionState::new(Content::Absent, Phase::Failed(ProblemKind::Network))
        );
        assert!(list.region().layout().is_ok());
        let t = list.retry().unwrap();
        list.complete(&t, read(&mut b, &t, Plan::Normal));
        assert_eq!(
            list.region(),
            RegionState::new(Content::PRESENT, Phase::Idle)
        );
    }

    #[test]
    fn a_patch_updates_the_row_that_back_will_show() {
        let mut b = Backend::new(false, true);
        let mut list = ListState::default();
        let t = list.begin_search("");
        list.complete(&t, read(&mut b, &t, Plan::Normal));
        let mut changed = list.items()[1].clone();
        changed.admin_seat = !changed.admin_seat;
        list.patch(&changed);
        assert_eq!(list.items()[1], changed);
        list.scroll_top = 120;
        list.focus = Some(changed.principal_id.clone());
        assert_eq!(
            (list.scroll_top, list.focus.clone()),
            (120, Some(changed.principal_id))
        );
    }

    #[test]
    fn clearing_for_a_lost_session_removes_every_row() {
        let mut b = Backend::new(false, true);
        let mut list = ListState::default();
        let t = list.begin_search("");
        list.complete(&t, read(&mut b, &t, Plan::Normal));
        list.clear();
        assert!(list.items().is_empty() && !list.reading() && !list.has_more());
    }

    #[test]
    fn the_summary_says_what_was_loaded() {
        let mut b = Backend::new(false, true);
        let mut list = ListState::default();
        let t = list.begin_search("");
        assert_eq!(list.summary(), "Đang tải thành viên");
        list.complete(&t, read(&mut b, &t, Plan::Normal));
        assert_eq!(list.summary(), "Đã tải 5 thành viên · còn nữa");
    }
}
