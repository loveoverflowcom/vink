//! Periods of the analytics page (ANL-02, "Quy ước chung" in the dictionary).
//!
//! A day is a Vietnam calendar day, the half-open range `[00:00, next 00:00)` at UTC+7, the same
//! bucket `work_view_days.day` is written in ([`VIEW_DAY_OFFSET`]). A whole period is 7 or 30
//! consecutive days ending at the last day that has fully ended at the request clock; the day in
//! progress is never part of it. "Today so far" runs from the start of today to the source's
//! watermark and has no previous period. The previous period of a whole period is the adjacent
//! one of the same length.

use time::{Date, Duration, OffsetDateTime, UtcOffset};

use crate::domain::work_view::VIEW_DAY_OFFSET;

/// The offset of every analytics day: the views bucket's, so a day here is a `work_view_days`
/// row there.
pub const DAY_OFFSET: UtcOffset = VIEW_DAY_OFFSET;

/// The Vietnam day of an instant.
pub fn day_of(at: OffsetDateTime) -> Date {
    at.to_offset(DAY_OFFSET).date()
}

/// The first instant of a Vietnam day.
pub fn day_start(day: Date) -> OffsetDateTime {
    day.midnight().assume_offset(DAY_OFFSET)
}

/// Days of history the read model keeps (ANL-11): a 30-day period and the 30 days it is
/// compared with fit inside.
pub const RETAINED_DAYS: i64 = 90;

/// The oldest day kept at `now`: today and the [`RETAINED_DAYS`] − 1 days before it.
pub fn oldest_retained(now: OffsetDateTime) -> Date {
    let today = day_of(now);
    today
        .checked_sub(Duration::days(RETAINED_DAYS - 1))
        .unwrap_or(Date::MIN)
}

/// The days a rollup recomputes at `now` for a source complete from `coverage_from`: the retained
/// days from the day collection started to today, that day included even when it began part-way.
/// `None` when collection starts after today.
pub fn retained(now: OffsetDateTime, coverage_from: OffsetDateTime) -> Option<DayRange> {
    DayRange::new(day_of(coverage_from).max(oldest_retained(now)), day_of(now))
}

/// A half-open range of instants `[start, end)`; empty when `end <= start`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: OffsetDateTime,
    pub end: OffsetDateTime,
}

impl Span {
    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    /// The common part of two spans; empty when they do not meet.
    pub fn intersect(&self, other: Span) -> Span {
        Span {
            start: self.start.max(other.start),
            end: self.end.min(other.end),
        }
    }

    pub fn contains(&self, at: OffsetDateTime) -> bool {
        self.start <= at && at < self.end
    }
}

/// Consecutive whole days `first..=last`, at least one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayRange {
    first: Date,
    last: Date,
}

impl DayRange {
    /// `None` when `last` is before `first`.
    pub fn new(first: Date, last: Date) -> Option<Self> {
        (first <= last).then_some(Self { first, last })
    }

    pub const fn first(&self) -> Date {
        self.first
    }

    pub const fn last(&self) -> Date {
        self.last
    }

    /// The number of days, at least 1.
    pub fn days(&self) -> i64 {
        (self.last - self.first).whole_days() + 1
    }

    pub fn contains(&self, day: Date) -> bool {
        self.first <= day && day <= self.last
    }

    /// The instants of the range: from the start of `first` to the start of the day after
    /// `last`. `None` only at the end of the calendar.
    pub fn span(&self) -> Option<Span> {
        Some(Span {
            start: day_start(self.first),
            end: day_start(self.last.next_day()?),
        })
    }

    /// The adjacent range of the same length that ends the day before `first`. `None` only at
    /// the start of the calendar.
    pub fn previous(&self) -> Option<Self> {
        let last = self.first.previous_day()?;
        let first = last.checked_sub(Duration::days(self.days() - 1))?;
        Some(Self { first, last })
    }

    /// The range cut into consecutive ranges of at most `days` days (at least 1), newest first.
    pub fn chunks_newest_first(&self, days: i64) -> Vec<DayRange> {
        let days = days.max(1);
        let mut chunks = Vec::new();
        let mut last = self.last;
        loop {
            let first = last
                .checked_sub(Duration::days(days - 1))
                .map_or(self.first, |first| first.max(self.first));
            chunks.push(Self { first, last });
            match first.previous_day() {
                Some(previous) if previous >= self.first => last = previous,
                _ => return chunks,
            }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = Date> + use<> {
        let last = self.last;
        std::iter::successors(Some(self.first), move |day| {
            (*day < last).then(|| day.next_day()).flatten()
        })
    }
}

/// The periods the page offers (ANL-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PeriodKind {
    /// "Hôm nay · tạm tính".
    Today,
    /// "7 ngày".
    Last7Days,
    /// "30 ngày".
    Last30Days,
}

impl PeriodKind {
    /// The length in days of a whole period, `None` for today.
    pub const fn whole_days(self) -> Option<i64> {
        match self {
            Self::Today => None,
            Self::Last7Days => Some(7),
            Self::Last30Days => Some(30),
        }
    }
}

/// A resolved period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    /// Whole days that have all ended at the request clock.
    Whole(DayRange),
    /// The day in progress, provisional up to the source's watermark; never compared.
    Today(Date),
}

impl Period {
    /// Resolve `kind` at the request clock `now`. `None` only at the ends of the calendar.
    pub fn resolve(kind: PeriodKind, now: OffsetDateTime) -> Option<Self> {
        let today = day_of(now);
        let Some(days) = kind.whole_days() else {
            return Some(Self::Today(today));
        };
        let last = today.previous_day()?;
        let first = last.checked_sub(Duration::days(days - 1))?;
        Some(Self::Whole(DayRange { first, last }))
    }

    /// The previous period to compare with: the adjacent whole period of the same length.
    /// Today has none: a partial day is never compared with a whole one.
    pub fn previous(&self) -> Option<Self> {
        match self {
            Self::Whole(range) => range.previous().map(Self::Whole),
            Self::Today(_) => None,
        }
    }

    /// The instants this period should cover once its data are complete. Today ends at the
    /// watermark (or at its start when the watermark has not reached it).
    pub fn target(&self, watermark: OffsetDateTime) -> Option<Span> {
        match self {
            Self::Whole(range) => range.span(),
            Self::Today(day) => {
                let start = day_start(*day);
                let end = day_start(day.next_day()?);
                Some(Span {
                    start,
                    end: watermark.clamp(start, end),
                })
            }
        }
    }
}
