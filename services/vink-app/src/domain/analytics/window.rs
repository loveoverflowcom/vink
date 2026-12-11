//! Content windows (ANL-M-04..06, #1031): the whole Vietnam days a content number counts.
//!
//! A new work, an author with a new work or an older work still read is counted once per period,
//! so these numbers are not sums of days: a distinct author of a week is not the sum of the
//! distinct authors of its days. The job therefore computes each window a request may ask for as
//! a whole, and a request reads the window of its period. "Today so far" is the one-day window of
//! today, read up to the source's watermark.

use time::{Date, Duration, OffsetDateTime};

use super::period::{Period, day_start};

/// ANL-M-06: a work is "older" when its first publication is proven to be at least this many
/// days before the first day of the period.
pub const OLD_AFTER_DAYS: i64 = 90;

/// `days` whole days ending at `last` (1, 7 or 30).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Window {
    last: Date,
    days: i16,
}

impl Window {
    /// `None` for a length the page never asks for, or at the start of the calendar.
    pub fn new(last: Date, days: i16) -> Option<Self> {
        if !matches!(days, 1 | 7 | 30) {
            return None;
        }
        last.checked_sub(Duration::days(i64::from(days) - 1))?;
        Some(Self { last, days })
    }

    /// The window a period counts: its whole days, or today for "today so far".
    pub fn of(period: Period) -> Option<Self> {
        match period {
            Period::Whole(range) => Self::new(range.last(), i16::try_from(range.days()).ok()?),
            Period::Today(today) => Self::new(today, 1),
        }
    }

    pub const fn last(&self) -> Date {
        self.last
    }

    pub const fn days(&self) -> i16 {
        self.days
    }

    pub fn first(&self) -> Date {
        // Checked in `new`.
        self.last - Duration::days(i64::from(self.days) - 1)
    }

    /// The adjacent window of the same length before this one.
    pub fn previous(&self) -> Option<Self> {
        Self::new(self.first().previous_day()?, self.days)
    }

    /// The first instant of the window.
    pub fn start(&self) -> OffsetDateTime {
        day_start(self.first())
    }

    /// The instant the window ends at, excluded.
    pub fn end(&self) -> OffsetDateTime {
        day_start(self.last) + Duration::DAY
    }

    /// ANL-M-06: a first publication at or before this instant is old for this window.
    pub fn old_until(&self) -> OffsetDateTime {
        self.start() - Duration::days(OLD_AFTER_DAYS)
    }
}
