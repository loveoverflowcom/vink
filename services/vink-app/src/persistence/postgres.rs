use sqlx::postgres::PgPool;
use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

use super::principal::require_active;
use super::work_images::{LinkedRow, link_images, usable_images};
use crate::application::ports::{DraftStore, SaveOutcome, StoreError};
use crate::domain::document::{
    Document, DocumentData, DocumentFormat, Label, Title, TitledDocument,
};
use crate::domain::draft::{DraftChange, DraftVersion, WorkingDraft};
use crate::domain::ids::{PrincipalId, WorkId};
use crate::domain::moderation::automation::EvaluatorReadiness;
use crate::domain::work_image::{ImageReferences, LinkedImage, link};

#[derive(Debug, Clone)]
pub struct PgStore {
    pool: PgPool,
    pub(crate) image_review: bool,
    pub(crate) evaluator: EvaluatorReadiness,
}

impl PgStore {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            image_review: false,
            evaluator: EvaluatorReadiness::Mock536,
        }
    }

    /// The App has a store for image review. Public reads also require the readable pointer.
    pub fn with_image_review(mut self, enabled: bool) -> Self {
        self.image_review = enabled;
        self
    }

    pub fn with_evaluator(mut self, evaluator: EvaluatorReadiness) -> Self {
        self.evaluator = evaluator;
        self
    }

    pub fn evaluator(&self) -> EvaluatorReadiness {
        self.evaluator
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

/// Connection-level failures are retryable unavailability; anything else is an integrity error.
/// sqlx error text carries no bound parameters, so manuscript text never reaches the log.
pub(crate) fn classify(error: sqlx::Error) -> StoreError {
    let classified = classify_inner(error);
    match &classified {
        StoreError::Unavailable(detail) => tracing::warn!(%detail, "postgres unavailable"),
        StoreError::Integrity(detail) => tracing::error!(%detail, "postgres integrity error"),
        StoreError::UnknownPrincipal => tracing::info!("principal has no Vink record"),
        StoreError::BotRoleForbidden => tracing::info!("moderation role refused for a bot account"),
        StoreError::PrincipalSuspended => {}
    }
    classified
}

fn classify_inner(error: sqlx::Error) -> StoreError {
    // A resolved principal without a Vink record, caught by the FK of the row it would own.
    if let sqlx::Error::Database(db) = &error
        && matches!(
            db.constraint(),
            Some(
                "works_owner_id_fkey"
                    | "comments_author_id_fkey"
                    | "discussion_command_receipts_actor_id_fkey"
                    | "comment_moderation_decisions_moderator_id_fkey"
                    | "discussion_moderator_grants_principal_id_fkey"
                    | "work_endorsements_actor_id_fkey"
                    | "comment_endorsements_actor_id_fkey"
                    | "endorsement_receipts_actor_id_fkey"
                    | "work_publication_command_receipts_actor_id_fkey"
                    | "principal_suspensions_principal_id_fkey"
            )
        )
    {
        return StoreError::UnknownPrincipal;
    }
    // Every writer that gives a moderation role checks the principal exists first, so these keys
    // fail only for an account of the other kind.
    if let sqlx::Error::Database(db) = &error
        && matches!(
            db.constraint(),
            Some(
                "moderation_admin_seats_member_fkey"
                    | "moderation_grants_member_fkey"
                    | "moderation_group_members_member_fkey"
            )
        )
    {
        return StoreError::BotRoleForbidden;
    }
    if vink_store_postgres::is_unavailable(&error) {
        StoreError::Unavailable(error.to_string())
    } else {
        StoreError::Integrity(error.to_string())
    }
}

pub(crate) fn integrity(what: &str, detail: impl std::fmt::Display) -> StoreError {
    StoreError::Integrity(format!("{what}: {detail}"))
}

pub(super) fn title(raw: &str) -> Result<Title, StoreError> {
    Title::parse(raw).map_err(|e| integrity("stored title", e))
}

/// A stored label (#1106); `None` stays unknown (a row saved before labels were stored).
pub(super) fn label(raw: Option<&str>) -> Result<Option<Label>, StoreError> {
    raw.map(|raw| Label::parse_stored(raw).map_err(|e| integrity("stored label", e)))
        .transpose()
}

/// The one stored-content reader: canonical document shape plus the title its format authorizes
/// (a Markdown title column must equal the leading-H1 projection of the stored source, or the r2
/// first-H1 projection it was written with).
pub(super) fn content(
    Json(data): Json<DocumentData>,
    stored_title: &str,
) -> Result<TitledDocument, StoreError> {
    let document = Document::parse(data).map_err(|e| integrity("stored document", e))?;
    TitledDocument::from_stored(document, stored_title).map_err(|e| integrity("stored title", e))
}

/// A served publication's public excerpt as list decoration: a stored document that cannot be
/// read loses only its excerpt, never the row that carries it (the Reader reports the problem).
pub(super) fn decorative_excerpt(raw: Json<DocumentData>, stored_title: &str) -> Option<String> {
    content(raw, stored_title)
        .ok()
        .and_then(|published| crate::domain::document::public_excerpt(&published))
}

pub(super) fn editable_content(
    raw: Json<DocumentData>,
    title: &str,
) -> Result<TitledDocument, StoreError> {
    content(raw, title)?
        .into_markdown()
        .map_err(|e| integrity("legacy draft conversion", e))
}

fn version(raw: i64) -> Result<DraftVersion, StoreError> {
    DraftVersion::new(raw).ok_or_else(|| integrity("stored draft version", raw))
}

#[derive(sqlx::FromRow)]
struct DraftRow {
    work_id: Uuid,
    version: i64,
    title: String,
    document: Json<DocumentData>,
    updated_at: OffsetDateTime,
    images: Json<Vec<LinkedRow>>,
}

impl TryFrom<DraftRow> for WorkingDraft {
    type Error = StoreError;

    fn try_from(row: DraftRow) -> Result<Self, StoreError> {
        Ok(Self {
            work_id: WorkId::from_uuid(row.work_id),
            version: version(row.version)?,
            content: editable_content(row.document, &row.title)?,
            updated_at: row.updated_at,
            images: row
                .images
                .0
                .into_iter()
                .map(LinkedImage::try_from)
                .collect::<Result<_, _>>()?,
        })
    }
}

impl DraftStore for PgStore {
    async fn search_drafts(
        &self,
        owner: PrincipalId,
        search: &crate::domain::draft_query::DraftSearch,
    ) -> Result<Vec<crate::domain::draft::DraftSummary>, StoreError> {
        super::drafts::search(&self.pool, owner, search).await
    }

    async fn create_draft(
        &self,
        owner: PrincipalId,
        work_id: WorkId,
        content: &TitledDocument,
    ) -> Result<Option<WorkingDraft>, StoreError> {
        let mut tx = self.pool.begin().await.map_err(classify)?;
        // Standing fence first: nothing else is locked and `works.owner_id` references the actor.
        require_active(&mut tx, owner).await?;
        let inserted = sqlx::query(
            "INSERT INTO works (id, owner_id) VALUES ($1, $2) ON CONFLICT (id) DO NOTHING",
        )
        .bind(work_id.as_uuid())
        .bind(owner.as_uuid())
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
        if inserted.rows_affected() == 0 {
            // A lost POST may already have committed. Never overwrite or revive that work.
            tx.rollback().await.map_err(classify)?;
            return Ok(self.load_draft(owner, work_id).await?.filter(|draft| {
                draft.version == DraftVersion::FIRST && draft.content == *content
            }));
        }
        let row: DraftRow = sqlx::query_as(
            "INSERT INTO working_drafts (work_id, version, title, label, document)
             VALUES ($1, $2, $4, $5, $3)
             RETURNING work_id, version, title, document, updated_at, '[]'::json AS images",
        )
        .bind(work_id.as_uuid())
        .bind(DraftVersion::FIRST.get())
        .bind(Json(content.document().to_data()))
        .bind(content.title().as_str())
        .bind(content.label().as_str())
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
        tx.commit().await.map_err(classify)?;
        row.try_into().map(Some)
    }

    async fn load_draft(
        &self,
        owner: PrincipalId,
        work_id: WorkId,
    ) -> Result<Option<WorkingDraft>, StoreError> {
        let row: Option<DraftRow> = sqlx::query_as(
            "SELECT d.work_id, d.version, d.title, d.document, d.updated_at,
                    (SELECT coalesce(json_agg(json_build_object('id', i.id, 'bytes', i.bytes,
                                'width', i.width, 'height', i.height) ORDER BY i.id), '[]')
                       FROM working_draft_images l JOIN work_images i ON i.id = l.image_id
                      WHERE l.work_id = d.work_id) AS images
               FROM working_drafts d
               JOIN works w ON w.id = d.work_id
              WHERE d.work_id = $1 AND w.owner_id = $2
                AND NOT EXISTS (SELECT 1 FROM account_deletions a WHERE a.principal_id = w.owner_id)
                AND NOT EXISTS (SELECT 1 FROM work_publications p
                                 WHERE p.work_id = w.id AND p.lifecycle <> 'active')",
        )
        .bind(work_id.as_uuid())
        .bind(owner.as_uuid())
        .fetch_optional(&self.pool)
        .await
        .map_err(classify)?;
        row.map(WorkingDraft::try_from).transpose()
    }

    async fn save_draft(
        &self,
        owner: PrincipalId,
        work_id: WorkId,
        change: &DraftChange,
    ) -> Result<SaveOutcome, StoreError> {
        // Standing fence, then owner and version in the UPDATE predicate, so the check and the
        // write are one atomic statement; a concurrent save that commits first makes this one
        // match no row. Title, label and document of one version are written together (#1106).
        if change.content().format() != DocumentFormat::Markdown {
            return Err(integrity("draft write", "Markdown required"));
        }
        let label = change.content().label();
        let named = ImageReferences::of(change.content().document());
        let mut tx = self.pool.begin().await.map_err(classify)?;
        require_active(&mut tx, owner).await?;
        // Images before the draft row: whoever removes an image holds it while reading its links.
        let usable = usable_images(&mut tx, owner, work_id, &named).await?;
        // A direct PUT must not bypass a failed legacy projection, and an image reference the
        // stored source already had is judged differently from a new one. Lock only a matching
        // version that needs either. The UPDATE below still fences version, owner and lifecycle.
        let replaced: Option<(String, Json<DocumentData>)> = sqlx::query_as(
            "SELECT d.title, d.document FROM working_drafts d
              JOIN works w ON w.id = d.work_id
             WHERE d.work_id = $1 AND w.owner_id = $2 AND d.version = $3
               AND (d.document->>'format' = 'default' OR $4)
               AND NOT EXISTS (SELECT 1 FROM work_publications p
                                WHERE p.work_id = w.id AND p.lifecycle <> 'active')
               FOR UPDATE OF d",
        )
        .bind(work_id.as_uuid())
        .bind(owner.as_uuid())
        .bind(change.expected_version().get())
        .bind(!named.is_empty())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        // Judged against nothing, a source that names images is not written at all.
        let judged = named.is_empty() || replaced.is_some();
        let mut links = Vec::new();
        if let Some((title, document)) = replaced {
            let replaced = editable_content(document, &title)?;
            match link(&named, &usable, || ImageReferences::of(replaced.document())) {
                Ok(assets) => links.extend(assets),
                Err(images) => return Ok(SaveOutcome::UnusableImages(images)),
            }
        }
        let linked: Vec<Uuid> = links.iter().map(|asset| asset.as_uuid()).collect();
        // The new source and the links it no longer has change in one statement, so a draft
        // without images costs nothing more than before.
        let saved: Option<(i64, OffsetDateTime)> = sqlx::query_as(
            "WITH saved AS (
                UPDATE working_drafts d
                   SET title = $4, label = $6, document = $5, version = d.version + 1,
                       updated_at = now()
                  FROM works w
                 WHERE w.id = d.work_id AND d.work_id = $1 AND w.owner_id = $2 AND d.version = $3
                   AND $8 AND NOT EXISTS (SELECT 1 FROM work_publications p
                                    WHERE p.work_id = w.id AND p.lifecycle <> 'active')
             RETURNING d.work_id, d.version, d.updated_at
             ), unlinked AS (
                DELETE FROM working_draft_images l USING saved
                 WHERE l.work_id = saved.work_id AND l.image_id <> ALL ($7)
             )
             SELECT version, updated_at FROM saved",
        )
        .bind(work_id.as_uuid())
        .bind(owner.as_uuid())
        .bind(change.expected_version().get())
        .bind(change.content().title().as_str())
        .bind(Json(change.content().document().to_data()))
        .bind(label.as_str())
        .bind(&linked)
        .bind(judged)
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        if let Some((raw_version, updated_at)) = saved {
            link_images(&mut tx, work_id, &linked).await?;
            tx.commit().await.map_err(classify)?;
            return Ok(SaveOutcome::Saved {
                version: version(raw_version)?,
                updated_at,
                images: links,
            });
        }
        // Nothing was written. Classify only for the owner, so other owners' drafts stay hidden.
        let current: Option<i64> = sqlx::query_scalar(
            "SELECT d.version FROM working_drafts d JOIN works w ON w.id = d.work_id
              WHERE d.work_id = $1 AND w.owner_id = $2
                AND NOT EXISTS (SELECT 1 FROM account_deletions a WHERE a.principal_id = w.owner_id)
                AND NOT EXISTS (SELECT 1 FROM work_publications p
                                 WHERE p.work_id = w.id AND p.lifecycle <> 'active')",
        )
        .bind(work_id.as_uuid())
        .bind(owner.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        Ok(match current {
            Some(raw) => SaveOutcome::Conflict {
                current: version(raw)?,
            },
            None => SaveOutcome::NotFound,
        })
    }
}
