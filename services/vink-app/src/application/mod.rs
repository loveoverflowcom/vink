//! Use cases. Application code authenticates the actor, validates input through the domain and
//! delegates I/O to the ports in [`ports`]; it imports no HTTP, SQL or Leptos types.

pub mod abuse;
pub mod account;
pub mod author_discovery;
pub mod author_works;
pub mod catalog;
pub mod classification;
pub mod collections;
pub mod discovery;
pub mod discussion;
pub mod drafts;
pub mod endorsement;
pub mod follow;
pub mod handle;
pub mod moderation;
pub mod ports;
pub mod post_review;
pub mod profile;
pub mod publication;
pub mod recent_reads;
pub mod reports;
pub mod reputation;
pub mod saved_works;
pub mod sketches;
pub mod social_retirement;
pub mod taxonomy;
pub mod taxonomy_provider;
pub mod work_images;
pub mod work_view;

use std::collections::BTreeSet;

use time::OffsetDateTime;

use crate::domain::document::{
    Document, DocumentData, DocumentError, DocumentFormat, Title, TitleAuthorityError, TitleError,
    TitledDocument,
};
use crate::domain::draft::{DraftChange, DraftSummary, DraftVersion, WorkingDraft};
use crate::domain::ids::{AssetId, PrincipalId, RevisionId, WorkId};
use crate::domain::taxonomy::CatalogTag;
use crate::domain::work_image::{ImageReferences, UnusableImages, link};
use ports::{DraftStore, SaveOutcome, StoreError};

/// Read model of the current public snapshot of a work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicWork {
    pub images: Vec<crate::domain::work_image::LinkedImage>,
    pub work_id: WorkId,
    pub revision_id: RevisionId,
    /// The published revision's format, source and title, checked against its content hash.
    pub content: TitledDocument,
    pub author: crate::application::profile::AuthorAttribution,
    pub published_at: OffsetDateTime,
    /// Public tags of the bound metadata snapshot: active only, snapshot order, current labels.
    pub tags: Vec<CatalogTag>,
    /// Child chips of the served revision (#737): canonical, active, catalog order, at most
    /// three. Every effective child filters, shown here or not.
    pub children: Vec<CatalogTag>,
}

/// Read model of the reader route: either a published work or a review_withdrawn notice (O-17@r2, #159).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReaderWork {
    AuthorDeleted {
        work_id: WorkId,
    },
    Hidden {
        work_id: WorkId,
    },
    Published(PublicWork),
    ReviewWithdrawn {
        work_id: WorkId,
        author: crate::application::profile::AuthorAttribution,
    },
}

/// One work of a public list (home page or search, TAG-PR-04).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicWorkSummary {
    pub work_id: WorkId,
    pub title: Title,
    pub excerpt: Option<String>,
    pub author: crate::application::profile::AuthorAttribution,
    pub published_at: OffsetDateTime,
    /// The immutable first-public instant, when the publication history can establish it.
    pub first_published_at: Option<OffsetDateTime>,
    /// As in [`PublicWork::tags`].
    pub tags: Vec<CatalogTag>,
    /// As in [`PublicWork::children`].
    pub children: Vec<CatalogTag>,
    /// The card's public numbers (DISC-CARD-01); `None` when they could not be read, so the
    /// card shows none rather than zeros.
    pub stats: Option<PublicWorkStats>,
}

/// Thấm → Nhận xét → Lượt xem of one public card (DISC-CARD-01, VIEW-07 under
/// `VDR-WORK-VIEWS@r5`/`@r6`), read in the same snapshot as the card itself, so a work that
/// lost its read right is never listed with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct PublicWorkStats {
    /// Thấm of the current public revision only (LVE-FR-02).
    pub tham: u64,
    /// Public comments of the work's discussion (COM-01).
    pub comments: u64,
    /// `None`: no number to show (counting has not started, or the stored facts are not ones the
    /// read rule accepts); never shown as zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub views: Option<PublicViews>,
}

/// The public views of a work: the per-`WorkId` total and, when it does not cover the whole
/// public life, the day counting started in `Asia/Ho_Chi_Minh`. The exact instant stays private.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct PublicViews {
    pub count: u64,
    #[serde(serialize_with = "public_day", skip_serializing_if = "Option::is_none")]
    pub counted_since: Option<time::Date>,
}

impl PublicViews {
    /// `YYYY-MM-DD`: the day only, as the card may show it.
    pub fn counted_since_day(&self) -> Option<String> {
        self.counted_since.map(|day| {
            format!(
                "{:04}-{:02}-{:02}",
                day.year(),
                u8::from(day.month()),
                day.day()
            )
        })
    }
}

fn public_day<S: serde::Serializer>(day: &Option<time::Date>, out: S) -> Result<S::Ok, S::Error> {
    let shown = PublicViews {
        count: 0,
        counted_since: *day,
    }
    .counted_since_day();
    match shown {
        Some(day) => out.serialize_str(&day),
        None => out.serialize_none(),
    }
}

/// Untrusted save input. Only `save_draft` turns its raw fields into a [`DraftChange`].
/// Only Markdown is writable. Any separate title is rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveDraft {
    pub work_id: WorkId,
    pub expected_version: i64,
    pub title: Option<String>,
    pub document: DocumentData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedDraft {
    pub work_id: WorkId,
    pub version: DraftVersion,
    pub updated_at: OffsetDateTime,
    /// The images linked to exactly this version (WR-08).
    pub images: Vec<AssetId>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReadError {
    #[error("not found")]
    NotFound,
    #[error("storage unavailable")]
    Unavailable,
    #[error("stored data failed validation")]
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InvalidInput {
    #[error("draft needs a title or body text")]
    EmptyDraft,
    #[error("expected_version must be >= 1")]
    ExpectedVersion,
    /// The explicit default title is invalid.
    #[error("title: {0}")]
    Title(#[from] TitleError),
    /// The title input contradicts its format or the first Markdown heading yields an invalid title.
    #[error("title: {0}")]
    TitleAuthority(TitleAuthorityError),
    #[error("document: {0}")]
    Document(#[from] DocumentError),
}

fn draft_content(data: DocumentData, title: Option<&str>) -> Result<TitledDocument, InvalidInput> {
    if data.format != DocumentFormat::Markdown.as_str() {
        return Err(DocumentError::UnsupportedFormat(data.format).into());
    }
    let content = TitledDocument::author(Document::parse(data)?, title)?;
    if !vink_markdown_text::name::has_draft_text(content.document().source()) {
        return Err(InvalidInput::EmptyDraft);
    }
    Ok(content)
}

impl From<TitleAuthorityError> for InvalidInput {
    fn from(error: TitleAuthorityError) -> Self {
        match error {
            TitleAuthorityError::Title(title) => Self::Title(title),
            other => Self::TitleAuthority(other),
        }
    }
}

impl InvalidInput {
    pub fn field(&self) -> &'static str {
        match self {
            Self::ExpectedVersion => "expected_version",
            Self::Title(_) | Self::TitleAuthority(_) => "title",
            Self::EmptyDraft | Self::Document(_) => "document",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DraftError {
    /// No authenticated Vink principal for this request.
    #[error("unauthenticated")]
    Unauthenticated,
    #[error("invalid search: {0}")]
    Query(crate::domain::draft_query::DraftQueryError),
    /// Suspended by Vink at the write's commit (standing fence); nothing was written.
    #[error("principal suspended")]
    Suspended,
    /// Missing, or owned by someone else; the two are deliberately indistinguishable.
    #[error("not found")]
    NotFound,
    #[error("version conflict; current version is {}", current.get())]
    VersionConflict { current: DraftVersion },
    #[error("invalid input: {0}")]
    Invalid(#[from] InvalidInput),
    /// The source newly names images this draft may not have (WR-08); nothing was written.
    #[error("the document names images this draft cannot use")]
    UnusableImages(UnusableImages),
    #[error("storage unavailable")]
    Unavailable,
    #[error("stored data failed validation")]
    Internal,
}

impl From<StoreError> for ReadError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Unavailable(_) => Self::Unavailable,
            StoreError::Integrity(_)
            | StoreError::UnknownPrincipal
            | StoreError::PrincipalSuspended
            | StoreError::BotRoleForbidden => Self::Internal,
        }
    }
}

impl From<StoreError> for DraftError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Unavailable(_) => Self::Unavailable,
            // The resolved principal has no Vink record: not an authenticated Vink actor.
            StoreError::UnknownPrincipal => Self::Unauthenticated,
            StoreError::PrincipalSuspended => Self::Suspended,
            StoreError::BotRoleForbidden | StoreError::Integrity(_) => Self::Internal,
        }
    }
}

/// The Vink application facade shared by the HTTP API, the SSR host and the worker.
#[derive(Debug, Clone)]
pub struct Vink<S> {
    store: S,
}

impl<S> Vink<S> {
    pub fn new(store: S) -> Self {
        Self { store }
    }

    pub fn store(&self) -> &S {
        &self.store
    }
}

impl<S> Vink<S>
where
    S: DraftStore,
{
    pub async fn list_drafts(
        &self,
        actor: Option<PrincipalId>,
    ) -> Result<Vec<DraftSummary>, DraftError> {
        let owner = actor.ok_or(DraftError::Unauthenticated)?;
        Ok(self
            .search_drafts(Some(owner), drafts::SearchDrafts::default())
            .await?
            .drafts)
    }

    pub async fn create_draft(
        &self,
        actor: Option<PrincipalId>,
        work_id: WorkId,
        document: DocumentData,
    ) -> Result<WorkingDraft, DraftError> {
        let owner = actor.ok_or(DraftError::Unauthenticated)?;
        let content = draft_content(document, None)?;
        // Images are uploaded into a saved draft, so a first version cannot own any yet.
        link(
            &ImageReferences::of(content.document()),
            &BTreeSet::new(),
            ImageReferences::default,
        )
        .map_err(DraftError::UnusableImages)?;
        self.store
            .create_draft(owner, work_id, &content)
            .await?
            .ok_or(DraftError::NotFound)
    }

    pub async fn load_draft(
        &self,
        actor: Option<PrincipalId>,
        work_id: WorkId,
    ) -> Result<WorkingDraft, DraftError> {
        let owner = actor.ok_or(DraftError::Unauthenticated)?;
        self.store
            .load_draft(owner, work_id)
            .await?
            .ok_or(DraftError::NotFound)
    }

    /// Conditional write: succeeds only if the stored version still equals `expected_version`
    /// and the actor owns the work. A stale save never overwrites newer text.
    pub async fn save_draft(
        &self,
        actor: Option<PrincipalId>,
        command: SaveDraft,
    ) -> Result<SavedDraft, DraftError> {
        let owner = actor.ok_or(DraftError::Unauthenticated)?;
        let expected =
            DraftVersion::new(command.expected_version).ok_or(InvalidInput::ExpectedVersion)?;
        let content = draft_content(command.document, command.title.as_deref())?;
        let change = DraftChange::new(expected, content);
        match self
            .store
            .save_draft(owner, command.work_id, &change)
            .await?
        {
            SaveOutcome::Saved {
                version,
                updated_at,
                images,
            } => Ok(SavedDraft {
                work_id: command.work_id,
                version,
                updated_at,
                images,
            }),
            SaveOutcome::UnusableImages(images) => Err(DraftError::UnusableImages(images)),
            SaveOutcome::Conflict { current } => Err(DraftError::VersionConflict { current }),
            SaveOutcome::NotFound => Err(DraftError::NotFound),
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "discussion_tests.rs"]
mod discussion_tests;

#[cfg(test)]
#[path = "endorsement_tests.rs"]
mod endorsement_tests;

#[cfg(test)]
#[path = "taxonomy_tests.rs"]
mod taxonomy_tests;

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod catalog_tests;

#[cfg(test)]
#[path = "discovery_tests.rs"]
mod discovery_tests;

#[cfg(test)]
#[path = "work_view_tests.rs"]
mod work_view_tests;
