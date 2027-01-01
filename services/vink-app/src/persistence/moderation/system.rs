use crate::persistence::error::classify;
use sqlx::{PgPool, query_as, query_scalar};
use time::OffsetDateTime;
use uuid::Uuid;

use super::admin_read_snapshot;
use crate::application::moderation::ModerationActionError;
use crate::domain::ids::PrincipalId;
use crate::domain::moderation::automation::Automation;
use crate::domain::moderation::system_audit::{AuditPosition, AuditQuery};
use crate::persistence::moderation_write::load_automation;
use crate::persistence::people::{self, People};

#[derive(sqlx::FromRow)]
pub struct AuditRecord {
    pub occurred_at: OffsetDateTime,
    source_order: i16,
    id: Uuid,
    position_version: i64,
    pub actor_id: Option<Uuid>,
    /// As the source row recorded it; `None` when it does not.
    pub actor_role: Option<String>,
    pub action_kind: String,
    pub target_type: String,
    pub target_id: Option<Uuid>,
    pub related_id: Option<Uuid>,
    pub result: Option<String>,
    /// Seat holder, appointee or group member.
    pub person_id: Option<Uuid>,
}

impl AuditRecord {
    pub fn position(&self) -> AuditPosition {
        AuditPosition {
            at: self.occurred_at,
            source_order: self.source_order,
            id: self.id,
            version: self.position_version,
        }
    }
}

pub async fn audit(
    pool: &PgPool,
    reader: PrincipalId,
    page: &AuditQuery<'_>,
) -> Result<(Vec<AuditRecord>, People), ModerationActionError> {
    let mut tx = admin_read_snapshot(pool, reader).await?;
    // Filter selectivity varies by actor and action. Plan against the supplied filters.
    sqlx::query("SET LOCAL plan_cache_mode = force_custom_plan")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    let rows: Vec<AuditRecord> = query_as(include_str!("system_audit.sql"))
        .bind(page.actor)
        .bind(page.action_kind)
        .bind(page.target_type)
        .bind(page.from)
        .bind(page.until)
        .bind(page.after.map(|after| after.at))
        .bind(page.after.map(|after| after.source_order))
        .bind(page.after.map(|after| after.id))
        .bind(page.after.map(|after| after.version))
        .bind((page.limit + 1) as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(classify)?;
    let named = rows.iter().flat_map(|row| [row.actor_id, row.person_id]);
    let people = people::load(&mut tx, named).await?;
    tx.commit().await.map_err(classify)?;
    Ok((rows, people))
}

pub async fn status(
    pool: &PgPool,
    reader: PrincipalId,
) -> Result<(Automation, i64), ModerationActionError> {
    let mut tx = admin_read_snapshot(pool, reader).await?;
    let automation = load_automation(&mut tx).await?;
    let dead = query_scalar(
        "SELECT (SELECT count(*) FROM discussion_deliveries WHERE state = 'dead')
              + (SELECT count(*) FROM notification_deliveries WHERE state = 'dead')",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    Ok((automation, dead))
}
