//! Admin overrides of one exact public revision (Taxonomy V2 Q09/Q10/Q17/Q18, #736).
//!
//! An operator adds, excludes or clears ONE child theme on `(work, exact public revision)`,
//! naming the override version they last read. Raw operator input becomes a domain
//! [`OverrideCommand`] only through [`OverrideTag::validate`]; the command, a
//! [`ClassificationAuthority`] and a short reason go to ONE [`ClassificationStore`] transaction
//! that rechecks the readable pointer, decides with `decide_override` and writes the change and
//! its audit row together. The application maps the outcome; it restates no override rule.
//!
//! What this authority does NOT open: no manuscript, draft or private revision is read or
//! returned (only identities), the author's draft tags, snapshot and digest are never written,
//! and a revision that is not readable now is refused, so an override cannot make a withdrawn or
//! private revision visible. A conflict means "read the revision's overrides again", never
//! "refresh the version and resend".

use super::Vink;
use super::ports::{ClassificationStore, OverrideStoreOutcome, RevisionOverrides, StoreError};
use crate::domain::ids::{PrincipalId, RevisionId, TagId, WorkId};
use crate::domain::taxonomy::{
    OverrideCommand, OverrideKind, OverrideOutcome, OverrideRefusal, OverrideVersion, OverrideWrite,
};

/// Authority to classify revisions (Admin overrides). Only the operator entrypoint constructs
/// one; it is separate from [`super::catalog::CuratorAuthority`], and no moderation or comment
/// grant implies it (Q04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassificationAuthority(Classifier);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Classifier {
    Operator,
    Scratch(PrincipalId),
}

impl ClassificationAuthority {
    /// The operator command `vink-app tag override …`: whoever runs it holds the App database
    /// credential. The audit records that credential, not a person.
    pub const fn operator() -> Self {
        Self(Classifier::Operator)
    }

    pub const fn scratch(actor: PrincipalId) -> Self {
        Self(Classifier::Scratch(actor))
    }
    pub(crate) const fn scratch_actor(self) -> Option<PrincipalId> {
        match self.0 {
            Classifier::Operator => None,
            Classifier::Scratch(actor) => Some(actor),
        }
    }

    /// The name stored in the audit row.
    pub const fn audit_name(self) -> &'static str {
        match self.0 {
            Classifier::Operator => "operator",
            Classifier::Scratch(_) => "taxonomy_fixture",
        }
    }
}

/// Most characters of an override reason.
pub const MAX_REASON_CHARS: usize = 200;

/// The operator's minimal reason for one override: one line, 1–200 characters after trimming.
/// It is audit text about a classification, never a place for manuscript text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverrideReason(String);

impl OverrideReason {
    pub fn parse(raw: &str) -> Option<Self> {
        let text = raw.trim();
        let lawful = !text.is_empty()
            && text.chars().count() <= MAX_REASON_CHARS
            && !text
                .chars()
                .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'));
        lawful.then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Untrusted operator input for one override command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverrideTag {
    /// The override version the operator last read (`vink-app tag overrides …`; 1 when none).
    pub expected_version: i64,
    pub work: String,
    pub revision: String,
    pub tag: String,
    pub kind: OverrideKind,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OverrideInput {
    #[error("override version must be an integer >= 1")]
    ExpectedVersion,
    #[error("work must be a work UUID")]
    Work,
    #[error("revision must be a revision UUID")]
    Revision,
    #[error("tag must be a tag UUID")]
    Tag,
    #[error("reason must be one line of 1 to {MAX_REASON_CHARS} characters")]
    Reason,
}

impl OverrideInput {
    pub const fn field(&self) -> &'static str {
        match self {
            Self::ExpectedVersion => "override_version",
            Self::Work => "work",
            Self::Revision => "revision",
            Self::Tag => "tag",
            Self::Reason => "reason",
        }
    }
}

/// A validated override command for one work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkOverride {
    pub work: WorkId,
    pub command: OverrideCommand,
    pub reason: OverrideReason,
}

impl OverrideTag {
    /// The only path from raw operator input to a domain command. Pure: it reads nothing, so it
    /// runs before any connection.
    pub fn validate(&self) -> Result<WorkOverride, OverrideInput> {
        let expected =
            OverrideVersion::new(self.expected_version).ok_or(OverrideInput::ExpectedVersion)?;
        let work = WorkId::parse(&self.work).ok_or(OverrideInput::Work)?;
        let revision = RevisionId::parse(&self.revision).ok_or(OverrideInput::Revision)?;
        let tag = TagId::parse(&self.tag).ok_or(OverrideInput::Tag)?;
        let reason = OverrideReason::parse(&self.reason).ok_or(OverrideInput::Reason)?;
        Ok(WorkOverride {
            work,
            command: OverrideCommand {
                revision,
                expected,
                tag,
                kind: self.kind,
            },
            reason,
        })
    }
}

/// Operator-facing refusals; nothing was written, audit included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverrideRejection {
    NotAuthorized,
    /// The revision is not the work's readable publication now.
    NotReadable,
    UnknownTag(TagId),
    /// A form or a root: overrides attach child themes only.
    NotChild(TagId),
    /// A retired child cannot be newly added; excluding or clearing it is allowed.
    Retired(TagId),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OverrideError {
    #[error("invalid input: {0}")]
    Invalid(#[from] OverrideInput),
    /// Nothing written; read the revision's overrides again and decide again.
    #[error("overrides changed; current version is {}", current.get())]
    Conflict { current: OverrideVersion },
    #[error("override refused")]
    Rejected(OverrideRejection),
    #[error("not found")]
    NotFound,
    #[error("storage unavailable")]
    Unavailable,
    #[error("internal error")]
    Internal,
}

impl From<StoreError> for OverrideError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Unavailable(_) => Self::Unavailable,
            StoreError::Integrity(_)
            | StoreError::UnknownPrincipal
            | StoreError::PrincipalSuspended
            | StoreError::BotRoleForbidden => Self::Internal,
        }
    }
}

impl<S> Vink<S>
where
    S: ClassificationStore,
{
    pub async fn override_revision_tag(
        &self,
        authority: ClassificationAuthority,
        request: WorkOverride,
    ) -> Result<OverrideWrite, OverrideError> {
        use OverrideRefusal as R;
        let outcome = self
            .store
            .override_revision_tag(authority, request.work, &request.command, &request.reason)
            .await?;
        let rejected = |rejection| Err(OverrideError::Rejected(rejection));
        match outcome {
            OverrideStoreOutcome::NotReadable => rejected(OverrideRejection::NotReadable),
            OverrideStoreOutcome::Decided(OverrideOutcome::Accepted(write)) => Ok(write),
            OverrideStoreOutcome::Decided(OverrideOutcome::Conflict { current }) => {
                Err(OverrideError::Conflict { current })
            }
            OverrideStoreOutcome::Decided(OverrideOutcome::Refused(refusal)) => match refusal {
                R::NotAuthorized => rejected(OverrideRejection::NotAuthorized),
                R::UnknownTag(id) => rejected(OverrideRejection::UnknownTag(id)),
                R::NotChild(id) => rejected(OverrideRejection::NotChild(id)),
                R::Retired(id) => rejected(OverrideRejection::Retired(id)),
                R::InvalidFacts | R::VersionExhausted => Err(OverrideError::Internal),
            },
        }
    }

    /// The operator's read of one revision: readability now, version, effective overrides with
    /// their canonical groups, and the history. Identities only.
    pub async fn revision_overrides(
        &self,
        work: &str,
        revision: &str,
    ) -> Result<RevisionOverrides, OverrideError> {
        let work = WorkId::parse(work).ok_or(OverrideInput::Work)?;
        let revision = RevisionId::parse(revision).ok_or(OverrideInput::Revision)?;
        self.store
            .revision_overrides(work, revision)
            .await?
            .ok_or(OverrideError::NotFound)
    }
}
