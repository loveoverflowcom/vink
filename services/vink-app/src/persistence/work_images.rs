//! Upload reservations of private work images (WR-08, #1215) and their links to a draft (#1216).
//!
//! Lock order of every upload write: the work (`lock_work`), then the author's standing. An
//! author's uploads are therefore serial at commit, so two requests never pass the same quota
//! twice, and a suspension, a deletion or a removal is seen either wholly before or wholly after.
//!
//! A save (`save_draft`) takes the standing, then the images it links, then the draft row. Removing
//! an image (`image_reclaim`, #1217) locks that image's row before it reads the links.

use std::collections::BTreeSet;

use sqlx::{PgConnection, Postgres, Transaction};
use uuid::Uuid;

use super::PgStore;
use super::moderation_write::lock_work;
use super::postgres::{classify, integrity};
use super::principal::require_active;
use crate::application::ports::StoreError;
use crate::application::work_images::{DraftImageStore, Reservation, WorkImageStore};
use crate::domain::ids::{AssetId, PrincipalId, WorkId};
use crate::domain::work_image::{
    Admission, DeclaredImage, ImageFacts, ImageReferences, LinkedImage, Refusal, Rejection,
    Settlement, Sha256Digest, SourceMime, StoredUpload, UploadCommand, UploadLimits, UploadState,
    Usage, admit, settle,
};

/// The author's draft of an active work: the only place an upload may belong to.
macro_rules! own_draft {
    () => {
        "EXISTS (SELECT 1 FROM working_drafts d JOIN works w ON w.id = d.work_id
    WHERE d.work_id = $1 AND w.owner_id = $2
      AND NOT EXISTS (SELECT 1 FROM account_deletions a WHERE a.principal_id = w.owner_id)
      AND NOT EXISTS (SELECT 1 FROM work_publications p
                       WHERE p.work_id = w.id AND p.lifecycle <> 'active'))"
    };
}

macro_rules! upload {
    ($($tail:expr),+) => {
        concat!(
            "SELECT id, work_id, declared_mime, declared_bytes, declared_sha256, state,
    rejection, lease_expires_at > clock_timestamp() AS live, object_key, bytes, width, height,
    sha256 FROM work_images ",
            $($tail),+
        )
    };
}

#[derive(sqlx::FromRow)]
struct UploadRow {
    id: Uuid,
    work_id: Uuid,
    declared_mime: String,
    declared_bytes: i64,
    declared_sha256: Vec<u8>,
    state: String,
    rejection: Option<String>,
    live: bool,
    object_key: Uuid,
    bytes: Option<i64>,
    width: Option<i32>,
    height: Option<i32>,
    sha256: Option<Vec<u8>>,
}

pub(super) fn count(raw: i64) -> Result<u64, StoreError> {
    u64::try_from(raw).map_err(|e| integrity("work image size", e))
}

fn stored_bytes(raw: u64) -> Result<i64, StoreError> {
    i64::try_from(raw).map_err(|e| integrity("work image size", e))
}

fn side(raw: i32) -> Result<u32, StoreError> {
    u32::try_from(raw).map_err(|e| integrity("work image dimensions", e))
}

pub(super) fn digest(raw: &[u8]) -> Result<Sha256Digest, StoreError> {
    raw.try_into()
        .map(Sha256Digest)
        .map_err(|e| integrity("work image digest", e))
}

impl UploadRow {
    fn upload(&self) -> Result<StoredUpload, StoreError> {
        let state = match self.state.as_str() {
            "pending" => UploadState::Pending { live: self.live },
            // A reclaimed upload (#1217) answers its old command like a failed one.
            "failed" | "purging" | "purged" => UploadState::Failed,
            "rejected" => self
                .rejection
                .as_deref()
                .and_then(Rejection::parse)
                .map(UploadState::Rejected)
                .ok_or_else(|| integrity("work image rejection", "unknown"))?,
            "ready" => {
                let (Some(bytes), Some(width), Some(height), Some(sha256)) =
                    (self.bytes, self.width, self.height, self.sha256.as_deref())
                else {
                    return Err(integrity("work image facts", "missing"));
                };
                UploadState::Ready(ImageFacts {
                    bytes: count(bytes)?,
                    width: side(width)?,
                    height: side(height)?,
                    digest: digest(sha256)?,
                })
            }
            other => return Err(integrity("work image state", other)),
        };
        Ok(StoredUpload {
            asset: AssetId::from_uuid(self.id),
            work: WorkId::from_uuid(self.work_id),
            image: DeclaredImage {
                mime: SourceMime::parse(&self.declared_mime)
                    .ok_or_else(|| integrity("work image type", "unknown"))?,
                bytes: count(self.declared_bytes)?,
                digest: digest(&self.declared_sha256)?,
            },
            state,
        })
    }
}

/// Takes the locks and answers whether the draft is still the author's to add images to.
async fn fence(
    tx: &mut Transaction<'_, Postgres>,
    owner: PrincipalId,
    work: WorkId,
) -> Result<bool, StoreError> {
    if lock_work(tx, work).await? != Some(owner) {
        return Ok(false);
    }
    require_active(tx, owner).await?;
    sqlx::query_scalar(concat!("SELECT ", own_draft!()))
        .bind(work.as_uuid())
        .bind(owner.as_uuid())
        .fetch_one(&mut **tx)
        .await
        .map_err(classify)
}

/// What the author holds besides `except`, and how many uploads were refused within one lease.
/// Expired reservations hold nothing.
async fn usage(
    tx: &mut Transaction<'_, Postgres>,
    owner: PrincipalId,
    work: WorkId,
    except: Option<AssetId>,
    limits: &UploadLimits,
) -> Result<Usage, StoreError> {
    let (work_images, owner_bytes, owner_pending, owner_refused): (i64, i64, i64, i64) =
        sqlx::query_as(
            "SELECT count(*) FILTER (WHERE held AND work_id = $2),
                    coalesce(sum(coalesce(bytes, declared_bytes)) FILTER (WHERE held), 0)::bigint,
                    count(*) FILTER (WHERE held AND state = 'pending'),
                    count(*) FILTER (WHERE NOT held)
               FROM (SELECT *, state IN ('ready', 'pending') AS held FROM work_images
                      WHERE owner_id = $1 AND id IS DISTINCT FROM $3
                        AND (state = 'ready'
                          OR (state = 'pending' AND lease_expires_at > clock_timestamp())
                          OR (state IN ('rejected', 'failed')
                              AND settled_at > clock_timestamp() - make_interval(secs => $4)))
                    ) recent",
        )
        .bind(owner.as_uuid())
        .bind(work.as_uuid())
        .bind(except.map(|asset| asset.as_uuid()))
        .bind(limits.lease.as_seconds_f64())
        .fetch_one(&mut **tx)
        .await
        .map_err(classify)?;
    Ok(Usage {
        work_images: count(work_images)?,
        owner_bytes: count(owner_bytes)?,
        owner_pending: count(owner_pending)?,
        owner_refused: count(owner_refused)?,
    })
}

/// One link as `load_draft` reads it, in the same statement as the source.
#[derive(serde::Deserialize)]
pub(super) struct LinkedRow {
    id: Uuid,
    bytes: i64,
    width: i32,
    height: i32,
}

impl TryFrom<LinkedRow> for LinkedImage {
    type Error = StoreError;

    fn try_from(row: LinkedRow) -> Result<Self, StoreError> {
        Ok(Self {
            asset: AssetId::from_uuid(row.id),
            bytes: count(row.bytes)?,
            width: side(row.width)?,
            height: side(row.height)?,
        })
    }
}

/// The ready images of this very work among those a source names. They are locked against removal
/// until the caller's transaction ends.
pub(super) async fn usable_images(
    conn: &mut PgConnection,
    owner: PrincipalId,
    work: WorkId,
    named: &ImageReferences,
) -> Result<BTreeSet<AssetId>, StoreError> {
    let named: Vec<Uuid> = named.assets().map(|asset| asset.as_uuid()).collect();
    if named.is_empty() {
        return Ok(BTreeSet::new());
    }
    let usable: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM work_images
          WHERE work_id = $1 AND owner_id = $2 AND state = 'ready' AND id = ANY ($3)
          ORDER BY id FOR SHARE",
    )
    .bind(work.as_uuid())
    .bind(owner.as_uuid())
    .bind(named)
    .fetch_all(conn)
    .await
    .map_err(classify)?;
    Ok(usable.into_iter().map(AssetId::from_uuid).collect())
}

pub(super) async fn link_images(
    conn: &mut PgConnection,
    work: WorkId,
    images: &[Uuid],
) -> Result<(), StoreError> {
    if images.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO working_draft_images (work_id, image_id) SELECT $1, unnest($2::uuid[])
         ON CONFLICT DO NOTHING",
    )
    .bind(work.as_uuid())
    .bind(images)
    .execute(conn)
    .await
    .map_err(classify)?;
    Ok(())
}

/// Resolved in the same read snapshot as the authorized manuscript. Object keys
/// and digests never enter a wire type. No public constructor by revision id.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct RevisionImages(Vec<(LinkedImage, crate::application::work_images::ReadableImage)>);

impl std::fmt::Debug for RevisionImages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("RevisionImages")
            .field(&self.0.len())
            .finish()
    }
}

impl RevisionImages {
    pub fn links(&self) -> impl Iterator<Item = &LinkedImage> {
        self.0.iter().map(|(link, _)| link)
    }

    pub fn image(&self, asset: AssetId) -> Option<crate::application::work_images::ReadableImage> {
        self.0
            .iter()
            .find(|(link, _)| link.asset == asset)
            .map(|(_, image)| *image)
    }
}

pub(super) async fn revision_images(
    conn: &mut PgConnection,
    work: Uuid,
    revision: Uuid,
) -> Result<RevisionImages, StoreError> {
    let rows: Vec<UploadRow> = sqlx::query_as(upload!(
        "WHERE work_id = $1 AND state = 'ready' AND EXISTS (
            SELECT FROM revision_images r WHERE r.work_id = $1 AND r.revision_id = $2
            AND r.image_id = work_images.id AND r.sha256 = work_images.sha256) ORDER BY id"
    ))
    .bind(work)
    .bind(revision)
    .fetch_all(conn)
    .await
    .map_err(classify)?;
    let mut images = RevisionImages::default();
    for row in rows {
        let UploadState::Ready(facts) = row.upload()?.state else {
            return Err(integrity("revision image not ready", row.id));
        };
        images.0.push((
            LinkedImage {
                asset: AssetId::from_uuid(row.id),
                width: facts.width,
                height: facts.height,
                bytes: facts.bytes,
            },
            crate::application::work_images::ReadableImage {
                object: row.object_key,
                facts,
            },
        ));
    }
    Ok(images)
}

impl PgStore {
    /// One statement, one authorization point. Never resolve a public image
    /// through the draft, current intent or most recent approved revision.
    pub async fn reader_image(
        &self,
        work: WorkId,
        revision: crate::domain::ids::RevisionId,
        asset: AssetId,
    ) -> Result<Option<crate::application::work_images::ReadableImage>, StoreError> {
        let row: Option<UploadRow> = sqlx::query_as(upload!(
            "WHERE work_id = $1 AND id = $3 AND state = 'ready' AND EXISTS (
                SELECT FROM readable_work_publications p
                JOIN revision_images r USING (work_id, revision_id)
                WHERE p.work_id = $1 AND p.revision_id = $2
                  AND r.image_id = $3 AND r.sha256 = work_images.sha256)"
        ))
        .bind(work.as_uuid())
        .bind(revision.as_uuid())
        .bind(asset.as_uuid())
        .fetch_optional(self.pool())
        .await
        .map_err(classify)?;
        let Some(row) = row else { return Ok(None) };
        let UploadState::Ready(facts) = row.upload()?.state else {
            return Err(integrity("public image not ready", row.id));
        };
        Ok(Some(crate::application::work_images::ReadableImage {
            object: row.object_key,
            facts,
        }))
    }
}

impl DraftImageStore for PgStore {
    async fn draft_image(
        &self,
        owner: PrincipalId,
        work: WorkId,
        asset: AssetId,
    ) -> Result<Option<(Uuid, ImageFacts)>, StoreError> {
        // The author, the living draft and the link in one snapshot, like the draft itself.
        let row: Option<UploadRow> = sqlx::query_as(upload!(
            "WHERE id = $3 AND work_id = $1 AND owner_id = $2
               AND EXISTS (SELECT 1 FROM working_draft_images l
                            WHERE l.work_id = $1 AND l.image_id = work_images.id)
               AND ",
            own_draft!()
        ))
        .bind(work.as_uuid())
        .bind(owner.as_uuid())
        .bind(asset.as_uuid())
        .fetch_optional(self.pool())
        .await
        .map_err(classify)?;
        let Some(row) = row else { return Ok(None) };
        match row.upload()?.state {
            UploadState::Ready(facts) => Ok(Some((row.object_key, facts))),
            _ => Err(integrity("linked work image", "not ready")),
        }
    }
}

impl WorkImageStore for PgStore {
    async fn reserve_image(
        &self,
        owner: PrincipalId,
        work: WorkId,
        command: &UploadCommand,
        limits: &UploadLimits,
    ) -> Result<Option<Result<Reservation, Refusal>>, StoreError> {
        let mut tx = self.pool().begin().await.map_err(classify)?;
        if !fence(&mut tx, owner, work).await? {
            return Ok(None);
        }
        let existing: Option<UploadRow> = sqlx::query_as(upload!(
            "WHERE owner_id = $1 AND command_key = $2 FOR UPDATE"
        ))
        .bind(owner.as_uuid())
        .bind(command.key.as_str())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        let existing = existing.as_ref().map(UploadRow::upload).transpose()?;
        let held = usage(
            &mut tx,
            owner,
            work,
            existing.map(|upload| upload.asset),
            limits,
        )
        .await?;
        let lease = limits.lease.as_seconds_f64();
        let reservation = match admit(existing.as_ref(), work, &command.image, held, limits) {
            Admission::Refused(refusal) => return Ok(Some(Err(refusal))),
            Admission::Ready(asset, facts) => {
                return Ok(Some(Ok(Reservation {
                    asset,
                    ready: Some(facts),
                    created: false,
                })));
            }
            Admission::Renew(asset) => {
                sqlx::query(
                    "UPDATE work_images
                        SET lease_expires_at = clock_timestamp() + make_interval(secs => $2)
                      WHERE id = $1",
                )
                .bind(asset.as_uuid())
                .bind(lease)
                .execute(&mut *tx)
                .await
                .map_err(classify)?;
                Reservation {
                    asset,
                    ready: None,
                    created: false,
                }
            }
            Admission::Reserve => {
                let asset = AssetId::from_uuid(Uuid::now_v7());
                sqlx::query(
                    "INSERT INTO work_images (id, work_id, owner_id, command_key, declared_mime,
                            declared_bytes, declared_sha256, object_key, lease_expires_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8,
                             clock_timestamp() + make_interval(secs => $9))",
                )
                .bind(asset.as_uuid())
                .bind(work.as_uuid())
                .bind(owner.as_uuid())
                .bind(command.key.as_str())
                .bind(command.image.mime.as_str())
                .bind(stored_bytes(command.image.bytes)?)
                .bind(&command.image.digest.0[..])
                .bind(Uuid::now_v7())
                .bind(lease)
                .execute(&mut *tx)
                .await
                .map_err(classify)?;
                Reservation {
                    asset,
                    ready: None,
                    created: true,
                }
            }
        };
        tx.commit().await.map_err(classify)?;
        Ok(Some(Ok(reservation)))
    }

    async fn open_image(
        &self,
        owner: PrincipalId,
        work: WorkId,
        asset: AssetId,
    ) -> Result<Option<(StoredUpload, Uuid)>, StoreError> {
        let row: Option<UploadRow> = sqlx::query_as(upload!(
            "WHERE id = $3 AND work_id = $1 AND owner_id = $2 AND ",
            own_draft!()
        ))
        .bind(work.as_uuid())
        .bind(owner.as_uuid())
        .bind(asset.as_uuid())
        .fetch_optional(self.pool())
        .await
        .map_err(classify)?;
        let Some(row) = row else { return Ok(None) };
        // Refuses the bytes early. `confirm_image` decides under the lock.
        let suspended: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM principal_suspensions
                             WHERE principal_id = $1 AND lifted_at IS NULL)",
        )
        .bind(owner.as_uuid())
        .fetch_one(self.pool())
        .await
        .map_err(classify)?;
        if suspended {
            return Err(StoreError::PrincipalSuspended);
        }
        Ok(Some((row.upload()?, row.object_key)))
    }

    async fn confirm_image(
        &self,
        owner: PrincipalId,
        work: WorkId,
        asset: AssetId,
        facts: &ImageFacts,
        limits: &UploadLimits,
    ) -> Result<Option<Settlement>, StoreError> {
        let mut tx = self.pool().begin().await.map_err(classify)?;
        if !fence(&mut tx, owner, work).await? {
            return Ok(None);
        }
        let row: Option<UploadRow> = sqlx::query_as(upload!(
            "WHERE id = $1 AND work_id = $2 AND owner_id = $3 FOR UPDATE"
        ))
        .bind(asset.as_uuid())
        .bind(work.as_uuid())
        .bind(owner.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        let Some(row) = row else { return Ok(None) };
        let held = usage(&mut tx, owner, work, Some(asset), limits).await?;
        let settlement = settle(row.upload()?.state, facts, held, limits);
        if settlement == Settlement::Confirm {
            let side =
                |raw: u32| i32::try_from(raw).map_err(|e| integrity("work image dimensions", e));
            // Quota calculation or waiting to write can outlast a lease that was live at SELECT.
            let updated = sqlx::query(
                "UPDATE work_images
                    SET state = 'ready', mime = 'image/webp', bytes = $2, width = $3, height = $4,
                        sha256 = $5, settled_at = clock_timestamp()
                  WHERE id = $1 AND state = 'pending' AND lease_expires_at > clock_timestamp()",
            )
            .bind(asset.as_uuid())
            .bind(stored_bytes(facts.bytes)?)
            .bind(side(facts.width)?)
            .bind(side(facts.height)?)
            .bind(&facts.digest.0[..])
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
            if updated.rows_affected() != 1 {
                return Ok(Some(Settlement::Refused(Refusal::Closed)));
            }
            tx.commit().await.map_err(classify)?;
        }
        Ok(Some(settlement))
    }

    async fn close_image(
        &self,
        owner: PrincipalId,
        asset: AssetId,
        rejection: Option<Rejection>,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "UPDATE work_images
                SET state = CASE WHEN $3::text IS NULL THEN 'failed' ELSE 'rejected' END,
                    rejection = $3, settled_at = clock_timestamp()
              WHERE id = $1 AND owner_id = $2 AND state = 'pending'",
        )
        .bind(asset.as_uuid())
        .bind(owner.as_uuid())
        .bind(rejection.map(Rejection::as_str))
        .execute(self.pool())
        .await
        .map_err(classify)?;
        Ok(())
    }
}
