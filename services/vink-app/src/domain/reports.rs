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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    Dismissed,
    Actioned(Option<i64>),
    Escalated,
    ContentChanged,
}

impl Disposition {
    pub const fn status(self) -> &'static str {
        match self {
            Self::Dismissed => "dismissed",
            Self::Actioned(_) => "actioned",
            Self::Escalated => "escalated",
            Self::ContentChanged => "content_changed",
        }
    }

    pub(crate) fn validate(self, reviewer: ReportReviewer) -> Result<Option<i64>, &'static str> {
        match (self, reviewer) {
            (Self::Escalated, ReportReviewer::Product(_))
            | (Self::Actioned(None), ReportReviewer::Feedback(_))
            | (Self::ContentChanged, ReportReviewer::Product(_) | ReportReviewer::Escalated(_))
            | (Self::Dismissed, _) => Ok(None),
            (
                Self::Actioned(Some(version)),
                ReportReviewer::Product(_) | ReportReviewer::Escalated(_),
            ) if version > 0 => Ok(Some(version)),
            _ => Err("disposition"),
        }
    }
}

/// Authoritative Staff resolution choice advertised in `GET /staff/.../reports/{id}` (CHOICE-01a).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllowedStaffDisposition {
    Dismissed,
    Actioned,
    ContentChanged,
}

impl AllowedStaffDisposition {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dismissed => "dismissed",
            Self::Actioned => "actioned",
            Self::ContentChanged => "content_changed",
        }
    }
}

/// VDR-REPORT-RESOLUTION@r2: a work report may close as `content_changed` only when no human
/// withdrawal decision qualifies for `actioned` and the reported revision is no longer public.
pub fn work_content_changed_eligible(
    reported_revision: Option<Uuid>,
    current_public_revision: Option<Uuid>,
    has_eligible_action: bool,
) -> bool {
    !has_eligible_action
        && reported_revision.is_some()
        && current_public_revision != reported_revision
}

/// VDR-REPORT-RESOLUTION@r2: a comment report may close as `content_changed` only when no
/// hide/remove decision qualifies for `actioned` and the writer removed the comment themselves.
/// Pending-review, public, hidden and moderation-removed comments fail closed.
pub fn comment_content_changed_eligible(removal: Option<&str>, has_eligible_action: bool) -> bool {
    !has_eligible_action && removal == Some("author")
}

/// Computes the exact dispositions that Staff `resolve_report` will admit for the current snapshot.
pub fn allowed_staff_dispositions(
    is_open: bool,
    self_reported: bool,
    is_feedback: bool,
    has_eligible_action: bool,
    content_changed_eligible: bool,
) -> Vec<AllowedStaffDisposition> {
    if !is_open || self_reported {
        return Vec::new();
    }
    if is_feedback {
        return vec![
            AllowedStaffDisposition::Actioned,
            AllowedStaffDisposition::Dismissed,
        ];
    }
    if has_eligible_action {
        vec![
            AllowedStaffDisposition::Actioned,
            AllowedStaffDisposition::Dismissed,
        ]
    } else if content_changed_eligible {
        vec![
            AllowedStaffDisposition::ContentChanged,
            AllowedStaffDisposition::Dismissed,
        ]
    } else {
        vec![AllowedStaffDisposition::Dismissed]
    }
}

pub struct Resolution {
    pub expected_version: i64,
    pub disposition: Disposition,
    pub reason: DecisionReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkTargetState {
    ReportedRevisionPublic,
    ReportedRevisionWithdrawn,
    NewerRevisionPublic,
    NotPublic,
}

impl WorkTargetState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReportedRevisionPublic => "reported_revision_public",
            Self::ReportedRevisionWithdrawn => "reported_revision_withdrawn",
            Self::NewerRevisionPublic => "newer_revision_public",
            Self::NotPublic => "not_public",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentTargetState {
    Public,
    Hidden,
    RemovedByModeration,
    RemovedByAuthor,
    PendingReview,
    Unknown,
}

impl CommentTargetState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Hidden => "hidden",
            Self::RemovedByModeration => "removed_by_moderation",
            Self::RemovedByAuthor => "removed_by_author",
            Self::PendingReview => "pending_review",
            Self::Unknown => "unknown",
        }
    }
}

pub fn classify_work_target_state(
    reported_revision: Option<Uuid>,
    current_public_revision: Option<Uuid>,
    reported_revision_withdrawn: bool,
    reported_revision_moderation: Option<&str>,
) -> WorkTargetState {
    if reported_revision.is_some() && current_public_revision == reported_revision {
        WorkTargetState::ReportedRevisionPublic
    } else if reported_revision_withdrawn && reported_revision_moderation == Some("rejected") {
        WorkTargetState::ReportedRevisionWithdrawn
    } else if current_public_revision.is_some() {
        WorkTargetState::NewerRevisionPublic
    } else {
        WorkTargetState::NotPublic
    }
}

pub fn classify_comment_target_state(
    removal: Option<&str>,
    review: Option<&str>,
    latest_decision_action: Option<&str>,
) -> CommentTargetState {
    match (removal, review) {
        (Some("author"), _) => CommentTargetState::RemovedByAuthor,
        (Some("moderation"), _) => CommentTargetState::RemovedByModeration,
        (Some(_), _) => CommentTargetState::Unknown,
        (None, Some("approved"))
            if matches!(latest_decision_action, None | Some("approve" | "restore")) =>
        {
            CommentTargetState::Public
        }
        (None, Some("rejected")) if latest_decision_action == Some("hide") => {
            CommentTargetState::Hidden
        }
        (None, Some("pending")) => CommentTargetState::PendingReview,
        _ => CommentTargetState::Unknown,
    }
}

pub fn disclosed_title(raw: Option<String>) -> Option<String> {
    raw.filter(|title| !title.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_work_target_states_without_conflating_later_revisions() {
        let rev_a = Some(Uuid::from_u128(1));
        let rev_b = Some(Uuid::from_u128(2));

        // Reported revision still public.
        assert_eq!(
            classify_work_target_state(rev_a, rev_a, false, Some("approved")),
            WorkTargetState::ReportedRevisionPublic
        );
        // Withdrawn then republished as the same revision.
        assert_eq!(
            classify_work_target_state(rev_a, rev_a, true, Some("approved")),
            WorkTargetState::ReportedRevisionPublic
        );
        // Withdrawn then author publishes a newer revision.
        assert_eq!(
            classify_work_target_state(rev_a, rev_b, true, Some("rejected")),
            WorkTargetState::ReportedRevisionWithdrawn
        );
        // Withdrawn then appeal reversed while a newer revision is public.
        assert_eq!(
            classify_work_target_state(rev_a, rev_b, true, Some("approved")),
            WorkTargetState::NewerRevisionPublic
        );
        // Reported revision not withdrawn, author published a newer revision.
        assert_eq!(
            classify_work_target_state(rev_a, rev_b, false, Some("approved")),
            WorkTargetState::NewerRevisionPublic
        );
        // Newer revision later withdrawn, reported revision never withdrawn.
        assert_eq!(
            classify_work_target_state(rev_a, None, false, Some("approved")),
            WorkTargetState::NotPublic
        );
        // Missing reported revision and no public revision.
        assert_eq!(
            classify_work_target_state(None, None, false, None),
            WorkTargetState::NotPublic
        );
    }

    #[test]
    fn classifies_comment_target_states_fail_closed_on_unknown() {
        for action in [None, Some("approve"), Some("restore")] {
            assert_eq!(
                classify_comment_target_state(None, Some("approved"), action),
                CommentTargetState::Public
            );
        }
        assert_eq!(
            classify_comment_target_state(None, Some("rejected"), Some("hide")),
            CommentTargetState::Hidden
        );
        assert_eq!(
            classify_comment_target_state(Some("moderation"), Some("approved"), Some("remove")),
            CommentTargetState::RemovedByModeration
        );
        assert_eq!(
            classify_comment_target_state(Some("author"), Some("approved"), None),
            CommentTargetState::RemovedByAuthor
        );
        assert_eq!(
            classify_comment_target_state(None, Some("pending"), None),
            CommentTargetState::PendingReview
        );
        // Unknown or inconsistent values never default to Public.
        for (removal, review, action) in [
            (Some("legacy_other"), Some("approved"), None),
            (None, Some("approved"), Some("future_action")),
            (None, Some("approved"), Some("hide")),
            (None, Some("rejected"), Some("reject")),
            (None, Some("rejected"), None),
            (None, Some("future_state"), None),
            (None, None, None),
        ] {
            assert_eq!(
                classify_comment_target_state(removal, review, action),
                CommentTargetState::Unknown,
                "{removal:?}/{review:?}/{action:?}"
            );
        }
    }

    #[test]
    fn disclosed_title_rejects_blank_and_preserves_vietnamese() {
        assert_eq!(
            disclosed_title(Some("Mưa trên phố cũ".into())),
            Some("Mưa trên phố cũ".into())
        );
        assert_eq!(disclosed_title(None), None);
        assert_eq!(disclosed_title(Some("".into())), None);
        assert_eq!(disclosed_title(Some("   \t ".into())), None);
    }

    #[test]
    fn disposition_validate_enforces_lane_rules_including_content_changed() {
        let actor = PrincipalId::from_uuid(Uuid::from_u128(9));
        let product = ReportReviewer::Product(actor);
        let escalated = ReportReviewer::Escalated(actor);
        let feedback = ReportReviewer::Feedback(actor);

        // AC-04, AC-12: content_changed admitted for Product and Escalated content lanes.
        assert_eq!(Disposition::ContentChanged.validate(product), Ok(None));
        assert_eq!(Disposition::ContentChanged.validate(escalated), Ok(None));
        // AC-07: Feedback lane refuses content_changed and escalated.
        assert_eq!(
            Disposition::ContentChanged.validate(feedback),
            Err("disposition")
        );
        assert_eq!(
            Disposition::Escalated.validate(feedback),
            Err("disposition")
        );
        assert_eq!(
            Disposition::Escalated.validate(escalated),
            Err("disposition")
        );
        assert_eq!(Disposition::Escalated.validate(product), Ok(None));
        assert_eq!(Disposition::Actioned(None).validate(feedback), Ok(None));
        assert_eq!(
            Disposition::Actioned(Some(2)).validate(feedback),
            Err("disposition")
        );
        assert_eq!(
            Disposition::Actioned(None).validate(escalated),
            Err("disposition")
        );
        assert_eq!(
            Disposition::Actioned(Some(0)).validate(product),
            Err("disposition")
        );
        assert_eq!(
            Disposition::Actioned(Some(3)).validate(product),
            Ok(Some(3))
        );
        assert_eq!(
            Disposition::Actioned(Some(3)).validate(escalated),
            Ok(Some(3))
        );
        for reviewer in [product, escalated, feedback] {
            assert_eq!(Disposition::Dismissed.validate(reviewer), Ok(None));
        }
    }

    #[test]
    fn content_changed_eligibility_and_staff_options_never_overlap_actioned() {
        let rev_a = Some(Uuid::from_u128(1));
        let rev_b = Some(Uuid::from_u128(2));

        assert!(!work_content_changed_eligible(rev_a, rev_a, false));
        assert!(work_content_changed_eligible(rev_a, rev_b, false));
        assert!(work_content_changed_eligible(rev_a, None, false));
        assert!(!work_content_changed_eligible(rev_a, None, true));
        assert!(!work_content_changed_eligible(None, None, false));

        assert!(comment_content_changed_eligible(Some("author"), false));
        assert!(!comment_content_changed_eligible(Some("author"), true));
        assert!(!comment_content_changed_eligible(None, false));
        assert!(!comment_content_changed_eligible(Some("moderation"), false));
        assert!(!comment_content_changed_eligible(Some("other"), false));

        assert_eq!(
            allowed_staff_dispositions(false, false, false, true, false),
            Vec::<AllowedStaffDisposition>::new()
        );
        assert_eq!(
            allowed_staff_dispositions(true, true, true, false, false),
            Vec::<AllowedStaffDisposition>::new()
        );
        assert_eq!(
            allowed_staff_dispositions(true, false, true, false, true),
            vec![
                AllowedStaffDisposition::Actioned,
                AllowedStaffDisposition::Dismissed,
            ]
        );
        assert_eq!(
            allowed_staff_dispositions(true, false, false, true, true),
            vec![
                AllowedStaffDisposition::Actioned,
                AllowedStaffDisposition::Dismissed,
            ]
        );
        assert_eq!(
            allowed_staff_dispositions(true, false, false, false, true),
            vec![
                AllowedStaffDisposition::ContentChanged,
                AllowedStaffDisposition::Dismissed,
            ]
        );
        assert_eq!(
            allowed_staff_dispositions(true, false, false, false, false),
            vec![AllowedStaffDisposition::Dismissed]
        );
    }
}
