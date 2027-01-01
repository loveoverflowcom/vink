//! The Staff client: same-origin requests to the App's Staff entrance, and nothing else.
//!
//! Every request is same-origin (the browser sends the host-only `__Host-vink_staff_session`
//! cookie itself and the App checks `Origin`), `no-store`, bounded by the auth package's
//! deadline and limited to `/api/v1/staff/`. Secrets live only in the request body that consumes
//! them. The App decides every refusal; this module only names it for the person.

use prost::Message;
use serde::Serialize;

pub mod analytics;
pub(crate) mod proto;
use serde::de::DeserializeOwned;

/// Every path this app may call starts here (the App mounts Staff only on this host).
pub const STAFF_PREFIX: &str = "/api/v1/staff/";
pub const SESSION: &str = "/api/v1/staff/auth/session";
pub const LOGIN: &str = "/api/v1/staff/auth/login";
pub const SECOND_FACTOR: &str = "/api/v1/staff/auth/sign-in/complete";
pub const AUTOMATION: &str = "/api/v1/staff/moderation/automation";
pub const SYSTEM_AUDIT: &str = "/api/v1/staff/system/audit";
pub const SYSTEM_STATUS: &str = "/api/v1/staff/system/status";
pub const ANALYTICS_OVERVIEW: &str = "/api/v1/staff/analytics/overview";
pub const MEMBERS: &str = "/api/v1/staff/members";
pub const GROUPS: &str = "/api/v1/staff/moderation/groups";
pub const ADMIN_SEATS: &str = "/api/v1/staff/admin-seats";
pub const MODERATION_WORKS_PAGE: &str = "/api/v1/staff/moderation/works/queue/page";
pub const MODERATION_WORK_CASES: &str = "/api/v1/staff/moderation/works/cases";
pub const MODERATION_WORKS: &str = "/api/v1/staff/moderation/works";
pub const MODERATION_HISTORY_WORKS: &str = "/api/v1/staff/moderation/history/works";
pub const MODERATION_HISTORY_COMMENTS: &str = "/api/v1/staff/moderation/history/comments";
pub const MODERATION_APPEALS_PAGE: &str = "/api/v1/staff/moderation/appeals/page";
pub const MODERATION_APPEALS: &str = "/api/v1/staff/moderation/appeals";
pub const MODERATION_COMMENTS: &str = "/api/v1/staff/moderation/comments";
pub const STAFF_FEEDBACK: &str = "/api/v1/staff/feedback";
pub const STAFF_ESCALATED_REPORTS: &str = "/api/v1/staff/moderation/reports";

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Automation {
    pub mode: String,
    pub version: i64,
    pub work_review_policy: Option<WorkReviewPolicy>,
    pub evaluator_readiness: Option<EvaluatorReadiness>,
    pub work_routing: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkReviewPolicy {
    Ai,
    Human,
    Hybrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
pub enum EvaluatorReadiness {
    #[serde(rename = "not_configured")]
    NotConfigured,
    #[serde(rename = "mock_#536")]
    Mock536,
    #[serde(rename = "openai_moderation_unqualified")]
    OpenAiUnqualified,
    #[serde(rename = "qualified_#182")]
    Qualified182,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct AutomationPolicyChange {
    pub work_review_policy: WorkReviewPolicy,
    pub expected_version: i64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct SystemAuditPage {
    pub items: Vec<SystemAuditEvent>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct SystemAuditEvent {
    pub occurred_at: String,
    pub actor_id: Option<String>,
    pub action_kind: String,
    pub target_type: String,
    pub target_id: Option<String>,
    pub related_id: Option<String>,
    pub result: Option<String>,
    #[serde(default)]
    pub actor: Option<PersonRef>,
    /// The role the source row recorded; absent when it did not. Never the current role.
    #[serde(default)]
    pub actor_role: Option<String>,
    #[serde(default)]
    pub target_person: Option<PersonRef>,
}

/// An avatar from Vink's own catalog, served by this host.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct AvatarRef {
    pub url_128: String,
    pub url_256: String,
}

impl AvatarRef {
    /// The avatar's path in the packaged catalogue; `None` for any address outside it.
    pub fn catalogue_path(&self) -> Option<&str> {
        let (hash, file) = self.url_128.strip_prefix("/_h/")?.split_once("/avatars/")?;
        let plain = |s: &str| !s.is_empty() && !s.contains(['/', '\\', '?', '#']);
        (plain(hash) && plain(file)).then_some(self.url_128.as_str())
    }
}

/// Someone named in the audit, as they are known now.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct PersonRef {
    pub principal_id: String,
    pub display_name: String,
    #[serde(default)]
    pub handle: Option<String>,
    #[serde(default)]
    pub avatar: Option<AvatarRef>,
    pub standing: String,
}

impl From<Member> for PersonRef {
    fn from(member: Member) -> Self {
        Self {
            principal_id: member.principal_id,
            display_name: member.display_name,
            handle: member.handle,
            avatar: member.avatar,
            standing: member.standing,
        }
    }
}

/// Publication state of a reported work target as projected by the Staff API (#1460 / MOD-15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkTargetState {
    ReportedRevisionPublic,
    ReportedRevisionWithdrawn,
    NewerRevisionPublic,
    NotPublic,
    #[serde(other)]
    Unknown,
}

impl WorkTargetState {
    pub fn from_proto(raw: Option<i32>) -> Option<Self> {
        use proto::reports::WorkTargetState as Pb;
        raw.map(|v| match Pb::try_from(v).ok() {
            Some(Pb::ReportedRevisionPublic) => Self::ReportedRevisionPublic,
            Some(Pb::ReportedRevisionWithdrawn) => Self::ReportedRevisionWithdrawn,
            Some(Pb::NewerRevisionPublic) => Self::NewerRevisionPublic,
            Some(Pb::NotPublic) => Self::NotPublic,
            Some(Pb::Unspecified) | None => Self::Unknown,
        })
    }
}

/// Moderation state of a reported comment target as projected by the Staff API (#1460 / MOD-15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentTargetState {
    Public,
    Hidden,
    RemovedByModeration,
    RemovedByAuthor,
    PendingReview,
    #[serde(other)]
    Unknown,
}

impl CommentTargetState {
    pub fn from_proto(raw: Option<i32>) -> Option<Self> {
        use proto::reports::CommentTargetState as Pb;
        raw.map(|v| match Pb::try_from(v).ok() {
            Some(Pb::Public) => Self::Public,
            Some(Pb::Hidden) => Self::Hidden,
            Some(Pb::RemovedByModeration) => Self::RemovedByModeration,
            Some(Pb::RemovedByAuthor) => Self::RemovedByAuthor,
            Some(Pb::PendingReview) => Self::PendingReview,
            Some(Pb::Unknown) | Some(Pb::Unspecified) | None => Self::Unknown,
        })
    }
}

/// Disclosed target summary for Staff content reports only (#1460 / MOD-15).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ReportTarget {
    #[serde(default)]
    pub work_title: Option<String>,
    #[serde(default)]
    pub work_title_matches_reported_revision: Option<bool>,
    #[serde(default)]
    pub work_author: Option<PersonRef>,
    #[serde(default)]
    pub comment_author: Option<PersonRef>,
    #[serde(default)]
    pub work_state: Option<WorkTargetState>,
    #[serde(default)]
    pub comment_state: Option<CommentTargetState>,
    #[serde(default)]
    pub work_public_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct StaffReportSummary {
    pub report_id: String,
    pub kind: String,
    pub work_id: Option<String>,
    pub revision_id: Option<String>,
    pub comment_id: Option<String>,
    pub observed_version: Option<i64>,
    pub reason: String,
    pub status: String,
    pub version: i64,
    pub created_at: String,
    #[serde(default)]
    pub target: Option<ReportTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct StaffReportQueue {
    #[serde(default)]
    pub supports_status_filter: bool,
    pub items: Vec<StaffReportSummary>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct StaffReportDetail {
    #[serde(flatten)]
    pub report: StaffReportSummary,
    pub staff: StaffReportData,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct EligibleDecision {
    pub decision_version: i64,
    pub action: String,
    #[serde(default)]
    pub actor_id: Option<String>,
    #[serde(default)]
    pub actor: Option<PersonRef>,
    #[serde(default)]
    pub actor_role: Option<String>,
    pub occurred_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ReportResolutionOptions {
    #[serde(default)]
    pub allowed_dispositions: Vec<StaffReportDisposition>,
    #[serde(default)]
    pub eligible_decisions: Vec<EligibleDecision>,
}

#[derive(Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ReportAuthorEmail {
    pub address: Option<String>,
    pub status: MemberEmailStatus,
    pub is_bot: bool,
}

impl From<proto::reports::staff_report_data::AuthorEmail> for ReportAuthorEmail {
    fn from(value: proto::reports::staff_report_data::AuthorEmail) -> Self {
        Self {
            address: value.address,
            status: MemberEmailStatus::from_proto(Some(value.status))
                .unwrap_or(MemberEmailStatus::Unknown),
            is_bot: value.is_bot,
        }
    }
}

#[derive(Clone, PartialEq, Eq, serde::Deserialize)]
pub struct StaffReportData {
    pub work_author_email: Option<ReportAuthorEmail>,
    pub comment_author_email: Option<ReportAuthorEmail>,
    pub new_revision_published_at: Option<String>,
    pub reporter_id: String,
    #[serde(default)]
    pub reporter: Option<PersonRef>,
    #[serde(default)]
    pub reporter_email: Option<String>,
    #[serde(default)]
    pub reporter_email_status: Option<MemberEmailStatus>,
    pub details: Option<String>,
    pub history: Vec<StaffReportEvent>,
    #[serde(default)]
    pub resolution_options: Option<ReportResolutionOptions>,
}

impl std::fmt::Debug for StaffReportData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StaffReportData")
            .field("reporter_email_status", &self.reporter_email_status)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct StaffReportEvent {
    pub version: i64,
    pub disposition: String,
    pub actor_id: String,
    #[serde(default)]
    pub actor: Option<PersonRef>,
    pub moderator_grant_id: Option<String>,
    pub reason: String,
    pub related_decision_version: Option<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StaffReportDisposition {
    Dismissed,
    Actioned,
    ContentChanged,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, Serialize)]
pub struct ResolveStaffReport {
    pub expected_version: i64,
    pub disposition: StaffReportDisposition,
    pub reason: String,
    pub related_decision_version: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct StaffReportResolution {
    pub report_id: String,
    pub status: String,
    pub version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct SystemStatus {
    pub automation: Automation,
    pub outbox_dead_count: i64,
    pub staff: StaffConfigPosture,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct StaffConfigPosture {
    pub sign_in_enabled: bool,
    pub reauthentication_window_seconds: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct MemberPage {
    pub items: Vec<Member>,
    pub next_cursor: Option<String>,
}
/// Declared account kind (`principals.kind`). `None` means absent/undeclared (older App);
/// unknown strings decode as [`Self::Unknown`], never as a confirmed member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    Member,
    Bot,
    #[serde(other)]
    Unknown,
}

impl AccountKind {
    pub fn from_wire(raw: Option<&str>) -> Option<Self> {
        raw.map(|value| match value {
            "member" => Self::Member,
            "bot" => Self::Bot,
            _ => Self::Unknown,
        })
    }
}

/// Resolution state of a member's verified email fetched on demand from Identity (Staff Admin only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberEmailStatus {
    Verified,
    Absent,
    Deleted,
    Unavailable,
    #[serde(other)]
    Unknown,
}

impl MemberEmailStatus {
    pub fn from_proto(raw: Option<i32>) -> Option<Self> {
        use proto::moderation::MemberEmailStatus as Pb;
        raw.map(|v| match Pb::try_from(v).ok() {
            Some(Pb::Unspecified) | None => Self::Unknown,
            Some(Pb::Verified) => Self::Verified,
            Some(Pb::Absent) => Self::Absent,
            Some(Pb::Deleted) => Self::Deleted,
            Some(Pb::Unavailable) => Self::Unavailable,
        })
    }
}

#[derive(Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Member {
    pub principal_id: String,
    #[serde(default)]
    pub account_kind: Option<AccountKind>,
    pub display_name: String,
    pub handle: Option<String>,
    #[serde(default)]
    pub avatar: Option<AvatarRef>,
    pub standing: String,
    pub admin_seat: bool,
    pub is_moderator: bool,
    pub appointment_id: Option<String>,
    pub appointment_expires_at: Option<String>,
    pub grant_ids: Vec<String>,
    pub group_ids: Vec<String>,
    #[serde(default)]
    pub verified_email: Option<String>,
    #[serde(default)]
    pub email_status: Option<MemberEmailStatus>,
}

impl std::fmt::Debug for Member {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Member")
            .field("email_status", &self.email_status)
            .finish_non_exhaustive()
    }
}

impl Member {
    /// Only a declared bot. An absent or unknown kind is neither a bot nor a confirmed member:
    /// the page stays as it is and the App decides.
    pub fn is_bot(&self) -> bool {
        self.account_kind == Some(AccountKind::Bot)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ModerationGroup {
    pub group_id: String,
    pub name: String,
    pub members: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct AdminSeat {
    pub principal_id: String,
    pub display_name: String,
    pub created_at: String,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ModeratorAppointment {
    pub grant_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ChallengeSent {
    pub expires_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppointmentTermRequest {
    pub reason: String,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReasonRequest {
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SeatAddRequest {
    pub principal_id: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SeatRemoveRequest {
    pub reason: String,
    pub confirm_last_seat_revocation: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct LastSeatReauthRequest<'a> {
    pub password: &'a str,
}

pub const AUTOMATION_MODE: &str = "/api/v1/staff/moderation/automation/mode";

/// Why a Staff request did not succeed, as the person needs to tell the cases apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// `401`: no valid Staff session (expired, revoked, another purpose). Sign in again.
    Unauthenticated,
    /// `401 invalid_credentials` of the password step.
    InvalidCredentials,
    /// `403 staff_ineligible`: the account may not administer now.
    Ineligible,
    /// `403 reauthentication_required`: sign in again (both factors), then repeat.
    Reauthenticate,
    /// `403 account_disabled`.
    AccountDisabled,
    /// `403 moderator_recused` / `recused`: cannot act on own work or own comment (MOD-12).
    Recused,
    /// `403 not_claimant`: only the current case claimant may release, escalate, or conclude.
    NotClaimant,
    /// `403 escalated_to_admin`: case is escalated; use Admin takeover instead of claim.
    EscalatedToAdmin,
    /// `403` / `409 appeal_open`: revision has an open appeal; conclude the appeal instead.
    AppealOpen,
    /// Any other `403`.
    Forbidden,
    /// `404`: resource not found or already revoked.
    NotFound,
    /// `409 challenge_closed`: the code expired, was used or ran out of attempts.
    ChallengeClosed,
    /// The last seat requires explicit confirmation and its own second factor.
    LastSeatConfirmationRequired,
    /// `409 duplicate_grant`: an active Moderator appointment already exists.
    DuplicateGrant,
    /// `409 appointment_not_renewable`: no active Moderator appointment to renew.
    AppointmentNotRenewable,
    /// `409 already_seated`: principal already holds an Admin seat.
    AlreadySeated,
    /// `409 not_last_seat`: the target is not the sole Admin seat holder.
    NotLastSeat,
    /// `409 bot_role_forbidden`: a bot never holds a moderation role; nothing was written.
    BotRoleForbidden,
    /// `409 comment_removed`: comment was removed by its author (OP-03 A blocks restore).
    CommentRemoved,
    /// `409 author_suspended`: the approval is on hold, the case has not moved.
    AuthorSuspended,
    /// `409 case_closed`: the moderation case was already concluded or closed.
    CaseClosed,
    /// `409 already_claimed`: another reviewer claimed the case first.
    AlreadyClaimed,
    /// `409 appeal_closed`: the appeal was already concluded or auto-closed.
    AppealClosed,
    /// `409 report_closed`: the report was already resolved.
    ReportClosed,
    /// `409 report_decision_mismatch`: the related decision is not a recorded action on the
    /// reported object after the version the reporter saw. The reviewer may pick another one.
    ReportDecisionMismatch,
    /// `409 report_content_changed_ineligible`: content is still public, comment is pending
    /// review, or an eligible moderation withdrawal/hide/remove decision already exists.
    ReportContentChangedIneligible,
    /// `409` on a versioned write: someone changed it first.
    Conflict,
    /// `422 code_rejected`: wrong code; the same challenge accepts another attempt.
    CodeRejected,
    /// `422` on an input field.
    Invalid,
    /// `429`.
    RateLimited {
        retry_after_seconds: Option<u32>,
    },
    /// `501 authority_not_configured`: new Staff sessions are not open on this deployment.
    NotOpen,
    /// `503`: Identity or the App cannot decide now. Never "signed out".
    Unavailable,
    /// No answer: a write may or may not have been applied; read again before retrying.
    Network,
    Unexpected {
        status: u16,
    },
}

impl Failure {
    /// Classifies a non-success answer from its status and error `code`. Server text is
    /// never kept.
    pub fn from_response(status: u16, code: Option<&str>, retry_after: Option<&str>) -> Self {
        match (status, code) {
            (401, Some("invalid_credentials")) => Self::InvalidCredentials,
            (401, _) => Self::Unauthenticated,
            (403, Some("staff_ineligible")) => Self::Ineligible,
            (403, Some("reauthentication_required")) => Self::Reauthenticate,
            (403, Some("account_disabled")) => Self::AccountDisabled,
            (403, Some("moderator_recused" | "recused")) => Self::Recused,
            (403, Some("not_claimant")) => Self::NotClaimant,
            (403, Some("escalated_to_admin")) => Self::EscalatedToAdmin,
            (403 | 409, Some("appeal_open")) => Self::AppealOpen,
            (403, _) => Self::Forbidden,
            (404, _) => Self::NotFound,
            (409, Some("challenge_closed")) => Self::ChallengeClosed,
            (409, Some("last_seat_confirmation_required")) => Self::LastSeatConfirmationRequired,
            (409, Some("duplicate_grant")) => Self::DuplicateGrant,
            (409, Some("appointment_not_renewable")) => Self::AppointmentNotRenewable,
            (409, Some("already_seated")) => Self::AlreadySeated,
            (409, Some("not_last_seat")) => Self::NotLastSeat,
            (409, Some("bot_role_forbidden")) => Self::BotRoleForbidden,
            (409, Some("comment_removed")) => Self::CommentRemoved,
            (409, Some("author_suspended")) => Self::AuthorSuspended,
            (409, Some("case_closed")) => Self::CaseClosed,
            (409, Some("already_claimed")) => Self::AlreadyClaimed,
            (409, Some("appeal_closed")) => Self::AppealClosed,
            (409, Some("report_closed")) => Self::ReportClosed,
            (409, Some("report_decision_mismatch")) => Self::ReportDecisionMismatch,
            (409, Some("report_content_changed_ineligible")) => {
                Self::ReportContentChangedIneligible
            }
            (409, _) => Self::Conflict,
            (422, Some("code_rejected" | "invalid_code")) => Self::CodeRejected,
            (422, _) => Self::Invalid,
            (429, _) => Self::RateLimited {
                retry_after_seconds: retry_after.and_then(vink_web_auth::retry_after_seconds),
            },
            (501, Some("authority_not_configured")) => Self::NotOpen,
            (503, _) => Self::Unavailable,
            (status, _) => Self::Unexpected { status },
        }
    }

    /// Whether the session itself may have ended, so the shell must read it again.
    pub fn ends_session(&self) -> bool {
        matches!(self, Self::Unauthenticated | Self::Ineligible)
    }

    /// A lost acknowledgement, unreadable success, or upstream failure can follow a commit.
    pub(crate) fn write_outcome_uncertain(&self) -> bool {
        matches!(self, Self::Network | Self::Unavailable | Self::Unexpected { status: 200..=299 | 500..=599 })
    }

    /// Whether the failure indicates concurrent state change or missing target.
    pub fn is_state_conflict(&self) -> bool {
        matches!(
            self,
            Self::NotFound
                | Self::LastSeatConfirmationRequired
                | Self::DuplicateGrant
                | Self::AppointmentNotRenewable
                | Self::AlreadySeated
                | Self::NotLastSeat
                | Self::CommentRemoved
                | Self::CaseClosed
                | Self::AlreadyClaimed
                | Self::AppealClosed
                | Self::AppealOpen
                | Self::ReportClosed
                | Self::ReportDecisionMismatch
                | Self::ReportContentChangedIneligible
                | Self::Conflict
        )
    }

    /// Whether a moderation detail view must lock decisions and ask the reviewer to reload first.
    pub fn is_stale_lock(&self) -> bool {
        matches!(
            self,
            Self::Conflict
                | Self::CaseClosed
                | Self::AlreadyClaimed
                | Self::AppealClosed
                | Self::AppealOpen
                | Self::CommentRemoved
                | Self::ReportClosed
                | Self::NotFound
        )
    }

    /// Copy for the two-step Staff entrance and its generic reauthentication dialog.
    pub fn sign_in_message(&self) -> String {
        match self {
            Self::InvalidCredentials => "Email hoặc mật khẩu không đúng.".into(),
            Self::CodeRejected => "Mã không đúng".into(),
            _ => self.message(),
        }
    }

    /// Vietnamese copy for the person. Recovery stays with the caller.
    pub fn message(&self) -> String {
        match self {
            Self::Unauthenticated => "Phiên quản trị đã kết thúc. Hãy đăng nhập lại.".into(),
            Self::InvalidCredentials => "Mật khẩu chưa đúng.".into(),
            Self::Ineligible => "Tài khoản này không có quyền quản trị Vink.".into(),
            Self::Reauthenticate => {
                "Thao tác này cần xác thực lại. Nhập mật khẩu và mã email để tiếp tục.".into()
            }
            Self::AccountDisabled => "Tài khoản này đã bị vô hiệu hóa.".into(),
            Self::Recused => {
                "Bạn phải tự né đối tượng này (MOD-12): không thể xem hoặc quyết định trên tác phẩm hay nhận xét của chính mình."
                    .into()
            }
            Self::NotClaimant => {
                "Chỉ người đang giữ ca mới có thể thực hiện thao tác này. Hãy đọc lại ca hoặc dùng Tiếp quản."
                    .into()
            }
            Self::EscalatedToAdmin => {
                "Ca này đã được chuyển cấp Admin. Hãy đọc lại và dùng Tiếp quản ca."
                    .into()
            }
            Self::AppealOpen => {
                "Phiên bản này đang có phản đối mở. Hãy kết luận ở màn Phản đối thay vì sửa sai trực tiếp."
                    .into()
            }
            Self::Forbidden => "Bạn không có quyền thực hiện thao tác này.".into(),
            Self::NotFound => "Không tìm thấy đối tượng hoặc quyền đã được thu hồi trước đó.".into(),
            Self::ChallengeClosed => {
                "Mã đã hết hạn hoặc đã được dùng. Nhập lại mật khẩu để nhận mã mới.".into()
            }
            Self::LastSeatConfirmationRequired => "Đây là ghế Admin cuối cùng. Thu hồi ghế sẽ đóng cửa quản trị cho đến khi operator khôi phục bằng CLI.".into(),
            Self::DuplicateGrant => "Thành viên này đã có bổ nhiệm Moderator đang hiệu lực.".into(),
            Self::AppointmentNotRenewable => {
                "Thành viên này hiện không có bổ nhiệm Moderator để gia hạn.".into()
            }
            Self::AlreadySeated => "Thành viên này đã giữ ghế Admin.".into(),
            Self::NotLastSeat => {
                "Danh sách ghế Admin đã thay đổi; đây không còn là ghế Admin cuối cùng của chính bạn."
                    .into()
            }
            Self::BotRoleForbidden => crate::ask::BOT_HOLDS_NO_ROLE.into(),
            Self::CommentRemoved => {
                "Nhận xét này đã bị tác giả tự gỡ. Theo OP-03 A, Admin không khôi phục nhận xét do tác giả tự gỡ."
                    .into()
            }
            Self::AuthorSuspended => {
                "Tài khoản bot đang bị đình chỉ. Bạn có thể duyệt lại khi tài khoản được mở.".into()
            }
            Self::CaseClosed => {
                "Ca kiểm duyệt này đã được kết luận hoặc đóng trước đó. Hãy đọc lại dữ liệu mới nhất."
                    .into()
            }
            Self::AlreadyClaimed => {
                "Người kiểm duyệt khác vừa nhận ca này. Hãy đọc lại để xem trạng thái mới."
                    .into()
            }
            Self::AppealClosed => {
                "Phản đối này đã được kết luận hoặc tự đóng trước đó. Hãy đọc lại lịch sử tác phẩm."
                    .into()
            }
            Self::ReportClosed => {
                "Hồ sơ này đã được xử lý trước đó. Hãy đọc lại để xem kết luận đã ghi.".into()
            }
            Self::ReportDecisionMismatch => {
                "Phiên bản quyết định không khớp một quyết định gỡ/ẩn đã ghi trên đối tượng sau thời điểm báo cáo. Hãy đối chiếu lại lịch sử rồi chọn đúng quyết định."
                    .into()
            }
            Self::ReportContentChangedIneligible => {
                "Không thể đóng theo “Nội dung đã thay đổi”: bản bị báo cáo vẫn công khai, nhận xét đang chờ duyệt lại, hoặc đã có quyết định kiểm duyệt đủ điều kiện “Đã xử lý”. Hãy đọc lại báo cáo."
                    .into()
            }
            Self::Conflict => {
                "Dữ liệu vừa thay đổi. Hãy đọc lại trạng thái trước khi xác nhận.".into()
            }
            Self::CodeRejected => "Mã không đúng. Kiểm tra email rồi nhập lại.".into(),
            Self::Invalid => "Thông tin chưa hợp lệ. Kiểm tra lại rồi thử tiếp.".into(),
            Self::RateLimited {
                retry_after_seconds: Some(seconds),
            } => format!("Bạn đã thử quá nhiều lần. Thử lại sau {seconds} giây."),
            Self::RateLimited { .. } => "Bạn đã thử quá nhiều lần. Thử lại sau ít phút.".into(),
            Self::NotOpen => "Đăng nhập Vink Admin chưa được mở trên máy chủ này.".into(),
            Self::Unavailable => "Máy chủ chưa thể xác minh lúc này. Thử lại sau ít phút.".into(),
            Self::Network => "Không kết nối được máy chủ. Kiểm tra mạng rồi thử lại.".into(),
            Self::Unexpected { .. } => "Có lỗi không mong muốn. Thử lại sau.".into(),
        }
    }
}

/// An empty success body (`204`) decodes as JSON `null`, so `()` is a lawful answer.
fn decode_success<T: DeserializeOwned>(text: &str) -> Option<T> {
    if text.trim().is_empty() {
        serde_json::from_value(serde_json::Value::Null).ok()
    } else {
        serde_json::from_str(text).ok()
    }
}

fn error_code(text: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()?
        .get("error")?
        .get("code")?
        .as_str()
        .map(str::to_owned)
}

impl proto::Decode for Automation {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        Automation::from_proto(proto::moderation::AutomationState::decode(bytes).ok()?)
    }
}

impl Automation {
    fn from_proto(value: proto::moderation::AutomationState) -> Option<Self> {
        Some(Self {
            mode: value.mode,
            version: value.version,
            work_review_policy: Some(match value.work_review_policy.as_str() {
                "ai" => WorkReviewPolicy::Ai,
                "human" => WorkReviewPolicy::Human,
                "hybrid" => WorkReviewPolicy::Hybrid,
                _ => return None,
            }),
            evaluator_readiness: Some(match value.evaluator_readiness.as_str() {
                "not_configured" => EvaluatorReadiness::NotConfigured,
                "mock_#536" => EvaluatorReadiness::Mock536,
                "openai_moderation_unqualified" => EvaluatorReadiness::OpenAiUnqualified,
                "qualified_#182" => EvaluatorReadiness::Qualified182,
                _ => return None,
            }),
            work_routing: Some(value.work_routing),
        })
    }
}

impl proto::Decode for SystemStatus {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::moderation::SystemStatus::decode(bytes).ok()?;
        let staff = value.staff?;
        Some(Self {
            automation: Automation::from_proto(value.automation?)?,
            outbox_dead_count: value.outbox_dead_count,
            staff: StaffConfigPosture {
                sign_in_enabled: staff.sign_in_enabled,
                reauthentication_window_seconds: staff.reauthentication_window_seconds,
            },
        })
    }
}

impl From<proto::shared::common::v1::AvatarRef> for AvatarRef {
    fn from(value: proto::shared::common::v1::AvatarRef) -> Self {
        Self {
            url_128: value.url_128,
            url_256: value.url_256,
        }
    }
}

impl From<proto::moderation::StaffPersonRef> for PersonRef {
    fn from(value: proto::moderation::StaffPersonRef) -> Self {
        Self {
            principal_id: value.principal_id,
            display_name: value.display_name,
            handle: value.handle,
            avatar: value.avatar.map(AvatarRef::from),
            standing: value.standing,
        }
    }
}

impl proto::Decode for SystemAuditPage {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::moderation::AuditPage::decode(bytes).ok()?;
        Some(Self {
            items: value
                .items
                .into_iter()
                .map(|event| SystemAuditEvent {
                    occurred_at: event.occurred_at,
                    actor_id: event.actor_id,
                    action_kind: event.action_kind,
                    target_type: event.target_type,
                    target_id: event.target_id,
                    related_id: event.related_id,
                    result: event.result,
                    actor: event.actor.map(PersonRef::from),
                    actor_role: event.actor_role,
                    target_person: event.target_person.map(PersonRef::from),
                })
                .collect(),
            next_cursor: value.next_cursor,
        })
    }
}

pub async fn read_automation() -> Result<Automation, Failure> {
    request_typed::<(), _>(&proto::operations::STAFF_MODERATION_AUTOMATION, None).await
}

pub async fn read_system_status() -> Result<SystemStatus, Failure> {
    request_typed::<(), _>(&proto::operations::STAFF_MODERATION_SYSTEM_STATUS, None).await
}

/// `query` is the encoded filter and cursor (`system::state::AuditQuery::path_query`).
pub async fn list_system_audit(query: &str) -> Result<SystemAuditPage, Failure> {
    let path = format!("{SYSTEM_AUDIT}{query}");
    request_typed_path::<(), _>(
        &proto::operations::STAFF_MODERATION_SYSTEM_AUDIT,
        &path,
        None,
    )
    .await
}

/// A migrated operation uses its generated metadata and selects the codec before transmission.
pub(crate) async fn request_typed<B: proto::Encode, T: proto::Decode>(
    operation: &proto::operations::OperationMeta,
    body: Option<&B>,
) -> Result<T, Failure> {
    request_typed_path(operation, operation.path_template, body).await
}

/// Like [`request_typed`], with an interpolated path and query string for parameterized routes.
pub(crate) async fn request_typed_path<B: proto::Encode, T: proto::Decode>(
    operation: &proto::operations::OperationMeta,
    path: &str,
    body: Option<&B>,
) -> Result<T, Failure> {
    send(
        operation.method,
        path,
        body,
        proto::use_protobuf().then_some(B::encode),
        T::decode,
    )
    .await
}

impl From<proto::moderation::Member> for Member {
    fn from(value: proto::moderation::Member) -> Self {
        Self {
            principal_id: value.principal_id,
            account_kind: AccountKind::from_wire(value.account_kind.as_deref()),
            display_name: value.display_name,
            handle: value.handle,
            avatar: value.avatar.map(AvatarRef::from),
            standing: value.standing,
            admin_seat: value.admin_seat,
            is_moderator: value.is_moderator,
            appointment_id: value.appointment_id,
            appointment_expires_at: value.appointment_expires_at,
            grant_ids: value.grant_ids,
            group_ids: value.group_ids,
            verified_email: value.verified_email,
            email_status: MemberEmailStatus::from_proto(value.email_status),
        }
    }
}

impl proto::Decode for Member {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        proto::moderation::Member::decode(bytes)
            .ok()
            .map(Self::from)
    }
}

impl proto::Decode for MemberPage {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::moderation::MemberPage::decode(bytes).ok()?;
        Some(Self {
            items: value.items.into_iter().map(Member::from).collect(),
            next_cursor: value.next_cursor,
        })
    }
}

impl proto::Decode for Vec<AdminSeat> {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::moderation::Seats::decode(bytes).ok()?;
        Some(
            value
                .items
                .into_iter()
                .map(|seat| AdminSeat {
                    principal_id: seat.principal_id,
                    display_name: seat.display_name,
                    created_at: seat.created_at,
                })
                .collect(),
        )
    }
}

impl proto::Decode for Vec<ModerationGroup> {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::moderation::Groups::decode(bytes).ok()?;
        Some(
            value
                .items
                .into_iter()
                .map(|group| ModerationGroup {
                    group_id: group.group_id,
                    name: group.name,
                    members: group.members,
                })
                .collect(),
        )
    }
}

impl proto::Decode for ModeratorAppointment {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::moderation::AppointmentId::decode(bytes).ok()?;
        (!value.grant_id.is_empty()).then_some(Self {
            grant_id: value.grant_id,
        })
    }
}

impl proto::Decode for ChallengeSent {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::auth::ChallengeSent::decode(bytes).ok()?;
        (!value.expires_at.is_empty()).then_some(Self {
            expires_at: value.expires_at,
        })
    }
}

impl proto::Encode for AppointmentTermRequest {
    fn encode(&self) -> Vec<u8> {
        proto::moderation::AppointmentTerm {
            reason: Some(self.reason.clone()),
            expires_at: self.expires_at.clone(),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for ReasonRequest {
    fn encode(&self) -> Vec<u8> {
        proto::moderation::Reason {
            reason: Some(self.reason.clone()),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for SeatAddRequest {
    fn encode(&self) -> Vec<u8> {
        proto::moderation::SeatAdd {
            principal_id: Some(self.principal_id.clone()),
            reason: Some(self.reason.clone()),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for SeatRemoveRequest {
    fn encode(&self) -> Vec<u8> {
        proto::moderation::SeatRemove {
            reason: Some(self.reason.clone()),
            confirm_last_seat_revocation: self.confirm_last_seat_revocation,
            code: self.code.clone(),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for LastSeatReauthRequest<'_> {
    fn encode(&self) -> Vec<u8> {
        proto::auth::LoginRequest {
            email: None,
            username: None,
            password: Some(self.password.into()),
        }
        .encode_to_vec()
    }
}

/// Percent-encodes one query component in UTF-8 (RFC 3986 unreserved characters stay bare).
pub fn encode_query_component(raw: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

pub fn members_query_path(q: &str, cursor: Option<&str>, limit: Option<u8>) -> String {
    let mut params = Vec::new();
    let trimmed = q.trim();
    if !trimmed.is_empty() {
        params.push(format!("q={}", encode_query_component(trimmed)));
    }
    if let Some(cursor) = cursor {
        params.push(format!("cursor={}", encode_query_component(cursor)));
    }
    if let Some(limit) = limit {
        params.push(format!("limit={limit}"));
    }
    if params.is_empty() {
        MEMBERS.to_string()
    } else {
        format!("{MEMBERS}?{}", params.join("&"))
    }
}

pub async fn list_members(
    q: &str,
    cursor: Option<&str>,
    limit: Option<u8>,
) -> Result<MemberPage, Failure> {
    let path = members_query_path(q, cursor, limit);
    request_typed_path::<(), _>(&proto::operations::STAFF_MODERATION_MEMBERS, &path, None).await
}

pub fn member_path(principal_id: &str) -> String {
    format!("{MEMBERS}/{}", encode_query_component(principal_id))
}

/// One member by exact `principal_id`, deleted accounts included; `None` when nobody has that ID.
pub async fn find_member_by_id(principal_id: &str) -> Result<Option<Member>, Failure> {
    let operation = &proto::operations::STAFF_MODERATION_MEMBER;
    match request_typed_path::<(), _>(operation, &member_path(principal_id), None).await {
        Ok(member) => Ok(Some(member)),
        Err(Failure::NotFound) => Ok(None),
        Err(failure) => Err(failure),
    }
}

pub async fn appoint_moderator(
    principal_id: &str,
    reason: String,
    expires_at: Option<String>,
) -> Result<ModeratorAppointment, Failure> {
    let path = format!(
        "{MEMBERS}/{}/moderator",
        encode_query_component(principal_id)
    );
    let body = AppointmentTermRequest { reason, expires_at };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_APPOINT,
        &path,
        Some(&body),
    )
    .await
}

pub async fn renew_moderator(
    principal_id: &str,
    reason: String,
    expires_at: Option<String>,
) -> Result<ModeratorAppointment, Failure> {
    let path = format!(
        "{MEMBERS}/{}/moderator",
        encode_query_component(principal_id)
    );
    let body = AppointmentTermRequest { reason, expires_at };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_RENEW,
        &path,
        Some(&body),
    )
    .await
}

pub async fn revoke_moderator(principal_id: &str, reason: String) -> Result<(), Failure> {
    let path = format!(
        "{MEMBERS}/{}/moderator",
        encode_query_component(principal_id)
    );
    let body = ReasonRequest { reason };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_REVOKE_APPOINTMENT,
        &path,
        Some(&body),
    )
    .await
}

pub async fn list_admin_seats() -> Result<Vec<AdminSeat>, Failure> {
    request_typed::<(), _>(&proto::operations::STAFF_MODERATION_SEATS, None).await
}

pub async fn add_admin_seat(principal_id: &str, reason: String) -> Result<(), Failure> {
    let body = SeatAddRequest {
        principal_id: principal_id.to_owned(),
        reason,
    };
    request_typed(&proto::operations::STAFF_MODERATION_SEAT_ADD, Some(&body)).await
}

pub async fn remove_admin_seat(
    principal_id: &str,
    reason: String,
    confirm_last_seat_revocation: bool,
    code: Option<String>,
) -> Result<(), Failure> {
    let path = format!("{ADMIN_SEATS}/{}", encode_query_component(principal_id));
    let body = SeatRemoveRequest {
        reason,
        confirm_last_seat_revocation,
        code,
    };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_SEAT_REMOVE,
        &path,
        Some(&body),
    )
    .await
}

pub async fn start_last_seat_reauth(
    principal_id: &str,
    password: &str,
) -> Result<ChallengeSent, Failure> {
    let path = format!(
        "{ADMIN_SEATS}/{}/reauth",
        encode_query_component(principal_id)
    );
    let body = LastSeatReauthRequest { password };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_SEAT_REAUTH,
        &path,
        Some(&body),
    )
    .await
}

pub async fn list_moderation_groups() -> Result<Vec<ModerationGroup>, Failure> {
    request_typed::<(), _>(&proto::operations::STAFF_MODERATION_GROUPS, None).await
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static LAST_ANSWER: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

fn record_answer() {
    #[cfg(target_arch = "wasm32")]
    LAST_ANSWER.with(|at| at.set(Some(js_sys::Date::now())));
}

/// When this document last received a readable Staff answer (RFC 3339): how old the data on
/// screen is while the connection is lost. `None` before the first one.
pub fn last_answer_at() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let ms = LAST_ANSWER.with(std::cell::Cell::get)?;
        js_sys::Date::new(&ms.into()).to_iso_string().as_string()
    }
    #[cfg(not(target_arch = "wasm32"))]
    None
}

async fn send<B: Serialize, T: DeserializeOwned>(
    method: &str,
    path: &str,
    body: Option<&B>,
    encode_protobuf: Option<fn(&B) -> Vec<u8>>,
    decode_protobuf: impl FnOnce(u16, &[u8]) -> Option<T>,
) -> Result<T, Failure> {
    use gloo_net::http::Request;
    use web_sys::{RequestCache, RequestCredentials, RequestMode};

    let unexpected = Failure::Unexpected { status: 0 };
    if !path.starts_with(STAFF_PREFIX) {
        return Err(unexpected);
    }
    let deadline = vink_web_auth::browser::Deadline::new().ok_or(Failure::Network)?;
    let signal = deadline.signal();
    let builder = match method {
        "GET" => Request::get(path),
        "POST" => Request::post(path),
        "PATCH" => Request::patch(path),
        "DELETE" => Request::delete(path),
        _ => return Err(unexpected),
    }
    .abort_signal(Some(&signal))
    .mode(RequestMode::SameOrigin)
    .credentials(RequestCredentials::SameOrigin)
    .cache(RequestCache::NoStore)
    .header(
        "accept",
        if encode_protobuf.is_some() {
            "application/protobuf, application/json;q=0.5"
        } else {
            "application/json"
        },
    );
    let request = match (body, encode_protobuf) {
        (Some(body), Some(encode)) => builder
            .header("content-type", "application/protobuf")
            .body(js_sys::Uint8Array::from(encode(body).as_slice())),
        (Some(body), None) => builder.json(body),
        (None, _) => builder.build(),
    }
    .map_err(|_| unexpected)?;
    let response = request.send().await.map_err(|_| Failure::Network)?;
    let status = response.status();
    let retry_after = response.headers().get("retry-after");
    let protobuf = response
        .headers()
        .get("content-type")
        .is_some_and(|header| {
            header
                .split(';')
                .next()
                .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/protobuf"))
        });
    let bytes = response.binary().await.map_err(|_| Failure::Network)?;
    drop(deadline);
    if (200..300).contains(&status) {
        let value = if protobuf {
            decode_protobuf(status, &bytes)
        } else {
            std::str::from_utf8(&bytes).ok().and_then(decode_success)
        };
        if value.is_some() {
            record_answer();
        }
        return value.ok_or(Failure::Unexpected { status });
    }
    let code = if protobuf {
        proto::common::ErrorEnvelope::decode(bytes.as_slice())
            .ok()
            .and_then(|envelope| envelope.error.map(|error| error.code))
    } else {
        std::str::from_utf8(&bytes).ok().and_then(error_code)
    };
    Err(Failure::from_response(
        status,
        code.as_deref(),
        retry_after.as_deref(),
    ))
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct CommentDecision {
    pub comment_id: String,
    pub review: String,
    pub removed: bool,
    pub version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorkPostReview {
    pub expected_revision_id: String,
    pub expected_decision_version: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CommentPostReview {
    pub expected_version: i64,
}

/// Result of withdrawing the exact public revision at the observed decision version.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UnpublishedWork {
    pub work_id: String,
    pub revision_id: String,
    pub decision_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Appeal {
    pub id: String,
    pub work_id: String,
    pub revision_id: String,
    pub decision_version: i64,
    pub state: String,
    pub notice: String,
    pub resolution_reason: Option<String>,
    pub author_reason: Option<String>,
    pub resulting_decision_version: Option<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct AppealPage {
    pub items: Vec<Appeal>,
    pub next_cursor: Option<String>,
    pub authority_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ReviewImage {
    pub asset_id: String,
    pub image: ImageSize,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ImageSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct AppealDetail {
    #[serde(default)]
    pub images: Vec<ReviewImage>,
    pub appeal: Appeal,
    pub title: String,
    pub document: AppealDocument,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct AppealDocument {
    pub format: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ConcludeAppeal {
    pub expected_decision_version: i64,
    pub verdict: AppealVerdict,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppealVerdict {
    Uphold,
    Reverse,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ModerationHistory {
    pub work_id: String,
    pub comment_id: Option<String>,
    pub events: Vec<ModerationEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkRejectionKind {
    Policy,
    Editorial,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ModerationEvent {
    pub actor: Option<PersonRef>,
    pub actor_role: Option<String>,
    pub reason_kind: Option<WorkRejectionKind>,
    pub revision_id: Option<String>,
    pub decision_version: Option<i64>,
    pub case_id: Option<String>,
    pub case_version: Option<i64>,
    pub moderation_version: Option<i64>,
    pub action: String,
    pub outcome: String,
    pub source_kind: Option<ModerationSource>,
    pub provenance_kind: Option<String>,
    pub actor_id: Option<String>,
    pub grant_id: Option<String>,
    pub policy: Option<String>,
    pub evaluation_id: Option<String>,
    pub evaluator_model: Option<String>,
    pub appeal_id: Option<String>,
    pub reason_code: Option<String>,
    pub reason: Option<String>,
    pub author_message: Option<String>,
    pub publicly_withdrawn: bool,
    pub missing_legacy_evidence: bool,
    pub occurred_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModerationSource {
    AiReal,
    AiMock,
    Human,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CorrectWork {
    pub expected_decision_version: i64,
    pub verdict: CorrectionVerdict,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrectionVerdict {
    Approved,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct WorkCorrection {
    pub work_id: String,
    pub revision_id: String,
    pub decision_version: i64,
    pub outcome: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct CaseSummary {
    pub review_level: Option<String>,
    pub author_kind: Option<String>,
    /// `active` or `suspended`; absent from an App that does not send it yet.
    pub author_standing: Option<String>,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub avatar: Option<AvatarRef>,
    #[serde(default)]
    pub excerpt: Option<String>,
    pub title: Option<String>,
    pub id: String,
    pub subject_kind: String,
    pub work_id: String,
    pub revision_id: Option<String>,
    pub decision_version: i64,
    pub origin: String,
    pub version: i64,
    pub state: String,
    pub claimed_by: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkLevelFilter {
    Admin,
    Moderator,
}

impl WorkLevelFilter {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Moderator => "moderator",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WorkQueueFilter {
    pub level: Option<WorkLevelFilter>,
    pub bot_only: bool,
}

impl WorkQueueFilter {
    pub const fn is_active(self) -> bool {
        self.level.is_some() || self.bot_only
    }

    pub fn toggle_level(&mut self, level: WorkLevelFilter) {
        self.level = if self.level == Some(level) {
            None
        } else {
            Some(level)
        };
    }

    pub fn toggle_bot(&mut self) {
        self.bot_only = !self.bot_only;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct WorkModerationPage {
    pub authority_key: String,
    pub items: Vec<CaseSummary>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct NoteRecord {
    pub id: String,
    pub author_id: String,
    pub note: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct CaseDetail {
    pub avatar: Option<AvatarRef>,
    pub review_level: Option<String>,
    pub author_kind: Option<String>,
    /// `active` or `suspended`; absent from an App that does not send it yet.
    pub author_standing: Option<String>,
    #[serde(default)]
    pub images: Vec<ReviewImage>,
    pub viewer_is_admin: bool,
    pub id: String,
    pub subject_kind: String,
    pub work_id: String,
    pub revision_id: Option<String>,
    pub content_digest: Option<String>,
    pub title: Option<String>,
    pub document: Option<AppealDocument>,
    pub author_id: String,
    pub author_name: String,
    pub decision_version: i64,
    pub origin: String,
    pub version: i64,
    pub state: String,
    pub claimed_by: Option<String>,
    pub notes: Vec<NoteRecord>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct CaseOpened {
    pub case_id: String,
    pub version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct CaseStatus {
    pub status: String,
    pub version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ConcludeCaseOutcome {
    pub status: String,
    pub verdict: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct CommentQueueEntry {
    pub comment_id: String,
    pub work_id: String,
    pub work_title: Option<String>,
    pub kind: String,
    pub author_display_name: String,
    pub body_format: String,
    pub body_text: String,
    pub body: String,
    pub created_at: String,
    pub version: i64,
    pub can_decide: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct CommentModerationQueue {
    pub pending_total: i64,
    pub items: Vec<CommentQueueEntry>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CaseExpectedVersionRequest {
    pub expected_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddCaseNoteRequest {
    pub expected_version: i64,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TakeoverCaseRequest {
    pub expected_version: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseVerdict {
    Approved,
    Rejected,
}

impl CaseVerdict {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::Rejected => "rejected",
        }
    }
}

/// Only known reasons can be sent. History may also carry an unknown future value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectionChoice {
    Policy,
    Editorial,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConcludeCaseRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_kind: Option<RejectionChoice>,
    pub expected_version: i64,
    pub verdict: CaseVerdict,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnpublishWorkRequest {
    pub expected_revision_id: String,
    pub expected_decision_version: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentDecisionAction {
    Approve,
    Reject,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommentDecisionRequest {
    pub expected_version: i64,
    pub action: CommentDecisionAction,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PostCommentReviewRequest {
    pub expected_version: i64,
    pub reason: String,
}

impl From<proto::shared::moderation::v1::CaseSummary> for CaseSummary {
    fn from(value: proto::shared::moderation::v1::CaseSummary) -> Self {
        Self {
            title: value.title,
            id: value.id,
            review_level: value.review_level,
            author_kind: value.author_kind,
            author_standing: value.author_standing,
            author_name: value.author_name,
            avatar: value.avatar.map(AvatarRef::from),
            excerpt: value.excerpt,
            subject_kind: value.subject_kind,
            work_id: value.work_id,
            revision_id: value.revision_id,
            decision_version: value.decision_version,
            origin: value.origin,
            version: value.version,
            state: value.state,
            claimed_by: value.claimed_by,
            created_at: value.created_at_rfc3339,
        }
    }
}

impl proto::Decode for WorkModerationPage {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::shared::moderation::v1::WorkModerationPage::decode(bytes).ok()?;
        Some(Self {
            authority_key: value.authority_key,
            items: value.items.into_iter().map(CaseSummary::from).collect(),
            next_cursor: value.next_cursor,
        })
    }
}

impl proto::Decode for CaseDetail {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::shared::moderation::v1::CaseDetail::decode(bytes).ok()?;
        Some(Self {
            images: value
                .images
                .into_iter()
                .map(|link| {
                    let image = link.image?;
                    (link.state == "ready").then_some(ReviewImage {
                        asset_id: link.asset_id,
                        image: ImageSize {
                            width: image.width,
                            height: image.height,
                        },
                    })
                })
                .collect::<Option<_>>()?,
            viewer_is_admin: value.viewer_is_admin,
            avatar: value.avatar.map(AvatarRef::from),
            id: value.id,
            review_level: value.review_level,
            author_kind: value.author_kind,
            author_standing: value.author_standing,
            subject_kind: value.subject_kind,
            work_id: value.work_id,
            revision_id: value.revision_id,
            content_digest: value.content_digest,
            title: value.title,
            document: value.document.map(|doc| AppealDocument {
                format: doc.format,
                source: doc.source,
            }),
            author_id: value.author_id,
            author_name: value.author_name,
            decision_version: value.decision_version,
            origin: value.origin,
            version: value.version,
            state: value.state,
            claimed_by: value.claimed_by,
            notes: value
                .notes
                .into_iter()
                .map(|n| NoteRecord {
                    id: n.id,
                    author_id: n.author_id,
                    note: n.note,
                    created_at: n.created_at_rfc3339,
                })
                .collect(),
            created_at: value.created_at_rfc3339,
        })
    }
}

impl proto::Decode for CaseOpened {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::shared::moderation::v1::CaseOpened::decode(bytes).ok()?;
        Some(Self {
            case_id: value.case_id,
            version: value.version,
        })
    }
}

impl proto::Decode for CaseStatus {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::shared::moderation::v1::CaseStatus::decode(bytes).ok()?;
        Some(Self {
            status: value.status,
            version: value.version,
        })
    }
}

impl proto::Decode for ConcludeCaseOutcome {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::shared::moderation::v1::ConcludeCaseOutcome::decode(bytes).ok()?;
        Some(Self {
            status: value.status,
            verdict: value.verdict,
        })
    }
}

impl proto::Decode for WorkPostReview {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::shared::moderation::v1::WorkPostReview::decode(bytes).ok()?;
        Some(Self {
            expected_revision_id: value.expected_revision_id,
            expected_decision_version: value.expected_decision_version,
        })
    }
}

impl proto::Decode for UnpublishedWork {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::shared::moderation::v1::UnpublishedWork::decode(bytes).ok()?;
        Some(Self {
            work_id: value.work_id,
            revision_id: value.revision_id,
            decision_version: value.decision_version,
        })
    }
}

impl proto::Decode for CommentPostReview {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::shared::moderation::v1::CommentPostReview::decode(bytes).ok()?;
        Some(Self {
            expected_version: value.expected_version,
        })
    }
}

impl proto::Decode for CommentDecision {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::shared::moderation::v1::ModerationDecision::decode(bytes).ok()?;
        Some(Self {
            comment_id: value.comment_id,
            review: value.review,
            removed: value.removed,
            version: value.version,
        })
    }
}

impl proto::Decode for CommentModerationQueue {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::shared::moderation::v1::CommentModerationQueue::decode(bytes).ok()?;
        Some(Self {
            pending_total: value.pending_total,
            items: value
                .items
                .into_iter()
                .map(|entry| CommentQueueEntry {
                    comment_id: entry.comment_id,
                    work_id: entry.work_id,
                    work_title: entry.work_title,
                    kind: entry.kind,
                    author_display_name: entry.author_display_name,
                    body_format: entry.body_format,
                    body_text: entry.body_text,
                    body: entry.body,
                    created_at: entry.created_at_rfc3339,
                    version: entry.version,
                    can_decide: entry.can_decide,
                })
                .collect(),
            next_cursor: value.next_cursor,
        })
    }
}

impl From<proto::moderation::Appeal> for Appeal {
    fn from(value: proto::moderation::Appeal) -> Self {
        Self {
            id: value.id,
            work_id: value.work_id,
            revision_id: value.revision_id,
            decision_version: value.decision_version,
            state: value.state,
            notice: value.notice,
            resolution_reason: value.resolution_reason,
            author_reason: value.author_reason,
            resulting_decision_version: value.resulting_decision_version,
            created_at: value.created_at,
        }
    }
}

impl proto::Decode for Appeal {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        proto::moderation::Appeal::decode(bytes)
            .ok()
            .map(Into::into)
    }
}

impl proto::Decode for AppealPage {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::moderation::AppealPage::decode(bytes).ok()?;
        Some(Self {
            authority_key: value.authority_key,
            items: value.items.into_iter().map(Appeal::from).collect(),
            next_cursor: value.next_cursor,
        })
    }
}

impl proto::Decode for AppealDetail {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::moderation::AppealDetail::decode(bytes).ok()?;
        let appeal = value.appeal.map(Appeal::from)?;
        let doc = value.document?;
        Some(Self {
            images: value
                .images
                .into_iter()
                .map(|link| ReviewImage {
                    asset_id: link.asset_id,
                    image: ImageSize {
                        width: link.width,
                        height: link.height,
                    },
                })
                .collect(),
            appeal,
            title: value.title,
            document: AppealDocument {
                format: doc.format,
                source: doc.source,
            },
        })
    }
}

impl proto::Decode for ModerationHistory {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::moderation::History::decode(bytes).ok()?;
        Some(Self {
            work_id: value.work_id,
            comment_id: value.comment_id,
            events: value
                .events
                .into_iter()
                .map(|event| {
                    let source_kind = event.source_kind.as_deref().and_then(|raw| match raw {
                        "ai_real" => Some(ModerationSource::AiReal),
                        "ai_mock" => Some(ModerationSource::AiMock),
                        "human" => Some(ModerationSource::Human),
                        "system" => Some(ModerationSource::System),
                        _ => None,
                    });
                    ModerationEvent {
                        actor: event.actor.map(PersonRef::from),
                        actor_role: event.actor_role,
                        revision_id: event.revision_id,
                        decision_version: event.decision_version,
                        case_id: event.case_id,
                        case_version: event.case_version,
                        moderation_version: event.moderation_version,
                        action: event.action,
                        outcome: event.outcome,
                        source_kind,
                        provenance_kind: event.provenance_kind,
                        actor_id: event.actor_id,
                        grant_id: event.grant_id,
                        policy: event.policy,
                        evaluation_id: event.evaluation_id,
                        evaluator_model: event.evaluator_model,
                        appeal_id: event.appeal_id,
                        reason_code: event.reason_code,
                        reason_kind: event.reason_kind.map(|raw| {
                            use proto::shared::common::v1::WorkRejectionKind as Wire;
                            match Wire::try_from(raw) {
                                Ok(Wire::Policy) => WorkRejectionKind::Policy,
                                Ok(Wire::Editorial) => WorkRejectionKind::Editorial,
                                _ => WorkRejectionKind::Unknown,
                            }
                        }),
                        reason: event.reason,
                        author_message: event.author_message,
                        publicly_withdrawn: event.publicly_withdrawn,
                        missing_legacy_evidence: event.missing_legacy_evidence,
                        occurred_at: event.occurred_at,
                    }
                })
                .collect(),
        })
    }
}

impl proto::Decode for WorkCorrection {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::moderation::WorkCorrection::decode(bytes).ok()?;
        Some(Self {
            work_id: value.work_id,
            revision_id: value.revision_id,
            decision_version: value.decision_version,
            outcome: value.outcome,
        })
    }
}

impl proto::Encode for CaseExpectedVersionRequest {
    fn encode(&self) -> Vec<u8> {
        proto::shared::moderation::v1::CaseExpectedVersionRequest {
            expected_version: Some(self.expected_version),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for AddCaseNoteRequest {
    fn encode(&self) -> Vec<u8> {
        proto::shared::moderation::v1::AddCaseNoteRequest {
            expected_version: Some(self.expected_version),
            note: Some(self.note.clone()),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for TakeoverCaseRequest {
    fn encode(&self) -> Vec<u8> {
        proto::moderation::TakeoverRequest {
            expected_version: Some(self.expected_version),
            reason: Some(self.reason.clone()),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for ConcludeCaseRequest {
    fn encode(&self) -> Vec<u8> {
        proto::shared::moderation::v1::ConcludeCaseRequest {
            reason_kind: self.reason_kind.map(|kind| {
                use proto::shared::common::v1::WorkRejectionKind as Wire;
                match kind {
                    RejectionChoice::Policy => Wire::Policy as i32,
                    RejectionChoice::Editorial => Wire::Editorial as i32,
                }
            }),
            expected_version: Some(self.expected_version),
            verdict: Some(self.verdict.as_str().to_owned()),
            reason: self.reason.clone(),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for UnpublishWorkRequest {
    fn encode(&self) -> Vec<u8> {
        proto::shared::moderation::v1::UnpublishWorkRequest {
            reason_kind: None,
            expected_revision_id: Some(self.expected_revision_id.clone()),
            expected_decision_version: Some(self.expected_decision_version),
            reason: Some(self.reason.clone()),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for CorrectWork {
    fn encode(&self) -> Vec<u8> {
        let verdict = match self.verdict {
            CorrectionVerdict::Approved => proto::moderation::CorrectionVerdict::Approved,
            CorrectionVerdict::Rejected => proto::moderation::CorrectionVerdict::Rejected,
        };
        proto::moderation::CorrectWork {
            expected_decision_version: Some(self.expected_decision_version),
            verdict: verdict as i32,
            reason: Some(self.reason.clone()),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for ConcludeAppeal {
    fn encode(&self) -> Vec<u8> {
        let verdict = match self.verdict {
            AppealVerdict::Uphold => proto::moderation::AppealVerdict::Uphold,
            AppealVerdict::Reverse => proto::moderation::AppealVerdict::Reverse,
        };
        proto::moderation::ConcludeAppeal {
            expected_decision_version: Some(self.expected_decision_version),
            verdict: verdict as i32,
            reason: Some(self.reason.clone()),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for CommentDecisionRequest {
    fn encode(&self) -> Vec<u8> {
        let action = match self.action {
            CommentDecisionAction::Approve => {
                proto::shared::moderation::v1::ModerationAction::Approve
            }
            CommentDecisionAction::Reject => {
                proto::shared::moderation::v1::ModerationAction::Reject
            }
            CommentDecisionAction::Remove => {
                proto::shared::moderation::v1::ModerationAction::Remove
            }
        };
        proto::shared::moderation::v1::ModerationDecisionRequest {
            expected_version: Some(self.expected_version),
            action: action as i32,
            reason: self.reason.clone(),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for PostCommentReviewRequest {
    fn encode(&self) -> Vec<u8> {
        proto::shared::moderation::v1::PostCommentReviewRequest {
            expected_version: Some(self.expected_version),
            reason: Some(self.reason.clone()),
        }
        .encode_to_vec()
    }
}

impl From<proto::reports::ReportTarget> for ReportTarget {
    fn from(value: proto::reports::ReportTarget) -> Self {
        Self {
            work_title: value.work_title,
            work_title_matches_reported_revision: value.work_title_matches_reported_revision,
            work_author: value.work_author.map(PersonRef::from),
            comment_author: value.comment_author.map(PersonRef::from),
            work_state: WorkTargetState::from_proto(value.work_state),
            comment_state: CommentTargetState::from_proto(value.comment_state),
            work_public_path: value.work_public_path,
        }
    }
}

impl From<proto::reports::ReportSummary> for StaffReportSummary {
    fn from(value: proto::reports::ReportSummary) -> Self {
        Self {
            report_id: value.report_id,
            kind: value.kind,
            work_id: value.work_id,
            revision_id: value.revision_id,
            comment_id: value.comment_id,
            observed_version: value.observed_version,
            reason: value.reason,
            status: value.status,
            version: value.version,
            created_at: value.created_at,
            target: value.target.map(ReportTarget::from),
        }
    }
}

impl proto::Decode for StaffReportQueue {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::reports::ReportQueue::decode(bytes).ok()?;
        Some(Self {
            supports_status_filter: value.supports_status_filter.unwrap_or(false),
            items: value.items.into_iter().map(Into::into).collect(),
            next_cursor: value.next_cursor,
        })
    }
}

impl proto::Decode for StaffReportDetail {
    /// A Product projection (no `staff` block) is not a Staff answer.
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::reports::ReportDetail::decode(bytes).ok()?;
        let staff = value.staff?;
        Some(Self {
            report: value.report?.into(),
            staff: StaffReportData {
                work_author_email: staff.work_author_email.map(Into::into),
                comment_author_email: staff.comment_author_email.map(Into::into),
                new_revision_published_at: staff.new_revision_published_at,
                reporter_id: staff.reporter_id,
                reporter: staff.reporter.map(PersonRef::from),
                reporter_email: staff.reporter_email,
                reporter_email_status: MemberEmailStatus::from_proto(staff.reporter_email_status),
                details: staff.details,
                history: staff
                    .history
                    .into_iter()
                    .map(|event| StaffReportEvent {
                        version: event.version,
                        disposition: event.disposition,
                        actor_id: event.actor_id,
                        actor: event.actor.map(PersonRef::from),
                        moderator_grant_id: event.moderator_grant_id,
                        reason: event.reason,
                        related_decision_version: event.related_decision_version,
                        created_at: event.created_at,
                    })
                    .collect(),
                resolution_options: staff
                    .resolution_options
                    .map(|opts| ReportResolutionOptions {
                        allowed_dispositions: opts
                            .allowed_dispositions
                            .into_iter()
                            .filter_map(|raw| {
                                match proto::reports::ReportDisposition::try_from(raw) {
                                    Ok(proto::reports::ReportDisposition::Dismissed) => {
                                        Some(StaffReportDisposition::Dismissed)
                                    }
                                    Ok(proto::reports::ReportDisposition::Actioned) => {
                                        Some(StaffReportDisposition::Actioned)
                                    }
                                    Ok(proto::reports::ReportDisposition::ContentChanged) => {
                                        Some(StaffReportDisposition::ContentChanged)
                                    }
                                    _ => None,
                                }
                            })
                            .collect(),
                        eligible_decisions: opts
                            .eligible_decisions
                            .into_iter()
                            .map(|decision| EligibleDecision {
                                decision_version: decision.decision_version,
                                action: decision.action,
                                actor_id: decision.actor_id,
                                actor: decision.actor.map(PersonRef::from),
                                actor_role: decision.actor_role,
                                occurred_at: decision.occurred_at,
                            })
                            .collect(),
                    }),
            },
        })
    }
}

impl proto::Decode for StaffReportResolution {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = proto::reports::ReportResolution::decode(bytes).ok()?;
        Some(Self {
            report_id: value.report_id,
            status: value.status,
            version: value.version,
        })
    }
}

impl proto::Encode for ResolveStaffReport {
    fn encode(&self) -> Vec<u8> {
        use proto::reports::ReportDisposition;
        let disposition = match self.disposition {
            StaffReportDisposition::Dismissed => ReportDisposition::Dismissed,
            StaffReportDisposition::Actioned => ReportDisposition::Actioned,
            StaffReportDisposition::ContentChanged => ReportDisposition::ContentChanged,
        };
        proto::reports::ResolveReportRequest {
            expected_version: Some(self.expected_version),
            disposition: disposition as i32,
            reason: Some(self.reason.clone()),
            related_decision_version: self.related_decision_version,
        }
        .encode_to_vec()
    }
}

/// The two Staff report lanes (A-16): each has its own queue, cursor, detail and resolve path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReportLane {
    /// Account, privacy and technical feedback straight to Admin (`/staff/feedback`).
    Feedback,
    /// Content reports a Moderator escalated (`/staff/moderation/reports`).
    Escalated,
}

impl ReportLane {
    pub const fn base(self) -> &'static str {
        match self {
            Self::Feedback => STAFF_FEEDBACK,
            Self::Escalated => STAFF_ESCALATED_REPORTS,
        }
    }

    const fn queue_op(self) -> &'static proto::operations::OperationMeta {
        match self {
            Self::Feedback => &proto::operations::STAFF_REPORTS_FEEDBACK_QUEUE,
            Self::Escalated => &proto::operations::STAFF_REPORTS_QUEUE,
        }
    }

    const fn detail_op(self) -> &'static proto::operations::OperationMeta {
        match self {
            Self::Feedback => &proto::operations::STAFF_REPORTS_FEEDBACK_DETAIL,
            Self::Escalated => &proto::operations::STAFF_REPORTS_DETAIL,
        }
    }

    const fn resolve_op(self) -> &'static proto::operations::OperationMeta {
        match self {
            Self::Feedback => &proto::operations::STAFF_REPORTS_FEEDBACK_RESOLVE,
            Self::Escalated => &proto::operations::STAFF_REPORTS_RESOLVE,
        }
    }

    pub fn detail_path(self, report_id: &str) -> String {
        format!("{}/{}", self.base(), encode_query_component(report_id))
    }
}

pub async fn list_staff_reports(
    lane: ReportLane,
    cursor: Option<&str>,
    limit: u8,
    status: Option<&str>,
) -> Result<StaffReportQueue, Failure> {
    let mut path = paged_queue_path(lane.base(), cursor, Some(limit));
    if lane == ReportLane::Escalated
        && let Some(status) = status
    {
        path.push_str("&status=");
        path.push_str(&encode_query_component(status));
    }
    request_typed_path::<(), _>(lane.queue_op(), &path, None).await
}

pub async fn get_staff_report(
    lane: ReportLane,
    report_id: &str,
) -> Result<StaffReportDetail, Failure> {
    request_typed_path::<(), _>(lane.detail_op(), &lane.detail_path(report_id), None).await
}

pub async fn resolve_staff_report(
    lane: ReportLane,
    report_id: &str,
    command: &ResolveStaffReport,
) -> Result<StaffReportResolution, Failure> {
    let path = format!("{}/resolve", lane.detail_path(report_id));
    request_typed_path(lane.resolve_op(), &path, Some(command)).await
}

pub fn paged_queue_path(base: &str, cursor: Option<&str>, limit: Option<u8>) -> String {
    let mut params = Vec::new();
    if let Some(cursor) = cursor {
        params.push(format!("cursor={}", encode_query_component(cursor)));
    }
    if let Some(limit) = limit {
        params.push(format!("limit={limit}"));
    }
    if params.is_empty() {
        base.to_owned()
    } else {
        format!("{base}?{}", params.join("&"))
    }
}

pub fn work_queue_page_path(
    cursor: Option<&str>,
    limit: Option<u8>,
    filter: WorkQueueFilter,
) -> String {
    let mut params = Vec::new();
    if let Some(cursor) = cursor.filter(|c| !c.is_empty()) {
        params.push(format!("cursor={}", encode_query_component(cursor)));
    }
    if let Some(limit) = limit {
        params.push(format!("limit={limit}"));
    }
    if let Some(level) = filter.level {
        params.push(format!("review_level={}", level.as_str()));
    }
    if filter.bot_only {
        params.push("author_kind=bot".to_owned());
    }
    if params.is_empty() {
        MODERATION_WORKS_PAGE.to_owned()
    } else {
        format!("{MODERATION_WORKS_PAGE}?{}", params.join("&"))
    }
}

pub async fn list_work_cases_page(
    cursor: Option<&str>,
    limit: Option<u8>,
    filter: WorkQueueFilter,
) -> Result<WorkModerationPage, Failure> {
    let path = work_queue_page_path(cursor, limit, filter);
    request_typed_path::<(), _>(&proto::operations::STAFF_MODERATION_WORK_PAGE, &path, None).await
}

pub async fn get_work_case(case_id: &str) -> Result<CaseDetail, Failure> {
    let path = format!(
        "{MODERATION_WORK_CASES}/{}",
        encode_query_component(case_id)
    );
    request_typed_path::<(), _>(&proto::operations::STAFF_MODERATION_WORK_CASE, &path, None).await
}

pub async fn open_work_case(work_id: &str, revision_id: &str) -> Result<CaseOpened, Failure> {
    let path = format!(
        "{MODERATION_WORKS}/{}/revisions/{}/cases",
        encode_query_component(work_id),
        encode_query_component(revision_id)
    );
    request_typed_path::<(), _>(&proto::operations::STAFF_MODERATION_OPEN_CASE, &path, None).await
}

pub async fn claim_work_case(case_id: &str, expected_version: i64) -> Result<CaseStatus, Failure> {
    let path = format!(
        "{MODERATION_WORK_CASES}/{}/claim",
        encode_query_component(case_id)
    );
    let body = CaseExpectedVersionRequest { expected_version };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_CLAIM_CASE,
        &path,
        Some(&body),
    )
    .await
}

pub async fn release_work_case(
    case_id: &str,
    expected_version: i64,
) -> Result<CaseStatus, Failure> {
    let path = format!(
        "{MODERATION_WORK_CASES}/{}/release",
        encode_query_component(case_id)
    );
    let body = CaseExpectedVersionRequest { expected_version };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_RELEASE_CASE,
        &path,
        Some(&body),
    )
    .await
}

pub async fn escalate_work_case(
    case_id: &str,
    expected_version: i64,
) -> Result<CaseStatus, Failure> {
    let path = format!(
        "{MODERATION_WORK_CASES}/{}/escalate",
        encode_query_component(case_id)
    );
    let body = CaseExpectedVersionRequest { expected_version };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_ESCALATE_CASE,
        &path,
        Some(&body),
    )
    .await
}

pub async fn add_work_case_note(
    case_id: &str,
    expected_version: i64,
    note: String,
) -> Result<CaseStatus, Failure> {
    let path = format!(
        "{MODERATION_WORK_CASES}/{}/note",
        encode_query_component(case_id)
    );
    let body = AddCaseNoteRequest {
        expected_version,
        note,
    };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_NOTE_CASE,
        &path,
        Some(&body),
    )
    .await
}

pub async fn takeover_work_case(
    case_id: &str,
    expected_version: i64,
    reason: String,
) -> Result<CaseStatus, Failure> {
    let path = format!(
        "{MODERATION_WORK_CASES}/{}/takeover",
        encode_query_component(case_id)
    );
    let body = TakeoverCaseRequest {
        expected_version,
        reason,
    };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_TAKEOVER_CASE,
        &path,
        Some(&body),
    )
    .await
}

// A decoded 2xx alone does not confirm a write. In particular, an empty protobuf
// message decodes to defaults. Keep the draft and reconcile if the ACK is incomplete.
fn confirmed_verdict(
    outcome: ConcludeCaseOutcome,
    sent: CaseVerdict,
) -> Result<ConcludeCaseOutcome, Failure> {
    if outcome.status == "ok" && outcome.verdict == sent.as_str() {
        Ok(outcome)
    } else {
        Err(Failure::Unexpected { status: 200 })
    }
}

pub async fn conclude_work_case(
    case_id: &str,
    body: ConcludeCaseRequest,
) -> Result<ConcludeCaseOutcome, Failure> {
    let path = format!(
        "{MODERATION_WORK_CASES}/{}/conclude",
        encode_query_component(case_id)
    );
    request_typed_path(
        &proto::operations::STAFF_MODERATION_CONCLUDE_CASE,
        &path,
        Some(&body),
    )
    .await
    .and_then(|reply| confirmed_verdict(reply, body.verdict))
}

pub async fn get_work_post_review(work_id: &str) -> Result<WorkPostReview, Failure> {
    let path = format!(
        "{MODERATION_WORKS}/{}/post-review",
        encode_query_component(work_id)
    );
    request_typed_path::<(), _>(
        &proto::operations::STAFF_MODERATION_WORK_POST_REVIEW,
        &path,
        None,
    )
    .await
}

pub async fn unpublish_work(
    work_id: &str,
    expected_revision_id: String,
    expected_decision_version: i64,
    reason: String,
) -> Result<UnpublishedWork, Failure> {
    let path = format!(
        "{MODERATION_WORKS}/{}/unpublish",
        encode_query_component(work_id)
    );
    let body = UnpublishWorkRequest {
        expected_revision_id,
        expected_decision_version,
        reason,
    };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_UNPUBLISH,
        &path,
        Some(&body),
    )
    .await
}

pub async fn get_work_history(work_id: &str) -> Result<ModerationHistory, Failure> {
    let path = format!(
        "{MODERATION_HISTORY_WORKS}/{}",
        encode_query_component(work_id)
    );
    request_typed_path::<(), _>(
        &proto::operations::STAFF_MODERATION_WORK_HISTORY,
        &path,
        None,
    )
    .await
}

pub async fn correct_work(
    work_id: &str,
    revision_id: &str,
    expected_decision_version: i64,
    verdict: CorrectionVerdict,
    reason: String,
) -> Result<WorkCorrection, Failure> {
    let path = format!(
        "{MODERATION_WORKS}/{}/revisions/{}/corrections",
        encode_query_component(work_id),
        encode_query_component(revision_id)
    );
    let body = CorrectWork {
        expected_decision_version,
        verdict,
        reason,
    };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_CORRECT_WORK,
        &path,
        Some(&body),
    )
    .await
}

pub async fn list_appeals_page(
    cursor: Option<&str>,
    limit: Option<u8>,
) -> Result<AppealPage, Failure> {
    let path = paged_queue_path(MODERATION_APPEALS_PAGE, cursor, limit);
    request_typed_path::<(), _>(
        &proto::operations::STAFF_MODERATION_APPEAL_PAGE,
        &path,
        None,
    )
    .await
}

pub async fn get_appeal_detail(appeal_id: &str) -> Result<AppealDetail, Failure> {
    let path = format!("{MODERATION_APPEALS}/{}", encode_query_component(appeal_id));
    request_typed_path::<(), _>(&proto::operations::STAFF_MODERATION_APPEAL, &path, None).await
}

pub async fn conclude_appeal(
    appeal_id: &str,
    expected_decision_version: i64,
    verdict: AppealVerdict,
    reason: String,
) -> Result<Appeal, Failure> {
    let path = format!(
        "{MODERATION_APPEALS}/{}/conclude",
        encode_query_component(appeal_id)
    );
    let body = ConcludeAppeal {
        expected_decision_version,
        verdict,
        reason,
    };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_CONCLUDE_APPEAL,
        &path,
        Some(&body),
    )
    .await
}

pub async fn list_comment_queue(
    cursor: Option<&str>,
    limit: Option<u8>,
) -> Result<CommentModerationQueue, Failure> {
    let path = paged_queue_path(MODERATION_COMMENTS, cursor, limit);
    request_typed_path::<(), _>(&proto::operations::STAFF_MODERATION_COMMENTS, &path, None).await
}

pub async fn get_comment_post_review(comment_id: &str) -> Result<CommentPostReview, Failure> {
    let path = format!(
        "{MODERATION_COMMENTS}/{}/post-review",
        encode_query_component(comment_id)
    );
    request_typed_path::<(), _>(
        &proto::operations::STAFF_MODERATION_COMMENT_POST_REVIEW,
        &path,
        None,
    )
    .await
}

pub async fn decide_comment(
    comment_id: &str,
    expected_version: i64,
    action: CommentDecisionAction,
    reason: Option<String>,
) -> Result<CommentDecision, Failure> {
    let path = format!(
        "{MODERATION_COMMENTS}/{}/decisions",
        encode_query_component(comment_id)
    );
    let body = CommentDecisionRequest {
        expected_version,
        action,
        reason,
    };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_COMMENT_DECISION,
        &path,
        Some(&body),
    )
    .await
}

pub async fn hide_comment(
    comment_id: &str,
    expected_version: i64,
    reason: String,
) -> Result<CommentDecision, Failure> {
    let path = format!(
        "{MODERATION_COMMENTS}/{}/hide",
        encode_query_component(comment_id)
    );
    let body = PostCommentReviewRequest {
        expected_version,
        reason,
    };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_HIDE,
        &path,
        Some(&body),
    )
    .await
}

pub async fn restore_comment(
    comment_id: &str,
    expected_version: i64,
    reason: String,
) -> Result<CommentDecision, Failure> {
    let path = format!(
        "{MODERATION_COMMENTS}/{}/restore",
        encode_query_component(comment_id)
    );
    let body = PostCommentReviewRequest {
        expected_version,
        reason,
    };
    request_typed_path(
        &proto::operations::STAFF_MODERATION_RESTORE,
        &path,
        Some(&body),
    )
    .await
}

pub async fn get_comment_history(comment_id: &str) -> Result<ModerationHistory, Failure> {
    let path = format!(
        "{MODERATION_HISTORY_COMMENTS}/{}",
        encode_query_component(comment_id)
    );
    request_typed_path::<(), _>(
        &proto::operations::STAFF_MODERATION_COMMENT_HISTORY,
        &path,
        None,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../services/vink-app/contracts/http/v1/fixtures"
    );

    fn decode<T: DeserializeOwned>(name: &str) -> T {
        decode_success(&std::fs::read_to_string(format!("{FIXTURES}/{name}")).unwrap()).unwrap()
    }

    #[test]
    fn reports_legacy_app_omits_filter_capability_and_author_email() {
        use proto::Decode;
        let prefix = "reports.staff.escalated";
        let mut queue: serde_json::Value = decode(&format!("{prefix}.page.json"));
        assert_eq!(
            queue
                .as_object_mut()
                .unwrap()
                .remove("supports_status_filter"),
            Some(true.into())
        );
        let old_queue: StaffReportQueue = serde_json::from_value(queue).unwrap();
        assert!(!old_queue.supports_status_filter);
        let mut detail: serde_json::Value = decode(&format!("{prefix}.detail.json"));
        assert!(
            detail["staff"]
                .as_object_mut()
                .unwrap()
                .remove("work_author_email")
                .is_some()
        );
        let old_detail: StaffReportDetail = serde_json::from_value(detail).unwrap();
        assert!(old_detail.staff.work_author_email.is_none());
        assert_eq!(old_detail.report, old_queue.items[0]);
        let read = |kind: &str| std::fs::read(format!("{FIXTURES}/{prefix}.{kind}.pb")).unwrap();
        let mut page = proto::reports::ReportQueue::decode(read("page").as_slice()).unwrap();
        assert_eq!(page.supports_status_filter.take(), Some(true));
        let mut detail = proto::reports::ReportDetail::decode(read("detail").as_slice()).unwrap();
        assert!(
            detail
                .staff
                .as_mut()
                .unwrap()
                .work_author_email
                .take()
                .is_some()
        );
        assert_eq!(
            StaffReportQueue::decode(200, &page.encode_to_vec()).unwrap(),
            old_queue
        );
        assert_eq!(
            StaffReportDetail::decode(200, &detail.encode_to_vec()).unwrap(),
            old_detail
        );
    }

    #[test]
    fn reports_staff_contract_matches_feedback_and_escalation_fixtures() {
        for (lane, reason, disposition, version) in [
            ("feedback", "privacy", "open", 2),
            ("escalated", "spam", "escalated", 3),
        ] {
            let detail: StaffReportDetail = decode(&format!("reports.staff.{lane}.detail.json"));
            let page: StaffReportQueue = decode(&format!("reports.staff.{lane}.page.json"));
            assert_eq!(detail.report.report_id, page.items[0].report_id);
            assert_eq!(detail.report.reason, reason);
            assert_eq!(detail.report.status, disposition);
            assert!(detail.staff.details.is_some());
            assert_eq!(detail.staff.history.len(), usize::from(lane == "escalated"));
            if let Some(event) = detail.staff.history.first() {
                assert_eq!(event.disposition, "escalated");
                assert!(event.moderator_grant_id.is_some());
            }
            let wire: serde_json::Value =
                decode(&format!("reports.staff.{lane}.resolve.request.json"));
            let request: ResolveStaffReport = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(request.disposition, StaffReportDisposition::Actioned);
            assert_eq!(serde_json::to_value(request).unwrap(), wire);
            let resolution: StaffReportResolution =
                decode(&format!("reports.staff.{lane}.resolve.response.json"));
            assert_eq!(resolution.report_id, detail.report.report_id);
            assert_eq!(resolution.version, version);
            assert_eq!(resolution.status, "actioned");
        }
        let product: serde_json::Value = decode("reports.product.detail.json");
        assert!(serde_json::from_value::<StaffReportDetail>(product).is_err());
    }

    #[test]
    fn reports_lanes_decode_and_encode_provider_protobuf_fixtures() {
        use proto::{Decode, Encode};
        let read = |name: &str| std::fs::read(format!("{FIXTURES}/{name}.pb")).unwrap();
        for (lane, path) in [
            (ReportLane::Feedback, "/api/v1/staff/feedback"),
            (ReportLane::Escalated, "/api/v1/staff/moderation/reports"),
        ] {
            let prefix = match lane {
                ReportLane::Feedback => "reports.staff.feedback",
                ReportLane::Escalated => "reports.staff.escalated",
            };
            assert_eq!(lane.base(), path);
            assert_eq!(lane.detail_path("a/b"), format!("{path}/a%2Fb"));
            let page = StaffReportQueue::decode(200, &read(&format!("{prefix}.page"))).unwrap();
            let detail =
                StaffReportDetail::decode(200, &read(&format!("{prefix}.detail"))).unwrap();
            assert_eq!(detail.report, page.items[0]);
            let json: StaffReportDetail = decode(&format!("{prefix}.detail.json"));
            assert_eq!(
                detail, json,
                "{prefix}: protobuf and JSON projections differ"
            );
            assert!(
                detail.staff.resolution_options.is_some(),
                "{prefix}: missing resolution_options"
            );
            let wire = read(&format!("{prefix}.resolve.request"));
            let command: ResolveStaffReport = decode(&format!("{prefix}.resolve.request.json"));
            assert_eq!(command.encode(), wire, "{prefix}");
            let settled =
                StaffReportResolution::decode(200, &read(&format!("{prefix}.resolve.response")))
                    .unwrap();
            assert_eq!(settled.version, command.expected_version + 1);
        }
        let mut legacy: proto::reports::ReportDetail =
            prost::Message::decode(read("reports.staff.escalated.detail").as_slice()).unwrap();
        legacy.staff.as_mut().unwrap().resolution_options = None;
        assert!(
            StaffReportDetail::decode(200, &prost::Message::encode_to_vec(&legacy))
                .unwrap()
                .staff
                .resolution_options
                .is_none()
        );
        // A Product projection carries no Staff block and is not a Staff answer.
        assert!(StaffReportDetail::decode(200, &read("reports.product.detail")).is_none());
        // AC-11: new Admin decodes `target` on escalated payloads and handles legacy App
        // payloads lacking `target` cleanly without inventing target details.
        let mut legacy_json: serde_json::Value = decode("reports.staff.escalated.detail.json");
        assert!(
            legacy_json
                .as_object_mut()
                .unwrap()
                .remove("target")
                .is_some()
        );
        let legacy_detail: StaffReportDetail = serde_json::from_value(legacy_json).unwrap();
        let new_detail: StaffReportDetail = decode("reports.staff.escalated.detail.json");
        let detail_target = new_detail.report.target.as_ref().unwrap();
        assert_eq!(
            detail_target.work_title.as_deref(),
            Some("[Mẫu] Mưa trên phố cũ")
        );
        assert_eq!(
            detail_target.work_title_matches_reported_revision,
            Some(true)
        );
        assert!(detail_target.work_author.is_some());
        assert_eq!(
            detail_target.work_state,
            Some(WorkTargetState::ReportedRevisionPublic)
        );
        assert_eq!(
            detail_target.work_public_path.as_deref(),
            Some("/w/33333333-3333-4333-8333-333333333333/mau-mua-tren-pho-cu")
        );
        assert_eq!(legacy_detail.report.target, None);
        assert_eq!(legacy_detail.staff, new_detail.staff);
        assert_eq!(legacy_detail.report.report_id, new_detail.report.report_id);
        let mut legacy_without_target = new_detail.clone();
        legacy_without_target.report.target = None;
        assert_eq!(legacy_detail, legacy_without_target);
        let legacy_pb = prost::Message::decode(read("reports.staff.escalated.detail").as_slice())
            .map(|mut detail: proto::reports::ReportDetail| {
                if let Some(report) = detail.report.as_mut() {
                    report.target = None;
                }
                detail
            })
            .unwrap();
        let legacy_pb_bytes = prost::Message::encode_to_vec(&legacy_pb);
        let decoded_legacy_pb = StaffReportDetail::decode(200, &legacy_pb_bytes).unwrap();
        assert_eq!(decoded_legacy_pb, legacy_without_target);
        let new_page: StaffReportQueue = decode("reports.staff.escalated.page.json");
        assert_eq!(new_page.items[0].target, new_detail.report.target);
        let mut legacy_json: serde_json::Value = decode("reports.staff.escalated.page.json");
        assert!(
            legacy_json["items"][0]
                .as_object_mut()
                .unwrap()
                .remove("target")
                .is_some()
        );
        let mut legacy_page_expected = new_page.clone();
        legacy_page_expected.items[0].target = None;
        assert_eq!(
            serde_json::from_value::<StaffReportQueue>(legacy_json).unwrap(),
            legacy_page_expected
        );
        let mut legacy_page: proto::reports::ReportQueue =
            prost::Message::decode(read("reports.staff.escalated.page").as_slice()).unwrap();
        assert!(legacy_page.items[0].target.take().is_some());
        let page_bytes = prost::Message::encode_to_vec(&legacy_page);
        assert_eq!(
            StaffReportQueue::decode(200, &page_bytes).unwrap(),
            legacy_page_expected
        );
        // Unknown target states decode as `Unknown`, never fail or masquerade as public.
        let unknown_target_json = serde_json::json!({
            "work_state": "future_work_state",
            "comment_state": "future_comment_state",
        });
        let unknown_target: ReportTarget = serde_json::from_value(unknown_target_json).unwrap();
        assert_eq!(unknown_target.work_state, Some(WorkTargetState::Unknown));
        assert_eq!(
            unknown_target.comment_state,
            Some(CommentTargetState::Unknown)
        );
        for raw in [0, 999] {
            assert_eq!(
                WorkTargetState::from_proto(Some(raw)),
                Some(WorkTargetState::Unknown)
            );
            assert_eq!(
                CommentTargetState::from_proto(Some(raw)),
                Some(CommentTargetState::Unknown)
            );
        }
        for (code, failure) in [
            ("report_version_stale", Failure::Conflict),
            ("report_closed", Failure::ReportClosed),
            ("report_decision_mismatch", Failure::ReportDecisionMismatch),
            (
                "report_content_changed_ineligible",
                Failure::ReportContentChangedIneligible,
            ),
        ] {
            let classified = Failure::from_response(409, Some(code), None);
            assert_eq!(classified, failure);
            assert!(classified.is_state_conflict());
        }
        assert!(!Failure::ReportDecisionMismatch.is_stale_lock());
        assert!(!Failure::ReportContentChangedIneligible.is_stale_lock());
        assert!(Failure::ReportClosed.is_stale_lock());
    }

    #[test]
    fn staff_system_and_automation_decode_provider_fixtures() {
        let current: Automation = decode("staff.automation.response.json");
        assert_eq!(current.work_review_policy, Some(WorkReviewPolicy::Hybrid));
        assert_eq!(
            current.evaluator_readiness,
            Some(EvaluatorReadiness::Mock536)
        );
        let paused: Automation = decode("staff.automation.paused.json");
        assert_eq!((paused.mode.as_str(), paused.version), ("paused", 2));
        assert_eq!(paused.work_routing.as_deref(), Some("human_queue"));
        let legacy: Automation = decode_success(r#"{"mode":"paused","version":2}"#).unwrap();
        assert_eq!(legacy.evaluator_readiness, None);
        let policy: AutomationPolicyChange = decode("staff.automation.policy.request.json");
        assert_eq!(policy.work_review_policy, WorkReviewPolicy::Human);
        assert_eq!(
            serde_json::to_value(policy).unwrap(),
            decode::<serde_json::Value>("staff.automation.policy.request.json")
        );
        let page: SystemAuditPage = decode("staff.system.audit.json");
        assert_eq!(page.items[0].action_kind, "work_policy_changed");
        assert!(page.items[0].target_id.is_none());
        let status: SystemStatus = decode("staff.system.status.json");
        assert_eq!(
            status.automation.evaluator_readiness,
            Some(EvaluatorReadiness::NotConfigured)
        );
        assert!(!status.staff.sign_in_enabled);
        assert_eq!(status.staff.reauthentication_window_seconds, 300);
        assert_eq!(status.outbox_dead_count, 2);
    }

    #[test]
    fn staff_system_and_automation_decode_provider_protobuf_fixtures() {
        use proto::Decode;
        let read = |name: &str| std::fs::read(format!("{FIXTURES}/{name}.pb")).unwrap();
        for name in [
            "staff.automation.response",
            "staff.automation.paused",
            "staff.system.status",
            "staff.system.audit",
        ] {
            let bytes = read(name);
            let json = std::fs::read_to_string(format!("{FIXTURES}/{name}.json")).unwrap();
            match name {
                "staff.system.status" => assert_eq!(
                    SystemStatus::decode(200, &bytes),
                    decode_success::<SystemStatus>(&json)
                ),
                "staff.system.audit" => assert_eq!(
                    SystemAuditPage::decode(200, &bytes),
                    decode_success::<SystemAuditPage>(&json)
                ),
                _ => assert_eq!(
                    Automation::decode(200, &bytes),
                    decode_success::<Automation>(&json)
                ),
            }
        }
    }

    #[test]
    fn moderation_decodes_history_correction_and_all_appeal_resources() {
        let queue: Vec<Appeal> = decode("moderation.appeals.queue.json");
        let page: AppealPage = decode("moderation.appeals.page.json");
        let detail: AppealDetail = decode("moderation.appeal.detail.json");
        let request: ConcludeAppeal = decode("moderation.appeal.conclude.request.json");
        let concluded: Appeal = decode("moderation.appeal.conclude.response.json");
        assert_eq!(queue[0].id, page.items[0].id);
        assert_eq!(queue[0].id, detail.appeal.id);
        assert_eq!(queue[0].id, concluded.id);
        assert_eq!(detail.document.format, "default");
        assert_eq!(detail.document.source, "Nội dung bản gửi duyệt.");
        assert!(matches!(request.verdict, AppealVerdict::Reverse));
        assert_eq!(
            concluded.resulting_decision_version,
            Some(request.expected_decision_version + 1)
        );
        assert_eq!(
            concluded.resolution_reason.as_deref(),
            Some(request.reason.as_str())
        );
        assert!(concluded.author_reason.is_some());

        let work: ModerationHistory = decode("moderation.history.work.json");
        let comment: ModerationHistory = decode("moderation.history.comment.json");
        let fix: CorrectWork = decode("moderation.correction.request.json");
        let result: WorkCorrection = decode("moderation.correction.response.json");
        assert_eq!(work.work_id, result.work_id);
        assert!(work.comment_id.is_none());
        assert!(comment.comment_id.is_some());
        assert_eq!(
            comment.events[0].source_kind,
            Some(ModerationSource::System)
        );
        assert_eq!(work.events[0].source_kind, Some(ModerationSource::AiMock));
        assert_eq!(work.events[1].source_kind, Some(ModerationSource::AiReal));
        assert!(work.events[2].missing_legacy_evidence && work.events[2].source_kind.is_none());
        let correction = &work.events[3];
        assert_eq!(correction.source_kind, Some(ModerationSource::Human));
        assert_eq!(
            correction.revision_id.as_deref(),
            Some(result.revision_id.as_str())
        );
        assert_eq!(
            correction.decision_version,
            Some(fix.expected_decision_version + 1)
        );
        assert_eq!(correction.decision_version, Some(result.decision_version));
        assert!(!correction.publicly_withdrawn);
    }

    #[test]
    fn member_directory_decodes_provider_resources() {
        let work: WorkPostReview = decode("moderation.work.post_review.json");
        let comment: CommentPostReview = decode("moderation.comment.post_review.json");
        assert_eq!(work.expected_decision_version, 2);
        assert_eq!(comment.expected_version, 2);
        let hidden: CommentDecision = decode("moderation.hide.response.json");
        assert!(!hidden.removed);
        assert_eq!(hidden.version, 3);
        let restored: CommentDecision = decode("moderation.restore.response.json");
        assert_eq!(restored.review, "approved");
        assert!(!restored.removed);
        assert_eq!(restored.version, 4);
        let work: UnpublishedWork = decode("moderation.unpublish.response.json");
        assert_eq!(work.decision_version, 3);
        let page: MemberPage = decode("staff.members.page.json");
        let groups: Vec<ModerationGroup> = decode("staff.moderation.groups.json");
        let group: ModerationGroup = decode("staff.moderation.group.json");
        let seats: Vec<AdminSeat> = decode("staff.admin_seats.json");
        let appointment: ModeratorAppointment = decode("staff.moderator.appointed.json");
        assert_eq!(
            page.items[0].group_ids,
            std::slice::from_ref(&group.group_id)
        );
        assert_eq!(page.items[0].grant_ids, [appointment.grant_id]);
        assert!(page.items[0].is_moderator && !page.items[0].admin_seat);
        assert!(page.next_cursor.is_none());
        assert_eq!(groups[0].members, group.members);
        assert_eq!(
            group.members,
            std::slice::from_ref(&page.items[0].principal_id)
        );
        assert_eq!(seats[0].display_name, "Quản trị thử");
        assert!(page.items[0].avatar.is_some());
        let audit: SystemAuditPage = decode("staff.system.audit.json");
        let actor = audit.items[0].actor.as_ref().unwrap();
        assert_eq!(actor.display_name, "Quản trị thử");
        assert_eq!(audit.items[0].actor_role.as_deref(), Some("admin"));
        assert!(audit.items[0].target_person.is_none());
    }

    fn code(name: &str) -> Option<String> {
        error_code(&std::fs::read_to_string(format!("{FIXTURES}/{name}")).unwrap())
    }

    /// The App owns the error envelopes; this client reads only `error.code`.
    #[test]
    fn app_owned_error_envelopes_map_to_distinct_failures() {
        for (status, name, expected) in [
            (403, "error.staff_ineligible.json", Failure::Ineligible),
            (409, "error.author_suspended.json", Failure::AuthorSuspended),
            (
                409,
                "error.last_seat_confirmation_required.json",
                Failure::LastSeatConfirmationRequired,
            ),
            (
                403,
                "error.reauthentication_required.json",
                Failure::Reauthenticate,
            ),
        ] {
            assert_eq!(
                Failure::from_response(status, code(name).as_deref(), None),
                expected,
                "{name}"
            );
        }
        assert_eq!(
            Failure::from_response(401, Some("invalid_credentials"), None),
            Failure::InvalidCredentials
        );
        assert!(!Failure::InvalidCredentials.ends_session());
        assert_eq!(Failure::InvalidCredentials.message(), "Mật khẩu chưa đúng.");
        assert_eq!(
            Failure::InvalidCredentials.sign_in_message(),
            "Email hoặc mật khẩu không đúng."
        );
        assert!(Failure::from_response(401, Some("unauthenticated"), None).ends_session());
        assert_eq!(
            Failure::from_response(401, None, None),
            Failure::Unauthenticated
        );
        assert_eq!(
            Failure::from_response(429, Some("rate_limited"), Some("30")),
            Failure::RateLimited {
                retry_after_seconds: Some(30)
            }
        );
        assert_eq!(
            Failure::from_response(501, Some("authority_not_configured"), None),
            Failure::NotOpen
        );
        assert_eq!(
            Failure::from_response(404, Some("not_found"), None),
            Failure::NotFound
        );
        assert_eq!(
            Failure::from_response(409, Some("duplicate_grant"), None),
            Failure::DuplicateGrant
        );
        assert_eq!(
            Failure::from_response(409, Some("appointment_not_renewable"), None),
            Failure::AppointmentNotRenewable
        );
        assert_eq!(
            Failure::from_response(409, Some("already_seated"), None),
            Failure::AlreadySeated
        );
        assert_eq!(
            Failure::from_response(409, Some("not_last_seat"), None),
            Failure::NotLastSeat
        );
        // The App refused the role before writing anything, so nothing is left to reconcile.
        let bot = Failure::from_response(409, Some("bot_role_forbidden"), None);
        assert_eq!(bot, Failure::BotRoleForbidden);
        assert_eq!(
            bot.message(),
            "Bot không thể làm Moderator hoặc giữ ghế Admin."
        );
        assert!(!bot.write_outcome_uncertain() && !bot.is_state_conflict());
        assert!(Failure::DuplicateGrant.is_state_conflict());
        assert!(Failure::NotFound.is_state_conflict());
        assert!(!Failure::Reauthenticate.is_state_conflict());
        assert!(Failure::Unauthenticated.ends_session());
        assert!(Failure::Ineligible.ends_session());
        assert!(!Failure::Reauthenticate.ends_session());
        assert!(!Failure::Unavailable.ends_session());
    }

    #[test]
    fn member_directory_and_seat_protobuf_roundtrip_matches_fixtures() {
        use proto::{Decode, Encode};
        let pb = |name: &str| std::fs::read(format!("{FIXTURES}/{name}.pb")).unwrap();

        let page: MemberPage = decode("staff.members.page.json");
        assert_eq!(
            MemberPage::decode(200, &pb("staff.members.page")),
            Some(page)
        );

        let seats: Vec<AdminSeat> = decode("staff.admin_seats.json");
        assert_eq!(
            Vec::<AdminSeat>::decode(200, &pb("staff.admin_seats")),
            Some(seats)
        );

        let groups: Vec<ModerationGroup> = decode("staff.moderation.groups.json");
        assert_eq!(
            Vec::<ModerationGroup>::decode(200, &pb("staff.moderation.groups")),
            Some(groups)
        );

        let appointment: ModeratorAppointment = decode("staff.moderator.appointed.json");
        assert_eq!(
            ModeratorAppointment::decode(201, &pb("staff.moderator.appointed")),
            Some(appointment)
        );

        let challenge: ChallengeSent = decode("staff.login.second_factor.json");
        assert_eq!(
            ChallengeSent::decode(202, &pb("staff.auth.challenge")),
            Some(challenge)
        );

        let term_pb = pb("staff.moderator.term.request");
        let term = proto::moderation::AppointmentTerm::decode(term_pb.as_slice()).unwrap();
        let encoded_term = AppointmentTermRequest {
            reason: term.reason.unwrap(),
            expires_at: term.expires_at,
        }
        .encode();
        assert_eq!(encoded_term, term_pb);

        let revoke_pb = pb("staff.moderator.revoke.request");
        let revoke = proto::moderation::Reason::decode(revoke_pb.as_slice()).unwrap();
        let encoded_revoke = ReasonRequest {
            reason: revoke.reason.unwrap(),
        }
        .encode();
        assert_eq!(encoded_revoke, revoke_pb);

        let add_pb = pb("staff.seat.add.request");
        let add = proto::moderation::SeatAdd::decode(add_pb.as_slice()).unwrap();
        let encoded_add = SeatAddRequest {
            principal_id: add.principal_id.unwrap(),
            reason: add.reason.unwrap(),
        }
        .encode();
        assert_eq!(encoded_add, add_pb);

        let remove_pb = pb("staff.seat.remove.request");
        let remove = proto::moderation::SeatRemove::decode(remove_pb.as_slice()).unwrap();
        let encoded_remove = SeatRemoveRequest {
            reason: remove.reason.unwrap(),
            confirm_last_seat_revocation: remove.confirm_last_seat_revocation,
            code: remove.code,
        }
        .encode();
        assert_eq!(encoded_remove, remove_pb);
    }

    #[test]
    fn members_query_path_encodes_vietnamese_handles_and_cursors() {
        assert_eq!(members_query_path("", None, None), "/api/v1/staff/members");
        assert_eq!(
            members_query_path("  ánh tuyết ", Some("abc.123"), Some(30)),
            "/api/v1/staff/members?q=%C3%A1nh%20tuy%E1%BA%BFt&cursor=abc.123&limit=30"
        );
        assert_eq!(
            members_query_path("@anh-thu+2", None, Some(100)),
            "/api/v1/staff/members?q=%40anh-thu%2B2&limit=100"
        );
    }

    #[test]
    fn one_member_reads_by_id_in_both_codecs_and_keeps_a_deleted_account_unnamed() {
        use proto::Decode;
        assert_eq!(
            member_path("11111111-1111-4111-8111-111111111111"),
            "/api/v1/staff/members/11111111-1111-4111-8111-111111111111"
        );
        assert_eq!(
            member_path("../admin-seats"),
            "/api/v1/staff/members/..%2Fadmin-seats"
        );
        for name in ["staff.member", "staff.member.deleted", "staff.member.bot"] {
            let json: Member = decode(&format!("{name}.json"));
            let bytes = std::fs::read(format!("{FIXTURES}/{name}.pb")).unwrap();
            assert_eq!(<Member as Decode>::decode(200, &bytes).unwrap(), json);
        }
        let deleted: Member = decode("staff.member.deleted.json");
        assert_eq!(deleted.standing, "deleted");
        assert_eq!(deleted.handle, None);
        assert_eq!(deleted.account_kind, Some(AccountKind::Member));

        let bot: Member = decode("staff.member.bot.json");
        assert_eq!(bot.account_kind, Some(AccountKind::Bot));

        // Old Admin decoder shape without account_kind accepts the new bot payload.
        #[derive(serde::Deserialize)]
        struct OldMember {
            principal_id: String,
            standing: String,
        }
        let bot_bytes = std::fs::read(format!("{FIXTURES}/staff.member.bot.json")).unwrap();
        let old: OldMember = serde_json::from_slice(&bot_bytes).unwrap();
        assert_eq!(old.principal_id, bot.principal_id);
        assert_eq!(old.standing, "active");
    }

    #[test]
    fn member_account_kind_distinguishes_absence_and_unknown_values_in_both_codecs() {
        let bytes = std::fs::read(format!("{FIXTURES}/staff.member.bot.pb")).unwrap();
        let mut pb = proto::moderation::Member::decode(bytes.as_slice()).unwrap();
        let mut json: serde_json::Value = decode("staff.member.bot.json");
        for (raw, expected) in [
            (None, None),
            (Some("member"), Some(AccountKind::Member)),
            (Some("bot"), Some(AccountKind::Bot)),
            (Some("future_service"), Some(AccountKind::Unknown)),
            (Some(""), Some(AccountKind::Unknown)),
        ] {
            if let Some(value) = raw {
                json["account_kind"] = value.into();
            } else {
                json.as_object_mut().unwrap().remove("account_kind");
            }
            pb.account_kind = raw.map(str::to_owned);
            let from_json: Member = serde_json::from_value(json.clone()).unwrap();
            let from_pb = <Member as proto::Decode>::decode(200, &pb.encode_to_vec()).unwrap();
            assert_eq!(from_json.account_kind, expected, "{raw:?}");
            assert_eq!(from_json.is_bot(), raw == Some("bot"), "{raw:?}");
            assert_eq!(from_json, from_pb, "{raw:?}");
        }
    }

    #[test]
    fn a_partial_or_mismatched_decision_ack_must_be_reconciled() {
        let outcome = |status: &str, verdict: &str| ConcludeCaseOutcome {
            status: status.into(),
            verdict: verdict.into(),
        };
        for reply in [
            outcome("", ""),
            outcome("", "rejected"),
            outcome("ok", "approved"),
        ] {
            assert!(
                confirmed_verdict(reply, CaseVerdict::Rejected)
                    .unwrap_err()
                    .write_outcome_uncertain()
            );
        }
        assert!(confirmed_verdict(outcome("ok", "rejected"), CaseVerdict::Rejected).is_ok());
    }

    #[test]
    fn bot_rejection_sends_the_selected_kind_in_both_codecs() {
        use prost::Message;
        use proto::Encode;
        use proto::shared::common::v1::WorkRejectionKind as Wire;
        use proto::shared::moderation::v1::ConcludeCaseRequest as Request;
        for (kind, name, tag) in [
            (RejectionChoice::Policy, "policy", Wire::Policy),
            (RejectionChoice::Editorial, "editorial", Wire::Editorial),
        ] {
            let request = ConcludeCaseRequest {
                expected_version: 7,
                verdict: CaseVerdict::Rejected,
                reason: Some("Cần sửa.".into()),
                reason_kind: Some(kind),
            };
            assert_eq!(serde_json::to_value(&request).unwrap()["reason_kind"], name);
            let sent = Request::decode(request.encode().as_slice()).unwrap();
            assert_eq!(sent.reason_kind, Some(tag as i32));
            assert_eq!(sent.expected_version, Some(7));
            assert_eq!(sent.reason, request.reason);
        }
    }

    #[test]
    fn work_history_reads_rejection_kinds_in_both_codecs() {
        use WorkRejectionKind as Kind;
        use proto::shared::common::v1::WorkRejectionKind as Wire;
        let bytes = std::fs::read(format!("{FIXTURES}/moderation.history.work.pb")).unwrap();
        let mut pb = proto::moderation::History::decode(bytes.as_slice()).unwrap();
        let mut json: serde_json::Value = decode("moderation.history.work.json");
        assert_eq!(pb.events[0].reason_kind, None);
        for (name, tag, expected) in [
            ("editorial", Wire::Editorial as i32, Kind::Editorial),
            ("policy", Wire::Policy as i32, Kind::Policy),
            ("future", 93, Kind::Unknown),
        ] {
            json["events"][0]["reason_kind"] = name.into();
            pb.events[0].reason_kind = Some(tag);
            let history: ModerationHistory = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(history.events[0].reason_kind, Some(expected));
            assert_eq!(
                <ModerationHistory as proto::Decode>::decode(200, &pb.encode_to_vec()),
                Some(history)
            );
        }
    }

    #[test]
    fn moderation_protobuf_roundtrips_match_all_provider_fixtures() {
        use proto::{Decode, Encode};
        let pb = |name: &str| std::fs::read(format!("{FIXTURES}/{name}.pb")).unwrap();

        let works_page: WorkModerationPage = decode("moderation.works.page.json");
        assert_eq!(
            WorkModerationPage::decode(200, &pb("moderation.works.page")),
            Some(works_page)
        );
        let works_end: WorkModerationPage = decode("moderation.works.end.json");
        assert_eq!(
            WorkModerationPage::decode(200, &pb("moderation.works.end")),
            Some(works_end)
        );

        let comment_queue: CommentModerationQueue = decode("moderation.queue.json");
        assert_eq!(
            CommentModerationQueue::decode(200, &pb("moderation.queue")),
            Some(comment_queue)
        );

        let appeal_page: AppealPage = decode("moderation.appeals.page.json");
        assert_eq!(
            AppealPage::decode(200, &pb("moderation.appeals.page")),
            Some(appeal_page)
        );
        let appeal_detail: AppealDetail = decode("moderation.appeal.detail.json");
        assert_eq!(
            AppealDetail::decode(200, &pb("moderation.appeal.detail")),
            Some(appeal_detail)
        );
        let appeal_concluded: Appeal = decode("moderation.appeal.conclude.response.json");
        assert_eq!(
            Appeal::decode(200, &pb("moderation.appeal.conclude.response")),
            Some(appeal_concluded)
        );

        let work_hist: ModerationHistory = decode("moderation.history.work.json");
        assert_eq!(
            ModerationHistory::decode(200, &pb("moderation.history.work")),
            Some(work_hist)
        );
        let comment_hist: ModerationHistory = decode("moderation.history.comment.json");
        assert_eq!(
            ModerationHistory::decode(200, &pb("moderation.history.comment")),
            Some(comment_hist)
        );

        let work_pr: WorkPostReview = decode("moderation.work.post_review.json");
        assert_eq!(
            WorkPostReview::decode(200, &pb("moderation.work.post_review")),
            Some(work_pr)
        );
        let comment_pr: CommentPostReview = decode("moderation.comment.post_review.json");
        assert_eq!(
            CommentPostReview::decode(200, &pb("moderation.comment.post_review")),
            Some(comment_pr)
        );
        let unpublished: UnpublishedWork = decode("moderation.unpublish.response.json");
        assert_eq!(
            UnpublishedWork::decode(200, &pb("moderation.unpublish.response")),
            Some(unpublished)
        );
        let correction: WorkCorrection = decode("moderation.correction.response.json");
        assert_eq!(
            WorkCorrection::decode(200, &pb("moderation.correction.response")),
            Some(correction)
        );

        for name in [
            "moderation.decision.response",
            "moderation.hide.response",
            "moderation.restore.response",
        ] {
            let expected: CommentDecision = decode(&format!("{name}.json"));
            assert_eq!(CommentDecision::decode(200, &pb(name)), Some(expected));
        }

        let detail = CaseDetail::decode(200, &pb("moderation.work_case.detail")).unwrap();
        assert_eq!(
            detail,
            decode::<CaseDetail>("moderation.work_case.detail.json")
        );
        assert_eq!(detail.review_level.as_deref(), Some("moderator"));
        assert_eq!(detail.author_kind.as_deref(), Some("bot"));
        assert_eq!(detail.author_standing, None, "an earlier App omits it");
        let staff = CaseDetail::decode(200, &pb("staff.moderation.work_case.detail")).unwrap();
        assert_eq!(
            staff,
            decode::<CaseDetail>("staff.moderation.work_case.detail.json")
        );
        let page = WorkModerationPage::decode(200, &pb("staff.moderation.works.page")).unwrap();
        assert_eq!(
            page,
            decode::<WorkModerationPage>("staff.moderation.works.page.json")
        );
        assert_eq!(page.items[0].author_name, "Nhật Ánh");
        assert_eq!(
            page.items[0].excerpt.as_deref(),
            Some("Phố cũ mưa giăng sợi mỏng.")
        );
        assert_eq!(page.items[0].review_level.as_deref(), Some("moderator"));
        assert_eq!(page.items[0].author_kind.as_deref(), Some("bot"));
        for standing in [&staff.author_standing, &page.items[0].author_standing] {
            assert_eq!(standing.as_deref(), Some("suspended"));
        }
        assert!(CaseOpened::decode(201, &pb("moderation.work_case.opened")).is_some());
        assert!(CaseStatus::decode(200, &pb("moderation.work_case.status")).is_some());
        assert!(
            ConcludeCaseOutcome::decode(200, &pb("moderation.work_case.conclude.response"))
                .is_some()
        );

        let expected_ver_pb = pb("moderation.work_case.expected_version.request");
        let expected_ver = proto::shared::moderation::v1::CaseExpectedVersionRequest::decode(
            expected_ver_pb.as_slice(),
        )
        .unwrap();
        assert_eq!(
            CaseExpectedVersionRequest {
                expected_version: expected_ver.expected_version.unwrap(),
            }
            .encode(),
            expected_ver_pb
        );

        let note_pb = pb("moderation.work_case.note.request");
        let note =
            proto::shared::moderation::v1::AddCaseNoteRequest::decode(note_pb.as_slice()).unwrap();
        assert_eq!(
            AddCaseNoteRequest {
                expected_version: note.expected_version.unwrap(),
                note: note.note.unwrap(),
            }
            .encode(),
            note_pb
        );

        let takeover_pb = pb("staff.moderation.takeover.request");
        let takeover = proto::moderation::TakeoverRequest::decode(takeover_pb.as_slice()).unwrap();
        assert_eq!(
            TakeoverCaseRequest {
                expected_version: takeover.expected_version.unwrap(),
                reason: takeover.reason.unwrap(),
            }
            .encode(),
            takeover_pb
        );

        let conclude_pb = pb("moderation.work_case.conclude.request");
        let conclude =
            proto::shared::moderation::v1::ConcludeCaseRequest::decode(conclude_pb.as_slice())
                .unwrap();
        assert_eq!(
            ConcludeCaseRequest {
                reason_kind: None,
                expected_version: conclude.expected_version.unwrap(),
                verdict: match conclude.verdict.as_deref() {
                    Some("approved") => CaseVerdict::Approved,
                    _ => CaseVerdict::Rejected,
                },
                reason: conclude.reason,
            }
            .encode(),
            conclude_pb
        );

        let unpub_pb = pb("moderation.unpublish.request");
        let unpub =
            proto::shared::moderation::v1::UnpublishWorkRequest::decode(unpub_pb.as_slice())
                .unwrap();
        assert_eq!(
            UnpublishWorkRequest {
                expected_revision_id: unpub.expected_revision_id.unwrap(),
                expected_decision_version: unpub.expected_decision_version.unwrap(),
                reason: unpub.reason.unwrap(),
            }
            .encode(),
            unpub_pb
        );

        let appeal_req: ConcludeAppeal = decode("moderation.appeal.conclude.request.json");
        assert_eq!(
            appeal_req.encode(),
            pb("moderation.appeal.conclude.request")
        );

        let corr_req: CorrectWork = decode("moderation.correction.request.json");
        assert_eq!(corr_req.encode(), pb("moderation.correction.request"));

        let dec_pb = pb("moderation.decision.request");
        let dec =
            proto::shared::moderation::v1::ModerationDecisionRequest::decode(dec_pb.as_slice())
                .unwrap();
        assert_eq!(
            CommentDecisionRequest {
                expected_version: dec.expected_version.unwrap(),
                action: match proto::shared::moderation::v1::ModerationAction::try_from(dec.action)
                {
                    Ok(proto::shared::moderation::v1::ModerationAction::Approve) => {
                        CommentDecisionAction::Approve
                    }
                    Ok(proto::shared::moderation::v1::ModerationAction::Reject) => {
                        CommentDecisionAction::Reject
                    }
                    _ => CommentDecisionAction::Remove,
                },
                reason: dec.reason,
            }
            .encode(),
            dec_pb
        );

        for name in ["moderation.hide.request", "moderation.restore.request"] {
            let raw_pb = pb(name);
            let parsed =
                proto::shared::moderation::v1::PostCommentReviewRequest::decode(raw_pb.as_slice())
                    .unwrap();
            assert_eq!(
                PostCommentReviewRequest {
                    expected_version: parsed.expected_version.unwrap(),
                    reason: parsed.reason.unwrap(),
                }
                .encode(),
                raw_pb
            );
        }

        assert_eq!(
            Failure::from_response(403, Some("moderator_recused"), None),
            Failure::Recused
        );
        assert_eq!(
            Failure::from_response(403, Some("not_claimant"), None),
            Failure::NotClaimant
        );
        assert_eq!(
            Failure::from_response(403, Some("escalated_to_admin"), None),
            Failure::EscalatedToAdmin
        );
        assert_eq!(
            Failure::from_response(409, Some("comment_removed"), None),
            Failure::CommentRemoved
        );
        let held = Failure::AuthorSuspended;
        assert!(!held.is_state_conflict());
        assert!(!held.is_stale_lock());
        assert!(!held.write_outcome_uncertain());
        assert!(held.message().contains("đình chỉ"));
        assert_eq!(
            Failure::from_response(409, Some("case_closed"), None),
            Failure::CaseClosed
        );
        assert_eq!(
            Failure::from_response(409, Some("already_claimed"), None),
            Failure::AlreadyClaimed
        );
        assert_eq!(
            Failure::from_response(409, Some("appeal_closed"), None),
            Failure::AppealClosed
        );
        assert_eq!(
            Failure::from_response(409, Some("appeal_open"), None),
            Failure::AppealOpen
        );
        assert_eq!(
            paged_queue_path(MODERATION_WORKS_PAGE, Some("abc+1"), Some(25)),
            "/api/v1/staff/moderation/works/queue/page?cursor=abc%2B1&limit=25"
        );
        assert_eq!(
            work_queue_page_path(None, Some(25), WorkQueueFilter::default()),
            "/api/v1/staff/moderation/works/queue/page?limit=25"
        );
        assert_eq!(
            work_queue_page_path(
                Some("abc+1"),
                Some(25),
                WorkQueueFilter {
                    level: Some(WorkLevelFilter::Admin),
                    bot_only: true,
                },
            ),
            "/api/v1/staff/moderation/works/queue/page?cursor=abc%2B1&limit=25&review_level=admin&author_kind=bot"
        );
        assert_eq!(
            work_queue_page_path(
                None,
                Some(25),
                WorkQueueFilter {
                    level: Some(WorkLevelFilter::Moderator),
                    bot_only: false,
                },
            ),
            "/api/v1/staff/moderation/works/queue/page?limit=25&review_level=moderator"
        );
        assert_eq!(
            work_queue_page_path(
                None,
                Some(25),
                WorkQueueFilter {
                    level: None,
                    bot_only: true,
                },
            ),
            "/api/v1/staff/moderation/works/queue/page?limit=25&author_kind=bot"
        );
    }

    #[test]
    fn member_email_status_and_report_reporter_email_decode_in_both_codecs() {
        use proto::Decode;
        use proto::moderation::MemberEmailStatus as Wire;

        for name in [
            "staff.member",
            "staff.members.page",
            "staff.member.deleted",
            "staff.member.bot",
        ] {
            let bytes = std::fs::read(format!("{FIXTURES}/{name}.pb")).unwrap();
            if name == "staff.members.page" {
                let json: MemberPage = decode(&format!("{name}.json"));
                let pb = <MemberPage as Decode>::decode(200, &bytes).unwrap();
                assert_eq!(pb, json, "{name}");
            } else {
                let json: Member = decode(&format!("{name}.json"));
                let pb = <Member as Decode>::decode(200, &bytes).unwrap();
                assert_eq!(pb, json, "{name}");
            }
        }

        let verified: Member = decode("staff.member.json");
        let address = verified.verified_email.as_deref().unwrap();
        assert!(!format!("{verified:?}").contains(address));
        let deleted: Member = decode("staff.member.deleted.json");
        assert_eq!(deleted.verified_email, None);
        assert_eq!(deleted.email_status, Some(MemberEmailStatus::Deleted));

        let bot: Member = decode("staff.member.bot.json");
        assert_eq!(bot.verified_email, None);
        assert_eq!(bot.email_status, Some(MemberEmailStatus::Absent));

        let member_bytes = std::fs::read(format!("{FIXTURES}/staff.member.pb")).unwrap();
        let mut pb = proto::moderation::Member::decode(member_bytes.as_slice()).unwrap();
        let mut json: serde_json::Value = decode("staff.member.json");
        for (raw_json, raw_pb, expected) in [
            (None, None, None),
            (
                Some("verified"),
                Some(Wire::Verified as i32),
                Some(MemberEmailStatus::Verified),
            ),
            (
                Some("absent"),
                Some(Wire::Absent as i32),
                Some(MemberEmailStatus::Absent),
            ),
            (
                Some("deleted"),
                Some(Wire::Deleted as i32),
                Some(MemberEmailStatus::Deleted),
            ),
            (
                Some("unavailable"),
                Some(Wire::Unavailable as i32),
                Some(MemberEmailStatus::Unavailable),
            ),
            (Some("future"), Some(99), Some(MemberEmailStatus::Unknown)),
        ] {
            if let Some(value) = raw_json {
                json["email_status"] = value.into();
            } else {
                json.as_object_mut().unwrap().remove("email_status");
            }
            pb.email_status = raw_pb;
            let from_json: Member = serde_json::from_value(json.clone()).unwrap();
            let from_pb = <Member as Decode>::decode(200, &pb.encode_to_vec()).unwrap();
            assert_eq!(from_json.email_status, expected, "{raw_json:?}");
            assert_eq!(from_json, from_pb, "{raw_json:?}");
        }

        for name in [
            "reports.staff.feedback.detail",
            "reports.staff.escalated.detail",
        ] {
            let json: StaffReportDetail = decode(&format!("{name}.json"));
            let bytes = std::fs::read(format!("{FIXTURES}/{name}.pb")).unwrap();
            let pb = <StaffReportDetail as Decode>::decode(200, &bytes).unwrap();
            assert_eq!(pb, json, "{name}");
            assert!(json.staff.reporter_email_status.is_some(), "{name}");
            let address = json.staff.reporter_email.as_deref().unwrap();
            assert!(!format!("{json:?}").contains(address));
        }
    }

    #[test]
    fn an_empty_success_body_is_a_lawful_unit() {
        assert_eq!(decode_success::<()>(""), Some(()));
        assert_eq!(decode_success::<u8>("7"), Some(7));
        assert_eq!(decode_success::<u8>("{"), None);
    }
}
