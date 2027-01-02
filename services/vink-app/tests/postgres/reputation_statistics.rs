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

    // Only the first recognition (accepted exactly at end) is backed by a live entitlement.
    // Reconcile must repair the other profiles and invalidate the closed rating built from them.
    sqlx::query(
        "INSERT INTO reputation_entitlements(component,actor_id,target_id,work_id,recipient_id,
        effective,terminal,week_state,month_state)
        SELECT component,actor_id,target_id,target_id,recipient_id,true,false,'burned','burned'
        FROM reputation_current_log",
    )
    .execute(&pool)
    .await
    .unwrap();
    let drift = vink_app::persistence::reputation_projection::reconcile(&pool, true)
        .await
        .unwrap();
    assert_eq!(drift.len(), 211);
    assert!(refresh(&pool, false).await.unwrap().unwrap().rebuilt >= 1);
    assert!(board().await.unwrap().is_empty());
}

/// Real worker process, default scheduler and no forced snapshots. Run explicitly on a scratch
/// cluster. Seed the observed read-model cardinalities directly, outside the measured interval.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "observes at least five minutes of real worker time"]
async fn measure_statistics_worker(pool: PgPool) {
    use sqlx::ConnectOptions;
    use vink_app::domain::reputation::formula::{ComponentCount, score_v1};

    let count = 10_000;
    population(&pool, count).await;
    sqlx::query("UPDATE principals SET created_at=now()-interval '60 days'")
        .execute(&pool)
        .await
        .unwrap();
    vink_app::persistence::reputation::set_activation(
        &pool,
        true,
        "synthetic worker qualification",
    )
    .await
    .unwrap();
    let now: OffsetDateTime = sqlx::query_scalar("SELECT now()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let week = period_of(Calendar::Week, now).get();
    let month = period_of(Calendar::Month, now).get();
    let prior = week - 2;
    let score = score_v1(ComponentCount::new(4).unwrap(), ComponentCount::ZERO).get();
    sqlx::query("UPDATE reputation_profiles SET impact=4, score_micros=$1")
        .bind(score)
        .execute(&pool)
        .await
        .unwrap();
    // Each recipient has one older impact and three distinct positive actors this week/month.
    sqlx::query(
        "INSERT INTO reputation_current_log
            (recipient_id,component,actor_id,target_id,delta,accepted_at)
        SELECT lpad(to_hex(r),32,'0')::uuid,'impact',
               lpad(to_hex(1+(r+a-1)%$1),32,'0')::uuid,
               lpad(to_hex(r),32,'0')::uuid,1,$2
          FROM generate_series(1,$1) r CROSS JOIN generate_series(1,3) a",
    )
    .bind(count)
    .bind(now)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO reputation_ledger(calendar,period,component,actor_id,target_id,recipient_id,net)
        SELECT c.calendar,c.period,l.component,l.actor_id,l.target_id,l.recipient_id,1
          FROM reputation_current_log l CROSS JOIN (VALUES ('week',$1::bigint),('month',$2::bigint)) c(calendar,period)")
        .bind(week).bind(month).execute(&pool).await.unwrap();
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1,week_start=$2,month_start=$3")
        .bind(now - time::Duration::weeks(3))
        .bind(prior)
        .bind(month)
        .execute(&pool)
        .await
        .unwrap();
    let marker = Uuid::new_v4();
    let accepted: OffsetDateTime = sqlx::query_scalar(
        "INSERT INTO reputation_events
        (kind,activation_epoch,accepted_at,work_id,work_public) VALUES ('work',1,now(),$1,true)
        RETURNING accepted_at",
    )
    .bind(marker)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Even on a failed assertion, terminate only the worker launched for this test.
    struct Worker(std::process::Child);
    impl Drop for Worker {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut worker = Worker(super::outbox::spawn_worker(
        pool.connect_options().to_url_lossy().as_str(),
        "local",
    ));
    let started = Instant::now();
    let mut applied = false;
    let mut rebuilt = false;
    let rebuild_marker = Uuid::new_v4();
    let mut rebuild_accepted: Option<OffsetDateTime> = None;
    let mut rebuild_lag_ms = None;
    loop {
        assert!(worker.0.try_wait().unwrap().is_none(), "worker exited");
        if !applied {
            let seen: Option<OffsetDateTime> = sqlx::query_scalar(
                "SELECT clock_timestamp() FROM reputation_work_facts WHERE work_id=$1 AND work_public")
                .bind(marker).fetch_optional(&pool).await.unwrap();
            if let Some(at) = seen {
                println!(
                    "marker_accepted={accepted} applied_observed={at} startup_close_lag_upper_ms={}",
                    (at - accepted).whole_milliseconds()
                );
                // The worker runs refresh before consume_batch on startup. Request an exact
                // closed rebuild without invalidating the open snapshots' normal schedule.
                assert_eq!(
                    sqlx::query(
                        "UPDATE reputation_periods SET stale=true
                    WHERE calendar='week' AND period=$1 AND closed_at IS NOT NULL"
                    )
                    .bind(prior)
                    .execute(&pool)
                    .await
                    .unwrap()
                    .rows_affected(),
                    1
                );
                applied = true;
            }
        }
        if applied && !rebuilt && rebuild_accepted.is_none() {
            // Insert from a second connection while the closed-rating rebuild is reading its
            // full population. The observer adds no delay or artificial lock to the worker.
            rebuild_accepted = sqlx::query_scalar("INSERT INTO reputation_events
                (kind,activation_epoch,accepted_at,work_id,work_public)
                SELECT 'work',1,clock_timestamp(),$1,true WHERE EXISTS (
                    SELECT FROM pg_stat_activity WHERE datname=current_database() AND pid<>pg_backend_pid()
                    AND state='active' AND query LIKE '%FROM reputation_profiles p%'
                    AND query LIKE '%LEFT JOIN reputation_current_log%') RETURNING accepted_at")
                .bind(rebuild_marker).fetch_optional(&pool).await.unwrap();
        }
        if let Some(at) = rebuild_accepted
            && rebuild_lag_ms.is_none()
        {
            let observed: Option<OffsetDateTime> = sqlx::query_scalar(
                "SELECT clock_timestamp() FROM reputation_work_facts WHERE work_id=$1 AND work_public",
            ).bind(rebuild_marker).fetch_optional(&pool).await.unwrap();
            rebuild_lag_ms = observed.map(|seen| (seen - at).whole_milliseconds());
        }
        if applied && !rebuilt {
            rebuilt = sqlx::query_scalar(
                "SELECT version>=2 AND NOT stale FROM reputation_periods
                WHERE calendar='week' AND period=$1",
            )
            .bind(prior)
            .fetch_one(&pool)
            .await
            .unwrap();
            if rebuilt {
                println!(
                    "closed_rebuild_observed_ms={}",
                    started.elapsed().as_millis()
                );
            }
        }
        let generations: Vec<(i64,OffsetDateTime,i32,i64)> = sqlx::query_as(
            "SELECT g.generation,g.as_of,g.candidates,count(e.rank) FROM reputation_board_generations g
             JOIN reputation_board_entries e USING(calendar,period,board,generation)
             WHERE g.calendar='week' AND g.period=$1 AND g.board='growth' AND NOT g.closed
             GROUP BY g.calendar,g.period,g.board,g.generation ORDER BY g.generation")
            .bind(week).fetch_all(&pool).await.unwrap();
        if generations.len() >= 2 {
            assert!(applied && rebuilt);
            println!(
                "rebuild_marker_accepted={rebuild_accepted:?} applied_lag_upper_ms={rebuild_lag_ms:?}"
            );
            let (first, second) = (generations[0], generations[1]);
            assert_eq!(
                (first.0, second.0, first.2, second.2, first.3, second.3),
                (1, 2, count, count, 150, 150)
            );
            println!(
                "profiles={count} current_log=30000 ledger=60000 week={week} month={month} generations={generations:?} cadence_ms={}",
                (second.1 - first.1).whole_milliseconds()
            );
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(750),
            "two worker generations not observed"
        );
        tokio::time::sleep(
            if rebuilt && (rebuild_accepted.is_none() || rebuild_lag_ms.is_some()) {
                Duration::from_secs(1)
            } else {
                Duration::from_millis(25)
            },
        )
        .await;
    }
    let _ = std::process::Command::new("kill")
        .args(["-TERM", &worker.0.id().to_string()])
        .status()
        .unwrap();
    assert!(worker.0.wait().unwrap().success());
    let mut logs = String::new();
    std::io::Read::read_to_string(&mut worker.0.stderr.take().unwrap(), &mut logs).unwrap();
    for line in logs
        .lines()
        .filter(|line| line.contains("reputation statistics refreshed"))
    {
        println!("{line}");
    }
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
    let digest = || {
        sqlx::query_scalar::<_,String>(
        "SELECT md5(row_to_json(g)::text || row_to_json(e)::text)
         FROM reputation_board_generations g JOIN reputation_board_entries e USING(calendar, period, board, generation)
         WHERE g.calendar='week' AND g.board='growth' AND g.period=$1 AND g.generation=2").bind(week).fetch_one(&pool)
    };
    let issued = digest().await.unwrap();
    // Exactly three distinct actors qualified. DEL-05 immediately invalidates visibility, then
    // the next generation withholds the recipient without debiting the historical ledger.
    sqlx::query(
        "INSERT INTO account_deletions(account_id,operation_id,accepted_at,principal_id)
                 VALUES(gen_random_uuid(),gen_random_uuid(),now(),$1)",
    )
    .bind(Uuid::from_u128(3))
    .execute(&pool)
    .await
    .unwrap();
    assert!(sqlx::query_scalar::<_,bool>(
        "SELECT g.visibility <> s.visibility FROM reputation_board_generations g CROSS JOIN reputation_statistics_state s
         WHERE g.calendar='week' AND g.board='growth' AND g.period=$1 AND g.generation=2")
        .bind(week).fetch_one(&pool).await.unwrap());
    refresh(&pool, false).await.unwrap();
    assert_eq!(digest().await.unwrap(), issued);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM reputation_board_entries
        WHERE calendar='week' AND period=$1 AND board='growth' AND generation=3"
        )
        .bind(week)
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT sum(net) FROM reputation_ledger WHERE calendar='week' AND period=$1"
        )
        .bind(week)
        .fetch_one(&pool)
        .await
        .unwrap(),
        4
    );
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

#[sqlx::test(migrations = false)]
async fn upgraded_s04_database_starts_at_separate_full_boundaries(pool: PgPool) {
    use vink_app::domain::reputation::calendar::first_full_period;
    use vink_app::persistence::{MIGRATOR, migrate};
    let before = MIGRATOR
        .migrations
        .iter()
        .filter(|m| m.version < REPUTATION_STATISTICS_MIGRATION)
        .cloned()
        .collect();
    vink_store_postgres::migrate(&pool, &sqlx::migrate::Migrator::with_migrations(before))
        .await
        .unwrap();
    population(&pool, 4).await;
    vink_app::persistence::reputation::set_activation(&pool, true, "S04 active before upgrade")
        .await
        .unwrap();
    sqlx::query("UPDATE reputation_readiness SET ready_at=now()-interval '2 months',week_start=0,month_start=0")
        .execute(&pool).await.unwrap();
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [
            REPUTATION_STATISTICS_MIGRATION,
            REPUTATION_COVERAGE_MIGRATION,
            REPUTATION_RECOVERY_MIGRATION,
            REPUTATION_READ_MIGRATION,
            REPUTATION_GROWTH_SCORE_MIGRATION,
            COLLECTIONS_MIGRATION,
            AUTHOR_WORK_DELETION_MIGRATION,
            RECOVERY_FENCE_MIGRATION,
            TAXONOMY_V2_MIGRATION,
            WORK_APPEAL_AUTHOR_REASON_MIGRATION,
            TAXONOMY_SHADOW_MIGRATION,
            PROFILE_AVATAR_MIGRATION,
            PRODUCT_MODERATION_MIGRATION,
            STAFF_AUTHORITY_MIGRATION,
            POST_MODERATION_MIGRATION,
            MODERATION_HISTORY_MIGRATION,
            STAFF_SYSTEM_MIGRATION,
            USER_REPORTS_MIGRATION,
            DRAFT_KEY_UNICODE_MIGRATION,
            ANALYTICS_VIEWS_MIGRATION,
            ANALYTICS_GROUPS_MIGRATION,
            ANALYTICS_RESPONSES_MIGRATION,
            ANALYTICS_CONTRIBUTORS_MIGRATION,
            ANALYTICS_SEARCH_MIGRATION,
            ANALYTICS_ACCOUNTS_MIGRATION,
            DRAFT_LABEL_MIGRATION,
            RECENT_READS_MIGRATION,
            COLLECTIONS_DIRECT_AUDIENCE_MIGRATION,
            WORK_IMAGES_MIGRATION,
            WORKING_DRAFT_IMAGES_MIGRATION,
            WORK_IMAGE_RECLAIM_MIGRATION,
            REVISION_IMAGES_MIGRATION,
            PRINCIPAL_KIND_MIGRATION,
            REPUTATION_MEMBER_RECIPIENTS_MIGRATION,
            WORK_REVIEW_LEVEL_MIGRATION,
            PUBLIC_AUTHOR_ACCOUNT_KIND_MIGRATION,
            WORK_REJECTION_KIND_MIGRATION,
            BOT_SUBMISSION_MIGRATION,
            ANALYTICS_MEMBERS_MIGRATION,
            REPORT_CONTENT_CHANGED_MIGRATION,
            ESCALATED_REPORT_STATUS_MIGRATION,
            SKETCHES_MIGRATION,
        ]
    );
    let from: OffsetDateTime =
        sqlx::query_scalar("SELECT history_from FROM reputation_statistics_coverage")
            .fetch_one(&pool)
            .await
            .unwrap();
    for cal in Calendar::ALL {
        assert!(first_full_period(cal, from) > period_of(cal, from));
    }
    assert_eq!(refresh(&pool, true).await.unwrap().unwrap().snapshots, 0);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM reputation_periods")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM reputation_profiles")
            .fetch_one(&pool)
            .await
            .unwrap(),
        4
    );
    assert!(migrate(&pool).await.unwrap().applied.is_empty());
    let down =
        include_str!("../../migrations-rollback/20261210010000_reputation_coverage.down.sql");
    assert!(
        sqlx::raw_sql(down)
            .execute(&pool)
            .await
            .unwrap_err()
            .to_string()
            .contains("deactivate it first")
    );
    vink_app::persistence::reputation::set_activation(&pool, false, "test controlled rollback")
        .await
        .unwrap();
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20270111000000_reputation_member_recipients.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261213000000_reputation_growth_score.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261212000000_reputation_read.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261211000000_reputation_recovery.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(down).execute(&pool).await.unwrap();
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261210000000_reputation_statistics.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [
            REPUTATION_STATISTICS_MIGRATION,
            REPUTATION_COVERAGE_MIGRATION,
            REPUTATION_RECOVERY_MIGRATION,
            REPUTATION_READ_MIGRATION,
            REPUTATION_GROWTH_SCORE_MIGRATION,
            REPUTATION_MEMBER_RECIPIENTS_MIGRATION,
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn coverage_stops_when_producers_stop_even_after_reactivation(pool: PgPool) {
    use vink_app::persistence::reputation::set_activation;
    population(&pool, 1).await;
    set_activation(&pool, true, "test coverage start")
        .await
        .unwrap();
    let now = OffsetDateTime::now_utc();
    let week = period_of(Calendar::Week, now).get();
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1,week_start=$2,month_start=$3")
        .bind(now - time::Duration::weeks(3))
        .bind(week - 2)
        .bind(period_of(Calendar::Month, now).get())
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(refresh(&pool, false).await.unwrap().unwrap().snapshots, 2);
    set_activation(&pool, false, "test coverage gap")
        .await
        .unwrap();
    set_activation(&pool, true, "test new producer epoch")
        .await
        .unwrap();
    let next = refresh(&pool, true).await.unwrap().unwrap();
    assert_eq!(next.snapshots, 0);
    assert!(next.rebuilt >= 1);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM reputation_board_generations g
        JOIN reputation_statistics_state s USING(visibility) WHERE NOT closed"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn correction_restates_closed_rating_after_actor_retirement(pool: PgPool) {
    use vink_app::persistence::reputation_projection::{
        CorrectionOutcome, CorrectionScope, correct,
    };
    population(&pool, 4).await;
    let now = OffsetDateTime::now_utc();
    let week = period_of(Calendar::Week, now).get();
    let prior = week - 2;
    let end = period_start(Calendar::Week, PeriodIndex::new(prior + 1)).unwrap();
    let actor = Uuid::from_u128(1);
    let recipient = Uuid::from_u128(4);
    let target = Uuid::new_v4();
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1,week_start=$2,month_start=$3")
        .bind(end - time::Duration::weeks(1))
        .bind(prior)
        .bind(period_of(Calendar::Month, now).get())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE reputation_profiles SET impact=0,score_micros=1000000000 WHERE principal_id=$1",
    )
    .bind(recipient)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO reputation_entitlements
        (component,actor_id,target_id,work_id,recipient_id,effective,terminal,week_state,month_state)
        VALUES('impact',$1,$2,$2,$3,false,true,'burned','burned')")
        .bind(actor).bind(target).bind(recipient).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO reputation_current_log (component,actor_id,target_id,recipient_id,delta,accepted_at)
        VALUES('impact',$1,$2,$3,1,$4),('impact',$1,$2,$3,-1,$5)")
        .bind(actor).bind(target).bind(recipient).bind(end-time::Duration::days(1)).bind(end).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO reputation_ledger (component,actor_id,target_id,recipient_id,calendar,period,net)
        VALUES('impact',$1,$2,$3,'week',$4,1)")
        .bind(actor).bind(target).bind(recipient).bind(prior).execute(&pool).await.unwrap();
    let visible = || {
        sqlx::query_scalar::<_,bool>("SELECT EXISTS (SELECT FROM reputation_board_entries e
        JOIN reputation_periods p USING(calendar,period) WHERE calendar='week' AND period=$1 AND e.board='rating'
        AND e.generation=p.version AND e.principal_id=$2 AND e.score=1009539383)")
        .bind(prior).bind(recipient).fetch_one(&pool)
    };
    refresh(&pool, false).await.unwrap();
    assert!(visible().await.unwrap());
    let scope = CorrectionScope::Pair { actor, recipient };
    assert_eq!(
        correct(&pool, "retired", scope, "fixture approved correction", true)
            .await
            .unwrap(),
        CorrectionOutcome::Applied {
            entitlements: 1,
            ledger_rows: 1
        }
    );
    assert_eq!(
        correct(&pool, "retired", scope, "fixture approved correction", true)
            .await
            .unwrap(),
        CorrectionOutcome::AlreadyApplied
    );
    assert!(refresh(&pool, false).await.unwrap().unwrap().rebuilt >= 1);
    assert!(!visible().await.unwrap());
}

#[sqlx::test(migrations = "./migrations")]
async fn equal_growth_from_three_and_four_actors_has_the_same_score_payload(pool: PgPool) {
    population(&pool, 6).await;
    let now = OffsetDateTime::now_utc();
    let week = period_of(Calendar::Week, now).get();
    let month = period_of(Calendar::Month, now).get();
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1, week_start=$2, month_start=$3")
        .bind(now)
        .bind(week)
        .bind(month)
        .execute(&pool)
        .await
        .unwrap();
    vink_app::persistence::reputation::set_activation(&pool, true, "public growth fixture")
        .await
        .unwrap();
    for (recipient, actors) in [(5, [1, 1, 2, 3]), (6, [1, 2, 3, 4])] {
        for actor in actors {
            sqlx::query("INSERT INTO reputation_ledger(calendar,period,component,actor_id,target_id,recipient_id,net)
                VALUES('month',$1,'impact',$2,$3,$4,1)")
                .bind(month).bind(Uuid::from_u128(actor)).bind(Uuid::new_v4()).bind(Uuid::from_u128(recipient))
                .execute(&pool).await.unwrap();
        }
    }
    refresh(&pool, false).await.unwrap();
    let rows:Vec<(Uuid,Value)>=sqlx::query_as("SELECT principal_id,
        to_jsonb(e) - ARRAY['calendar','period','generation','board','rank','principal_id']
        FROM reputation_board_entries e WHERE calendar='month' AND period=$1 AND board='growth' ORDER BY rank")
        .bind(month).fetch_all(&pool).await.unwrap();
    assert_eq!(
        rows,
        vec![
            (
                Uuid::from_u128(5),
                json!({"score":96,"rating_micros":1009539383_i64})
            ),
            (
                Uuid::from_u128(6),
                json!({"score":96,"rating_micros":1009539383_i64})
            )
        ]
    );
    let app = crate::reputation_http::public_router(&pool, true);
    let page = crate::reputation_http::read(
        &app,
        "/api/v1/reputation/boards/growth/month",
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(
        page["entries"],
        json!([
            {"handle":format!("t-{:032x}",5),"pen_name":"Tác giả 5","growth_tenths":96,"score":1010},
            {"handle":format!("t-{:032x}",6),"pen_name":"Tác giả 6","growth_tenths":96,"score":1010}
        ])
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn purge_is_bounded_in_each_calendar_and_preserves_the_last_retained_period(pool: PgPool) {
    let now = OffsetDateTime::now_utc();
    let week = period_of(Calendar::Week, now).get();
    let month = period_of(Calendar::Month, now).get();
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1,week_start=$2,month_start=$3")
        .bind(now - time::Duration::days(500))
        .bind(week - 60)
        .bind(month - 15)
        .execute(&pool)
        .await
        .unwrap();
    let oldest_week = week - 52;
    let oldest_month = month - 12;
    for (cal, oldest) in [("week", oldest_week), ("month", oldest_month)] {
        sqlx::query("INSERT INTO reputation_ledger(calendar,period,component,actor_id,target_id,recipient_id,net)
            SELECT $1,CASE WHEN n=0 THEN $2::bigint ELSE $2-1 END,'impact',gen_random_uuid(),gen_random_uuid(),gen_random_uuid(),1
            FROM generate_series(0,2001) n")
            .bind(cal).bind(oldest).execute(&pool).await.unwrap();
    }
    for remaining in [1i64, 0, 0] {
        refresh(&pool, false).await.unwrap();
        for (cal, oldest) in [("week", oldest_week), ("month", oldest_month)] {
            let counts: (i64, i64) = sqlx::query_as(
                "SELECT count(*) FILTER (WHERE period<$2),
                count(*) FILTER (WHERE period=$2) FROM reputation_ledger WHERE calendar=$1",
            )
            .bind(cal)
            .bind(oldest)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(counts, (remaining, 1));
        }
    }
}
