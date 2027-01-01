//! Each request sees one database snapshot of current authority, coverage and derived data.
use super::{PgStore, error::classify};
use crate::application::reputation::{
    BoardPage, BoardValue, CurrentScore, Entry, RatingRank, ReadError,
};
use crate::domain::reputation::{
    board::{BOARD_SIZE, Board, PAGE_MAX},
    calendar::{Calendar, first_full_period, period_of},
    formula::{FormulaVersion, ScoreMicros},
};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgConnection};
use time::OffsetDateTime;

#[derive(FromRow)]
struct ReadState {
    active: bool,
    handles_ready: bool,
    ready_at: Option<OffsetDateTime>,
    week_start: Option<i64>,
    month_start: Option<i64>,
    history_from: Option<OffsetDateTime>,
    history_until: Option<OffsetDateTime>,
    visibility: i64,
    observed_at: OffsetDateTime,
    pending_authority: bool,
}
async fn state(conn: &mut PgConnection) -> Result<ReadState, ReadError> {
    let state:ReadState=sqlx::query_as("SELECT a.active,h.ready AS handles_ready,r.ready_at,r.week_start,r.month_start,
        s.history_from,s.history_until,s.visibility,statement_timestamp() AS observed_at,
        EXISTS(SELECT FROM reputation_events WHERE kind IN ('work','comment','principal')) AS pending_authority
        FROM reputation_activation a CROSS JOIN author_handle_rollout h CROSS JOIN reputation_readiness r
        CROSS JOIN reputation_statistics_state s")
        .fetch_one(conn).await.map_err(classify)?;
    if !state.active {
        return Err(ReadError::Disabled);
    }
    if !state.handles_ready || state.ready_at.is_none() {
        return Err(ReadError::Unavailable);
    }
    Ok(state)
}

pub const SCORE_SQL: &str = "SELECT a0.active,h.ready AS handles_ready,r.ready_at,s.history_until,
    n.handle IS NOT NULL AS found, EXISTS(SELECT FROM reputation_events WHERE kind IN ('work','comment','principal')) AS pending_authority,
    EXISTS(SELECT FROM account_deletions d WHERE d.principal_id=n.principal_id) AS deleted,
    a.current_handle IS NULL AS retired,
    a.current_handle=$1 AND EXISTS(SELECT FROM reputation_visible_recipients v WHERE v.principal_id=n.principal_id) AS visible,
    (EXISTS(SELECT FROM reputation_events e WHERE e.recipient_id=n.principal_id) OR
     EXISTS(SELECT FROM reputation_entitlements e WHERE e.recipient_id=n.principal_id AND maturity_due_at<=statement_timestamp())) AS pending,
    p.score_micros, p.updated_at
    FROM reputation_activation a0 CROSS JOIN author_handle_rollout h CROSS JOIN reputation_readiness r
    CROSS JOIN reputation_statistics_state s LEFT JOIN author_handle_names n ON n.handle=$1
    LEFT JOIN author_profiles a ON a.principal_id=n.principal_id LEFT JOIN reputation_profiles p ON p.principal_id=n.principal_id";

#[derive(FromRow)]
struct ScoreRow {
    active: bool,
    handles_ready: bool,
    ready_at: Option<OffsetDateTime>,
    history_until: Option<OffsetDateTime>,
    found: bool,
    pending_authority: bool,
    deleted: bool,
    retired: bool,
    visible: Option<bool>,
    pending: bool,
    score_micros: Option<i64>,
    updated_at: Option<OffsetDateTime>,
}
fn display(score: i64) -> Result<i64, ReadError> {
    ScoreMicros::from_stored(score)
        .map(|s| s.display())
        .ok_or(ReadError::Unavailable)
}

pub const ENTRIES_SQL: &str =
    "SELECT visible.current_handle,visible.display_name,visible.avatar_id,e.score,e.rating_micros FROM reputation_board_entries e
    CROSS JOIN LATERAL (SELECT v.current_handle,p.display_name,p.avatar_id FROM reputation_visible_handles v
        JOIN public_author_attribution p ON p.id=v.principal_id
        WHERE v.principal_id=e.principal_id LIMIT 1) visible
    WHERE e.calendar=$1 AND e.period=$2 AND e.board=$3 AND e.generation=$4
    ORDER BY e.rank LIMIT $5";

#[derive(FromRow)]
struct Generation {
    generation: i64,
    as_of: OffsetDateTime,
    closed: bool,
    ends_at: OffsetDateTime,
    candidates: i32,
    visibility: i64,
    stale: bool,
    version: i32,
    correction_revision: i64,
    pending_at_snapshot: bool,
}

impl PgStore {
    pub async fn reputation_score(&self, handle: &str) -> Result<CurrentScore, ReadError> {
        let mut tx = self
            .pool()
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await
            .map_err(classify)?;
        let row: ScoreRow = sqlx::query_as(SCORE_SQL)
            .bind(handle)
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
        if !row.active {
            return Err(ReadError::Disabled);
        }
        if !row.handles_ready || row.ready_at.is_none() {
            return Err(ReadError::Unavailable);
        }
        if !row.found {
            return Err(ReadError::Missing);
        }
        if row.deleted || row.retired {
            return Err(ReadError::Deleted);
        }
        if row.visible != Some(true) {
            return Err(ReadError::Forbidden);
        }
        if row.history_until.is_some() || row.pending_authority || row.pending {
            return Err(ReadError::Unavailable);
        }
        let score = match row.score_micros {
            Some(raw) => display(raw)?,
            None => ScoreMicros::BASELINE.display(),
        };
        let as_of = row
            .updated_at
            .or(row.ready_at)
            .ok_or(ReadError::Unavailable)?;
        let rating_rank = Self::reputation_rating_rank(&mut tx, handle).await;
        tx.commit().await.map_err(classify)?;
        Ok(CurrentScore {
            state: "ready",
            score,
            formula_version: FormulaVersion::CURRENT.get(),
            as_of,
            rating_rank,
        })
    }

    /// The profile's link opens the open week of the rating board. Read that same board, with
    /// all of its gates, and count the author among the authors it shows. Any refusal of the
    /// board proves nothing about the author, so it is `Unavailable`, never `Unranked`.
    async fn reputation_rating_rank(conn: &mut PgConnection, handle: &str) -> RatingRank {
        let page =
            match Self::board_in(conn, Board::Rating, Calendar::Week, None, PAGE_MAX, None).await {
                Ok(page) if page.next_cursor.is_none() => page,
                Ok(_) => return RatingRank::Unavailable,
                Err(ReadError::Store(error)) => {
                    tracing::warn!(error = %error.for_log(), "reputation rank read failed");
                    return RatingRank::Unavailable;
                }
                Err(_) => return RatingRank::Unavailable,
            };
        match page.entries.iter().position(|entry| entry.handle == handle) {
            Some(index) => {
                u8::try_from(index + 1).map_or(RatingRank::Unavailable, RatingRank::Ranked)
            }
            None => RatingRank::Unranked,
        }
    }

    pub async fn reputation_board(
        &self,
        board: Board,
        calendar: Calendar,
        period: Option<i64>,
        limit: usize,
        cursor: Option<&str>,
    ) -> Result<BoardPage, ReadError> {
        if !(1..=PAGE_MAX).contains(&limit) {
            return Err(ReadError::Invalid);
        }
        let mut tx = self
            .pool()
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await
            .map_err(classify)?;
        let page = Self::board_in(&mut tx, board, calendar, period, limit, cursor).await?;
        tx.commit().await.map_err(classify)?;
        Ok(page)
    }

    // Both routes apply the same board gates within the caller's authority snapshot.
    async fn board_in(
        conn: &mut PgConnection,
        board: Board,
        calendar: Calendar,
        period: Option<i64>,
        limit: usize,
        cursor: Option<&str>,
    ) -> Result<BoardPage, ReadError> {
        let state = state(conn).await?;
        let open = period_of(calendar, state.observed_at).get();
        let period = period.unwrap_or(open);
        if period > open {
            return Err(ReadError::Invalid);
        }
        if period < open - calendar.retained() {
            return Err(ReadError::Expired);
        }
        let initial = match calendar {
            Calendar::Week => state.week_start,
            Calendar::Month => state.month_start,
        }
        .ok_or(ReadError::Unavailable)?;
        let first = state.history_from.map_or(initial, |at| {
            initial.max(first_full_period(calendar, at).get())
        });
        let cal = calendar.as_str();
        if period < first
            || state
                .history_until
                .is_some_and(|at| period >= period_of(calendar, at).get())
            || sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT FROM reputation_period_gaps WHERE calendar=$1 AND period=$2)",
            )
            .bind(cal)
            .bind(period)
            .fetch_one(&mut *conn)
            .await
            .map_err(classify)?
        {
            return Err(ReadError::Incomplete);
        }
        if state.pending_authority {
            return Err(ReadError::Unavailable);
        }
        let name = board.as_str();
        let g:Generation=sqlx::query_as("SELECT g.generation,g.as_of,g.closed,p.ends_at,g.candidates,g.visibility,p.stale,p.version,
            coalesce((SELECT id FROM reputation_corrections ORDER BY id DESC LIMIT 1),0) AS correction_revision,
            EXISTS(SELECT FROM reputation_events WHERE accepted_at < cutoff.boundary)
              OR EXISTS(SELECT FROM reputation_entitlements WHERE maturity_due_at < cutoff.boundary) AS pending_at_snapshot
            FROM reputation_periods p JOIN reputation_board_generations g USING(calendar,period)
            CROSS JOIN LATERAL (SELECT CASE WHEN g.closed THEN g.as_of ELSE g.as_of + interval '1 microsecond' END AS boundary) cutoff
            WHERE p.calendar=$1 AND p.period=$2 AND g.board=$3 ORDER BY g.generation DESC LIMIT 1")
            .bind(cal).bind(period).bind(name).fetch_optional(&mut *conn).await.map_err(classify)?.ok_or(ReadError::Unavailable)?;
        if g.visibility != state.visibility
            || g.stale
            || g.closed != (period < open)
            || (g.closed && i64::from(g.version) != g.generation)
        {
            return Err(ReadError::Incomplete);
        }
        // A source transaction may commit after snapshot creation with an earlier accepted clock.
        // Closed periods exclude their end. An open snapshot includes changes at its as_of.
        if g.pending_at_snapshot {
            return Err(ReadError::Unavailable);
        }
        let scope = format!(
            "reputation.v1.{name}.{cal}.{period}.{}.{}.{}",
            g.generation, g.version, g.visibility
        );
        let snapshot = Sha256::digest(scope.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let start = match cursor {
            None => 0,
            Some(raw) => raw
                .rsplit_once('~')
                .filter(|(id, _)| *id == snapshot)
                .and_then(|(_, n)| n.parse::<usize>().ok())
                .filter(|&n| n > 0 && n < BOARD_SIZE)
                .ok_or(ReadError::StaleCursor)?,
        };
        type BoardEntryRow = (String, String, Option<String>, i64, Option<i64>);
        let rows: Vec<BoardEntryRow> = sqlx::query_as(ENTRIES_SQL)
            .bind(cal)
            .bind(period)
            .bind(name)
            .bind(g.generation)
            .bind(BOARD_SIZE as i64)
            .fetch_all(&mut *conn)
            .await
            .map_err(classify)?;
        if rows.len() != BOARD_SIZE.min(g.candidates as usize) {
            return Err(ReadError::Incomplete);
        }
        // Qualify the whole visible cut before serving even the first page of a legacy snapshot.
        if board == Board::Growth && !g.closed && rows.iter().any(|row| row.4.is_none()) {
            return Err(ReadError::Unavailable);
        }
        if start != 0 && start >= rows.len() {
            return Err(ReadError::StaleCursor);
        }
        let end = (start + limit).min(rows.len());
        let next_cursor = (end < rows.len()).then(|| format!("{snapshot}~{end}"));
        let entries = rows
            .into_iter()
            .skip(start)
            .take(limit)
            .map(|(handle, pen_name, avatar_id, raw, rating)| {
                let value = match board {
                    Board::Rating => BoardValue::Rating {
                        score: display(raw)?,
                    },
                    Board::Growth => BoardValue::Growth {
                        growth_tenths: raw,
                        score: rating.map(display).transpose()?,
                    },
                };
                Ok(Entry {
                    handle,
                    pen_name,
                    avatar: crate::application::profile::AvatarRef::resolve(avatar_id.as_deref()),
                    value,
                })
            })
            .collect::<Result<_, ReadError>>()?;
        Ok(BoardPage {
            snapshot,
            board: name,
            calendar: cal,
            period,
            generation: g.generation,
            version: g.version,
            formula_version: FormulaVersion::CURRENT.get(),
            eligibility_policy_version: 1,
            metric_version: 1,
            correction_revision: g.correction_revision,
            as_of: g.as_of,
            period_ends_at: g.ends_at,
            coverage: "complete",
            entries,
            next_cursor,
        })
    }
}
