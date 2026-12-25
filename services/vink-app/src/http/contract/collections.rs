//! HTTP v1 representations of Personal Collections. Owner and public types are distinct.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{application::collections as app, domain::publication::Audience};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MetadataInput {
    pub name: String,
    pub description: Option<String>,
}

impl MetadataInput {
    pub(in crate::http) fn validate(
        self,
    ) -> Result<crate::domain::collections::Metadata, app::CollectionError> {
        app::metadata(self.name, self.description)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectionAudience {
    Private,
    Public,
}

impl From<Audience> for CollectionAudience {
    fn from(audience: Audience) -> Self {
        match audience {
            Audience::Private => Self::Private,
            Audience::Public => Self::Public,
        }
    }
}

impl From<CollectionAudience> for Audience {
    fn from(audience: CollectionAudience) -> Self {
        match audience {
            CollectionAudience::Private => Self::Private,
            CollectionAudience::Public => Self::Public,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
pub enum CommandRequest {
    Edit {
        expected_metadata_version: i64,
        #[serde(default)]
        expected_audience: Option<CollectionAudience>,
        name: String,
        description: Option<String>,
    },
    Delete,
    Add {
        work_id: Uuid,
    },
    Remove {
        work_id: Uuid,
    },
    Reorder {
        expected_order_version: i64,
        work_ids: Vec<Uuid>,
    },
    SetAudience {
        expected_metadata_version: i64,
        audience: CollectionAudience,
    },
    // Only the command tag gets this fallback. Malformed fields still fail deserialization.
    #[serde(other, skip_serializing)]
    Unknown,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct CommandReceipt {
    pub collection_id: Uuid,
    pub applied: bool,
}

impl From<app::Receipt> for CommandReceipt {
    fn from(receipt: app::Receipt) -> Self {
        Self {
            collection_id: receipt.collection.as_uuid(),
            applied: receipt.applied,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct OwnerListing {
    #[serde(flatten)]
    pub summary: Summary,
    pub member_count: usize,
}

impl From<app::OwnerListing> for OwnerListing {
    fn from(item: app::OwnerListing) -> Self {
        Self {
            summary: item.summary.into(),
            member_count: item.member_count,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Summary {
    pub collection_id: Uuid,
    pub name: String,
    pub description: Option<String>,
}

impl From<app::CollectionSummary> for Summary {
    fn from(item: app::CollectionSummary) -> Self {
        Self {
            collection_id: item.id.as_uuid(),
            name: item.metadata.name().to_owned(),
            description: item.metadata.description().map(str::to_owned),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}

impl<T, U: From<T>> From<app::Page<T>> for Page<U> {
    fn from(page: app::Page<T>) -> Self {
        Self {
            items: page.items.into_iter().map(U::from).collect(),
            next_cursor: page.next_cursor,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct OwnerCollection {
    #[serde(flatten)]
    pub summary: Summary,
    pub audience: CollectionAudience,
    pub metadata_version: i64,
    pub order_version: i64,
    pub members: Vec<OwnerMember>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct OwnerMember {
    pub work_id: Uuid,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<MemberStatus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberStatus {
    Published,
    Hidden,
    Private,
    Pending,
    Rejected,
    Unpublished,
}

impl From<app::MemberStatus> for MemberStatus {
    fn from(status: app::MemberStatus) -> Self {
        match status {
            app::MemberStatus::Published => Self::Published,
            app::MemberStatus::Hidden => Self::Hidden,
            app::MemberStatus::Private => Self::Private,
            app::MemberStatus::Pending => Self::Pending,
            app::MemberStatus::Rejected => Self::Rejected,
            app::MemberStatus::Unpublished => Self::Unpublished,
        }
    }
}

impl From<app::OwnerCollection> for OwnerCollection {
    fn from(collection: app::OwnerCollection) -> Self {
        Self {
            summary: collection.summary.into(),
            audience: collection.audience.into(),
            metadata_version: collection.metadata_version,
            order_version: collection.order_version,
            members: collection
                .members
                .into_iter()
                .map(|member| OwnerMember {
                    work_id: member.work.as_uuid(),
                    available: member.available,
                    title: member.title.map(|title| title.as_str().to_owned()),
                    status: member.status.map(Into::into),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct PublicListing {
    #[serde(flatten)]
    pub summary: Summary,
    pub readable_count: usize,
}

impl From<app::PublicListing> for PublicListing {
    fn from(item: app::PublicListing) -> Self {
        Self {
            summary: item.summary.into(),
            readable_count: item.readable_count,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct PublicMember {
    pub work_id: Uuid,
    pub revision_id: Uuid,
    pub title: String,
}

impl From<app::PublicMember> for PublicMember {
    fn from(member: app::PublicMember) -> Self {
        Self {
            work_id: member.work.as_uuid(),
            revision_id: member.revision.as_uuid(),
            title: member.title,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct PublicCollection {
    #[serde(flatten)]
    pub listing: PublicListing,
    pub members: Page<PublicMember>,
}

impl From<app::PublicCollection> for PublicCollection {
    fn from(collection: app::PublicCollection) -> Self {
        Self {
            listing: collection.listing.into(),
            members: collection.members.into(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ReadingContext {
    #[serde(flatten)]
    pub summary: Summary,
    pub position: usize,
    pub readable_count: usize,
    pub previous_work_id: Option<Uuid>,
    pub next_work_id: Option<Uuid>,
}

impl From<app::PublicContext> for ReadingContext {
    fn from(item: app::PublicContext) -> Self {
        Self {
            summary: item.summary.into(),
            position: item.context.position,
            readable_count: item.context.count,
            previous_work_id: item.context.previous.map(|work| work.as_uuid()),
            next_work_id: item.context.next.map(|work| work.as_uuid()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collections_public_fixture_matches_the_typed_contract() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../contracts/http/v1/fixtures/collections.public-page.json"
        ))
        .unwrap();
        let page: PublicCollection = serde_json::from_value(fixture.clone()).unwrap();
        assert_eq!(serde_json::to_value(page).unwrap(), fixture);
    }
}
