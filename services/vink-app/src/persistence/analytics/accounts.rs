//! ANL-M-10. The worker requests a refresh. Only App has the Identity socket.
//! A later request supersedes an earlier one. Never hold a connection across RPC.
use super::*;
use std::collections::BTreeMap;

const SOURCE: &str = "identity_accounts";

fn failed(error: sqlx::Error) -> Failure {
    Failure::of(&error)
}

pub async fn request(pool: &PgPool, bounds: Bounds) -> Result<(), Failure> {
    let mut tx = begin(pool, bounds).await?;
    sqlx::query(
        "UPDATE analytics_source_state SET attempted_at = now(), disabled_at = NULL,
                lease_holder = NULL, lease_until = NULL
          WHERE source = $1 RETURNING source",
    )
    .bind(SOURCE)
    .fetch_one(&mut *tx)
    .await
    .map_err(failed)?;
    // Retention also applies while Identity is down.
    sqlx::query("DELETE FROM analytics_account_days WHERE day < (now() AT TIME ZONE 'Asia/Ho_Chi_Minh')::date - 89")
        .execute(&mut *tx).await.map_err(failed)?;
    tx.commit().await.map_err(failed)
}

pub struct Claim {
    holder: Uuid,
    at: OffsetDateTime,
}

impl Claim {
    pub fn range(&self) -> DayRange {
        DayRange::new(period::oldest_retained(self.at), period::day_of(self.at)).expect("90 days")
    }

    /// Replace the complete window under the same fence as the watermark. An RPC
    /// failure invalidates the displayed count even if an older snapshot exists.
    pub async fn finish(self, pool: &PgPool, counts: Option<Vec<i64>>) -> Result<(), Failure> {
        let mut tx = begin(pool, Bounds::default()).await?;
        let current = sqlx::query_scalar::<_, bool>(
            "SELECT true FROM analytics_source_state WHERE source=$1 AND lease_holder=$2
                AND lease_until > now() AND disabled_at IS NULL FOR UPDATE",
        )
        .bind(SOURCE)
        .bind(self.holder)
        .fetch_optional(&mut *tx)
        .await
        .map_err(failed)?;
        if current.is_none() {
            return Ok(());
        }
        let range = self.range();
        let valid = counts
            .filter(|rows| rows.len() == range.days() as usize && rows.iter().all(|n| *n >= 0));
        if let Some(counts) = &valid {
            sqlx::query("DELETE FROM analytics_account_days")
                .execute(&mut *tx)
                .await
                .map_err(failed)?;
            sqlx::query("INSERT INTO analytics_account_days(day, registrations)
                         SELECT $1::date + (i-1)::int, n FROM unnest($2::bigint[]) WITH ORDINALITY AS d(n,i)")
                .bind(range.first()).bind(counts).execute(&mut *tx).await.map_err(failed)?;
        }
        sqlx::query(
            "UPDATE analytics_source_state SET lease_holder=NULL, lease_until=NULL,
                    watermark=CASE WHEN $2 THEN $3 ELSE watermark END,
                    coverage_from=CASE WHEN $2 THEN $4 ELSE coverage_from END,
                    failure=CASE WHEN $2 THEN NULL ELSE 'identity' END,
                    failed_at=CASE WHEN $2 THEN NULL ELSE $3 END WHERE source=$1",
        )
        .bind(SOURCE)
        .bind(valid.is_some())
        .bind(self.at)
        .bind(period::day_start(range.first()))
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
        tx.commit().await.map_err(failed)
    }
}

pub async fn claim(pool: &PgPool) -> Result<Option<Claim>, Failure> {
    let mut tx = begin(pool, Bounds::default()).await?;
    let holder = Uuid::new_v4();
    let at = sqlx::query_scalar(
        "UPDATE analytics_source_state SET lease_holder=$2, lease_until=now()+$3
          WHERE source=$1 AND disabled_at IS NULL AND attempted_at IS NOT NULL
            AND (watermark IS NULL OR attempted_at > watermark)
            AND (failed_at IS NULL OR attempted_at > failed_at)
            AND (lease_until IS NULL OR lease_until <= now())
          RETURNING now()",
    )
    .bind(SOURCE)
    .bind(holder)
    .bind(LEASE)
    .fetch_optional(&mut *tx)
    .await
    .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    Ok(at.map(|at| Claim { holder, at }))
}

#[derive(Debug)]
pub struct AccountsRead {
    pub source: SourceState,
    pub days: BTreeMap<time::Date, u64>,
}

pub async fn read(pool: &PgPool, timeout: u32) -> Result<AccountsRead, Failure> {
    let (mut tx, source) = read_snapshot(pool, SOURCE, timeout).await?;
    let rows: Vec<(time::Date, i64)> =
        sqlx::query_as("SELECT day, registrations FROM analytics_account_days")
            .fetch_all(&mut *tx)
            .await
            .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    let days = rows
        .into_iter()
        .map(|(day, n)| Ok((day, count(n)?)))
        .collect::<Result<_, Failure>>()?;
    Ok(AccountsRead { source, days })
}
