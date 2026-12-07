//! Staff-only moderation history and proactive correction.
use axum::{
    Router,
    extract::{Path, State},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use super::auth::staff::{SensitiveOperation, StaffAdmin};
use super::proto::{rfc3339, vink::staff::moderation::v1 as pb};
use super::wire::{FromProto, ToProto, WireBody, WireBodyRejection, Wired, required};
use super::{ApiError, AppState};
use crate::application::moderation::WorkCorrection;
use crate::domain::ids::{CommentId, RevisionId, WorkId};
use crate::domain::moderation::{AdminVerdict, DecisionReason, DecisionVersion};
use crate::persistence::moderation::history::{self, HistoryEvent};

pub(super) fn staff_routes() -> Router<AppState> {
    Router::new()
        .route("/moderation/history/works/{work_id}", get(work))
        .route("/moderation/history/comments/{comment_id}", get(comment))
        .route(
            "/moderation/works/{work_id}/revisions/{revision_id}/corrections",
            post(correct_work),
        )
}

#[derive(Serialize)]
struct HistoryDto {
    work_id: Uuid,
    comment_id: Option<Uuid>,
    events: Vec<EventDto>,
}

#[derive(Serialize)]
struct EventDto {
    revision_id: Option<Uuid>,
    decision_version: Option<i64>,
    case_id: Option<Uuid>,
    case_version: Option<i64>,
    moderation_version: Option<i64>,
    action: String,
    outcome: String,
    source_kind: Option<String>,
    provenance_kind: Option<String>,
    actor_id: Option<Uuid>,
    grant_id: Option<Uuid>,
    policy: Option<String>,
    evaluation_id: Option<Uuid>,
    evaluator_model: Option<String>,
    appeal_id: Option<Uuid>,
    reason_code: Option<String>,
    reason: Option<String>,
    author_message: Option<String>,
    publicly_withdrawn: bool,
    missing_legacy_evidence: bool,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
}

impl From<HistoryEvent> for EventDto {
    fn from(event: HistoryEvent) -> Self {
        Self {
            revision_id: event.revision_id,
            decision_version: event.decision_version,
            case_id: event.case_id,
            case_version: event.case_version,
            moderation_version: event.moderation_version,
            action: event.action,
            outcome: event.outcome,
            source_kind: event.source_kind,
            provenance_kind: event.provenance_kind,
            actor_id: event.actor_id,
            grant_id: event.grant_id,
            policy: event.policy,
            evaluation_id: event.evaluation_id,
            evaluator_model: event.evaluator_model,
            appeal_id: event.appeal_id,
            reason_code: event.reason_code,
            reason: event.reason,
            author_message: event.author_message,
            publicly_withdrawn: event.publicly_withdrawn,
            missing_legacy_evidence: event.missing_legacy_evidence,
            occurred_at: event.occurred_at,
        }
    }
}

async fn work(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path(raw): Path<String>,
) -> Result<Wired<HistoryDto>, ApiError> {
    let work = WorkId::parse(&raw).ok_or(ApiError::NotFound)?;
    let events = history::work(state.vink.store().pool(), admin.principal, work).await?;
    Ok(Wired(HistoryDto {
        work_id: work.as_uuid(),
        comment_id: None,
        events: events.into_iter().map(Into::into).collect(),
    }))
}

async fn comment(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path(raw): Path<String>,
) -> Result<Wired<HistoryDto>, ApiError> {
    let comment = CommentId::parse(&raw).ok_or(ApiError::NotFound)?;
    let (work, events) =
        history::comment(state.vink.store().pool(), admin.principal, comment).await?;
    Ok(Wired(HistoryDto {
        work_id: work,
        comment_id: Some(comment.as_uuid()),
        events: events.into_iter().map(Into::into).collect(),
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CorrectionRequest {
    expected_decision_version: i64,
    verdict: CorrectionVerdict,
    reason: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum CorrectionVerdict {
    Approved,
    Rejected,
}

#[derive(Serialize)]
struct CorrectionDto {
    work_id: Uuid,
    revision_id: Uuid,
    decision_version: i64,
    outcome: &'static str,
}

async fn correct_work(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path((work, revision)): Path<(String, String)>,
    request: Result<WireBody<CorrectionRequest>, WireBodyRejection>,
) -> Result<Wired<CorrectionDto>, ApiError> {
    admin.require_recent_authentication(
        SensitiveOperation::ProactiveCorrection,
        OffsetDateTime::now_utc(),
    )?;
    let request = match request {
        Ok(WireBody(value)) => value,
        Err(WireBodyRejection::Api(error)) => return Err(error),
        Err(WireBodyRejection::Json(_)) => {
            return Err(ApiError::Validation {
                field: "body",
                message: "invalid JSON request".into(),
            });
        }
    };
    let work = WorkId::parse(&work).ok_or(ApiError::NotFound)?;
    let revision = RevisionId::parse(&revision).ok_or(ApiError::NotFound)?;
    let expected =
        DecisionVersion::new(request.expected_decision_version).ok_or(ApiError::Validation {
            field: "expected_decision_version",
            message: "must be positive".into(),
        })?;
    let reason = DecisionReason::parse(&request.reason).map_err(|error| ApiError::Validation {
        field: "reason",
        message: error.to_string(),
    })?;
    let (version, outcome) = history::correct_work(
        state.vink.store().pool(),
        admin.principal,
        WorkCorrection {
            work,
            revision,
            expected,
            verdict: match request.verdict {
                CorrectionVerdict::Approved => AdminVerdict::Approve,
                CorrectionVerdict::Rejected => AdminVerdict::Reject,
            },
            reason,
        },
        admin.recent_until(),
    )
    .await?;
    Ok(Wired(CorrectionDto {
        work_id: work.as_uuid(),
        revision_id: revision.as_uuid(),
        decision_version: version.get(),
        outcome: outcome.as_str(),
    }))
}

impl FromProto for CorrectionRequest {
    type Proto = pb::CorrectWork;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        let verdict = match pb::CorrectionVerdict::try_from(value.verdict) {
            Ok(pb::CorrectionVerdict::Approved) => CorrectionVerdict::Approved,
            Ok(pb::CorrectionVerdict::Rejected) => CorrectionVerdict::Rejected,
            _ => {
                return Err(ApiError::Validation {
                    field: "verdict",
                    message: "expected approved or rejected".into(),
                });
            }
        };
        Ok(Self {
            expected_decision_version: required(
                value.expected_decision_version,
                "expected_decision_version",
            )?,
            verdict,
            reason: required(value.reason, "reason")?,
        })
    }
}

impl ToProto for HistoryDto {
    type Proto = pb::History;

    fn to_proto(&self) -> Self::Proto {
        pb::History {
            work_id: self.work_id.to_string(),
            comment_id: self.comment_id.map(|id| id.to_string()),
            events: self
                .events
                .iter()
                .map(|event| pb::HistoryEvent {
                    revision_id: event.revision_id.map(|id| id.to_string()),
                    decision_version: event.decision_version,
                    case_id: event.case_id.map(|id| id.to_string()),
                    case_version: event.case_version,
                    moderation_version: event.moderation_version,
                    action: event.action.clone(),
                    outcome: event.outcome.clone(),
                    source_kind: event.source_kind.clone(),
                    provenance_kind: event.provenance_kind.clone(),
                    actor_id: event.actor_id.map(|id| id.to_string()),
                    grant_id: event.grant_id.map(|id| id.to_string()),
                    policy: event.policy.clone(),
                    evaluation_id: event.evaluation_id.map(|id| id.to_string()),
                    evaluator_model: event.evaluator_model.clone(),
                    appeal_id: event.appeal_id.map(|id| id.to_string()),
                    reason_code: event.reason_code.clone(),
                    reason: event.reason.clone(),
                    author_message: event.author_message.clone(),
                    publicly_withdrawn: event.publicly_withdrawn,
                    missing_legacy_evidence: event.missing_legacy_evidence,
                    occurred_at: rfc3339(event.occurred_at),
                })
                .collect(),
        }
    }
}

impl ToProto for CorrectionDto {
    type Proto = pb::WorkCorrection;

    fn to_proto(&self) -> Self::Proto {
        pb::WorkCorrection {
            work_id: self.work_id.to_string(),
            revision_id: self.revision_id.to_string(),
            decision_version: self.decision_version,
            outcome: self.outcome.into(),
        }
    }
}
