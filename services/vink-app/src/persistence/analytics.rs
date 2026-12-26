//! Staff analytics read model (Epic #971): views (#1028; ANL-M-01, ANL-10, ANL-11; CHOICE-01 A
//! per #1026; `migrations/20261228000000_analytics_views.sql`), views by group and content
//! trends (#1031; ANL-M-02..06; `migrations/20261229000000_analytics_groups.sql`).
//!
//! One [`pass`] recomputes every retained Vietnam day ([`period::retained`]) from the owner's
//! `work_view_days`, and the content windows a request may ask for until the next pass:
//!
//! 1. It claims the source's lease, so a second worker skips instead of running alongside, and
//!    reads the database clock (the pass's watermark) and the counting start (`coverage_from`).
//!    The holder locks the source row for a whole chunk, so the claim skips a locked row
//!    (`SKIP LOCKED`): waiting would turn a slow chunk into the second worker's [`Failure::Lock`].
//! 2. Days are recomputed newest first, at most [`CHUNK_DAYS`] per short transaction bounded by
//!    `statement_timeout` and `lock_timeout`. Each chunk replaces its days with absolute values
//!    read at one snapshot through the owner's `readable_work_publications` and the public
//!    classification `analytics_work_classes`: the site-wide row (zeros included), the rows by
//!    form and by root theme, and the atoms ([`RECOMPUTE_SQL`], one statement, so the form rows of
//!    a day always add up to its site row). A retry, an overlapping worker or a replay converges,
//!    and a work that was hidden, withdrawn, deleted or reclassified leaves its old days and
//!    groups. An older snapshot never replaces a newer site row.
//! 3. The content windows ([`windows`]) are recomputed one per short transaction
//!    ([`WINDOW_SQL`]).
//! 4. The last transaction purges rows older than the retained days (at most [`PURGE_BATCH`]
//!    days), moves the watermark to the pass's start and releases the lease.
//!
//! A failure rolls its transaction back, keeps the previous watermark and records a bounded
//! [`Failure`] kind, never an error message. Chunks committed before it are complete days.
//!
//! [`read_views`] and [`read_content`] are the Staff overview's reads (#1029, #1031): the source
//! state and the rows of a block at one read-only snapshot.
//!
//! [`responses`] is a second source with its own lease, watermark and failure (#1032): public
//! comments by day and the Top candidates. [`contributors`] is a third (#1033): who contributed
//! public content each day, DAU/WAU/MAU and the return D1/D7/D30. [`search`] is not the job's
//! (#1035): `vink-app serve` flushes its in-memory search samples there, with its own state.

use sqlx::postgres::PgPool;
use sqlx::{Postgres, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::domain::analytics::period::{self, DayRange};
use crate::domain::analytics::window::Window;

pub mod accounts;
pub mod contributors;
pub mod responses;
pub mod search;

/// Days recomputed by one transaction. The grouped recompute (#1031) costs about 0.35 s to classify
/// every readable work plus 50 ms a day at five times the first-year target (#1026, `large`):
/// 1.9 s for 30 days, too close to the 2 s statement bound; 15 days take 1.1 s.
pub const CHUNK_DAYS: i64 = 15;
/// Expired days deleted by one pass, in each day-keyed table.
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
    /// Identity did not return a complete window.
    Identity,
}

impl Failure {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Lock => "lock",
            Self::Storage => "storage",
            Self::Identity => "identity",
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
    /// Content windows recomputed ([`windows`]).
    pub windows: usize,
    /// Site-wide day rows deleted because they left the retained days.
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

/// The outcome of one pass over a source: its report, or nothing when another worker held it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass<R = PassReport> {
    Done(R),
    /// Another worker holds the lease; nothing was written.
    Busy,
}

/// One pass over the views source.
pub async fn pass(pool: &PgPool, bounds: Bounds, clock: Clock) -> Result<Pass, Failure> {
    let holder = Uuid::new_v4();
    let result = run(pool, bounds, clock, holder).await;
    if let Err(failure) = result {
        record_failure(pool, bounds, SOURCE, holder, failure).await;
    }
    result
}

async fn run(pool: &PgPool, bounds: Bounds, clock: Clock, holder: Uuid) -> Result<Pass, Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let mut tx = begin(pool, bounds).await?;
    let claimed: Option<(OffsetDateTime, Option<OffsetDateTime>)> = sqlx::query_as(
        "UPDATE analytics_source_state
            SET lease_holder = $1, lease_until = now() + $2, attempted_at = now(), disabled_at = NULL
          WHERE source = (SELECT source FROM analytics_source_state
                           WHERE source = $3 AND (lease_until IS NULL OR lease_until < now())
                             FOR UPDATE SKIP LOCKED)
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
        if !holds(&mut tx, SOURCE, holder).await? {
            return Ok(Pass::Busy);
        }
        recompute(&mut tx, chunk).await.map_err(failed)?;
        tx.commit().await.map_err(failed)?;
        chunks += 1;
        tokio::task::yield_now().await;
    }

    let windows = windows(period::day_of(started));
    for window in &windows {
        let mut tx = begin(pool, bounds).await?;
        if !holds(&mut tx, SOURCE, holder).await? {
            return Ok(Pass::Busy);
        }
        recompute_window(&mut tx, *window).await.map_err(failed)?;
        tx.commit().await.map_err(failed)?;
        tokio::task::yield_now().await;
    }

    let mut tx = begin(pool, bounds).await?;
    if !holds(&mut tx, SOURCE, holder).await? {
        return Ok(Pass::Busy);
    }
    let oldest = period::oldest_retained(started);
    let purged = sqlx::query(PURGE_SQL)
        .bind(oldest)
        .bind(PURGE_BATCH)
        .bind(windows.iter().map(|w| w.last()).min())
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
        windows: windows.len(),
        purged,
    }))
}

/// A short transaction with the pass's bounds. Plans are custom: after five runs of the prepared
/// recompute, PostgreSQL's generic plan (dates unknown) made a 90-day pass 1.6 s instead of 1.0 s
/// at `large` (#1028 measurement), so every chunk is planned for its own dates. JIT is off: the
/// grouped recompute (#1031) costs enough for PostgreSQL to compile it with LLVM, which took about
/// 2 s at `medium` for a statement that runs in 0.3 s without it.
async fn begin(pool: &PgPool, bounds: Bounds) -> Result<Transaction<'static, Postgres>, Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let mut tx = pool.begin().await.map_err(failed)?;
    sqlx::query(
        "SELECT set_config('statement_timeout', $1, true), set_config('lock_timeout', $2, true),
                set_config('plan_cache_mode', 'force_custom_plan', true),
                set_config('jit', 'off', true)",
    )
    .bind(format!("{}ms", bounds.statement_timeout_ms))
    .bind(format!("{}ms", bounds.lock_timeout_ms))
    .execute(&mut *tx)
    .await
    .map_err(failed)?;
    Ok(tx)
}

/// Whether this pass still holds the lease of `source`; the row lock orders the chunks of
/// overlapping passes.
async fn holds(
    tx: &mut Transaction<'static, Postgres>,
    source: &str,
    holder: Uuid,
) -> Result<bool, Failure> {
    sqlx::query_scalar::<_, bool>(
        "SELECT true FROM analytics_source_state WHERE source = $1 AND lease_holder = $2 FOR UPDATE",
    )
    .bind(source)
    .bind(holder)
    .fetch_optional(&mut **tx)
    .await
    .map(|row| row.is_some())
    .map_err(|error| Failure::of(&error))
}

/// Expired rows of every day-keyed table (`$1` the oldest retained day, `$2` the batch of days)
/// and the content windows older than the pass needs (`$3`; none when no window was computed).
/// The count returned is the site-wide rows deleted.
const PURGE_SQL: &str = "
WITH expired AS MATERIALIZED (
    SELECT day FROM analytics_view_days WHERE day < $1 ORDER BY day LIMIT $2
),
old_groups AS (
    DELETE FROM analytics_view_group_days
     WHERE day IN (SELECT DISTINCT day FROM analytics_view_group_days WHERE day < $1
                    ORDER BY day LIMIT $2)
),
old_atoms AS (
    DELETE FROM analytics_view_atom_days
     WHERE day IN (SELECT DISTINCT day FROM analytics_view_atom_days WHERE day < $1
                    ORDER BY day LIMIT $2)
),
old_windows AS (
    DELETE FROM analytics_content_windows WHERE last_day < $3::date
)
DELETE FROM analytics_view_days WHERE day IN (SELECT day FROM expired)";

/// Replace the rows of `days` with the sums read at one statement's snapshot.
async fn recompute(
    tx: &mut Transaction<'static, Postgres>,
    days: DayRange,
) -> Result<(), sqlx::Error> {
    sqlx::query(CLEAR_GROUPS_SQL)
        .bind(days.first())
        .bind(days.last())
        .execute(&mut **tx)
        .await?;
    sqlx::query(RECOMPUTE_SQL)
        .bind(days.first())
        .bind(days.last())
        .execute(&mut **tx)
        .await
        .map(|_| ())
}

/// The group and atom rows of a day range, removed before [`RECOMPUTE_SQL`] writes the groups the
/// days have now: a group that lost its views (a work hidden or reclassified) leaves no row. Only
/// the lease holder writes, and [`holds`] orders the chunks of overlapping passes.
pub const CLEAR_GROUPS_SQL: &str = "
WITH cleared AS (DELETE FROM analytics_view_atom_days WHERE day BETWEEN $1 AND $2)
DELETE FROM analytics_view_group_days WHERE day BETWEEN $1 AND $2";

/// The rollup of one day range in one statement, hence one snapshot: every day of the range gets a
/// site row, zeros included, and every group and atom with views gets its row. Eligible works are
/// the owner's `readable_work_publications` (ANL-10), classified by `analytics_work_classes`.
/// Distinct authors are counted by grouping per author first (`v` per atom, `f` per main group),
/// so every level is a hash aggregate instead of one `count(DISTINCT)` sort of the range per table.
/// Atoms are keyed by a number given to each distinct class of the statement (`k`), never by the
/// theme array itself: sorting or hashing the range by `uuid[]` cost more than the rest together.
pub const RECOMPUTE_SQL: &str = "
WITH c AS MATERIALIZED (
    SELECT work_id, owner_id, form_id, themes,
           dense_rank() OVER (ORDER BY form_id NULLS FIRST, themes) AS k
      FROM analytics_work_classes
),
k AS MATERIALIZED (
    SELECT DISTINCT k, form_id, themes FROM c
),
v AS MATERIALIZED (
    SELECT d.day, c.k, c.form_id, c.owner_id,
           sum(d.views)::bigint AS views, count(*)::bigint AS works
      FROM work_view_days d
      JOIN c ON c.work_id = d.work_id
     WHERE d.day BETWEEN $1 AND $2
     GROUP BY d.day, c.k, c.form_id, c.owner_id
),
f AS MATERIALIZED (
    SELECT day, form_id, owner_id, sum(views)::bigint AS views, sum(works)::bigint AS works
      FROM v GROUP BY day, form_id, owner_id
),
site AS (
    INSERT INTO analytics_view_days (day, views, works, authors, computed_at)
    SELECT g.day::date, coalesce(a.views, 0), coalesce(a.works, 0), coalesce(a.authors, 0),
           statement_timestamp()
      FROM generate_series($1::date, $2::date, interval '1 day') AS g (day)
      LEFT JOIN (
          SELECT day, sum(views)::bigint AS views, sum(works)::bigint AS works,
                 count(*)::bigint AS authors
            FROM (SELECT day, owner_id, sum(views) AS views, sum(works) AS works
                    FROM f GROUP BY day, owner_id) AS o
           GROUP BY day
      ) AS a ON a.day = g.day::date
    ON CONFLICT (day) DO UPDATE
       SET views = EXCLUDED.views, works = EXCLUDED.works, authors = EXCLUDED.authors,
           computed_at = EXCLUDED.computed_at
     WHERE analytics_view_days.computed_at <= EXCLUDED.computed_at
),
forms AS (
    INSERT INTO analytics_view_group_days (day, facet, tag_id, views, works, authors, computed_at)
    SELECT day, 'form', form_id, sum(views)::bigint, sum(works)::bigint, count(*)::bigint,
           statement_timestamp()
      FROM f GROUP BY day, form_id
),
themes AS (
    INSERT INTO analytics_view_group_days (day, facet, tag_id, views, works, authors, computed_at)
    SELECT day, 'theme', id, sum(views)::bigint, sum(works)::bigint, count(*)::bigint,
           statement_timestamp()
      FROM (SELECT v.day, t.id, v.owner_id, sum(v.views) AS views, sum(v.works) AS works
              FROM v JOIN k ON k.k = v.k CROSS JOIN LATERAL unnest(k.themes) AS t (id)
             GROUP BY v.day, t.id, v.owner_id) AS o
     GROUP BY day, id
)
INSERT INTO analytics_view_atom_days (day, form_id, themes, views, works, authors, computed_at)
SELECT a.day, k.form_id, k.themes, a.views, a.works, a.authors, statement_timestamp()
  FROM (SELECT day, k, sum(views)::bigint AS views, sum(works)::bigint AS works,
               count(*)::bigint AS authors
          FROM v GROUP BY day, k) AS a
  JOIN k ON k.k = a.k";

/// The content windows a pass on Vietnam day `today` computes: the 7- and 30-day periods a request
/// may ask for until the next pass (ending yesterday, or today once midnight has passed), the
/// periods they are compared with, and today so far.
pub fn windows(today: time::Date) -> Vec<Window> {
    let mut out = Vec::new();
    for days in [7, 30] {
        for last in [today - Duration::days(1), today] {
            let current = Window::new(last, days);
            out.extend(current);
            out.extend(current.and_then(|window| window.previous()));
        }
    }
    out.extend(Window::new(today, 1));
    out.sort_unstable();
    out.dedup();
    out
}

/// Replace one content window with the values read at this statement's snapshot.
async fn recompute_window(
    tx: &mut Transaction<'static, Postgres>,
    window: Window,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM analytics_content_windows WHERE last_day = $1 AND days = $2")
        .bind(window.last())
        .bind(window.days())
        .execute(&mut **tx)
        .await?;
    sqlx::query(WINDOW_SQL)
        .bind(window.last())
        .bind(window.days())
        .bind(window.first())
        .bind(window.start())
        .bind(window.old_until())
        .bind(window.end())
        .execute(&mut **tx)
        .await
        .map(|_| ())
}

/// One content window (`$1` last day, `$2` length, `$3` first day; `$4`..`$6` the instants of its
/// start, of the ANL-M-06 cutoff and of its end). Eligible works are `readable_work_publications`
/// (ANL-10). A first publication is exact only with provenance `exact`; ANL-M-06 also accepts the
/// `legacy` pointer time, which the real first publication is never later than.
pub const WINDOW_SQL: &str = "
INSERT INTO analytics_content_windows (
    last_day, days, new_works, new_authors, inexact_works, viewed_works, viewed_views,
    viewed_authors, old_works, old_views, old_authors, other_authors, computed_at)
WITH e AS MATERIALIZED (
    SELECT p.work_id, w.owner_id, f.provenance, f.first_published_at, f.legacy_published_at
      FROM readable_work_publications p
      JOIN works w ON w.id = p.work_id
      LEFT JOIN work_first_publications f ON f.work_id = p.work_id
),
fresh AS (
    SELECT owner_id FROM e
     WHERE provenance = 'exact' AND first_published_at >= $4 AND first_published_at < $6
),
v AS MATERIALIZED (
    SELECT e.owner_id, s.views,
           coalesce(CASE e.provenance WHEN 'exact' THEN e.first_published_at
                                      WHEN 'legacy' THEN e.legacy_published_at END <= $5,
                    false) AS old
      FROM (SELECT work_id, sum(views)::bigint AS views FROM work_view_days
             WHERE day BETWEEN $3 AND $1 GROUP BY work_id) AS s
      JOIN e ON e.work_id = s.work_id
)
SELECT $1, $2,
       (SELECT count(*) FROM fresh),
       (SELECT count(DISTINCT owner_id) FROM fresh),
       (SELECT count(*) FROM e
         WHERE provenance = 'unknown' OR (provenance = 'legacy' AND legacy_published_at >= $4)),
       (SELECT count(*) FROM v),
       (SELECT coalesce(sum(views), 0)::bigint FROM v),
       (SELECT count(DISTINCT owner_id) FROM v),
       (SELECT count(*) FROM v WHERE old),
       (SELECT coalesce(sum(views), 0)::bigint FROM v WHERE old),
       (SELECT count(DISTINCT owner_id) FROM v WHERE old),
       (SELECT count(DISTINCT owner_id) FROM v WHERE NOT old),
       statement_timestamp()";

/// Best effort and bounded like the pass: a pass that cannot reach the database cannot record
/// that either. Only the failing holder can report an error. A released lease can mean
/// the job was disabled or a newer pass has already committed, including a lost ACK.
async fn record_failure(
    pool: &PgPool,
    bounds: Bounds,
    source: &'static str,
    holder: Uuid,
    failure: Failure,
) {
    let recorded: Result<(), Failure> = async {
        let failed = |error: sqlx::Error| Failure::of(&error);
        let mut tx = begin(pool, bounds).await?;
        sqlx::query(
            "UPDATE analytics_source_state
                SET failure = $3, failed_at = now(), lease_holder = NULL, lease_until = NULL
              WHERE source = $1 AND lease_holder = $2",
        )
        .bind(source)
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
            source,
            failure = failure.as_str(),
            recording = also.as_str(),
            "analytics failure could not be recorded"
        );
    }
}

/// Record that the worker runs with the job switched off, so the Staff read can say so. Every
/// source of the job is off. Revoke all outstanding leases in the same write: clearing
/// disabled_at on restart must not make a previous chunk or Identity reply valid again.
pub async fn mark_disabled(pool: &PgPool) -> Result<(), Failure> {
    sqlx::query(
        "UPDATE analytics_source_state SET disabled_at = now(), lease_holder = NULL, lease_until = NULL",
    )
        .execute(pool)
        .await
        .map(|_| ())
        .map_err(|error| Failure::of(&error))
}

/// An analytics source as the Staff read sees it (#1029).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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

/// Which group a [`GroupDay`] counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GroupKey {
    /// A main group: the form's catalog identity, or `None` for “Chưa phân loại”.
    Form(Option<Uuid>),
    /// A root theme's catalog identity.
    Theme(Uuid),
}

/// The views of one group on one Vietnam day and the works and authors behind them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupDay {
    pub day: time::Date,
    pub group: GroupKey,
    pub views: u64,
    pub works: u64,
    pub authors: u64,
}

/// The views of one day of the works that share one form and exactly one set of root themes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtomDay {
    pub day: time::Date,
    pub form: Option<Uuid>,
    /// Ascending, distinct; empty when the works carry no root theme.
    pub themes: Vec<Uuid>,
    pub views: u64,
    pub works: u64,
    pub authors: u64,
}

/// The current catalog label of a group's tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupLabel {
    pub tag: Uuid,
    pub label: String,
    pub slug: String,
}

/// What one Staff read of the views source saw, at one snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ViewsRead {
    pub source: SourceState,
    /// The rows of the requested days, oldest first; a day without a row was not computed.
    pub days: Vec<ViewDay>,
    /// The group rows of the requested days (#1031); a group without a row had no view that day.
    pub groups: Vec<GroupDay>,
    /// The atom rows of the requested days (#1031).
    pub atoms: Vec<AtomDay>,
    /// The labels of every tag the group rows name.
    pub labels: Vec<GroupLabel>,
}

/// One content window as computed (#1031; see [`WINDOW_SQL`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentWindow {
    pub window: Window,
    pub new_works: u64,
    pub new_authors: u64,
    pub inexact_works: u64,
    pub viewed_works: u64,
    pub viewed_views: u64,
    pub viewed_authors: u64,
    pub old_works: u64,
    pub old_views: u64,
    pub old_authors: u64,
    pub other_authors: u64,
}

/// What one Staff read of the content windows saw, at one snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContentRead {
    pub source: SourceState,
    /// The requested windows that the source has computed.
    pub windows: Vec<ContentWindow>,
}

impl Failure {
    fn parse(raw: &str) -> Option<Self> {
        match raw {
            "timeout" => Some(Self::Timeout),
            "lock" => Some(Self::Lock),
            "storage" => Some(Self::Storage),
            "identity" => Some(Self::Identity),
            _ => None,
        }
    }
}

/// A read-only repeatable-read transaction whose statements are bounded by
/// `statement_timeout_ms`: every Staff read sees one snapshot.
async fn read_only(
    pool: &PgPool,
    statement_timeout_ms: u32,
) -> Result<Transaction<'static, Postgres>, Failure> {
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
    Ok(tx)
}

/// A read-only repeatable-read transaction bounded by `statement_timeout_ms`, and the state of
/// `source` at its snapshot.
async fn read_snapshot(
    pool: &PgPool,
    source: &str,
    statement_timeout_ms: u32,
) -> Result<(Transaction<'static, Postgres>, SourceState), Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let mut tx = read_only(pool, statement_timeout_ms).await?;
    let (coverage_from, watermark, failure, job_disabled): (
        Option<OffsetDateTime>,
        Option<OffsetDateTime>,
        Option<String>,
        bool,
    ) = sqlx::query_as(
        "SELECT coverage_from, watermark, failure, disabled_at IS NOT NULL
           FROM analytics_source_state WHERE source = $1",
    )
    .bind(source)
    .fetch_optional(&mut *tx)
    .await
    .map_err(failed)?
    .ok_or(Failure::Storage)?;
    let source = SourceState {
        coverage_from,
        watermark,
        failure: match failure {
            Some(raw) => Some(Failure::parse(&raw).ok_or(Failure::Storage)?),
            None => None,
        },
        job_disabled,
    };
    Ok((tx, source))
}

fn count(value: i64) -> Result<u64, Failure> {
    u64::try_from(value).map_err(|_| Failure::Storage)
}

/// The Staff read of the views source (#1029, #1031): the source state, the site rows, the group
/// and atom rows of `days`, and the current labels of the tags they name, in one read-only
/// repeatable-read transaction bounded by `statement_timeout_ms`, so the rows and the watermark
/// they are judged by come from the same snapshot. Reads `analytics_*` and the public catalog's
/// labels (`tags`), nothing of a work, an author or a reader.
pub async fn read_views(
    pool: &PgPool,
    days: DayRange,
    statement_timeout_ms: u32,
) -> Result<ViewsRead, Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let (mut tx, source) = read_snapshot(pool, SOURCE, statement_timeout_ms).await?;
    let rows: Vec<(time::Date, i64, i64, i64)> = sqlx::query_as(
        "SELECT day, views, works, authors FROM analytics_view_days
          WHERE day BETWEEN $1 AND $2 ORDER BY day",
    )
    .bind(days.first())
    .bind(days.last())
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    let groups: Vec<(time::Date, String, Option<Uuid>, i64, i64, i64)> = sqlx::query_as(
        "SELECT day, facet, tag_id, views, works, authors FROM analytics_view_group_days
          WHERE day BETWEEN $1 AND $2 ORDER BY day, facet, tag_id NULLS FIRST",
    )
    .bind(days.first())
    .bind(days.last())
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    type AtomRow = (time::Date, Option<Uuid>, Vec<Uuid>, i64, i64, i64);
    let atoms: Vec<AtomRow> = sqlx::query_as(
        "SELECT day, form_id, themes, views, works, authors FROM analytics_view_atom_days
          WHERE day BETWEEN $1 AND $2 ORDER BY day, form_id NULLS FIRST, themes",
    )
    .bind(days.first())
    .bind(days.last())
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    let labels: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, label, slug FROM tags
          WHERE id IN (SELECT tag_id FROM analytics_view_group_days
                        WHERE day BETWEEN $1 AND $2 AND tag_id IS NOT NULL)
          ORDER BY id",
    )
    .bind(days.first())
    .bind(days.last())
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    Ok(ViewsRead {
        source,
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
        groups: groups
            .into_iter()
            .map(|(day, facet, tag, views, works, authors)| {
                let group = match (facet.as_str(), tag) {
                    ("form", tag) => GroupKey::Form(tag),
                    ("theme", Some(tag)) => GroupKey::Theme(tag),
                    _ => return Err(Failure::Storage),
                };
                Ok(GroupDay {
                    day,
                    group,
                    views: count(views)?,
                    works: count(works)?,
                    authors: count(authors)?,
                })
            })
            .collect::<Result<_, Failure>>()?,
        atoms: atoms
            .into_iter()
            .map(|(day, form, themes, views, works, authors)| {
                Ok(AtomDay {
                    day,
                    form,
                    themes,
                    views: count(views)?,
                    works: count(works)?,
                    authors: count(authors)?,
                })
            })
            .collect::<Result<_, Failure>>()?,
        labels: labels
            .into_iter()
            .map(|(tag, label, slug)| GroupLabel { tag, label, slug })
            .collect(),
    })
}

/// The Staff read of the content windows (#1031): the source state and the computed rows of
/// `windows`, at one read-only snapshot like [`read_views`]. Reads only `analytics_*`.
pub async fn read_content(
    pool: &PgPool,
    windows: &[Window],
    statement_timeout_ms: u32,
) -> Result<ContentRead, Failure> {
    let failed = |error: sqlx::Error| Failure::of(&error);
    let (mut tx, source) = read_snapshot(pool, SOURCE, statement_timeout_ms).await?;
    let lasts: Vec<time::Date> = windows.iter().map(|w| w.last()).collect();
    let lengths: Vec<i16> = windows.iter().map(|w| w.days()).collect();
    type Row = (
        time::Date,
        i16,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT c.last_day, c.days, c.new_works, c.new_authors, c.inexact_works, c.viewed_works,
                c.viewed_views, c.viewed_authors, c.old_works, c.old_views, c.old_authors,
                c.other_authors
           FROM analytics_content_windows c
           JOIN unnest($1::date[], $2::int2[]) AS w (last_day, days)
             ON w.last_day = c.last_day AND w.days = c.days
          ORDER BY c.days, c.last_day",
    )
    .bind(&lasts)
    .bind(&lengths)
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    let windows = rows
        .into_iter()
        .map(|row| {
            let (last, days, new_works, new_authors, inexact, viewed_works, viewed_views) =
                (row.0, row.1, row.2, row.3, row.4, row.5, row.6);
            let (viewed_authors, old_works, old_views, old_authors, other_authors) =
                (row.7, row.8, row.9, row.10, row.11);
            Ok(ContentWindow {
                window: Window::new(last, days).ok_or(Failure::Storage)?,
                new_works: count(new_works)?,
                new_authors: count(new_authors)?,
                inexact_works: count(inexact)?,
                viewed_works: count(viewed_works)?,
                viewed_views: count(viewed_views)?,
                viewed_authors: count(viewed_authors)?,
                old_works: count(old_works)?,
                old_views: count(old_views)?,
                old_authors: count(old_authors)?,
                other_authors: count(other_authors)?,
            })
        })
        .collect::<Result<_, Failure>>()?;
    Ok(ContentRead { source, windows })
}
