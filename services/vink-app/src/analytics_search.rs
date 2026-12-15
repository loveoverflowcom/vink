//! Search samples for Staff analytics (#1035, Epic #971; ANL-08, ANL-M-13; Q08; CHOICE-02 A).
//!
//! **On the search path.** After `GET /api/v1/works` has a successful first page for a query, the
//! handler builds a [`SearchSample`] (whether the page is empty, and the groups of the public tags
//! the request filtered by, already resolved by the use case) and calls [`SearchSamples::record`].
//! That call is synchronous: it takes a short lock on a bounded in-memory tally keyed by the
//! Vietnam day and the group, adds one, and returns. No SQL, I/O, allocation of text or `await`;
//! the query text never reaches this module. A sample that would need a new group key while the
//! tally holds [`MAX_GROUP_KEYS`] of them is dropped and counted on its day. The day keys are not
//! capped: there is one per day since the last successful flush.
//!
//! **Off the search path.** [`SearchCollector`] runs in `vink-app serve`. At start it opens a run
//! ([`search::open`]), recording a gap when the previous process stopped without its final flush
//! or sampling was off. Every [`SearchSettings::interval`] it swaps the tally for an empty one and
//! adds the batch to the day rows in one short transaction ([`search::flush`]); a failed flush
//! puts the batch back and the watermark stays, so the numbers turn stale rather than wrong. On
//! shutdown, after the server has stopped taking requests, a final flush closes the run.
//!
//! CHOICE-02 chose A (this tally) over B (a bounded channel of 1 024 samples and a consumer): both
//! cost the handler well under a microsecond, but B drops every sample once its consumer stops,
//! while A keeps counting within its bound. The measurement is
//! [`tests::choice_02_measurement`].

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use sqlx::postgres::PgPool;
use time::OffsetDateTime;
use tokio::sync::watch;
use uuid::Uuid;

use crate::application::catalog::TagResolution;
use crate::application::discovery::WorkPage;
use crate::domain::analytics::period;
use crate::domain::discovery::MAX_FILTER_TAGS;
use crate::domain::ids::TagId;
use crate::persistence::analytics::Bounds;
use crate::persistence::analytics::search::{self, Batch};

/// The most (day, group) keys the tally holds. A public catalog has a few hundred tags at most;
/// a minute of searches touches a handful. The bound only matters when flushes keep failing.
pub const MAX_GROUP_KEYS: usize = 4_096;

/// One search, as Analytics keeps it: whether its first page was empty and the groups it filtered
/// by (a tag, or the root theme of a child theme), at most [`MAX_FILTER_TAGS`], distinct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchSample {
    empty: bool,
    groups: [Option<Uuid>; MAX_FILTER_TAGS],
}

impl SearchSample {
    /// A sample of a page that was `empty`, filtered by `groups`. Repeated groups count once;
    /// more than [`MAX_FILTER_TAGS`] cannot come from a valid request and are ignored.
    pub fn new(empty: bool, groups: impl IntoIterator<Item = TagId>) -> Self {
        let mut kept = [None; MAX_FILTER_TAGS];
        let mut len = 0;
        for group in groups {
            let group = Some(group.as_uuid());
            if len < MAX_FILTER_TAGS && !kept.contains(&group) {
                kept[len] = group;
                len += 1;
            }
        }
        Self {
            empty,
            groups: kept,
        }
    }

    /// The sample of a successful first page, or `None` when the request had no query (the
    /// default feed or a filter alone). The use case already reports the query as `None` when it
    /// was absent or blank. A filter that did not name an active tag (unknown, retired or an
    /// unresolved merge) gives no group; the sample still counts site-wide.
    pub fn of_first_page(page: &WorkPage) -> Option<Self> {
        page.query.as_ref()?;
        let groups = page
            .filters
            .iter()
            .filter_map(|filter| match &filter.resolution {
                Some(TagResolution::Canonical(tag) | TagResolution::Redirect(tag)) => {
                    Some(tag.parent().unwrap_or(tag.id()))
                }
                Some(TagResolution::Retired { .. }) | None => None,
            });
        Some(Self::new(page.works.is_empty(), groups))
    }

    pub fn empty(&self) -> bool {
        self.empty
    }

    pub fn groups(&self) -> impl Iterator<Item = Uuid> + '_ {
        self.groups.iter().flatten().copied()
    }
}

/// The in-memory tally of the samples since the last flush. Cloning shares it. Off, it records
/// nothing ([`Self::off`], the default, and every test router that does not ask for it).
#[derive(Debug, Clone, Default)]
pub struct SearchSamples {
    tally: Option<Arc<Mutex<Batch>>>,
}

impl SearchSamples {
    /// A tally that counts.
    pub fn on() -> Self {
        Self {
            tally: Some(Arc::default()),
        }
    }

    /// Sampling switched off: [`Self::record`] does nothing.
    pub fn off() -> Self {
        Self::default()
    }

    pub fn is_on(&self) -> bool {
        self.tally.is_some()
    }

    /// Count `sample` on today's Vietnam day. Never waits for anything but the tally's lock, held
    /// for a few map operations.
    pub fn record(&self, sample: &SearchSample) {
        self.record_with(sample, OffsetDateTime::now_utc);
    }

    /// [`Self::record`] at the instant `now` returns, read under the lock so that a sample handled
    /// before a drain's instant is in that drain.
    pub fn record_with(&self, sample: &SearchSample, now: impl FnOnce() -> OffsetDateTime) {
        let Some(mut tally) = self.lock() else {
            return;
        };
        let day = period::day_of(now());
        let new_keys = sample
            .groups()
            .filter(|tag| !tally.groups.contains_key(&(day, *tag)))
            .count();
        let fits = tally.groups.len() + new_keys <= MAX_GROUP_KEYS;
        let site = tally.days.entry(day).or_default();
        if !fits {
            site.dropped = site.dropped.saturating_add(1);
            return;
        }
        site.requests = site.requests.saturating_add(1);
        site.empty = site.empty.saturating_add(u64::from(sample.empty));
        for tag in sample.groups() {
            let group = tally.groups.entry((day, tag)).or_default();
            group.requests = group.requests.saturating_add(1);
            group.empty = group.empty.saturating_add(u64::from(sample.empty));
        }
    }

    /// Swap the tally for an empty one: the batch and the instant of the swap. `None` when off.
    pub fn drain(&self) -> Option<(OffsetDateTime, Batch)> {
        self.drain_with(OffsetDateTime::now_utc)
    }

    pub fn drain_with(
        &self,
        now: impl FnOnce() -> OffsetDateTime,
    ) -> Option<(OffsetDateTime, Batch)> {
        let mut tally = self.lock()?;
        Some((now(), std::mem::take(&mut *tally)))
    }

    /// Put back a batch whose flush failed, so the next flush carries it. The day counts always
    /// fit; a group key that no longer fits under [`MAX_GROUP_KEYS`] is discarded and its samples
    /// stay in the day's total only. Returns how many group keys were discarded.
    pub fn restore(&self, batch: Batch) -> usize {
        let Some(mut tally) = self.lock() else {
            return 0;
        };
        for (day, counts) in batch.days {
            let site = tally.days.entry(day).or_default();
            site.requests = site.requests.saturating_add(counts.requests);
            site.empty = site.empty.saturating_add(counts.empty);
            site.dropped = site.dropped.saturating_add(counts.dropped);
        }
        let mut discarded = 0;
        for (key, counts) in batch.groups {
            if !tally.groups.contains_key(&key) && tally.groups.len() >= MAX_GROUP_KEYS {
                discarded += 1;
                continue;
            }
            let group = tally.groups.entry(key).or_default();
            group.requests = group.requests.saturating_add(counts.requests);
            group.empty = group.empty.saturating_add(counts.empty);
        }
        discarded
    }

    fn lock(&self) -> Option<MutexGuard<'_, Batch>> {
        // A panic while holding the lock leaves whole counts behind: keep using them.
        Some(
            self.tally
                .as_ref()?
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }
}

/// `VINK_ANALYTICS_SEARCH=enabled|disabled` (default `enabled`) and the flush cadence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchSettings {
    pub enabled: bool,
    /// Flush cadence; the numbers are stale after 15 minutes without a flush.
    pub interval: Duration,
    /// First wait after a failed start, doubling up to the interval.
    pub retry: Duration,
    pub bounds: Bounds,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            interval: Duration::from_secs(60),
            retry: Duration::from_secs(5),
            bounds: Bounds::default(),
        }
    }
}

impl SearchSettings {
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let mut settings = Self::default();
        match get("VINK_ANALYTICS_SEARCH").as_deref().map(str::trim) {
            None | Some("" | "enabled") => settings.enabled = true,
            Some("disabled") => settings.enabled = false,
            Some(other) => {
                return Err(format!(
                    "VINK_ANALYTICS_SEARCH: expected `enabled` or `disabled`, got `{other}`"
                ));
            }
        }
        Ok(settings)
    }

    /// The tally the router records into: off when sampling is switched off.
    pub fn samples(&self) -> SearchSamples {
        if self.enabled {
            SearchSamples::on()
        } else {
            SearchSamples::off()
        }
    }
}

/// The flushing side of the tally, for a tokio task of `vink-app serve`.
pub struct SearchCollector {
    pool: PgPool,
    samples: SearchSamples,
    settings: SearchSettings,
    started: OffsetDateTime,
    run: Uuid,
    dropped_total: u64,
}

impl SearchCollector {
    /// `started`: when this process began taking requests, the end of a gap left by its
    /// predecessor.
    pub fn new(
        pool: PgPool,
        samples: SearchSamples,
        settings: SearchSettings,
        started: OffsetDateTime,
    ) -> Self {
        Self {
            pool,
            samples,
            settings,
            started,
            run: Uuid::new_v4(),
            dropped_total: 0,
        }
    }

    /// Runs until `stopped` turns true (or its sender is gone), then flushes once more and closes
    /// the run. Send the stop only after the server has stopped taking requests.
    pub async fn run(mut self, mut stopped: watch::Receiver<bool>) {
        if !self.samples.is_on() {
            if let Err(failure) = search::mark_disabled(&self.pool, self.started).await {
                tracing::warn!(%failure, "search sampling disabled; the state could not be recorded");
            }
            tracing::warn!("search sampling disabled by configuration: Staff numbers do not move");
            return;
        }
        let mut retry = self.settings.retry;
        loop {
            match search::open(&self.pool, self.settings.bounds, self.run, self.started).await {
                Ok(opened) => {
                    tracing::info!(
                        interval_s = self.settings.interval.as_secs(),
                        gap = opened.gap.is_some(),
                        "search sampling started"
                    );
                    break;
                }
                Err(failure) => tracing::warn!(
                    %failure,
                    "search sampling could not start; samples stay in memory until it does"
                ),
            }
            if wait(&mut stopped, retry).await {
                return;
            }
            retry = (retry * 2).min(self.settings.interval);
        }
        loop {
            let stopping = wait(&mut stopped, self.settings.interval).await;
            self.flush(stopping).await;
            if stopping {
                break;
            }
        }
        tracing::info!(
            dropped_total = self.dropped_total,
            "search sampling stopped"
        );
    }

    async fn flush(&mut self, closing: bool) {
        let Some((drained, batch)) = self.samples.drain() else {
            return;
        };
        let (requests, dropped) = batch.days.values().fold((0_u64, 0_u64), |sum, day| {
            (
                sum.0.saturating_add(day.requests),
                sum.1.saturating_add(day.dropped),
            )
        });
        let result = search::flush(
            &self.pool,
            self.settings.bounds,
            self.run,
            drained,
            &batch,
            closing,
        )
        .await;
        // A failed batch is restored with its dropped count. Count it exactly once,
        // when it leaves the retry loop (including an unsuccessful final flush).
        if result.is_ok() || closing {
            self.dropped_total = self.dropped_total.saturating_add(dropped);
        }
        match result {
            Ok(flushed) => {
                if dropped > 0 {
                    tracing::warn!(
                        requests,
                        dropped,
                        dropped_total = self.dropped_total,
                        "search samples dropped: the tally was full"
                    );
                }
                if !flushed.held {
                    tracing::warn!(
                        requests,
                        "search samples added; another process holds the search source, so the watermark did not move"
                    );
                }
            }
            Err(failure) => {
                search::record_failure(&self.pool, self.settings.bounds, self.run, failure).await;
                let discarded = self.samples.restore(batch);
                tracing::warn!(
                    %failure,
                    closing,
                    requests,
                    discarded_group_keys = discarded,
                    "search sample flush failed; the batch waits for the next flush"
                );
                if closing {
                    tracing::warn!(
                        "search samples since the last flush are lost; the next start records the gap"
                    );
                }
            }
        }
    }
}

/// Wait `period` or until stopped; true when stopped.
async fn wait(stopped: &mut watch::Receiver<bool>, period: Duration) -> bool {
    if *stopped.borrow() {
        return true;
    }
    tokio::select! {
        _ = tokio::time::sleep(period) => *stopped.borrow(),
        changed = stopped.changed() => changed.is_err() || *stopped.borrow(),
    }
}

#[cfg(test)]
mod tests;
