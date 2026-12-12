//! Contributors and their return (ANL-M-11/12, ANL-07, #1033): which days a contributor count
//! and a return rate cover.
//!
//! A contributor of day D is a principal with an `exact` first publication of a work of theirs or
//! a public root comment or reply created that day (S(D) in the dictionary). DAU/WAU/MAU are
//! distinct over the whole 1/7/30-day window ending at the period's last day, never sums of days
//! ([`super::window::Window`]).
//!
//! **Return (ANL-07).** For lag n, a period counts the cohorts D whose return day D + n is one of
//! its days: `D ∈ [first − n, last − n]`. Every such return day has ended, so every such cohort
//! is old enough. The rate is `Σ |S(D) ∩ S(D+n)| / Σ |S(D)|` over them (person-days), with the
//! distinct people behind the sample for ANL-07's threshold. Reading "D in the period" instead
//! would leave a 30-day period without a D30 cohort, ever.
//!
//! **Kept days.** The job keeps S(D) for [`KEPT_DAYS`] (ANL-11). A cohort older than the oldest
//! kept day cannot be read, so a range starts no earlier than it; the return days it covers then
//! start at `oldest + n`, and the rate is `partial` from there.
//!
//! **One partition for both periods.** The 7- and 30-day periods of one request clock end on the
//! same day, so the week's cohorts are a part of the month's. Publishing both rates would give the
//! rest (the month minus the week) by difference, so both go through
//! [`super::disclosure::disclose_cohorts`] as the partition `[week, rest]` of the month.

use time::{Date, Duration};

/// The return lags of ANL-07, in days.
pub const LAGS: [i16; 3] = [1, 7, 30];

/// Days of contributor history the job keeps per person (ANL-11): today and the 34 before, enough
/// for a 30-day window and for both ends of the nearest D30 cohorts.
pub const KEPT_DAYS: i64 = 35;

/// The first day kept per person on Vietnam day `today`.
pub fn oldest_kept(today: Date) -> Option<Date> {
    today.checked_sub(Duration::days(KEPT_DAYS - 1))
}

/// Cohort days `first..=last` whose people are looked for again exactly `lag` days later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cohorts {
    first: Date,
    last: Date,
    lag: i16,
}

impl Cohorts {
    /// `None` for an empty range or a lag ANL-07 does not define.
    pub fn new(first: Date, last: Date, lag: i16) -> Option<Self> {
        (first <= last && LAGS.contains(&lag)).then_some(Self { first, last, lag })
    }

    pub const fn first(&self) -> Date {
        self.first
    }

    pub const fn last(&self) -> Date {
        self.last
    }

    pub const fn lag(&self) -> i16 {
        self.lag
    }

    /// The first return day of the range.
    pub fn first_return(&self) -> Option<Date> {
        self.first.checked_add(Duration::days(i64::from(self.lag)))
    }
}

/// The cohorts of one lag behind the 7- and 30-day periods that end on `last`, no older than
/// `oldest` (the oldest day kept per person): the month's, the week's (a part of the month) and
/// the rest of the month. A part is `None` when it has no cohort that can be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Partition {
    pub month: Option<Cohorts>,
    pub week: Option<Cohorts>,
    pub rest: Option<Cohorts>,
}

impl Partition {
    pub fn of(last: Date, oldest: Date, lag: i16) -> Self {
        let back = |days: i64| last.checked_sub(Duration::days(days + i64::from(lag)));
        let range =
            |first: Option<Date>, end: Option<Date>| Cohorts::new(first?.max(oldest), end?, lag);
        Self {
            month: range(back(29), back(0)),
            week: range(back(6), back(0)),
            rest: range(back(29), back(7)),
        }
    }

    /// The range a period of `days` (7 or 30) reads.
    pub const fn of_period(&self, days: i64) -> Option<Cohorts> {
        if days == 7 { self.week } else { self.month }
    }

    /// Every range of the partition, without repetition.
    pub fn ranges(&self) -> Vec<Cohorts> {
        let mut out: Vec<Cohorts> = [self.month, self.week, self.rest]
            .into_iter()
            .flatten()
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// The cohort ranges a pass on Vietnam day `today` computes: the partitions of the periods a
/// request may read until the next pass (ending yesterday, or today once midnight has passed).
pub fn cohorts_to_compute(today: Date) -> Vec<Cohorts> {
    let Some(oldest) = oldest_kept(today) else {
        return Vec::new();
    };
    let mut out: Vec<Cohorts> = [today.previous_day(), Some(today)]
        .into_iter()
        .flatten()
        .flat_map(|last| {
            LAGS.into_iter()
                .flat_map(move |lag| Partition::of(last, oldest, lag).ranges())
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}
