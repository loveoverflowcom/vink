//! Collection ownership, ordered memberships and direct audience visibility (COL-01..06).
//! Callers supply current authority facts and persist decisions under the same transaction fence.

use sha2::{Digest, Sha256};

use super::{
    ids::{CollectionId, PrincipalId, WorkId},
    publication::Audience,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metadata {
    name: String,
    description: Option<String>,
}

impl Metadata {
    /// Caps and NUL checks belong to application input validation. Preserve exact text.
    pub fn new(name: String, description: Option<String>) -> Option<Self> {
        if name.trim().is_empty() {
            return None;
        }
        Some(Self { name, description })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    pub(crate) fn digest(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"vink-collection-metadata-v1");
        hash.update((self.name.len() as u64).to_be_bytes());
        hash.update(self.name.as_bytes());
        match &self.description {
            None => hash.update([0]),
            Some(text) => {
                hash.update([1]);
                hash.update(text.as_bytes());
            }
        }
        hash.finalize().into()
    }
}

/// Facts from the Work owner, read under the collection mutation's commit fence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkMembership {
    pub id: WorkId,
    pub owner: PrincipalId,
    pub live: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Applied,
    Unchanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("collection not found")]
    NotFound,
    #[error("work belongs to another principal")]
    ForeignWork,
    #[error("work is unavailable")]
    WorkUnavailable,
    #[error("membership order changed; current version is {current}")]
    OrderConflict { current: i64 },
    #[error("metadata changed; current version is {current}")]
    MetadataConflict { current: i64 },
    #[error("reorder must contain every current member exactly once")]
    InvalidOrder,
    #[error("collection version exhausted")]
    VersionExhausted,
    #[error("invalid stored collection facts")]
    InvalidStoredState,
}

/// Snapshot for the persistence adapter. Contains private metadata and membership.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionFacts {
    pub id: CollectionId,
    pub owner: PrincipalId,
    pub deleted: bool,
    pub members: Vec<WorkId>,
    pub order_version: i64,
    pub metadata: Metadata,
    pub metadata_version: i64,
    pub audience: Audience,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection(CollectionFacts);

impl Collection {
    /// The application resolves the active owner and allocates the identity before creation.
    pub fn new(id: CollectionId, owner: PrincipalId, metadata: Metadata) -> Self {
        Self(CollectionFacts {
            id,
            owner,
            deleted: false,
            members: Vec::new(),
            order_version: 1,
            metadata,
            metadata_version: 1,
            audience: Audience::Private,
        })
    }

    /// Rehydrate validated facts from persistence inside the same authority boundary as writes.
    pub fn restore(facts: CollectionFacts) -> Result<Self, Error> {
        if facts.order_version < 1
            || facts.metadata_version < 1
            || (facts.deleted && (facts.audience != Audience::Private || !facts.members.is_empty()))
        {
            return Err(Error::InvalidStoredState);
        }
        let mut unique = std::collections::BTreeSet::new();
        if !facts.members.iter().all(|member| unique.insert(member)) {
            return Err(Error::InvalidStoredState);
        }
        Ok(Self(facts))
    }

    /// Internal storage projection. Never serialize this as a client view.
    pub fn facts(&self) -> &CollectionFacts {
        &self.0
    }

    pub fn id(&self) -> CollectionId {
        self.0.id
    }

    pub fn owner(&self) -> PrincipalId {
        self.0.owner
    }

    pub fn owner_view(&self, actor: PrincipalId) -> Result<OwnerView<'_>, Error> {
        self.require_owner(actor)?;
        Ok(OwnerView {
            metadata: &self.0.metadata,
            metadata_version: self.0.metadata_version,
            audience: self.0.audience,
            members: &self.0.members,
            order_version: self.0.order_version,
        })
    }

    pub fn add(&mut self, actor: PrincipalId, work: WorkMembership) -> Result<Change, Error> {
        self.require_owner(actor)?;
        if work.owner != self.0.owner {
            return Err(Error::ForeignWork);
        }
        if !work.live {
            return Err(Error::WorkUnavailable);
        }
        if self.0.members.contains(&work.id) {
            return Ok(Change::Unchanged);
        }
        self.0.order_version = next_version(self.0.order_version)?;
        self.0.members.push(work.id);
        Ok(Change::Applied)
    }

    pub fn remove(&mut self, actor: PrincipalId, work: WorkId) -> Result<Change, Error> {
        self.require_owner(actor)?;
        let Some(position) = self.0.members.iter().position(|member| *member == work) else {
            return Ok(Change::Unchanged);
        };
        self.0.order_version = next_version(self.0.order_version)?;
        self.0.members.remove(position);
        Ok(Change::Applied)
    }

    /// Full permutation with an order CAS. Add/remove invalidate stale reorders as well.
    pub fn reorder(
        &mut self,
        actor: PrincipalId,
        expected: i64,
        order: Vec<WorkId>,
    ) -> Result<Change, Error> {
        self.require_owner(actor)?;
        if expected != self.0.order_version {
            return Err(Error::OrderConflict {
                current: self.0.order_version,
            });
        }
        if order == self.0.members {
            return Ok(Change::Unchanged);
        }
        let mut proposed = order.clone();
        proposed.sort_unstable();
        let mut present = self.0.members.clone();
        present.sort_unstable();
        if proposed != present {
            return Err(Error::InvalidOrder);
        }
        self.0.order_version = next_version(self.0.order_version)?;
        self.0.members = order;
        Ok(Change::Applied)
    }

    /// Edits name/description immediately while keeping the current audience.
    /// The caller supplies both the version and audience it observed so stale intents conflict.
    pub fn edit_metadata(
        &mut self,
        actor: PrincipalId,
        expected_version: i64,
        expected_audience: Audience,
        metadata: Metadata,
    ) -> Result<Change, Error> {
        self.require_owner(actor)?;
        self.require_metadata_version(expected_version)?;
        if self.0.audience != expected_audience {
            return Err(Error::MetadataConflict {
                current: self.0.metadata_version,
            });
        }
        if self.0.metadata == metadata {
            return Ok(Change::Unchanged);
        }
        self.0.metadata_version = next_version(self.0.metadata_version)?;
        self.0.metadata = metadata;
        Ok(Change::Applied)
    }

    /// Direct owner visibility switch gated by `metadata_version` so concurrent edits or toggles
    /// from another tab cannot silently overwrite each other.
    pub fn set_audience(
        &mut self,
        actor: PrincipalId,
        expected_version: i64,
        audience: Audience,
    ) -> Result<Change, Error> {
        self.require_owner(actor)?;
        self.require_metadata_version(expected_version)?;
        if self.0.audience == audience {
            return Ok(Change::Unchanged);
        }
        self.0.metadata_version = next_version(self.0.metadata_version)?;
        self.0.audience = audience;
        Ok(Change::Applied)
    }

    pub fn delete(&mut self, actor: PrincipalId) -> Result<(), Error> {
        self.require_owner(actor)?;
        self.0.audience = Audience::Private;
        self.0.deleted = true;
        self.0.members.clear();
        Ok(())
    }

    /// Computes the ordered public projection using current body access facts from Publication.
    /// Availability is represented separately from the member count, so a public empty list exists.
    pub(crate) fn public_view(
        &self,
        owner_eligible: bool,
        can_read_body: impl FnMut(&WorkId) -> bool,
    ) -> Option<PublicView<'_>> {
        if self.0.deleted || !owner_eligible || self.0.audience != Audience::Public {
            return None;
        }
        Some(PublicView {
            id: self.0.id,
            metadata: &self.0.metadata,
            members: self
                .0
                .members
                .iter()
                .copied()
                .filter(can_read_body)
                .collect(),
        })
    }

    fn require_owner(&self, actor: PrincipalId) -> Result<(), Error> {
        if self.0.deleted || self.0.owner != actor {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    fn require_metadata_version(&self, expected: i64) -> Result<(), Error> {
        if self.0.metadata_version != expected {
            return Err(Error::MetadataConflict {
                current: self.0.metadata_version,
            });
        }
        Ok(())
    }
}

fn next_version(current: i64) -> Result<i64, Error> {
    current.checked_add(1).ok_or(Error::VersionExhausted)
}

pub struct OwnerView<'a> {
    pub metadata: &'a Metadata,
    pub metadata_version: i64,
    pub audience: Audience,
    /// Organizational IDs, including currently inaccessible members. Revalidate work access
    /// through the owner authority before turning an ID into an owner-facing item.
    pub members: &'a [WorkId],
    pub order_version: i64,
}

pub struct PublicView<'a> {
    pub id: CollectionId,
    pub metadata: &'a Metadata,
    pub members: Vec<WorkId>,
}

impl PublicView<'_> {
    pub fn context(&self, work: WorkId) -> Option<ReadingContext> {
        let index = self.members.iter().position(|id| *id == work)?;
        Some(ReadingContext {
            position: index + 1,
            count: self.members.len(),
            previous: index.checked_sub(1).map(|previous| self.members[previous]),
            next: self.members.get(index + 1).copied(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadingContext {
    pub position: usize,
    pub count: usize,
    pub previous: Option<WorkId>,
    pub next: Option<WorkId>,
}
