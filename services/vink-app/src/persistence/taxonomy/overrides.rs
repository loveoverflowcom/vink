//! Admin overrides of one exact public revision (Taxonomy V2 Q09/Q10/Q17/Q18, #736): one
//! transaction per command, audited in that transaction, and the operator's read of a revision.
//!
//! Lock order: `publications` → `work_publications` → `works` (FOR SHARE; the prefix of the
//! publication and moderation writers, which take the same rows FOR UPDATE) → `tag_catalog`
//! (FOR SHARE; a catalog change takes it FOR UPDATE first) → override head (FOR UPDATE). So a
//! pointer move, a withdrawal, a deletion or a catalog change commits wholly before the command
//! reads, or waits until it commits; the command never waits on a lock while holding one those
//! writers take later. The readable pointer, the catalog (merge chains) and the version are read
//! under those locks and decided by `decide_override`; a stale or no-longer-readable command
//! writes nothing. The schema refuses override rows written without a version step and a history
//! row that describes the result.

use std::collections::HashMap;

use sqlx::postgres::PgConnection;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::super::PgStore;
use super::super::discussion::{integrity, read_snapshot};
use super::super::postgres::classify;
use super::resolution_nodes;
use crate::application::classification::{ClassificationAuthority, OverrideReason};
use crate::application::ports::{
    ClassificationStore, OverrideAuditRecord, OverrideStoreOutcome, RevisionOverrides, StoreError,
    StoredOverride,
};
use crate::domain::ids::{RevisionId, TagId, WorkId};
use crate::domain::taxonomy::{
    CatalogTree, EnrichmentGeneration, Override, OverrideAction, OverrideCommand, OverrideKind,
    OverrideOutcome, OverrideVersion, OverrideWrite, RevisionClassification, decide_override,
};

fn action_name(action: OverrideAction) -> &'static str {
    match action {
        OverrideAction::Add => "add",
        OverrideAction::Exclude => "exclude",
    }
}

fn action(raw: &str) -> Result<OverrideAction, StoreError> {
    match raw {
        "add" => Ok(OverrideAction::Add),
        "exclude" => Ok(OverrideAction::Exclude),
        other => Err(integrity("stored override action", other)),
    }
}

fn kind_name(kind: OverrideKind) -> &'static str {
    match kind {
        OverrideKind::Add => "add",
        OverrideKind::Exclude => "exclude",
        OverrideKind::Clear => "clear",
    }
}

fn kind(raw: &str) -> Result<OverrideKind, StoreError> {
    match raw {
        "add" => Ok(OverrideKind::Add),
        "exclude" => Ok(OverrideKind::Exclude),
        "clear" => Ok(OverrideKind::Clear),
        other => Err(integrity("stored override kind", other)),
    }
}

fn version(raw: i64, revision: Uuid) -> Result<OverrideVersion, StoreError> {
    OverrideVersion::new(raw).ok_or_else(|| integrity("stored override version", revision))
}

/// The effective overrides of `revision` (identity order), on the caller's connection.
async fn stored_overrides(
    conn: &mut PgConnection,
    revision: Uuid,
) -> Result<Vec<(Uuid, String, i64)>, StoreError> {
    sqlx::query_as(
        "SELECT tag_id, action, version FROM revision_tag_overrides
          WHERE revision_id = $1 ORDER BY tag_id",
    )
    .bind(revision)
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)
}

/// The effective overrides of each of `revisions` (identity order), on the caller's snapshot:
/// what a public read of exactly those revisions projects (#737). A revision without rows has no
/// entry. Stored rows hold no merge resolution; the projection resolves them.
pub(in crate::persistence) async fn public_overrides(
    conn: &mut PgConnection,
    revisions: &[Uuid],
) -> Result<HashMap<Uuid, Vec<Override>>, StoreError> {
    let mut by_revision: HashMap<Uuid, Vec<Override>> = HashMap::new();
    if revisions.is_empty() {
        return Ok(by_revision);
    }
    let rows: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT revision_id, tag_id, action FROM revision_tag_overrides
          WHERE revision_id = ANY($1::uuid[]) ORDER BY revision_id, tag_id",
    )
    .bind(revisions)
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;
    for (revision, tag, raw) in rows {
        by_revision.entry(revision).or_default().push(Override {
            tag: TagId::from_uuid(tag),
            action: action(&raw)?,
        });
    }
    Ok(by_revision)
}

/// Whether `revision` is the readable publication of `work` now (the public read's view).
async fn readable(
    conn: &mut PgConnection,
    work: WorkId,
    revision: RevisionId,
) -> Result<bool, StoreError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM readable_work_publications
                         WHERE work_id = $1 AND revision_id = $2)",
    )
    .bind(work.as_uuid())
    .bind(revision.as_uuid())
    .fetch_one(&mut *conn)
    .await
    .map_err(classify)
}

pub(super) async fn lock_publication_prefix(
    tx: &mut Transaction<'_, Postgres>,
    work: WorkId,
) -> Result<(), StoreError> {
    for statement in [
        "SELECT 1 FROM publications WHERE work_id = $1 FOR SHARE",
        "SELECT 1 FROM work_publications WHERE work_id = $1 FOR SHARE",
        "SELECT 1 FROM works WHERE id = $1 FOR SHARE",
    ] {
        let _: Option<i32> = sqlx::query_scalar(statement)
            .bind(work.as_uuid())
            .fetch_optional(&mut **tx)
            .await
            .map_err(classify)?;
    }
    Ok(())
}

async fn write_override(
    tx: &mut Transaction<'_, Postgres>,
    work: WorkId,
    command: &OverrideCommand,
    before: &[Override],
    write: &OverrideWrite,
    authority: ClassificationAuthority,
    reason: &OverrideReason,
) -> Result<(), StoreError> {
    let revision = command.revision.as_uuid();
    let stepped = sqlx::query(
        "UPDATE revision_tag_override_heads SET version = $3, updated_at = now()
          WHERE revision_id = $1 AND version = $2",
    )
    .bind(revision)
    .bind(command.expected.get())
    .bind(write.version().get())
    .execute(&mut **tx)
    .await
    .map_err(classify)?
    .rows_affected();
    if stepped != 1 {
        return Err(integrity("override version moved under its lock", revision));
    }
    if write.changed() {
        // Only the rows the decision replaced: overrides outside the group keep their version.
        let removed: Vec<Uuid> = before
            .iter()
            .filter(|o| !write.overrides().contains(o))
            .map(|o| o.tag.as_uuid())
            .collect();
        let added: Vec<&Override> = write
            .overrides()
            .iter()
            .filter(|o| !before.contains(o))
            .collect();
        if !removed.is_empty() {
            sqlx::query(
                "DELETE FROM revision_tag_overrides
                  WHERE revision_id = $1 AND tag_id = ANY($2::uuid[])",
            )
            .bind(revision)
            .bind(&removed)
            .execute(&mut **tx)
            .await
            .map_err(classify)?;
        }
        if !added.is_empty() {
            let tags: Vec<Uuid> = added.iter().map(|o| o.tag.as_uuid()).collect();
            let actions: Vec<&str> = added.iter().map(|o| action_name(o.action)).collect();
            sqlx::query(
                "INSERT INTO revision_tag_overrides (revision_id, tag_id, action, version)
                 SELECT $1, t, a, $4 FROM unnest($2::uuid[], $3::text[]) AS x (t, a)",
            )
            .bind(revision)
            .bind(&tags)
            .bind(&actions)
            .bind(write.version().get())
            .execute(&mut **tx)
            .await
            .map_err(classify)?;
        }
    }
    sqlx::query(
        "INSERT INTO revision_tag_override_changes
                (revision_id, version, work_id, kind, tag_id, group_id, changed, authority, reason)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(revision)
    .bind(write.version().get())
    .bind(work.as_uuid())
    .bind(kind_name(command.kind))
    .bind(command.tag.as_uuid())
    .bind(write.group().as_uuid())
    .bind(write.changed())
    .bind(authority.audit_name())
    .bind(reason.as_str())
    .execute(&mut **tx)
    .await
    .map_err(classify)?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct HistoryRow {
    version: i64,
    kind: String,
    tag_id: Uuid,
    group_id: Uuid,
    changed: bool,
    authority: String,
    database_role: String,
    reason: Option<String>,
    recorded_at: OffsetDateTime,
}

impl HistoryRow {
    fn record(self, revision: Uuid) -> Result<OverrideAuditRecord, StoreError> {
        let authority = match self.authority.as_str() {
            "operator" => ClassificationAuthority::operator().audit_name(),
            "taxonomy_fixture" => "taxonomy_fixture",
            other => return Err(integrity("stored override authority", other)),
        };
        Ok(OverrideAuditRecord {
            version: version(self.version, revision)?,
            kind: kind(&self.kind)?,
            tag: TagId::from_uuid(self.tag_id),
            group: TagId::from_uuid(self.group_id),
            changed: self.changed,
            authority,
            database_role: self.database_role,
            reason: self.reason,
            recorded_at: self.recorded_at,
        })
    }
}

impl ClassificationStore for PgStore {
    async fn override_revision_tag(
        &self,
        authority: ClassificationAuthority,
        work: WorkId,
        command: &OverrideCommand,
        reason: &OverrideReason,
    ) -> Result<OverrideStoreOutcome, StoreError> {
        let revision = command.revision.as_uuid();
        let mut tx = self.pool().begin().await.map_err(classify)?;
        lock_publication_prefix(&mut tx, work).await?;
        if let Some(actor) = authority.scratch_actor() {
            super::super::principal::require_active(&mut tx, actor).await?;
        }
        if let Some(actor) = authority.scratch_actor() {
            let granted:Option<Uuid> = sqlx::query_scalar("SELECT id FROM taxonomy_fixture_grants WHERE work_id=$1 AND revision_id=$2 AND principal_id=$3 AND database_name=current_database() AND recovery_binding=taxonomy_scratch_binding() FOR SHARE")
                .bind(work.as_uuid()).bind(revision).bind(actor.as_uuid()).fetch_optional(&mut *tx).await.map_err(classify)?;
            if granted.is_none() {
                return Ok(OverrideStoreOutcome::Decided(OverrideOutcome::Refused(
                    crate::domain::taxonomy::OverrideRefusal::NotAuthorized,
                )));
            }
        }
        // Read under the prefix locks: no pointer move, withdrawal or deletion can commit
        // between this check and the commit below.
        if !readable(&mut tx, work, command.revision).await? {
            tx.rollback().await.map_err(classify)?;
            return Ok(OverrideStoreOutcome::NotReadable);
        }
        let _: i64 = sqlx::query_scalar("SELECT version FROM tag_catalog FOR SHARE")
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
        sqlx::query(
            "INSERT INTO revision_tag_override_heads (revision_id, work_id) VALUES ($1, $2)
             ON CONFLICT (revision_id) DO NOTHING",
        )
        .bind(revision)
        .bind(work.as_uuid())
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
        let raw: i64 = sqlx::query_scalar(
            "SELECT version FROM revision_tag_override_heads WHERE revision_id = $1 FOR UPDATE",
        )
        .bind(revision)
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
        let stored = stored_overrides(&mut tx, revision).await?;
        let overrides = stored
            .iter()
            .map(|(tag, raw_action, _)| {
                Ok(Override {
                    tag: TagId::from_uuid(*tag),
                    action: action(raw_action)?,
                })
            })
            .collect::<Result<Vec<_>, StoreError>>()?;
        let mut ids: Vec<Uuid> = overrides.iter().map(|o| o.tag.as_uuid()).collect();
        ids.push(command.tag.as_uuid());
        let tree = CatalogTree::restore(resolution_nodes(&mut tx, &ids).await?)
            .map_err(|error| integrity("stored catalog tree", error))?;
        // Override decisions use only the override version and rows, independently of shadow.
        let state = RevisionClassification::restore(
            command.revision,
            EnrichmentGeneration::FIRST,
            Vec::new(),
            None,
            overrides.clone(),
            version(raw, revision)?,
        )
        .ok_or_else(|| integrity("stored overrides", revision))?;
        let outcome = decide_override(true, &state, command, &tree);
        if let OverrideOutcome::Accepted(write) = &outcome {
            write_override(&mut tx, work, command, &overrides, write, authority, reason).await?;
            tx.commit().await.map_err(classify)?;
        } else {
            tx.rollback().await.map_err(classify)?;
        }
        Ok(OverrideStoreOutcome::Decided(outcome))
    }

    async fn revision_overrides(
        &self,
        work: WorkId,
        revision: RevisionId,
    ) -> Result<Option<RevisionOverrides>, StoreError> {
        let mut tx = read_snapshot(self.pool()).await?;
        let known: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM revisions WHERE work_id = $1 AND id = $2)",
        )
        .bind(work.as_uuid())
        .bind(revision.as_uuid())
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
        if !known {
            tx.commit().await.map_err(classify)?;
            return Ok(None);
        }
        let is_readable = readable(&mut tx, work, revision).await?;
        let raw: Option<i64> = sqlx::query_scalar(
            "SELECT version FROM revision_tag_override_heads WHERE revision_id = $1",
        )
        .bind(revision.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        let stored = stored_overrides(&mut tx, revision.as_uuid()).await?;
        let ids: Vec<Uuid> = stored.iter().map(|(tag, ..)| *tag).collect();
        let tree = CatalogTree::restore(resolution_nodes(&mut tx, &ids).await?)
            .map_err(|error| integrity("stored catalog tree", error))?;
        let history: Vec<HistoryRow> = sqlx::query_as(
            "SELECT version, kind, tag_id, group_id, changed, authority, database_role, reason,
                    recorded_at
               FROM revision_tag_override_changes WHERE revision_id = $1 ORDER BY version",
        )
        .bind(revision.as_uuid())
        .fetch_all(&mut *tx)
        .await
        .map_err(classify)?;
        tx.commit().await.map_err(classify)?;
        let overrides = stored
            .into_iter()
            .map(|(tag, raw_action, set)| {
                let tag = TagId::from_uuid(tag);
                Ok(StoredOverride {
                    tag,
                    action: action(&raw_action)?,
                    version: version(set, revision.as_uuid())?,
                    group: tree.resolve(tag).id(),
                })
            })
            .collect::<Result<Vec<_>, StoreError>>()?;
        Ok(Some(RevisionOverrides {
            readable: is_readable,
            version: match raw {
                None => OverrideVersion::FIRST,
                Some(raw) => version(raw, revision.as_uuid())?,
            },
            overrides,
            history: history
                .into_iter()
                .map(|row| row.record(revision.as_uuid()))
                .collect::<Result<_, _>>()?,
        }))
    }
}

/// Erases the effective overrides of a work that became terminal (author or account deletion),
/// and the operator reasons of its history, in the retirement's transaction. The head (version)
/// and the minimal history (identities, actions, versions, authority) stay, so an old command
/// cannot apply again and the audit keeps its shape. The schema allows both only for a terminal
/// work.
pub(in crate::persistence) async fn erase_work_overrides(
    conn: &mut PgConnection,
    work: WorkId,
) -> Result<(), StoreError> {
    for statement in [
        "DELETE FROM taxonomy_fixture_grants WHERE work_id = $1",
        "DELETE FROM taxonomy_publication_events WHERE work_id = $1",
        "DELETE FROM revision_tag_overrides WHERE revision_id IN
           (SELECT revision_id FROM revision_tag_override_heads WHERE work_id = $1)",
        "UPDATE revision_tag_override_changes SET reason = NULL
          WHERE work_id = $1 AND reason IS NOT NULL",
    ] {
        sqlx::query(statement)
            .bind(work.as_uuid())
            .execute(&mut *conn)
            .await
            .map_err(classify)?;
    }
    Ok(())
}
