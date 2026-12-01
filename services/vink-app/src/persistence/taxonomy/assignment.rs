//! The author's tags (TAG-PR-02 #96, TAG-PR-03 #97): private draft tags with their own version,
//! the public snapshot tags of the bound publication, and the publication owner's capture seam.
//! Taxonomy V2 (#736) changes no byte here: themes in author slots stay roots (the schema refuses
//! a child from any writer), and a merged tag stays where the author has it.
//!
//! Standing fence: [`locked_standing`] (shared with discussion submissions, see
//! `persistence/principal.rs`) locks the principal row FOR UPDATE, so a suspension commits wholly
//! before the save reads its standing, or waits until the save commits. Lifting a suspension is
//! not fenced; a stale "suspended" fails closed. This fences Vink's own suspension only; it says
//! nothing about how fast Identity revokes a session.
//!
//! Draft metadata is created lazily: an absent row is version 1 with no tags. The first save (or a
//! capture) inserts it with `ON CONFLICT DO NOTHING` and then locks it, so two first saves meet on
//! the same row; a refused or conflicting save rolls the insert back.

use sqlx::postgres::PgConnection;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::super::PgStore;
use super::super::discussion::{integrity, read_snapshot};
use super::super::postgres::classify;
use super::super::principal::locked_standing;
use super::{SlotRow, TagRow, catalog_rows, facet_name, ids_of, tags_from_slots};
use crate::application::ports::{
    PublicTagFacts, PublicTagStore, StoreError, StoredWorkTags, WorkTagStore,
};
use crate::domain::ids::{PrincipalId, RevisionId, WorkId};
use crate::domain::principal::Standing;
use crate::domain::taxonomy::{
    MetadataSnapshot, MetadataVersion, TagChange, TagFacet, TagOutcome, TagStatus, TagWrite,
    WorkTagFacts, WorkTags, decide_tag_change,
};

/// Columns for `unnest`: the form in slot 0, then themes from slot 1 in order.
fn slot_columns(tags: &WorkTags) -> (Vec<i16>, Vec<Uuid>, Vec<&'static str>) {
    let mut slots = Vec::new();
    let mut ids = Vec::new();
    let mut facets = Vec::new();
    if let Some(form) = tags.form() {
        slots.push(0);
        ids.push(form.as_uuid());
        facets.push(facet_name(TagFacet::Form));
    }
    for (slot, theme) in (1..).zip(tags.themes()) {
        slots.push(slot);
        ids.push(theme.as_uuid());
        facets.push(facet_name(TagFacet::Theme));
    }
    (slots, ids, facets)
}

async fn draft_slots(conn: &mut PgConnection, work_id: WorkId) -> Result<Vec<SlotRow>, StoreError> {
    sqlx::query_as(
        "SELECT slot, tag_id, facet FROM work_draft_tags WHERE work_id = $1 ORDER BY slot",
    )
    .bind(work_id.as_uuid())
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)
}

fn metadata_version(raw: i64, work_id: WorkId) -> Result<MetadataVersion, StoreError> {
    MetadataVersion::new(raw).ok_or_else(|| integrity("stored metadata version", work_id))
}

/// Materializes the initial draft metadata row (version 1, no tags) if absent. Semantically a
/// no-op: an absent row already means exactly that. It lets the caller lock a real row.
async fn ensure_draft_metadata(conn: &mut PgConnection, work_id: WorkId) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO work_draft_metadata (work_id) VALUES ($1) ON CONFLICT (work_id) DO NOTHING",
    )
    .bind(work_id.as_uuid())
    .execute(&mut *conn)
    .await
    .map_err(classify)?;
    Ok(())
}

/// The owner's facts, read after the owner check so another owner's metadata is never read.
async fn owner_facts(
    tx: &mut Transaction<'_, Postgres>,
    actor: PrincipalId,
    standing: Standing,
    work_id: WorkId,
    change: &TagChange,
) -> Result<WorkTagFacts, StoreError> {
    let selection = change.selection();
    let selected: Vec<Uuid> = selection
        .form()
        .into_iter()
        .chain(selection.themes().iter().copied())
        .map(|id| id.as_uuid())
        .collect();
    // FOR SHARE: a concurrent retirement (or any catalog change of these rows) commits before
    // this read, which then returns the new row, or waits until this save commits.
    let rows: Vec<TagRow> = if selected.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(concat!(
            "SELECT ",
            tag_columns!(),
            " FROM tags WHERE id = ANY($1::uuid[]) ORDER BY id FOR SHARE"
        ))
        .bind(&selected)
        .fetch_all(&mut **tx)
        .await
        .map_err(classify)?
    };
    let catalog = rows
        .iter()
        .map(TagRow::facts)
        .collect::<Result<Vec<_>, _>>()?;
    ensure_draft_metadata(tx, work_id).await?;
    let version: i64 =
        sqlx::query_scalar("SELECT version FROM work_draft_metadata WHERE work_id = $1 FOR UPDATE")
            .bind(work_id.as_uuid())
            .fetch_one(&mut **tx)
            .await
            .map_err(classify)?;
    let slots = draft_slots(tx, work_id).await?;
    Ok(WorkTagFacts {
        owner: actor,
        standing,
        version: metadata_version(version, work_id)?,
        current: tags_from_slots(&slots, work_id.as_uuid())?,
        catalog,
    })
}

/// Writes an accepted save: the version step (conditional on the version decided from) and, when
/// the tags changed, the slots as a whole. Nothing else.
async fn write_tags(
    tx: &mut Transaction<'_, Postgres>,
    work_id: WorkId,
    expected: MetadataVersion,
    write: &TagWrite,
) -> Result<(), StoreError> {
    let stepped = sqlx::query(
        "UPDATE work_draft_metadata SET version = $3, updated_at = now()
          WHERE work_id = $1 AND version = $2",
    )
    .bind(work_id.as_uuid())
    .bind(expected.get())
    .bind(write.version().get())
    .execute(&mut **tx)
    .await
    .map_err(classify)?
    .rows_affected();
    if stepped != 1 {
        return Err(integrity("draft metadata moved under its lock", work_id));
    }
    if !write.changed() {
        return Ok(());
    }
    sqlx::query("DELETE FROM work_draft_tags WHERE work_id = $1")
        .bind(work_id.as_uuid())
        .execute(&mut **tx)
        .await
        .map_err(classify)?;
    let (slots, ids, facets) = slot_columns(write.tags());
    if !slots.is_empty() {
        sqlx::query(
            "INSERT INTO work_draft_tags (work_id, slot, tag_id, facet)
             SELECT $1, s, t, f FROM unnest($2::smallint[], $3::uuid[], $4::text[]) AS x (s, t, f)",
        )
        .bind(work_id.as_uuid())
        .bind(&slots)
        .bind(&ids)
        .bind(&facets)
        .execute(&mut **tx)
        .await
        .map_err(classify)?;
    }
    Ok(())
}

impl WorkTagStore for PgStore {
    async fn work_tags(
        &self,
        owner: PrincipalId,
        work_id: WorkId,
    ) -> Result<Option<StoredWorkTags>, StoreError> {
        // One read-only snapshot: the version, the slots and their catalog rows agree.
        let mut tx = read_snapshot(self.pool()).await?;
        let row: Option<(Uuid, Option<i64>)> = sqlx::query_as(
            "SELECT w.owner_id, m.version FROM works w
               LEFT JOIN work_draft_metadata m ON m.work_id = w.id
              WHERE w.id = $1
                AND NOT EXISTS (SELECT 1 FROM account_deletions a WHERE a.principal_id = w.owner_id)
                AND NOT EXISTS (SELECT 1 FROM work_publications p
                                 WHERE p.work_id = w.id AND p.lifecycle <> 'active')",
        )
        .bind(work_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        let stored_version = match row {
            Some((found, version)) if found == owner.as_uuid() => version,
            // Missing or another owner's: indistinguishable, and nothing else is read.
            _ => {
                tx.commit().await.map_err(classify)?;
                return Ok(None);
            }
        };
        let slots = draft_slots(&mut tx, work_id).await?;
        let tags = tags_from_slots(&slots, work_id.as_uuid())?;
        // The assigned rows and, in the same snapshot, the successor hints of retired ones and
        // the merge targets of merged ones (the hint a merged tag answers with).
        let mut catalog = catalog_rows(&mut tx, &ids_of(&tags)).await?;
        let successors: Vec<Uuid> = catalog
            .iter()
            .filter_map(|tag| match tag.status() {
                TagStatus::Retired {
                    successor: Some(id),
                }
                | TagStatus::Merged { into: id }
                    if !tags.contains(id) =>
                {
                    Some(id.as_uuid())
                }
                _ => None,
            })
            .collect();
        let mut successors = catalog_rows(&mut tx, &successors).await?;
        successors.retain(|row| !catalog.iter().any(|known| known.id() == row.id()));
        catalog.extend(successors);
        tx.commit().await.map_err(classify)?;
        let version = match stored_version {
            None => MetadataVersion::FIRST,
            Some(raw) => metadata_version(raw, work_id)?,
        };
        Ok(Some(StoredWorkTags {
            version,
            tags,
            catalog,
        }))
    }

    async fn save_work_tags(
        &self,
        actor: PrincipalId,
        work_id: WorkId,
        change: &TagChange,
    ) -> Result<TagOutcome, StoreError> {
        let mut tx = self.pool().begin().await.map_err(classify)?;
        let standing = locked_standing(&mut tx, actor).await?;
        // FOR SHARE: the owner cannot change while the save holds the row (no operation moves a
        // work today; this keeps the check honest if one is added).
        let owner: Option<Uuid> =
            sqlx::query_scalar(
                "SELECT owner_id FROM works WHERE id = $1
                  AND NOT EXISTS (SELECT 1 FROM work_publications p
                                   WHERE p.work_id = works.id AND p.lifecycle <> 'active') FOR SHARE",
            )
                .bind(work_id.as_uuid())
                .fetch_optional(&mut *tx)
                .await
                .map_err(classify)?;
        let facts = match owner {
            Some(owner) if owner == actor.as_uuid() => {
                Some(owner_facts(&mut tx, actor, standing, work_id, change).await?)
            }
            // A missing work and another owner's work are the same refusal; neither is read.
            _ => None,
        };
        let outcome = decide_tag_change(actor, change, facts.as_ref());
        if let TagOutcome::Accepted(write) = &outcome {
            write_tags(&mut tx, work_id, change.expected(), write).await?;
            tx.commit().await.map_err(classify)?;
        } else {
            tx.rollback().await.map_err(classify)?;
        }
        Ok(outcome)
    }
}

impl PublicTagStore for PgStore {
    async fn public_work_tags(
        &self,
        work_id: WorkId,
    ) -> Result<Option<PublicTagFacts>, StoreError> {
        // One read-only snapshot taken at the first statement: the pointer, its bound snapshot,
        // the slots and the catalog rows belong to ONE publication state. A withdrawal or
        // republish committed before that statement is seen; one committed later is not, and a
        // read already in progress finishes with the state it started with.
        let mut tx = read_snapshot(self.pool()).await?;
        let row: Option<(Uuid, Option<Uuid>, Option<String>)> = sqlx::query_as(
            "SELECT p.revision_id, p.metadata_snapshot_id, s.digest
               FROM readable_work_publications p
               LEFT JOIN work_metadata_snapshots s
                      ON s.work_id = p.work_id AND s.id = p.metadata_snapshot_id
              WHERE p.work_id = $1",
        )
        .bind(work_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        let Some((revision_id, bound, digest)) = row else {
            tx.commit().await.map_err(classify)?;
            return Ok(None);
        };
        let (snapshot, catalog) = match (bound, digest) {
            (None, _) => (None, Vec::new()),
            (Some(snapshot_id), Some(digest)) => {
                let slots: Vec<SlotRow> = sqlx::query_as(
                    "SELECT slot, tag_id, facet FROM work_metadata_snapshot_tags
                      WHERE snapshot_id = $1 ORDER BY slot",
                )
                .bind(snapshot_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(classify)?;
                let tags = tags_from_slots(&slots, snapshot_id)?;
                let catalog = catalog_rows(&mut tx, &ids_of(&tags)).await?;
                let snapshot = MetadataSnapshot::restore(tags, &digest)
                    .ok_or_else(|| integrity("metadata snapshot digest", snapshot_id))?;
                (Some(snapshot), catalog)
            }
            (Some(snapshot_id), None) => {
                return Err(integrity("bound metadata snapshot is missing", snapshot_id));
            }
        };
        tx.commit().await.map_err(classify)?;
        Ok(Some(PublicTagFacts {
            revision_id: RevisionId::from_uuid(revision_id),
            snapshot,
            catalog,
        }))
    }
}

/// What [`capture_metadata_snapshot`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotCapture {
    /// A new, unbound snapshot row and its slots, written in the caller's transaction.
    Captured {
        id: Uuid,
        snapshot: MetadataSnapshot,
    },
    /// The draft metadata is no longer at the expected version; nothing was written.
    Conflict { current: MetadataVersion },
}

/// Publication-owner seam, not a product command: no route or use case calls it yet, because no
/// publish/moderation workflow exists (PUB-01..03). The publication transaction calls it on its
/// own connection, after rechecking author intent, authority and the content revision, and
/// before moving the pointer. It materializes and locks the draft metadata row FOR SHARE (a
/// concurrent tag save waits until the publication transaction ends), checks the version the
/// author confirmed, and inserts an immutable snapshot of exactly those tags; the database
/// verifies its digest at the caller's commit. It never binds, publishes or checks ownership.
/// Binding is the caller's pointer UPDATE: `revision_id` and `metadata_snapshot_id` in one row.
pub async fn capture_metadata_snapshot(
    conn: &mut PgConnection,
    work_id: WorkId,
    expected: MetadataVersion,
) -> Result<SnapshotCapture, StoreError> {
    ensure_draft_metadata(conn, work_id).await?;
    let raw: i64 =
        sqlx::query_scalar("SELECT version FROM work_draft_metadata WHERE work_id = $1 FOR SHARE")
            .bind(work_id.as_uuid())
            .fetch_one(&mut *conn)
            .await
            .map_err(classify)?;
    let current = metadata_version(raw, work_id)?;
    if current != expected {
        return Ok(SnapshotCapture::Conflict { current });
    }
    let slots = draft_slots(conn, work_id).await?;
    let snapshot = MetadataSnapshot::capture(tags_from_slots(&slots, work_id.as_uuid())?);
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO work_metadata_snapshots (id, work_id, metadata_version, digest)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(id)
    .bind(work_id.as_uuid())
    .bind(current.get())
    .bind(snapshot.digest().as_str())
    .execute(&mut *conn)
    .await
    .map_err(classify)?;
    let (slots, ids, facets) = slot_columns(snapshot.tags());
    if !slots.is_empty() {
        sqlx::query(
            "INSERT INTO work_metadata_snapshot_tags (snapshot_id, slot, tag_id, facet)
             SELECT $1, s, t, f FROM unnest($2::smallint[], $3::uuid[], $4::text[]) AS x (s, t, f)",
        )
        .bind(id)
        .bind(&slots)
        .bind(&ids)
        .bind(&facets)
        .execute(&mut *conn)
        .await
        .map_err(classify)?;
    }
    Ok(SnapshotCapture::Captured { id, snapshot })
}
