use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use time::macros::datetime;

use super::*;
use crate::persistence::analytics::search::{DayCounts, GroupCounts};

fn tag(n: u128) -> TagId {
    TagId::from_uuid(Uuid::from_u128(n))
}

fn day(at: OffsetDateTime) -> time::Date {
    period::day_of(at)
}

#[test]
fn a_sample_keeps_distinct_groups_and_nothing_else() {
    let sample = SearchSample::new(true, [tag(1), tag(2), tag(1), tag(3), tag(4), tag(5)]);
    assert!(sample.empty());
    assert_eq!(
        sample.groups().collect::<Vec<_>>(),
        [1, 2, 3, 4].map(Uuid::from_u128),
        "at most MAX_FILTER_TAGS, repeated ones once"
    );
    assert_eq!(SearchSample::new(false, []).groups().count(), 0);
    // The whole sample is a flag and four identities: no room for text.
    assert!(std::mem::size_of::<SearchSample>() <= 1 + 17 * MAX_FILTER_TAGS);
}

#[test]
fn off_records_nothing_and_drains_nothing() {
    let samples = SearchSamples::off();
    assert!(!samples.is_on());
    samples.record(&SearchSample::new(true, [tag(1)]));
    assert_eq!(samples.drain(), None);
    assert_eq!(samples.restore(Batch::default()), 0);
    assert!(SearchSettings::default().samples().is_on());
}

#[test]
fn samples_are_counted_by_vietnam_day_across_midnight() {
    let samples = SearchSamples::on();
    // 23:59:59 and 00:00:00 at UTC+7.
    let before = datetime!(2026-12-10 16:59:59 UTC);
    let after = datetime!(2026-12-10 17:00:00 UTC);
    samples.record_with(&SearchSample::new(true, [tag(1)]), || before);
    samples.record_with(&SearchSample::new(false, [tag(1)]), || before);
    samples.record_with(&SearchSample::new(true, []), || after);
    let (drained, batch) = samples.drain_with(|| after).unwrap();
    assert_eq!(drained, after);
    assert_eq!(day(before), time::macros::date!(2026 - 12 - 10));
    assert_eq!(day(after), time::macros::date!(2026 - 12 - 11));
    assert_eq!(
        batch.days,
        BTreeMap::from([
            (
                day(before),
                DayCounts {
                    requests: 2,
                    empty: 1,
                    dropped: 0
                }
            ),
            (
                day(after),
                DayCounts {
                    requests: 1,
                    empty: 1,
                    dropped: 0
                }
            ),
        ])
    );
    assert_eq!(
        batch.groups,
        BTreeMap::from([(
            (day(before), Uuid::from_u128(1)),
            GroupCounts {
                requests: 2,
                empty: 1
            }
        )])
    );
    // The swap left an empty tally behind.
    assert!(samples.drain().unwrap().1.is_empty());
}

#[test]
fn a_full_tally_drops_whole_samples_and_counts_them() {
    let samples = SearchSamples::on();
    let at = datetime!(2026-12-10 03:00 UTC);
    for n in 0..MAX_GROUP_KEYS as u128 {
        samples.record_with(&SearchSample::new(false, [tag(n)]), || at);
    }
    // Known keys still count; a sample needing one new key is dropped whole, its known keys too.
    samples.record_with(&SearchSample::new(true, [tag(7)]), || at);
    samples.record_with(&SearchSample::new(true, [tag(7), tag(u128::MAX)]), || at);
    samples.record_with(&SearchSample::new(true, []), || at);
    let (_, batch) = samples.drain_with(|| at).unwrap();
    assert_eq!(
        batch.days[&day(at)],
        DayCounts {
            requests: MAX_GROUP_KEYS as u64 + 2,
            empty: 2,
            dropped: 1
        }
    );
    assert_eq!(batch.groups.len(), MAX_GROUP_KEYS);
    assert_eq!(
        batch.groups[&(day(at), Uuid::from_u128(7))],
        GroupCounts {
            requests: 2,
            empty: 1
        }
    );
    // A drain frees the keys.
    samples.record_with(&SearchSample::new(true, [tag(u128::MAX)]), || at);
    assert_eq!(
        samples.drain_with(|| at).unwrap().1.days[&day(at)].dropped,
        0
    );
}

#[tokio::test]
async fn retrying_the_same_batch_counts_lost_samples_once() {
    let pool = PgPool::connect_lazy("postgres://localhost/scratch").unwrap();
    pool.close().await; // Every flush fails without connecting.
    let at = datetime!(2026-12-10 03:00 UTC);
    let samples = SearchSamples::on();
    samples.restore(Batch {
        days: BTreeMap::from([(
            day(at),
            DayCounts {
                dropped: 3,
                ..DayCounts::default()
            },
        )]),
        ..Batch::default()
    });
    let mut collector = SearchCollector::new(pool, samples, SearchSettings::default(), at);
    collector.flush(false).await;
    collector.flush(false).await;
    collector.flush(true).await;
    assert_eq!(collector.dropped_total, 3);
}

#[test]
fn a_failed_flush_puts_the_batch_back_within_the_bound() {
    let samples = SearchSamples::on();
    let at = datetime!(2026-12-10 03:00 UTC);
    samples.record_with(&SearchSample::new(true, [tag(1)]), || at);
    let (_, failed) = samples.drain_with(|| at).unwrap();
    samples.record_with(&SearchSample::new(false, [tag(1), tag(2)]), || at);
    assert_eq!(samples.restore(failed), 0);
    let (_, batch) = samples.drain_with(|| at).unwrap();
    assert_eq!(
        batch.days[&day(at)],
        DayCounts {
            requests: 2,
            empty: 1,
            dropped: 0
        }
    );
    assert_eq!(batch.groups[&(day(at), Uuid::from_u128(1))].requests, 2);
    assert_eq!(batch.groups[&(day(at), Uuid::from_u128(2))].requests, 1);

    // A batch whose new keys no longer fit keeps its day total and loses only those group keys.
    for n in 0..MAX_GROUP_KEYS as u128 {
        samples.record_with(&SearchSample::new(false, [tag(n)]), || at);
    }
    let old = Batch {
        days: BTreeMap::from([(
            day(at),
            DayCounts {
                requests: 3,
                empty: 3,
                dropped: 1,
            },
        )]),
        groups: BTreeMap::from([
            (
                (day(at), Uuid::from_u128(1)),
                GroupCounts {
                    requests: 1,
                    empty: 1,
                },
            ),
            (
                (day(at), Uuid::from_u128(u128::MAX)),
                GroupCounts {
                    requests: 2,
                    empty: 2,
                },
            ),
        ]),
    };
    assert_eq!(samples.restore(old), 1);
    let (_, batch) = samples.drain_with(|| at).unwrap();
    assert_eq!(batch.groups.len(), MAX_GROUP_KEYS);
    assert_eq!(
        batch.days[&day(at)],
        DayCounts {
            requests: MAX_GROUP_KEYS as u64 + 3,
            empty: 3,
            dropped: 1
        }
    );
}

#[test]
fn the_switch_is_an_allowlist() {
    let on = SearchSettings::from_lookup(|_| None).unwrap();
    assert!(on.enabled);
    assert_eq!(on.interval, Duration::from_secs(60));
    let off = SearchSettings::from_lookup(|key| {
        (key == "VINK_ANALYTICS_SEARCH").then(|| " disabled ".to_owned())
    })
    .unwrap();
    assert!(!off.enabled);
    assert!(!off.samples().is_on());
    let error = SearchSettings::from_lookup(|_| Some("off".to_owned())).unwrap_err();
    assert!(
        error.starts_with("VINK_ANALYTICS_SEARCH: expected"),
        "{error}"
    );
}

#[tokio::test]
async fn a_stop_ends_a_wait_at_once() {
    let (stop, mut stopped) = watch::channel(false);
    let started = Instant::now();
    let waiting = tokio::spawn(async move { wait(&mut stopped, Duration::from_secs(60)).await });
    stop.send(true).unwrap();
    assert!(waiting.await.unwrap());
    assert!(started.elapsed() < Duration::from_secs(5));
    let (gone, mut stopped) = watch::channel(false);
    drop(gone);
    assert!(wait(&mut stopped, Duration::from_secs(60)).await);
}

/// CHOICE-02 B, only for the measurement: a bounded channel of 1 024 samples and a consumer that
/// folds them into a batch.
struct Channel {
    sender: tokio::sync::mpsc::Sender<(OffsetDateTime, SearchSample)>,
    dropped: AtomicU64,
}

impl Channel {
    fn record(&self, sample: &SearchSample) {
        if self
            .sender
            .try_send((OffsetDateTime::now_utc(), *sample))
            .is_err()
        {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn rss_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix("VmRSS:"))
                .and_then(|kib| kib.trim().trim_end_matches("kB").trim().parse().ok())
        })
        .unwrap_or(0)
}

const THREADS: usize = 8;
const PER_THREAD: usize = 100_000;
/// Distinct tags the samples filter by.
const TAGS: u128 = 60;

struct Run {
    name: String,
    nanos: Vec<u64>,
    dropped: u64,
    held_bytes: usize,
    rss_delta_kib: i64,
}

impl Run {
    fn line(mut self) -> String {
        self.nanos.sort_unstable();
        let at = |q: f64| self.nanos[((self.nanos.len() - 1) as f64 * q) as usize];
        format!(
            "{:<44} n={:>7} p50={:>6}ns p95={:>6}ns p99={:>7}ns max={:>8}ns dropped={:>7} held={:>7}B rss_delta={:>5}KiB",
            self.name,
            self.nanos.len(),
            at(0.50),
            at(0.95),
            at(0.99),
            self.nanos.last().copied().unwrap_or(0),
            self.dropped,
            self.held_bytes,
            self.rss_delta_kib
        )
    }
}

/// [`THREADS`] handler threads record [`PER_THREAD`] samples each (a quarter empty, one or two of
/// [`TAGS`] groups), timing every call; `pace` of busy work follows each call (0: back to back).
/// The latency buffers are allocated and touched before the RSS baseline.
fn measure(
    name: String,
    pace: Duration,
    record: impl Fn(&SearchSample) + Sync,
    after: impl FnOnce() -> (u64, usize),
) -> Run {
    let mut buffers: Vec<Vec<u64>> = (0..THREADS).map(|_| vec![0; PER_THREAD]).collect();
    let before = rss_kib();
    std::thread::scope(|scope| {
        for (thread, nanos) in buffers.iter_mut().enumerate() {
            let record = &record;
            scope.spawn(move || {
                for (i, slot) in nanos.iter_mut().enumerate() {
                    let n = (thread * PER_THREAD + i) as u128;
                    let groups = [tag(n % TAGS), tag((n * 7) % TAGS)];
                    let sample = SearchSample::new(
                        n.is_multiple_of(4),
                        groups.into_iter().take(1 + (n % 2) as usize),
                    );
                    let start = Instant::now();
                    record(&sample);
                    *slot = start.elapsed().as_nanos() as u64;
                    let busy = Instant::now();
                    while busy.elapsed() < pace {
                        std::hint::spin_loop();
                    }
                }
            });
        }
    });
    let rss_delta_kib = rss_kib() as i64 - before as i64;
    let (dropped, held_bytes) = after();
    Run {
        name,
        nanos: buffers.concat(),
        dropped,
        held_bytes,
        rss_delta_kib,
    }
}

/// The bytes a drained tally held: its keys and counts.
fn tally_bytes(batch: &Batch) -> usize {
    batch.days.len() * std::mem::size_of::<(time::Date, search::DayCounts)>()
        + batch.groups.len() * std::mem::size_of::<((time::Date, Uuid), search::GroupCounts)>()
}

fn dropped_in(batch: &Batch) -> u64 {
    batch.days.values().map(|day| day.dropped).sum()
}

/// CHOICE-02 measurement (#1035): the handler-side cost of A (this tally) and B (bounded channel
/// of 1 024, `try_send`, one consumer task) with the flusher or consumer running and stopped, and
/// with A's tally full, back to back and paced at 20 µs of handler work per search.
/// `cargo test -p vink-app --lib analytics_search::tests::choice_02_measurement -- --ignored --nocapture`
#[test]
#[ignore = "measurement; prints numbers"]
fn choice_02_measurement() {
    let mut lines = Vec::new();
    for pace in [Duration::ZERO, Duration::from_micros(20)] {
        let label = |what: &str| format!("{what}, pace {}µs", pace.as_micros());

        // A, flushed every 10 ms by a thread that swaps the tally.
        let samples = SearchSamples::on();
        let flushing = AtomicBool::new(true);
        let held = AtomicU64::new(0);
        let run = std::thread::scope(|scope| {
            scope.spawn(|| {
                while flushing.load(Ordering::Relaxed) {
                    if let Some((_, batch)) = samples.drain() {
                        held.fetch_max(tally_bytes(&batch) as u64, Ordering::Relaxed);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            });
            measure(
                label("A tally, flusher running"),
                pace,
                |s| samples.record(s),
                || {
                    flushing.store(false, Ordering::Relaxed);
                    (0, 0)
                },
            )
        });
        let (_, rest) = samples.drain().unwrap();
        lines.push(
            Run {
                dropped: dropped_in(&rest),
                held_bytes: held.load(Ordering::Relaxed) as usize,
                ..run
            }
            .line(),
        );

        // A with the flusher stopped: everything stays counted in memory, within the bound.
        let samples = SearchSamples::on();
        lines.push(
            measure(
                label("A tally, flusher stopped"),
                pace,
                |s| samples.record(s),
                || {
                    let (_, batch) = samples.drain().unwrap();
                    (dropped_in(&batch), tally_bytes(&batch))
                },
            )
            .line(),
        );

        // A full: every key taken, every sample needs a new one.
        let samples = SearchSamples::on();
        let at = OffsetDateTime::now_utc();
        for n in 0..MAX_GROUP_KEYS as u128 {
            samples.record_with(&SearchSample::new(false, [tag(1_000_000 + n)]), || at);
        }
        lines.push(
            measure(
                label("A tally, full"),
                pace,
                |s| samples.record(s),
                || {
                    let (_, batch) = samples.drain().unwrap();
                    (dropped_in(&batch), tally_bytes(&batch))
                },
            )
            .line(),
        );

        // B with its consumer running on a runtime thread.
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let (sender, mut receiver) = tokio::sync::mpsc::channel(1_024);
        let channel = Channel {
            sender,
            dropped: AtomicU64::new(0),
        };
        let consumer = runtime.spawn(async move {
            let mut batch = Batch::default();
            while let Some((at, sample)) = receiver.recv().await {
                let site = batch.days.entry(period::day_of(at)).or_default();
                site.requests += 1;
                site.empty += u64::from(sample.empty());
                for tag in sample.groups() {
                    let group = batch.groups.entry((period::day_of(at), tag)).or_default();
                    group.requests += 1;
                }
            }
            batch
        });
        let item = std::mem::size_of::<(OffsetDateTime, SearchSample)>();
        lines.push(
            measure(
                label("B channel 1024, consumer running"),
                pace,
                |s| channel.record(s),
                || (channel.dropped.load(Ordering::Relaxed), 1_024 * item),
            )
            .line(),
        );
        drop(channel);
        let _ = runtime.block_on(consumer);

        // B with its consumer stopped: the channel fills, then every sample is dropped.
        let (sender, receiver) = tokio::sync::mpsc::channel(1_024);
        let channel = Channel {
            sender,
            dropped: AtomicU64::new(0),
        };
        lines.push(
            measure(
                label("B channel 1024, consumer stopped"),
                pace,
                |s| channel.record(s),
                || (channel.dropped.load(Ordering::Relaxed), 1_024 * item),
            )
            .line(),
        );
        drop(receiver);
    }
    println!(
        "CHOICE-02 (#1035): {THREADS} handler threads × {PER_THREAD} samples, {TAGS} groups; \
         sample {} bytes, B item {} bytes",
        std::mem::size_of::<SearchSample>(),
        std::mem::size_of::<(OffsetDateTime, SearchSample)>()
    );
    for line in lines {
        println!("{line}");
    }
}
