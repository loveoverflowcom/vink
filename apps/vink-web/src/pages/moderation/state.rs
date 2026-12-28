//! Pure rules of the Moderator pages: who may act, how pages join, what a lost or refused answer
//! meant and which outcome the queue shows next. Unit tests see this module, not the browser-only
//! ones beside it.
use crate::contract::ApiError;
use crate::contract::work_cases::{WorkCase, WorkCaseDetail, WorkCasePage, WorkCaseVerdict};
use std::cell::RefCell;
use vink_ui::Tone;

#[cfg(feature = "browser")]
pub(super) const MESSAGE_LIMIT: usize = 240;
#[cfg(feature = "browser")]
pub(super) const NOTE_LIMIT: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Free,
    Mine,
    Other,
    Escalated,
    Done,
}

/// The server names the holder only to that holder, so a claimed case without a name is
/// somebody else's. A state this build does not know allows no action.
pub(super) fn stage(state: &str, claimed_by: Option<&str>, viewer: &str) -> Stage {
    match state {
        "queued" => Stage::Free,
        "claimed" if claimed_by == Some(viewer) => Stage::Mine,
        "claimed" => Stage::Other,
        "escalated" => Stage::Escalated,
        _ => Stage::Done,
    }
}

/// The loaded queue. Pages join only under one authority and without repeats.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Queue {
    pub authority: String,
    pub items: Vec<WorkCase>,
    pub next: Option<String>,
    pub pages: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Joined {
    Added,
    /// The authority or the order moved: read again from the first page.
    Restart,
}

impl Queue {
    pub fn first(page: WorkCasePage) -> Self {
        Self {
            authority: page.authority_key,
            items: page.items,
            next: page.next_cursor,
            pages: 1,
        }
    }

    pub fn join(&mut self, page: WorkCasePage) -> Joined {
        let repeats = page
            .items
            .iter()
            .any(|new| self.items.iter().any(|old| old.id == new.id));
        let stuck =
            page.next_cursor.is_some() && (page.items.is_empty() || page.next_cursor == self.next);
        if page.authority_key != self.authority || repeats || stuck {
            return Joined::Restart;
        }
        self.items.extend(page.items);
        self.next = page.next_cursor;
        self.pages += 1;
        Joined::Added
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Claim,
    Release,
    Escalate,
    Note(String),
    Approve(Option<String>),
    Reject(String),
}

/// What a fresh read says about a command whose answer never arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Settled {
    Applied,
    /// Same version, nothing written yet. Sending again is safe: both requests carry this
    /// version, so the server accepts at most one.
    NotApplied,
    /// The case moved in another way.
    Moved,
}

pub(super) fn settle(
    command: &Command,
    before: &WorkCaseDetail,
    now: &WorkCaseDetail,
    viewer: &str,
) -> Settled {
    if now.version == before.version && now.state == before.state {
        return Settled::NotApplied;
    }
    let stage = stage(&now.state, now.claimed_by.as_deref(), viewer);
    let applied = match command {
        Command::Claim => stage == Stage::Mine,
        Command::Release => stage != Stage::Mine && stage != Stage::Done,
        Command::Escalate => stage == Stage::Escalated,
        Command::Note(text) => now
            .notes
            .iter()
            .any(|note| note.note == *text && before.notes.iter().all(|old| old.id != note.id)),
        // A concluded case stays readable only while this revision is public.
        Command::Approve(_) => stage == Stage::Done,
        Command::Reject(_) => false,
    };
    if applied {
        Settled::Applied
    } else {
        Settled::Moved
    }
}

/// The author's message is one line; pasted line breaks become spaces.
pub(super) fn message(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The request may have reached the server: only a fresh read can tell.
pub(super) fn uncertain(error: &ApiError) -> bool {
    matches!(
        error,
        ApiError::Network | ApiError::Unavailable | ApiError::Unexpected { status: 0 | 500.. }
    )
}

/// An answer about another verdict proves nothing about this one.
pub(super) fn settled_as(verdict: WorkCaseVerdict, sent: WorkCaseVerdict) -> Result<(), ApiError> {
    if verdict == sent {
        Ok(())
    } else {
        Err(ApiError::Network)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Notice {
    pub tone: Tone,
    pub title: &'static str,
    pub text: &'static str,
}

#[cfg(feature = "browser")]
pub(super) const NOT_SENT: Notice = Notice {
    tone: Tone::Warning,
    title: "Chưa gửi được",
    text: "Chữ bạn viết vẫn còn. Hãy gửi lại.",
};
pub(super) const CHANGED: Notice = Notice {
    tone: Tone::Warning,
    title: "Bài đã thay đổi",
    text: "Đây là trạng thái mới nhất.",
};
pub(super) const REFUSED: Notice = Notice {
    tone: Tone::Error,
    title: "Chưa ghi được",
    text: "Hãy thử lại, hoặc chuyển bài lên Admin.",
};
pub(super) const AUTHOR_SUSPENDED: Notice = Notice {
    tone: Tone::Warning,
    title: "Tạm dừng duyệt bài",
    text: "Tài khoản bot đang bị đình chỉ. Bạn có thể duyệt lại khi tài khoản được mở.",
};
pub(super) const APPEALED: Notice = Notice {
    tone: Tone::Warning,
    title: "Chỉ Admin kết luận được bài này",
    text: "Tác giả đang có phản đối chờ xem xét.",
};
/// MOD-17: only an Admin approves this level, and a Moderator may still withdraw the public text.
pub(super) const ADMIN_LEVEL: Notice = Notice {
    tone: Tone::Warning,
    title: "Chỉ Admin duyệt được bài này",
    text: "Nếu bài vi phạm, bạn vẫn có thể từ chối.",
};
pub(super) const INVALID: Notice = Notice {
    tone: Tone::Error,
    title: "Chữ này chưa gửi được",
    text: "Hãy bỏ ký tự đặc biệt rồi thử lại.",
};

/// A definite refusal, explained from the case read right after it.
pub(super) fn explain(
    command: &Command,
    error: &ApiError,
    now: &WorkCaseDetail,
    unchanged: bool,
) -> Notice {
    match error {
        ApiError::Invalid { .. } => INVALID,
        _ if !unchanged => CHANGED,
        ApiError::AuthorSuspended if matches!(command, Command::Approve(_)) => AUTHOR_SUSPENDED,
        ApiError::Forbidden
            if matches!(command, Command::Approve(_))
                && now.review_level.as_deref() == Some("admin") =>
        {
            ADMIN_LEVEL
        }
        // Still held at the same version, so the refusal is about the work, not the holder.
        ApiError::Forbidden if matches!(command, Command::Approve(_) | Command::Reject(_)) => {
            APPEALED
        }
        _ => REFUSED,
    }
}

/// What ended a case, handed from its page to the queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Finished {
    Rejected(String),
    /// A rejection whose answer was lost and whose case is no longer readable.
    MaybeRejected,
    Left,
}

thread_local! {
    /// In memory, for one navigation and one session scope.
    static OUTCOME: RefCell<Option<(String, Finished)>> = const { RefCell::new(None) };
}

pub(super) fn hand_over(scope: String, finished: Finished) {
    OUTCOME.set(Some((scope, finished)));
}

pub(super) fn take(scope: &str) -> Option<Finished> {
    OUTCOME
        .take()
        .filter(|(owner, _)| owner == scope)
        .map(|(_, finished)| finished)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::work_cases::WorkCaseNote;

    const ME: &str = "22222222-2222-4222-8222-222222222222";

    fn page() -> WorkCasePage {
        serde_json::from_str(include_str!(
            "../../../../../services/vink-app/contracts/http/v1/fixtures/moderation.works.page.json"
        ))
        .unwrap()
    }

    fn detail(version: i64, state: &str, mine: bool) -> WorkCaseDetail {
        WorkCaseDetail {
            review_level: None,
            author_kind: None,
            images: vec![],
            id: "c1".into(),
            revision_id: Some("r1".into()),
            title: Some("Đêm mưa".into()),
            document: None,
            author_name: "Hà Vy".into(),
            avatar: None,
            version,
            state: state.into(),
            claimed_by: mine.then(|| ME.into()),
            notes: vec![],
            created_at: "2026-11-16T00:00:00Z".into(),
        }
    }

    #[test]
    fn only_the_named_holder_may_decide() {
        assert_eq!(stage("queued", None, ME), Stage::Free);
        assert_eq!(stage("claimed", Some(ME), ME), Stage::Mine);
        assert_eq!(stage("claimed", None, ME), Stage::Other);
        assert_eq!(stage("escalated", None, ME), Stage::Escalated);
        for state in ["concluded", "closed", "a_later_state"] {
            assert_eq!(stage(state, Some(ME), ME), Stage::Done, "{state}");
        }
    }

    #[test]
    fn pages_join_only_under_one_authority_without_repeats() {
        let mut queue = Queue::first(page());
        assert_eq!(queue.items[0].author_name, "Nhật Ánh");
        let whole = queue.clone();
        assert_eq!(queue.join(page()), Joined::Restart, "same case again");
        let mut next = page();
        next.items[0].id = "other".into();
        next.next_cursor = None;
        let mut foreign = next.clone();
        foreign.authority_key = "another".into();
        assert_eq!(queue.join(foreign), Joined::Restart);
        assert_eq!(queue, whole, "a refused page changes nothing");
        assert_eq!(queue.join(next), Joined::Added);
        assert_eq!((queue.items.len(), queue.pages), (2, 2));
        assert!(queue.next.is_none());
    }

    #[test]
    fn a_lost_answer_is_settled_from_the_next_read() {
        let mine = detail(2, "claimed", true);
        let reject = Command::Reject("Ghi rõ nguồn".into());
        assert_eq!(settle(&reject, &mine, &mine, ME), Settled::NotApplied);
        assert_eq!(
            settle(&Command::Claim, &detail(1, "queued", false), &mine, ME),
            Settled::Applied
        );
        assert_eq!(
            settle(
                &Command::Claim,
                &detail(1, "queued", false),
                &detail(2, "claimed", false),
                ME
            ),
            Settled::Moved,
            "another Moderator was first"
        );
        for after in [detail(3, "queued", false), detail(4, "claimed", false)] {
            assert_eq!(
                settle(&Command::Release, &mine, &after, ME),
                Settled::Applied,
                "given back, whoever holds it now"
            );
        }
        assert_eq!(
            settle(&Command::Release, &mine, &detail(3, "claimed", true), ME),
            Settled::Moved,
            "still mine: only something else was written"
        );
        assert_eq!(
            settle(
                &Command::Escalate,
                &mine,
                &detail(3, "escalated", false),
                ME
            ),
            Settled::Applied
        );
        assert_eq!(
            settle(
                &Command::Approve(None),
                &mine,
                &detail(3, "concluded", false),
                ME
            ),
            Settled::Applied
        );
        // Readable and concluded means public, so it can never confirm a rejection.
        assert_eq!(
            settle(&reject, &mine, &detail(3, "concluded", false), ME),
            Settled::Moved
        );
    }

    #[test]
    fn a_note_counts_only_when_it_is_new() {
        let note = |id: &str| WorkCaseNote {
            id: id.into(),
            note: "Đã đối chiếu".into(),
            created_at: String::new(),
        };
        let mut before = detail(2, "claimed", true);
        before.notes = vec![note("n1")];
        let mut now = detail(3, "claimed", true);
        now.notes = vec![note("n1")];
        let command = Command::Note("Đã đối chiếu".into());
        assert_eq!(settle(&command, &before, &now, ME), Settled::Moved);
        now.notes.push(note("n2"));
        assert_eq!(settle(&command, &before, &now, ME), Settled::Applied);
    }

    #[test]
    fn a_message_is_one_line_and_keeps_vietnamese() {
        assert_eq!(
            message("  Ảnh thứ hai\n cần ghi rõ nguồn \n"),
            "Ảnh thứ hai cần ghi rõ nguồn"
        );
        assert_eq!(message(" \n "), "");
    }

    #[test]
    fn only_answers_that_may_have_been_written_are_uncertain() {
        assert!(uncertain(&ApiError::Network));
        assert!(uncertain(&ApiError::Unavailable));
        assert!(uncertain(&ApiError::Unexpected { status: 502 }));
        assert!(!uncertain(&ApiError::Unexpected { status: 409 }));
        assert!(!uncertain(&ApiError::Forbidden));
    }

    #[test]
    fn a_refusal_is_explained_from_the_state_read_after_it() {
        let reject = Command::Reject("Ghi rõ nguồn".into());
        let approve = Command::Approve(None);
        let now = detail(2, "claimed", true);
        assert_eq!(explain(&reject, &ApiError::Forbidden, &now, true), APPEALED);
        assert_eq!(explain(&reject, &ApiError::Forbidden, &now, false), CHANGED);
        assert_eq!(
            explain(&Command::Claim, &ApiError::Forbidden, &now, true),
            REFUSED,
            "only a decision is held back by an appeal"
        );
        let held = ApiError::AuthorSuspended;
        assert!(!uncertain(&held));
        assert_eq!(explain(&approve, &held, &now, true), AUTHOR_SUSPENDED);
        assert_eq!(explain(&approve, &held, &now, false), CHANGED);
        assert_eq!(explain(&reject, &held, &now, true), REFUSED);
        let conflict = ApiError::Unexpected { status: 409 };
        assert_eq!(explain(&reject, &conflict, &now, false), CHANGED);
        assert_eq!(explain(&reject, &conflict, &now, true), REFUSED);
        let invalid = ApiError::Invalid { field: None };
        assert_eq!(explain(&reject, &invalid, &now, true), INVALID);

        assert_eq!(
            explain(&approve, &ApiError::Forbidden, &now, true),
            APPEALED
        );
        let admin_level = WorkCaseDetail {
            review_level: Some("admin".into()),
            ..now
        };
        for (command, notice) in [(&approve, ADMIN_LEVEL), (&reject, APPEALED)] {
            assert_eq!(
                explain(command, &ApiError::Forbidden, &admin_level, true),
                notice,
                "MOD-17 holds back the approval alone"
            );
        }
    }

    #[test]
    fn an_answer_about_another_verdict_is_not_a_success() {
        use WorkCaseVerdict::{Approved, Rejected};
        assert_eq!(settled_as(Approved, Approved), Ok(()));
        assert!(uncertain(&settled_as(Rejected, Approved).unwrap_err()));
    }

    #[test]
    fn an_outcome_reaches_only_the_session_that_produced_it_and_only_once() {
        hand_over("a/1".into(), Finished::Left);
        assert_eq!(take("b/1"), None, "another account never sees it");
        assert_eq!(take("a/1"), None, "nor does it wait for a later visit");
        hand_over("a/1".into(), Finished::Rejected("Ghi rõ nguồn".into()));
        assert_eq!(take("a/1"), Some(Finished::Rejected("Ghi rõ nguồn".into())));
        assert_eq!(take("a/1"), None);
        hand_over("a/1".into(), Finished::MaybeRejected);
        assert_eq!(take("a/1"), Some(Finished::MaybeRejected));
    }
}
