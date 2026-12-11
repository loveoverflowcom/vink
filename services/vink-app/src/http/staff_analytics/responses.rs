//! ANL-M-07..09 (#1032): the Top tables by Thấm and by public comments, and the root comments
//! and replies of the period that are still public, from the job's `responses` source.
//!
//! **Top tables.** A Top table is a current number at the source's watermark, not a sum over the
//! period: it has the same rows whatever the period, is never compared, and its status comes from
//! [`reading::assess_current`]. The read keeps only the candidates still eligible at its snapshot
//! (`TopCandidate::title`), ranks them with [`top::rank`] and cuts at [`TOP_ROWS`]. When the job's
//! list ran out before ten survived, rows may be missing until the next pass: the table is
//! `partial` without a span ([`top::exact`]). Rows name a work and its current public title and
//! carry only the table's unit: no view count, no author, no endorser, no comment.
//!
//! **Comments of the period.** Root comments and replies public now that were created in the
//! period, summed over the job's days like the views (each day judged by the source's coverage
//! and watermark), compared with the previous period. Site-wide counts that name nobody: not
//! hidden (dictionary ANL-M-09). A day the source claims to cover without a row makes the block's
//! counts `unavailable` (`inconsistent`).

use std::collections::BTreeMap;

use time::{Date, OffsetDateTime};

use super::dto::{
    ChangeDto, CountDto, ReasonDto, ResponsesBlockDto, SourceFacts, StatusDto, TableDto, TopRowDto,
};
use super::views::{day_period, days_of, source_of};
use crate::domain::analytics::compare::compare;
use crate::domain::analytics::period::Period;
use crate::domain::analytics::reading::{self, Cell, Source, Status};
use crate::domain::analytics::top::{self, TOP_ROWS, TopUnit};
use crate::persistence::analytics::responses::{Board, CommentDay, ResponsesRead, TopCandidate};

/// What the handler obtained for the responses block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ResponsesInput {
    /// The server does not serve analytics numbers; nothing was read.
    Off,
    /// This read did not complete.
    Failed(ReasonDto),
    Read(ResponsesRead),
}

pub(super) fn block(
    period: Period,
    input: &ResponsesInput,
    now: OffsetDateTime,
) -> ResponsesBlockDto {
    let read = match input {
        ResponsesInput::Off => {
            let facts = SourceFacts {
                reason: Some(ReasonDto::ServingDisabled),
                ..SourceFacts::default()
            };
            return uniform(period, Status::Disabled, facts);
        }
        ResponsesInput::Failed(reason) => {
            let facts = SourceFacts {
                reason: Some(*reason),
                ..SourceFacts::default()
            };
            return uniform(period, Status::Unavailable, facts);
        }
        ResponsesInput::Read(read) => read,
    };
    let (source, facts) = source_of(&read.source);
    let (root_comments, replies) =
        comments(period, source, facts, read, now).unwrap_or_else(|| {
            let facts = SourceFacts {
                reason: Some(ReasonDto::Inconsistent),
                ..facts
            };
            let missing = Cell::<u64>::without_value(Status::Unavailable);
            let count = || {
                CountDto::missing(
                    Status::Unavailable,
                    facts,
                    ChangeDto::new(compare(period, &missing, &missing)),
                )
            };
            (count(), count())
        });
    let status = reading::assess_current(source, now);
    ResponsesBlockDto {
        top_endorsed: table(Board::Endorsed, status, facts, &read.candidates),
        top_commented: table(Board::Commented, status, facts, &read.candidates),
        root_comments,
        replies,
    }
}

/// The comment counts of `period` and their change, or `None` when the rows contradict the
/// source or a value does not fit the wire.
fn comments(
    period: Period,
    source: Source,
    facts: SourceFacts,
    read: &ResponsesRead,
    now: OffsetDateTime,
) -> Option<(CountDto, CountDto)> {
    let rows: BTreeMap<Date, CommentDay> = read.days.iter().map(|row| (row.day, *row)).collect();
    let current = sum(period, source, &rows, now)?;
    let previous = match period.previous() {
        Some(previous) => Some(sum(previous, source, &rows, now)?),
        None => None,
    };
    let count = |pick: fn(&(u64, u64)) -> u64| -> Option<CountDto> {
        let shown = Cell::new(current.0, pick(&current.1));
        let before = match previous {
            Some((status, totals)) => Cell::new(status, pick(&totals)),
            None => Cell::without_value(Status::NotCollected {
                collecting_from: None,
            }),
        };
        let change = ChangeDto::new(compare(period, &shown, &before))?;
        CountDto::new(&shown, facts, Some(change))
    };
    Some((count(|t| t.0)?, count(|t| t.1)?))
}

/// The status of `period` and its root comments and replies over the days the source covers.
fn sum(
    period: Period,
    source: Source,
    rows: &BTreeMap<Date, CommentDay>,
    now: OffsetDateTime,
) -> Option<(Status, (u64, u64))> {
    let mut totals = (0u64, 0u64);
    for date in days_of(period)?.iter() {
        if reading::assess(day_period(period, date)?, source, now).shows_value() {
            let row = rows.get(&date)?;
            totals.0 = totals.0.checked_add(row.roots)?;
            totals.1 = totals.1.checked_add(row.replies)?;
        }
    }
    Some((reading::assess(period, source, now), totals))
}

/// One Top table from the candidates still eligible at the read. Duplicate works or a comment
/// split that does not add up make it `unavailable` (`inconsistent`).
fn table(
    board: Board,
    status: Status,
    facts: SourceFacts,
    candidates: &[TopCandidate],
) -> TableDto {
    if !status.shows_value() {
        return TableDto::empty(StatusDto::new(status, facts));
    }
    let inconsistent = || {
        let facts = SourceFacts {
            reason: Some(ReasonDto::Inconsistent),
            ..facts
        };
        TableDto::empty(StatusDto::new(Status::Unavailable, facts))
    };
    let stored: Vec<&TopCandidate> = candidates.iter().filter(|c| c.board == board).collect();
    let eligible: Vec<&TopCandidate> = stored
        .iter()
        .copied()
        .filter(|c| c.title.is_some())
        .collect();
    let split_fits = eligible.iter().all(|c| match (board, c.split) {
        (Board::Endorsed, None) => true,
        (Board::Commented, Some((roots, replies))) => roots.checked_add(replies) == Some(c.value),
        _ => false,
    });
    let unit = match board {
        Board::Endorsed => TopUnit::Endorsements,
        Board::Commented => TopUnit::PublicComments,
    };
    let ranked = top::rank(unit, eligible.iter().map(|c| (c.work, c.value)), TOP_ROWS);
    let Some(ranked) = ranked.ok().filter(|_| split_fits) else {
        return inconsistent();
    };
    let status = if top::exact(stored.len(), eligible.len()) {
        status
    } else {
        Status::Incomplete
    };
    let rows: Option<Vec<TopRowDto>> = ranked
        .rows()
        .iter()
        .map(|row| {
            let candidate = eligible.iter().find(|c| c.work == row.key)?;
            let split = candidate.split;
            Some(TopRowDto {
                rank: i32::try_from(row.rank).ok()?,
                work_id: row.key.to_string(),
                title: candidate.title.clone()?,
                value: i64::try_from(row.value).ok()?,
                root_comments: split.map(|s| i64::try_from(s.0)).transpose().ok()?,
                replies: split.map(|s| i64::try_from(s.1)).transpose().ok()?,
            })
        })
        .collect();
    let Some(rows) = rows else {
        return inconsistent();
    };
    TableDto {
        top: rows,
        ..TableDto::empty(StatusDto::new(status, facts))
    }
}

/// Every number of the block carries `status`, which shows no value.
fn uniform(period: Period, status: Status, facts: SourceFacts) -> ResponsesBlockDto {
    let missing = Cell::<u64>::without_value(status);
    let compared = || {
        CountDto::missing(
            status,
            facts,
            ChangeDto::new(compare(period, &missing, &missing)),
        )
    };
    let table = || TableDto::empty(StatusDto::new(missing.status(), facts));
    ResponsesBlockDto {
        top_endorsed: table(),
        top_commented: table(),
        root_comments: compared(),
        replies: compared(),
    }
}
