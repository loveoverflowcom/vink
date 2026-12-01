//! Bounded catalog lists (Taxonomy V2, #736): which part of the active catalog a list or a
//! lookup reads, the catalog order and the continuation cursor.
//!
//! The default scope is what authors choose from (forms and root themes, Q16); a theme branch is
//! read by naming its active root. The order is [`catalog_order`]: facet (forms first), folded
//! label, slug, identity, all compared as bytes, so PostgreSQL (`COLLATE "C"`) and Rust agree.
//! A cursor is the last position of a page bound to its scope; a cursor from another scope is
//! malformed rather than silently reinterpreted.

use super::catalog::{CatalogTag, TagFacet};
use super::text::{SearchKey, TagSlug};
use crate::domain::ids::TagId;

/// Which part of the active catalog a list or a lookup reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogScope {
    /// Forms and root themes (what authors choose from), optionally of one facet.
    Roots { facet: Option<TagFacet> },
    /// The active children of one active root theme.
    Children { parent: TagId },
}

/// The catalog order of an active tag: facet (form first), folded label, slug, identity.
pub fn catalog_order(tag: &CatalogTag) -> (u8, SearchKey, TagSlug, TagId) {
    (
        facet_rank(tag.facet()),
        tag.slug().search_key(),
        tag.slug().clone(),
        tag.id(),
    )
}

const fn facet_rank(facet: TagFacet) -> u8 {
    match facet {
        TagFacet::Form => 0,
        TagFacet::Theme => 1,
    }
}

/// The position of a tag in the catalog order: after this, the next page starts. The folded key
/// is derived from the slug, so it is not stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogPosition {
    pub facet: TagFacet,
    pub slug: TagSlug,
    pub id: TagId,
}

impl CatalogPosition {
    pub fn of(tag: &CatalogTag) -> Self {
        Self {
            facet: tag.facet(),
            slug: tag.slug().clone(),
            id: tag.id(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CatalogCursorError {
    #[error("cursor is malformed or belongs to another list")]
    Malformed,
}

const CURSOR_VERSION: u8 = 1;
/// version, scope kind, facet, parent (16), id (16), then the slug's UTF-8 bytes.
const CURSOR_HEADER: usize = 1 + 1 + 1 + 16 + 16;

/// Continuation of a bounded list, bound to its scope. Wire form: lowercase hex of the version,
/// the scope (kind, facet, parent) and the last position (facet, identity, slug bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogCursor {
    scope: CatalogScope,
    after: CatalogPosition,
}

impl CatalogCursor {
    pub fn new(scope: CatalogScope, after: CatalogPosition) -> Self {
        Self { scope, after }
    }

    pub const fn scope(&self) -> CatalogScope {
        self.scope
    }

    pub fn after(&self) -> &CatalogPosition {
        &self.after
    }

    pub fn encode(&self) -> String {
        let (kind, filter, parent) = match self.scope {
            CatalogScope::Roots { facet: None } => (0u8, 0u8, None),
            CatalogScope::Roots { facet: Some(f) } => (0, 1 + facet_rank(f), None),
            CatalogScope::Children { parent } => (1, 0, Some(parent)),
        };
        // The third byte carries the position's facet (high nibble) and the scope's facet filter.
        let facets = (facet_rank(self.after.facet) << 4) | filter;
        let mut bytes = Vec::with_capacity(CURSOR_HEADER + self.after.slug.as_str().len());
        bytes.extend_from_slice(&[CURSOR_VERSION, kind, facets]);
        bytes.extend_from_slice(
            parent
                .map_or([0; 16], |p| *p.as_uuid().as_bytes())
                .as_slice(),
        );
        bytes.extend_from_slice(self.after.id.as_uuid().as_bytes());
        bytes.extend_from_slice(self.after.slug.as_str().as_bytes());
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Decodes a cursor and checks that it belongs to `scope`.
    pub fn decode(raw: &str, scope: CatalogScope) -> Result<Self, CatalogCursorError> {
        let bytes = hex(raw)?;
        if bytes.len() <= CURSOR_HEADER || bytes[0] != CURSOR_VERSION {
            return Err(CatalogCursorError::Malformed);
        }
        let filter = bytes[2] & 0x0f;
        let facet = match bytes[2] >> 4 {
            0 => TagFacet::Form,
            1 => TagFacet::Theme,
            _ => return Err(CatalogCursorError::Malformed),
        };
        let uuid = |range: std::ops::Range<usize>| {
            bytes
                .get(range)
                .and_then(|b| <[u8; 16]>::try_from(b).ok())
                .map(uuid::Uuid::from_bytes)
                .ok_or(CatalogCursorError::Malformed)
        };
        let parent = uuid(3..19)?;
        let decoded_scope = match (bytes[1], filter) {
            (0, 0) if parent.is_nil() => CatalogScope::Roots { facet: None },
            (0, 1) if parent.is_nil() => CatalogScope::Roots {
                facet: Some(TagFacet::Form),
            },
            (0, 2) if parent.is_nil() => CatalogScope::Roots {
                facet: Some(TagFacet::Theme),
            },
            (1, 0) if !parent.is_nil() => CatalogScope::Children {
                parent: TagId::from_uuid(parent),
            },
            _ => return Err(CatalogCursorError::Malformed),
        };
        if decoded_scope != scope {
            return Err(CatalogCursorError::Malformed);
        }
        let id = TagId::from_uuid(uuid(19..35)?);
        let raw_slug = std::str::from_utf8(&bytes[CURSOR_HEADER..])
            .map_err(|_| CatalogCursorError::Malformed)?;
        let slug = TagSlug::parse(raw_slug).map_err(|_| CatalogCursorError::Malformed)?;
        // One canonical spelling per position; the facet must be possible in the scope.
        let lawful_facet = match scope {
            CatalogScope::Roots { facet: Some(f) } => f == facet,
            CatalogScope::Roots { facet: None } => true,
            CatalogScope::Children { .. } => facet == TagFacet::Theme,
        };
        if slug.as_str() != raw_slug || !lawful_facet {
            return Err(CatalogCursorError::Malformed);
        }
        Ok(Self {
            scope,
            after: CatalogPosition { facet, slug, id },
        })
    }
}

/// Lowercase hex only, one canonical spelling, bounded before decoding.
fn hex(raw: &str) -> Result<Vec<u8>, CatalogCursorError> {
    // Header plus a slug of at most 40 characters of at most 4 bytes each.
    const MAX: usize = 2 * (CURSOR_HEADER + 160);
    if raw.len() > MAX || !raw.len().is_multiple_of(2) {
        return Err(CatalogCursorError::Malformed);
    }
    let digit = |b: u8| match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        _ => Err(CatalogCursorError::Malformed),
    };
    raw.as_bytes()
        .chunks(2)
        .map(|pair| Ok((digit(pair[0])? << 4) | digit(pair[1])?))
        .collect()
}
