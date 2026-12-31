//! #1470. All timestamps are moved only in the database sqlx created for this test.
use super::*;

pub(super) const PATH: &str = "/identity/v1/second-factor/recovery";

async fn proof(live: &Live, op: &str) -> Value {
    let p = pending(live).await;
    let subject = ok(
        live,
        PATH,
        json!({"operation":"inspect","pending":p["challenge"]}),
    )
    .await;
    let mut req = json!({"operation":"challenge","pending":p["challenge"],"subject_id":subject["subject_id"]});
    let (handle, code) = mail(live, PATH, req.clone()).await;
    req["operation"] = json!(op);
    req["challenge"] = json!(handle);
    req["code"] = json!(code);
    if op == "request" {
        req["origin"] = json!("https://vink.test")
    }
    req
}

pub(super) async fn start(live: &Live) -> Value {
    let value = ok(live, PATH, proof(live, "request").await).await;
    assert_eq!(value["outcome"], "active");
    value
}

async fn ready(pool: &PgPool) {
    sqlx::query("UPDATE factor_recoveries SET requested_at=clock_timestamp()-interval '168 hours'")
        .execute(pool)
        .await
        .unwrap();
}

async fn active(pool: &PgPool) -> i64 {
    count(pool, "SELECT count(*) FROM factor_recoveries").await
}
async fn factors(pool: &PgPool) -> i64 {
    count(pool, "SELECT count(*) FROM account_totp").await
}
async fn drain(live: &Live) {
    while live.worker.run_once().await.unwrap() > 0 {}
}
fn notice(live: &Live, label: &str) -> Vec<String> {
    std::fs::read_dir(live.dir.join("outbox"))
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .filter(|s| s.contains(&format!("X-Vink-Purpose: {label}\n")))
        .collect()
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn proofs_and_clock_fence_both_ends(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    enroll(&live, &token).await;
    let req = proof(&live, "request").await;
    let mut wrong = req.clone();
    wrong["code"] = json!(if req["code"] == "000000" {
        "000001"
    } else {
        "000000"
    });
    assert_eq!(live.json(PATH, wrong.clone()).await.0, 422);
    assert_eq!(active(&pool).await, 0);
    let mut swapped = req.clone();
    swapped["pending"] = pending(&live).await["challenge"].clone();
    assert_eq!(live.json(PATH, swapped).await.0, 422);
    let initial = ok(&live, PATH, req.clone()).await;
    assert_eq!(live.json(PATH, wrong).await.0, 422);
    assert_eq!(live.json(PATH, req).await.0, 422);
    assert_eq!(initial, start(&live).await);
    assert_eq!(active(&pool).await, 1);
    assert_eq!(sessions(&pool).await, 1);
    assert_eq!(factors(&pool).await, 1);
    let at: OffsetDateTime = sqlx::query_scalar("SELECT requested_at FROM factor_recoveries")
        .fetch_one(&pool)
        .await
        .unwrap();
    for (field, hours) in [("ready_at", 168), ("expires_at", 336)] {
        assert_eq!(
            OffsetDateTime::parse(
                initial[field].as_str().unwrap(),
                &time::format_description::well_known::Rfc3339
            )
            .unwrap(),
            at + time::Duration::hours(hours)
        );
    }
    sqlx::query("UPDATE email_challenges SET created_at=created_at-interval '2 hours'")
        .execute(&pool)
        .await
        .unwrap();
    let early = proof(&live, "complete").await;
    sqlx::query("UPDATE factor_recoveries SET requested_at=clock_timestamp()-interval '168 hours'+interval '2 seconds'").execute(&pool).await.unwrap();
    assert_eq!(live.json(PATH, early).await.0, 409);
    assert_eq!(factors(&pool).await, 1);
    ready(&pool).await;
    sqlx::query("UPDATE email_challenges SET created_at=created_at-interval '2 hours'")
        .execute(&pool)
        .await
        .unwrap();
    let req = proof(&live, "complete").await;
    sqlx::query("UPDATE second_factor_challenges SET issued_at=(SELECT requested_at+interval '168 hours'-interval '1 microsecond' FROM factor_recoveries)")
        .execute(&pool).await.unwrap();
    assert_eq!(live.json(PATH, req).await.0, 409);
    let req = proof(&live, "complete").await;
    sqlx::query("UPDATE factor_recoveries SET requested_at=clock_timestamp()-interval '336 hours'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(live.json(PATH, req).await.0 >= 400);
    assert_eq!(active(&pool).await, 0);
    assert_eq!(factors(&pool).await, 1);
    assert_eq!(sessions(&pool).await, 1);
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn atomic_completion_and_retry_after_final_failure(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    enroll(&live, &token).await;
    start(&live).await;
    ready(&pool).await;
    let finish = proof(&live, "complete").await;
    let before = count(&pool, "SELECT count(*) FROM second_factor_challenges").await;
    sqlx::query("ALTER TABLE security_notices ADD CONSTRAINT inject_failure CHECK(event<>'recovery_completed')").execute(&pool).await.unwrap();
    assert_eq!(live.json(PATH, finish.clone()).await.0, 503);
    assert_eq!(active(&pool).await, 1);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_recovery_codes").await,
        10
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM sessions WHERE revoked_at IS NULL"
        )
        .await,
        1
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM second_factor_challenges").await,
        before
    );
    sqlx::query("ALTER TABLE security_notices DROP CONSTRAINT inject_failure")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        ok(&live, PATH, finish.clone()).await["outcome"],
        "completed"
    );
    assert_eq!(live.json(PATH, finish).await.0, 409);
    assert_eq!(active(&pool).await, 0);
    assert_eq!(factors(&pool).await, 0);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_recovery_codes").await,
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM sessions WHERE revoked_at IS NULL"
        )
        .await,
        0
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM second_factor_challenges").await,
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM security_notices WHERE event='recovery_completed'"
        )
        .await,
        1
    );
    assert_eq!(sessions(&pool).await, 1);
    assert_eq!(ok(&live, LOGIN, login()).await["outcome"], "authenticated");
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn scheduled_mail_restart_link_and_cancel_at_dispatch(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    enroll(&live, &token).await;
    start(&live).await;
    drain(&live).await;
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM security_notices n JOIN factor_recoveries r ON n.recovery_id=r.id
        WHERE n.event='recovery_reminder' AND n.due_at=r.requested_at+interval '144 hours'"
        )
        .await,
        1
    );
    assert!(notice(&live, "recovery_reminder").is_empty());
    let messages = notice(&live, "recovery_requested");
    let (url, key) = messages[0].trim_end().rsplit_once('#').unwrap();
    assert!(url.ends_with("https://vink.test/account/two-factor/recovery") && !url.contains('?'));
    let persisted: String =
        sqlx::query_scalar("SELECT row_to_json(r)::text FROM factor_recoveries r")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!persisted.contains(key));
    sqlx::query("UPDATE security_notices SET created_at=now()-interval '6 days',due_at=now(),lease=gen_random_uuid() WHERE event='recovery_reminder'").execute(&pool).await.unwrap();
    let new = Worker::new(
        pool.clone(),
        Arc::new(LocalOutbox::open(&live.dir.join("outbox")).unwrap()),
        DeliveryPolicy::default(),
        Arc::new(Notify::new()),
    )
    .with_factor_keys(keys(&[(1, 71)]));
    assert_eq!(new.run_once().await.unwrap(), 1);
    assert!(notice(&live, "recovery_reminder")[0].contains(key));
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM security_notices WHERE event='recovery_reminder'
                             AND first_attempt_at+interval '23 hours'>clock_timestamp()"
        )
        .await,
        1
    );
    let stop = json!({"operation":"cancel","cancel_key":key});
    assert_eq!(ok(&live, PATH, stop.clone()).await["outcome"], "cancelled");
    start(&live).await;
    assert_eq!(live.json(PATH, stop).await.0, 409);
    drain(&live).await;
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("UPDATE security_notices SET due_at=now() WHERE finished_at IS NULL")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("SELECT cancel_factor_recovery(id) FROM accounts")
        .execute(&mut *tx)
        .await
        .unwrap();
    assert_eq!(new.run_once().await.unwrap(), 0);
    tx.commit().await.unwrap();
    drain(&live).await;
    assert_eq!(notice(&live, "recovery_reminder").len(), 1);
    assert_eq!(notice(&live, "recovery_cancelled").len(), 2);
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn sign_in_session_email_rotation_disable_and_retirement(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    let (key, codes) = enroll(&live, &token).await;
    start(&live).await;
    ok(
        &live,
        PATH,
        json!({"operation":"cancel","credential":token}),
    )
    .await;
    assert_eq!(active(&pool).await, 0);
    sqlx::query("UPDATE email_challenges SET created_at=created_at-interval '2 hours'")
        .execute(&pool)
        .await
        .unwrap();
    for proof in [totp(&key), recovery(&codes[0])] {
        start(&live).await;
        ok(&live, FACTOR, complete(&pending(&live).await, proof)).await;
        assert_eq!(active(&pool).await, 0);
    }
    sqlx::query("UPDATE email_challenges SET created_at=created_at-interval '2 hours'")
        .execute(&pool)
        .await
        .unwrap();
    start(&live).await;
    let rotated=ok(&live,FACTOR,json!({"operation":"rotate","credential":token,"password":PASSWORD,"factor":recovery(&codes[1])})).await;
    confirm(&live, &token, rotated["key"].as_str().unwrap()).await;
    assert_eq!(active(&pool).await, 0);
    start(&live).await;
    let (challenge, code) = mail(
        &live,
        "/identity/v1/email-change/challenges",
        json!({"email":"changed@vi-du.vn","credential":token}),
    )
    .await;
    let result=ok(&live,"/identity/v1/email-change/complete",json!({"credential":token,"challenge":challenge,"code":code,"factor":totp(rotated["key"].as_str().unwrap())})).await;
    assert_eq!(result["outcome"], "changed");
    assert_eq!(active(&pool).await, 0);
    sqlx::query("UPDATE email_challenges SET created_at=created_at-interval '2 hours'")
        .execute(&pool)
        .await
        .unwrap();
    start(&live).await;
    ok(&live,FACTOR,json!({"operation":"disable","credential":token,"password":PASSWORD,"factor":recovery(&codes[2])})).await;
    assert_eq!(active(&pool).await, 0);
    let (_, codes) = enroll(&live, &token).await;
    start(&live).await;
    let req = json!({"method":"password","username":USER,"password":PASSWORD,"operation_id":Uuid::now_v7(),"factor":recovery(&codes[3])});
    assert_eq!(live.json(DELETE, req).await.0, 200);
    assert_eq!(active(&pool).await, 0);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM security_notices WHERE event='recovery_cancelled'"
        )
        .await,
        7
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn disabled_accounts_cannot_recover(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    enroll(&live, &token).await;
    start(&live).await;
    ready(&pool).await;
    let attempt = proof(&live, "complete").await;
    let id = Uuid::try_parse(attempt["subject_id"].as_str().unwrap()).unwrap();
    disable_account(&pool, id).await.unwrap();
    assert_eq!(live.json(PATH, attempt).await.0, 409);
    assert_eq!(active(&pool).await, 0);
    assert_eq!(factors(&pool).await, 1);
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn serialize_creations_and_competing_transitions(pool: PgPool) {
    // Same barrier for every pair. Both UDS calls must be queued on the account.
    for (index, race) in [
        "cancel", "rotate", "complete", "cancel", "rotate", "complete",
    ]
    .into_iter()
    .enumerate()
    {
        let (live, token) = fresh(&pool).await;
        let (_, codes) = enroll(&live, &token).await;
        let live = Arc::new(live);
        let pair = async |one: Value, path: &'static str, two: Value| {
            let mut lock = pool.begin().await.unwrap();
            sqlx::query("SELECT id FROM accounts FOR UPDATE")
                .execute(&mut *lock)
                .await
                .unwrap();
            let a = live.clone();
            let b = live.clone();
            let (p1, req1, p2, req2) = if index < 3 {
                (PATH, one, path, two)
            } else {
                (path, two, PATH, one)
            };
            let first = tokio::spawn(async move { a.json(p1, req1).await });
            blocked(&mut lock, 1).await;
            let second = tokio::spawn(async move { b.json(p2, req2).await });
            blocked(&mut lock, 2).await;
            lock.commit().await.unwrap();
            let (a, b) = (first.await.unwrap(), second.await.unwrap());
            if index < 3 { (a, b) } else { (b, a) }
        };
        let a = proof(&live, "request").await;
        let b = proof(&live, "request").await;
        let ((x, a), (y, b)) = pair(a, PATH, b).await;
        assert_eq!((x, y), (200, 200));
        assert_eq!(a, b);
        assert_eq!(active(&pool).await, 1);
        ready(&pool).await;
        sqlx::query("UPDATE email_challenges SET created_at=created_at-interval '2 hours'")
            .execute(&pool)
            .await
            .unwrap();
        let finish = proof(&live, "complete").await;
        let (path, rival) = match race {
            "rotate" => {
                let setup=ok(&live,FACTOR,json!({"operation":"rotate","credential":token,"password":PASSWORD,"factor":recovery(&codes[0])})).await;
                (
                    FACTOR,
                    json!({"operation":"confirm","credential":token,"code":digits(setup["key"].as_str().unwrap(),counter())}),
                )
            }
            "complete" => (PATH, proof(&live, "complete").await),
            _ => (PATH, json!({"operation":"cancel","credential":token})),
        };
        let ((x, _), (y, _)) = pair(finish, path, rival).await;
        assert_eq!(
            usize::from(x == 200) + usize::from(y == 200),
            1,
            "{race}: {x} {y}"
        );
        assert_eq!(active(&pool).await, 0);
        assert_eq!(
            factors(&pool).await,
            i64::from(race != "complete" && y == 200)
        );
        assert_eq!(
            count(&pool, "SELECT count(*) FROM account_recovery_codes").await,
            10 * factors(&pool).await
        );
        sqlx::raw_sql(
            "TRUNCATE accounts,security_notices,email_challenges,password_login_attempts CASCADE",
        )
        .execute(&pool)
        .await
        .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn upgrade_preserves_an_enrolled_account_and_pending_login(pool: PgPool) {
    // Registration uses the current mail worker. Create the account before
    // security_notices exists, then enroll and start a pending login on the
    // previous release, without starting a newer worker against its schema.
    MIGRATOR.run_to(20261228010000, &pool).await.unwrap();
    let (live, token) = fresh(&pool).await;
    MIGRATOR.run_to(20261231000000, &pool).await.unwrap();
    let (_, codes) = enroll(&live, &token).await;
    let login = pending(&live).await;
    let snapshot = async || {
        sqlx::query_scalar::<_,String>("SELECT jsonb_build_array(
        (SELECT jsonb_agg(a) FROM accounts a),
        (SELECT jsonb_agg(t) FROM account_totp t),
        (SELECT jsonb_agg(c ORDER BY c::text) FROM account_recovery_codes c),
        (SELECT jsonb_agg(s) FROM sessions s),
        (SELECT jsonb_agg(to_jsonb(p)-'issued_at') FROM second_factor_challenges p),
        (SELECT jsonb_agg(to_jsonb(n)-'first_attempt_at'-'recovery_origin'-'recovery_id'-'recovery_version')
            FROM security_notices n)
    )::text").fetch_one(&pool).await.unwrap()
    };
    let before = snapshot().await;
    assert_eq!(migrate(&pool).await.unwrap().applied, [20261231010000]);
    assert!(before == snapshot().await);
    ok(&live, FACTOR, complete(&login, recovery(&codes[0]))).await;
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn removal_and_audit_are_atomic_and_retry_safe(pool: PgPool) {
    use vink_identity::accounts::{Removal, remove_two_factor};
    let (live, token) = fresh(&pool).await;
    enroll(&live, &token).await;
    start(&live).await;
    let owner: Uuid = sqlx::query_scalar("SELECT id FROM accounts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(remove_two_factor(&pool, owner, " ").await.is_err());
    assert!(matches!(
        remove_two_factor(&pool, Uuid::now_v7(), "INC-1470").await,
        Ok(Removal::Unknown)
    ));
    sqlx::query("ALTER TABLE factor_removal_audit ADD CONSTRAINT reject_audit CHECK (false)")
        .execute(&pool)
        .await
        .unwrap();
    assert!(remove_two_factor(&pool, owner, "INC-1470").await.is_err());
    assert_eq!((factors(&pool).await, active(&pool).await), (1, 1));
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM sessions WHERE revoked_at IS NULL"
        )
        .await,
        1
    );
    sqlx::query("ALTER TABLE factor_removal_audit DROP CONSTRAINT reject_audit")
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        remove_two_factor(&pool, owner, "INC-1470").await,
        Ok(Removal::Removed { revoked: 1, .. })
    ));
    assert!(matches!(
        remove_two_factor(&pool, owner, "INC-1470").await,
        Ok(Removal::Unchanged)
    ));
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_recovery_codes").await,
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM sessions WHERE revoked_at IS NULL"
        )
        .await,
        0
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM second_factor_challenges").await,
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM factor_removal_audit WHERE reason='INC-1470'"
        )
        .await,
        1
    );
    drain(&live).await;
    assert_eq!(notice(&live, "recovery_requested").len(), 1);
    assert_eq!(notice(&live, "operator_removed").len(), 1);
    assert!(notice(&live, "recovery_reminder").is_empty());
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn recovery_mail_checks_the_key_material_before_handoff(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    enroll(&live, &token).await;
    drain(&live).await;
    start(&live).await;
    let wrong = Worker::new(
        pool.clone(),
        Arc::new(LocalOutbox::open(&live.dir.join("outbox")).unwrap()),
        DeliveryPolicy::default(),
        Arc::new(Notify::new()),
    )
    .with_factor_keys(keys(&[(1, 72)]));
    // Simulate a restart with a different key under the same version.
    let result = wrong.run_once().await;
    assert!(notice(&live, "recovery_requested").is_empty());
    assert!(result.is_err());
    assert_eq!(count(&pool, "SELECT count(*) FROM security_notices WHERE event='recovery_requested' AND finished_at IS NULL").await, 1);
    sqlx::query(
        "UPDATE security_notices SET due_at=clock_timestamp() WHERE event='recovery_requested'",
    )
    .execute(&pool)
    .await
    .unwrap();
    drain(&live).await;
    let messages = notice(&live, "recovery_requested");
    assert_eq!(messages.len(), 1);
    let (_, key) = messages[0].trim_end().rsplit_once('#').unwrap();
    let stop = json!({"operation":"cancel","cancel_key":key});
    assert_eq!(ok(&live, PATH, stop).await["outcome"], "cancelled");
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn recovery_mail_never_says_the_wait_is_about_to_end_after_it_ended(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    enroll(&live, &token).await;
    start(&live).await;
    drain(&live).await;
    ready(&pool).await;
    sqlx::query(
        "UPDATE security_notices SET due_at=clock_timestamp()-interval '24 hours'
                 WHERE event='recovery_reminder'",
    )
    .execute(&pool)
    .await
    .unwrap();
    drain(&live).await;
    assert!(notice(&live, "recovery_reminder").is_empty());
    assert_eq!(count(&pool, "SELECT count(*) FROM security_notices WHERE event='recovery_reminder' AND finished_at IS NOT NULL AND NOT delivered").await, 1);
    assert_eq!((active(&pool).await, factors(&pool).await), (1, 1));
}
