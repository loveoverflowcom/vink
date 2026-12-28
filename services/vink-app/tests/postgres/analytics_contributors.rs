//! The `contributors` source of the Staff analytics read model (#1033, Epic #971) on the #1026
//! fixture (`analytics_fixture`):
//!
//! - AC-01: the per-person days, DAU/WAU/MAU and every cohort range equal an oracle built from the
//!   raw rows (exact first publications on readable works, public comments); a person with many
//!   comments on many days is one row a day and one person a window;
//! - AC-02: a person back on exactly D + 1, D + 7 or D + 30 is in the numerator once; one back the
//!   day before or after is not;
//! - AC-03: pending, rejected and removed comments, Thấm, reading and Staff actions do not count;
//!   dev-seed only runs locally, where its public work counts;
//! - AC-04: the kept days end exactly 35 days back; a deleted or retired account leaves at the
//!   next pass and a replay of an old pass's rows does not bring it back. The Staff read never
//!   touches the per-person days.

use std::collections::{BTreeMap, BTreeSet};

use sqlx::PgPool;
use time::macros::{date, datetime};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;
use vink_app::domain::analytics::contributors::{KEPT_DAYS, LAGS, oldest_kept};
use vink_app::domain::analytics::period::{self, day_start};
use vink_app::persistence::analytics::contributors::{self, ContributorsReport};
use vink_app::persistence::analytics::{Bounds, Clock, Failure, Pass};

use super::analytics_fixture::{SMALL, load};

/// The fixture's anchor (12:00 on 10/12/2026 in Vietnam).
const NOW: OffsetDateTime = datetime!(2026-12-10 05:00 UTC);

async fn pass_at(pool: &PgPool, at: OffsetDateTime) -> ContributorsReport {
    match contributors::pass(pool, Bounds::default(), Clock::At(at)).await {
        Ok(Pass::Done(report)) => report,
        other => panic!("pass did not complete: {other:?}"),
    }
}

/// 10:00 on Vietnam day `day`.
fn at(day: Date) -> OffsetDateTime {
    day_start(day) + Duration::hours(10)
}

/// S(D) from the owner rows, for the days kept on `today`.
async fn oracle(pool: &PgPool, today: Date) -> BTreeMap<Date, BTreeSet<Uuid>> {
    let gone: BTreeSet<Uuid> = sqlx::query_scalar(
        "SELECT principal_id FROM account_deletions WHERE principal_id IS NOT NULL
         UNION SELECT principal_id FROM social_retirements",
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .collect();
    let published: Vec<(Uuid, OffsetDateTime)> = sqlx::query_as(
        "SELECT w.owner_id, f.first_published_at
           FROM work_first_publications f
           JOIN readable_work_publications p ON p.work_id = f.work_id
           JOIN works w ON w.id = f.work_id
          WHERE f.provenance = 'exact'",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let commented: Vec<(Uuid, OffsetDateTime, String, Option<String>)> = sqlx::query_as(
        "SELECT c.author_id, c.created_at, c.review, c.removal
           FROM comments c
           JOIN discussion_threads t ON t.id = c.thread_id
           JOIN readable_work_publications p ON p.work_id = t.work_id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let oldest = oldest_kept(today).unwrap();
    let mut days: BTreeMap<Date, BTreeSet<Uuid>> = BTreeMap::new();
    let public = commented
        .into_iter()
        .filter(|(_, _, review, removal)| review == "approved" && removal.is_none())
        .map(|(who, when, _, _)| (who, when));
    for (who, when) in published.into_iter().chain(public) {
        let day = period::day_of(when);
        if (oldest..=today).contains(&day) && !gone.contains(&who) {
            days.entry(day).or_default().insert(who);
        }
    }
    days
}

async fn stored_days(pool: &PgPool) -> BTreeMap<Date, BTreeSet<Uuid>> {
    let rows: Vec<(Date, Uuid)> =
        sqlx::query_as("SELECT day, principal_id FROM analytics_contributor_days")
            .fetch_all(pool)
            .await
            .unwrap();
    let mut days: BTreeMap<Date, BTreeSet<Uuid>> = BTreeMap::new();
    for (day, who) in rows {
        days.entry(day).or_default().insert(who);
    }
    days
}

/// Every stored window: `(last day, days) → contributors`.
async fn stored_windows(pool: &PgPool) -> BTreeMap<(Date, i16), i64> {
    let rows: Vec<(Date, i16, i64)> =
        sqlx::query_as("SELECT last_day, days, contributors FROM analytics_contributor_windows")
            .fetch_all(pool)
            .await
            .unwrap();
    rows.into_iter()
        .map(|(last, days, n)| ((last, days), n))
        .collect()
}

/// Every stored cohort range: `(first, last, lag) → (people, size, returned)`.
type Ranges = BTreeMap<(Date, Date, i16), (i64, i64, i64)>;

async fn stored_returns(pool: &PgPool) -> Ranges {
    let rows: Vec<(Date, Date, i16, i64, i64, i64)> = sqlx::query_as(
        "SELECT first_day, last_day, lag, people, size, returned
           FROM analytics_contributor_returns",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    rows.into_iter()
        .map(|(first, last, lag, people, size, returned)| {
            ((first, last, lag), (people, size, returned))
        })
        .collect()
}

/// The aggregates the source must hold, from S(D) alone.
fn expected(
    days: &BTreeMap<Date, BTreeSet<Uuid>>,
    windows: &BTreeMap<(Date, i16), i64>,
    returns: &Ranges,
) -> (BTreeMap<(Date, i16), i64>, Ranges) {
    let none = BTreeSet::new();
    let of = |day: Date| days.get(&day).unwrap_or(&none);
    let windows = windows
        .keys()
        .map(|&(last, len)| {
            let mut people = BTreeSet::new();
            for back in 0..i64::from(len) {
                people.extend(of(last - Duration::days(back)).iter().copied());
            }
            ((last, len), people.len() as i64)
        })
        .collect();
    let returns = returns
        .keys()
        .map(|&(first, last, lag)| {
            let (mut people, mut size, mut returned) = (BTreeSet::new(), 0, 0);
            let mut day = first;
            while day <= last {
                let back = of(day + Duration::days(i64::from(lag)));
                for who in of(day) {
                    people.insert(*who);
                    size += 1;
                    returned += i64::from(back.contains(who));
                }
                day = day.next_day().unwrap();
            }
            ((first, last, lag), (people.len() as i64, size, returned))
        })
        .collect();
    (windows, returns)
}

async fn assert_converged(pool: &PgPool, today: Date) {
    let days = oracle(pool, today).await;
    assert_eq!(stored_days(pool).await, days);
    let windows = stored_windows(pool).await;
    let returns = stored_returns(pool).await;
    assert_eq!(windows.len(), 6, "1/7/30 days ending yesterday and today");
    assert!(returns.keys().any(|(_, _, lag)| *lag == 30));
    let (want_windows, want_returns) = expected(&days, &windows, &returns);
    assert_eq!(windows, want_windows);
    assert_eq!(returns, want_returns);
}

async fn principal(pool: &PgPool, name: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, $2)")
        .bind(id)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
    id
}

/// A root comment by `author` at `when` on a readable work, then moderated to `review`
/// (`removal` as moderation removes it), the way the discussion owner writes it.
async fn comment(pool: &PgPool, author: Uuid, when: OffsetDateTime, review: &str, removed: bool) {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO comments (id, thread_id, kind, root_id, root_kind, reply_to_id,
                               replied_to_reply, author_id, body, review, removal,
                               moderation_version, created_at, updated_at, admission_policy,
                               admission_reason, body_format)
         SELECT $1, t.id, 'root', NULL, NULL, NULL, false, $2, 'Nhận xét thử.', 'pending', NULL,
                1, $3, $3, 'premoderation.v1', 'policy_premoderation', 'plain'
           FROM discussion_threads t
           JOIN readable_work_publications p ON p.work_id = t.work_id
          ORDER BY t.id LIMIT 1",
    )
    .bind(id)
    .bind(author)
    .bind(when)
    .execute(pool)
    .await
    .unwrap();
    if review != "pending" || removed {
        sqlx::query(
            "UPDATE comments SET review = $2, moderation_version = 2,
                    removal = CASE WHEN $3 THEN 'moderation' END
              WHERE id = $1",
        )
        .bind(id)
        .bind(review)
        .bind(removed)
        .execute(pool)
        .await
        .unwrap();
    }
}

async fn days_of(pool: &PgPool, who: Uuid) -> Vec<Date> {
    sqlx::query_scalar(
        "SELECT day FROM analytics_contributor_days WHERE principal_id = $1 ORDER BY day",
    )
    .bind(who)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// AC-01: the source equals the oracle; DAU/WAU/MAU are distinct over the window, so a week
/// counts fewer people than the sum of its days when someone came back.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn the_contributors_match_the_owner_rows(pool: PgPool) {
    load(&pool, SMALL).await;
    let report = pass_at(&pool, NOW).await;
    let today = period::day_of(NOW);
    assert_eq!(report.coverage_from, day_start(oldest_kept(today).unwrap()));
    assert_eq!((report.windows, report.purged), (6, 0));
    assert!(report.person_days > 0);
    assert_converged(&pool, today).await;

    let windows = stored_windows(&pool).await;
    let yesterday = today.previous_day().unwrap();
    let week = windows[&(yesterday, 7)];
    let days = oracle(&pool, today).await;
    let summed: i64 = (0..7)
        .map(|back| {
            days.get(&(yesterday - Duration::days(back)))
                .map_or(0, |people| people.len() as i64)
        })
        .sum();
    assert!(
        0 < week && week < summed,
        "WAU {week} is not Σ DAU {summed}"
    );
    assert!(windows[&(yesterday, 30)] >= week);

    // A second pass over the same rows changes nothing.
    pass_at(&pool, NOW + Duration::minutes(5)).await;
    assert_converged(&pool, today).await;
}

/// AC-01..03 on named people: one row a day however many comments; back on exactly D + n counts
/// once; the day before or after does not; what is not a public contribution is nothing.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_return_counts_once_and_only_on_day_d_plus_n(pool: PgPool) {
    load(&pool, SMALL).await;
    pass_at(&pool, NOW).await;
    let before_windows = stored_windows(&pool).await;
    let before_returns = stored_returns(&pool).await;

    let a = principal(&pool, "A").await;
    let b = principal(&pool, "B").await;
    let c = principal(&pool, "C").await;
    let quiet = principal(&pool, "Chỉ đọc").await;
    // A: twice on 01/12, then 02/12 (D+1) and 08/12 (D+7).
    for day in [
        date!(2026 - 12 - 01),
        date!(2026 - 12 - 01),
        date!(2026 - 12 - 02),
        date!(2026 - 12 - 08),
    ] {
        comment(&pool, a, at(day), "approved", false).await;
    }
    comment(
        &pool,
        a,
        at(date!(2026 - 12 - 01)) + Duration::hours(13),
        "approved",
        false,
    )
    .await;
    // B: 01/12, then 07/12 (D+6) and 09/12 (D+8): never D+7.
    for day in [
        date!(2026 - 12 - 01),
        date!(2026 - 12 - 07),
        date!(2026 - 12 - 09),
    ] {
        comment(&pool, b, at(day), "approved", false).await;
    }
    // C: 08/11, then 08/12 (D+30).
    for day in [date!(2026 - 11 - 08), date!(2026 - 12 - 08)] {
        comment(&pool, c, at(day), "approved", false).await;
    }
    // Nothing public: pending, rejected, removed; A's comment removed on 03/12 is no day of A's.
    comment(&pool, quiet, at(date!(2026 - 12 - 02)), "pending", false).await;
    comment(&pool, quiet, at(date!(2026 - 12 - 03)), "rejected", false).await;
    comment(&pool, quiet, at(date!(2026 - 12 - 04)), "approved", true).await;
    comment(&pool, a, at(date!(2026 - 12 - 03)), "approved", true).await;
    // A Thấm is no contribution either.
    sqlx::query(
        "INSERT INTO work_endorsements
             (work_id, revision_id, actor_id, selected, version, accepted_order, updated_at)
         SELECT work_id, revision_id, $1, true, 2, 2, $2 FROM readable_work_publications
          ORDER BY work_id LIMIT 1",
    )
    .bind(quiet)
    .bind(at(date!(2026 - 12 - 05)))
    .execute(&pool)
    .await
    .unwrap();

    pass_at(&pool, NOW).await;
    assert_converged(&pool, period::day_of(NOW)).await;
    assert_eq!(
        days_of(&pool, a).await,
        [
            date!(2026 - 12 - 01),
            date!(2026 - 12 - 02),
            date!(2026 - 12 - 08)
        ]
    );
    assert_eq!(days_of(&pool, quiet).await, []);

    // Windows ending 09/12: B on the day; A, B and C in the week and the month.
    let windows = stored_windows(&pool).await;
    let last = date!(2026 - 12 - 09);
    let grew = |len: i16| windows[&(last, len)] - before_windows[&(last, len)];
    assert_eq!((grew(1), grew(7), grew(30)), (1, 3, 3));

    // Each range grew by exactly the person-days and returns of A, B and C (see the module).
    let returns = stored_returns(&pool).await;
    let grown = |first: Date, end: Date, lag: i16| {
        let key = (first, end, lag);
        let (p, s, r) = returns[&key];
        let (p0, s0, r0) = before_returns[&key];
        (p - p0, s - s0, r - r0)
    };
    // D1, ending 09/12: week 02/12..08/12, rest 09/11..01/12.
    assert_eq!(
        grown(date!(2026 - 12 - 02), date!(2026 - 12 - 08), 1),
        (3, 4, 0)
    );
    assert_eq!(
        grown(date!(2026 - 11 - 09), date!(2026 - 12 - 01), 1),
        (2, 2, 1)
    );
    assert_eq!(
        grown(date!(2026 - 11 - 09), date!(2026 - 12 - 08), 1),
        (3, 6, 1)
    );
    // D7: week 26/11..02/12 (A back on 08/12; B on 07/12 and 09/12 is not), rest 06/11..25/11.
    assert_eq!(
        grown(date!(2026 - 11 - 26), date!(2026 - 12 - 02), 7),
        (2, 3, 1)
    );
    assert_eq!(
        grown(date!(2026 - 11 - 06), date!(2026 - 11 - 25), 7),
        (1, 1, 0)
    );
    assert_eq!(
        grown(date!(2026 - 11 - 06), date!(2026 - 12 - 02), 7),
        (3, 4, 1)
    );
    // D30: the kept cohorts 06/11..09/11, C back on 08/12.
    assert_eq!(
        grown(date!(2026 - 11 - 06), date!(2026 - 11 - 09), 30),
        (1, 1, 1)
    );
    for lag in LAGS {
        assert!(returns.keys().any(|(_, _, l)| *l == lag), "{lag}");
    }
}

/// AC-03, ANL-OD-02: the CLI keeps samples local. Once explicitly seeded there, the
/// author's first publication counts normally. A counted view and a Staff action do not.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn only_the_local_publication_counts_not_reading_or_staff_actions(pool: PgPool) {
    use super::{
        ORIGIN, app_router, call, dev_seed, sample_work, work_moderation, work_view,
        work_view_reads,
    };
    use sqlx::ConnectOptions;
    use vink_app::application::work_view::{Viewer, WorkViewResult};
    use vink_app::domain::ids::PrincipalId;

    let seed = |profile: &str| {
        std::process::Command::new(env!("CARGO_BIN_EXE_vink-app"))
            .arg("dev-seed")
            .env_clear()
            .env("VINK_PROFILE", profile)
            .env("VINK_PUBLIC_ORIGIN", ORIGIN)
            .env(
                "DATABASE_URL",
                pool.connect_options().to_url_lossy().as_str(),
            )
            .output()
            .unwrap()
    };
    let refused = seed("production");
    assert_eq!(refused.status.code(), Some(2));
    let log = [refused.stdout, refused.stderr].concat();
    assert!(
        String::from_utf8_lossy(&log).contains("requires VINK_PROFILE=local"),
        "{log:?}"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM principals")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );

    let local = seed("local");
    assert!(local.status.success(), "{local:?}");
    let work = sample_work();
    let published = work_view_reads::first_published_at(&pool, work).await;
    let day = period::day_of(published);
    let reader = dev_seed::OTHER_PRINCIPAL;
    let admin = principal(&pool, "Quản trị").await;
    work_moderation::seat_admin(&pool, admin).await;
    let (status, _, body) = call(
        &app_router(&pool),
        "POST",
        "/api/v1/staff/moderation/automation/mode",
        Some(admin),
        Some(ORIGIN),
        Some(serde_json::json!({"expected_version": 1, "mode": "paused", "reason": "Bảo trì"})),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK, "{body}");

    let viewed = published + Duration::days(1);
    let vink = super::Vink::new(super::PgStore::new(pool.clone()));
    let record = work_view::view(
        &vink,
        Viewer::Member(PrincipalId::from_uuid(reader)),
        work,
        &work_view::event_at(viewed),
        viewed,
    )
    .await
    .unwrap();
    assert_eq!(record.result, WorkViewResult::Counted);

    // Both days are closed. A read cannot create another contributor or a D1 return.
    let tomorrow = day.next_day().unwrap();
    pass_at(&pool, published + Duration::days(2)).await;
    assert_eq!(
        stored_days(&pool).await,
        BTreeMap::from([(day, BTreeSet::from([dev_seed::SAMPLE_AUTHOR]))])
    );
    let windows = stored_windows(&pool).await;
    assert_eq!(
        (
            windows[&(tomorrow, 1)],
            windows[&(tomorrow, 7)],
            windows[&(tomorrow, 30)]
        ),
        (0, 1, 1)
    );
    assert_eq!(
        stored_returns(&pool).await[&(day - Duration::days(6), day, 1)],
        (1, 1, 0)
    );
}

/// Opt in with the postgres test binary and `--ignored --nocapture`. Time only
/// the production pass, with its usual bounds. Check the aggregates outside the timer.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "large analytics fixture; run explicitly"]
async fn large_contributors_measurement(pool: PgPool) {
    use super::analytics_fixture::{LARGE, checksum};
    use std::time::Instant;

    load(&pool, LARGE).await;
    let (_, digest) = checksum(&pool).await;
    let start = Instant::now();
    let cold = pass_at(&pool, NOW).await;
    let first = start.elapsed();
    assert_converged(&pool, period::day_of(NOW)).await;
    let mut warm = [std::time::Duration::ZERO; 20];
    for elapsed in &mut warm {
        let start = Instant::now();
        let report = pass_at(&pool, NOW).await;
        *elapsed = start.elapsed();
        assert_eq!(report, cold);
    }
    warm.sort_unstable();
    println!(
        "large checksum={digest} {cold:?} first={first:?} n=20 p50={:?} p95={:?}",
        warm[9], warm[18]
    );
    assert_converged(&pool, period::day_of(NOW)).await;
}

/// AC-04: the kept days end exactly 35 days back and move with the clock; a deleted or retired
/// account is gone at the next pass, and rows replayed from an old pass do not bring it back.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn kept_days_end_on_time_and_a_deleted_account_stays_gone(pool: PgPool) {
    load(&pool, SMALL).await;
    let today = period::day_of(NOW);
    let oldest = oldest_kept(today).unwrap();
    assert_eq!(oldest, today - Duration::days(KEPT_DAYS - 1));
    let edge = principal(&pool, "Biên").await;
    comment(
        &pool,
        edge,
        at(oldest.previous_day().unwrap()),
        "approved",
        false,
    )
    .await;
    comment(&pool, edge, at(oldest), "approved", false).await;
    let deleted = principal(&pool, "Xóa").await;
    let retired = principal(&pool, "Retire").await;
    for who in [deleted, retired] {
        for day in [date!(2026 - 12 - 01), date!(2026 - 12 - 08)] {
            comment(&pool, who, at(day), "approved", false).await;
        }
    }
    // A row an older pass left behind, before the kept days.
    sqlx::query("INSERT INTO analytics_contributor_days (day, principal_id) VALUES ($1, $2)")
        .bind(oldest - Duration::days(3))
        .bind(edge)
        .execute(&pool)
        .await
        .unwrap();

    let report = pass_at(&pool, NOW).await;
    assert_eq!(report.purged, 1);
    assert_eq!(days_of(&pool, edge).await, [oldest]);
    assert_eq!(days_of(&pool, deleted).await.len(), 2);
    let with_them = stored_windows(&pool).await;

    // Tomorrow the oldest kept day moves on, and with it the edge person's row.
    let tomorrow = NOW + Duration::days(1);
    pass_at(&pool, tomorrow).await;
    assert_eq!(days_of(&pool, edge).await, []);
    pass_at(&pool, NOW).await;

    // Deleted and retired: the owner's fences; the next pass drops them.
    for who in [deleted, retired] {
        sqlx::query(
            "INSERT INTO principal_bindings (authority, subject_id, principal_id)
             VALUES ('fixture', $1::text, $1) ON CONFLICT DO NOTHING",
        )
        .bind(who)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO account_deletions (account_id, operation_id, accepted_at, principal_id)
         VALUES (gen_random_uuid(), gen_random_uuid(), now(), $1)",
    )
    .bind(deleted)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO social_retirements (principal_id, operation_id) VALUES ($1, gen_random_uuid())",
    )
    .bind(retired)
    .execute(&pool)
    .await
    .unwrap();
    pass_at(&pool, NOW).await;
    assert_converged(&pool, today).await;
    assert_eq!(days_of(&pool, deleted).await, []);
    assert_eq!(days_of(&pool, retired).await, []);
    let without = stored_windows(&pool).await;
    let week = (date!(2026 - 12 - 09), 7);
    assert_eq!(with_them[&week] - without[&week], 2);

    // Replay: an old pass's rows come back; the next pass replaces them.
    for who in [deleted, retired] {
        sqlx::query(
            "INSERT INTO analytics_contributor_days (day, principal_id)
             VALUES ('2026-12-01', $1), ('2026-12-08', $1)",
        )
        .bind(who)
        .execute(&pool)
        .await
        .unwrap();
    }
    pass_at(&pool, NOW).await;
    assert_converged(&pool, today).await;
    assert_eq!(stored_windows(&pool).await, without);
}

/// The Staff read loads aggregates only: with the per-person days locked it still answers. A
/// failing pass records its kind on this source alone and keeps the last numbers.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn the_staff_read_never_touches_the_person_days_and_failures_stay_here(pool: PgPool) {
    load(&pool, SMALL).await;
    pass_at(&pool, NOW).await;
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE analytics_contributor_days IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *blocker)
        .await
        .unwrap();
    let read = contributors::read_contributors(&pool, 2_000).await.unwrap();
    assert_eq!(read.windows.len(), 6);
    assert!(!read.returns.is_empty());
    assert_eq!(read.source.watermark, Some(NOW));

    let failed = contributors::pass(
        &pool,
        Bounds::default(),
        Clock::At(NOW + Duration::minutes(5)),
    )
    .await;
    assert!(matches!(failed, Err(Failure::Lock)), "{failed:?}");
    blocker.rollback().await.unwrap();
    let states: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT source, failure FROM analytics_source_state ORDER BY source")
            .fetch_all(&pool)
            .await
            .unwrap();
    for (source, failure) in states {
        let want = (source == "contributors").then(|| "lock".to_owned());
        assert_eq!(failure, want, "{source}");
    }
    let kept = contributors::read_contributors(&pool, 2_000).await.unwrap();
    assert_eq!(kept.windows, read.windows);
    assert_eq!(kept.source.watermark, Some(NOW));
    pass_at(&pool, NOW + Duration::minutes(10)).await;
}

/// The migration on a database that already holds data: rolled back, the per-person days and the
/// aggregates go and the owner's rows stay; applied again, the next pass rebuilds them.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn the_contributors_migration_rolls_back_and_reapplies_over_populated_data(pool: PgPool) {
    load(&pool, SMALL).await;
    pass_at(&pool, NOW).await;
    let comments: i64 = sqlx::query_scalar("SELECT count(*) FROM comments")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20270102000000_analytics_accounts.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261231000000_analytics_contributors.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let gone: (bool, bool, bool, i64) = sqlx::query_as(
        "SELECT to_regclass('analytics_contributor_days') IS NULL,
                to_regclass('analytics_contributor_windows') IS NULL,
                to_regclass('analytics_contributor_returns') IS NULL,
                (SELECT count(*) FROM analytics_source_state)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(gone, (true, true, true, 2));
    sqlx::raw_sql(include_str!(
        "../../migrations/20261231000000_analytics_contributors.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    assert!(stored_windows(&pool).await.is_empty());
    pass_at(&pool, NOW).await;
    assert_converged(&pool, period::day_of(NOW)).await;
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM comments")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(after, comments);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn only_members_contribute_and_return_under_bot_works(pool: PgPool) {
    load(&pool, SMALL).await;
    let bot = super::analytics_fixture::bot(&pool).await;
    sqlx::query("UPDATE works SET owner_id = $1")
        .bind(bot)
        .execute(&pool)
        .await
        .unwrap();
    pass_at(&pool, NOW).await;
    assert!(days_of(&pool, bot).await.is_empty(), "first publications");

    // Only these comments fall in the new retention period. Include a stray bot
    // comment even though Product denies the operation.
    let member = principal(&pool, "Người nhận xét").await;
    let later = NOW + Duration::days(80);
    let today = period::day_of(later);
    for lag in [31, 8, 2, 1] {
        for who in [member, bot] {
            comment(
                &pool,
                who,
                at(today - Duration::days(lag)),
                "approved",
                false,
            )
            .await;
        }
    }
    pass_at(&pool, later).await;
    assert!(days_of(&pool, bot).await.is_empty());
    assert_eq!(days_of(&pool, member).await.len(), 4);
    let windows = stored_windows(&pool).await;
    assert_eq!(windows[&(today.previous_day().unwrap(), 1)], 1);
    let returns = stored_returns(&pool).await;
    for lag in LAGS {
        assert!(
            returns
                .iter()
                .any(|((_, _, d), &(people, size, returned))| *d == lag
                    && people == 1
                    && size >= 1
                    && returned == 1)
        );
    }
    use vink_app::persistence::analytics::responses;
    let pass = responses::pass(&pool, Bounds::default(), Clock::At(later))
        .await
        .unwrap();
    assert!(matches!(pass, Pass::Done(_)));
    let roots: i64 = sqlx::query_scalar("SELECT roots FROM analytics_comment_days WHERE day = $1")
        .bind(today.previous_day().unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(roots, 1);
}
