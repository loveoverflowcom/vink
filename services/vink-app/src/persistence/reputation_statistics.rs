//! Ấn weekly/monthly boards (#647; Q09/Q10/Q15/Q17/Q29/Q43/Q44,
//! `migrations/20261210000000_reputation_statistics.sql`). Admission, growth and order come from
//! [`crate::domain::reputation::board`] and the formula; this module reads one REPEATABLE READ
//! snapshot of the projection and writes immutable board generations.
//!
//! - **Open period:** a snapshot generation at most every [`SNAPSHOT_EVERY`]: Top Rating from
//!   current profiles, Top Growth from the open period's ledger.
//! - **Closed period:** once it ended [`GRACE`] ago and no queued event precedes its end, Top
//!   Rating as of the end (current counts minus the changes accepted at or after the end, for the
//!   whole population) and Top Growth from its ledger. A stale period (late event, correction,
//!   deletion, suspension) gets a new version built the same way, never patched from the reserve.
//! - Each generation keeps the board plus the reserve ([`BOARD_SIZE`] + [`CLOSED_RESERVE`]).
//!   Bots, suspended and deleted recipients are left out when building; readers recheck at read
//!   time.
//! - **Retention:** the open period and 52 weeks / 12 months closed; older generations, periods,
//!   ledger rows and current-log rows are deleted.

use std::collections::BTreeMap;

use sqlx::postgres::PgPool;
use sqlx::{Postgres, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::discussion::integrity;
use super::postgres::classify;
use crate::application::ports::StoreError;
use crate::domain::ids::PrincipalId;
use crate::domain::reputation::board::{
    BOARD_SIZE, CLOSED_RESERVE, GrowthKey, GrowthQualification, RatingKey, rating_admits,
};
use crate::domain::reputation::calendar::{
    Calendar, PeriodIndex, first_full_period, period_end, period_of, period_start,
};
use crate::domain::reputation::formula::{ComponentCount, GrowthTenths, ScoreMicros, score_v1};

use super::reputation_projection::PROJECTION_LOCK;
/// A period closes this long after its end, for transactions that started before it.
pub const GRACE: Duration = Duration::minutes(10);
/// Q44: open snapshot target cadence (measured, not an SLA).
pub const SNAPSHOT_EVERY: Duration = Duration::minutes(5);
/// Stale closed periods rebuilt per refresh.
const REBUILDS_PER_REFRESH: i64 = 10;
const KEEP: usize = BOARD_SIZE + CLOSED_RESERVE;

pub use crate::domain::reputation::board::Board;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RefreshReport {
    pub closed: usize,
    pub rebuilt: usize,
    pub snapshots: usize,
    pub purged_periods: u64,
}

/// Candidates in canonical order, with how many were admitted before the cut.
struct Built {
    entries: Vec<(Uuid, i64)>,
    candidates: usize,
}

/// Open snapshots can read the canonical score already materialized by the projection.
async fn current_rating(tx: &mut Transaction<'_, Postgres>) -> Result<Built, StoreError> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT p.principal_id,p.score_micros FROM reputation_profiles p
          JOIN reputation_visible_recipients v USING(principal_id)
         WHERE impact > 0 OR contribution > 0
         ORDER BY score_micros DESC, p.principal_id LIMIT $1",
    )
    .bind(KEEP as i64)
    .fetch_all(&mut **tx)
    .await
    .map_err(classify)?;
    Ok(Built {
        candidates: rows.len(),
        entries: rows,
    })
}

/// Top Rating as of the exclusive end of a closed period.
async fn rating(
    tx: &mut Transaction<'_, Postgres>,
    at: OffsetDateTime,
) -> Result<Built, StoreError> {
    let rows: Vec<(Uuid, i64, i64)> = sqlx::query_as(
        "SELECT p.principal_id,
                p.impact - coalesce(sum(l.delta) FILTER (WHERE l.component = 'impact'), 0),
                p.contribution - coalesce(sum(l.delta) FILTER (WHERE l.component = 'contribution'), 0)
           FROM reputation_profiles p
           LEFT JOIN reputation_current_log l
                  ON l.recipient_id = p.principal_id AND l.accepted_at >= $1
           JOIN reputation_visible_recipients v ON v.principal_id = p.principal_id
          GROUP BY p.principal_id, p.impact, p.contribution",
    )
    .bind(at)
    .fetch_all(&mut **tx)
    .await
    .map_err(classify)?;
    let mut keys = Vec::new();
    for (principal, impact, contribution) in rows {
        let count = |raw: i64| {
            ComponentCount::from_stored(raw).map_err(|_| integrity("as-of count", principal))
        };
        let (impact, contribution) = (count(impact)?, count(contribution)?);
        if rating_admits(impact, contribution) {
            keys.push(RatingKey {
                score: score_v1(impact, contribution),
                principal: PrincipalId::from_uuid(principal),
            });
        }
    }
    keys.sort();
    let candidates = keys.len();
    Ok(Built {
        entries: keys
            .into_iter()
            .take(KEEP)
            .map(|key| (key.principal.as_uuid(), key.score.get()))
            .collect(),
        candidates,
    })
}

/// Top Growth of one period from its ledger (Q28, Q43).
async fn growth(
    tx: &mut Transaction<'_, Postgres>,
    calendar: Calendar,
    period: PeriodIndex,
) -> Result<Built, StoreError> {
    let rows: Vec<(Uuid, bool, i64, i64)> = sqlx::query_as(
        "SELECT l.recipient_id,
                NOT EXISTS (SELECT FROM account_deletions d WHERE d.principal_id = l.actor_id)
                AND NOT EXISTS (SELECT FROM reputation_principal_facts f WHERE f.principal_id = l.actor_id AND f.deleted),
                coalesce(sum(l.net) FILTER (WHERE l.component = 'impact'), 0)::bigint,
                coalesce(sum(l.net) FILTER (WHERE l.component = 'contribution'), 0)::bigint
           FROM reputation_ledger l
           JOIN reputation_visible_recipients v ON v.principal_id = l.recipient_id
          WHERE l.calendar = $1 AND l.period = $2
          GROUP BY l.recipient_id, l.actor_id",
    )
    .bind(calendar.as_str())
    .bind(period.get())
    .fetch_all(&mut **tx)
    .await
    .map_err(classify)?;
    let mut per_recipient: BTreeMap<Uuid, GrowthQualification> = BTreeMap::new();
    for (recipient, eligible, impact, contribution) in rows {
        let net = GrowthTenths::of(impact, contribution)
            .map_err(|_| integrity("growth overflow", recipient))?;
        per_recipient
            .entry(recipient)
            .or_insert(GrowthQualification::EMPTY)
            .add_actor(net, eligible)
            .map_err(|_| integrity("growth overflow", recipient))?;
    }
    let mut keys = Vec::new();
    for (recipient, qualification) in per_recipient {
        if qualification.admits() {
            keys.push(GrowthKey {
                growth: qualification.total,
                principal: PrincipalId::from_uuid(recipient),
            });
        }
    }
    keys.sort();
    let candidates = keys.len();
    Ok(Built {
        entries: keys
            .into_iter()
            .take(KEEP)
            .map(|key| (key.principal.as_uuid(), key.growth.get()))
            .collect(),
        candidates,
    })
}

async fn write_generation(
    tx: &mut Transaction<'_, Postgres>,
    calendar: Calendar,
    period: PeriodIndex,
    board: Board,
    as_of: OffsetDateTime,
    closed: bool,
    built: Built,
) -> Result<i64, StoreError> {
    let generation: i64 = sqlx::query_scalar(
        "SELECT coalesce(max(generation), 0) + 1 FROM reputation_board_generations
          WHERE calendar = $1 AND period = $2 AND board = $3",
    )
    .bind(calendar.as_str())
    .bind(period.get())
    .bind(board.as_str())
    .fetch_one(&mut **tx)
    .await
    .map_err(classify)?;
    sqlx::query(
        "INSERT INTO reputation_board_generations
                (calendar, period, board, generation, as_of, closed, candidates, visibility)
         SELECT $1, $2, $3, $4, $5, $6, $7, visibility FROM reputation_statistics_state",
    )
    .bind(calendar.as_str())
    .bind(period.get())
    .bind(board.as_str())
    .bind(generation)
    .bind(as_of)
    .bind(closed)
    .bind(i32::try_from(built.candidates).unwrap_or(i32::MAX))
    .execute(&mut **tx)
    .await
    .map_err(classify)?;
    let ranks: Vec<i32> = (1..=i32::try_from(built.entries.len()).unwrap_or(0)).collect();
    let principals: Vec<Uuid> = built.entries.iter().map(|(p, _)| *p).collect();
    let scores: Vec<i64> = built.entries.iter().map(|(_, s)| *s).collect();
    sqlx::query(
        "INSERT INTO reputation_board_entries
                (calendar, period, board, generation, rank, principal_id, score, rating_micros)
         SELECT $1, $2, $3, $4, r, p, s,
                CASE WHEN $8 THEN coalesce((SELECT profile.score_micros FROM reputation_profiles profile
                                             WHERE profile.principal_id=t.p), $9::bigint) END
           FROM unnest($5::int[], $6::uuid[], $7::bigint[]) AS t(r, p, s)",
    )
    .bind(calendar.as_str())
    .bind(period.get())
    .bind(board.as_str())
    .bind(generation)
    .bind(&ranks)
    .bind(&principals)
    .bind(&scores)
    .bind(board == Board::Growth && !closed)
    .bind(ScoreMicros::BASELINE.get())
    .execute(&mut **tx)
    .await
    .map_err(classify)?;
    Ok(generation)
}

/// Builds both boards of a closed period as of its end.
async fn close(
    tx: &mut Transaction<'_, Postgres>,
    calendar: Calendar,
    period: PeriodIndex,
    ends_at: OffsetDateTime,
) -> Result<i64, StoreError> {
    let rating = rating(tx, ends_at).await?;
    let version =
        write_generation(tx, calendar, period, Board::Rating, ends_at, true, rating).await?;
    let growth = growth(tx, calendar, period).await?;
    write_generation(tx, calendar, period, Board::Growth, ends_at, true, growth).await?;
    Ok(version)
}

async fn pending_before(
    tx: &mut Transaction<'_, Postgres>,
    ends_at: OffsetDateTime,
) -> Result<bool, StoreError> {
    sqlx::query_scalar(
                "SELECT EXISTS (SELECT FROM reputation_events WHERE accepted_at < $1)
                     OR EXISTS (SELECT FROM reputation_entitlements e JOIN principals p ON p.id=e.actor_id
                          LEFT JOIN reputation_principal_facts f ON f.principal_id=e.actor_id
                         WHERE NOT e.terminal AND NOT e.effective AND f.matured_at IS NULL
                           AND p.created_at + interval '168 hours' < $1)",
            )
            .bind(ends_at)
            .fetch_one(&mut **tx)
            .await
            .map_err(classify)
}

/// One statistics pass. Returns `None` when another pass holds the lock or the projection is not
/// ready. `force_snapshot` builds open snapshots regardless of cadence.
pub async fn refresh(
    pool: &PgPool,
    force_snapshot: bool,
) -> Result<Option<RefreshReport>, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock($1)")
        .bind(PROJECTION_LOCK)
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    if !locked {
        return Ok(None);
    }
    let coverage: (Option<i64>, Option<i64>, Option<OffsetDateTime>, Option<OffsetDateTime>) =
        sqlx::query_as("SELECT week_start, month_start, history_from, history_until FROM reputation_statistics_coverage")
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
    let (Some(week_start), Some(month_start), history_from, history_until) = coverage else {
        return Ok(None);
    };
    let now: OffsetDateTime = sqlx::query_scalar("SELECT now()")
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    let mut report = RefreshReport::default();
    let mut oldest_kept: Option<OffsetDateTime> = None;
    for (calendar, start) in [
        (Calendar::Week, PeriodIndex::new(week_start)),
        (Calendar::Month, PeriodIndex::new(month_start)),
    ] {
        let start = history_from.map_or(start, |at| start.max(first_full_period(calendar, at)));
        let open = period_of(calendar, now);
        let oldest = PeriodIndex::new(open.get() - calendar.retained());
        let first = if start > oldest { start } else { oldest };
        let last_covered = history_until.map_or(open, |gap| {
            PeriodIndex::new(period_of(calendar, gap).get() - 1)
        });
        let mut p = first;
        while p <= open.min(last_covered) {
            let (Some(starts_at), Some(ends_at)) =
                (period_start(calendar, p), period_end(calendar, p))
            else {
                return Err(integrity("period outside the calendar", p.get()));
            };
            sqlx::query(
                "INSERT INTO reputation_periods (calendar, period, starts_at, ends_at)
                 VALUES ($1, $2, $3, $4) ON CONFLICT (calendar, period) DO NOTHING",
            )
            .bind(calendar.as_str())
            .bind(p.get())
            .bind(starts_at)
            .bind(ends_at)
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
            p = p.next();
        }
        if let Some(kept) = period_start(calendar, oldest) {
            oldest_kept = Some(oldest_kept.map_or(kept, |o| o.min(kept)));
        }
        let due: Vec<(i64, OffsetDateTime, bool)> = sqlx::query_as(
            "SELECT period, ends_at, closed_at IS NOT NULL FROM reputation_periods p
              WHERE calendar = $1 AND period < $2 AND period BETWEEN $5 AND $6
                AND NOT EXISTS (SELECT FROM reputation_period_gaps x WHERE x.calendar=p.calendar AND x.period=p.period)
                AND ((closed_at IS NULL AND ends_at <= $3) OR stale OR EXISTS (
                    SELECT FROM reputation_board_generations g CROSS JOIN reputation_statistics_state s
                     WHERE g.calendar=p.calendar AND g.period=p.period AND g.board='rating'
                       AND g.generation=p.version AND g.closed AND g.visibility <> s.visibility))
              ORDER BY period LIMIT $4",
        )
        .bind(calendar.as_str())
        .bind(open.get())
        .bind(now - GRACE)
        .bind(REBUILDS_PER_REFRESH)
        .bind(first.get())
        .bind(last_covered.get())
        .fetch_all(&mut *tx)
        .await
        .map_err(classify)?;
        for (period, ends_at, was_closed) in due {
            // Events accepted before the end and not applied yet would change it: wait.
            if pending_before(&mut tx, ends_at).await? {
                continue;
            }
            let period = PeriodIndex::new(period);
            let version = close(&mut tx, calendar, period, ends_at).await?;
            sqlx::query(
                "UPDATE reputation_periods SET closed_at = $3, version = $4, stale = false
                  WHERE calendar = $1 AND period = $2",
            )
            .bind(calendar.as_str())
            .bind(period.get())
            .bind(now)
            .bind(i32::try_from(version).unwrap_or(i32::MAX))
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
            if was_closed {
                report.rebuilt += 1;
            } else {
                report.closed += 1;
            }
        }
        if open >= start && open <= last_covered {
            let (last, gap): (Option<OffsetDateTime>, bool) = sqlx::query_as(
                "SELECT CASE WHEN NOT EXISTS (SELECT FROM reputation_periods WHERE calendar=$1 AND period=$2 AND stale) THEN max(as_of) END, EXISTS (SELECT FROM reputation_period_gaps WHERE calendar=$1 AND period=$2)
                 FROM reputation_board_generations
                  WHERE calendar = $1 AND period = $2 AND NOT closed
                    AND visibility = (SELECT visibility FROM reputation_statistics_state)",
            )
            .bind(calendar.as_str())
            .bind(open.get())
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
            if !gap
                && (force_snapshot || last.is_none_or(|last| now - last >= SNAPSHOT_EVERY))
                && !pending_before(&mut tx, now + Duration::microseconds(1)).await?
            {
                let rating = current_rating(&mut tx).await?;
                write_generation(&mut tx, calendar, open, Board::Rating, now, false, rating)
                    .await?;
                let growth = growth(&mut tx, calendar, open).await?;
                write_generation(&mut tx, calendar, open, Board::Growth, now, false, growth)
                    .await?;
                sqlx::query("UPDATE reputation_periods SET open_snapshot_at=$3, stale=false WHERE calendar=$1 AND period=$2")
                    .bind(calendar.as_str()).bind(open.get()).bind(now).execute(&mut *tx).await.map_err(classify)?;
                report.snapshots += 1;
            }
        }
        // Retention (Q15): nothing older than the retained closed periods is served or kept.
        for statement in [
            "DELETE FROM reputation_period_gaps WHERE ctid IN (SELECT ctid FROM reputation_period_gaps WHERE calendar=$1 AND period<$2 LIMIT 64)",
            "DELETE FROM reputation_board_generations WHERE ctid IN (SELECT ctid FROM reputation_board_generations WHERE calendar = $1 AND period < $2 LIMIT 32)",
            "DELETE FROM reputation_ledger WHERE ctid IN (SELECT ctid FROM reputation_ledger WHERE calendar = $1 AND period < $2 LIMIT 2000)",
        ] {
            sqlx::query(statement)
                .bind(calendar.as_str())
                .bind(oldest.get())
                .execute(&mut *tx)
                .await
                .map_err(classify)?;
        }
        report.purged_periods += sqlx::query(
            "DELETE FROM reputation_periods WHERE ctid IN (SELECT ctid FROM reputation_periods WHERE calendar = $1 AND period < $2 LIMIT 64)",
        )
        .bind(calendar.as_str())
        .bind(oldest.get())
        .execute(&mut *tx)
        .await
        .map_err(classify)?
        .rows_affected();
    }
    // Old open snapshots: keep the newest two per board and period.
    sqlx::query(
        "DELETE FROM reputation_board_generations WHERE ctid IN (
           SELECT g.ctid FROM reputation_board_generations g
            WHERE EXISTS (SELECT 1 FROM reputation_board_generations h
                           WHERE h.calendar = g.calendar AND h.period = g.period AND h.board = g.board
                             AND h.generation > g.generation AND (h.closed OR h.generation > g.generation + 1))
            LIMIT 32)",
    )
    .execute(&mut *tx)
    .await
    .map_err(classify)?;
    if let Some(kept) = oldest_kept {
        sqlx::query("DELETE FROM reputation_current_log WHERE id IN (SELECT id FROM reputation_current_log WHERE accepted_at < $1 ORDER BY accepted_at LIMIT 2000)")
            .bind(kept)
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
    }
    tx.commit().await.map_err(classify)?;
    Ok(Some(report))
}
