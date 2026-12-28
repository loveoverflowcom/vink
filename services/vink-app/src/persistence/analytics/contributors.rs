//! The `contributors` source of the Staff analytics read model (#1033; ANL-M-11/12, ANL-07,
//! ANL-11; `migrations/20261231000000_analytics_contributors.sql`): who contributed public content
//! each Vietnam day, DAU/WAU/MAU and the return D1/D7/D30.
//!
//! [`pass`] runs after the other sources under its own lease, watermark and failure:
//!
//! 1. It claims the `contributors` lease and reads the database clock (the pass's watermark).
//! 2. One transaction rebuilds everything from the owner tables and replaces the aggregates:
//!    - the per-person days ([`CONTRIBUTOR_DAYS_SQL`]) of the
//!      [`KEPT_DAYS`](crate::domain::analytics::contributors::KEPT_DAYS) ending today, after
//!      deleting every row: a deleted or retired account, a work no longer readable or a comment
//!      no longer public leaves them, rows older than the kept days go, and rows an old pass
//!      wrote are replaced. Nothing but a day and a principal is kept;
//!    - the 1/7/30-day windows ending yesterday and today ([`WINDOW_SQL`]) and the cohort ranges
//!      of the 7- and 30-day periods that end on those days ([`RETURNS_SQL`]), all read from the
//!      per-person days just written;
//!    - the source's state: `coverage_from` is the first instant of the oldest kept day, the
//!      watermark moves to the pass's start and the lease is released.
//!
//! [`read_contributors`] is the Staff read: the source state and every aggregate row. It
//! never reads the per-person days.

use sqlx::postgres::PgPool;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{Bounds, Clock, Failure, Pass, SourceState, begin, count, holds, read_snapshot};
use crate::domain::analytics::contributors::{Cohorts, cohorts_to_compute, oldest_kept};
use crate::domain::analytics::period::{self, DAY_OFFSET, day_start};
use crate::domain::analytics::window::Window;

const SOURCE: &str = "contributors";

/// What a completed `contributors` pass did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContributorsReport {
    /// The database clock when the pass started.
    pub watermark: OffsetDateTime,
    /// The first instant of the oldest day kept per person.
    pub coverage_from: OffsetDateTime,
    /// Person-days kept after the pass.
    pub person_days: u64,
    /// Person-days older than the kept days that the pass found and deleted.
    pub purged: u64,
    pub windows: usize,
    pub cohorts: usize,
}

/// One pass over the `contributors` source.
pub async fn pass(
    pool: &PgPool,
    bounds: Bounds,
    clock: Clock,
) -> Result<Pass<ContributorsReport>, Failure> {
    let holder = Uuid::new_v4();
    let result = run(pool, bounds, clock, holder).await;
    if let Err(failure) = result {
        super::record_failure(pool, bounds, SOURCE, holder, failure).await;
    }
    result
}

async fn run(
    pool: &PgPool,
    bounds: Bounds,
    clock: Clock,
    holder: Uuid,
) -> Result<Pass<ContributorsReport>, Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let mut tx = begin(pool, bounds).await?;
    let claimed: Option<OffsetDateTime> = sqlx::query_scalar(
        "UPDATE analytics_source_state
            SET lease_holder = $1, lease_until = now() + $2, attempted_at = now(), disabled_at = NULL
          WHERE source = (SELECT source FROM analytics_source_state
                           WHERE source = $3 AND (lease_until IS NULL OR lease_until < now())
                             FOR UPDATE SKIP LOCKED)
         RETURNING coalesce($4, now())",
    )
    .bind(holder)
    .bind(super::LEASE)
    .bind(SOURCE)
    .bind(match clock {
        Clock::Database => None,
        Clock::At(at) => Some(at),
    })
    .fetch_optional(&mut *tx)
    .await
    .map_err(failed)?;
    let Some(started) = claimed else {
        return Ok(Pass::Busy);
    };
    tx.commit().await.map_err(failed)?;

    let today = period::day_of(started);
    let oldest = oldest_kept(today).ok_or(Failure::Storage)?;
    let end = day_start(today.next_day().ok_or(Failure::Storage)?);
    let windows = windows(today);
    let cohorts = cohorts_to_compute(today);

    let mut tx = begin(pool, bounds).await?;
    if !holds(&mut tx, SOURCE, holder).await? {
        return Ok(Pass::Busy);
    }
    let purged: i64 =
        sqlx::query_scalar("SELECT count(*) FROM analytics_contributor_days WHERE day < $1")
            .bind(oldest)
            .fetch_one(&mut *tx)
            .await
            .map_err(failed)?;
    sqlx::query("DELETE FROM analytics_contributor_days")
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
    let person_days = sqlx::query(CONTRIBUTOR_DAYS_SQL)
        .bind(day_start(oldest))
        .bind(end)
        .bind(DAY_OFFSET.whole_seconds())
        .execute(&mut *tx)
        .await
        .map_err(failed)?
        .rows_affected();
    sqlx::query("DELETE FROM analytics_contributor_windows")
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
    for window in &windows {
        sqlx::query(WINDOW_SQL)
            .bind(window.last())
            .bind(window.days())
            .bind(window.first())
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
    }
    sqlx::query("DELETE FROM analytics_contributor_returns")
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
    for range in &cohorts {
        sqlx::query(RETURNS_SQL)
            .bind(range.first())
            .bind(range.last())
            .bind(range.lag())
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
    }
    let coverage_from = day_start(oldest);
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
    Ok(Pass::Done(ContributorsReport {
        watermark: started,
        coverage_from,
        person_days,
        purged: count(purged)?,
        windows: windows.len(),
        cohorts: cohorts.len(),
    }))
}

/// The windows a pass on Vietnam day `today` computes: 1, 7 and 30 days ending yesterday (the
/// whole periods) and today (today so far, and the whole periods once midnight passes).
pub fn windows(today: Date) -> Vec<Window> {
    [today.previous_day(), Some(today)]
        .into_iter()
        .flatten()
        .flat_map(|last| {
            [1, 7, 30]
                .into_iter()
                .filter_map(move |days| Window::new(last, days))
        })
        .collect()
}

/// S(D) for the kept days (`$1`, `$2` their instants; `$3` the Vietnam offset in seconds), one
/// row per person and day. A contribution is an `exact` first publication of a work of theirs
/// that is still readable (ANL-10), or a root comment or reply still public (approved, not
/// removed) on any readable work, including a bot's. Only the contributor's kind matters.
/// A deleted or socially retired account contributes nothing (ANL-11). Reading, Thấm, saving,
/// autosave, login and Staff operations are none of these (Q06).
pub const CONTRIBUTOR_DAYS_SQL: &str = "
INSERT INTO analytics_contributor_days (day, principal_id)
SELECT DISTINCT ((s.at AT TIME ZONE 'UTC') + $3 * interval '1 second')::date, s.principal_id
  FROM (
      SELECT f.first_published_at AS at, w.owner_id AS principal_id
        FROM work_first_publications f
        JOIN readable_work_publications p ON p.work_id = f.work_id
        JOIN works w ON w.id = f.work_id
       WHERE f.provenance = 'exact' AND f.first_published_at >= $1 AND f.first_published_at < $2
      UNION ALL
      SELECT c.created_at, c.author_id
        FROM comments c
        JOIN discussion_threads t ON t.id = c.thread_id
        JOIN readable_work_publications p ON p.work_id = t.work_id
       WHERE c.review = 'approved' AND c.removal IS NULL
         AND c.created_at >= $1 AND c.created_at < $2
  ) AS s
  JOIN analytics_members m ON m.id = s.principal_id
 WHERE NOT EXISTS (SELECT 1 FROM account_deletions a WHERE a.principal_id = s.principal_id)
   AND NOT EXISTS (SELECT 1 FROM social_retirements r WHERE r.principal_id = s.principal_id)";

/// DAU/WAU/MAU of one window (`$1` last day, `$2` length, `$3` first day): distinct over the
/// whole window, never a sum of days.
pub const WINDOW_SQL: &str = "
INSERT INTO analytics_contributor_windows (last_day, days, contributors, computed_at)
SELECT $1, $2, count(DISTINCT principal_id), statement_timestamp()
  FROM analytics_contributor_days WHERE day BETWEEN $3 AND $1";

/// ANL-07 for the cohorts of days `$1..=$2` and lag `$3`: the person-days, those whose person is
/// back on exactly day D + lag (not the day before or after), and the distinct people behind them.
pub const RETURNS_SQL: &str = "
INSERT INTO analytics_contributor_returns
    (first_day, last_day, lag, people, size, returned, computed_at)
SELECT $1, $2, $3, count(DISTINCT s.principal_id), count(*), count(r.principal_id),
       statement_timestamp()
  FROM analytics_contributor_days s
  LEFT JOIN analytics_contributor_days r
         ON r.principal_id = s.principal_id AND r.day = s.day + $3::int
 WHERE s.day BETWEEN $1 AND $2";

/// One DAU/WAU/MAU row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContributorWindow {
    pub window: Window,
    pub contributors: u64,
}

/// One aggregated return sample of a cohort range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReturnSample {
    pub cohorts: Cohorts,
    /// Distinct people in the cohorts.
    pub people: u64,
    /// Person-days: Σ |S(D)|.
    pub size: u64,
    /// Person-days back exactly `lag` days later: Σ |S(D) ∩ S(D + lag)|.
    pub returned: u64,
}

/// What one Staff read of the `contributors` source saw, at one snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContributorsRead {
    pub source: SourceState,
    /// Every computed window, by length and last day.
    pub windows: Vec<ContributorWindow>,
    /// Every computed cohort range, by lag and days.
    pub returns: Vec<ReturnSample>,
}

/// The Staff read of the `contributors` source (#1033): its state and every aggregate row (at
/// most six windows and a few cohort ranges), in one read-only repeatable-read transaction
/// bounded by `statement_timeout_ms`. Never reads the per-person days.
pub async fn read_contributors(
    pool: &PgPool,
    statement_timeout_ms: u32,
) -> Result<ContributorsRead, Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let (mut tx, source) = read_snapshot(pool, SOURCE, statement_timeout_ms).await?;
    let windows: Vec<(Date, i16, i64)> = sqlx::query_as(
        "SELECT last_day, days, contributors FROM analytics_contributor_windows
          ORDER BY days, last_day",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    let samples: Vec<(Date, Date, i16, i64, i64, i64)> = sqlx::query_as(
        "SELECT first_day, last_day, lag, people, size, returned
           FROM analytics_contributor_returns
          ORDER BY lag, first_day, last_day",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    Ok(ContributorsRead {
        source,
        windows: windows
            .into_iter()
            .map(|(last, days, contributors)| {
                Ok(ContributorWindow {
                    window: Window::new(last, days).ok_or(Failure::Storage)?,
                    contributors: count(contributors)?,
                })
            })
            .collect::<Result<_, Failure>>()?,
        returns: samples
            .into_iter()
            .map(|(first, last, lag, people, size, returned)| {
                Ok(ReturnSample {
                    cohorts: Cohorts::new(first, last, lag).ok_or(Failure::Storage)?,
                    people: count(people)?,
                    size: count(size)?,
                    returned: count(returned)?,
                })
            })
            .collect::<Result<_, Failure>>()?,
    })
}
