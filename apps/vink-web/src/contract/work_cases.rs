//! Product Moderator reads and commands for submitted works (#1298). Private, `no-store`, and
//! held only by the mounted page: never cached, stored or rendered by the server.
use super::profile::AvatarRef;
use super::{DocumentDto, DraftImage};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct WorkCase {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_kind: Option<String>,
    pub id: String,
    pub title: Option<String>,
    pub state: String,
    /// Present only while the viewer holds the case.
    pub claimed_by: Option<String>,
    pub created_at: String,
    pub author_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<AvatarRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct WorkCasePage {
    pub authority_key: String,
    pub items: Vec<WorkCase>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct WorkCaseNote {
    pub id: String,
    pub note: String,
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct WorkCaseDetail {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_kind: Option<String>,
    #[serde(default)]
    pub images: Vec<DraftImage>,
    pub id: String,
    pub revision_id: Option<String>,
    pub title: Option<String>,
    pub document: Option<DocumentDto>,
    pub author_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<AvatarRef>,
    pub version: i64,
    pub state: String,
    pub claimed_by: Option<String>,
    pub notes: Vec<WorkCaseNote>,
    pub created_at: String,
}

/// Body of claim, release and escalate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WorkCaseVersion {
    pub expected_version: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AddWorkCaseNote {
    pub expected_version: i64,
    pub note: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkCaseVerdict {
    Approved,
    Rejected,
}

impl WorkCaseVerdict {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::Rejected => "rejected",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ConcludeWorkCase {
    pub expected_version: i64,
    pub verdict: WorkCaseVerdict,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct WorkCaseStatus {
    pub version: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct WorkCaseOutcome {
    pub verdict: WorkCaseVerdict,
}
