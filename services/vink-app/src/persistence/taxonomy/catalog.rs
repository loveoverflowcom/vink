//! Curated catalog governance (TAG-PR-03 #97, Taxonomy V2 #736): one transaction per change,
//! audited in that transaction, and the operator's listing and history.
//!
//! Lock order: `tag_catalog` (FOR UPDATE) → subject (FOR NO KEY UPDATE) → successor, parent and
//! merge target (FOR SHARE) → claimed slug row (FOR NO KEY UPDATE). The single catalog row
//! serializes every catalog writer, so the subject's child rows are counted without a lock: only
//! a catalog writer adds or changes them. The schema re-checks the tree at commit (direct SQL
//! included) and refuses a catalog row written without a version step and an audit row naming it.

use sqlx::postgres::PgPool;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::super::PgStore;
use super::super::discussion::{integrity, read_snapshot};
use super::super::postgres::classify;
use super::{TagRow, exact, facet_name, slug_kind, slug_kind_name, status_columns};
use crate::application::catalog::{CatalogOperation, CuratorAuthority};
use crate::application::ports::{
    CatalogAuditRecord, CatalogEntry, CatalogListing, CatalogName, CatalogStore, StoreError,
};
use crate::domain::ids::TagId;
use crate::domain::taxonomy::{
    CatalogChange, CatalogCommand, CatalogFacts, CatalogOutcome, CatalogVersion, CatalogWrite,
    ChildRows, NameKind, SlugHolder, TagDescription, TagFacts, TagLabel, TagSlug,
    decide_catalog_change,
};

async fn shared_facts(
    tx: &mut Transaction<'_, Postgres>,
    id: Option<TagId>,
) -> Result<Option<TagFacts>, StoreError> {
    let Some(id) = id else {
        return Ok(None);
    };
    let row: Option<TagRow> = sqlx::query_as(concat!(
        "SELECT ",
        tag_columns!(),
        " FROM tags WHERE id = $1 FOR SHARE"
    ))
    .bind(id.as_uuid())
    .fetch_optional(&mut **tx)
    .await
    .map_err(classify)?;
    row.as_ref().map(TagRow::facts).transpose()
}

/// Applies one curated catalog change in one transaction: the facts under locks (module docs),
/// `decide_catalog_change` with `can_curate` decided from `authority`, then exactly the accepted
/// write and its audit row, committed before answering. A refusal or conflict writes nothing.
///
/// [`CuratorAuthority::operator`] means whoever runs this holds the App database credential, as
/// for `grant_moderator`; the operator command `vink-app tag …` is the only caller in production
/// (#97 CHOICE-02 A). A future principal grant must be read under a share lock in this same
/// transaction and turned into `can_curate`, as moderation rechecks its grant at commit.
pub async fn change_catalog(
    pool: &PgPool,
    authority: CuratorAuthority,
    command: &CatalogCommand,
) -> Result<CatalogOutcome, StoreError> {
    let change = &command.change;
    let mut tx = pool.begin().await.map_err(classify)?;
    let raw: Option<i64> = sqlx::query_scalar("SELECT version FROM tag_catalog FOR UPDATE")
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
    let version = raw
        .and_then(CatalogVersion::new)
        .ok_or_else(|| integrity("stored catalog version", raw.unwrap_or_default()))?;
    let subject: Option<TagRow> = sqlx::query_as(concat!(
        "SELECT ",
        tag_columns!(),
        " FROM tags WHERE id = $1 FOR NO KEY UPDATE"
    ))
    .bind(change.subject().as_uuid())
    .fetch_optional(&mut *tx)
    .await
    .map_err(classify)?;
    let successor = shared_facts(&mut tx, change.successor()).await?;
    let parent = shared_facts(&mut tx, change.parent()).await?;
    let target = shared_facts(&mut tx, change.target()).await?;
    // Only retirement (active children) and merge (any child, history included) read them.
    let reads_children = matches!(
        change,
        CatalogChange::Retire { .. } | CatalogChange::Merge { .. }
    );
    let children = if subject.is_some() && reads_children {
        let (any, active): (bool, bool) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM tags WHERE parent_id = $1),
                    EXISTS (SELECT 1 FROM tags WHERE parent_id = $1 AND status = 'active')",
        )
        .bind(change.subject().as_uuid())
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
        ChildRows { any, active }
    } else {
        ChildRows::NONE
    };
    let slug_holder = match change.claimed_slug() {
        None => None,
        Some(slug) => {
            let row: Option<(Uuid, String)> = sqlx::query_as(
                "SELECT tag_id, kind FROM tag_names WHERE slug = $1 FOR NO KEY UPDATE",
            )
            .bind(slug.as_str())
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?;
            match row {
                None => None,
                Some((tag, kind)) => Some(SlugHolder {
                    tag: TagId::from_uuid(tag),
                    kind: slug_kind(&kind)?,
                }),
            }
        }
    };
    let facts = CatalogFacts {
        // The operator is the only authority, and holding its witness is the whole check; a
        // principal grant would be read here, under a share lock.
        can_curate: authority == CuratorAuthority::operator(),
        version,
        subject: subject.as_ref().map(TagRow::tag).transpose()?,
        slug_holder,
        successor,
        parent,
        target,
        children,
    };
    let outcome = decide_catalog_change(command, &facts);
    if let CatalogOutcome::Accepted(write) = &outcome {
        write_catalog(&mut tx, version, subject.is_some(), write).await?;
        audit_change(&mut tx, authority, command, write).await?;
        tx.commit().await.map_err(classify)?;
    } else {
        tx.rollback().await.map_err(classify)?;
    }
    Ok(outcome)
}

/// The audit row of an accepted change, in the change's transaction. The schema checks at commit
/// that it names exactly the version the change produced and describes the change.
async fn audit_change(
    tx: &mut Transaction<'_, Postgres>,
    authority: CuratorAuthority,
    command: &CatalogCommand,
    write: &CatalogWrite,
) -> Result<(), StoreError> {
    let change = &command.change;
    sqlx::query(
        "INSERT INTO tag_catalog_changes
                (catalog_version, operation, tag_id, slug, successor_id, changed, authority,
                 parent_id, target_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(write.version().get())
    .bind(CatalogOperation::of(change).name())
    .bind(change.subject().as_uuid())
    .bind(change.claimed_slug().as_ref().map(TagSlug::as_str))
    .bind(change.successor().map(|id| id.as_uuid()))
    .bind(write.changed())
    .bind(authority.audit_name())
    .bind(change.parent().map(|id| id.as_uuid()))
    .bind(change.target().map(|id| id.as_uuid()))
    .execute(&mut **tx)
    .await
    .map_err(classify)?;
    Ok(())
}

async fn write_catalog(
    tx: &mut Transaction<'_, Postgres>,
    version: CatalogVersion,
    existed: bool,
    write: &CatalogWrite,
) -> Result<(), StoreError> {
    let stepped =
        sqlx::query("UPDATE tag_catalog SET version = $2, updated_at = now() WHERE version = $1")
            .bind(version.get())
            .bind(write.version().get())
            .execute(&mut **tx)
            .await
            .map_err(classify)?
            .rows_affected();
    if stepped != 1 {
        return Err(integrity(
            "catalog version moved under its lock",
            version.get(),
        ));
    }
    if let Some(tag) = write.tag() {
        let (status, successor, merged_into) = status_columns(tag.status());
        // The parent is written once, with the row; it never changes afterwards.
        let statement = if existed {
            "UPDATE tags SET label = $3, slug = $4, description = $5, status = $6,
                    successor_id = $7, merged_into = $8, updated_at = now()
              WHERE id = $1 AND facet = $2 AND parent_id IS NOT DISTINCT FROM $9"
        } else {
            "INSERT INTO tags
                    (id, facet, label, slug, description, status, successor_id, merged_into,
                     parent_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)"
        };
        let written = sqlx::query(statement)
            .bind(tag.id().as_uuid())
            .bind(facet_name(tag.facet()))
            .bind(tag.label().as_str())
            .bind(tag.slug().as_str())
            .bind(tag.description().map(TagDescription::as_str))
            .bind(status)
            .bind(successor)
            .bind(merged_into)
            .bind(tag.parent().map(|id| id.as_uuid()))
            .execute(&mut **tx)
            .await
            .map_err(classify)?
            .rows_affected();
        if written != 1 {
            return Err(integrity("catalog tag row", tag.id()));
        }
    }
    // Demotions and aliases first, the canonical claim last, so the one-canonical index never
    // sees two canonical names of a tag inside a rename.
    let mut slugs: Vec<_> = write.slugs().iter().collect();
    slugs.sort_by_key(|slug| matches!(slug.kind, NameKind::Canonical));
    for slug in slugs {
        let alias_label = match &slug.kind {
            NameKind::Alias(label) => Some(label.as_str()),
            NameKind::Canonical | NameKind::Former => None,
        };
        let kind = slug_kind_name(slug.kind.slug_kind());
        let written = match slug.replaces {
            None => sqlx::query(
                "INSERT INTO tag_names (slug, tag_id, kind, alias_label) VALUES ($1, $2, $3, $4)",
            )
            .bind(slug.slug.as_str())
            .bind(slug.tag.as_uuid())
            .bind(kind)
            .bind(alias_label),
            Some(previous) => sqlx::query(
                "UPDATE tag_names SET kind = $3, alias_label = $4, updated_at = now()
                  WHERE slug = $1 AND tag_id = $2 AND kind = $5",
            )
            .bind(slug.slug.as_str())
            .bind(slug.tag.as_uuid())
            .bind(kind)
            .bind(alias_label)
            .bind(slug_kind_name(previous)),
        }
        .execute(&mut **tx)
        .await
        .map_err(classify)?
        .rows_affected();
        if written != 1 {
            return Err(integrity("catalog slug row", slug.slug.as_str()));
        }
    }
    Ok(())
}

pub(super) fn stored_label(raw: &str, what: &'static str) -> Result<TagLabel, StoreError> {
    exact(raw, TagLabel::parse(raw).ok(), TagLabel::as_str).ok_or_else(|| integrity(what, raw))
}

pub(super) fn stored_slug(raw: &str) -> Result<TagSlug, StoreError> {
    exact(raw, TagSlug::parse(raw).ok(), TagSlug::as_str)
        .ok_or_else(|| integrity("stored slug", raw))
}

fn catalog_version_of(raw: i64) -> Result<CatalogVersion, StoreError> {
    CatalogVersion::new(raw).ok_or_else(|| integrity("stored catalog version", raw))
}

#[derive(sqlx::FromRow)]
struct AuditRow {
    catalog_version: i64,
    operation: String,
    tag_id: Uuid,
    slug: Option<String>,
    successor_id: Option<Uuid>,
    parent_id: Option<Uuid>,
    target_id: Option<Uuid>,
    changed: bool,
    authority: String,
    database_role: String,
    recorded_at: OffsetDateTime,
}

impl AuditRow {
    fn record(self) -> Result<CatalogAuditRecord, StoreError> {
        let authority = match self.authority.as_str() {
            "operator" => CuratorAuthority::operator().audit_name(),
            other => return Err(integrity("stored audit authority", other)),
        };
        Ok(CatalogAuditRecord {
            version: catalog_version_of(self.catalog_version)?,
            operation: CatalogOperation::parse(&self.operation)
                .ok_or_else(|| integrity("stored audit operation", &self.operation))?,
            tag: TagId::from_uuid(self.tag_id),
            slug: self.slug.as_deref().map(stored_slug).transpose()?,
            successor: self.successor_id.map(TagId::from_uuid),
            parent: self.parent_id.map(TagId::from_uuid),
            target: self.target_id.map(TagId::from_uuid),
            changed: self.changed,
            authority,
            database_role: self.database_role,
            recorded_at: self.recorded_at,
        })
    }
}

impl CatalogStore for PgStore {
    async fn change_catalog(
        &self,
        authority: CuratorAuthority,
        command: &CatalogCommand,
    ) -> Result<CatalogOutcome, StoreError> {
        change_catalog(self.pool(), authority, command).await
    }

    async fn catalog_listing(&self) -> Result<CatalogListing, StoreError> {
        let mut tx = read_snapshot(self.pool()).await?;
        let version: i64 = sqlx::query_scalar("SELECT version FROM tag_catalog")
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
        // Roots and forms first, each followed by its children: the order an operator reads.
        let rows: Vec<TagRow> = sqlx::query_as(
            "SELECT t.id, t.facet, t.label, t.slug, t.description, t.status, t.successor_id,
                    t.parent_id, t.merged_into
               FROM tags t LEFT JOIN tags p ON p.id = t.parent_id
              ORDER BY t.facet, coalesce(p.slug, t.slug) COLLATE \"C\", coalesce(p.id, t.id),
                       t.parent_id IS NOT NULL, t.slug COLLATE \"C\", t.id",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(classify)?;
        let names: Vec<(Uuid, String, String, Option<String>)> = sqlx::query_as(
            "SELECT tag_id, slug, kind, alias_label FROM tag_names
              ORDER BY tag_id, kind, slug COLLATE \"C\"",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(classify)?;
        tx.commit().await.map_err(classify)?;
        let mut entries = Vec::with_capacity(rows.len());
        for row in &rows {
            let tag = row.tag()?;
            let names = names
                .iter()
                .filter(|(owner, ..)| *owner == tag.id().as_uuid())
                .map(|(_, slug, kind, alias_label)| {
                    Ok(CatalogName {
                        slug: stored_slug(slug)?,
                        kind: slug_kind(kind)?,
                        alias_label: alias_label
                            .as_deref()
                            .map(|raw| stored_label(raw, "stored alias label"))
                            .transpose()?,
                    })
                })
                .collect::<Result<Vec<_>, StoreError>>()?;
            entries.push(CatalogEntry { tag, names });
        }
        Ok(CatalogListing {
            version: catalog_version_of(version)?,
            entries,
        })
    }

    async fn catalog_history(&self, limit: i64) -> Result<Vec<CatalogAuditRecord>, StoreError> {
        let rows: Vec<AuditRow> = sqlx::query_as(
            "SELECT catalog_version, operation, tag_id, slug, successor_id, parent_id, target_id,
                    changed, authority, database_role, recorded_at
               FROM tag_catalog_changes ORDER BY catalog_version DESC LIMIT $1",
        )
        .bind(limit)
        .fetch_all(self.pool())
        .await
        .map_err(classify)?;
        rows.into_iter().map(AuditRow::record).collect()
    }
}
