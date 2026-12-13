//! User Report V1 admits one bounded submission and a separate, versioned review decision.

use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::discussion::submission::CommandKey;
use super::ids::{CommentId, PrincipalId, WorkId};
use super::moderation::DecisionReason;
use super::moderation::authority::ReviewActor;

#[derive(Clone, Copy)]
pub enum ReportSubject {
    Work(WorkId),
    Comment(CommentId),
    Feedback,
}

impl ReportSubject {
    pub(crate) const fn kind(self) -> &'static str {
        match self {
            Self::Work(_) => "content_work",
            Self::Comment(_) => "content_comment",
            Self::Feedback => "account_privacy_tech",
        }
    }

    pub(crate) const fn id(self) -> Option<Uuid> {
        match self {
            Self::Work(id) => Some(id.as_uuid()),
            Self::Comment(id) => Some(id.as_uuid()),
            Self::Feedback => None,
        }
    }
}

pub struct Submission {
    pub(crate) subject: ReportSubject,
    pub(crate) reason: &'static str,
    pub(crate) details: Option<String>,
    pub(crate) key: CommandKey,
}

impl Submission {
    pub const fn subject_id(&self) -> Option<Uuid> {
        self.subject.id()
    }

    pub const fn reason(&self) -> &'static str {
        self.reason
    }

    pub fn parse(
        subject: ReportSubject,
        reason: &str,
        details: Option<String>,
        key: &str,
    ) -> Result<Self, &'static str> {
        let allowed: &[&str] = match subject {
            ReportSubject::Feedback => &["account", "privacy", "technical"],
            _ => &["spam", "harassment", "policy_violation", "other"],
        };
        let reason = allowed
            .iter()
            .copied()
            .find(|choice| *choice == reason)
            .ok_or("reason")?;
        let details = details
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        if details.as_ref().is_some_and(|value| {
            value.chars().count() > 2_000
                || value
                    .chars()
                    .any(|c| c.is_control() && c != '\n' && c != '\t' && c != '\r')
        }) || (matches!(subject, ReportSubject::Feedback) && details.is_none())
        {
            return Err("details");
        }
        Ok(Self {
            subject,
            reason,
            details,
            key: CommandKey::parse(key).map_err(|_| "command_key")?,
        })
    }

    pub(crate) fn digest(&self) -> [u8; 32] {
        let mut digest = Sha256::new();
        digest.update(self.subject.kind());
        digest.update([0]);
        if let Some(id) = self.subject.id() {
            digest.update(id.as_bytes());
        }
        digest.update([0]);
        digest.update(self.reason);
        digest.update([0]);
        if let Some(details) = &self.details {
            digest.update(details);
        }
        digest.finalize().into()
    }
}

#[derive(Clone, Copy)]
pub enum ReportReviewer {
    Product(PrincipalId),
    Escalated(PrincipalId),
    Feedback(PrincipalId),
}

impl ReportReviewer {
    pub(crate) const fn actor(self) -> ReviewActor {
        match self {
            Self::Product(id) => ReviewActor::Moderator(id),
            Self::Escalated(id) | Self::Feedback(id) => ReviewActor::Admin(id),
        }
    }

    pub(crate) const fn lane(self) -> &'static str {
        match self {
            Self::Product(_) => "product",
            Self::Escalated(_) => "escalated",
            Self::Feedback(_) => "feedback",
        }
    }
}

#[derive(Clone, Copy)]
pub enum Disposition {
    Dismissed,
    Actioned(Option<i64>),
    Escalated,
}

impl Disposition {
    pub const fn status(self) -> &'static str {
        match self {
            Self::Dismissed => "dismissed",
            Self::Actioned(_) => "actioned",
            Self::Escalated => "escalated",
        }
    }

    pub(crate) fn validate(self, reviewer: ReportReviewer) -> Result<Option<i64>, &'static str> {
        match (self, reviewer) {
            (Self::Escalated, ReportReviewer::Product(_))
            | (Self::Actioned(None), ReportReviewer::Feedback(_))
            | (Self::Dismissed, _) => Ok(None),
            (
                Self::Actioned(Some(version)),
                ReportReviewer::Product(_) | ReportReviewer::Escalated(_),
            ) if version > 0 => Ok(Some(version)),
            _ => Err("disposition"),
        }
    }
}

pub struct Resolution {
    pub expected_version: i64,
    pub disposition: Disposition,
    pub reason: DecisionReason,
}
