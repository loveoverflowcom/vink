//! #744: Product and Staff sessions of one account on real PostgreSQL, through the real Identity
//! router where the wire matters. Purpose is issued by Identity, immutable, checked on every
//! verification and encoded in the credential, so a verifier that predates purposes (or a
//! restore it runs on) never accepts a Staff credential.

use std::time::Duration;

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use vink_identity::accounts::{AccountChange, disable_account, revoke_purpose};
use vink_identity::contract::{ChallengeRejection, CredentialRejection, SessionPurpose};
use vink_identity::email_code::{EmailAddress, SessionCredential};
use vink_identity::outcome::{
    ChallengeOutcome, NewSession, PasswordSignInRejection, SignInOutcome,
};
use vink_identity::password::{Password, Username};
use vink_identity::persistence::{MIGRATOR, SchemaState, migrate, schema_state};

use super::registration::{Rig, register};

const PASSWORD: &str = "mat-khau-quan-tri-2026";
const DOWN: &str =
    include_str!("../../migrations-rollback/20261210000000_session_purpose.down.sql");

fn user(raw: &str) -> Username {
    Username::parse(raw).unwrap()
}

async fn account_with_password(pool: &PgPool, rig: &Rig, name: &str) -> NewSession {
    register(
        pool,
        &rig.store,
        &user(name),
        &Password::parse(PASSWORD).unwrap(),
    )
    .await
    .unwrap()
    .unwrap()
}

async fn sign_in(rig: &Rig, name: &str, purpose: SessionPurpose) -> NewSession {
    rig.store
        .sign_in_password_for(&user(name), PASSWORD, purpose)
        .await
        .unwrap()
        .unwrap()
}

async fn verify(
    rig: &Rig,
    session: &NewSession,
    purpose: SessionPurpose,
) -> Result<Uuid, CredentialRejection> {
    rig.store
        .verify_for(&session.credential.encode(), purpose)
        .await
        .unwrap()
        .map(|active| active.account_id)
}

/// AC-02/AC-04/AC-09: one account, two independent sessions; each only valid at its purpose;
/// logout of one leaves the other; the wire states the purpose and rejects strange ones.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn one_account_holds_two_independent_purpose_bound_sessions(pool: PgPool) {
    use SessionPurpose::{Product, Staff};
    let rig = Rig::new(&pool);
    let registered = account_with_password(&pool, &rig, "quan_tri").await;
    let product = sign_in(&rig, "quan_tri", Product).await;
    let staff = sign_in(&rig, "quan_tri", Staff).await;
    assert_eq!(staff.account_id, product.account_id);
    assert!(staff.credential.encode().starts_with("vink_t1_"));
    assert!(product.credential.encode().starts_with("vink_s1_"));
    let stored: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, purpose FROM sessions WHERE account_id = $1 ORDER BY id")
            .bind(staff.account_id)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        stored,
        vec![
            (registered.session_id, "product".into()),
            (product.session_id, "product".into()),
            (staff.session_id, "staff".into()),
        ]
    );

    for (session, purpose, expected) in [
        (&product, Product, Ok(product.account_id)),
        (&staff, Staff, Ok(staff.account_id)),
        (&product, Staff, Err(CredentialRejection::WrongPurpose)),
        (&staff, Product, Err(CredentialRejection::WrongPurpose)),
    ] {
        assert_eq!(verify(&rig, session, purpose).await, expected);
    }

    // The wire: absent purpose is Product; the answer names the purpose verified for.
    let (status, answer) = rig
        .rpc(
            "/identity/v1/verify-credential",
            json!({ "credential": staff.credential.encode(), "purpose": "staff" }),
        )
        .await;
    assert_eq!(status.as_u16(), 200);
    assert_eq!(answer["session"]["purpose"], "staff");
    assert_eq!(answer["session"]["id"], staff.session_id.to_string());
    let (_, answer) = rig
        .rpc(
            "/identity/v1/verify-credential",
            json!({ "credential": staff.credential.encode() }),
        )
        .await;
    assert_eq!(
        answer,
        json!({"outcome":"rejected","reason":"wrong_purpose"})
    );
    let (_, answer) = rig
        .rpc(
            "/identity/v1/verify-credential",
            json!({ "credential": product.credential.encode() }),
        )
        .await;
    assert_eq!(answer["session"]["purpose"], "product");
    let (status, answer) = rig
        .rpc(
            "/identity/v1/verify-credential",
            json!({ "credential": staff.credential.encode(), "purpose": "moderator" }),
        )
        .await;
    assert_eq!(
        (status.as_u16(), answer["error"]["code"].clone()),
        (400, Value::from("malformed_request"))
    );

    // Password sign-in through the wire issues exactly the purpose asked for.
    let (status, issued) = rig
        .rpc(
            "/identity/v1/password/sign-in",
            json!({ "username": "quan_tri", "password": PASSWORD, "purpose": "staff" }),
        )
        .await;
    assert_eq!(status.as_u16(), 200);
    assert_eq!(issued["session"]["purpose"], "staff");
    let second_staff = issued["session"]["credential"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(second_staff.starts_with("vink_t1_"));

    // Logout is scoped to the requested surface even if the caller holds both credentials.
    let revoke = "/identity/v1/sessions/revoke";
    for payload in [
        json!({ "credential": staff.credential.encode() }),
        json!({ "credential": product.credential.encode(), "purpose": "staff" }),
    ] {
        let (status, answer) = rig.rpc(revoke, payload).await;
        assert_eq!(status.as_u16(), 200);
        assert_eq!(answer, json!({ "revoked": false }));
    }
    assert_eq!(verify(&rig, &staff, Staff).await, Ok(staff.account_id));
    assert_eq!(
        verify(&rig, &product, Product).await,
        Ok(product.account_id)
    );

    let (status, answer) = rig
        .rpc(
            revoke,
            json!({ "credential": staff.credential.encode(), "purpose": "staff" }),
        )
        .await;
    assert_eq!(status.as_u16(), 200);
    assert_eq!(answer, json!({ "revoked": true }));
    assert_eq!(
        verify(&rig, &staff, Staff).await,
        Err(CredentialRejection::Revoked)
    );
    assert_eq!(
        verify(&rig, &product, Product).await,
        Ok(product.account_id)
    );
    assert!(
        rig.store
            .verify_for(&second_staff, Staff)
            .await
            .unwrap()
            .is_ok()
    );
    assert!(
        rig.store
            .revoke(&product.credential.encode())
            .await
            .unwrap()
    );
    assert!(
        rig.store
            .verify_for(&second_staff, Staff)
            .await
            .unwrap()
            .is_ok(),
        "a Product logout leaves the Staff session"
    );

    // A Staff credential is never a Product account credential.
    let (status, _) = rig
        .rpc(
            "/identity/v1/email/verified",
            json!({ "credential": second_staff }),
        )
        .await;
    assert_eq!(status.as_u16(), 403);
    let (status, _) = rig
        .rpc(
            "/identity/v1/email-change/challenges",
            json!({ "credential": second_staff, "email": "moi@example.test" }),
        )
        .await;
    assert_eq!(status.as_u16(), 403);
}

/// AC-03: a Staff sign-in proves identity through an existing account flow and never creates an
/// account; an unknown address spends the code.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn staff_email_code_sign_in_never_provisions_an_account(pool: PgPool) {
    let rig = Rig::new(&pool);
    let accounts = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM accounts")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let (handle, code) = rig.sign_in_proof("chua-co@example.test").await;
    let before = accounts().await;
    let (status, answer) = rig
        .rpc(
            "/identity/v1/sign-in/complete",
            json!({ "challenge": handle.encode(), "code": code.expose(), "purpose": "staff" }),
        )
        .await;
    assert_eq!(status.as_u16(), 200);
    assert_eq!(answer, json!({"outcome":"rejected","reason":"no_account"}));
    assert_eq!(accounts().await, before, "no account was created");
    // The code is spent: it cannot then open a Product session either.
    assert!(matches!(
        rig.store.complete_sign_in(&handle, &code).await.unwrap(),
        SignInOutcome::Rejected(ChallengeRejection::ChallengeClosed)
    ));

    // A Product sign-in creates the account; a later Staff sign-in reuses it.
    let (handle, code) = rig.sign_in_proof("co-roi@example.test").await;
    let SignInOutcome::Authenticated(product) =
        rig.store.complete_sign_in(&handle, &code).await.unwrap()
    else {
        panic!("product sign-in");
    };
    let (handle, code) = rig.sign_in_proof("co-roi@example.test").await;
    let (status, answer) = rig
        .rpc(
            "/identity/v1/sign-in/complete",
            json!({ "challenge": handle.encode(), "code": code.expose(), "purpose": "staff" }),
        )
        .await;
    assert_eq!(status.as_u16(), 200, "{answer}");
    assert_eq!(answer["session"]["purpose"], "staff");
    assert_eq!(answer["subject"]["id"], product.account_id.to_string());
    let staff = answer["session"]["credential"].as_str().unwrap();
    assert!(staff.starts_with("vink_t1_"));
    // Registration knows no purpose: a Staff account cannot be self-registered.
    let (status, _) = rig
        .rpc(
            "/identity/v1/password/register",
            json!({"email":"x@example.test","challenge":"x","code":"123456",
                   "username":"nhan_vien","password":PASSWORD,"purpose":"staff"}),
        )
        .await;
    assert_eq!(status.as_u16(), 400);
}

/// AC-04/AC-08: every account-wide revocation closes both purposes; a reset (fixture flow,
/// O-11@r1 OPEN / r3 PENDING) leaves no Staff session alive.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn account_wide_revocations_close_product_and_staff_sessions(pool: PgPool) {
    use SessionPurpose::{Product, Staff};
    let rig = Rig::new(&pool);
    let first = account_with_password(&pool, &rig, "dat_lai").await;
    let address: String =
        sqlx::query_scalar("SELECT address FROM account_emails WHERE account_id = $1")
            .bind(first.account_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let product = sign_in(&rig, "dat_lai", Product).await;
    let staff = sign_in(&rig, "dat_lai", Staff).await;
    let ChallengeOutcome::Issued { handle, .. } = rig
        .store
        .start_password_recovery(&EmailAddress::parse(&address).unwrap(), None)
        .await
        .unwrap()
    else {
        panic!("reset challenge");
    };
    let code = rig.code(&handle, "reset_password").await;
    rig.store
        .complete_password_recovery(
            &handle,
            &code,
            Password::parse("mat-khau-moi-sau-reset").unwrap(),
            Uuid::now_v7(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        verify(&rig, &product, Product).await,
        Err(CredentialRejection::Revoked)
    );
    assert_eq!(
        verify(&rig, &staff, Staff).await,
        Err(CredentialRejection::Revoked)
    );
    let reasons: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT revoked_reason FROM sessions WHERE account_id = $1 AND purpose = 'staff'",
    )
    .bind(first.account_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(reasons, ["password_reset"]);

    // Disable (operator) closes both; signing in again needs the account enabled.
    let product = rig
        .store
        .sign_in_password_for(&user("dat_lai"), "mat-khau-moi-sau-reset", Product)
        .await
        .unwrap()
        .unwrap();
    let staff = rig
        .store
        .sign_in_password_for(&user("dat_lai"), "mat-khau-moi-sau-reset", Staff)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        disable_account(&pool, first.account_id).await.unwrap(),
        AccountChange::Changed {
            sessions_revoked: 2
        }
    );
    assert_eq!(
        verify(&rig, &staff, Staff).await,
        Err(CredentialRejection::AccountDisabled)
    );
    assert_eq!(
        verify(&rig, &product, Product).await,
        Err(CredentialRejection::AccountDisabled)
    );
    assert_eq!(
        rig.store
            .sign_in_password_for(&user("dat_lai"), "mat-khau-moi-sau-reset", Staff)
            .await
            .unwrap()
            .unwrap_err(),
        PasswordSignInRejection::AccountDisabled
    );
}

/// AC-08: a Staff sign-in racing a disable commits in the account lock's order; whichever way
/// it falls, no Staff session of a disabled account stays active.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn staff_sign_in_waits_for_a_concurrent_disable(pool: PgPool) {
    let rig = Rig::new(&pool);
    let account = account_with_password(&pool, &rig, "dua_lenh")
        .await
        .account_id;
    let mut disable = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(&mut *disable)
        .await
        .unwrap();
    sqlx::query("UPDATE accounts SET disabled_at = now() WHERE id = $1")
        .bind(account)
        .execute(&mut *disable)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE sessions SET revoked_at = now(), revoked_reason = 'account_disabled'
          WHERE account_id = $1 AND revoked_at IS NULL",
    )
    .bind(account)
    .execute(&mut *disable)
    .await
    .unwrap();
    let store = rig.store.clone();
    let racing = tokio::spawn(async move {
        store
            .sign_in_password_for(&user("dua_lenh"), PASSWORD, SessionPurpose::Staff)
            .await
            .unwrap()
    });
    let mut blocked = false;
    for _ in 0..400 {
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
              WHERE datname = current_database() AND cardinality(pg_blocking_pids(pid)) > 0",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if count > 0 {
            blocked = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    disable.commit().await.unwrap();
    let outcome = racing.await.unwrap();
    assert!(
        blocked,
        "the staff sign-in did not wait for the account lock"
    );
    assert_eq!(
        outcome.unwrap_err(),
        PasswordSignInRejection::AccountDisabled
    );
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sessions WHERE account_id = $1 AND revoked_at IS NULL",
    )
    .bind(account)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(active, 0);
}

/// A newly associated address must wait for fresh proof after the original lock found no owner.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn staff_email_code_requires_the_owner_seen_under_lock(pool: PgPool) {
    let rig = Rig::new(&pool);
    let address = "vua-dang-ky@example.test";
    let (handle, code) = rig.sign_in_proof(address).await;
    let mut registration = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM email_challenges WHERE id = $1 FOR UPDATE")
        .bind(handle.id)
        .execute(&mut *registration)
        .await
        .unwrap();
    let store = rig.store.clone();
    let sign_in = tokio::spawn(async move {
        store
            .complete_sign_in_for(&handle, &code, SessionPurpose::Staff)
            .await
            .unwrap()
    });

    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
                 WHERE datname = current_database() AND cardinality(pg_blocking_pids(pid)) > 0)",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if waiting {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("Staff sign-in did not reach the challenge lock");

    let account = Uuid::now_v7();
    sqlx::query("INSERT INTO accounts (id) VALUES ($1)")
        .bind(account)
        .execute(&mut *registration)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO account_emails (account_id, address, verified_at) VALUES ($1, $2, now())",
    )
    .bind(account)
    .bind(address)
    .execute(&mut *registration)
    .await
    .unwrap();
    registration.commit().await.unwrap();

    assert!(matches!(
        sign_in.await.unwrap(),
        SignInOutcome::Rejected(ChallengeRejection::NoAccount)
    ));
}

/// AC-11: sessions issued before purposes migrate as Product only; purpose is immutable; a
/// verifier written before #744 cannot match a Staff row even with the prefix rewritten; the
/// operator command and the down migration remove Staff sessions and keep Product ones.
#[sqlx::test(migrations = false)]
async fn legacy_sessions_stay_product_and_rollback_never_exposes_staff(pool: PgPool) {
    use SessionPurpose::{Product, Staff};
    MIGRATOR.run_to(20261209000000, &pool).await.unwrap();
    let rig = Rig::new(&pool);
    // Issued by current code on the pre-#744 schema, exactly as the old binary writes it.
    let legacy = account_with_password(&pool, &rig, "phien_cu").await;
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [20261210000000],
        "only the purpose migration was pending"
    );
    assert_eq!(verify(&rig, &legacy, Product).await, Ok(legacy.account_id));
    assert_eq!(
        verify(&rig, &legacy, Staff).await,
        Err(CredentialRejection::WrongPurpose)
    );

    let staff = sign_in(&rig, "phien_cu", Staff).await;
    let immutable = sqlx::query("UPDATE sessions SET purpose = 'product' WHERE id = $1")
        .bind(staff.session_id)
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(
        immutable.to_string().contains("fixed at issuance"),
        "{immutable}"
    );

    // A pre-#744 verifier: strips only `vink_s1_` and hashes in the product domain. Neither the
    // staff credential nor a prefix-swapped forgery of it names a row.
    let encoded = staff.credential.encode();
    assert!(encoded.strip_prefix("vink_s1_").is_none());
    let forged = SessionCredential::parse(&encoded.replacen("vink_t1_", "vink_s1_", 1)).unwrap();
    let legacy_match: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sessions WHERE token_hash = $1 AND revoked_at IS NULL",
    )
    .bind(forged.hash().as_slice())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(legacy_match, 0);
    assert_eq!(
        rig.store.verify(&forged.encode()).await.unwrap(),
        Err(CredentialRejection::Unknown)
    );

    // Operator: close every Staff session; Product stays; idempotent.
    assert_eq!(revoke_purpose(&pool, Staff).await.unwrap(), 1);
    assert_eq!(revoke_purpose(&pool, Staff).await.unwrap(), 0);
    assert_eq!(
        verify(&rig, &staff, Staff).await,
        Err(CredentialRejection::Revoked)
    );
    assert_eq!(verify(&rig, &legacy, Product).await, Ok(legacy.account_id));

    // Down migration (with a live Staff session present): Staff rows go, Product rows stay,
    // the schema is the pre-#744 one again, and migrating forward restores the column.
    let live_staff = sign_in(&rig, "phien_cu", Staff).await;
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(DOWN).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    let rows: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM sessions WHERE account_id = $1")
        .bind(legacy.account_id)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(rows.contains(&legacy.session_id));
    assert!(!rows.contains(&staff.session_id) && !rows.contains(&live_staff.session_id));
    let column: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns
          WHERE table_name = 'sessions' AND column_name = 'purpose'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(column, 0);
    assert_eq!(schema_state(&pool).await.unwrap(), SchemaState::Pending);
    assert_eq!(migrate(&pool).await.unwrap().applied, [20261210000000]);
    assert_eq!(verify(&rig, &legacy, Product).await, Ok(legacy.account_id));
    assert_eq!(
        verify(&rig, &live_staff, Staff).await,
        Err(CredentialRejection::Unknown),
        "a Staff session deleted by rollback never comes back"
    );
}
