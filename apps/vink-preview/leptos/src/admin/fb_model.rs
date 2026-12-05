//! Pure model of the Admin "Phản hồi" group (#835, PR 3/4 of #832): the two Staff lanes
//! (`GET /staff/feedback*` and `GET /staff/moderation/reports*`) as one inbox, the owned list
//! read model, the detail read model, the single in-flight write gate and the resolve command.
//! Shapes follow `reports.staff.{feedback,escalated}.{page,detail,resolve.*}.json`. No DOM, no
//! HTTP: every rule here is testable on its own.

use vink_ui::{Content, EmptyKind, Phase, ProblemKind, RegionState};

use super::backend::{Failure, Id};
use super::list::problem_kind;

/// `kind` on the wire. Account/privacy/technical feedback and content reports escalated by a
/// Moderator arrive through different Staff lanes but share one Admin inbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FbKind {
    AccountPrivacyTech,
    ContentWork,
    ContentComment,
}

impl FbKind {
    pub const fn contract(self) -> &'static str {
        match self {
            Self::AccountPrivacyTech => "account_privacy_tech",
            Self::ContentWork => "content_work",
            Self::ContentComment => "content_comment",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::AccountPrivacyTech => "Phản hồi tài khoản · riêng tư · kỹ thuật",
            Self::ContentWork => "Báo cáo tác phẩm chuyển lên Admin",
            Self::ContentComment => "Báo cáo nhận xét chuyển lên Admin",
        }
    }

    /// Short noun used in row titles.
    pub const fn short(self) -> &'static str {
        match self {
            Self::AccountPrivacyTech => "Phản hồi",
            Self::ContentWork => "Báo cáo tác phẩm",
            Self::ContentComment => "Báo cáo nhận xét",
        }
    }

    /// `true` for the feedback lane (`/staff/feedback`), `false` for escalated content reports.
    pub const fn is_feedback(self) -> bool {
        matches!(self, Self::AccountPrivacyTech)
    }
}

/// Reporter's reason. Feedback allows account/privacy/technical; content reports allow
/// spam/harassment/policy_violation/other (`Submission::parse`).
pub fn reason_label(reason: &str) -> &'static str {
    match reason {
        "account" => "Tài khoản",
        "privacy" => "Quyền riêng tư",
        "technical" => "Kỹ thuật",
        "spam" => "Spam",
        "harassment" => "Quấy rối",
        "policy_violation" => "Vi phạm quy định",
        _ => "Lý do khác",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FbStatus {
    /// Feedback lane, waiting for an Admin.
    Open,
    /// Content report a Moderator handed up to Staff.
    Escalated,
    Actioned,
    Dismissed,
}

impl FbStatus {
    pub const fn contract(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Escalated => "escalated",
            Self::Actioned => "actioned",
            Self::Dismissed => "dismissed",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Open => "Chờ xử lý",
            Self::Escalated => "Đã chuyển lên Admin",
            Self::Actioned => "Đã xử lý",
            Self::Dismissed => "Đã bỏ qua",
        }
    }

    pub const fn is_pending(self) -> bool {
        matches!(self, Self::Open | Self::Escalated)
    }

    pub const fn tone_tag(self) -> &'static str {
        match self {
            Self::Open => "pending",
            Self::Escalated => "warn",
            Self::Actioned => "ok",
            Self::Dismissed => "muted",
        }
    }
}

/// One `staff.history[]` entry. `reason` is optional on purpose: the contract fixtures always
/// carry one, but the UI must not break on a legacy entry without it (assumption A-17).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FbHistoryEntry {
    pub version: i64,
    pub disposition: FbStatus,
    pub actor_id: Id,
    pub actor_label: String,
    pub moderator_grant_id: Option<Id>,
    pub reason: Option<String>,
    pub related_decision_version: Option<i64>,
    pub created_at: String,
}

/// The detail read (`staff.reports.*.detail`): metadata, the reporter's words and the history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FbReport {
    pub report_id: Id,
    pub kind: FbKind,
    pub work_id: Option<Id>,
    pub revision_id: Option<Id>,
    pub comment_id: Option<Id>,
    pub observed_version: Option<i64>,
    pub reason: &'static str,
    pub status: FbStatus,
    pub version: i64,
    pub created_at: String,
    pub reporter_id: Id,
    pub details: Option<String>,
    pub history: Vec<FbHistoryEntry>,
}

impl FbReport {
    /// The content object the report points at, if any.
    pub fn target_id(&self) -> Option<&str> {
        self.comment_id.as_deref().or(self.work_id.as_deref())
    }

    /// Why the Moderator handed this report up: the `escalated` history entry.
    pub fn escalation(&self) -> Option<&FbHistoryEntry> {
        self.history
            .iter()
            .find(|entry| entry.disposition == FbStatus::Escalated)
    }

    /// The Admin decision that closed it, if closed.
    pub fn resolution(&self) -> Option<&FbHistoryEntry> {
        self.history
            .iter()
            .rev()
            .find(|entry| matches!(entry.disposition, FbStatus::Actioned | FbStatus::Dismissed))
    }
}

/// A list row: metadata only. The queue endpoints never return the reporter's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FbItem {
    pub report_id: Id,
    pub kind: FbKind,
    pub reason: &'static str,
    pub status: FbStatus,
    pub version: i64,
    pub created_at: String,
    pub target_id: Option<Id>,
}

impl FbItem {
    pub fn from_report(report: &FbReport) -> Self {
        Self {
            report_id: report.report_id.clone(),
            kind: report.kind,
            reason: report.reason,
            status: report.status,
            version: report.version,
            created_at: report.created_at.clone(),
            target_id: report.target_id().map(str::to_owned),
        }
    }

    pub fn subtitle(&self) -> String {
        match &self.target_id {
            Some(id) => format!("Đối tượng {} · v{}", short_id(id), self.version),
            None => format!("Gửi từ hộp phản hồi · v{}", self.version),
        }
    }
}

/// First group of a UUID: enough to tell rows apart without pretending it is a title.
pub fn short_id(id: &str) -> String {
    id.split('-').next().unwrap_or(id).to_owned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FbKindFilter {
    All,
    Feedback,
    Work,
    Comment,
}

impl FbKindFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Feedback, Self::Work, Self::Comment];

    pub const fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Feedback => "feedback",
            Self::Work => "work",
            Self::Comment => "comment",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "Tất cả loại",
            Self::Feedback => "Phản hồi tài khoản",
            Self::Work => "Báo cáo tác phẩm",
            Self::Comment => "Báo cáo nhận xét",
        }
    }

    pub const fn matches(self, kind: FbKind) -> bool {
        matches!(
            (self, kind),
            (Self::All, _)
                | (Self::Feedback, FbKind::AccountPrivacyTech)
                | (Self::Work, FbKind::ContentWork)
                | (Self::Comment, FbKind::ContentComment)
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FbStatusFilter {
    All,
    Pending,
    Actioned,
    Dismissed,
}

impl FbStatusFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Pending, Self::Actioned, Self::Dismissed];

    pub const fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Pending => "pending",
            Self::Actioned => "actioned",
            Self::Dismissed => "dismissed",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "Mọi trạng thái",
            Self::Pending => "Cần xử lý",
            Self::Actioned => "Đã xử lý",
            Self::Dismissed => "Đã bỏ qua",
        }
    }

    pub const fn matches(self, status: FbStatus) -> bool {
        match self {
            Self::All => true,
            Self::Pending => status.is_pending(),
            Self::Actioned => matches!(status, FbStatus::Actioned),
            Self::Dismissed => matches!(status, FbStatus::Dismissed),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FbPage {
    pub items: Vec<FbItem>,
    pub next_cursor: Option<String>,
}

/// The identity of one list read: the query epoch, the filters and the cursor it asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FbReadTicket {
    epoch: u64,
    pub kind: FbKindFilter,
    pub status: FbStatusFilter,
    pub cursor: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FbReadOutcome {
    Applied,
    /// The reply belongs to an older query and changed nothing.
    Stale,
}

/// The inbox as an owned, versioned read model. The host keeps it across pages so Back returns
/// the same filters, the pages already loaded, the scroll offset and the focused row.
#[derive(Clone, Debug)]
pub struct FbQueueState {
    pub kind: FbKindFilter,
    pub status: FbStatusFilter,
    items: Vec<FbItem>,
    next_cursor: Option<String>,
    epoch: u64,
    reading: bool,
    loaded: bool,
    failed: Option<ProblemKind>,
    pub scroll_top: i32,
    pub focus: Option<Id>,
}

impl Default for FbQueueState {
    fn default() -> Self {
        Self::new(FbKindFilter::All, FbStatusFilter::All)
    }
}

impl FbQueueState {
    pub fn new(kind: FbKindFilter, status: FbStatusFilter) -> Self {
        Self {
            kind,
            status,
            items: Vec::new(),
            next_cursor: None,
            epoch: 0,
            reading: false,
            loaded: false,
            failed: None,
            scroll_top: 0,
            focus: None,
        }
    }

    pub fn items(&self) -> &[FbItem] {
        &self.items
    }

    pub fn has_more(&self) -> bool {
        self.next_cursor.is_some()
    }

    pub fn reading(&self) -> bool {
        self.reading
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn failed(&self) -> Option<ProblemKind> {
        self.failed
    }

    /// A new query: rows, cursor and error are dropped and the epoch moves on, so a late reply
    /// for the previous filters can no longer land.
    pub fn begin_query(&mut self, kind: FbKindFilter, status: FbStatusFilter) -> FbReadTicket {
        self.epoch += 1;
        self.kind = kind;
        self.status = status;
        self.items.clear();
        self.next_cursor = None;
        self.loaded = false;
        self.failed = None;
        self.reading = true;
        FbReadTicket {
            epoch: self.epoch,
            kind,
            status,
            cursor: None,
        }
    }

    /// The next page of the current query; none while a read is open or at the end.
    pub fn begin_more(&mut self) -> Option<FbReadTicket> {
        if self.reading || !self.loaded {
            return None;
        }
        let cursor = self.next_cursor.clone()?;
        self.reading = true;
        self.failed = None;
        Some(FbReadTicket {
            epoch: self.epoch,
            kind: self.kind,
            status: self.status,
            cursor: Some(cursor),
        })
    }

    /// "Thử lại": the first page again if it never arrived, else the next page.
    pub fn retry(&mut self) -> Option<FbReadTicket> {
        if self.reading {
            return None;
        }
        if self.loaded {
            self.begin_more()
        } else {
            let (kind, status) = (self.kind, self.status);
            Some(self.begin_query(kind, status))
        }
    }

    pub fn complete(
        &mut self,
        ticket: &FbReadTicket,
        result: Result<FbPage, Failure>,
    ) -> FbReadOutcome {
        if ticket.epoch != self.epoch || !self.reading {
            return FbReadOutcome::Stale;
        }
        self.reading = false;
        match result {
            Ok(page) => {
                self.failed = None;
                self.loaded = true;
                for item in page.items {
                    if !self.items.iter().any(|it| it.report_id == item.report_id) {
                        self.items.push(item);
                    }
                }
                self.next_cursor = page.next_cursor;
            }
            Err(failure) => self.failed = Some(problem_kind(&failure)),
        }
        FbReadOutcome::Applied
    }

    /// A detail read or a resolve refreshed one report: update its row in place, keeping its
    /// position. A row that no longer matches the filters stays until the next explicit read.
    pub fn patch(&mut self, updated: FbItem) {
        if let Some(slot) = self
            .items
            .iter_mut()
            .find(|item| item.report_id == updated.report_id)
        {
            *slot = updated;
        }
    }

    /// Drop everything shown (session ended): the same filters, nothing loaded.
    pub fn clear(&mut self) {
        let (kind, status) = (self.kind, self.status);
        self.begin_query(kind, status);
        self.reading = false;
        self.scroll_top = 0;
        self.focus = None;
    }

    pub fn region(&self) -> RegionState {
        let content = if !self.loaded && self.items.is_empty() {
            Content::Absent
        } else if self.items.is_empty() {
            Content::Empty(
                if self.kind == FbKindFilter::All && self.status == FbStatusFilter::All {
                    EmptyKind::FirstUse
                } else {
                    EmptyKind::NoResults
                },
            )
        } else {
            Content::PRESENT
        };
        let phase = if self.reading {
            Phase::LOADING
        } else if let Some(kind) = self.failed {
            Phase::Failed(kind)
        } else if content == Content::Absent {
            Phase::LOADING
        } else {
            Phase::Idle
        };
        RegionState::new(content, phase)
    }

    pub fn summary(&self) -> String {
        match (self.reading, self.loaded, self.items.len()) {
            (true, false, _) => "Đang tải hộp phản hồi…".into(),
            (true, true, n) => format!("Đang tải thêm · đã tải {n} mục"),
            (false, true, 0) => "Không có phản hồi nào khớp bộ lọc".into(),
            (false, true, n) if self.has_more() => format!("Đã tải {n} mục · còn trang tiếp"),
            (false, true, n) => format!("Đã tải {n} mục · hết danh sách"),
            (false, false, _) if self.failed.is_some() => "Chưa tải được hộp phản hồi".into(),
            _ => "Đang tải hộp phản hồi…".into(),
        }
    }
}

/// The identity of one detail read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FbDetailTicket {
    epoch: u64,
    pub report_id: Id,
}

/// The open report. A reply for a report that is no longer the current one (or for an older read
/// of it) is dropped, including after the page was left and opened again (ABA).
#[derive(Clone, Debug, Default)]
pub struct FbDetailState {
    epoch: u64,
    current: Option<Id>,
    view: Option<FbReport>,
    loading: bool,
    error: Option<Failure>,
    stale: bool,
}

impl FbDetailState {
    pub fn view(&self) -> Option<&FbReport> {
        self.view.as_ref()
    }

    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    pub fn error(&self) -> Option<&Failure> {
        self.error.as_ref()
    }

    /// `true` after a `409`: decisions stay locked until a fresh read.
    pub fn stale(&self) -> bool {
        self.stale
    }

    pub fn mark_stale(&mut self) {
        self.stale = true;
    }

    /// Open or re-read `report_id`. A different report never shows the previous one's content.
    pub fn begin(&mut self, report_id: &str) -> FbDetailTicket {
        self.epoch += 1;
        if self.current.as_deref() != Some(report_id) {
            self.view = None;
            self.stale = false;
        }
        self.current = Some(report_id.into());
        self.loading = true;
        self.error = None;
        FbDetailTicket {
            epoch: self.epoch,
            report_id: report_id.into(),
        }
    }

    pub fn complete(
        &mut self,
        ticket: &FbDetailTicket,
        result: Result<FbReport, Failure>,
    ) -> FbReadOutcome {
        if ticket.epoch != self.epoch || self.current.as_deref() != Some(&ticket.report_id) {
            return FbReadOutcome::Stale;
        }
        self.loading = false;
        match result {
            Ok(report) => {
                self.view = Some(report);
                self.stale = false;
                self.error = None;
            }
            Err(failure) => self.error = Some(failure),
        }
        FbReadOutcome::Applied
    }

    /// A successful write returned the report as it now is.
    pub fn replace(&mut self, report: FbReport) {
        if self.current() == Some(report.report_id.as_str()) {
            self.view = Some(report);
            self.stale = false;
            self.error = None;
        }
    }

    pub fn clear(&mut self) {
        self.epoch += 1;
        *self = Self {
            epoch: self.epoch,
            ..Self::default()
        };
    }
}

/// The single in-flight write: a second press while one is open starts nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FbWriteTicket {
    seq: u64,
    pub subject: Id,
}

#[derive(Debug, Default)]
pub struct FbInFlight {
    next: u64,
    open: Option<FbWriteTicket>,
}

impl FbInFlight {
    pub fn begin(&mut self, subject: &str) -> Option<FbWriteTicket> {
        if self.open.is_some() {
            return None;
        }
        self.next += 1;
        let ticket = FbWriteTicket {
            seq: self.next,
            subject: subject.into(),
        };
        self.open = Some(ticket.clone());
        Some(ticket)
    }

    pub fn busy(&self) -> bool {
        self.open.is_some()
    }

    pub fn finish(&mut self, ticket: &FbWriteTicket) -> bool {
        if self.open.as_ref() == Some(ticket) {
            self.open = None;
            true
        } else {
            false
        }
    }
}

/// `DecisionReason` (`services/vink-app/src/domain/moderation.rs`): 1–240 characters, one line.
pub const MAX_REASON: usize = 240;

pub fn reason_error(raw: &str) -> Option<&'static str> {
    let text = raw.trim();
    if text.is_empty() {
        Some("Nhập lý do; lý do được ghi vào lịch sử xử lý của phản hồi.")
    } else if text.chars().count() > MAX_REASON {
        Some("Lý do tối đa 240 ký tự.")
    } else if text.chars().any(char::is_control) {
        Some("Lý do chỉ gồm một dòng, không chứa ký tự điều khiển.")
    } else {
        None
    }
}

/// `related_decision_version`: a positive whole number naming a decision already recorded on the
/// reported object.
pub fn related_version(raw: &str) -> Result<i64, &'static str> {
    let text = raw.trim();
    if text.is_empty() {
        return Err("Nhập phiên bản quyết định đã ghi trên đối tượng bị báo cáo.");
    }
    match text.parse::<i64>() {
        Ok(n) if n > 0 => Ok(n),
        _ => Err("Phiên bản quyết định là số nguyên dương."),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FbDisposition {
    Actioned,
    Dismissed,
}

impl FbDisposition {
    pub const fn status(self) -> FbStatus {
        match self {
            Self::Actioned => FbStatus::Actioned,
            Self::Dismissed => FbStatus::Dismissed,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FbOp {
    /// `GET /staff/feedback` and `GET /staff/moderation/reports` merged for the inbox (A-18).
    Queue {
        kind: FbKindFilter,
        status: FbStatusFilter,
        cursor: Option<String>,
    },
    /// `GET /staff/feedback/{id}` or `GET /staff/moderation/reports/{id}` by lane.
    Detail { report_id: Id },
    /// `POST …/{id}/resolve`.
    Resolve {
        report_id: Id,
        expected_version: i64,
        disposition: FbDisposition,
        reason: String,
        related_decision_version: Option<i64>,
    },
    /// Preview-only control: another Admin resolves the report right now.
    SimOtherAdminResolved { report_id: Id },
}

impl FbOp {
    pub fn is_read(&self) -> bool {
        matches!(self, Self::Queue { .. } | Self::Detail { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FbReply {
    Page(FbPage),
    Detail(Box<FbReport>),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str) -> FbItem {
        FbItem {
            report_id: id.into(),
            kind: FbKind::AccountPrivacyTech,
            reason: "privacy",
            status: FbStatus::Open,
            version: 1,
            created_at: "2026-12-04T03:00:00Z".into(),
            target_id: None,
        }
    }

    fn page(ids: &[&str], next: Option<&str>) -> FbPage {
        FbPage {
            items: ids.iter().map(|id| item(id)).collect(),
            next_cursor: next.map(Into::into),
        }
    }

    #[test]
    fn a_late_page_for_an_older_filter_changes_nothing() {
        let mut q = FbQueueState::default();
        let old = q.begin_query(FbKindFilter::All, FbStatusFilter::All);
        let new = q.begin_query(FbKindFilter::Work, FbStatusFilter::Pending);
        assert_eq!(
            q.complete(&old, Ok(page(&["a"], None))),
            FbReadOutcome::Stale
        );
        assert!(q.items().is_empty() && q.reading());
        assert_eq!(
            q.complete(&new, Ok(page(&["b"], None))),
            FbReadOutcome::Applied
        );
        assert_eq!(q.items().len(), 1);
    }

    #[test]
    fn more_pages_append_without_duplicates_and_retry_resumes() {
        let mut q = FbQueueState::default();
        let first = q.begin_query(FbKindFilter::All, FbStatusFilter::All);
        q.complete(&first, Ok(page(&["a", "b"], Some("c1"))));
        let more = q.begin_more().expect("next page");
        assert!(q.begin_more().is_none(), "one read at a time");
        q.complete(&more, Err(Failure::Network));
        assert_eq!(q.failed(), Some(ProblemKind::Network));
        assert_eq!(q.items().len(), 2, "loaded rows stay after a failed page");
        let retry = q.retry().expect("retry the same cursor");
        assert_eq!(retry.cursor.as_deref(), Some("c1"));
        q.complete(&retry, Ok(page(&["b", "c"], None)));
        assert_eq!(q.items().len(), 3);
        assert!(!q.has_more());
    }

    #[test]
    fn patch_keeps_the_row_in_place_even_when_it_leaves_the_filter() {
        let mut q = FbQueueState::new(FbKindFilter::All, FbStatusFilter::Pending);
        let t = q.begin_query(FbKindFilter::All, FbStatusFilter::Pending);
        q.complete(&t, Ok(page(&["a", "b", "c"], None)));
        let mut done = item("b");
        done.status = FbStatus::Actioned;
        done.version = 2;
        q.patch(done);
        let ids: Vec<_> = q.items().iter().map(|i| i.report_id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
        assert_eq!(q.items()[1].status, FbStatus::Actioned);
    }

    #[test]
    fn detail_reply_for_a_report_that_is_no_longer_open_is_dropped() {
        let mut d = FbDetailState::default();
        let first = d.begin("a");
        let second = d.begin("b");
        let report = |id: &str| FbReport {
            report_id: id.into(),
            kind: FbKind::AccountPrivacyTech,
            work_id: None,
            revision_id: None,
            comment_id: None,
            observed_version: None,
            reason: "privacy",
            status: FbStatus::Open,
            version: 1,
            created_at: "2026-12-04T03:00:00Z".into(),
            reporter_id: "r".into(),
            details: None,
            history: Vec::new(),
        };
        assert_eq!(
            d.complete(&first, Ok(report("a"))),
            FbReadOutcome::Stale,
            "a late read of the previous report"
        );
        assert!(d.view().is_none() && d.loading());
        // ABA: open `a` again while the read for the earlier `a` is still out.
        let aba = d.begin("a");
        assert_eq!(
            d.complete(&second, Ok(report("b"))),
            FbReadOutcome::Stale,
            "b is no longer current"
        );
        assert_eq!(d.complete(&aba, Ok(report("a"))), FbReadOutcome::Applied);
        assert_eq!(d.view().map(|r| r.report_id.as_str()), Some("a"));
    }

    #[test]
    fn a_fresh_read_clears_the_409_lock_but_a_failed_one_keeps_it() {
        let mut d = FbDetailState::default();
        let t = d.begin("a");
        d.mark_stale();
        assert!(d.stale());
        d.complete(&t, Err(Failure::Network));
        assert!(d.stale(), "a failed re-read does not unlock decisions");
        assert_eq!(d.error(), Some(&Failure::Network));
    }

    #[test]
    fn the_write_gate_admits_one_ticket_and_ignores_a_stale_finish() {
        let mut gate = FbInFlight::default();
        let first = gate.begin("a").expect("first press starts a write");
        assert!(gate.begin("a").is_none(), "second press while sending");
        assert!(gate.busy());
        assert!(gate.finish(&first));
        assert!(
            !gate.finish(&first),
            "a finished ticket cannot finish again"
        );
        assert!(gate.begin("a").is_some());
    }

    #[test]
    fn reason_and_related_version_follow_the_contract_limits() {
        assert!(reason_error("  ").is_some());
        assert!(reason_error("Đã xử lý").is_none());
        assert!(reason_error(&"a".repeat(241)).is_some());
        assert!(reason_error("hai\ndòng").is_some());
        assert_eq!(related_version(" 3 "), Ok(3));
        assert!(related_version("0").is_err());
        assert!(related_version("-1").is_err());
        assert!(related_version("ba").is_err());
        assert!(related_version("").is_err());
    }

    #[test]
    fn filters_split_pending_from_closed_and_kinds_from_each_other() {
        assert!(FbStatusFilter::Pending.matches(FbStatus::Open));
        assert!(FbStatusFilter::Pending.matches(FbStatus::Escalated));
        assert!(!FbStatusFilter::Pending.matches(FbStatus::Actioned));
        assert!(FbKindFilter::Work.matches(FbKind::ContentWork));
        assert!(!FbKindFilter::Work.matches(FbKind::ContentComment));
        assert!(FbKindFilter::All.matches(FbKind::AccountPrivacyTech));
    }
}
