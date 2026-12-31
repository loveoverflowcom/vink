//! Real Unix socket, PostgreSQL, local mail and the loopback OIDC issuer.
use super::*;
use time::OffsetDateTime;
use vink_identity::accounts::{disable_account, enable_account};
use vink_identity::factor_keys::FactorKeys;
use vink_identity::password::{Password, Username};
use vink_identity::persistence::{MIGRATOR, migrate};

const FACTOR: &str = "/identity/v1/second-factor";
const LOGIN: &str = "/identity/v1/password/sign-in";
const DELETE: &str = "/identity/v1/account-deletion/confirm";
const PASSWORD: &str = "fixture-test-factor-2026";
const USER: &str = "factor_test";
const DOWN: &str = concat!(
    include_str!("../../migrations-rollback/20261231010000_factor_recovery.down.sql"),
    "\n",
    include_str!("../../migrations-rollback/20261231000000_second_factor.down.sql")
);

fn keys(versions: &[(i32, u8)]) -> FactorKeys {
    let path = std::env::temp_dir().join(format!("vink-keys-{}", Uuid::now_v7()));
    let body = versions
        .iter()
        .map(|(version, n)| format!("{version}:{}\n", data_encoding::BASE64.encode(&[*n; 32])))
        .collect::<String>();
    std::fs::write(&path, body).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(FactorKeys::load(&path).is_none());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let ring = FactorKeys::load(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    ring
}
fn counter() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp() / 30
}
fn digits(seed: &str, step: i64) -> String {
    use ring::hmac;
    let key = hmac::Key::new(
        hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY,
        &data_encoding::BASE32_NOPAD.decode(seed.as_bytes()).unwrap(),
    );
    let mac = hmac::sign(&key, &step.to_be_bytes());
    let offset = usize::from(mac.as_ref()[19] % 16);
    let number = mac.as_ref()[offset..offset + 4]
        .iter()
        .fold(0_u32, |acc, b| acc * 256 + u32::from(*b));
    format!("{:06}", (number & 0x7fff_ffff) % 1_000_000)
}
fn totp(key: &str) -> Value {
    json!({"method":"totp","code":digits(key,counter())})
}
fn recovery(code: &str) -> Value {
    json!({"method":"recovery_code","code":code})
}
fn complete(p: &Value, factor: Value) -> Value {
    json!({"operation":"complete","challenge":p["challenge"],"factor":factor})
}
fn login() -> Value {
    json!({"username":USER,"password":PASSWORD})
}
async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}
async fn sessions(pool: &PgPool) -> i64 {
    count(pool, "SELECT count(*) FROM sessions").await
}
async fn notices(pool: &PgPool) -> i64 {
    count(pool, "SELECT count(*) FROM security_notices").await
}
async fn fresh(pool: &PgPool) -> (Live, String) {
    let live = Live::with_keys(pool.clone(), None, keys(&[(1, 71)])).await;
    let store = AccountStore::new(pool.clone(), Policy::default(), Arc::new(Notify::new()));
    let session = crate::registration::register(
        pool,
        &store,
        &Username::parse(USER).unwrap(),
        &Password::parse(PASSWORD).unwrap(),
    )
    .await
    .unwrap()
    .unwrap();
    (live, session.credential.encode())
}
async fn ok(live: &Live, path: &str, req: Value) -> Value {
    let (status, answer) = live.json(path, req).await;
    assert_eq!(status, 200, "{} {}", path, answer["error"]["code"]);
    answer
}
async fn begin(live: &Live, token: &str) -> String {
    let setup = ok(
        live,
        FACTOR,
        json!({"operation":"begin","credential":token,"password":PASSWORD}),
    )
    .await;
    assert_eq!(setup["outcome"], "setup");
    setup["key"].as_str().unwrap().to_owned()
}
async fn confirm(live: &Live, token: &str, key: &str) -> Value {
    let req = json!({"operation":"confirm","credential":token,"code":digits(key,counter()-1)});
    let (status, answer) = live.json(FACTOR, req).await;
    // A real RFC step may turn during the socket exchange.
    if status == 422 {
        return ok(
            live,
            FACTOR,
            json!({"operation":"confirm","credential":token,"code":digits(key,counter()-1)}),
        )
        .await;
    }
    assert_eq!(status, 200);
    answer
}
async fn enroll(live: &Live, token: &str) -> (String, Vec<String>) {
    let key = begin(live, token).await;
    let answer = confirm(live, token, &key).await;
    assert_eq!(answer["outcome"], "codes");
    let codes: Vec<String> = serde_json::from_value(answer["recovery_codes"].clone()).unwrap();
    assert_eq!(codes.len(), 10);
    (key, codes)
}
async fn pending(live: &Live) -> Value {
    let p = ok(live, LOGIN, login()).await;
    assert_eq!(p["outcome"], "second_factor_required");
    assert_eq!(p["methods"], json!(["totp", "recovery_code"]));
    assert!(p["session"].is_null());
    p
}
async fn email(pool: &PgPool) -> String {
    sqlx::query_scalar("SELECT address FROM account_emails")
        .fetch_one(pool)
        .await
        .unwrap()
}
async fn mail(live: &Live, path: &str, req: Value) -> (String, String) {
    let (status, answer) = live.json(path, req).await;
    assert!(status == 202 || status == 200, "{path} {status}");
    let handle = answer["challenge"].as_str().unwrap().to_owned();
    let code = live.mailed_code(&handle).await;
    (handle, code)
}
async fn blocked(lock: &mut sqlx::PgConnection, n: i64) {
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            sqlx::query("SELECT pg_stat_clear_snapshot()")
                .execute(&mut *lock)
                .await
                .unwrap();
            let waiters: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname=current_database() AND cardinality(pg_blocking_pids(pid))>0",
            )
            .fetch_one(&mut *lock)
            .await
            .unwrap();
            if waiters >= n {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("database transactions must overlap");
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn setup_confirm_replay_rotate_disable_and_replace(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    let old = begin(&live, &token).await;
    assert_eq!(count(&pool,"SELECT count(*) FROM totp_setups WHERE expires_at BETWEEN now()+interval '29 minutes' AND now()+interval '30 minutes'").await,1);
    assert_eq!(
        live.json(
            FACTOR,
            json!({"operation":"confirm","credential":token,"code":"wrong"})
        )
        .await
        .0,
        422
    );
    ok(
        &live,
        FACTOR,
        json!({"operation":"cancel_setup","credential":token}),
    )
    .await;
    assert_eq!(
        live.json(
            FACTOR,
            json!({"operation":"confirm","credential":token,"code":digits(&old,counter())})
        )
        .await
        .0,
        409
    );
    let old = begin(&live, &token).await;
    sqlx::query("UPDATE totp_setups SET expires_at=clock_timestamp()")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        live.json(
            FACTOR,
            json!({"operation":"confirm","credential":token,"code":digits(&old,counter())})
        )
        .await
        .0,
        409
    );
    let other = ok(&live, LOGIN, login()).await;
    assert!(live.verified(&other).await);
    let (key, codes) = enroll(&live, &token).await;
    assert!(!live.verified(&other).await);
    assert_eq!(notices(&pool).await, 1);
    let info = ok(
        &live,
        FACTOR,
        json!({"operation":"status","credential":token}),
    )
    .await;
    assert_eq!(info["remaining"], 10);
    assert_eq!(info["has_password"], true);
    assert!(info["enabled_at"].is_string());
    assert!(info.get("key").is_none() && info.get("recovery_codes").is_none());
    let cancelled = pending(&live).await;
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM second_factor_challenges
        WHERE expires_at BETWEEN clock_timestamp()+interval '290 seconds'
        AND clock_timestamp()+interval '5 minutes'"
        )
        .await,
        1
    );
    let cancel = json!({"operation":"cancel","challenge":cancelled["challenge"]});
    assert_eq!(ok(&live, FACTOR, cancel).await["outcome"], "completed");
    assert_eq!(
        live.json(FACTOR, complete(&cancelled, recovery(&codes[0])))
            .await
            .0,
        409
    );
    assert_eq!(notices(&pool).await, 1);
    assert_eq!(
        live.json(
            FACTOR,
            json!({"operation":"confirm","credential":token,"code":digits(&key,counter())})
        )
        .await
        .0,
        409
    );
    let last = count(&pool, "SELECT last_step FROM account_totp").await;
    let pending1 = pending(&live).await;
    let (status, res) = live
        .json(
            FACTOR,
            complete(&pending1, json!({"method":"totp","code":digits(&key,last)})),
        )
        .await;
    assert!(status == 422 || res["outcome"] == "already_used");
    for op in ["rotate", "disable", "regenerate"] {
        for req in [
            json!({"operation":op,"credential":token,"password":PASSWORD}),
            json!({"operation":op,"credential":token,"factor":recovery(&codes[0])}),
        ] {
            assert_eq!(live.json(FACTOR, req).await.0, 422);
        }
    }
    assert_eq!(notices(&pool).await, 1);
    let rotate=ok(&live,FACTOR,json!({"operation":"rotate","credential":token,"password":PASSWORD,"factor":recovery(&codes[0])})).await;
    let key2 = rotate["key"].as_str().unwrap();
    let earlier = ok(&live, FACTOR, complete(&pending1, totp(&key))).await;
    assert!(live.verified(&earlier).await);
    let stale = pending(&live).await;
    assert_eq!(confirm(&live, &token, key2).await["outcome"], "completed");
    assert!(!live.verified(&earlier).await);
    assert_eq!(
        live.json(FACTOR, complete(&stale, recovery(&codes[1])))
            .await
            .0,
        409
    );
    let p = pending(&live).await;
    assert_eq!(live.json(FACTOR, complete(&p, totp(&key))).await.0, 422);
    let earlier = ok(
        &live,
        FACTOR,
        complete(&p, recovery(&codes[1].to_uppercase().replace('-', " "))),
    )
    .await;
    assert_eq!(earlier["remaining"], 8);
    let replaced=ok(&live,FACTOR,json!({"operation":"regenerate","credential":token,"password":PASSWORD,"factor":totp(key2)})).await;
    let new = replaced["recovery_codes"][0].as_str().unwrap();
    let stale = pending(&live).await;
    assert_eq!(
        live.json(FACTOR, complete(&stale, recovery(&codes[2])))
            .await
            .0,
        422
    );
    ok(&live,FACTOR,json!({"operation":"disable","credential":token,"password":PASSWORD,"factor":recovery(new)})).await;
    assert_eq!(notices(&pool).await, 7);
    assert_eq!(
        live.json(FACTOR, complete(&stale, recovery(new))).await.0,
        409
    );
    assert!(!live.verified(&earlier).await);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_recovery_codes").await,
        0
    );
    assert_eq!(ok(&live, LOGIN, login()).await["outcome"], "authenticated");
    let (_, next) = enroll(&live, &token).await;
    assert!(next != codes);
    let pending = pending(&live).await;
    assert_eq!(
        live.json(FACTOR, complete(&pending, recovery(new))).await.0,
        422
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn contention_two_connections_shared_budget_and_expiry(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    let (key, codes) = enroll(&live, &token).await;
    let live = Arc::new(live);
    for input in [totp(&key), recovery(&codes[0]), recovery(&codes[1])] {
        let a = pending(&live).await;
        let b = pending(&live).await;
        let mut lock = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM accounts FOR UPDATE")
            .execute(&mut *lock)
            .await
            .unwrap();
        let call = |p: Value| {
            let live = live.clone();
            let body = complete(&p, input.clone());
            tokio::spawn(async move { live.json(FACTOR, body).await })
        };
        let (one, two) = (call(a), call(b));
        blocked(&mut lock, 2).await;
        lock.commit().await.unwrap();
        let successes = [one.await.unwrap(), two.await.unwrap()]
            .into_iter()
            .filter(|(_, v)| v["outcome"] == "authenticated")
            .count();
        assert_eq!(successes, 1);
    }
    assert_eq!(sessions(&pool).await, 4);
    assert_eq!(notices(&pool).await, 3);
    sqlx::query("UPDATE second_factor_attempts SET attempted_at=now()-interval '16 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    let p = pending(&live).await;
    let mut lock = pool.begin().await.unwrap();
    sqlx::query("UPDATE second_factor_challenges SET expires_at=clock_timestamp()")
        .execute(&mut *lock)
        .await
        .unwrap();
    let racing = live.clone();
    let call = tokio::spawn(async move { racing.json(FACTOR, complete(&p, totp(&key))).await });
    blocked(&mut lock, 1).await;
    lock.commit().await.unwrap();
    assert_eq!(call.await.unwrap().0, 409);
    let mut tasks = Vec::new();
    let mut challenges = Vec::new();
    for _ in 0..4 {
        challenges.push(pending(&live).await);
    }
    let mut lock = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM accounts FOR UPDATE")
        .execute(&mut *lock)
        .await
        .unwrap();
    for i in 0..20 {
        let req = complete(
            &challenges[i / 5],
            if i % 2 == 0 {
                recovery("bad")
            } else {
                json!({"method":"totp","code":"9999999"})
            },
        );
        let live = live.clone();
        tasks.push(tokio::spawn(async move { live.json(FACTOR, req).await.0 }));
    }
    blocked(&mut lock, 2).await;
    lock.commit().await.unwrap();
    let mut throttled = 0;
    for task in tasks {
        match task.await.unwrap() {
            429 => throttled += 1,
            409 | 422 => {}
            other => panic!("invalid status {other}"),
        }
    }
    assert_eq!(throttled, 10);
    assert_eq!(count(&pool,"SELECT sum(failures)::bigint FROM second_factor_challenges WHERE expires_at>clock_timestamp()").await,10);
    let correct = complete(&pending(&live).await, recovery(&codes[3]));
    assert_eq!(live.json(FACTOR, correct.clone()).await.0, 429);
    sqlx::query("UPDATE second_factor_attempts SET attempted_at=now()-interval '16 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(ok(&live, FACTOR, correct).await["outcome"], "authenticated");
    let p = pending(&live).await;
    for i in 1..=5 {
        assert_eq!(
            live.json(FACTOR, complete(&p, recovery("bad"))).await.0,
            if i < 5 { 422 } else { 409 }
        )
    }
    assert_eq!(
        live.json(FACTOR, complete(&p, recovery(&codes[4]))).await.0,
        409
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn google_links_only_after_commit_and_expires_under_lock(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    let (key, codes) = enroll(&live, &token).await;
    let address = email(&pool).await;
    let link = async || {
        let attempt = live.start().await;
        let code = live.approve(&attempt, "Sub-Factor", gmail(&address));
        let (_, confirm) = live.complete(&attempt, &code).await;
        assert_eq!(confirm["outcome"], "confirm_required");
        let challenge = confirm["challenge"].as_str().unwrap();
        let otp = live.mailed_code(challenge).await;
        sqlx::query("UPDATE external_sign_ins SET expires_at=clock_timestamp()+interval '1 minute' WHERE cancelled_at IS NULL AND issued_session_id IS NULL AND expires_at>clock_timestamp()").execute(&pool).await.unwrap();
        let answer = ok(
            &live,
            LINK,
            json!({"handle":attempt.handle,"challenge":challenge,"code":otp}),
        )
        .await;
        assert_eq!(answer["outcome"], "second_factor_required");
        assert_eq!(
            count(&pool, "SELECT count(*) FROM account_external_identities").await,
            0
        );
        assert_eq!(sessions(&pool).await, 1);
        assert_eq!(count(&pool,"SELECT count(*) FROM second_factor_challenges c JOIN external_sign_ins s ON s.id=c.sign_in_id WHERE c.expires_at>s.expires_at AND s.expires_at>clock_timestamp()").await,0);
        answer
    };
    let expired = link().await;
    sqlx::query("UPDATE external_sign_ins SET expires_at=created_at+interval '1 microsecond'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        live.json(FACTOR, complete(&expired, totp(&key))).await.0,
        409
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_external_identities").await,
        0
    );
    let p = link().await;
    sqlx::raw_sql("CREATE FUNCTION abort_issue() RETURNS trigger LANGUAGE plpgsql AS $$BEGIN RAISE EXCEPTION 'fixture';END$$;
        CREATE CONSTRAINT TRIGGER abort_issue AFTER INSERT ON sessions DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION abort_issue()").execute(&pool).await.unwrap();
    let req = complete(&p, recovery(&codes[0]));
    assert_eq!(live.json(FACTOR, req.clone()).await.0, 503);
    assert_eq!((sessions(&pool).await, notices(&pool).await), (1, 1));
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_external_identities").await,
        0
    );
    sqlx::query("DROP TRIGGER abort_issue ON sessions")
        .execute(&pool)
        .await
        .unwrap();
    let signed = ok(&live, FACTOR, req).await;
    assert!(live.verified(&signed).await);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_external_identities").await,
        1
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM external_sign_ins WHERE issued_session_id IS NOT NULL"
        )
        .await,
        1
    );
    let (_, linked) = live.sign_in("Sub-Factor", json!({})).await;
    assert_eq!(linked["outcome"], "second_factor_required");
    assert_eq!(sessions(&pool).await, 2);
    assert!(
        live.verified(&ok(&live, FACTOR, complete(&linked, totp(&key))).await)
            .await
    );
    let attempt = live.start().await;
    let code = live.approve(&attempt, "Sub-Factor", json!({}));
    let (_, p) = live.complete(&attempt, &code).await;
    live.cancel(&attempt.handle).await;
    assert_eq!(
        live.json(FACTOR, complete(&p, recovery(&codes[1]))).await.0,
        409
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn staff_login_and_reauth_bind_session_without_mail(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    let (_, codes) = enroll(&live, &token).await;
    let before = count(&pool, "SELECT count(*) FROM mail_deliveries").await;
    let req = rpc_pb::SignInPasswordRequest {
        purpose: Some(rpc_pb::SessionPurpose::Staff as i32),
        username: Some(USER.into()),
        password: Some(PASSWORD.into()),
        ..Default::default()
    };
    let (status, p): (_, rpc_pb::PendingFactorResponse) = live.proto(LOGIN, req).await;
    assert_eq!(status, 200);
    let p = p.second_factor_required.unwrap();
    assert_eq!(p.purpose, rpc_pb::SessionPurpose::Staff as i32);
    let request = rpc_pb::FactorRequest {
        operation: "complete".into(),
        challenge: Some(p.challenge),
        factor: Some(rpc_pb::FactorInput {
            method: "recovery_code".into(),
            code: codes[0].clone(),
        }),
        ..Default::default()
    };
    let (status, answer): (_, rpc_pb::FactorResponse) = live.proto(FACTOR, request).await;
    assert_eq!(status, 200);
    assert_eq!(answer.factors, ["password", "recovery_code"]);
    let staff = answer.session.unwrap().credential;
    let verify = ok(&live, VERIFY, json!({"credential":staff,"purpose":"staff"})).await;
    assert_eq!(verify["session"]["second_factor"], "recovery_code");
    let req = json!({"credential":staff,"password":PASSWORD});
    let path = "/identity/v1/password/staff-reauthentication";
    let p = ok(&live, path, req.clone()).await;
    let fresh = ok(&live, path, req.clone()).await;
    let mut body = complete(&p, recovery(&codes[1]));
    body["credential"] = json!(staff);
    assert_eq!(live.json(FACTOR, body).await.0, 409);
    let mut body = complete(&fresh, recovery(&codes[1]));
    assert_eq!(live.json(FACTOR, body.clone()).await.0, 409);
    body["credential"] = json!(token);
    assert_eq!(live.json(FACTOR, body.clone()).await.0, 409);
    body["credential"] = json!(staff);
    let accepted = ok(&live, FACTOR, body).await;
    assert_eq!(accepted["factors"], json!(["password", "recovery_code"]));
    assert_eq!(accepted["session"]["purpose"], "staff");
    // The App's last-seat flow requires the same fresh, session-bound Staff proof.
    let mut last_seat = req;
    last_seat["username"] = json!(USER);
    let p = ok(&live, path, last_seat).await;
    let mut body = complete(&p, recovery(&codes[1]));
    body["credential"] = json!(staff);
    assert_eq!(live.json(FACTOR, body.clone()).await.0, 422);
    body["factor"] = recovery(&codes[2]);
    let proof = ok(&live, FACTOR, body).await;
    assert_eq!(proof["remaining"], 7);
    assert_eq!(proof["subject"], verify["subject"]);
    assert_eq!(proof["session"]["purpose"], "staff");
    // last_seat_proof immediately revokes this separate session before applying the intent.
    let issued = proof["session"]["credential"].clone();
    let result = ok(
        &live,
        "/identity/v1/sessions/revoke",
        json!({"credential":issued,"purpose":"staff"}),
    )
    .await;
    assert_eq!(result["revoked"], true);
    let original = ok(&live, VERIFY, json!({"credential":staff,"purpose":"staff"})).await;
    assert_eq!(original["outcome"], "authenticated");
    assert_eq!(
        count(&pool, "SELECT count(*) FROM mail_deliveries").await,
        before
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn mailbox_login_change_and_disabled_anonymous_deletion(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    let (key, codes) = enroll(&live, &token).await;
    let address = email(&pool).await;
    let (challenge, otp) = mail(
        &live,
        "/identity/v1/sign-in/challenges",
        json!({"email":address}),
    )
    .await;
    let login = ok(
        &live,
        "/identity/v1/sign-in/complete",
        json!({"challenge":challenge,"code":otp}),
    )
    .await;
    assert_eq!(login["outcome"], "second_factor_required");
    assert_eq!(sessions(&pool).await, 1);
    assert!(
        live.verified(&ok(&live, FACTOR, complete(&login, recovery(&codes[0]))).await)
            .await
    );
    let stale = pending(&live).await;
    let new = "second@vi-du.vn";
    let (challenge, otp) = mail(
        &live,
        "/identity/v1/email-change/challenges",
        json!({"email":new,"credential":token}),
    )
    .await;
    let mut req = json!({"credential":token,"challenge":challenge,"code":otp});
    let path = "/identity/v1/email-change/complete";
    for proof in [Value::Null, recovery(&codes[1])] {
        req["factor"] = proof;
        assert_eq!(ok(&live, path, req.clone()).await["outcome"], "rejected");
        assert_eq!(email(&pool).await, address);
    }
    req["factor"] = totp(&key);
    assert_eq!(ok(&live, path, req).await["outcome"], "changed");
    assert_eq!(email(&pool).await, new);
    assert_eq!(
        live.json(FACTOR, complete(&stale, recovery(&codes[1])))
            .await
            .0,
        409
    );
    let account: Uuid = sqlx::query_scalar("SELECT id FROM accounts")
        .fetch_one(&pool)
        .await
        .unwrap();
    let p = pending(&live).await;
    disable_account(&pool, account).await.unwrap();
    enable_account(&pool, account).await.unwrap();
    assert_eq!(
        live.json(FACTOR, complete(&p, recovery(&codes[1]))).await.0,
        409
    );
    disable_account(&pool, account).await.unwrap();
    let req =
        json!({"method":"password","email":new,"password":PASSWORD,"operation_id":Uuid::now_v7()});
    assert_eq!(live.json(DELETE, req).await.0, 422);
    for factor in [Value::Null, recovery(&codes[1])] {
        let (handle, otp) = mail(
            &live,
            "/identity/v1/account-deletion/challenges",
            json!({"email":new}),
        )
        .await;
        let req = json!({"method":"email_code","challenge":handle,"code":otp,"operation_id":Uuid::now_v7(),"factor":factor});
        assert_eq!(
            live.json(DELETE, req).await.0,
            if factor.is_null() { 422 } else { 200 }
        );
    }
    assert_eq!(count(&pool, "SELECT count(*) FROM account_totp").await, 0);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM account_recovery_codes").await,
        0
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM second_factor_challenges").await,
        0
    );
    assert_eq!(count(&pool, "SELECT count(*) FROM totp_setups").await, 0);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM account_deletions WHERE second_factor='recovery_code'"
        )
        .await,
        1
    );
}

#[cfg(feature = "recovery-fixture")]
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn password_reset_does_not_bypass_factor_and_deletion_fences_waiter(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    let (key, codes) = enroll(&live, &token).await;
    let initial = factor_recovery::start(&live).await;
    let p = pending(&live).await;
    let (challenge, code) = mail(
        &live,
        "/identity/v1/password/reset/challenges",
        json!({"email":email(&pool).await}),
    )
    .await;
    let new = "password-change-test-only";
    // Reset owns the account lock and waits for the reset proof. Completion queues behind it.
    let live = Arc::new(live);
    let mut lock = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM email_challenges WHERE purpose='reset_password' FOR UPDATE")
        .execute(&mut *lock)
        .await
        .unwrap();
    let caller = live.clone();
    let reset = tokio::spawn(async move {
        caller.exchange(
            "POST", "/identity/v1/password/reset/complete", "application/json",
            json!({"challenge":challenge,"code":code,"password":new,"operation_id":Uuid::now_v7()})
                .to_string().as_bytes()
        ).await.0
    });
    blocked(&mut lock, 1).await;
    let caller = live.clone();
    let input = complete(&p, recovery(&codes[0]));
    let waiting = tokio::spawn(async move { caller.json(FACTOR, input).await.0 });
    blocked(&mut lock, 2).await;
    lock.commit().await.unwrap();
    assert_eq!(reset.await.unwrap(), 204);
    assert_eq!(waiting.await.unwrap(), 409);
    assert_eq!(notices(&pool).await, 3);
    let p = ok(&live, LOGIN, json!({"username":USER,"password":new})).await;
    let after = ok(
        &live,
        factor_recovery::PATH,
        json!({"operation":"status","pending":p["challenge"]}),
    )
    .await;
    assert_eq!(after, initial);
    assert_eq!(p["outcome"], "second_factor_required");
    let req = json!({"method":"password","username":USER,"password":new,"operation_id":Uuid::now_v7(),"factor":totp(&key)});
    // Fence the legacy deletion receipt INSERT after verification, then queue a real RPC.
    let mut lock = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE account_deletions IN SHARE MODE")
        .execute(&mut *lock)
        .await
        .unwrap();
    let caller = live.clone();
    let deletion = tokio::spawn(async move { caller.json(DELETE, req).await.0 });
    blocked(&mut lock, 1).await;
    let waiting =
        tokio::spawn(async move { live.json(FACTOR, complete(&p, recovery(&codes[0]))).await.0 });
    blocked(&mut lock, 2).await;
    lock.commit().await.unwrap();
    assert_eq!(deletion.await.unwrap(), 200);
    assert_eq!(waiting.await.unwrap(), 409);
    assert_eq!(notices(&pool).await, 4);
    assert_eq!(sessions(&pool).await, 0);
}

#[sqlx::test(migrations = false)]
async fn migration_preserves_credentials_and_guard_stops_downgrade(pool: PgPool) {
    MIGRATOR.run_to(20261228010000, &pool).await.unwrap();
    let (live, token) = fresh(&pool).await;
    let inventory = async || {
        sqlx::query_scalar::<_,String>("SELECT to_jsonb(row)::text FROM (
        SELECT a.id,a.created_at,e.address,p.password_hash,p.version,s.id AS session_id,s.token_hash,s.created_at AS issued,s.expires_at
        FROM accounts a JOIN account_emails e ON e.account_id=a.id JOIN account_passwords p ON p.account_id=a.id JOIN sessions s ON s.account_id=a.id) row").fetch_one(&pool).await.unwrap()
    };
    let before = inventory().await;
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [20261231000000, 20261231010000]
    );
    assert_eq!(inventory().await, before);
    assert_eq!(ok(&live, LOGIN, login()).await["outcome"], "authenticated");
    let id: Uuid = sqlx::query_scalar("SELECT id FROM accounts")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (key, _) = enroll(&live, &token).await;
    for old in [
        "INSERT INTO sessions (id,account_id,token_hash,expires_at) VALUES(gen_random_uuid(),$1,decode(repeat('21',32),'hex'),now()+interval '30 days')",
        "INSERT INTO sessions (id,account_id,token_hash,expires_at,purpose) VALUES(gen_random_uuid(),$1,decode(repeat('22',32),'hex'),now()+interval '8 hours','staff')",
        "INSERT INTO account_deletions (account_id,operation_id) VALUES ($1,gen_random_uuid()) ON CONFLICT DO NOTHING",
        "UPDATE account_emails SET address='other@vi-du.vn',generation=generation+1 WHERE account_id=$1",
    ] {
        assert!(
            sqlx::query(old)
                .bind(id)
                .execute(&pool)
                .await
                .unwrap_err()
                .to_string()
                .contains("second factor required")
        );
    }
    assert!(
        sqlx::raw_sql(DOWN)
            .execute(&pool)
            .await
            .unwrap_err()
            .to_string()
            .contains("active second factors")
    );
    ok(
        &live,
        FACTOR,
        json!({"operation":"disable","credential":token,"password":PASSWORD,"factor":totp(&key)}),
    )
    .await;
    assert!(
        sqlx::raw_sql(DOWN)
            .execute(&pool)
            .await
            .unwrap_err()
            .to_string()
            .contains("drain security notices")
    );
    while live.worker.run_once().await.unwrap() > 0 {}
    sqlx::raw_sql(DOWN).execute(&pool).await.unwrap();
    assert_eq!(count(&pool, "SELECT count(*) FROM sessions").await, 2);
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [20261231000000, 20261231010000]
    );
    assert_eq!(ok(&live, LOGIN, login()).await["outcome"], "authenticated");
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn key_rotation_dump_corruption_and_outbox_restart(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    let (key, codes) = enroll(&live, &token).await;
    let rows: Vec<String> =
        sqlx::query_scalar("SELECT tablename::text FROM pg_tables WHERE schemaname='public'")
            .fetch_all(&pool)
            .await
            .unwrap();
    for table in rows {
        assert!(table.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        let data: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT to_jsonb(t)::text FROM {table} t"
        )))
        .fetch_all(&pool)
        .await
        .unwrap();
        for row in data {
            assert!(
                !row.contains(&key)
                    && !row.contains(&token)
                    && !row.contains(
                        &data_encoding::HEXLOWER
                            .encode(&data_encoding::BASE32_NOPAD.decode(key.as_bytes()).unwrap())
                    )
            );
            for code in &codes {
                assert!(!row.contains(code) && !row.contains(&code.replace('-', "")));
            }
        }
    }
    assert_eq!(count(&pool,"SELECT count(DISTINCT split_part(verifier,'$',5)) FROM account_recovery_codes WHERE verifier LIKE '$argon2id$%'").await,10);
    let store = AccountStore::new(pool.clone(), Policy::default(), Arc::new(Notify::new()));
    while live.worker.run_once().await.unwrap() > 0 {}
    let other = crate::registration::register(
        &pool,
        &store,
        &Username::parse("other_user").unwrap(),
        &Password::parse(PASSWORD).unwrap(),
    )
    .await
    .unwrap()
    .unwrap();
    let other_req = json!({"username":"other_user","password":PASSWORD});
    for ring in [FactorKeys::default(), keys(&[(1, 72)])] {
        let broken = Live::with_keys(pool.clone(), None, ring).await;
        let mut wrong = login();
        wrong["password"] = json!("wrong");
        let mut control = other_req.clone();
        control["password"] = json!("wrong");
        assert_eq!(
            broken.json(LOGIN, wrong).await,
            broken.json(LOGIN, control).await
        );
        assert_eq!(broken.json(LOGIN, login()).await.0, 503);
        assert_eq!(
            ok(&broken, LOGIN, other_req.clone()).await["outcome"],
            "authenticated"
        );
        let req = complete(&pending(&live).await, recovery(&codes[0]));
        assert_eq!(broken.json(FACTOR, req).await.0, 503);
    }
    let rotated = Live::with_keys(pool.clone(), None, keys(&[(1, 71), (2, 72)])).await;
    let p = pending(&rotated).await;
    assert!(
        rotated
            .verified(&ok(&rotated, FACTOR, complete(&p, totp(&key))).await)
            .await
    );
    // The pending seed uses version 2. Confirm still needs version 1 for the active factor.
    let setup = ok(
        &rotated,
        FACTOR,
        json!({"operation":"rotate","credential":token,
        "password":PASSWORD,"factor":recovery(&codes[0])}),
    )
    .await;
    let lost_old = Live::with_keys(pool.clone(), None, keys(&[(2, 72)])).await;
    let req = json!({"operation":"confirm","credential":token,"code":digits(setup["key"].as_str().unwrap(),counter())});
    assert_eq!(lost_old.json(FACTOR, req).await.0, 503);
    ok(
        &rotated,
        FACTOR,
        json!({"operation":"cancel_setup","credential":token}),
    )
    .await;
    let _ = enroll(&rotated, &other.credential.encode()).await;
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM account_totp WHERE key_version=2"
        )
        .await,
        1
    );
    sqlx::query("UPDATE account_totp SET ciphertext=(SELECT ciphertext FROM account_totp WHERE key_version=1),key_version=1 WHERE account_id=$1")
        .bind(other.account_id).execute(&pool).await.unwrap();
    assert_eq!(rotated.json(LOGIN, other_req).await.0, 503);
    while live.worker.run_once().await.unwrap() > 0 {}
    let read = || {
        std::fs::read_dir(live.dir.join("outbox"))
            .unwrap()
            .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
            .filter(|v| v.contains("factor_enabled"))
            .collect::<Vec<_>>()
    };
    let sent = read();
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|v| !v.contains("X-Vink-Code")
        && !v.contains("://")
        && !v.contains(&key)
        && !codes.iter().any(|c| v.contains(c))));
    // Simulate an accepted transport followed by a crash before DB acknowledgement.
    sqlx::query("UPDATE security_notices SET finished_at=NULL,delivered=NULL,lease=gen_random_uuid(),due_at=now()-interval '1 second'").execute(&pool).await.unwrap();
    let restarted = Worker::new(
        pool.clone(),
        Arc::new(LocalOutbox::open(&live.dir.join("outbox")).unwrap()),
        DeliveryPolicy::default(),
        Arc::new(Notify::new()),
    );
    while restarted.run_once().await.unwrap() > 0 {}
    assert_eq!(sent, read());
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM security_notices WHERE delivered AND attempts=2 AND event='enabled'"
        )
        .await,
        2
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn passwordless_management_requires_bound_email_and_cancels_on_logout(pool: PgPool) {
    let live = Live::with_keys(pool.clone(), None, keys(&[(1, 71)])).await;
    let (_, first) = live
        .sign_in("Subject-No-Password", gmail("mailbox@gmail.com"))
        .await;
    let (_, other) = live.sign_in("Subject-No-Password", json!({})).await;
    let token = &first["session"]["credential"];
    assert_eq!(
        live.json(FACTOR, json!({"operation":"begin","credential":token}))
            .await
            .0,
        422
    );
    let (handle, code) = mail(
        &live,
        FACTOR,
        json!({"operation":"email_challenge","credential":token}),
    )
    .await;
    let mut begin = json!({"operation":"begin","credential":other["session"]["credential"],"challenge":handle,"code":code});
    assert_eq!(live.json(FACTOR, begin.clone()).await.0, 409);
    begin["credential"] = token.clone();
    let start = ok(&live, FACTOR, begin).await;
    assert!(start["key"].is_string());
    ok(
        &live,
        "/identity/v1/sessions/revoke",
        json!({"credential":token}),
    )
    .await;
    assert_eq!(count(&pool, "SELECT count(*) FROM totp_setups").await, 0);
    let p = &other["session"]["credential"];
    let (handle, code) = mail(
        &live,
        FACTOR,
        json!({"operation":"email_challenge","credential":p}),
    )
    .await;
    let setup = ok(
        &live,
        FACTOR,
        json!({"operation":"begin","credential":p,"challenge":handle,"code":code}),
    )
    .await;
    assert_eq!(
        confirm(&live, p.as_str().unwrap(), setup["key"].as_str().unwrap()).await["outcome"],
        "codes"
    );
}

async fn unspent_email_codes(pool: &PgPool) -> i64 {
    count(
        pool,
        "SELECT count(*) FROM email_challenges WHERE consumed_at IS NULL",
    )
    .await
}
fn wrong_totp(key: &str) -> Value {
    json!({"method":"totp","code":digits(key,counter()+100)})
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn refused_factor_keeps_the_email_code_for_management_and_deletion(pool: PgPool) {
    let live = Live::with_keys(pool.clone(), None, keys(&[(1, 71)])).await;
    let (_, first) = live
        .sign_in("Subject-Keeps-Code", gmail("mailbox@gmail.com"))
        .await;
    let token = first["session"]["credential"].as_str().unwrap();
    let issue = json!({"operation":"email_challenge","credential":token});
    let (handle, code) = mail(&live, FACTOR, issue.clone()).await;
    let setup = ok(
        &live,
        FACTOR,
        json!({"operation":"begin","credential":token,"challenge":handle,"code":code}),
    )
    .await;
    // Without a factor to check, the code is spent at once.
    assert_eq!(unspent_email_codes(&pool).await, 0);
    let key = setup["key"].as_str().unwrap();
    let answer = confirm(&live, token, key).await;
    let codes: Vec<String> = serde_json::from_value(answer["recovery_codes"].clone()).unwrap();

    let (handle, code) = mail(&live, FACTOR, issue).await;
    let regenerate = |code: &str, factor: Value| json!({"operation":"regenerate","credential":token,"challenge":handle,"code":code,"factor":factor});
    // A wrong email code is refused before the factor is looked at.
    let other = if code == "000000" { "111111" } else { "000000" };
    let req = regenerate(other, recovery(&codes[0]));
    assert_eq!(live.json(FACTOR, req).await.0, 422);
    for _ in 0..10 {
        let req = regenerate(&code, wrong_totp(key));
        assert_eq!(live.json(FACTOR, req).await.0, 422);
    }
    // The account ceiling still holds, whatever the email code proves.
    let req = regenerate(&code, recovery(&codes[0]));
    assert_eq!(live.json(FACTOR, req).await.0, 429);
    assert_eq!(unspent_email_codes(&pool).await, 1);
    assert_eq!(
        count(
            &pool,
            "SELECT failed_attempts::bigint FROM email_challenges WHERE consumed_at IS NULL"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM account_recovery_codes WHERE used_at IS NOT NULL"
        )
        .await,
        0
    );
    sqlx::query(
        "UPDATE second_factor_attempts SET attempted_at=attempted_at-interval '16 minutes'",
    )
    .execute(&pool)
    .await
    .unwrap();
    // Two actions race on one email code: one of them gets it.
    let (a, b) = tokio::join!(
        live.json(FACTOR, regenerate(&code, recovery(&codes[0]))),
        live.json(FACTOR, regenerate(&code, recovery(&codes[1])))
    );
    let mut statuses = [a.0, b.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 409]);
    assert_eq!(unspent_email_codes(&pool).await, 0);
    let won = if a.0 == 200 { a.1 } else { b.1 };
    let codes: Vec<String> = serde_json::from_value(won["recovery_codes"].clone()).unwrap();
    let req = regenerate(&code, recovery(&codes[0]));
    assert_eq!(live.json(FACTOR, req).await.0, 409);

    let (handle, code) = mail(
        &live,
        "/identity/v1/account-deletion/challenges",
        json!({"email":"mailbox@gmail.com"}),
    )
    .await;
    for (factor, status) in [
        (Value::Null, 422),
        (wrong_totp(key), 422),
        (recovery(&codes[0]), 200),
    ] {
        let req = json!({"method":"email_code","challenge":handle,"code":code,"operation_id":Uuid::now_v7(),"factor":factor});
        assert_eq!(live.json(DELETE, req).await.0, status);
    }
    assert_eq!(count(&pool, "SELECT count(*) FROM account_totp").await, 0);
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn refused_factor_keeps_the_email_code_for_an_address_change(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    let (key, _) = enroll(&live, &token).await;
    let path = "/identity/v1/email-change/complete";
    let issue = |email: &str| json!({"email":email,"credential":token});
    let start = "/identity/v1/email-change/challenges";

    // Another account takes the address after the challenge began. Both proofs were right, so the
    // email code is spent, while the rolled back update gives the application code back.
    let (handle, code) = mail(&live, start, issue("taken@gmail.com")).await;
    live.sign_in("Subject-Takes-Address", gmail("taken@gmail.com"))
        .await;
    let step = count(&pool, "SELECT last_step FROM account_totp").await;
    for reason in ["address_unavailable", "challenge_closed"] {
        let req = json!({"credential":token,"challenge":handle,"code":code,"factor":totp(&key)});
        assert_eq!(ok(&live, path, req).await, rejected(reason));
    }
    assert_eq!(
        count(&pool, "SELECT last_step FROM account_totp").await,
        step
    );

    let (handle, code) = mail(&live, start, issue("second@vi-du.vn")).await;
    for (factor, answer) in [
        (wrong_totp(&key), rejected("invalid_code")),
        (totp(&key), json!({"outcome":"changed"})),
    ] {
        let req = json!({"credential":token,"challenge":handle,"code":code,"factor":factor});
        assert_eq!(ok(&live, path, req).await, answer);
    }
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM email_challenges WHERE purpose='change_email' AND consumed_at IS NULL"
        )
        .await,
        0
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn disabled_during_wait_does_not_spend_code(pool: PgPool) {
    let (live, token) = fresh(&pool).await;
    let (_, codes) = enroll(&live, &token).await;
    let p = pending(&live).await;
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("UPDATE accounts SET disabled_at=clock_timestamp()")
        .execute(&mut *tx)
        .await
        .unwrap();
    let racing =
        tokio::spawn(async move { live.json(FACTOR, complete(&p, recovery(&codes[0]))).await });
    blocked(&mut tx, 1).await;
    tx.commit().await.unwrap();
    assert_eq!(racing.await.unwrap().0, 409);
    assert_eq!(sessions(&pool).await, 1);
    assert_eq!(notices(&pool).await, 1);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM account_recovery_codes WHERE used_at IS NULL"
        )
        .await,
        10
    );
}

#[path = "factor_recovery.rs"]
mod factor_recovery;
