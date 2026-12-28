//! The `responses` source of the Staff analytics read model (#1032; ANL-M-07..09;
//! `migrations/20261230000000_analytics_responses.sql`): public comments by Vietnam day and the
//! Top-K candidates of the two ranked tables.
//!
//! [`pass`] runs beside the views pass under its own lease, watermark and failure, so neither
//! source ages the other:
//!
//! 1. It claims the `responses` lease and reads the database clock (the pass's watermark).
//! 2. Every retained day is recomputed, newest first, [`CHUNK_DAYS`] per short transaction
//!    ([`COMMENT_DAYS_SQL`]): the root comments and replies public now, on works readable now,
//!    created that day. The owner keeps comments without a time limit, so the source covers every
//!    retained day from its first pass on; `coverage_from` is the first retained day.
//! 3. One transaction replaces both candidate tables ([`TOP_SQL`], one statement and so one
//!    snapshot): at most [`TOP_CANDIDATES`] works each, by Thấm on the current public revision
//!    and by public root comments plus replies.
//! 4. The last transaction purges days older than the retained ones, moves the watermark and
//!    releases the lease.
//!
//! [`read_responses`] is the Staff read: the source state, the comment days and every candidate,
//! each with whether its work is still eligible at the read's snapshot ([`TOP_READ_SQL`]). The
//! read never trusts a candidate: a work hidden, withdrawn or deleted, an author who deleted the
//! account, or (for Thấm) a public revision that changed since the pass, drops the row at the next
//! read even when the worker is stopped. No statement here reads a saved work or a view count.

use sqlx::postgres::PgPool;
use sqlx::{Postgres, Transaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{Bounds, Clock, Failure, Pass, SourceState, begin, count, holds, read_snapshot};
use crate::domain::analytics::period::{self, DAY_OFFSET, DayRange, day_start};
use crate::domain::analytics::top::TOP_CANDIDATES;

const SOURCE: &str = "responses";

/// Days of comments recomputed by one transaction. One retained day costs little: 30 days of the
/// fixture's `large` corpus read in 67 ms (#1026, C1).
pub const CHUNK_DAYS: i64 = 30;

/// What a completed `responses` pass did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResponsesReport {
    /// The database clock when the pass started.
    pub watermark: OffsetDateTime,
    /// The first instant of the first retained day: every comment day from there is computed.
    pub coverage_from: OffsetDateTime,
    pub days: i64,
    pub chunks: usize,
    /// Candidates stored, Thấm then comments.
    pub candidates: (u64, u64),
    /// Comment days deleted because they left the retained days.
    pub purged: u64,
}

/// One pass over the `responses` source.
pub async fn pass(
    pool: &PgPool,
    bounds: Bounds,
    clock: Clock,
) -> Result<Pass<ResponsesReport>, Failure> {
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
) -> Result<Pass<ResponsesReport>, Failure> {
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

    let oldest = period::oldest_retained(started);
    let retained = DayRange::new(oldest, period::day_of(started)).ok_or(Failure::Storage)?;
    let mut chunks = 0;
    for chunk in retained.chunks_newest_first(CHUNK_DAYS) {
        let mut tx = begin(pool, bounds).await?;
        if !holds(&mut tx, SOURCE, holder).await? {
            return Ok(Pass::Busy);
        }
        comment_days(&mut tx, chunk).await.map_err(failed)?;
        tx.commit().await.map_err(failed)?;
        chunks += 1;
        tokio::task::yield_now().await;
    }

    let mut tx = begin(pool, bounds).await?;
    if !holds(&mut tx, SOURCE, holder).await? {
        return Ok(Pass::Busy);
    }
    sqlx::query("DELETE FROM analytics_top_works")
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
    let stored: Vec<(String, i64)> = sqlx::query_as(TOP_SQL)
        .bind(i64::try_from(TOP_CANDIDATES).map_err(|_| Failure::Storage)?)
        .fetch_all(&mut *tx)
        .await
        .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    let stored_of = |board: &str| {
        stored
            .iter()
            .find(|(name, _)| name == board)
            .map_or(Ok(0), |(_, n)| count(*n))
    };
    let candidates = (stored_of("endorsed")?, stored_of("commented")?);
    tokio::task::yield_now().await;

    let mut tx = begin(pool, bounds).await?;
    if !holds(&mut tx, SOURCE, holder).await? {
        return Ok(Pass::Busy);
    }
    let purged = sqlx::query(
        "DELETE FROM analytics_comment_days
          WHERE day IN (SELECT day FROM analytics_comment_days WHERE day < $1 ORDER BY day LIMIT $2)",
    )
    .bind(oldest)
    .bind(super::PURGE_BATCH)
    .execute(&mut *tx)
    .await
    .map_err(failed)?
    .rows_affected();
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
    Ok(Pass::Done(ResponsesReport {
        watermark: started,
        coverage_from,
        days: retained.days(),
        chunks,
        candidates,
        purged,
    }))
}

/// Replace the comment days of `days` with the counts read at this statement's snapshot.
async fn comment_days(
    tx: &mut Transaction<'static, Postgres>,
    days: DayRange,
) -> Result<(), sqlx::Error> {
    let span = days.span().ok_or(sqlx::Error::RowNotFound)?;
    sqlx::query(COMMENT_DAYS_SQL)
        .bind(days.first())
        .bind(days.last())
        .bind(span.start)
        .bind(span.end)
        .bind(DAY_OFFSET.whole_seconds())
        .execute(&mut **tx)
        .await
        .map(|_| ())
}

/// The public comments of one day range (`$1`..`$2`; `$3`, `$4` its instants; `$5` the Vietnam
/// offset in seconds), one row per day, zeros included. Public is the discussion's actor-free rule
/// (approved and not removed: `AUTHOR_METRICS_SQL`), on works readable now (ANL-10). A reply
/// by a member counts even under a bot work or when its root is gone. An older snapshot never
/// replaces a newer row.
pub const COMMENT_DAYS_SQL: &str = "
INSERT INTO analytics_comment_days (day, roots, replies, computed_at)
SELECT g.day::date, coalesce(c.roots, 0), coalesce(c.replies, 0), statement_timestamp()
  FROM generate_series($1::date, $2::date, interval '1 day') AS g (day)
  LEFT JOIN (
      SELECT ((c.created_at AT TIME ZONE 'UTC') + $5 * interval '1 second')::date AS day,
             count(*) FILTER (WHERE c.kind = 'root')::bigint AS roots,
             count(*) FILTER (WHERE c.kind = 'reply')::bigint AS replies
        FROM comments c
        JOIN analytics_members m ON m.id = c.author_id
        JOIN discussion_threads t ON t.id = c.thread_id
        JOIN readable_work_publications p ON p.work_id = t.work_id
       WHERE c.review = 'approved' AND c.removal IS NULL
         AND c.created_at >= $3 AND c.created_at < $4
       GROUP BY 1
  ) AS c ON c.day = g.day::date
ON CONFLICT (day) DO UPDATE
   SET roots = EXCLUDED.roots, replies = EXCLUDED.replies, computed_at = EXCLUDED.computed_at
 WHERE analytics_comment_days.computed_at <= EXCLUDED.computed_at";

/// Both candidate tables at one snapshot (`$1` = K), after the caller cleared them; returns the
/// rows stored per table. Filter once before both limits. Thấm counts selected rows on the
/// current public revision. Comments count public roots and replies of the work's thread.
/// Ties rank by work id ascending, the order of [`crate::domain::analytics::top::rank`].
pub const TOP_SQL: &str = "
WITH eligible AS MATERIALIZED (
    SELECT work_id, revision_id FROM analytics_member_publications
),
endorsed AS (
    SELECT p.work_id, p.revision_id, count(*)::bigint AS value
      FROM eligible p
      JOIN work_endorsements e
        ON e.work_id = p.work_id AND e.revision_id = p.revision_id AND e.selected
     GROUP BY p.work_id, p.revision_id
     ORDER BY value DESC, p.work_id
     LIMIT $1
),
commented AS (
    SELECT t.work_id,
           count(*) FILTER (WHERE c.kind = 'root')::bigint AS roots,
           count(*) FILTER (WHERE c.kind = 'reply')::bigint AS replies,
           count(*)::bigint AS value
      FROM eligible p
      JOIN discussion_threads t ON t.work_id = p.work_id
      JOIN comments c ON c.thread_id = t.id AND c.review = 'approved' AND c.removal IS NULL
     GROUP BY t.work_id
     ORDER BY value DESC, t.work_id
     LIMIT $1
),
stored AS (
    INSERT INTO analytics_top_works
        (board, rank, work_id, revision_id, value, roots, replies, computed_at)
    SELECT 'endorsed', row_number() OVER (ORDER BY value DESC, work_id), work_id, revision_id,
           value, NULL, NULL, statement_timestamp()
      FROM endorsed
    UNION ALL
    SELECT 'commented', row_number() OVER (ORDER BY value DESC, work_id), work_id, NULL,
           value, roots, replies, statement_timestamp()
      FROM commented
    RETURNING board
)
SELECT board, count(*)::bigint FROM stored GROUP BY board";

/// Which ranked table a candidate belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Board {
    /// Thấm on the current public revision (ANL-M-07).
    Endorsed,
    /// Public root comments and replies (ANL-M-08).
    Commented,
}

/// The public comments created on one Vietnam day, as the last pass counted them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommentDay {
    pub day: Date,
    pub roots: u64,
    pub replies: u64,
}

/// One stored candidate and what the read's snapshot says about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopCandidate {
    pub board: Board,
    /// 1-based rank at the pass.
    pub rank: u16,
    pub work: Uuid,
    pub value: u64,
    /// The roots and replies of a `Commented` candidate.
    pub split: Option<(u64, u64)>,
    /// The work's current public title while it is still eligible at the read; `None` once it
    /// left (or, for Thấm, its public revision changed).
    pub title: Option<String>,
}

/// What one Staff read of the `responses` source saw, at one snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResponsesRead {
    pub source: SourceState,
    /// The rows of the requested days, oldest first; a day without a row was not computed.
    pub days: Vec<CommentDay>,
    /// Every stored candidate, by board and rank.
    pub candidates: Vec<TopCandidate>,
}

/// A title is visible only for a readable work by a member and, for Thấm, on the same
/// public revision. Retain ineligible slots for top::exact, even for pre-upgrade candidates.
/// One statement over at most 2·K rows; no saved work, no view count.
pub const TOP_READ_SQL: &str = "
SELECT t.board, t.rank, t.work_id, t.value, t.roots, t.replies, r.title
  FROM analytics_top_works t
  LEFT JOIN analytics_member_publications p
         ON p.work_id = t.work_id
        AND (t.revision_id IS NULL OR p.revision_id = t.revision_id)
  LEFT JOIN revisions r ON r.id = p.revision_id
 ORDER BY t.board, t.rank";

/// The Staff read of the `responses` source (#1032): its state, the comment days of `days` and
/// every candidate checked against the read's snapshot, in one read-only repeatable-read
/// transaction bounded by `statement_timeout_ms`.
pub async fn read_responses(
    pool: &PgPool,
    days: DayRange,
    statement_timeout_ms: u32,
) -> Result<ResponsesRead, Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let (mut tx, source) = read_snapshot(pool, SOURCE, statement_timeout_ms).await?;
    let rows: Vec<(Date, i64, i64)> = sqlx::query_as(
        "SELECT day, roots, replies FROM analytics_comment_days
          WHERE day BETWEEN $1 AND $2 ORDER BY day",
    )
    .bind(days.first())
    .bind(days.last())
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    type Row = (
        String,
        i16,
        Uuid,
        i64,
        Option<i64>,
        Option<i64>,
        Option<String>,
    );
    let top: Vec<Row> = sqlx::query_as(TOP_READ_SQL)
        .fetch_all(&mut *tx)
        .await
        .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    Ok(ResponsesRead {
        source,
        days: rows
            .into_iter()
            .map(|(day, roots, replies)| {
                Ok(CommentDay {
                    day,
                    roots: count(roots)?,
                    replies: count(replies)?,
                })
            })
            .collect::<Result<_, Failure>>()?,
        candidates: top
            .into_iter()
            .map(|(board, rank, work, value, roots, replies, title)| {
                let board = match board.as_str() {
                    "endorsed" => Board::Endorsed,
                    "commented" => Board::Commented,
                    _ => return Err(Failure::Storage),
                };
                let split = match (roots, replies) {
                    (Some(roots), Some(replies)) => Some((count(roots)?, count(replies)?)),
                    (None, None) => None,
                    _ => return Err(Failure::Storage),
                };
                Ok(TopCandidate {
                    board,
                    rank: u16::try_from(rank).map_err(|_| Failure::Storage)?,
                    work,
                    value: count(value)?,
                    split,
                    title,
                })
            })
            .collect::<Result<_, Failure>>()?,
    })
}
