//! Change between a period and the previous one (ANL-02, "Kỳ so sánh" in the dictionary).
//!
//! The absolute change is always given; the relative change only when the previous value is
//! above zero, as a [`Ratio`] that keeps its numerator and denominator. A rise from zero is
//! "new" ("mới phát sinh"); two zeros are "unchanged". Two numbers are compared only when both
//! cover their whole period and both may be shown: a hidden previous value would otherwise be
//! recovered from the change.

use super::period::Period;
use super::reading::{Cell, Status};

/// `numerator / denominator` with a positive denominator. The page formats it; the rule never
/// rounds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ratio {
    numerator: i128,
    denominator: u64,
}

impl Ratio {
    /// `None` when `denominator` is 0: a rate over an empty sample has no value.
    pub fn new(numerator: i128, denominator: u64) -> Option<Self> {
        (denominator > 0).then_some(Self {
            numerator,
            denominator,
        })
    }

    /// A share `part / whole` of a sample; `None` for an empty sample or a part above the
    /// whole.
    pub fn share(part: u64, whole: u64) -> Option<Self> {
        if part > whole {
            return None;
        }
        Self::new(i128::from(part), whole)
    }

    pub const fn numerator(&self) -> i128 {
        self.numerator
    }

    pub const fn denominator(&self) -> u64 {
        self.denominator
    }
}

/// A change between two comparable values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Both values are 0.
    Unchanged,
    /// The previous value is 0 and the current one is above it ("mới phát sinh").
    New { absolute: u64 },
    /// The previous value is above 0. `relative` is `(current - previous) / previous`.
    Delta { absolute: i128, relative: Ratio },
}

/// Why two values are not compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotComparable {
    /// Today so far is never compared with a whole day.
    Provisional,
    /// A value is hidden; the change would reveal it.
    Suppressed,
    /// A source failed, is off or has not shipped.
    Unavailable,
    /// The current value does not cover its whole period.
    CurrentIncomplete,
    /// The previous value does not cover its whole period, or was never collected.
    PreviousIncomplete,
}

fn side(status: Status, incomplete: NotComparable) -> Result<(), NotComparable> {
    match status {
        _ if status.is_complete() => Ok(()),
        Status::Suppressed => Err(NotComparable::Suppressed),
        Status::Unavailable | Status::Disabled | Status::NotImplemented => {
            Err(NotComparable::Unavailable)
        }
        _ => Err(incomplete),
    }
}

/// Compare the current number of `period` with the previous period's.
pub fn compare(
    period: Period,
    current: &Cell<u64>,
    previous: &Cell<u64>,
) -> Result<Change, NotComparable> {
    if matches!(period, Period::Today(_)) {
        return Err(NotComparable::Provisional);
    }
    side(current.status(), NotComparable::CurrentIncomplete)?;
    side(previous.status(), NotComparable::PreviousIncomplete)?;
    let (Some(&now), Some(&before)) = (current.value(), previous.value()) else {
        return Err(NotComparable::Unavailable);
    };
    Ok(change(now, before))
}

/// The change from `before` to `now`; cannot overflow.
pub fn change(now: u64, before: u64) -> Change {
    let absolute = i128::from(now) - i128::from(before);
    match Ratio::new(absolute, before) {
        Some(relative) => Change::Delta { absolute, relative },
        None if now == 0 => Change::Unchanged,
        None => Change::New { absolute: now },
    }
}
