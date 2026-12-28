//! `GET /api/v1/staff/analytics/overview` on real PostgreSQL (#1029, Epic #971): admission per
//! role and after a seat is revoked, both codecs against the contract fixtures, the #1028 rollup
//! of the #1026 fixture, and the state of the views block when its source is missing, old, off,
//! saturated or failing. The block rules themselves are `http::staff_analytics::tests`.

use time::macros::datetime;
use time::{Date, OffsetDateTime};
use vink_app::http::StaffAnalytics;
use vink_app::persistence::analytics::{self as rollup, Bounds, Clock, Pass};

use super::*;

const OVERVIEW: &str = "/api/v1/staff/analytics/overview";
const ADMIN: Uuid = dev_seed::OTHER_PRINCIPAL;
/// 12:00 on 10/12/2026 in Vietnam, the request clock of every test here.
const NOW: OffsetDateTime = datetime!(2026-12-10 05:00 UTC);
const TRAFFIC: &str = "https://stats.example/vink";
const PROTOBUF: &str = "application/protobuf";

fn analytics_app(pool: &PgPool, analytics: StaffAnalytics) -> Router {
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
        .with_staff_analytics(analytics),
    )
}

fn at_now() -> StaffAnalytics {
    StaffAnalytics::new(true, Some(TRAFFIC.into())).at(NOW)
}

async fn seat(pool: &PgPool, principal: Uuid) {
    moderation::add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        PrincipalId::from_uuid(principal),
        None,
    )
    .await
    .unwrap();
}

/// A Staff JSON read: status, `Cache-Control` and body.
async fn read(app: &Router, query: &str, actor: Option<Uuid>) -> (StatusCode, Value) {
    let (status, cache, body) = call(
        app,
        "GET",
        &format!("{OVERVIEW}{query}"),
        actor,
        Some(ORIGIN),
        None,
    )
    .await;
    assert_eq!(cache.as_deref(), Some("no-store"), "{query}: {body}");
    (status, json(&body))
}

async fn week(app: &Router) -> Value {
    let (status, body) = read(app, "?period=7d", Some(ADMIN)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

/// Replace the views rollup and its source state with given facts.
async fn source(
    pool: &PgPool,
    coverage_from: Option<OffsetDateTime>,
    watermark: Option<OffsetDateTime>,
    failure: Option<&str>,
) {
    sqlx::query(
        "UPDATE analytics_source_state
            SET coverage_from = $1, watermark = $2, failure = $3,
                failed_at = CASE WHEN $3::text IS NULL THEN NULL ELSE now() END,
                disabled_at = NULL
          WHERE source = 'views'",
    )
    .bind(coverage_from)
    .bind(watermark)
    .bind(failure)
    .execute(pool)
    .await
    .unwrap();
}

async fn days(pool: &PgPool, rows: &[(Date, i64, i64, i64)]) {
    sqlx::query("DELETE FROM analytics_view_days")
        .execute(pool)
        .await
        .unwrap();
    for &(day, views, works, authors) in rows {
        sqlx::query(
            "INSERT INTO analytics_view_days (day, views, works, authors, computed_at)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(day)
        .bind(views)
        .bind(works)
        .bind(authors)
        .bind(NOW)
        .execute(pool)
        .await
        .unwrap();
    }
}

/// One fixture day split by main group, as `http::staff_analytics::tests::parts` splits it:
/// `(form, root themes, views, works, authors)` with the #1026 catalog's tag numbers.
type Part = (Option<u32>, &'static [u32], i64, i64, i64);

fn parts(views: i64, works: i64, authors: i64) -> Vec<Part> {
    if works == 20 && authors == 8 && views > 60 {
        vec![
            (Some(1), &[0x11], views - 52, 9, 5),
            (None, &[], 30, 5, 3),
            (Some(2), &[0x11, 0x12], 20, 5, 3),
            (Some(3), &[0x11], 2, 1, 1),
        ]
    } else {
        vec![(Some(1), &[0x11], views, works, authors)]
    }
}

fn tag(n: u32) -> Uuid {
    Uuid::parse_str(&crate::analytics_fixture::tag_id(n)).unwrap()
}

/// The group and atom rows the job writes beside each site row (see `parts`).
async fn groups(pool: &PgPool, rows: &[(Date, i64, i64, i64)]) {
    sqlx::query("DELETE FROM analytics_view_atom_days")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM analytics_view_group_days")
        .execute(pool)
        .await
        .unwrap();
    let group = async |day: Date, facet: &str, tag: Option<Uuid>, cell: (i64, i64, i64)| {
        sqlx::query(
            "INSERT INTO analytics_view_group_days (day, facet, tag_id, views, works, authors, computed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(day)
        .bind(facet)
        .bind(tag)
        .bind(cell.0)
        .bind(cell.1)
        .bind(cell.2)
        .bind(NOW)
        .execute(pool)
        .await
        .unwrap();
    };
    for &(day, views, works, authors) in rows {
        let mut themes: std::collections::BTreeMap<u32, (i64, i64)> = Default::default();
        for (form, roots, v, w, a) in parts(views, works, authors) {
            group(day, "form", form.map(tag), (v, w, a)).await;
            sqlx::query(
                "INSERT INTO analytics_view_atom_days (day, form_id, themes, views, works, authors, computed_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(day)
            .bind(form.map(tag))
            .bind(roots.iter().map(|n| tag(*n)).collect::<Vec<_>>())
            .bind(v)
            .bind(w)
            .bind(a)
            .bind(NOW)
            .execute(pool)
            .await
            .unwrap();
            for root in roots {
                let entry = themes.entry(*root).or_default();
                entry.0 += v;
                entry.1 += w;
            }
        }
        for (root, (v, w)) in themes {
            let a = if root == 0x11 {
                authors.min(w)
            } else {
                3.min(w)
            };
            group(day, "theme", Some(tag(root)), (v, w, a)).await;
        }
    }
}

/// The content windows of the fixture's 7-day period, the one before and today:
/// `(last day, days, new works, their authors, old works, old views)` of 20 works read by 8
/// authors with 700 views, 3 works left out.
async fn windows(pool: &PgPool) {
    sqlx::query("DELETE FROM analytics_content_windows")
        .execute(pool)
        .await
        .unwrap();
    for (last, days, new, authors, old, old_views) in [
        (
            time::macros::date!(2026 - 12 - 09),
            7_i16,
            12_i64,
            9_i64,
            6_i64,
            150_i64,
        ),
        (time::macros::date!(2026 - 12 - 02), 7, 10, 8, 5, 120),
        (time::macros::date!(2026 - 12 - 10), 1, 2, 2, 4, 30),
    ] {
        sqlx::query(
            "INSERT INTO analytics_content_windows (last_day, days, new_works, new_authors,
                 inexact_works, viewed_works, viewed_views, viewed_authors, old_works, old_views,
                 old_authors, other_authors, computed_at)
             VALUES ($1, $2, $3, $4, 3, 20, 700, 8, $5, $6, 3, 6, $7)",
        )
        .bind(last)
        .bind(days)
        .bind(new)
        .bind(authors)
        .bind(old)
        .bind(old_views)
        .bind(NOW)
        .execute(pool)
        .await
        .unwrap();
    }
}

/// The `responses` rows behind the fixture (#1032), as `http::staff_analytics::tests` gives them:
/// comment days 26/11..10/12 with 3 roots and 5 + n replies; the seed's public sample work leads
/// both Top tables, and a second Thấm candidate is no longer readable; fresh at the request clock.
async fn responses_rows(pool: &PgPool) {
    sqlx::query("DELETE FROM analytics_comment_days")
        .execute(pool)
        .await
        .unwrap();
    let first = time::macros::date!(2026 - 11 - 26);
    for n in 0..15 {
        sqlx::query(
            "INSERT INTO analytics_comment_days (day, roots, replies, computed_at)
             VALUES ($1, 3, $2, $3)",
        )
        .bind(first + time::Duration::days(n))
        .bind(5 + n)
        .bind(NOW)
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query("DELETE FROM analytics_top_works")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO analytics_top_works
             (board, rank, work_id, revision_id, value, roots, replies, computed_at)
         VALUES ('commented', 1, $1, NULL, 13, 4, 9, $4),
                ('endorsed', 1, $1, $2, 12, NULL, NULL, $4),
                ('endorsed', 2, $3, $2, 7, NULL, NULL, $4)",
    )
    .bind(dev_seed::SAMPLE_WORK)
    .bind(dev_seed::SAMPLE_REVISION)
    .bind(Uuid::from_u128(0xb1000000_0000_4000_8000_000000000003))
    .bind(NOW)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE analytics_source_state
            SET coverage_from = $1, watermark = $2, failure = NULL, failed_at = NULL,
                disabled_at = NULL
          WHERE source = 'responses'",
    )
    .bind(datetime!(2026-11-01 00:00 UTC))
    .bind(NOW - time::Duration::minutes(4))
    .execute(pool)
    .await
    .unwrap();
}

/// The contributor aggregates of the contract fixture (#1033): DAU/WAU/MAU ending 09/12 and today,
/// and the cohort samples of the periods ending 09/12 (as `http::staff_analytics::tests`).
async fn contributors_rows(pool: &PgPool) {
    use vink_app::domain::analytics::contributors::{Partition, oldest_kept};
    for table in [
        "analytics_contributor_windows",
        "analytics_contributor_returns",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM {table}")))
            .execute(pool)
            .await
            .unwrap();
    }
    let yesterday = time::macros::date!(2026 - 12 - 09);
    let today = time::macros::date!(2026 - 12 - 10);
    for (last, days, contributors) in [
        (yesterday, 1, 6),
        (yesterday, 7, 18),
        (yesterday, 30, 40),
        (today, 1, 3),
        (today, 7, 17),
        (today, 30, 41),
    ] {
        sqlx::query(
            "INSERT INTO analytics_contributor_windows (last_day, days, contributors, computed_at)
             VALUES ($1, $2::int2, $3, $4)",
        )
        .bind(last)
        .bind(days)
        .bind(contributors as i64)
        .bind(NOW)
        .execute(pool)
        .await
        .unwrap();
    }
    let oldest = oldest_kept(today).unwrap();
    let parts = |lag| Partition::of(yesterday, oldest, lag);
    let (d1, d7, d30) = (parts(1), parts(7), parts(30));
    for (range, people, size, returned) in [
        (d1.week, 12, 30, 9),
        (d1.rest, 25, 80, 20),
        (d1.month, 30, 110, 29),
        (d7.week, 8, 20, 3),
        (d7.rest, 20, 60, 10),
        (d7.month, 24, 80, 13),
        (d30.month, 15, 40, 6),
    ] {
        let range = range.unwrap();
        sqlx::query(
            "INSERT INTO analytics_contributor_returns
                 (first_day, last_day, lag, people, size, returned, computed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(range.first())
        .bind(range.last())
        .bind(range.lag())
        .bind(people as i64)
        .bind(size as i64)
        .bind(returned as i64)
        .bind(NOW)
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "UPDATE analytics_source_state
            SET coverage_from = $1, watermark = $2, failure = NULL, failed_at = NULL,
                disabled_at = NULL
          WHERE source = 'contributors'",
    )
    .bind(vink_app::domain::analytics::period::day_start(oldest))
    .bind(NOW - time::Duration::minutes(4))
    .execute(pool)
    .await
    .unwrap();
}

/// The rows behind `staff.analytics.overview.json`: 26/11..09/12 with 100 + n views, 20 works and
/// 8 authors split into main groups and themes (`parts`), except 05/12 with 4 views from 2 works
/// of 1 author; the content windows of `windows`; the responses of `responses_rows`; the
/// contributors of `contributors_rows`; fresh at the request clock.
/// The search samples of `http::staff_analytics::tests::search_read`: 500 observed, 60 empty and
/// 3 dropped over 03/12–09/12; Thơ 120, Truyện ngắn 26, Tản văn 20 and Ký ức 19 (hidden).
async fn search_rows(pool: &PgPool) {
    sqlx::raw_sql("DELETE FROM analytics_search_days; DELETE FROM analytics_search_group_days")
        .execute(pool)
        .await
        .unwrap();
    let first = time::macros::date!(2026 - 12 - 03);
    let requests = [70, 64, 80, 75, 66, 71, 74];
    let empty = [9, 8, 10, 7, 9, 8, 9];
    for n in 0..7 {
        sqlx::query("INSERT INTO analytics_search_days VALUES ($1, $2, $3, $4)")
            .bind(first + time::Duration::days(n as i64))
            .bind(requests[n])
            .bind(empty[n])
            .bind(if n == 2 { 3_i64 } else { 0 })
            .execute(pool)
            .await
            .unwrap();
    }
    for (n, requests, empty) in [(1, 120_i64, 18_i64), (3, 26, 9), (2, 20, 0), (0x12, 19, 7)] {
        sqlx::query("INSERT INTO analytics_search_group_days VALUES ($1, $2, $3, $4)")
            .bind(first + time::Duration::days(2))
            .bind(tag(n))
            .bind(requests)
            .bind(empty)
            .execute(pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "UPDATE analytics_search_state
            SET coverage_from = $1, watermark = $2, run_id = NULL, run_until = NULL,
                disabled_at = NULL, failure = NULL, failed_at = NULL",
    )
    .bind(datetime!(2026-11-20 03:00 UTC))
    .bind(NOW - time::Duration::seconds(30))
    .execute(pool)
    .await
    .unwrap();
}

async fn fixture_rows(pool: &PgPool) {
    sqlx::raw_sql("DELETE FROM analytics_account_days;
        INSERT INTO analytics_account_days SELECT date '2026-12-10' - n, CASE WHEN n <= 7 THEN 2 ELSE 1 END FROM generate_series(0,39) n;
        UPDATE analytics_source_state SET disabled_at=NULL, watermark='2026-12-10 04:56Z', coverage_from='2026-11-01 00:00Z' WHERE source='identity_accounts'")
        .execute(pool).await.unwrap();
    let catalog: i64 = sqlx::query_scalar("SELECT count(*) FROM tags WHERE id = $1")
        .bind(tag(1))
        .fetch_one(pool)
        .await
        .unwrap();
    if catalog == 0 {
        crate::analytics_fixture::catalog(pool).await;
    }
    let first = time::macros::date!(2026 - 11 - 26);
    let rows: Vec<_> = (0..14)
        .map(|n| {
            let day = first + time::Duration::days(n);
            if n == 9 {
                (day, 4, 2, 1)
            } else {
                (day, 100 + n, 20, 8)
            }
        })
        .collect();
    days(pool, &rows).await;
    groups(pool, &rows).await;
    windows(pool).await;
    responses_rows(pool).await;
    contributors_rows(pool).await;
    search_rows(pool).await;
    source(
        pool,
        Some(datetime!(2026-11-01 00:00 UTC)),
        Some(NOW - time::Duration::minutes(4)),
        None,
    )
    .await;
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("contracts/http/v1/fixtures")
            .join(name),
    )
    .unwrap()
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_analytics_overview_admits_only_a_current_admin_seat(pool: PgPool) {
    seed(&pool).await;
    fixture_rows(&pool).await;
    let app = analytics_app(&pool, at_now());
    let moderator = dev_seed::SAMPLE_AUTHOR;
    appoint(&pool, moderator).await;
    seat(&pool, ADMIN).await;

    // Guest, a Product session and a moderator or Staff member without a seat are refused by the
    // Staff contract, with no number in the body.
    let (status, body) = read(&app, "?period=7d", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    let (status, _, body) = send_raw_request(
        &app,
        "GET",
        &format!("{OVERVIEW}?period=7d"),
        None,
        &[
            ("origin", STAFF_ORIGIN),
            ("x-test-principal", &ADMIN.to_string()),
        ],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "Product session");
    assert!(!String::from_utf8_lossy(&body).contains("views"));
    for refused in [moderator, Uuid::from_u128(0x5747_ff00)] {
        let (status, body) = read(&app, "?period=7d", Some(refused)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["error"]["code"], "staff_ineligible", "{body}");
        assert!(body.get("views").is_none());
    }

    // A current admin seat reads both codecs, uncached.
    let body = week(&app).await;
    assert_eq!(body["views"]["site"]["status"]["state"], "observed");
    let (status, headers, bytes) = send_raw_request(
        &app,
        "GET",
        &format!("{OVERVIEW}?period=7d"),
        Some(ADMIN),
        &[("origin", STAFF_ORIGIN), ("accept", PROTOBUF)],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], PROTOBUF);
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(!bytes.is_empty());

    // AC-02: once the seat is revoked, the next read is refused.
    sqlx::query("DELETE FROM moderation_admin_seats WHERE principal_id = $1")
        .bind(ADMIN)
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = read(&app, "?period=7d", Some(ADMIN)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(body.get("views").is_none());
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_analytics_overview_accepts_only_the_period_allowlist(pool: PgPool) {
    seed(&pool).await;
    seat(&pool, ADMIN).await;
    let app = analytics_app(&pool, at_now());
    for query in [
        "",
        "?period=",
        "?period=90d",
        "?period=1d",
        "?period=TODAY",
        "?period=7d&period=30d",
        "?period=7d&work_id=33333333-3333-4333-8333-333333333333",
        "?period=7d&reader=1",
        "?period=7d&format=csv",
    ] {
        let (status, body) = read(&app, query, Some(ADMIN)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}: {body}");
        assert_eq!(
            body["error"]["code"], "validation_failed",
            "{query}: {body}"
        );
    }
    for (period, first, last) in [
        ("today", "2026-12-10", "2026-12-10"),
        ("7d", "2026-12-03", "2026-12-09"),
        ("30d", "2026-11-10", "2026-12-09"),
    ] {
        let (status, body) = read(&app, &format!("?period={period}"), Some(ADMIN)).await;
        assert_eq!(status, StatusCode::OK, "{period}: {body}");
        assert_eq!(body["period"], period);
        assert_eq!(
            (body["first_day"].as_str(), body["last_day"].as_str()),
            (Some(first), Some(last))
        );
    }
    // No export or drill-down route exists beside the overview.
    for path in [
        "/api/v1/staff/analytics/export",
        "/api/v1/staff/analytics/works",
        "/api/v1/staff/analytics/overview/readers",
    ] {
        let (status, _, _) = call(&app, "GET", path, Some(ADMIN), Some(ORIGIN), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_analytics_overview_matches_the_contract_fixtures(pool: PgPool) {
    seed(&pool).await;
    seat(&pool, ADMIN).await;
    fixture_rows(&pool).await;
    let app = analytics_app(&pool, at_now());
    assert_eq!(
        week(&app).await,
        serde_json::from_slice::<Value>(&fixture("staff.analytics.overview.json")).unwrap()
    );
    let (status, _, bytes) = send_raw_request(
        &app,
        "GET",
        &format!("{OVERVIEW}?period=7d"),
        Some(ADMIN),
        &[("origin", STAFF_ORIGIN), ("accept", PROTOBUF)],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, fixture("staff.analytics.overview.pb"));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_analytics_overview_reads_the_views_rollup_of_the_fixture(pool: PgPool) {
    crate::analytics_fixture::load(&pool, crate::analytics_fixture::SMALL).await;
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, 'Staff Admin')")
        .bind(ADMIN)
        .execute(&pool)
        .await
        .unwrap();
    seat(&pool, ADMIN).await;
    assert!(matches!(
        rollup::pass(&pool, Bounds::default(), Clock::At(NOW)).await,
        Ok(Pass::Done(_))
    ));
    assert!(matches!(
        rollup::responses::pass(&pool, Bounds::default(), Clock::At(NOW)).await,
        Ok(Pass::Done(_))
    ));
    assert!(matches!(
        rollup::contributors::pass(&pool, Bounds::default(), Clock::At(NOW)).await,
        Ok(Pass::Done(_))
    ));
    let app = analytics_app(&pool, at_now().at(NOW + time::Duration::minutes(1)));
    for (period, first, last, previous_first) in [
        ("7d", "2026-12-03", "2026-12-09", "2026-11-26"),
        ("30d", "2026-11-10", "2026-12-09", "2026-10-11"),
    ] {
        let (status, body) = read(&app, &format!("?period={period}"), Some(ADMIN)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let sum = async |from: &str, to: &str| -> i64 {
            sqlx::query_scalar(
                "SELECT sum(views)::bigint FROM analytics_view_days
                  WHERE day BETWEEN $1::date AND $2::date",
            )
            .bind(from)
            .bind(to)
            .fetch_one(&pool)
            .await
            .unwrap()
        };
        let current = sum(first, last).await;
        let previous = sum(previous_first, body["previous_last_day"].as_str().unwrap()).await;
        let site = &body["views"]["site"];
        assert_eq!(site["status"]["state"], "observed", "{period}: {site}");
        assert_eq!(site["value"], current, "{period}");
        assert_eq!(site["status"]["as_of"], "2026-12-10T05:00:00Z");
        assert_eq!(site["change"]["comparison"], "delta", "{site}");
        assert_eq!(site["change"]["absolute"], current - previous);
        assert_eq!(site["change"]["relative_denominator"], previous);
        let days = body["views"]["days"].as_array().unwrap();
        let shown: i64 = days
            .iter()
            .filter_map(|day| day["views"]["value"].as_i64())
            .sum();
        let hidden = days
            .iter()
            .filter(|day| day["views"]["status"]["state"] == "suppressed")
            .count();
        // All or nothing: a shown day beside a hidden one could recover it from the total.
        assert!(
            hidden == 0 || hidden == days.len(),
            "{period}: {hidden} of {} days hidden",
            days.len()
        );
        if hidden == 0 {
            assert_eq!(shown, current);
        }
        // #1031: the main groups and the hidden rest add up to the site total; content is read.
        let form = &body["views"]["by_form"];
        assert_eq!(form["status"]["state"], "observed", "{period}: {form}");
        let groups: i64 = form["groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["views"]["value"].as_i64().unwrap())
            .sum();
        assert_eq!(groups, current, "{period}: {form}");
        assert_eq!(body["views"]["by_theme"]["status"]["state"], "observed");
        let new_works = &body["content"]["new_works"];
        assert_eq!(
            new_works["status"]["state"], "observed",
            "{period}: {new_works}"
        );
        assert!(new_works["value"].is_i64());
        // #1032: ten Top rows of each table, in the stored order; the comments of the period.
        let responses = &body["responses"];
        for (table, board) in [("top_endorsed", "endorsed"), ("top_commented", "commented")] {
            let rows = responses[table]["top"].as_array().unwrap();
            let stored: Vec<(Uuid, i64)> = sqlx::query_as(
                "SELECT work_id, value FROM analytics_top_works WHERE board = $1
                  ORDER BY rank LIMIT 10",
            )
            .bind(board)
            .fetch_all(&pool)
            .await
            .unwrap();
            let shown: Vec<(Uuid, i64)> = rows
                .iter()
                .map(|row| {
                    assert!(row["title"].as_str().is_some_and(|t| !t.is_empty()));
                    (
                        Uuid::parse_str(row["work_id"].as_str().unwrap()).unwrap(),
                        row["value"].as_i64().unwrap(),
                    )
                })
                .collect();
            assert_eq!(shown, stored, "{period}: {table}");
            assert_eq!(responses[table]["status"]["state"], "observed");
        }
        let (roots, replies): (i64, i64) = sqlx::query_as(
            "SELECT sum(roots)::bigint, sum(replies)::bigint FROM analytics_comment_days
              WHERE day BETWEEN $1::date AND $2::date",
        )
        .bind(first)
        .bind(last)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(responses["root_comments"]["value"], roots, "{period}");
        assert_eq!(responses["replies"]["value"], replies, "{period}");
        // #1033: the contributor windows ending on the period's last day, as stored.
        let members = &body["members"];
        for (cell, days) in [
            ("contributors_day", 1i16),
            ("contributors_week", 7),
            ("contributors_month", 30),
        ] {
            let stored: i64 = sqlx::query_scalar(
                "SELECT contributors FROM analytics_contributor_windows
                  WHERE last_day = $1::date AND days = $2",
            )
            .bind(last)
            .bind(days)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(
                members[cell]["status"]["state"], "observed",
                "{period}: {cell}"
            );
            assert_eq!(members[cell]["value"], stored, "{period}: {cell}");
        }
        let d1 = &members["return_day_1"];
        assert!(
            ["observed", "suppressed"].contains(&d1["status"]["state"].as_str().unwrap()),
            "{period}: {d1}"
        );
    }
    // Today so far: provisional, up to the watermark.
    let (_, body) = read(&app, "?period=today", Some(ADMIN)).await;
    let site = &body["views"]["site"];
    assert_eq!(site["change"]["comparison"], "provisional", "{site}");
    assert_ne!(site["status"]["state"], "not_implemented");

    // Simulate retained candidates from a pre-upgrade worker. Even with the
    // worker stopped, neither board may expose a bot title or link.
    let bot = crate::analytics_fixture::bot(&pool).await;
    let old: Vec<String> = sqlx::query_scalar(
        "UPDATE works SET owner_id = $1 WHERE id IN (
             SELECT work_id FROM analytics_top_works WHERE rank <= 10
         ) RETURNING id::text",
    )
    .bind(bot)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(old.len() >= 10);
    let body = week(&app).await;
    for table in ["top_endorsed", "top_commented"] {
        let rows = body["responses"][table]["top"].as_array().unwrap();
        assert_eq!(rows.len(), 10);
        assert!(
            rows.iter()
                .all(|row| old.iter().all(|id| row["work_id"] != *id))
        );
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_analytics_overview_keeps_each_source_state_in_its_block(pool: PgPool) {
    seed(&pool).await;
    seat(&pool, ADMIN).await;
    let app = analytics_app(&pool, at_now());
    let state = |body: &Value| {
        let site = &body["views"]["site"];
        assert!(site["value"].is_null(), "{site}");
        (
            site["status"]["state"].as_str().unwrap().to_owned(),
            site["status"]["reason"].as_str().map(str::to_owned),
        )
    };
    // Before the first pass: not collected, never 0; the content block shares the source.
    let body = week(&app).await;
    assert_eq!(state(&body), ("not_collected".into(), None));
    assert_eq!(
        body["members"]["new_accounts"]["status"]["state"],
        "not_collected"
    );
    // #1035: search samples have their own state, written by the serving process.
    let search = &body["search"]["empty_results"];
    assert_eq!(search["status"]["state"], "not_collected", "{search}");
    assert!(search["denominator"].is_null());
    // #1032/#1033: the responses and contributors sources have their own states.
    for cell in [
        &body["responses"]["top_endorsed"],
        &body["responses"]["root_comments"],
        &body["members"]["contributors_week"],
        &body["members"]["return_day_1"],
    ] {
        assert_eq!(cell["status"]["state"], "not_collected", "{cell}");
    }
    assert!(body["responses"]["root_comments"]["value"].is_null());
    let new_works = &body["content"]["new_works"];
    assert_eq!(new_works["status"]["state"], "not_collected", "{new_works}");
    assert!(new_works["value"].is_null());

    // A recorded failure before any complete pass leaves nothing to show.
    source(
        &pool,
        Some(datetime!(2026-11-01 00:00 UTC)),
        None,
        Some("timeout"),
    )
    .await;
    assert_eq!(
        state(&week(&app).await),
        ("unavailable".into(), Some("source_timeout".into()))
    );

    // The worker runs with the job off.
    fixture_rows(&pool).await;
    rollup::mark_disabled(&pool).await.unwrap();
    assert_eq!(
        state(&week(&app).await),
        ("disabled".into(), Some("job_disabled".into()))
    );

    // An old watermark is stale and keeps its value; the last failure explains why.
    fixture_rows(&pool).await;
    source(
        &pool,
        Some(datetime!(2026-11-01 00:00 UTC)),
        Some(NOW - time::Duration::hours(2)),
        Some("lock"),
    )
    .await;
    let body = week(&app).await;
    let site = &body["views"]["site"];
    assert_eq!(site["status"]["state"], "stale", "{site}");
    assert_eq!(site["status"]["reason"], "source_lock");
    assert_eq!(site["status"]["as_of"], "2026-12-10T03:00:00Z");
    assert_eq!(site["value"], 665);

    // Counting that starts inside the period: partial with the covered span.
    source(
        &pool,
        Some(datetime!(2026-12-05 03:00 UTC)),
        Some(NOW - time::Duration::minutes(4)),
        None,
    )
    .await;
    let body = week(&app).await;
    let site = &body["views"]["site"];
    assert_eq!(site["status"]["state"], "partial", "{site}");
    assert_eq!(site["status"]["covered_from"], "2026-12-05T03:00:00Z");
    assert_eq!(site["change"]["comparison"], "current_incomplete");
    // New works come from first publications, kept without a time limit: not partial. Older
    // works still read are counted from views and follow their coverage.
    let content = &body["content"];
    assert_eq!(
        content["new_works"]["status"]["state"], "observed",
        "{content}"
    );
    assert_eq!(content["new_works"]["value"], 12);
    assert_eq!(content["old_works_viewed"]["status"]["state"], "partial");

    // Serving switched off: disabled without reading the database, even a broken one.
    sqlx::query("ALTER TABLE analytics_view_days RENAME TO analytics_view_days_moved")
        .execute(&pool)
        .await
        .unwrap();
    let off = analytics_app(&pool, StaffAnalytics::new(false, None).at(NOW));
    let body = week(&off).await;
    assert_eq!(
        state(&body),
        ("disabled".into(), Some("serving_disabled".into()))
    );
    assert!(body["traffic"]["dashboard_url"].is_null());

    // A failing read changes only the views block; the response still answers.
    let body = week(&app).await;
    assert_eq!(
        state(&body),
        ("unavailable".into(), Some("read_failed".into()))
    );
    assert_eq!(body["members"]["new_accounts"]["value"], 14);
    assert_eq!(body["responses"]["root_comments"]["value"], 21);
    assert_eq!(body["search"]["empty_results"]["denominator"], 500);
    assert_eq!(
        body["responses"]["top_endorsed"]["top"][0]["title"],
        dev_seed::SAMPLE_TITLE
    );
    assert_eq!(
        body["content"]["new_works"]["value"], 12,
        "{}",
        body["content"]
    );
    assert_eq!(body["views"]["by_form"]["status"]["state"], "unavailable");
    sqlx::query("ALTER TABLE analytics_view_days_moved RENAME TO analytics_view_days")
        .execute(&pool)
        .await
        .unwrap();

    // No free read permit within the wait: unavailable, and nothing was read.
    let saturated = analytics_app(&pool, at_now().with_read_slots(0));
    assert_eq!(
        state(&week(&saturated).await),
        ("unavailable".into(), Some("read_capacity".into()))
    );

    // A read held past its statement bound.
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE analytics_view_days IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *blocker)
        .await
        .unwrap();
    assert_eq!(
        state(&week(&app).await),
        ("unavailable".into(), Some("read_timeout".into()))
    );
    blocker.rollback().await.unwrap();
    assert_eq!(
        week(&app).await["views"]["site"]["status"]["state"],
        "partial"
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn identity_outage_hides_only_registrations_and_recovery_replaces_the_window(pool: PgPool) {
    use rollup::accounts;
    seed(&pool).await;
    seat(&pool, ADMIN).await;
    fixture_rows(&pool).await;
    let app = analytics_app(&pool, at_now());
    let mut before = week(&app).await;
    assert_eq!(before["members"]["new_accounts"]["value"], 14);
    assert_eq!(before["members"]["contributors_day"]["value"], 6);
    // Keep the fixture independent of the host clock when the database dates precede NOW.
    sqlx::query("UPDATE analytics_source_state SET watermark=now()-interval '1 minute' WHERE source='identity_accounts'")
        .execute(&pool).await.unwrap();
    let previous = accounts::read(&pool, 2000).await.unwrap().source.watermark;
    accounts::request(&pool, Bounds::default()).await.unwrap();
    let stopped = vink_app::identity::IdentityClient::new(
        std::env::temp_dir().join(Uuid::new_v4().to_string()),
        0,
    );
    vink_app::analytics_accounts::refresh(&pool, Some(&stopped))
        .await
        .unwrap();
    let after = week(&app).await;
    let cell = &after["members"]["new_accounts"];
    assert_eq!(cell["status"]["state"], "unavailable");
    assert_eq!(cell["status"]["reason"], "identity_unavailable");
    assert!(cell["value"].is_null());
    before["members"]["new_accounts"] = cell.clone();
    assert_eq!(before, after);
    assert_eq!(
        accounts::read(&pool, 2000).await.unwrap().source.watermark,
        previous
    );
    assert!(accounts::claim(&pool).await.unwrap().is_none());

    accounts::request(&pool, Bounds::default()).await.unwrap();
    let claim = accounts::claim(&pool).await.unwrap().unwrap();
    assert!(accounts::claim(&pool).await.unwrap().is_none());
    let first = claim.range().first();
    claim.finish(&pool, Some(vec![3; 90])).await.unwrap();
    let recovered = accounts::read(&pool, 2000).await.unwrap();
    assert_eq!(recovered.source.failure, None);
    assert_eq!(recovered.days.len(), 90);
    assert_eq!(recovered.days[&first], 3);

    accounts::request(&pool, Bounds::default()).await.unwrap();
    let late = accounts::claim(&pool).await.unwrap().unwrap();
    rollup::mark_disabled(&pool).await.unwrap();
    late.finish(&pool, Some(vec![99; 90])).await.unwrap();
    let disabled = accounts::read(&pool, 2000).await.unwrap();
    assert!(disabled.source.job_disabled);
    assert_eq!(disabled.days, recovered.days);
}

/// An Identity RPC may be in flight across both edges of the job switch. Its old lease
/// must never authorize a write again, even before the new run has claimed the source.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn disabling_invalidates_in_flight_claims_across_restart(pool: PgPool) {
    use rollup::accounts;
    let request = || accounts::request(&pool, Bounds::default());
    request().await.unwrap();
    let first = accounts::claim(&pool).await.unwrap().unwrap();
    first.finish(&pool, Some(vec![3; 90])).await.unwrap();
    let saved = accounts::read(&pool, 2000).await.unwrap();

    for (disable, stale) in [(true, Some(vec![99; 90])), (false, None)] {
        request().await.unwrap();
        let old = accounts::claim(&pool).await.unwrap().unwrap();
        if disable {
            rollup::mark_disabled(&pool).await.unwrap();
            assert!(accounts::claim(&pool).await.unwrap().is_none());
        }
        // A new request also supersedes an RPC when the worker was never disabled.
        request().await.unwrap();
        old.finish(&pool, stale).await.unwrap();
        let after = accounts::read(&pool, 2000).await.unwrap();
        assert_eq!(after.source, saved.source);
        assert_eq!(after.days, saved.days);
    }

    let active = accounts::claim(&pool).await.unwrap().unwrap();
    active.finish(&pool, Some(vec![7; 90])).await.unwrap();
    let latest = accounts::read(&pool, 2000).await.unwrap();
    assert_eq!(latest.days.len(), 90);
    assert!(latest.days.values().all(|n| *n == 7));
}
