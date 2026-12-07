//! User Report V1 Product and Staff routes. Route registration binds each response to one lane.
use std::net::SocketAddr;

use axum::{
    Extension, Router,
    extract::rejection::QueryRejection,
    extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, Query, State},
    http::{HeaderMap, HeaderValue, header, request::Parts},
    middleware,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use tower_http::set_header::SetResponseHeaderLayer;
use uuid::Uuid;

use super::wire::{WireBody, WireBodyRejection, Wired};
use super::{Actor, ApiError, AppState, StaffAdmin, api::wire_body, client_network};
use crate::application::{
    moderation::ModerationActionError,
    reports::{ReportDetail, ReportEvent, ReportSummary},
};
use crate::domain::{
    ids::{CommentId, WorkId},
    moderation::DecisionReason,
    reports::{Disposition, ReportReviewer, ReportSubject, Resolution, Submission},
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
        .route("/feedback", get(queue::<FEEDBACK>))
        .route("/feedback/{report_id}", get(detail::<FEEDBACK>))
        .route("/feedback/{report_id}/resolve", post(resolve::<FEEDBACK>))
        .route("/moderation/reports", get(queue::<ESCALATED>))
        .route("/moderation/reports/{report_id}", get(detail::<ESCALATED>))
        .route(
            "/moderation/reports/{report_id}/resolve",
            post(resolve::<ESCALATED>),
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
    cursor: Option<Uuid>,
    limit: Option<u32>,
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
}

impl From<ReportSummary> for SummaryDto {
    fn from(row: ReportSummary) -> Self {
        Self {
            report_id: row.id,
            kind: row.kind,
            work_id: row.work_id,
            revision_id: row.revision_id,
            comment_id: row.comment_id,
            observed_version: row.observed_version,
            reason: row.reason,
            status: row.status,
            version: row.version,
            created_at: row.created_at,
        }
    }
}

#[derive(Serialize)]
pub(super) struct QueueDto {
    pub items: Vec<SummaryDto>,
    pub next_cursor: Option<Uuid>,
}

async fn queue<const LANE: u8>(
    State(state): State<AppState>,
    Reviewer(reviewer): Reviewer<LANE>,
    params: Result<Query<QueueParams>, QueryRejection>,
) -> Result<Wired<QueueDto>, ApiError> {
    let Query(params) = params.map_err(|_| invalid("query"))?;
    let limit = params.limit.unwrap_or(20);
    if !(1..=50).contains(&limit) {
        return Err(invalid("limit"));
    }
    let mut rows = state
        .vink
        .report_queue(reviewer, params.cursor, i64::from(limit) + 1)
        .await?;
    let has_next = rows.len() > limit as usize;
    rows.truncate(limit as usize);
    let next_cursor = rows.last().filter(|_| has_next).map(|entry| entry.id);
    Ok(Wired(QueueDto {
        items: rows.into_iter().map(SummaryDto::from).collect(),
        next_cursor,
    }))
}

#[derive(Serialize)]
struct EventDto {
    version: i64,
    disposition: String,
    actor_id: Uuid,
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
            moderator_grant_id: event.moderator_grant_id,
            reason: event.reason,
            related_decision_version: event.related_decision_version,
            created_at: event.created_at,
        }
    }
}

#[derive(Serialize)]
pub(super) struct StaffDetailDto {
    reporter_id: Uuid,
    details: Option<String>,
    history: Vec<EventDto>,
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
                details: staff.details,
                history: staff.history.into_iter().map(EventDto::from).collect(),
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
    let row = state.vink.report_detail(reviewer, report_id(&raw)?).await?;
    Ok(Wired(row.into()))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Outcome {
    Dismissed,
    Actioned,
    Escalated,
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
    let resolution = wire_body(body)?.resolution()?;
    let status = resolution.disposition.status();
    let version = state
        .vink
        .resolve_report(reviewer, report_id, resolution)
        .await?;
    Ok(Wired(ResolutionDto {
        report_id,
        status,
        version,
    }))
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
            assert_eq!(cmd.subject.id(), target);
            assert_eq!(cmd.reason, reason);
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
                items: vec![comment],
                next_cursor: Some(COMMENT_REPORT)
            }),
            fixture("reports.product.page.json")
        );
        let reporter = uuid::uuid!("22222222-2222-4222-8222-222222222222");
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
                details: Some("Xin kiểm tra quyền riêng tư".into()),
                history: vec![],
            }),
        };
        let mut escalated = work();
        escalated.status = "escalated".into();
        escalated.version = 2;
        let staff_escalated = DetailDto {
            report: escalated,
            staff: Some(StaffDetailDto {
                reporter_id: reporter,
                details: Some("Thông tin bổ sung".into()),
                history: vec![EventDto {
                    version: 2,
                    disposition: "escalated".into(),
                    actor_id: uuid::uuid!("66666666-6666-4666-8666-666666666666"),
                    moderator_grant_id: Some(uuid::uuid!("77777777-7777-4777-8777-777777777777")),
                    reason: "Cần Staff xem thêm".into(),
                    related_decision_version: None,
                    created_at: datetime!(2026-12-04 12:01 UTC),
                }],
            }),
        };
        for (lane, detail) in [("feedback", staff_feedback), ("escalated", staff_escalated)] {
            assert_eq!(
                json!(&detail),
                fixture(&format!("reports.staff.{lane}.detail.json"))
            );
            assert_eq!(
                json!(QueueDto {
                    items: vec![detail.report],
                    next_cursor: None
                }),
                fixture(&format!("reports.staff.{lane}.page.json"))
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
        ] {
            assert_eq!(
                json!(error.envelope()),
                fixture(&format!("error.{name}.json"))
            );
        }
    }
}
