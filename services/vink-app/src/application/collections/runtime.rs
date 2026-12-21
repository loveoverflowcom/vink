use std::{future::Future, pin::Pin};

use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    application::{Vink, ports::StoreError},
    domain::{
        collections::{
            Error as DomainError, Metadata, MetadataReviewStatus, ReadingContext, ReviewBinding,
        },
        ids::{CollectionId, PrincipalId, RevisionId, WorkId},
        principal::SubjectKey,
        publication::Audience,
    },
};

pub const PAGE_SIZE: usize = 20;
pub const MAX_MEMBERS: usize = 256;
pub const MAX_COLLECTIONS: i64 = 100;
pub const MAX_METADATA_BYTES: usize = 8192;

#[derive(Debug, thiserror::Error)]
pub enum CollectionError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Domain(#[from] DomainError),
    #[error("sign-in required")]
    Unauthenticated,
    #[error("request principal changed or lacks authority")]
    Forbidden,
    #[error("command key already used")]
    KeyReused,
    #[error("collection capacity reached")]
    LimitReached,
    #[error("invalid {0}")]
    Invalid(&'static str),
    #[error("collection cursor changed or is invalid")]
    InvalidCursor,
}

/// A successful re-verification of the original credential. Native Identity returns a
/// subject so the repository can check the binding using its own transaction.
pub enum CommitIdentity {
    Native(SubjectKey),
    Resolved(PrincipalId),
}

pub trait WriteAuthority: Send + Sync {
    fn principal(&self) -> PrincipalId;
    fn verify(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<CommitIdentity, CollectionError>> + Send + '_>>;
}

pub fn metadata(name: String, description: Option<String>) -> Result<Metadata, CollectionError> {
    if name.len() > MAX_METADATA_BYTES || name.contains('\0') {
        return Err(CollectionError::Invalid("name"));
    }
    if description
        .as_ref()
        .is_some_and(|text| text.len() > MAX_METADATA_BYTES || text.contains('\0'))
    {
        return Err(CollectionError::Invalid("description"));
    }
    Metadata::new(name, description).ok_or(CollectionError::Invalid("name"))
}

#[derive(Debug)]
pub enum Command {
    Create(Metadata),
    Edit(CollectionId, i64, Metadata),
    Delete(CollectionId),
    Add(CollectionId, WorkId),
    Remove(CollectionId, WorkId),
    Reorder(CollectionId, i64, Vec<WorkId>),
    RequestPublic(CollectionId, i64),
    MakePrivate(CollectionId),
}

impl Command {
    pub fn target(&self) -> Option<CollectionId> {
        use Command::*;
        match self {
            Create(_) => None,
            Edit(id, ..)
            | Delete(id)
            | Add(id, _)
            | Remove(id, _)
            | Reorder(id, ..)
            | RequestPublic(id, _)
            | MakePrivate(id) => Some(*id),
        }
    }

    pub fn digest(&self) -> [u8; 32] {
        use Command::*;
        let mut hash = Sha256::new();
        hash.update(b"vink-collection-command-v1");
        hash.update([match self {
            Create(_) => 1,
            Edit(..) => 2,
            Delete(_) => 3,
            Add(..) => 4,
            Remove(..) => 5,
            Reorder(..) => 6,
            RequestPublic(..) => 7,
            MakePrivate(_) => 8,
        }]);
        if let Some(target) = self.target() {
            hash.update(target.as_uuid().as_bytes());
        }
        match self {
            Edit(_, version, _) | Reorder(_, version, _) | RequestPublic(_, version) => {
                hash.update(version.to_be_bytes());
            }
            _ => {}
        }
        match self {
            Create(metadata) | Edit(_, _, metadata) => hash.update(metadata.digest()),
            Add(_, work) | Remove(_, work) => hash.update(work.as_uuid().as_bytes()),
            Reorder(_, _, works) => {
                for work in works {
                    hash.update(work.as_uuid().as_bytes());
                }
            }
            _ => {}
        }
        hash.finalize().into()
    }

    fn validate(&self) -> Result<(), CollectionError> {
        match self {
            Self::Edit(_, version, _)
            | Self::Reorder(_, version, _)
            | Self::RequestPublic(_, version)
                if *version < 1 =>
            {
                Err(CollectionError::Invalid("expected_version"))
            }
            Self::Reorder(_, _, order) if order.len() > MAX_MEMBERS => {
                Err(CollectionError::Invalid("work_ids"))
            }
            _ => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Receipt {
    pub collection: CollectionId,
    pub applied: bool,
}

#[derive(Clone, Debug)]
pub struct OwnerListing {
    pub summary: CollectionSummary,
    pub member_count: usize,
}

#[derive(Debug, Clone)]
pub struct CollectionSummary {
    pub id: CollectionId,
    pub metadata: Metadata,
}

pub struct OwnerCollection {
    pub summary: CollectionSummary,
    pub metadata_version: i64,
    pub order_version: i64,
    pub requested_audience: Audience,
    pub review: MetadataReviewStatus,
    pub members: Vec<OwnerMember>,
}

pub struct OwnerMember {
    pub work: WorkId,
    pub available: bool,
    pub title: Option<crate::domain::document::Title>,
}

pub struct PublicMember {
    pub work: WorkId,
    pub revision: RevisionId,
    pub title: String,
}

pub struct Page<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}

pub struct PublicListing {
    pub summary: CollectionSummary,
    pub readable_count: usize,
}

pub struct PublicCollection {
    pub listing: PublicListing,
    pub members: Page<PublicMember>,
}

pub struct PublicContext {
    pub summary: CollectionSummary,
    pub context: ReadingContext,
}

#[derive(Clone, Copy)]
pub enum PublicScope<'a> {
    Author(&'a str),
    Work(WorkId),
}

pub struct PendingMetadata {
    pub binding: ReviewBinding,
    pub metadata: Metadata,
}

#[derive(Clone, Copy)]
pub enum MetadataVerdict {
    Approve,
    Reject,
}

pub trait CollectionRepository: Send + Sync {
    fn collection_command(
        &self,
        authority: &dyn WriteAuthority,
        key: Uuid,
        command: Command,
    ) -> impl Future<Output = Result<Receipt, CollectionError>> + Send;

    fn owner_collection(
        &self,
        owner: PrincipalId,
        id: CollectionId,
    ) -> impl Future<Output = Result<OwnerCollection, CollectionError>> + Send;

    fn owner_collections(
        &self,
        owner: PrincipalId,
        session: [u8; 32],
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<OwnerListing>, CollectionError>> + Send;

    fn public_collection(
        &self,
        id: CollectionId,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<PublicCollection, CollectionError>> + Send;

    fn collection_context(
        &self,
        id: CollectionId,
        work: WorkId,
    ) -> impl Future<Output = Result<Option<PublicContext>, CollectionError>> + Send;

    fn public_collections(
        &self,
        scope: PublicScope<'_>,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<PublicListing>, CollectionError>> + Send;

    fn pending_collection_metadata(
        &self,
        actor: PrincipalId,
    ) -> impl Future<Output = Result<Vec<PendingMetadata>, CollectionError>> + Send;

    fn decide_collection_metadata(
        &self,
        authority: &dyn WriteAuthority,
        binding: ReviewBinding,
        verdict: MetadataVerdict,
    ) -> impl Future<Output = Result<(), CollectionError>> + Send;
}

impl<S: CollectionRepository> Vink<S> {
    pub async fn change_collection(
        &self,
        authority: &dyn WriteAuthority,
        key: Uuid,
        command: Command,
    ) -> Result<Receipt, CollectionError> {
        if key.is_nil() {
            return Err(CollectionError::Invalid("idempotency_key"));
        }
        command.validate()?;
        self.store()
            .collection_command(authority, key, command)
            .await
    }
}
