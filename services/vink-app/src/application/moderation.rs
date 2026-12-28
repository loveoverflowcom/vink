//! Moderation evaluation orchestration and deterministic local/test scripted mock (#151).
//!
//! No HTTP route, SQL adapter, background queue consumer or real AI provider is wired in `#151`.
//! Future worker integration (`#152+`) must call [`ModerationEvaluator::evaluate`] outside DB
//! locks, then re-read principal standing, revision binding, job state, policy version and
//! decision version inside the apply transaction before committing (`MOD-07`, `MOD-08`).
//! Note: [`crate::persistence::outbox::OutboxEvent`] currently carries only `comment_id`.

use super::ports::{BoundPrincipal, StoreError};
use super::profile::{AvatarRef, DELETED_AUTHOR_LABEL};
use crate::domain::ids::{EvaluationId, RevisionId, WorkId};
use crate::domain::moderation::case::CaseRefusal;
use crate::domain::moderation::{
    AdminAuthority, AdminDecision, AdminTransition, AuthorModerationTransition, EvaluationTicket,
    EvaluationTransition, EvaluatorCapability, EvaluatorResult, ModerationError, ReviewLevel,
    WorkModeration,
};
pub use crate::domain::moderation::{
    CanonicalEvaluatorScript, CanonicalEvaluatorVectors, CanonicalScriptResult,
    CanonicalScriptStep, ModerationEvaluator, ScriptKind, ScriptedEvaluator, ScriptedStep,
};
use crate::domain::principal::{PrincipalKind, Standing};
use crate::domain::publication::{AuthorCommand, Publication};

/// Someone Vink Admin may name: a reviewer, appellant, reporter or audit subject. Staff reads only;
/// MOD-04 keeps the reviewer of a case unnamed on Product. History keeps the principal ID and
/// always shows the identity that principal has now.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct StaffPerson {
    pub principal_id: uuid::Uuid,
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<AvatarRef>,
    pub standing: String,
}

impl StaffPerson {
    /// A deleted account keeps only its ID and the shared label, whatever its rows still hold.
    pub fn new(
        principal_id: uuid::Uuid,
        display_name: String,
        handle: Option<String>,
        avatar: Option<AvatarRef>,
        standing: String,
    ) -> Self {
        if standing == "deleted" {
            return Self {
                principal_id,
                display_name: DELETED_AUTHOR_LABEL.into(),
                handle: None,
                avatar: None,
                standing,
            };
        }
        Self {
            principal_id,
            display_name,
            handle,
            avatar,
            standing,
        }
    }
}

/// Role recorded with a decision: the `provenance_kind` of a work or the `authority_kind` of a
/// comment. `None` for system and AI provenance; never derived from the current role.
pub fn recorded_role(provenance: Option<&str>) -> Option<&'static str> {
    match provenance? {
        "admin" => Some("admin"),
        "moderator" | "governance_grant" | "legacy_grant" => Some("moderator"),
        "author" => Some("author"),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ModerationPlanError {
    #[error("unauthenticated")]
    Unauthenticated,
    #[error("principal suspended")]
    Suspended,
    #[error(transparent)]
    Rejected(#[from] ModerationError),
}

pub fn plan_author_publication(
    actor: Option<BoundPrincipal>,
    publication: &Publication,
    moderation: &WorkModeration,
    command: AuthorCommand,
    new_evaluation_id: Option<EvaluationId>,
) -> Result<AuthorModerationTransition, ModerationPlanError> {
    let actor = actor.ok_or(ModerationPlanError::Unauthenticated)?;
    if actor.standing != Standing::Active {
        return Err(ModerationPlanError::Suspended);
    }
    Ok(moderation.decide_author(publication, actor.principal, command, new_evaluation_id)?)
}

/// [`plan_author_publication`] with the effective Work routing read in the same commit.
pub fn plan_author_publication_under(
    actor: Option<BoundPrincipal>,
    publication: &Publication,
    moderation: &WorkModeration,
    command: AuthorCommand,
    new_evaluation_id: Option<EvaluationId>,
    route_to_humans: bool,
) -> Result<AuthorModerationTransition, ModerationPlanError> {
    let actor = actor.ok_or(ModerationPlanError::Unauthenticated)?;
    if actor.standing != Standing::Active {
        return Err(ModerationPlanError::Suspended);
    }
    Ok(moderation.decide_author_with(
        publication,
        actor.principal,
        command,
        new_evaluation_id,
        route_to_humans,
    )?)
}

/// [`plan_author_publication_under`] carrying the author's account kind and requested review level.
#[allow(clippy::too_many_arguments)]
pub fn plan_author_publication_with_level(
    actor: Option<BoundPrincipal>,
    publication: &Publication,
    moderation: &WorkModeration,
    command: AuthorCommand,
    new_evaluation_id: Option<EvaluationId>,
    route_to_humans: bool,
    owner_kind: PrincipalKind,
    requested_level: Option<ReviewLevel>,
) -> Result<AuthorModerationTransition, ModerationPlanError> {
    let actor = actor.ok_or(ModerationPlanError::Unauthenticated)?;
    if actor.standing != Standing::Active {
        return Err(ModerationPlanError::Suspended);
    }
    Ok(moderation.decide_author_with_level(
        publication,
        actor.principal,
        command,
        new_evaluation_id,
        route_to_humans,
        owner_kind,
        requested_level,
    )?)
}

pub fn plan_work_reevaluation(
    publication: &Publication,
    moderation: &WorkModeration,
    revision: RevisionId,
    evaluation_id: EvaluationId,
) -> Result<(WorkModeration, EvaluationTicket), ModerationError> {
    moderation.reevaluate(publication, revision, evaluation_id)
}

pub fn apply_work_evaluation_result(
    publication: &Publication,
    moderation: &WorkModeration,
    result: &EvaluatorResult,
) -> Result<EvaluationTransition, ModerationError> {
    moderation.apply_evaluator_result(publication, Some(EvaluatorCapability::evaluator()), result)
}

pub fn evaluate_and_apply_work_revision<E: ModerationEvaluator>(
    evaluator: &mut E,
    publication: &Publication,
    moderation: &WorkModeration,
    ticket: &EvaluationTicket,
) -> Result<(EvaluatorResult, EvaluationTransition), ModerationError> {
    let result = evaluator.evaluate(ticket);
    let transition = apply_work_evaluation_result(publication, moderation, &result)?;
    Ok((result, transition))
}

pub fn plan_work_admin_decision(
    actor: Option<BoundPrincipal>,
    granted_work: Option<WorkId>,
    publication: &Publication,
    moderation: &WorkModeration,
    decision: AdminDecision,
) -> Result<AdminTransition, ModerationPlanError> {
    let actor = actor.ok_or(ModerationPlanError::Unauthenticated)?;
    if actor.standing != Standing::Active {
        return Err(ModerationPlanError::Suspended);
    }
    let authority = granted_work.map(|work| AdminAuthority::scoped(actor.principal, work));
    Ok(moderation.apply_admin_decision(publication, authority, decision)?)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModerationActionError {
    #[error("post-moderation rate limit exceeded")]
    RateLimited(u32),
    #[error("not found")]
    NotFound,
    #[error("forbidden: {0}")]
    Forbidden(&'static str),
    #[error("conflict: {0}")]
    Conflict(&'static str),
    #[error("validation failed: {0}")]
    ValidationFailed(&'static str),
    #[error("unauthenticated")]
    Unauthenticated,
    #[error("principal suspended")]
    Suspended,
    #[error("storage unavailable")]
    Unavailable,
    #[error("internal error")]
    Internal,
}

impl From<StoreError> for ModerationActionError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Unavailable(_) => Self::Unavailable,
            StoreError::UnknownPrincipal => Self::Unauthenticated,
            StoreError::PrincipalSuspended => Self::Suspended,
            StoreError::BotRoleForbidden => Self::Conflict("bot_role_forbidden"),
            StoreError::Integrity(_) => Self::Internal,
        }
    }
}

pub fn case_refusal_to_action_error(e: CaseRefusal) -> ModerationActionError {
    match e {
        CaseRefusal::StaleCase => ModerationActionError::Conflict("case_version_stale"),
        CaseRefusal::StaleDecision => ModerationActionError::Conflict("stale_decision"),
        CaseRefusal::CaseClosed => ModerationActionError::Conflict("case_closed"),
        CaseRefusal::NotClaimant => ModerationActionError::Forbidden("not_claimant"),
        CaseRefusal::AlreadyClaimed => ModerationActionError::Conflict("already_claimed"),
        CaseRefusal::Escalated => ModerationActionError::Forbidden("escalated_to_admin"),
        CaseRefusal::AppealOpen => ModerationActionError::Forbidden("appeal_open"),
        CaseRefusal::ReasonRequired => ModerationActionError::ValidationFailed("reason_required"),
        CaseRefusal::NoteRequired => ModerationActionError::ValidationFailed("note_required"),
        CaseRefusal::WrongSubject => ModerationActionError::ValidationFailed("wrong_subject"),
        CaseRefusal::VersionExhausted => ModerationActionError::Internal,
        CaseRefusal::InvalidFacts => ModerationActionError::Internal,
        CaseRefusal::Authority(a) => ModerationActionError::Forbidden(a.as_str()),
    }
}

#[cfg(test)]
mod tests;

/// CAS for the public revision observed by the reviewer. The store owns the
/// transaction spanning the case, immutable decision, pointer and notification.
pub struct UnpublishWork {
    pub work: WorkId,
    pub revision: RevisionId,
    pub decision: crate::domain::moderation::DecisionVersion,
    pub reason: crate::domain::moderation::DecisionReason,
}

/// Correct an exact, settled work decision under a recently authenticated Staff Admin.
pub struct WorkCorrection {
    pub work: WorkId,
    pub revision: RevisionId,
    pub expected: crate::domain::moderation::DecisionVersion,
    pub verdict: crate::domain::moderation::AdminVerdict,
    pub reason: crate::domain::moderation::DecisionReason,
}

/// Minimal context for CAS on content already in a reader's viewport.
pub enum PostReviewTarget {
    Work(WorkId),
    Comment(crate::domain::ids::CommentId),
}

pub enum PostReviewVersion {
    Work(RevisionId, i64),
    Comment(i64),
}

pub trait PostPublicationStore: Send + Sync {
    fn post_review_version(
        &self,
        reviewer: crate::domain::moderation::authority::ReviewActor,
        target: PostReviewTarget,
    ) -> impl std::future::Future<Output = Result<PostReviewVersion, ModerationActionError>> + Send;

    fn unpublish_work(
        &self,
        reviewer: crate::domain::moderation::authority::ReviewActor,
        command: UnpublishWork,
    ) -> impl std::future::Future<Output = Result<i64, ModerationActionError>> + Send;
}

impl<S: PostPublicationStore> super::Vink<S> {
    pub async fn post_review_version(
        &self,
        reviewer: crate::domain::moderation::authority::ReviewActor,
        target: PostReviewTarget,
    ) -> Result<PostReviewVersion, ModerationActionError> {
        self.store().post_review_version(reviewer, target).await
    }

    pub async fn unpublish_work(
        &self,
        reviewer: crate::domain::moderation::authority::ReviewActor,
        command: UnpublishWork,
    ) -> Result<i64, ModerationActionError> {
        self.store().unpublish_work(reviewer, command).await
    }
}
