//! Pages that show one subject at a time (a case, a work, a comment, an appeal, a member) and
//! which answers may still change them.
//!
//! The router keeps such a page mounted while its id changes, so an answer about the previous
//! subject can arrive under the next one. Reads commit only through the newest ticket of the
//! subject on screen. A finished write says where it landed: the page changes only when it still
//! shows that subject, while what is kept per subject (queue rows, drafts) follows the write.

use leptos::prelude::*;
use vink_read_lifecycle::{Intent, ReadOwner};

use crate::api::Failure;
use crate::session::AdminSession;

/// Reads answer for one subject under one Staff session. The shared `ReadOwner` (#933) lets only
/// the newest read for that pair commit: a reload after a write, another subject or a new session
/// generation fences every earlier answer.
pub type SubjectReads = ReadOwner<(String, String)>;
pub type SubjectTicket = vink_read_lifecycle::ReadTicket<(String, String)>;

/// Start a head read for `subject` in `session_scope`, superseding any earlier one.
/// `None` only once the owner is disposed.
pub fn begin_subject_read(
    reads: &mut SubjectReads,
    session_scope: &str,
    subject: &str,
) -> Option<SubjectTicket> {
    reads.change_scope((session_scope.to_owned(), subject.to_owned()));
    reads.begin(Intent::Refresh, None)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteTicket {
    seq: u64,
    subject: String,
}

/// One write at a time.
#[derive(Clone, Debug, Default)]
pub struct InFlightGuard {
    next: u64,
    open: Option<WriteTicket>,
}

impl InFlightGuard {
    pub fn begin(&mut self, subject: &str) -> Option<WriteTicket> {
        if self.open.is_some() {
            return None;
        }
        self.next += 1;
        let ticket = WriteTicket {
            seq: self.next,
            subject: subject.into(),
        };
        self.open = Some(ticket.clone());
        Some(ticket)
    }

    pub fn busy(&self) -> bool {
        self.open.is_some()
    }

    fn owns(&self, ticket: &WriteTicket) -> bool {
        self.open.as_ref() == Some(ticket)
    }

    pub fn finish(&mut self, ticket: &WriteTicket) -> bool {
        if self.owns(ticket) {
            self.open = None;
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.open = None;
    }
}

/// A write in flight: its subject and the Staff session that sent it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubjectWrite {
    session: String,
    ticket: WriteTicket,
}

impl SubjectWrite {
    pub fn subject(&self) -> &str {
        &self.ticket.subject
    }
}

/// What the answer to a write may still change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landed {
    /// The page shows the subject it was sent for.
    Here,
    /// The page moved to another subject or closed: only what is kept per subject.
    Elsewhere,
    /// Another Staff session is active: nothing.
    Dropped,
}

/// `open`: the write was still the page's current one. Opening another subject closes it, so
/// coming back to the first one before the answer does not count as having stayed.
fn landed(write: &SubjectWrite, open: bool, session: Option<&str>, shown: Option<&str>) -> Landed {
    if session != Some(write.session.as_str()) {
        Landed::Dropped
    } else if open && shown == Some(write.subject()) {
        Landed::Here
    } else {
        Landed::Elsewhere
    }
}

/// The reads and writes of one such page.
#[derive(Clone, Copy)]
pub struct SubjectPage {
    session: AdminSession,
    subject: Memo<String>,
    reads: StoredValue<SubjectReads>,
    writes: RwSignal<InFlightGuard>,
}

impl SubjectPage {
    /// `subject` is the id in the URL, empty when it has none.
    pub fn new(session: AdminSession, subject: Memo<String>) -> Self {
        Self {
            session,
            subject,
            reads: StoredValue::new(SubjectReads::new(Default::default())),
            writes: RwSignal::new(InFlightGuard::default()),
        }
    }

    fn shows(self, subject: &str) -> bool {
        !subject.is_empty()
            && self
                .subject
                .try_with_untracked(|shown| shown == subject)
                .unwrap_or(false)
    }

    /// `None` without a session, or when the page shows another subject.
    pub fn begin_read(self, subject: &str) -> Option<SubjectTicket> {
        if !self.shows(subject) {
            return None;
        }
        let session = self.session.scope()?;
        self.reads
            .try_update_value(|reads| begin_subject_read(reads, &session, subject))
            .flatten()
    }

    /// Ask again after every await: `false` once a newer read began, the subject or the session
    /// changed, or the page closed. A ticket stays current until then, so one read may commit in
    /// several steps.
    pub fn read_current(self, ticket: &SubjectTicket) -> bool {
        self.same_visit(ticket) && self.session.scope().as_ref() == Some(&ticket.scope.0)
    }

    /// A self-revocation checks the session itself. Its answer may change the session generation.
    pub fn same_visit(self, ticket: &SubjectTicket) -> bool {
        self.reads
            .try_with_value(|reads| reads.accepts(ticket))
            .unwrap_or(false)
            && self.shows(&ticket.scope.1)
    }

    pub fn busy(self) -> Signal<bool> {
        Signal::derive(move || self.writes.with(InFlightGuard::busy))
    }

    pub fn is_busy(self) -> bool {
        self.writes.with_untracked(InFlightGuard::busy)
    }

    /// `None` while another write is open, without a session, or when the page shows another
    /// subject.
    pub fn begin_write(self, subject: &str) -> Option<SubjectWrite> {
        if !self.shows(subject) {
            return None;
        }
        let session = self.session.scope()?;
        let ticket = self
            .writes
            .try_update(|writes| writes.begin(subject))
            .flatten()?;
        Some(SubjectWrite { session, ticket })
    }

    /// Closes `write` and says what its answer may still change.
    pub fn finish(self, write: &SubjectWrite) -> Landed {
        let open = self
            .writes
            .try_update(|writes| writes.finish(&write.ticket))
            .unwrap_or(false);
        let shown = self.subject.try_get_untracked();
        landed(
            write,
            open,
            self.session.scope().as_deref(),
            shown.as_deref(),
        )
    }

    /// [`Self::finish`] for an answer. Away from its page nobody else would report that the
    /// session ended.
    pub fn land<T>(self, write: &SubjectWrite, reply: &Result<T, Failure>) -> Landed {
        let landed = self.finish(write);
        if landed == Landed::Elsewhere
            && let Err(failure) = reply
            && failure.ends_session()
        {
            self.session.refused(failure);
        }
        landed
    }

    /// Check a replay after an await, without releasing the write until the command settles.
    pub fn write_current(self, write: &SubjectWrite) -> bool {
        self.writes
            .try_with_untracked(|guard| guard.owns(&write.ticket))
            == Some(true)
            && self.session.scope().as_ref() == Some(&write.session)
            && self.shows(write.subject())
    }

    /// The page opens a subject: a write sent from the previous visit is no longer its own.
    pub fn open_subject(self) {
        self.reads.update_value(SubjectReads::invalidate);
        self.writes.update(InFlightGuard::clear);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(guard: &mut InFlightGuard, session: &str, subject: &str) -> SubjectWrite {
        SubjectWrite {
            session: session.into(),
            ticket: guard.begin(subject).expect("no other write"),
        }
    }

    #[test]
    fn subject_reads_commit_only_the_newest_read_for_subject_and_session() {
        let mut reads = SubjectReads::new(Default::default());
        let a1 = begin_subject_read(&mut reads, "admin/1", "a").unwrap();
        let a2 = begin_subject_read(&mut reads, "admin/1", "a").unwrap();
        assert!(
            !reads.accepts(&a1),
            "a reload after a write supersedes the earlier read"
        );
        assert!(reads.accepts(&a2));
        let b = begin_subject_read(&mut reads, "admin/1", "b").unwrap();
        assert!(!reads.accepts(&a2), "another subject fences the old answer");
        let a3 = begin_subject_read(&mut reads, "admin/2", "a").unwrap();
        assert!(
            !reads.accepts(&b) && !reads.accepts(&a1),
            "A -> B -> A after step-up stays fenced"
        );
        assert!(reads.finish(&a3));
        assert!(!reads.accepts(&a3), "a finished read cannot commit twice");
        reads.dispose();
        assert!(begin_subject_read(&mut reads, "admin/2", "a").is_none());
    }

    #[test]
    fn a_post_write_history_read_cannot_replace_a_newer_read_or_a_return_visit() {
        let mut reads = SubjectReads::new(Default::default());
        let load = begin_subject_read(&mut reads, "staff", "a").unwrap();
        let history = begin_subject_read(&mut reads, "staff", "a").unwrap();
        assert!(!reads.accepts(&load));
        assert!(reads.accepts(&history));
        begin_subject_read(&mut reads, "staff", "b").unwrap();
        let back = begin_subject_read(&mut reads, "staff", "a").unwrap();
        assert!(!reads.accepts(&history));
        assert!(reads.accepts(&back));
    }

    #[test]
    fn a_guard_holds_one_write_and_finishes_it_once() {
        let mut guard = InFlightGuard::default();
        let first = guard.begin("a").expect("first write");
        assert!(guard.busy());
        assert_eq!(guard.begin("a"), None);
        assert!(guard.finish(&first));
        assert!(!guard.finish(&first));
        assert!(!guard.busy());
        assert!(guard.begin("a").is_some());
    }

    #[test]
    fn a_write_changes_the_page_only_while_it_shows_its_subject() {
        let mut guard = InFlightGuard::default();
        let sent = write(&mut guard, "admin/1", "a");
        for (open, session, shown, expected) in [
            (true, Some("admin/1"), Some("a"), Landed::Here),
            // The id changed before the page's effect closed the write.
            (true, Some("admin/1"), Some("b"), Landed::Elsewhere),
            (false, Some("admin/1"), Some("b"), Landed::Elsewhere),
            (false, Some("admin/1"), None, Landed::Elsewhere),
            (true, Some("admin/2"), Some("a"), Landed::Dropped),
            (true, None, Some("a"), Landed::Dropped),
            (false, None, None, Landed::Dropped),
        ] {
            assert_eq!(
                landed(&sent, open, session, shown),
                expected,
                "open={open} session={session:?} shown={shown:?}"
            );
        }
    }

    /// A → B → A: the first answer must neither close nor pass for the write sent on return.
    #[test]
    fn a_late_answer_leaves_the_next_write_open() {
        let mut guard = InFlightGuard::default();
        let old = write(&mut guard, "admin/1", "a");
        guard.clear();
        guard.clear();
        let new = write(&mut guard, "admin/1", "a");
        assert!(!guard.owns(&old.ticket), "must not replay the old command");
        assert!(guard.owns(&new.ticket));
        let open = guard.finish(&old.ticket);
        assert_eq!(
            landed(&old, open, Some("admin/1"), Some("a")),
            Landed::Elsewhere
        );
        assert!(guard.busy());
        let open = guard.finish(&new.ticket);
        assert_eq!(landed(&new, open, Some("admin/1"), Some("a")), Landed::Here);
    }
}
