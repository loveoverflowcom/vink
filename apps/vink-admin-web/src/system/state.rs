//! Pure projections for automated moderation (MOD-14, USER-05) and the Staff system pages.
//! No DOM, no HTTP: the App decides every value shown here and every change applied.

use serde::Serialize;
use time::{Date, OffsetDateTime, UtcOffset};

use crate::api::{
    self, Automation, EvaluatorReadiness, PersonRef, SystemAuditEvent, WorkReviewPolicy,
    encode_query_component,
};
use crate::ask::Ask;

/// Rows per Nhật ký page (the App accepts 1–100, default 50).
pub const AUDIT_PAGE_SIZE: u8 = 25;

/// What the Admin asked the App to change. The emergency switch (MOD-14) and the Works review
/// policy are separate commands on the same versioned record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomationIntent {
    /// MOD-14 emergency stop: admissible throughout an active Staff session.
    Pause,
    /// Resuming the evaluator is sensitive (#747 Q14).
    Resume,
    Policy(WorkReviewPolicy),
}

impl AutomationIntent {
    /// Mirrors `AutomationChange::requires_reauthentication` in `services/vink-app`. The App
    /// decides again; this only tells the Admin what to expect before confirming.
    pub const fn requires_step_up(self) -> bool {
        matches!(
            self,
            Self::Resume | Self::Policy(WorkReviewPolicy::Ai | WorkReviewPolicy::Hybrid)
        )
    }

    /// Whether the intent would still change `current`. A repeated command is refused by the
    /// App as unchanged; the Admin never sends one.
    pub fn changes(self, current: &Automation) -> bool {
        match self {
            Self::Pause => current.mode != "paused",
            Self::Resume => current.mode != "enabled",
            Self::Policy(policy) => current.work_review_policy != Some(policy),
        }
    }

    /// After a step-up, the confirmed command is sent once only when the record is still the
    /// version the Admin confirmed against and the change still applies.
    pub fn still_applies(self, expected_version: i64, latest: &Automation) -> bool {
        latest.version == expected_version && self.changes(latest)
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Pause => "paused",
            Self::Resume => "enabled",
            Self::Policy(policy) => policy_key(policy),
        }
    }

    /// What the Admin signs in again for.
    pub fn task(self) -> String {
        match self {
            Self::Policy(policy) => format!("{}: {}", self.ask().task(), policy_label(policy)),
            _ => self.ask().task(),
        }
    }

    pub const fn ask(self) -> Ask {
        match self {
            Self::Pause => Ask::PauseAutomation,
            Self::Resume => Ask::ResumeAutomation,
            Self::Policy(_) => Ask::ReviewPolicy,
        }
    }

    pub fn success_message(self) -> String {
        match self {
            Self::Pause => "Đã dừng tự động duyệt.".into(),
            Self::Resume => "Đã chạy lại tự động duyệt.".into(),
            Self::Policy(policy) => {
                format!("Đã đổi chế độ duyệt sang “{}”.", policy_label(policy))
            }
        }
    }
}

/// The body of `POST /staff/moderation/automation/mode`: exactly one of `mode` or
/// `work_review_policy`, the version the Admin saw, and the reason that goes into the audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AutomationCommand {
    #[serde(skip)]
    pub intent: AutomationIntent,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    work_review_policy: Option<WorkReviewPolicy>,
    pub expected_version: i64,
    pub reason: String,
}

impl AutomationCommand {
    pub fn new(intent: AutomationIntent, expected_version: i64, reason: String) -> Self {
        let (mode, work_review_policy) = match intent {
            AutomationIntent::Pause => (Some("paused"), None),
            AutomationIntent::Resume => (Some("enabled"), None),
            AutomationIntent::Policy(policy) => (None, Some(policy)),
        };
        Self {
            intent,
            mode,
            work_review_policy,
            expected_version,
            reason,
        }
    }

    pub async fn send(&self) -> Result<Automation, api::Failure> {
        api::request_typed(
            &api::proto::operations::STAFF_MODERATION_AUTOMATION_MODE,
            Some(self),
        )
        .await
    }
}

impl api::proto::Encode for AutomationCommand {
    fn encode(&self) -> Vec<u8> {
        use api::proto::moderation::{
            AutomationChange, AutomationMode, WorkReviewPolicy as Policy, automation_change::Change,
        };
        use prost::Message;

        let change = match self.intent {
            AutomationIntent::Pause => Change::Mode(AutomationMode::Paused as i32),
            AutomationIntent::Resume => Change::Mode(AutomationMode::Enabled as i32),
            AutomationIntent::Policy(policy) => Change::WorkReviewPolicy(match policy {
                WorkReviewPolicy::Ai => Policy::Ai,
                WorkReviewPolicy::Human => Policy::Human,
                WorkReviewPolicy::Hybrid => Policy::Hybrid,
            } as i32),
        };
        AutomationChange {
            expected_version: Some(self.expected_version),
            change: Some(change),
            reason: Some(self.reason.clone()),
        }
        .encode_to_vec()
    }
}

pub const POLICIES: [WorkReviewPolicy; 3] = [
    WorkReviewPolicy::Ai,
    WorkReviewPolicy::Human,
    WorkReviewPolicy::Hybrid,
];

pub const fn policy_key(policy: WorkReviewPolicy) -> &'static str {
    match policy {
        WorkReviewPolicy::Ai => "ai",
        WorkReviewPolicy::Human => "human",
        WorkReviewPolicy::Hybrid => "hybrid",
    }
}

pub fn parse_policy(raw: &str) -> Option<WorkReviewPolicy> {
    POLICIES.into_iter().find(|p| policy_key(*p) == raw)
}

pub const fn policy_label(policy: WorkReviewPolicy) -> &'static str {
    match policy {
        WorkReviewPolicy::Ai => "AI",
        WorkReviewPolicy::Human => "Thủ công",
        WorkReviewPolicy::Hybrid => "Kết hợp",
    }
}

pub const fn policy_help(policy: WorkReviewPolicy) -> &'static str {
    match policy {
        WorkReviewPolicy::Ai => "AI quyết định, trừ bài AI chưa chắc chắn.",
        WorkReviewPolicy::Human => "Người duyệt xem mọi bài.",
        WorkReviewPolicy::Hybrid => "AI xét trước, người duyệt xem bài cần xem thêm.",
    }
}

pub fn mode_label(mode: &str) -> String {
    match mode {
        "enabled" => "Đang bật".into(),
        "paused" => "Đang dừng khẩn cấp (MOD-14)".into(),
        other => format!("Không rõ ({other})"),
    }
}

/// The App's readiness for the evaluator. Mock #536 is never labelled as real AI, and the opt-in
/// OpenAI evaluator is never labelled as qualified (#182, MOD-06).
pub fn readiness_label(readiness: Option<EvaluatorReadiness>) -> &'static str {
    match readiness {
        Some(EvaluatorReadiness::NotConfigured) => {
            "Chưa cấu hình — AI thật chưa đủ điều kiện (#182, MOD-06)"
        }
        Some(EvaluatorReadiness::Mock536) => "Mock bootstrap #536 — không phải AI thật",
        Some(EvaluatorReadiness::OpenAiUnqualified) => {
            "OpenAI omni-moderation — AI thật, chưa qua bộ đánh giá tiếng Việt (MOD-06)"
        }
        Some(EvaluatorReadiness::Qualified182) => "Đã đủ điều kiện (#182)",
        None => "Máy chủ chưa báo",
    }
}

pub const fn readiness_key(readiness: Option<EvaluatorReadiness>) -> &'static str {
    match readiness {
        Some(EvaluatorReadiness::NotConfigured) => "not_configured",
        Some(EvaluatorReadiness::Mock536) => "mock_#536",
        Some(EvaluatorReadiness::OpenAiUnqualified) => "openai_moderation_unqualified",
        Some(EvaluatorReadiness::Qualified182) => "qualified_#182",
        None => "unknown",
    }
}

pub fn routing_label(routing: Option<&str>) -> String {
    match routing {
        Some("human_queue") => "Hàng chờ người duyệt".into(),
        Some("scripted_mock") => "Evaluator mock (#536)".into(),
        Some("openai_moderation") => "OpenAI omni-moderation".into(),
        Some(other) => format!("Không rõ ({other})"),
        None => "Máy chủ chưa báo".into(),
    }
}

/// Why new Works go to people even though the policy names the evaluator, if they do.
pub fn routing_reason(automation: &Automation) -> Option<&'static str> {
    if automation.work_routing.as_deref() != Some("human_queue") {
        return None;
    }
    if automation.mode == "paused" {
        return Some("Tự động duyệt đang dừng khẩn cấp: lượt gửi mới chờ người duyệt.");
    }
    match automation.work_review_policy {
        Some(WorkReviewPolicy::Human) => Some("Chế độ Thủ công: lượt gửi mới chờ người duyệt."),
        Some(_) => Some(
            "Evaluator chưa sẵn sàng nên lượt gửi mới vào hàng chờ người; lỗi hay hết thời gian của evaluator không bao giờ tự duyệt.",
        ),
        None => None,
    }
}

// ---- Nhật ký ----

pub const ACTIONS: &[(&str, &str)] = &[
    ("automation_paused", "Dừng tự động duyệt"),
    ("automation_resumed", "Bật lại tự động duyệt"),
    ("work_policy_changed", "Đổi chế độ duyệt Works"),
    ("work_approved", "Duyệt tác phẩm"),
    ("work_rejected", "Từ chối tác phẩm"),
    ("work_escalated", "Chuyển cấp ca tác phẩm"),
    ("unpublish", "Rút bản công khai"),
    ("correction", "Sửa sai chủ động"),
    ("appeal_filed", "Gửi phản đối"),
    ("appeal_closed", "Đóng phản đối"),
    ("appeal_upheld", "Giữ quyết định sau phản đối"),
    ("appeal_reversed", "Đảo quyết định sau phản đối"),
    ("comment_approved", "Duyệt nhận xét"),
    ("comment_rejected", "Từ chối nhận xét"),
    ("comment_removed", "Gỡ nhận xét"),
    ("hide", "Ẩn nhận xét"),
    ("restore", "Khôi phục nhận xét"),
    ("report_escalated", "Chuyển báo cáo lên Admin"),
    ("report_dismissed", "Bỏ qua báo cáo"),
    ("report_actioned", "Đã xử lý báo cáo"),
    (
        "report_content_changed",
        "Đóng báo cáo do nội dung đã thay đổi",
    ),
    ("moderator_appointed", "Bổ nhiệm Moderator"),
    ("moderator_renewed", "Gia hạn Moderator"),
    ("moderator_revoked", "Thu hồi Moderator"),
    ("grant_created", "Cấp quyền kiểm duyệt"),
    ("grant_revoked", "Thu hồi quyền kiểm duyệt"),
    ("group_created", "Tạo nhóm kiểm duyệt"),
    ("group_member_added", "Thêm thành viên nhóm"),
    ("group_member_removed", "Bớt thành viên nhóm"),
    ("seat_added", "Cấp ghế Admin"),
    ("seat_removed", "Thu hồi ghế Admin"),
];

pub const TARGETS: &[(&str, &str)] = &[
    ("automation", "Tự động duyệt"),
    ("work_revision", "Phiên bản tác phẩm"),
    ("appeal", "Phản đối"),
    ("comment", "Nhận xét"),
    ("report", "Báo cáo"),
    ("grant", "Quyền kiểm duyệt"),
    ("group", "Nhóm kiểm duyệt"),
    ("seat", "Ghế Admin"),
];

/// A label for a value the App sent; an unknown value (a newer App) shows as it is.
fn label(table: &[(&str, &'static str)], raw: &str) -> String {
    table
        .iter()
        .find(|(key, _)| *key == raw)
        .map_or_else(|| raw.to_owned(), |(_, label)| (*label).to_owned())
}

pub fn action_label(raw: &str) -> String {
    label(ACTIONS, raw)
}

pub fn target_label(raw: &str) -> String {
    label(TARGETS, raw)
}

pub fn result_label(raw: &str) -> String {
    match parse_policy(raw) {
        Some(policy) => format!("Chế độ {}", policy_label(policy)),
        None => match raw {
            "paused" => "Đã dừng".into(),
            "enabled" => "Đã bật".into(),
            "approved" => "Được duyệt".into(),
            "rejected" => "Bị từ chối".into(),
            "upheld" => "Giữ nguyên".into(),
            "reversed" => "Đảo ngược".into(),
            "dismissed" => "Bỏ qua".into(),
            "actioned" => "Đã xử lý".into(),
            "content_changed" => "Nội dung đã thay đổi".into(),
            "escalated" => "Chuyển lên".into(),
            "needs_admin" => "Chuyển Admin".into(),
            "open" => "Đang mở".into(),
            "closed" => "Đã đóng".into(),
            other => other.to_owned(),
        },
    }
}

/// Tone of a result chip; the words carry the meaning.
pub fn result_tone(raw: &str) -> &'static str {
    match raw {
        "approved" | "reversed" | "enabled" | "actioned" => "ok",
        "rejected" => "danger",
        "paused" | "escalated" | "needs_admin" => "warn",
        _ => "neutral",
    }
}

/// The role the source row recorded for the actor.
pub fn actor_role_label(raw: &str) -> &str {
    match raw {
        "admin" => "Admin",
        "moderator" => "Moderator",
        "author" => "Tác giả",
        other => other,
    }
}

/// Where the target of a row opens in Vink Admin, if it can. A work revision opens the page of
/// its work, which the row names as the related item.
pub fn target_href(event: &SystemAuditEvent) -> Option<String> {
    let encoded = |id: &Option<String>| id.as_deref().map(encode_query_component);
    match event.target_type.as_str() {
        "appeal" => encoded(&event.target_id).map(|id| format!("/moderation/appeals/{id}")),
        "comment" => encoded(&event.target_id).map(|id| format!("/moderation/comments/{id}")),
        "work_revision" => encoded(&event.related_id).map(|id| format!("/moderation/works/{id}")),
        _ => None,
    }
}

/// The evaluator as one word an Admin can act on: the App saying it has none is “Không có”,
/// an App that did not say is “Chưa đọc được”.
pub fn evaluator_fact(readiness: Option<EvaluatorReadiness>) -> &'static str {
    match readiness {
        Some(EvaluatorReadiness::NotConfigured) => "Không có",
        Some(EvaluatorReadiness::Mock536) => "Kịch bản mẫu, không phải AI thật",
        Some(EvaluatorReadiness::OpenAiUnqualified) => "OpenAI, chưa qua bộ đánh giá tiếng Việt",
        Some(EvaluatorReadiness::Qualified182) => "Đã đủ điều kiện",
        None => UNREAD,
    }
}

/// A value the App did not give. Never “Không có” and never 0.
pub const UNREAD: &str = "Chưa đọc được";

/// A stretch of days that ends today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecentDays {
    Today,
    Week,
    Month,
}

impl RecentDays {
    pub const ALL: [Self; 3] = [Self::Today, Self::Week, Self::Month];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Today => "today",
            Self::Week => "week",
            Self::Month => "month",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Today => "Hôm nay",
            Self::Week => "7 ngày qua",
            Self::Month => "30 ngày qua",
        }
    }

    /// The first day; today is one of the days counted.
    fn first(self, today: Date) -> Date {
        let before = match self {
            Self::Today => 0,
            Self::Week => 6,
            Self::Month => 29,
        };
        today.saturating_sub(time::Duration::days(before))
    }
}

/// The days the audit is asked for, on the viewer's calendar. Both ends are included.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DayFilter {
    #[default]
    Any,
    Recent(RecentDays),
    Between {
        from: Option<Date>,
        until: Option<Date>,
    },
}

impl DayFilter {
    pub fn bounds(self, today: Date) -> (Option<Date>, Option<Date>) {
        match self {
            Self::Any => (None, None),
            Self::Recent(days) => (Some(days.first(today)), Some(today)),
            Self::Between { from, until } => (from, until),
        }
    }

    pub fn label(self) -> String {
        let written = |day: Date| {
            format!(
                "{:02}/{:02}/{:04}",
                day.day(),
                u8::from(day.month()),
                day.year()
            )
        };
        match self {
            Self::Any
            | Self::Between {
                from: None,
                until: None,
            } => "Mọi ngày".into(),
            Self::Recent(days) => days.label().into(),
            Self::Between {
                from: Some(from),
                until: Some(until),
            } if from == until => written(from),
            Self::Between {
                from: Some(from),
                until: Some(until),
            } => format!("{} – {}", written(from), written(until)),
            Self::Between {
                from: Some(from), ..
            } => format!("Từ {}", written(from)),
            Self::Between {
                until: Some(until), ..
            } => format!("Đến {}", written(until)),
        }
    }

    /// The two day fields as typed. An empty field leaves that end open.
    pub fn parse(from: &str, until: &str) -> Result<Self, DayErrors> {
        let mut errors = DayErrors::default();
        let from = parse_day(from.trim(), &mut errors.from);
        let until = parse_day(until.trim(), &mut errors.until);
        if let (Some(from), Some(until)) = (from, until)
            && until < from
        {
            errors.until = Some("Ngày kết thúc phải từ ngày bắt đầu trở đi.");
        }
        if errors != DayErrors::default() {
            return Err(errors);
        }
        Ok(match (from, until) {
            (None, None) => Self::Any,
            (from, until) => Self::Between { from, until },
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DayErrors {
    pub from: Option<&'static str>,
    pub until: Option<&'static str>,
}

/// The day as the fields take it: `2026-12-26`.
pub fn typed_day(day: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        day.year(),
        u8::from(day.month()),
        day.day()
    )
}

fn parse_day(raw: &str, error: &mut Option<&'static str>) -> Option<Date> {
    if raw.is_empty() {
        return None;
    }
    let day = read_day(raw);
    if day.is_none() {
        *error = Some("Viết theo dạng 2026-12-26.");
    }
    day
}

fn read_day(raw: &str) -> Option<Date> {
    let bytes = raw.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let number = |range: std::ops::Range<usize>| -> Option<u16> {
        let part = raw.get(range)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    if !(1970..=9998).contains(&year) {
        return None;
    }
    let month = time::Month::try_from(u8::try_from(month).ok()?).ok()?;
    Date::from_calendar_date(i32::from(year), month, u8::try_from(day).ok()?).ok()
}

/// What the filter fields show. Every value here can be sent, except a name still being typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditFilter {
    /// The person chosen from the list; only their ID is sent.
    pub actor: Option<PersonRef>,
    /// Typed into the picker and not chosen yet.
    pub actor_text: String,
    pub action_kind: Option<String>,
    pub target_type: Option<String>,
    pub days: DayFilter,
}

/// The query the App receives (without cursor).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditQuery {
    pairs: Vec<(&'static str, String)>,
}

impl AuditQuery {
    pub fn is_filtered(&self) -> bool {
        !self.pairs.is_empty()
    }

    /// `?…&limit=…[&cursor=…]`. Every page of one query carries the same filter, because the
    /// App binds its cursor to the filter.
    pub fn path_query(&self, cursor: Option<&str>) -> String {
        let mut parts: Vec<String> = self
            .pairs
            .iter()
            .map(|(key, value)| format!("{key}={}", encode_query_component(value)))
            .collect();
        parts.push(format!("limit={AUDIT_PAGE_SIZE}"));
        if let Some(cursor) = cursor {
            parts.push(format!("cursor={}", encode_query_component(cursor)));
        }
        format!("?{}", parts.join("&"))
    }
}

impl AuditFilter {
    /// `start` gives the instant at which a day begins for the viewer.
    pub fn query(&self, today: Date, start: impl Fn(Date) -> OffsetDateTime) -> AuditQuery {
        let known = |table: &[(&str, &str)], value: &Option<String>| {
            value
                .clone()
                .filter(|value| table.iter().any(|(key, _)| key == value))
        };
        // Whole seconds in UTC; no zone starts a day between two seconds.
        let instant = |day| {
            let at = start(day).to_offset(UtcOffset::UTC);
            Some(format!(
                "{}T{:02}:{:02}:{:02}Z",
                typed_day(at.date()),
                at.hour(),
                at.minute(),
                at.second()
            ))
        };
        let (from, until) = self.days.bounds(today);
        let pairs = [
            ("actor", self.actor.as_ref().map(|p| p.principal_id.clone())),
            ("action_kind", known(ACTIONS, &self.action_kind)),
            ("target_type", known(TARGETS, &self.target_type)),
            ("from", from.and_then(instant)),
            // The App's `until` is exclusive; the filter includes its last day.
            ("until", until.and_then(Date::next_day).and_then(instant)),
        ];
        AuditQuery {
            pairs: pairs
                .into_iter()
                .filter_map(|(key, value)| Some((key, value?)))
                .collect(),
        }
    }
}

pub(super) fn is_uuid(raw: &str) -> bool {
    raw.len() == 36
        && raw.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// One loaded row. Audit events carry no identifier, so each row is keyed by its place in the
/// list (the cursor guarantees pages never overlap).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRow {
    pub key: String,
    pub event: SystemAuditEvent,
}

/// Staff returns a sorted cursor page but no unique event ID. Two real events can share
/// every projected field. Deduplicate replies by read ticket, never by timestamp or content.
pub fn audit_rows(offset: usize, events: Vec<SystemAuditEvent>) -> Vec<AuditRow> {
    events
        .into_iter()
        .enumerate()
        .map(|(i, event)| AuditRow {
            key: format!("audit-{}", offset + i),
            event,
        })
        .collect()
}

/// The loaded rows of one day, under the name of that day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditDay {
    pub heading: String,
    pub rows: Vec<AuditRow>,
}

impl AuditDay {
    /// Stays the same while later pages add rows to this day.
    pub fn key(&self) -> String {
        let first = self.rows.first().map_or("", |row| row.key.as_str());
        format!("{first}-{}", self.heading)
    }
}

/// Groups neighbours only, so the App's order never changes.
pub fn audit_days(rows: &[AuditRow], heading: impl Fn(&str) -> String) -> Vec<AuditDay> {
    let mut days: Vec<AuditDay> = Vec::new();
    for row in rows {
        let heading = heading(&row.event.occurred_at);
        match days.last_mut() {
            Some(day) if day.heading == heading => day.rows.push(row.clone()),
            _ => days.push(AuditDay {
                heading,
                rows: vec![row.clone()],
            }),
        }
    }
    days
}

#[cfg(test)]
mod tests {
    use super::*;

    fn automation(mode: &str, version: i64, policy: WorkReviewPolicy) -> Automation {
        Automation {
            mode: mode.into(),
            version,
            work_review_policy: Some(policy),
            evaluator_readiness: Some(EvaluatorReadiness::NotConfigured),
            work_routing: Some("human_queue".into()),
        }
    }

    #[test]
    fn step_up_matches_the_app_and_pause_never_waits() {
        assert!(!AutomationIntent::Pause.requires_step_up());
        assert!(!AutomationIntent::Policy(WorkReviewPolicy::Human).requires_step_up());
        assert!(AutomationIntent::Resume.requires_step_up());
        assert!(AutomationIntent::Policy(WorkReviewPolicy::Ai).requires_step_up());
        assert!(AutomationIntent::Policy(WorkReviewPolicy::Hybrid).requires_step_up());
    }

    #[test]
    fn a_confirmed_change_is_resent_only_on_the_same_version_while_it_still_applies() {
        let paused = automation("paused", 4, WorkReviewPolicy::Hybrid);
        assert!(AutomationIntent::Resume.still_applies(4, &paused));
        assert!(!AutomationIntent::Resume.still_applies(3, &paused));
        let enabled = automation("enabled", 4, WorkReviewPolicy::Hybrid);
        assert!(!AutomationIntent::Resume.still_applies(4, &enabled));
        assert!(!AutomationIntent::Policy(WorkReviewPolicy::Hybrid).changes(&enabled));
        assert!(AutomationIntent::Policy(WorkReviewPolicy::Ai).changes(&enabled));
        assert!(AutomationIntent::Pause.changes(&enabled));
    }

    #[test]
    fn commands_match_provider_fixtures() {
        use api::proto::Encode;
        let fixtures = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../services/vink-app/contracts/http/v1/fixtures"
        );
        for (name, intent, reason) in [
            (
                "staff.automation.pause.request",
                AutomationIntent::Pause,
                "Dừng khẩn cấp",
            ),
            (
                "staff.automation.policy.request",
                AutomationIntent::Policy(WorkReviewPolicy::Human),
                "Thanh tra thủ công",
            ),
        ] {
            let command = AutomationCommand::new(intent, 1, reason.into());
            let json: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(format!("{fixtures}/{name}.json")).unwrap(),
            )
            .unwrap();
            assert_eq!(serde_json::to_value(&command).unwrap(), json, "{name}");
            assert_eq!(
                command.encode(),
                std::fs::read(format!("{fixtures}/{name}.pb")).unwrap(),
                "{name}"
            );
        }
    }

    #[test]
    fn routing_reason_names_why_works_go_to_people() {
        let mut state = automation("paused", 2, WorkReviewPolicy::Hybrid);
        assert!(routing_reason(&state).unwrap().contains("dừng khẩn cấp"));
        state.mode = "enabled".into();
        assert!(
            routing_reason(&state)
                .unwrap()
                .contains("Evaluator chưa sẵn sàng")
        );
        state.work_review_policy = Some(WorkReviewPolicy::Human);
        assert!(routing_reason(&state).unwrap().contains("Thủ công"));
        state.work_routing = Some("scripted_mock".into());
        assert_eq!(routing_reason(&state), None);
        assert!(readiness_label(Some(EvaluatorReadiness::Mock536)).contains("không phải AI thật"));
        let openai = readiness_label(Some(EvaluatorReadiness::OpenAiUnqualified));
        assert!(openai.contains("AI thật") && openai.contains("chưa qua bộ đánh giá"));
        assert_eq!(
            routing_label(Some("openai_moderation")),
            "OpenAI omni-moderation"
        );
    }

    fn day(raw: &str) -> Date {
        read_day(raw).unwrap()
    }

    /// Midnight in Vietnam.
    fn start(day: Date) -> OffsetDateTime {
        day.midnight()
            .assume_offset(UtcOffset::from_hms(7, 0, 0).unwrap())
            .to_offset(UtcOffset::UTC)
    }

    #[test]
    fn audit_filter_builds_the_app_query_with_inclusive_viewer_days() {
        let today = day("2026-12-30");
        let filter = AuditFilter {
            actor: Some(PersonRef {
                principal_id: "44444444-4444-4444-8444-44444444444a".into(),
                display_name: "Bùi Đăng Khoa".into(),
                handle: Some("khoa".into()),
                avatar: None,
                // An account deleted after it was chosen still filters by its ID.
                standing: "deleted".into(),
            }),
            actor_text: "Bùi".into(),
            action_kind: Some("work_policy_changed".into()),
            target_type: Some("automation".into()),
            days: DayFilter::parse("2026-11-30", " 2026-12-31 ").unwrap(),
        };
        assert_eq!(
            filter.query(today, start).path_query(Some("ab")),
            "?actor=44444444-4444-4444-8444-44444444444a&action_kind=work_policy_changed\
             &target_type=automation&from=2026-11-29T17%3A00%3A00Z\
             &until=2026-12-31T17%3A00%3A00Z&limit=25&cursor=ab"
        );
        // A name nobody was chosen for, and an unknown action or target, are never sent.
        let nothing = AuditFilter {
            actor_text: "Quản trị viên".into(),
            action_kind: Some("drop table".into()),
            target_type: Some("x".into()),
            ..AuditFilter::default()
        };
        assert!(!nothing.query(today, start).is_filtered());
        assert_eq!(nothing.query(today, start).path_query(None), "?limit=25");
    }

    #[test]
    fn recent_days_count_today_and_follow_the_calendar() {
        let today = day("2028-03-01");
        for (recent, first) in [
            (RecentDays::Today, "2028-03-01"),
            (RecentDays::Week, "2028-02-24"),
            (RecentDays::Month, "2028-02-01"),
        ] {
            assert_eq!(
                DayFilter::Recent(recent).bounds(today),
                (Some(day(first)), Some(today))
            );
        }
        let query = AuditFilter {
            days: DayFilter::Recent(RecentDays::Today),
            ..AuditFilter::default()
        }
        .query(today, start)
        .path_query(None);
        assert_eq!(
            query,
            "?from=2028-02-29T17%3A00%3A00Z&until=2028-03-01T17%3A00%3A00Z&limit=25"
        );
    }

    #[test]
    fn typed_days_are_refused_in_place_and_open_ends_are_named() {
        let errors = DayFilter::parse("2027-02-29", "2026-13-01").unwrap_err();
        assert!(errors.from.is_some() && errors.until.is_some());
        let reversed = DayFilter::parse("2026-12-04", "2026-12-03").unwrap_err();
        assert!(reversed.from.is_none() && reversed.until.is_some());
        assert!(DayFilter::parse("26/12/2026", "").is_err());
        assert_eq!(DayFilter::parse(" ", ""), Ok(DayFilter::Any));
        for (from, until, label) in [
            ("", "", "Mọi ngày"),
            ("2026-12-20", "", "Từ 20/12/2026"),
            ("", "2026-12-26", "Đến 26/12/2026"),
            ("2026-12-26", "2026-12-26", "26/12/2026"),
            ("2026-12-20", "2026-12-26", "20/12/2026 – 26/12/2026"),
        ] {
            assert_eq!(DayFilter::parse(from, until).unwrap().label(), label);
        }
        assert_eq!(typed_day(day("2026-02-03")), "2026-02-03");
    }

    #[test]
    fn rows_group_by_day_and_a_later_page_extends_the_last_day() {
        let event = |at: &str| SystemAuditEvent {
            occurred_at: at.into(),
            actor_id: None,
            action_kind: "seat_added".into(),
            target_type: "seat".into(),
            target_id: None,
            related_id: None,
            result: None,
            actor: None,
            actor_role: None,
            target_person: None,
        };
        let heading = |at: &str| at[..10].to_owned();
        let mut rows = audit_rows(
            0,
            vec![event("2026-12-30T08:00:00Z"), event("2026-12-29T09:00:00Z")],
        );
        let before = audit_days(&rows, heading);
        rows.extend(audit_rows(2, vec![event("2026-12-29T08:00:00Z")]));
        let after = audit_days(&rows, heading);
        assert_eq!((before.len(), after.len()), (2, 2));
        assert_eq!(before[1].key(), after[1].key());
        assert_eq!(after[1].rows.len(), 2);
        assert!(audit_days(&[], heading).is_empty());
    }

    #[test]
    fn labels_keep_unknown_and_missing_values_readable() {
        assert_eq!(action_label("automation_paused"), "Dừng tự động duyệt");
        assert_eq!(action_label("future_kind"), "future_kind");
        assert_eq!(target_label("work_revision"), "Phiên bản tác phẩm");
        assert_eq!(result_label("human"), "Chế độ Thủ công");
        assert_eq!(result_label("weird"), "weird");
        assert_eq!(actor_role_label("author"), "Tác giả");
        assert_eq!(
            evaluator_fact(Some(EvaluatorReadiness::NotConfigured)),
            "Không có"
        );
        assert_eq!(evaluator_fact(None), "Chưa đọc được");
        let rows = audit_rows(
            25,
            vec![SystemAuditEvent {
                occurred_at: "2020-01-01T00:00:00Z".into(),
                actor_id: None,
                action_kind: "appeal_filed".into(),
                target_type: "appeal".into(),
                target_id: Some("a/b".into()),
                related_id: None,
                result: None,
                actor: None,
                actor_role: None,
                target_person: None,
            }],
        );
        assert_eq!(rows[0].key, "audit-25");
        assert_eq!(
            target_href(&rows[0].event).as_deref(),
            Some("/moderation/appeals/a%2Fb")
        );
        let revision = SystemAuditEvent {
            target_type: "work_revision".into(),
            related_id: Some("w1".into()),
            ..rows[0].event.clone()
        };
        assert_eq!(
            target_href(&revision).as_deref(),
            Some("/moderation/works/w1")
        );
    }

    #[test]
    fn audit_keeps_tied_events_but_never_appends_a_page_twice() {
        use crate::moderation::state::{QueuePageData, QueueTabState, ReadOutcome};

        let page = |offset, cursor: Option<&str>| QueuePageData {
            items: audit_rows(
                offset,
                vec![SystemAuditEvent {
                    occurred_at: "2026-12-08T08:44:00Z".into(),
                    actor_id: None,
                    action_kind: "seat_added".into(),
                    target_type: "seat".into(),
                    target_id: None,
                    related_id: None,
                    result: None,
                    actor: None,
                    actor_role: None,
                    target_person: None,
                }],
            ),
            next_cursor: cursor.map(str::to_owned),
            authority_key: None,
            pending_total: None,
        };
        let mut list = QueueTabState::<AuditRow>::default();
        let first = list.begin_refresh();
        list.complete_page(&first, Ok(page(0, Some("page2"))), |r| &r.key);
        let next = list.begin_more().unwrap();
        assert!(list.begin_more().is_none());
        list.complete_page(&next, Err(api::Failure::Network), |r| &r.key);
        let retry = list.retry().unwrap();
        assert_eq!(retry.cursor.as_deref(), Some("page2"));
        list.complete_page(&retry, Ok(page(1, Some("page3"))), |r| &r.key);
        assert_eq!(
            list.complete_page(&retry, Ok(page(2, None)), |r| &r.key),
            ReadOutcome::Stale
        );
        assert_eq!(list.items.len(), 2);
        assert_ne!(list.items[0].key, list.items[1].key);
        let pending = list.begin_more().unwrap();
        let changed_filter = list.begin_refresh();
        assert_eq!(changed_filter.cursor, None);
        assert_eq!(
            list.complete_page(&pending, Ok(page(2, None)), |r| &r.key),
            ReadOutcome::Stale
        );
        assert!(list.items.is_empty());
    }

    #[test]
    fn every_app_action_and_target_has_a_label() {
        // Mirrors ACTIONS/TARGETS in services/vink-app/src/domain/moderation/system_audit.rs.
        let source =
            include_str!("../../../../services/vink-app/src/domain/moderation/system_audit.rs");
        for (key, _) in ACTIONS.iter().chain(TARGETS) {
            assert!(source.contains(&format!("\"{key}\"")), "{key}");
        }
        assert_eq!(ACTIONS.len(), 31);
        assert_eq!(TARGETS.len(), 8);
        assert_eq!(
            action_label("report_content_changed"),
            "Đóng báo cáo do nội dung đã thay đổi"
        );
        assert_eq!(result_label("content_changed"), "Nội dung đã thay đổi");
    }
}
