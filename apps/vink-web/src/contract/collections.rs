//! Product Web representations of the Collections v1 wire contract.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerListing {
    #[serde(flatten)]
    pub summary: Summary,
    pub member_count: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub collection_id: String,
    pub name: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    #[serde(flatten)]
    pub summary: Summary,
    pub readable_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub work_id: String,
    pub revision_id: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicCollection {
    #[serde(flatten)]
    pub listing: Listing,
    pub members: Page<Member>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadingContext {
    #[serde(flatten)]
    pub summary: Summary,
    pub position: usize,
    pub readable_count: usize,
    pub previous_work_id: Option<String>,
    pub next_work_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PublicRead {
    Author(String),
    Detail(String),
    Reader {
        work: String,
        selected: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PublicProjection {
    List(Page<Listing>),
    Detail(PublicCollection),
    Context(ReadingContext),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    Private,
    Public,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct OwnerMember {
    pub work_id: String,
    pub available: bool,
    pub title: Option<String>,
    /// Absent for an unavailable work and on legacy servers.
    #[serde(default)]
    pub status: Option<MemberStatus>,
}

/// Why the public cannot read a member yet; `Published` means it can.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberStatus {
    Published,
    Hidden,
    Private,
    Pending,
    Rejected,
    Unpublished,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct OwnerCollection {
    #[serde(flatten)]
    pub summary: Summary,
    pub audience: Audience,
    pub metadata_version: i64,
    pub order_version: i64,
    pub members: Vec<OwnerMember>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Metadata {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    Edit {
        expected_metadata_version: i64,
        expected_audience: Audience,
        #[serde(flatten)]
        metadata: Metadata,
    },
    Delete,
    Add {
        work_id: String,
    },
    Remove {
        work_id: String,
    },
    Reorder {
        expected_order_version: i64,
        work_ids: Vec<String>,
    },
    SetAudience {
        expected_metadata_version: i64,
        audience: Audience,
    },
}

#[derive(Clone, Debug, Deserialize)]
pub struct Receipt {
    pub collection_id: String,
    pub applied: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_collection_decodes_the_app_fixture() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/collections.public-page.json"
        ))
        .unwrap();
        let page: PublicCollection = serde_json::from_value(fixture.clone()).unwrap();
        assert_eq!(serde_json::to_value(page).unwrap(), fixture);
    }
}
