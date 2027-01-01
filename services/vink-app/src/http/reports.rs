//! User Report V1 Product and Staff routes. Route registration binds each response to one lane.
use std::net::SocketAddr;

use axum::{
    Extension, Router,
    extract::rejection::QueryRejection,
    extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, Query, Request, State},
    http::{HeaderMap, HeaderValue, header, request::Parts},
    middleware,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use tower_http::set_header::SetResponseHeaderLayer;
use uuid::Uuid;

use super::proto::{
    rfc3339, vink::staff::moderation::v1 as staff_mod_pb, vink::staff::reports::v1 as staff_pb,
};
use super::staff_emails::{self, MemberEmailStatus, ResolvedEmail};
use super::wire::{FromProto, ToProto, WireBody, WireBodyRejection, Wired, required};
use super::{Actor, ApiError, AppState, StaffAdmin, api::wire_body, client_network};
use crate::application::{
    moderation::{ModerationActionError, StaffPerson},
    reports::{
        EligibleDecision, EscalatedStatus, ReportDetail, ReportEvent, ReportResolutionOptions,
        ReportSummary, ReportTarget,
    },
};
use crate::domain::{
    ids::{CommentId, WorkId},
    moderation::DecisionReason,
    reports::{
        AllowedStaffDisposition, CommentTargetState, Disposition, ReportReviewer, ReportSubject,
        Resolution, Submission, WorkTargetState,
    },
};

const COMMUNITY: u8 = 0;
const ESCALATED: u8 = 1;
const FEEDBACK: u8 = 2;

pub(super) fn product_routes() -> Router<AppState> {
    Router::new()
        .route("/reports", post(submit))
        .route("/moderation/reports", get(queue::<COMMUNITY>))
        .route("/moderation/reports/{report_id}", get(detail::<COMMUNITY>))
        .route(
            "/moderation/reports/{report_id}/resolve",
            post(resolve::<COMMUNITY>),
        )
        .route_layer(middleware::from_fn(super::wire::negotiate))
        .layer(DefaultBodyLimit::max(32 * 1024))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

pub(super) fn staff_routes() -> Router<AppState> {
    Router::new()
        .route("/feedback", get(staff_queue::<FEEDBACK>))
        .route("/feedback/{report_id}", get(staff_detail::<FEEDBACK>))
        .route(
            "/feedback/{report_id}/resolve",
            post(staff_resolve::<FEEDBACK>),
        )
        .route("/moderation/reports", get(staff_queue::<ESCALATED>))
        .route(
            "/moderation/reports/{report_id}",
            get(staff_detail::<ESCALATED>),
        )
        .route(
            "/moderation/reports/{report_id}/resolve",
            post(staff_resolve::<ESCALATED>),
        )
        .layer(DefaultBodyLimit::max(4096))
}

struct Reviewer<const LANE: u8>(ReportReviewer);

impl<const LANE: u8> FromRequestParts<AppState> for Reviewer<LANE> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let reviewer = if LANE == COMMUNITY {
            let Actor(actor) = Actor::from_request_parts(parts, state).await?;
            ReportReviewer::Product(actor.ok_or(ApiError::Unauthenticated)?)
        } else {
            let actor = StaffAdmin::from_request_parts(parts, state)
                .await?
                .principal;
            if LANE == FEEDBACK {
                ReportReviewer::Feedback(actor)
            } else {
                ReportReviewer::Escalated(actor)
            }
        };
        Ok(Self(reviewer))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    ContentWork,
    ContentComment,
    AccountPrivacyTech,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SubmitRequest {
    pub kind: Kind,
    pub target_id: Option<Uuid>,
    pub reason: String,
    pub details: Option<String>,
    pub command_key: String,
}

impl SubmitRequest {
    pub(super) fn submission(self) -> Result<Submission, ApiError> {
        let subject = match (self.kind, self.target_id) {
            (Kind::ContentWork, Some(id)) => ReportSubject::Work(WorkId::from_uuid(id)),
            (Kind::ContentComment, Some(id)) => ReportSubject::Comment(CommentId::from_uuid(id)),
            (Kind::AccountPrivacyTech, None) => ReportSubject::Feedback,
            _ => return Err(invalid("target_id")),
        };
        Submission::parse(subject, &self.reason, self.details, &self.command_key).map_err(invalid)
    }
}

fn invalid(field: &'static str) -> ApiError {
    ApiError::Validation {
        field,
        message: format!("invalid {field}"),
    }
}

#[derive(Serialize)]
pub(super) struct ReportReceipt {
    pub report_id: Uuid,
}

async fn submit(
    State(state): State<AppState>,
    Actor(actor): Actor,
    headers: HeaderMap,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    body: Result<WireBody<SubmitRequest>, WireBodyRejection>,
) -> Result<Wired<ReportReceipt>, ApiError> {
    let actor = actor.ok_or(ApiError::Unauthenticated)?;
    let command = wire_body(body)?.submission()?;
    let network = client_network(
        &state,
        &headers,
        peer.map(|Extension(ConnectInfo(peer))| peer),
    )
    .ok_or(ApiError::DependencyUnavailable)?;
    let report_id = state
        .vink
        .submit_report(actor, network, command)
        .await
        .map_err(|error| match error {
            ModerationActionError::RateLimited(seconds) => ApiError::ReportRateLimited(seconds),
            other => other.into(),
        })?;
    Ok(Wired(ReportReceipt { report_id }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QueueParams {
    status: Option<String>,
    cursor: Option<Uuid>,
    limit: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WorkTargetStateDto {
    ReportedRevisionPublic,
    ReportedRevisionWithdrawn,
    NewerRevisionPublic,
    NotPublic,
}

impl From<WorkTargetState> for WorkTargetStateDto {
    fn from(state: WorkTargetState) -> Self {
        match state {
            WorkTargetState::ReportedRevisionPublic => Self::ReportedRevisionPublic,
            WorkTargetState::ReportedRevisionWithdrawn => Self::ReportedRevisionWithdrawn,
            WorkTargetState::NewerRevisionPublic => Self::NewerRevisionPublic,
            WorkTargetState::NotPublic => Self::NotPublic,
        }
    }
}

impl From<WorkTargetStateDto> for staff_pb::WorkTargetState {
    fn from(state: WorkTargetStateDto) -> Self {
        match state {
            WorkTargetStateDto::ReportedRevisionPublic => Self::ReportedRevisionPublic,
            WorkTargetStateDto::ReportedRevisionWithdrawn => Self::ReportedRevisionWithdrawn,
            WorkTargetStateDto::NewerRevisionPublic => Self::NewerRevisionPublic,
            WorkTargetStateDto::NotPublic => Self::NotPublic,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum CommentTargetStateDto {
    Public,
    Hidden,
    RemovedByModeration,
    RemovedByAuthor,
    PendingReview,
    Unknown,
}

impl From<CommentTargetState> for CommentTargetStateDto {
    fn from(state: CommentTargetState) -> Self {
        match state {
            CommentTargetState::Public => Self::Public,
            CommentTargetState::Hidden => Self::Hidden,
            CommentTargetState::RemovedByModeration => Self::RemovedByModeration,
            CommentTargetState::RemovedByAuthor => Self::RemovedByAuthor,
            CommentTargetState::PendingReview => Self::PendingReview,
            CommentTargetState::Unknown => Self::Unknown,
        }
    }
}

impl From<CommentTargetStateDto> for staff_pb::CommentTargetState {
    fn from(state: CommentTargetStateDto) -> Self {
        match state {
            CommentTargetStateDto::Public => Self::Public,
            CommentTargetStateDto::Hidden => Self::Hidden,
            CommentTargetStateDto::RemovedByModeration => Self::RemovedByModeration,
            CommentTargetStateDto::RemovedByAuthor => Self::RemovedByAuthor,
            CommentTargetStateDto::PendingReview => Self::PendingReview,
            CommentTargetStateDto::Unknown => Self::Unknown,
        }
    }
}

#[derive(Serialize)]
pub(super) struct ReportTargetDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_title_matches_reported_revision: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_author: Option<StaffPerson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment_author: Option<StaffPerson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_state: Option<WorkTargetStateDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment_state: Option<CommentTargetStateDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_public_path: Option<String>,
}

impl ReportTargetDto {
    fn from_target(work_id: Option<Uuid>, target: ReportTarget) -> Self {
        let work_public_path = target
            .public_work_is_readable
            .then_some(work_id)
            .flatten()
            .map(|id| {
                vink_public_url::Page::Work
                    .href(&id.to_string(), target.public_work_title.as_deref())
            });
        Self {
            work_title: target.work_title,
            work_title_matches_reported_revision: target.work_title_matches_reported_revision,
            work_author: target.work_author,
            comment_author: target.comment_author,
            work_state: target.work_state.map(Into::into),
            comment_state: target.comment_state.map(Into::into),
            work_public_path,
        }
    }
}

impl From<&ReportTargetDto> for staff_pb::ReportTarget {
    fn from(target: &ReportTargetDto) -> Self {
        Self {
            work_title: target.work_title.clone(),
            work_title_matches_reported_revision: target.work_title_matches_reported_revision,
            work_author: target.work_author.as_ref().map(Into::into),
            comment_author: target.comment_author.as_ref().map(Into::into),
            work_state: target
                .work_state
                .map(|state| staff_pb::WorkTargetState::from(state) as i32),
            comment_state: target
                .comment_state
                .map(|state| staff_pb::CommentTargetState::from(state) as i32),
            work_public_path: target.work_public_path.clone(),
        }
    }
}

#[derive(Serialize)]
pub(super) struct SummaryDto {
    pub report_id: Uuid,
    pub kind: String,
    pub work_id: Option<Uuid>,
    pub revision_id: Option<Uuid>,
    pub comment_id: Option<Uuid>,
    pub observed_version: Option<i64>,
    pub reason: String,
    pub status: String,
    pub version: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<ReportTargetDto>,
}

impl From<ReportSummary> for SummaryDto {
    fn from(row: ReportSummary) -> Self {
        let work_id = row.work_id;
        Self {
            report_id: row.id,
            kind: row.kind,
            work_id,
            revision_id: row.revision_id,
            comment_id: row.comment_id,
            observed_version: row.observed_version,
            reason: row.reason,
            status: row.status,
            version: row.version,
            created_at: row.created_at,
            target: row
                .target
                .map(|target| ReportTargetDto::from_target(work_id, target)),
        }
    }
}

#[derive(Serialize)]
pub(super) struct QueueDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports_status_filter: Option<bool>,
    pub items: Vec<SummaryDto>,
    pub next_cursor: Option<Uuid>,
}

async fn queue<const LANE: u8>(
    State(state): State<AppState>,
    Reviewer(reviewer): Reviewer<LANE>,
    params: Result<Query<QueueParams>, QueryRejection>,
) -> Result<Wired<QueueDto>, ApiError> {
    read_queue(&state, reviewer, params).await.map(Wired)
}

async fn read_queue(
    state: &AppState,
    reviewer: ReportReviewer,
    params: Result<Query<QueueParams>, QueryRejection>,
) -> Result<QueueDto, ApiError> {
    let Query(params) = params.map_err(|_| invalid("query"))?;
    let limit = params.limit.unwrap_or(20);
    if !(1..=50).contains(&limit) {
        return Err(invalid("limit"));
    }
    let escalated = matches!(reviewer, ReportReviewer::Escalated(_));
    let status = match params.status.as_deref() {
        None => None,
        Some(_) if !escalated => return Err(invalid("query")),
        Some("all") => None,
        Some("open") => Some(EscalatedStatus::Escalated),
        Some("actioned") => Some(EscalatedStatus::Actioned),
        Some("dismissed") => Some(EscalatedStatus::Dismissed),
        Some("content_changed") => Some(EscalatedStatus::ContentChanged),
        Some(_) => return Err(invalid("status")),
    };
    let mut rows = state
        .vink
        .report_queue(reviewer, status, params.cursor, i64::from(limit) + 1)
        .await?;
    let has_next = rows.len() > limit as usize;
    rows.truncate(limit as usize);
    let next_cursor = rows.last().filter(|_| has_next).map(|entry| entry.id);
    Ok(QueueDto {
        supports_status_filter: escalated.then_some(true),
        items: rows.into_iter().map(SummaryDto::from).collect(),
        next_cursor,
    })
}

#[derive(Serialize)]
struct EventDto {
    version: i64,
    disposition: String,
    actor_id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    actor: Option<StaffPerson>,
    moderator_grant_id: Option<Uuid>,
    reason: String,
    related_decision_version: Option<i64>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

impl From<ReportEvent> for EventDto {
    fn from(event: ReportEvent) -> Self {
        Self {
            version: event.version,
            disposition: event.disposition,
            actor_id: event.actor_id,
            actor: event.actor,
            moderator_grant_id: event.moderator_grant_id,
            reason: event.reason,
            related_decision_version: event.related_decision_version,
            created_at: event.created_at,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum AllowedDispositionDto {
    Dismissed,
    Actioned,
    ContentChanged,
}

impl From<AllowedStaffDisposition> for AllowedDispositionDto {
    fn from(disposition: AllowedStaffDisposition) -> Self {
        match disposition {
            AllowedStaffDisposition::Dismissed => Self::Dismissed,
            AllowedStaffDisposition::Actioned => Self::Actioned,
            AllowedStaffDisposition::ContentChanged => Self::ContentChanged,
        }
    }
}

impl From<AllowedDispositionDto> for staff_pb::ReportDisposition {
    fn from(disposition: AllowedDispositionDto) -> Self {
        match disposition {
            AllowedDispositionDto::Dismissed => Self::Dismissed,
            AllowedDispositionDto::Actioned => Self::Actioned,
            AllowedDispositionDto::ContentChanged => Self::ContentChanged,
        }
    }
}

#[derive(Serialize)]
struct EligibleDecisionDto {
    decision_version: i64,
    action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    actor_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    actor: Option<StaffPerson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    actor_role: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
}

impl From<EligibleDecision> for EligibleDecisionDto {
    fn from(decision: EligibleDecision) -> Self {
        Self {
            decision_version: decision.decision_version,
            action: decision.action,
            actor_id: decision.actor_id,
            actor: decision.actor,
            actor_role: decision.actor_role,
            occurred_at: decision.occurred_at,
        }
    }
}

#[derive(Serialize)]
struct ResolutionOptionsDto {
    allowed_dispositions: Vec<AllowedDispositionDto>,
    eligible_decisions: Vec<EligibleDecisionDto>,
}

impl From<ReportResolutionOptions> for ResolutionOptionsDto {
    fn from(options: ReportResolutionOptions) -> Self {
        Self {
            allowed_dispositions: options
                .allowed_dispositions
                .into_iter()
                .map(Into::into)
                .collect(),
            eligible_decisions: options
                .eligible_decisions
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

#[derive(Serialize)]
pub(super) struct StaffDetailDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    work_author_email: Option<ResolvedEmail>,
    #[serde(skip_serializing_if = "Option::is_none")]
    comment_author_email: Option<ResolvedEmail>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    new_revision_published_at: Option<OffsetDateTime>,
    reporter_id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    reporter: Option<StaffPerson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reporter_email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reporter_email_status: Option<MemberEmailStatus>,
    details: Option<String>,
    history: Vec<EventDto>,
    resolution_options: ResolutionOptionsDto,
}

#[derive(Serialize)]
pub(super) struct DetailDto {
    #[serde(flatten)]
    pub report: SummaryDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub staff: Option<StaffDetailDto>,
}

impl From<ReportDetail> for DetailDto {
    fn from(row: ReportDetail) -> Self {
        Self {
            report: row.summary.into(),
            staff: row.staff.map(|staff| StaffDetailDto {
                reporter_id: staff.reporter_id,
                reporter: staff.reporter,
                work_author_email: None,
                comment_author_email: None,
                new_revision_published_at: staff.new_revision_published_at,
                reporter_email: None,
                reporter_email_status: None,
                details: staff.details,
                history: staff.history.into_iter().map(EventDto::from).collect(),
                resolution_options: staff.resolution_options.into(),
            }),
        }
    }
}

fn report_id(raw: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(raw).map_err(|_| ApiError::NotFound)
}

async fn detail<const LANE: u8>(
    State(state): State<AppState>,
    Reviewer(reviewer): Reviewer<LANE>,
    Path(raw): Path<String>,
) -> Result<Wired<DetailDto>, ApiError> {
    read_detail(&state, reviewer, &raw).await.map(Wired)
}

async fn read_detail(
    state: &AppState,
    reviewer: ReportReviewer,
    raw: &str,
) -> Result<DetailDto, ApiError> {
    let row = state.vink.report_detail(reviewer, report_id(raw)?).await?;
    Ok(row.into())
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Outcome {
    Dismissed,
    Actioned,
    Escalated,
    ContentChanged,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResolveRequest {
    pub expected_version: i64,
    pub disposition: Outcome,
    pub reason: String,
    pub related_decision_version: Option<i64>,
}

impl ResolveRequest {
    pub(super) fn resolution(self) -> Result<Resolution, ApiError> {
        let disposition = match (self.disposition, self.related_decision_version) {
            (Outcome::Dismissed, None) => Disposition::Dismissed,
            (Outcome::Actioned, version) => Disposition::Actioned(version),
            (Outcome::Escalated, None) => Disposition::Escalated,
            (Outcome::ContentChanged, None) => Disposition::ContentChanged,
            _ => return Err(invalid("related_decision_version")),
        };
        Ok(Resolution {
            expected_version: self.expected_version,
            disposition,
            reason: DecisionReason::parse(&self.reason).map_err(|_| invalid("reason"))?,
        })
    }
}

#[derive(Serialize)]
pub(super) struct ResolutionDto {
    pub report_id: Uuid,
    pub status: &'static str,
    pub version: i64,
}

async fn resolve<const LANE: u8>(
    State(state): State<AppState>,
    Reviewer(reviewer): Reviewer<LANE>,
    Path(raw): Path<String>,
    body: Result<WireBody<ResolveRequest>, WireBodyRejection>,
) -> Result<Wired<ResolutionDto>, ApiError> {
    let report_id = report_id(&raw)?;
    resolve_report(&state, reviewer, report_id, wire_body(body)?)
        .await
        .map(Wired)
}

async fn resolve_report(
    state: &AppState,
    reviewer: ReportReviewer,
    report_id: Uuid,
    request: ResolveRequest,
) -> Result<ResolutionDto, ApiError> {
    let resolution = request.resolution()?;
    let status = resolution.disposition.status();
    let version = state
        .vink
        .resolve_report(reviewer, report_id, resolution)
        .await?;
    Ok(ResolutionDto {
        report_id,
        status,
        version,
    })
}

#[derive(Serialize, Deserialize)]
#[serde(transparent)]
struct StaffWire<T>(T);

impl FromProto for StaffWire<ResolveRequest> {
    type Proto = staff_pb::ResolveReportRequest;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        let disposition = match staff_pb::ReportDisposition::try_from(value.disposition) {
            Ok(staff_pb::ReportDisposition::Dismissed) => Outcome::Dismissed,
            Ok(staff_pb::ReportDisposition::Actioned) => Outcome::Actioned,
            Ok(staff_pb::ReportDisposition::ContentChanged) => Outcome::ContentChanged,
            _ => return Err(invalid("disposition")),
        };
        Ok(Self(ResolveRequest {
            expected_version: required(value.expected_version, "expected_version")?,
            disposition,
            reason: required(value.reason, "reason")?,
            related_decision_version: value.related_decision_version,
        }))
    }
}

impl From<&SummaryDto> for staff_pb::ReportSummary {
    fn from(item: &SummaryDto) -> Self {
        Self {
            report_id: item.report_id.to_string(),
            kind: item.kind.clone(),
            work_id: item.work_id.map(|id| id.to_string()),
            revision_id: item.revision_id.map(|id| id.to_string()),
            comment_id: item.comment_id.map(|id| id.to_string()),
            observed_version: item.observed_version,
            reason: item.reason.clone(),
            status: item.status.clone(),
            version: item.version,
            created_at: rfc3339(item.created_at),
            target: item.target.as_ref().map(Into::into),
        }
    }
}

impl ToProto for StaffWire<QueueDto> {
    type Proto = staff_pb::ReportQueue;

    fn to_proto(&self) -> Self::Proto {
        staff_pb::ReportQueue {
            supports_status_filter: self.0.supports_status_filter,
            items: self.0.items.iter().map(Into::into).collect(),
            next_cursor: self.0.next_cursor.map(|id| id.to_string()),
        }
    }
}

impl From<&ResolvedEmail> for staff_pb::staff_report_data::AuthorEmail {
    fn from(email: &ResolvedEmail) -> Self {
        Self {
            address: email.address.clone(),
            status: staff_mod_pb::MemberEmailStatus::from(email.status) as i32,
            is_bot: email.is_bot,
        }
    }
}

impl ToProto for StaffWire<DetailDto> {
    type Proto = staff_pb::ReportDetail;

    fn to_proto(&self) -> Self::Proto {
        staff_pb::ReportDetail {
            report: Some((&self.0.report).into()),
            staff: self
                .0
                .staff
                .as_ref()
                .map(|staff| staff_pb::StaffReportData {
                    work_author_email: staff.work_author_email.as_ref().map(Into::into),
                    comment_author_email: staff.comment_author_email.as_ref().map(Into::into),
                    new_revision_published_at: staff.new_revision_published_at.map(rfc3339),
                    reporter_id: staff.reporter_id.to_string(),
                    reporter: staff.reporter.as_ref().map(Into::into),
                    reporter_email: staff.reporter_email.clone(),
                    reporter_email_status: staff
                        .reporter_email_status
                        .map(|status| staff_mod_pb::MemberEmailStatus::from(status) as i32),
                    details: staff.details.clone(),
                    history: staff
                        .history
                        .iter()
                        .map(|event| staff_pb::ReportEvent {
                            version: event.version,
                            disposition: event.disposition.clone(),
                            actor_id: event.actor_id.to_string(),
                            moderator_grant_id: event.moderator_grant_id.map(|id| id.to_string()),
                            reason: event.reason.clone(),
                            related_decision_version: event.related_decision_version,
                            created_at: rfc3339(event.created_at),
                            actor: event.actor.as_ref().map(Into::into),
                        })
                        .collect(),
                    resolution_options: Some(staff_pb::ReportResolutionOptions {
                        allowed_dispositions: staff
                            .resolution_options
                            .allowed_dispositions
                            .iter()
                            .map(|d| staff_pb::ReportDisposition::from(*d) as i32)
                            .collect(),
                        eligible_decisions: staff
                            .resolution_options
                            .eligible_decisions
                            .iter()
                            .map(|decision| staff_pb::EligibleDecision {
                                decision_version: decision.decision_version,
                                action: decision.action.clone(),
                                actor_id: decision.actor_id.map(|id| id.to_string()),
                                actor: decision.actor.as_ref().map(Into::into),
                                actor_role: decision.actor_role.clone(),
                                occurred_at: rfc3339(decision.occurred_at),
                            })
                            .collect(),
                    }),
                }),
        }
    }
}

impl ToProto for StaffWire<ResolutionDto> {
    type Proto = staff_pb::ReportResolution;

    fn to_proto(&self) -> Self::Proto {
        staff_pb::ReportResolution {
            report_id: self.0.report_id.to_string(),
            status: self.0.status.into(),
            version: self.0.version,
        }
    }
}

async fn staff_queue<const LANE: u8>(
    State(state): State<AppState>,
    Reviewer(reviewer): Reviewer<LANE>,
    params: Result<Query<QueueParams>, QueryRejection>,
) -> Result<Wired<StaffWire<QueueDto>>, ApiError> {
    read_queue(&state, reviewer, params)
        .await
        .map(|queue| Wired(StaffWire(queue)))
}

async fn staff_detail<const LANE: u8>(
    State(state): State<AppState>,
    Reviewer(reviewer): Reviewer<LANE>,
    Path(raw): Path<String>,
    request: Request,
) -> Result<Wired<StaffWire<DetailDto>>, ApiError> {
    let (parts, _) = request.into_parts();
    let (ReportReviewer::Feedback(actor) | ReportReviewer::Escalated(actor)) = reviewer else {
        return Err(ApiError::StaffIneligible);
    };
    let mut detail = read_detail(&state, reviewer, &raw).await?;
    if let Some(staff) = detail.staff.as_mut() {
        // Only identities in the disclosed projection may be enriched. Never recover
        // an owner from work_id or an event when MOD-15 suppressed the target.
        let target = detail.report.target.as_ref();
        let work = target
            .and_then(|t| t.work_author.as_ref())
            .map(|p| p.principal_id);
        let comment = target
            .and_then(|t| t.comment_author.as_ref())
            .map(|p| p.principal_id);
        let mut ids = vec![staff.reporter_id];
        ids.extend(work);
        ids.extend(comment);
        let resolved = staff_emails::resolve_for_staff_admin(&state, &parts, actor, &ids).await?;
        let lookup = |id| {
            resolved
                .get(&id)
                .cloned()
                .unwrap_or_else(ResolvedEmail::unavailable)
        };
        staff.work_author_email = work.map(lookup);
        staff.comment_author_email = comment.map(lookup);
        let email = lookup(staff.reporter_id);
        staff.reporter_email = email.address;
        staff.reporter_email_status = Some(email.status);
    }
    Ok(Wired(StaffWire(detail)))
}

async fn staff_resolve<const LANE: u8>(
    State(state): State<AppState>,
    Reviewer(reviewer): Reviewer<LANE>,
    Path(raw): Path<String>,
    body: Result<WireBody<StaffWire<ResolveRequest>>, WireBodyRejection>,
) -> Result<Wired<StaffWire<ResolutionDto>>, ApiError> {
    let report_id = report_id(&raw)?;
    let StaffWire(body) = wire_body(body)?;
    resolve_report(&state, reviewer, report_id, body)
        .await
        .map(|resolved| Wired(StaffWire(resolved)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use time::macros::datetime;

    const REPORT: Uuid = uuid::uuid!("a0000000-0000-7000-8000-000000000001");
    const FEEDBACK_REPORT: Uuid = uuid::uuid!("a0000000-0000-7000-8000-000000000002");
    const COMMENT_REPORT: Uuid = uuid::uuid!("a0000000-0000-7000-8000-000000000003");
    const WORK: Uuid = uuid::uuid!("33333333-3333-4333-8333-333333333333");
    const REVISION: Uuid = uuid::uuid!("44444444-4444-4444-8444-444444444444");
    const COMMENT: Uuid = uuid::uuid!("55555555-5555-4555-8555-555555555555");

    fn fixture(name: &str) -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("contracts/http/v1/fixtures")
            .join(name);
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    fn work() -> SummaryDto {
        SummaryDto {
            report_id: REPORT,
            kind: "content_work".into(),
            work_id: Some(WORK),
            revision_id: Some(REVISION),
            comment_id: None,
            observed_version: Some(2),
            reason: "spam".into(),
            status: "open".into(),
            version: 1,
            created_at: datetime!(2026-12-04 12:00 UTC),
            target: None,
        }
    }

    #[test]
    fn reports_provider_fixtures_cover_intake_and_separate_read_projections() {
        for (name, target, reason) in [
            ("work", Some(WORK), "spam"),
            ("comment", Some(COMMENT), "harassment"),
            ("feedback", None, "privacy"),
        ] {
            let raw = fixture(&format!("reports.submit.{name}.json"));
            let cmd = serde_json::from_value::<SubmitRequest>(raw)
                .unwrap()
                .submission()
                .unwrap();
            assert_eq!(cmd.subject_id(), target);
            assert_eq!(cmd.reason(), reason);
        }
        assert_eq!(
            json!(ReportReceipt { report_id: REPORT }),
            fixture("reports.receipt.json")
        );
        assert_eq!(
            json!(DetailDto {
                report: work(),
                staff: None
            }),
            fixture("reports.product.detail.json")
        );
        let mut comment = work();
        comment.report_id = COMMENT_REPORT;
        comment.kind = "content_comment".into();
        comment.revision_id = None;
        comment.comment_id = Some(COMMENT);
        comment.reason = "harassment".into();
        assert_eq!(
            json!(QueueDto {
                supports_status_filter: None,
                items: vec![comment],
                next_cursor: Some(COMMENT_REPORT)
            }),
            fixture("reports.product.page.json")
        );
        let reporter = uuid::uuid!("22222222-2222-4222-8222-222222222222");
        use crate::http::proto_fixtures::{avatar, person};
        let named_reporter = person(&reporter.to_string(), "Bạn đọc thử", "ban-doc-thu", None);
        let mut feedback = work();
        feedback.report_id = FEEDBACK_REPORT;
        feedback.kind = "account_privacy_tech".into();
        feedback.work_id = None;
        feedback.revision_id = None;
        feedback.observed_version = None;
        feedback.reason = "privacy".into();
        let staff_feedback = DetailDto {
            report: feedback,
            staff: Some(StaffDetailDto {
                reporter_id: reporter,
                reporter: Some(named_reporter.clone()),
                reporter_email: Some("ban-doc-thu@example.test".into()),
                reporter_email_status: Some(MemberEmailStatus::Verified),
                work_author_email: None,
                comment_author_email: None,
                new_revision_published_at: None,
                details: Some("Xin kiểm tra quyền riêng tư".into()),
                history: vec![],
                resolution_options: ResolutionOptionsDto {
                    allowed_dispositions: vec![
                        AllowedDispositionDto::Actioned,
                        AllowedDispositionDto::Dismissed,
                    ],
                    eligible_decisions: vec![],
                },
            }),
        };
        let mut escalated = work();
        escalated.status = "escalated".into();
        escalated.version = 2;
        escalated.target = Some(ReportTargetDto {
            work_title: Some("[Mẫu] Mưa trên phố cũ".into()),
            work_title_matches_reported_revision: Some(true),
            work_author: Some(person(
                "11111111-1111-4111-8111-111111111111",
                "Tác giả thử",
                "tac-gia-thu",
                None,
            )),
            comment_author: None,
            work_state: Some(WorkTargetStateDto::ReportedRevisionPublic),
            comment_state: None,
            work_public_path: Some(
                "/w/33333333-3333-4333-8333-333333333333/mau-mua-tren-pho-cu".into(),
            ),
        });
        let staff_escalated = DetailDto {
            report: escalated,
            staff: Some(StaffDetailDto {
                reporter_id: reporter,
                reporter: Some(named_reporter),
                reporter_email: Some("ban-doc-thu@example.test".into()),
                reporter_email_status: Some(MemberEmailStatus::Verified),
                work_author_email: Some(ResolvedEmail::verified("tac-gia-thu@example.test".into())),
                comment_author_email: None,
                new_revision_published_at: None,
                details: Some("Thông tin bổ sung".into()),
                history: vec![EventDto {
                    version: 2,
                    disposition: "escalated".into(),
                    actor_id: uuid::uuid!("66666666-6666-4666-8666-666666666666"),
                    actor: Some(person(
                        "66666666-6666-4666-8666-666666666666",
                        "Kiểm duyệt thử",
                        "kiem-duyet-thu",
                        Some(avatar()),
                    )),
                    moderator_grant_id: Some(uuid::uuid!("77777777-7777-4777-8777-777777777777")),
                    reason: "Cần Staff xem thêm".into(),
                    related_decision_version: None,
                    created_at: datetime!(2026-12-04 12:01 UTC),
                }],
                resolution_options: ResolutionOptionsDto {
                    allowed_dispositions: vec![AllowedDispositionDto::Dismissed],
                    eligible_decisions: vec![],
                },
            }),
        };
        for (lane, detail) in [("feedback", staff_feedback), ("escalated", staff_escalated)] {
            assert_eq!(
                json!(&detail),
                fixture(&format!("reports.staff.{lane}.detail.json"))
            );
            let detail = StaffWire(detail);
            crate::http::proto_fixtures::assert_pb(
                &format!("reports.staff.{lane}.detail.pb"),
                &detail,
            );
            let queue = StaffWire(QueueDto {
                supports_status_filter: (lane == "escalated").then_some(true),
                items: vec![detail.0.report],
                next_cursor: None,
            });
            assert_eq!(
                json!(&queue),
                fixture(&format!("reports.staff.{lane}.page.json"))
            );
            crate::http::proto_fixtures::assert_pb(
                &format!("reports.staff.{lane}.page.pb"),
                &queue,
            );
        }
    }

    #[test]
    fn target_projection_keeps_product_clean_and_encodes_comment_and_suppressed_states() {
        use crate::http::proto_fixtures::person;
        use prost::Message;

        // Product summary omits `target` completely.
        let product_json = json!(work());
        assert!(product_json.get("target").is_none());

        // Comment target encodes both authors and comment_state in JSON and Protobuf.
        let mut comment_summary = work();
        comment_summary.kind = "content_comment".into();
        comment_summary.revision_id = None;
        comment_summary.comment_id = Some(COMMENT);
        comment_summary.target = Some(ReportTargetDto {
            work_title: Some("Một ngày tháng Ba".into()),
            work_title_matches_reported_revision: None,
            work_author: Some(person(
                "11111111-1111-4111-8111-111111111111",
                "Lê Thu Trang",
                "le-thu-trang",
                None,
            )),
            comment_author: Some(person(
                "22222222-2222-4222-8222-222222222222",
                "Thanh Hà",
                "thanh-ha",
                None,
            )),
            work_state: None,
            comment_state: Some(CommentTargetStateDto::Hidden),
            work_public_path: Some(
                "/w/33333333-3333-4333-8333-333333333333/mot-ngay-thang-ba".into(),
            ),
        });
        let comment_json = json!(&comment_summary);
        assert_eq!(comment_json["target"]["comment_state"], "hidden");
        assert_eq!(comment_json["target"]["work_title"], "Một ngày tháng Ba");
        assert!(comment_json["target"].get("work_state").is_none());
        let comment_pb = staff_pb::ReportSummary::from(&comment_summary).encode_to_vec();
        let decoded = staff_pb::ReportSummary::decode(comment_pb.as_slice()).unwrap();
        let decoded_target = decoded.target.unwrap();
        assert_eq!(
            decoded_target.comment_state(),
            staff_pb::CommentTargetState::Hidden
        );
        assert_eq!(
            decoded_target.comment_author.unwrap().display_name,
            "Thanh Hà"
        );
        assert_eq!(
            decoded_target.work_author.unwrap().display_name,
            "Lê Thu Trang"
        );

        // Suppressed (MOD-15) work omits title, authors, matches flag and public path.
        let mut suppressed = work();
        suppressed.target = Some(ReportTargetDto {
            work_title: None,
            work_title_matches_reported_revision: None,
            work_author: None,
            comment_author: None,
            work_state: Some(WorkTargetStateDto::NotPublic),
            comment_state: None,
            work_public_path: None,
        });
        let suppressed_json = json!(&suppressed);
        assert_eq!(
            suppressed_json["target"],
            json!({ "work_state": "not_public" })
        );
        let suppressed_pb = staff_pb::ReportSummary::from(&suppressed).encode_to_vec();
        let decoded_suppressed = staff_pb::ReportSummary::decode(suppressed_pb.as_slice())
            .unwrap()
            .target
            .unwrap();
        assert_eq!(
            decoded_suppressed.work_state(),
            staff_pb::WorkTargetState::NotPublic
        );
        assert!(decoded_suppressed.work_title.is_none());
        assert!(decoded_suppressed.work_author.is_none());
        assert!(decoded_suppressed.work_public_path.is_none());
    }

    #[tokio::test]
    async fn reports_content_changed_refusal_uses_each_surface_encoder() {
        use crate::http::wire::{negotiate, negotiate_staff};
        use axum::{body::Body, http::StatusCode};
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let refusal = || async { ApiError::CaseConflict("report_content_changed_ineligible") };
        let product = Router::new()
            .route("/", post(refusal))
            .layer(middleware::from_fn(negotiate));
        let staff = Router::new()
            .route("/", post(refusal))
            .layer(middleware::from_fn(negotiate_staff));
        for (router, prefix) in [(product, ""), (staff, "staff.")] {
            let request = Request::post("/")
                .header(header::ACCEPT, "application/protobuf")
                .body(Body::empty())
                .unwrap();
            let response = router.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::CONFLICT);
            assert_eq!(
                response.headers()[header::CONTENT_TYPE],
                "application/protobuf"
            );
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            crate::http::proto_fixtures::assert_bytes(
                &format!("{prefix}error.report_content_changed_ineligible.pb"),
                &bytes,
            );
        }
    }

    #[test]
    fn reports_resolution_and_refusal_fixtures_match_provider() {
        for (prefix, id, state, version) in [
            ("reports.resolve", REPORT, "escalated", 2),
            (
                "reports.staff.feedback.resolve",
                FEEDBACK_REPORT,
                "actioned",
                2,
            ),
            ("reports.staff.escalated.resolve", REPORT, "actioned", 3),
        ] {
            let raw = fixture(&format!("{prefix}.request.json"));
            let resolution = serde_json::from_value::<ResolveRequest>(raw)
                .unwrap()
                .resolution()
                .unwrap();
            assert_eq!(resolution.disposition.status(), state);
            assert_eq!(resolution.expected_version + 1, version);
            assert_eq!(
                json!(ResolutionDto {
                    report_id: id,
                    status: state,
                    version
                }),
                fixture(&format!("{prefix}.response.json"))
            );
        }
        for (name, error) in [
            ("not_found", ApiError::NotFound),
            ("unauthenticated", ApiError::Unauthenticated),
            ("reports_rate_limited", ApiError::ReportRateLimited(5)),
            (
                "report_key_reused",
                ApiError::CaseConflict("idempotency_key_reused"),
            ),
            (
                "report_version_stale",
                ApiError::CaseConflict("report_version_stale"),
            ),
            (
                "report_decision_mismatch",
                ApiError::CaseConflict("report_decision_mismatch"),
            ),
            (
                "report_content_changed_ineligible",
                ApiError::CaseConflict("report_content_changed_ineligible"),
            ),
        ] {
            assert_eq!(
                json!(error.envelope()),
                fixture(&format!("error.{name}.json"))
            );
        }
        // Reject related_decision_version when closing as content_changed (AC-04).
        let rejected = ResolveRequest {
            expected_version: 2,
            disposition: Outcome::ContentChanged,
            reason: "Tác giả đã chuyển bài sang riêng tư".into(),
            related_decision_version: Some(3),
        }
        .resolution();
        assert!(matches!(
            rejected,
            Err(ApiError::Validation {
                field: "related_decision_version",
                ..
            })
        ));
        let ok = ResolveRequest {
            expected_version: 2,
            disposition: Outcome::ContentChanged,
            reason: "Tác giả đã chuyển bài sang riêng tư".into(),
            related_decision_version: None,
        }
        .resolution()
        .unwrap();
        assert_eq!(ok.disposition, Disposition::ContentChanged);
    }
}
