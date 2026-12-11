//! The status of one published number ("Trạng thái dữ liệu" in the dictionary, ANL-INV-02).
//!
//! Every number carries exactly one [`Status`]. Only [`Status::Observed`], [`Status::Partial`]
//! and [`Status::Stale`] carry a value, so a missing, hidden or failed number can never be shown
//! as 0: [`Cell`] drops the value of any other status. When several conditions hold, the first
//! in this order wins: not implemented, disabled, unavailable, not collected, suppressed,
//! partial (or incomplete), stale, observed. A number that does not cover its whole period says so before it
//! says it is old, because the gap changes what the number means.

use time::{Duration, OffsetDateTime};

use super::period::{Period, Span};

/// A number whose watermark is older than this at the request clock is stale: three ticks of a
/// five-minute job. An engineering bound, tuned by the measurements of #1026/#1036, not an SLA.
pub const STALE_AFTER: Duration = Duration::minutes(15);

/// What a source has reflected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coverage {
    /// The earliest instant from which the source has complete data (`coverage_from`); `None`
    /// before the source has ever collected.
    pub from: Option<OffsetDateTime>,
    /// The instant up to which the source's data are reflected (`as_of`); `None` before the
    /// first successful run.
    pub watermark: Option<OffsetDateTime>,
}

/// The runtime condition of a source, as its adapter or the configuration reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Serving(Coverage),
    /// The source answered with an error or did not answer in time.
    Unavailable,
    /// Analytics or this source is switched off by configuration.
    Disabled,
    /// The slice that feeds this number has not shipped.
    NotImplemented,
}

/// The single status of a published number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The whole period is covered and fresh; the value may be 0.
    Observed,
    /// The value covers only `covered`, a strict part of the period.
    Partial {
        covered: Span,
    },
    /// The whole period is covered, but the watermark `as_of` is older than [`STALE_AFTER`].
    Stale {
        as_of: OffsetDateTime,
    },
    /// Nothing of the period is reflected. `collecting_from` is the source's coverage start
    /// when it lies after the period.
    NotCollected {
        collecting_from: Option<OffsetDateTime>,
    },
    /// A current number that may miss part of what it ranks: a Top table whose stored candidates
    /// ran out before the read found enough eligible works (ANL-M-07/08). Published as `partial`
    /// without a covered span; never compared.
    Incomplete,
    /// Hidden because the sample is small or would let a hidden number be inferred.
    Suppressed,
    Unavailable,
    Disabled,
    NotImplemented,
}

impl Status {
    /// Whether a number with this status may carry a value.
    pub const fn shows_value(&self) -> bool {
        matches!(
            self,
            Self::Observed | Self::Partial { .. } | Self::Incomplete | Self::Stale { .. }
        )
    }

    /// Whether the value covers the whole period, so it may be compared with another period.
    pub const fn is_complete(&self) -> bool {
        matches!(self, Self::Observed | Self::Stale { .. })
    }
}

/// One published number: a value exactly when its status shows one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell<T> {
    status: Status,
    value: Option<T>,
}

impl<T> Cell<T> {
    /// Keep `value` only if `status` shows one.
    pub fn new(status: Status, value: T) -> Self {
        Self {
            value: status.shows_value().then_some(value),
            status,
        }
    }

    /// A number that has no value to offer. A status that shows a value becomes
    /// [`Status::Unavailable`], because a shown number must have one.
    pub fn without_value(status: Status) -> Self {
        Self {
            status: if status.shows_value() {
                Status::Unavailable
            } else {
                status
            },
            value: None,
        }
    }

    /// Hide the number unless its status already explains why there is none.
    pub fn suppress(self) -> Self {
        if self.status.shows_value() {
            Self::without_value(Status::Suppressed)
        } else {
            self
        }
    }

    pub const fn status(&self) -> Status {
        self.status
    }

    pub const fn value(&self) -> Option<&T> {
        self.value.as_ref()
    }
}

/// The status of a number of `period` from `source` at the request clock `now`, before any
/// disclosure rule. Suppression is applied afterwards with [`Cell::suppress`].
pub fn assess(period: Period, source: Source, now: OffsetDateTime) -> Status {
    let coverage = match source {
        Source::Serving(coverage) => coverage,
        Source::Unavailable => return Status::Unavailable,
        Source::Disabled => return Status::Disabled,
        Source::NotImplemented => return Status::NotImplemented,
    };
    let (Some(from), Some(watermark)) = (coverage.from, coverage.watermark) else {
        return Status::NotCollected {
            collecting_from: coverage.from,
        };
    };
    let Some(target) = period.target(watermark) else {
        return Status::Unavailable;
    };
    let covered = target.intersect(Span {
        start: from,
        end: watermark,
    });
    if target.is_empty() || covered.is_empty() {
        return Status::NotCollected {
            collecting_from: (from >= target.end).then_some(from),
        };
    }
    if covered != target {
        Status::Partial { covered }
    } else if now - watermark > STALE_AFTER {
        Status::Stale { as_of: watermark }
    } else {
        Status::Observed
    }
}

/// The status of a number that is current at the source's watermark rather than a sum over a
/// period (a Top table, ANL-M-07/08). No coverage start applies: the number is observed while
/// the watermark is fresh, stale afterwards, and not collected before the first complete pass.
/// Whether its rows are complete is the caller's rule ([`super::top::exact`]).
pub fn assess_current(source: Source, now: OffsetDateTime) -> Status {
    let coverage = match source {
        Source::Serving(coverage) => coverage,
        Source::Unavailable => return Status::Unavailable,
        Source::Disabled => return Status::Disabled,
        Source::NotImplemented => return Status::NotImplemented,
    };
    match coverage.watermark {
        None => Status::NotCollected {
            collecting_from: None,
        },
        Some(watermark) if now - watermark > STALE_AFTER => Status::Stale { as_of: watermark },
        Some(_) => Status::Observed,
    }
}
