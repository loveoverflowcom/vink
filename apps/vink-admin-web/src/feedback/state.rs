//! Pure rules for `/feedback`: lane tabs (CHOICE-01, A-16), labels that fall back to the raw
//! server value, in-page status filter, related-decision candidates for an escalated content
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

    /// What the inbox holds. Nobody is invited to write here, so never the pen.
    pub const fn empty_icon(self) -> IconName {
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

/// Status filter over the items already loaded in the current tab. The App has no status
/// parameter on either queue, so this never stands for the whole lane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatusFilter {
    #[default]
    All,
    Open,
    Actioned,
    Dismissed,
}

impl StatusFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Open, Self::Actioned, Self::Dismissed];

    pub const fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Open => "open",
            Self::Actioned => "actioned",
            Self::Dismissed => "dismissed",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "Mọi trạng thái",
            Self::Open => "Cần xử lý",
            Self::Actioned => "Đã xử lý",
            Self::Dismissed => "Đã bỏ qua",
        }
    }

    pub fn matches(self, status: &str) -> bool {
        match self {
            Self::All => true,
            Self::Open => is_open(status),
            Self::Actioned => status == "actioned",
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
        "dismissed" => "Bỏ qua".into(),
        other => format!("Kết luận “{other}”"),
    }
}

/// The object a content report points at, as a sentence (no reporter data).
pub fn target_label(report: &StaffReportSummary) -> String {
    use crate::identity::short_id;
    match (&report.comment_id, &report.work_id, report.observed_version) {
        (Some(comment), _, Some(v)) => {
            format!("Nhận xét {} · phiên bản đã thấy v{v}", short_id(comment))
        }
        (Some(comment), _, None) => format!("Nhận xét {}", short_id(comment)),
        (None, Some(work), Some(v)) => {
            format!("Tác phẩm {} · quyết định đã thấy v{v}", short_id(work))
        }
        (None, Some(work), None) => format!("Tác phẩm {}", short_id(work)),
        (None, None, _) => "Không gắn đối tượng nội dung".into(),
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

/// Decisions recorded after the version the reporter saw that the App can link to an
/// `actioned` content report: a public withdrawal from a work case on the reported revision,
/// or a hide/remove decision on the reported comment. The App checks again at commit
/// (`report_decision_mismatch`); this list only spares the Admin from copying numbers.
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
                    action_label: if event.action == "hide" {
                        "Đã ẩn nhận xét"
                    } else {
                        "Đã gỡ nhận xét"
                    },
                    actor: event.actor.clone(),
                    actor_id: event.actor_id.clone(),
                    actor_role: event
                        .actor_role
                        .clone()
                        .or_else(|| inferred_role_key(event.provenance_kind.as_deref()).map(str::to_owned)),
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
                    && event.revision_id.is_some()
                    && event.revision_id == report.revision_id
            })
            .filter_map(|event| {
                let version = event.decision_version?;
                (version > observed).then(|| DecisionCandidate {
                    version,
                    action_label: "Đã thu hồi bản bị báo cáo",
                    actor: event.actor.clone(),
                    actor_id: event.actor_id.clone(),
                    actor_role: event
                        .actor_role
                        .clone()
                        .or_else(|| inferred_role_key(event.provenance_kind.as_deref()).map(str::to_owned)),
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

/// Actor display name, falling back to a shortened ID or “Hệ thống” when absent.
pub fn actor_display_name(actor: Option<&api::PersonRef>, actor_id: Option<&str>) -> String {
    if let Some(name) = actor
        .map(|person| person.display_name.trim())
        .filter(|name| !name.is_empty())
    {
        return name.to_owned();
    }
    actor_id
        .map(crate::identity::short_id)
        .unwrap_or_else(|| "Hệ thống".into())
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
        "dismissed" => "Đã bỏ qua".into(),
        other => disposition_label(other),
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
    let time = vink_intl::utc_instant(&item.occurred_at)
        .map(vink_intl::utc_label)
        .unwrap_or_else(|| item.occurred_at.clone());
    match role_prefix {
        Some(role) => format!("{} · {name} · {role} · {time}", item.action_label),
        None => format!("{} · {name} · {time}", item.action_label),
    }
}

/// Validates a `?from=` return path so moderation pages only ever link back to an escalated
/// report inside Vink Admin (CHOICE-01).
pub fn valid_report_return_path(raw: &str) -> Option<String> {
    let rest = raw.strip_prefix('/')?;
    let mut parts = rest.split('/');
    let ("feedback", "escalated", id, None) = (parts.next()?, parts.next()?, parts.next()?, parts.next()) else {
        return None;
    };
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    Some(raw.to_owned())
}

/// Appends a validated `?from=` parameter to a moderation route path.
pub fn with_report_return(target_path: &str, return_path: Option<&str>) -> String {
    match return_path.and_then(valid_report_return_path) {
        Some(from) => format!("{target_path}?from={}", api::encode_query_component(&from)),
        None => target_path.to_owned(),
    }
}

/// Extracts the report ID from a validated `/feedback/escalated/<id>` return path.
pub fn report_id_from_return_path(valid_path: &str) -> Option<&str> {
    let rest = valid_path.strip_prefix('/')?;
    let mut parts = rest.split('/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some("feedback"), Some("escalated"), Some(id), None) if !id.is_empty() => Some(id),
        _ => None,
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
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// The inbox summary line for the active tab.
pub fn summary<T>(
    tab: InboxTab,
    queue: &QueueTabState<T>,
    visible: usize,
    filter: StatusFilter,
) -> String {
    let noun = tab.noun();
    match (queue.reading(), queue.loaded(), queue.items.len()) {
        (true, false, _) => format!("Đang tải hộp {noun}…"),
        (true, true, n) => format!("Đang tải thêm · đã tải {n} {noun}"),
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
                reporter_id: "reporter".into(),
                reporter: None,
                reporter_email: None,
                reporter_email_status: None,
                details: None,
                history,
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
    fn status_filter_only_describes_loaded_items() {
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
        let text = summary(InboxTab::Escalated, &queue, 2, StatusFilter::Open);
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
        let mut no_case = withdrawn.clone();
        no_case.case_id = None;
        no_case.decision_version = Some(6);
        let history = ModerationHistory {
            work_id: "w1".into(),
            comment_id: None,
            events: vec![withdrawn, before_seen, other_revision, no_case],
        };
        let list = decision_candidates(&report, &history);
        assert_eq!(list.len(), 1);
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
        assert!(
            self_label.contains("Bạn · Quản trị viên"),
            "{self_label}"
        );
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
            Some("Nháp chưa ghi".to_string())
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
}
