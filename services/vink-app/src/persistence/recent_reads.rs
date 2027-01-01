use super::{
    PgStore,
    error::classify,
    postgres::{decorative_excerpt, parse_account_kind},
    saved_works::{command_access, require_live_owner},
    snapshot::read_snapshot,
};
use crate::{
    application::{
        ports::StoreError,
        profile::AuthorAttribution,
        recent_reads::{RecentRead, RecentReadsStore, RecordError},
    },
    domain::{
        document::DocumentData,
        ids::{PrincipalId, WorkId},
        saved_work::{SavedWorkAccess, SavedWorkKey},
    },
};
use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
struct Row {
    work_id: Uuid,
    title: String,
    document: Json<DocumentData>,
    display_name: String,
    handle: Option<String>,
    avatar_id: Option<String>,
    account_kind: Option<String>,
    opened_at: OffsetDateTime,
}

impl RecentReadsStore for PgStore {
    async fn recent(&self, actor: PrincipalId) -> Result<Vec<RecentRead>, StoreError> {
        let mut tx = read_snapshot(self.pool()).await?;
        require_live_owner(&mut tx, actor).await?;
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT h.work_id, r.title, r.document, a.display_name, a.handle, a.avatar_id, a.account_kind, h.opened_at
             FROM recent_reads h
             JOIN saved_work_targets t ON t.work_id = h.work_id AND t.kind = 'readable'
             JOIN readable_work_publications p ON p.work_id = t.work_id AND p.revision_id = t.revision_id
             JOIN revisions r ON r.work_id = t.work_id AND r.id = t.revision_id
             JOIN public_author_attribution a ON a.id = t.owner_id
             WHERE h.principal_id = $1 ORDER BY h.position DESC LIMIT 16")
            .bind(actor.as_uuid()).fetch_all(&mut *tx).await.map_err(classify)?;
        tx.commit().await.map_err(classify)?;
        rows.into_iter()
            .map(|row| {
                Ok(RecentRead {
                    work: WorkId::from_uuid(row.work_id),
                    excerpt: decorative_excerpt(row.document, &row.title),
                    title: row.title,
                    author: AuthorAttribution::project_with_avatar_and_kind(
                        row.display_name,
                        row.handle,
                        false,
                        row.avatar_id.as_deref(),
                        parse_account_kind(row.account_kind)?,
                    ),
                    opened_at: row.opened_at,
                })
            })
            .collect()
    }

    async fn record(
        &self,
        actor: PrincipalId,
        work: WorkId,
        event: Uuid,
        issued: OffsetDateTime,
    ) -> Result<(), RecordError> {
        let mut tx = self.pool().begin().await.map_err(classify)?;
        // Same publication and live-owner locks as Save, including the cross-device
        // principal fence. Acquire before checking receipts, assigning position or pruning.
        let access = command_access(
            &mut tx,
            SavedWorkKey {
                principal: actor,
                work,
            },
            true,
        )
        .await?;
        if !matches!(access, SavedWorkAccess::Public { .. }) {
            return Err(RecordError::NotReadable);
        }
        let owner = actor.as_uuid();
        let now: OffsetDateTime = sqlx::query_scalar("SELECT clock_timestamp()")
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
        let window = time::Duration::minutes(5);
        if issued < now - window || issued > now + window {
            return Err(RecordError::InvalidEvent);
        }
        sqlx::query("DELETE FROM recent_read_receipts WHERE principal_id=$1 AND expires_at < $2")
            .bind(owner)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
        let fresh = sqlx::query(
            "INSERT INTO recent_read_receipts(principal_id,event_id,expires_at)
            VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
        )
        .bind(owner)
        .bind(event)
        .bind(issued + window)
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
        if fresh.rows_affected() == 1 {
            sqlx::query(
                "INSERT INTO recent_reads(principal_id, work_id) VALUES ($1,$2)
                ON CONFLICT (principal_id, work_id) DO UPDATE
                SET position=DEFAULT, opened_at=EXCLUDED.opened_at",
            )
            .bind(owner)
            .bind(work.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
            sqlx::query("DELETE FROM recent_reads WHERE principal_id=$1 AND work_id IN (
                SELECT work_id FROM recent_reads WHERE principal_id=$1 ORDER BY position DESC OFFSET 16)")
                .bind(owner).execute(&mut *tx).await.map_err(classify)?;
        }
        tx.commit().await.map_err(classify)?;
        Ok(())
    }
}
