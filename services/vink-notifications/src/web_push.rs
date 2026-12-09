//! PostgreSQL Web Push obligations. The inbox retains its existing receipt and rollup contract.

use sqlx::{Postgres, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

pub mod bindings;
mod protocol;
pub mod queue;
pub mod runtime;
mod transport;

use crate::envelope::{Event, EventType, Target};
use crate::rollup::RECEIPT_HORIZON;

const FRESHNESS: Duration = Duration::seconds(300);

/// Identity and activation time provisioned outside the Notifications database.
pub struct Epoch {
    environment: String,
    id: Uuid,
    activated_at: OffsetDateTime,
}

impl Epoch {
    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub fn environment(&self) -> &str {
        &self.environment
    }

    pub fn new(environment: String, id: Uuid, activated_at: OffsetDateTime) -> Option<Self> {
        let mut bytes = environment.bytes();
        if environment.len() > 32
            || !bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
            || !bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            || id.is_nil()
        {
            return None;
        }
        Some(Self {
            environment,
            id,
            activated_at,
        })
    }
}

/// An ingest transaction only takes the shared epoch fences for fresh, allowed signals.
pub(crate) async fn admit<'a>(
    tx: &mut Transaction<'_, Postgres>,
    epoch: Option<&'a Epoch>,
    event: &Event,
    now: OffsetDateTime,
) -> Result<Option<&'a Epoch>, sqlx::Error> {
    let Some(epoch) = epoch else { return Ok(None) };
    if !matches!(
        event.event_type,
        EventType::CommentRootApproved
            | EventType::CommentReplyApproved
            | EventType::WorkModerationDecided
            | EventType::CommentModerationAdverse
    ) || event.occurred_at <= epoch.activated_at
        || event.occurred_at > now
        || event.occurred_at + FRESHNESS <= now
    {
        return Ok(None);
    }

    Ok(active_epoch(tx, epoch).await?.then_some(epoch))
}

async fn active_epoch(
    tx: &mut Transaction<'_, Postgres>,
    epoch: &Epoch,
) -> Result<bool, sqlx::Error> {
    let (recovering, recovery_epoch) = sqlx::query_as::<_, (bool, i64)>(
        "SELECT recovering, epoch FROM recovery_state WHERE singleton FOR SHARE",
    )
    .fetch_one(&mut **tx)
    .await?;
    if recovering {
        return Ok(false);
    }
    let active = sqlx::query_scalar::<_, bool>(
        "SELECT true FROM web_push_epoch
         WHERE environment = $1 AND epoch = $2 AND activated_at = $3 AND recovery_epoch = $4 FOR SHARE",
    )
    .bind(&epoch.environment)
    .bind(epoch.id)
    .bind(epoch.activated_at)
    .bind(recovery_epoch)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(active.is_some())
}

/// Called only where a particular recipient actually received a new inbox signal.
/// Both uniqueness claims participate in the receipt and rollup transaction.
pub(crate) async fn record_signal(
    tx: &mut Transaction<'_, Postgres>,
    epoch: Option<&Epoch>,
    event: &Event,
    recipient: Uuid,
    group_id: Uuid,
    signal_version: i64,
) -> Result<(), sqlx::Error> {
    let Some(epoch) = epoch else { return Ok(()) };

    if let Target::WorkModerationDecision {
        work,
        revision,
        decision_version,
    } = event.target
    {
        let inserted = sqlx::query(
            "INSERT INTO web_push_decisions
                 (environment, recipient, work_id, revision_id, decision_version, expires_at)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT DO NOTHING",
        )
        .bind(&epoch.environment)
        .bind(recipient)
        .bind(work)
        .bind(revision)
        .bind(decision_version)
        .bind(event.occurred_at + RECEIPT_HORIZON)
        .execute(&mut **tx)
        .await?
        .rows_affected();
        if inserted == 0 {
            return Ok(());
        }
    }

    sqlx::query(
        "INSERT INTO web_push_intents
             (id, environment, epoch, recipient, group_id, signal_version, event_type, target, semantic,
              source_order, publication_epoch, occurred_at, expires_at)
         SELECT $1, $2, $3, $4, group_id, $6, $7, $8, $9, $10, $11, $12, LEAST(expires_at, $13)
         FROM notification_groups WHERE group_id = $5",
    )
    .bind(Uuid::now_v7())
    .bind(&epoch.environment)
    .bind(epoch.id)
    .bind(recipient)
    .bind(group_id)
    .bind(signal_version)
    .bind(event.event_type.code())
    .bind(&event.target_json)
    .bind(event.semantic.code())
    .bind(event.source_order)
    .bind(event.stamp.map(|stamp| stamp.epoch))
    .bind(event.occurred_at)
    .bind(event.occurred_at + FRESHNESS)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
