//! ANL-M-10 (#1034, Identity) and ANL-M-11/12 (#1033): new accounts, contributors and their
//! return. New accounts have no source yet.
//!
//! **Contributors.** DAU/WAU/MAU are the 1-, 7- and 30-day windows ending at the period's last
//! day (today so far for today), distinct over the whole window, computed by the `contributors`
//! pass ([`crate::persistence::analytics::contributors`]). They count people site-wide and name
//! nobody, so they are not hidden (dictionary ANL-M-11), and they are not compared (#1029's
//! contract has no change for them).
//!
//! **Return.** A rate of lag n sums the cohorts D whose return day D + n is a day of the period
//! ([`Partition`]); today has no return day that has ended. The kept days (35) cut the oldest
//! cohorts of D7 in 30 days and of D30, so those rates are `partial` from the first return day
//! they cover. The 7-day period's cohorts are a part of the 30-day period's, so the month, the
//! week and the rest go through [`disclose_cohorts`] together: a rate is shown only when its
//! sample has at least 10 people and the other period's rate does not give a hidden part back.
//! An empty sample is shown as 0 of 0, which the page reads as "no cohort".
//!
//! A window or cohort range the source should have computed but has not is `unavailable`
//! (`not_computed`), never 0.

use time::OffsetDateTime;

use super::dto::{ComparisonDto, CountDto, MembersBlockDto, RateDto, ReasonDto, SourceFacts};
use super::views::source_of;
use crate::domain::analytics::contributors::{Cohorts, Partition};
use crate::domain::analytics::disclosure::{CohortCell, disclose_cohorts};
use crate::domain::analytics::period::{self, Period, day_start};
use crate::domain::analytics::reading::{self, Cell, Coverage, Source, Status};
use crate::domain::analytics::window::Window;
use crate::persistence::analytics::contributors::ContributorsRead;

/// What the handler obtained for the contributors source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ContributorsInput {
    /// The server does not serve analytics numbers; nothing was read.
    Off,
    /// This read did not complete.
    Failed(ReasonDto),
    Read(ContributorsRead),
}

pub(super) fn block(
    period: Period,
    new_accounts: ComparisonDto,
    input: &ContributorsInput,
    now: OffsetDateTime,
) -> MembersBlockDto {
    let new_accounts = CountDto::not_implemented(Some(new_accounts));
    let read = match input {
        ContributorsInput::Off => {
            return uniform(new_accounts, Status::Disabled, ReasonDto::ServingDisabled);
        }
        ContributorsInput::Failed(reason) => {
            return uniform(new_accounts, Status::Unavailable, *reason);
        }
        ContributorsInput::Read(read) => read,
    };
    let (source, facts) = source_of(&read.source);
    let count = |days| contributors(period, source, facts, read, days, now);
    let rate = |lag| rate(period, source, facts, read, lag, now);
    MembersBlockDto {
        new_accounts,
        contributors_day: count(1),
        contributors_week: count(7),
        contributors_month: count(30),
        return_day_1: rate(1),
        return_day_7: rate(7),
        return_day_30: rate(30),
    }
}

/// Every contributor number with one status: the server stopped serving, or this read failed.
fn uniform(new_accounts: CountDto, status: Status, reason: ReasonDto) -> MembersBlockDto {
    let facts = SourceFacts {
        reason: Some(reason),
        ..SourceFacts::default()
    };
    let count = || CountDto::missing(status, facts, None);
    let rate = || RateDto::missing(status, facts);
    MembersBlockDto {
        new_accounts,
        contributors_day: count(),
        contributors_week: count(),
        contributors_month: count(),
        return_day_1: rate(),
        return_day_7: rate(),
        return_day_30: rate(),
    }
}

fn last_day(period: Period) -> time::Date {
    match period {
        Period::Whole(range) => range.last(),
        Period::Today(today) => today,
    }
}

fn with_reason(facts: SourceFacts, reason: ReasonDto) -> SourceFacts {
    SourceFacts {
        reason: Some(reason),
        ..facts
    }
}

/// DAU, WAU or MAU: the window of `days` ending at the period's last day.
fn contributors(
    period: Period,
    source: Source,
    facts: SourceFacts,
    read: &ContributorsRead,
    days: i16,
    now: OffsetDateTime,
) -> CountDto {
    let status = reading::assess(period, source, now);
    if !status.shows_value() {
        return CountDto::missing(status, facts, None);
    }
    let row = Window::new(last_day(period), days)
        .and_then(|window| read.windows.iter().find(|row| row.window == window));
    let Some(row) = row else {
        let facts = with_reason(facts, ReasonDto::NotComputed);
        return CountDto::missing(Status::Unavailable, facts, None);
    };
    CountDto::new(&Cell::new(status, row.contributors), facts, None).unwrap_or_else(|| {
        let facts = with_reason(facts, ReasonDto::Inconsistent);
        CountDto::missing(Status::Unavailable, facts, None)
    })
}

/// The return rate of `lag` for the period.
fn rate(
    period: Period,
    source: Source,
    facts: SourceFacts,
    read: &ContributorsRead,
    lag: i16,
    now: OffsetDateTime,
) -> RateDto {
    let status = reading::assess(period, source, now);
    let (Period::Whole(range), Source::Serving(coverage)) = (period, source) else {
        // Today: no return day of the period has ended yet.
        return match status {
            Status::Unavailable | Status::Disabled | Status::NotImplemented => {
                RateDto::missing(status, facts)
            }
            // The source's coverage start says nothing about when a return day ends.
            _ => RateDto::missing(
                Status::NotCollected {
                    collecting_from: None,
                },
                SourceFacts {
                    coverage_from: None,
                    ..facts
                },
            ),
        };
    };
    let Some(from) = coverage.from else {
        return RateDto::missing(status, facts);
    };
    let partition = Partition::of(range.last(), period::day_of(from), lag);
    let Some(current) = partition.of_period(range.days()) else {
        // Nothing of the period's cohorts is kept.
        let status = Status::NotCollected {
            collecting_from: None,
        };
        return RateDto::missing(status, facts);
    };
    // The rate covers the return days of the cohorts it has.
    let returns = Source::Serving(Coverage {
        from: current.first_return().map(day_start),
        watermark: coverage.watermark,
    });
    let status = reading::assess(period, returns, now);
    if !status.shows_value() {
        return RateDto::missing(status, facts);
    }
    match judge(&partition, current, read) {
        Err(reason) => RateDto::missing(Status::Unavailable, with_reason(facts, reason)),
        Ok(None) => RateDto::missing(Status::Suppressed, facts),
        Ok(Some(shown)) => {
            RateDto::new(status, facts, shown.returned, shown.size).unwrap_or_else(|| {
                RateDto::missing(
                    Status::Unavailable,
                    with_reason(facts, ReasonDto::Inconsistent),
                )
            })
        }
    }
}

/// The sample of `current` if ANL-07 lets it be shown beside the other period's: the month is
/// the total, the week and the rest its parts. `Err` when a range was not computed or the
/// ranges contradict each other.
fn judge(
    partition: &Partition,
    current: Cohorts,
    read: &ContributorsRead,
) -> Result<Option<CohortCell>, ReasonDto> {
    const WEEK: u8 = 0;
    const REST: u8 = 1;
    let sample = |range: Option<Cohorts>| -> Result<Option<CohortCell>, ReasonDto> {
        let Some(range) = range else {
            return Ok(None);
        };
        let row = read
            .returns
            .iter()
            .find(|row| row.cohorts == range)
            .ok_or(ReasonDto::NotComputed)?;
        Ok(Some(CohortCell {
            people: row.people,
            size: row.size,
            returned: row.returned,
        }))
    };
    let shown = sample(Some(current))?.ok_or(ReasonDto::Inconsistent)?;
    let month = sample(partition.month)?.ok_or(ReasonDto::Inconsistent)?;
    let groups: Vec<(u8, CohortCell)> = [
        (WEEK, sample(partition.week)?),
        (REST, sample(partition.rest)?),
    ]
    .into_iter()
    .filter_map(|(key, cell)| Some((key, cell?)))
    .filter(|(_, cell)| cell.size > 0)
    .collect();
    if shown.size == 0 {
        // No cohort: 0 of 0 reveals nothing about another range.
        return Ok(Some(shown));
    }
    let disclosure = disclose_cohorts(month, &groups).map_err(|_| ReasonDto::Inconsistent)?;
    let visible = if Some(current) == partition.month {
        disclosure.total_visible()
    } else if groups.len() == 1 {
        // The week is the whole sample of the month: it is the total.
        disclosure.total_visible()
    } else {
        disclosure.group_visible(&WEEK)
    };
    Ok(visible.then_some(shown))
}
