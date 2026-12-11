//! Staff analytics ("Thống kê quản trị", Epic #971, ANL-* in
//! docs/domains/analytics/metric-dictionary.md): the pure rules every analytics caller shares.
//! Rollup jobs, the Staff handler and tests call these instead of restating a period, a
//! threshold or a comparison. Nothing here reads a clock, a database or the network: the request
//! clock (`now`) and each source's coverage are inputs.
//!
//! - [`period`]: Vietnam days, whole 7/30-day periods, "today so far" and the previous period.
//! - [`reading`]: the single status of a published number (observed, partial, stale, not
//!   collected, suppressed, unavailable, disabled, not implemented) and the value it may carry.
//! - [`compare`]: absolute and relative change between two periods, or why there is none.
//! - [`contributors`]: the cohorts behind a return rate and the days kept per person (#1033).
//! - [`disclosure`]: small-sample suppression and complementary suppression of partitions.
//! - [`top`]: ranked tables with one unit each and a stable tie-break.
//! - [`window`]: the whole days a content number (new works, older works still read) counts.
//!
//! The proposal behind these rules is `VDR-ADMIN-ANALYTICS@r1` (PENDING); the thresholds and the
//! freshness bound live in one place each and are checked against the dictionary by the tests.

pub mod compare;
pub mod contributors;
pub mod disclosure;
pub mod period;
pub mod reading;
pub mod top;
pub mod window;

#[cfg(test)]
mod tests;
