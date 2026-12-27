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
use crate::application::moderation::{StaffPerson, WorkCorrection, recorded_role};
use crate::domain::ids::{CommentId, RevisionId, WorkId};
use crate::domain::moderation::{AdminVerdict, DecisionReason, DecisionVersion, WorkRejectionKind};
use crate::persistence::moderation::history::{self, History, HistoryEvent};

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
    #[serde(skip_serializing_if = "Option::is_none")]
    work_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    work_author: Option<StaffPerson>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    actor: Option<StaffPerson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    actor_role: Option<&'static str>,
    grant_id: Option<Uuid>,
    policy: Option<String>,
    evaluation_id: Option<Uuid>,
    evaluator_model: Option<String>,
    appeal_id: Option<Uuid>,
    reason_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason_kind: Option<WorkRejectionKind>,
    reason: Option<String>,
    author_message: Option<String>,
    publicly_withdrawn: bool,
    missing_legacy_evidence: bool,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
}

impl HistoryDto {
    fn new(history: History, comment_id: Option<Uuid>) -> Result<Self, ApiError> {
        let people = history.people;
        Ok(Self {
            work_id: history.work,
            comment_id,
            work_title: history.work_title,
            work_author: history.work_author,
            events: history
                .events
                .into_iter()
                .map(|event| EventDto::new(people.get(event.actor_id), event))
                .collect::<Result<_, _>>()?,
        })
    }
}

impl EventDto {
    fn new(actor: Option<StaffPerson>, event: HistoryEvent) -> Result<Self, ApiError> {
        Ok(Self {
            actor,
            actor_role: recorded_role(event.provenance_kind.as_deref()),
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
            reason_kind: event
                .reason_kind
                .as_deref()
                .map(|raw| WorkRejectionKind::parse(raw).ok_or(ApiError::Internal))
                .transpose()?,
            reason: event.reason,
            author_message: event.author_message,
            publicly_withdrawn: event.publicly_withdrawn,
            missing_legacy_evidence: event.missing_legacy_evidence,
            occurred_at: event.occurred_at,
        })
    }
}

async fn work(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path(raw): Path<String>,
) -> Result<Wired<HistoryDto>, ApiError> {
    let work = WorkId::parse(&raw).ok_or(ApiError::NotFound)?;
    let history = history::work(state.vink.store().pool(), admin.principal, work).await?;
    Ok(Wired(HistoryDto::new(history, None)?))
}

async fn comment(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path(raw): Path<String>,
) -> Result<Wired<HistoryDto>, ApiError> {
    let comment = CommentId::parse(&raw).ok_or(ApiError::NotFound)?;
    let history = history::comment(state.vink.store().pool(), admin.principal, comment).await?;
    Ok(Wired(HistoryDto::new(history, Some(comment.as_uuid()))?))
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
            work_title: self.work_title.clone(),
            work_author: self.work_author.as_ref().map(Into::into),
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
                    reason_kind: event
                        .reason_kind
                        .map(|kind| super::proto::common_pb::WorkRejectionKind::from(kind) as i32),
                    reason: event.reason.clone(),
                    author_message: event.author_message.clone(),
                    publicly_withdrawn: event.publicly_withdrawn,
                    missing_legacy_evidence: event.missing_legacy_evidence,
                    occurred_at: rfc3339(event.occurred_at),
                    actor: event.actor.as_ref().map(Into::into),
                    actor_role: event.actor_role.map(Into::into),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::proto_fixtures::{assert_pair, avatar, person};
    use uuid::uuid;

    const WORK: Uuid = uuid!("0192f400-0000-7000-8000-000000000010");
    const REVISION: Uuid = uuid!("0192f400-0000-7000-8000-000000000011");
    const ADMIN: Uuid = uuid!("0192f400-0000-7000-8000-000000000022");

    fn event(action: &str, outcome: &str, provenance: &str) -> EventDto {
        let by_admin = provenance == "admin";
        EventDto {
            revision_id: None,
            decision_version: None,
            case_id: None,
            case_version: None,
            moderation_version: None,
            action: action.into(),
            outcome: outcome.into(),
            source_kind: by_admin.then(|| "human".into()),
            provenance_kind: Some(provenance.into()),
            actor_id: by_admin.then_some(ADMIN),
            actor: by_admin.then(|| {
                let id = ADMIN.to_string();
                person(&id, "Quản trị thử", "quan-tri-thu", Some(avatar()))
            }),
            actor_role: recorded_role(Some(provenance)),
            grant_id: None,
            policy: None,
            evaluation_id: None,
            evaluator_model: None,
            appeal_id: None,
            reason_code: None,
            reason_kind: None,
            reason: by_admin.then(|| "Đã đối chiếu đúng bản gửi.".into()),
            author_message: None,
            publicly_withdrawn: false,
            missing_legacy_evidence: false,
            occurred_at: time::macros::datetime!(2026-11-12 00:00 UTC),
        }
    }

    fn history(comment_id: Option<Uuid>, events: Vec<EventDto>) -> HistoryDto {
        HistoryDto {
            work_id: WORK,
            comment_id,
            work_title: Some("Bản gửi duyệt".into()),
            work_author: Some(person(
                "0192f400-0000-7000-8000-000000000021",
                "Nhật Ánh",
                "nhat-anh",
                Some(avatar()),
            )),
            events,
        }
    }

    #[test]
    fn histories_name_people_and_recorded_roles_in_both_codecs() {
        let on_revision = |version, policy: &str, event: EventDto| EventDto {
            revision_id: Some(REVISION),
            decision_version: Some(version),
            policy: Some(policy.into()),
            ..event
        };
        let events = vec![
            EventDto {
                source_kind: Some("ai_mock".into()),
                evaluation_id: Some(uuid!("0192f400-0000-7000-8000-000000000081")),
                author_message: Some("Tác phẩm được duyệt tự động trong chế độ thử nghiệm.".into()),
                ..on_revision(1, "1", event("approve", "approved", "ai_approved"))
            },
            EventDto {
                source_kind: Some("ai_real".into()),
                evaluation_id: Some(uuid!("0192f400-0000-7000-8000-000000000082")),
                evaluator_model: Some("evaluation-model-v1".into()),
                reason_code: Some("safety_policy".into()),
                ..on_revision(2, "2", event("reject", "rejected", "ai_rejected"))
            },
            EventDto {
                reason_code: Some("safety_policy".into()),
                missing_legacy_evidence: true,
                ..on_revision(3, "3", event("reject", "rejected", "ai_rejected"))
            },
            on_revision(4, "3", event("correction", "approved", "admin")),
        ];
        assert_pair(
            "moderation.history.work.json",
            "moderation.history.work.pb",
            &history(None, events),
        );

        let events = vec![
            EventDto {
                moderation_version: Some(1),
                source_kind: Some("system".into()),
                policy: Some("premoderation.v1".into()),
                reason_code: Some("policy_premoderation".into()),
                ..event("admit", "pending", "admission")
            },
            EventDto {
                moderation_version: Some(2),
                author_message: Some("Đã đối chiếu đúng bản gửi.".into()),
                ..event("reject", "rejected", "admin")
            },
        ];
        let comment = uuid!("0192f400-0000-7000-8000-000000000033");
        assert_pair(
            "moderation.history.comment.json",
            "moderation.history.comment.pb",
            &history(Some(comment), events),
        );
    }

    #[test]
    fn recorded_roles_never_name_a_system_or_ai_decision() {
        for (provenance, role) in [
            ("admin", Some("admin")),
            ("moderator", Some("moderator")),
            ("governance_grant", Some("moderator")),
            ("legacy_grant", Some("moderator")),
            ("author", Some("author")),
            ("ai_approved", None),
            ("admission", None),
            ("legacy_bootstrap", None),
        ] {
            assert_eq!(recorded_role(Some(provenance)), role, "{provenance}");
        }
        assert_eq!(recorded_role(None), None);
    }
}
