//! ANL-M-04..06 (#1031): new works, authors with a new work, older works still read, and the
//! coverage of the new-works number, from the content windows the job computes (`window`).
//!
//! **Sources.** The windows are written by the views pass, so they share its watermark, its
//! failure and its switch. New works come from first publications, which the owner keeps without
//! a time limit: their numbers cover every retained day up to the watermark, whether or not views
//! were being counted. Older works still read are counted from views, so they follow the views
//! source's coverage (`partial` before counting started).
//!
//! **Disclosure.** New works and their authors are site-wide counts that name nobody (dictionary
//! ANL-M-04/05): not hidden. Older works still read are a part of the period's viewed works: the
//! older set and the rest go through [`disclose_views`] as a partition of the viewed total, so the
//! older numbers are shown only when both parts pass ANL-03 (the total minus the older views would
//! otherwise give the rest's views back). A previous period is judged the same way before its
//! value enters a change.
//!
//! A window the source should have computed but has not (its last pass is older than the period)
//! is `unavailable` (`not_computed`), never 0.

use super::dto::{ChangeDto, ContentBlockDto, CountDto, ReasonDto, SourceFacts};
use super::views::source_of;
use crate::domain::analytics::compare::compare;
use crate::domain::analytics::disclosure::{Disclosure, ViewsCell, disclose_views};
use crate::domain::analytics::period::{Period, day_start, oldest_retained};
use crate::domain::analytics::reading::{self, Cell, Coverage, Source, Status};
use crate::domain::analytics::window::Window;
use crate::persistence::analytics::{ContentRead, ContentWindow};
use time::OffsetDateTime;

/// What the handler obtained for the content block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ContentInput {
    /// The server does not serve analytics numbers; nothing was read.
    Off,
    /// This read did not complete.
    Failed(ReasonDto),
    Read(ContentRead),
}

/// The windows to read for `period`: its own and the one it is compared with.
pub(super) fn windows(period: Period) -> Vec<Window> {
    let mut out: Vec<Window> = Window::of(period).into_iter().collect();
    out.extend(period.previous().and_then(Window::of));
    out
}

pub(super) fn block(period: Period, input: &ContentInput, now: OffsetDateTime) -> ContentBlockDto {
    let read = match input {
        ContentInput::Off => {
            let facts = SourceFacts {
                reason: Some(ReasonDto::ServingDisabled),
                ..SourceFacts::default()
            };
            return uniform(period, Status::Disabled, facts);
        }
        ContentInput::Failed(reason) => {
            let facts = SourceFacts {
                reason: Some(*reason),
                ..SourceFacts::default()
            };
            return uniform(period, Status::Unavailable, facts);
        }
        ContentInput::Read(read) => read,
    };
    observed(period, read, now)
}

/// One source of the block: how its numbers are assessed and the facts they carry.
#[derive(Clone, Copy)]
struct Judged {
    source: Source,
    facts: SourceFacts,
}

/// A number of one period: its cell, or `None` when the window it needs was not computed.
fn cell(
    period: Period,
    judged: Judged,
    now: OffsetDateTime,
    read: &ContentRead,
    value: impl Fn(&ContentWindow) -> Option<u64>,
) -> Option<Cell<u64>> {
    let status = reading::assess(period, judged.source, now);
    if !status.shows_value() {
        return Some(Cell::without_value(status));
    }
    let window = Window::of(period)?;
    let row = read.windows.iter().find(|row| row.window == window)?;
    Some(match value(row) {
        Some(value) => Cell::new(status, value),
        None => Cell::new(status, 0).suppress(),
    })
}

/// The previous period's cell; never collected for today, which has none.
fn previous_cell(
    period: Period,
    judged: Judged,
    now: OffsetDateTime,
    read: &ContentRead,
    value: impl Fn(&ContentWindow) -> Option<u64>,
) -> Cell<u64> {
    match period.previous() {
        None => Cell::without_value(Status::NotCollected {
            collecting_from: None,
        }),
        Some(previous) => cell(previous, judged, now, read, value)
            .unwrap_or_else(|| Cell::without_value(Status::Unavailable)),
    }
}

/// One published number, compared or not. A window that is missing makes it `unavailable`
/// (`not_computed`); a value that does not fit the wire makes it `unavailable` (`inconsistent`).
fn count(
    period: Period,
    judged: Judged,
    now: OffsetDateTime,
    read: &ContentRead,
    compared: bool,
    value: impl Fn(&ContentWindow) -> Option<u64> + Copy,
) -> CountDto {
    let current = cell(period, judged, now, read, value);
    let change = compared.then(|| {
        let shown = current.unwrap_or_else(|| Cell::without_value(Status::Unavailable));
        let previous = previous_cell(period, judged, now, read, value);
        ChangeDto::new(compare(period, &shown, &previous))
    });
    let reason = |reason| SourceFacts {
        reason: Some(reason),
        ..judged.facts
    };
    let Some(current) = current else {
        let change = change.flatten();
        return CountDto::missing(Status::Unavailable, reason(ReasonDto::NotComputed), change);
    };
    let inconsistent =
        || CountDto::missing(Status::Unavailable, reason(ReasonDto::Inconsistent), None);
    let change = match change {
        Some(None) => return inconsistent(),
        Some(Some(change)) => Some(change),
        None => None,
    };
    CountDto::new(&current, judged.facts, change).unwrap_or_else(inconsistent)
}

/// Whether the older works of `row` may be shown: the older set and the rest of the viewed works
/// are a partition of the viewed total (an empty part is no group), judged by ANL-03. `None`
/// when the window's parts contradict each other.
fn older_visible(row: &ContentWindow) -> Option<bool> {
    const OLDER: u8 = 0;
    const OTHER: u8 = 1;
    let total = ViewsCell {
        views: row.viewed_views,
        works: row.viewed_works,
        authors: row.viewed_authors,
    };
    let older = ViewsCell {
        views: row.old_views,
        works: row.old_works,
        authors: row.old_authors,
    };
    let other = ViewsCell {
        views: row.viewed_views.checked_sub(row.old_views)?,
        works: row.viewed_works.checked_sub(row.old_works)?,
        authors: row.other_authors,
    };
    let groups: Vec<(u8, ViewsCell)> = [(OLDER, older), (OTHER, other)]
        .into_iter()
        .filter(|(_, cell)| cell.views > 0)
        .collect();
    let disclosure = disclose_views(total, &groups).ok()?;
    // No older work read is a value whenever the viewed total may be shown: it reveals nothing
    // the total does not.
    Some(if older.views == 0 {
        !matches!(disclosure, Disclosure::Hidden)
    } else {
        disclosure.group_visible(&OLDER)
    })
}

fn observed(period: Period, read: &ContentRead, now: OffsetDateTime) -> ContentBlockDto {
    let (source, facts) = source_of(&read.source);
    let views = Judged { source, facts };
    // First publications cover every retained day up to the watermark.
    let publications = match source {
        Source::Serving(_) => {
            let from = read
                .source
                .watermark
                .map(|watermark| day_start(oldest_retained(watermark)));
            Judged {
                source: Source::Serving(Coverage {
                    from,
                    watermark: read.source.watermark,
                }),
                facts: SourceFacts {
                    coverage_from: from,
                    ..facts
                },
            }
        }
        _ => views,
    };
    let older = |value: fn(&ContentWindow) -> u64| {
        move |row: &ContentWindow| -> Option<u64> {
            // A window whose parts contradict each other is suppressed like a small one.
            older_visible(row).unwrap_or(false).then(|| value(row))
        }
    };
    ContentBlockDto {
        new_works: count(period, publications, now, read, true, |row| {
            Some(row.new_works)
        }),
        new_authors: count(period, publications, now, read, true, |row| {
            Some(row.new_authors)
        }),
        old_works_viewed: count(period, views, now, read, true, older(|row| row.old_works)),
        old_works_views: count(period, views, now, read, true, older(|row| row.old_views)),
        excluded_works: count(period, publications, now, read, false, |row| {
            Some(row.inexact_works)
        }),
    }
}

/// Every number of the block carries `status`, which shows no value.
fn uniform(period: Period, status: Status, facts: SourceFacts) -> ContentBlockDto {
    let missing = Cell::<u64>::without_value(status);
    let compared = || {
        CountDto::missing(
            status,
            facts,
            ChangeDto::new(compare(period, &missing, &missing)),
        )
    };
    ContentBlockDto {
        new_works: compared(),
        new_authors: compared(),
        old_works_viewed: compared(),
        old_works_views: compared(),
        excluded_works: CountDto::missing(status, facts, None),
    }
}
