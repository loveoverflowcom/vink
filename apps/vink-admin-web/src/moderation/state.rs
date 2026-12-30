//! Pure state machines for `/moderation` and its detail pages (`/moderation/cases/:case_id`,
//! `/moderation/works/:work_id`, `/moderation/appeals/:appeal_id`,
//! `/moderation/comments/:comment_id`).
//!
//! Covers CHOICE-01 per-source cursor pagination + `authority_key` checks, in-flight write gating,
//! reason/note validation matching `services/vink-app` domain rules, revision-scoped work history
//! grouping, provenance badges, and comment OP-03 A lifecycle derivation.

use std::collections::{BTreeMap, HashSet};

use vink_ui::{Content, EmptyKind, IconName, Phase, ProblemKind, RegionState};

use crate::api::{self, Failure, ModerationSource};

pub const MAX_DECISION_REASON: usize = 240;
pub const MAX_COMMENT_REASON: usize = 500;
pub const MAX_INTERNAL_NOTE: usize = 2000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QueueTab {
    #[default]
    Works,
    Comments,
    Appeals,
}

impl QueueTab {
    pub const ALL: [Self; 3] = [Self::Works, Self::Comments, Self::Appeals];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Works => "works",
            Self::Comments => "comments",
            Self::Appeals => "appeals",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Works => "Tác phẩm",
            Self::Comments => "Nhận xét",
            Self::Appeals => "Phản đối",
        }
    }

    pub const fn noun_plural(self) -> &'static str {
        match self {
            Self::Works => "ca tác phẩm",
            Self::Comments => "nhận xét",
            Self::Appeals => "phản đối",
        }
    }

    /// What the queue holds. Nobody is invited to write here, so never the pen.
    pub const fn empty_icon(self) -> IconName {
        match self {
            Self::Works => IconName::DescriptionOutline,
            Self::Comments => IconName::ChatBubbleOutline,
            Self::Appeals => IconName::Balance,
        }
    }
}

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
        } else if let Some(kind) = self.failed {
            Phase::Failed(kind)
        } else if content == Content::Absent {
            Phase::LOADING
        } else {
            Phase::Idle
        };
        RegionState::new(content, phase)
    }

    pub fn summary(&self, tab: QueueTab, visible_count: usize, filter: &str) -> String {
        let noun = tab.noun_plural();
        let trimmed = filter.trim();
        match (self.reading(), self.loaded, self.items.len()) {
            (true, false, _) => format!("Đang tải {noun}…"),
            (true, true, n) => format!("Đang tải thêm · đã tải {n} {noun}"),
            (false, true, 0) => format!("Không có {noun} nào trong hàng chờ."),
            (false, true, n) if !trimmed.is_empty() => format!(
                "Đang hiện {visible_count}/{n} {noun} đã tải khớp “{trimmed}” (lọc trong trang đã tải)."
            ),
            (false, true, n) if self.has_more() => {
                format!("Đã tải {n} {noun} · còn trang tiếp theo")
            }
            (false, true, n) => format!("Đã tải {n} {noun} · hết danh sách"),
            (false, false, _) if self.failed.is_some() => {
                format!("Chưa tải được {noun}")
            }
            _ => format!("Đang tải {noun}…"),
        }
    }
}

pub struct QueuePageData<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
    pub authority_key: Option<String>,
    pub pending_total: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteTicket {
    seq: u64,
    pub subject: String,
}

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

    pub fn finish(&mut self, ticket: &WriteTicket) -> bool {
        if self.open.as_ref() == Some(ticket) {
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

/// Validates a Work/Appeal decision reason (`DecisionReason::parse` in `services/vink-app`).
pub fn decision_reason_error(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Some("Nhập lý do để lưu vào lịch sử kiểm duyệt.");
    }
    if trimmed.chars().count() > MAX_DECISION_REASON {
        return Some("Lý do tối đa 240 ký tự.");
    }
    if trimmed.chars().any(char::is_control) {
        return Some("Lý do phải nằm trên một dòng và không chứa ký tự điều khiển.");
    }
    None
}

/// Why the R2 decision card (06/13) cannot send a conclusion yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseConclusionError {
    NoKind,
    Blocked,
    NoChoice,
    Reason(&'static str),
}

/// Maps the decision card to a `ConcludeCaseRequest` before anything is sent: an outcome must be
/// picked, approval carries no reason, and rejection needs a one-line policy reason that MOD-15
/// shows to the author. Internal notes stay separate and never become an author message.
pub fn case_conclusion(
    choice: Option<&str>,
    reason: &str,
) -> Result<(api::CaseVerdict, Option<String>), CaseConclusionError> {
    match choice {
        Some("approve") => Ok((api::CaseVerdict::Approved, None)),
        Some("reject") => match decision_reason_error(reason) {
            Some(message) => Err(CaseConclusionError::Reason(message)),
            None => Ok((api::CaseVerdict::Rejected, Some(reason.trim().to_owned()))),
        },
        _ => Err(CaseConclusionError::NoChoice),
    }
}

pub fn bot_level(level: Option<&str>) -> Option<(&'static str, &'static str)> {
    match level {
        Some("admin") => Some(("Cần Admin duyệt", "Chỉ Admin có phiên Staff được kết luận.")),
        Some("moderator") => Some((
            "Moderator duyệt được",
            "Moderator hoặc Admin được kết luận.",
        )),
        _ => None,
    }
}

pub const SUSPENDED: &str = "Chưa duyệt được: bot đang bị đình chỉ.";

pub fn bot_blocker(
    level: Option<&str>,
    standing: Option<&str>,
    approve: bool,
) -> Option<&'static str> {
    if approve && standing == Some("suspended") {
        Some(SUSPENDED)
    } else if bot_level(level).is_none() {
        Some("Chưa xác định được mức duyệt. Hãy đọc lại ca.")
    } else if approve && standing != Some("active") {
        Some("Chưa xác định được trạng thái của bot. Hãy đọc lại ca.")
    } else {
        None
    }
}

pub fn decision_request(
    case: &api::CaseDetail,
    choice: Option<&str>,
    kind: Option<&str>,
    message: &str,
) -> Result<api::ConcludeCaseRequest, CaseConclusionError> {
    let bot = case.author_kind.as_deref() == Some("bot");
    if !case.viewer_is_admin
        || case.state != "claimed"
        || (bot
            && bot_blocker(
                case.review_level.as_deref(),
                case.author_standing.as_deref(),
                choice == Some("approve"),
            )
            .is_some())
    {
        return Err(CaseConclusionError::Blocked);
    }
    let reason_kind = if bot && choice == Some("reject") {
        let selected = match kind {
            Some("policy") => api::RejectionChoice::Policy,
            Some("editorial") => api::RejectionChoice::Editorial,
            _ => return Err(CaseConclusionError::NoKind),
        };
        if message.trim().is_empty() {
            return Err(CaseConclusionError::Reason(
                "Hãy viết lời nhắn cho tác giả.",
            ));
        }
        Some(selected)
    } else {
        None
    };
    let (verdict, reason) = case_conclusion(choice, message)?;
    Ok(api::ConcludeCaseRequest {
        expected_version: case.version,
        verdict,
        reason,
        reason_kind,
    })
}

/// Validates an internal case note (`InternalNote::parse` in `services/vink-app`).
pub fn internal_note_error(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Some("Nhập nội dung ghi chú nội bộ.");
    }
    if trimmed.chars().count() > MAX_INTERNAL_NOTE {
        return Some("Ghi chú nội bộ tối đa 2.000 ký tự.");
    }
    if trimmed.chars().any(|c| c.is_control() && c != '\n') {
        return Some("Ghi chú không được chứa ký tự điều khiển.");
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProvenanceKind {
    LegacyMissing,
    AiReal,
    AiMock,
    Human,
    System,
}

impl ProvenanceKind {
    pub fn from_event(ev: &api::ModerationEvent) -> Self {
        if ev.missing_legacy_evidence {
            Self::LegacyMissing
        } else {
            match ev.source_kind {
                Some(ModerationSource::AiReal) => Self::AiReal,
                Some(ModerationSource::AiMock) => Self::AiMock,
                Some(ModerationSource::Human) => Self::Human,
                Some(ModerationSource::System) | None => Self::System,
            }
        }
    }

    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::LegacyMissing => "Thiếu bằng chứng cũ",
            Self::AiReal => "AI đánh giá",
            Self::AiMock => "Mock bootstrap #536 (không phải AI thật)",
            Self::Human => "Người duyệt",
            Self::System => "Hệ thống",
        }
    }

    pub const fn css_mod(self) -> &'static str {
        match self {
            Self::LegacyMissing => "legacy",
            Self::AiReal => "ai-real",
            Self::AiMock => "ai-mock",
            Self::Human => "human",
            Self::System => "system",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevisionGroup {
    pub revision_id: String,
    pub label: String,
    pub latest_decision_version: i64,
    pub latest_outcome: String,
    pub publicly_withdrawn: bool,
    pub open_appeal_id: Option<String>,
    pub events: Vec<api::ModerationEvent>,
}

/// Groups work moderation events by `revision_id` (newest revision first), preserving chronological
/// order inside each revision and surfacing whether a settled revision currently has an open appeal.
pub fn group_work_history(events: &[api::ModerationEvent]) -> Vec<RevisionGroup> {
    let mut order: Vec<String> = Vec::new();
    let mut buckets: BTreeMap<String, Vec<api::ModerationEvent>> = BTreeMap::new();
    for event in events {
        let rev_id = event
            .revision_id
            .clone()
            .unwrap_or_else(|| "khong-ro-revision".into());
        if !buckets.contains_key(&rev_id) {
            order.push(rev_id.clone());
        }
        buckets.entry(rev_id).or_default().push(event.clone());
    }

    let mut groups: Vec<RevisionGroup> = order
        .into_iter()
        .enumerate()
        .map(|(idx, rev_id)| {
            let rev_events = buckets.remove(&rev_id).unwrap_or_default();
            let mut latest_decision_version = 0_i64;
            let mut latest_outcome = String::new();
            let mut publicly_withdrawn = false;
            let mut closed_appeals: HashSet<String> = HashSet::new();
            let mut filed_appeals: Vec<String> = Vec::new();
            for ev in &rev_events {
                if let Some(dv) = ev.decision_version
                    && dv >= latest_decision_version
                    && !matches!(ev.action.as_str(), "appeal_filed" | "appeal_closed")
                {
                    latest_decision_version = dv;
                    latest_outcome = ev.outcome.clone();
                }
                if ev.publicly_withdrawn {
                    publicly_withdrawn = true;
                }
                if let Some(aid) = ev.appeal_id.as_ref() {
                    match ev.action.as_str() {
                        "appeal_filed" => filed_appeals.push(aid.clone()),
                        "appeal_upheld" | "appeal_reversed" | "appeal_closed" => {
                            closed_appeals.insert(aid.clone());
                        }
                        _ => {}
                    }
                }
            }
            let open_appeal_id = filed_appeals
                .into_iter()
                .rev()
                .find(|aid| !closed_appeals.contains(aid));
            RevisionGroup {
                revision_id: rev_id,
                label: format!("r{}", idx + 1),
                latest_decision_version,
                latest_outcome,
                publicly_withdrawn,
                open_appeal_id,
                events: rev_events,
            }
        })
        .collect();

    groups.reverse();
    groups
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommentLifecycle {
    Pending {
        version: i64,
        can_decide: bool,
    },
    Approved {
        post_review_version: i64,
    },
    HiddenByModeration {
        post_review_version: i64,
    },
    RemovedOrUnavailable {
        author_removed: bool,
        message: String,
    },
    Recused,
    RejectedInQueue,
}

pub fn derive_comment_lifecycle(
    events: &[api::ModerationEvent],
    queue_entry: Option<&api::CommentQueueEntry>,
    post_review: &Result<api::CommentPostReview, Failure>,
) -> CommentLifecycle {
    let last_event = events.last();
    let latest_outcome = last_event
        .map(|ev| ev.outcome.as_str())
        .unwrap_or("pending");
    let latest_action = last_event.map(|ev| ev.action.as_str()).unwrap_or("admit");
    let latest_version = last_event
        .and_then(|ev| ev.moderation_version)
        .or_else(|| queue_entry.map(|q| q.version))
        .unwrap_or(1);

    if matches!(post_review, Err(Failure::Recused)) {
        return CommentLifecycle::Recused;
    }

    if latest_outcome == "removed" {
        return CommentLifecycle::RemovedOrUnavailable {
            author_removed: true,
            message: "Nhận xét đã bị gỡ (hoặc tác giả tự gỡ). Theo OP-03 A, Admin không khôi phục nhận xét tác giả tự gỡ."
                .into(),
        };
    }

    if latest_outcome == "pending" {
        let can_decide = queue_entry.is_none_or(|entry| entry.can_decide);
        return CommentLifecycle::Pending {
            version: queue_entry.map_or(latest_version, |entry| entry.version),
            can_decide,
        };
    }

    match post_review {
        Ok(pr) => {
            if latest_outcome == "approved" {
                CommentLifecycle::Approved {
                    post_review_version: pr.expected_version,
                }
            } else if latest_action == "hide" {
                CommentLifecycle::HiddenByModeration {
                    post_review_version: pr.expected_version,
                }
            } else {
                CommentLifecycle::RejectedInQueue
            }
        }
        Err(Failure::NotFound) => {
            if latest_outcome == "rejected" && latest_action != "hide" {
                CommentLifecycle::RejectedInQueue
            } else {
                CommentLifecycle::RemovedOrUnavailable {
                    author_removed: true,
                    message: "Nhận xét này không còn ở trạng thái hậu kiểm (tác giả đã tự gỡ hoặc tác phẩm không còn công khai). Theo OP-03 A không khôi phục bản tác giả tự gỡ."
                        .into(),
                }
            }
        }
        Err(err) => CommentLifecycle::RemovedOrUnavailable {
            author_removed: false,
            message: err.message(),
        },
    }
}

pub fn case_origin_label(origin: &str) -> &'static str {
    match origin {
        "evaluator_uncertain" => "AI chưa chắc chắn",
        "invalid_output" => "AI lỗi",
        "retries_exhausted" => "AI lỗi / hết lượt thử",
        "automation_paused" => "Đang dừng tự động (MOD-14)",
        "human_policy" => "Chính sách duyệt Thủ công",
        "policy_rereview" => "Đánh giá lại chính sách",
        "reviewer_intervention" | "admin_intervention" => "Can thiệp hậu kiểm",
        "illustrated" => "Bài có ảnh",
        _ => "Hàng chờ người duyệt",
    }
}

pub fn is_bot_case(case: &api::CaseSummary) -> bool {
    case.author_kind.as_deref() == Some("bot")
}

/// D4: review-level badge for bot queue cards only. Hidden while escalated to Admin or when
/// the server omits/sends an unrecognized level (never inferred downward).
/// Returns `(pill_kind, label, show_shield)`.
pub fn work_queue_level_badge(
    case: &api::CaseSummary,
) -> Option<(&'static str, &'static str, bool)> {
    if !is_bot_case(case) || case.state == "escalated" {
        return None;
    }
    match case.review_level.as_deref() {
        Some("admin") => Some(("warn", "Cần Admin duyệt", true)),
        Some("moderator") => Some(("neutral", "Moderator duyệt được", false)),
        _ => None,
    }
}

/// D4: top-right hold badge on work queue cards; blank when nobody holds the case (`queued`).
pub fn work_queue_hold_badge(
    case: &api::CaseSummary,
    viewer_principal: Option<&str>,
) -> Option<(&'static str, &'static str)> {
    match case.state.as_str() {
        "escalated" => Some(("warn", "Đã chuyển Admin")),
        "claimed" => {
            if viewer_principal.is_some() && case.claimed_by.as_deref() == viewer_principal {
                Some(("mod", "Bạn đang duyệt"))
            } else {
                Some(("neutral", "Người khác đang duyệt"))
            }
        }
        _ => None,
    }
}

/// D4: bot cases omit the case origin; member cases keep it.
pub fn work_queue_origin_label(case: &api::CaseSummary) -> Option<&'static str> {
    (!is_bot_case(case)).then(|| case_origin_label(&case.origin))
}

/// D4 empty-state titles for the Works queue tab.
pub fn work_empty_title(filter: api::WorkQueueFilter) -> &'static str {
    match (filter.level, filter.bot_only) {
        (None, false) => "Không có bài chờ duyệt",
        (None, true) => "Không có bài của bot đang chờ",
        (Some(api::WorkLevelFilter::Admin), false) => "Không có bài cần Admin duyệt",
        (Some(api::WorkLevelFilter::Moderator), false) => "Không có bài Moderator duyệt được",
        (Some(_), true) => "Không có bài khớp bộ lọc",
    }
}

pub fn case_state_label(state: &str) -> &'static str {
    match state {
        "queued" => "Chờ nhận ca",
        "claimed" => "Đang có người giữ",
        "escalated" => "Đã chuyển cấp Admin",
        "concluded" => "Đã kết luận",
        _ => "Không rõ",
    }
}

pub fn case_queue_pill(state: &str, origin: &str) -> (&'static str, &'static str) {
    match state {
        "escalated" => ("warn", "Chuyển cấp Admin"),
        "claimed" => ("mod", "Đang có người giữ"),
        "concluded" => ("neutral", "Đã kết luận"),
        _ => match origin {
            "retries_exhausted" => ("warn", "AI quá hạn → người"),
            "evaluator_uncertain" => ("warn", "AI chưa chắc → người"),
            "invalid_output" => ("warn", "AI lỗi → người"),
            _ => ("info", "Chờ người duyệt"),
        },
    }
}

pub fn appeal_state_label(state: &str) -> &'static str {
    match state {
        "open" => "Đang chờ Admin kết luận",
        "upheld" => "Đã giữ nguyên quyết định",
        "reversed" => "Đã đảo quyết định",
        "closed" => "Đã tự đóng",
        _ => "Không rõ",
    }
}

pub fn outcome_label(outcome: &str) -> &'static str {
    match outcome {
        "pending" => "Đang chờ duyệt",
        "approved" => "Đã duyệt",
        "rejected" => "Từ chối / Đã ẩn",
        "needs_admin" => "Cần Admin xử lý",
        "removed" => "Đã gỡ",
        "open" => "Đang mở",
        "closed" => "Đã đóng",
        _ => "Khác",
    }
}

pub fn case_matches_filter(item: &api::CaseSummary, filter: &str) -> bool {
    let needle = filter.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let origin = if is_bot_case(item) {
        ""
    } else {
        item.origin.as_str()
    };
    let haystacks = [
        item.title.as_deref().unwrap_or(""),
        item.author_name.as_str(),
        &item.id,
        &item.work_id,
        item.revision_id.as_deref().unwrap_or(""),
        origin,
        &item.state,
    ];
    haystacks
        .iter()
        .any(|field| field.to_lowercase().contains(&needle))
}

pub fn comment_matches_filter(item: &api::CommentQueueEntry, filter: &str) -> bool {
    let needle = filter.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let haystacks = [
        item.work_title.as_deref().unwrap_or(""),
        &item.comment_id,
        &item.work_id,
        &item.author_display_name,
        &item.body_text,
    ];
    haystacks
        .iter()
        .any(|field| field.to_lowercase().contains(&needle))
}

pub fn appeal_matches_filter(item: &api::Appeal, filter: &str) -> bool {
    let needle = filter.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let haystacks = [
        &item.id,
        &item.work_id,
        &item.revision_id,
        item.author_reason.as_deref().unwrap_or(""),
        &item.state,
    ];
    haystacks
        .iter()
        .any(|field| field.to_lowercase().contains(&needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staff_decisions_follow_the_read_case_and_never_leak_a_hidden_choice() {
        use api::{CaseVerdict, RejectionChoice};
        let mut case: api::CaseDetail = serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.work_case.detail.json"
        )).unwrap();
        case.state = "claimed".into();
        case.viewer_is_admin = true;
        case.author_kind = Some("bot".into());
        case.author_standing = Some("suspended".into());
        case.review_level = Some("admin".into());
        let approve = |case: &api::CaseDetail| {
            decision_request(case, Some("approve"), Some("editorial"), "Chưa gửi")
        };
        let reject = |case: &api::CaseDetail, kind| {
            decision_request(case, Some("reject"), kind, "  Cần sửa  ")
        };
        assert_eq!(approve(&case), Err(CaseConclusionError::Blocked));
        assert_eq!(reject(&case, None), Err(CaseConclusionError::NoKind));
        assert_eq!(
            reject(&case, Some("other")),
            Err(CaseConclusionError::NoKind)
        );
        assert_eq!(
            reject(&case, Some("editorial")).unwrap().reason_kind,
            Some(RejectionChoice::Editorial)
        );
        case.version += 1;
        case.author_standing = None;
        assert_eq!(approve(&case), Err(CaseConclusionError::Blocked));
        let policy = reject(&case, Some("policy")).unwrap();
        assert_eq!(policy.expected_version, case.version);
        assert_eq!(policy.reason_kind, Some(RejectionChoice::Policy));
        assert_eq!(policy.reason.as_deref(), Some("Cần sửa"));
        case.author_standing = Some("active".into());
        let allowed = approve(&case).unwrap();
        assert_eq!(allowed.verdict, CaseVerdict::Approved);
        assert_eq!((allowed.reason, allowed.reason_kind), (None, None));
        case.review_level = Some("future".into());
        assert_eq!(approve(&case), Err(CaseConclusionError::Blocked));
        case.author_kind = Some("member".into());
        assert_eq!(reject(&case, Some("editorial")).unwrap().reason_kind, None);
        case.viewer_is_admin = false;
        assert_eq!(reject(&case, None), Err(CaseConclusionError::Blocked));
    }

    #[test]
    fn case_conclusion_requires_a_choice_and_a_reason_only_for_rejection() {
        assert_eq!(
            case_conclusion(None, "lý do"),
            Err(CaseConclusionError::NoChoice)
        );
        assert_eq!(
            case_conclusion(Some("other"), ""),
            Err(CaseConclusionError::NoChoice)
        );
        assert_eq!(
            case_conclusion(Some("approve"), "  bị bỏ qua  "),
            Ok((api::CaseVerdict::Approved, None))
        );
        assert!(matches!(
            case_conclusion(Some("reject"), "   "),
            Err(CaseConclusionError::Reason(_))
        ));
        assert!(matches!(
            case_conclusion(Some("reject"), "dòng một\ndòng hai"),
            Err(CaseConclusionError::Reason(_))
        ));
        assert_eq!(
            case_conclusion(Some("reject"), "  Thông tin cá nhân của người khác "),
            Ok((
                api::CaseVerdict::Rejected,
                Some("Thông tin cá nhân của người khác".to_owned())
            ))
        );
    }

    fn sample_case(id: &str) -> api::CaseSummary {
        api::CaseSummary {
            review_level: None,
            author_kind: None,
            author_standing: None,
            author_name: "Tác giả mẫu".into(),
            avatar: None,
            excerpt: None,
            title: Some(format!("Tác phẩm {id}")),
            id: id.into(),
            subject_kind: "work_revision".into(),
            work_id: format!("w-{id}"),
            revision_id: Some(format!("r-{id}")),
            decision_version: 1,
            origin: "automation_paused".into(),
            version: 1,
            state: "queued".into(),
            claimed_by: None,
            created_at: "2026-12-08T00:00:00Z".into(),
        }
    }

    fn sample_event(
        revision_id: Option<&str>,
        decision_version: Option<i64>,
        action: &str,
        outcome: &str,
    ) -> api::ModerationEvent {
        api::ModerationEvent {
            actor: None,
            actor_role: None,
            revision_id: revision_id.map(str::to_owned),
            decision_version,
            case_id: None,
            case_version: None,
            moderation_version: None,
            action: action.into(),
            outcome: outcome.into(),
            source_kind: Some(ModerationSource::Human),
            provenance_kind: Some("admin".into()),
            actor_id: Some("admin-1".into()),
            grant_id: None,
            policy: None,
            evaluation_id: None,
            evaluator_model: None,
            appeal_id: None,
            reason_code: None,
            reason_kind: None,
            reason: None,
            author_message: None,
            publicly_withdrawn: false,
            missing_legacy_evidence: false,
            occurred_at: "2026-12-08T00:00:00Z".into(),
        }
    }

    #[test]
    fn queue_tab_state_drops_stale_reads_dedupes_and_handles_authority_change() {
        let mut q = QueueTabState::<api::CaseSummary>::default();
        let stale_ticket = q.begin_refresh();
        let fresh_ticket = q.begin_refresh();

        assert_eq!(
            q.complete_page(
                &stale_ticket,
                Ok(QueuePageData {
                    items: vec![sample_case("old")],
                    next_cursor: None,
                    authority_key: Some("auth-1".into()),
                    pending_total: None,
                }),
                |c| &c.id,
            ),
            ReadOutcome::Stale
        );
        assert!(q.reading());

        assert_eq!(
            q.complete_page(
                &fresh_ticket,
                Ok(QueuePageData {
                    items: vec![sample_case("c1")],
                    next_cursor: Some("cur-2".into()),
                    authority_key: Some("auth-1".into()),
                    pending_total: None,
                }),
                |c| &c.id,
            ),
            ReadOutcome::Applied
        );
        assert!(!q.reading());
        assert_eq!(q.items.len(), 1);

        // Page 2 with matching authority_key deduplicates overlapping item.
        let p2_ticket = q.begin_more().expect("page 2");
        assert_eq!(
            q.complete_page(
                &p2_ticket,
                Ok(QueuePageData {
                    items: vec![sample_case("c1"), sample_case("c2")],
                    next_cursor: Some("cur-3".into()),
                    authority_key: Some("auth-1".into()),
                    pending_total: None,
                }),
                |c| &c.id,
            ),
            ReadOutcome::Applied
        );
        assert_eq!(
            q.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            ["c1", "c2"]
        );
        assert!(!q.authority_changed);

        // Page 3 with changed authority_key flags authority_changed and replaces stale items.
        let p3_ticket = q.begin_more().expect("page 3");
        assert_eq!(
            q.complete_page(
                &p3_ticket,
                Ok(QueuePageData {
                    items: vec![sample_case("c3")],
                    next_cursor: None,
                    authority_key: Some("auth-2".into()),
                    pending_total: None,
                }),
                |c| &c.id,
            ),
            ReadOutcome::Applied
        );
        assert!(q.authority_changed);
        assert_eq!(
            q.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            ["c3"]
        );
    }

    #[test]
    fn reason_and_note_validation_match_backend_constraints() {
        assert!(decision_reason_error("   ").is_some());
        assert!(decision_reason_error("dòng 1\ndòng 2").is_some());
        assert!(decision_reason_error(&"á".repeat(241)).is_some());
        assert_eq!(decision_reason_error(&"á".repeat(240)), None);

        assert!(internal_note_error("").is_some());
        assert_eq!(internal_note_error("ghi chú\nhai dòng"), None);
        assert!(internal_note_error(&"ơ".repeat(2001)).is_some());
    }

    #[test]
    fn provenance_distinguishes_ai_real_ai_mock_human_system_and_legacy() {
        let mut ev = sample_event(Some("rev-1"), Some(1), "approve", "approved");
        assert_eq!(ProvenanceKind::from_event(&ev), ProvenanceKind::Human);

        ev.source_kind = Some(ModerationSource::AiReal);
        assert_eq!(ProvenanceKind::from_event(&ev), ProvenanceKind::AiReal);

        ev.source_kind = Some(ModerationSource::AiMock);
        assert_eq!(ProvenanceKind::from_event(&ev), ProvenanceKind::AiMock);

        ev.source_kind = Some(ModerationSource::System);
        assert_eq!(ProvenanceKind::from_event(&ev), ProvenanceKind::System);

        ev.source_kind = Some(ModerationSource::AiReal);
        ev.missing_legacy_evidence = true;
        assert_eq!(
            ProvenanceKind::from_event(&ev),
            ProvenanceKind::LegacyMissing
        );
    }

    #[test]
    fn group_work_history_orders_newest_revision_first_and_detects_open_appeals() {
        let mut appeal_filed = sample_event(Some("rev-1"), Some(2), "appeal_filed", "open");
        appeal_filed.appeal_id = Some("app-1".into());
        let mut unpub = sample_event(Some("rev-2"), Some(3), "unpublish", "rejected");
        unpub.publicly_withdrawn = true;

        let groups = group_work_history(&[
            sample_event(Some("rev-1"), Some(1), "submit", "pending"),
            sample_event(Some("rev-1"), Some(2), "reject", "rejected"),
            appeal_filed,
            sample_event(Some("rev-2"), Some(2), "approve", "approved"),
            unpub,
        ]);

        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].revision_id, "rev-2");
        assert_eq!(groups[0].label, "r2");
        assert_eq!(groups[0].latest_decision_version, 3);
        assert!(groups[0].publicly_withdrawn);
        assert_eq!(groups[0].open_appeal_id, None);

        assert_eq!(groups[1].revision_id, "rev-1");
        assert_eq!(groups[1].label, "r1");
        assert_eq!(groups[1].latest_decision_version, 2);
        assert_eq!(groups[1].open_appeal_id.as_deref(), Some("app-1"));
    }

    #[test]
    fn comment_lifecycle_enforces_op03_a_and_recusal() {
        let mut admit = sample_event(None, None, "admit", "approved");
        admit.moderation_version = Some(1);
        let mut hide = sample_event(None, None, "hide", "rejected");
        hide.moderation_version = Some(2);

        assert_eq!(
            derive_comment_lifecycle(
                &[admit.clone(), hide.clone()],
                None,
                &Ok(api::CommentPostReview {
                    expected_version: 2,
                }),
            ),
            CommentLifecycle::HiddenByModeration {
                post_review_version: 2,
            }
        );

        assert_eq!(
            derive_comment_lifecycle(&[admit, hide.clone()], None, &Err(Failure::Recused)),
            CommentLifecycle::Recused
        );

        let removed = derive_comment_lifecycle(&[hide], None, &Err(Failure::NotFound));
        assert!(matches!(
            removed,
            CommentLifecycle::RemovedOrUnavailable {
                author_removed: true,
                ..
            }
        ));
    }

    #[test]
    fn in_flight_guard_blocks_double_clicks() {
        let mut guard = InFlightGuard::default();
        let t1 = guard.begin("case-1").expect("first acquire");
        assert!(guard.busy());
        assert!(guard.begin("case-1").is_none());
        assert!(guard.finish(&t1));
        assert!(!guard.busy());
        assert!(guard.begin("case-1").is_some());
    }

    #[test]
    fn work_queue_d4_badges_origin_empty_states_and_filter_refresh_invariants() {
        let mut member = sample_case("m1");
        member.author_kind = Some("member".into());
        member.review_level = Some("automatic".into());
        member.origin = "evaluator_uncertain".into();
        assert!(!is_bot_case(&member));
        assert_eq!(work_queue_level_badge(&member), None);
        assert_eq!(work_queue_origin_label(&member), Some("AI chưa chắc chắn"));
        assert_eq!(work_queue_hold_badge(&member, Some("admin-1")), None);

        member.state = "claimed".into();
        member.claimed_by = Some("admin-1".into());
        assert_eq!(
            work_queue_hold_badge(&member, Some("admin-1")),
            Some(("mod", "Bạn đang duyệt"))
        );
        assert_eq!(
            work_queue_hold_badge(&member, Some("admin-2")),
            Some(("neutral", "Người khác đang duyệt"))
        );

        let mut bot = sample_case("b1");
        bot.author_kind = Some("bot".into());
        bot.review_level = Some("admin".into());
        bot.origin = "human_policy".into();
        assert!(is_bot_case(&bot));
        assert_eq!(work_queue_origin_label(&bot), None);
        assert!(!case_matches_filter(&bot, "human_policy"));
        assert!(case_matches_filter(&bot, "Tác giả mẫu"));
        assert_eq!(
            work_queue_level_badge(&bot),
            Some(("warn", "Cần Admin duyệt", true))
        );

        bot.review_level = Some("moderator".into());
        assert_eq!(
            work_queue_level_badge(&bot),
            Some(("neutral", "Moderator duyệt được", false))
        );

        bot.review_level = Some("unknown_future_level".into());
        assert_eq!(work_queue_level_badge(&bot), None);

        bot.review_level = None;
        assert_eq!(work_queue_level_badge(&bot), None);

        // Escalated hides the review level pill while keeping the hold pill.
        bot.review_level = Some("admin".into());
        bot.state = "escalated".into();
        assert_eq!(work_queue_level_badge(&bot), None);
        assert_eq!(
            work_queue_hold_badge(&bot, Some("admin-1")),
            Some(("warn", "Đã chuyển Admin"))
        );

        assert_eq!(
            work_empty_title(api::WorkQueueFilter::default()),
            "Không có bài chờ duyệt"
        );
        assert_eq!(
            work_empty_title(api::WorkQueueFilter {
                level: None,
                bot_only: true,
            }),
            "Không có bài của bot đang chờ"
        );
        assert_eq!(
            work_empty_title(api::WorkQueueFilter {
                level: Some(api::WorkLevelFilter::Admin),
                bot_only: false,
            }),
            "Không có bài cần Admin duyệt"
        );
        assert_eq!(
            work_empty_title(api::WorkQueueFilter {
                level: Some(api::WorkLevelFilter::Moderator),
                bot_only: false,
            }),
            "Không có bài Moderator duyệt được"
        );
        assert_eq!(
            work_empty_title(api::WorkQueueFilter {
                level: Some(api::WorkLevelFilter::Admin),
                bot_only: true,
            }),
            "Không có bài khớp bộ lọc"
        );

        // Filter refresh invalidates in-flight reads and marks empty server results as NoResults.
        let mut q = QueueTabState::<api::CaseSummary>::default();
        let old_ticket = q.begin_refresh();
        let new_ticket = q.begin_refresh();
        assert_eq!(
            q.complete_page(
                &old_ticket,
                Ok(QueuePageData {
                    items: vec![sample_case("stale")],
                    next_cursor: None,
                    authority_key: Some("a1".into()),
                    pending_total: None,
                }),
                |c| &c.id,
            ),
            ReadOutcome::Stale
        );
        assert_eq!(
            q.complete_page(
                &new_ticket,
                Ok(QueuePageData {
                    items: vec![],
                    next_cursor: None,
                    authority_key: Some("a2".into()),
                    pending_total: None,
                }),
                |c| &c.id,
            ),
            ReadOutcome::Applied
        );
        assert_eq!(
            q.region(0, true),
            RegionState::new(Content::Empty(EmptyKind::NoResults), Phase::Idle)
        );
        assert_eq!(
            q.region(0, false),
            RegionState::new(Content::Empty(EmptyKind::FirstUse), Phase::Idle)
        );
    }
}
