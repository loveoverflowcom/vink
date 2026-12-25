//! Public discovery use cases (TAG-PR-04, #98): search the whole public library by text and
//! tags, one bounded page at a time, and read one publication with its public tags. Choices,
//! contract, plans and evidence: docs/domains/discovery/discovery-api.md.
//!
//! No actor is resolved and nothing here reads Identity, a working draft, private draft tags or
//! an audit row. Raw input is validated through the domain first (invalid input never reaches
//! the store); the store reads ONE snapshot (filter slugs, matching works, their snapshot tags);
//! this module projects it with the pure rules: `resolve_slug` (through the catalog helper shared
//! with tag URLs), `filter_tags`, `public_tags`, `classify_sources`/`child_chips` (child chips of
//! the served revision, #737), `SearchScope` and `cut_page`.

use super::Vink;
use super::catalog::{ResolvedTag, TagResolution, resolved};
use super::ports::{
    DiscoveryRequest, PublicCardFacts, PublicationFacts, PublicationStore, ReaderWorkFacts,
    SlugFacts, StoreError,
};
use super::{PublicWork, PublicWorkSummary, ReadError, ReaderWork};
use crate::domain::discovery::{
    CursorError, DiscoveryCursor, FilterError, PagePosition, PageSize, PageSizeError, SearchScope,
    TagFilter, WorkQuery, WorkQueryError, cut_page, filter_tags,
};
use crate::domain::ids::WorkId;
use crate::domain::taxonomy::{
    CatalogTag, CatalogTree, MetadataSnapshot, Override, SlugResolution, TagSlug, WorkTags,
    child_chips, classify_sources, public_tags, resolution_tree,
};

/// Untrusted search input, as received (`?q=&tag=&tag=&limit=&cursor=`). A blank value means
/// the parameter is absent, as an empty field of a native GET form submits it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiscoverWorks {
    pub query: Option<String>,
    pub tags: Vec<String>,
    pub limit: Option<String>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DiscoveryInput {
    #[error("{0}")]
    Query(WorkQueryError),
    #[error("{0}")]
    Tag(FilterError),
    #[error("{0}")]
    Limit(PageSizeError),
    #[error("{0}")]
    Cursor(CursorError),
    /// A well-formed cursor of another search (other query, other tags, or a tag renamed into
    /// another identity is impossible): the client restarts from the first page.
    #[error("cursor belongs to another search; start from the first page")]
    CursorScope,
}

impl DiscoveryInput {
    pub const fn field(&self) -> &'static str {
        match self {
            Self::Query(_) => "q",
            Self::Tag(_) => "tag",
            Self::Limit(_) => "limit",
            Self::Cursor(_) | Self::CursorScope => "cursor",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DiscoveryError {
    #[error("invalid input: {0}")]
    Invalid(#[from] DiscoveryInput),
    #[error("storage unavailable")]
    Unavailable,
    #[error("stored data failed validation")]
    Internal,
}

impl From<StoreError> for DiscoveryError {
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

/// What one requested filter slug named in the search's snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedFilter {
    /// The normalized slug as requested (it may be an alias or a former name).
    pub requested: TagSlug,
    /// `None`: no tag has this slug.
    pub resolution: Option<TagResolution>,
    /// The root of the named identity when it is a child theme (#737), as a tag URL answers it.
    pub parent: Option<CatalogTag>,
}

/// One page of a public search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkPage {
    /// The query text exactly as received; `None` when absent or blank.
    pub query: Option<String>,
    pub filters: Vec<AppliedFilter>,
    /// Newest first, at most one page.
    pub works: Vec<PublicWorkSummary>,
    /// Present only when another matching work was read after this page.
    pub next: Option<DiscoveryCursor>,
}

fn present(raw: &Option<String>) -> Option<&str> {
    raw.as_deref().filter(|value| !value.trim().is_empty())
}

pub(super) fn page_size(raw: Option<&str>) -> Result<PageSize, DiscoveryInput> {
    match raw {
        None => Ok(PageSize::DEFAULT),
        Some(raw) => raw
            .parse::<i64>()
            .map_err(|_| PageSizeError::OutOfRange)
            .and_then(PageSize::new)
            .map_err(DiscoveryInput::Limit),
    }
}

/// Public tags of a bound snapshot: active ones in snapshot order with current labels. Missing or
/// wrong-facet catalog rows are corruption, never an empty list.
pub fn shown_tags(
    snapshot: Option<&MetadataSnapshot>,
    catalog: &[CatalogTag],
) -> Result<Vec<CatalogTag>, StoreError> {
    match snapshot {
        None => Ok(Vec::new()),
        Some(snapshot) => Ok(public_tags(snapshot, catalog)
            .map_err(|_| StoreError::Integrity("public tag catalog rows".into()))?
            .into_iter()
            .cloned()
            .collect()),
    }
}

/// Child chips of one bound revision (#737): the author's snapshot and the same revision's Admin
/// overrides, projected by `classify_sources`, at most three in catalog order. No AI source
/// exists yet (#739), so its set is empty; a revision without a snapshot or an override has none.
pub(crate) fn shown_children(
    snapshot: Option<&MetadataSnapshot>,
    overrides: &[Override],
    tree: &CatalogTree,
    catalog: &[CatalogTag],
) -> Result<Vec<CatalogTag>, StoreError> {
    let broken = |_| StoreError::Integrity("public classification catalog rows".into());
    let untagged = WorkTags::restore(None, Vec::new())
        .ok_or_else(|| StoreError::Integrity("empty work tags".into()))?;
    let author = snapshot.map_or(&untagged, MetadataSnapshot::tags);
    let classification = classify_sources(author, &[], overrides, tree).map_err(broken)?;
    Ok(child_chips(&classification, catalog)
        .map_err(broken)?
        .into_iter()
        .cloned()
        .collect())
}

fn tree_of(catalog: &[CatalogTag]) -> Result<CatalogTree, StoreError> {
    resolution_tree(catalog).map_err(|_| StoreError::Integrity("public catalog tree".into()))
}

/// Cards of one read, projected with one tree built from that read's catalog rows.
pub(crate) fn summaries(
    cards: Vec<PublicCardFacts>,
    catalog: &[CatalogTag],
) -> Result<Vec<PublicWorkSummary>, StoreError> {
    let tree = tree_of(catalog)?;
    cards
        .into_iter()
        .map(|card| {
            let tags = shown_tags(card.snapshot.as_ref(), catalog)?;
            let children = shown_children(card.snapshot.as_ref(), &card.overrides, &tree, catalog)?;
            Ok(PublicWorkSummary {
                work_id: card.work_id,
                title: card.title,
                excerpt: card.excerpt,
                author: card.author,
                published_at: card.published_at,
                first_published_at: card.first_published_at,
                tags,
                children,
                stats: card.stats,
            })
        })
        .collect()
}

/// One publication as `/publication` and the Reader show it.
fn public_work(facts: PublicationFacts) -> Result<PublicWork, StoreError> {
    let PublicationFacts {
        work_id,
        revision_id,
        images,
        content,
        author,
        published_at,
        snapshot,
        overrides,
        catalog,
    } = facts;
    let tags = shown_tags(snapshot.as_ref(), &catalog)?;
    let children = shown_children(snapshot.as_ref(), &overrides, &tree_of(&catalog)?, &catalog)?;
    Ok(PublicWork {
        work_id,
        revision_id,
        images,
        content,
        author,
        published_at,
        tags,
        children,
    })
}

fn applied(slug: &TagSlug, facts: &SlugFacts) -> Result<AppliedFilter, DiscoveryError> {
    let (resolution, parent) = match resolved(slug, facts).map_err(|_| DiscoveryError::Internal)? {
        None => (None, None),
        Some(ResolvedTag { resolution, parent }) => (Some(resolution), parent),
    };
    Ok(AppliedFilter {
        requested: slug.clone(),
        resolution,
        parent,
    })
}

/// The same resolution, borrowed, for the domain's `filter_tags`.
fn borrowed(filter: &AppliedFilter) -> SlugResolution<'_> {
    match &filter.resolution {
        None => SlugResolution::NotFound,
        Some(TagResolution::Canonical(tag)) => SlugResolution::Canonical(tag),
        Some(TagResolution::Redirect(tag)) => SlugResolution::Redirect(tag),
        Some(TagResolution::Retired { tag, .. }) => SlugResolution::Retired(tag),
    }
}

impl<S> Vink<S>
where
    S: PublicationStore,
{
    /// One bounded page of public works matching `input`, newest first. Validation precedes any
    /// read: `q`, then `tag`, then `limit`, then the cursor's shape; its scope is checked against
    /// the canonical search read in the same snapshot.
    pub async fn discover_works(&self, input: DiscoverWorks) -> Result<WorkPage, DiscoveryError> {
        let query = present(&input.query)
            .map(WorkQuery::parse)
            .transpose()
            .map_err(DiscoveryInput::Query)?
            .flatten();
        let filter =
            TagFilter::parse(input.tags.iter().map(String::as_str)).map_err(DiscoveryInput::Tag)?;
        let size = page_size(present(&input.limit))?;
        let cursor = present(&input.cursor)
            .map(DiscoveryCursor::decode)
            .transpose()
            .map_err(DiscoveryInput::Cursor)?;
        let facts = self
            .store
            .discover_works(&DiscoveryRequest {
                query: query.as_ref(),
                filter: &filter,
                after: cursor.map(|cursor| cursor.after()),
                size,
            })
            .await?;
        if facts.filters.len() != filter.slugs().len() {
            return Err(DiscoveryError::Internal);
        }
        let filters = filter
            .slugs()
            .iter()
            .zip(&facts.filters)
            .map(|(slug, facts)| applied(slug, facts))
            .collect::<Result<Vec<_>, _>>()?;
        let resolutions: Vec<SlugResolution<'_>> = filters.iter().map(borrowed).collect();
        let text = query.as_ref().map(|q| q.text().to_owned());
        let Some(tags) = filter_tags(&resolutions) else {
            // No public work carries a tag that is unknown or retired; the adapter searched none.
            if !facts.works.is_empty() {
                return Err(DiscoveryError::Internal);
            }
            return Ok(WorkPage {
                query: text,
                filters,
                works: Vec::new(),
                next: None,
            });
        };
        if facts.query_key.is_some() != query.is_some() {
            return Err(DiscoveryError::Internal);
        }
        let scope = SearchScope::of(facts.query_key.as_deref(), &tags);
        if cursor.is_some_and(|cursor| cursor.scope() != scope) {
            return Err(DiscoveryInput::CursorScope.into());
        }
        let works = summaries(facts.works, &facts.catalog)?;
        let (works, next) = cut_page(works, size, scope, |work| PagePosition {
            published_at: work.published_at,
            work_id: work.work_id,
        });
        Ok(WorkPage {
            query: text,
            filters,
            works,
            next,
        })
    }

    /// The current public snapshot of a work with its public tags and child chips, from one read
    /// snapshot.
    pub async fn publication(&self, work_id: WorkId) -> Result<PublicWork, ReadError> {
        let facts = self
            .store
            .publication(work_id)
            .await?
            .ok_or(ReadError::NotFound)?;
        Ok(public_work(facts)?)
    }

    /// The reader endpoint read model (O-17@r2, #159): returns either the published work or review_withdrawn notice.
    pub async fn reader_work(&self, work_id: WorkId) -> Result<ReaderWork, ReadError> {
        match self
            .store
            .reader_work(work_id)
            .await?
            .ok_or(ReadError::NotFound)?
        {
            ReaderWorkFacts::Published(facts) => Ok(ReaderWork::Published(public_work(facts)?)),
            ReaderWorkFacts::AuthorDeleted { work_id } => Ok(ReaderWork::AuthorDeleted { work_id }),
            ReaderWorkFacts::Hidden { work_id } => Ok(ReaderWork::Hidden { work_id }),
            ReaderWorkFacts::ReviewWithdrawn { work_id, author } => {
                Ok(ReaderWork::ReviewWithdrawn { work_id, author })
            }
        }
    }
}
