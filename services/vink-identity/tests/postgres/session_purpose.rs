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
use vink_identity::credential::SessionCredential;
use vink_identity::email_code::EmailAddress;
use vink_identity::outcome::{
    ChallengeOutcome, NewSession, PasswordSignInRejection, SignInOutcome, StaffSignInRejection,
    StaffSignInStart,
};
use vink_identity::password::{Password, Username};
use vink_identity::persistence::{MIGRATOR, SchemaState, migrate, schema_state};

use super::registration::{Rig, register};

const PASSWORD: &str = "mat-khau-quan-tri-2026";
const DOWN: &str =
    include_str!("../../migrations-rollback/20261210000000_session_purpose.down.sql");
const DOWN_SECOND_FACTOR: &str =
    include_str!("../../migrations-rollback/20261211000000_staff_second_factor.down.sql");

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
    sign_in_with(rig, name, PASSWORD, purpose).await
}

/// These tests sign in many times from one address; the per-address code ceiling has its own
/// tests, so its window is moved past before each Staff code here.
pub(super) async fn forget_recent_codes(rig: &Rig) {
    sqlx::query("UPDATE email_challenges SET created_at = created_at - interval '1 hour'")
        .execute(&rig.pool)
        .await
        .unwrap();
}

/// Product: one password. Staff (#747 Q14): password, then the code mailed for it.
pub(super) async fn sign_in_with(
    rig: &Rig,
    name: &str,
    password: &str,
    purpose: SessionPurpose,
) -> NewSession {
    match purpose {
        SessionPurpose::Product => rig
            .store
            .sign_in_password(&user(name).into(), password)
            .await
            .unwrap()
            .unwrap(),
        SessionPurpose::Staff => {
            forget_recent_codes(rig).await;
            let StaffSignInStart::SecondFactor { handle, .. } = rig
                .store
                .start_staff_sign_in(&user(name).into(), password)
                .await
                .unwrap()
            else {
                panic!("staff first factor");
            };
            let code = rig.code(&handle, "staff_sign_in").await;
            let SignInOutcome::Authenticated(session) = rig
                .store
                .complete_staff_sign_in(&handle, &code)
                .await
                .unwrap()
            else {
                panic!("staff second factor");
            };
            session
        }
    }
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

    // Through the wire a Staff password only starts the sign-in; the session needs the code.
    let sessions = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM sessions WHERE purpose = 'staff'")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let before = sessions().await;
    let (status, started) = rig
        .rpc(
            "/identity/v1/password/sign-in",
            json!({ "username": "quan_tri", "password": PASSWORD, "purpose": "staff" }),
        )
        .await;
    assert_eq!(status.as_u16(), 200);
    assert_eq!(started["outcome"], "second_factor_required", "{started}");
    assert!(started.get("session").is_none());
    assert_eq!(
        sessions().await,
        before,
        "a password alone issues no Staff session"
    );
    let handle =
        vink_identity::credential::ChallengeHandle::parse(started["challenge"].as_str().unwrap())
            .unwrap();
    let code = rig.code(&handle, "staff_sign_in").await;
    let (status, issued) = rig
        .rpc(
            "/identity/v1/sign-in/complete",
            json!({ "challenge": handle.encode(), "code": code.expose(), "purpose": "staff" }),
        )
        .await;
    assert_eq!(status.as_u16(), 200, "{issued}");
    assert_eq!(issued["session"]["purpose"], "staff");
    assert_eq!(issued["factors"], json!(["password", "email_code"]));
    let second_staff = issued["session"]["credential"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(second_staff.starts_with("vink_t1_"));
    // Product answers keep the wire they had: no factors.
    let (_, product_answer) = rig
        .rpc(
            "/identity/v1/password/sign-in",
            json!({ "username": "quan_tri", "password": PASSWORD }),
        )
        .await;
    assert_eq!(product_answer["session"]["purpose"], "product");
    assert!(product_answer.get("factors").is_none());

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

/// AC-03 and #747 Q14: a Staff session needs the password *and* the code mailed for it. An
/// email-code `sign_in` challenge never opens a Staff session (nor provisions an account), and a
/// Staff second factor never opens a Product session.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn staff_sessions_need_both_factors_and_never_provision_an_account(pool: PgPool) {
    let rig = Rig::new(&pool);
    let accounts = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM accounts")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let staff_sessions = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM sessions WHERE purpose = 'staff'")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    // One factor (mailbox control) is not a Staff sign-in, for a new or a known address.
    let (handle, code) = rig.sign_in_proof("chua-co@example.test").await;
    let before = accounts().await;
    let (status, answer) = rig
        .rpc(
            "/identity/v1/sign-in/complete",
            json!({ "challenge": handle.encode(), "code": code.expose(), "purpose": "staff" }),
        )
        .await;
    assert_eq!(status.as_u16(), 200);
    assert_eq!(
        answer,
        json!({"outcome":"rejected","reason":"challenge_closed"})
    );
    assert_eq!(accounts().await, before, "no account was created");
    assert_eq!(staff_sessions().await, 0);
    // The refused attempt did not touch the Product challenge: it still signs in to Product.
    assert!(matches!(
        rig.store.complete_sign_in(&handle, &code).await.unwrap(),
        SignInOutcome::Authenticated(ref session)
            if session.credential.purpose() == SessionPurpose::Product
    ));

    // A wrong password mails nothing and issues nothing.
    account_with_password(&pool, &rig, "hai_buoc").await;
    let mailed = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM email_challenges WHERE purpose = 'staff_sign_in'",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    assert!(matches!(
        rig.store
            .start_staff_sign_in(&user("hai_buoc").into(), "sai-mat-khau-2026")
            .await
            .unwrap(),
        StaffSignInStart::Rejected(StaffSignInRejection::InvalidCredentials)
    ));
    assert_eq!(mailed().await, 0);

    // The second factor of a Staff sign-in is never a Product proof, and a wrong code keeps the
    // challenge open until the attempt bound.
    let StaffSignInStart::SecondFactor { handle, expires_at } = rig
        .store
        .start_staff_sign_in(&user("hai_buoc").into(), PASSWORD)
        .await
        .unwrap()
    else {
        panic!("staff first factor");
    };
    assert!(expires_at > time::OffsetDateTime::now_utc());
    let code = rig.code(&handle, "staff_sign_in").await;
    assert!(matches!(
        rig.store.complete_sign_in(&handle, &code).await.unwrap(),
        SignInOutcome::Rejected(ChallengeRejection::ChallengeClosed)
    ));
    let wrong = vink_identity::email_code::Code::parse(if code.expose() == "000000" {
        "000001"
    } else {
        "000000"
    })
    .unwrap();
    assert!(matches!(
        rig.store
            .complete_staff_sign_in(&handle, &wrong)
            .await
            .unwrap(),
        SignInOutcome::Rejected(ChallengeRejection::InvalidCode)
    ));
    let SignInOutcome::Authenticated(staff) = rig
        .store
        .complete_staff_sign_in(&handle, &code)
        .await
        .unwrap()
    else {
        panic!("staff second factor");
    };
    // #747 Q14: eight hours, no sliding renewal; Product keeps thirty days.
    let product = sign_in(&rig, "hai_buoc", SessionPurpose::Product).await;
    assert_eq!(
        staff.expires_at - staff.authenticated_at,
        time::Duration::hours(8)
    );
    assert_eq!(
        product.expires_at - product.authenticated_at,
        time::Duration::days(30)
    );
    // The code is spent.
    assert!(matches!(
        rig.store
            .complete_staff_sign_in(&handle, &code)
            .await
            .unwrap(),
        SignInOutcome::Rejected(ChallengeRejection::ChallengeClosed)
    ));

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

/// #747 Q14: the second factor is bound to the password version and the address generation the
/// first factor read. A reset or a disable in between closes it; the code is spent.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn a_credential_change_between_the_factors_closes_the_staff_sign_in(pool: PgPool) {
    let rig = Rig::new(&pool);
    let first = account_with_password(&pool, &rig, "giua_hai_buoc").await;
    let start = || async {
        forget_recent_codes(&rig).await;
        let StaffSignInStart::SecondFactor { handle, .. } = rig
            .store
            .start_staff_sign_in(&user("giua_hai_buoc").into(), PASSWORD)
            .await
            .unwrap()
        else {
            panic!("staff first factor");
        };
        let code = rig.code(&handle, "staff_sign_in").await;
        (handle, code)
    };
    // Password changed after the first factor.
    let (handle, code) = start().await;
    sqlx::query("UPDATE account_passwords SET version = version + 1 WHERE account_id = $1")
        .bind(first.account_id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        rig.store
            .complete_staff_sign_in(&handle, &code)
            .await
            .unwrap(),
        SignInOutcome::Rejected(ChallengeRejection::ChallengeClosed)
    ));
    sqlx::query("UPDATE account_passwords SET version = version - 1 WHERE account_id = $1")
        .bind(first.account_id)
        .execute(&pool)
        .await
        .unwrap();
    let consumed: bool =
        sqlx::query_scalar("SELECT consumed_at IS NOT NULL FROM email_challenges WHERE id = $1")
            .bind(handle.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(consumed, "a refused second factor still spends its code");

    // Address generation moved after the first factor.
    let (handle, code) = start().await;
    sqlx::query("UPDATE account_emails SET generation = generation + 1 WHERE account_id = $1")
        .bind(first.account_id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        rig.store
            .complete_staff_sign_in(&handle, &code)
            .await
            .unwrap(),
        SignInOutcome::Rejected(ChallengeRejection::ChallengeClosed)
    ));

    // Disabled after the first factor.
    let (handle, code) = start().await;
    disable_account(&pool, first.account_id).await.unwrap();
    assert!(matches!(
        rig.store
            .complete_staff_sign_in(&handle, &code)
            .await
            .unwrap(),
        SignInOutcome::Rejected(ChallengeRejection::AccountDisabled)
    ));
    let staff: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sessions WHERE account_id = $1 AND purpose = 'staff'",
    )
    .bind(first.account_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(staff, 0);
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
    let product = sign_in_with(&rig, "dat_lai", "mat-khau-moi-sau-reset", Product).await;
    let staff = sign_in_with(&rig, "dat_lai", "mat-khau-moi-sau-reset", Staff).await;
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
    assert!(matches!(
        rig.store
            .start_staff_sign_in(&user("dat_lai").into(), "mat-khau-moi-sau-reset")
            .await
            .unwrap(),
        StaffSignInStart::Rejected(StaffSignInRejection::AccountDisabled)
    ));
    assert_eq!(
        rig.store
            .sign_in_password(&user("dat_lai").into(), "mat-khau-moi-sau-reset")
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
            .start_staff_sign_in(&user("dua_lenh").into(), PASSWORD)
            .await
            .unwrap()
    });
    let blocked = wait_for_blocked_transaction(&pool).await;
    disable.commit().await.unwrap();
    let outcome = racing.await.unwrap();
    assert!(
        blocked,
        "the staff sign-in did not wait for the account lock"
    );
    assert!(matches!(
        outcome,
        StaffSignInStart::Rejected(StaffSignInRejection::AccountDisabled)
    ));
    let mailed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM email_challenges WHERE account_id = $1 AND purpose = 'staff_sign_in'",
    )
    .bind(account)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(mailed, 0, "a disabled account gets no second-factor code");
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sessions WHERE account_id = $1 AND revoked_at IS NULL",
    )
    .bind(account)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(active, 0);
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
        [
            20261210000000,
            20261211000000,
            20261214000000,
            20261222000000,
            20261223000000,
            20261228000000,
            20261228010000,
            20261231000000,
            20261231010000
        ],
        "only the purpose, second-factor, registration-session, google-sign-in and automation migrations were pending"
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
    // Rollback runs newest first: the second-factor down migration, then the purpose one.
    let live_staff = sign_in(&rig, "phien_cu", Staff).await;
    sqlx::raw_sql(concat!(
        include_str!("../../migrations-rollback/20261231010000_factor_recovery.down.sql"),
        "\n",
        include_str!("../../migrations-rollback/20261231000000_second_factor.down.sql")
    ))
    .execute(&pool)
    .await
    .unwrap();
    for down in [DOWN_SECOND_FACTOR, DOWN] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql(down).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
    }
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
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [
            20261210000000,
            20261211000000,
            20261231000000,
            20261231010000
        ]
    );
    assert_eq!(verify(&rig, &legacy, Product).await, Ok(legacy.account_id));
    assert_eq!(
        verify(&rig, &live_staff, Staff).await,
        Err(CredentialRejection::Unknown),
        "a Staff session deleted by rollback never comes back"
    );
}

/// #747 Q14 upgrade: every Staff session issued before Staff MFA (one factor, Product lifetime)
/// is revoked by the migration; Product sessions stay. The down migration removes pending second
/// factors and revokes Staff sessions again, so an older binary inherits none of them.
#[sqlx::test(migrations = false)]
async fn the_second_factor_migration_retires_single_factor_staff_sessions(pool: PgPool) {
    use SessionPurpose::{Product, Staff};
    MIGRATOR.run_to(20261210000000, &pool).await.unwrap();
    let rig = Rig::new(&pool);
    let product = account_with_password(&pool, &rig, "truoc_mfa").await;
    // A Staff row exactly as the #744 binary wrote it: staff prefix and hash, 30 days.
    let single = SessionCredential::generate(Staff).unwrap();
    let single_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO sessions (id, account_id, token_hash, expires_at, purpose)
         VALUES ($1, $2, $3, now() + interval '30 days', 'staff')",
    )
    .bind(single_id)
    .bind(product.account_id)
    .bind(single.hash().as_slice())
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        rig.store
            .verify_for(&single.encode(), Staff)
            .await
            .unwrap()
            .is_ok()
    );
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [
            20261211000000,
            20261214000000,
            20261222000000,
            20261223000000,
            20261228000000,
            20261228010000,
            20261231000000,
            20261231010000
        ]
    );
    assert_eq!(
        rig.store.verify_for(&single.encode(), Staff).await.unwrap(),
        Err(CredentialRejection::Revoked)
    );
    let reason: String = sqlx::query_scalar("SELECT revoked_reason FROM sessions WHERE id = $1")
        .bind(single_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(reason, "purpose_retired");
    assert_eq!(
        verify(&rig, &product, Product).await,
        Ok(product.account_id)
    );

    // A pending second factor and a two-factor Staff session, then rollback.
    let staff = sign_in(&rig, "truoc_mfa", Staff).await;
    let StaffSignInStart::SecondFactor { handle, .. } = rig
        .store
        .start_staff_sign_in(&user("truoc_mfa").into(), PASSWORD)
        .await
        .unwrap()
    else {
        panic!("staff first factor");
    };
    sqlx::raw_sql(concat!(
        include_str!("../../migrations-rollback/20261231010000_factor_recovery.down.sql"),
        "\n",
        include_str!("../../migrations-rollback/20261231000000_second_factor.down.sql")
    ))
    .execute(&pool)
    .await
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(DOWN_SECOND_FACTOR)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let pending: i64 = sqlx::query_scalar("SELECT count(*) FROM email_challenges WHERE id = $1")
        .bind(handle.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(pending, 0);
    assert_eq!(
        verify(&rig, &staff, Staff).await,
        Err(CredentialRejection::Revoked)
    );
    assert_eq!(
        verify(&rig, &product, Product).await,
        Ok(product.account_id)
    );
    assert_eq!(schema_state(&pool).await.unwrap(), SchemaState::Pending);
    assert_eq!(
        migrate(&pool).await.unwrap().applied,
        [20261211000000, 20261231000000, 20261231010000]
    );
}

/// #747 Q14 (proposed ceiling, under review): Staff second-factor codes count per account, ten
/// per window, and do not use up the shared per-address ceiling of the other purposes; the eleventh
/// is refused before anything is mailed.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn staff_codes_have_their_own_per_account_ceiling(pool: PgPool) {
    let rig = Rig::new(&pool);
    let first = account_with_password(&pool, &rig, "tran_ma").await;
    forget_recent_codes(&rig).await;
    for _ in 0..10 {
        assert!(matches!(
            rig.store
                .start_staff_sign_in(&user("tran_ma").into(), PASSWORD)
                .await
                .unwrap(),
            StaffSignInStart::SecondFactor { .. }
        ));
    }
    let mailed = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM email_challenges WHERE account_id = $1 AND purpose = 'staff_sign_in'",
        )
        .bind(first.account_id)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    assert_eq!(mailed().await, 10);
    assert!(matches!(
        rig.store
            .start_staff_sign_in(&user("tran_ma").into(), PASSWORD)
            .await
            .unwrap(),
        StaffSignInStart::Rejected(StaffSignInRejection::CodeRateLimited(_))
    ));
    assert_eq!(mailed().await, 10, "a refused code is not mailed");
    // The account's address still receives a Product code: Staff codes are counted apart.
    let address: String =
        sqlx::query_scalar("SELECT address FROM account_emails WHERE account_id = $1")
            .bind(first.account_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(matches!(
        rig.store
            .start_sign_in(&EmailAddress::parse(&address).unwrap())
            .await
            .unwrap(),
        ChallengeOutcome::Issued { .. }
    ));
}

/// PR 02 / AC-02 / AC-04: real Unix socket + PostgreSQL roundtrip over Protobuf & JSON rollback
/// covering Product/Staff MFA sessions, wrong purpose refusal, and idempotent account-deletion
/// reconciliation after a simulated lost ACK.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn protobuf_unix_socket_sessions_mfa_and_deletion_rollback_reconcile(pool: PgPool) {
    use axum::Router;
    use axum::body::Body;
    use axum::extract::connect_info::ConnectInfo;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use prost::Message as _;
    use tower::ServiceExt;
    use vink_identity::authority::{Authority, MethodCapabilities};
    use vink_identity::http::{IdentityState, Peer, router};
    use vink_identity::proto::rpc_pb;

    let rig = Rig::new(&pool);
    let acct = account_with_password(&pool, &rig, "pb_socket_user").await;
    forget_recent_codes(&rig).await;

    let uid = 501u32;
    let authority = Authority::new_native(
        rig.store.clone(),
        MethodCapabilities {
            email_code: true,
            password: true,
        },
    );
    let app_router: Router = router(IdentityState::new(pool.clone(), authority, Some(uid)))
        .layer(axum::Extension(ConnectInfo(Peer { uid: Some(uid) })));

    let post_pb = |path: String, body: Vec<u8>| {
        let r = app_router.clone();
        async move {
            let resp = r
                .oneshot(
                    Request::post(path)
                        .header("content-type", "application/protobuf")
                        .header("accept", "application/protobuf")
                        .body(Body::from(body))
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = resp.status().as_u16();
            let bytes = resp
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec();
            (status, bytes)
        }
    };

    // 1. Staff password sign-in (step 1) -> SecondFactorRequired over Protobuf
    let (status, sf_bytes) = post_pb(
        "/identity/v1/password/sign-in".into(),
        rpc_pb::SignInPasswordRequest {
            username: Some("pb_socket_user".into()),
            password: Some(PASSWORD.into()),
            purpose: Some(rpc_pb::SessionPurpose::Staff as i32),
            email: None,
        }
        .encode_to_vec(),
    )
    .await;
    assert_eq!(status, 200);
    let sf = rpc_pb::SignInPasswordResponse::decode(sf_bytes.as_slice()).unwrap();
    let challenge = match sf.outcome.unwrap() {
        rpc_pb::sign_in_password_response::Outcome::SecondFactorRequired(s) => s.challenge,
        other => panic!("expected second factor required, got {other:?}"),
    };
    let parsed_handle = vink_identity::credential::ChallengeHandle::parse(&challenge).unwrap();
    let code = rig.code(&parsed_handle, "staff_sign_in").await;

    // 2. Staff complete sign-in -> Staff credential with both factors
    let (status, issued_bytes) = post_pb(
        "/identity/v1/sign-in/complete".into(),
        rpc_pb::SignInCompleteRequest {
            staff_credential: None,
            challenge: Some(challenge),
            code: Some(code.expose().into()),
            purpose: Some(rpc_pb::SessionPurpose::Staff as i32),
        }
        .encode_to_vec(),
    )
    .await;
    assert_eq!(status, 200);
    let issued = rpc_pb::SignInResponse::decode(issued_bytes.as_slice()).unwrap();
    let staff_cred = match issued.outcome.unwrap() {
        rpc_pb::sign_in_response::Outcome::Authenticated(a) => {
            assert_eq!(a.factors.len(), 2);
            let sess = a.session.unwrap();
            assert_eq!(sess.purpose, rpc_pb::SessionPurpose::Staff as i32);
            sess.credential
        }
        other => panic!("expected staff authenticated, got {other:?}"),
    };

    // 3. Verify Staff credential at Staff vs Product (Product rejects WrongPurpose)
    let (status, ver_staff) = post_pb(
        "/identity/v1/verify-credential".into(),
        rpc_pb::VerifyCredentialRequest {
            credential: Some(staff_cred.clone()),
            purpose: Some(rpc_pb::SessionPurpose::Staff as i32),
        }
        .encode_to_vec(),
    )
    .await;
    assert_eq!(status, 200);
    assert!(matches!(
        rpc_pb::VerifyCredentialResponse::decode(ver_staff.as_slice())
            .unwrap()
            .outcome,
        Some(rpc_pb::verify_credential_response::Outcome::Authenticated(
            _
        ))
    ));

    let (status, ver_wrong) = post_pb(
        "/identity/v1/verify-credential".into(),
        rpc_pb::VerifyCredentialRequest {
            credential: Some(staff_cred),
            purpose: None,
        }
        .encode_to_vec(),
    )
    .await;
    assert_eq!(status, 200);
    assert!(matches!(
        rpc_pb::VerifyCredentialResponse::decode(ver_wrong.as_slice())
            .unwrap()
            .outcome,
        Some(rpc_pb::verify_credential_response::Outcome::Rejected(r))
            if r.reason == Some(rpc_pb::CredentialRejection::WrongPurpose as i32)
    ));

    // 4. Commit account deletion over Protobuf, simulate dropped ACK, reconcile over JSON rollback
    let op_id = Uuid::now_v7();
    let (status, receipt_pb_bytes) = post_pb(
        "/identity/v1/account-deletion/confirm".into(),
        rpc_pb::AccountDeletionConfirmRequest {
            method: Some(rpc_pb::account_deletion_confirm_request::Method::Password(
                rpc_pb::AccountDeletionPasswordProof {
                    // A signed-in browser names nobody: the account is the session's (#1357).
                    username: None,
                    password: Some(PASSWORD.into()),
                    expected: Some(acct.account_id.to_string()),
                    operation_id: Some(op_id.to_string()),
                    email: None,
                },
            )),
        }
        .encode_to_vec(),
    )
    .await;
    assert_eq!(status, 200);
    let receipt_pb = rpc_pb::AccountDeletionReceipt::decode(receipt_pb_bytes.as_slice()).unwrap();
    assert_eq!(receipt_pb.account_id, acct.account_id.to_string());
    assert_eq!(receipt_pb.operation_id, op_id.to_string());

    // Simulate rollback to JSON and query status with the same operation_id -> identical receipt
    let status_resp = app_router
        .clone()
        .oneshot(
            Request::post("/identity/v1/account-deletion/status")
                .header("content-type", "application/json")
                .header("accept", "application/json")
                .body(Body::from(json!({ "operation_id": op_id }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(status_resp.status().as_u16(), 200);
    let json_receipt: Value =
        serde_json::from_slice(&status_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert_eq!(json_receipt["account_id"], receipt_pb.account_id);
    assert_eq!(json_receipt["operation_id"], receipt_pb.operation_id);
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn staff_reauthentication_binds_the_live_session_and_replaces_the_previous_code(
    pool: PgPool,
) {
    use SessionPurpose::Staff;
    let rig = Rig::new(&pool);
    let product = account_with_password(&pool, &rig, "reauth_test").await;
    let first = sign_in(&rig, "reauth_test", Staff).await;
    let other = sign_in(&rig, "reauth_test", Staff).await;
    let token = first.credential.encode();
    let other_token = other.credential.encode();
    let mailed = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM mail_deliveries WHERE purpose = 'staff_sign_in'",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let before = mailed().await;
    assert!(matches!(
        rig.store
            .start_staff_reauthentication(&product.credential.encode(), None, PASSWORD)
            .await
            .unwrap(),
        StaffSignInStart::Rejected(StaffSignInRejection::CredentialRejected)
    ));
    account_with_password(&pool, &rig, "different").await;
    assert!(matches!(
        rig.store
            .start_staff_reauthentication(&token, Some(user("different").into()), PASSWORD)
            .await
            .unwrap(),
        StaffSignInStart::Rejected(StaffSignInRejection::InvalidCredentials)
    ));
    assert_eq!(mailed().await, before);

    let start = || async {
        forget_recent_codes(&rig).await;
        let StaffSignInStart::SecondFactor { handle, .. } = rig
            .store
            .start_staff_reauthentication(&token, None, PASSWORD)
            .await
            .unwrap()
        else {
            panic!("no code")
        };
        let code = rig.code(&handle, "staff_sign_in").await;
        (handle, code)
    };
    let (old, old_code) = start().await;
    let (current, code) = start().await;
    for (handle, value, session) in [
        (&old, &old_code, Some(token.as_str())),
        (&current, &code, None),
        (&current, &code, Some(other_token.as_str())),
    ] {
        assert!(matches!(
            rig.store
                .complete_staff_challenge(handle, value, session)
                .await
                .unwrap(),
            SignInOutcome::Rejected(ChallengeRejection::ChallengeClosed)
        ));
    }
    assert!(matches!(
        rig.store
            .complete_staff_challenge(&current, &code, Some(&token))
            .await
            .unwrap(),
        SignInOutcome::Authenticated(_)
    ));
    let (handle, code) = start().await;
    rig.store.revoke_for(&token, Staff).await.unwrap();
    assert!(matches!(
        rig.store
            .complete_staff_challenge(&handle, &code, Some(&token))
            .await
            .unwrap(),
        SignInOutcome::Rejected(ChallengeRejection::ChallengeClosed)
    ));
    sqlx::query("UPDATE sessions SET created_at=now()-interval '9 hours', expires_at=now()-interval '1 hour' WHERE id=$1")
        .bind(other.session_id).execute(&pool).await.unwrap();
    let before = mailed().await;
    for credential in [&token, &other_token] {
        assert!(matches!(
            rig.store
                .start_staff_reauthentication(credential, None, PASSWORD)
                .await
                .unwrap(),
            StaffSignInStart::Rejected(StaffSignInRejection::CredentialRejected)
        ));
    }
    assert_eq!(mailed().await, before);
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn staff_reauthentication_and_login_share_ten_attempts_in_fifteen_minutes(pool: PgPool) {
    let rig = Rig::new(&pool);
    account_with_password(&pool, &rig, "reauth_rate").await;
    let staff = sign_in(&rig, "reauth_rate", SessionPurpose::Staff).await;
    let token = staff.credential.encode();
    let name = user("reauth_rate").into();
    let wrong = "wrong-password-test";
    for n in 0..10 {
        let answer = if n % 2 == 0 {
            rig.store
                .start_staff_reauthentication(&token, None, wrong)
                .await
        } else {
            rig.store.start_staff_sign_in(&name, wrong).await
        };
        assert!(matches!(
            answer.unwrap(),
            StaffSignInStart::Rejected(StaffSignInRejection::InvalidCredentials)
        ));
    }
    for answer in [
        rig.store
            .start_staff_reauthentication(&token, None, PASSWORD)
            .await,
        rig.store.start_staff_sign_in(&name, PASSWORD).await,
    ] {
        assert!(matches!(
            answer.unwrap(),
            StaffSignInStart::Rejected(StaffSignInRejection::RateLimited)
        ));
    }
    assert_eq!(
        verify(&rig, &staff, SessionPurpose::Staff).await,
        Ok(staff.account_id)
    );
    assert_eq!(sqlx::query("UPDATE password_login_attempts SET created_at=clock_timestamp()-interval '901 seconds' WHERE account_id=$1")
        .bind(staff.account_id).execute(&pool).await.unwrap().rows_affected(),10);
    assert!(matches!(
        rig.store
            .start_staff_reauthentication(&token, Some(name), PASSWORD)
            .await
            .unwrap(),
        StaffSignInStart::SecondFactor { .. }
    ));
}

async fn wait_for_blocked_transaction(pool: &PgPool) -> bool {
    let mut blocked = false;
    for _ in 0..400 {
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
              WHERE datname = current_database() AND cardinality(pg_blocking_pids(pid)) > 0",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if count > 0 {
            blocked = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    blocked
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn staff_reauthentication_racing_logout_rolls_back_the_outbox(pool: PgPool) {
    let rig = Rig::new(&pool);
    account_with_password(&pool, &rig, "race_signout").await;
    let first = sign_in(&rig, "race_signout", SessionPurpose::Staff).await;
    let mailed = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM mail_deliveries WHERE purpose='staff_sign_in'",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let before = mailed().await;
    let mut logout = pool.begin().await.unwrap();
    sqlx::query(
        "UPDATE sessions SET revoked_at=clock_timestamp(), revoked_reason='logout' WHERE id=$1",
    )
    .bind(first.session_id)
    .execute(&mut *logout)
    .await
    .unwrap();
    let store = rig.store.clone();
    let token = first.credential.encode();
    let racing = tokio::spawn(async move {
        store
            .start_staff_reauthentication(&token, None, PASSWORD)
            .await
            .unwrap()
    });
    let blocked = wait_for_blocked_transaction(&pool).await;
    logout.commit().await.unwrap();
    assert!(
        blocked,
        "issuer must lock the session before committing the mail"
    );
    assert!(matches!(
        racing.await.unwrap(),
        StaffSignInStart::Rejected(StaffSignInRejection::CredentialRejected)
    ));
    assert_eq!(mailed().await, before);
}

/// Only a live Staff session may resolve a batch. Deleted accounts retain a receipt.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn staff_member_emails_require_live_staff_and_only_return_verified_addresses(pool: PgPool) {
    const PATH: &str = "/identity/v1/staff/members/emails";
    let rig = Rig::new(&pool);
    let product = account_with_password(&pool, &rig, "quan_tri").await;
    let staff = sign_in(&rig, "quan_tri", SessionPurpose::Staff).await;
    let verified = Uuid::now_v7();
    let pending = Uuid::now_v7();
    let deleted = Uuid::now_v7();
    // Current schema admits only verified rows. Relax the constraint in this isolated
    // database to prove the read predicate also excludes a pending address.
    sqlx::query("ALTER TABLE account_emails ALTER COLUMN verified_at DROP NOT NULL")
        .execute(&pool)
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("INSERT INTO accounts (id) VALUES ($1),($2),($3)")
        .bind(verified)
        .bind(pending)
        .bind(deleted)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("INSERT INTO account_emails (account_id,address,verified_at) VALUES ($1,'tested@example.test',now()),($2,'pending@example.test',NULL)")
        .bind(verified).bind(pending).execute(&mut *tx).await.unwrap();
    sqlx::query("INSERT INTO account_deletions (account_id,operation_id) VALUES ($1,$2)")
        .bind(deleted)
        .bind(Uuid::now_v7())
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let request =
        |ids: Vec<Uuid>| json!({"credential": staff.credential.encode(), "subject_ids": ids});
    let (status, body) = rig
        .rpc(PATH, request(vec![pending, verified, deleted, verified]))
        .await;
    assert_eq!(status.as_u16(), 200);
    assert_eq!(
        body,
        json!({"items":[
            {"subject_id":pending,"status":"absent"},
            {"subject_id":verified,"status":"verified","verified_email":"tested@example.test"},
            {"subject_id":deleted,"status":"deleted"}
        ]})
    );
    for (size, expected) in [(0, 400), (100, 200), (101, 400)] {
        let (status, _) = rig.rpc(PATH, request(vec![verified; size])).await;
        assert_eq!(status.as_u16(), expected);
    }
    let (status, body) = rig
        .rpc(
            PATH,
            json!({"credential":product.credential.encode(),"subject_ids":[verified]}),
        )
        .await;
    assert_eq!(status.as_u16(), 403);
    assert_eq!(body["error"]["code"], "credential_rejected");
    assert!(!body.to_string().contains("@example.test"));
    let expired = sign_in(&rig, "quan_tri", SessionPurpose::Staff).await;
    sqlx::query("UPDATE sessions SET created_at = now() - interval '9 hours', expires_at = now() - interval '1 hour' WHERE id=$1")
        .bind(expired.session_id).execute(&pool).await.unwrap();
    let (status, body) = rig
        .rpc(
            PATH,
            json!({"credential":expired.credential.encode(),"subject_ids":[verified]}),
        )
        .await;
    assert_eq!(status.as_u16(), 403);
    assert_eq!(body["error"]["code"], "credential_rejected");
    assert!(!body.to_string().contains("@example.test"));
    disable_account(&pool, staff.account_id).await.unwrap();
    let (status, body) = rig.rpc(PATH, request(vec![verified])).await;
    assert_eq!(status.as_u16(), 403);
    assert_eq!(body["error"]["code"], "account_disabled");
    assert!(!body.to_string().contains("@example.test"));
}
