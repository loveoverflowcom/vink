//! ANL-M-01 site-wide views from the #1028 rollup, and the ANL-M-02/03 tables (#1031, `groups`).
//!
//! Every number goes through the #1027 rules before it leaves: [`reading::assess`] gives its
//! status from the source's coverage and watermark, [`disclose_views`] decides what may be shown,
//! and [`compare`] the change from the previous period.
//!
//! **Disclosure of a period.** The rollup keeps distinct works and authors per day only. The
//! distinct works (authors) of several days are at least those of the busiest day, because a
//! union is never smaller than any of its parts. The period's total is therefore judged by the
//! maximum over its days: a lower bound that can only hide too much, never reveal too much. The
//! days are a partition of the total and go through [`disclose_views`] with it.
//!
//! **One hidden set for every period.** The same day belongs to the 7- and 30-day periods of one
//! request clock. If each period chose its own complementary hidden days, a day hidden beside a
//! small day in one response could be shown in the other, and the small day would follow from the
//! first response's total. So the series is all or nothing: its days are shown only when no day
//! needs hiding (an empty hidden set); otherwise only the total is published. A small day is then
//! hidden in every period that contains it, together with all the other days of that period.
//! Totals of sliding periods published on different days still differ by whole days; that limit
//! of ANL-02 periods against ANL-03 is recorded in the registry, not solved here.

use std::collections::BTreeMap;

use time::{Date, OffsetDateTime};

use super::dto::{ChangeDto, CountDto, DayDto, ReasonDto, SourceFacts, ViewsBlockDto, day};
use super::groups::{self, Tables};
use crate::domain::analytics::compare::compare;
use crate::domain::analytics::disclosure::{Disclosure, ViewsCell, disclose_views};
use crate::domain::analytics::period::{DayRange, Period};
use crate::domain::analytics::reading::{self, Cell, Coverage, Source, Status};
use crate::persistence::analytics::{Failure, SourceState, ViewsRead};

/// What the handler obtained for the views block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ViewsInput {
    /// The server does not serve analytics numbers; nothing was read.
    Off,
    /// This read did not complete.
    Failed(ReasonDto),
    Read(ViewsRead),
}

/// The days to read for `period`: from the start of the previous period it is compared with to
/// its last day. `None` only at the ends of the calendar.
pub(super) fn read_range(period: Period) -> Option<DayRange> {
    let range = days_of(period)?;
    let first = match period.previous() {
        Some(previous) => days_of(previous)?.first(),
        None => range.first(),
    };
    DayRange::new(first, range.last())
}

pub(super) fn days_of(period: Period) -> Option<DayRange> {
    match period {
        Period::Whole(range) => Some(range),
        Period::Today(today) => DayRange::new(today, today),
    }
}

/// One day of `period` as a period of its own; today stays provisional up to the watermark.
pub(super) fn day_period(period: Period, day: Date) -> Option<Period> {
    match period {
        Period::Whole(_) => DayRange::new(day, day).map(Period::Whole),
        Period::Today(_) => Some(period),
    }
}

pub(super) const fn source_reason(failure: Failure) -> ReasonDto {
    match failure {
        Failure::Timeout => ReasonDto::SourceTimeout,
        Failure::Lock => ReasonDto::SourceLock,
        Failure::Identity => ReasonDto::IdentityUnavailable,
        Failure::Storage => ReasonDto::SourceStorage,
    }
}

/// The source as the #1027 rules see it. A job switched off wins; a failure before any
/// complete pass leaves nothing to show; otherwise the watermark decides freshness.
pub(super) fn source_of(state: &SourceState) -> (Source, SourceFacts) {
    let facts = SourceFacts {
        as_of: state.watermark,
        coverage_from: state.coverage_from,
        reason: state.failure.map(source_reason),
    };
    if state.job_disabled {
        let facts = SourceFacts {
            reason: Some(ReasonDto::JobDisabled),
            ..facts
        };
        return (Source::Disabled, facts);
    }
    if state.failure.is_some() && state.watermark.is_none() {
        return (Source::Unavailable, facts);
    }
    let coverage = Coverage {
        from: state.coverage_from,
        watermark: state.watermark,
    };
    (Source::Serving(coverage), facts)
}

/// A period's status, its days with their own status and row, and the total judged for
/// disclosure. `None` when a day the source claims to cover has no row, or a sum overflows.
pub(super) struct Summed {
    pub(super) status: Status,
    pub(super) days: Vec<(Date, Status, Option<ViewsCell>)>,
    pub(super) total: ViewsCell,
}

fn sum(
    period: Period,
    source: Source,
    rows: &BTreeMap<Date, ViewsCell>,
    now: OffsetDateTime,
) -> Option<Summed> {
    let mut total = ViewsCell {
        views: 0,
        works: 0,
        authors: 0,
    };
    let mut days = Vec::new();
    for date in days_of(period)?.iter() {
        let status = reading::assess(day_period(period, date)?, source, now);
        let cell = if status.shows_value() {
            let cell = *rows.get(&date)?;
            total.views = total.views.checked_add(cell.views)?;
            total.works = total.works.max(cell.works);
            total.authors = total.authors.max(cell.authors);
            Some(cell)
        } else {
            None
        };
        days.push((date, status, cell));
    }
    Some(Summed {
        status: reading::assess(period, source, now),
        days,
        total,
    })
}

/// The views block for `period` at the request clock `now`.
pub(super) fn block(period: Period, input: &ViewsInput, now: OffsetDateTime) -> ViewsBlockDto {
    let uniform = |status: Status, facts: SourceFacts| uniform(period, status, facts);
    let read = match input {
        ViewsInput::Off => {
            let facts = SourceFacts {
                reason: Some(ReasonDto::ServingDisabled),
                ..SourceFacts::default()
            };
            return uniform(Status::Disabled, facts);
        }
        ViewsInput::Failed(reason) => {
            let facts = SourceFacts {
                reason: Some(*reason),
                ..SourceFacts::default()
            };
            return uniform(Status::Unavailable, facts);
        }
        ViewsInput::Read(read) => read,
    };
    let (source, facts) = source_of(&read.source);
    observed(period, source, facts, read, now).unwrap_or_else(|| {
        let facts = SourceFacts {
            reason: Some(ReasonDto::Inconsistent),
            ..facts
        };
        uniform(Status::Unavailable, facts)
    })
}

fn observed(
    period: Period,
    source: Source,
    facts: SourceFacts,
    read: &ViewsRead,
    now: OffsetDateTime,
) -> Option<ViewsBlockDto> {
    let rows: BTreeMap<Date, ViewsCell> = read
        .days
        .iter()
        .map(|row| {
            let cell = ViewsCell {
                views: row.views,
                works: row.works,
                authors: row.authors,
            };
            (row.day, cell)
        })
        .collect();
    let current = sum(period, source, &rows, now)?;
    let groups: Vec<(Date, ViewsCell)> = current
        .days
        .iter()
        .filter_map(|&(date, _, cell)| Some((date, cell?)))
        .collect();
    let disclosure = disclose_views(current.total, &groups).ok()?;
    let mut site = Cell::new(current.status, current.total.views);
    if !disclosure.total_visible() {
        site = site.suppress();
    }
    let previous_summed = match period.previous() {
        Some(previous) => Some(sum(previous, source, &rows, now)?),
        None => None,
    };
    let previous = match &previous_summed {
        Some(previous) => {
            let cell = Cell::new(previous.status, previous.total.views);
            if previous.total.passes() {
                cell
            } else {
                cell.suppress()
            }
        }
        None => Cell::without_value(Status::NotCollected {
            collecting_from: None,
        }),
    };
    let change = ChangeDto::new(compare(period, &site, &previous))?;
    let series_visible = matches!(&disclosure, Disclosure::Groups { hidden } if hidden.is_empty());
    let days = current
        .days
        .iter()
        .map(|&(date, status, cell)| {
            let mut shown = match cell {
                Some(cell) => Cell::new(status, cell.views),
                None => Cell::without_value(status),
            };
            if !series_visible {
                shown = shown.suppress();
            }
            Some(DayDto {
                day: day(date),
                views: CountDto::new(&shown, facts, None)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let Tables { by_form, by_theme } =
        groups::tables(period, &current, previous_summed.as_ref(), read, facts);
    Some(ViewsBlockDto {
        site: CountDto::new(&site, facts, Some(change))?,
        days,
        by_form,
        by_theme,
    })
}

/// Every number of the block carries `status`, which shows no value.
fn uniform(period: Period, status: Status, facts: SourceFacts) -> ViewsBlockDto {
    let missing = Cell::<u64>::without_value(status);
    let count = |change| CountDto::missing(status, facts, change);
    let change = ChangeDto::new(compare(period, &missing, &missing));
    let Tables { by_form, by_theme } = Tables::uniform(status, facts);
    ViewsBlockDto {
        site: count(change),
        days: days_of(period)
            .map(|range| {
                range
                    .iter()
                    .map(|date| DayDto {
                        day: day(date),
                        views: count(None),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        by_form,
        by_theme,
    }
}
