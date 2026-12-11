//! Cost of the Staff analytics source reads and of CHOICE-01 (#1026, Epic #971). Not a pass/fail
//! test: run it by hand on a scratch PostgreSQL and keep the printed tables as evidence (PR body
//! and docs/domains/analytics/implementation.md; raw output stays in `target/`).
//!
//! ```bash
//! VINK_ANALYTICS_SIZE=medium cargo test --release -p vink-app --test postgres \
//!     analytics_measurement -- --ignored --nocapture
//! ```
//!
//! `VINK_ANALYTICS_SIZE` is `small`, `medium` or `large` (default `small`); `VINK_ANALYTICS_RUNS`
//! is the number of warm runs per query (default 20). The corpus is `analytics_fixture`.
//!
//! CHOICE-01 compares, on the same corpus:
//! - **A0** the per-day views as they are (`work_view_days` keyed `(work_id, day)`, no index by
//!   day);
//! - **A1** with an index on `day`;
//! - **A2** with a covering index on `day` (`INCLUDE (work_id, views)`), which updates of `views`
//!   must maintain;
//! - **B** dirty keys from `work_view_receipts` (kept 24 hours) and point reads of the days.
//!
//! Every eligible-work filter is the owner's `readable_work_publications` (Q10, ANL-10).
//!
//! For each index it measures the record-view write (the production upsert, one statement per
//! view): latency, WAL bytes, full-page images and HOT updates.

use std::time::{Duration, Instant};

use serde_json::Value;
use sqlx::{AssertSqlSafe, PgPool};

use super::analytics_fixture::{ANCHOR, SMALL, checksum, load, size};

const WRITE_HEADER: &str = "| Phương án | Lệnh | Số lệnh | p50 ms | p95 ms | WAL byte/lệnh | FPI | insert | update | HOT |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |";

/// The 30 whole days before the anchor's day (10/12/2026, Vietnam).
const DAYS_30: &str = "d.day BETWEEN date '2026-11-10' AND date '2026-12-09'";

fn source_queries() -> Vec<(&'static str, String)> {
    vec![
        (
            "V1 lượt xem/ngày, 30 ngày, tác phẩm công khai",
            format!(
                "SELECT d.day, sum(d.views) FROM work_view_days d
                   JOIN readable_work_publications p ON p.work_id = d.work_id
                  WHERE {DAYS_30} GROUP BY d.day ORDER BY d.day"
            ),
        ),
        (
            "V2 lượt xem theo form, 30 ngày (+ tác phẩm, tác giả)",
            format!(
                "SELECT t.tag_id, sum(d.views), count(DISTINCT d.work_id), count(DISTINCT w.owner_id)
                   FROM work_view_days d
                   JOIN readable_work_publications p ON p.work_id = d.work_id
                   JOIN works w ON w.id = d.work_id
                   LEFT JOIN work_metadata_snapshot_tags t
                          ON t.snapshot_id = p.metadata_snapshot_id AND t.facet = 'form'
                  WHERE {DAYS_30} GROUP BY t.tag_id"
            ),
        ),
        (
            "V3 lượt xem một ngày (hôm nay)",
            "SELECT count(*), sum(d.views) FROM work_view_days d WHERE d.day = date '2026-12-10'"
                .to_owned(),
        ),
        (
            "V4 rollup hôm qua + hôm nay (+ tác phẩm, tác giả)",
            "SELECT d.day, sum(d.views), count(*), count(DISTINCT w.owner_id) FROM work_view_days d
               JOIN readable_work_publications p ON p.work_id = d.work_id
               JOIN works w ON w.id = d.work_id
              WHERE d.day BETWEEN date '2026-12-09' AND date '2026-12-10' GROUP BY d.day"
                .to_owned(),
        ),
        (
            "V5 dựng lại 90 ngày (phục hồi, + tác phẩm, tác giả)",
            "SELECT d.day, sum(d.views), count(*), count(DISTINCT w.owner_id) FROM work_view_days d
               JOIN readable_work_publications p ON p.work_id = d.work_id
               JOIN works w ON w.id = d.work_id
              WHERE d.day BETWEEN date '2026-09-11' AND date '2026-12-10' GROUP BY d.day"
                .to_owned(),
        ),
        (
            "B1 khóa bẩn từ receipts, 5 phút",
            format!(
                "SELECT DISTINCT work_id, (decided_at AT TIME ZONE 'Asia/Ho_Chi_Minh')::date
                   FROM work_view_receipts
                  WHERE verdict = 'counted'
                    AND decided_at >= timestamptz '{ANCHOR}' - interval '5 minutes'
                    AND decided_at < timestamptz '{ANCHOR}'"
            ),
        ),
        (
            "B2 khóa bẩn từ receipts, 24 giờ + đọc điểm ngày",
            format!(
                "WITH dirty AS (
                    SELECT DISTINCT work_id, (decided_at AT TIME ZONE 'Asia/Ho_Chi_Minh')::date AS day
                      FROM work_view_receipts
                     WHERE verdict = 'counted'
                       AND decided_at >= timestamptz '{ANCHOR}' - interval '24 hours'
                       AND decided_at < timestamptz '{ANCHOR}')
                 SELECT d.work_id, d.day, d.views
                   FROM dirty JOIN work_view_days d USING (work_id, day)"
            ),
        ),
        (
            "E1 Top 50 Thấm trên publication hiện hành",
            "SELECT p.work_id, count(*) FROM readable_work_publications p
               JOIN work_endorsements e
                 ON e.work_id = p.work_id AND e.revision_id = p.revision_id AND e.selected
              GROUP BY p.work_id ORDER BY count(*) DESC, p.work_id LIMIT 50"
                .to_owned(),
        ),
        (
            "C1 nhận xét công khai tạo trong 30 ngày",
            "SELECT count(*) FILTER (WHERE c.kind = 'root'), count(*) FILTER (WHERE c.kind = 'reply')
               FROM comments c
               JOIN discussion_threads t ON t.id = c.thread_id
               JOIN readable_work_publications p ON p.work_id = t.work_id
              WHERE c.review = 'approved' AND c.removal IS NULL
                AND c.created_at >= timestamptz '2026-11-09 17:00:00+00'
                AND c.created_at < timestamptz '2026-12-09 17:00:00+00'"
                .to_owned(),
        ),
        (
            "C2 Top 50 nhận xét công khai hiện tại",
            "SELECT t.work_id, count(*) FROM comments c
               JOIN discussion_threads t ON t.id = c.thread_id
               JOIN readable_work_publications p ON p.work_id = t.work_id
              WHERE c.review = 'approved' AND c.removal IS NULL
              GROUP BY t.work_id ORDER BY count(*) DESC, t.work_id LIMIT 50"
                .to_owned(),
        ),
        (
            "F1 tác phẩm mới exact và tác giả, 30 ngày",
            "SELECT count(*), count(DISTINCT w.owner_id) FROM work_first_publications f
               JOIN works w ON w.id = f.work_id
               JOIN readable_work_publications p ON p.work_id = f.work_id
              WHERE f.provenance = 'exact'
                AND f.first_published_at >= timestamptz '2026-11-09 17:00:00+00'
                AND f.first_published_at < timestamptz '2026-12-09 17:00:00+00'"
                .to_owned(),
        ),
        (
            "O1 bài cũ ≥ 90 ngày có lượt trong 30 ngày",
            format!(
                "SELECT count(DISTINCT d.work_id), sum(d.views) FROM work_view_days d
                   JOIN readable_work_publications p ON p.work_id = d.work_id
                   JOIN work_first_publications f ON f.work_id = d.work_id
                  WHERE {DAYS_30}
                    AND coalesce(f.first_published_at, f.legacy_published_at)
                        <= timestamptz '2026-11-09 17:00:00+00' - interval '90 days'"
            ),
        ),
        (
            "T1 nhóm chính (form) của tác phẩm công khai",
            "SELECT t.tag_id, count(*) FROM readable_work_publications p
               LEFT JOIN work_metadata_snapshot_tags t
                      ON t.snapshot_id = p.metadata_snapshot_id AND t.facet = 'form'
              GROUP BY t.tag_id"
                .to_owned(),
        ),
    ]
}

/// What one plan says: execution time, rows the scan nodes read (returned plus filtered, times
/// loops), shared buffers and the scan nodes used.
struct Plan {
    execution_ms: f64,
    scanned: f64,
    hit: i64,
    read: i64,
    scans: Vec<String>,
}

fn walk(node: &Value, plan: &mut Plan) {
    let kind = node["Node Type"].as_str().unwrap_or_default();
    if kind.contains("Scan") {
        let loops = node["Actual Loops"].as_f64().unwrap_or(1.0);
        let rows = node["Actual Rows"].as_f64().unwrap_or(0.0)
            + node["Rows Removed by Filter"].as_f64().unwrap_or(0.0)
            + node["Rows Removed by Index Recheck"]
                .as_f64()
                .unwrap_or(0.0);
        plan.scanned += rows * loops;
        let on = node["Index Name"]
            .as_str()
            .or_else(|| node["Relation Name"].as_str())
            .unwrap_or("?");
        let scan = format!("{kind} {on}");
        if !plan.scans.contains(&scan) {
            plan.scans.push(scan);
        }
    }
    for child in node["Plans"].as_array().into_iter().flatten() {
        walk(child, plan);
    }
}

async fn explain(pool: &PgPool, sql: &str) -> (Plan, String) {
    let json: Value = sqlx::query_scalar(AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {sql}"
    )))
    .fetch_one(pool)
    .await
    .unwrap_or_else(|e| panic!("{e}\n{sql}"));
    let root = &json[0];
    let top = &root["Plan"];
    let mut plan = Plan {
        execution_ms: root["Execution Time"].as_f64().unwrap_or_default(),
        scanned: 0.0,
        hit: top["Shared Hit Blocks"].as_i64().unwrap_or_default(),
        read: top["Shared Read Blocks"].as_i64().unwrap_or_default(),
        scans: Vec::new(),
    };
    walk(top, &mut plan);
    let text: Vec<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, BUFFERS, COSTS OFF) {sql}"
    )))
    .fetch_all(pool)
    .await
    .unwrap();
    (plan, text.join("\n"))
}

fn percentile(sorted: &[Duration], p: f64) -> f64 {
    let index = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[index].as_secs_f64() * 1000.0
}

async fn warm(pool: &PgPool, sql: &str, runs: usize) -> (f64, f64) {
    sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .unwrap();
    let mut times = Vec::with_capacity(runs);
    for _ in 0..runs {
        let started = Instant::now();
        sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
            .execute(pool)
            .await
            .unwrap();
        times.push(started.elapsed());
    }
    times.sort();
    (percentile(&times, 0.5), percentile(&times, 0.95))
}

async fn measure(pool: &PgPool, label: &str, queries: &[(&str, String)], runs: usize) {
    println!("\n#### {label}\n");
    println!(
        "| Truy vấn | p50 ms | p95 ms | exec ms | hàng quét | shared hit | shared read | scan |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- |");
    let mut plans = Vec::new();
    for (name, sql) in queries {
        let (p50, p95) = warm(pool, sql, runs).await;
        let (plan, text) = explain(pool, sql).await;
        println!(
            "| {name} | {p50:.2} | {p95:.2} | {:.2} | {:.0} | {} | {} | {} |",
            plan.execution_ms,
            plan.scanned,
            plan.hit,
            plan.read,
            plan.scans.join(", ")
        );
        plans.push((name, text));
    }
    for (name, text) in plans {
        println!("\n--- {label} · {name}\n{text}");
    }
}

/// The record-view write, verbatim from `persistence/work_view.rs`, one statement per view as in
/// production: `inserts` first views of a (work, day) on a new day, then `updates` increments of
/// existing rows of today (most views in production).
///
/// Each option starts from a `CHECKPOINT` and an unmeasured pass of the same shape on
/// `warm_day`, so the measured pass on `day` writes no full-page image for the pages it shares
/// with it and its WAL is comparable between options; `fpi` shows what remains.
async fn write_cost(pool: &PgPool, label: &str, warm_day: &str, day: &str, rows: i64) {
    sqlx::query("VACUUM work_view_days")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("CHECKPOINT").execute(pool).await.unwrap();
    for (pass, insert_day) in [(None, warm_day), (Some(label), day)] {
        let fresh: Vec<(uuid::Uuid, time::Date)> = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT p.work_id, date '{insert_day}' FROM publications p ORDER BY p.work_id LIMIT {rows}"
        )))
        .fetch_all(pool)
        .await
        .unwrap();
        let existing: Vec<(uuid::Uuid, time::Date)> = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT work_id, day FROM work_view_days WHERE day = date '2026-12-10'
              ORDER BY work_id LIMIT {rows}"
        )))
        .fetch_all(pool)
        .await
        .unwrap();
        for (kind, keys) in [("insert", fresh), ("update +1", existing)] {
            let mut conn = pool.acquire().await.unwrap();
            let stats = "SELECT n_tup_ins, n_tup_upd, n_tup_hot_upd, pg_current_wal_lsn()::text,
                                (SELECT wal_fpi FROM pg_stat_wal)
                           FROM pg_stat_user_tables WHERE relname = 'work_view_days'";
            sqlx::query("SELECT pg_stat_force_next_flush()")
                .execute(&mut *conn)
                .await
                .unwrap();
            let before: (i64, i64, i64, String, i64) =
                sqlx::query_as(stats).fetch_one(&mut *conn).await.unwrap();
            let mut times = Vec::with_capacity(keys.len());
            for (work, day) in &keys {
                let started = Instant::now();
                sqlx::query(
                    "INSERT INTO work_view_days (work_id, day, views) VALUES ($1, $2, 1)
                     ON CONFLICT (work_id, day) DO UPDATE SET views = work_view_days.views + 1",
                )
                .bind(work)
                .bind(day)
                .execute(&mut *conn)
                .await
                .unwrap();
                times.push(started.elapsed());
            }
            sqlx::query("SELECT pg_stat_force_next_flush()")
                .execute(&mut *conn)
                .await
                .unwrap();
            let after: (i64, i64, i64, String, i64) =
                sqlx::query_as(stats).fetch_one(&mut *conn).await.unwrap();
            let Some(label) = pass else { continue };
            let wal: f64 =
                sqlx::query_scalar("SELECT pg_wal_lsn_diff($1::pg_lsn, $2::pg_lsn)::float8")
                    .bind(&after.3)
                    .bind(&before.3)
                    .fetch_one(&mut *conn)
                    .await
                    .unwrap();
            times.sort();
            println!(
                "| {label} | {kind} | {} | {:.3} | {:.3} | {:.0} | {} | {} | {} | {} |",
                keys.len(),
                percentile(&times, 0.5),
                percentile(&times, 0.95),
                wal / keys.len() as f64,
                after.4 - before.4,
                after.0 - before.0,
                after.1 - before.1,
                after.2 - before.2,
            );
        }
    }
}

/// The cases the corpus covers, one count each (metric dictionary, fixture matrix).
async fn coverage(pool: &PgPool) {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT 'first_publication ' || provenance, count(*) FROM work_first_publications GROUP BY 1
         UNION ALL SELECT 'readable_publications', count(*) FROM readable_work_publications
         UNION ALL SELECT 'work_publication ' || audience || ' ' || lifecycle
                          || CASE WHEN review_withdrawn_revision_id IS NULL THEN '' ELSE ' withdrawn' END,
                          count(*) FROM work_publications GROUP BY 1
         UNION ALL SELECT 'withdrawn_with_views', count(DISTINCT d.work_id) FROM work_view_days d
                    WHERE NOT EXISTS (SELECT FROM publications p WHERE p.work_id = d.work_id)
         UNION ALL SELECT 'publication_without_form', count(*) FROM publications p
                    WHERE NOT EXISTS (SELECT FROM work_metadata_snapshot_tags t
                                       WHERE t.snapshot_id = p.metadata_snapshot_id AND t.facet = 'form')
         UNION ALL SELECT 'snapshot_tag ' || facet, count(*) FROM work_metadata_snapshot_tags GROUP BY 1
         UNION ALL SELECT 'receipt ' || verdict, count(*) FROM work_view_receipts GROUP BY 1
         UNION ALL SELECT 'endorsement selected=' || selected, count(*) FROM work_endorsements GROUP BY 1
         UNION ALL SELECT 'endorsement earlier_revision', count(*) FROM work_endorsements e
                    JOIN publications p USING (work_id) WHERE e.revision_id <> p.revision_id
         UNION ALL SELECT 'comment ' || kind || ' ' || review || ' ' || coalesce(removal, '-'), count(*)
                     FROM comments GROUP BY 1
         UNION ALL SELECT 'thread comments_open=' || comments_open, count(*) FROM discussion_threads GROUP BY 1
         ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    println!("\n| Trường hợp | Số hàng |\n| --- | --- |");
    for (case, count) in rows {
        println!("| {case} | {count} |");
    }
}

async fn sizes(pool: &PgPool) {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT c.relname, pg_relation_size(c.oid)
           FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
          WHERE n.nspname = 'public'
            AND c.relname IN ('work_view_days', 'work_view_days_pkey', 'work_view_days_day_idx',
                              'work_view_days_day_cover_idx', 'work_view_receipts',
                              'work_view_receipts_decided_at_idx', 'work_endorsements', 'comments')
          ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    for (relation, bytes) in rows {
        println!("| {relation} | {:.1} |", bytes as f64 / 1024.0);
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "measurement; run explicitly"]
async fn analytics_measurement(pool: PgPool) {
    let corpus = std::env::var("VINK_ANALYTICS_SIZE")
        .ok()
        .and_then(|name| size(&name))
        .unwrap_or(SMALL);
    let runs: usize = std::env::var("VINK_ANALYTICS_RUNS")
        .ok()
        .and_then(|raw| raw.parse().ok())
        .unwrap_or(20);
    let started = Instant::now();
    load(&pool, corpus).await;
    let loaded = started.elapsed();
    let (version, buffers): (String, String) =
        sqlx::query_as("SELECT version(), current_setting('shared_buffers')")
            .fetch_one(&pool)
            .await
            .unwrap();
    let (tables, digest) = checksum(&pool).await;
    println!("### Corpus `{}`\n", corpus.name);
    println!(
        "load={loaded:?} runs={runs} shared_buffers={buffers}\n{version}\nchecksum={digest}\n"
    );
    println!("| Bảng | Hàng | md5 |\n| --- | --- | --- |");
    for (table, rows, md5) in &tables {
        println!("| {table} | {rows} | `{md5}` |");
    }
    coverage(&pool).await;

    let sources = source_queries();
    measure(&pool, "A0 · không index theo ngày", &sources, runs).await;

    println!("\n#### Kích thước (KiB), A0\n\n| Quan hệ | KiB |\n| --- | --- |");
    sizes(&pool).await;
    println!("\n#### Chi phí ghi lượt xem\n\n{WRITE_HEADER}");
    write_cost(&pool, "A0 không index", "2026-12-11", "2026-12-12", 2_500).await;

    let views: Vec<(&str, String)> = sources
        .iter()
        .filter(|(name, _)| name.starts_with('V'))
        .cloned()
        .collect();

    sqlx::query("CREATE INDEX work_view_days_day_idx ON work_view_days (day)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("VACUUM ANALYZE work_view_days")
        .execute(&pool)
        .await
        .unwrap();
    write_cost(&pool, "A1 index (day)", "2026-12-13", "2026-12-14", 2_500).await;
    measure(&pool, "A1 · index (day)", &views, runs).await;
    println!("\n#### Kích thước (KiB), A1\n\n| Quan hệ | KiB |\n| --- | --- |");
    sizes(&pool).await;
    sqlx::query("DROP INDEX work_view_days_day_idx")
        .execute(&pool)
        .await
        .unwrap();

    sqlx::query(
        "CREATE INDEX work_view_days_day_cover_idx ON work_view_days (day) INCLUDE (work_id, views)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("VACUUM ANALYZE work_view_days")
        .execute(&pool)
        .await
        .unwrap();
    println!("\n{WRITE_HEADER}");
    write_cost(
        &pool,
        "A2 index (day) INCLUDE",
        "2026-12-15",
        "2026-12-16",
        2_500,
    )
    .await;
    measure(
        &pool,
        "A2 · index (day) INCLUDE (work_id, views)",
        &views,
        runs,
    )
    .await;
    println!("\n#### Kích thước (KiB), A2\n\n| Quan hệ | KiB |\n| --- | --- |");
    sizes(&pool).await;
}
