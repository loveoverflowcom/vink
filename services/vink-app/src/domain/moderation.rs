//! Moderation evaluation contract and versioned decision authority core (#151).
//!
//! Pairs with [`super::publication`] (`#150`):
//! - Raw evaluator output is untrusted input (`MOD-01`); malformed, unknown-field or uncertain
//!   output classifies as [`EvaluatorOutcome::InvalidOutput`] / [`EvaluatorOutcome::Uncertain`]
//!   and routes to [`Moderation::NeedsAdmin`], never [`Moderation::Approved`].
//! - Only revisions explicitly submitted by the author (`AuthorOutcome::Submitted`) open an
//!   [`EvaluationTicket`]; private draft saves never open a job (`MOD-05`, `INV-08`).
//! - Timeouts and provider errors mark the [`EvaluationId`] attempt [`JobState::Failed`]
//!   (`retryable`) without mutating revision moderation or the public pointer (`MOD-03`, `MOD-08`).
//!   A retry must issue a new [`EvaluationId`] through [`WorkModeration::reevaluate`].
//! - Every accepted decision on a submitted revision advances [`DecisionVersion`] and delegates
//!   promotion/unpublish to [`Publication::record_review`] (`MOD-02`, `MOD-07`, `AUD-02`, `PUB-01`).
//! - Once an admin decision is recorded on a revision ([`DecisionBy::Admin`]), late AI callbacks
//!   for that revision are refused with [`EvaluationRefusal::Overridden`] (`MOD-09`, `INV-02`).
//!
//! ADMIN-MODERATION-20261111 adds the governance owners as submodules: [`authority`] (admins,
//! grants, groups, recusal), [`case`] (claims fenced by case and decision versions), [`appeal`]
//! (one appeal per adverse decision version of the evaluator or a moderator, admin final),
//! [`automation`] (pause/resume). Here: a moderator's decision ([`DecisionBy::Moderator`]) also wins over late AI
//! results; making a work private withdraws its open jobs ([`JobState::Withdrawn`]) and refuses
//! later human decisions ([`ModerationError::CaseClosed`]); republishing an approval of an older
//! policy re-reviews the exact snapshot (PUB-06); a paused automation reroutes jobs to humans.

pub mod appeal;
pub mod authority;
pub mod automation;
pub mod case;
pub mod system_audit;

use self::appeal::{AppealConclusion, AppealVerdict};
use self::authority::{AuthorityBasis, ReviewCapability, VerifiedAuthority};
use self::automation::AutomationMode;
use self::case::{CaseConclusion, CaseVerdict, ReviewSubject};
use super::discussion::submission::PayloadDigest;
use super::ids::{CommentId, EvaluationId, GrantId, PrincipalId, RevisionId, WorkId};
use super::principal::{PrincipalKind, Standing};
use super::publication::{
    Audience, AuthorCommand, AuthorOutcome, Effects, EvaluationRequest, Moderation, PointerEffect,
    Publication, PublicationError, ReviewOutcome, ReviewedRevision,
};
use super::revision::ContentHash;

/// Minimum human review level required to publish a work or revision (MOD-17, Q6).
/// Ordered monotonically: `Automatic < Moderator < Admin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReviewLevel {
    Automatic,
    Moderator,
    Admin,
}

impl ReviewLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Moderator => "moderator",
            Self::Admin => "admin",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "automatic" => Some(Self::Automatic),
            "moderator" => Some(Self::Moderator),
            "admin" => Some(Self::Admin),
            _ => None,
        }
    }

    /// Effective level: never below the stored level, requested level, or owner floor
    /// (`Moderator` for bots, `Automatic` for members).
    pub fn effective(self, requested: Self, owner_kind: PrincipalKind) -> Self {
        let floor = match owner_kind {
            PrincipalKind::Member => Self::Automatic,
            PrincipalKind::Bot => Self::Moderator,
        };
        self.max(requested).max(floor)
    }

    pub const fn requires_human(self) -> bool {
        !matches!(self, Self::Automatic)
    }

    /// Whether an existing approval provenance satisfies this review level.
    pub const fn satisfied_by(self, provenance: Option<&DecisionProvenance>) -> bool {
        matches!(
            (self, provenance),
            (
                Self::Automatic,
                Some(
                    DecisionProvenance::AiApproved
                        | DecisionProvenance::LegacyBootstrap
                        | DecisionProvenance::Moderator {
                            verdict: AdminVerdict::Approve,
                            ..
                        }
                        | DecisionProvenance::Admin {
                            verdict: AdminVerdict::Approve,
                            ..
                        },
                ),
            ) | (
                Self::Moderator,
                Some(
                    DecisionProvenance::Moderator {
                        verdict: AdminVerdict::Approve,
                        ..
                    } | DecisionProvenance::Admin {
                        verdict: AdminVerdict::Approve,
                        ..
                    },
                ),
            ) | (
                Self::Admin,
                Some(DecisionProvenance::Admin {
                    verdict: AdminVerdict::Approve,
                    ..
                }),
            )
        )
    }

    /// Whether an acting reviewer meets this review level.
    pub const fn satisfied_by_actor(self, actor: DecisionBy) -> bool {
        match self {
            Self::Automatic | Self::Moderator => {
                matches!(actor, DecisionBy::Moderator | DecisionBy::Admin)
            }
            Self::Admin => matches!(actor, DecisionBy::Admin),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PolicyVersion(i64);

impl PolicyVersion {
    pub const FIRST: Self = Self(1);

    pub fn new(raw: i64) -> Option<Self> {
        (raw >= 1).then_some(Self(raw))
    }

    pub const fn get(self) -> i64 {
        self.0
    }

    pub fn next(self) -> Result<Self, ModerationError> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or(ModerationError::PolicyVersionExhausted)
    }
}

/// Per-revision monotonic decision fence (#151, MOD-08, MOD-09).
///
/// Distinct from `IntentGeneration` (author audience intent), [`EvaluationId`] (one evaluation
/// attempt) and worker `ClaimGeneration` (outbox lease). Starts at [`Self::FIRST`] (`1`) when a
/// revision is submitted (`Pending`) and increments on every accepted AI or admin decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DecisionVersion(i64);

impl DecisionVersion {
    pub const FIRST: Self = Self(1);

    pub fn new(raw: i64) -> Option<Self> {
        (raw >= 1).then_some(Self(raw))
    }

    pub const fn get(self) -> i64 {
        self.0
    }

    pub fn next(self) -> Result<Self, ModerationError> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or(ModerationError::DecisionVersionExhausted)
    }
}

/// Closed set of actionable policy reason codes for evaluator rejections (MOD-01, D-19).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyReasonCode {
    SafetyPolicy,
    Harassment,
    HateSpeech,
    SexualContent,
    IllegalContent,
    SpamOrAbuse,
}

impl PolicyReasonCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SafetyPolicy => "safety_policy",
            Self::Harassment => "harassment",
            Self::HateSpeech => "hate_speech",
            Self::SexualContent => "sexual_content",
            Self::IllegalContent => "illegal_content",
            Self::SpamOrAbuse => "spam_or_abuse",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "safety_policy" => Some(Self::SafetyPolicy),
            "harassment" => Some(Self::Harassment),
            "hate_speech" => Some(Self::HateSpeech),
            "sexual_content" => Some(Self::SexualContent),
            "illegal_content" => Some(Self::IllegalContent),
            "spam_or_abuse" => Some(Self::SpamOrAbuse),
            _ => None,
        }
    }
}

/// Explicit classification of a human work rejection (MOD-17). Legacy text has no kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkRejectionKind {
    Policy,
    Editorial,
}

impl WorkRejectionKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Policy => "policy",
            Self::Editorial => "editorial",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "policy" => Some(Self::Policy),
            "editorial" => Some(Self::Editorial),
            _ => None,
        }
    }

    /// Check the actual revision under the case fence, including an intervention on a public one.
    pub fn permits(self, author: PrincipalKind, current: Moderation, verdict: CaseVerdict) -> bool {
        verdict == CaseVerdict::Reject
            && (self == Self::Policy
                || (author == PrincipalKind::Bot && current == Moderation::Pending))
    }
}

/// Validated non-empty human reason required for every admin override (AC-05, MOD-09).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionReason {
    message: String,
    kind: Option<WorkRejectionKind>,
}

impl DecisionReason {
    pub const MAX_CHARS: usize = 240;

    pub fn parse(raw: &str) -> Result<Self, ModerationError> {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.chars().count() > Self::MAX_CHARS
            || trimmed.chars().any(char::is_control)
        {
            return Err(ModerationError::ReasonRequired);
        }
        Ok(Self {
            message: trimmed.to_owned(),
            kind: None,
        })
    }

    pub fn classified(mut self, kind: Option<WorkRejectionKind>) -> Self {
        self.kind = kind;
        self
    }

    pub const fn kind(&self) -> Option<WorkRejectionKind> {
        self.kind
    }

    pub fn as_str(&self) -> &str {
        &self.message
    }
}

/// Subject scope of an evaluation target (CHOICE-01 A).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvaluationSubject {
    Work(WorkId),
    Comment(CommentId),
}

impl EvaluationSubject {
    pub const fn matches(self, target: &EvaluationTarget) -> bool {
        match (self, target) {
            (Self::Work(expected), EvaluationTarget::WorkRevision { work, .. }) => {
                expected.as_uuid().as_u128() == work.as_uuid().as_u128()
            }
            (Self::Comment(expected), EvaluationTarget::CommentRevision { comment, .. }) => {
                expected.as_uuid().as_u128() == comment.as_uuid().as_u128()
            }
            _ => false,
        }
    }
}

/// Exact immutable target bound to an evaluation request or result (CHOICE-01 A, MOD-02, MOD-07).
///
/// Only `WorkRevision` is wired to a domain consumer ([`WorkModeration`] + [`Publication`]) in
/// `#151`; `CommentRevision` shares the envelope and binding validator for contract/script
/// compatibility while the comment-edit consumer remains deferred (`#154`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvaluationTarget {
    WorkRevision {
        work: WorkId,
        revision: RevisionId,
        digest: ContentHash,
    },
    CommentRevision {
        comment: CommentId,
        revision: RevisionId,
        digest: PayloadDigest,
    },
}

impl EvaluationTarget {
    pub const fn subject(&self) -> EvaluationSubject {
        match self {
            Self::WorkRevision { work, .. } => EvaluationSubject::Work(*work),
            Self::CommentRevision { comment, .. } => EvaluationSubject::Comment(*comment),
        }
    }

    pub const fn revision(&self) -> RevisionId {
        match self {
            Self::WorkRevision { revision, .. } | Self::CommentRevision { revision, .. } => {
                *revision
            }
        }
    }

    pub fn same_subject(&self, other: &Self) -> bool {
        self.subject() == other.subject()
    }

    pub fn same_revision_and_digest(&self, other: &Self) -> bool {
        self == other
    }
}

/// Request ticket issued for one evaluation attempt (AC-01, MOD-05, MOD-08).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationTicket {
    pub id: EvaluationId,
    pub target: EvaluationTarget,
    pub policy: PolicyVersion,
}

impl EvaluationTicket {
    pub fn for_work_revision(
        id: EvaluationId,
        request: &EvaluationRequest,
        policy: PolicyVersion,
    ) -> Self {
        Self {
            id,
            target: EvaluationTarget::WorkRevision {
                work: request.work,
                revision: request.revision,
                digest: request.hash.clone(),
            },
            policy,
        }
    }
}

/// Untrusted wire/provider payload before classification (MOD-01, AC-01, AC-02).
///
/// `#[serde(deny_unknown_fields)]` rejects any extra authority/pointer fields. Invalid combinations
/// or malformed JSON convert to [`EvaluatorOutcome::InvalidOutput`] without logging input text.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawEvaluatorOutput {
    pub verdict: String,
    #[serde(default)]
    pub reason_code: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
}

/// Validated semantic outcome of one evaluation attempt (AC-02, AC-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvaluatorOutcome {
    Approve,
    Reject(PolicyReasonCode),
    Uncertain,
    Timeout,
    ProviderError,
    InvalidOutput,
}

impl EvaluatorOutcome {
    pub fn from_raw_json(raw: &str) -> Self {
        WorkEvaluatorAnswer::from_json(raw).outcome()
    }
}

/// The provider can supply private text but cannot grant publication authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkEvaluatorAnswer {
    Approved(AuthorMessage),
    Rejected(PolicyReasonCode, AuthorMessage),
    Uncertain,
    Timeout,
    ProviderError,
    InvalidOutput,
}

#[derive(Clone, PartialEq, Eq)]
pub struct AuthorMessage(String);

impl std::fmt::Debug for AuthorMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AuthorMessage([private])")
    }
}

impl AuthorMessage {
    fn parse(text: String) -> Option<Self> {
        // Bound Unicode scalars, reject markup and invisible direction controls.
        if text.chars().any(|c| c.is_control() || matches!(c, '<' | '>' | '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')) {
            return None;
        }
        let text = text.trim();
        (!text.is_empty() && text.chars().count() <= 600).then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl WorkEvaluatorAnswer {
    pub fn from_json(raw: &str) -> Self {
        match serde_json::from_str::<RawEvaluatorOutput>(raw) {
            Ok(parsed) => Self::from_output(parsed),
            Err(_) => Self::InvalidOutput,
        }
    }

    pub fn from_output(raw: RawEvaluatorOutput) -> Self {
        match (
            raw.verdict.as_str(),
            raw.reason_code.as_deref(),
            raw.message,
        ) {
            ("approve", None, Some(text)) => {
                AuthorMessage::parse(text).map_or(Self::InvalidOutput, Self::Approved)
            }
            ("reject", Some(code), Some(text)) => {
                match (PolicyReasonCode::parse(code), AuthorMessage::parse(text)) {
                    (Some(code), Some(message)) => Self::Rejected(code, message),
                    _ => Self::InvalidOutput,
                }
            }
            ("uncertain" | "needs_admin", None, None) => Self::Uncertain,
            _ => Self::InvalidOutput,
        }
    }

    pub fn outcome(&self) -> EvaluatorOutcome {
        match self {
            Self::Approved(_) => EvaluatorOutcome::Approve,
            Self::Rejected(code, _) => EvaluatorOutcome::Reject(*code),
            Self::Uncertain => EvaluatorOutcome::Uncertain,
            Self::Timeout => EvaluatorOutcome::Timeout,
            Self::ProviderError => EvaluatorOutcome::ProviderError,
            Self::InvalidOutput => EvaluatorOutcome::InvalidOutput,
        }
    }

    pub fn message(&self) -> Option<&AuthorMessage> {
        match self {
            Self::Approved(message) | Self::Rejected(_, message) => Some(message),
            _ => None,
        }
    }
}

/// Result returned by an evaluator for one [`EvaluationTicket`] (AC-01).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluatorResult {
    pub evaluation_id: EvaluationId,
    pub target: EvaluationTarget,
    pub policy: PolicyVersion,
    pub outcome: EvaluatorOutcome,
}

/// Capability token representing the evaluator callback path, bound to the automation mode
/// read in the same commit (MOD-14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvaluatorCapability(AutomationMode);

impl EvaluatorCapability {
    /// The evaluator path while automation is enabled. Until a durable automation store exists
    /// (`ADMIN-MODERATION-20261111` runtime gap) callers that have no mode use this.
    pub const fn evaluator() -> Self {
        Self(AutomationMode::Enabled)
    }

    /// The evaluator path under the mode read in the applying commit.
    pub const fn under(mode: AutomationMode) -> Self {
        Self(mode)
    }

    pub const fn mode(self) -> AutomationMode {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    Open,
    Applied,
    Failed,
    /// The author made the work private while the job was open (PUB-06).
    Withdrawn,
    /// Automation was paused; the revision went to the human queue (MOD-14).
    Rerouted,
}

impl JobState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Applied => "applied",
            Self::Failed => "failed",
            Self::Withdrawn => "withdrawn",
            Self::Rerouted => "rerouted",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationJobFacts {
    pub id: EvaluationId,
    pub target: EvaluationTarget,
    pub policy: PolicyVersion,
    pub state: JobState,
}

/// Refusal reasons when an [`EvaluatorResult`] cannot be applied, in exact guard precedence order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EvaluationRefusal {
    #[error("caller is not the moderation evaluator")]
    NotEvaluator,
    #[error("unknown evaluation job")]
    UnknownJob,
    #[error("the author withdrew the work while this job was open")]
    Withdrawn,
    #[error("automatic moderation is paused; the result has no effect")]
    AutomationPaused,
    #[error("evaluation job was already consumed")]
    Duplicate,
    #[error("evaluation result targets a different subject")]
    WrongTarget,
    #[error("evaluation result revision or content digest does not match")]
    WrongRevision,
    #[error("evaluation target is no longer active")]
    TargetGone,
    #[error("revision decision was already overridden by an admin")]
    Overridden,
    #[error("evaluation policy version is stale")]
    StalePolicy,
    #[error("revision was superseded and is no longer pending")]
    Superseded,
    #[error("work or revision requires human review")]
    HumanReviewRequired,
}

impl EvaluationRefusal {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotEvaluator => "not_evaluator",
            Self::UnknownJob => "unknown_job",
            Self::Withdrawn => "withdrawn",
            Self::AutomationPaused => "automation_paused",
            Self::Duplicate => "duplicate",
            Self::WrongTarget => "wrong_target",
            Self::WrongRevision => "wrong_revision",
            Self::TargetGone => "target_gone",
            Self::Overridden => "overridden",
            Self::StalePolicy => "stale_policy",
            Self::Superseded => "superseded",
            Self::HumanReviewRequired => "human_review_required",
        }
    }
}

/// Target-revision facts inspected by [`validate_evaluation_result`] (CHOICE-01 A).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetRevisionFacts {
    pub target: EvaluationTarget,
    pub target_active: bool,
    pub overridden_by_admin: bool,
    pub candidate_pending: bool,
}

/// Shared pure guard-precedence validator for work and comment evaluation results (CHOICE-01 A).
///
/// Enforces the exact refusal precedence from `publication.qnt` and `comment_edit.qnt`:
/// `NotEvaluator` -> `WrongTarget` (cross-subject consumer) -> `UnknownJob` -> `Withdrawn` ->
/// `AutomationPaused` -> `Duplicate` -> `WrongTarget` / `WrongRevision` -> `TargetGone` ->
/// `Overridden` (any human decision) -> `StalePolicy` -> `Superseded`.
pub fn validate_evaluation_result<'a>(
    capability: Option<EvaluatorCapability>,
    expected_subject: Option<EvaluationSubject>,
    jobs: &'a [EvaluationJobFacts],
    current_policy: PolicyVersion,
    result: &EvaluatorResult,
    lookup_revision: impl FnOnce(RevisionId) -> Option<TargetRevisionFacts>,
) -> Result<&'a EvaluationJobFacts, EvaluationRefusal> {
    let Some(capability) = capability else {
        return Err(EvaluationRefusal::NotEvaluator);
    };
    if let Some(subject) = expected_subject
        && !subject.matches(&result.target)
    {
        return Err(EvaluationRefusal::WrongTarget);
    }
    let job = jobs
        .iter()
        .find(|j| j.id == result.evaluation_id)
        .ok_or(EvaluationRefusal::UnknownJob)?;
    if job.state == JobState::Withdrawn {
        return Err(EvaluationRefusal::Withdrawn);
    }
    if job.state == JobState::Rerouted || capability.mode() == AutomationMode::Paused {
        return Err(EvaluationRefusal::AutomationPaused);
    }
    if job.state != JobState::Open {
        return Err(EvaluationRefusal::Duplicate);
    }
    if !job.target.same_subject(&result.target) {
        return Err(EvaluationRefusal::WrongTarget);
    }
    let Some(revision_facts) = lookup_revision(result.target.revision()) else {
        return Err(EvaluationRefusal::WrongRevision);
    };
    if !job.target.same_revision_and_digest(&result.target)
        || !job.target.same_revision_and_digest(&revision_facts.target)
    {
        return Err(EvaluationRefusal::WrongRevision);
    }
    if !revision_facts.target_active {
        return Err(EvaluationRefusal::TargetGone);
    }
    if revision_facts.overridden_by_admin {
        return Err(EvaluationRefusal::Overridden);
    }
    if job.policy != current_policy || result.policy != job.policy {
        return Err(EvaluationRefusal::StalePolicy);
    }
    if !revision_facts.candidate_pending {
        return Err(EvaluationRefusal::Superseded);
    }
    Ok(job)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionBy {
    Ai,
    Moderator,
    Admin,
    /// Waiting for a person after a policy change (PUB-06); no evaluator result decides it.
    PolicyRereview,
    Legacy,
}

impl DecisionBy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ai => "ai",
            Self::Moderator => "moderator",
            Self::Admin => "admin",
            Self::PolicyRereview => "rereview",
            Self::Legacy => "legacy",
        }
    }

    /// A person decided (or must decide): no evaluator result may change it (MOD-09).
    pub const fn is_human(self) -> bool {
        matches!(self, Self::Moderator | Self::Admin | Self::PolicyRereview)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeedsAdminCause {
    Uncertain,
    InvalidOutput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminVerdict {
    Approve,
    Reject,
}

/// Narrow capability token proving that `actor` may record an admin moderation decision on `work`
/// (#151, CHOICE-02 B, MOD-09).
///
/// Fields are private and `Deserialize` is not implemented so untrusted payloads cannot forge
/// authority. No global boolean or environment-variable constructor exists.
///
/// ```compile_fail
/// use vink_app_core::domain::moderation::AdminAuthority;
/// let authority: AdminAuthority = serde_json::from_str("{}").unwrap();
/// ```
/// Lawful twin (stable rustdoc ignores compile-fail error codes):
/// ```
/// use vink_app_core::domain::{
///     ids::{PrincipalId, WorkId},
///     moderation::AdminAuthority,
/// };
/// let raw: serde_json::Value = serde_json::from_str("{}").unwrap();
/// let actor = PrincipalId::parse("11111111-1111-4111-8111-111111111111").unwrap();
/// let work = WorkId::parse("33333333-3333-4333-8333-333333333333").unwrap();
/// let authority = AdminAuthority::scoped(actor, work);
/// assert_eq!(authority.actor(), actor);
/// assert_eq!(authority.work(), work);
/// assert!(raw.is_object());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdminAuthority {
    actor: PrincipalId,
    work: WorkId,
}

impl AdminAuthority {
    pub const fn scoped(actor: PrincipalId, work: WorkId) -> Self {
        Self { actor, work }
    }

    pub const fn actor(self) -> PrincipalId {
        self.actor
    }

    pub const fn work(self) -> WorkId {
        self.work
    }
}

/// Validated admin override command for one submitted work revision (AC-05, MOD-09).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminDecision {
    pub revision: RevisionId,
    pub digest: ContentHash,
    pub expected: DecisionVersion,
    pub verdict: AdminVerdict,
    pub reason: DecisionReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisionProvenance {
    AiApproved,
    AiRejected(PolicyReasonCode),
    AiNeedsAdmin(NeedsAdminCause),
    Admin {
        actor: PrincipalId,
        verdict: AdminVerdict,
        reason: DecisionReason,
    },
    /// A moderator decided under the named grant (MOD-11, MOD-13).
    Moderator {
        actor: PrincipalId,
        grant: GrantId,
        verdict: AdminVerdict,
        reason: DecisionReason,
    },
    /// A human approval of an older policy went back to the human queue (PUB-06).
    PolicyRereview,
    LegacyBootstrap,
}

impl DecisionProvenance {
    pub const fn decision_by(&self) -> DecisionBy {
        match self {
            Self::AiApproved | Self::AiRejected(_) | Self::AiNeedsAdmin(_) => DecisionBy::Ai,
            Self::Admin { .. } => DecisionBy::Admin,
            Self::Moderator { .. } => DecisionBy::Moderator,
            Self::PolicyRereview => DecisionBy::PolicyRereview,
            Self::LegacyBootstrap => DecisionBy::Legacy,
        }
    }

    const fn human_verdict(&self) -> Option<AdminVerdict> {
        match self {
            Self::Admin { verdict, .. } | Self::Moderator { verdict, .. } => Some(*verdict),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionDecisionFacts {
    pub revision: RevisionId,
    pub digest: ContentHash,
    pub version: DecisionVersion,
    /// Policy in force when the current decision (or submission, while pending) was made.
    pub policy: PolicyVersion,
    /// Minimum review level recorded for this revision (MOD-17).
    pub review_level: ReviewLevel,
    pub provenance: Option<DecisionProvenance>,
}

impl RevisionDecisionFacts {
    pub const fn decision_by(&self) -> Option<DecisionBy> {
        match &self.provenance {
            Some(provenance) => Some(provenance.decision_by()),
            None => None,
        }
    }
}

/// Untrusted row-loading shape for work moderation state; validated via [`WorkModeration::restore`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkModerationFacts {
    pub work: WorkId,
    pub policy: PolicyVersion,
    /// Monotonic minimum review level for this work across all revisions (MOD-17, Q6).
    pub min_review_level: ReviewLevel,
    pub revisions: Vec<RevisionDecisionFacts>,
    pub jobs: Vec<EvaluationJobFacts>,
}

/// Validated moderation aggregate paired with [`Publication`] (#151, CHOICE-02 B).
///
/// ```compile_fail
/// use vink_app_core::domain::moderation::WorkModeration;
/// let state: WorkModeration = serde_json::from_str("{}").unwrap();
/// ```
/// Lawful twin (stable rustdoc ignores compile-fail error codes):
/// ```
/// use vink_app_core::domain::{
///     ids::{PrincipalId, WorkId},
///     moderation::WorkModeration,
///     publication::Publication,
/// };
/// let raw: serde_json::Value = serde_json::from_str("{}").unwrap();
/// let work = WorkId::parse("33333333-3333-4333-8333-333333333333").unwrap();
/// let owner = PrincipalId::parse("11111111-1111-4111-8111-111111111111").unwrap();
/// let publication = Publication::new(work, owner);
/// let moderation = WorkModeration::new(work);
/// assert_eq!(
///     WorkModeration::restore(&publication, moderation.facts().clone()),
///     Ok(moderation)
/// );
/// assert!(raw.is_object());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkModeration(WorkModerationFacts);

/// How a submitted revision is routed by an author command (PUB-06, MOD-14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewRequest {
    /// Nothing to review (save, private, delete, waiting on an open job or a human case).
    None,
    /// First submission of an unsubmitted revision.
    Fresh,
    /// A pending revision whose job was withdrawn (or is stale) is reviewed again.
    Resubmitted,
    /// An approval of an older policy is reviewed again for the exact snapshot.
    PolicyRereview,
    /// An approval below the effective review level is reviewed again for the exact snapshot.
    LevelRereview,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorModerationTransition {
    pub publication: Publication,
    pub moderation: WorkModeration,
    pub outcome: AuthorOutcome,
    pub effects: Effects,
    /// Evaluator ticket, when automation is enabled and a review was requested.
    pub ticket: Option<EvaluationTicket>,
    pub review: ReviewRequest,
    /// Revision that must be in the human queue (paused automation, needs-admin, re-review of
    /// a human decision). The case owner opens or keeps its case.
    pub human_review: Option<RevisionId>,
    /// The author made the work private: the caller closes the work's cases and appeals.
    pub withdrawn_reviews: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppliedEvaluation {
    Published,
    ApprovedUnpublished,
    Rejected { reason: PolicyReasonCode },
    NeedsAdmin { cause: NeedsAdminCause },
    Retryable,
}

impl AppliedEvaluation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Published => "published",
            Self::ApprovedUnpublished => "approved_unpublished",
            Self::Rejected { .. } => "rejected",
            Self::NeedsAdmin { .. } => "needs_admin",
            Self::Retryable => "retryable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationTransition {
    pub publication: Publication,
    pub moderation: WorkModeration,
    pub outcome: AppliedEvaluation,
    pub effects: Effects,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminOutcome {
    Published,
    ApprovedUnpublished,
    Rejected,
    Unpublished,
}

impl AdminOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Published => "published",
            Self::ApprovedUnpublished => "approved_unpublished",
            Self::Rejected => "rejected",
            Self::Unpublished => "unpublished",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminTransition {
    pub publication: Publication,
    pub moderation: WorkModeration,
    pub outcome: AdminOutcome,
    pub effects: Effects,
}

/// Whether the author's standing pauses approvals of the author's works (Q7, MOD-17). Suspending
/// a bot keeps its cases and its public revision; a reviewer may still reject or withdraw. A
/// suspended member keeps the earlier rule: the review goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalHold {
    Open,
    BotSuspended,
}

impl ApprovalHold {
    pub const fn of(author: PrincipalKind, standing: Standing) -> Self {
        match (author, standing) {
            (PrincipalKind::Bot, Standing::Suspended) => Self::BotSuspended,
            (PrincipalKind::Bot, Standing::Active) | (PrincipalKind::Member, _) => Self::Open,
        }
    }

    /// Refuses every approval while the hold stands, also one that moves no pointer now: a
    /// recorded approval could be reused later without a new look at the work.
    pub fn admit(self, next: AdminTransition) -> Result<AdminTransition, ModerationError> {
        match (self, next.outcome) {
            (Self::BotSuspended, AdminOutcome::Published | AdminOutcome::ApprovedUnpublished) => {
                Err(ModerationError::AuthorSuspended)
            }
            (Self::BotSuspended, AdminOutcome::Rejected | AdminOutcome::Unpublished)
            | (Self::Open, _) => Ok(next),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ReevaluateRefusal {
    #[error("work is not active")]
    WorkUnavailable,
    #[error("the work is private; its reviews were withdrawn")]
    Withdrawn,
    #[error("unknown revision")]
    UnknownRevision,
    #[error("revision is not pending evaluation")]
    NotPending,
    #[error("an open evaluation job already exists for this revision and policy")]
    JobAlreadyOpen,
    #[error("work or revision requires human review")]
    HumanReviewRequired,
}

impl ReevaluateRefusal {
    pub const fn as_quint_outcome(self) -> &'static str {
        "not_needed"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ModerationError {
    #[error("stored moderation facts are inconsistent with publication state")]
    InvalidFacts,
    #[error("policy version cannot advance")]
    PolicyVersionExhausted,
    #[error("decision version cannot advance")]
    DecisionVersionExhausted,
    #[error("evaluation ID already exists")]
    DuplicateEvaluationId,
    #[error("missing evaluation ID for submitted revision")]
    MissingEvaluationId,
    #[error("admin decision reason must be non-empty and free of control characters")]
    ReasonRequired,
    #[error("caller lacks narrow admin authority for this work")]
    NotAdmin,
    #[error("unknown revision")]
    UnknownRevision,
    #[error("target work is no longer active")]
    TargetGone,
    #[error("revision has not been submitted for moderation")]
    NotSubmitted,
    #[error("revision content hash does not match")]
    WrongHash,
    #[error("decision version changed")]
    StaleDecision,
    #[error("the author made the work private; its review cases are closed")]
    CaseClosed,
    #[error("authority does not cover work review of this work")]
    WrongAuthority,
    #[error("a bot account must submit with a human review level")]
    ReviewLevelRequired,
    #[error("a member account cannot specify a bot review level")]
    ReviewLevelForbidden,
    #[error("resubmitting an under-level readable revision requires a new revision")]
    ReviewLevelRequiresNewRevision,
    #[error("caller does not satisfy the required review level")]
    InsufficientReviewLevel,
    #[error("the bot author is suspended; its publications are paused")]
    AuthorSuspended,
    #[error(transparent)]
    Refused(#[from] EvaluationRefusal),
    #[error(transparent)]
    Reevaluate(#[from] ReevaluateRefusal),
    #[error(transparent)]
    Publication(#[from] PublicationError),
}

/// Read-only validated moderation metadata; never accepted by command/worker planners.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModerationState(WorkModerationFacts);

impl ModerationState {
    pub fn restore(
        publication: &super::publication::PublicationState,
        facts: WorkModerationFacts,
    ) -> Result<Self, ModerationError> {
        validate_moderation_facts(publication.facts(), &facts)?;
        Ok(Self(facts))
    }

    pub fn facts(&self) -> &WorkModerationFacts {
        &self.0
    }
}

fn validate_moderation_facts(
    pub_facts: &super::publication::PublicationFacts<ContentHash>,
    facts: &WorkModerationFacts,
) -> Result<(), ModerationError> {
    if facts.work != pub_facts.work {
        return Err(ModerationError::InvalidFacts);
    }
    for (i, rev) in facts.revisions.iter().enumerate() {
        if facts.revisions[..i]
            .iter()
            .any(|prior| prior.revision == rev.revision)
        {
            return Err(ModerationError::InvalidFacts);
        }
        let Some(pub_rev) = pub_facts
            .revisions
            .iter()
            .find(|r| r.snapshot.revision == rev.revision)
        else {
            return Err(ModerationError::InvalidFacts);
        };
        if rev.digest != pub_rev.snapshot.content {
            return Err(ModerationError::InvalidFacts);
        }
        if rev.policy > facts.policy {
            return Err(ModerationError::InvalidFacts);
        }
        if rev.review_level > facts.min_review_level {
            return Err(ModerationError::InvalidFacts);
        }
        let human = rev
            .provenance
            .as_ref()
            .and_then(DecisionProvenance::human_verdict);
        match (pub_rev.moderation, &rev.provenance) {
            (Moderation::Unsubmitted, _) => return Err(ModerationError::InvalidFacts),
            // A first submission, or an AI re-review after a policy change (PUB-06).
            (Moderation::Pending, None) => {}
            (
                Moderation::Approved,
                Some(DecisionProvenance::AiApproved | DecisionProvenance::LegacyBootstrap),
            ) if rev.version > DecisionVersion::FIRST => {}
            (Moderation::Approved, Some(_))
                if human == Some(AdminVerdict::Approve) && rev.version > DecisionVersion::FIRST => {
            }
            (Moderation::Rejected, Some(DecisionProvenance::AiRejected(_)))
                if rev.version > DecisionVersion::FIRST => {}
            (Moderation::Rejected, Some(_))
                if human == Some(AdminVerdict::Reject) && rev.version > DecisionVersion::FIRST => {}
            (
                Moderation::NeedsAdmin,
                Some(DecisionProvenance::AiNeedsAdmin(_) | DecisionProvenance::PolicyRereview),
            ) if rev.version > DecisionVersion::FIRST => {}
            _ => return Err(ModerationError::InvalidFacts),
        }
    }
    for pub_rev in &pub_facts.revisions {
        if pub_rev.moderation != Moderation::Unsubmitted
            && !facts
                .revisions
                .iter()
                .any(|r| r.revision == pub_rev.snapshot.revision)
        {
            return Err(ModerationError::InvalidFacts);
        }
    }
    for (i, job) in facts.jobs.iter().enumerate() {
        if facts.jobs[..i].iter().any(|prior| prior.id == job.id) || job.policy > facts.policy {
            return Err(ModerationError::InvalidFacts);
        }
        let EvaluationTarget::WorkRevision {
            work,
            revision,
            digest,
        } = &job.target
        else {
            return Err(ModerationError::InvalidFacts);
        };
        if *work != facts.work {
            return Err(ModerationError::InvalidFacts);
        }
        let Some(pub_rev) = pub_facts
            .revisions
            .iter()
            .find(|r| r.snapshot.revision == *revision)
        else {
            return Err(ModerationError::InvalidFacts);
        };
        if pub_rev.moderation == Moderation::Unsubmitted || digest != &pub_rev.snapshot.content {
            return Err(ModerationError::InvalidFacts);
        }
        if job.state == JobState::Open
            && facts.jobs[..i].iter().any(|prior| {
                prior.state == JobState::Open
                    && prior.policy == job.policy
                    && prior.target.revision() == *revision
            })
        {
            return Err(ModerationError::InvalidFacts);
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum HumanReview {
    LiveCase,
    CheckedCase,
    Appeal,
    Correction,
}

impl WorkModeration {
    pub fn new(work: WorkId) -> Self {
        Self(WorkModerationFacts {
            work,
            policy: PolicyVersion::FIRST,
            min_review_level: ReviewLevel::Automatic,
            revisions: vec![],
            jobs: vec![],
        })
    }

    pub fn restore(
        publication: &Publication,
        facts: WorkModerationFacts,
    ) -> Result<Self, ModerationError> {
        validate_moderation_facts(&publication.binding_facts(), &facts)?;
        Ok(Self(facts))
    }

    pub fn facts(&self) -> &WorkModerationFacts {
        &self.0
    }

    pub fn revision_decision(&self, revision: RevisionId) -> Option<&RevisionDecisionFacts> {
        self.0.revisions.iter().find(|r| r.revision == revision)
    }

    /// Execute an author command with the evaluator available. See [`Self::decide_author_with`].
    pub fn decide_author(
        &self,
        publication: &Publication,
        actor: PrincipalId,
        command: AuthorCommand,
        new_evaluation_id: Option<EvaluationId>,
    ) -> Result<AuthorModerationTransition, ModerationError> {
        self.decide_author_with(publication, actor, command, new_evaluation_id, false)
    }

    fn open_job(
        &mut self,
        request: &EvaluationRequest,
        evaluation_id: Option<EvaluationId>,
    ) -> Result<EvaluationTicket, ModerationError> {
        let evaluation_id = evaluation_id.ok_or(ModerationError::MissingEvaluationId)?;
        if self.0.jobs.iter().any(|j| j.id == evaluation_id) {
            return Err(ModerationError::DuplicateEvaluationId);
        }
        let ticket = EvaluationTicket::for_work_revision(evaluation_id, request, self.0.policy);
        self.0.jobs.push(EvaluationJobFacts {
            id: ticket.id,
            target: ticket.target.clone(),
            policy: ticket.policy,
            state: JobState::Open,
        });
        Ok(ticket)
    }

    fn has_open_job(&self, revision: RevisionId) -> bool {
        self.0.jobs.iter().any(|j| {
            j.state == JobState::Open
                && j.policy == self.0.policy
                && j.target.revision() == revision
        })
    }

    /// Execute an author command against [`Publication`] and route review (PUB-06, MOD-05,
    /// MOD-14, INV-08):
    /// - a private save opens nothing;
    /// - a first submission, or a pending revision whose job was withdrawn, goes to the
    ///   evaluator (or to the human queue under the effective routing);
    /// - republishing an approval of an older policy re-reviews the exact snapshot: an AI (or
    ///   legacy) approval goes back to the evaluator, a human approval to the human queue;
    /// - making the work private withdraws every open job and tells the caller to close the
    ///   work's cases and appeals; decisions already made are kept.
    pub fn decide_author_with(
        &self,
        publication: &Publication,
        actor: PrincipalId,
        command: AuthorCommand,
        new_evaluation_id: Option<EvaluationId>,
        route_to_humans: bool,
    ) -> Result<AuthorModerationTransition, ModerationError> {
        self.decide_author_with_level(
            publication,
            actor,
            command,
            new_evaluation_id,
            route_to_humans,
            PrincipalKind::Member,
            None,
        )
    }

    /// [`Self::decide_author_with`] enforcing monotonic work/revision review levels (MOD-17, Q6).
    #[allow(clippy::too_many_arguments)]
    pub fn decide_author_with_level(
        &self,
        publication: &Publication,
        actor: PrincipalId,
        command: AuthorCommand,
        new_evaluation_id: Option<EvaluationId>,
        route_to_humans: bool,
        owner_kind: PrincipalKind,
        requested_level: Option<ReviewLevel>,
    ) -> Result<AuthorModerationTransition, ModerationError> {
        if self.0.work != publication.facts().work {
            return Err(ModerationError::InvalidFacts);
        }
        let mut next = self.clone();
        let mut source = publication.clone();
        let mut review = ReviewRequest::None;
        let mut human_review = None;
        let mut effective_level = self.0.min_review_level;

        if let AuthorCommand::RequestPublic { revision, expected } = &command
            && actor == publication.facts().owner
            && publication.facts().lifecycle.is_active()
        {
            match (owner_kind, requested_level) {
                (PrincipalKind::Member, Some(_)) => {
                    return Err(ModerationError::ReviewLevelForbidden);
                }
                (PrincipalKind::Bot, Some(ReviewLevel::Automatic)) => {
                    return Err(ModerationError::ReviewLevelRequired);
                }
                _ => {}
            }
            let req_level = match (owner_kind, requested_level) {
                (PrincipalKind::Member, _) => ReviewLevel::Automatic,
                (PrincipalKind::Bot, Some(level)) => level,
                // The pre-#1286 endpoint carries no level. It can only request human
                // review and never lowers the persisted floor. The new endpoint must
                // validate the explicit choice before calling this compatibility path.
                (PrincipalKind::Bot, None) => ReviewLevel::Moderator,
            };
            effective_level = self.0.min_review_level.effective(req_level, owner_kind);

            // PUB-06 & MOD-17: an approval of an older policy or below the effective review level
            // is not reused for a new public intent.
            if *expected == publication.facts().generation
                && publication.facts().revisions.iter().any(|r| {
                    r.snapshot.revision == *revision && r.moderation == Moderation::Approved
                })
                && let Some(decision) = self.revision_decision(*revision)
            {
                let policy_stale = decision.policy < self.0.policy;
                let level_insufficient =
                    !effective_level.satisfied_by(decision.provenance.as_ref());
                let is_readable =
                    publication.readable_revision().map(|s| s.revision) == Some(*revision);
                if level_insufficient && is_readable {
                    // CHOICE-04 A: keep the readable revision untouched; require a new revision.
                    return Err(ModerationError::ReviewLevelRequiresNewRevision);
                }
                if (policy_stale || level_insufficient) && !is_readable {
                    let human = decision
                        .provenance
                        .as_ref()
                        .is_some_and(|p| p.decision_by().is_human());
                    let to = if human {
                        Moderation::NeedsAdmin
                    } else {
                        Moderation::Pending
                    };
                    source = publication.reopen_review(*revision, to)?;
                    let slot = next
                        .0
                        .revisions
                        .iter_mut()
                        .find(|r| r.revision == *revision)
                        .ok_or(ModerationError::InvalidFacts)?;
                    slot.version = slot.version.next()?;
                    slot.policy = self.0.policy;
                    slot.review_level = slot.review_level.max(effective_level);
                    slot.provenance = human.then_some(DecisionProvenance::PolicyRereview);
                    review = if policy_stale {
                        ReviewRequest::PolicyRereview
                    } else {
                        ReviewRequest::LevelRereview
                    };
                }
            }
        }

        let transition = source.decide_author(actor, command.clone())?;
        let route_to_humans = route_to_humans || effective_level.requires_human();

        match (&command, transition.outcome) {
            (AuthorCommand::SetPrivate { .. } | AuthorCommand::Delete { .. }, _) => {
                for job in &mut next.0.jobs {
                    if matches!(job.state, JobState::Open | JobState::Rerouted) {
                        job.state = JobState::Withdrawn;
                    }
                }
            }
            (AuthorCommand::RequestPublic { revision, .. }, outcome) => {
                next.0.min_review_level = next.0.min_review_level.max(effective_level);
                for job in &mut next.0.jobs {
                    if job.target.revision() != *revision
                        && matches!(job.state, JobState::Open | JobState::Rerouted)
                    {
                        job.state = JobState::Withdrawn;
                    } else if effective_level.requires_human()
                        && job.target.revision() == *revision
                        && job.state == JobState::Open
                    {
                        job.state = JobState::Rerouted;
                    }
                }
                let moderation = transition
                    .next
                    .facts()
                    .revisions
                    .iter()
                    .find(|r| r.snapshot.revision == *revision)
                    .map(|r| r.moderation);
                if outcome == AuthorOutcome::Submitted {
                    next.0.revisions.push(RevisionDecisionFacts {
                        revision: *revision,
                        digest: transition
                            .effects
                            .evaluation
                            .as_ref()
                            .map(|e| e.hash.clone())
                            .ok_or(ModerationError::InvalidFacts)?,
                        version: DecisionVersion::FIRST,
                        policy: self.0.policy,
                        review_level: effective_level,
                        provenance: None,
                    });
                    review = ReviewRequest::Fresh;
                } else {
                    if moderation != Some(Moderation::Approved)
                        && let Some(slot) = next
                            .0
                            .revisions
                            .iter_mut()
                            .find(|r| r.revision == *revision)
                    {
                        slot.review_level = slot.review_level.max(effective_level);
                    }
                    if review == ReviewRequest::None
                        && moderation == Some(Moderation::Pending)
                        && !next.has_open_job(*revision)
                    {
                        review = ReviewRequest::Resubmitted;
                    }
                }
                if moderation == Some(Moderation::NeedsAdmin) {
                    human_review = Some(*revision);
                }
            }
            _ => {}
        }

        let ticket = if matches!(
            review,
            ReviewRequest::Fresh
                | ReviewRequest::Resubmitted
                | ReviewRequest::PolicyRereview
                | ReviewRequest::LevelRereview
        ) && human_review.is_none()
        {
            let AuthorCommand::RequestPublic { revision, .. } = &command else {
                return Err(ModerationError::InvalidFacts);
            };
            if route_to_humans {
                human_review = Some(*revision);
                None
            } else {
                let request = match &transition.effects.evaluation {
                    Some(request) => request.clone(),
                    None => EvaluationRequest {
                        work: self.0.work,
                        revision: *revision,
                        hash: transition
                            .next
                            .facts()
                            .revisions
                            .iter()
                            .find(|r| r.snapshot.revision == *revision)
                            .map(|r| r.snapshot.content.hash().clone())
                            .ok_or(ModerationError::InvalidFacts)?,
                    },
                };
                Some(next.open_job(&request, new_evaluation_id)?)
            }
        } else {
            None
        };

        Ok(AuthorModerationTransition {
            publication: transition.next,
            moderation: next,
            outcome: transition.outcome,
            effects: transition.effects,
            ticket,
            review,
            human_review,
            withdrawn_reviews: matches!(
                command,
                AuthorCommand::SetPrivate { .. } | AuthorCommand::Delete { .. }
            ),
        })
    }

    /// Open a fresh [`EvaluationTicket`] for a still-pending revision after a retryable failure or
    /// policy bump (`MOD-08`). Never reuses a consumed [`EvaluationId`].
    pub fn reevaluate(
        &self,
        publication: &Publication,
        revision: RevisionId,
        evaluation_id: EvaluationId,
    ) -> Result<(Self, EvaluationTicket), ModerationError> {
        if self.0.work != publication.facts().work {
            return Err(ModerationError::InvalidFacts);
        }
        if !publication.facts().lifecycle.is_active() {
            return Err(ReevaluateRefusal::WorkUnavailable.into());
        }
        if publication.facts().audience == Audience::Private {
            return Err(ReevaluateRefusal::Withdrawn.into());
        }
        let Some(pub_rev) = publication
            .facts()
            .revisions
            .iter()
            .find(|r| r.snapshot.revision == revision)
        else {
            return Err(ReevaluateRefusal::UnknownRevision.into());
        };
        if pub_rev.moderation != Moderation::Pending {
            return Err(ReevaluateRefusal::NotPending.into());
        }
        if !publication.facts().has_public_intent(revision) {
            return Err(ReevaluateRefusal::Withdrawn.into());
        }
        if self.0.min_review_level.requires_human()
            || self
                .revision_decision(revision)
                .is_some_and(|d| d.review_level.requires_human())
        {
            return Err(ReevaluateRefusal::HumanReviewRequired.into());
        }
        if self.has_open_job(revision) {
            return Err(ReevaluateRefusal::JobAlreadyOpen.into());
        }
        let mut next = self.clone();
        let ticket = next.open_job(
            &EvaluationRequest {
                work: self.0.work,
                revision,
                hash: pub_rev.snapshot.content.hash().clone(),
            },
            Some(evaluation_id),
        )?;
        Ok((next, ticket))
    }

    pub fn bump_policy(&self) -> Result<Self, ModerationError> {
        let mut next = self.clone();
        next.0.policy = self.0.policy.next()?;
        Ok(next)
    }

    /// Pause reroute (MOD-14): every open job leaves the evaluator; the returned revisions are
    /// those still waiting for a decision, which go to the human queue (a revision a person
    /// already decided keeps that decision). Results that still arrive are refused
    /// `AutomationPaused`.
    pub fn reroute_to_humans(&self) -> (Self, Vec<RevisionId>) {
        let mut next = self.clone();
        let mut revisions = Vec::new();
        for job in &mut next.0.jobs {
            if job.state == JobState::Open {
                job.state = JobState::Rerouted;
                let revision = job.target.revision();
                let undecided = self
                    .revision_decision(revision)
                    .is_some_and(|d| d.provenance.is_none());
                if undecided && !revisions.contains(&revision) {
                    revisions.push(revision);
                }
            }
        }
        (next, revisions)
    }

    /// Validate and apply an [`EvaluatorResult`] to [`WorkModeration`] and [`Publication`].
    ///
    /// - Refused results (`Err`) never mutate job state, decision state or publication state.
    /// - `Timeout` and `ProviderError` consume the job (`Failed` / `Retryable`) without changing
    ///   revision moderation or the public pointer.
    /// - Decided outcomes advance [`DecisionVersion`] and call [`Publication::record_review`].
    pub fn apply_evaluator_result(
        &self,
        publication: &Publication,
        capability: Option<EvaluatorCapability>,
        result: &EvaluatorResult,
    ) -> Result<EvaluationTransition, ModerationError> {
        if self.0.work != publication.facts().work {
            return Err(ModerationError::InvalidFacts);
        }
        let pub_facts = publication.facts();
        if !pub_facts.lifecycle.is_active()
            && capability.is_some()
            && EvaluationSubject::Work(self.0.work).matches(&result.target)
        {
            return Err(EvaluationRefusal::TargetGone.into());
        }
        let job = validate_evaluation_result(
            capability,
            Some(EvaluationSubject::Work(self.0.work)),
            &self.0.jobs,
            self.0.policy,
            result,
            |revision| {
                let pub_rev = pub_facts
                    .revisions
                    .iter()
                    .find(|r| r.snapshot.revision == revision)?;
                let rev_decision = self.revision_decision(revision);
                Some(TargetRevisionFacts {
                    target: EvaluationTarget::WorkRevision {
                        work: pub_facts.work,
                        revision,
                        digest: pub_rev.snapshot.content.hash().clone(),
                    },
                    target_active: pub_facts.lifecycle.is_active(),
                    overridden_by_admin: rev_decision
                        .and_then(RevisionDecisionFacts::decision_by)
                        .is_some_and(DecisionBy::is_human),
                    candidate_pending: pub_rev.moderation == Moderation::Pending,
                })
            },
        )?;
        let job_policy = job.policy;

        let revision = result.target.revision();
        if self.0.min_review_level.requires_human()
            || self
                .revision_decision(revision)
                .is_some_and(|d| d.review_level.requires_human())
        {
            return Err(EvaluationRefusal::HumanReviewRequired.into());
        }
        if !pub_facts.has_public_intent(revision) {
            return Err(EvaluationRefusal::Withdrawn.into());
        }
        let mut next = self.clone();
        let job_slot = next
            .0
            .jobs
            .iter_mut()
            .find(|j| j.id == result.evaluation_id)
            .ok_or(EvaluationRefusal::UnknownJob)?;

        let (review_outcome, provenance, needs_admin_cause, reject_reason) = match result.outcome {
            EvaluatorOutcome::Timeout | EvaluatorOutcome::ProviderError => {
                job_slot.state = JobState::Failed;
                return Ok(EvaluationTransition {
                    publication: publication.clone(),
                    moderation: next,
                    outcome: AppliedEvaluation::Retryable,
                    effects: Effects {
                        evaluation: None,
                        pointer: PointerEffect::Unchanged,
                    },
                });
            }
            EvaluatorOutcome::Approve => (
                ReviewOutcome::Approved,
                DecisionProvenance::AiApproved,
                None,
                None,
            ),
            EvaluatorOutcome::Reject(reason) => (
                ReviewOutcome::Rejected,
                DecisionProvenance::AiRejected(reason),
                None,
                Some(reason),
            ),
            EvaluatorOutcome::Uncertain => (
                ReviewOutcome::NeedsAdmin,
                DecisionProvenance::AiNeedsAdmin(NeedsAdminCause::Uncertain),
                Some(NeedsAdminCause::Uncertain),
                None,
            ),
            EvaluatorOutcome::InvalidOutput => (
                ReviewOutcome::NeedsAdmin,
                DecisionProvenance::AiNeedsAdmin(NeedsAdminCause::InvalidOutput),
                Some(NeedsAdminCause::InvalidOutput),
                None,
            ),
        };

        job_slot.state = JobState::Applied;
        let rev_slot = next
            .0
            .revisions
            .iter_mut()
            .find(|r| r.revision == revision)
            .ok_or(ModerationError::InvalidFacts)?;
        rev_slot.version = rev_slot.version.next()?;
        rev_slot.policy = job_policy;
        rev_slot.provenance = Some(provenance);

        let review = publication.record_review(ReviewedRevision {
            work: self.0.work,
            revision,
            hash: rev_slot.digest.clone(),
            expected: Moderation::Pending,
            outcome: review_outcome,
        })?;

        let outcome = match review_outcome {
            ReviewOutcome::Approved => {
                if matches!(review.effects.pointer, PointerEffect::Set(_)) {
                    AppliedEvaluation::Published
                } else {
                    AppliedEvaluation::ApprovedUnpublished
                }
            }
            ReviewOutcome::Rejected => AppliedEvaluation::Rejected {
                reason: reject_reason.unwrap_or(PolicyReasonCode::SafetyPolicy),
            },
            ReviewOutcome::NeedsAdmin => AppliedEvaluation::NeedsAdmin {
                cause: needs_admin_cause.unwrap_or(NeedsAdminCause::Uncertain),
            },
        };

        Ok(EvaluationTransition {
            publication: review.next,
            moderation: next,
            outcome,
            effects: review.effects,
        })
    }

    /// Shared human decision path (admin or moderator). Checks lifecycle, private withdrawal,
    /// submission, digest and the decision-version fence, then records `provenance` and runs the
    /// publication guard.
    fn apply_human(
        &self,
        publication: &Publication,
        decision: AdminDecision,
        provenance: DecisionProvenance,
        kind: HumanReview,
    ) -> Result<AdminTransition, ModerationError> {
        let pub_facts = publication.facts();
        let Some(pub_rev) = pub_facts
            .revisions
            .iter()
            .find(|r| r.snapshot.revision == decision.revision)
        else {
            return Err(ModerationError::UnknownRevision);
        };
        if !pub_facts.lifecycle.is_active() {
            return Err(ModerationError::TargetGone);
        }
        if let Some(reason_kind) = decision.reason.kind()
            && (!matches!(kind, HumanReview::CheckedCase)
                || decision.verdict != AdminVerdict::Reject
                || (reason_kind == WorkRejectionKind::Editorial
                    && pub_rev.moderation != Moderation::Pending))
        {
            return Err(ModerationError::InvalidFacts);
        }
        if pub_rev.moderation == Moderation::Unsubmitted {
            return Err(ModerationError::NotSubmitted);
        }
        // PUB-06: making the work private closed its review cases and appeals.
        if pub_facts.audience == Audience::Private
            || (matches!(kind, HumanReview::LiveCase | HumanReview::CheckedCase)
                && !pub_facts.reviewable_revision(decision.revision))
        {
            return Err(ModerationError::CaseClosed);
        }
        if &decision.digest != pub_rev.snapshot.content.hash() {
            return Err(ModerationError::WrongHash);
        }
        let Some(current_decision) = self.revision_decision(decision.revision) else {
            return Err(ModerationError::InvalidFacts);
        };
        if decision.expected != current_decision.version {
            return Err(ModerationError::StaleDecision);
        }
        let required_level = self.0.min_review_level.max(current_decision.review_level);
        let is_readable_unpublish = decision.verdict == AdminVerdict::Reject
            && publication
                .readable_revision()
                .is_some_and(|s| s.revision == decision.revision);
        if !required_level.satisfied_by_actor(provenance.decision_by()) && !is_readable_unpublish {
            return Err(ModerationError::InsufficientReviewLevel);
        }

        let mut next = self.clone();
        let rev_slot = next
            .0
            .revisions
            .iter_mut()
            .find(|r| r.revision == decision.revision)
            .ok_or(ModerationError::InvalidFacts)?;
        rev_slot.version = rev_slot.version.next()?;
        rev_slot.policy = self.0.policy;
        if decision.verdict == AdminVerdict::Approve {
            rev_slot.review_level = rev_slot.review_level.max(self.0.min_review_level);
        }
        rev_slot.provenance = Some(provenance);

        let review_outcome = match decision.verdict {
            AdminVerdict::Approve => ReviewOutcome::Approved,
            AdminVerdict::Reject => ReviewOutcome::Rejected,
        };
        let reviewed = ReviewedRevision {
            work: self.0.work,
            revision: decision.revision,
            hash: decision.digest,
            expected: pub_rev.moderation,
            outcome: review_outcome,
        };
        let review = match kind {
            HumanReview::Correction => publication.record_correction(reviewed)?,
            HumanReview::CheckedCase => publication.record_case_review(reviewed)?,
            _ => publication.record_review(reviewed)?,
        };

        let outcome = match decision.verdict {
            AdminVerdict::Approve => {
                if matches!(review.effects.pointer, PointerEffect::Set(_))
                    || review
                        .next
                        .facts()
                        .pointer
                        .is_some_and(|p| p.revision == decision.revision)
                {
                    AdminOutcome::Published
                } else {
                    AdminOutcome::ApprovedUnpublished
                }
            }
            AdminVerdict::Reject => {
                if matches!(review.effects.pointer, PointerEffect::Clear) {
                    AdminOutcome::Unpublished
                } else {
                    AdminOutcome::Rejected
                }
            }
        };

        Ok(AdminTransition {
            publication: review.next,
            moderation: next,
            outcome,
            effects: review.effects,
        })
    }

    /// Validate and apply a narrow-authority admin decision (`AC-05`, `MOD-09`, `INV-02`).
    ///
    /// Requires an [`AdminAuthority`] scoped to `self.work` whose actor is not the work's author,
    /// an existing submitted revision (`!= Unsubmitted`), an active, non-private work, matching
    /// content digest, and matching `expected: DecisionVersion`. Delegates pointer promotion or
    /// unpublication to [`Publication::record_review`].
    pub fn apply_admin_decision(
        &self,
        publication: &Publication,
        authority: Option<AdminAuthority>,
        decision: AdminDecision,
    ) -> Result<AdminTransition, ModerationError> {
        if self.0.work != publication.facts().work {
            return Err(ModerationError::InvalidFacts);
        }
        let Some(authority) = authority else {
            return Err(ModerationError::NotAdmin);
        };
        if authority.work() != self.0.work || authority.actor() == publication.facts().owner {
            return Err(ModerationError::NotAdmin);
        }
        let provenance = DecisionProvenance::Admin {
            actor: authority.actor(),
            verdict: decision.verdict,
            reason: decision.reason.clone(),
        };
        self.apply_human(publication, decision, provenance, HumanReview::LiveCase)
    }

    /// A human decision under a freshly [`VerifiedAuthority`] of work review for this work
    /// (MOD-11, MOD-13): a moderator's grant or an admin seat, recorded in the provenance.
    pub fn apply_human_decision(
        &self,
        publication: &Publication,
        authority: &VerifiedAuthority,
        decision: AdminDecision,
    ) -> Result<AdminTransition, ModerationError> {
        self.apply_verified_decision(publication, authority, decision, HumanReview::LiveCase)
    }

    fn apply_verified_decision(
        &self,
        publication: &Publication,
        authority: &VerifiedAuthority,
        decision: AdminDecision,
        kind: HumanReview,
    ) -> Result<AdminTransition, ModerationError> {
        if self.0.work != publication.facts().work {
            return Err(ModerationError::InvalidFacts);
        }
        let target = authority.target();
        if target.capability != ReviewCapability::Works
            || target.work != self.0.work
            || target.content_owner != publication.facts().owner
        {
            return Err(ModerationError::WrongAuthority);
        }
        let provenance = match authority.basis() {
            AuthorityBasis::Admin => DecisionProvenance::Admin {
                actor: authority.actor(),
                verdict: decision.verdict,
                reason: decision.reason.clone(),
            },
            AuthorityBasis::Grant(grant) => DecisionProvenance::Moderator {
                actor: authority.actor(),
                grant,
                verdict: decision.verdict,
                reason: decision.reason.clone(),
            },
        };
        self.apply_human(publication, decision, provenance, kind)
    }

    /// Apply a concluded case on a work revision (MOD-12). The case already fenced its own
    /// version and the decision version it saw; this re-fences the decision version here.
    pub fn apply_case_conclusion(
        &self,
        publication: &Publication,
        conclusion: &CaseConclusion,
    ) -> Result<AdminTransition, ModerationError> {
        let ReviewSubject::WorkRevision {
            work,
            revision,
            digest,
            decision,
        } = &conclusion.subject
        else {
            return Err(ModerationError::WrongAuthority);
        };
        if *work != self.0.work {
            return Err(ModerationError::InvalidFacts);
        }
        let reason = match &conclusion.reason {
            Some(reason) => reason.clone(),
            None => DecisionReason::parse("approved on review")?,
        };
        self.apply_verified_decision(
            publication,
            &conclusion.authority,
            AdminDecision {
                revision: *revision,
                digest: digest.clone(),
                expected: *decision,
                verdict: match conclusion.verdict {
                    CaseVerdict::Approve => AdminVerdict::Approve,
                    CaseVerdict::Reject => AdminVerdict::Reject,
                },
                reason,
            },
            HumanReview::CheckedCase,
        )
    }

    /// Apply an admin's appeal conclusion (MOD-10): uphold keeps the verdict, reverse flips it;
    /// both create a new admin decision version. Publishing still needs the author's current
    /// intent on that exact revision.
    pub fn apply_appeal_conclusion(
        &self,
        publication: &Publication,
        conclusion: &AppealConclusion,
    ) -> Result<AdminTransition, ModerationError> {
        let ReviewSubject::WorkRevision {
            work,
            revision,
            digest,
            decision,
        } = &conclusion.subject
        else {
            return Err(ModerationError::WrongAuthority);
        };
        if *work != self.0.work || conclusion.admin.actor() == publication.facts().owner {
            return Err(ModerationError::NotAdmin);
        }
        let current = publication
            .facts()
            .revisions
            .iter()
            .find(|r| r.snapshot.revision == *revision)
            .ok_or(ModerationError::UnknownRevision)?
            .moderation;
        let appealed = match current {
            Moderation::Approved => AdminVerdict::Approve,
            Moderation::Rejected => AdminVerdict::Reject,
            _ => return Err(ModerationError::StaleDecision),
        };
        let verdict = match (conclusion.verdict, appealed) {
            (AppealVerdict::Uphold, v) => v,
            (AppealVerdict::Reverse, AdminVerdict::Approve) => AdminVerdict::Reject,
            (AppealVerdict::Reverse, AdminVerdict::Reject) => AdminVerdict::Approve,
        };
        let provenance = DecisionProvenance::Admin {
            actor: conclusion.admin.actor(),
            verdict,
            reason: conclusion.reason.clone(),
        };
        self.apply_human(
            publication,
            AdminDecision {
                revision: *revision,
                digest: digest.clone(),
                expected: *decision,
                verdict,
                reason: conclusion.reason.clone(),
            },
            provenance,
            HumanReview::Appeal,
        )
    }

    /// An Admin may correct a settled decision on a previously submitted revision.
    pub(crate) fn correct_decision(
        &self,
        publication: &Publication,
        authority: AdminAuthority,
        decision: AdminDecision,
    ) -> Result<AdminTransition, ModerationError> {
        if self.0.work != publication.facts().work
            || authority.work() != self.0.work
            || authority.actor() == publication.facts().owner
        {
            return Err(ModerationError::NotAdmin);
        }
        let current = publication
            .facts()
            .revisions
            .iter()
            .find(|r| r.snapshot.revision == decision.revision)
            .ok_or(ModerationError::UnknownRevision)?;
        if !matches!(
            current.moderation,
            Moderation::Approved | Moderation::Rejected
        ) {
            return Err(ModerationError::StaleDecision);
        }
        let provenance = DecisionProvenance::Admin {
            actor: authority.actor(),
            verdict: decision.verdict,
            reason: decision.reason.clone(),
        };
        self.apply_human(publication, decision, provenance, HumanReview::Correction)
    }
}

/// Synchronous evaluator contract for one [`EvaluationTicket`] (#151, AC-01, AC-02).
pub trait ModerationEvaluator {
    fn evaluate(&mut self, ticket: &EvaluationTicket) -> EvaluatorResult;
}

/// The nine canonical mock outcome classes from `evaluator-vectors.json` (#151, AC-02, CHOICE-03 A).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum ScriptKind {
    Approve,
    Reject,
    NeedsAdmin,
    Timeout,
    ProviderError,
    InvalidOutput,
    DelayedResult,
    DuplicateResult,
    WrongRevision,
}

impl ScriptKind {
    pub const ALL: [Self; 9] = [
        Self::Approve,
        Self::Reject,
        Self::NeedsAdmin,
        Self::Timeout,
        Self::ProviderError,
        Self::InvalidOutput,
        Self::DelayedResult,
        Self::DuplicateResult,
        Self::WrongRevision,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptedStep {
    pub kind: ScriptKind,
    pub result: EvaluatorResult,
}

impl ScriptedStep {
    pub fn approve(ticket: &EvaluationTicket) -> Self {
        Self {
            kind: ScriptKind::Approve,
            result: EvaluatorResult {
                evaluation_id: ticket.id,
                target: ticket.target.clone(),
                policy: ticket.policy,
                outcome: EvaluatorOutcome::Approve,
            },
        }
    }

    pub fn reject(ticket: &EvaluationTicket, reason: PolicyReasonCode) -> Self {
        Self {
            kind: ScriptKind::Reject,
            result: EvaluatorResult {
                evaluation_id: ticket.id,
                target: ticket.target.clone(),
                policy: ticket.policy,
                outcome: EvaluatorOutcome::Reject(reason),
            },
        }
    }

    pub fn needs_admin(ticket: &EvaluationTicket) -> Self {
        Self {
            kind: ScriptKind::NeedsAdmin,
            result: EvaluatorResult {
                evaluation_id: ticket.id,
                target: ticket.target.clone(),
                policy: ticket.policy,
                outcome: EvaluatorOutcome::Uncertain,
            },
        }
    }

    pub fn timeout(ticket: &EvaluationTicket) -> Self {
        Self {
            kind: ScriptKind::Timeout,
            result: EvaluatorResult {
                evaluation_id: ticket.id,
                target: ticket.target.clone(),
                policy: ticket.policy,
                outcome: EvaluatorOutcome::Timeout,
            },
        }
    }

    pub fn provider_error(ticket: &EvaluationTicket) -> Self {
        Self {
            kind: ScriptKind::ProviderError,
            result: EvaluatorResult {
                evaluation_id: ticket.id,
                target: ticket.target.clone(),
                policy: ticket.policy,
                outcome: EvaluatorOutcome::ProviderError,
            },
        }
    }

    pub fn invalid_output(ticket: &EvaluationTicket, raw_json: &str) -> Self {
        let parsed = EvaluatorOutcome::from_raw_json(raw_json);
        let outcome = if matches!(parsed, EvaluatorOutcome::InvalidOutput) {
            parsed
        } else {
            EvaluatorOutcome::InvalidOutput
        };
        Self {
            kind: ScriptKind::InvalidOutput,
            result: EvaluatorResult {
                evaluation_id: ticket.id,
                target: ticket.target.clone(),
                policy: ticket.policy,
                outcome,
            },
        }
    }

    pub fn wrong_revision(
        ticket: &EvaluationTicket,
        wrong_target: EvaluationTarget,
        outcome: EvaluatorOutcome,
    ) -> Self {
        Self {
            kind: ScriptKind::WrongRevision,
            result: EvaluatorResult {
                evaluation_id: ticket.id,
                target: wrong_target,
                policy: ticket.policy,
                outcome,
            },
        }
    }

    pub fn duplicate_result(consumed_ticket: &EvaluationTicket, outcome: EvaluatorOutcome) -> Self {
        Self {
            kind: ScriptKind::DuplicateResult,
            result: EvaluatorResult {
                evaluation_id: consumed_ticket.id,
                target: consumed_ticket.target.clone(),
                policy: consumed_ticket.policy,
                outcome,
            },
        }
    }

    pub fn delayed_result(stale_ticket: &EvaluationTicket, outcome: EvaluatorOutcome) -> Self {
        Self {
            kind: ScriptKind::DelayedResult,
            result: EvaluatorResult {
                evaluation_id: stale_ticket.id,
                target: stale_ticket.target.clone(),
                policy: stale_ticket.policy,
                outcome,
            },
        }
    }
}

/// Canonical JSON representation of `services/vink-app/behavior/target/evaluator-vectors.json`
/// (`vink-moderation-evaluator-script-v1`, CHOICE-03 A).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanonicalEvaluatorVectors {
    pub format: String,
    pub status: String,
    pub quint_version: String,
    pub note: String,
    pub scripts: Vec<CanonicalEvaluatorScript>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanonicalEvaluatorScript {
    pub name: String,
    pub steps: Vec<CanonicalScriptStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanonicalScriptStep {
    pub model: String,
    pub scenario: String,
    pub step: usize,
    pub script: ScriptKind,
    pub result: CanonicalScriptResult,
    pub applied: String,
    pub public_revision: u128,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanonicalScriptResult {
    pub job: u128,
    pub revision: u128,
    pub outcome: String,
}

impl CanonicalScriptResult {
    pub fn parse_outcome(&self) -> Option<EvaluatorOutcome> {
        match self.outcome.as_str() {
            "approve" => Some(EvaluatorOutcome::Approve),
            "reject" => Some(EvaluatorOutcome::Reject(PolicyReasonCode::SafetyPolicy)),
            "uncertain" => Some(EvaluatorOutcome::Uncertain),
            "timeout" => Some(EvaluatorOutcome::Timeout),
            "provider_error" => Some(EvaluatorOutcome::ProviderError),
            "invalid_output" => Some(EvaluatorOutcome::from_raw_json(
                r#"{"verdict":"invalid_output","authority":"forged"}"#,
            )),
            _ => None,
        }
    }
}

/// Deterministic local/test-only scripted evaluator (#151, CHOICE-03 A, AC-02).
///
/// Steps through an explicit queue of [`ScriptedStep`]s with no network, API key, clock/sleep or
/// manuscript logging. Calling [`Self::evaluate`] when the script queue is exhausted returns
/// [`EvaluatorOutcome::ProviderError`] and increments [`Self::unscripted_calls`]; it never falls
/// back to [`EvaluatorOutcome::Approve`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptedEvaluator {
    queue: std::collections::VecDeque<ScriptedStep>,
    executed: Vec<ScriptKind>,
    unscripted_calls: usize,
}

impl ScriptedEvaluator {
    pub const LOCAL_TEST_ONLY_LABEL: &'static str = "local_test_scripted_evaluator";

    pub fn new(steps: impl IntoIterator<Item = ScriptedStep>) -> Self {
        Self {
            queue: steps.into_iter().collect(),
            executed: Vec::new(),
            unscripted_calls: 0,
        }
    }

    pub fn push(&mut self, step: ScriptedStep) {
        self.queue.push_back(step);
    }

    pub fn remaining(&self) -> usize {
        self.queue.len()
    }

    pub fn executed_kinds(&self) -> &[ScriptKind] {
        &self.executed
    }

    pub const fn unscripted_calls(&self) -> usize {
        self.unscripted_calls
    }
}

impl ModerationEvaluator for ScriptedEvaluator {
    fn evaluate(&mut self, ticket: &EvaluationTicket) -> EvaluatorResult {
        if let Some(step) = self.queue.pop_front() {
            self.executed.push(step.kind);
            step.result
        } else {
            self.unscripted_calls += 1;
            EvaluatorResult {
                evaluation_id: ticket.id,
                target: ticket.target.clone(),
                policy: ticket.policy,
                outcome: EvaluatorOutcome::ProviderError,
            }
        }
    }
}

#[cfg(test)]
mod governance_replay;
#[cfg(test)]
mod governance_tests;
#[cfg(test)]
mod replay;
#[cfg(test)]
pub(crate) mod tests;
