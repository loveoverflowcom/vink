//! ANL-M-10. A registration is a separate event, never part of a distinct-person union.
use super::{ChangeDto, CountDto, Read, ReasonDto, SourceFacts, views};
use crate::domain::analytics::compare::compare;
use crate::domain::analytics::period::Period;
use crate::domain::analytics::reading::{self, Cell, Status};
use crate::persistence::analytics::accounts::AccountsRead;
use time::OffsetDateTime;

pub(super) fn count(period: Period, input: &Read<AccountsRead>, now: OffsetDateTime) -> CountDto {
    let missing = |status, reason, facts: SourceFacts| {
        let cell = Cell::<u64>::without_value(status);
        CountDto::missing(
            status,
            SourceFacts {
                reason: Some(reason),
                ..facts
            },
            ChangeDto::new(compare(period, &cell, &cell)),
        )
    };
    let read = match input {
        Read::Off => {
            return missing(
                Status::Disabled,
                ReasonDto::ServingDisabled,
                SourceFacts::default(),
            );
        }
        Read::Failed(reason) => {
            return missing(Status::Unavailable, *reason, SourceFacts::default());
        }
        Read::Done(read) => read,
    };
    let (source, facts) = views::source_of(&read.source);
    if !read.source.job_disabled
        && let Some(failure) = read.source.failure
    {
        return missing(Status::Unavailable, views::source_reason(failure), facts);
    }
    let sum = |period| {
        let status = reading::assess(period, source, now);
        let mut total = 0u64;
        for day in views::days_of(period)?.iter() {
            if reading::assess(views::day_period(period, day)?, source, now).shows_value() {
                total = total.checked_add(*read.days.get(&day)?)?;
            }
        }
        Some(Cell::new(status, total))
    };
    let build = || {
        let current = sum(period)?;
        let previous = match period.previous() {
            Some(previous) => sum(previous)?,
            None => Cell::without_value(Status::NotCollected {
                collecting_from: None,
            }),
        };
        let change = ChangeDto::new(compare(period, &current, &previous))?;
        CountDto::new(&current, facts, Some(change))
    };
    build().unwrap_or_else(|| missing(Status::Unavailable, ReasonDto::NotComputed, facts))
}
