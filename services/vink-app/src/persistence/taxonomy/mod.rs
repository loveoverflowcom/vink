//! PostgreSQL adapter of work taxonomy (TAG-PR-02 #96, TAG-PR-03 #97, Taxonomy V2 #736). Every
//! write is one transaction: current facts under locks → the exact pure decision
//! (`decide_tag_change`, `decide_catalog_change`, `decide_override`) → a conditional write of
//! exactly what it accepted → commit → the durable answer. The schema
//! (`migrations/20261108000000_work_taxonomy.sql`, `…20261109…_tag_catalog_audit.sql`,
//! `…20261217…_taxonomy_v2_catalog.sql`) holds the structural rules on its own, so direct SQL or
//! an older binary cannot store a state no decision produces.
//!
//! Modules follow real owners, not size:
//!
//! | Module | Owns | Writer of |
//! | --- | --- | --- |
//! | this file | stored rows → domain values, merge-chain loading | — |
//! | [`assignment`] | the author's draft tags, public snapshot tags, snapshot capture | `work_draft_*`, `work_metadata_snapshot*` |
//! | [`catalog`] | curated catalog governance and its audit | `tag_catalog`, `tags`, `tag_names`, `tag_catalog_changes` |
//! | [`query`] | bounded public catalog reads (lists, suggestions, slugs) | — |
//! | [`overrides`] | Admin overrides of one exact public revision | `revision_tag_override_*` |
//!
//! Lock orders (no network call inside any of them):
//!
//! - draft save: principal (FOR UPDATE) → work (FOR SHARE) → selected catalog tags (FOR SHARE,
//!   by id) → draft metadata row (FOR UPDATE);
//! - catalog change: `tag_catalog` (FOR UPDATE) → subject (FOR NO KEY UPDATE) → successor,
//!   parent, merge target (FOR SHARE) → claimed slug row (FOR NO KEY UPDATE);
//! - override: `publications` → `work_publications` → `works` (all FOR SHARE, the prefix of the
//!   publication writers' order) → `tag_catalog` (FOR SHARE) → override head (FOR UPDATE).
//!
//! A catalog change never locks principals, works, publications, drafts or overrides. A draft
//! save takes only share locks on catalog rows and never touches `tag_catalog`. An override takes
//! the publication prefix in the same order as the publication and moderation writers, then only
//! a share lock on `tag_catalog`, which a catalog change takes first; so no two orders form a
//! cycle. The schema makes every catalog writer step the single `tag_catalog` row, which also
//! serializes direct SQL behind the same row.

use sqlx::postgres::PgConnection;
use uuid::Uuid;

use super::discussion::integrity;
use super::postgres::classify;
use crate::application::ports::StoreError;
use crate::domain::ids::TagId;
use crate::domain::taxonomy::{
    CatalogTag, SlugKind, TagDescription, TagFacet, TagFacts, TagLabel, TagSlug, TagStatus,
    TreeNode, WorkTags,
};

/// Column list of [`TagRow`], as a literal so that statements stay `&'static str`.
macro_rules! tag_columns {
    () => {
        "id, facet, label, slug, description, status, successor_id, parent_id, merged_into"
    };
}

mod assignment;
mod catalog;
pub mod jobs;
mod overrides;
mod query;

pub use assignment::{SnapshotCapture, capture_metadata_snapshot};
pub use catalog::change_catalog;
pub(super) use overrides::{erase_work_overrides, public_overrides};
pub(super) use query::slug_facts_of;

pub(super) fn facet_name(facet: TagFacet) -> &'static str {
    match facet {
        TagFacet::Form => "form",
        TagFacet::Theme => "theme",
    }
}

fn facet(raw: &str) -> Result<TagFacet, StoreError> {
    match raw {
        "form" => Ok(TagFacet::Form),
        "theme" => Ok(TagFacet::Theme),
        other => Err(integrity("stored tag facet", other)),
    }
}

fn slug_kind_name(kind: SlugKind) -> &'static str {
    match kind {
        SlugKind::Canonical => "canonical",
        SlugKind::Alias => "alias",
        SlugKind::Former => "former",
    }
}

pub(super) fn slug_kind(raw: &str) -> Result<SlugKind, StoreError> {
    match raw {
        "canonical" => Ok(SlugKind::Canonical),
        "alias" => Ok(SlugKind::Alias),
        "former" => Ok(SlugKind::Former),
        other => Err(integrity("stored slug kind", other)),
    }
}

/// `(status, successor_id, merged_into)` of a status.
fn status_columns(status: TagStatus) -> (&'static str, Option<Uuid>, Option<Uuid>) {
    match status {
        TagStatus::Active => ("active", None, None),
        TagStatus::Retired { successor } => ("retired", successor.map(|id| id.as_uuid()), None),
        TagStatus::Merged { into } => ("merged", None, Some(into.as_uuid())),
    }
}

/// Stored text must already be in the canonical form the core produced; anything a parse would
/// still change was not written by an accepted change.
fn exact<T>(stored: &str, parsed: Option<T>, text: impl Fn(&T) -> &str) -> Option<T> {
    parsed.filter(|value| text(value) == stored)
}

#[derive(sqlx::FromRow)]
pub(super) struct TagRow {
    id: Uuid,
    facet: String,
    label: String,
    slug: String,
    description: Option<String>,
    status: String,
    successor_id: Option<Uuid>,
    parent_id: Option<Uuid>,
    merged_into: Option<Uuid>,
}

impl TagRow {
    fn status(&self) -> Result<TagStatus, StoreError> {
        match (self.status.as_str(), self.successor_id, self.merged_into) {
            ("active", None, None) => Ok(TagStatus::Active),
            ("retired", successor, None) => Ok(TagStatus::Retired {
                successor: successor.map(TagId::from_uuid),
            }),
            ("merged", None, Some(into)) => Ok(TagStatus::Merged {
                into: TagId::from_uuid(into),
            }),
            _ => Err(integrity("stored tag status", self.id)),
        }
    }

    pub(super) fn facts(&self) -> Result<TagFacts, StoreError> {
        Ok(TagFacts {
            id: TagId::from_uuid(self.id),
            facet: facet(&self.facet)?,
            status: self.status()?,
            parent: self.parent_id.map(TagId::from_uuid),
        })
    }

    pub(super) fn node(&self) -> Result<TreeNode, StoreError> {
        self.facts().map(TreeNode::lift)
    }

    pub(super) fn tag(&self) -> Result<CatalogTag, StoreError> {
        let broken = |what| integrity(what, self.id);
        let label = exact(
            &self.label,
            TagLabel::parse(&self.label).ok(),
            TagLabel::as_str,
        )
        .ok_or_else(|| broken("stored tag label"))?;
        let slug = exact(&self.slug, TagSlug::parse(&self.slug).ok(), TagSlug::as_str)
            .ok_or_else(|| broken("stored tag slug"))?;
        let description = match &self.description {
            None => None,
            Some(raw) => Some(
                exact(raw, TagDescription::parse(raw).ok(), TagDescription::as_str)
                    .ok_or_else(|| broken("stored tag description"))?,
            ),
        };
        let tag = CatalogTag::restore(
            TagId::from_uuid(self.id),
            facet(&self.facet)?,
            label,
            slug,
            description,
            self.status()?,
        )
        .ok_or_else(|| broken("stored tag"))?;
        match self.parent_id {
            None => Ok(tag),
            Some(parent) => tag
                .under(TagId::from_uuid(parent))
                .ok_or_else(|| broken("stored tag parent")),
        }
    }
}

/// One stored tag slot: (slot, tag, facet). Slot 0 is the form, 1..3 the themes.
pub(super) type SlotRow = (i16, Uuid, String);

pub(super) fn tags_from_slots(slots: &[SlotRow], owner: Uuid) -> Result<WorkTags, StoreError> {
    let mut form = None;
    let mut themes = Vec::with_capacity(slots.len());
    for (slot, id, raw_facet) in slots {
        match (*slot, facet(raw_facet)?) {
            (0, TagFacet::Form) if form.is_none() => form = Some(TagId::from_uuid(*id)),
            (1..=3, TagFacet::Theme) => themes.push(TagId::from_uuid(*id)),
            _ => return Err(integrity("stored tag slot", owner)),
        }
    }
    WorkTags::restore(form, themes).ok_or_else(|| integrity("stored tags", owner))
}

fn ids_of(tags: &WorkTags) -> Vec<Uuid> {
    tags.ids().map(|id| id.as_uuid()).collect()
}

/// The rows of `ids` and of every identity their merge chains pass through, in one statement:
/// what a projection needs to show a merged tag as the identity it resolves to (Q21). Merges
/// only target active tags and merged is terminal, so chains are finite; `UNION` (not `ALL`)
/// still stops on a repeated row.
pub(super) async fn catalog_rows(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> Result<Vec<CatalogTag>, StoreError> {
    chain_rows(conn, ids)
        .await?
        .iter()
        .map(TagRow::tag)
        .collect()
}

pub(super) async fn chain_rows(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> Result<Vec<TagRow>, StoreError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_as(concat!(
        "WITH RECURSIVE chain AS (
             SELECT ",
        tag_columns!(),
        " FROM tags WHERE id = ANY($1::uuid[])
             UNION
             SELECT t.id, t.facet, t.label, t.slug, t.description, t.status, t.successor_id,
                    t.parent_id, t.merged_into
               FROM chain c JOIN tags t ON t.id = c.merged_into
         )
         SELECT ",
        tag_columns!(),
        " FROM chain ORDER BY id"
    ))
    .bind(ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)
}

/// The rows a public projection needs to resolve `ids` (#737), in one statement: every row of
/// their merge chains and the parent of every child among them (a child's parent is a root that
/// is never merged, so following `parent_id` adds at most that row). Successor hints stay in the
/// rows as identities; their rows are not loaded.
pub(super) async fn resolution_catalog(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> Result<Vec<CatalogTag>, StoreError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<TagRow> = sqlx::query_as(concat!(
        "WITH RECURSIVE chain AS (
             SELECT ",
        tag_columns!(),
        " FROM tags WHERE id = ANY($1::uuid[])
             UNION
             SELECT t.id, t.facet, t.label, t.slug, t.description, t.status, t.successor_id,
                    t.parent_id, t.merged_into
               FROM chain c
               CROSS JOIN LATERAL (VALUES (c.merged_into), (c.parent_id)) AS next (id)
               JOIN tags t ON t.id = next.id
         )
         SELECT ",
        tag_columns!(),
        " FROM chain ORDER BY id"
    ))
    .bind(ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;
    rows.iter().map(TagRow::tag).collect()
}

/// The tree nodes that resolve `ids` through merges: every chain row plus the parent of every
/// child among them (a restored tree needs both). Successor hints are dropped: resolution never
/// follows them (Q22), and keeping them would require their rows too.
pub(super) async fn resolution_nodes(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> Result<Vec<TreeNode>, StoreError> {
    let rows = chain_rows(conn, ids).await?;
    let mut parents: Vec<Uuid> = rows
        .iter()
        .filter_map(|row| row.parent_id)
        .filter(|parent| !rows.iter().any(|row| row.id == *parent))
        .collect();
    parents.sort();
    parents.dedup();
    let parent_rows: Vec<TagRow> = if parents.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(concat!(
            "SELECT ",
            tag_columns!(),
            " FROM tags WHERE id = ANY($1::uuid[])"
        ))
        .bind(&parents)
        .fetch_all(&mut *conn)
        .await
        .map_err(classify)?
    };
    rows.iter()
        .chain(&parent_rows)
        .map(|row| {
            let mut node = row.node()?;
            if let TagStatus::Retired { .. } = node.state {
                node.state = TagStatus::Retired { successor: None };
            }
            Ok(node)
        })
        .collect()
}
