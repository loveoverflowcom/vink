//! Routes for community review and platform administration. Both call the same writers with
//! the authority basis that belongs to their entrance.
use axum::Router;
use axum::extract::rejection::QueryRejection;
use axum::extract::{FromRequestParts, OriginalUri, Path, Query, RawQuery, State};
use axum::http::{HeaderValue, StatusCode, header, request::Parts};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use time::OffsetDateTime;
use tower_http::set_header::SetResponseHeaderLayer;

use super::api::{comment_id, page_query, wire_body, work_id};
use super::auth::staff::{SensitiveOperation, StaffAdmin};
use super::contract::{
    AddNoteReq, AutomationStateDto, CaseDetailDto, CaseExpectedVersionReq, CaseOpenedDto,
    CaseStatusDto, CaseSummaryDto, ConcludeOutcomeDto, ConcludeReq, CreateGrantReq, CreateGrantRes,
    CreateGroupReq, CreateGroupRes, GrantFactsDto, GroupMemberReq, ModerationDecisionRequest,
    ModerationDecisionResponse, ModerationQueueResponse, NoteRecordDto, PageQuery,
    SetAutomationModeReq, TakeoverReq,
};
use super::proto::{WorkModerationQueue, vink::staff::moderation::v1 as staff_pb};
use super::wire::{FromProto, ToProto, WireBody, WireBodyRejection, Wired, required};
use super::{Actor, ApiError, AppState};
use crate::application::discussion::ModerateComment;
use crate::domain::ids::{CaseId, GrantId, GroupId, PrincipalId, RevisionId, WorkId};
use crate::domain::moderation::authority::{
    GrantScope, GrantSpec, Grantee, ReviewActor, ReviewCapability,
};
use crate::domain::moderation::automation::{
    AutomationChange, AutomationMode, AutomationVersion, WorkReviewPolicy,
};
use crate::domain::moderation::case::{CaseVerdict, CaseVersion, InternalNote};
use crate::domain::moderation::{DecisionReason, WorkRejectionKind};
use crate::persistence::moderation as moderation_store;

pub(super) fn community_routes() -> Router<AppState> {
    review_routes::<false>()
        .route_layer(axum::middleware::from_fn(super::wire::negotiate))
        .route(
            "/moderation/works/cases/{case_id}/images/{asset_id}/content",
            get(case_image::<false>)
                .route_layer(axum::middleware::from_fn(super::wire::negotiate_refusals)),
        )
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

pub(super) fn staff_routes() -> Router<AppState> {
    review_routes::<true>()
        .route(
            "/moderation/works/cases/{case_id}/images/{asset_id}/content",
            get(case_image::<true>),
        )
        .route(
            "/moderation/works/cases/{case_id}/takeover",
            post(takeover_work_moderation_case),
        )
        .route("/moderation/grants", get(list_grants).post(create_grant))
        .route("/moderation/grants/{grant_id}/revoke", post(revoke_grant))
        .route(
            "/moderation/groups",
            get(super::staff_members::list_groups).post(create_group),
        )
        .route(
            "/moderation/groups/{group_id}/members",
            post(add_group_member),
        )
        .route(
            "/moderation/groups/{group_id}/members/{principal_id}",
            axum::routing::delete(remove_group_member),
        )
        .route("/moderation/automation", get(get_automation_state))
        .route("/moderation/automation/mode", post(set_automation_mode))
}

fn review_routes<const STAFF: bool>() -> Router<AppState> {
    Router::new()
        .route(
            "/moderation/works/{work_id}/post-review",
            get(work_post_review::<STAFF>),
        )
        .route(
            "/moderation/comments/{comment_id}/post-review",
            get(comment_post_review::<STAFF>),
        )
        .route(
            "/moderation/works/{work_id}/unpublish",
            post(unpublish_work::<STAFF>),
        )
        .route(
            "/moderation/comments/{comment_id}/hide",
            post(hide_comment::<STAFF>),
        )
        .route(
            "/moderation/comments/{comment_id}/restore",
            post(restore_comment::<STAFF>),
        )
        .route(
            "/moderation/works/queue",
            get(list_work_moderation_queue::<STAFF>),
        )
        .route(
            "/moderation/works/queue/page",
            get(list_work_moderation_page::<STAFF>),
        )
        .route(
            "/moderation/works/{work_id}/revisions/{revision_id}/cases",
            post(open_work_moderation_case::<STAFF>),
        )
        .route(
            "/moderation/works/cases/{case_id}",
            get(get_work_moderation_case::<STAFF>),
        )
        .route(
            "/moderation/works/cases/{case_id}/claim",
            post(claim_work_moderation_case::<STAFF>),
        )
        .route(
            "/moderation/works/cases/{case_id}/release",
            post(release_work_moderation_case::<STAFF>),
        )
        .route(
            "/moderation/works/cases/{case_id}/note",
            post(add_work_moderation_case_note::<STAFF>),
        )
        .route(
            "/moderation/works/cases/{case_id}/escalate",
            post(escalate_work_moderation_case::<STAFF>),
        )
        .route(
            "/moderation/works/cases/{case_id}/conclude",
            post(conclude_work_moderation_case::<STAFF>),
        )
        .route("/moderation/comments", get(get_moderation_queue::<STAFF>))
        .route(
            "/moderation/comments/{comment_id}/decisions",
            post(decide_comment::<STAFF>),
        )
}

// Route registration chooses exactly one credential; a rejection never tries the other surface.
struct Reviewer<const STAFF: bool>(ReviewActor);

impl<const STAFF: bool> FromRequestParts<AppState> for Reviewer<STAFF> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let actor = if STAFF {
            ReviewActor::Admin(
                StaffAdmin::from_request_parts(parts, state)
                    .await?
                    .principal,
            )
        } else {
            let Actor(principal) = Actor::from_request_parts(parts, state).await?;
            ReviewActor::Moderator(principal.ok_or(ApiError::Unauthenticated)?)
        };
        Ok(Self(actor))
    }
}

async fn get_moderation_queue<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Wired<ModerationQueueResponse>, ApiError> {
    let query = page_query(query)?;
    let queue = state
        .vink
        .moderation_queue(Some(actor), query.cursor.as_deref(), query.limit)
        .await?;
    Ok(Wired(ModerationQueueResponse::from(&queue)))
}

#[cfg(test)]
#[derive(serde::Serialize)]
#[serde(untagged)]
pub(super) enum PostReviewContext {
    Work {
        expected_revision_id: String,
        expected_decision_version: i64,
    },
    Comment {
        expected_version: i64,
    },
}

#[derive(serde::Serialize)]
pub(super) struct WorkPostReviewDto {
    pub expected_revision_id: String,
    pub expected_decision_version: i64,
}

#[derive(serde::Serialize)]
pub(super) struct CommentPostReviewDto {
    pub expected_version: i64,
}

async fn work_post_review<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path(raw): Path<String>,
) -> Result<Wired<WorkPostReviewDto>, ApiError> {
    use crate::application::moderation::{PostReviewTarget, PostReviewVersion};
    match state
        .vink
        .post_review_version(actor, PostReviewTarget::Work(work_id(&raw)?))
        .await?
    {
        PostReviewVersion::Work(revision, version) => Ok(Wired(WorkPostReviewDto {
            expected_revision_id: revision.to_string(),
            expected_decision_version: version,
        })),
        PostReviewVersion::Comment(_) => Err(ApiError::Internal),
    }
}

async fn comment_post_review<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path(raw): Path<String>,
) -> Result<Wired<CommentPostReviewDto>, ApiError> {
    use crate::application::moderation::{PostReviewTarget, PostReviewVersion};
    match state
        .vink
        .post_review_version(actor, PostReviewTarget::Comment(comment_id(&raw)?))
        .await?
    {
        PostReviewVersion::Comment(version) => Ok(Wired(CommentPostReviewDto {
            expected_version: version,
        })),
        PostReviewVersion::Work(_, _) => Err(ApiError::Internal),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct UnpublishRequest {
    pub reason_kind: Option<WorkRejectionKind>,
    pub expected_revision_id: String,
    pub expected_decision_version: i64,
    pub reason: Option<String>,
}

#[derive(serde::Serialize)]
pub(super) struct UnpublishedWork {
    pub work_id: String,
    pub revision_id: String,
    pub decision_version: i64,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PostCommentRequest {
    pub expected_version: i64,
    pub reason: Option<String>,
}

fn invalid(field: &'static str) -> ApiError {
    ApiError::Validation {
        field,
        message: format!("invalid or missing {field}"),
    }
}

async fn unpublish_work<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path(raw): Path<String>,
    body: Result<WireBody<UnpublishRequest>, WireBodyRejection>,
) -> Result<Wired<UnpublishedWork>, ApiError> {
    let work = work_id(&raw)?;
    let body = wire_body(body)?;
    let revision = RevisionId::parse(&body.expected_revision_id)
        .ok_or_else(|| invalid("expected_revision_id"))?;
    let decision = crate::domain::moderation::DecisionVersion::new(body.expected_decision_version)
        .ok_or_else(|| invalid("expected_decision_version"))?;
    if body.reason_kind == Some(WorkRejectionKind::Editorial) {
        return Err(invalid("reason_kind"));
    }
    let reason = DecisionReason::parse(body.reason.as_deref().unwrap_or(""))
        .map_err(|_| invalid("reason"))?
        .classified(body.reason_kind);
    let version = state
        .vink
        .unpublish_work(
            actor,
            crate::application::moderation::UnpublishWork {
                work,
                revision,
                decision,
                reason,
            },
        )
        .await?;
    Ok(Wired(UnpublishedWork {
        work_id: work.to_string(),
        revision_id: revision.to_string(),
        decision_version: version,
    }))
}

async fn hide_comment<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path(raw): Path<String>,
    body: Result<WireBody<PostCommentRequest>, WireBodyRejection>,
) -> Result<Wired<ModerationDecisionResponse>, ApiError> {
    post_comment(
        &state,
        actor,
        &raw,
        wire_body(body)?,
        crate::application::discussion::CommentReview::Hide,
    )
    .await
}

async fn restore_comment<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path(raw): Path<String>,
    body: Result<WireBody<PostCommentRequest>, WireBodyRejection>,
) -> Result<Wired<ModerationDecisionResponse>, ApiError> {
    post_comment(
        &state,
        actor,
        &raw,
        wire_body(body)?,
        crate::application::discussion::CommentReview::Restore,
    )
    .await
}

async fn post_comment(
    state: &AppState,
    actor: ReviewActor,
    raw: &str,
    body: PostCommentRequest,
    action: crate::application::discussion::CommentReview,
) -> Result<Wired<ModerationDecisionResponse>, ApiError> {
    let comment = comment_id(raw)?;
    let expected =
        crate::domain::discussion::lifecycle::ModerationVersion::new(body.expected_version)
            .ok_or_else(|| invalid("expected_version"))?;
    let reason = crate::domain::discussion::moderation::ModerationReason::parse(
        body.reason.as_deref().unwrap_or(""),
    )
    .map_err(|_| invalid("reason"))?;
    let next = state
        .vink
        .review_comment(actor, comment, expected, action, Some(&reason))
        .await?;
    Ok(Wired(ModerationDecisionResponse::new(comment, next)))
}

async fn decide_comment<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path(raw): Path<String>,
    body: Result<WireBody<ModerationDecisionRequest>, WireBodyRejection>,
) -> Result<Wired<ModerationDecisionResponse>, ApiError> {
    let comment_id = comment_id(&raw)?;
    let body = wire_body(body)?;
    let decided = state
        .vink
        .moderate_comment(
            Some(actor),
            ModerateComment {
                comment_id,
                expected_version: body.expected_version,
                action: body.action.into(),
                reason: body.reason,
            },
        )
        .await?;
    Ok(Wired(ModerationDecisionResponse::new(comment_id, decided)))
}

fn expected_case_version(raw: i64) -> Result<CaseVersion, ApiError> {
    CaseVersion::new(raw).ok_or(ApiError::Validation {
        field: "expected_version",
        message: "invalid case version".into(),
    })
}

fn work_queue_query(
    actor: ReviewActor,
    raw: RawQuery,
) -> Result<crate::domain::moderation_queue::QueueQuery, ApiError> {
    use crate::domain::moderation_queue::QueueKind;
    let kind = match actor {
        ReviewActor::Moderator(_) => QueueKind::Works,
        ReviewActor::Admin(_) => QueueKind::StaffWorks,
    };
    super::moderation_queue::query(actor.principal(), kind, raw)
}

async fn list_work_moderation_queue<const STAFF: bool>(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    Reviewer(actor): Reviewer<STAFF>,
    raw: RawQuery,
) -> Result<impl IntoResponse, ApiError> {
    let query = work_queue_query(actor, raw)?;
    let size = query.size();
    let page = work_queue_page(&state, actor, &query).await?;
    let headers = super::moderation_queue::legacy_link_headers_filtered(
        page.next_cursor.as_deref(),
        uri.path(),
        size,
        query.filters(),
    );
    Ok((headers, Wired(WorkModerationQueue(page.items))))
}
async fn list_work_moderation_page<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    raw: RawQuery,
) -> Result<Wired<super::moderation_queue::QueuePage<CaseSummaryDto>>, ApiError> {
    let query = work_queue_query(actor, raw)?;
    Ok(Wired(work_queue_page(&state, actor, &query).await?))
}
async fn work_queue_page(
    state: &AppState,
    actor: ReviewActor,
    query: &crate::domain::moderation_queue::QueueQuery,
) -> Result<super::moderation_queue::QueuePage<CaseSummaryDto>, ApiError> {
    let (mut cases, authority_key) =
        moderation_store::list_open_work_cases(state.vink.store().pool(), actor, query).await?;
    let more = cases.len() > query.size();
    cases.truncate(query.size());
    let next_cursor = more
        .then(|| {
            cases
                .last()
                .map(|c| query.cursor_after(c.created_at, c.id.as_uuid()))
        })
        .flatten();
    Ok(super::moderation_queue::QueuePage {
        authority_key,
        next_cursor,
        items: cases
            .into_iter()
            .map(|c| CaseSummaryDto {
                title: c.title,
                id: c.id.to_string(),
                subject_kind: c.subject_kind,
                work_id: c.work_id.to_string(),
                revision_id: c.revision_id.map(|r| r.to_string()),
                decision_version: c.decision_version,
                origin: c.origin,
                version: c.version,
                state: c.state,
                claimed_by: c
                    .claimed_by
                    .filter(|p| matches!(actor, ReviewActor::Admin(_)) || *p == actor.principal())
                    .map(|p| p.to_string()),
                created_at: c.created_at,
                author_name: c.author_name,
                avatar: c.avatar,
                excerpt: c.excerpt,
                review_level: c.review_level.as_str(),
                author_kind: c.author_kind.as_str(),
                author_standing: c.author_standing.map(|standing| standing.as_str()),
            })
            .collect(),
    })
}

async fn case_image<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path((id, asset)): Path<(String, String)>,
    request: axum::extract::Request,
) -> Result<axum::response::Response, ApiError> {
    super::work_images::ReadScope::Case(actor, CaseId::parse(&id).ok_or(ApiError::NotFound)?)
        .read(state, &asset, request)
        .await
}

async fn get_work_moderation_case<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path(raw): Path<String>,
) -> Result<Wired<CaseDetailDto>, ApiError> {
    let case_id = CaseId::parse(&raw).ok_or(ApiError::NotFound)?;
    let (detail, viewer_is_admin) =
        moderation_store::get_case_detail(state.vink.store().pool(), actor, case_id).await?;
    Ok(Wired(CaseDetailDto {
        images: detail.images.links().map(Into::into).collect(),
        viewer_is_admin,
        id: detail.id.to_string(),
        subject_kind: detail.subject_kind,
        work_id: detail.work_id.to_string(),
        revision_id: detail.revision_id.map(|r| r.to_string()),
        content_digest: detail.content_digest,
        title: detail.title,
        document: detail.document,
        author_id: detail.author_id.to_string(),
        author_name: detail.author_name,
        avatar: detail.avatar,
        decision_version: detail.decision_version,
        origin: detail.origin,
        version: detail.version,
        state: detail.state,
        claimed_by: detail
            .claimed_by
            .filter(|p| STAFF || *p == actor.principal())
            .map(|p| p.to_string()),
        notes: detail
            .notes
            .into_iter()
            .filter(|n| STAFF || n.author_id == actor.principal())
            .map(|n| NoteRecordDto {
                id: n.id.to_string(),
                author_id: n.author_id.to_string(),
                note: n.note,
                created_at: n.created_at,
            })
            .collect(),
        created_at: detail.created_at,
        review_level: detail.review_level.as_str(),
        author_kind: detail.author_kind.as_str(),
        author_standing: detail.author_standing.map(|standing| standing.as_str()),
    }))
}

async fn open_work_moderation_case<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path((raw_work, raw_revision)): Path<(String, String)>,
) -> Result<(StatusCode, Wired<CaseOpenedDto>), ApiError> {
    let work = work_id(&raw_work)?;
    let revision = RevisionId::parse(&raw_revision).ok_or(ApiError::NotFound)?;
    let case = moderation_store::open_intervention_case(
        state.vink.store().pool(),
        actor,
        work,
        revision,
        OffsetDateTime::now_utc(),
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Wired(CaseOpenedDto {
            case_id: case.to_string(),
            version: 1,
        }),
    ))
}

async fn run_case_command(
    state: &AppState,
    actor: ReviewActor,
    raw: &str,
    expected_version: i64,
    command: moderation_store::CaseCommand,
) -> Result<Wired<CaseStatusDto>, ApiError> {
    let case_id = CaseId::parse(raw).ok_or(ApiError::NotFound)?;
    let expected = expected_case_version(expected_version)?;
    let next = moderation_store::case_command(
        state.vink.store().pool(),
        actor,
        case_id,
        expected,
        command,
        OffsetDateTime::now_utc(),
    )
    .await?;
    Ok(Wired(CaseStatusDto {
        status: "ok",
        version: next.facts().version.get(),
    }))
}

async fn claim_work_moderation_case<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path(raw): Path<String>,
    body: Result<WireBody<CaseExpectedVersionReq>, WireBodyRejection>,
) -> Result<Wired<CaseStatusDto>, ApiError> {
    let body = wire_body(body)?;
    run_case_command(
        &state,
        actor,
        &raw,
        body.expected_version,
        moderation_store::CaseCommand::Claim,
    )
    .await
}

async fn release_work_moderation_case<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path(raw): Path<String>,
    body: Result<WireBody<CaseExpectedVersionReq>, WireBodyRejection>,
) -> Result<Wired<CaseStatusDto>, ApiError> {
    let body = wire_body(body)?;
    run_case_command(
        &state,
        actor,
        &raw,
        body.expected_version,
        moderation_store::CaseCommand::Release,
    )
    .await
}

async fn add_work_moderation_case_note<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path(raw): Path<String>,
    body: Result<WireBody<AddNoteReq>, WireBodyRejection>,
) -> Result<Wired<CaseStatusDto>, ApiError> {
    let body = wire_body(body)?;
    let note = InternalNote::parse(&body.note).map_err(|_| ApiError::Validation {
        field: "note",
        message: "invalid internal note".into(),
    })?;
    run_case_command(
        &state,
        actor,
        &raw,
        body.expected_version,
        moderation_store::CaseCommand::Note(note),
    )
    .await
}

async fn escalate_work_moderation_case<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path(raw): Path<String>,
    body: Result<WireBody<CaseExpectedVersionReq>, WireBodyRejection>,
) -> Result<Wired<CaseStatusDto>, ApiError> {
    let body = wire_body(body)?;
    run_case_command(
        &state,
        actor,
        &raw,
        body.expected_version,
        moderation_store::CaseCommand::Escalate,
    )
    .await
}

async fn takeover_work_moderation_case(
    State(state): State<AppState>,
    StaffAdmin { principal, .. }: StaffAdmin,
    Path(raw): Path<String>,
    body: Result<WireBody<TakeoverReq>, WireBodyRejection>,
) -> Result<Wired<CaseStatusDto>, ApiError> {
    let body = wire_body(body)?;
    let reason = DecisionReason::parse(&body.reason).map_err(|e| ApiError::Validation {
        field: "reason",
        message: e.to_string(),
    })?;
    run_case_command(
        &state,
        ReviewActor::Admin(principal),
        &raw,
        body.expected_version,
        moderation_store::CaseCommand::TakeOver(reason),
    )
    .await
}

async fn conclude_work_moderation_case<const STAFF: bool>(
    State(state): State<AppState>,
    Reviewer(actor): Reviewer<STAFF>,
    Path(raw): Path<String>,
    body: Result<WireBody<ConcludeReq>, WireBodyRejection>,
) -> Result<Wired<ConcludeOutcomeDto>, ApiError> {
    let case_id = CaseId::parse(&raw).ok_or(ApiError::NotFound)?;
    let body = wire_body(body)?;
    let expected = expected_case_version(body.expected_version)?;
    let verdict = match body.verdict.as_str() {
        "approved" => CaseVerdict::Approve,
        "rejected" => CaseVerdict::Reject,
        other => {
            return Err(ApiError::Validation {
                field: "verdict",
                message: format!("invalid verdict: {other}"),
            });
        }
    };
    if body.reason_kind.is_some() && verdict != CaseVerdict::Reject {
        return Err(invalid("reason_kind"));
    }
    let reason = body
        .reason
        .as_deref()
        .map(DecisionReason::parse)
        .transpose()
        .map_err(|e| ApiError::Validation {
            field: "reason",
            message: e.to_string(),
        })?
        .map(|reason| reason.classified(body.reason_kind));
    state
        .vink
        .conclude_work_case(
            actor,
            crate::application::moderation::ConcludeWorkCase {
                case_id,
                expected_version: expected,
                verdict,
                reason,
                now: OffsetDateTime::now_utc(),
            },
            state.image_files.as_ref(),
        )
        .await?;
    Ok(Wired(ConcludeOutcomeDto {
        status: "ok",
        verdict: body.verdict,
    }))
}

async fn list_grants(
    State(state): State<AppState>,
    StaffAdmin {
        principal: actor, ..
    }: StaffAdmin,
) -> Result<Wired<Vec<GrantFactsDto>>, ApiError> {
    let grants = moderation_store::list_moderation_grants(state.vink.store().pool(), actor).await?;
    Ok(Wired(
        grants
            .into_iter()
            .map(|g| GrantFactsDto {
                id: g.id.to_string(),
                grantee_kind: match g.grantee {
                    Grantee::Principal(_) => "principal".to_string(),
                    Grantee::Group(_) => "group".to_string(),
                },
                grantee_id: match g.grantee {
                    Grantee::Principal(p) => p.to_string(),
                    Grantee::Group(grp) => grp.to_string(),
                },
                capability: g.capability.as_str().to_string(),
                scope_kind: match g.scope {
                    GrantScope::Global => "global".to_string(),
                    GrantScope::Work(_) => "work".to_string(),
                },
                scope_work_id: match g.scope {
                    GrantScope::Global => None,
                    GrantScope::Work(w) => Some(w.to_string()),
                },
                expires_at: g.expires_at.map(|t| {
                    t.format(&time::format_description::well_known::Rfc3339)
                        .unwrap_or_default()
                }),
                revoked: g.revoked,
                origin: match g.origin {
                    crate::domain::moderation::authority::GrantOrigin::Admin => "admin".to_string(),
                    crate::domain::moderation::authority::GrantOrigin::InheritedComment => {
                        "inherited_comment".to_string()
                    }
                },
            })
            .collect(),
    ))
}

async fn create_grant(
    State(state): State<AppState>,
    admin @ StaffAdmin {
        principal: actor, ..
    }: StaffAdmin,
    body: Result<WireBody<CreateGrantReq>, WireBodyRejection>,
) -> Result<(StatusCode, Wired<CreateGrantRes>), ApiError> {
    admin.require_recent_authentication(
        SensitiveOperation::GrantChange,
        OffsetDateTime::now_utc(),
    )?;
    let body = wire_body(body)?;
    let grantee = match body.grantee_kind.as_str() {
        "principal" => Grantee::Principal(PrincipalId::parse(&body.grantee_id).ok_or(
            ApiError::Validation {
                field: "grantee_id",
                message: "invalid principal id".into(),
            },
        )?),
        "group" => Grantee::Group(GroupId::parse(&body.grantee_id).ok_or(
            ApiError::Validation {
                field: "grantee_id",
                message: "invalid group id".into(),
            },
        )?),
        other => {
            return Err(ApiError::Validation {
                field: "grantee_kind",
                message: format!("invalid grantee kind: {other}"),
            });
        }
    };
    let capability = match body.capability.as_str() {
        "works" => ReviewCapability::Works,
        "comments" => ReviewCapability::Comments,
        other => {
            return Err(ApiError::Validation {
                field: "capability",
                message: format!("invalid capability: {other}"),
            });
        }
    };
    let scope = match body.scope_kind.as_str() {
        "global" => GrantScope::Global,
        "work" => {
            let raw = body.scope_work_id.as_deref().ok_or(ApiError::Validation {
                field: "scope_work_id",
                message: "missing work id for scoped grant".into(),
            })?;
            GrantScope::Work(WorkId::parse(raw).ok_or(ApiError::Validation {
                field: "scope_work_id",
                message: "invalid work id".into(),
            })?)
        }
        other => {
            return Err(ApiError::Validation {
                field: "scope_kind",
                message: format!("invalid scope kind: {other}"),
            });
        }
    };
    let expires_at = body
        .expires_at
        .as_deref()
        .map(|raw| OffsetDateTime::parse(raw, &time::format_description::well_known::Rfc3339))
        .transpose()
        .map_err(|_| ApiError::Validation {
            field: "expires_at",
            message: "invalid rfc3339 timestamp".into(),
        })?;
    let grant_id = moderation_store::create_moderation_grant(
        state.vink.store().pool(),
        actor,
        GrantSpec {
            grantee,
            capability,
            scope,
            expires_at,
        },
        OffsetDateTime::now_utc(),
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Wired(CreateGrantRes {
            grant_id: grant_id.to_string(),
        }),
    ))
}

async fn revoke_grant(
    State(state): State<AppState>,
    admin @ StaffAdmin {
        principal: actor, ..
    }: StaffAdmin,
    Path(raw): Path<String>,
) -> Result<StatusCode, ApiError> {
    admin.require_recent_authentication(
        SensitiveOperation::GrantChange,
        OffsetDateTime::now_utc(),
    )?;
    let grant_id = GrantId::parse(&raw).ok_or(ApiError::NotFound)?;
    moderation_store::revoke_moderation_grant_with_deadline(
        state.vink.store().pool(),
        actor,
        grant_id,
        OffsetDateTime::now_utc(),
        Some(admin.recent_until()),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn create_group(
    State(state): State<AppState>,
    admin @ StaffAdmin {
        principal: actor, ..
    }: StaffAdmin,
    body: Result<WireBody<CreateGroupReq>, WireBodyRejection>,
) -> Result<(StatusCode, Wired<CreateGroupRes>), ApiError> {
    admin.require_recent_authentication(
        SensitiveOperation::GroupChange,
        OffsetDateTime::now_utc(),
    )?;
    let body = wire_body(body)?;
    let group_id = moderation_store::create_moderation_group(
        state.vink.store().pool(),
        actor,
        &body.name,
        OffsetDateTime::now_utc(),
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Wired(CreateGroupRes {
            group_id: group_id.to_string(),
        }),
    ))
}

async fn set_group_member(
    state: &AppState,
    actor: PrincipalId,
    raw_group: &str,
    raw_member: &str,
    present: bool,
) -> Result<StatusCode, ApiError> {
    let group = GroupId::parse(raw_group).ok_or(ApiError::NotFound)?;
    let member = PrincipalId::parse(raw_member).ok_or(ApiError::Validation {
        field: "principal_id",
        message: "invalid principal id".into(),
    })?;
    moderation_store::set_group_membership(
        state.vink.store().pool(),
        actor,
        group,
        member,
        present,
        OffsetDateTime::now_utc(),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn add_group_member(
    State(state): State<AppState>,
    admin @ StaffAdmin {
        principal: actor, ..
    }: StaffAdmin,
    Path(raw): Path<String>,
    body: Result<WireBody<GroupMemberReq>, WireBodyRejection>,
) -> Result<StatusCode, ApiError> {
    admin.require_recent_authentication(
        SensitiveOperation::GroupChange,
        OffsetDateTime::now_utc(),
    )?;
    let body = wire_body(body)?;
    set_group_member(&state, actor, &raw, &body.principal_id, true).await
}

async fn remove_group_member(
    State(state): State<AppState>,
    admin @ StaffAdmin {
        principal: actor, ..
    }: StaffAdmin,
    Path((raw_group, raw_member)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    admin.require_recent_authentication(
        SensitiveOperation::GroupChange,
        OffsetDateTime::now_utc(),
    )?;
    set_group_member(&state, actor, &raw_group, &raw_member, false).await
}

async fn get_automation_state(
    State(state): State<AppState>,
    StaffAdmin {
        principal: actor, ..
    }: StaffAdmin,
) -> Result<Wired<AutomationStateDto>, ApiError> {
    let automation =
        moderation_store::read_automation_for_admin(state.vink.store().pool(), actor).await?;
    Ok(Wired(AutomationStateDto::new(
        automation,
        state.vink.store().evaluator(),
    )))
}

async fn set_automation_mode(
    State(state): State<AppState>,
    admin @ StaffAdmin {
        principal: actor, ..
    }: StaffAdmin,
    body: Result<WireBody<SetAutomationModeReq>, WireBodyRejection>,
) -> Result<Wired<AutomationStateDto>, ApiError> {
    let body = wire_body(body)?;
    let expected_version =
        AutomationVersion::new(body.expected_version).ok_or(ApiError::Validation {
            field: "expected_version",
            message: "invalid automation version".into(),
        })?;
    let change = match (body.mode.as_deref(), body.work_review_policy.as_deref()) {
        (Some("enabled"), None) => AutomationChange::Mode(AutomationMode::Enabled),
        (Some("paused"), None) => AutomationChange::Mode(AutomationMode::Paused),
        (None, Some(policy)) => AutomationChange::WorkReviewPolicy(
            WorkReviewPolicy::parse(policy).ok_or(ApiError::Validation {
                field: "work_review_policy",
                message: "invalid Work review policy".into(),
            })?,
        ),
        _ => {
            return Err(ApiError::Validation {
                field: "mode",
                message: "provide exactly one valid mode or work_review_policy".into(),
            });
        }
    };
    // A MOD-14 pause is admissible throughout the active Staff session.
    let recent_until = if change.requires_reauthentication() {
        admin.require_recent_authentication(
            SensitiveOperation::AutomationResume,
            OffsetDateTime::now_utc(),
        )?;
        Some(admin.recent_until())
    } else {
        None
    };
    let reason = body
        .reason
        .as_deref()
        .map(DecisionReason::parse)
        .transpose()
        .map_err(|e| ApiError::Validation {
            field: "reason",
            message: e.to_string(),
        })?;
    let next = moderation_store::change_automation(
        state.vink.store().pool(),
        actor,
        expected_version,
        change,
        reason,
        recent_until,
        state.vink.store().evaluator(),
    )
    .await?;
    Ok(Wired(AutomationStateDto::new(
        next,
        state.vink.store().evaluator(),
    )))
}

impl FromProto for CreateGroupReq {
    type Proto = staff_pb::GroupName;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            name: required(value.name, "name")?,
        })
    }
}

impl ToProto for CreateGroupRes {
    type Proto = staff_pb::GroupId;

    fn to_proto(&self) -> Self::Proto {
        staff_pb::GroupId {
            group_id: self.group_id.clone(),
        }
    }
}

impl FromProto for GroupMemberReq {
    type Proto = staff_pb::GroupMember;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            principal_id: required(value.principal_id, "principal_id")?,
        })
    }
}

impl FromProto for TakeoverReq {
    type Proto = staff_pb::TakeoverRequest;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            expected_version: required(value.expected_version, "expected_version")?,
            reason: required(value.reason, "reason")?,
        })
    }
}

impl ToProto for Vec<GrantFactsDto> {
    type Proto = staff_pb::Grants;

    fn to_proto(&self) -> Self::Proto {
        staff_pb::Grants {
            items: self
                .iter()
                .map(|grant| staff_pb::Grant {
                    id: grant.id.clone(),
                    grantee_kind: grant.grantee_kind.clone(),
                    grantee_id: grant.grantee_id.clone(),
                    capability: grant.capability.clone(),
                    scope_kind: grant.scope_kind.clone(),
                    scope_work_id: grant.scope_work_id.clone(),
                    expires_at: grant.expires_at.clone(),
                    revoked: grant.revoked,
                    origin: grant.origin.clone(),
                })
                .collect(),
        }
    }
}

impl FromProto for CreateGrantReq {
    type Proto = staff_pb::CreateGrantRequest;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            grantee_kind: required(value.grantee_kind, "grantee_kind")?,
            grantee_id: required(value.grantee_id, "grantee_id")?,
            capability: required(value.capability, "capability")?,
            scope_kind: required(value.scope_kind, "scope_kind")?,
            scope_work_id: value.scope_work_id,
            expires_at: value.expires_at,
        })
    }
}

impl ToProto for CreateGrantRes {
    type Proto = staff_pb::AppointmentId;

    fn to_proto(&self) -> Self::Proto {
        staff_pb::AppointmentId {
            grant_id: self.grant_id.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    /// Forbidden orchestration tokens in `http/moderation.rs`: concluding a work case must go
    /// through `Vink::conclude_work_case`, never direct persistence conclusion or byte loading.
    const FORBIDDEN_IN_HANDLER: &[&str] = &[
        "approve_checked_case",
        "conclude_case",
        ".load(",
        "images_not_reviewable",
    ];

    fn forbidden_hits(source: &str) -> Vec<&'static str> {
        let code = source.split("\n#[cfg(test)]\n").next().unwrap_or(source);
        let stripped: String = code
            .lines()
            .map(|line| line.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n");
        FORBIDDEN_IN_HANDLER
            .iter()
            .copied()
            .filter(|needle| stripped.contains(needle))
            .collect()
    }

    #[test]
    fn conclude_handler_delegates_orchestration_to_application() {
        let source = include_str!("moderation.rs");
        assert!(
            forbidden_hits(source).is_empty(),
            "http/moderation.rs re-introduced conclusion orchestration: {:?}",
            forbidden_hits(source)
        );
        let handler = source
            .split("async fn conclude_work_moderation_case")
            .nth(1)
            .and_then(|rest| rest.split("\nasync fn ").next())
            .expect("conclude_work_moderation_case exists");
        assert!(
            handler.contains(".conclude_work_case("),
            "handler must call Vink::conclude_work_case"
        );
        assert!(
            !handler.contains("moderation_store::") && !handler.contains(".pool()"),
            "conclude handler must not reach persistence or PgPool directly"
        );
    }

    #[test]
    fn boundary_guard_detects_returning_orchestration_in_http() {
        let regressed = r#"
            async fn conclude_work_moderation_case() {
                let (case, _) = moderation_store::get_case_detail(store.pool(), actor, case_id).await?;
                files.load(image).await.map_err(|_| ApiError::CaseConflict("images_not_reviewable"))?;
                moderation_store::approve_checked_case(store.pool(), actor, case_id, expected, &case.images, reason, now).await?;
                moderation_store::conclude_case(store.pool(), actor, case_id, expected, verdict, reason, now).await?;
            }
        "#;
        assert_eq!(forbidden_hits(regressed), FORBIDDEN_IN_HANDLER);
    }
}
