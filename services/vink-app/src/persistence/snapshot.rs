//! The read transaction shared by every read that runs more than one query.

use sqlx::postgres::PgPool;
use sqlx::{Postgres, Transaction};

use super::error::classify;
use crate::application::ports::StoreError;

/// One consistent, read-only snapshot, taken at the first query that follows. Everything set here,
/// and every `SET LOCAL` a caller adds, ends with the transaction, on commit and on drop.
pub(super) async fn read_snapshot(pool: &PgPool) -> Result<Transaction<'_, Postgres>, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    Ok(tx)
}

/// Authorization selectivity varies by actor. Generic prepared plans can scan/sort the
/// entire queue even when LIMIT is small; plan against this request's scope and cursor.
/// SET LOCAL is restored when the read transaction ends, including on refusal/error.
pub(super) async fn queue_snapshot(pool: &PgPool) -> Result<Transaction<'_, Postgres>, StoreError> {
    let mut tx = read_snapshot(pool).await?;
    sqlx::query("SET LOCAL plan_cache_mode = force_custom_plan")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    Ok(tx)
}
