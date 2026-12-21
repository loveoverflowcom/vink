//! HTTP v1 representations of Personal Collections. Owner and public types are distinct.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    application::collections as app,
    domain::{
        collections::{MetadataReviewStatus, ReviewBinding},
        ids::{CollectionId, EvaluationId},
        moderation::PolicyVersion,
        publication::Audience,
    },
};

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

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
pub enum CommandRequest {
    Edit {
        expected_metadata_version: i64,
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
    RequestPublic {
        expected_metadata_version: i64,
    },
    MakePrivate,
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
#[serde(rename_all = "snake_case")]
pub enum RequestedAudience {
    Private,
    Public,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewState {
    Idle,
    Pending,
    Approved,
    Rejected,
    Retryable,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct OwnerCollection {
    #[serde(flatten)]
    pub summary: Summary,
    pub requested_audience: RequestedAudience,
    pub review: ReviewState,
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
}

impl From<app::OwnerCollection> for OwnerCollection {
    fn from(collection: app::OwnerCollection) -> Self {
        Self {
            summary: collection.summary.into(),
            requested_audience: match collection.requested_audience {
                Audience::Private => RequestedAudience::Private,
                Audience::Public => RequestedAudience::Public,
            },
            review: match collection.review {
                MetadataReviewStatus::Idle => ReviewState::Idle,
                MetadataReviewStatus::Pending => ReviewState::Pending,
                MetadataReviewStatus::Approved => ReviewState::Approved,
                MetadataReviewStatus::Rejected => ReviewState::Rejected,
                MetadataReviewStatus::Retryable => ReviewState::Retryable,
            },
            metadata_version: collection.metadata_version,
            order_version: collection.order_version,
            members: collection
                .members
                .into_iter()
                .map(|member| OwnerMember {
                    work_id: member.work.as_uuid(),
                    available: member.available,
                    title: member.title.map(|title| title.as_str().to_owned()),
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

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MetadataBinding {
    pub collection_id: Uuid,
    pub metadata_version: i64,
    pub review_generation: i64,
    pub evaluation_id: Uuid,
    pub metadata_digest: String,
    pub policy_version: i64,
}

impl From<ReviewBinding> for MetadataBinding {
    fn from(binding: ReviewBinding) -> Self {
        Self {
            collection_id: binding.collection.as_uuid(),
            metadata_version: binding.metadata_version,
            review_generation: binding.generation,
            evaluation_id: binding.evaluation.as_uuid(),
            metadata_digest: binding
                .metadata_digest
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
            policy_version: binding.policy.get(),
        }
    }
}

impl MetadataBinding {
    pub(in crate::http) fn binding(self) -> Result<ReviewBinding, app::CollectionError> {
        let invalid = app::CollectionError::Invalid("metadata_binding");
        if self.metadata_version < 1
            || self.review_generation < 1
            || self.evaluation_id.is_nil()
            || self.metadata_digest.len() != 64
        {
            return Err(invalid);
        }
        let mut digest = [0; 32];
        for (byte, hex) in digest
            .iter_mut()
            .zip(self.metadata_digest.as_bytes().as_chunks::<2>().0)
        {
            *byte = std::str::from_utf8(hex)
                .ok()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                .ok_or(app::CollectionError::Invalid("metadata_binding"))?;
        }
        Ok(ReviewBinding {
            collection: CollectionId::from_uuid(self.collection_id),
            metadata_version: self.metadata_version,
            generation: self.review_generation,
            evaluation: EvaluationId::from_uuid(self.evaluation_id),
            metadata_digest: digest,
            policy: PolicyVersion::new(self.policy_version).ok_or(invalid)?,
        })
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct PendingMetadata {
    pub binding: MetadataBinding,
    pub metadata: MetadataInput,
}

impl From<app::PendingMetadata> for PendingMetadata {
    fn from(item: app::PendingMetadata) -> Self {
        Self {
            binding: item.binding.into(),
            metadata: MetadataInput {
                name: item.metadata.name().to_owned(),
                description: item.metadata.description().map(str::to_owned),
            },
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Approve,
    Reject,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MetadataDecision {
    pub binding: MetadataBinding,
    pub verdict: Verdict,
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
