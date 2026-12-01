//! Bounded public catalog reads (Taxonomy V2 #736): a page of the active catalog in catalog
//! order, ranked suggestions and what a slug names. Each runs in one read-only snapshot and
//! never touches principals, drafts, overrides or the audit.
//!
//! The filtering, ranking and limit run in PostgreSQL over the stored `search_key` (SQL
//! `tag_search_key`, equal to Rust's `SearchKey` for every valid slug); nothing loads the whole
//! catalog. The ranking is `rank_matches`' order (tier, label before alias, folded label, slug,
//! identity, bytes compared with `COLLATE "C"`); a PostgreSQL test compares both on the same
//! catalog (`search_keys_and_rankings_match_the_rust_core`).

use std::collections::HashMap;

use sqlx::postgres::PgConnection;
use uuid::Uuid;

use super::super::PgStore;
use super::super::discussion::{integrity, read_snapshot};
use super::super::postgres::classify;
use super::catalog::stored_label;
use super::{TagRow, catalog_rows, facet_name, slug_kind};
use crate::application::ports::{
    CatalogReadStore, CatalogSlice, SlugFacts, StoreError, SuggestionRow,
};
use crate::domain::ids::TagId;
use crate::domain::taxonomy::{
    CatalogPosition, CatalogScope, CatalogTag, MatchTier, SlugHolder, TagQuery, TagSlug, TagStatus,
};

/// `(facet filter, parent)` binds of a scope: roots have no parent, children no facet filter.
fn scope_binds(scope: CatalogScope) -> (Option<&'static str>, Option<Uuid>) {
    match scope {
        CatalogScope::Roots { facet } => (facet.map(facet_name), None),
        CatalogScope::Children { parent } => (None, Some(parent.as_uuid())),
    }
}

fn tier(raw: i32) -> Result<MatchTier, StoreError> {
    match raw {
        0 => Ok(MatchTier::Exact),
        1 => Ok(MatchTier::Folded),
        2 => Ok(MatchTier::Prefix),
        other => Err(integrity("suggestion tier", other)),
    }
}

#[derive(sqlx::FromRow)]
struct SuggestionDbRow {
    #[sqlx(flatten)]
    tag: TagRow,
    tier: i32,
    via_alias: bool,
    alias_label: Option<String>,
}

impl CatalogReadStore for PgStore {
    async fn catalog_slice(
        &self,
        scope: CatalogScope,
        after: Option<&CatalogPosition>,
        limit: usize,
    ) -> Result<CatalogSlice, StoreError> {
        let fetch = i64::try_from(limit.saturating_add(1)).unwrap_or(i64::MAX);
        // Four static statements (scope × first/next page), so each one matches its partial
        // index and the keyset is an index condition rather than a filter.
        macro_rules! slice {
            ($scope:literal, $after:literal) => {
                concat!(
                    "SELECT ",
                    tag_columns!(),
                    " FROM tags WHERE status = 'active' AND ",
                    $scope,
                    $after,
                    " ORDER BY facet, search_key COLLATE \"C\", slug COLLATE \"C\", id LIMIT $1"
                )
            };
        }
        let statement = match (scope, after.is_some()) {
            (CatalogScope::Roots { .. }, false) => {
                slice!("parent_id IS NULL AND ($2::text IS NULL OR facet = $2)", "")
            }
            (CatalogScope::Roots { .. }, true) => slice!(
                "parent_id IS NULL AND ($2::text IS NULL OR facet = $2)",
                " AND (facet, search_key COLLATE \"C\", slug COLLATE \"C\", id)
                      > ($3, tag_search_key($4), $4, $5)"
            ),
            (CatalogScope::Children { .. }, false) => slice!("parent_id = $6", ""),
            (CatalogScope::Children { .. }, true) => slice!(
                "parent_id = $6",
                " AND (facet, search_key COLLATE \"C\", slug COLLATE \"C\", id)
                      > ($3, tag_search_key($4), $4, $5)"
            ),
        };
        let (facet, parent) = scope_binds(scope);
        let rows: Vec<TagRow> = sqlx::query_as(statement)
            .bind(fetch)
            .bind(facet)
            .bind(after.map(|p| facet_name(p.facet)))
            .bind(after.map(|p| p.slug.as_str()))
            .bind(after.map(|p| p.id.as_uuid()))
            .bind(parent)
            .fetch_all(self.pool())
            .await
            .map_err(classify)?;
        let mut tags = rows
            .iter()
            .map(TagRow::tag)
            .collect::<Result<Vec<_>, _>>()?;
        let more = tags.len() > limit;
        tags.truncate(limit);
        Ok(CatalogSlice { tags, more })
    }

    async fn tag_suggestions(
        &self,
        query: &TagQuery,
        scope: CatalogScope,
        limit: usize,
    ) -> Result<Vec<SuggestionRow>, StoreError> {
        let (facet, parent) = scope_binds(scope);
        // One candidate per canonical tag: its best name (tier, then the canonical label before
        // an alias, then the alias slug); then the catalog-wide order of `rank_matches`. The
        // query key holds only lowercase alphanumerics and spaces, never a LIKE wildcard.
        let rows: Vec<SuggestionDbRow> = sqlx::query_as(
            "WITH best AS (
                 SELECT DISTINCT ON (n.tag_id) n.tag_id,
                        CASE WHEN n.slug = $1 THEN 0 WHEN n.search_key = $2 THEN 1 ELSE 2 END
                            AS tier,
                        n.kind = 'alias' AS via_alias,
                        n.alias_label
                   FROM tag_names n
                   JOIN tags t ON t.id = n.tag_id
                  WHERE n.kind IN ('canonical', 'alias')
                    AND t.status = 'active'
                    AND (CASE WHEN $4::uuid IS NULL
                              THEN t.parent_id IS NULL AND ($3::text IS NULL OR t.facet = $3)
                              ELSE t.parent_id = $4 END)
                    AND (n.slug = $1 OR (' ' || n.search_key) LIKE ('% ' || $2 || '%'))
                  ORDER BY n.tag_id, tier, via_alias, n.slug COLLATE \"C\"
             )
             SELECT t.id, t.facet, t.label, t.slug, t.description, t.status, t.successor_id,
                    t.parent_id, t.merged_into, b.tier, b.via_alias, b.alias_label
               FROM best b JOIN tags t ON t.id = b.tag_id
              ORDER BY b.tier, b.via_alias, t.search_key COLLATE \"C\", t.slug COLLATE \"C\", t.id
              LIMIT $5",
        )
        .bind(query.exact().map(TagSlug::as_str))
        .bind(query.key().as_str())
        .bind(facet)
        .bind(parent)
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(self.pool())
        .await
        .map_err(classify)?;
        rows.into_iter()
            .map(|row| {
                let via_alias = match (row.via_alias, row.alias_label) {
                    (false, _) => None,
                    (true, Some(label)) => Some(stored_label(&label, "stored alias label")?),
                    (true, None) => return Err(integrity("alias without label", "suggestion")),
                };
                Ok(SuggestionRow {
                    tag: row.tag.tag()?,
                    tier: tier(row.tier)?,
                    via_alias,
                })
            })
            .collect()
    }

    async fn slug_facts(&self, slug: &TagSlug) -> Result<SlugFacts, StoreError> {
        let mut tx = read_snapshot(self.pool()).await?;
        let mut facts = slug_facts_of(&mut tx, std::slice::from_ref(slug)).await?;
        tx.commit().await.map_err(classify)?;
        Ok(facts.pop().unwrap_or_default())
    }
}

/// What each of `slugs` names, in their order, read on `conn` (the caller's snapshot): the slug
/// row, the tag, the end of its merge chain, the successor row of the final identity's hint and
/// the root of the final identity. Shared by tag URLs and discovery filters, so both resolve a
/// slug the same way.
pub(in crate::persistence) async fn slug_facts_of(
    conn: &mut PgConnection,
    slugs: &[TagSlug],
) -> Result<Vec<SlugFacts>, StoreError> {
    if slugs.is_empty() {
        return Ok(Vec::new());
    }
    let raw: Vec<&str> = slugs.iter().map(TagSlug::as_str).collect();
    let rows: Vec<(String, Uuid, String)> =
        sqlx::query_as("SELECT slug, tag_id, kind FROM tag_names WHERE slug = ANY($1::text[])")
            .bind(&raw)
            .fetch_all(&mut *conn)
            .await
            .map_err(classify)?;
    let mut holders = HashMap::new();
    for (slug, tag, kind) in rows {
        holders.insert(
            slug,
            SlugHolder {
                tag: TagId::from_uuid(tag),
                kind: slug_kind(&kind)?,
            },
        );
    }
    let mut wanted: Vec<Uuid> = holders.values().map(|h| h.tag.as_uuid()).collect();
    wanted.sort();
    wanted.dedup();
    // The holders' rows and every row of their merge chains.
    let mut rows = catalog_rows(conn, &wanted).await?;
    let end_of = |rows: &[CatalogTag], id: TagId| -> Option<CatalogTag> {
        let mut current = rows.iter().find(|t| t.id() == id)?;
        for _ in 0..=rows.len() {
            match current.status() {
                TagStatus::Merged { into } => current = rows.iter().find(|t| t.id() == into)?,
                _ => return Some(current.clone()),
            }
        }
        None
    };
    // The successor hints and roots of the final identities, in one more statement.
    let mut extra: Vec<Uuid> = Vec::new();
    for holder in holders.values() {
        if let Some(end) = end_of(&rows, holder.tag) {
            if let TagStatus::Retired {
                successor: Some(id),
            } = end.status()
            {
                extra.push(id.as_uuid());
            }
            if let Some(parent) = end.parent() {
                extra.push(parent.as_uuid());
            }
        }
    }
    extra.retain(|id| !rows.iter().any(|t| t.id().as_uuid() == *id));
    extra.sort();
    extra.dedup();
    if !extra.is_empty() {
        let more: Vec<TagRow> = sqlx::query_as(concat!(
            "SELECT ",
            tag_columns!(),
            " FROM tags WHERE id = ANY($1::uuid[])"
        ))
        .bind(&extra)
        .fetch_all(&mut *conn)
        .await
        .map_err(classify)?;
        for row in &more {
            rows.push(row.tag()?);
        }
    }
    let row = |id: TagId| rows.iter().find(|tag| tag.id() == id).cloned();
    Ok(slugs
        .iter()
        .map(|slug| {
            let holder = holders.get(slug.as_str()).copied();
            let tag = holder.and_then(|h| row(h.tag));
            let end = match tag.as_ref().map(CatalogTag::status) {
                Some(TagStatus::Merged { .. }) => tag.as_ref().and_then(|t| end_of(&rows, t.id())),
                _ => None,
            };
            let last = end.as_ref().or(tag.as_ref());
            let successor = match last.map(CatalogTag::status) {
                Some(TagStatus::Retired {
                    successor: Some(id),
                }) => row(id),
                _ => None,
            };
            let parent = last.and_then(CatalogTag::parent).and_then(row);
            SlugFacts {
                holder,
                tag,
                end,
                successor,
                parent,
            }
        })
        .collect())
}
