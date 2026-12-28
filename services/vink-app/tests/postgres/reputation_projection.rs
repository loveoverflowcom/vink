//! Điểm Vink projection (#646) on real PostgreSQL: backfill from a consistent snapshot, the
//! consumer applying community events and markers through the pure decision, maturity, DEL-05,
//! correction and reconcile. Principal age is moved with SQL (`created_at`) instead of waiting
//! seven days; publication pointer changes are SQL fixtures, as in the LVE tests.

use time::OffsetDateTime;
use vink_app::application::endorsement::{
    EndorsementOutcomeView, EndorsementResult, SetWorkEndorsement,
};
use vink_app::persistence::reputation;
use vink_app::persistence::reputation_projection::{
    self as projection, BackfillRefusal, CorrectionOutcome, CorrectionScope,
};
use vink_worker::reputation_worker::ReputationWorker;

use super::*;

const R1: Uuid = dev_seed::SAMPLE_REVISION;

fn reader_id(n: u128) -> Uuid {
    Uuid::from_u128(0x7777_7777_7777_4777_8777_0000_0000_2000 + n)
}

async fn setup(pool: &PgPool, readers: u128) -> Vink<PgStore> {
    let vink = seeded(pool).await;
    for n in 1..=readers {
        sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, $2)")
            .bind(reader_id(n))
            .bind(format!("Bạn đọc {n} (dữ liệu kiểm thử #646)"))
            .execute(pool)
            .await
            .unwrap();
    }
    vink
}

/// Ages a principal past the 7 × 24h threshold (Q30).
async fn age(pool: &PgPool, id: Uuid) {
    sqlx::query("UPDATE principals SET created_at = now() - interval '8 days' WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
}

async fn activate(pool: &PgPool) {
    reputation::set_activation(pool, true, "kiểm thử #646: bật Điểm Vink")
        .await
        .unwrap();
}

async fn ready(pool: &PgPool) {
    activate(pool).await;
    let report = projection::backfill(pool, true).await.unwrap().unwrap();
    assert!(report.applied);
}

async fn drain(pool: &PgPool) {
    loop {
        let report = ReputationWorker::pass(pool, 50).await.unwrap();
        assert!(report.ready);
        if report.events == 0 && report.matured == 0 {
            break;
        }
    }
}

fn tham_command(key: &str, expected: i64, endorsed: bool) -> SetWorkEndorsement {
    SetWorkEndorsement {
        work_id: sample_work(),
        revision: R1.to_string(),
        command_key: key.into(),
        expected_order: expected,
        endorsed,
    }
}

async fn set(vink: &Vink<PgStore>, actor: Uuid, expected: i64, endorsed: bool) {
    match vink
        .set_work_endorsement(
            principal(actor),
            tham_command(&Uuid::now_v7().to_string(), expected, endorsed),
        )
        .await
    {
        Ok(EndorsementOutcomeView {
            result: EndorsementResult::Accepted(_),
            ..
        }) => {}
        other => panic!("expected an accepted command, got {other:?}"),
    }
}

async fn owner(pool: &PgPool) -> Uuid {
    sqlx::query_scalar("SELECT owner_id FROM works WHERE id = $1")
        .bind(dev_seed::SAMPLE_WORK)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn profile(pool: &PgPool, id: Uuid) -> Option<(i64, i64, i64)> {
    sqlx::query_as(
        "SELECT impact, contribution, score_micros FROM reputation_profiles WHERE principal_id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .unwrap()
}

async fn ledger(pool: &PgPool) -> Vec<(String, i64, i16)> {
    sqlx::query_as(
        "SELECT calendar, period, net FROM reputation_ledger WHERE net <> 0
          ORDER BY calendar, period",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn backfill_needs_active_producers_and_reflects_current_facts(pool: PgPool) {
    let vink = setup(&pool, 2).await;
    age(&pool, reader_id(1)).await;
    // Endorsements made before activation: reflected by the backfill, never as growth.
    set(&vink, reader_id(1), 1, true).await;
    set(&vink, reader_id(2), 1, true).await;
    assert_eq!(
        projection::backfill(&pool, true).await.unwrap(),
        Err(BackfillRefusal::NotActive)
    );
    activate(&pool).await;
    let dry = projection::backfill(&pool, false).await.unwrap().unwrap();
    assert!(!dry.applied);
    assert!(
        projection::current_readiness(&pool)
            .await
            .unwrap()
            .is_none(),
        "dry-run rolled back"
    );
    let report = projection::backfill(&pool, true).await.unwrap().unwrap();
    assert_eq!(
        (report.entitlements, report.effective, report.profiles),
        (2, 1, 1)
    );
    let owner = owner(&pool).await;
    // One mature actor counts; the immature one is held.
    assert_eq!(profile(&pool, owner).await, Some((1, 0, 1_009_539_383)));
    assert!(
        ledger(&pool).await.is_empty(),
        "no history before activation"
    );
    assert_eq!(
        projection::backfill(&pool, true).await.unwrap(),
        Err(BackfillRefusal::AlreadyReady)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn consumer_applies_community_changes_and_neutral_lifecycle(pool: PgPool) {
    let vink = setup(&pool, 1).await;
    age(&pool, reader_id(1)).await;
    ready(&pool).await;
    let owner = owner(&pool).await;
    // PostgreSQL's tuple version detects an UPDATE even when the visible facts are identical.
    let facts_version = || {
        sqlx::query_scalar::<_, String>(
            "SELECT xmin::text FROM reputation_work_facts WHERE work_id=$1",
        )
        .bind(dev_seed::SAMPLE_WORK)
        .fetch_one(&pool)
    };
    let before = facts_version().await.unwrap();
    set(&vink, reader_id(1), 1, true).await;
    // Keep the exact accepted payload for a delayed retry after the public work is withdrawn.
    sqlx::query("CREATE TABLE saved_event AS SELECT * FROM reputation_events WHERE kind='tham'")
        .execute(&pool)
        .await
        .unwrap();
    drain(&pool).await;
    assert_eq!(profile(&pool, owner).await.map(|p| p.0), Some(1));
    assert_eq!(
        facts_version().await.unwrap(),
        before,
        "unchanged facts keep their tuple"
    );
    // Withdrawal: neutral, current only.
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(dev_seed::SAMPLE_WORK)
        .execute(&pool)
        .await
        .unwrap();
    drain(&pool).await;
    assert_eq!(profile(&pool, owner).await.map(|p| p.0), Some(0));
    sqlx::query("INSERT INTO reputation_events(kind,activation_epoch,accepted_at,actor_id,
        recipient_id,work_id,revision_id,selected,version,accepted_order,work_public,hidden_revision_id)
        SELECT kind,activation_epoch,accepted_at,actor_id,recipient_id,work_id,revision_id,
        selected,version,accepted_order,work_public,hidden_revision_id FROM saved_event")
        .execute(&pool).await.unwrap();
    drain(&pool).await;
    assert!(
        !sqlx::query_scalar::<_, bool>(
            "SELECT work_public FROM reputation_work_facts WHERE work_id=$1"
        )
        .bind(dev_seed::SAMPLE_WORK)
        .fetch_one(&pool)
        .await
        .unwrap()
    );
    let parked = ledger(&pool).await;
    // OFF while parked: retire without a debit.
    set(&vink, reader_id(1), 2, false).await;
    drain(&pool).await;
    assert_eq!(
        ledger(&pool).await,
        parked,
        "neutral events never move the ledger"
    );
    let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM reputation_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        remaining, 0,
        "applied events are deleted in the same transaction"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn maturity_makes_held_interactions_current_only(pool: PgPool) {
    let vink = setup(&pool, 1).await;
    ready(&pool).await;
    let owner = owner(&pool).await;
    set(&vink, reader_id(1), 1, true).await;
    drain(&pool).await;
    assert_eq!(
        profile(&pool, owner).await.map(|p| p.0).unwrap_or(0),
        0,
        "held"
    );
    age(&pool, reader_id(1)).await;
    drain(&pool).await;
    assert_eq!(profile(&pool, owner).await.map(|p| p.0), Some(1), "matured");
    let states: (String, String) = sqlx::query_as(
        "SELECT week_state, month_state FROM reputation_entitlements WHERE actor_id = $1",
    )
    .bind(reader_id(1))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        ["unstarted", "burned"].contains(&states.0.as_str()),
        "held maturity never becomes growth: {states:?}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn deleted_actor_retires_without_debit_and_deleted_recipient_is_purged(pool: PgPool) {
    let vink = setup(&pool, 1).await;
    age(&pool, reader_id(1)).await;
    ready(&pool).await;
    let owner = owner(&pool).await;
    set(&vink, reader_id(1), 1, true).await;
    drain(&pool).await;
    let before = ledger(&pool).await;
    // The marker the account_deletions trigger writes (labelled fixture).
    let marker = "INSERT INTO reputation_events
                         (kind, activation_epoch, accepted_at, principal_id, principal_suspended,
                          principal_deleted)
                  VALUES ('principal', 1, now(), $1, false, true)";
    sqlx::query(marker)
        .bind(reader_id(1))
        .execute(&pool)
        .await
        .unwrap();
    drain(&pool).await;
    assert_eq!(profile(&pool, owner).await.map(|p| p.0), Some(0));
    assert_eq!(ledger(&pool).await, before, "DEL-05 never debits growth");
    sqlx::query(marker)
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    drain(&pool).await;
    assert_eq!(profile(&pool, owner).await, None, "recipient purge");
    let rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM reputation_ledger WHERE recipient_id = $1")
            .bind(owner)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rows, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn correction_is_audited_idempotent_and_leaves_source_counts(pool: PgPool) {
    let vink = setup(&pool, 1).await;
    age(&pool, reader_id(1)).await;
    ready(&pool).await;
    let owner = owner(&pool).await;
    set(&vink, reader_id(1), 1, true).await;
    drain(&pool).await;
    let scope = CorrectionScope::Pair {
        actor: reader_id(1),
        recipient: owner,
    };
    let note = "ops: bằng chứng vòng Thấm qua lại đã xác minh";
    let planned = projection::correct(&pool, "case-646", scope, note, false)
        .await
        .unwrap();
    assert!(matches!(
        planned,
        CorrectionOutcome::Planned {
            entitlements: 1,
            ..
        }
    ));
    assert_eq!(
        profile(&pool, owner).await.map(|p| p.0),
        Some(1),
        "dry-run writes nothing"
    );
    let applied = projection::correct(&pool, "case-646", scope, note, true)
        .await
        .unwrap();
    assert!(matches!(
        applied,
        CorrectionOutcome::Applied {
            entitlements: 1,
            ..
        }
    ));
    assert_eq!(profile(&pool, owner).await.map(|p| p.0), Some(0));
    assert_eq!(
        projection::correct(&pool, "case-646", scope, note, true)
            .await
            .unwrap(),
        CorrectionOutcome::AlreadyApplied
    );
    let other = CorrectionScope::Entitlement {
        component: vink_app::domain::reputation::entitlement::Component::Impact,
        actor: reader_id(1),
        target: dev_seed::SAMPLE_WORK,
    };
    assert_eq!(
        projection::correct(&pool, "case-646", other, note, true)
            .await
            .unwrap(),
        CorrectionOutcome::KeyReused
    );
    let source: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM work_endorsements WHERE work_id = $1 AND selected",
    )
    .bind(dev_seed::SAMPLE_WORK)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(source, 1, "the public Thấm count is unchanged");
    assert!(ledger(&pool).await.is_empty(), "history restated");
    let audit: i64 = sqlx::query_scalar("SELECT count(*) FROM reputation_corrections")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(audit, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn reconcile_reports_and_fixes_drift(pool: PgPool) {
    let vink = setup(&pool, 1).await;
    age(&pool, reader_id(1)).await;
    ready(&pool).await;
    let owner = owner(&pool).await;
    set(&vink, reader_id(1), 1, true).await;
    drain(&pool).await;
    assert!(
        projection::reconcile(&pool, false)
            .await
            .unwrap()
            .is_empty()
    );
    sqlx::query("UPDATE reputation_profiles SET impact = 5 WHERE principal_id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    let drift = projection::reconcile(&pool, false).await.unwrap();
    assert_eq!(drift.len(), 1);
    assert_eq!(drift[0].expected.0, 1);
    projection::reconcile(&pool, true).await.unwrap();
    assert!(
        projection::reconcile(&pool, false)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn accepted_time_replay_preserves_independent_week_and_month_credit(pool: PgPool) {
    use vink_app::domain::reputation::calendar::{
        Calendar, PeriodIndex, first_full_period, period_of, period_start,
    };
    let _app = setup(&pool, 1).await;
    let actor = reader_id(1);
    // Four successive Mondays all in the same calendar month in Vietnam.
    let now = sqlx::query_scalar("SELECT now()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let previous_month = PeriodIndex::new(period_of(Calendar::Month, now).get() - 1);
    let month_start = period_start(Calendar::Month, previous_month).unwrap();
    let first = period_start(
        Calendar::Week,
        first_full_period(Calendar::Week, month_start),
    )
    .unwrap();
    sqlx::query("UPDATE principals SET created_at=$1 WHERE id=$2")
        .bind(first - time::Duration::days(14))
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    ready(&pool).await;
    let week = period_of(Calendar::Week, first).get();
    let month = period_of(Calendar::Month, first).get();
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1,week_start=$2,month_start=$3")
        .bind(first - time::Duration::days(1))
        .bind(week)
        .bind(month)
        .execute(&pool)
        .await
        .unwrap();
    let recipient = owner(&pool).await;
    for offset in 0..4i64 {
        let version = offset + 2;
        let insert = || {
            sqlx::query("INSERT INTO reputation_events
            (kind,activation_epoch,accepted_at,actor_id,recipient_id,work_id,revision_id,selected,version,accepted_order,work_public)
            VALUES ('tham',1,$1,$2,$3,$4,$5,$6,$7,$7,true)")
            .bind(first+time::Duration::weeks(offset)).bind(actor).bind(recipient)
            .bind(dev_seed::SAMPLE_WORK).bind(R1).bind(version%2==0).bind(version)
        };
        let mut rolled_back = pool.begin().await.unwrap();
        insert().execute(&mut *rolled_back).await.unwrap();
        rolled_back.rollback().await.unwrap();
        insert().execute(&pool).await.unwrap();
        insert().execute(&pool).await.unwrap();
        drain(&pool).await;
        let sums: (i64, i64) = sqlx::query_as(
            "SELECT
            coalesce(sum(net) FILTER(WHERE calendar='week' AND period=$1),0),
            coalesce(sum(net) FILTER(WHERE calendar='month' AND period=$2),0)
            FROM reputation_ledger",
        )
        .bind(week + offset)
        .bind(month)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(sums, [(1, 1), (-1, 0), (0, 1), (0, 0)][offset as usize]);
    }
    assert_eq!(
        ledger(&pool).await,
        vec![("week".into(), week, 1), ("week".into(), week + 1, -1)]
    );
    assert_eq!(profile(&pool, recipient).await.unwrap().0, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn expired_accepted_events_cannot_repopulate_either_calendar(pool: PgPool) {
    use vink_app::domain::reputation::calendar::{Calendar, period_of};
    use vink_app::persistence::reputation_statistics::refresh;

    setup(&pool, 1).await;
    let at = OffsetDateTime::now_utc() - time::Duration::days(410);
    let actor = reader_id(1);
    sqlx::query("UPDATE principals SET created_at=$1 WHERE id=$2")
        .bind(at - time::Duration::days(30))
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    ready(&pool).await;
    let week = period_of(Calendar::Week, at).get();
    let month = period_of(Calendar::Month, at).get();
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1,week_start=$2,month_start=$3")
        .bind(at - time::Duration::days(31))
        .bind(week - 3)
        .bind(month - 1)
        .execute(&pool)
        .await
        .unwrap();
    let recipient = owner(&pool).await;
    for _ in 0..2 {
        sqlx::query("INSERT INTO reputation_events
            (kind,activation_epoch,accepted_at,actor_id,recipient_id,work_id,revision_id,selected,version,accepted_order,work_public)
            VALUES ('tham',1,$1,$2,$3,$4,$5,true,2,2,true)")
            .bind(at).bind(actor).bind(recipient).bind(dev_seed::SAMPLE_WORK).bind(R1).execute(&pool).await.unwrap();
        drain(&pool).await;
        refresh(&pool, false).await.unwrap();
        assert!(ledger(&pool).await.is_empty());
        assert_eq!(profile(&pool, recipient).await.unwrap().0, 1);
        assert!(
            !sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT FROM reputation_periods
            WHERE (calendar='week' AND period=$1) OR (calendar='month' AND period=$2))"
            )
            .bind(week)
            .bind(month)
            .fetch_one(&pool)
            .await
            .unwrap()
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM reputation_current_log")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn maturity_exactly_at_week_end_is_current_only_in_the_next_week(pool: PgPool) {
    use vink_app::domain::reputation::calendar::{Calendar, PeriodIndex, period_of, period_start};
    use vink_app::persistence::reputation_statistics::refresh;

    setup(&pool, 1).await;
    let actor = reader_id(1);
    let week = period_of(Calendar::Week, OffsetDateTime::now_utc()).get() - 2;
    let end = period_start(Calendar::Week, PeriodIndex::new(week + 1)).unwrap();
    sqlx::query("UPDATE principals SET created_at=$1 WHERE id=$2")
        .bind(end - time::Duration::days(7))
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    ready(&pool).await;
    // Historical fixture: as of the earlier backfill this actor had not matured.
    sqlx::query("UPDATE reputation_principal_facts SET matured_at=NULL WHERE principal_id=$1")
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1,week_start=$2,month_start=$3")
        .bind(end - time::Duration::weeks(5))
        .bind(week - 3)
        .bind(period_of(Calendar::Month, end).get() - 1)
        .execute(&pool)
        .await
        .unwrap();
    let recipient = owner(&pool).await;
    sqlx::query("INSERT INTO reputation_events
        (kind,activation_epoch,accepted_at,actor_id,recipient_id,work_id,revision_id,selected,version,accepted_order,work_public)
        VALUES('tham',1,$1,$2,$3,$4,$5,true,2,2,true)")
        .bind(end-time::Duration::seconds(1)).bind(actor).bind(recipient).bind(dev_seed::SAMPLE_WORK).bind(R1)
        .execute(&pool).await.unwrap();
    refresh(&pool, false).await.unwrap();
    let closed = || {
        sqlx::query_scalar::<_, bool>("SELECT closed_at IS NOT NULL FROM reputation_periods WHERE calendar='week' AND period=$1")
        .bind(week).fetch_one(&pool)
    };
    assert!(!closed().await.unwrap());
    let pass = ReputationWorker::pass(&pool, 1).await.unwrap();
    assert_eq!((pass.events, pass.matured), (1, 0));
    refresh(&pool, false).await.unwrap();
    assert!(
        closed().await.unwrap(),
        "exactly at end belongs to the next week"
    );
    drain(&pool).await;
    let states: (String, String, OffsetDateTime) = sqlx::query_as(
        "SELECT week_state,month_state,accepted_at FROM reputation_entitlements
        JOIN reputation_current_log USING(component,actor_id,target_id) WHERE actor_id=$1",
    )
    .bind(actor)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(states, ("burned".into(), "burned".into(), end));
    assert!(ledger(&pool).await.is_empty());
    assert_eq!(profile(&pool, recipient).await.unwrap().0, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn contradictory_source_order_withholds_only_the_affected_calendar(pool: PgPool) {
    use vink_app::domain::reputation::calendar::{
        Calendar, PeriodIndex, first_full_period, period_of, period_start,
    };
    use vink_app::persistence::reputation_statistics::refresh;
    setup(&pool, 1).await;
    let actor = reader_id(1);
    let last_month =
        PeriodIndex::new(period_of(Calendar::Month, OffsetDateTime::now_utc()).get() - 1);
    let start = period_start(
        Calendar::Week,
        first_full_period(
            Calendar::Week,
            period_start(Calendar::Month, last_month).unwrap(),
        ),
    )
    .unwrap();
    sqlx::query("UPDATE principals SET created_at=$1 WHERE id=$2")
        .bind(start - time::Duration::weeks(2))
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    ready(&pool).await;
    let week = period_of(Calendar::Week, start).get();
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1,week_start=$2,month_start=$3")
        .bind(start)
        .bind(week)
        .bind(last_month.get())
        .execute(&pool)
        .await
        .unwrap();
    let recipient = owner(&pool).await;
    for (version, offset) in [(2i64, 0i64), (3, 1), (4, 0)] {
        sqlx::query("INSERT INTO reputation_events
            (kind,activation_epoch,accepted_at,actor_id,recipient_id,work_id,revision_id,selected,version,accepted_order,work_public)
            VALUES ('tham',1,$1,$2,$3,$4,$5,$6,$7,$7,true)")
            .bind(start+time::Duration::weeks(offset)).bind(actor).bind(recipient)
            .bind(dev_seed::SAMPLE_WORK).bind(R1).bind(version%2==0).bind(version).execute(&pool).await.unwrap();
        drain(&pool).await;
    }
    assert_eq!(
        ledger(&pool).await,
        vec![
            ("month".into(), last_month.get(), 1),
            ("week".into(), week, 1),
            ("week".into(), week + 1, -1)
        ]
    );
    let gaps: Vec<(String, i64)> =
        sqlx::query_as("SELECT calendar,period FROM reputation_period_gaps ORDER BY period")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(gaps, vec![("week".into(), week), ("week".into(), week + 1)]);
    refresh(&pool, false).await.unwrap();
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM reputation_board_generations JOIN reputation_period_gaps USING(calendar,period)")
        .fetch_one(&pool).await.unwrap(),0);
    assert_eq!(profile(&pool, recipient).await.unwrap().0, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn active_week_does_not_credit_the_partial_month_or_its_held_baseline(pool: PgPool) {
    use vink_app::domain::reputation::calendar::{
        Calendar, PeriodIndex, first_full_period, period_of, period_start,
    };
    setup(&pool, 1).await;
    let actor = reader_id(1);
    let month = PeriodIndex::new(period_of(Calendar::Month, OffsetDateTime::now_utc()).get() - 2);
    let partial = period_start(Calendar::Month, month).unwrap() + time::Duration::days(2);
    let week = first_full_period(Calendar::Week, partial);
    let next_month = first_full_period(Calendar::Month, partial);
    sqlx::query("UPDATE principals SET created_at=$1 WHERE id=$2")
        .bind(partial - time::Duration::days(10))
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    ready(&pool).await;
    sqlx::query("UPDATE reputation_readiness SET ready_at=$1,week_start=$2,month_start=$3")
        .bind(partial)
        .bind(week.get())
        .bind(next_month.get())
        .execute(&pool)
        .await
        .unwrap();
    let recipient = owner(&pool).await;
    for (at, version) in [
        (period_start(Calendar::Week, week).unwrap(), 2i64),
        (period_start(Calendar::Month, next_month).unwrap(), 3),
    ] {
        sqlx::query("INSERT INTO reputation_events (kind,activation_epoch,accepted_at,actor_id,recipient_id,work_id,revision_id,selected,version,accepted_order,work_public)
        VALUES ('tham',1,$1,$2,$3,$4,$5,$6,$7,$7,true)")
            .bind(at).bind(actor).bind(recipient).bind(dev_seed::SAMPLE_WORK).bind(R1)
            .bind(version==2).bind(version).execute(&pool).await.unwrap();
        drain(&pool).await;
    }
    let states: (String, String) = sqlx::query_as(
        "SELECT week_state,month_state FROM reputation_entitlements WHERE actor_id=$1",
    )
    .bind(actor)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(states, ("withdrawn".into(), "burned".into()));
    assert_eq!(
        ledger(&pool).await,
        vec![
            ("week".into(), week.get(), 1),
            (
                "week".into(),
                period_of(
                    Calendar::Week,
                    period_start(Calendar::Month, next_month).unwrap()
                )
                .get(),
                -1
            )
        ]
    );
    vink_app::persistence::reputation_statistics::refresh(&pool, false)
        .await
        .unwrap();
    assert!(
        !sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT FROM reputation_periods WHERE calendar='month' AND period=$1)"
        )
        .bind(month.get())
        .fetch_one(&pool)
        .await
        .unwrap()
    );
}

// A cutover transaction can obtain an earlier transaction clock but acquire the activation
// row only after backfill commits. Its audit timestamp alone cannot establish commit order.
#[sqlx::test(migrations = "./migrations")]
async fn stop_with_older_transaction_clock_fences_a_committed_backfill(pool: PgPool) {
    setup(&pool, 1).await;
    activate(&pool).await;
    let mut operator = pool.begin().await.unwrap();
    let before: OffsetDateTime = sqlx::query_scalar("SELECT now()")
        .fetch_one(&mut *operator)
        .await
        .unwrap();
    let done = projection::backfill(&pool, true).await.unwrap().unwrap();
    assert!(done.ready_at > before);
    // Same lock, flag and audit writes as set_activation, with the transaction held above.
    sqlx::raw_sql("SELECT active FROM reputation_activation FOR UPDATE;
        UPDATE reputation_activation SET active=false,changed_at=now();
        INSERT INTO reputation_activation_changes(active,epoch,note) VALUES(false,1,'concurrent stop')")
        .execute(&mut *operator).await.unwrap();
    operator.commit().await.unwrap();
    reputation::set_activation(&pool, true, "resume after a coverage gap")
        .await
        .unwrap();
    let gap: OffsetDateTime =
        sqlx::query_scalar("SELECT history_until FROM reputation_statistics_coverage")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(gap, before);
}

#[path = "reputation_recovery.rs"]
mod recovery;

#[path = "reputation_batch.rs"]
mod batch;

#[path = "reputation_bot.rs"]
mod bot_recipients;

#[sqlx::test(migrations = "./migrations")]
async fn author_delete_retires_reputation_and_a_replayed_public_marker_cannot_revive_it(
    pool: PgPool,
) {
    let vink = setup(&pool, 1).await;
    age(&pool, reader_id(1)).await;
    ready(&pool).await;
    set(&vink, reader_id(1), 1, true).await;
    drain(&pool).await;
    let author_id = owner(&pool).await;
    let prior_ledger = ledger(&pool).await;
    assert_eq!(profile(&pool, author_id).await.map(|p| p.0), Some(1));

    vink.delete_work(author(), sample_work(), "delete-reputation-work", 2)
        .await
        .unwrap();
    drain(&pool).await;
    let (terminal, effective): (bool, bool) = sqlx::query_as(
        "SELECT terminal, effective FROM reputation_entitlements
          WHERE component = 'impact' AND work_id = $1 AND actor_id = $2",
    )
    .bind(dev_seed::SAMPLE_WORK)
    .bind(reader_id(1))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(terminal);
    assert!(!effective);
    assert_eq!(ledger(&pool).await, prior_ledger);

    sqlx::query(
        "INSERT INTO reputation_events (kind, activation_epoch, accepted_at, work_id, work_public,
                                        work_retired, work_thread_readable)
         VALUES ('work', 1, now(), $1, true, false, true)",
    )
    .bind(dev_seed::SAMPLE_WORK)
    .execute(&pool)
    .await
    .unwrap();
    drain(&pool).await;
    assert_eq!(profile(&pool, author_id).await.map(|p| p.0), Some(0));
    assert_eq!(ledger(&pool).await, prior_ledger);
}

#[sqlx::test(migrations = "./migrations")]
async fn author_delete_retires_contribution_only_when_the_thread_goes_away(pool: PgPool) {
    use vink_app::application::endorsement::SetCommentEndorsement;

    let vink = setup(&pool, 2).await;
    age(&pool, reader_id(1)).await;
    let comment = discussion::published(
        &discussion::discussion(&pool).await,
        principal(reader_id(2)),
        None,
        "Nhận xét kiểm thử",
    )
    .await;
    ready(&pool).await;
    let result = vink
        .set_comment_endorsement(
            principal(reader_id(1)),
            SetCommentEndorsement {
                work_id: sample_work(),
                comment_id: comment,
                command_key: Uuid::new_v4().to_string(),
                expected_order: 1,
                endorsed: true,
            },
        )
        .await
        .unwrap();
    assert!(matches!(result.result, EndorsementResult::Accepted(_)));
    drain(&pool).await;
    assert_eq!(profile(&pool, reader_id(2)).await.map(|p| p.1), Some(1));
    let prior_ledger = ledger(&pool).await;

    let app = app(&pool).await;
    author_delete::withdraw(&app, &pool).await;
    drain(&pool).await;
    assert_eq!(profile(&pool, reader_id(2)).await.map(|p| p.1), Some(1));

    vink.delete_work(author(), sample_work(), "delete-contribution-work", 2)
        .await
        .unwrap();
    drain(&pool).await;
    assert_eq!(profile(&pool, reader_id(2)).await.map(|p| p.1), Some(0));
    assert_eq!(ledger(&pool).await, prior_ledger);
    assert!(sqlx::query_scalar::<_, bool>(
        "SELECT terminal FROM reputation_entitlements WHERE component='contribution' AND target_id=$1"
    ).bind(comment.as_uuid()).fetch_one(&pool).await.unwrap());
    assert!(
        sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM comments WHERE id=$1)")
            .bind(comment.as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap()
    );
}
