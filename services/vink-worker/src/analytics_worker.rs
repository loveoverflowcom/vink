//! Staff analytics job (#1028, Epic #971): one pass of every source at start and every
//! [`AnalyticsSettings::interval`] afterwards: views ([`analytics::pass`]), public responses
//! ([`responses::pass`], #1032) and contributors ([`contributors::pass`], #1033), each under its
//! own lease and watermark.
//!
//! `VINK_WORKER_ANALYTICS=disabled` is the technical stop: the worker records it for the Staff
//! read and runs nothing. A failed pass only delays the numbers: it is logged by kind, retried
//! after [`AnalyticsSettings::retry`] (doubling up to the interval), and never ends the loop, so
//! Product, the writer's paths and the other jobs keep running.

use std::time::Duration;

use sqlx::postgres::PgPool;
use tokio::sync::watch;

use crate::persistence::analytics::{self, Bounds, Clock, Pass, contributors, responses};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnalyticsSettings {
    pub enabled: bool,
    /// Cadence of passes: the freshness target of App sources is three of them (15 minutes).
    pub interval: Duration,
    /// First wait after a failed pass.
    pub retry: Duration,
    pub bounds: Bounds,
}

impl Default for AnalyticsSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            interval: Duration::from_secs(300),
            retry: Duration::from_secs(30),
            bounds: Bounds::default(),
        }
    }
}

impl AnalyticsSettings {
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let mut settings = Self::default();
        match get("VINK_WORKER_ANALYTICS").as_deref().map(str::trim) {
            None | Some("" | "enabled") => settings.enabled = true,
            Some("disabled") => settings.enabled = false,
            Some(other) => {
                return Err(format!(
                    "VINK_WORKER_ANALYTICS: expected `enabled` or `disabled`, got `{other}`"
                ));
            }
        }
        Ok(settings)
    }
}

pub struct AnalyticsWorker {
    pool: PgPool,
    settings: AnalyticsSettings,
}

impl AnalyticsWorker {
    pub fn new(pool: PgPool, settings: AnalyticsSettings) -> Self {
        Self { pool, settings }
    }

    /// Supervised loop for a tokio task; returns only on the stop signal or when disabled.
    pub async fn run(self, mut stopped: watch::Receiver<bool>) {
        if !self.settings.enabled {
            if let Err(failure) = analytics::mark_disabled(&self.pool).await {
                tracing::warn!(%failure, "analytics job disabled; the state could not be recorded");
            }
            tracing::warn!("analytics job disabled by configuration: Staff numbers do not move");
            return;
        }
        tracing::info!(
            interval_s = self.settings.interval.as_secs(),
            "analytics job started"
        );
        let mut retry = self.settings.retry;
        loop {
            if *stopped.borrow() {
                break;
            }
            let started = tokio::time::Instant::now();
            // Only App mounts the Identity socket. Request its pass independently of views.
            let accounts = analytics::accounts::request(&self.pool, self.settings.bounds).await;
            if let Err(failure) = accounts {
                tracing::warn!(%failure, "analytics account request failed");
            }
            let views = analytics::pass(&self.pool, self.settings.bounds, Clock::Database).await;
            match &views {
                Ok(Pass::Done(report)) => tracing::info!(
                    elapsed_ms = started.elapsed().as_millis() as u64,
                    days = report.days,
                    chunks = report.chunks,
                    purged = report.purged,
                    collecting = report.coverage_from.is_some(),
                    "analytics views rolled up"
                ),
                Ok(Pass::Busy) => {
                    tracing::info!("analytics views skipped: another worker holds the lease");
                }
                Err(failure) => tracing::warn!(
                    %failure,
                    elapsed_ms = started.elapsed().as_millis() as u64,
                    "analytics views pass failed; numbers keep their last watermark"
                ),
            }
            // Its own lease and watermark (#1032): a failed views pass does not hold it back.
            let started = tokio::time::Instant::now();
            let responses =
                responses::pass(&self.pool, self.settings.bounds, Clock::Database).await;
            match &responses {
                Ok(Pass::Done(report)) => tracing::info!(
                    elapsed_ms = started.elapsed().as_millis() as u64,
                    days = report.days,
                    endorsed = report.candidates.0,
                    commented = report.candidates.1,
                    purged = report.purged,
                    "analytics responses rolled up"
                ),
                Ok(Pass::Busy) => {
                    tracing::info!("analytics responses skipped: another worker holds the lease");
                }
                Err(failure) => tracing::warn!(
                    %failure,
                    elapsed_ms = started.elapsed().as_millis() as u64,
                    "analytics responses pass failed; numbers keep their last watermark"
                ),
            }
            let started = tokio::time::Instant::now();
            let contributed =
                contributors::pass(&self.pool, self.settings.bounds, Clock::Database).await;
            match &contributed {
                Ok(Pass::Done(report)) => tracing::info!(
                    elapsed_ms = started.elapsed().as_millis() as u64,
                    person_days = report.person_days,
                    windows = report.windows,
                    cohorts = report.cohorts,
                    purged = report.purged,
                    "analytics contributors rolled up"
                ),
                Ok(Pass::Busy) => {
                    tracing::info!(
                        "analytics contributors skipped: another worker holds the lease"
                    );
                }
                Err(failure) => tracing::warn!(
                    %failure,
                    elapsed_ms = started.elapsed().as_millis() as u64,
                    "analytics contributors pass failed; numbers keep their last watermark"
                ),
            }
            let wait = if accounts.is_err()
                || views.is_err()
                || responses.is_err()
                || contributed.is_err()
            {
                let wait = retry;
                retry = (retry * 2).min(self.settings.interval);
                wait
            } else {
                retry = self.settings.retry;
                self.settings.interval
            };
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = stopped.changed() => {}
            }
        }
        tracing::info!("analytics job stopping on signal");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_parse_the_switch() {
        let on = AnalyticsSettings::from_lookup(|_| None).unwrap();
        assert!(on.enabled);
        assert_eq!(on.interval, Duration::from_secs(300));
        assert_eq!(on.bounds.statement_timeout_ms, 2_000);
        assert_eq!(on.bounds.lock_timeout_ms, 100);
        let off = AnalyticsSettings::from_lookup(|key| {
            (key == "VINK_WORKER_ANALYTICS").then(|| "disabled".to_owned())
        })
        .unwrap();
        assert!(!off.enabled);
        assert!(AnalyticsSettings::from_lookup(|_| Some("maybe".to_owned())).is_err());
    }
}
