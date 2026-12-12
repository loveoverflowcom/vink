//! Search samples (#1035, Epic #971; ANL-08, ANL-M-13, ANL-11; CHOICE-02 A;
//! `migrations/20270101000000_analytics_search.sql`): the rollup of the bounded in-memory tally
//! that `vink-app serve` keeps ([`crate::analytics_search`]). Unlike the job's sources, nothing
//! here is recomputed from an owner table: the rows are the only copy of the counts.
//!
//! - [`open`] starts a serving process's run. If the previous run did not stop cleanly, or
//!   sampling was switched off, the instants from the last flush to this process's start are a
//!   gap: their samples were lost and are never extrapolated.
//! - [`flush`] adds one drained batch to the day rows in one short transaction, moves the
//!   watermark to the drain instant while this run still holds the source, and purges rows older
//!   than the retained days. [`flush`] with `closing` also ends the run, so the next start leaves
//!   no gap.
//! - [`mark_disabled`] records that sampling is off.
//! - [`read_search`] is the Staff overview's read.

use std::collections::BTreeMap;

use sqlx::postgres::PgPool;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::{Bounds, Failure, GroupLabel, PURGE_BATCH, SourceState, begin, count, read_only};
use crate::domain::analytics::period::{self, DayRange, Span};

/// How long a run is presumed alive after a flush; diagnostic only (`run_until`).
pub const RUN_LEASE: Duration = Duration::minutes(3);

/// The site-wide counts of one Vietnam day in a batch or a row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DayCounts {
    /// Observed samples.
    pub requests: u64,
    /// Observed samples whose first page was empty.
    pub empty: u64,
    /// Samples dropped because the tally was full.
    pub dropped: u64,
}

/// The observed samples of one group on one day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GroupCounts {
    pub requests: u64,
    pub empty: u64,
}

/// What one flush adds: the counts by day and by (day, group tag).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    pub days: BTreeMap<Date, DayCounts>,
    pub groups: BTreeMap<(Date, Uuid), GroupCounts>,
}

impl Batch {
    pub fn is_empty(&self) -> bool {
        self.days.is_empty() && self.groups.is_empty()
    }
}

/// What [`open`] found and did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opened {
    /// The gap recorded because the previous run stopped without its final flush or sampling was
    /// off; `None` after a clean stop or on the first start.
    pub gap: Option<Span>,
    /// The instant from which the source has complete data, the first start on.
    pub coverage_from: OffsetDateTime,
}

/// Start the run `run` of a process that began sampling at `started`.
pub async fn open(
    pool: &PgPool,
    bounds: Bounds,
    run: Uuid,
    started: OffsetDateTime,
) -> Result<Opened, Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let mut tx = begin(pool, bounds).await?;
    let (coverage_from, watermark, previous, disabled): (
        Option<OffsetDateTime>,
        Option<OffsetDateTime>,
        Option<Uuid>,
        bool,
    ) = sqlx::query_as(
        "SELECT coverage_from, watermark, run_id, disabled_at IS NOT NULL
           FROM analytics_search_state FOR UPDATE",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(failed)?;
    let lost = previous.is_some_and(|previous| previous != run) || disabled;
    let gap = watermark
        .filter(|_| lost)
        .map(|from| Span {
            start: from,
            end: started,
        })
        .filter(|gap| !gap.is_empty());
    if let Some(gap) = gap {
        sqlx::query(
            "INSERT INTO analytics_search_gaps (gap_from, gap_until) VALUES ($1, $2)
             ON CONFLICT (gap_from) DO UPDATE
               SET gap_until = greatest(analytics_search_gaps.gap_until, EXCLUDED.gap_until)",
        )
        .bind(gap.start)
        .bind(gap.end)
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
    }
    let coverage_from = coverage_from.unwrap_or(started);
    sqlx::query(
        "UPDATE analytics_search_state
            SET coverage_from = $1, watermark = greatest(coalesce(watermark, $1), $2),
                run_id = $3, run_until = $2 + $4, disabled_at = NULL",
    )
    .bind(coverage_from)
    .bind(started)
    .bind(run)
    .bind(RUN_LEASE)
    .execute(&mut *tx)
    .await
    .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    Ok(Opened { gap, coverage_from })
}

/// What one flush did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flushed {
    /// Whether the run still held the source, so the watermark moved to the drain instant.
    pub held: bool,
    /// Expired day rows deleted.
    pub purged: u64,
}

const DAYS_SQL: &str = "
INSERT INTO analytics_search_days (day, requests, empty, dropped)
SELECT * FROM unnest($1::date[], $2::int8[], $3::int8[], $4::int8[])
ON CONFLICT (day) DO UPDATE
   SET requests = analytics_search_days.requests + EXCLUDED.requests,
       empty = analytics_search_days.empty + EXCLUDED.empty,
       dropped = analytics_search_days.dropped + EXCLUDED.dropped";

const GROUPS_SQL: &str = "
INSERT INTO analytics_search_group_days (day, tag_id, requests, empty)
SELECT * FROM unnest($1::date[], $2::uuid[], $3::int8[], $4::int8[])
ON CONFLICT (day, tag_id) DO UPDATE
   SET requests = analytics_search_group_days.requests + EXCLUDED.requests,
       empty = analytics_search_group_days.empty + EXCLUDED.empty";

/// Rows older than the retained days, at most [`PURGE_BATCH`] days of each table, and gaps that
/// ended before them. Returns the site rows deleted.
const PURGE_SQL: &str = "
WITH old_days AS (
    DELETE FROM analytics_search_days
     WHERE day IN (SELECT day FROM analytics_search_days WHERE day < $1 ORDER BY day LIMIT $2)
    RETURNING 1
),
old_groups AS (
    DELETE FROM analytics_search_group_days
     WHERE day IN (SELECT DISTINCT day FROM analytics_search_group_days WHERE day < $1
                    ORDER BY day LIMIT $2)
),
old_gaps AS (
    DELETE FROM analytics_search_gaps WHERE gap_until < $3
)
SELECT count(*) FROM old_days";

fn int8(value: u64) -> Result<i64, Failure> {
    i64::try_from(value).map_err(|_| Failure::Storage)
}

/// Add `batch`, drained at `drained`, to the rollup. While `run` holds the source the watermark
/// moves to `drained` (every sample handled before it is now stored); a run that lost the source
/// still adds its counts, which are real. `closing` ends the run in the same transaction.
pub async fn flush(
    pool: &PgPool,
    bounds: Bounds,
    run: Uuid,
    drained: OffsetDateTime,
    batch: &Batch,
    closing: bool,
) -> Result<Flushed, Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let mut tx = begin(pool, bounds).await?;
    if !batch.days.is_empty() {
        let mut columns = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (day, counts) in &batch.days {
            columns.0.push(*day);
            columns.1.push(int8(counts.requests)?);
            columns.2.push(int8(counts.empty)?);
            columns.3.push(int8(counts.dropped)?);
        }
        sqlx::query(DAYS_SQL)
            .bind(&columns.0)
            .bind(&columns.1)
            .bind(&columns.2)
            .bind(&columns.3)
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
    }
    if !batch.groups.is_empty() {
        let mut columns = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for ((day, tag), counts) in &batch.groups {
            columns.0.push(*day);
            columns.1.push(*tag);
            columns.2.push(int8(counts.requests)?);
            columns.3.push(int8(counts.empty)?);
        }
        sqlx::query(GROUPS_SQL)
            .bind(&columns.0)
            .bind(&columns.1)
            .bind(&columns.2)
            .bind(&columns.3)
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
    }
    let held = sqlx::query(
        "UPDATE analytics_search_state
            SET watermark = greatest(watermark, $2),
                run_id = CASE WHEN $3 THEN NULL ELSE run_id END,
                run_until = CASE WHEN $3 THEN NULL ELSE $2 + $4 END,
                failure = NULL, failed_at = NULL
          WHERE run_id = $1",
    )
    .bind(run)
    .bind(drained)
    .bind(closing)
    .bind(RUN_LEASE)
    .execute(&mut *tx)
    .await
    .map_err(failed)?
    .rows_affected()
        == 1;
    let oldest = period::oldest_retained(drained);
    let purged: i64 = sqlx::query_scalar(PURGE_SQL)
        .bind(oldest)
        .bind(PURGE_BATCH)
        .bind(period::day_start(oldest))
        .fetch_one(&mut *tx)
        .await
        .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    Ok(Flushed {
        held,
        purged: count(purged)?,
    })
}

/// Best effort, like the job's: a flush that cannot reach the database cannot record that either.
pub async fn record_failure(pool: &PgPool, bounds: Bounds, run: Uuid, failure: Failure) {
    let recorded: Result<(), Failure> = async {
        let failed = |error: sqlx::Error| Failure::of(&error);
        let mut tx = begin(pool, bounds).await?;
        sqlx::query(
            "UPDATE analytics_search_state SET failure = $2, failed_at = now() WHERE run_id = $1",
        )
        .bind(run)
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
            "search sample flush failure could not be recorded"
        );
    }
}

/// Record that this process, started at `started`, does not sample. A run that did not stop
/// cleanly is folded into the off state: the next sampling start records one gap from the last
/// flush.
pub async fn mark_disabled(pool: &PgPool, started: OffsetDateTime) -> Result<(), Failure> {
    sqlx::query(
        "UPDATE analytics_search_state
            SET disabled_at = coalesce(disabled_at, $1), run_id = NULL, run_until = NULL",
    )
    .bind(started)
    .execute(pool)
    .await
    .map(|_| ())
    .map_err(|error| Failure::of(&error))
}

/// The site-wide counts of one stored day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchDay {
    pub day: Date,
    pub counts: DayCounts,
}

/// The observed samples of one group over the read's days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchGroup {
    pub tag: Uuid,
    pub counts: GroupCounts,
}

/// What one Staff read of the search source saw, at one snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchRead {
    /// Coverage, watermark and last failure; `job_disabled` is always false here.
    pub source: SourceState,
    /// The App runs with sampling switched off.
    pub disabled: bool,
    /// The stored days of the read, oldest first; a day without a row had no sample.
    pub days: Vec<SearchDay>,
    /// Every group with a sample in the read's days, summed over them.
    pub groups: Vec<SearchGroup>,
    /// The gaps that meet the read's days.
    pub gaps: Vec<Span>,
    /// The current labels of the tags the groups name.
    pub labels: Vec<GroupLabel>,
}

/// The Staff read of the search source for `days`: the state, the day rows, the group sums, the
/// gaps and the group labels, in one read-only repeatable-read transaction bounded by
/// `statement_timeout_ms`. Reads `analytics_search_*` and the public catalog's labels.
pub async fn read_search(
    pool: &PgPool,
    days: DayRange,
    statement_timeout_ms: u32,
) -> Result<SearchRead, Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let span = days.span().ok_or(Failure::Storage)?;
    let mut tx = read_only(pool, statement_timeout_ms).await?;
    let (coverage_from, watermark, failure, disabled): (
        Option<OffsetDateTime>,
        Option<OffsetDateTime>,
        Option<String>,
        bool,
    ) = sqlx::query_as(
        "SELECT coverage_from, watermark, failure, disabled_at IS NOT NULL
           FROM analytics_search_state",
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(failed)?
    .ok_or(Failure::Storage)?;
    let rows: Vec<(Date, i64, i64, i64)> = sqlx::query_as(
        "SELECT day, requests, empty, dropped FROM analytics_search_days
          WHERE day BETWEEN $1 AND $2 ORDER BY day",
    )
    .bind(days.first())
    .bind(days.last())
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    let groups: Vec<(Uuid, i64, i64)> = sqlx::query_as(
        "SELECT tag_id, sum(requests)::int8, sum(empty)::int8 FROM analytics_search_group_days
          WHERE day BETWEEN $1 AND $2 GROUP BY tag_id ORDER BY tag_id",
    )
    .bind(days.first())
    .bind(days.last())
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    let gaps: Vec<(OffsetDateTime, OffsetDateTime)> = sqlx::query_as(
        "SELECT gap_from, gap_until FROM analytics_search_gaps
          WHERE gap_until > $1 AND gap_from < $2 ORDER BY gap_from",
    )
    .bind(span.start)
    .bind(span.end)
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    let labels: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, label, slug FROM tags
          WHERE id IN (SELECT tag_id FROM analytics_search_group_days WHERE day BETWEEN $1 AND $2)
          ORDER BY id",
    )
    .bind(days.first())
    .bind(days.last())
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    Ok(SearchRead {
        source: SourceState {
            coverage_from,
            watermark,
            failure: match failure {
                Some(raw) => Some(Failure::parse(&raw).ok_or(Failure::Storage)?),
                None => None,
            },
            job_disabled: false,
        },
        disabled,
        days: rows
            .into_iter()
            .map(|(day, requests, empty, dropped)| {
                Ok(SearchDay {
                    day,
                    counts: DayCounts {
                        requests: count(requests)?,
                        empty: count(empty)?,
                        dropped: count(dropped)?,
                    },
                })
            })
            .collect::<Result<_, Failure>>()?,
        groups: groups
            .into_iter()
            .map(|(tag, requests, empty)| {
                Ok(SearchGroup {
                    tag,
                    counts: GroupCounts {
                        requests: count(requests)?,
                        empty: count(empty)?,
                    },
                })
            })
            .collect::<Result<_, Failure>>()?,
        gaps: gaps
            .into_iter()
            .map(|(start, end)| Span { start, end })
            .collect(),
        labels: labels
            .into_iter()
            .map(|(tag, label, slug)| GroupLabel { tag, label, slug })
            .collect(),
    })
}
