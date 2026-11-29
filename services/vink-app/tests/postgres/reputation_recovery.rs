use super::*;
use projection::recovery::{Recovery, coverage, recover};
use time::Duration;
use vink_app::domain::reputation::calendar::{Calendar, period_end, period_of};
use vink_app::persistence::reputation_statistics::refresh;

async fn historical_readiness(pool: &PgPool, at: OffsetDateTime) {
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1,week_start=$2,month_start=$3")
        .bind(at)
        .bind(period_of(Calendar::Week, at).get() + 1)
        .bind(period_of(Calendar::Month, at).get() + 1)
        .execute(pool)
        .await
        .unwrap();
}

async fn marker(pool: &PgPool, at: OffsetDateTime, public: bool) {
    sqlx::query(
        "INSERT INTO reputation_events(kind,activation_epoch,accepted_at,work_id,work_public)
        VALUES ('work',1,$1,$2,$3)",
    )
    .bind(at)
    .bind(dev_seed::SAMPLE_WORK)
    .bind(public)
    .execute(pool)
    .await
    .unwrap();
}
async fn community(pool: &PgPool, actor: Uuid, recipient: Uuid, at: OffsetDateTime, order: i64) {
    sqlx::query("INSERT INTO reputation_events(kind,activation_epoch,accepted_at,actor_id,recipient_id,work_id,revision_id,selected,version,accepted_order,work_public)
        VALUES('tham',1,$1,$2,$3,$4,$5,$6,$7,$7,true)")
        .bind(at).bind(actor).bind(recipient).bind(dev_seed::SAMPLE_WORK).bind(R1).bind(order%2==0).bind(order)
        .execute(pool).await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn maturity_at_readability_change_matches_single_step_replay(pool: PgPool) {
    setup(&pool, 2).await;
    let threshold =
        OffsetDateTime::from_unix_timestamp(OffsetDateTime::now_utc().unix_timestamp() - 3600)
            .unwrap();
    sqlx::query("UPDATE principals SET created_at=$1 WHERE id=ANY($2)")
        .bind(threshold - Duration::days(7))
        .bind(vec![reader_id(1), reader_id(2)])
        .execute(&pool)
        .await
        .unwrap();
    ready(&pool).await;
    historical_readiness(&pool, threshold - Duration::days(70)).await;
    sqlx::query("UPDATE reputation_principal_facts SET matured_at=NULL WHERE principal_id=ANY($1)")
        .bind(vec![reader_id(1), reader_id(2)])
        .execute(&pool)
        .await
        .unwrap();
    let recipient = owner(&pool).await;
    for (n, limit) in [(1, 4), (2, 1)] {
        let actor = reader_id(n);
        community(&pool, actor, recipient, threshold - Duration::seconds(1), 2).await;
        marker(&pool, threshold + Duration::seconds(1), false).await;
        marker(&pool, threshold + Duration::seconds(2), true).await;
        community(&pool, actor, recipient, threshold + Duration::seconds(3), 3).await;
        for _ in 0..4 / limit {
            assert_eq!(
                ReputationWorker::pass(&pool, limit).await.unwrap().events,
                limit as usize
            );
        }
        let deltas: Vec<(OffsetDateTime, i16)> = sqlx::query_as(
            "SELECT accepted_at,delta FROM reputation_current_log WHERE actor_id=$1 ORDER BY id",
        )
        .bind(actor)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            deltas,
            vec![
                (threshold, 1),
                (threshold + Duration::seconds(1), -1),
                (threshold + Duration::seconds(2), 1),
                (threshold + Duration::seconds(3), -1)
            ]
        );
        let states:(String,String,bool)=sqlx::query_as("SELECT week_state,month_state,effective FROM reputation_entitlements WHERE actor_id=$1")
            .bind(actor).fetch_one(&pool).await.unwrap();
        assert_eq!(states, ("burned".into(), "burned".into(), false));
    }
    assert!(ledger(&pool).await.is_empty());
}

async fn wait_for_lock(pool: &PgPool, key: i64, waiters: i64) {
    tokio::time::timeout(std::time::Duration::from_secs(4),async {
        loop {
            let n:i64=sqlx::query_scalar("SELECT count(*) FROM pg_locks WHERE locktype='advisory'
                AND database=(SELECT oid FROM pg_database WHERE datname=current_database()) AND objid::bigint=$1 AND NOT granted")
                .bind(key).fetch_one(pool).await.unwrap();
            if n>=waiters {break;}
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }).await.expect("observe actual PostgreSQL waiters");
}

#[sqlx::test(migrations = "./migrations")]
async fn recovery_fences_two_workers_rolls_back_and_preserves_qualified_history(pool: PgPool) {
    let vink = setup(&pool, 6).await;
    for n in 1..=6 {
        age(&pool, reader_id(n)).await;
    }
    ready(&pool).await;
    let now = OffsetDateTime::now_utc();
    historical_readiness(&pool, now - Duration::days(55)).await;
    let recipient = owner(&pool).await;
    sqlx::query("INSERT INTO principal_bindings(authority,subject_id,principal_id) VALUES('fixture','recipient',$1) ON CONFLICT DO NOTHING")
        .bind(recipient).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO author_handle_names(handle,principal_id) VALUES('thu-phuc-hoi',$1)")
        .bind(recipient)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO author_profiles(principal_id,current_handle) VALUES($1,'thu-phuc-hoi')",
    )
    .bind(recipient)
    .execute(&pool)
    .await
    .unwrap();
    // Older witnessed event. The fixture supplies its original accepted clock, while the real
    // source row and order stay in place for the later authoritative recovery.
    set(&vink, reader_id(1), 1, true).await;
    sqlx::query("DELETE FROM reputation_events WHERE actor_id=$1")
        .bind(reader_id(1))
        .execute(&pool)
        .await
        .unwrap();
    let past = now - Duration::days(9);
    sqlx::query("UPDATE principals SET created_at=$1 WHERE id=$2")
        .bind(past - Duration::days(15))
        .bind(reader_id(1))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE reputation_principal_facts SET matured_at=$1 WHERE principal_id=$2")
        .bind(past - Duration::days(8))
        .bind(reader_id(1))
        .execute(&pool)
        .await
        .unwrap();
    community(&pool, reader_id(1), recipient, past, 2).await;
    set(&vink, reader_id(2), 1, true).await;
    set(&vink, reader_id(3), 1, true).await;
    drain(&pool).await;
    let scope = CorrectionScope::Pair {
        actor: reader_id(2),
        recipient,
    };
    projection::correct(&pool, "before", scope, "fixture", true)
        .await
        .unwrap();
    let week = period_of(Calendar::Week, past);
    let end = period_end(Calendar::Week, week).unwrap();
    refresh(&pool, true).await.unwrap();
    let old_board = || {
        sqlx::query_as::<_,(OffsetDateTime,i64)>("SELECT g.as_of,b.score FROM reputation_board_generations g
        JOIN reputation_board_entries b USING(calendar,period,board,generation) WHERE g.calendar='week' AND g.period=$1
        AND g.closed AND g.board='rating' AND b.principal_id=$2 ORDER BY g.generation DESC LIMIT 1")
        .bind(week.get()).bind(recipient).fetch_one(&pool)
    };
    let before = old_board().await.unwrap();
    assert_eq!(before, (end, 1_009_539_383));
    set(&vink, reader_id(4), 1, true).await; // owed before the stop
    reputation::set_activation(&pool, false, "stop")
        .await
        .unwrap();
    // A receipted no-op advances authority order but its unchanged source version proves that
    // the known active credit of reader 1 survives the interruption.
    set(&vink, reader_id(1), 2, true).await;
    set(&vink, reader_id(5), 1, true).await; // no event exists for this new key
    sqlx::query("INSERT INTO principal_bindings(authority,subject_id,principal_id) VALUES('fixture','del-05',$1)")
        .bind(reader_id(3)).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO account_deletions(account_id,operation_id,accepted_at,principal_id)
        VALUES($1,$2,now(),$3)",
    )
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .bind(reader_id(3))
    .execute(&pool)
    .await
    .unwrap();
    activate(&pool).await;
    set(&vink, reader_id(6), 1, true).await; // new epoch; included by the snapshot
    assert!(
        projection::current_readiness(&pool)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        recover(&pool, true).await.unwrap(),
        Recovery::DrainBeforeStop
    );
    assert_eq!(ReputationWorker::pass(&pool, 10).await.unwrap().events, 1);
    assert_eq!(ReputationWorker::pass(&pool, 10).await.unwrap().events, 0);
    assert_eq!(
        projection::correct(&pool, "gap", scope, "fixture", true)
            .await
            .unwrap(),
        CorrectionOutcome::RecoveryRequired
    );
    let before_current = profile(&pool, recipient).await;
    let dry = recover(&pool, false).await.unwrap();
    assert!(matches!(
        dry,
        Recovery::Checkpoint {
            reflected_events: 1,
            current_changes: 3,
            ..
        }
    ));
    assert_eq!(profile(&pool, recipient).await, before_current);
    // Inject an error at the last durable step, after all source/log/queue effects.
    sqlx::raw_sql("CREATE FUNCTION fail_checkpoint() RETURNS trigger LANGUAGE plpgsql AS $f$ BEGIN
        RAISE EXCEPTION 'checkpoint failure injection'; END $f$;
        CREATE TRIGGER fail_checkpoint BEFORE INSERT ON reputation_recoveries FOR EACH ROW EXECUTE FUNCTION fail_checkpoint()")
        .execute(&pool).await.unwrap();
    assert!(recover(&pool, true).await.is_err());
    assert_eq!(profile(&pool, recipient).await, before_current);
    let pending: i64 = sqlx::query_scalar("SELECT count(*) FROM reputation_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(pending, 1);
    assert!(
        projection::current_readiness(&pool)
            .await
            .unwrap()
            .is_none()
    );
    sqlx::raw_sql("DROP TRIGGER fail_checkpoint ON reputation_recoveries;
        CREATE OR REPLACE FUNCTION fail_checkpoint() RETURNS trigger LANGUAGE plpgsql AS $f$ BEGIN
        PERFORM pg_advisory_xact_lock(66502); RETURN NEW; END $f$;
        CREATE TRIGGER wait_checkpoint BEFORE INSERT ON reputation_recoveries FOR EACH ROW EXECUTE FUNCTION fail_checkpoint()")
        .execute(&pool).await.unwrap();
    let peers = sqlx::postgres::PgPoolOptions::new()
        .max_connections(8)
        .connect_with((*pool.connect_options()).clone())
        .await
        .unwrap();
    let mut gate = peers.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(66502)")
        .execute(&mut *gate)
        .await
        .unwrap();
    let p = peers.clone();
    let interrupted = tokio::spawn(async move { recover(&p, true).await });
    wait_for_lock(&pool, 66502, 1).await;
    // Terminate only this SQLx fixture's recovery backend, at the checkpoint trigger after
    // the source reconciliation and queue deletion. The observer uses another connection.
    let terminated: bool = sqlx::query_scalar(
        "SELECT pg_terminate_backend(pid,3000)
        FROM pg_locks WHERE locktype='advisory' AND objid=66502 AND NOT granted
          AND database=(SELECT oid FROM pg_database WHERE datname=current_database())",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(terminated);
    assert!(interrupted.await.unwrap().is_err());
    assert_eq!(profile(&pool, recipient).await, before_current);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM reputation_events")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM reputation_recoveries")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    let p = peers.clone();
    let start = std::time::Instant::now();
    let op = tokio::spawn(async move { recover(&p, true).await });
    wait_for_lock(&pool, 66502, 1).await;
    assert_eq!(profile(&pool, recipient).await, before_current);
    let mut jobs = Vec::new();
    for _ in 0..2 {
        let p = peers.clone();
        jobs.push(tokio::spawn(
            async move { ReputationWorker::pass(&p, 10).await },
        ));
    }
    let p = peers.clone();
    let correction =
        tokio::spawn(async move { projection::correct(&p, "before", scope, "retry", true).await });
    wait_for_lock(&pool, 6_000_646, 3).await;
    gate.rollback().await.unwrap();
    let done = op.await.unwrap().unwrap();
    eprintln!(
        "recovery fixture elapsed with three observed waiters: {:?}; {:?}",
        start.elapsed(),
        done
    );
    assert!(matches!(
        done,
        Recovery::Checkpoint {
            reflected_events: 1,
            current_changes: 3,
            ..
        }
    ));
    for job in jobs {
        assert_eq!(job.await.unwrap().unwrap().events, 0);
    }
    assert_eq!(
        correction.await.unwrap().unwrap(),
        CorrectionOutcome::AlreadyApplied
    );
    assert_eq!(recover(&pool, true).await.unwrap(), Recovery::NoGap);
    assert_eq!(profile(&pool, recipient).await.unwrap().0, 4);
    assert_eq!(
        sqlx::query_as::<_, (String, String)>(
            "SELECT week_state,month_state FROM reputation_entitlements WHERE actor_id=$1"
        )
        .bind(reader_id(6))
        .fetch_one(&pool)
        .await
        .unwrap(),
        ("active".into(), "active".into()),
        "the receipted first ON in the pending epoch remains a witnessed Q41 credit"
    );
    assert_eq!(
        sqlx::query_as::<_, (bool, bool)>(
            "SELECT week_uncertain,month_uncertain FROM reputation_entitlements WHERE actor_id=$1"
        )
        .bind(reader_id(5))
        .fetch_one(&pool)
        .await
        .unwrap(),
        (true, true),
        "an ON with no outbox context cannot prove its lifetime credit"
    );
    let terminal: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM reputation_entitlements WHERE terminal AND actor_id=ANY($1)",
    )
    .bind(vec![reader_id(2), reader_id(3)])
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(terminal, 2);
    assert!(
        projection::reconcile(&pool, false)
            .await
            .unwrap()
            .is_empty()
    );
    refresh(&pool, true).await.unwrap();
    assert_eq!(old_board().await.unwrap(), before);
    let report = coverage(&pool).await.unwrap().unwrap();
    assert!(report.stopped_since.is_none());
    for cal in Calendar::ALL {
        assert!(
            report
                .periods
                .iter()
                .any(|p| p.calendar == cal && p.period == period_of(cal, now) && !p.covered)
        );
    }
    assert!(
        report
            .periods
            .iter()
            .any(|p| p.calendar == Calendar::Week && p.period == week && p.covered)
    );
    let credit: i16 = sqlx::query_scalar(
        "SELECT net FROM reputation_ledger WHERE actor_id=$1 AND calendar='week' AND period=$2",
    )
    .bind(reader_id(1))
    .bind(week.get())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(credit, 1);
    set(&vink, reader_id(1), 3, false).await;
    drain(&pool).await;
    assert_eq!(
        sqlx::query_scalar::<_, i16>(
            "SELECT net FROM reputation_ledger WHERE actor_id=$1 AND calendar='week' AND period=$2"
        )
        .bind(reader_id(1))
        .bind(period_of(Calendar::Week, now).get())
        .fetch_one(&pool)
        .await
        .unwrap(),
        -1
    );
    // A second interruption deletes the recipient. No historical board, ledger or current row
    // may survive the recovery, and the earlier correction still has its original key.
    reputation::set_activation(&pool, false, "second gap")
        .await
        .unwrap();
    sqlx::query("INSERT INTO account_deletions(account_id,operation_id,accepted_at,principal_id) VALUES($1,$2,now(),$3)")
        .bind(Uuid::now_v7()).bind(Uuid::now_v7()).bind(recipient).execute(&pool).await.unwrap();
    activate(&pool).await;
    assert!(matches!(
        recover(&pool, true).await.unwrap(),
        Recovery::Checkpoint { epoch: 3, .. }
    ));
    assert!(profile(&pool, recipient).await.is_none());
    assert!(ledger(&pool).await.is_empty());
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM reputation_board_entries WHERE principal_id=$1"
        )
        .bind(recipient)
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
    assert_eq!(
        projection::correct(&pool, "before", scope, "retry", true)
            .await
            .unwrap(),
        CorrectionOutcome::AlreadyApplied
    );
    peers.close().await;
}

#[sqlx::test(migrations = "./migrations")]
async fn late_lower_sequence_commit_survives_checkpoint_and_replay(pool: PgPool) {
    let vink = setup(&pool, 2).await;
    for n in 1..=2 {
        age(&pool, reader_id(n)).await;
    }
    ready(&pool).await;
    historical_readiness(&pool, OffsetDateTime::now_utc() - Duration::days(80)).await;
    reputation::set_activation(&pool, false, "pause")
        .await
        .unwrap();
    activate(&pool).await;
    let recipient = owner(&pool).await;
    // Leave one authoritative source transaction uncommitted, including its already allocated
    // event id. The second real endorsement commits at a higher id, visible to the snapshot.
    let mut writer = pool.begin().await.unwrap();
    let epoch: i64 = sqlx::query_scalar("SELECT reputation_producing_epoch()")
        .fetch_one(&mut *writer)
        .await
        .unwrap();
    sqlx::query("INSERT INTO work_endorsements(work_id,revision_id,actor_id,selected,version,accepted_order)
        VALUES($1,$2,$3,true,2,2)").bind(dev_seed::SAMPLE_WORK).bind(R1).bind(reader_id(1))
        .execute(&mut *writer).await.unwrap();
    let (low, accepted): (i64, OffsetDateTime) = sqlx::query_as(
        "INSERT INTO reputation_events(kind,activation_epoch,accepted_at,
        actor_id,recipient_id,work_id,revision_id,selected,version,accepted_order,work_public)
        VALUES('tham',$1,now(),$2,$3,$4,$5,true,2,2,true) RETURNING id,accepted_at",
    )
    .bind(epoch)
    .bind(reader_id(1))
    .bind(recipient)
    .bind(dev_seed::SAMPLE_WORK)
    .bind(R1)
    .fetch_one(&mut *writer)
    .await
    .unwrap();
    set(&vink, reader_id(2), 1, true).await;
    let high: i64 = sqlx::query_scalar("SELECT id FROM reputation_events WHERE actor_id=$1")
        .bind(reader_id(2))
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(low < high);
    let Recovery::Checkpoint {
        as_of,
        reflected_events: 1,
        ..
    } = recover(&pool, true).await.unwrap()
    else {
        panic!("expected checkpoint")
    };
    assert!(accepted < as_of);
    assert_eq!(profile(&pool, recipient).await.unwrap().0, 1);
    writer.commit().await.unwrap();
    assert_eq!(ReputationWorker::pass(&pool, 1).await.unwrap().events, 1);
    assert_eq!(profile(&pool, recipient).await.unwrap().0, 2);
    assert_eq!(
        sqlx::query_scalar::<_, OffsetDateTime>(
            "SELECT accepted_at FROM reputation_current_log WHERE actor_id=$1"
        )
        .bind(reader_id(1))
        .fetch_one(&pool)
        .await
        .unwrap(),
        accepted
    );
    let previous = ledger(&pool).await;
    let gaps_before: i64 = sqlx::query_scalar("SELECT count(*) FROM reputation_period_gaps")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(gaps_before >= 2);
    community(
        &pool,
        reader_id(1),
        recipient,
        accepted - Duration::days(32),
        2,
    )
    .await;
    drain(&pool).await;
    assert_eq!(ledger(&pool).await, previous);
    let gaps: i64 = sqlx::query_scalar("SELECT count(*) FROM reputation_period_gaps")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        gaps, gaps_before,
        "replayed anchor did not widen either calendar"
    );
    assert_eq!(recover(&pool, true).await.unwrap(), Recovery::NoGap);
}

#[sqlx::test(migrations = "./migrations")]
async fn stopped_writer_with_old_clock_extends_coverage_and_rolls_back(pool: PgPool) {
    setup(&pool, 1).await;
    ready(&pool).await;
    let mut old = pool.begin().await.unwrap();
    let early: OffsetDateTime = sqlx::query_scalar("SELECT now()")
        .fetch_one(&mut *old)
        .await
        .unwrap();
    reputation::set_activation(&pool, false, "stop after writer started")
        .await
        .unwrap();
    let cut = || {
        sqlx::query_scalar::<_, OffsetDateTime>(
            "SELECT history_until FROM reputation_statistics_state",
        )
        .fetch_one(&pool)
    };
    let audit_cut = cut().await.unwrap();
    assert!(early < audit_cut);
    let stopped: Option<i64> = sqlx::query_scalar("SELECT reputation_producing_epoch()")
        .fetch_one(&mut *old)
        .await
        .unwrap();
    assert_eq!(stopped, None);
    assert_eq!(
        sqlx::query_scalar::<_, OffsetDateTime>(
            "SELECT history_until FROM reputation_statistics_state"
        )
        .fetch_one(&mut *old)
        .await
        .unwrap(),
        early
    );
    old.rollback().await.unwrap();
    assert_eq!(cut().await.unwrap(), audit_cut);
}

#[sqlx::test(migrations = "./migrations")]
async fn unreadable_marker_waits_for_bounded_maturity_prefix(pool: PgPool) {
    setup(&pool, 0).await;
    ready(&pool).await;
    let threshold =
        OffsetDateTime::from_unix_timestamp(OffsetDateTime::now_utc().unix_timestamp() - 60)
            .unwrap();
    historical_readiness(&pool, threshold - Duration::days(70)).await;
    let recipient = owner(&pool).await;
    sqlx::query(
        "INSERT INTO principals(id,display_name,created_at) SELECT lpad(to_hex(n),32,'0')::uuid,
        'Bạn '||n,$1::timestamptz-interval '168 hours' FROM generate_series(1,101) n",
    )
    .bind(threshold)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO reputation_anchors(actor_id,work_id,revision_id,selected,accepted_order)
        SELECT lpad(to_hex(n),32,'0')::uuid,$1,$2,true,2 FROM generate_series(1,101) n",
    )
    .bind(dev_seed::SAMPLE_WORK)
    .bind(R1)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO reputation_entitlements(component,actor_id,target_id,work_id,recipient_id,effective,terminal,week_state,month_state)
        SELECT 'impact',actor_id,work_id,work_id,$1,false,false,'unseen','unseen' FROM reputation_anchors")
        .bind(recipient).execute(&pool).await.unwrap();
    marker(&pool, threshold - Duration::seconds(1), true).await;
    marker(&pool, threshold + Duration::seconds(1), false).await;
    let first = ReputationWorker::pass(&pool, 200).await.unwrap();
    assert_eq!((first.events, first.matured), (1, 100));
    assert_eq!(profile(&pool, recipient).await.unwrap().0, 100);
    assert_eq!(refresh(&pool, true).await.unwrap().unwrap().snapshots, 0);
    let second = ReputationWorker::pass(&pool, 200).await.unwrap();
    assert_eq!((second.events, second.matured), (1, 1));
    assert_eq!(profile(&pool, recipient).await.unwrap().0, 0);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM reputation_current_log WHERE accepted_at=$1 AND delta=1"
        )
        .bind(threshold)
        .fetch_one(&pool)
        .await
        .unwrap(),
        101
    );
    assert!(ledger(&pool).await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn held_on_committed_after_maturity_sweep_never_mints_growth(pool: PgPool) {
    setup(&pool, 1).await;
    let actor = reader_id(1);
    let threshold =
        OffsetDateTime::from_unix_timestamp(OffsetDateTime::now_utc().unix_timestamp() - 3600)
            .unwrap();
    sqlx::query("UPDATE principals SET created_at=$1 WHERE id=$2")
        .bind(threshold - Duration::days(7))
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    ready(&pool).await;
    historical_readiness(&pool, threshold - Duration::days(80)).await;
    let recipient = owner(&pool).await;
    community(&pool, actor, recipient, threshold - Duration::seconds(1), 2).await;
    drain(&pool).await;
    assert_eq!(profile(&pool, recipient).await.unwrap().0, 1);
    assert_eq!(
        sqlx::query_scalar::<_, OffsetDateTime>("SELECT accepted_at FROM reputation_current_log")
            .fetch_one(&pool)
            .await
            .unwrap(),
        threshold
    );
    assert!(ledger(&pool).await.is_empty());
    // A readability marker whose clock also predates the applied threshold cancels the
    // speculative current addition at the threshold rather than moving it into an earlier period.
    marker(&pool, threshold - Duration::seconds(1), false).await;
    drain(&pool).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM reputation_current_log WHERE accepted_at < $1"
        )
        .bind(threshold)
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
    community(&pool, actor, recipient, threshold + Duration::seconds(1), 3).await;
    drain(&pool).await;
    assert_eq!(profile(&pool, recipient).await.unwrap().0, 0);
    assert!(ledger(&pool).await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn later_covered_period_only_withholds_calendar_with_ambiguous_credit(pool: PgPool) {
    let vink = setup(&pool, 1).await;
    let actor = reader_id(1);
    age(&pool, actor).await;
    set(&vink, actor, 1, true).await;
    ready(&pool).await;
    let now = OffsetDateTime::now_utc();
    historical_readiness(&pool, now - Duration::days(80)).await;
    // Restored prior checkpoint fixture: week credit has a witnessed ON, month credit has
    // an unobserved transition. A later quiet period has complete net until a debit is owed.
    sqlx::query("UPDATE reputation_entitlements SET week_state='active',month_state='burned',month_uncertain=true WHERE actor_id=$1")
        .bind(actor).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO reputation_recoveries(epoch,missing_from,recovered_at,reflected_events)
        VALUES(1,$1::timestamptz-interval '1 hour',$1,0)",
    )
    .bind(now - Duration::days(40))
    .execute(&pool)
    .await
    .unwrap();
    let current = |c: Calendar| period_of(c, now);
    let initial = coverage(&pool).await.unwrap().unwrap();
    assert!(
        initial
            .periods
            .iter()
            .filter(|p| p.period == current(p.calendar))
            .all(|p| p.covered)
    );
    use crate::reputation_http::{authors, project, public_router, read};
    authors(&pool, 3).await;
    project(&pool, 3).await;
    refresh(&pool, true).await.unwrap();
    let app = public_router(&pool, true);
    let month = "/api/v1/reputation/boards/rating/month?limit=1";
    let week = "/api/v1/reputation/boards/rating/week?limit=1";
    let before = read(&app, month, None, StatusCode::OK).await;
    let cursor = before["next_cursor"].as_str().unwrap();
    let resumed = format!("{month}&cursor={cursor}");
    let week_before = read(&app, week, None, StatusCode::OK).await;
    set(&vink, actor, 2, false).await;
    drain(&pool).await;
    let retained: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM reputation_board_generations
        WHERE board='rating' AND calendar='month' AND period=$1 AND generation=$2)",
    )
    .bind(current(Calendar::Month).get())
    .bind(before["generation"].as_i64().unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(retained);
    for path in [month, resumed.as_str()] {
        assert_eq!(
            read(&app, path, None, StatusCode::CONFLICT).await,
            json!({"state":"incomplete"})
        );
    }
    refresh(&pool, true).await.unwrap();
    let week_after = read(&app, week, None, StatusCode::OK).await;
    assert!(week_after["generation"].as_i64() > week_before["generation"].as_i64());
    assert_eq!(
        read(&app, month, None, StatusCode::CONFLICT).await,
        json!({"state":"incomplete"})
    );
    assert_eq!(
        ledger(&pool).await,
        vec![("week".into(), current(Calendar::Week).get(), -1)]
    );
    let after = coverage(&pool).await.unwrap().unwrap();
    for cal in Calendar::ALL {
        let p = after
            .periods
            .iter()
            .find(|p| p.calendar == cal && p.period == current(cal))
            .unwrap();
        assert_eq!(p.covered, cal == Calendar::Week);
    }
}
