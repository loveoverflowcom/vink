//! Pure domain & read-model state for the Vink Admin Moderation & AI Preview draft (#834).
//!
//! Covers Works AI/Human/Hybrid policy + MOD-14 emergency stop, ReviewCase lifecycle,
//! revision-scoped moderation history (including legacy missing evidence), appeals,
//! post-review work unpublish / proactive correction, and comment hide / OP-03 A restore.
//! Pure and testable without a DOM or network.

use unicode_normalization::UnicodeNormalization;
use vink_ui::{Content, EmptyKind, Phase, ProblemKind, RegionState};

use super::backend::{Failure, Id};
use super::list::problem_kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkReviewPolicy {
    Ai,
    Human,
    Hybrid,
}

impl WorkReviewPolicy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ai => "ai",
            Self::Human => "human",
            Self::Hybrid => "hybrid",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ai => "AI",
            Self::Human => "Thủ công",
            Self::Hybrid => "Kết hợp (Hybrid)",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "ai" => Some(Self::Ai),
            "human" => Some(Self::Human),
            "hybrid" => Some(Self::Hybrid),
            _ => None,
        }
    }

    pub const fn requires_reauth(self) -> bool {
        matches!(self, Self::Ai | Self::Hybrid)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutomationMode {
    Enabled,
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvaluatorReadiness {
    NotConfigured,
    Mock536,
}

impl EvaluatorReadiness {
    pub const fn label(self) -> &'static str {
        match self {
            Self::NotConfigured => "Chưa đạt điều kiện đánh giá tiếng Việt (#182 / MOD-06)",
            Self::Mock536 => "Mock bootstrap #536 (chỉ thử nghiệm, không phải AI thật)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkRouting {
    HumanQueue,
    ScriptedMock,
}

impl WorkRouting {
    pub const fn label(self) -> &'static str {
        match self {
            Self::HumanQueue => "Hàng chờ người duyệt (human_queue)",
            Self::ScriptedMock => "Mock duyệt mặc định #536 (scripted_mock)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutomationState {
    pub mode: AutomationMode,
    pub version: i64,
    pub work_review_policy: WorkReviewPolicy,
    pub evaluator_readiness: EvaluatorReadiness,
}

impl AutomationState {
    pub const fn work_routing(self) -> WorkRouting {
        match (self.mode, self.work_review_policy, self.evaluator_readiness) {
            (AutomationMode::Paused, _, _)
            | (_, WorkReviewPolicy::Human, _)
            | (_, _, EvaluatorReadiness::NotConfigured) => WorkRouting::HumanQueue,
            (
                AutomationMode::Enabled,
                WorkReviewPolicy::Ai | WorkReviewPolicy::Hybrid,
                EvaluatorReadiness::Mock536,
            ) => WorkRouting::ScriptedMock,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModerationSource {
    AiReal,
    AiMock,
    Human,
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModerationEvent {
    pub revision_id: Option<Id>,
    pub revision_label: Option<String>,
    pub decision_version: Option<i64>,
    pub case_id: Option<Id>,
    pub case_version: Option<i64>,
    pub moderation_version: Option<i64>,
    pub action: String,
    pub outcome: String,
    pub source_kind: Option<ModerationSource>,
    pub provenance_kind: Option<String>,
    pub actor_id: Option<Id>,
    pub grant_id: Option<Id>,
    pub policy: Option<String>,
    pub evaluation_id: Option<Id>,
    pub evaluator_model: Option<String>,
    pub appeal_id: Option<Id>,
    pub reason_code: Option<String>,
    pub reason: Option<String>,
    pub author_message: Option<String>,
    pub publicly_withdrawn: bool,
    pub missing_legacy_evidence: bool,
    pub occurred_at: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseOrigin {
    EvaluatorUncertain,
    InvalidOutput,
    RetriesExhausted,
    AutomationPaused,
    HumanPolicy,
}

impl CaseOrigin {
    pub const fn label(self) -> &'static str {
        match self {
            Self::EvaluatorUncertain => "AI chưa đủ điều kiện / chưa chắc chắn",
            Self::InvalidOutput => "Kết quả AI không hợp lệ",
            Self::RetriesExhausted => "AI lỗi / hết lượt thử lại",
            Self::AutomationPaused => "Đang dừng tự động (MOD-14)",
            Self::HumanPolicy => "Chính sách duyệt Thủ công",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseVerdict {
    Approve,
    Reject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseState {
    Queued,
    Claimed,
    Escalated,
    Concluded(CaseVerdict),
}

impl CaseState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Queued => "Đang chờ nhận ca",
            Self::Claimed => "Đã có người nhận",
            Self::Escalated => "Đã chuyển lên Admin",
            Self::Concluded(CaseVerdict::Approve) => "Đã kết luận: Duyệt",
            Self::Concluded(CaseVerdict::Reject) => "Đã kết luận: Từ chối",
        }
    }

    pub const fn is_open(self) -> bool {
        matches!(self, Self::Queued | Self::Claimed | Self::Escalated)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InternalNote {
    pub id: Id,
    pub author_id: Id,
    pub author_name: String,
    pub note: String,
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkCaseRecord {
    pub id: Id,
    pub work_id: Id,
    pub revision_id: Id,
    pub decision_version: i64,
    pub origin: CaseOrigin,
    pub version: i64,
    pub state: CaseState,
    pub claimed_by: Option<Id>,
    pub claimed_by_name: Option<String>,
    pub notes: Vec<InternalNote>,
    pub created_at: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkAudience {
    Public,
    Private,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevisionModeration {
    Pending,
    Approved,
    Rejected,
    NeedsAdmin,
}

impl RevisionModeration {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pending => "Đang chờ duyệt",
            Self::Approved => "Đã duyệt",
            Self::Rejected => "Từ chối / Đã thu hồi",
            Self::NeedsAdmin => "Cần Admin xử lý",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkRevisionRecord {
    pub revision_id: Id,
    pub label: String,
    pub moderation: RevisionModeration,
    pub decision_version: i64,
    pub content_digest: String,
    pub title: String,
    pub document_source: String,
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkRecord {
    pub work_id: Id,
    pub author_id: Id,
    pub author_name: String,
    pub audience: WorkAudience,
    pub deleted_by_author: bool,
    pub public_revision_id: Option<Id>,
    pub intent_revision_id: Option<Id>,
    pub revisions: Vec<WorkRevisionRecord>,
    pub open_case: Option<WorkCaseRecord>,
    pub events: Vec<ModerationEvent>,
}

impl WorkRecord {
    pub fn display_title(&self) -> &str {
        self.revisions
            .last()
            .map(|r| r.title.as_str())
            .unwrap_or("[Mẫu] Tác phẩm")
    }

    pub fn disclose_text(&self) -> bool {
        self.audience == WorkAudience::Public && !self.deleted_by_author
    }

    /// MOD-15: Staff may read a revision's body ONLY when it is the current public snapshot,
    /// OR there is an open case on that revision, OR an open appeal on that revision,
    /// AND the work is active/public and not self-recused.
    pub fn can_read_body(
        &self,
        viewer_id: &str,
        rev_id: &str,
        open_appeal_rev: Option<&str>,
    ) -> bool {
        if self.author_id == viewer_id || !self.disclose_text() {
            return false;
        }
        let is_public = self.public_revision_id.as_deref() == Some(rev_id);
        let in_open_case = self
            .open_case
            .as_ref()
            .is_some_and(|c| c.state.is_open() && c.revision_id == rev_id);
        let in_open_appeal = open_appeal_rev == Some(rev_id);
        is_public || in_open_case || in_open_appeal
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppealState {
    Open,
    Upheld,
    Reversed,
}

impl AppealState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Open => "Đang mở (chờ Admin kết luận)",
            Self::Upheld => "Giữ nguyên quyết định",
            Self::Reversed => "Đã đảo quyết định",
        }
    }

    pub const fn is_open(self) -> bool {
        matches!(self, Self::Open)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppealVerdict {
    Uphold,
    Reverse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CorrectionVerdict {
    Approved,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppealRecord {
    pub id: Id,
    pub work_id: Id,
    pub revision_id: Id,
    pub decision_version: i64,
    pub appellant_id: Id,
    pub appellant_name: String,
    pub work_title: String,
    pub state: AppealState,
    pub author_reason: Option<String>,
    pub resolution_reason: Option<String>,
    pub resulting_decision_version: Option<i64>,
    pub created_at: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentReviewState {
    Pending,
    Approved,
    Rejected,
}

impl CommentReviewState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pending => "Chờ duyệt",
            Self::Approved => "Đã duyệt (đang hiển thị)",
            Self::Rejected => "Đã ẩn / Từ chối",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentDecideAction {
    Approve,
    Reject,
    Remove,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentRecord {
    pub comment_id: Id,
    pub work_id: Id,
    pub work_title: String,
    pub work_author_id: Id,
    pub author_id: Id,
    pub author_name: String,
    pub kind: &'static str,
    pub reply_to_label: Option<String>,
    pub body: String,
    pub review: CommentReviewState,
    pub removed_by_author: bool,
    pub version: i64,
    pub created_at: String,
    pub events: Vec<ModerationEvent>,
}

impl CommentRecord {
    pub fn is_recused(&self, viewer_id: &str) -> bool {
        self.author_id == viewer_id || self.work_author_id == viewer_id
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkDetailView {
    pub work: WorkRecord,
    pub open_appeal: Option<AppealRecord>,
    pub viewer_recused: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppealDetailView {
    pub appeal: AppealRecord,
    pub title: String,
    pub document_source: Option<String>,
    pub events: Vec<ModerationEvent>,
    pub viewer_recused: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentDetailView {
    pub comment: CommentRecord,
    pub viewer_recused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModQueueFilter {
    All,
    Works,
    Comments,
    Appeals,
}

impl ModQueueFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Works, Self::Comments, Self::Appeals];

    pub const fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Works => "works",
            Self::Comments => "comments",
            Self::Appeals => "appeals",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "Tất cả",
            Self::Works => "Ca tác phẩm",
            Self::Comments => "Nhận xét",
            Self::Appeals => "Phản đối",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModQueueTarget {
    Work(Id),
    Appeal(Id),
    Comment(Id),
}

impl ModQueueTarget {
    pub fn item_key(&self) -> String {
        match self {
            Self::Work(id) => format!("work-{id}"),
            Self::Appeal(id) => format!("appeal-{id}"),
            Self::Comment(id) => format!("comment-{id}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModQueueItem {
    pub target: ModQueueTarget,
    pub kind_label: &'static str,
    pub title: String,
    pub subtitle: String,
    pub status_label: String,
    pub tone_tag: &'static str,
    pub version_tag: String,
    pub created_at: String,
}

impl ModQueueItem {
    pub fn from_work(w: &WorkRecord) -> Self {
        let (status_label, tone_tag, version_tag, created_at) =
            if let Some(case) = w.open_case.as_ref().filter(|c| c.state.is_open()) {
                (
                    format!("{} · {}", case.state.label(), case.origin.label()),
                    match case.state {
                        CaseState::Escalated => "warn",
                        CaseState::Claimed => "info",
                        _ => "pending",
                    },
                    format!("ca v{} · qđ v{}", case.version, case.decision_version),
                    case.created_at.clone(),
                )
            } else if w.audience == WorkAudience::Private {
                (
                    "Riêng tư · chỉ lịch sử (MOD-15)".into(),
                    "muted",
                    format!("{} phiên bản", w.revisions.len()),
                    w.revisions
                        .last()
                        .map(|r| r.created_at.clone())
                        .unwrap_or_default(),
                )
            } else if w.public_revision_id.is_some() {
                (
                    "Đang công khai · hậu kiểm / lịch sử".into(),
                    "ok",
                    format!("{} phiên bản", w.revisions.len()),
                    w.revisions
                        .last()
                        .map(|r| r.created_at.clone())
                        .unwrap_or_default(),
                )
            } else {
                (
                    "Đã kết luận · xem lịch sử".into(),
                    "neutral",
                    format!("{} phiên bản", w.revisions.len()),
                    w.revisions
                        .last()
                        .map(|r| r.created_at.clone())
                        .unwrap_or_default(),
                )
            };
        Self {
            target: ModQueueTarget::Work(w.work_id.clone()),
            kind_label: if w.open_case.as_ref().is_some_and(|c| c.state.is_open()) {
                "Ca tác phẩm"
            } else {
                "Tác phẩm"
            },
            title: w.display_title().to_string(),
            subtitle: format!("Tác giả: {}", w.author_name),
            status_label,
            tone_tag,
            version_tag,
            created_at,
        }
    }

    pub fn from_appeal(a: &AppealRecord) -> Self {
        Self {
            target: ModQueueTarget::Appeal(a.id.clone()),
            kind_label: "Phản đối",
            title: a.work_title.clone(),
            subtitle: format!("Người phản đối: {}", a.appellant_name),
            status_label: a.state.label().into(),
            tone_tag: if a.state.is_open() { "warn" } else { "ok" },
            version_tag: format!("qđ v{}", a.decision_version),
            created_at: a.created_at.clone(),
        }
    }

    pub fn from_comment(c: &CommentRecord) -> Self {
        let (status_label, tone_tag) = if c.removed_by_author {
            ("Tác giả tự gỡ · không khôi phục (OP-03 A)".into(), "muted")
        } else {
            match c.review {
                CommentReviewState::Pending => ("Chờ duyệt".into(), "pending"),
                CommentReviewState::Approved => ("Đã duyệt · hậu kiểm ẩn được".into(), "ok"),
                CommentReviewState::Rejected => (
                    "Đã ẩn do hậu kiểm · khôi phục được (OP-03 A)".into(),
                    "warn",
                ),
            }
        };
        Self {
            target: ModQueueTarget::Comment(c.comment_id.clone()),
            kind_label: "Nhận xét",
            title: format!("Nhận xét của {} — {}", c.author_name, c.work_title),
            subtitle: if c.removed_by_author {
                "[Người viết đã gỡ nhận xét]".into()
            } else {
                c.body.clone()
            },
            status_label,
            tone_tag,
            version_tag: format!("v{}", c.version),
            created_at: c.created_at.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModQueuePage {
    pub items: Vec<ModQueueItem>,
    pub next_cursor: Option<String>,
    pub authority_key: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModReadTicket {
    epoch: u64,
    pub filter: ModQueueFilter,
    pub q: String,
    pub cursor: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModReadOutcome {
    Applied,
    Stale,
}

#[derive(Clone, Debug)]
pub struct ModQueueState {
    pub filter: ModQueueFilter,
    pub input: String,
    q: String,
    items: Vec<ModQueueItem>,
    next_cursor: Option<String>,
    authority_key: Option<String>,
    epoch: u64,
    reading: bool,
    loaded: bool,
    failed: Option<ProblemKind>,
    pub scroll_top: i32,
    pub focus: Option<String>,
}

impl Default for ModQueueState {
    fn default() -> Self {
        Self::new(ModQueueFilter::All, "")
    }
}

impl ModQueueState {
    pub fn new(filter: ModQueueFilter, q: &str) -> Self {
        Self {
            filter,
            input: q.into(),
            q: q.trim().into(),
            items: Vec::new(),
            next_cursor: None,
            authority_key: None,
            epoch: 0,
            reading: false,
            loaded: false,
            failed: None,
            scroll_top: 0,
            focus: None,
        }
    }

    pub fn q(&self) -> &str {
        self.q.trim()
    }

    pub fn items(&self) -> &[ModQueueItem] {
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

    pub fn begin_query(&mut self, filter: ModQueueFilter, q: &str) -> ModReadTicket {
        self.epoch += 1;
        self.filter = filter;
        self.q = q.trim().into();
        self.items.clear();
        self.next_cursor = None;
        self.loaded = false;
        self.failed = None;
        self.reading = true;
        ModReadTicket {
            epoch: self.epoch,
            filter: self.filter,
            q: self.q.clone(),
            cursor: None,
        }
    }

    pub fn begin_more(&mut self) -> Option<ModReadTicket> {
        if self.reading || !self.loaded {
            return None;
        }
        let cursor = self.next_cursor.clone()?;
        self.reading = true;
        self.failed = None;
        Some(ModReadTicket {
            epoch: self.epoch,
            filter: self.filter,
            q: self.q.clone(),
            cursor: Some(cursor),
        })
    }

    pub fn retry(&mut self) -> Option<ModReadTicket> {
        if self.reading {
            return None;
        }
        if self.loaded {
            self.begin_more()
        } else {
            let (f, q) = (self.filter, self.q.clone());
            Some(self.begin_query(f, &q))
        }
    }

    pub fn complete(
        &mut self,
        ticket: &ModReadTicket,
        result: Result<ModQueuePage, Failure>,
    ) -> ModReadOutcome {
        if ticket.epoch != self.epoch || !self.reading {
            return ModReadOutcome::Stale;
        }
        self.reading = false;
        match result {
            Ok(page) => {
                self.failed = None;
                // Per VDR-MODERATION-QUEUE-PAGINATION@r1: if authority_key changed mid-chain,
                // discard older chain pages and start cleanly from this page.
                let key_changed = self
                    .authority_key
                    .as_deref()
                    .is_some_and(|prev| prev != page.authority_key)
                    && ticket.cursor.is_some();
                if key_changed {
                    self.items.clear();
                }
                self.authority_key = Some(page.authority_key);
                self.loaded = true;
                for item in page.items {
                    let key = item.target.item_key();
                    if !self.items.iter().any(|it| it.target.item_key() == key) {
                        self.items.push(item);
                    }
                }
                self.next_cursor = page.next_cursor;
            }
            Err(failure) => self.failed = Some(problem_kind(&failure)),
        }
        ModReadOutcome::Applied
    }

    pub fn patch(&mut self, updated: ModQueueItem) {
        let key = updated.target.item_key();
        if let Some(slot) = self
            .items
            .iter_mut()
            .find(|item| item.target.item_key() == key)
        {
            *slot = updated;
        }
    }

    pub fn clear(&mut self) {
        let (f, q) = (self.filter, self.q.clone());
        self.begin_query(f, &q);
        self.reading = false;
        self.authority_key = None;
    }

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
            Phase::LOADING
        } else {
            Phase::Idle
        };
        RegionState::new(content, phase)
    }

    pub fn summary(&self) -> String {
        match (self.reading, self.loaded, self.items.len()) {
            (true, false, _) => "Đang tải hàng chờ kiểm duyệt…".into(),
            (true, true, n) => format!("Đang tải thêm · đã tải {n} mục"),
            (false, true, 0) => "Không có mục kiểm duyệt khớp".into(),
            (false, true, n) if self.has_more() => format!("Đã tải {n} mục · còn trang tiếp"),
            (false, true, n) => format!("Đã tải {n} mục · hết danh sách"),
            (false, false, _) if self.failed.is_some() => {
                "Chưa tải được hàng chờ kiểm duyệt".into()
            }
            _ => "Đang tải hàng chờ kiểm duyệt…".into(),
        }
    }
}

/// Single in-flight write gate for Moderation & AI operations (prevents duplicate submits).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModWriteArea {
    Automation,
    Work,
    Appeal,
    Comment,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModWriteTicket {
    seq: u64,
    pub area: ModWriteArea,
    pub subject: Id,
}

#[derive(Debug, Default)]
pub struct ModInFlight {
    next: u64,
    open: Option<ModWriteTicket>,
}

impl ModInFlight {
    pub fn begin(&mut self, area: ModWriteArea, subject: &str) -> Option<ModWriteTicket> {
        if self.open.is_some() {
            return None;
        }
        self.next += 1;
        let ticket = ModWriteTicket {
            seq: self.next,
            area,
            subject: subject.into(),
        };
        self.open = Some(ticket.clone());
        Some(ticket)
    }

    pub fn busy_in(&self, area: ModWriteArea) -> bool {
        self.open.as_ref().is_some_and(|t| t.area == area)
    }

    pub fn busy(&self) -> bool {
        self.open.is_some()
    }

    pub fn finish(&mut self, ticket: &ModWriteTicket) -> bool {
        if self.open.as_ref() == Some(ticket) {
            self.open = None;
            true
        } else {
            false
        }
    }
}

/// `DecisionReason` (`services/vink-app/src/domain/moderation.rs`): 1–240 chars, one line.
pub const MAX_DECISION_REASON: usize = 240;

pub fn decision_reason_error(raw: &str) -> Option<&'static str> {
    let text = raw.trim();
    if text.is_empty() {
        Some("Nhập lý do; lý do được ghi vào lịch sử kiểm duyệt.")
    } else if text.chars().count() > MAX_DECISION_REASON {
        Some("Lý do tối đa 240 ký tự.")
    } else if text.chars().any(char::is_control) {
        Some("Lý do chỉ gồm một dòng, không chứa ký tự điều khiển.")
    } else {
        None
    }
}

/// `ModerationReason` (`services/vink-app/src/domain/discussion/moderation.rs`):
/// 1–500 chars after NFC, newlines allowed, no other control chars.
pub const MAX_COMMENT_REASON: usize = 500;

pub fn comment_reason_error(raw: &str) -> Option<&'static str> {
    let text: String = raw.replace("\r\n", "\n").trim().nfc().collect();
    if text.is_empty() {
        Some("Nhập lý do để lưu lịch sử và phản hồi cho người viết.")
    } else if text.chars().count() > MAX_COMMENT_REASON {
        Some("Lý do nhận xét tối đa 500 ký tự.")
    } else if text.chars().any(|c| c.is_control() && c != '\n') {
        Some("Lý do không chứa ký tự điều khiển ngoài xuống dòng.")
    } else {
        None
    }
}

pub const MAX_INTERNAL_NOTE: usize = 2000;

pub fn internal_note_error(raw: &str) -> Option<&'static str> {
    let text = raw.trim();
    if text.is_empty() {
        Some("Nhập ghi chú nội bộ.")
    } else if text.chars().count() > MAX_INTERNAL_NOTE {
        Some("Ghi chú tối đa 2.000 ký tự.")
    } else if text.chars().any(|c| c.is_control() && c != '\n') {
        Some("Ghi chú không chứa ký tự điều khiển ngoài xuống dòng.")
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaseCommand {
    Claim,
    Release,
    Escalate,
    Note(String),
    TakeOver(String),
    Conclude {
        verdict: CaseVerdict,
        reason: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModOp {
    GetAutomation,
    SetAutomationMode {
        expected_version: i64,
        mode: AutomationMode,
        reason: String,
    },
    SetWorkReviewPolicy {
        expected_version: i64,
        policy: WorkReviewPolicy,
        reason: String,
    },
    SimSetEvaluatorReadiness(EvaluatorReadiness),
    SimSubmitWork {
        simulate_failure: bool,
    },
    SimBumpTarget(ModQueueTarget),
    SearchQueue {
        filter: ModQueueFilter,
        q: String,
        cursor: Option<String>,
    },
    GetWorkDetail {
        work_id: Id,
    },
    CaseAction {
        work_id: Id,
        case_id: Id,
        expected_version: i64,
        command: CaseCommand,
    },
    PostReviewUnpublish {
        work_id: Id,
        expected_revision_id: Id,
        expected_decision_version: i64,
        reason: String,
    },
    CorrectWork {
        work_id: Id,
        revision_id: Id,
        expected_decision_version: i64,
        verdict: CorrectionVerdict,
        reason: String,
    },
    GetAppealDetail {
        appeal_id: Id,
    },
    ConcludeAppeal {
        appeal_id: Id,
        expected_decision_version: i64,
        verdict: AppealVerdict,
        reason: String,
    },
    GetCommentDetail {
        comment_id: Id,
    },
    CommentDecide {
        comment_id: Id,
        expected_version: i64,
        action: CommentDecideAction,
        reason: Option<String>,
    },
    CommentHide {
        comment_id: Id,
        expected_version: i64,
        reason: String,
    },
    CommentRestore {
        comment_id: Id,
        expected_version: i64,
        reason: String,
    },
}

impl ModOp {
    pub fn is_read(&self) -> bool {
        matches!(
            self,
            Self::GetAutomation
                | Self::SearchQueue { .. }
                | Self::GetWorkDetail { .. }
                | Self::GetAppealDetail { .. }
                | Self::GetCommentDetail { .. }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModReply {
    Automation(AutomationState),
    SimulatedSubmission {
        automation: AutomationState,
        work_id: Id,
        routed_to_human: bool,
        summary: String,
    },
    TargetBumped(ModQueueTarget),
    QueuePage(ModQueuePage),
    WorkDetail(Box<WorkDetailView>),
    AppealDetail(AppealDetailView),
    CommentDetail(CommentDetailView),
}
