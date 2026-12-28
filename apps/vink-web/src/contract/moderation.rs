//! Browser-owned representations of the private moderation API.
use super::profile::AvatarRef;
use super::publication::{AuthorPublicationState, Decision};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Appeal {
    pub id: String,
    pub work_id: String,
    pub revision_id: String,
    pub decision_version: i64,
    pub state: String,
    pub notice: String,
    pub resolution_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resulting_decision_version: Option<i64>,
    pub created_at: String,
}
/// `POST /works/{work}/revisions/{revision}/appeals`. An absent reason files without one; the
/// JSON form omits it, as before typed requests.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FileAppealRequest {
    pub expected_decision_version: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Filed {
    pub appeal: Appeal,
    pub replayed: bool,
}

/// Who made a work decision, as its author may know them (MOD-04). A source this build does not
/// recognise names no one; it is never read as a bot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecidedBy {
    Bot,
    Moderator,
    Admin,
    #[serde(other)]
    Unknown,
}

/// The deciding Moderator's current public face. The API sends no account ID, handle or link.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DecisionReviewer {
    pub pen_name: String,
    #[serde(default)]
    pub avatar: Option<AvatarRef>,
}

/// The owner's outcome and permitted reason for one concluded decision.
#[derive(Clone, Debug, Deserialize)]
pub struct AuthorWorkDecision {
    pub revision_id: String,
    pub decision_version: i64,
    pub outcome: Decision,
    pub is_current: bool,
    #[serde(default)]
    pub action_required: bool,
    pub can_appeal: bool,
    pub reason: Option<String>,
    pub reason_message: Option<String>,
    pub reason_code: Option<String>,
    pub reason_kind: Option<super::publication::WorkRejectionKind>,
    pub decided_at: String,
    /// Absent from an older server, and for a decision whose source was never recorded.
    #[serde(default)]
    pub decided_by: Option<DecidedBy>,
    /// Only for a Moderator who still has a public profile.
    #[serde(default)]
    pub reviewer: Option<DecisionReviewer>,
}

/// The Desk detail reads these facts together from one snapshot.
#[derive(Clone, Debug, Deserialize)]
pub struct AuthorWorkReview {
    pub state: AuthorPublicationState,
    pub appeals: Vec<Appeal>,
    pub decisions: Vec<AuthorWorkDecision>,
}

#[cfg(test)]
#[test]
fn decision_history_preserves_the_previous_outcome() {
    let review: AuthorWorkReview = serde_json::from_str(include_str!(
        "../../../../services/vink-app/contracts/http/v1/fixtures/publication.review.json"
    ))
    .unwrap();
    let [current, previous] = review.decisions.as_slice() else {
        panic!("expected two decision versions")
    };
    assert!(current.is_current && !previous.is_current);
    assert_eq!(current.revision_id, previous.revision_id);
    assert_eq!(
        (current.decision_version, current.outcome),
        (3, Decision::Approved)
    );
    assert_eq!(
        (previous.decision_version, previous.outcome),
        (2, Decision::Rejected)
    );
    assert_eq!(previous.reason.as_deref(), Some("Cần xem lại chính sách"));
    assert_eq!(review.state.revisions[0].decision_version, Some(3));
    assert_eq!(
        review.appeals[0].decision_version,
        previous.decision_version
    );
    assert_eq!(
        review.appeals[0].resulting_decision_version,
        Some(current.decision_version)
    );
    assert_eq!(
        review.appeals[0].author_reason.as_deref(),
        Some("Xin xem lại đoạn đã gửi.")
    );
    assert_eq!(review.appeals[0].state, "reversed");
    assert_eq!(current.decided_by, Some(DecidedBy::Admin));
    assert_eq!(current.reviewer, None);
    assert_eq!(previous.decided_by, Some(DecidedBy::Moderator));
    let reviewer = previous.reviewer.as_ref().unwrap();
    assert_eq!(reviewer.pen_name, "An Nhiên");
    assert_eq!(reviewer.avatar.as_ref().unwrap().id, "mau");
}

/// #1372 AC-08: an answer from a server without the source fields still reads, and a source from
/// a newer server is unknown rather than one of the three.
#[cfg(test)]
#[test]
fn a_decision_reads_without_its_source_and_never_guesses_one() {
    let mut review: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../services/vink-app/contracts/http/v1/fixtures/publication.review.json"
    ))
    .unwrap();
    let decisions = review["decisions"].as_array_mut().unwrap();
    for key in ["decided_by", "reviewer"] {
        decisions[1].as_object_mut().unwrap().remove(key);
    }
    decisions[0]["decided_by"] = "panel".into();
    let review: AuthorWorkReview = serde_json::from_value(review).unwrap();
    assert_eq!(review.decisions[0].decided_by, Some(DecidedBy::Unknown));
    assert_eq!(review.decisions[1].decided_by, None);
    assert_eq!(review.decisions[1].reviewer, None);
    assert_eq!(
        review.decisions[1].reason.as_deref(),
        Some("Cần xem lại chính sách")
    );
}
