//! Views rollup of the Staff analytics read model (#1028, Epic #971): AC-01..AC-04 on the #1026
//! fixture (`analytics_fixture`). The oracle is computed in Rust from the raw source rows, not
//! with the rollup's own SQL.

use std::collections::{BTreeMap, BTreeSet};

use sqlx::PgPool;
use time::macros::datetime;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;
use vink_app::domain::analytics::period::{self, RETAINED_DAYS};
use vink_app::domain::ids::WorkId;
use vink_app::persistence::analytics::{
    self, Bounds, Clock, Failure, Pass, PassReport, contributors, responses,
};
use vink_app::persistence::work_view;
use vink_worker::analytics_worker::{AnalyticsSettings, AnalyticsWorker};

use super::analytics_fixture::{SMALL, load};

/// The fixture's anchor (12:00 on 10/12/2026 in Vietnam).
const NOW: OffsetDateTime = datetime!(2026-12-10 05:00 UTC);

type Day = (Date, i64, i64, i64);

async fn pass_at(pool: &PgPool, at: OffsetDateTime) -> PassReport {
    match analytics::pass(pool, Bounds::default(), Clock::At(at)).await {
        Ok(Pass::Done(report)) => report,
        other => panic!("pass did not complete: {other:?}"),
    }
}

async fn rollup(pool: &PgPool) -> Vec<Day> {
    sqlx::query_as("SELECT day, views, works, authors FROM analytics_view_days ORDER BY day")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// ANL-M-01 from the raw rows: per retained day since counting started, the views of works whose
/// publication is readable (pointer present, lifecycle active, author not deleted), the number of
/// those works and of their distinct owners. Days without views are zeros.
async fn oracle(pool: &PgPool, at: OffsetDateTime) -> Vec<Day> {
    let started: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT started_at FROM work_view_counting")
            .fetch_optional(pool)
            .await
            .unwrap();
    let Some(range) = started.and_then(|from| period::retained(at, from)) else {
        return Vec::new();
    };
    let published: BTreeSet<Uuid> = sqlx::query_scalar("SELECT work_id FROM publications")
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .collect();
    let retired: BTreeSet<Uuid> =
        sqlx::query_scalar("SELECT work_id FROM work_publications WHERE lifecycle <> 'active'")
            .fetch_all(pool)
            .await
            .unwrap()
            .into_iter()
            .collect();
    let deleted: BTreeSet<Uuid> = sqlx::query_scalar(
        "SELECT principal_id FROM account_deletions WHERE principal_id IS NOT NULL",
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .collect();
    let owners: BTreeMap<Uuid, Uuid> =
        sqlx::query_as::<_, (Uuid, Uuid)>("SELECT id, owner_id FROM works")
            .fetch_all(pool)
            .await
            .unwrap()
            .into_iter()
            .collect();
    let rows: Vec<(Uuid, Date, i64)> =
        sqlx::query_as("SELECT work_id, day, views FROM work_view_days")
            .fetch_all(pool)
            .await
            .unwrap();
    let mut days: BTreeMap<Date, (i64, BTreeSet<Uuid>, BTreeSet<Uuid>)> =
        range.iter().map(|day| (day, Default::default())).collect();
    for (work, day, views) in rows {
        let owner = owners[&work];
        let readable =
            published.contains(&work) && !retired.contains(&work) && !deleted.contains(&owner);
        if let (true, Some(cell)) = (readable, days.get_mut(&day)) {
            cell.0 += views;
            cell.1.insert(work);
            cell.2.insert(owner);
        }
    }
    days.into_iter()
        .map(|(day, (views, works, authors))| {
            (day, views, works.len() as i64, authors.len() as i64)
        })
        .collect()
}

async fn assert_converged(pool: &PgPool, at: OffsetDateTime) {
    let expected = oracle(pool, at).await;
    assert!(!expected.is_empty());
    assert_eq!(rollup(pool).await, expected);
}

async fn state(pool: &PgPool) -> (Option<OffsetDateTime>, Option<String>, Option<Uuid>) {
    sqlx::query_as(
        "SELECT watermark, failure, lease_holder FROM analytics_source_state WHERE source = 'views'",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A public work with views on `day` and an earlier revision.
async fn public_work_with_views(pool: &PgPool, day: Date, skip: i64) -> (Uuid, Uuid) {
    sqlx::query_as(
        "SELECT p.work_id, r.id FROM readable_work_publications p
           JOIN work_view_days d ON d.work_id = p.work_id AND d.day = $1
           JOIN revisions r ON r.work_id = p.work_id AND r.id <> p.revision_id
          ORDER BY p.work_id OFFSET $2 LIMIT 1",
    )
    .bind(day)
    .bind(skip)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// AC-01: the rollup equals the source's sum over many works and authors in two periods, after a
/// retry, after a revision change and after a republish. Nothing in it is per work or per reader.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn views_rollup_matches_the_source(pool: PgPool) {
    load(&pool, SMALL).await;
    let report = pass_at(&pool, NOW).await;
    assert_eq!(report.days, RETAINED_DAYS);
    assert_eq!(report.chunks, 6);
    assert_eq!(report.watermark, NOW);
    assert_converged(&pool, NOW).await;
    let first = rollup(&pool).await;
    let previous_30: i64 = first[first.len() - 61..first.len() - 31]
        .iter()
        .map(|d| d.1)
        .sum();
    let last_30: i64 = first[first.len() - 31..first.len() - 1]
        .iter()
        .map(|d| d.1)
        .sum();
    assert!(
        previous_30 > 0 && last_30 > 0,
        "two whole periods have views"
    );
    assert!(first.iter().all(|d| d.2 >= 5 && d.3 >= 3), "{first:?}");

    // Retry: the same numbers.
    pass_at(&pool, NOW).await;
    assert_eq!(rollup(&pool).await, first);

    // A new revision on the pointer keeps the work's views.
    let (work, earlier) = public_work_with_views(&pool, date(NOW), 0).await;
    sqlx::query(
        "UPDATE publications SET revision_id = $2, generation = generation + 1 WHERE work_id = $1",
    )
    .bind(work)
    .bind(earlier)
    .execute(&pool)
    .await
    .unwrap();
    pass_at(&pool, NOW).await;
    assert_eq!(rollup(&pool).await, first);

    // Withdrawn, the work leaves; public again, its views count from where they were.
    let pointer: (Uuid, i64, OffsetDateTime, Option<Uuid>) = sqlx::query_as(
        "DELETE FROM publications WHERE work_id = $1
         RETURNING revision_id, generation, published_at, metadata_snapshot_id",
    )
    .bind(work)
    .fetch_one(&pool)
    .await
    .unwrap();
    pass_at(&pool, NOW).await;
    assert_converged(&pool, NOW).await;
    assert_ne!(rollup(&pool).await, first);
    sqlx::query(
        "INSERT INTO publications (work_id, revision_id, generation, published_at, metadata_snapshot_id)
         VALUES ($1, $2, $3 + 1, $4, $5)",
    )
    .bind(work)
    .bind(pointer.0)
    .bind(pointer.1)
    .bind(pointer.2)
    .bind(pointer.3)
    .execute(&pool)
    .await
    .unwrap();
    pass_at(&pool, NOW).await;
    assert_eq!(rollup(&pool).await, first);

    // No second counter: nothing the Staff read loads identifies an author or a reader, and no
    // view count sits beside a work. The uuids are the worker's lease token, catalog tags (#1031:
    // a group's tag, an atom's form and themes), a Top row's public work with the revision its
    // Thấm counted (#1032), which every read checks against the owner again, and the job-only
    // contributor days (#1033: a day and a principal, rebuilt by every pass, 35 days at most,
    // never read by Staff), and the search source's run token and the filtered group's catalog
    // tag (#1035: no query, reader or session). No key points at an owner table. `analytics_work_classes` is a view
    // over the owner's rows and stores nothing.
    let identifiers: Vec<String> = sqlx::query_scalar(
        "SELECT c.table_name || '.' || c.column_name FROM information_schema.columns c
           JOIN information_schema.tables t
             ON t.table_schema = c.table_schema AND t.table_name = c.table_name
          WHERE c.table_schema = 'public' AND c.table_name LIKE 'analytics\\_%'
            AND t.table_type = 'BASE TABLE'
            AND (c.data_type IN ('uuid', 'ARRAY') OR c.column_name LIKE '%\\_id'
                 OR c.column_name LIKE '%digest%')
            AND (c.table_name, c.column_name) NOT IN (
                ('analytics_source_state', 'lease_holder'),
                ('analytics_view_group_days', 'tag_id'),
                ('analytics_view_atom_days', 'form_id'),
                ('analytics_view_atom_days', 'themes'),
                ('analytics_top_works', 'work_id'),
                ('analytics_top_works', 'revision_id'),
                ('analytics_contributor_days', 'principal_id'),
                ('analytics_search_state', 'run_id'),
                ('analytics_search_group_days', 'tag_id'))
         UNION ALL
         SELECT table_name || ' ' || constraint_name FROM information_schema.table_constraints
          WHERE table_schema = 'public' AND table_name LIKE 'analytics\\_%'
            AND constraint_type = 'FOREIGN KEY'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(identifiers.is_empty(), "{identifiers:?}");
}

/// AC-01: a computed day without views is a row of zeros; a day before counting has no row.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_day_without_views_is_zero_and_before_counting_is_absent(pool: PgPool) {
    let report = pass_at(&pool, NOW).await;
    assert_eq!((report.days, report.coverage_from), (0, None));
    assert!(rollup(&pool).await.is_empty());
    sqlx::query("INSERT INTO work_view_counting (singleton, started_at) VALUES (true, $1)")
        .bind(NOW - Duration::days(2))
        .execute(&pool)
        .await
        .unwrap();
    let report = pass_at(&pool, NOW).await;
    assert_eq!(report.days, 3);
    let today = date(NOW);
    assert_eq!(
        rollup(&pool).await,
        (0..3)
            .rev()
            .map(|back| (today - Duration::days(back), 0, 0, 0))
            .collect::<Vec<_>>()
    );
    let (watermark, failure, holder) = state(&pool).await;
    assert_eq!((watermark, failure, holder), (Some(NOW), None, None));
}

/// AC-02: overlapping workers, a failure between chunks, a restart, late data and a rebuild all
/// converge; an older snapshot never replaces a newer row.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn overlapping_failed_and_restarted_passes_converge(pool: PgPool) {
    load(&pool, SMALL).await;
    let (a, b) = tokio::join!(
        analytics::pass(&pool, Bounds::default(), Clock::At(NOW)),
        analytics::pass(&pool, Bounds::default(), Clock::At(NOW)),
    );
    let outcomes = [a.unwrap(), b.unwrap()];
    assert!(
        outcomes.iter().any(|o| matches!(o, Pass::Done(_))),
        "{outcomes:?}"
    );
    assert_converged(&pool, NOW).await;

    // A worker that died holding the lease blocks until the lease expires.
    sqlx::query(
        "UPDATE analytics_source_state SET lease_holder = gen_random_uuid(),
                lease_until = now() + interval '1 minute' WHERE source = 'views'",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        analytics::pass(&pool, Bounds::default(), Clock::At(NOW)).await,
        Ok(Pass::Busy)
    );
    sqlx::query("UPDATE analytics_source_state SET lease_until = now() - interval '1 second' WHERE source = 'views'")
        .execute(&pool)
        .await
        .unwrap();
    pass_at(&pool, NOW).await;

    // Late data on the newest and the oldest retained day; the oldest chunk cannot lock its row.
    let today = date(NOW);
    let oldest = period::oldest_retained(NOW);
    for day in [today, oldest] {
        let (work, _) = public_work_with_views(&pool, day, 1).await;
        sqlx::query("UPDATE work_view_days SET views = views + 1 WHERE work_id = $1 AND day = $2")
            .bind(work)
            .bind(day)
            .execute(&pool)
            .await
            .unwrap();
    }
    let before = rollup(&pool).await;
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM analytics_view_days WHERE day = $1 FOR UPDATE")
        .bind(oldest)
        .execute(&mut *blocker)
        .await
        .unwrap();
    let later = NOW + Duration::minutes(5);
    assert_eq!(
        analytics::pass(&pool, Bounds::default(), Clock::At(later)).await,
        Err(Failure::Lock)
    );
    blocker.rollback().await.unwrap();
    let after_failure = rollup(&pool).await;
    assert_eq!(
        after_failure.last().unwrap().1,
        before.last().unwrap().1 + 1,
        "newest chunk committed"
    );
    assert_eq!(after_failure[0], before[0], "oldest chunk rolled back");
    let (watermark, failure, holder) = state(&pool).await;
    assert_eq!(
        (watermark, failure.as_deref(), holder),
        (Some(NOW), Some("lock"), None)
    );

    // Restart: the next pass converges and clears the failure.
    pass_at(&pool, later).await;
    assert_converged(&pool, later).await;
    assert_eq!(state(&pool).await, (Some(later), None, None));

    // Rebuild from nothing gives the same rows.
    let converged = rollup(&pool).await;
    sqlx::query("DELETE FROM analytics_view_days")
        .execute(&pool)
        .await
        .unwrap();
    pass_at(&pool, later).await;
    assert_eq!(rollup(&pool).await, converged);

    // A row from a newer snapshot is never replaced by an older one.
    sqlx::query(
        "UPDATE analytics_view_days SET views = 999, computed_at = 'infinity' WHERE day = $1",
    )
    .bind(today)
    .execute(&pool)
    .await
    .unwrap();
    pass_at(&pool, later).await;
    assert_eq!(rollup(&pool).await.last().unwrap().1, 999);
}

/// AC-02: the lease holder locks its source row for a whole chunk, which may outlast
/// `lock_timeout`. A second worker claiming then skips; it does not report a failure.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_worker_claiming_during_a_chunk_is_busy(pool: PgPool) {
    load(&pool, SMALL).await;
    let mut chunk = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM analytics_source_state FOR UPDATE")
        .execute(&mut *chunk)
        .await
        .unwrap();
    let (bounds, clock) = (Bounds::default(), Clock::At(NOW));
    assert_eq!(
        analytics::pass(&pool, bounds, clock).await,
        Ok(Pass::Busy),
        "views"
    );
    let second = responses::pass(&pool, bounds, clock).await;
    assert!(matches!(second, Ok(Pass::Busy)), "responses: {second:?}");
    let second = contributors::pass(&pool, bounds, clock).await;
    assert!(matches!(second, Ok(Pass::Busy)), "contributors: {second:?}");
    chunk.rollback().await.unwrap();

    pass_at(&pool, NOW).await;
    assert_converged(&pool, NOW).await;
}

/// AC-03: hidden, withdrawn or deleted, a work's views leave every retained day, and running
/// the job again does not bring them back.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn hidden_withdrawn_or_deleted_works_leave_the_rollup(pool: PgPool) {
    load(&pool, SMALL).await;
    pass_at(&pool, NOW).await;
    let before = rollup(&pool).await;
    let day = date(NOW) - Duration::days(1);
    let withdrawn = public_work_with_views(&pool, day, 0).await.0;
    let hidden = public_work_with_views(&pool, day, 1).await.0;
    let deleted = public_work_with_views(&pool, day, 2).await.0;
    let leaving: BTreeMap<Date, i64> = sqlx::query_as::<_, (Date, i64)>(
        "SELECT day, sum(views)::bigint FROM work_view_days WHERE work_id = ANY($1) GROUP BY day",
    )
    .bind(vec![withdrawn, hidden, deleted])
    .fetch_all(&pool)
    .await
    .unwrap()
    .into_iter()
    .collect();

    // Withdrawn after review: the pointer goes.
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(withdrawn)
        .execute(&pool)
        .await
        .unwrap();
    // Retired by the owner's lifecycle while a pointer row is still there: the owner's predicate
    // excludes it on `work_publications` alone.
    sqlx::query(
        "UPDATE work_publications SET lifecycle = 'removed', audience = 'private',
                intent_revision_id = NULL, intent_generation = NULL, pointer_revision_id = NULL,
                pointer_intent_generation = NULL, generation = generation + 1
          WHERE work_id = $1",
    )
    .bind(hidden)
    .execute(&pool)
    .await
    .unwrap();
    // Deleted: the owner's erase in the deleting transaction.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(deleted)
        .execute(&mut *tx)
        .await
        .unwrap();
    work_view::erase_work(&mut tx, WorkId::from_uuid(deleted))
        .await
        .unwrap();
    tx.commit().await.unwrap();

    pass_at(&pool, NOW).await;
    assert_converged(&pool, NOW).await;
    let after = rollup(&pool).await;
    for (old, new) in before.iter().zip(&after) {
        assert_eq!(
            new.1,
            old.1 - leaving.get(&old.0).copied().unwrap_or(0),
            "{}",
            old.0
        );
    }
    for _ in 0..2 {
        pass_at(&pool, NOW).await;
        assert_eq!(rollup(&pool).await, after);
    }
}

/// AC-04: rows older than the retained days are purged at the boundary; a disabled job records
/// it and stops; a failing job keeps its loop alive until the stop signal.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn retention_switch_and_failure_isolation(pool: PgPool) {
    sqlx::query("INSERT INTO work_view_counting (singleton, started_at) VALUES (true, $1)")
        .bind(NOW - Duration::days(200))
        .execute(&pool)
        .await
        .unwrap();
    let oldest = period::oldest_retained(NOW);
    for back in 1..=5 {
        sqlx::query(
            "INSERT INTO analytics_view_days (day, views, works, authors, computed_at)
             VALUES ($1, 0, 0, 0, now() - interval '1 day')",
        )
        .bind(oldest - Duration::days(back))
        .execute(&pool)
        .await
        .unwrap();
    }
    let report = pass_at(&pool, NOW).await;
    assert_eq!(report.purged, 5);
    let days = rollup(&pool).await;
    assert_eq!(days.len() as i64, RETAINED_DAYS);
    assert_eq!((days[0].0, days.last().unwrap().0), (oldest, date(NOW)));

    // Disabled: recorded for the Staff read, nothing else runs; the next pass clears it.
    let (_stop, stopped) = tokio::sync::watch::channel(false);
    let off = AnalyticsSettings {
        enabled: false,
        ..AnalyticsSettings::default()
    };
    // Simulate an old worker between chunks. A restart should never have to wait
    // for those leases or let an old pass move its watermark after the switch.
    sqlx::query(
        "UPDATE analytics_source_state SET lease_holder = gen_random_uuid(),
                lease_until = now() + interval '2 minutes'",
    )
    .execute(&pool)
    .await
    .unwrap();
    AnalyticsWorker::new(pool.clone(), off)
        .run(stopped.clone())
        .await;
    let disabled: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT disabled_at FROM analytics_source_state WHERE source = 'views'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(disabled.is_some());
    let outstanding: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM analytics_source_state
          WHERE disabled_at IS NULL OR lease_holder IS NOT NULL OR lease_until IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(outstanding, 0);
    pass_at(&pool, NOW).await;
    let disabled: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT disabled_at FROM analytics_source_state WHERE source = 'views'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(disabled.is_none());

    // Failing passes are logged and retried; the loop ends only on the stop signal. The rollup
    // table is locked, so every chunk runs into `lock_timeout`.
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE analytics_view_days IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *blocker)
        .await
        .unwrap();
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let failing = AnalyticsSettings {
        interval: std::time::Duration::from_millis(200),
        retry: std::time::Duration::from_millis(20),
        ..AnalyticsSettings::default()
    };
    let job = tokio::spawn(AnalyticsWorker::new(pool.clone(), failing).run(stopped));
    // Each tick also runs the other sources (#1032), so wait for the failure, bounded, instead of
    // a fixed delay that a loaded test database can outlast.
    let mut failure: Option<String> = None;
    for _ in 0..100 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        failure =
            sqlx::query_scalar("SELECT failure FROM analytics_source_state WHERE source = 'views'")
                .fetch_one(&pool)
                .await
                .unwrap();
        if failure.is_some() {
            break;
        }
    }
    assert_eq!(failure.as_deref(), Some("lock"));
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    assert!(!job.is_finished(), "a failing job keeps running");
    stop.send(true).unwrap();
    blocker.rollback().await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), job)
        .await
        .expect("the job stops on the signal")
        .expect("the job did not panic");
}

fn date(at: OffsetDateTime) -> Date {
    period::day_of(at)
}

/// The migration on a database that already holds data: rolled back, the read model and its state
/// go and the owner's rows stay; applied again over the same rows, it seeds the state and the
/// next pass rebuilds the rollup from the source (derived data only).
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn the_migration_rolls_back_and_reapplies_over_populated_data(pool: PgPool) {
    load(&pool, SMALL).await;
    pass_at(&pool, NOW).await;
    let source_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM work_view_days")
        .fetch_one(&pool)
        .await
        .unwrap();

    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261228000000_analytics_views.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let gone: (bool, bool) = sqlx::query_as(
        "SELECT to_regclass('analytics_view_days') IS NULL,
                to_regclass('analytics_source_state') IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(gone, (true, true));

    sqlx::raw_sql(include_str!(
        "../../migrations/20261228000000_analytics_views.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(state(&pool).await, (None, None, None));
    assert!(rollup(&pool).await.is_empty());
    pass_at(&pool, NOW).await;
    assert_converged(&pool, NOW).await;
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM work_view_days")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(after, source_rows);
}

/// AC-05: pass time, watermark lag and the plan of the final rollup statement on the #1026
/// corpus. Not a pass/fail test; run it by hand and keep the printed tables as evidence:
///
/// ```bash
/// VINK_ANALYTICS_SIZE=large cargo test --release -p vink-app --test postgres \
///     analytics_views_measurement -- --ignored --nocapture
/// ```
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "measurement; run explicitly"]
async fn analytics_views_measurement(pool: PgPool) {
    use std::time::Instant;
    let corpus = std::env::var("VINK_ANALYTICS_SIZE")
        .ok()
        .and_then(|name| super::analytics_fixture::size(&name))
        .unwrap_or(SMALL);
    let runs: usize = std::env::var("VINK_ANALYTICS_RUNS")
        .ok()
        .and_then(|raw| raw.parse().ok())
        .unwrap_or(20);
    load(&pool, corpus).await;
    let (_, digest) = super::analytics_fixture::checksum(&pool).await;
    println!(
        "### Rollup lượt xem · corpus `{}` · checksum={digest} · runs={runs}\n",
        corpus.name
    );

    // Cold: the first pass builds every retained day from an empty table. A pass that does not
    // complete within the job's bounds is reported; the statements are still measured below.
    let started = Instant::now();
    let cold = analytics::pass(&pool, Bounds::default(), Clock::At(NOW)).await;
    let cold_ms = started.elapsed().as_secs_f64() * 1000.0;
    match cold {
        Ok(Pass::Done(report)) => {
            let mut warm = Vec::with_capacity(runs);
            for _ in 0..runs {
                let started = Instant::now();
                pass_at(&pool, NOW).await;
                warm.push(started.elapsed().as_secs_f64() * 1000.0);
            }
            warm.sort_by(f64::total_cmp);
            let p = |q: f64| warm[((warm.len() as f64 - 1.0) * q).round() as usize];
            let (days, chunks) = (report.days, report.chunks);
            println!("| Lượt | ngày | lô | cửa sổ | ms |\n| --- | --- | --- | --- | --- |");
            let windows = report.windows;
            println!("| lần đầu (bảng rỗng) | {days} | {chunks} | {windows} | {cold_ms:.1} |");
            println!(
                "| lặp lại p50 | {days} | {chunks} | {windows} | {:.1} |",
                p(0.5)
            );
            println!(
                "| lặp lại p95 | {days} | {chunks} | {windows} | {:.1} |",
                p(0.95)
            );
            println!(
                "\nĐộ trễ watermark: số của một lượt xem hiện ra sau tối đa một nhịp (5 phút) cộng \
                 thời gian một lượt (p95 {:.1} ms); watermark là đồng hồ lúc lượt bắt đầu.",
                p(0.95)
            );
        }
        other => {
            println!("Lượt đầu không xong trong giới hạn của job sau {cold_ms:.1} ms: {other:?}")
        }
    }

    let range = period::retained(NOW, NOW - Duration::days(400)).unwrap();
    for (name, chunk) in [
        (
            "lô mới nhất",
            range.chunks_newest_first(analytics::CHUNK_DAYS)[0],
        ),
        (
            "lô cũ nhất",
            *range
                .chunks_newest_first(analytics::CHUNK_DAYS)
                .last()
                .unwrap(),
        ),
    ] {
        let sql = analytics::RECOMPUTE_SQL
            .replace("$1", &format!("date '{}'", chunk.first()))
            .replace("$2", &format!("date '{}'", chunk.last()));
        let mut tx = pool.begin().await.unwrap();
        // As the job does: no JIT, and the chunk's group and atom rows go first.
        sqlx::query("SET LOCAL jit = off")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(analytics::CLEAR_GROUPS_SQL)
            .bind(chunk.first())
            .bind(chunk.last())
            .execute(&mut *tx)
            .await
            .unwrap();
        let plan: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "EXPLAIN (ANALYZE, BUFFERS, COSTS OFF) {sql}"
        )))
        .fetch_all(&mut *tx)
        .await
        .unwrap();
        tx.rollback().await.unwrap();
        println!(
            "\n--- {name} {}..{}\n{}",
            chunk.first(),
            chunk.last(),
            plan.join("\n")
        );
    }

    // #1031: every content window statement of a pass, without the bounds; the plan of the
    // costliest one, the 30 days ending today.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL jit = off")
        .execute(&mut *tx)
        .await
        .unwrap();
    for window in analytics::windows(period::day_of(NOW)) {
        sqlx::query("DELETE FROM analytics_content_windows WHERE last_day = $1 AND days = $2")
            .bind(window.last())
            .bind(window.days())
            .execute(&mut *tx)
            .await
            .unwrap();
        let plan: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "EXPLAIN (ANALYZE, BUFFERS, COSTS OFF) {}",
            analytics::WINDOW_SQL
        )))
        .bind(window.last())
        .bind(window.days())
        .bind(window.first())
        .bind(window.start())
        .bind(window.old_until())
        .bind(window.end())
        .fetch_all(&mut *tx)
        .await
        .unwrap();
        let time = plan.iter().find(|line| line.starts_with("Execution Time"));
        println!(
            "\n--- cửa sổ {} ngày {}..{}: {}",
            window.days(),
            window.first(),
            window.last(),
            time.map_or("?", String::as_str)
        );
        if window.days() == 30 && window.last() == period::day_of(NOW) {
            println!("{}", plan.join("\n"));
        }
    }
    tx.rollback().await.unwrap();
}

/// A release may encounter bot-inclusive aggregates and a worker partway through the days.
/// The old watermark must not authorize even a single such read after the upgrade.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn analytics_members_upgrade_fences_old_passes_and_keeps_product_rows(pool: PgPool) {
    use vink_app::persistence::migrate;
    const DOWN: &str =
        include_str!("../../migrations-rollback/20270116000000_analytics_members.down.sql");

    load(&pool, SMALL).await;
    pass_at(&pool, NOW).await;
    let all = rollup(&pool).await;
    assert!(!all.is_empty());
    sqlx::raw_sql(DOWN).execute(&pool).await.unwrap();
    migrate(&pool).await.unwrap();
    assert_eq!(rollup(&pool).await, all, "no bot, no invalidation");

    sqlx::raw_sql(DOWN).execute(&pool).await.unwrap();
    let bot = super::analytics_fixture::bot(&pool).await;
    sqlx::query("UPDATE works SET owner_id = $1")
        .bind(bot)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE analytics_source_state SET lease_holder = gen_random_uuid(),
        lease_until = now() + interval '2 minutes', watermark = now()
        WHERE source IN ('views','responses','contributors')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let source = async || {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT count(*), sum(d.views)::bigint FROM readable_work_publications p
           JOIN work_view_days d USING (work_id)",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let before = source().await;
    assert!(before.1 > 0);

    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [super::ANALYTICS_MEMBERS_MIGRATION]
    );
    assert!(rollup(&pool).await.is_empty());
    let reset: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM analytics_source_state
        WHERE source IN ('views','responses','contributors')
          AND watermark IS NULL AND lease_holder IS NULL AND lease_until IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reset, 3);
    pass_at(&pool, NOW).await;
    let rebuilt = rollup(&pool).await;
    assert_eq!(rebuilt.len(), all.len());
    assert!(rebuilt.iter().all(|&(_, v, w, a)| (v, w, a) == (0, 0, 0)));
    assert_eq!(source().await, before);

    let mut conn = pool.acquire().await.unwrap();
    let error = sqlx::raw_sql(DOWN).execute(&mut *conn).await.unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().message(),
        "rollback would count bots in community analytics"
    );
    sqlx::query("ROLLBACK").execute(&mut *conn).await.unwrap();
}
