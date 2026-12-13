//! Work taxonomy core (TAG-PR-01, #95; Taxonomy V2, #735): what a tag means, independent of SQL,
//! HTTP and UI.
//!
//! Policy and alternatives: docs/domains/discovery/taxonomy.md and taxonomy-v2.md; requirement →
//! function → test registry: docs/domains/discovery/taxonomy-core.md. The pilot selects one curated
//! catalog with two closed facets (form, theme), draft tags with their own version, and an
//! immutable metadata snapshot bound beside the content revision. V2 keeps all of that and adds a
//! two-level theme tree ([`tree`]), bounded catalog lists ([`listing`], #736) and per-revision
//! AI/Admin children ([`enrichment`]) that never touch the author's tags, the metadata digest or
//! the content hash. A tag describes a work; it grants no permission, publishes nothing, curates
//! nothing and is not a quality mark.
//!
//! Nothing here reads a clock, a database, a request or a session. Actor, standing, ownership,
//! versions and catalog rows arrive as explicit facts; the adapter that loads them under its
//! locks (TAG-PR-02, #96) is responsible for their currency and for uniqueness constraints.
//!
//! Identities cannot stand in for one another:
//! ```compile_fail
//! use vink_app_core::domain::ids::{TagId, WorkId};
//! let tag = TagId::parse("a1111111-1111-4111-8111-111111111111").unwrap();
//! let work: WorkId = tag;
//! ```
//! Lawful twin (stable rustdoc does not check `compile_fail` error codes): the same setup
//! compiles; only the substitution fails.
//! ```
//! use vink_app_core::domain::ids::{TagId, WorkId};
//! let tag = TagId::parse("a1111111-1111-4111-8111-111111111111").unwrap();
//! let work: WorkId = WorkId::from_uuid(tag.as_uuid());
//! assert_eq!(work.as_uuid(), tag.as_uuid());
//! ```

/// A positive version token: starts at 1, advances by checked +1.
macro_rules! positive_token {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(i64);

        impl $name {
            pub const FIRST: Self = Self(1);

            pub fn new(raw: i64) -> Option<Self> {
                (raw >= 1).then_some(Self(raw))
            }

            pub const fn get(self) -> i64 {
                self.0
            }

            /// `None` at `i64::MAX`: the caller refuses instead of wrapping.
            pub fn next(self) -> Option<Self> {
                self.0.checked_add(1).map(Self)
            }
        }
    };
}

pub mod assignment;
pub mod catalog;
pub mod enrichment;
pub mod listing;
pub mod text;
pub mod tree;

#[cfg(test)]
mod catalog_v2_tests;
#[cfg(test)]
mod enrichment_tests;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tree_tests;

pub use assignment::{
    MAX_THEME_REFS, MAX_THEMES_PER_WORK, MetadataDigest, MetadataSnapshot, MetadataVersion,
    SelectionError, TagChange, TagOutcome, TagRefusal, TagSelection, TagWrite, WorkTagFacts,
    WorkTags, decide_tag_change, draft_tags, public_tags,
};
pub use catalog::{
    CatalogChange, CatalogCommand, CatalogFacts, CatalogIntegrity, CatalogOutcome, CatalogRefusal,
    CatalogTag, CatalogVersion, CatalogWrite, ChildRows, MAX_SUGGESTIONS, MatchTier, NameKind,
    SlugHolder, SlugKind, SlugResolution, SlugWrite, SuccessorError, TagAlias, TagFacet, TagFacts,
    TagMatch, TagStatus, decide_catalog_change, rank_matches, resolve_slug, through_merges,
};
pub use enrichment::{
    AiFailure, AiOutcome, AiResponse, AiResult, AiVisibility, AiWrite, Classification,
    EnrichmentGeneration, MAX_AI_CHILDREN, MAX_AI_REFS, MAX_CHILD_CHIPS, Override, OverrideAction,
    OverrideCommand, OverrideKind, OverrideOutcome, OverrideRefusal, OverrideVersion,
    OverrideWrite, RevisionClassification, child_chips, classify, classify_sources,
    decide_ai_result, decide_override, resolution_tree,
};
pub use listing::{
    CatalogCursor, CatalogCursorError, CatalogPosition, CatalogScope, catalog_order,
};
pub use text::{
    DescriptionError, LabelError, MAX_DESCRIPTION_CHARS, MAX_LABEL_CHARS, MAX_QUERY_CHARS,
    MAX_RAW_TEXT_BYTES, QueryError, SearchKey, SlugError, TagDescription, TagLabel, TagQuery,
    TagSlug,
};
pub use tree::{
    CatalogTree, MergeRefusal, Resolution, TagLevel, TagState, TreeChange, TreeIntegrity, TreeNode,
    TreeRefusal, admit_merge, admit_placement, admit_retire, decide_tree_change,
};
