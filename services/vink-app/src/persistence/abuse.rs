//! Sign-in rate-limit counters (D-05): one atomic upsert per request. The window is fixed and
//! derived from the database clock, so every App process agrees on it; the row lock of the
//! upsert serialises concurrent requests of one network, so the count is exact.

use sqlx::Row;

use super::PgStore;
use super::postgres::classify;
use crate::application::ports::{RateLimitStore, StoreError, WindowCount};

impl RateLimitStore for PgStore {
    async fn count_request(
        &self,
        bucket: &str,
        network_key: &[u8; 32],
        window_seconds: i64,
    ) -> Result<WindowCount, StoreError> {
        let mut conn = self.pool().acquire().await.map_err(classify)?;
        count(&mut conn, bucket, network_key, window_seconds).await
    }

    async fn prune_rate_limits(&self) -> Result<u64, StoreError> {
        Ok(sqlx::query(
            "DELETE FROM auth_rate_limits
              WHERE window_start + make_interval(secs => window_seconds) < now() - interval '1 day'",
        )
        .execute(self.pool())
        .await
        .map_err(classify)?
        .rows_affected())
    }
}

pub(super) async fn count(
    conn: &mut sqlx::PgConnection,
    bucket: &str,
    network_key: &[u8; 32],
    window_seconds: i64,
) -> Result<WindowCount, StoreError> {
    let row = sqlx::query(
            "WITH w AS (
                 SELECT to_timestamp(floor(extract(epoch FROM clock_timestamp()) / $3) * $3) AS start)
             INSERT INTO auth_rate_limits (bucket, network_key, window_start, window_seconds, hits)
             SELECT $1, $2, w.start, $3, 1 FROM w
             ON CONFLICT (bucket, network_key, window_start)
             DO UPDATE SET hits = auth_rate_limits.hits + 1
             RETURNING hits::bigint AS hits,
                       ceil(extract(epoch FROM window_start + make_interval(secs => $3) - clock_timestamp()))::bigint
                           AS seconds_left",
        )
        .bind(bucket)
        .bind(network_key.as_slice())
        .bind(window_seconds as i32)
        .fetch_one(conn)
        .await
        .map_err(classify)?;
    Ok(WindowCount {
        hits: row.try_get("hits").map_err(classify)?,
        seconds_left: row.try_get("seconds_left").map_err(classify)?,
    })
}

/// Reserve the same actor budget for a public withdrawal through either UI entrance.
/// The write and reservation commit together. Refusals do not consume another slot.
pub(super) async fn post_review_limit(
    conn: &mut sqlx::PgConnection,
    actor: crate::domain::ids::PrincipalId,
) -> Result<crate::domain::abuse::Admission, StoreError> {
    use crate::domain::abuse::{RateLimit, decide};
    use sha2::{Digest, Sha256};
    const LIMIT: RateLimit = RateLimit {
        bucket: "moderation.post_review",
        limit: 30,
        window_seconds: 60,
    };
    let key = Sha256::digest(actor.as_uuid().as_bytes()).into();
    let count = count(conn, LIMIT.bucket, &key, LIMIT.window_seconds).await?;
    Ok(decide(&LIMIT, count.hits, count.seconds_left))
}
