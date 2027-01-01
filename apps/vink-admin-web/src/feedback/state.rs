//! Pure rules for `/feedback`: lane tabs (CHOICE-01, A-16), labels that fall back to the raw
//! server value, status filter, related-decision candidates for an escalated content
//! report and reading a lost acknowledgement back from the server's record.

use crate::api::{self, ReportLane, StaffReportDetail, StaffReportDisposition, StaffReportSummary};
use crate::moderation::state::QueueTabState;
use vink_ui::IconName;

/// The inbox tabs: one per Staff lane, each with its own cursor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InboxTab {
    #[default]
    Feedback,
    Escalated,
}

impl InboxTab {
    pub const ALL: [Self; 2] = [Self::Feedback, Self::Escalated];

    pub const fn lane(self) -> ReportLane {
        match self {
            Self::Feedback => ReportLane::Feedback,
            Self::Escalated => ReportLane::Escalated,
        }
    }

    pub const fn from_lane(lane: ReportLane) -> Self {
        match lane {
            ReportLane::Feedback => Self::Feedback,
            ReportLane::Escalated => Self::Escalated,
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Feedback => "feedback",
            Self::Escalated => "escalated",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Feedback => "Phản hồi tài khoản",
            Self::Escalated => "Báo cáo chuyển lên",
        }
    }

    pub const fn noun(self) -> &'static str {
        match self {
            Self::Feedback => "phản hồi",
            Self::Escalated => "báo cáo",
        }
    }

    /// The tab and its empty inbox. Nobody is invited to write here, so never the pen.
    pub const fn icon(self) -> IconName {
        match self {
            Self::Feedback => IconName::Mail,
            Self::Escalated => IconName::FlagOutline,
        }
    }
}

/// Detail route segment for a lane: `/feedback/accounts/:id` or `/feedback/escalated/:id`.
pub const fn lane_segment(lane: ReportLane) -> &'static str {
    match lane {
        ReportLane::Feedback => "accounts",
        ReportLane::Escalated => "escalated",
    }
}

pub fn detail_href(lane: ReportLane, report_id: &str) -> String {
    format!(
        "/feedback/{}/{}",
        lane_segment(lane),
        api::encode_query_component(report_id)
    )
}

pub fn item_dom_id(report_id: &str) -> String {
    format!("fb-item-{report_id}")
}

/// The chip keys are also the Staff escalated queue's status values.
/// Local matching covers legacy servers, feedback and freshly patched rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatusFilter {
    #[default]
    All,
    Open,
    Actioned,
    ContentChanged,
    Dismissed,
}

impl StatusFilter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Open,
        Self::Actioned,
        Self::ContentChanged,
        Self::Dismissed,
    ];

    pub const FEEDBACK: [Self; 4] = [Self::All, Self::Open, Self::Actioned, Self::Dismissed];

    pub const fn for_tab(tab: InboxTab) -> &'static [Self] {
        match tab {
            InboxTab::Feedback => &Self::FEEDBACK,
            InboxTab::Escalated => &Self::ALL,
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Open => "open",
            Self::Actioned => "actioned",
            Self::ContentChanged => "content_changed",
            Self::Dismissed => "dismissed",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "Mọi trạng thái",
            Self::Open => "Cần xử lý",
            Self::Actioned => "Đã xử lý",
            Self::ContentChanged => "Nội dung đã thay đổi",
            Self::Dismissed => "Đã bỏ qua",
        }
    }

    /// Leading icon of the chip until the check mark replaces it. Decorative.
    pub const fn icon(self) -> IconName {
        match self {
            Self::All => IconName::FilterList,
            Self::Open => IconName::Schedule,
            Self::Actioned => IconName::DoneAll,
            Self::ContentChanged => IconName::History,
            Self::Dismissed => IconName::Block,
        }
    }

    pub fn matches(self, status: &str) -> bool {
        match self {
            Self::All => true,
            Self::Open => is_open(status),
            Self::Actioned => status == "actioned",
            Self::ContentChanged => status == "content_changed",
            Self::Dismissed => status == "dismissed",
        }
    }
}

/// Whether the App still accepts a resolution (`open` feedback, `escalated` content report).
pub fn is_open(status: &str) -> bool {
    matches!(status, "open" | "escalated")
}

pub fn status_label(status: &str) -> String {
    match status {
        "open" => "Cần xử lý".into(),
        "escalated" => "Đã chuyển lên · cần xử lý".into(),
        "actioned" => "Đã xử lý".into(),
        "content_changed" => "Đóng do nội dung đã thay đổi".into(),
        "dismissed" => "Đã bỏ qua".into(),
        other => format!("Trạng thái “{other}”"),
    }
}

pub const fn status_kind(status: &str) -> &'static str {
    match status.as_bytes() {
        b"open" | b"escalated" => "warn",
        b"actioned" => "ok",
        _ => "neutral",
    }
}

pub fn kind_label(kind: &str) -> String {
    match kind {
        "account_privacy_tech" => "Phản hồi tài khoản".into(),
        "content_work" => "Báo cáo tác phẩm".into(),
        "content_comment" => "Báo cáo nhận xét".into(),
        other => format!("Loại “{other}”"),
    }
}

/// Compact pill tone and label for R2 07/08 list rows and detail headers.
pub fn row_kind_pill(report: &StaffReportSummary) -> (&'static str, String) {
    match report.kind.as_str() {
        "content_work" => ("warn", "Tác phẩm".into()),
        "content_comment" => ("mod-group", "Nhận xét".into()),
        "account_privacy_tech" => match report.reason.as_str() {
            "account" => ("info", "Tài khoản".into()),
            "privacy" => ("mod-group", "Quyền riêng tư".into()),
            "technical" => ("neutral", "Kỹ thuật".into()),
            _ => ("info", "Phản hồi".into()),
        },
        other => ("neutral", kind_label(other)),
    }
}

pub fn reason_label(reason: &str) -> String {
    match reason {
        "account" => "Tài khoản".into(),
        "privacy" => "Quyền riêng tư".into(),
        "technical" => "Kỹ thuật".into(),
        "spam" => "Spam".into(),
        "harassment" => "Quấy rối".into(),
        "policy_violation" => "Vi phạm chính sách".into(),
        "other" => "Lý do khác".into(),
        other => format!("Lý do “{other}”"),
    }
}

pub fn disposition_label(disposition: &str) -> String {
    match disposition {
        "escalated" => "Chuyển lên Admin".into(),
        "actioned" => "Ghi đã xử lý".into(),
        "content_changed" => "Đóng do nội dung đã thay đổi".into(),
        "dismissed" => "Bỏ qua".into(),
        other => format!("Kết luận “{other}”"),
    }
}

/// Whether the loaded-items filter scope sentence should appear under the status chips (#1443).
pub fn show_filter_scope_note(filter: StatusFilter, has_more: bool, loaded_count: usize) -> bool {
    filter != StatusFilter::All && has_more && loaded_count > 0
}

/// Which kind of person is absent so the fallback text names the role without substituting a UUID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingPersonKind {
    Reporter,
    Handler,
    WorkAuthor,
    CommentAuthor,
}

impl MissingPersonKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Reporter => "Không rõ người gửi",
            Self::Handler => "Không rõ người xử lý",
            Self::WorkAuthor => "Không rõ tác giả",
            Self::CommentAuthor => "Không rõ người viết",
        }
    }

    const fn fallback_key(self) -> &'static str {
        match self {
            Self::Reporter => "missing-reporter",
            Self::Handler => "missing-handler",
            Self::WorkAuthor => "missing-work-author",
            Self::CommentAuthor => "missing-comment-author",
        }
    }
}

/// Ready-to-render identity projection for any person named on feedback/report screens (#1443, #1460).
/// Never falls back to a UUID or bare `@`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonDisplay {
    pub name: String,
    pub handle: Option<String>,
    pub member_href: Option<String>,
    pub avatar: Option<api::AvatarRef>,
    pub identity_key: String,
    pub is_deleted: bool,
}

pub fn person_display(
    person: Option<&api::PersonRef>,
    missing: MissingPersonKind,
) -> PersonDisplay {
    let Some(person) = person else {
        return PersonDisplay {
            name: missing.label().to_owned(),
            handle: None,
            member_href: None,
            avatar: None,
            identity_key: missing.fallback_key().to_owned(),
            is_deleted: false,
        };
    };
    if person.standing == "deleted" {
        return PersonDisplay {
            name: "Tài khoản đã xóa".to_owned(),
            handle: None,
            member_href: None,
            avatar: None,
            identity_key: if person.principal_id.trim().is_empty() {
                "deleted-account".to_owned()
            } else {
                person.principal_id.clone()
            },
            is_deleted: true,
        };
    }
    let name = person.display_name.trim();
    if name.is_empty() {
        return PersonDisplay {
            name: missing.label().to_owned(),
            handle: None,
            member_href: None,
            avatar: None,
            identity_key: missing.fallback_key().to_owned(),
            is_deleted: false,
        };
    }
    let handle = person
        .handle
        .as_deref()
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .map(|h| format!("@{h}"));
    let pid = person.principal_id.trim();
    let member_href =
        (!pid.is_empty()).then(|| format!("/members/{}", api::encode_query_component(pid)));
    PersonDisplay {
        name: name.to_owned(),
        handle,
        member_href,
        avatar: person.avatar.clone(),
        identity_key: if pid.is_empty() {
            missing.fallback_key().to_owned()
        } else {
            pid.to_owned()
        },
        is_deleted: false,
    }
}

/// Role label for a report event (#1443 AC-08): show “Kiểm duyệt viên” only when
/// `moderator_grant_id` is recorded, never guess a role when it is absent.
pub fn report_event_role_label(event: &api::StaffReportEvent) -> Option<&'static str> {
    event
        .moderator_grant_id
        .as_deref()
        .is_some_and(|grant| !grant.trim().is_empty())
        .then_some("Kiểm duyệt viên")
}

/// Validated absolute public URL for a work on Product (`https://vink.forum/w/...`).
fn public_work_href(work_id: Option<&str>, path: Option<&str>) -> Option<String> {
    // Staff returns Page::Work.href: the same work UUID, with an optional ASCII slug.
    let path = path?;
    let mut segments = path.split('/');
    let (Some(""), Some("w"), Some(id)) = (segments.next(), segments.next(), segments.next())
    else {
        return None;
    };
    if Some(id) != work_id
        || id.len() != 36
        || !id.bytes().enumerate().all(|(i, byte)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    {
        return None;
    }
    if let Some(slug) = segments.next()
        && (segments.next().is_some()
            || slug.len() > 80
            || !slug.split('-').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            }))
    {
        return None;
    }
    Some(format!("{}{path}", crate::PRODUCT_ORIGIN))
}

/// Badge tone and label for a reported work's current publication state (#1460 AC-04, UX-02 = R4).
pub fn work_state_badge(
    state: Option<api::WorkTargetState>,
    suppressed: bool,
) -> Option<(&'static str, &'static str)> {
    match state {
        Some(api::WorkTargetState::ReportedRevisionPublic) => None,
        Some(api::WorkTargetState::ReportedRevisionWithdrawn) => {
            Some(("warn", "Đã thu hồi bản bị báo cáo"))
        }
        Some(api::WorkTargetState::NewerRevisionPublic) => {
            Some(("info", "Đã có bản công khai mới"))
        }
        Some(api::WorkTargetState::NotPublic) => {
            if suppressed {
                None
            } else {
                Some(("neutral", "Không còn công khai"))
            }
        }
        Some(api::WorkTargetState::Unknown) | None => Some(("neutral", "Chưa rõ trạng thái")),
    }
}

/// Badge tone and label for a reported comment's current moderation state (#1460 AC-05).
pub fn comment_state_badge(
    state: Option<api::CommentTargetState>,
    has_target: bool,
) -> Option<(&'static str, &'static str)> {
    match state {
        Some(api::CommentTargetState::Public) => None,
        Some(api::CommentTargetState::Hidden) => Some(("warn", "Nhận xét đã bị ẩn")),
        Some(api::CommentTargetState::RemovedByModeration) => Some(("warn", "Nhận xét đã bị gỡ")),
        Some(api::CommentTargetState::RemovedByAuthor) => Some(("neutral", "Người viết đã tự gỡ")),
        Some(api::CommentTargetState::PendingReview) => Some(("info", "Nhận xét đang chờ duyệt")),
        Some(api::CommentTargetState::Unknown) => Some(("neutral", "Chưa rõ trạng thái nhận xét")),
        None if has_target => Some(("neutral", "Chưa rõ trạng thái nhận xét")),
        None => None,
    }
}

/// The object a content report points at when the App has not sent `target` yet (#1443 AC-09,
/// #1460 AC-11). Keeps the short ID so two rows with the same reason stay distinguishable,
/// without raw version labels.
pub fn target_label(report: &StaffReportSummary) -> String {
    use crate::identity::short_id;
    match (&report.comment_id, &report.work_id) {
        (Some(comment), _) => format!("Nhận xét {}", short_id(comment)),
        (None, Some(work)) => format!("Tác phẩm {}", short_id(work)),
        (None, None) => String::new(),
    }
}

/// Unified display projection for a report row and detail header (#1443 AC-09, #1460 AC-01..08).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportTargetView {
    pub primary_title: String,
    pub uses_reading_font: bool,
    pub current_title_only: bool,
    pub work_author: Option<PersonDisplay>,
    pub comment_author: Option<PersonDisplay>,
    pub state_badge: Option<(&'static str, &'static str)>,
    pub public_work_url: Option<String>,
    pub legacy_target_label: Option<String>,
    pub is_comment: bool,
    pub is_content: bool,
}

pub fn target_view(report: &StaffReportSummary) -> ReportTargetView {
    let is_comment = report.kind == "content_comment";
    let is_content = matches!(report.kind.as_str(), "content_work" | "content_comment");
    if !is_content {
        return ReportTargetView {
            primary_title: format!(
                "{} · {}",
                kind_label(&report.kind),
                reason_label(&report.reason)
            ),
            uses_reading_font: false,
            current_title_only: false,
            work_author: None,
            comment_author: None,
            state_badge: None,
            public_work_url: None,
            legacy_target_label: None,
            is_comment: false,
            is_content: false,
        };
    }

    let Some(target) = report.target.as_ref() else {
        let legacy = target_label(report);
        return ReportTargetView {
            primary_title: format!(
                "{} · {}",
                kind_label(&report.kind),
                reason_label(&report.reason)
            ),
            uses_reading_font: false,
            current_title_only: false,
            work_author: None,
            comment_author: None,
            state_badge: None,
            public_work_url: None,
            legacy_target_label: (!legacy.is_empty()).then_some(legacy),
            is_comment,
            is_content: true,
        };
    };

    let title = target
        .work_title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    // Comment state describes the comment, not the publication of its parent work.
    // A withdrawn revision can have a different public successor.
    let public_work_url = match target.work_state {
        Some(api::WorkTargetState::NotPublic | api::WorkTargetState::Unknown) => None,
        None if !is_comment => None,
        _ => public_work_href(
            report.work_id.as_deref(),
            target.work_public_path.as_deref(),
        ),
    };
    let disclosed = title.is_some()
        || target.work_author.is_some()
        || target.comment_author.is_some()
        || public_work_url.is_some()
        || matches!(
            target.work_state,
            Some(
                api::WorkTargetState::ReportedRevisionPublic
                    | api::WorkTargetState::NewerRevisionPublic
            )
        );
    let current_title_only =
        title.is_some() && target.work_title_matches_reported_revision == Some(false);

    if is_comment {
        let (primary_title, uses_reading_font) = match title {
            Some(t) => (format!("Nhận xét trong “{t}”"), true),
            None if disclosed => ("Nhận xét trong tác phẩm không có tiêu đề".to_owned(), false),
            None => (
                "Nhận xét trong tác phẩm không còn công khai".to_owned(),
                false,
            ),
        };
        let (comment_author, work_author) = if disclosed {
            (
                Some(person_display(
                    target.comment_author.as_ref(),
                    MissingPersonKind::CommentAuthor,
                )),
                Some(person_display(
                    target.work_author.as_ref(),
                    MissingPersonKind::WorkAuthor,
                )),
            )
        } else {
            (None, None)
        };
        ReportTargetView {
            primary_title,
            uses_reading_font,
            current_title_only,
            work_author,
            comment_author,
            state_badge: comment_state_badge(target.comment_state, true),
            public_work_url,
            legacy_target_label: None,
            is_comment: true,
            is_content: true,
        }
    } else {
        let (primary_title, uses_reading_font) = match title {
            Some(t) => (t.to_owned(), true),
            None if disclosed => ("Tác phẩm không có tiêu đề".to_owned(), false),
            None => ("Tác phẩm không còn công khai".to_owned(), false),
        };
        let work_author = disclosed
            .then(|| person_display(target.work_author.as_ref(), MissingPersonKind::WorkAuthor));
        ReportTargetView {
            primary_title,
            uses_reading_font,
            current_title_only,
            work_author,
            comment_author: None,
            state_badge: work_state_badge(target.work_state, !disclosed),
            public_work_url,
            legacy_target_label: None,
            is_comment: false,
            is_content: true,
        }
    }
}

pub fn matches_filter(report: &StaffReportSummary, filter: StatusFilter) -> bool {
    filter.matches(&report.status)
}

/// What a resolution may carry for this lane and report (`Disposition::validate` in the App).
pub fn needs_related_decision(lane: ReportLane, disposition: StaffReportDisposition) -> bool {
    lane == ReportLane::Escalated && disposition == StaffReportDisposition::Actioned
}

/// The Moderator's escalation reason: the last `escalated` event in the report history.
pub fn escalation(detail: &StaffReportDetail) -> Option<&api::StaffReportEvent> {
    detail
        .staff
        .history
        .iter()
        .rev()
        .find(|event| event.disposition == "escalated")
}

/// The event that closed the report, if the App recorded one at the current version.
pub fn closing_event(detail: &StaffReportDetail) -> Option<&api::StaffReportEvent> {
    if is_open(&detail.report.status) {
        return None;
    }
    detail
        .staff
        .history
        .iter()
        .rev()
        .find(|event| event.version == detail.report.version)
}

/// Whether the viewing Staff principal filed this report: the App refuses (404) to let them
/// resolve it, so the decision controls stay closed.
pub fn reported_by_viewer(detail: &StaffReportDetail, viewer: Option<&str>) -> bool {
    viewer.is_some_and(|me| me == detail.staff.reporter_id)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecisionCandidate {
    pub version: i64,
    pub action_label: &'static str,
    pub actor: Option<api::PersonRef>,
    pub actor_id: Option<String>,
    pub actor_role: Option<String>,
    pub occurred_at: String,
}

fn inferred_role_key(provenance: Option<&str>) -> Option<&'static str> {
    match provenance {
        Some("admin") => Some("admin"),
        Some("moderator" | "governance_grant" | "legacy_grant") => Some("moderator"),
        Some("system") => Some("system"),
        _ => None,
    }
}

pub fn eligible_decision_action_label(action: &str) -> &'static str {
    match action {
        "unpublish" => "Đã thu hồi bản bị báo cáo",
        "correction" => "Đã rút bản bị báo cáo (sửa sai)",
        "hide" => "Đã ẩn nhận xét",
        "remove" => "Đã gỡ nhận xét",
        _ => "Đã xử lý nội dung",
    }
}

/// Authoritative decision candidates sent directly by the App in `StaffReportData.resolution_options`
/// (CHOICE-01a). Preserves the server's newest-first ordering and deduplicates by version.
pub fn decision_candidates_from_options(
    options: &api::ReportResolutionOptions,
) -> Vec<DecisionCandidate> {
    let mut out: Vec<DecisionCandidate> = options
        .eligible_decisions
        .iter()
        .map(|item| DecisionCandidate {
            version: item.decision_version,
            action_label: eligible_decision_action_label(&item.action),
            actor: item.actor.clone(),
            actor_id: item.actor_id.clone(),
            actor_role: item.actor_role.clone(),
            occurred_at: item.occurred_at.clone(),
        })
        .collect();
    out.sort_by_key(|c| std::cmp::Reverse(c.version));
    out.dedup_by_key(|c| c.version);
    out
}

/// Fallback candidate derivation from moderation history when connected to an older App that does
/// not send `resolution_options` yet. That App requires a case and rejects corrections.
pub fn decision_candidates(
    report: &StaffReportSummary,
    history: &api::ModerationHistory,
) -> Vec<DecisionCandidate> {
    let Some(observed) = report.observed_version else {
        return Vec::new();
    };
    let mut out: Vec<DecisionCandidate> = if report.comment_id.is_some() {
        history
            .events
            .iter()
            .filter(|event| matches!(event.action.as_str(), "hide" | "remove"))
            .filter_map(|event| {
                let version = event.moderation_version?;
                (version > observed).then(|| DecisionCandidate {
                    version,
                    action_label: eligible_decision_action_label(&event.action),
                    actor: event.actor.clone(),
                    actor_id: event.actor_id.clone(),
                    actor_role: event.actor_role.clone().or_else(|| {
                        inferred_role_key(event.provenance_kind.as_deref()).map(str::to_owned)
                    }),
                    occurred_at: event.occurred_at.clone(),
                })
            })
            .collect()
    } else {
        history
            .events
            .iter()
            .filter(|event| {
                event.publicly_withdrawn
                    && event.case_id.is_some()
                    && !matches!(event.provenance_kind.as_deref(), Some(kind) if !matches!(kind, "admin" | "moderator"))
                    && event.revision_id.is_some()
                    && event.revision_id == report.revision_id
            })
            .filter_map(|event| {
                let version = event.decision_version?;
                (version > observed).then(|| DecisionCandidate {
                    version,
                    action_label: eligible_decision_action_label("unpublish"),
                    actor: event.actor.clone(),
                    actor_id: event.actor_id.clone(),
                    actor_role: event.actor_role.clone().or_else(|| {
                        inferred_role_key(event.provenance_kind.as_deref()).map(str::to_owned)
                    }),
                    occurred_at: event.occurred_at.clone(),
                })
            })
            .collect()
    };
    out.sort_by_key(|c| std::cmp::Reverse(c.version));
    out.dedup_by_key(|c| c.version);
    out
}

/// Vietnamese role label shown beneath an actor's name in the conclusion card.
pub fn role_display_label(raw: Option<&str>) -> Option<&'static str> {
    match raw {
        Some("admin") => Some("Quản trị viên"),
        Some("moderator" | "governance_grant" | "legacy_grant") => Some("Kiểm duyệt viên"),
        Some("system") => Some("Hệ thống"),
        _ => None,
    }
}

/// Actor display name, never substituting a UUID or short ID. Returns “Hệ thống” only when
/// `actor_id` is absent (system decision without an actor).
pub fn actor_display_name(actor: Option<&api::PersonRef>, actor_id: Option<&str>) -> String {
    if let Some(person) = actor {
        if person.standing == "deleted" {
            return "Tài khoản đã xóa".into();
        }
        let name = person.display_name.trim();
        if !name.is_empty() {
            return name.to_owned();
        }
    }
    if actor_id.is_none_or(|id| id.trim().is_empty()) {
        "Hệ thống".into()
    } else {
        MissingPersonKind::Handler.label().to_owned()
    }
}

/// Combines viewer ownership (“Bạn”) and role label for the decision/result metadata line.
pub fn actor_role_prefix(is_viewer: bool, role: Option<&str>) -> Option<String> {
    match (is_viewer, role) {
        (true, Some(role)) => Some(format!("Bạn · {role}")),
        (true, None) => Some("Bạn".into()),
        (false, Some(role)) => Some(role.to_owned()),
        (false, None) => None,
    }
}

/// Title shown on the closed conclusion card.
pub fn closed_disposition_title(disposition: &str) -> String {
    match disposition {
        "actioned" => "Đã xử lý".into(),
        "content_changed" => "Đóng do nội dung đã thay đổi".into(),
        "dismissed" => "Đã bỏ qua".into(),
        other => disposition_label(other),
    }
}

/// Summary sentence shown when App authorizes closing a content report as `content_changed`.
pub fn content_changed_summary_copy(report: &StaffReportSummary) -> &'static str {
    if report.comment_id.is_some() {
        "Người viết đã tự gỡ nhận xét bị báo cáo và chưa có quyết định ẩn hoặc gỡ."
    } else if matches!(
        report.target.as_ref().and_then(|t| t.work_state),
        Some(api::WorkTargetState::NewerRevisionPublic)
    ) {
        "Tác giả đã đăng bản công khai khác và chưa có quyết định thu hồi bản bị báo cáo."
    } else {
        "Bản bị báo cáo không còn công khai và chưa có quyết định thu hồi."
    }
}

/// Copy shown when an escalated content report has no eligible moderation decision yet.
pub fn no_decision_copy(report: &StaffReportSummary) -> &'static str {
    if report.comment_id.is_some() {
        "Chưa có quyết định ẩn hoặc gỡ."
    } else {
        "Chưa có quyết định gỡ."
    }
}

/// Moderation target path for an escalated content report (comment takes precedence).
pub fn moderation_target_path(report: &StaffReportSummary) -> Option<String> {
    if let Some(comment) = &report.comment_id {
        Some(format!(
            "/moderation/comments/{}",
            api::encode_query_component(comment)
        ))
    } else {
        report
            .work_id
            .as_ref()
            .map(|work| format!("/moderation/works/{}", api::encode_query_component(work)))
    }
}

/// Label for a radio option when multiple eligible decisions exist (no raw “v…” version label).
pub fn candidate_option_label(item: &DecisionCandidate, is_viewer: bool) -> String {
    let name = actor_display_name(item.actor.as_ref(), item.actor_id.as_deref());
    let role_prefix = actor_role_prefix(is_viewer, role_display_label(item.actor_role.as_deref()));
    // Match Timestamp::Absolute on the single-decision card, including its explicit UTC fallback.
    let time = vink_patterns::viewer_clock_time(&item.occurred_at)
        .zip(vink_patterns::viewer_calendar_day(&item.occurred_at))
        .map(|(clock, day)| format!("{clock}, {day}"))
        .or_else(|| vink_intl::utc_instant(&item.occurred_at).map(vink_intl::utc_label))
        .unwrap_or_else(|| vink_intl::INVALID.to_owned());
    match role_prefix {
        Some(role) => format!("{} · {name} · {role} · {time}", item.action_label),
        None => format!("{} · {name} · {time}", item.action_label),
    }
}

/// Validates a `?from=` return path so moderation pages only ever link back to an escalated
/// report inside Vink Admin (CHOICE-01).
pub fn valid_report_return_path(raw: &str) -> Option<String> {
    report_id_from_return_path(raw).map(|_| raw.to_owned())
}

pub fn report_id_from_return_path(raw: &str) -> Option<&str> {
    let (_, id) = raw.rsplit_once('/')?;
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    (detail_href(ReportLane::Escalated, id) == raw).then_some(id)
}

/// Appends a validated `?from=` parameter to a moderation route path.
pub fn with_report_return(target_path: &str, return_path: Option<&str>) -> String {
    match return_path.and_then(valid_report_return_path) {
        Some(from) => format!("{target_path}?from={}", api::encode_query_component(&from)),
        None => target_path.to_owned(),
    }
}

/// In-memory draft key for an Admin's unsent report resolution reason.
pub fn draft_reason_key(lane: ReportLane, report_id: &str) -> String {
    format!("/feedback/{}/{report_id}#reason", lane_segment(lane))
}

/// Keeps the current selected candidate if it is still eligible; otherwise picks the newest.
pub fn reconcile_selected_candidate(
    current: Option<i64>,
    list: &[DecisionCandidate],
) -> Option<i64> {
    current
        .filter(|version| list.iter().any(|item| item.version == *version))
        .or_else(|| list.first().map(|item| item.version))
}

/// What the server's record says about a resolution whose answer was lost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reconciled {
    /// Our resolution is the recorded one at `expected + 1`.
    Ours,
    /// Someone (or something) else changed the report first.
    Other,
    /// The report is unchanged: nothing was written.
    NotWritten,
}

pub fn reconcile(
    detail: &StaffReportDetail,
    command: &api::ResolveStaffReport,
    viewer: Option<&str>,
) -> Reconciled {
    if detail.report.version == command.expected_version {
        return Reconciled::NotWritten;
    }
    let disposition = match command.disposition {
        StaffReportDisposition::Dismissed => "dismissed",
        StaffReportDisposition::Actioned => "actioned",
        StaffReportDisposition::ContentChanged => "content_changed",
    };
    let ours = detail.staff.history.iter().any(|event| {
        event.version == command.expected_version + 1
            && event.disposition == disposition
            && event.reason == command.reason
            && event.related_decision_version == command.related_decision_version
            && viewer.is_some_and(|me| me == event.actor_id)
    });
    if ours {
        Reconciled::Ours
    } else {
        Reconciled::Other
    }
}

/// R2 09/14: pre-readback conflict/unknown-ACK banner copy shown while resolution controls stay locked.
pub fn conflict_banner_copy(uncertain: bool, has_draft: bool) -> (&'static str, String) {
    let draft_prefix = if has_draft {
        "Có ghi chú nháp · "
    } else {
        ""
    };
    if uncertain {
        (
            "Chưa rõ kết luận đã được ghi hay chưa",
            format!(
                "{draft_prefix}kết luận của bạn chưa được xác nhận. Bấm “Đọc lại báo cáo” để đối chiếu với máy chủ trước khi thao tác tiếp."
            ),
        )
    } else {
        (
            "Hồ sơ vừa thay đổi bởi một kết luận khác",
            format!(
                "{draft_prefix}kết luận của bạn chưa được ghi. Bấm “Đọc lại báo cáo” để xem trạng thái hiện hành."
            ),
        )
    }
}

/// Keeps a non-empty unsent draft in a separate copyable card only when the server closed the
/// report via another conclusion (never when our lost-ACK command actually committed, nor while
/// the editable form is still open).
pub fn draft_after_reconcile(
    unsent_draft: Option<&str>,
    reconciled: Option<&Reconciled>,
    report_is_open: bool,
) -> Option<String> {
    if report_is_open || matches!(reconciled, Some(Reconciled::Ours)) {
        return None;
    }
    unsent_draft
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

/// The inbox summary line for the active tab.
pub fn summary<T>(
    tab: InboxTab,
    queue: &QueueTabState<T>,
    visible: usize,
    filter: StatusFilter,
    server_filtered: bool,
) -> String {
    let noun = tab.noun();
    match (queue.reading(), queue.loaded(), queue.items.len()) {
        (true, false, _) => format!("Đang tải hộp {noun}…"),
        (true, true, n) => format!("Đang tải thêm · đã tải {n} {noun}"),
        (false, true, _) if filter != StatusFilter::All && server_filtered => format!(
            "Đã tải {visible} {noun} có trạng thái “{}”{}",
            filter.label(),
            if queue.has_more() {
                " · còn trang tiếp theo"
            } else {
                ""
            }
        ),
        (false, true, 0) => format!("Không có {noun} nào trong luồng này."),
        (false, true, n) if filter != StatusFilter::All => format!(
            "Đang hiện {visible}/{n} {noun} đã tải có trạng thái “{}” (lọc trong trang đã tải).",
            filter.label()
        ),
        (false, true, n) if queue.has_more() => format!("Đã tải {n} {noun} · còn trang tiếp theo"),
        (false, true, n) => format!("Đã tải {n} {noun} · hết danh sách"),
        (false, false, _) if queue.failed().is_some() => format!("Chưa tải được hộp {noun}"),
        _ => format!("Đang tải hộp {noun}…"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{ModerationEvent, ModerationHistory, StaffReportData, StaffReportEvent};

    fn summary_of(kind: &str, status: &str, version: i64) -> StaffReportSummary {
        StaffReportSummary {
            report_id: "r1".into(),
            kind: kind.into(),
            work_id: Some("w1".into()),
            revision_id: Some("rev1".into()),
            comment_id: (kind == "content_comment").then(|| "c1".into()),
            observed_version: Some(2),
            reason: "spam".into(),
            status: status.into(),
            version,
            created_at: "2026-12-01T00:00:00Z".into(),
            target: None,
        }
    }

    fn event(version: i64, disposition: &str, actor: &str) -> StaffReportEvent {
        StaffReportEvent {
            version,
            disposition: disposition.into(),
            actor_id: actor.into(),
            actor: None,
            moderator_grant_id: None,
            reason: "lý do".into(),
            related_decision_version: None,
            created_at: "2026-12-01T00:00:00Z".into(),
        }
    }

    fn detail(status: &str, version: i64, history: Vec<StaffReportEvent>) -> StaffReportDetail {
        StaffReportDetail {
            report: summary_of("content_work", status, version),
            staff: StaffReportData {
                work_author_email: None,
                comment_author_email: None,
                new_revision_published_at: None,
                reporter_id: "reporter".into(),
                reporter: None,
                reporter_email: None,
                reporter_email_status: None,
                details: None,
                history,
                resolution_options: None,
            },
        }
    }

    fn history_event(action: &str) -> ModerationEvent {
        ModerationEvent {
            actor: None,
            actor_role: None,
            revision_id: None,
            decision_version: None,
            case_id: None,
            case_version: None,
            moderation_version: None,
            action: action.into(),
            outcome: "rejected".into(),
            source_kind: None,
            provenance_kind: None,
            actor_id: None,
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
            occurred_at: "2026-12-01T00:00:00Z".into(),
        }
    }

    #[test]
    fn labels_fall_back_to_the_raw_server_value() {
        assert_eq!(status_label("escalated"), "Đã chuyển lên · cần xử lý");
        assert_eq!(status_label("archived"), "Trạng thái “archived”");
        assert_eq!(kind_label("content_poem"), "Loại “content_poem”");
        assert_eq!(reason_label("privacy"), "Quyền riêng tư");
        assert_eq!(reason_label("brand_new"), "Lý do “brand_new”");
        assert_eq!(disposition_label("reopened"), "Kết luận “reopened”");
    }

    #[test]
    fn filter_summary_distinguishes_server_from_legacy_loaded_rows() {
        assert!(StatusFilter::Open.matches("open"));
        assert!(StatusFilter::Open.matches("escalated"));
        assert!(!StatusFilter::Open.matches("actioned"));
        assert!(StatusFilter::All.matches("anything"));
        let mut queue = QueueTabState::default();
        let ticket = queue.begin_refresh();
        let page = crate::moderation::state::QueuePageData {
            items: (0..5)
                .map(|n| {
                    summary_of(
                        "content_work",
                        if n < 2 { "escalated" } else { "actioned" },
                        2,
                    )
                })
                .collect::<Vec<_>>(),
            next_cursor: Some("next".into()),
            authority_key: None,
            pending_total: None,
        };
        // Distinct keys so the page keeps all five rows.
        let keys: Vec<String> = (0..5).map(|n| format!("r{n}")).collect();
        let mut page = page;
        for (item, key) in page.items.iter_mut().zip(&keys) {
            item.report_id = key.clone();
        }
        queue.complete_page(&ticket, Ok(page), |r: &StaffReportSummary| &r.report_id);
        let text = summary(InboxTab::Escalated, &queue, 2, StatusFilter::Open, false);
        let filtered = summary(InboxTab::Escalated, &queue, 2, StatusFilter::Open, true);
        assert!(!filtered.contains("lọc trong trang đã tải"));
        assert!(filtered.contains("Cần xử lý"));
        assert!(text.contains("lọc trong trang đã tải"), "{text}");
        assert!(text.contains("2/5"), "{text}");
    }

    #[test]
    fn related_decision_is_only_for_actioned_escalated_reports() {
        assert!(needs_related_decision(
            ReportLane::Escalated,
            StaffReportDisposition::Actioned
        ));
        assert!(!needs_related_decision(
            ReportLane::Escalated,
            StaffReportDisposition::Dismissed
        ));
        assert!(!needs_related_decision(
            ReportLane::Feedback,
            StaffReportDisposition::Actioned
        ));
    }

    #[test]
    fn work_candidates_follow_the_apps_recorded_action_rule() {
        let report = summary_of("content_work", "escalated", 2);
        let mut withdrawn = history_event("unpublish");
        withdrawn.revision_id = Some("rev1".into());
        withdrawn.decision_version = Some(4);
        withdrawn.case_id = Some("case".into());
        withdrawn.publicly_withdrawn = true;
        withdrawn.actor_role = Some("moderator".into());
        withdrawn.actor = Some(api::PersonRef {
            principal_id: "mod-1".into(),
            display_name: "Trần Bình".into(),
            handle: Some("tranbinh".into()),
            avatar: None,
            standing: "active".into(),
        });
        let mut before_seen = withdrawn.clone();
        before_seen.decision_version = Some(2);
        let mut other_revision = withdrawn.clone();
        other_revision.revision_id = Some("rev2".into());
        other_revision.decision_version = Some(5);
        let mut correction = withdrawn.clone();
        correction.action = "correction".into();
        correction.case_id = None;
        correction.provenance_kind = Some("admin".into());
        correction.actor_role = Some("admin".into());
        correction.decision_version = Some(6);
        let mut non_withdrawing_correction = correction.clone();
        non_withdrawing_correction.publicly_withdrawn = false;
        non_withdrawing_correction.decision_version = Some(7);
        let mut evaluator_row = withdrawn.clone();
        evaluator_row.case_id = Some("case".into());
        evaluator_row.provenance_kind = Some("ai_rejected".into());
        evaluator_row.actor_role = None;
        evaluator_row.decision_version = Some(8);
        let history = ModerationHistory {
            work_id: "w1".into(),
            comment_id: None,
            events: vec![
                withdrawn,
                before_seen,
                other_revision,
                correction,
                non_withdrawing_correction,
                evaluator_row,
            ],
        };
        let list = decision_candidates(&report, &history);
        assert_eq!(
            list.len(),
            1,
            "old App only accepts withdrawals tied to cases"
        );
        assert_eq!(list[0].version, 4);
        assert_eq!(list[0].action_label, "Đã thu hồi bản bị báo cáo");
        assert!(!list[0].action_label.starts_with('v'));
        assert_eq!(
            actor_display_name(list[0].actor.as_ref(), list[0].actor_id.as_deref()),
            "Trần Bình"
        );
        assert_eq!(
            role_display_label(list[0].actor_role.as_deref()),
            Some("Kiểm duyệt viên")
        );
        assert_eq!(no_decision_copy(&report), "Chưa có quyết định gỡ.");
    }

    #[test]
    fn content_changed_labels_filters_and_authoritative_options_stay_distinct() {
        assert_eq!(
            status_label("content_changed"),
            "Đóng do nội dung đã thay đổi"
        );
        assert_eq!(
            disposition_label("content_changed"),
            "Đóng do nội dung đã thay đổi"
        );
        assert_eq!(
            closed_disposition_title("content_changed"),
            "Đóng do nội dung đã thay đổi"
        );
        assert!(StatusFilter::ContentChanged.matches("content_changed"));
        assert!(!StatusFilter::Actioned.matches("content_changed"));
        assert!(!StatusFilter::Dismissed.matches("content_changed"));
        assert!(!StatusFilter::Open.matches("content_changed"));
        assert!(!StatusFilter::for_tab(InboxTab::Feedback).contains(&StatusFilter::ContentChanged));
        assert!(StatusFilter::for_tab(InboxTab::Escalated).contains(&StatusFilter::ContentChanged));
        assert!(!needs_related_decision(
            ReportLane::Escalated,
            StaffReportDisposition::ContentChanged
        ));

        let opts = api::ReportResolutionOptions {
            allowed_dispositions: vec![
                StaffReportDisposition::Actioned,
                StaffReportDisposition::Dismissed,
            ],
            eligible_decisions: vec![api::EligibleDecision {
                decision_version: 5,
                action: "correction".into(),
                actor_id: Some("admin-1".into()),
                actor: None,
                actor_role: Some("admin".into()),
                occurred_at: "2026-12-30T08:00:00Z".into(),
            }],
        };
        let candidates = decision_candidates_from_options(&opts);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].version, 5);
        assert_eq!(
            candidates[0].action_label,
            "Đã rút bản bị báo cáo (sửa sai)"
        );
    }

    #[test]
    fn comment_candidates_are_hide_or_remove_after_the_seen_version() {
        let report = summary_of("content_comment", "escalated", 2);
        let mut hide = history_event("hide");
        hide.moderation_version = Some(3);
        hide.provenance_kind = Some("moderator".into());
        let mut restore = history_event("restore");
        restore.moderation_version = Some(4);
        let mut remove = history_event("remove");
        remove.moderation_version = Some(5);
        remove.actor_role = Some("admin".into());
        let mut old = history_event("hide");
        old.moderation_version = Some(1);
        let history = ModerationHistory {
            work_id: "w1".into(),
            comment_id: Some("c1".into()),
            events: vec![hide, restore, remove, old],
        };
        let list = decision_candidates(&report, &history);
        let versions: Vec<_> = list.iter().map(|c| c.version).collect();
        assert_eq!(versions, [5, 3]);
        assert_eq!(list[0].action_label, "Đã gỡ nhận xét");
        assert_eq!(
            role_display_label(list[0].actor_role.as_deref()),
            Some("Quản trị viên")
        );
        assert_eq!(list[1].action_label, "Đã ẩn nhận xét");
        assert_eq!(
            role_display_label(list[1].actor_role.as_deref()),
            Some("Kiểm duyệt viên")
        );
        assert_eq!(no_decision_copy(&report), "Chưa có quyết định ẩn hoặc gỡ.");
        assert_eq!(reconcile_selected_candidate(Some(3), &list), Some(3));
        assert_eq!(reconcile_selected_candidate(Some(99), &list), Some(5));
        assert_eq!(reconcile_selected_candidate(None, &list), Some(5));
        let mut named = list[0].clone();
        named.actor = Some(api::PersonRef {
            principal_id: "adm-1".into(),
            display_name: "Trần Minh Khôi".into(),
            handle: None,
            avatar: None,
            standing: "active".into(),
        });
        let other_label = candidate_option_label(&named, false);
        assert!(other_label.contains("Đã gỡ nhận xét"), "{other_label}");
        assert!(other_label.contains("Trần Minh Khôi"), "{other_label}");
        assert!(other_label.contains("Quản trị viên"), "{other_label}");
        assert!(other_label.contains("UTC"), "{other_label}");
        assert!(!other_label.contains("v5"), "{other_label}");
        let self_label = candidate_option_label(&named, true);
        assert!(self_label.contains("Bạn · Quản trị viên"), "{self_label}");
        let hide_label = candidate_option_label(&list[1], false);
        assert!(hide_label.contains("Đã ẩn nhận xét"), "{hide_label}");
        assert!(hide_label.contains("Kiểm duyệt viên"), "{hide_label}");
        assert!(!hide_label.contains("v3"), "{hide_label}");
    }

    #[test]
    fn return_path_only_accepts_internal_escalated_reports() {
        let valid = "/feedback/escalated/0194b1a2-7c00-7abc-8def-11223344a001";
        assert_eq!(valid_report_return_path(valid), Some(valid.to_owned()));
        assert_eq!(
            report_id_from_return_path(valid),
            Some("0194b1a2-7c00-7abc-8def-11223344a001")
        );
        assert_eq!(
            with_report_return("/moderation/works/w1", Some(valid)),
            "/moderation/works/w1?from=%2Ffeedback%2Fescalated%2F0194b1a2-7c00-7abc-8def-11223344a001"
        );
        for rejected in [
            "",
            "/feedback/escalated/",
            "/feedback/accounts/r1",
            "/feedback",
            "/moderation",
            "https://evil.example/feedback/escalated/r1",
            "//evil.example/feedback/escalated/r1",
            "javascript:alert(1)",
            "/feedback/escalated/../members/1",
            "/feedback/escalated/a/b",
            "/feedback/escalated/r1?x=1",
            "/feedback/escalated/r1#frag",
            "/feedback/escalated/r1%2f..",
            "/feedback/escalated/a\\b",
            "/feedback/escalated/..",
            "/feedback/escalated/a\nb",
        ] {
            assert_eq!(valid_report_return_path(rejected), None, "{rejected}");
            assert_eq!(
                with_report_return("/moderation/works/w1", Some(rejected)),
                "/moderation/works/w1"
            );
        }
        assert_eq!(
            actor_role_prefix(true, Some("Quản trị viên")),
            Some("Bạn · Quản trị viên".to_owned())
        );
        assert_eq!(actor_role_prefix(true, None), Some("Bạn".to_owned()));
        assert_eq!(
            actor_role_prefix(false, Some("Kiểm duyệt viên")),
            Some("Kiểm duyệt viên".to_owned())
        );
        assert_eq!(closed_disposition_title("actioned"), "Đã xử lý");
        assert_eq!(closed_disposition_title("dismissed"), "Đã bỏ qua");
        assert_eq!(
            draft_reason_key(ReportLane::Escalated, "r1"),
            "/feedback/escalated/r1#reason"
        );
        let work = summary_of("content_work", "escalated", 2);
        assert_eq!(
            moderation_target_path(&work),
            Some("/moderation/works/w1".to_owned())
        );
        let comment = summary_of("content_comment", "escalated", 2);
        assert_eq!(
            moderation_target_path(&comment),
            Some("/moderation/comments/c1".to_owned())
        );
    }

    #[test]
    fn escalation_and_closing_events_come_from_history() {
        let mut escalated = event(2, "escalated", "moderator");
        escalated.moderator_grant_id = Some("grant".into());
        let open = detail("escalated", 2, vec![escalated.clone()]);
        assert_eq!(escalation(&open), Some(&escalated));
        assert!(closing_event(&open).is_none());
        let closed = detail(
            "dismissed",
            3,
            vec![escalated, event(3, "dismissed", "admin")],
        );
        assert_eq!(
            closing_event(&closed).map(|e| e.actor_id.as_str()),
            Some("admin")
        );
        assert!(reported_by_viewer(&closed, Some("reporter")));
        assert!(!reported_by_viewer(&closed, Some("admin")));
    }

    #[test]
    fn a_lost_acknowledgement_is_read_back_from_the_record() {
        let command = api::ResolveStaffReport {
            expected_version: 2,
            disposition: StaffReportDisposition::Dismissed,
            reason: "lý do".into(),
            related_decision_version: None,
        };
        let unchanged = detail("escalated", 2, vec![event(2, "escalated", "m")]);
        assert_eq!(
            reconcile(&unchanged, &command, Some("me")),
            Reconciled::NotWritten
        );
        let ours = detail(
            "dismissed",
            3,
            vec![event(2, "escalated", "m"), event(3, "dismissed", "me")],
        );
        assert_eq!(reconcile(&ours, &command, Some("me")), Reconciled::Ours);
        let other = detail(
            "dismissed",
            3,
            vec![event(2, "escalated", "m"), event(3, "dismissed", "admin-b")],
        );
        assert_eq!(reconcile(&other, &command, Some("me")), Reconciled::Other);
    }

    #[test]
    fn row_kind_pills_and_conflict_recovery_copy_follow_r2_rules() {
        let work = summary_of("content_work", "escalated", 2);
        assert_eq!(row_kind_pill(&work), ("warn", "Tác phẩm".to_string()));
        let comment = summary_of("content_comment", "escalated", 2);
        assert_eq!(
            row_kind_pill(&comment),
            ("mod-group", "Nhận xét".to_string())
        );

        let mut privacy = summary_of("account_privacy_tech", "open", 1);
        privacy.reason = "privacy".into();
        assert_eq!(
            row_kind_pill(&privacy),
            ("mod-group", "Quyền riêng tư".to_string())
        );

        let (title, body) = conflict_banner_copy(false, true);
        assert!(title.contains("kết luận khác"));
        assert!(body.contains("Có ghi chú nháp"));
        assert!(body.contains("Đọc lại báo cáo"));

        assert_eq!(
            draft_after_reconcile(Some("  Nháp chưa ghi  "), Some(&Reconciled::Other), false),
            Some("  Nháp chưa ghi  ".to_string())
        );
        assert_eq!(
            draft_after_reconcile(Some("  Nháp  "), Some(&Reconciled::Ours), false),
            None
        );
        assert_eq!(
            draft_after_reconcile(Some("  Nháp  "), Some(&Reconciled::NotWritten), true),
            None
        );
    }

    #[test]
    fn person_display_never_substitutes_uuid_or_bare_at() {
        let uuid = "0194b1a2-7c00-7abc-8def-11223344a001";
        let active = api::PersonRef {
            principal_id: uuid.into(),
            display_name: " Nguyễn An ".into(),
            handle: Some("nguyenan".into()),
            avatar: None,
            standing: "active".into(),
        };
        let shown = person_display(Some(&active), MissingPersonKind::Reporter);
        assert_eq!(shown.name, "Nguyễn An");
        assert_eq!(shown.handle.as_deref(), Some("@nguyenan"));
        assert_eq!(
            shown.member_href.as_deref(),
            Some("/members/0194b1a2-7c00-7abc-8def-11223344a001")
        );
        assert!(!shown.is_deleted);

        let no_handle = api::PersonRef {
            handle: Some("   ".into()),
            ..active.clone()
        };
        let shown_no_handle = person_display(Some(&no_handle), MissingPersonKind::Handler);
        assert_eq!(shown_no_handle.name, "Nguyễn An");
        assert_eq!(shown_no_handle.handle, None);
        assert!(shown_no_handle.member_href.is_some());

        let deleted = api::PersonRef {
            standing: "deleted".into(),
            ..active.clone()
        };
        let shown_deleted = person_display(Some(&deleted), MissingPersonKind::Handler);
        assert_eq!(shown_deleted.name, "Tài khoản đã xóa");
        assert_eq!(shown_deleted.handle, None);
        assert_eq!(shown_deleted.member_href, None);
        assert_eq!(shown_deleted.avatar, None);
        assert!(shown_deleted.is_deleted);

        let blank_name = api::PersonRef {
            display_name: "   ".into(),
            ..active
        };
        let shown_blank = person_display(Some(&blank_name), MissingPersonKind::WorkAuthor);
        assert_eq!(shown_blank.name, "Không rõ tác giả");
        assert_eq!(shown_blank.member_href, None);
        assert!(!shown_blank.name.contains(uuid));

        for (kind, expected) in [
            (MissingPersonKind::Reporter, "Không rõ người gửi"),
            (MissingPersonKind::Handler, "Không rõ người xử lý"),
            (MissingPersonKind::WorkAuthor, "Không rõ tác giả"),
            (MissingPersonKind::CommentAuthor, "Không rõ người viết"),
        ] {
            let missing = person_display(None, kind);
            assert_eq!(missing.name, expected);
            assert_eq!(missing.member_href, None);
            assert_eq!(missing.handle, None);
        }

        assert_eq!(actor_display_name(None, Some(uuid)), "Không rõ người xử lý");
        assert_eq!(actor_display_name(None, None), "Hệ thống");
        assert_eq!(
            actor_display_name(Some(&deleted), Some(uuid)),
            "Tài khoản đã xóa"
        );
    }

    #[test]
    fn report_event_role_comes_only_from_moderator_grant() {
        let mut with_grant = event(2, "escalated", "mod-1");
        with_grant.moderator_grant_id = Some("grant-1".into());
        assert_eq!(
            report_event_role_label(&with_grant),
            Some("Kiểm duyệt viên")
        );

        let without_grant = event(3, "actioned", "adm-1");
        assert_eq!(report_event_role_label(&without_grant), None);

        let mut blank_grant = event(3, "actioned", "adm-1");
        blank_grant.moderator_grant_id = Some("   ".into());
        assert_eq!(report_event_role_label(&blank_grant), None);
    }

    #[test]
    fn filter_scope_note_only_shows_when_filtering_with_unloaded_pages() {
        assert!(show_filter_scope_note(StatusFilter::Open, true, 5));
        assert!(!show_filter_scope_note(StatusFilter::All, true, 5));
        assert!(!show_filter_scope_note(StatusFilter::Open, false, 5));
        assert!(!show_filter_scope_note(StatusFilter::Open, true, 0));
    }

    #[test]
    fn legacy_target_label_keeps_short_id_without_version_text() {
        let mut work = summary_of("content_work", "escalated", 2);
        work.work_id = Some("0194b1a2-7c00-7abc-8def-11223344a001".into());
        let work_lbl = target_label(&work);
        assert_eq!(work_lbl, "Tác phẩm …3344a001");
        assert!(!work_lbl.contains("quyết định đã thấy"));
        assert!(!work_lbl.contains("v2"));

        let mut comment = summary_of("content_comment", "escalated", 2);
        comment.comment_id = Some("0194b1a2-7c00-7abc-8def-11223344b002".into());
        let comment_lbl = target_label(&comment);
        assert_eq!(comment_lbl, "Nhận xét …3344b002");
        assert!(!comment_lbl.contains("phiên bản đã thấy"));
        assert!(!comment_lbl.contains("v2"));

        let mut feedback = summary_of("account_privacy_tech", "open", 1);
        feedback.work_id = None;
        feedback.comment_id = None;
        assert_eq!(target_label(&feedback), "");
    }

    #[test]
    fn public_work_href_only_allows_clean_internal_work_paths() {
        let work = Some("33333333-3333-4333-8333-333333333333");
        let path = "/w/33333333-3333-4333-8333-333333333333";
        assert!(public_work_href(work, Some(path)).is_some());
        assert_eq!(public_work_href(None, Some(path)), None);
        for suffix in [
            "/",
            "/%2e%2e",
            "/a/b",
            "/invalid?test",
            "/#part",
            "/a b",
            "/..",
        ] {
            assert_eq!(
                public_work_href(work, Some(&format!("{path}{suffix}"))),
                None
            );
        }
        assert_eq!(
            public_work_href(
                work,
                Some("/w/33333333-3333-4333-8333-333333333333/mua-thu")
            ),
            Some("https://vink.forum/w/33333333-3333-4333-8333-333333333333/mua-thu".into())
        );
        for invalid in [
            None,
            Some(""),
            Some("/w/"),
            Some("https://evil.test/w/1"),
            Some("//evil.test/w/1"),
            Some("/w/../members/1"),
            Some("/w/1?x=2"),
            Some("/w/1#frag"),
            Some("/w/1\\2"),
            Some("/w/1 2"),
            Some("/tac-pham/1"),
        ] {
            assert_eq!(public_work_href(work, invalid), None, "{invalid:?}");
        }
    }

    #[test]
    fn target_view_projects_work_comment_suppressed_and_legacy_reports() {
        let author = api::PersonRef {
            principal_id: "u-author".into(),
            display_name: "Nguyễn An".into(),
            handle: Some("nguyenan".into()),
            avatar: None,
            standing: "active".into(),
        };
        let commenter = api::PersonRef {
            principal_id: "u-commenter".into(),
            display_name: "Thanh Hà".into(),
            handle: Some("thanhha".into()),
            avatar: None,
            standing: "active".into(),
        };

        // Public work with current title mismatch
        let mut work = summary_of("content_work", "escalated", 2);
        work.work_id = Some("33333333-3333-4333-8333-333333333333".into());
        work.target = Some(api::ReportTarget {
            work_title: Some("Mưa trên phố cũ".into()),
            work_title_matches_reported_revision: Some(false),
            work_author: Some(author.clone()),
            comment_author: None,
            work_state: Some(api::WorkTargetState::NewerRevisionPublic),
            comment_state: None,
            work_public_path: Some(
                "/w/33333333-3333-4333-8333-333333333333/mua-tren-pho-cu".into(),
            ),
        });
        let wv = target_view(&work);
        assert_eq!(wv.primary_title, "Mưa trên phố cũ");
        assert!(wv.uses_reading_font);
        assert!(wv.current_title_only);
        assert_eq!(wv.work_author.as_ref().unwrap().name, "Nguyễn An");
        assert_eq!(wv.state_badge, Some(("info", "Đã có bản công khai mới")));
        assert_eq!(
            wv.public_work_url.as_deref(),
            Some("https://vink.forum/w/33333333-3333-4333-8333-333333333333/mua-tren-pho-cu")
        );
        assert_eq!(wv.legacy_target_label, None);
        for state in [
            None,
            Some(api::WorkTargetState::Unknown),
            Some(api::WorkTargetState::NotPublic),
        ] {
            work.target.as_mut().unwrap().work_state = state;
            let view = target_view(&work);
            assert!(view.state_badge.is_some());
            assert_eq!(view.public_work_url, None);
        }
        work.target.as_mut().unwrap().work_state =
            Some(api::WorkTargetState::ReportedRevisionWithdrawn);
        assert!(target_view(&work).public_work_url.is_some());

        // Work with withdrawn state vs reported public vs unknown
        for (state, expected) in [
            (api::WorkTargetState::ReportedRevisionPublic, None),
            (
                api::WorkTargetState::ReportedRevisionWithdrawn,
                Some(("warn", "Đã thu hồi bản bị báo cáo")),
            ),
            (
                api::WorkTargetState::NewerRevisionPublic,
                Some(("info", "Đã có bản công khai mới")),
            ),
            (
                api::WorkTargetState::NotPublic,
                Some(("neutral", "Không còn công khai")),
            ),
            (
                api::WorkTargetState::Unknown,
                Some(("neutral", "Chưa rõ trạng thái")),
            ),
        ] {
            assert_eq!(work_state_badge(Some(state), false), expected);
        }
        assert_eq!(
            work_state_badge(Some(api::WorkTargetState::NotPublic), true),
            None
        );

        // Untitled disclosed work with missing author
        work.target = Some(api::ReportTarget {
            work_title: Some("   ".into()),
            work_title_matches_reported_revision: Some(true),
            work_author: None,
            comment_author: None,
            work_state: Some(api::WorkTargetState::ReportedRevisionPublic),
            comment_state: None,
            work_public_path: Some("/w/33333333-3333-4333-8333-333333333333/bai".into()),
        });
        let untitled = target_view(&work);
        assert_eq!(untitled.primary_title, "Tác phẩm không có tiêu đề");
        assert!(!untitled.uses_reading_font);
        assert!(!untitled.current_title_only);
        assert_eq!(
            untitled.work_author.as_ref().unwrap().name,
            "Không rõ tác giả"
        );
        assert_eq!(untitled.state_badge, None);

        // Suppressed (MOD-15) work
        work.target = Some(api::ReportTarget {
            work_title: None,
            work_title_matches_reported_revision: None,
            work_author: None,
            comment_author: None,
            work_state: Some(api::WorkTargetState::NotPublic),
            comment_state: None,
            work_public_path: None,
        });
        let suppressed = target_view(&work);
        assert_eq!(suppressed.primary_title, "Tác phẩm không còn công khai");
        assert_eq!(suppressed.work_author, None);
        assert_eq!(suppressed.state_badge, None);
        assert_eq!(suppressed.public_work_url, None);

        // Comment states
        for (state, expected) in [
            (Some(api::CommentTargetState::Public), None),
            (
                Some(api::CommentTargetState::Hidden),
                Some(("warn", "Nhận xét đã bị ẩn")),
            ),
            (
                Some(api::CommentTargetState::RemovedByModeration),
                Some(("warn", "Nhận xét đã bị gỡ")),
            ),
            (
                Some(api::CommentTargetState::RemovedByAuthor),
                Some(("neutral", "Người viết đã tự gỡ")),
            ),
            (
                Some(api::CommentTargetState::PendingReview),
                Some(("info", "Nhận xét đang chờ duyệt")),
            ),
            (
                Some(api::CommentTargetState::Unknown),
                Some(("neutral", "Chưa rõ trạng thái nhận xét")),
            ),
            (None, Some(("neutral", "Chưa rõ trạng thái nhận xét"))),
        ] {
            assert_eq!(comment_state_badge(state, true), expected);
        }

        let mut comment = summary_of("content_comment", "escalated", 2);
        comment.target = Some(api::ReportTarget {
            work_title: Some("Một ngày tháng Ba".into()),
            work_title_matches_reported_revision: None,
            work_author: Some(author),
            comment_author: Some(commenter),
            work_state: None,
            comment_state: Some(api::CommentTargetState::Hidden),
            work_public_path: None,
        });
        let cv = target_view(&comment);
        assert_eq!(cv.primary_title, "Nhận xét trong “Một ngày tháng Ba”");
        assert!(cv.uses_reading_font);
        assert_eq!(cv.comment_author.as_ref().unwrap().name, "Thanh Hà");
        assert_eq!(cv.work_author.as_ref().unwrap().name, "Nguyễn An");
        assert_eq!(cv.state_badge, Some(("warn", "Nhận xét đã bị ẩn")));

        // Legacy App (`target: None`)
        let legacy_work = summary_of("content_work", "escalated", 2);
        let lv = target_view(&legacy_work);
        assert_eq!(lv.primary_title, "Báo cáo tác phẩm · Spam");
        assert_eq!(lv.legacy_target_label.as_deref(), Some("Tác phẩm w1"));
        assert!(!lv.uses_reading_font);

        // Account feedback
        let mut fb = summary_of("account_privacy_tech", "open", 1);
        fb.work_id = None;
        let fv = target_view(&fb);
        assert_eq!(fv.primary_title, "Phản hồi tài khoản · Spam");
        assert!(!fv.is_content);
        assert_eq!(fv.legacy_target_label, None);
    }
}
