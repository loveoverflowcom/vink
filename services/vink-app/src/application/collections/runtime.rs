use std::{future::Future, pin::Pin};

use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    application::{Vink, ports::StoreError},
    domain::{
        collections::{Error as DomainError, Metadata, ReadingContext},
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
    Edit(CollectionId, i64, Audience, Metadata),
    Delete(CollectionId),
    Add(CollectionId, WorkId),
    Remove(CollectionId, WorkId),
    Reorder(CollectionId, i64, Vec<WorkId>),
    SetAudience(CollectionId, i64, Audience),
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
            | SetAudience(id, ..) => Some(*id),
        }
    }

    pub fn digest(&self) -> [u8; 32] {
        use Command::*;
        let mut hash = Sha256::new();
        hash.update(b"vink-collection-command-v1");
        // Tags 7 (RequestPublic) and 8 (MakePrivate) are permanently retired (#1201).
        hash.update([match self {
            Create(_) => 1,
            Edit(..) => 2,
            Delete(_) => 3,
            Add(..) => 4,
            Remove(..) => 5,
            Reorder(..) => 6,
            SetAudience(..) => 9,
        }]);
        if let Some(target) = self.target() {
            hash.update(target.as_uuid().as_bytes());
        }
        match self {
            Edit(_, version, _, _) | Reorder(_, version, _) | SetAudience(_, version, _) => {
                hash.update(version.to_be_bytes());
            }
            _ => {}
        }
        match self {
            Create(metadata) => hash.update(metadata.digest()),
            Edit(_, _, audience, metadata) => {
                hash.update([audience_byte(*audience)]);
                hash.update(metadata.digest());
            }
            Add(_, work) | Remove(_, work) => hash.update(work.as_uuid().as_bytes()),
            Reorder(_, _, works) => {
                for work in works {
                    hash.update(work.as_uuid().as_bytes());
                }
            }
            SetAudience(_, _, audience) => hash.update([audience_byte(*audience)]),
            Delete(_) => {}
        }
        hash.finalize().into()
    }

    fn validate(&self) -> Result<(), CollectionError> {
        match self {
            Self::Edit(_, version, ..)
            | Self::Reorder(_, version, _)
            | Self::SetAudience(_, version, _)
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

fn audience_byte(audience: Audience) -> u8 {
    match audience {
        Audience::Private => 0,
        Audience::Public => 1,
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
    pub audience: Audience,
    pub members: Vec<OwnerMember>,
}

pub struct OwnerMember {
    pub work: WorkId,
    pub available: bool,
    pub title: Option<crate::domain::document::Title>,
    /// Only while the work is available.
    pub status: Option<MemberStatus>,
}

/// What stands between the public and one work of the owner's collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberStatus {
    /// The public reads it now, whatever happens to a newer revision (PUB-02).
    Published,
    Hidden,
    Private,
    Pending,
    Rejected,
    Unpublished,
}

/// Stored facts of one available work, all from the same snapshot.
#[derive(Debug, Clone, Copy)]
pub struct MemberFacts<'a> {
    /// Member of the projection public collections read.
    pub readable: bool,
    pub hidden: bool,
    pub audience: Audience,
    /// Decision on the revision the author asked to publish, else on the latest one.
    pub moderation: Option<&'a str>,
}

impl MemberFacts<'_> {
    pub fn status(self) -> MemberStatus {
        match self {
            Self { readable: true, .. } => MemberStatus::Published,
            Self { hidden: true, .. } => MemberStatus::Hidden,
            Self {
                audience: Audience::Private,
                ..
            } => MemberStatus::Private,
            // An author waits on an evaluator and on a reviewer alike.
            Self {
                moderation: Some("pending" | "needs_admin"),
                ..
            } => MemberStatus::Pending,
            Self {
                moderation: Some("rejected"),
                ..
            } => MemberStatus::Rejected,
            _ => MemberStatus::Unpublished,
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_status_names_what_keeps_the_public_out() {
        let facts = MemberFacts {
            readable: false,
            hidden: false,
            audience: Audience::Public,
            moderation: None,
        };
        let cases = [
            // An edit under review or refused never hides the version readers still have.
            (
                MemberFacts {
                    readable: true,
                    moderation: Some("rejected"),
                    ..facts
                },
                MemberStatus::Published,
            ),
            (
                MemberFacts {
                    hidden: true,
                    moderation: Some("pending"),
                    ..facts
                },
                MemberStatus::Hidden,
            ),
            (
                MemberFacts {
                    audience: Audience::Private,
                    moderation: Some("pending"),
                    ..facts
                },
                MemberStatus::Private,
            ),
            (
                MemberFacts {
                    moderation: Some("pending"),
                    ..facts
                },
                MemberStatus::Pending,
            ),
            (
                MemberFacts {
                    moderation: Some("needs_admin"),
                    ..facts
                },
                MemberStatus::Pending,
            ),
            (
                MemberFacts {
                    moderation: Some("rejected"),
                    ..facts
                },
                MemberStatus::Rejected,
            ),
            // An approval alone is not a publication.
            (
                MemberFacts {
                    moderation: Some("approved"),
                    ..facts
                },
                MemberStatus::Unpublished,
            ),
            (facts, MemberStatus::Unpublished),
        ];
        for (facts, expected) in cases {
            assert_eq!(facts.status(), expected, "{facts:?}");
        }
    }
}
