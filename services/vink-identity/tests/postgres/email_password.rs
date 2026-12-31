//! Password sign-in by email on real PostgreSQL (#1357): both identifiers open the same session,
//! share one attempt budget and answer alike; accounts need no username; a session deletes only
//! its own account; and the schema serves the previous Identity until #1360.

use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;
use vink_identity::accounts::disable_account;
use vink_identity::contract::SessionPurpose;
use vink_identity::email_code::{EmailAddress, Policy};
use vink_identity::identifier::{PasswordSubject, SignInIdentifier};
use vink_identity::outcome::{
    ChallengeOutcome, DeletionRejection, NewSession, PasswordRegistrationError,
    PasswordSignInRejection, SignInOutcome, StaffSignInStart, VerifyRegistrationOutcome,
};
use vink_identity::password::{Password, Username};
use vink_identity::persistence::{MIGRATOR, SchemaState, migrate, schema_state};

use super::registration::Rig;

const DOWN: &str =
    include_str!("../../migrations-rollback/20261228000000_email_password_sign_in.down.sql");
const PASSWORD: &str = "mat-khau-email-2026";
const WRONG: &str = "mat-khau-doan-sai-2026";
const SIGN_IN: &str = "/identity/v1/password/sign-in";
const DELETE: &str = "/identity/v1/account-deletion/confirm";

fn email(raw: &str) -> SignInIdentifier {
    EmailAddress::parse(raw).unwrap().into()
}

fn username(raw: &str) -> SignInIdentifier {
    Username::parse(raw).unwrap().into()
}

/// The three registration steps; without `name` this is the only shape a new Web sends.
async fn register(rig: &Rig, address: &str, name: Option<&str>) -> NewSession {
    let address = EmailAddress::parse(address).unwrap();
    let ChallengeOutcome::Issued { handle, .. } =
        rig.store.start_registration(&address).await.unwrap()
    else {
        panic!("registration challenge");
    };
    let code = rig.code(&handle, "register_password").await;
    let VerifyRegistrationOutcome::Verified(proof) = rig
        .store
        .verify_registration_challenge(&handle, &code)
        .await
        .unwrap()
    else {
        panic!("registration proof");
    };
    let name = name.map(|raw| Username::parse(raw).unwrap());
    let password = Password::parse(PASSWORD).unwrap();
    let complete = || {
        rig.store.complete_registration_with_token(
            &proof.token,
            Some(&address),
            name.as_ref(),
            &password,
        )
    };
    let session = complete().await.unwrap().unwrap();
    assert!(matches!(
        complete().await.unwrap(),
        Err(PasswordRegistrationError::RegistrationSessionExpired)
    ));
    session
}

/// An account without a password, as an email code or Google creates it.
async fn passwordless(rig: &Rig, address: &str) -> Uuid {
    let (handle, code) = rig.sign_in_proof(address).await;
    let SignInOutcome::Authenticated(session) =
        rig.store.complete_sign_in(&handle, &code).await.unwrap()
    else {
        panic!("email code sign-in");
    };
    session.account_id
}

async fn attempts(pool: &PgPool, account: Option<Uuid>) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM password_login_attempts WHERE account_id IS NOT DISTINCT FROM $1",
    )
    .bind(account)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Which of `accounts` still exist with their address and password.
async fn alive(pool: &PgPool, accounts: &[Uuid]) -> Vec<Uuid> {
    sqlx::query_scalar(
        "SELECT a.id FROM accounts a JOIN account_emails e ON e.account_id = a.id
           JOIN account_passwords p ON p.account_id = a.id
          WHERE a.id = ANY($1) AND NOT a.retired AND a.disabled_at IS NULL
          ORDER BY array_position($1, a.id)",
    )
    .bind(accounts)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Status and exact bytes of one private RPC.
async fn raw(rig: &Rig, path: &str, body: &Value) -> (StatusCode, Vec<u8>) {
    let response = rig
        .http
        .clone()
        .oneshot(
            Request::post(path)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, bytes.to_vec())
}

async fn wait_until_blocked(pool: &PgPool) {
    for _ in 0..400 {
        let blocked: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
              WHERE datname = current_database() AND cardinality(pg_blocking_pids(pid)) > 0",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if blocked > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("no backend became blocked");
}

/// AC-01, AC-03: two accounts exist without a username, and either identifier of an older account
/// opens a session of the same purpose and lifetime.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn email_and_old_username_open_the_same_kind_of_session(pool: PgPool) {
    let rig = Rig::new(&pool);
    let first = register(&rig, "nguoi.moi@vi-du.vn", None).await;
    let second = register(&rig, "nguoi.thu.hai@vi-du.vn", None).await;
    let old = register(&rig, "viết.văn+vink@ví-dụ.vn", Some("tac_gia_cu")).await;
    let names: Vec<Option<String>> =
        sqlx::query_scalar("SELECT username FROM account_passwords ORDER BY account_id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(names, [None, None, Some("tac_gia_cu".into())]);

    for (identifier, account) in [
        (email("nguoi.moi@vi-du.vn"), first.account_id),
        (email("nguoi.thu.hai@vi-du.vn"), second.account_id),
        (email("  Viết.Văn+Vink@VÍ-DỤ.vn "), old.account_id),
        (username("TAC_GIA_CU"), old.account_id),
    ] {
        let session = rig
            .store
            .sign_in_password(&identifier, PASSWORD)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(session.account_id, account);
        assert_eq!(session.credential.purpose(), SessionPurpose::Product);
        assert_eq!(
            session.expires_at - session.authenticated_at,
            Policy::default().session_ttl_for(SessionPurpose::Product)
        );
        let verified = rig
            .store
            .verify(&session.credential.encode())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(verified.account_id, account);
    }
    // The private RPC takes an email for a Staff first factor too; #1359 opens that entrance.
    assert!(matches!(
        rig.store
            .start_staff_sign_in(&email("viết.văn+vink@ví-dụ.vn"), PASSWORD)
            .await
            .unwrap(),
        StaffSignInStart::SecondFactor { .. }
    ));
    // Another address cannot be registered twice, whoever owns it.
    let taken = EmailAddress::parse("nguoi.moi@vi-du.vn").unwrap();
    assert!(matches!(
        rig.store.start_registration(&taken).await.unwrap(),
        ChallengeOutcome::Issued { .. }
    ));
    assert_eq!(
        attempts(&pool, Some(old.account_id)).await,
        0,
        "a success leaves no failure"
    );
}

/// The invariant sign-in by email relies on: a live account has exactly one verified address.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn a_live_account_always_has_exactly_one_address(pool: PgPool) {
    let without = sqlx::query("INSERT INTO accounts (id) VALUES ($1)")
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap_err();
    assert_eq!(
        without.as_database_error().unwrap().code().as_deref(),
        Some("23503"),
        "no address: refused at commit"
    );
    let rig = Rig::new(&pool);
    let account = register(&rig, "mot.dia.chi@vi-du.vn", None)
        .await
        .account_id;
    let second = sqlx::query(
        "INSERT INTO account_emails (account_id, address, verified_at) VALUES ($1, $2, now())",
    )
    .bind(account)
    .bind("dia.chi.hai@vi-du.vn")
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        second.as_database_error().unwrap().code().as_deref(),
        Some("23505")
    );
}

/// AC-04: twenty-four checks at once, half by email and half by username, verify ten passwords.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn both_identifiers_share_ten_attempts_even_at_the_same_time(pool: PgPool) {
    let rig = Rig::new(&pool);
    let session = register(&rig, "bi.do@vi-du.vn", Some("bi_do")).await;
    let mut checks = tokio::task::JoinSet::new();
    for index in 0..24 {
        let store = rig.store.clone();
        let identifier = if index % 2 == 0 {
            email("bi.do@vi-du.vn")
        } else {
            username("bi_do")
        };
        checks.spawn(async move { store.sign_in_password(&identifier, WRONG).await.unwrap() });
    }
    let (mut checked, mut refused) = (0, 0);
    while let Some(answer) = checks.join_next().await {
        match answer.unwrap().unwrap_err() {
            PasswordSignInRejection::InvalidCredentials => checked += 1,
            PasswordSignInRejection::RateLimited => refused += 1,
            PasswordSignInRejection::AccountDisabled => panic!("the account is enabled"),
        }
    }
    assert_eq!((checked, refused), (10, 14));
    assert_eq!(attempts(&pool, Some(session.account_id)).await, 10);
    for identifier in [email("bi.do@vi-du.vn"), username("bi_do")] {
        assert_eq!(
            rig.store
                .sign_in_password(&identifier, PASSWORD)
                .await
                .unwrap()
                .unwrap_err(),
            PasswordSignInRejection::RateLimited,
            "the right password waits for the window too"
        );
    }
    // Deletion and the Staff first factor spend the same budget.
    assert_eq!(
        rig.store
            .complete_deletion_password(
                &PasswordSubject::Session {
                    account: session.account_id,
                    identifier: None,
                },
                PASSWORD,
                Uuid::now_v7(),
            )
            .await
            .unwrap()
            .unwrap_err(),
        DeletionRejection::RateLimited
    );

    // Attempts leave the window after 15 minutes; a success then clears the counter.
    sqlx::query(
        "UPDATE password_login_attempts SET created_at = created_at - interval '15 minutes'",
    )
    .execute(&pool)
    .await
    .unwrap();
    for _ in 0..9 {
        assert!(
            rig.store
                .sign_in_password(&email("bi.do@vi-du.vn"), WRONG)
                .await
                .unwrap()
                .is_err()
        );
    }
    assert!(
        rig.store
            .sign_in_password(&username("bi_do"), PASSWORD)
            .await
            .unwrap()
            .is_ok()
    );
    assert_eq!(attempts(&pool, Some(session.account_id)).await, 0);

    // A correct password of a disabled account is not a failed attempt.
    disable_account(&pool, session.account_id).await.unwrap();
    assert_eq!(
        rig.store
            .sign_in_password(&email("bi.do@vi-du.vn"), PASSWORD)
            .await
            .unwrap()
            .unwrap_err(),
        PasswordSignInRejection::AccountDisabled
    );
    assert_eq!(attempts(&pool, Some(session.account_id)).await, 0);
}

/// AC-04 during the rollout: the statements of the previous binary, verbatim, on this schema.
/// Whoever writes first, both binaries see one account's ten failures.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn the_previous_identity_shares_the_same_counter(pool: PgPool) {
    const OLD_COUNT: &str = "SELECT count(*) FROM password_login_attempts
              WHERE username = $1 AND created_at > now() - make_interval(secs => 900)";
    const OLD_FAILURE: &str = "INSERT INTO password_login_attempts (id, username) VALUES ($1, $2)";
    let old_failure = async |name: &str| {
        sqlx::query(OLD_FAILURE)
            .bind(Uuid::now_v7())
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
    };
    let old_count = async |name: &str| {
        sqlx::query_scalar::<_, i64>(OLD_COUNT)
            .bind(name)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let rig = Rig::new(&pool);
    let account = register(&rig, "hai.ban@vi-du.vn", Some("hai_ban"))
        .await
        .account_id;
    for _ in 0..5 {
        old_failure("hai_ban").await;
        assert!(
            rig.store
                .sign_in_password(&email("hai.ban@vi-du.vn"), WRONG)
                .await
                .unwrap()
                .is_err()
        );
    }
    assert_eq!(old_count("hai_ban").await, 10);
    assert_eq!(attempts(&pool, Some(account)).await, 10);
    assert_eq!(
        rig.store
            .sign_in_password(&email("hai.ban@vi-du.vn"), PASSWORD)
            .await
            .unwrap()
            .unwrap_err(),
        PasswordSignInRejection::RateLimited
    );
    // A success of the previous binary clears this one's failures as well.
    sqlx::query("DELETE FROM password_login_attempts WHERE username = $1")
        .bind("hai_ban")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        rig.store
            .sign_in_password(&email("hai.ban@vi-du.vn"), PASSWORD)
            .await
            .unwrap()
            .is_ok()
    );

    // SQL and Rust derive the same key for a name nobody has.
    for _ in 0..10 {
        old_failure("khong_ai_ca").await;
    }
    assert_eq!(
        rig.store
            .sign_in_password(&username("khong_ai_ca"), WRONG)
            .await
            .unwrap()
            .unwrap_err(),
        PasswordSignInRejection::RateLimited
    );
    // It still registers accounts with a username.
    let mut tx = pool.begin().await.unwrap();
    let id = Uuid::now_v7();
    for statement in [
        "INSERT INTO accounts (id) VALUES ($1)",
        "INSERT INTO account_emails (account_id, address, verified_at) VALUES ($1, 'ban.cu@vi-du.vn', now())",
        "INSERT INTO account_passwords (account_id, username, password_hash) VALUES ($1, 'ban_cu', 'x')",
    ] {
        sqlx::query(statement)
            .bind(id)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
}

/// AC-05: nothing in the answer, its status or its cost tells whether an address has an account.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn refusals_do_not_tell_whether_an_account_exists(pool: PgPool) {
    let rig = Rig::new(&pool);
    register(&rig, "co.that@vi-du.vn", Some("co_that")).await;
    passwordless(&rig, "chi.ma@vi-du.vn").await;
    let google = passwordless(&rig, "chi.google@vi-du.vn").await;
    sqlx::query(
        "INSERT INTO account_external_identities (provider, provider_subject, account_id)
         VALUES ('google', 'sub-chi-google', $1)",
    )
    .bind(google)
    .execute(&pool)
    .await
    .unwrap();

    let ask = |field: &str, value: &str| json!({ field: value, "password": WRONG });
    let known = ask("email", "co.that@vi-du.vn");
    let expected = raw(&rig, SIGN_IN, &known).await;
    assert_eq!(expected.0, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&expected.1).unwrap(),
        json!({ "outcome": "rejected", "reason": "invalid_credentials" })
    );
    for body in [
        ask("username", "co_that"),
        ask("email", "chi.ma@vi-du.vn"),
        ask("email", "chi.google@vi-du.vn"),
        ask("email", "khong.co@vi-du.vn"),
        ask("email", "khong-phai-email"),
        ask("username", "khong_co"),
        ask("username", "@"),
    ] {
        assert_eq!(raw(&rig, SIGN_IN, &body).await, expected, "{body}");
    }

    // The slowest part is one Argon2 check; skipping it would answer in a fraction of the time.
    let mut fastest = [Duration::MAX; 3];
    for _ in 0..3 {
        for (slot, body) in [
            &known,
            &ask("email", "khong.co@vi-du.vn"),
            &ask("email", "khong-phai-email"),
        ]
        .into_iter()
        .enumerate()
        {
            let start = Instant::now();
            assert_eq!(raw(&rig, SIGN_IN, body).await, expected);
            fastest[slot] = fastest[slot].min(start.elapsed());
        }
    }
    println!("wrong password, unknown address, malformed address: {fastest:?}");
    assert!(fastest[1] * 3 > fastest[0] && fastest[2] * 3 > fastest[0]);

    // Both kinds of address run out after ten checks, with the same answer.
    let limited = async |address: &str| {
        for _ in 0..10 {
            let answer = raw(&rig, SIGN_IN, &ask("email", address)).await;
            if answer.0 == StatusCode::TOO_MANY_REQUESTS {
                return answer;
            }
        }
        raw(&rig, SIGN_IN, &ask("email", address)).await
    };
    let answer = limited("co.that@vi-du.vn").await;
    assert_eq!(answer.0, StatusCode::TOO_MANY_REQUESTS);
    for address in ["khong.co@vi-du.vn", "chi.google@vi-du.vn"] {
        assert_eq!(limited(address).await, answer, "{address}");
    }
    let stored: Vec<String> = sqlx::query_scalar("SELECT t::text FROM password_login_attempts t")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(
        !stored
            .iter()
            .any(|row| row.contains("khong.co") || row.contains("khong_co")),
        "an unknown identifier is stored only as a hash"
    );
}

/// AC-02: a request that names nobody or two people is not an attempt.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn ambiguous_requests_are_refused_without_spending_an_attempt(pool: PgPool) {
    let rig = Rig::new(&pool);
    let account = register(&rig, "mot.nguoi@vi-du.vn", Some("mot_nguoi"))
        .await
        .account_id;
    let both = json!({"email": "mot.nguoi@vi-du.vn", "username": "mot_nguoi", "password": WRONG});
    let neither = json!({ "password": WRONG });
    for body in [&both, &neither] {
        for purpose in ["product", "staff"] {
            let mut body = body.clone();
            body["purpose"] = purpose.into();
            let (status, answer) = rig.rpc(SIGN_IN, body).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(answer["error"]["code"], "invalid_identifier");
        }
        let mut body = body.clone();
        body["method"] = "password".into();
        body["operation_id"] = Uuid::now_v7().to_string().into();
        let (status, answer) = rig.rpc(DELETE, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(answer["error"]["code"], "invalid_identifier");
    }
    // A session does not make two identifiers clearer.
    let mut body = both;
    body["method"] = "password".into();
    body["operation_id"] = Uuid::now_v7().to_string().into();
    body["expected"] = account.to_string().into();
    let (status, _) = rig.rpc(DELETE, body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM password_login_attempts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}

/// AC-06: with a session only that session's account can go, whatever else is sent.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn a_session_deletes_only_its_own_account(pool: PgPool) {
    const OTHER_PASSWORD: &str = "mat-khau-cua-nguoi-khac";
    let rig = Rig::new(&pool);
    let own = register(&rig, "cua.toi@vi-du.vn", Some("cua_toi"))
        .await
        .account_id;
    let other = register(&rig, "nguoi.khac@vi-du.vn", None).await.account_id;
    let hash =
        vink_identity::password::hash_password(&Password::parse(OTHER_PASSWORD).unwrap()).unwrap();
    sqlx::query("UPDATE account_passwords SET password_hash = $2 WHERE account_id = $1")
        .bind(other)
        .bind(hash)
        .execute(&pool)
        .await
        .unwrap();
    let confirm = async |fields: Value, expected: Option<Uuid>| {
        let mut body = fields;
        body["method"] = "password".into();
        body["operation_id"] = Uuid::now_v7().to_string().into();
        if let Some(expected) = expected {
            body["expected"] = expected.to_string().into();
        }
        rig.rpc(DELETE, body).await
    };
    for refused in [
        json!({ "password": WRONG }),
        json!({ "password": OTHER_PASSWORD }),
        json!({ "email": "nguoi.khac@vi-du.vn", "password": OTHER_PASSWORD }),
        json!({ "email": "nguoi.khac@vi-du.vn", "password": PASSWORD }),
        json!({ "email": "khong.co@vi-du.vn", "password": PASSWORD }),
        json!({ "email": "khong-phai-email", "password": PASSWORD }),
    ] {
        let (status, answer) = confirm(refused.clone(), Some(own)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(answer["error"]["code"], "invalid_credentials", "{refused}");
        assert_eq!(alive(&pool, &[own, other]).await, [own, other], "{refused}");
    }
    assert_eq!(
        (
            attempts(&pool, Some(own)).await,
            attempts(&pool, Some(other)).await
        ),
        (5, 0),
        "a session spends only its own budget"
    );

    let (status, receipt) = confirm(json!({ "password": PASSWORD }), Some(own)).await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    assert_eq!(receipt["account_id"], own.to_string());
    assert_eq!(alive(&pool, &[own, other]).await, [other]);
    assert_eq!(attempts(&pool, Some(own)).await, 0);

    // A guest names the account by its email.
    let guest = json!({ "email": "Nguoi.Khac@vi-du.vn", "password": OTHER_PASSWORD });
    let (status, receipt) = confirm(guest, None).await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    assert_eq!(receipt["account_id"], other.to_string());
    assert!(alive(&pool, &[own, other]).await.is_empty());
}

/// What the password was checked against can change before the account lock is taken: the address
/// moves to somebody else, the password is reset, or the account is deleted. None opens a session.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn a_proof_that_went_stale_under_the_lock_opens_no_session(pool: PgPool) {
    let rig = Rig::new(&pool);
    for change in ["address", "password", "deletion"] {
        let address = format!("dua.{change}@vi-du.vn");
        let account = register(&rig, &address, None).await.account_id;
        let heir = passwordless(&rig, &format!("nguoi.nhan.{change}@vi-du.vn")).await;
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
            .bind(account)
            .execute(&mut *holder)
            .await
            .unwrap();
        let (store, identifier) = (rig.store.clone(), email(&address));
        let sign_in =
            tokio::spawn(async move { store.sign_in_password(&identifier, PASSWORD).await });
        wait_until_blocked(&pool).await;
        match change {
            "address" => {
                for (owner, now) in [(account, format!("moi.{address}")), (heir, address.clone())] {
                    sqlx::query("UPDATE account_emails SET address = $2 WHERE account_id = $1")
                        .bind(owner)
                        .bind(now)
                        .execute(&mut *holder)
                        .await
                        .unwrap();
                }
            }
            "password" => {
                sqlx::query(
                    "UPDATE account_passwords SET version = version + 1 WHERE account_id = $1",
                )
                .bind(account)
                .execute(&mut *holder)
                .await
                .unwrap();
            }
            _ => {
                sqlx::query("DELETE FROM account_passwords WHERE account_id = $1")
                    .bind(account)
                    .execute(&mut *holder)
                    .await
                    .unwrap();
            }
        }
        holder.commit().await.unwrap();
        assert_eq!(
            sign_in.await.unwrap().unwrap().unwrap_err(),
            PasswordSignInRejection::InvalidCredentials,
            "{change}"
        );
        let sessions: i64 =
            sqlx::query_scalar("SELECT count(*) FROM sessions WHERE account_id = $1")
                .bind(account)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(sessions, 1, "{change}: only the registration session");
    }
}

/// AC-09: an existing database keeps every row and sign-in; rolling back works until the first
/// account without a username, and refuses without touching anything afterwards.
#[sqlx::test(migrations = false)]
async fn the_migration_keeps_existing_rows_and_rolls_back_only_with_usernames(pool: PgPool) {
    MIGRATOR.run_to(20261223000000, &pool).await.unwrap();
    let rig = Rig::new(&pool);
    let account = register(&rig, "da.co@vi-du.vn", Some("da_co"))
        .await
        .account_id;
    for name in ["da_co", "da_co", "chua_co"] {
        sqlx::query("INSERT INTO password_login_attempts (id, username) VALUES ($1, $2)")
            .bind(Uuid::now_v7())
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
    }
    let rows = async || -> Vec<(String, i64)> {
        sqlx::query_as(
            "SELECT 'accounts', count(*) FROM accounts
             UNION ALL SELECT 'emails', count(*) FROM account_emails
             UNION ALL SELECT 'passwords', count(*) FROM account_passwords WHERE username = 'da_co'
             UNION ALL SELECT 'sessions', count(*) FROM sessions
             UNION ALL SELECT 'attempts', count(*) FROM password_login_attempts WHERE username IS NOT NULL",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let before = rows().await;
    let down = async || {
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql(concat!(
            include_str!("../../migrations-rollback/20261231010000_factor_recovery.down.sql"),
            "\n",
            include_str!("../../migrations-rollback/20261231000000_second_factor.down.sql")
        ))
        .execute(&mut *tx)
        .await
        .unwrap();
        sqlx::raw_sql(include_str!(
            "../../migrations-rollback/20261228010000_staff_reauthentication.down.sql"
        ))
        .execute(&mut *tx)
        .await
        .unwrap();
        let result = sqlx::raw_sql(DOWN).execute(&mut *tx).await;
        if result.is_ok() {
            tx.commit().await.unwrap();
        }
        result
    };
    for _ in 0..2 {
        assert_eq!(
            migrate(&pool).await.unwrap().applied,
            [
                20261228000000,
                20261228010000,
                20261231000000,
                20261231010000
            ],
            "password and Staff session migrations were pending"
        );
        assert_eq!(rows().await, before);
        assert_eq!(attempts(&pool, Some(account)).await, 2);
        down().await.unwrap();
        assert_eq!(rows().await, before);
        assert_eq!(schema_state(&pool).await.unwrap(), SchemaState::Pending);
    }
    migrate(&pool).await.unwrap();
    for identifier in [username("da_co"), email("da.co@vi-du.vn")] {
        let session = rig
            .store
            .sign_in_password(&identifier, PASSWORD)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(session.account_id, account);
    }

    let new = register(&rig, "khong.ten@vi-du.vn", None).await.account_id;
    let refused = down().await.unwrap_err();
    assert!(
        refused.to_string().contains("without a username"),
        "{refused}"
    );
    assert_eq!(schema_state(&pool).await.unwrap(), SchemaState::Current);
    assert_eq!(alive(&pool, &[account, new]).await, [account, new]);
}
