//! Real PostgreSQL rebuilds from outside the reserve and respects the half-open boundary.
use super::*;
use time::OffsetDateTime;
use vink_app::domain::reputation::calendar::{Calendar, PeriodIndex, period_of, period_start};
use vink_app::persistence::reputation_statistics::refresh;

async fn population(pool: &PgPool, count: i32) {
    sqlx::query(
        "INSERT INTO principals (id, display_name)
        SELECT lpad(to_hex(n),32,'0')::uuid, 'Tác giả ' || n FROM generate_series(1,$1) n",
    )
    .bind(count)
    .execute(pool)
    .await
    .unwrap();
    sqlx::raw_sql(
        "INSERT INTO principal_bindings(authority,subject_id,principal_id)
           SELECT 'fixture',id::text,id FROM principals;
         INSERT INTO author_handle_names(handle,principal_id)
           SELECT 't-' || replace(id::text,'-',''),id FROM principals;
         INSERT INTO author_profiles(principal_id,current_handle)
           SELECT principal_id,handle FROM author_handle_names;
         INSERT INTO reputation_profiles(principal_id,impact,contribution,score_micros,formula_version)
           SELECT id,1,0,1009539383,1 FROM principals;",
    ).execute(pool).await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn full_population_rebuild_and_immutable_snapshots(pool: PgPool) {
    population(&pool, 212).await;
    let now: OffsetDateTime = sqlx::query_scalar("SELECT now()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let week = period_of(Calendar::Week, now).get();
    let month = period_of(Calendar::Month, now).get();
    // Two weeks ago always satisfies closing grace, including on Monday morning.
    let prior = week - 2;
    let end = period_start(Calendar::Week, PeriodIndex::new(prior + 1)).unwrap();
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1, week_start=$2, month_start=$3")
        .bind(end - time::Duration::weeks(1))
        .bind(prior)
        .bind(month)
        .execute(&pool)
        .await
        .unwrap();
    let first = Uuid::from_u128(1);
    // One recognition accepted exactly at end must be excluded from that closed period.
    sqlx::query("INSERT INTO reputation_current_log(recipient_id,component,actor_id,target_id,delta,accepted_at)
                 VALUES ($1,'impact',$2,$2,1,$3)")
        .bind(first).bind(Uuid::new_v4()).bind(end).execute(&pool).await.unwrap();
    let report = refresh(&pool, false).await.unwrap().unwrap();
    assert!(report.closed >= 1);
    assert_eq!(report.snapshots, 2);
    assert_eq!(refresh(&pool, false).await.unwrap().unwrap().snapshots, 0);
    let board = || {
        sqlx::query_scalar::<_, Uuid>(
            "SELECT principal_id FROM reputation_board_entries WHERE calendar='week' AND
         period=$1 AND board='rating' AND generation=(SELECT version FROM reputation_periods
         WHERE calendar='week' AND period=$1) ORDER BY rank",
        )
        .bind(prior)
        .fetch_all(&pool)
    };
    let old = board().await.unwrap();
    assert_eq!(old.len(), 150);
    assert_eq!(old[0], Uuid::from_u128(2));
    sqlx::query(
        "INSERT INTO principal_suspensions(id,principal_id,reason)
        SELECT gen_random_uuid(),id,'fixture' FROM principals WHERE id <= $1",
    )
    .bind(Uuid::from_u128(60))
    .execute(&pool)
    .await
    .unwrap();
    assert!(refresh(&pool, false).await.unwrap().unwrap().rebuilt >= 1);
    let rebuilt = board().await.unwrap();
    assert_eq!(rebuilt.len(), 150);
    assert_eq!(rebuilt[99], Uuid::from_u128(160));
    sqlx::query("UPDATE principal_suspensions SET lifted_at=now() WHERE principal_id=$1")
        .bind(Uuid::from_u128(2))
        .execute(&pool)
        .await
        .unwrap();
    assert!(refresh(&pool, false).await.unwrap().unwrap().rebuilt >= 1);
    assert_eq!(board().await.unwrap()[0], Uuid::from_u128(2));
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "explicit synthetic statistics benchmark"]
async fn measure_statistics_refresh(pool: PgPool) {
    let count: i32 = std::env::var("VINK_REPUTATION_BENCH_SIZE")
        .unwrap_or_else(|_| "10000".into())
        .parse()
        .unwrap();
    population(&pool, count).await;
    let now = OffsetDateTime::now_utc();
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1, week_start=$2, month_start=$3")
        .bind(now - time::Duration::weeks(3))
        .bind(period_of(Calendar::Week, now).get() - 2)
        .bind(period_of(Calendar::Month, now).get())
        .execute(&pool)
        .await
        .unwrap();
    let start = Instant::now();
    let initial = refresh(&pool, false).await.unwrap().unwrap();
    let initial_ms = start.elapsed().as_millis();
    let start = Instant::now();
    let open = refresh(&pool, true).await.unwrap().unwrap();
    println!(
        "recipients={count} closed={} initial_open={} initial_ms={initial_ms} open={} open_ms={}",
        initial.closed,
        initial.snapshots,
        open.snapshots,
        start.elapsed().as_millis()
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn growth_actor_gate_generation_and_expiry(pool: PgPool) {
    population(&pool, 4).await;
    let now = OffsetDateTime::now_utc();
    let week = period_of(Calendar::Week, now).get();
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1, week_start=$2, month_start=$3")
        .bind(now)
        .bind(week)
        .bind(period_of(Calendar::Month, now).get())
        .execute(&pool)
        .await
        .unwrap();
    let recipient = Uuid::from_u128(4);
    let add = |period, actor| {
        sqlx::query(
            "INSERT INTO reputation_ledger
        (calendar,period,component,actor_id,target_id,recipient_id,net)
        VALUES ('week',$1,'impact',$2,$3,$4,1)",
        )
        .bind(period)
        .bind(Uuid::from_u128(actor))
        .bind(Uuid::new_v4())
        .bind(recipient)
    };
    for (p, a) in [(week - 53, 1), (week, 1), (week, 1), (week, 2)] {
        add(p, a).execute(&pool).await.unwrap();
    }
    refresh(&pool, false).await.unwrap();
    add(week, 3).execute(&pool).await.unwrap();
    refresh(&pool, true).await.unwrap();
    let entries: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT generation,score FROM reputation_board_entries
        WHERE calendar='week' AND board='growth' ORDER BY generation",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(entries, vec![(2, 96)]);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM reputation_ledger WHERE period=$1")
            .bind(week - 53)
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        refresh(&pool, false).await.unwrap().unwrap().purged_periods,
        0
    );
}
