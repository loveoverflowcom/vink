//! Scratch grant, publication, replay and lease boundaries on independent PG connections.
use super::*;
use dev_seed::{SAMPLE_AUTHOR as ACTOR, SAMPLE_REVISION as REV, SAMPLE_WORK as WORK};
use vink_app::application::taxonomy_provider::{self as provider, Scenario};
use vink_app::persistence::taxonomy_jobs::{self as jobs, Run};

async fn grant(pool: &PgPool) {
    sqlx::query("INSERT INTO taxonomy_fixture_grants(work_id,revision_id,principal_id,basis) VALUES($1,$2,$3,'synthetic-taxonomy-local-v1')")
        .bind(WORK).bind(REV).bind(ACTOR).execute(pool).await.unwrap();
}
async fn submit(pool: &PgPool, scenario: Scenario) -> Uuid {
    jobs::enqueue(
        pool,
        REV,
        ACTOR,
        Run {
            request_id: Uuid::now_v7(),
            scenario,
            children: vec![],
        },
    )
    .await
    .unwrap()
}
async fn status(pool: &PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT state FROM taxonomy_jobs WHERE id=$1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}
async fn process(pool: &PgPool, scenario: Scenario) -> (jobs::Claim, provider::Request) {
    submit(pool, scenario).await;
    let claim = jobs::claim(pool).await.unwrap().unwrap();
    let req = jobs::dispatch(pool, &claim)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    (claim, req)
}
async fn publication(pool: &PgPool) -> String {
    sqlx::query_scalar("SELECT concat_ws('|',p.revision_id,p.generation,p.published_at,r.document,r.content_hash,r.metadata_snapshot_id,m.decision_version,
        (SELECT count(*) FROM notification_events),(SELECT count(*) FROM reputation_events),(SELECT count(*) FROM work_endorsements))
        FROM publications p JOIN revisions r ON r.id=p.revision_id JOIN work_revision_moderation m ON m.revision_id=r.id WHERE p.work_id=$1")
        .bind(WORK).fetch_one(pool).await.unwrap()
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn publication_event_rollback_republish_epoch_and_exact_revision(pool: PgPool) {
    seed(&pool).await;
    grant(&pool).await;
    assert!(
        jobs::claim(&pool).await.unwrap().is_none(),
        "no backfill on grant"
    );
    let (old, req) = process(&pool, Scenario::Late).await;
    // A pointer transition in an aborted publication transaction leaves no new job.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("UPDATE publications SET generation=generation+1 WHERE work_id=$1")
        .bind(WORK)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    assert!(jobs::claim(&pool).await.unwrap().is_none());
    // Same R1 and pointer generation, new public epoch. A stale reply has the correct hash
    // AND revision ID, so neither of those alone could pass this negative control.
    sqlx::query("DELETE FROM publications WHERE work_id=$1")
        .bind(WORK)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE work_publications SET public_epoch=public_epoch+1 WHERE work_id=$1")
        .bind(WORK)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO publications(work_id,revision_id,generation,published_at) VALUES($1,$2,2,now())")
        .bind(WORK).bind(REV).execute(&pool).await.unwrap();
    jobs::complete(
        &pool,
        &old,
        provider::simulate(&req, Scenario::Empty, &[]),
        req.bytes(),
    )
    .await
    .unwrap();
    assert_eq!(status(&pool, old.id).await, "stale");
    assert!(vink_app::taxonomy_worker::process_one(&pool).await.unwrap());
    let s = jobs::snapshot(&pool, REV, ACTOR).await.unwrap();
    assert_eq!(
        (
            s.epoch,
            s.jobs.len(),
            s.jobs[0].generation,
            s.jobs[0].state.as_str()
        ),
        (2, 1, 1, "applied")
    );
    assert!(!vink_app::taxonomy_worker::process_one(&pool).await.unwrap());
    let (late, req) = process(&pool, Scenario::Late).await;
    let r2 = Uuid::now_v7();
    sqlx::query("INSERT INTO revisions(id,work_id,title,document,content_hash,created_by) SELECT $1,work_id,title,document,content_hash,created_by FROM revisions WHERE id=$2")
        .bind(r2).bind(REV).execute(&pool).await.unwrap();
    sqlx::query("UPDATE publications SET revision_id=$1 WHERE work_id=$2")
        .bind(r2)
        .bind(WORK)
        .execute(&pool)
        .await
        .unwrap();
    jobs::complete(
        &pool,
        &late,
        provider::simulate(&req, Scenario::Empty, &[]),
        req.bytes(),
    )
    .await
    .unwrap();
    assert_eq!(status(&pool, late.id).await, "stale");
    assert!(
        jobs::claim(&pool).await.unwrap().is_none(),
        "R2 has no grant despite same content"
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn two_workers_reclaim_replay_generation_and_lost_ack(pool: PgPool) {
    seed(&pool).await;
    grant(&pool).await;
    let key = Uuid::now_v7();
    let run = || Run {
        request_id: key,
        scenario: Scenario::Empty,
        children: vec![],
    };
    let (a, b) = tokio::join!(
        jobs::enqueue(&pool, REV, ACTOR, run()),
        jobs::enqueue(&pool, REV, ACTOR, run())
    );
    let id = a.unwrap();
    assert_eq!(Some(id), b.ok());
    let (a, b) = tokio::join!(jobs::claim(&pool), jobs::claim(&pool));
    let mut claims = [a.unwrap(), b.unwrap()].into_iter().flatten();
    let first = claims.next().unwrap();
    assert!(claims.next().is_none());
    let req = jobs::dispatch(&pool, &first)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    // Lost worker after dispatch; force lease expiry, then replay its result AFTER reclaim.
    sqlx::query("UPDATE taxonomy_jobs SET lease_until=now()-interval '1 second' WHERE id=$1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let second = jobs::claim(&pool).await.unwrap().unwrap();
    jobs::complete(
        &pool,
        &first,
        provider::simulate(&req, Scenario::Empty, &[]),
        req.bytes(),
    )
    .await
    .unwrap();
    assert_eq!(status(&pool, id).await, "running");
    jobs::complete(
        &pool,
        &second,
        provider::simulate(&req, Scenario::Empty, &[]),
        req.bytes(),
    )
    .await
    .unwrap();
    assert_eq!(
        status(&pool, id).await,
        "running",
        "reply was issued for the first attempt"
    );
    let req = jobs::dispatch(&pool, &second)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    jobs::complete(
        &pool,
        &second,
        provider::simulate(&req, Scenario::Empty, &[]),
        req.bytes(),
    )
    .await
    .unwrap();
    assert_eq!(jobs::enqueue(&pool, REV, ACTOR, run()).await.unwrap(), id);
    let (late, req) = process(&pool, Scenario::Late).await;
    let newest = submit(&pool, Scenario::Empty).await;
    assert!(vink_app::taxonomy_worker::process_one(&pool).await.unwrap());
    jobs::complete(
        &pool,
        &late,
        provider::simulate(&req, Scenario::Empty, &[]),
        req.bytes(),
    )
    .await
    .unwrap();
    assert_eq!(
        (status(&pool, late.id).await, status(&pool, newest).await),
        ("stale".into(), "applied".into())
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn grant_revocation_on_both_sides_of_dispatch_and_control_toggle(pool: PgPool) {
    seed(&pool).await;
    grant(&pool).await;
    submit(&pool, Scenario::Success).await;
    let first = jobs::claim(&pool).await.unwrap().unwrap();
    sqlx::query("DELETE FROM taxonomy_fixture_grants")
        .execute(&pool)
        .await
        .unwrap();
    assert!(jobs::dispatch(&pool, &first).await.unwrap().is_none());
    grant(&pool).await;
    let (second, req) = process(&pool, Scenario::Late).await;
    sqlx::query("DELETE FROM taxonomy_fixture_grants")
        .execute(&pool)
        .await
        .unwrap();
    jobs::complete(
        &pool,
        &second,
        provider::simulate(&req, Scenario::Empty, &[]),
        req.bytes(),
    )
    .await
    .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM taxonomy_jobs")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    grant(&pool).await;
    let (third, req) = process(&pool, Scenario::Late).await;
    for enabled in [false, true] {
        sqlx::query("UPDATE taxonomy_fixture_grants SET enabled=$1")
            .bind(enabled)
            .execute(&pool)
            .await
            .unwrap();
    }
    jobs::complete(
        &pool,
        &third,
        provider::simulate(&req, Scenario::Empty, &[]),
        req.bytes(),
    )
    .await
    .unwrap();
    assert_eq!(status(&pool, third.id).await, "stale");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn errors_and_catalog_drift_preserve_publication_and_prior_result(pool: PgPool) {
    use super::taxonomy_v2::{create, create_child, retire};
    let app = seeded(&pool).await;
    let root = create(&app, "theme", "Gốc").await;
    let mut children = vec![];
    for n in 1..=6 {
        children.push(create_child(&app, root, &format!("Con {n}")).await);
    }
    grant(&pool).await;
    let baseline = publication(&pool).await;
    submit(&pool, Scenario::Success).await;
    assert!(vink_app::taxonomy_worker::process_one(&pool).await.unwrap());
    let shadow = jobs::snapshot(&pool, REV, ACTOR).await.unwrap().shadow;
    assert_eq!(shadow.len(), 2);
    for (scenario, expected) in [
        (Scenario::Unknown, "outside_snapshot"),
        (Scenario::Six, "invalid_children"),
        (Scenario::Malformed, "schema"),
        (Scenario::Timeout, "timeout"),
        (Scenario::RateLimit, "rate_limited"),
    ] {
        let id = submit(&pool, scenario).await;
        while vink_app::taxonomy_worker::process_one(&pool).await.unwrap() {
            sqlx::query(
                "UPDATE taxonomy_jobs SET available_at=now() WHERE id=$1 AND state='retry'",
            )
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        }
        let s = jobs::snapshot(&pool, REV, ACTOR).await.unwrap();
        assert_eq!(s.jobs[0].state, "failed");
        assert_eq!(s.jobs[0].reason.as_deref(), Some(expected));
        assert_eq!(s.shadow, shadow);
    }
    let (old, req) = process(&pool, Scenario::Late).await;
    retire(&app, children[0], None).await.unwrap();
    jobs::complete(
        &pool,
        &old,
        provider::simulate(&req, Scenario::Success, &[]),
        req.bytes(),
    )
    .await
    .unwrap();
    assert_eq!(status(&pool, old.id).await, "stale");
    assert_eq!(publication(&pool).await, baseline);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn in_flight_grant_revocation_never_blocks_or_aborts_publication(pool: PgPool) {
    seed(&pool).await;
    grant(&pool).await;
    let mut revoke = pool.begin().await.unwrap();
    sqlx::query("DELETE FROM taxonomy_fixture_grants WHERE revision_id=$1")
        .bind(REV)
        .execute(&mut *revoke)
        .await
        .unwrap();
    tokio::time::timeout(
        std::time::Duration::from_secs(2),
        sqlx::query("UPDATE publications SET generation=generation+1 WHERE work_id=$1")
            .bind(WORK)
            .execute(&pool),
    )
    .await
    .expect("publication must commit while revocation is uncommitted")
    .unwrap();
    revoke.commit().await.unwrap();
    assert!(!vink_app::taxonomy_worker::process_one(&pool).await.unwrap());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM taxonomy_publication_events")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn terminal_erasure_and_reopened_recovery_fence_refuse_old_jobs(pool: PgPool) {
    let app = seeded(&pool).await;
    grant(&pool).await;
    let (old, req) = process(&pool, Scenario::Late).await;
    // The recovery owner issues a fresh xid on every reopen, even in a database of the same name.
    sqlx::query("UPDATE app_recovery_fence SET issued_xid=pg_current_xact_id()")
        .execute(&pool)
        .await
        .unwrap();
    assert!(jobs::snapshot(&pool, REV, ACTOR).await.is_err());
    jobs::complete(
        &pool,
        &old,
        provider::simulate(&req, Scenario::Empty, &[]),
        req.bytes(),
    )
    .await
    .unwrap();
    assert_eq!(status(&pool, old.id).await, "stale");
    sqlx::query("DELETE FROM taxonomy_fixture_grants")
        .execute(&pool)
        .await
        .unwrap();
    grant(&pool).await;
    let (late, req) = process(&pool, Scenario::Late).await;
    app.delete_work(author(), sample_work(), "delete-taxonomy-739", 2)
        .await
        .unwrap();
    jobs::complete(
        &pool,
        &late,
        provider::simulate(&req, Scenario::Empty, &[]),
        req.bytes(),
    )
    .await
    .unwrap();
    for table in [
        "taxonomy_jobs",
        "taxonomy_fixture_grants",
        "taxonomy_publication_events",
    ] {
        let n: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(n, 0);
    }
    assert!(
        jobs::enqueue(
            &pool,
            REV,
            ACTOR,
            Run {
                request_id: Uuid::now_v7(),
                scenario: Scenario::Empty,
                children: vec![]
            }
        )
        .await
        .is_err()
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn taxonomy_scratch_measurement(pool: PgPool) {
    use std::time::Instant;
    seed(&pool).await;
    async fn publish_samples(pool: &PgPool) -> Vec<u128> {
        let mut us = Vec::new();
        for _ in 0..40 {
            let start = Instant::now();
            sqlx::query("UPDATE publications SET generation=generation+1 WHERE work_id=$1")
                .bind(WORK)
                .execute(pool)
                .await
                .unwrap();
            us.push(start.elapsed().as_micros());
        }
        us.sort();
        us
    }
    let off = publish_samples(&pool).await;
    grant(&pool).await;
    let on = publish_samples(&pool).await;
    let mut worker = Vec::new();
    for _ in 0..40 {
        let start = Instant::now();
        submit(&pool, Scenario::Empty).await;
        assert!(vink_app::taxonomy_worker::process_one(&pool).await.unwrap());
        worker.push(start.elapsed().as_micros());
    }
    worker.sort();
    println!(
        "taxonomy scratch n=40 each, pointer commit p95 us off={} on={}, enqueue/worker/PG p95 us={}",
        off[37], on[37], worker[37]
    );
}
