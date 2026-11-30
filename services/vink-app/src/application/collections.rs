//! Contracts for the App integration. Transport and storage do not supply authority facts
//! from request parameters. Public reads and owner operations have separate result types.

use std::{collections::BTreeSet, num::NonZeroUsize};

use sha2::{Digest, Sha256};

use super::{PublicWork, ReaderWork};
use crate::domain::{
    collections::{
        Change, Collection, Error, PublicView, ReadingContext, ReviewBinding, ReviewOutcome,
    },
    ids::{CollectionId, RevisionId, WorkId},
    moderation::PolicyVersion,
};

/// A successful public body read, bound to the returned work and canonical revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadableWork {
    id: WorkId,
    revision: RevisionId,
}

impl From<&PublicWork> for ReadableWork {
    fn from(work: &PublicWork) -> Self {
        Self {
            id: work.work_id,
            revision: work.revision_id,
        }
    }
}

impl ReadableWork {
    pub fn id(self) -> WorkId {
        self.id
    }

    pub fn revision(self) -> RevisionId {
        self.revision
    }

    pub fn from_reader(read: &ReaderWork) -> Option<Self> {
        match read {
            ReaderWork::Published(work) => Some(work.into()),
            ReaderWork::AuthorDeleted { .. }
            | ReaderWork::Hidden { .. }
            | ReaderWork::ReviewWithdrawn { .. } => None,
        }
    }
}

/// Trusted, request-local facts from Publication. The batch and collection eligibility are
/// read under a consistent snapshot. A candidate revision or bare public audience is insufficient.
pub fn public_view<'a>(
    collection: &'a Collection,
    owner_eligible: bool,
    policy: PolicyVersion,
    readable: &[ReadableWork],
) -> Option<PublicView<'a>> {
    let readable: BTreeSet<_> = readable.iter().map(|work| work.id).collect();
    collection.public_view(owner_eligible, policy, |id| readable.contains(id))
}

/// Use only after verifying active Moderation authority and loading current facts at commit.
pub fn apply_metadata_decision(
    collection: &mut Collection,
    binding: ReviewBinding,
    outcome: ReviewOutcome,
    current_policy: PolicyVersion,
    owner_eligible: bool,
) -> Result<Change, Error> {
    collection.resolve_review(binding, outcome, current_policy, owner_eligible)
}

/// A cursor decoded and authenticated by transport. The stamp fences changes to the public
/// sequence only: changes that affect only hidden members must not affect cursor validity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageCursor {
    pub collection: CollectionId,
    pub projection: [u8; 32],
    pub after: WorkId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PublicReadError {
    #[error("collection not found")]
    NotFound,
    #[error("invalid collection cursor")]
    InvalidCursor,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PublicPage<'a> {
    pub members: &'a [WorkId],
    pub count: usize,
    pub next: Option<PageCursor>,
}

/// Projection oracle for the page contract. The production adapter must implement a bounded
/// query with equivalent semantics, including visibility before LIMIT and a fresh cursor check.
pub fn page<'a>(
    view: Option<&'a PublicView<'_>>,
    cursor: Option<PageCursor>,
    limit: NonZeroUsize,
) -> Result<PublicPage<'a>, PublicReadError> {
    let view = view.ok_or(PublicReadError::NotFound)?;
    let projection = projection_stamp(&view.members);
    let start = match cursor {
        None => 0,
        Some(cursor) if cursor.collection == view.id && cursor.projection == projection => {
            view.members
                .iter()
                .position(|member| *member == cursor.after)
                .ok_or(PublicReadError::InvalidCursor)?
                + 1
        }
        Some(_) => return Err(PublicReadError::InvalidCursor),
    };
    let end = start.saturating_add(limit.get()).min(view.members.len());
    let members = &view.members[start..end];
    let next = members
        .last()
        .copied()
        .filter(|_| end < view.members.len())
        .map(|after| PageCursor {
            collection: view.id,
            projection,
            after,
        });
    Ok(PublicPage {
        members,
        count: view.members.len(),
        next,
    })
}

pub(crate) fn projection_stamp(members: &[WorkId]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(b"vink-collection-readable-order-v1");
    for work in members {
        hash.update(work.as_uuid().as_bytes());
    }
    hash.finalize().into()
}

/// An independently opened work lists authorized collection memberships and picks no context.
pub fn related<'a>(
    views: &'a [PublicView<'a>],
    work: WorkId,
) -> impl Iterator<Item = &'a PublicView<'a>> {
    views
        .iter()
        .filter(move |view| view.members.contains(&work))
}

/// An invalid context falls back to the independent reader. It carries no private metadata.
pub fn selected_context(
    view: Option<&PublicView<'_>>,
    selected: CollectionId,
    work: WorkId,
) -> Option<ReadingContext> {
    view.filter(|view| view.id == selected)?.context(work)
}

mod runtime;
pub use runtime::*;

#[cfg(test)]
mod replay;
