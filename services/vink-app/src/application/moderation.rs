//! Moderation evaluation orchestration and deterministic local/test scripted mock (#151).
//!
//! No HTTP route, SQL adapter, background queue consumer or real AI provider is wired in `#151`.
//! Future worker integration (`#152+`) must call [`ModerationEvaluator::evaluate`] outside DB
//! locks, then re-read principal standing, revision binding, job state, policy version and
//! decision version inside the apply transaction before committing (`MOD-07`, `MOD-08`).
//! Note: [`crate::persistence::outbox::OutboxEvent`] currently carries only `comment_id`.

use super::ports::{BoundPrincipal, StoreError};
use super::profile::{AvatarRef, DELETED_AUTHOR_LABEL};
use super::work_images::{ImageReadError, ImageVerifier, RevisionImages};
use crate::domain::ids::{CaseId, EvaluationId, RevisionId, WorkId};
use crate::domain::moderation::authority::ReviewActor;
use crate::domain::moderation::case::{CaseRefusal, CaseVerdict, CaseVersion};
use crate::domain::moderation::{
    AdminAuthority, AdminDecision, AdminTransition, AuthorModerationTransition, DecisionReason,
    EvaluationTicket, EvaluationTransition, EvaluatorCapability, EvaluatorResult, ModerationError,
    ReviewLevel, WorkModeration,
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

/// Command to conclude a claimed work-revision moderation case (MOD-11..13, MOD-17, WR-08).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConcludeWorkCase {
    pub case_id: CaseId,
    pub expected_version: CaseVersion,
    pub verdict: CaseVerdict,
    pub reason: Option<DecisionReason>,
    pub now: time::OffsetDateTime,
}

/// Witness that every linked image of an open work-revision case had its stored bytes read and
/// matched against its recorded digest outside any database transaction.
///
/// Only [`super::Vink::conclude_work_case`] constructs this value; callers outside this module
/// cannot pass unverified [`RevisionImages`] to [`WorkCaseConclusionStore::conclude_work_case`]:
/// ```compile_fail
/// use vink_app_core::application::moderation::VerifiedCaseImages;
/// use vink_app_core::application::work_images::RevisionImages;
/// let forged = VerifiedCaseImages(RevisionImages::default());
/// ```
/// Lawful twin: [`RevisionImages`] is readable for inspection, while conclusions enter through
/// [`super::Vink::conclude_work_case`].
/// ```
/// use vink_app_core::application::moderation::VerifiedCaseImages;
/// use vink_app_core::application::work_images::RevisionImages;
/// let images = RevisionImages::default();
/// assert!(images.is_empty());
/// fn accepts(_: Option<&VerifiedCaseImages>) {}
/// accepts(None);
/// ```
#[derive(Debug)]
pub struct VerifiedCaseImages(RevisionImages);

impl VerifiedCaseImages {
    async fn verify(
        images: RevisionImages,
        verifier: &impl ImageVerifier,
    ) -> Result<Self, ImageReadError> {
        for image in images.readable() {
            verifier.verify_image(image).await?;
        }
        Ok(Self(images))
    }

    pub(crate) fn images(&self) -> &RevisionImages {
        &self.0
    }
}

/// Persistence port for concluding a work-revision moderation case.
///
/// Reading linked images and committing the verdict stay apart so no database lock is held while
/// waiting on object storage. [`Self::case_images_for_approval`] returns `Ok(None)` when the
/// revision has no linked images or when the commit step should produce the authoritative refusal
/// (closed case, expired claim requeue, standing fence or hidden review level).
/// [`Self::conclude_work_case`] takes the lock order, re-checks authority, version and image links
/// against the verified images. Even a failed read must reach the locked checks for lost claims,
/// hidden cases and suspended authors. An error forbids approval, as does missing or mismatched
/// proof on an illustrated revision.
pub trait WorkCaseConclusionStore: Send + Sync {
    fn case_images_for_approval(
        &self,
        reviewer: ReviewActor,
        case_id: CaseId,
        expected_version: CaseVersion,
        now: time::OffsetDateTime,
    ) -> impl std::future::Future<Output = Result<Option<RevisionImages>, ModerationActionError>> + Send;

    fn conclude_work_case(
        &self,
        reviewer: ReviewActor,
        command: &ConcludeWorkCase,
        image_check: Result<Option<VerifiedCaseImages>, ImageReadError>,
    ) -> impl std::future::Future<Output = Result<AdminTransition, ModerationActionError>> + Send;
}

impl<S: WorkCaseConclusionStore> super::Vink<S> {
    /// Conclude a work-revision case from Product, Staff or any direct caller.
    ///
    /// Image bytes are verified strictly outside any database transaction when approving with an
    /// active [`ImageVerifier`]. Rejections and text-only works never touch object storage, and
    /// missing storage fails closed on illustrated approvals inside the commit transaction.
    pub async fn conclude_work_case<V: ImageVerifier>(
        &self,
        reviewer: ReviewActor,
        command: ConcludeWorkCase,
        images: Option<&V>,
    ) -> Result<AdminTransition, ModerationActionError> {
        if command.verdict == CaseVerdict::Approve
            && command
                .reason
                .as_ref()
                .and_then(DecisionReason::kind)
                .is_some()
        {
            return Err(ModerationActionError::ValidationFailed("reason_kind"));
        }
        let image_check = if command.verdict == CaseVerdict::Approve
            && let Some(verifier) = images
        {
            match self
                .store()
                .case_images_for_approval(
                    reviewer,
                    command.case_id,
                    command.expected_version,
                    command.now,
                )
                .await?
            {
                Some(images) => VerifiedCaseImages::verify(images, verifier).await.map(Some),
                None => Ok(None),
            }
        } else {
            Ok(None)
        };
        self.store()
            .conclude_work_case(reviewer, &command, image_check)
            .await
    }
}
