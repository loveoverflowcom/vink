//! Reconciliation of private images with the store (WR-08, #1217): what each row still protects,
//! and the durable steps of a removal. Rules live in [`crate::domain::image_reclaim`]; the Worker
//! owns the loop and the store.
//!
//! The rows are their own work list. A pass walks the primary key in bounded pages, and a removal
//! commits `purging` before anything is deleted, so an interrupted one is found again without a
//! separate queue or lease.
//!
//! Lock contract: whoever makes an image used (a save or a captured revision) holds
//! that image's row at least `FOR SHARE` until its reference is committed. [`claim`] takes the row
//! `FOR UPDATE` first and reads the references afterwards, in a new snapshot. It locks nothing
//! else and never waits, so it cannot deadlock with or delay an author.

use sqlx::types::Json;
use sqlx::{PgConnection, PgPool};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::postgres::{classify, integrity};
use super::work_images::{count, digest};
use crate::application::ports::StoreError;
use crate::domain::document::{Document, DocumentData};
use crate::domain::ids::{AssetId, WorkId};
use crate::domain::image_reclaim::{ImageRecord, ImageUse, RowState, Verdict, decide};
use crate::domain::work_image::{ImageReferences, UploadLimits};

/// The facts of the rows a subquery selects, in one snapshot.
macro_rules! records {
    ($rows:literal) => {
        concat!(
            "SELECT i.id, i.work_id, i.object_key, i.state, i.bytes, i.sha256, i.lease_expires_at,
                    i.settled_at, i.reclaimed_at, d.updated_at AS draft_saved,
                    EXISTS (SELECT 1 FROM revision_images r WHERE r.image_id = i.id) OR
                    EXISTS (SELECT 1 FROM working_draft_images l
                             WHERE l.work_id = i.work_id AND l.image_id = i.id) AS linked,
                    EXISTS (SELECT 1 FROM work_publications p
                             WHERE p.work_id = i.work_id AND p.lifecycle <> 'active') AS work_ended,
                    EXISTS (SELECT 1 FROM account_deletions a
                             WHERE a.principal_id = i.owner_id AND a.purged) AS account_erased
               FROM (SELECT * FROM work_images ",
            $rows,
            ") i LEFT JOIN working_drafts d ON d.work_id = i.work_id ORDER BY i.id"
        )
    };
}

/// One bounded page of the walk. The bound is on rows read, not on rows that need work.
pub const PAGE_SQL: &str = records!("WHERE id > $1 ORDER BY id LIMIT $2");

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    work_id: Uuid,
    object_key: Uuid,
    state: String,
    bytes: Option<i64>,
    sha256: Option<Vec<u8>>,
    lease_expires_at: OffsetDateTime,
    settled_at: Option<OffsetDateTime>,
    reclaimed_at: Option<OffsetDateTime>,
    draft_saved: Option<OffsetDateTime>,
    linked: bool,
    work_ended: bool,
    account_erased: bool,
}

impl Row {
    fn state(&self) -> Result<RowState, StoreError> {
        let since = |at: Option<OffsetDateTime>| at.ok_or_else(|| integrity("image time", "none"));
        Ok(match self.state.as_str() {
            "pending" => RowState::Pending {
                lease_until: self.lease_expires_at,
            },
            "ready" => RowState::Ready {
                since: since(self.settled_at)?,
            },
            "rejected" => RowState::Rejected {
                since: since(self.settled_at)?,
            },
            "failed" => RowState::Failed {
                since: since(self.settled_at)?,
            },
            "purging" => RowState::Purging,
            "purged" => RowState::Purged {
                since: since(self.reclaimed_at)?,
            },
            other => return Err(integrity("work image state", other)),
        })
    }

    async fn record(self, conn: &mut PgConnection) -> Result<ImageRecord, StoreError> {
        let state = self.state()?;
        let asset = AssetId::from_uuid(self.id);
        let used = if self.linked {
            ImageUse::Linked
        } else if matches!(state, RowState::Ready { .. })
            && !self.work_ended
            && !self.account_erased
            && named(conn, WorkId::from_uuid(self.work_id), asset).await?
        {
            ImageUse::Named
        } else {
            ImageUse::None
        };
        let stored = match (self.bytes, self.sha256.as_deref()) {
            (Some(bytes), Some(sha256)) => Some((count(bytes)?, digest(sha256)?)),
            _ => None,
        };
        Ok(ImageRecord {
            asset,
            object: self.object_key,
            state,
            stored,
            used,
            draft_saved: self.draft_saved,
            work_ended: self.work_ended,
            account_erased: self.account_erased,
        })
    }
}

/// Whether the saved draft or any captured revision names the image without linking it. Legacy revisions
/// without a manifest still require a conservative source check.
///
/// PostgreSQL only narrows the texts down: an image node needs `![`, and its destination spells the
/// ID out unless an entity (`&`) or an escape (`\`) hides part of it. The parser decides. A text
/// that no longer parses protects every image of its work.
async fn named(conn: &mut PgConnection, work: WorkId, asset: AssetId) -> Result<bool, StoreError> {
    let texts: Vec<Option<Uuid>> = sqlx::query_scalar(
        r"SELECT revision FROM (
              SELECT NULL::uuid AS revision, document->>'source' AS source
                FROM working_drafts WHERE work_id = $1
              UNION ALL
              SELECT id, document->>'source' FROM revisions r WHERE work_id = $1
                AND NOT EXISTS (SELECT FROM revision_images i WHERE i.revision_id = r.id)) texts
           WHERE strpos(source, '![') > 0 AND (strpos(source, $2) > 0 OR source ~ '[&\\]')",
    )
    .bind(work.as_uuid())
    .bind(asset.as_uuid().to_string())
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;
    // One text in memory at a time: a work can have many long revisions.
    for revision in texts {
        let text: Option<Json<DocumentData>> = match revision {
            None => sqlx::query_scalar("SELECT document FROM working_drafts WHERE work_id = $1")
                .bind(work.as_uuid()),
            Some(revision) => {
                sqlx::query_scalar("SELECT document FROM revisions WHERE id = $1").bind(revision)
            }
        }
        .fetch_optional(&mut *conn)
        .await
        .map_err(classify)?
        .flatten();
        let Some(Json(text)) = text else { continue };
        let named = Document::parse(text).map_or(true, |document| {
            ImageReferences::of(&document)
                .assets()
                .any(|named| named == asset)
        });
        if named {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The database's clock: the reference of every wait.
pub async fn clock(pool: &PgPool) -> Result<OffsetDateTime, StoreError> {
    sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(pool)
        .await
        .map_err(classify)
}

/// The next `limit` rows after `after`, by ID. Fewer rows than `limit` end the walk.
pub async fn page(
    pool: &PgPool,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<ImageRecord>, StoreError> {
    let mut conn = pool.acquire().await.map_err(classify)?;
    let rows: Vec<Row> = sqlx::query_as(PAGE_SQL)
        .bind(after.unwrap_or_default())
        .bind(limit)
        .fetch_all(&mut *conn)
        .await
        .map_err(classify)?;
    let mut records = Vec::with_capacity(rows.len());
    for row in rows {
        records.push(row.record(&mut conn).await?);
    }
    Ok(records)
}

/// The images among `assets` that are still ready. A missing object only matters for these: another
/// worker may have removed the image after the page was read.
pub async fn still_ready(pool: &PgPool, assets: &[Uuid]) -> Result<Vec<Uuid>, StoreError> {
    sqlx::query_scalar("SELECT id FROM work_images WHERE id = ANY ($1) AND state = 'ready'")
        .bind(assets)
        .fetch_all(pool)
        .await
        .map_err(classify)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    /// The image can no longer be linked, read or counted. Its object may now be deleted.
    Taken,
    /// Something changed since the row was listed: it is kept, or another worker took it.
    Kept,
}

/// Decides again under the image's lock and commits the removal before any byte is deleted.
pub async fn claim(
    pool: &PgPool,
    asset: AssetId,
    now: OffsetDateTime,
    temporary: Option<Duration>,
) -> Result<Claim, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    // An author who holds the row is about to use the image; the next pass looks again.
    let locked: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM work_images WHERE id = $1 FOR UPDATE SKIP LOCKED")
            .bind(asset.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?;
    if locked.is_none() {
        return Ok(Claim::Kept);
    }
    let row: Row = sqlx::query_as(records!("WHERE id = $1"))
        .bind(asset.as_uuid())
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    let record = row.record(&mut tx).await?;
    if !matches!(decide(&record, now, temporary), Verdict::Remove(_)) {
        return Ok(Claim::Kept);
    }
    sqlx::query(
        "UPDATE work_images
            SET state = 'purging', reclaimed_at = $2, settled_at = coalesce(settled_at, $2),
                mime = NULL, bytes = NULL, width = NULL, height = NULL, sha256 = NULL
          WHERE id = $1",
    )
    .bind(asset.as_uuid())
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    Ok(Claim::Taken)
}

/// Records that the object of a claimed image is gone. `false` when another worker already did.
pub async fn finish(
    pool: &PgPool,
    asset: AssetId,
    now: OffsetDateTime,
) -> Result<bool, StoreError> {
    let done = sqlx::query(
        "UPDATE work_images SET state = 'purged', reclaimed_at = $2
          WHERE id = $1 AND state = 'purging'",
    )
    .bind(asset.as_uuid())
    .bind(now)
    .execute(pool)
    .await
    .map_err(classify)?;
    Ok(done.rows_affected() == 1)
}

/// Deletes the receipt of a command that left no image. Both states are final.
pub async fn forget(pool: &PgPool, asset: AssetId) -> Result<bool, StoreError> {
    let done =
        sqlx::query("DELETE FROM work_images WHERE id = $1 AND state IN ('rejected', 'purged')")
            .bind(asset.as_uuid())
            .execute(pool)
            .await
            .map_err(classify)?;
    Ok(done.rows_affected() == 1)
}

/// What images hold now, by the same rule as the quota. Totals only: no author, work or image.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct Holdings {
    pub ready_images: u64,
    pub ready_bytes: u64,
    pub reserved_images: u64,
    pub reserved_bytes: u64,
    /// Authors who hold at least nine tenths of their bytes.
    pub authors_near_quota: u64,
}

pub async fn holdings(pool: &PgPool, limits: &UploadLimits) -> Result<Holdings, StoreError> {
    let near = i64::try_from(limits.owner_bytes / 10 * 9).unwrap_or(i64::MAX);
    let row: (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT coalesce(sum(ready), 0)::bigint, coalesce(sum(ready_bytes), 0)::bigint,
                coalesce(sum(reserved), 0)::bigint, coalesce(sum(reserved_bytes), 0)::bigint,
                count(*) FILTER (WHERE ready_bytes + reserved_bytes >= $1)
           FROM (SELECT count(*) FILTER (WHERE state = 'ready') AS ready,
                        coalesce(sum(bytes), 0) AS ready_bytes,
                        count(*) FILTER (WHERE state = 'pending') AS reserved,
                        coalesce(sum(declared_bytes) FILTER (WHERE state = 'pending'), 0)
                            AS reserved_bytes
                   FROM work_images
                  WHERE state = 'ready'
                     OR (state = 'pending' AND lease_expires_at > clock_timestamp())
                  GROUP BY owner_id) authors",
    )
    .bind(near)
    .fetch_one(pool)
    .await
    .map_err(classify)?;
    Ok(Holdings {
        ready_images: count(row.0)?,
        ready_bytes: count(row.1)?,
        reserved_images: count(row.2)?,
        reserved_bytes: count(row.3)?,
        authors_near_quota: count(row.4)?,
    })
}

/// The objects among `objects` that no row names. A row is written before its first byte and
/// deleted after its last, so these come from another history of the database.
pub async fn unknown_objects(pool: &PgPool, objects: &[Uuid]) -> Result<Vec<Uuid>, StoreError> {
    sqlx::query_scalar(
        "SELECT object FROM unnest($1::uuid[]) object
          WHERE NOT EXISTS (SELECT 1 FROM work_images WHERE object_key = object)",
    )
    .bind(objects)
    .fetch_all(pool)
    .await
    .map_err(classify)
}
