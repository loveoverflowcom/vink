//! Search samples on real PostgreSQL (#1035, Epic #971; ANL-08, ANL-M-13; CHOICE-02 A), through
//! the production router: which requests of `GET /api/v1/works` are samples (AC-01), that no query
//! text reaches the rows, the Staff payload or the logs (AC-02), that a full tally or a stopped
//! flush changes neither the results nor the statements of a search (AC-03, AC-04), and the run,
//! flush, gap and purge rules of the rollup. The block rules are `http::staff_analytics::tests`;
//! the handler-side cost of the tally is `analytics_search::tests::choice_02_measurement`.

use std::sync::Mutex;

use time::OffsetDateTime;
use time::macros::{date, datetime};
use tokio::sync::watch;
use tracing::instrument::WithSubscriber;
use tracing_subscriber::layer::SubscriberExt;
use vink_app::analytics_search::{
    MAX_GROUP_KEYS, SearchCollector, SearchSample, SearchSamples, SearchSettings,
};
use vink_app::domain::analytics::period::{self, DayRange, Span};
use vink_app::domain::ids::TagId;
use vink_app::domain::taxonomy::{CatalogChange, TagFacet};
use vink_app::http::StaffAnalytics;
use vink_app::persistence::analytics::Bounds;
use vink_app::persistence::analytics::search::{
    self, Batch, DayCounts, GroupCounts, SearchDay, SearchGroup,
};
use vink_app::persistence::moderation;

use super::discovery::{
    self, BASE, KY_UC, Meta, TAN_VAN, THO, curate, label, publish, setup, work,
};
use super::*;

/// A child theme of Ký ức: its searches count under the root.
const TUOI_THO: TagId = discovery::tag(21);
const ADMIN: Uuid = dev_seed::OTHER_PRINCIPAL;
const BOUNDS: Bounds = Bounds {
    statement_timeout_ms: 2_000,
    lock_timeout_ms: 100,
};

fn sampled(pool: &PgPool, samples: &SearchSamples) -> Router {
    router(
        AppState::new(
            Vink::new(PgStore::new(pool.clone())),
            Arc::new(HeaderIdentity),
            ORIGIN,
            std::path::Path::new("target/site"),
        )
        .with_staff(Some(staff_test_entrance()))
        .with_directory(Arc::new(StaffTestDirectory(Vink::new(PgStore::new(
            pool.clone(),
        )))))
        .with_staff_analytics(StaffAnalytics::new(true, None))
        .with_search_samples(samples.clone()),
    )
}

/// The #98 catalog, a child theme no work carries (authors choose root themes), and three public
/// works: two match `mưa`.
async fn library(pool: &PgPool) {
    // Only the seeded catalog: the tests here build their own router with sampling.
    let _ = setup(pool).await;
    curate(
        pool,
        CatalogChange::Create {
            id: TUOI_THO,
            facet: TagFacet::Theme,
            label: label("Tuổi thơ"),
            description: None,
            parent: Some(KY_UC),
        },
    )
    .await;
    let hour = time::Duration::hours(1);
    let author = dev_seed::SAMPLE_AUTHOR;
    let tags = |form, themes| Meta::Tags(Some(form), themes);
    publish(
        pool,
        work(1),
        author,
        "Mưa trên phố",
        BASE,
        tags(THO, &[KY_UC]),
    )
    .await;
    publish(
        pool,
        work(2),
        author,
        "Mưa đầu mùa",
        BASE + hour,
        tags(TAN_VAN, &[]),
    )
    .await;
    publish(
        pool,
        work(3),
        ADMIN,
        "Phố cũ",
        BASE + hour * 2,
        Meta::Untagged,
    )
    .await;
}

fn encode(text: &str) -> String {
    form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

fn slug(text: &str) -> String {
    encode(label(text).slug().as_str())
}

async fn get_works(app: &Router, query: &str, headers: &[(&str, &str)]) -> (StatusCode, Value) {
    let (status, _, body) = send_raw_request(
        app,
        "GET",
        &format!("/api/v1/works{query}"),
        None,
        headers,
        Vec::new(),
    )
    .await;
    let body = String::from_utf8(body).unwrap();
    (status, serde_json::from_str(&body).unwrap_or(Value::Null))
}

fn etag_of(headers: &axum::http::HeaderMap) -> Option<String> {
    headers
        .get(header::ETAG)
        .map(|value| value.to_str().unwrap().to_owned())
}

fn drained(samples: &SearchSamples) -> Batch {
    samples.drain().unwrap().1
}

/// The site counts of a batch, every day together.
fn site(batch: &Batch) -> DayCounts {
    batch
        .days
        .values()
        .fold(DayCounts::default(), |sum, day| DayCounts {
            requests: sum.requests + day.requests,
            empty: sum.empty + day.empty,
            dropped: sum.dropped + day.dropped,
        })
}

fn groups(batch: &Batch) -> Vec<(Uuid, GroupCounts)> {
    batch
        .groups
        .iter()
        .map(|((_, tag), counts)| (*tag, *counts))
        .collect()
}

/// AC-01: only a successful first page of a query, asked with GET by a client that means it.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn only_successful_first_pages_of_a_query_are_sampled(pool: PgPool) {
    library(&pool).await;
    let samples = SearchSamples::on();
    let app = sampled(&pool, &samples);
    let mua = encode("mưa");
    let tho = slug("Thơ");

    // Samples: a match, a miss, a form, a child theme (no work carries it; it counts under its
    // root), an unknown tag, a first page with a next page.
    let sampled_queries = [
        (format!("?q={mua}"), 2),
        (format!("?q={}", encode("không có đâu")), 0),
        (format!("?q={mua}&tag={tho}"), 1),
        (format!("?q={mua}&tag={}", slug("Tuổi thơ")), 0),
        (format!("?q={mua}&tag={}", slug("Không tồn tại")), 0),
        (format!("?q={mua}&limit=1"), 1),
    ];
    let mut next = None;
    for (query, found) in &sampled_queries {
        let (status, body) = get_works(&app, query, &[]).await;
        assert_eq!(status, StatusCode::OK, "{query}: {body}");
        assert_eq!(body["works"].as_array().unwrap().len(), *found, "{query}");
        if query.ends_with("limit=1") {
            next = body["next_cursor"].as_str().map(str::to_owned);
        }
    }
    let batch = drained(&samples);
    assert_eq!(
        site(&batch),
        DayCounts {
            requests: 6,
            empty: 3,
            dropped: 0
        }
    );
    assert_eq!(
        groups(&batch),
        [
            (
                THO.as_uuid(),
                GroupCounts {
                    requests: 1,
                    empty: 0
                }
            ),
            (
                KY_UC.as_uuid(),
                GroupCounts {
                    requests: 1,
                    empty: 1
                }
            ),
        ]
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>()
        .into_iter()
        .collect::<Vec<_>>()
    );

    // Not samples: the page after a cursor, a blank query, the default feed, a filter alone, a
    // refused query, HEAD, an announced prefetch, the writer's own searches.
    let next = next.expect("a second page");
    for query in [
        format!("?q={mua}&limit=1&cursor={}", encode(&next)),
        "?q=%20%20".to_owned(),
        String::new(),
        format!("?tag={tho}"),
    ] {
        let (status, body) = get_works(&app, &query, &[]).await;
        assert_eq!(status, StatusCode::OK, "{query}: {body}");
    }
    // A query without a letter or digit is refused (422) before any read.
    let (status, _) = get_works(&app, "?q=%25_", &[]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _, _) = send_raw_request(
        &app,
        "HEAD",
        &format!("/api/v1/works?q={mua}"),
        None,
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    for header in [
        ("sec-purpose", "prefetch"),
        ("purpose", "prefetch"),
        ("x-moz", "prefetch"),
    ] {
        let (status, _) = get_works(&app, &format!("?q={mua}"), &[header]).await;
        assert_eq!(status, StatusCode::OK);
    }
    for path in ["/api/v1/drafts", "/api/v1/author/works"] {
        let (status, _, body) = call(
            &app,
            "GET",
            &format!("{path}?q={mua}"),
            Some(dev_seed::SAMPLE_AUTHOR),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
    }
    // A database error: the search fails, nothing is counted. (A view binds the table by OID,
    // so the view the search reads is the one moved away.)
    sqlx::query("ALTER VIEW readable_work_publications RENAME TO readable_work_publications_moved")
        .execute(&pool)
        .await
        .unwrap();
    let (status, _) = get_works(&app, &format!("?q={mua}"), &[]).await;
    assert!(status.is_server_error(), "{status}");
    sqlx::query("ALTER VIEW readable_work_publications_moved RENAME TO readable_work_publications")
        .execute(&pool)
        .await
        .unwrap();
    assert!(drained(&samples).is_empty());

    // A conditional revalidation still ran the search at the origin: it is a sample.
    let path = format!("/api/v1/works?q={mua}");
    let (_, headers, _) = send_raw_request(&app, "GET", &path, None, &[], Vec::new()).await;
    let etag = etag_of(&headers).expect("an ETag");
    let (status, _, _) = send_raw_request(
        &app,
        "GET",
        &path,
        None,
        &[("if-none-match", etag.as_str())],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert_eq!(site(&drained(&samples)).requests, 2);
}

/// Every event of every target while the future runs, as plain text.
#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<String>>>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Events {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        struct Text(String);
        impl tracing::field::Visit for Text {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                self.0.push_str(&format!(" {}={value:?}", field.name()));
            }
            fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
                self.0.push_str(&format!(" {}={value}", field.name()));
            }
        }
        let mut text = Text(event.metadata().target().to_owned());
        event.record(&mut text);
        self.0.lock().unwrap().push(text.0);
    }

    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _: &tracing::span::Id,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) {
        struct Text(String);
        impl tracing::field::Visit for Text {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                self.0.push_str(&format!(" {}={value:?}", field.name()));
            }
        }
        let mut text = Text(format!("span {}", attrs.metadata().name()));
        attrs.record(&mut text);
        self.0.lock().unwrap().push(text.0);
    }
}

/// AC-02: words that name a person or a place never reach a row, the Staff payload or a log line
/// of the request, the flush or the read; the tables have no column that could hold them.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn query_text_reaches_no_row_payload_or_log(pool: PgPool) {
    library(&pool).await;
    moderation::add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        PrincipalId::from_uuid(ADMIN),
        None,
    )
    .await
    .unwrap();
    let samples = SearchSamples::on();
    let app = sampled(&pool, &samples);
    let secrets = [
        "an.nguyen@example.com",
        "0912 345 678",
        "Nguyễn Văn An",
        "mưa thu Hà Nội",
    ];
    let events = Events::default();
    let dispatch = tracing::Dispatch::new(
        tracing_subscriber::registry()
            .with(events.clone())
            .with(tracing_subscriber::filter::LevelFilter::TRACE),
    );
    let settings = SearchSettings {
        interval: std::time::Duration::from_millis(20),
        ..SearchSettings::default()
    };
    let (stop, stopped) = watch::channel(false);
    let collector = tokio::spawn(
        SearchCollector::new(
            pool.clone(),
            samples.clone(),
            settings,
            OffsetDateTime::now_utc(),
        )
        .run(stopped)
        .with_subscriber(dispatch.clone()),
    );
    let overview = async {
        for secret in secrets {
            for tag in [String::new(), format!("&tag={}", slug("Thơ"))] {
                let (status, _) =
                    get_works(&app, &format!("?q={}{tag}", encode(secret)), &[]).await;
                assert_eq!(status, StatusCode::OK);
            }
        }
        stop.send(true).unwrap();
        collector.await.unwrap();
        let (status, _, body) = call(
            &app,
            "GET",
            "/api/v1/staff/analytics/overview?period=today",
            Some(ADMIN),
            Some(ORIGIN),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }
    .with_subscriber(dispatch)
    .await;
    let overview: Value = json(&overview);
    let search = &overview["search"];
    // Sampling began this minute: today is covered from the collector's start only.
    assert_eq!(
        search["empty_results"]["status"]["state"], "partial",
        "{search}"
    );
    assert!(
        search["empty_results"]["status"]["covered_from"].is_string(),
        "{search}"
    );
    assert_eq!(search["empty_results"]["denominator"], 8);
    assert_eq!(search["empty_results"]["numerator"], 8);
    assert_eq!(search["groups"], json!([]), "4 samples of Thơ are below 20");

    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT row_to_json(t)::text FROM analytics_search_days t
         UNION ALL SELECT row_to_json(t)::text FROM analytics_search_group_days t
         UNION ALL SELECT row_to_json(t)::text FROM analytics_search_gaps t
         UNION ALL SELECT row_to_json(t)::text FROM analytics_search_state t",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let logs = events.0.lock().unwrap().join("\n");
    assert!(logs.contains("search sampling started"), "{logs}");
    let overview = overview.to_string();
    for secret in secrets {
        use sha2::{Digest, Sha256};
        let lower = secret.to_lowercase();
        let hash: String = Sha256::digest(lower.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        for needle in [secret, lower.as_str(), &encode(secret), &hash] {
            for (place, text) in [("rows", rows.join("\n")), ("payload", overview.clone())] {
                assert!(!text.contains(needle), "{place} holds {needle:?}");
            }
            assert!(!logs.contains(needle), "a log holds {needle:?}");
        }
        for word in lower
            .split_whitespace()
            .filter(|word| word.chars().count() > 3)
        {
            assert!(!rows.join("\n").contains(word), "rows hold {word:?}");
        }
    }
    // No column of the search tables can hold text but the bounded failure kind.
    let columns: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT table_name::text, column_name::text, data_type::text FROM information_schema.columns
          WHERE table_name LIKE 'analytics_search%' ORDER BY 1, 2",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(!columns.is_empty());
    for (table, column, kind) in &columns {
        let textual = kind == "text" || kind.contains("char") || kind == "json" || kind == "jsonb";
        assert!(
            !textual || (table == "analytics_search_state" && column == "failure"),
            "{table}.{column} is {kind}"
        );
    }
}

/// Each statement sqlx sends while the future runs.
#[derive(Clone, Default)]
struct Statements(Arc<Mutex<Vec<String>>>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Statements {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        if event.metadata().target() == "sqlx::query" {
            self.0.lock().unwrap().push(String::new());
        }
    }
}

/// AC-03/AC-04: off, on, full or with nobody flushing, a search answers the same bytes with the
/// same statements; the full tally counts the sample it could not keep.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_full_or_unflushed_tally_changes_neither_answer_nor_statements(pool: PgPool) {
    library(&pool).await;
    let path = format!("/api/v1/works?q={}&tag={}", encode("mưa"), slug("Thơ"));
    let off = SearchSamples::off();
    let on = SearchSamples::on();
    let full = SearchSamples::on();
    let now = OffsetDateTime::now_utc();
    for n in 0..MAX_GROUP_KEYS as u128 {
        full.record_with(
            &SearchSample::new(false, [TagId::from_uuid(Uuid::from_u128(n))]),
            || now,
        );
    }
    let mut answers = Vec::new();
    for samples in [&off, &on, &full] {
        let app = sampled(&pool, samples);
        // Warm the connection's statement cache, then count one request.
        send_raw_request(&app, "GET", &path, None, &[], Vec::new()).await;
        let statements = Statements::default();
        let subscriber = tracing_subscriber::registry().with(statements.clone());
        let (status, headers, body) = async {
            // Other tests' subscribers come and go in this process; the callsites' cached
            // interest is rebuilt while this one is the current subscriber, so none stays off.
            tracing::callsite::rebuild_interest_cache();
            send_raw_request(&app, "GET", &path, None, &[], Vec::new()).await
        }
        .with_subscriber(subscriber)
        .await;
        assert_eq!(status, StatusCode::OK);
        answers.push((etag_of(&headers), body, statements.0.lock().unwrap().len()));
    }
    assert!(answers[0].2 > 0, "the search itself sends statements");
    assert_eq!(
        answers[0], answers[1],
        "sampling adds no byte and no statement"
    );
    assert_eq!(answers[0], answers[2], "a full tally adds none either");
    assert_eq!(site(&drained(&on)).requests, 2);
    let full = drained(&full);
    assert_eq!(
        site(&full),
        DayCounts {
            requests: MAX_GROUP_KEYS as u64,
            empty: 0,
            dropped: 2
        }
    );
}

fn batch(day: time::Date, requests: u64, empty: u64, dropped: u64, tho: (u64, u64)) -> Batch {
    Batch {
        days: [(
            day,
            DayCounts {
                requests,
                empty,
                dropped,
            },
        )]
        .into(),
        groups: [(
            (day, THO.as_uuid()),
            GroupCounts {
                requests: tho.0,
                empty: tho.1,
            },
        )]
        .into(),
    }
}

async fn state(pool: &PgPool) -> (Option<OffsetDateTime>, Option<Uuid>, bool, Option<String>) {
    sqlx::query_as(
        "SELECT watermark, run_id, disabled_at IS NOT NULL, failure FROM analytics_search_state",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Flushes add up; a clean stop leaves no gap; a stop without the final flush, or sampling off,
/// leaves one from the last flush to the next start; a run that lost the source still adds its
/// counts without moving the watermark; old days are purged.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn runs_flushes_gaps_and_purge(pool: PgPool) {
    let t0 = datetime!(2026-12-10 01:00 UTC);
    let minute = time::Duration::minutes(1);
    let today = date!(2026 - 12 - 10);
    let (run1, run2, run3, run4) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );

    let opened = search::open(&pool, BOUNDS, run1, t0).await.unwrap();
    assert_eq!((opened.gap, opened.coverage_from), (None, t0));
    let one = batch(today, 3, 1, 0, (2, 1));
    assert!(
        search::flush(&pool, BOUNDS, run1, t0 + minute, &one, false)
            .await
            .unwrap()
            .held
    );
    assert!(
        search::flush(&pool, BOUNDS, run1, t0 + minute * 2, &one, true)
            .await
            .unwrap()
            .held
    );
    assert_eq!(
        state(&pool).await,
        (Some(t0 + minute * 2), None, false, None)
    );

    // A clean stop: no gap.
    let opened = search::open(&pool, BOUNDS, run2, t0 + minute * 10)
        .await
        .unwrap();
    assert_eq!(opened.gap, None);
    // run2 dies without its final flush; run3 starts.
    let opened = search::open(&pool, BOUNDS, run3, t0 + minute * 20)
        .await
        .unwrap();
    let crash = Span {
        start: t0 + minute * 10,
        end: t0 + minute * 20,
    };
    assert_eq!(opened.gap, Some(crash));
    assert_eq!(opened.coverage_from, t0, "coverage starts once");
    // A late flush of run2 adds real counts but moves nothing.
    let late = search::flush(&pool, BOUNDS, run2, t0 + minute * 21, &one, false)
        .await
        .unwrap();
    assert!(!late.held);
    assert_eq!(state(&pool).await.0, Some(t0 + minute * 20));

    // Sampling switched off, then on again: one gap from the last flush.
    search::mark_disabled(&pool, t0 + minute * 30)
        .await
        .unwrap();
    assert_eq!(
        state(&pool).await,
        (Some(t0 + minute * 20), None, true, None)
    );
    let opened = search::open(&pool, BOUNDS, run4, t0 + minute * 40)
        .await
        .unwrap();
    let off = Span {
        start: t0 + minute * 20,
        end: t0 + minute * 40,
    };
    assert_eq!(opened.gap, Some(off));
    assert!(!state(&pool).await.2);

    let read = search::read_search(&pool, DayRange::new(today, today).unwrap(), 2_000)
        .await
        .unwrap();
    assert_eq!(
        read.days,
        [SearchDay {
            day: today,
            counts: DayCounts {
                requests: 9,
                empty: 3,
                dropped: 0
            }
        }]
    );
    assert_eq!(
        read.groups,
        [SearchGroup {
            tag: THO.as_uuid(),
            counts: GroupCounts {
                requests: 6,
                empty: 3
            }
        }]
    );
    assert_eq!(read.gaps, [crash, off]);
    assert_eq!(read.source.coverage_from, Some(t0));
    assert_eq!(read.source.watermark, Some(t0 + minute * 40));
    assert!(!read.disabled);
    // A gap of another day is not read.
    let yesterday = DayRange::new(date!(2026 - 12 - 09), date!(2026 - 12 - 09)).unwrap();
    assert!(
        search::read_search(&pool, yesterday, 2_000)
            .await
            .unwrap()
            .gaps
            .is_empty()
    );

    // Rows and gaps older than the 90 retained days leave at the next flush.
    let old = today - time::Duration::days(period::RETAINED_DAYS);
    let gap_old = period::day_start(old);
    sqlx::query("INSERT INTO analytics_search_days VALUES ($1, 1, 1, 0)")
        .bind(old)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO analytics_search_group_days VALUES ($1, $2, 1, 1)")
        .bind(old)
        .bind(THO.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO analytics_search_gaps VALUES ($1, $1 + interval '1 hour')")
        .bind(gap_old)
        .execute(&pool)
        .await
        .unwrap();
    let flushed = search::flush(
        &pool,
        BOUNDS,
        run4,
        t0 + minute * 41,
        &Batch::default(),
        false,
    )
    .await
    .unwrap();
    assert_eq!(flushed.purged, 1);
    let left: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM analytics_search_days WHERE day < $1),
                (SELECT count(*) FROM analytics_search_group_days WHERE day < $1),
                (SELECT count(*) FROM analytics_search_gaps WHERE gap_from = $2),
                (SELECT count(*) FROM analytics_search_days)",
    )
    .bind(period::oldest_retained(t0))
    .bind(gap_old)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, (0, 0, 0, 1), "today stays");
}

async fn until(pool: &PgPool, sql: &'static str) {
    for _ in 0..250 {
        let holds: Option<bool> = sqlx::query_scalar(sql).fetch_one(pool).await.unwrap();
        if holds == Some(true) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("never true: {sql}");
}

/// The collector flushes on its cadence, keeps a batch whose flush failed until the next one,
/// closes its run on stop, and a process stopped without its final flush leaves a gap.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn the_collector_flushes_keeps_a_failed_batch_and_closes(pool: PgPool) {
    let samples = SearchSamples::on();
    let settings = SearchSettings {
        interval: std::time::Duration::from_millis(30),
        retry: std::time::Duration::from_millis(10),
        ..SearchSettings::default()
    };
    let start = |samples: &SearchSamples| {
        let (stop, stopped) = watch::channel(false);
        let task = tokio::spawn(
            SearchCollector::new(
                pool.clone(),
                samples.clone(),
                settings,
                OffsetDateTime::now_utc(),
            )
            .run(stopped),
        );
        (stop, task)
    };
    let (stop, task) = start(&samples);
    samples.record(&SearchSample::new(true, [THO]));
    until(
        &pool,
        "SELECT coalesce((SELECT sum(requests) FROM analytics_search_days), 0) = 1",
    )
    .await;

    // The rollup cannot be written: the batch waits in memory, the failure is recorded.
    sqlx::query("ALTER TABLE analytics_search_days RENAME TO analytics_search_days_moved")
        .execute(&pool)
        .await
        .unwrap();
    samples.record(&SearchSample::new(false, [THO]));
    until(
        &pool,
        "SELECT failure = 'storage' FROM analytics_search_state",
    )
    .await;
    sqlx::query("ALTER TABLE analytics_search_days_moved RENAME TO analytics_search_days")
        .execute(&pool)
        .await
        .unwrap();
    until(
        &pool,
        "SELECT (SELECT sum(requests) FROM analytics_search_days) = 2
            AND (SELECT failure IS NULL FROM analytics_search_state)",
    )
    .await;
    stop.send(true).unwrap();
    task.await.unwrap();
    let (watermark, run, disabled, failure) = state(&pool).await;
    assert!(watermark.is_some());
    assert_eq!((run, disabled, failure), (None, false, None));
    let gaps = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM analytics_search_gaps")
            .fetch_one(&pool)
            .await
            .unwrap()
    };

    // Restart after a clean stop: no gap. Then the process dies (no final flush).
    let (_stop, task) = start(&samples);
    until(
        &pool,
        "SELECT run_id IS NOT NULL FROM analytics_search_state",
    )
    .await;
    task.abort();
    let _ = task.await;
    assert_eq!(gaps().await, 0);
    // The next start finds the dead run's lease and records its gap with the new run.
    let (stop, task) = start(&samples);
    until(&pool, "SELECT count(*) = 1 FROM analytics_search_gaps").await;
    assert_eq!(gaps().await, 1);
    stop.send(true).unwrap();
    task.await.unwrap();

    // Sampling off: recorded at start, nothing sampled.
    let (_stop, task) = start(&SearchSamples::off());
    task.await.unwrap();
    assert!(state(&pool).await.2);
}

/// The migration's backout drops exactly its tables; the App's other analytics stay.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn the_search_migration_backs_out_alone(pool: PgPool) {
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20270101000000_analytics_search.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let gone: (bool, bool, bool, bool, i64) = sqlx::query_as(
        "SELECT to_regclass('analytics_search_state') IS NULL,
                to_regclass('analytics_search_days') IS NULL,
                to_regclass('analytics_search_group_days') IS NULL,
                to_regclass('analytics_search_gaps') IS NULL,
                (SELECT count(*) FROM analytics_source_state)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(gone, (true, true, true, true, 3));
    sqlx::raw_sql(include_str!(
        "../../migrations/20270101000000_analytics_search.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let opened = search::open(&pool, BOUNDS, Uuid::new_v4(), OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert_eq!(opened.gap, None);
}
