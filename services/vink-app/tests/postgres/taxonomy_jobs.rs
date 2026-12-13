//! Scratch grant, publication, replay and lease boundaries on independent PG connections.
use super::*;
use dev_seed::{SAMPLE_AUTHOR as ACTOR, SAMPLE_REVISION as REV, SAMPLE_WORK as WORK};
use vink_app::application::taxonomy_provider::{self as provider, Scenario};
use vink_app::persistence::taxonomy_jobs::{self as jobs, Run};

pub(super) async fn grant(pool: &PgPool) {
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
    assert!(
        vink_worker::taxonomy_worker::process_one(&pool)
            .await
            .unwrap()
    );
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
    assert!(
        !vink_worker::taxonomy_worker::process_one(&pool)
            .await
            .unwrap()
    );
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
    assert!(
        vink_worker::taxonomy_worker::process_one(&pool)
            .await
            .unwrap()
    );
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
    assert!(
        vink_worker::taxonomy_worker::process_one(&pool)
            .await
            .unwrap()
    );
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
        while vink_worker::taxonomy_worker::process_one(&pool)
            .await
            .unwrap()
        {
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
    assert!(
        !vink_worker::taxonomy_worker::process_one(&pool)
            .await
            .unwrap()
    );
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
        assert!(
            vink_worker::taxonomy_worker::process_one(&pool)
                .await
                .unwrap()
        );
        worker.push(start.elapsed().as_micros());
    }
    worker.sort();
    println!(
        "taxonomy scratch n=40 each, pointer commit p95 us off={} on={}, enqueue/worker/PG p95 us={}",
        off[37], on[37], worker[37]
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn only_committed_author_publication_dispatches_a_revision(pool: PgPool) {
    let app = app(&pool).await;
    let (status, _, body) = call(&app, "PUT", &format!("/api/v1/drafts/{WORK}"), Some(ACTOR), Some(ORIGIN),
        Some(json!({"expected_version":1,"title":"Bản thử","document":{"format":"default","source":"Khổ thơ vừa lưu."}}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        !vink_worker::taxonomy_worker::process_one(&pool)
            .await
            .unwrap()
    );
    let (status, _, body) = call(&app, "POST", &format!("/api/v1/works/{WORK}/snapshots"),
        Some(ACTOR), Some(ORIGIN), Some(json!({"command_key":"taxonomy-capture","expected_draft_version":2,"expected_metadata_version":1}))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let revision = Uuid::parse_str(json(&body)["revision_id"].as_str().unwrap()).unwrap();
    sqlx::query("INSERT INTO taxonomy_fixture_grants(work_id,revision_id,principal_id,basis) VALUES($1,$2,$3,'synthetic-taxonomy-local-v1')")
        .bind(WORK).bind(revision).bind(ACTOR).execute(&pool).await.unwrap();
    assert!(
        !vink_worker::taxonomy_worker::process_one(&pool)
            .await
            .unwrap()
    );
    let (status, _, body) = call(&app, "POST", &format!("/api/v1/works/{WORK}/publication/request-public"),
        Some(ACTOR), Some(ORIGIN), Some(json!({"command_key":"taxonomy-publish","revision_id":revision,"expected_generation":2}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        !vink_worker::taxonomy_worker::process_one(&pool)
            .await
            .unwrap()
    );
    sqlx::query("UPDATE work_evaluation_jobs SET scenario='approve' WHERE work_id=$1")
        .bind(WORK)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        vink_worker::evaluation_worker::EvaluationWorker::run_once(&pool, "taxonomy-author-flow")
            .await
            .unwrap()
    );
    assert!(
        vink_worker::taxonomy_worker::process_one(&pool)
            .await
            .unwrap()
    );
    let result = jobs::snapshot(&pool, revision, ACTOR).await.unwrap();
    assert_eq!(result.revision_id, revision);
    assert_eq!(result.jobs.len(), 1);
    assert_eq!(result.jobs[0].state, "applied");
    assert!(
        !vink_worker::taxonomy_worker::process_one(&pool)
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn admin_decision_during_dispatch_survives_completion(pool: PgPool) {
    use super::taxonomy_v2::{act, create, create_child, merge};
    use vink_app::domain::taxonomy::OverrideKind;
    let app = seeded(&pool).await;
    let parent = create(&app, "theme", "Gia đình thử").await;
    let label = create_child(&app, parent, "Nếp nhà").await;
    grant(&pool).await;
    for (action, visible) in [
        (OverrideKind::Exclude, false),
        (OverrideKind::Add, true),
        (OverrideKind::Clear, true),
    ] {
        let (claim, req) = process(&pool, Scenario::Late).await;
        act(&app, action, label).await.unwrap();
        jobs::complete(
            &pool,
            &claim,
            provider::simulate(&req, Scenario::Manual, &[label.as_uuid()]),
            req.bytes(),
        )
        .await
        .unwrap();
        let result = jobs::snapshot(&pool, REV, ACTOR).await.unwrap();
        assert_eq!(result.shadow, vec![label.as_uuid()]);
        assert_eq!(result.effective.contains(&label.as_uuid()), visible);
    }
    let target = create_child(&app, parent, "Nếp gia đình").await;
    act(&app, OverrideKind::Exclude, label).await.unwrap();
    let (old, req) = process(&pool, Scenario::Late).await;
    merge(&app, label, target).await.unwrap();
    jobs::complete(
        &pool,
        &old,
        provider::simulate(&req, Scenario::Manual, &[label.as_uuid()]),
        req.bytes(),
    )
    .await
    .unwrap();
    assert_eq!(status(&pool, old.id).await, "stale");
    let (fresh, req) = process(&pool, Scenario::Late).await;
    jobs::complete(
        &pool,
        &fresh,
        provider::simulate(&req, Scenario::Manual, &[target.as_uuid()]),
        req.bytes(),
    )
    .await
    .unwrap();
    let current = jobs::snapshot(&pool, REV, ACTOR).await.unwrap();
    assert_eq!(current.shadow, vec![target.as_uuid()]);
    assert!(current.effective.is_empty());
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn production_routes_closed_even_with_environment_opt_in_and_grant(pool: PgPool) {
    let vink = seeded(&pool).await;
    grant(&pool).await;
    let config = vink_app::config::Config::from_lookup(|key| match key {
        "VINK_PROFILE" => Some("production".into()),
        "VINK_PUBLIC_ORIGIN" => Some(ORIGIN.into()),
        "DATABASE_URL" => Some("postgres://127.0.0.1/vink_taxonomy_scratch_test".into()),
        _ => None,
    })
    .unwrap();
    let state = AppState::new(
        vink,
        Arc::new(HeaderIdentity),
        ORIGIN,
        std::path::Path::new("target/site"),
    )
    .with_taxonomy_playground(&config, Some("enabled"));
    let production = vink_app::http::api_router(state);
    let item = format!("/api/v1/internal/taxonomy/{REV}");
    for (method, path) in [
        ("GET", "/taxonomy-playground/"),
        ("GET", "/api/v1/internal/taxonomy"),
        ("GET", item.as_str()),
        ("POST", item.as_str()),
        ("POST", &format!("{item}/override")),
    ] {
        let (status, _, _) = call(&production, method, path, Some(ACTOR), Some(ORIGIN), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM taxonomy_jobs")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn taxonomy_logs_errors_and_audit_omit_private_payloads(pool: PgPool) {
    use tracing::instrument::WithSubscriber;
    let vink = seeded(&pool).await;
    grant(&pool).await;
    let config = vink_app::config::Config::from_lookup(|key| match key {
        "VINK_PROFILE" => Some("local".into()),
        "DATABASE_URL" => Some("postgres://127.0.0.1/vink_taxonomy_scratch_test".into()),
        _ => None,
    })
    .unwrap();
    let app = vink_app::http::api_router(
        AppState::new(
            vink,
            Arc::new(HeaderIdentity),
            ORIGIN,
            std::path::Path::new("target/site"),
        )
        .with_taxonomy_playground(&config, Some("enabled")),
    );
    let (buffer, subscriber) = super::test_trace();
    let audit = async {
        let (code, _, body) = call(
            &app,
            "POST",
            &format!("/api/v1/internal/taxonomy/{REV}?key=SECRET-739-SENTINEL"),
            Some(ACTOR),
            Some(ORIGIN),
            Some(json!({"scenario":"RAW-739-SENTINEL"})),
        )
        .await;
        assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(!body.contains("SENTINEL"));
        submit(&pool, Scenario::Malformed).await;
        assert!(
            vink_worker::taxonomy_worker::process_one(&pool)
                .await
                .unwrap()
        );
        serde_json::to_string(&jobs::snapshot(&pool, REV, ACTOR).await.unwrap()).unwrap()
    }
    .with_subscriber(subscriber)
    .await;
    let logs = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("/api/v1/internal/taxonomy"));
    assert!(
        audit.contains("schema") && audit.contains("elapsed_ms") && audit.contains("input_bytes")
    );
    let source: String =
        sqlx::query_scalar("SELECT document->>'source' FROM revisions WHERE id=$1")
            .bind(REV)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!source.is_empty());
    for sensitive in ["SENTINEL", "Chọn từ 0 đến 5 chủ đề con", source.as_str()] {
        assert!(!logs.contains(sensitive) && !audit.contains(sensitive));
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn suspended_grantee_fences_dispatch_and_completion_for_another_authors_work(pool: PgPool) {
    seed(&pool).await;
    let operator = dev_seed::OTHER_PRINCIPAL;
    sqlx::query("INSERT INTO taxonomy_fixture_grants(work_id,revision_id,principal_id,basis) VALUES($1,$2,$3,'synthetic-taxonomy-local-v1')")
        .bind(WORK).bind(REV).bind(operator).execute(&pool).await.unwrap();
    for already_dispatched in [false, true] {
        jobs::enqueue(
            &pool,
            REV,
            operator,
            Run {
                request_id: Uuid::now_v7(),
                scenario: Scenario::Empty,
                children: vec![],
            },
        )
        .await
        .unwrap();
        let ticket = jobs::claim(&pool).await.unwrap().unwrap();
        let req = if already_dispatched {
            jobs::dispatch(&pool, &ticket).await.unwrap().unwrap().ok()
        } else {
            None
        };
        let suspension = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO principal_suspensions(id,principal_id,reason) VALUES($1,$2,'fixture')",
        )
        .bind(suspension)
        .bind(operator)
        .execute(&pool)
        .await
        .unwrap();
        if let Some(req) = req {
            jobs::complete(
                &pool,
                &ticket,
                provider::simulate(&req, Scenario::Empty, &[]),
                req.bytes(),
            )
            .await
            .unwrap();
        } else {
            assert!(jobs::dispatch(&pool, &ticket).await.unwrap().is_none());
        }
        assert_eq!(status(&pool, ticket.id).await, "stale");
        assert!(jobs::snapshot(&pool, REV, operator).await.is_err());
        sqlx::query("UPDATE principal_suspensions SET lifted_at=now() WHERE id=$1")
            .bind(suspension)
            .execute(&pool)
            .await
            .unwrap();
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn local_taxonomy_needs_its_own_product_grant_even_with_staff_or_moderation(pool: PgPool) {
    let vink = seeded(&pool).await;
    let admin = dev_seed::OTHER_PRINCIPAL;
    let mut conn = pool.acquire().await.unwrap();
    vink_app::persistence::moderation::add_admin_seat(
        &mut conn,
        "taxonomy-boundary-test",
        PrincipalId::from_uuid(admin),
        None,
    )
    .await
    .unwrap();
    vink_app::persistence::moderation::create_moderation_grant(
        &pool,
        PrincipalId::from_uuid(admin),
        vink_app::domain::moderation::authority::GrantSpec {
            grantee: vink_app::domain::moderation::authority::Grantee::Principal(
                PrincipalId::from_uuid(ACTOR),
            ),
            capability: vink_app::domain::moderation::authority::ReviewCapability::Moderator,
            scope: vink_app::domain::moderation::authority::GrantScope::Global,
            expires_at: None,
        },
        time::OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    drop(conn);
    let config = vink_app::config::Config::from_lookup(|key| match key {
        "VINK_PROFILE" => Some("local".into()),
        "DATABASE_URL" => Some("postgres://127.0.0.1/vink_taxonomy_scratch_test".into()),
        _ => None,
    })
    .unwrap();
    let app = vink_app::http::api_router(
        AppState::new(
            vink,
            Arc::new(HeaderIdentity),
            ORIGIN,
            std::path::Path::new("target/site"),
        )
        .with_staff(Some(staff_test_entrance()))
        .with_directory(Arc::new(StaffTestDirectory(Vink::new(PgStore::new(
            pool.clone(),
        )))))
        .with_taxonomy_playground(&config, Some("enabled")),
    );
    let path = format!("/api/v1/internal/taxonomy/{REV}");
    let (status, _, _) = call(&app, "GET", &path, Some(ACTOR), None, None).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "Works grant has no taxonomy authority"
    );

    let response = exchange(
        &app,
        Request::get(&path)
            .header(
                header::COOKIE,
                format!("{STAFF_SESSION_COOKIE}=staff-{admin}"),
            )
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/staff/moderation/automation",
            Some(admin),
            None,
            None
        )
        .await
        .0,
        StatusCode::OK
    );

    grant(&pool).await;
    let (status, _, _) = call(&app, "GET", &path, Some(ACTOR), None, None).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the scratch grant admits the same Product principal"
    );
}
