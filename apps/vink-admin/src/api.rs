//! The Staff client: same-origin requests to the App's Staff entrance, and nothing else.
//!
//! Every request is same-origin (the browser sends the host-only `__Host-vink_staff_session`
//! cookie itself and the App checks `Origin`), `no-store`, bounded by the auth package's
//! deadline and limited to `/api/v1/staff/`. Secrets live only in the request body that consumes
//! them. The App decides every refusal; this module only names it for the person.

use prost::Message;
use serde::Serialize;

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
pub const MEMBERS: &str = "/api/v1/staff/members";
pub const GROUPS: &str = "/api/v1/staff/moderation/groups";
pub const ADMIN_SEATS: &str = "/api/v1/staff/admin-seats";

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
    #[serde(rename = "qualified_#182")]
    Qualified182,
}

#[derive(Debug, serde::Deserialize, serde::Serialize)]
pub struct AutomationPolicyChange {
    pub work_review_policy: WorkReviewPolicy,
    pub expected_version: i64,
    pub reason: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct SystemAuditPage {
    pub items: Vec<SystemAuditEvent>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub struct SystemAuditEvent {
    pub occurred_at: String,
    pub actor_id: Option<String>,
    pub action_kind: String,
    pub target_type: String,
    pub target_id: Option<String>,
    pub related_id: Option<String>,
    pub result: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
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
}

#[derive(Debug, serde::Deserialize)]
pub struct StaffReportQueue {
    pub items: Vec<StaffReportSummary>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub struct StaffReportDetail {
    #[serde(flatten)]
    pub report: StaffReportSummary,
    pub staff: StaffReportData,
}

#[derive(Debug, serde::Deserialize)]
pub struct StaffReportData {
    pub reporter_id: String,
    pub details: Option<String>,
    pub history: Vec<StaffReportEvent>,
}

#[derive(Debug, serde::Deserialize)]
pub struct StaffReportEvent {
    pub version: i64,
    pub disposition: String,
    pub actor_id: String,
    pub moderator_grant_id: Option<String>,
    pub reason: String,
    pub related_decision_version: Option<i64>,
    pub created_at: String,
}

#[derive(Debug, PartialEq, Eq, serde::Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StaffReportDisposition {
    Dismissed,
    Actioned,
}

#[derive(Debug, serde::Deserialize, Serialize)]
pub struct ResolveStaffReport {
    pub expected_version: i64,
    pub disposition: StaffReportDisposition,
    pub reason: String,
    pub related_decision_version: Option<i64>,
}

#[derive(Debug, serde::Deserialize)]
pub struct StaffReportResolution {
    pub report_id: String,
    pub status: String,
    pub version: i64,
}

#[derive(Debug, serde::Deserialize)]
pub struct SystemStatus {
    pub automation: Automation,
    pub outbox_dead_count: i64,
    pub staff: StaffConfigPosture,
}

#[derive(Debug, serde::Deserialize)]
pub struct StaffConfigPosture {
    pub sign_in_enabled: bool,
    pub reauthentication_window_seconds: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct MemberPage {
    pub items: Vec<Member>,
    pub next_cursor: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Member {
    pub principal_id: String,
    pub display_name: String,
    pub handle: Option<String>,
    pub standing: String,
    pub admin_seat: bool,
    pub is_moderator: bool,
    pub appointment_id: Option<String>,
    pub appointment_expires_at: Option<String>,
    pub grant_ids: Vec<String>,
    pub group_ids: Vec<String>,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LastSeatReauthRequest<'a> {
    pub username: &'a str,
    pub password: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberLookup {
    Found(Member),
    NotFound,
    ScanLimitReached,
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
            (403, _) => Self::Forbidden,
            (404, _) => Self::NotFound,
            (409, Some("challenge_closed")) => Self::ChallengeClosed,
            (409, Some("last_seat_confirmation_required")) => Self::LastSeatConfirmationRequired,
            (409, Some("duplicate_grant")) => Self::DuplicateGrant,
            (409, Some("appointment_not_renewable")) => Self::AppointmentNotRenewable,
            (409, Some("already_seated")) => Self::AlreadySeated,
            (409, Some("not_last_seat")) => Self::NotLastSeat,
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
                | Self::Conflict
        )
    }

    /// Vietnamese copy for the person. Recovery stays with the caller.
    pub fn message(&self) -> String {
        match self {
            Self::Unauthenticated => "Phiên quản trị đã kết thúc. Hãy đăng nhập lại.".into(),
            Self::InvalidCredentials => "Tên đăng nhập hoặc mật khẩu không đúng.".into(),
            Self::Ineligible => "Tài khoản này không có quyền quản trị Vink.".into(),
            Self::Reauthenticate => {
                "Thao tác này cần xác thực lại. Nhập mật khẩu và mã email để tiếp tục.".into()
            }
            Self::AccountDisabled => "Tài khoản này đã bị vô hiệu hóa.".into(),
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
            Self::Conflict => {
                "Dữ liệu vừa thay đổi. Hãy xem lại trạng thái trước khi xác nhận.".into()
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
        let value = proto::moderation::AutomationState::decode(bytes).ok()?;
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
                "qualified_#182" => EvaluatorReadiness::Qualified182,
                _ => return None,
            }),
            work_routing: Some(value.work_routing),
        })
    }
}

/// One Staff request using the existing JSON contract.
pub async fn request<B: Serialize, T: DeserializeOwned>(
    method: &str,
    path: &str,
    body: Option<&B>,
) -> Result<T, Failure> {
    send(method, path, body, None, |_, _| None).await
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
            display_name: value.display_name,
            handle: value.handle,
            standing: value.standing,
            admin_seat: value.admin_seat,
            is_moderator: value.is_moderator,
            appointment_id: value.appointment_id,
            appointment_expires_at: value.appointment_expires_at,
            grant_ids: value.grant_ids,
            group_ids: value.group_ids,
        }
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
            username: Some(self.username.into()),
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

/// CHOICE-01 (A-03): resolves an exact `principal_id` using `GET /api/v1/staff/members` without a
/// separate detail endpoint. Uses an optional query hint first (up to 10 pages), then scans the
/// UUID-ordered directory (up to 20 pages / 2,000 members, stopping early once past `principal_id`).
pub async fn find_member_by_id(
    principal_id: &str,
    hint_q: Option<&str>,
) -> Result<MemberLookup, Failure> {
    const MAX_HINT_PAGES: usize = 10;
    const MAX_SCAN_PAGES: usize = 20;

    if let Some(hint) = hint_q.map(str::trim).filter(|h| !h.is_empty()) {
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_HINT_PAGES {
            let page = list_members(hint, cursor.as_deref(), Some(100)).await?;
            if let Some(member) = page
                .items
                .into_iter()
                .find(|m| m.principal_id == principal_id)
            {
                return Ok(MemberLookup::Found(member));
            }
            match page.next_cursor {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
    }

    let mut cursor: Option<String> = None;
    for _ in 0..MAX_SCAN_PAGES {
        let page = list_members("", cursor.as_deref(), Some(100)).await?;
        let past_target = page.items.last().is_some_and(|last| {
            last.principal_id.len() == principal_id.len()
                && last.principal_id.as_str() > principal_id
        });
        if let Some(member) = page
            .items
            .into_iter()
            .find(|m| m.principal_id == principal_id)
        {
            return Ok(MemberLookup::Found(member));
        }
        if past_target {
            return Ok(MemberLookup::NotFound);
        }
        match page.next_cursor {
            Some(next) => cursor = Some(next),
            None => return Ok(MemberLookup::NotFound),
        }
    }
    Ok(MemberLookup::ScanLimitReached)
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
    username: &str,
    password: &str,
) -> Result<ChallengeSent, Failure> {
    let path = format!(
        "{ADMIN_SEATS}/{}/reauth",
        encode_query_component(principal_id)
    );
    let body = LastSeatReauthRequest { username, password };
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

#[derive(Debug, serde::Deserialize)]
pub struct CommentDecision {
    pub comment_id: String,
    pub review: String,
    pub removed: bool,
    pub version: i64,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct WorkPostReview {
    pub expected_revision_id: String,
    pub expected_decision_version: i64,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct CommentPostReview {
    pub expected_version: i64,
}

/// Result of withdrawing the exact public revision at the observed decision version.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct UnpublishedWork {
    pub work_id: String,
    pub revision_id: String,
    pub decision_version: i64,
}

#[derive(Debug, serde::Deserialize)]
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

#[derive(Debug, serde::Deserialize)]
pub struct AppealPage {
    pub items: Vec<Appeal>,
    pub next_cursor: Option<String>,
    pub authority_key: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct AppealDetail {
    pub appeal: Appeal,
    pub title: String,
    pub document: AppealDocument,
}

#[derive(Debug, serde::Deserialize)]
pub struct AppealDocument {
    pub format: String,
    pub source: String,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct ConcludeAppeal {
    pub expected_decision_version: i64,
    pub verdict: AppealVerdict,
    pub reason: String,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppealVerdict {
    Uphold,
    Reverse,
}

#[derive(Debug, serde::Deserialize)]
pub struct ModerationHistory {
    pub work_id: String,
    pub comment_id: Option<String>,
    pub events: Vec<ModerationEvent>,
}

#[derive(Debug, serde::Deserialize)]
pub struct ModerationEvent {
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

#[derive(Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModerationSource {
    AiReal,
    AiMock,
    Human,
    System,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct CorrectWork {
    pub expected_decision_version: i64,
    pub verdict: CorrectionVerdict,
    pub reason: String,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrectionVerdict {
    Approved,
    Rejected,
}

#[derive(Debug, serde::Deserialize)]
pub struct WorkCorrection {
    pub work_id: String,
    pub revision_id: String,
    pub decision_version: i64,
    pub outcome: String,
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
    }

    fn code(name: &str) -> Option<String> {
        error_code(&std::fs::read_to_string(format!("{FIXTURES}/{name}")).unwrap())
    }

    /// The App owns the error envelopes; this client reads only `error.code`.
    #[test]
    fn app_owned_error_envelopes_map_to_distinct_failures() {
        for (status, name, expected) in [
            (403, "error.staff_ineligible.json", Failure::Ineligible),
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
    fn an_empty_success_body_is_a_lawful_unit() {
        assert_eq!(decode_success::<()>(""), Some(()));
        assert_eq!(decode_success::<u8>("7"), Some(7));
        assert_eq!(decode_success::<u8>("{"), None);
    }
}
