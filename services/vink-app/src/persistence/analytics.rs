//! Staff analytics read model, views (#1028, Epic #971; ANL-M-01, ANL-10, ANL-11; CHOICE-01 A
//! per #1026; `migrations/20261228000000_analytics_views.sql`).
//!
//! One [`pass`] recomputes the site-wide views of every retained Vietnam day
//! ([`period::retained`]) from the owner's `work_view_days`:
//!
//! 1. It claims the source's lease, so a second worker skips instead of running alongside, and
//!    reads the database clock (the pass's watermark) and the counting start (`coverage_from`).
//! 2. Days are recomputed newest first, at most [`CHUNK_DAYS`] per short transaction bounded by
//!    `statement_timeout` and `lock_timeout`. Each chunk replaces its days with absolute values
//!    read at one snapshot through the owner's `readable_work_publications`, zeros included, so a
//!    retry, an overlapping worker or a replay converges and a work that was hidden, withdrawn or
//!    deleted leaves its days. An older snapshot never replaces a newer row.
//! 3. The last transaction purges rows older than the retained days (at most [`PURGE_BATCH`]),
//!    moves the watermark to the pass's start and releases the lease.
//!
//! A failure rolls its transaction back, keeps the previous watermark and records a bounded
//! [`Failure`] kind, never an error message. Chunks committed before it are complete days.
//!
//! [`read_views`] is the Staff overview's read (#1029): the source state and the rows of a day
//! range at one read-only snapshot.

use sqlx::postgres::PgPool;
use sqlx::{Postgres, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::domain::analytics::period::{self, DayRange};

/// Days recomputed by one transaction. At five times the first-year target (#1026, `large`), a
/// 90-day rebuild took 0.69 s p50, so a third of it stays well inside the statement bound.
pub const CHUNK_DAYS: i64 = 30;
/// Rows of expired days deleted by one pass.
pub const PURGE_BATCH: i64 = 500;
/// How long a claimed lease holds before another worker may take the source over.
pub const LEASE: Duration = Duration::minutes(2);

const SOURCE: &str = "views";

/// The bounds of every statement of a pass (starting values of #1028, adjusted by measurement).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub statement_timeout_ms: u32,
    pub lock_timeout_ms: u32,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            statement_timeout_ms: 2_000,
            lock_timeout_ms: 100,
        }
    }
}

/// Why a pass failed, as recorded in `analytics_source_state.failure`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// A statement ran past `statement_timeout`.
    Timeout,
    /// A lock was not granted within `lock_timeout`.
    Lock,
    /// Anything else: the database refused or could not be reached.
    Storage,
}

impl Failure {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Lock => "lock",
            Self::Storage => "storage",
        }
    }

    fn of(error: &sqlx::Error) -> Self {
        match error
            .as_database_error()
            .and_then(|db| db.code())
            .as_deref()
        {
            Some("57014") => Self::Timeout,
            Some("55P03") => Self::Lock,
            _ => Self::Storage,
        }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a completed pass did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassReport {
    /// The database clock when the pass started: every view committed before it is reflected.
    pub watermark: OffsetDateTime,
    /// `work_view_counting.started_at`; `None` before counting started (nothing to compute).
    pub coverage_from: Option<OffsetDateTime>,
    pub days: i64,
    pub chunks: usize,
    pub purged: u64,
}

/// Whose clock a pass reads for its watermark and its days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// The database's `now()` (production).
    Database,
    /// A fixed instant (tests and measurements on a dated fixture).
    At(OffsetDateTime),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    Done(PassReport),
    /// Another worker holds the lease; nothing was written.
    Busy,
}

/// One pass over the views source.
pub async fn pass(pool: &PgPool, bounds: Bounds, clock: Clock) -> Result<Pass, Failure> {
    let holder = Uuid::new_v4();
    let result = run(pool, bounds, clock, holder).await;
    if let Err(failure) = result {
        record_failure(pool, bounds, holder, failure).await;
    }
    result
}

async fn run(pool: &PgPool, bounds: Bounds, clock: Clock, holder: Uuid) -> Result<Pass, Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let mut tx = begin(pool, bounds).await?;
    let claimed: Option<(OffsetDateTime, Option<OffsetDateTime>)> = sqlx::query_as(
        "UPDATE analytics_source_state
            SET lease_holder = $1, lease_until = now() + $2, attempted_at = now(), disabled_at = NULL
          WHERE source = $3 AND (lease_until IS NULL OR lease_until < now())
         RETURNING coalesce($4, now()), (SELECT started_at FROM work_view_counting)",
    )
    .bind(holder)
    .bind(LEASE)
    .bind(SOURCE)
    .bind(match clock {
        Clock::Database => None,
        Clock::At(at) => Some(at),
    })
    .fetch_optional(&mut *tx)
    .await
    .map_err(failed)?;
    let Some((started, coverage_from)) = claimed else {
        return Ok(Pass::Busy);
    };
    tx.commit().await.map_err(failed)?;

    let retained = coverage_from.and_then(|from| period::retained(started, from));
    let mut chunks = 0;
    for chunk in retained
        .iter()
        .flat_map(|range| range.chunks_newest_first(CHUNK_DAYS))
    {
        let mut tx = begin(pool, bounds).await?;
        if !holds(&mut tx, holder).await? {
            return Ok(Pass::Busy);
        }
        recompute(&mut tx, chunk).await.map_err(failed)?;
        tx.commit().await.map_err(failed)?;
        chunks += 1;
        tokio::task::yield_now().await;
    }

    let mut tx = begin(pool, bounds).await?;
    if !holds(&mut tx, holder).await? {
        return Ok(Pass::Busy);
    }
    let oldest = period::oldest_retained(started);
    let purged = sqlx::query(
        "DELETE FROM analytics_view_days
          WHERE day IN (SELECT day FROM analytics_view_days WHERE day < $1 ORDER BY day LIMIT $2)",
    )
    .bind(oldest)
    .bind(PURGE_BATCH)
    .execute(&mut *tx)
    .await
    .map_err(failed)?
    .rows_affected();
    sqlx::query(
        "UPDATE analytics_source_state
            SET coverage_from = $2, watermark = greatest(watermark, $3),
                failure = NULL, failed_at = NULL, lease_holder = NULL, lease_until = NULL
          WHERE source = $4 AND lease_holder = $1",
    )
    .bind(holder)
    .bind(coverage_from)
    .bind(started)
    .bind(SOURCE)
    .execute(&mut *tx)
    .await
    .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    Ok(Pass::Done(PassReport {
        watermark: started,
        coverage_from,
        days: retained.map_or(0, |range| range.days()),
        chunks,
        purged,
    }))
}

/// A short transaction with the pass's bounds. Plans are custom: after five runs of the prepared
/// recompute, PostgreSQL's generic plan (dates unknown) made a 90-day pass 1.6 s instead of 1.0 s
/// at `large` (#1028 measurement), so every chunk is planned for its own dates.
async fn begin(pool: &PgPool, bounds: Bounds) -> Result<Transaction<'static, Postgres>, Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let mut tx = pool.begin().await.map_err(failed)?;
    sqlx::query(
        "SELECT set_config('statement_timeout', $1, true), set_config('lock_timeout', $2, true),
                set_config('plan_cache_mode', 'force_custom_plan', true)",
    )
    .bind(format!("{}ms", bounds.statement_timeout_ms))
    .bind(format!("{}ms", bounds.lock_timeout_ms))
    .execute(&mut *tx)
    .await
    .map_err(failed)?;
    Ok(tx)
}

/// Whether this pass still holds the lease; the row lock orders the chunks of overlapping passes.
async fn holds(tx: &mut Transaction<'static, Postgres>, holder: Uuid) -> Result<bool, Failure> {
    sqlx::query_scalar::<_, bool>(
        "SELECT true FROM analytics_source_state WHERE source = $1 AND lease_holder = $2 FOR UPDATE",
    )
    .bind(SOURCE)
    .bind(holder)
    .fetch_optional(&mut **tx)
    .await
    .map(|row| row.is_some())
    .map_err(|error| Failure::of(&error))
}

/// Replace the rows of `days` with the sums read at this statement's snapshot.
async fn recompute(
    tx: &mut Transaction<'static, Postgres>,
    days: DayRange,
) -> Result<(), sqlx::Error> {
    sqlx::query(RECOMPUTE_SQL)
        .bind(days.first())
        .bind(days.last())
        .execute(&mut **tx)
        .await
        .map(|_| ())
}

/// The rollup of one day range: every day of the range gets a row, zeros included. Eligible works
/// are the owner's `readable_work_publications` (ANL-10) at the statement's snapshot.
pub const RECOMPUTE_SQL: &str = "
INSERT INTO analytics_view_days (day, views, works, authors, computed_at)
SELECT g.day::date, coalesce(a.views, 0), coalesce(a.works, 0), coalesce(a.authors, 0),
       statement_timestamp()
  FROM generate_series($1::date, $2::date, interval '1 day') AS g (day)
  LEFT JOIN (
      SELECT d.day, sum(d.views)::bigint AS views, count(*)::bigint AS works,
             count(DISTINCT w.owner_id)::bigint AS authors
        FROM work_view_days d
        JOIN readable_work_publications p ON p.work_id = d.work_id
        JOIN works w ON w.id = d.work_id
       WHERE d.day BETWEEN $1 AND $2
       GROUP BY d.day
  ) AS a ON a.day = g.day::date
ON CONFLICT (day) DO UPDATE
   SET views = EXCLUDED.views, works = EXCLUDED.works, authors = EXCLUDED.authors,
       computed_at = EXCLUDED.computed_at
 WHERE analytics_view_days.computed_at <= EXCLUDED.computed_at";

/// Best effort and bounded like the pass: a pass that cannot reach the database cannot record
/// that either. A lease another worker still holds is left alone.
async fn record_failure(pool: &PgPool, bounds: Bounds, holder: Uuid, failure: Failure) {
    let recorded: Result<(), Failure> = async {
        let failed = |error: sqlx::Error| Failure::of(&error);
        let mut tx = begin(pool, bounds).await?;
        sqlx::query(
            "UPDATE analytics_source_state
                SET failure = $3, failed_at = now(), lease_holder = NULL, lease_until = NULL
              WHERE source = $1
                AND (lease_holder = $2 OR lease_until IS NULL OR lease_until < now())",
        )
        .bind(SOURCE)
        .bind(holder)
        .bind(failure.as_str())
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
        tx.commit().await.map_err(failed)
    }
    .await;
    if let Err(also) = recorded {
        tracing::warn!(
            failure = failure.as_str(),
            recording = also.as_str(),
            "analytics failure could not be recorded"
        );
    }
}

/// Record that the worker runs with the job switched off, so the Staff read can say so.
pub async fn mark_disabled(pool: &PgPool) -> Result<(), Failure> {
    sqlx::query("UPDATE analytics_source_state SET disabled_at = now() WHERE source = $1")
        .bind(SOURCE)
        .execute(pool)
        .await
        .map(|_| ())
        .map_err(|error| Failure::of(&error))
}

/// The views source as the Staff read sees it (#1029).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceState {
    pub coverage_from: Option<OffsetDateTime>,
    pub watermark: Option<OffsetDateTime>,
    /// The bounded kind the last failed pass recorded; cleared by the next complete pass.
    pub failure: Option<Failure>,
    /// The worker runs with the job switched off (`disabled_at` set; the next pass clears it).
    pub job_disabled: bool,
}

/// One rollup row: the views of a Vietnam day and the distinct works and authors behind them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewDay {
    pub day: time::Date,
    pub views: u64,
    pub works: u64,
    pub authors: u64,
}

/// What one Staff read of the views source saw, at one snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewsRead {
    pub source: SourceState,
    /// The rows of the requested days, oldest first; a day without a row was not computed.
    pub days: Vec<ViewDay>,
}

impl Failure {
    fn parse(raw: &str) -> Option<Self> {
        match raw {
            "timeout" => Some(Self::Timeout),
            "lock" => Some(Self::Lock),
            "storage" => Some(Self::Storage),
            _ => None,
        }
    }
}

/// The Staff read of the views source (#1029): the source state and the rollup rows of `days`
/// in one read-only repeatable-read transaction bounded by `statement_timeout_ms`, so the rows
/// and the watermark they are judged by come from the same snapshot. Reads only `analytics_*`.
pub async fn read_views(
    pool: &PgPool,
    days: DayRange,
    statement_timeout_ms: u32,
) -> Result<ViewsRead, Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let mut tx = pool.begin().await.map_err(failed)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
    sqlx::query("SELECT set_config('statement_timeout', $1, true)")
        .bind(format!("{statement_timeout_ms}ms"))
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
    let (coverage_from, watermark, failure, job_disabled): (
        Option<OffsetDateTime>,
        Option<OffsetDateTime>,
        Option<String>,
        bool,
    ) = sqlx::query_as(
        "SELECT coverage_from, watermark, failure, disabled_at IS NOT NULL
           FROM analytics_source_state WHERE source = $1",
    )
    .bind(SOURCE)
    .fetch_optional(&mut *tx)
    .await
    .map_err(failed)?
    .ok_or(Failure::Storage)?;
    let rows: Vec<(time::Date, i64, i64, i64)> = sqlx::query_as(
        "SELECT day, views, works, authors FROM analytics_view_days
          WHERE day BETWEEN $1 AND $2 ORDER BY day",
    )
    .bind(days.first())
    .bind(days.last())
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    let count = |value: i64| u64::try_from(value).map_err(|_| Failure::Storage);
    Ok(ViewsRead {
        source: SourceState {
            coverage_from,
            watermark,
            failure: match failure {
                Some(raw) => Some(Failure::parse(&raw).ok_or(Failure::Storage)?),
                None => None,
            },
            job_disabled,
        },
        days: rows
            .into_iter()
            .map(|(day, views, works, authors)| {
                Ok(ViewDay {
                    day,
                    views: count(views)?,
                    works: count(works)?,
                    authors: count(authors)?,
                })
            })
            .collect::<Result<_, Failure>>()?,
    })
}
