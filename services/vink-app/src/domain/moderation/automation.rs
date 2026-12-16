//! Automatic moderation mode (ADMIN-MODERATION-20261111, MOD-14).
//!
//! While paused the evaluator applies nothing: new submissions go straight to the human queue,
//! open evaluation jobs are rerouted ([`super::JobState::Rerouted`]) and any result that still
//! arrives is refused ([`super::EvaluationRefusal::AutomationPaused`]). Resuming applies to new
//! submissions only; rerouted work stays with human reviewers. Pausing never stops moderators.

use time::OffsetDateTime;

use super::DecisionReason;
use super::authority::{AuthorityRefusal, ModerationDirectory};
use super::case::CaseOrigin;
use crate::domain::ids::PrincipalId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomationMode {
    Enabled,
    Paused,
}

impl AutomationMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::Paused => "paused",
        }
    }
}

/// Policy for Works. The emergency switch has priority over every policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkReviewPolicy {
    Ai,
    Human,
    Hybrid,
}

impl WorkReviewPolicy {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "ai" => Some(Self::Ai),
            "human" => Some(Self::Human),
            "hybrid" => Some(Self::Hybrid),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ai => "ai",
            Self::Human => "human",
            Self::Hybrid => "hybrid",
        }
    }
}

/// Evaluator configuration. Qualification (#182/MOD-06) has no runtime path in this release: the
/// OpenAI moderation evaluator is the operator's opt-in and is reported as unqualified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvaluatorReadiness {
    NotConfigured,
    Mock536,
    OpenAiUnqualified,
}

impl EvaluatorReadiness {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotConfigured => "not_configured",
            Self::Mock536 => "mock_#536",
            Self::OpenAiUnqualified => "openai_moderation_unqualified",
        }
    }

    /// Where a new submission goes when neither the switch nor the policy names people.
    pub const fn routing(self) -> &'static str {
        match self {
            Self::NotConfigured => "human_queue",
            Self::Mock536 => "scripted_mock",
            Self::OpenAiUnqualified => "openai_moderation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomationChange {
    Mode(AutomationMode),
    WorkReviewPolicy(WorkReviewPolicy),
}

impl AutomationChange {
    pub const fn requires_reauthentication(self) -> bool {
        matches!(
            self,
            Self::Mode(AutomationMode::Enabled)
                | Self::WorkReviewPolicy(WorkReviewPolicy::Ai | WorkReviewPolicy::Hybrid)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AutomationVersion(i64);

impl AutomationVersion {
    pub const FIRST: Self = Self(1);

    pub fn new(raw: i64) -> Option<Self> {
        (raw >= 1).then_some(Self(raw))
    }

    pub const fn get(self) -> i64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AutomationError {
    #[error("automation mode changed since the expected version")]
    Stale,
    #[error("the requested mode already holds")]
    Unchanged,
    #[error("a mode change needs a reason")]
    ReasonRequired,
    #[error("automation version cannot advance")]
    VersionExhausted,
    #[error(transparent)]
    Authority(#[from] AuthorityRefusal),
}

/// Audit row of an accepted mode change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomationAudit {
    pub admin: PrincipalId,
    pub change: AutomationChange,
    pub version: AutomationVersion,
    pub reason: DecisionReason,
    pub at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Automation {
    mode: AutomationMode,
    work_review_policy: WorkReviewPolicy,
    version: AutomationVersion,
}

impl Automation {
    pub const INITIAL: Self = Self {
        mode: AutomationMode::Enabled,
        work_review_policy: WorkReviewPolicy::Hybrid,
        version: AutomationVersion::FIRST,
    };

    pub const fn restore(
        mode: AutomationMode,
        work_review_policy: WorkReviewPolicy,
        version: AutomationVersion,
    ) -> Self {
        Self {
            mode,
            work_review_policy,
            version,
        }
    }

    pub const fn mode(self) -> AutomationMode {
        self.mode
    }

    pub const fn work_review_policy(self) -> WorkReviewPolicy {
        self.work_review_policy
    }

    pub const fn human_queue_origin(self, evaluator: EvaluatorReadiness) -> Option<CaseOrigin> {
        match (self.mode, self.work_review_policy, evaluator) {
            (AutomationMode::Paused, _, _) => Some(CaseOrigin::AutomationPaused),
            (_, WorkReviewPolicy::Human, _) => Some(CaseOrigin::HumanPolicy),
            (_, _, EvaluatorReadiness::NotConfigured) => Some(CaseOrigin::EvaluatorUncertain),
            (_, _, EvaluatorReadiness::Mock536 | EvaluatorReadiness::OpenAiUnqualified) => None,
        }
    }

    pub const fn version(self) -> AutomationVersion {
        self.version
    }

    /// Replay of a MOD-14 switch change.
    pub fn set(
        self,
        directory: &ModerationDirectory,
        admin: PrincipalId,
        expected: AutomationVersion,
        mode: AutomationMode,
        reason: Option<DecisionReason>,
        now: OffsetDateTime,
    ) -> Result<(Self, AutomationAudit), AutomationError> {
        self.change(
            directory,
            admin,
            expected,
            AutomationChange::Mode(mode),
            reason,
            now,
        )
    }

    /// One policy or switch change against the shared state version.
    pub fn change(
        self,
        directory: &ModerationDirectory,
        admin: PrincipalId,
        expected: AutomationVersion,
        change: AutomationChange,
        reason: Option<DecisionReason>,
        now: OffsetDateTime,
    ) -> Result<(Self, AutomationAudit), AutomationError> {
        directory.require_admin(admin, now)?;
        if expected != self.version {
            return Err(AutomationError::Stale);
        }
        let mut next = self;
        match change {
            AutomationChange::Mode(mode) if mode != self.mode => next.mode = mode,
            AutomationChange::WorkReviewPolicy(policy) if policy != self.work_review_policy => {
                next.work_review_policy = policy;
            }
            _ => return Err(AutomationError::Unchanged),
        }
        let reason = reason.ok_or(AutomationError::ReasonRequired)?;
        let version = AutomationVersion(
            self.version
                .0
                .checked_add(1)
                .ok_or(AutomationError::VersionExhausted)?,
        );
        next.version = version;
        Ok((
            next,
            AutomationAudit {
                admin,
                change,
                version,
                reason,
                at: now,
            },
        ))
    }
}
