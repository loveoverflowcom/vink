//! Registration proof and session ownership through the real Identity router, PostgreSQL and private local outbox.

use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::connect_info::ConnectInfo;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::Notify;
use tower::ServiceExt;
use uuid::Uuid;
use vink_identity::accounts::{AccountStore, StoreError};
use vink_identity::authority::{Authority, MethodCapabilities};
use vink_identity::credential::ChallengeHandle;
use vink_identity::delivery::{DeliveryPolicy, Worker};
use vink_identity::email_code::{Code, EmailAddress, Policy};
use vink_identity::http::{IdentityState, Peer, router};
use vink_identity::mail::LocalOutbox;
use vink_identity::outcome::{ChallengeOutcome, NewSession, PasswordRegistrationError};
use vink_identity::password::{Password, Username};

const PASSWORD: &str = "mat-khau-dai-2026";
const EMAIL: &str = "ban-thao@example.test";
const PREFIX: &str = "/identity/v1/password/register";
const CALLER: u32 = 501;

pub(super) struct Rig {
    pub(super) store: AccountStore,
    pub(super) pool: PgPool,
    pub(super) http: Router,
    worker: Worker,
    outbox: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.outbox);
    }
}

impl Rig {
    pub(super) fn new(pool: &PgPool) -> Self {
        let outbox =
            std::env::temp_dir().join(format!("vink-registration-outbox-{}", Uuid::now_v7()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&outbox)
            .unwrap();
        let wake = Arc::new(Notify::new());
        let policy = Policy {
            max_email_changes_per_window: 20,
            ..Policy::default()
        };
        let store = AccountStore::new(pool.clone(), policy, wake.clone());
        let authority = Authority::new_native(
            store.clone(),
            MethodCapabilities {
                email_code: true,
                password: true,
            },
        );
        let http = router(IdentityState::new(pool.clone(), authority, Some(CALLER)))
            .layer(axum::Extension(ConnectInfo(Peer { uid: Some(CALLER) })));
        let worker = Worker::new(
            pool.clone(),
            Arc::new(LocalOutbox::open(&outbox).unwrap()),
            DeliveryPolicy::default(),
            wake,
        );
        Self {
            store,
            pool: pool.clone(),
            http,
            worker,
            outbox,
        }
    }

    pub(super) async fn rpc(&self, path: &str, payload: Value) -> (StatusCode, Value) {
        let response = self
            .http
            .clone()
            .oneshot(
                Request::post(path)
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            if body.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&body).unwrap()
            },
        )
    }

    pub(super) async fn code(&self, handle: &ChallengeHandle, purpose: &str) -> Code {
        self.worker.run_once().await.unwrap();
        let text = std::fs::read_to_string(self.outbox.join(format!("{}.txt", handle.id.simple())))
            .unwrap();
        assert!(
            text.lines()
                .any(|line| line == format!("X-Vink-Purpose: {purpose}"))
        );
        Code::parse(
            text.lines()
                .find_map(|line| line.strip_prefix("X-Vink-Code: "))
                .unwrap(),
        )
        .unwrap()
    }

    pub(super) async fn sign_in_proof(&self, email: &str) -> (ChallengeHandle, Code) {
        let ChallengeOutcome::Issued { handle, .. } = self
            .store
            .start_sign_in(&EmailAddress::parse(email).unwrap())
            .await
            .unwrap()
        else {
            panic!("no issuance")
        };
        let code = self.code(&handle, "sign_in").await;
        (handle, code)
    }
}

pub(super) async fn proof(
    pool: &PgPool,
    store: &AccountStore,
    address: &EmailAddress,
) -> (ChallengeHandle, Code) {
    let rig = Rig::new(pool);
    let ChallengeOutcome::Issued { handle, .. } = store.start_registration(address).await.unwrap()
    else {
        panic!("expected issuance")
    };
    let code = rig.code(&handle, "register_password").await;
    (handle, code)
}

pub(super) async fn register(
    pool: &PgPool,
    store: &AccountStore,
    user: &Username,
    password: &Password,
) -> Result<Result<NewSession, PasswordRegistrationError>, StoreError> {
    let email = EmailAddress::parse(&format!("{}@example.test", Uuid::now_v7())).unwrap();
    let (handle, code) = proof(pool, store, &email).await;
    store
        .register_password(&email, &handle, &code, Some(user), password)
        .await
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn deletion_rpc_rolls_back_a_valid_proof_and_returns_the_committed_receipt(pool: PgPool) {
    let rig = Rig::new(&pool);
    // An outstanding registration proof must not survive deletion of a legacy account.
    let (registration, otp) = rig.sign_in_proof(EMAIL).await;
    let (_, pending) = rig
        .rpc(
            "/identity/v1/sign-in/complete",
            json!({"challenge": registration.encode(), "code": otp.expose()}),
        )
        .await;
    assert_eq!(pending["outcome"], "registration_required");
    // Provision an existing email-only account directly through the legacy store helper,
    // since native HTTP sign-in routes new emails to Stage 3 password setup.
    let (login, login_code) = rig.sign_in_proof(EMAIL).await;
    let vink_identity::outcome::SignInOutcome::Authenticated(session) = rig
        .store
        .complete_sign_in(&login, &login_code)
        .await
        .unwrap()
    else {
        panic!("expected legacy email-only account sign-in");
    };
    let account = session.account_id.to_string();
    let (status, challenge) = rig
        .rpc(
            "/identity/v1/account-deletion/challenges",
            json!({"email": EMAIL, "expected": account}),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let handle = ChallengeHandle::parse(challenge["challenge"].as_str().unwrap()).unwrap();
    let code = rig.code(&handle, "delete_account").await;
    let confirm = |operation| {
        rig.rpc(
            "/identity/v1/account-deletion/confirm",
            json!({
                "method": "email_code", "challenge": handle.encode(), "code": code.expose(),
                "expected": account, "operation_id": operation
            }),
        )
    };

    let (status, rejection) = confirm(Uuid::nil()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(rejection["error"]["code"], "malformed_request");

    let operation = Uuid::now_v7();
    let (status, receipt) = confirm(operation).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(receipt["account_id"], account);
    let remaining: i64 =
        sqlx::query_scalar("SELECT count(*) FROM registration_sessions WHERE address = $1")
            .bind(EMAIL)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(remaining, 0);
    assert_eq!(receipt["operation_id"], operation.to_string());
    assert!(receipt["accepted_at"].is_string());
    let (status, stored) = rig
        .rpc(
            "/identity/v1/account-deletion/status",
            json!({"operation_id": operation}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(stored, receipt);
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn registration_proof_is_bound_to_mailbox_purpose_and_one_commit(pool: PgPool) {
    let rig = Rig::new(&pool);
    let (status, _) = rig
        .rpc(PREFIX, json!({"username":"writer", "password":PASSWORD}))
        .await;
    assert_ne!(status, StatusCode::OK);
    let (status, body) = rig
        .rpc(&format!("{PREFIX}/challenges"), json!({"email": EMAIL}))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let handle = ChallengeHandle::parse(body["challenge"].as_str().unwrap()).unwrap();
    let code = rig.code(&handle, "register_password").await;
    let (signin, signin_code) = rig.sign_in_proof(EMAIL).await;
    let req = |email: &str, handle: &ChallengeHandle, code: &Code| {
        json!({
            "email":email, "challenge":handle.encode(), "code":code.expose(), "username":"writer", "password":PASSWORD
        })
    };
    let wrong = Code::parse(if code.expose() == "000000" {
        "999999"
    } else {
        "000000"
    })
    .unwrap();
    assert_eq!(
        rig.rpc(PREFIX, req(EMAIL, &handle, &wrong)).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    for invalid in [
        req("other@example.test", &handle, &code),
        req(EMAIL, &signin, &signin_code),
    ] {
        assert_eq!(rig.rpc(PREFIX, invalid).await.0, StatusCode::CONFLICT);
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM accounts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    let (a, b) = tokio::join!(
        rig.rpc(PREFIX, req(EMAIL, &handle, &code)),
        rig.rpc(PREFIX, req(EMAIL, &handle, &code))
    );
    let mut statuses = [a.0, b.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    let verified = if a.0 == StatusCode::OK { a.1 } else { b.1 };
    let (status, binding) = rig
        .rpc(
            "/identity/v1/email/verified",
            json!({"credential":verified["session"]["credential"]}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(binding["verified_email"], EMAIL);
    let (other, other_code) = proof(&pool, &rig.store, &EmailAddress::parse(EMAIL).unwrap()).await;
    let mut fresh_username = req(EMAIL, &other, &other_code);
    fresh_username["username"] = json!("another_writer");
    let (status, refusal) = rig.rpc(PREFIX, fresh_username).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refusal["error"]["code"], "challenge_closed");
    let owner: (Uuid, String) = sqlx::query_as(
        "SELECT e.account_id, p.username FROM account_emails e
         JOIN account_passwords p ON p.account_id = e.account_id
         WHERE e.address = $1",
    )
    .bind(EMAIL)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        owner.0.to_string(),
        verified["subject"]["id"].as_str().unwrap()
    );
    assert_eq!(owner.1, "writer");
    let account_count: i64 = sqlx::query_scalar("SELECT count(*) FROM accounts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(account_count, 1);
    let spent: bool =
        sqlx::query_scalar("SELECT consumed_at IS NOT NULL FROM email_challenges WHERE id=$1")
            .bind(other.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(spent);
    let expired_address = EmailAddress::parse("expired@example.test").unwrap();
    let (expired, answer) = proof(&pool, &rig.store, &expired_address).await;
    sqlx::query("UPDATE email_challenges SET created_at=now()-interval '2 hours',expires_at=now()-interval '1 hour' WHERE id=$1")
        .bind(expired.id).execute(&pool).await.unwrap();
    assert_eq!(
        rig.rpc(PREFIX, req(expired_address.as_str(), &expired, &answer))
            .await
            .0,
        StatusCode::CONFLICT
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn registration_proof_recovery_preserves_accounts_and_attempt_limits(pool: PgPool) {
    let rig = Rig::new(&pool);
    let prove = async |email: &str| {
        let address = EmailAddress::parse(email).unwrap();
        proof(&pool, &rig.store, &address).await
    };
    let request = |email: &str, proof: &ChallengeHandle, code: &Code, username: &str| {
        json!({
            "email": email, "challenge": proof.encode(), "code": code.expose(),
            "username": username, "password": PASSWORD
        })
    };
    let writer = "occupied_writer";
    let (original, answer) = prove(EMAIL).await;
    assert_eq!(
        rig.rpc(PREFIX, request(EMAIL, &original, &answer, writer))
            .await
            .0,
        StatusCode::OK,
    );
    let (both, answer) = prove(EMAIL).await;
    let (status, refusal) = rig
        .rpc(PREFIX, request(EMAIL, &both, &answer, writer))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refusal["error"]["code"], "challenge_closed");

    // Provision a legacy email-only account directly through the store helper.
    let mail_only = "mail-only@example.test";
    let (login, answer) = rig.sign_in_proof(mail_only).await;
    let vink_identity::outcome::SignInOutcome::Authenticated(mail_owner) =
        rig.store.complete_sign_in(&login, &answer).await.unwrap()
    else {
        panic!("expected legacy email-only account sign-in");
    };
    let (mail_proof, answer) = prove(mail_only).await;
    let (status, refusal) = rig
        .rpc(
            PREFIX,
            request(mail_only, &mail_proof, &answer, "mail_writer"),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refusal["error"]["code"], "challenge_closed");
    let password_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM account_passwords WHERE account_id = $1")
            .bind(mail_owner.account_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(password_rows, 0);

    let new_mailbox = "rename@example.test";
    let (renamed, answer) = prove(new_mailbox).await;
    let (status, refusal) = rig
        .rpc(PREFIX, request(new_mailbox, &renamed, &answer, writer))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(refusal["reason"], "username_taken");
    assert_eq!(
        rig.rpc(
            PREFIX,
            request(new_mailbox, &renamed, &answer, "new_writer")
        )
        .await
        .0,
        StatusCode::OK,
        "the same proof is still valid after correcting the username",
    );

    let exhausted_mailbox = "exhausted@example.test";
    let (exhausted, answer) = prove(exhausted_mailbox).await;
    let wrong = Code::parse(if answer.expose() == "000000" {
        "999999"
    } else {
        "000000"
    })
    .unwrap();
    let limit = Policy::default().max_attempts;
    for attempt in 1..=limit {
        let (status, refusal) = rig
            .rpc(
                PREFIX,
                request(exhausted_mailbox, &exhausted, &wrong, "other_writer"),
            )
            .await;
        if attempt == limit {
            assert_eq!(status, StatusCode::CONFLICT);
            assert_eq!(refusal["error"]["code"], "challenge_closed");
        } else {
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(refusal["error"]["code"], "invalid_code");
        }
    }
    let (status, refusal) = rig
        .rpc(
            PREFIX,
            request(exhausted_mailbox, &exhausted, &answer, "other_writer"),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refusal["error"]["code"], "challenge_closed");
    let state: (i32, bool) = sqlx::query_as(
        "SELECT failed_attempts, consumed_at IS NOT NULL FROM email_challenges WHERE id = $1",
    )
    .bind(exhausted.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(state, (limit, false));
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM accounts), (SELECT count(*) FROM account_passwords), (SELECT count(*) FROM sessions)",
    ).fetch_one(&pool).await.unwrap();
    assert_eq!(counts, (3, 2, 3));
}

#[sqlx::test(migrations = false)]
async fn upgrade_retires_only_invalid_subjects_and_replays_existing_receipts(pool: PgPool) {
    use vink_identity::{accounts::review_legacy_email_accounts, persistence::MIGRATOR};
    MIGRATOR.run_to(20261205000000, &pool).await.unwrap();
    let valid = Uuid::now_v7();
    let missing = Uuid::now_v7();
    let malformed = Uuid::now_v7();
    sqlx::query("INSERT INTO accounts(id) VALUES ($1),($2),($3)")
        .bind(valid)
        .bind(missing)
        .bind(malformed)
        .execute(&pool)
        .await
        .unwrap();
    // Legacy lower-case uniqueness admits two byte sequences for the same canonical mailbox.
    sqlx::query("INSERT INTO account_emails VALUES ($1,'văn@example.test',now()),($2,$3,now())")
        .bind(valid)
        .bind(malformed)
        .bind("va\u{306}n@example.test")
        .execute(&pool)
        .await
        .unwrap();
    let verification: time::OffsetDateTime =
        sqlx::query_scalar("SELECT verified_at FROM account_emails WHERE account_id=$1")
            .bind(valid)
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query("ALTER TABLE account_emails ALTER COLUMN verified_at DROP NOT NULL")
        .execute(&pool)
        .await
        .unwrap();
    assert!(review_legacy_email_accounts(&pool, true).await.is_err());
    let touched: i64 = sqlx::query_scalar("SELECT count(*) FROM account_deletions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(touched, 0);
    sqlx::query("ALTER TABLE account_emails ALTER COLUMN verified_at SET NOT NULL")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        review_legacy_email_accounts(&pool, false).await.unwrap(),
        (3, 2)
    );
    assert!(MIGRATOR.run(&pool).await.is_err());
    assert_eq!(
        review_legacy_email_accounts(&pool, true).await.unwrap(),
        (3, 2)
    );
    assert_eq!(
        review_legacy_email_accounts(&pool, true).await.unwrap(),
        (1, 0)
    );
    let rig = Rig::new(&pool);
    let receipts = rig.store.pending_deletions(None).await.unwrap();
    assert_eq!(receipts.len(), 2);
    assert!(
        receipts
            .iter()
            .all(|r| [missing, malformed].contains(&r.account_id))
    );
    assert!(MIGRATOR.run(&pool).await.is_err());
    for receipt in receipts {
        rig.store
            .finish_deletion(receipt.operation_id)
            .await
            .unwrap();
        rig.store
            .finish_deletion(receipt.operation_id)
            .await
            .unwrap();
        assert_eq!(
            rig.store.deletion(receipt.operation_id).await.unwrap(),
            Some(receipt)
        );
    }
    MIGRATOR.run(&pool).await.unwrap();
    MIGRATOR.run(&pool).await.unwrap();
    let after: (Uuid, String, time::OffsetDateTime) =
        sqlx::query_as("SELECT account_id,address,verified_at FROM account_emails")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(after, (valid, "văn@example.test".into(), verification));
    assert!(
        sqlx::query("INSERT INTO accounts(id) VALUES ($1)")
            .bind(Uuid::now_v7())
            .execute(&pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE account_emails SET address='bad' WHERE account_id=$1")
            .bind(valid)
            .execute(&pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM account_emails WHERE account_id=$1")
            .bind(valid)
            .execute(&pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("INSERT INTO account_emails VALUES ($1,'revived@example.test',now())")
            .bind(missing)
            .execute(&pool)
            .await
            .is_err()
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn recovery_issues_only_bound_mail_and_supersedes_only_the_presented_handle(pool: PgPool) {
    let rig = Rig::new(&pool);
    let address = EmailAddress::parse(EMAIL).unwrap();
    let username = Username::parse("fixture_user").unwrap();
    let password = Password::parse(PASSWORD).unwrap();
    let (registration, otp) = proof(&pool, &rig.store, &address).await;
    let session = rig
        .store
        .register_password(&address, &registration, &otp, Some(&username), &password)
        .await
        .unwrap()
        .unwrap();
    let issue = |previous| rig.store.start_password_recovery(&address, previous);
    let ChallengeOutcome::Issued { handle: old, .. } = issue(None).await.unwrap() else {
        panic!("issuance")
    };
    let ChallengeOutcome::Issued {
        handle: current, ..
    } = issue(Some(&old)).await.unwrap()
    else {
        panic!("resend")
    };
    assert_ne!(old.id, current.id);
    let otp = rig.code(&current, "reset_password").await;
    let binding: (Uuid, i32, i64) = sqlx::query_as(
        "SELECT account_id, reset_password_version, reset_email_generation FROM email_challenges WHERE id=$1"
    ).bind(current.id).fetch_one(&pool).await.unwrap();
    assert_eq!(binding, (session.account_id, 1, 1));
    assert!(matches!(
        rig.store.complete_sign_in(&current, &otp).await.unwrap(),
        vink_identity::outcome::SignInOutcome::Rejected(_)
    ));
    let cancelled: bool = sqlx::query_scalar(
        "SELECT d.state = 'cancelled' AND d.code IS NULL AND c.consumed_at IS NOT NULL
        FROM mail_deliveries d JOIN email_challenges c ON c.id = d.challenge_id WHERE c.id = $1",
    )
    .bind(old.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(cancelled);
    assert!(!rig.outbox.join(format!("{}.txt", old.id.simple())).exists());
    let missing = EmailAddress::parse("missing@example.test").unwrap();
    let ChallengeOutcome::Issued { handle: decoy, .. } = rig
        .store
        .start_password_recovery(&missing, Some(&current))
        .await
        .unwrap()
    else {
        panic!("uniform issuance")
    };
    assert_eq!(decoy.encode().len(), current.encode().len());
    let no_delivery: bool = sqlx::query_scalar("SELECT account_id IS NULL AND reset_handle_hash IS NOT NULL AND
        NOT EXISTS (SELECT FROM mail_deliveries WHERE challenge_id=$1) FROM email_challenges WHERE id=$1")
        .bind(decoy.id).fetch_one(&pool).await.unwrap();
    assert!(no_delivery);
    let active: bool =
        sqlx::query_scalar("SELECT consumed_at IS NULL FROM email_challenges WHERE id=$1")
            .bind(current.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(active);
    assert!(
        rig.store
            .verify(&session.credential.encode())
            .await
            .unwrap()
            .is_ok()
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn recovery_has_one_commit_revokes_sessions_and_reconciles_without_replaying(pool: PgPool) {
    let rig = Rig::new(&pool);
    let address = EmailAddress::parse(EMAIL).unwrap();
    let username = Username::parse("recovery_fixture").unwrap();
    let original = Password::parse(PASSWORD).unwrap();
    let (proof, otp) = proof(&pool, &rig.store, &address).await;
    let session = rig
        .store
        .register_password(&address, &proof, &otp, Some(&username), &original)
        .await
        .unwrap()
        .unwrap();
    let second = rig
        .store
        .sign_in_password(&username.clone().into(), PASSWORD)
        .await
        .unwrap()
        .unwrap();
    let (login, login_code) = rig.sign_in_proof(EMAIL).await;
    let ChallengeOutcome::Issued { handle, .. } = rig
        .store
        .start_password_recovery(&address, None)
        .await
        .unwrap()
    else {
        panic!("fixture issuance")
    };
    let code = rig.code(&handle, "reset_password").await;
    let new_password = Password::parse("fixture-password-after").unwrap();
    let first_op = Uuid::now_v7();
    let second_op = Uuid::now_v7();
    assert_eq!(
        rig.store
            .password_recovery_status(&handle, first_op)
            .await
            .unwrap(),
        Some(false)
    );
    let (first, second_result) = tokio::join!(
        rig.store
            .complete_password_recovery(&handle, &code, new_password.clone(), first_op),
        rig.store
            .complete_password_recovery(&handle, &code, new_password.clone(), second_op)
    );
    let success = first.unwrap().is_ok();
    assert_ne!(success, second_result.unwrap().is_ok());
    // A dropped success response is reconciled with a read bound to the same handle and operation.
    assert_eq!(
        rig.store
            .password_recovery_status(&handle, first_op)
            .await
            .unwrap(),
        Some(success)
    );
    assert_eq!(
        rig.store
            .password_recovery_status(&handle, second_op)
            .await
            .unwrap(),
        Some(!success)
    );
    assert_eq!(
        rig.store
            .password_recovery_status(&ChallengeHandle::generate(handle.id).unwrap(), first_op)
            .await
            .unwrap(),
        None
    );
    let versions: (i32,i64,i64) = sqlx::query_as("SELECT p.version,
        (SELECT count(*) FROM sessions WHERE account_id=p.account_id),
        (SELECT count(*) FROM sessions WHERE account_id=p.account_id AND revoked_reason='password_reset')
        FROM account_passwords p WHERE p.account_id=$1")
        .bind(session.account_id).fetch_one(&pool).await.unwrap();
    assert_eq!(versions, (2, 2, 2));
    for prior in [session.credential, second.credential] {
        assert!(rig.store.verify(&prior.encode()).await.unwrap().is_err());
    }
    assert!(matches!(
        rig.store
            .complete_sign_in(&login, &login_code)
            .await
            .unwrap(),
        vink_identity::outcome::SignInOutcome::Rejected(_)
    ));
    assert!(
        rig.store
            .sign_in_password(&username.clone().into(), PASSWORD)
            .await
            .unwrap()
            .is_err()
    );
    assert_eq!(
        rig.store
            .sign_in_password(&username.clone().into(), new_password.expose())
            .await
            .unwrap()
            .unwrap()
            .account_id,
        session.account_id
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn recovery_expiry_and_failed_commit_preserve_credentials_and_sessions(pool: PgPool) {
    let rig = Rig::new(&pool);
    let address = EmailAddress::parse(EMAIL).unwrap();
    let (registration, otp) = proof(&pool, &rig.store, &address).await;
    let session = rig
        .store
        .register_password(
            &address,
            &registration,
            &otp,
            Some(&Username::parse("fixture").unwrap()),
            &Password::parse(PASSWORD).unwrap(),
        )
        .await
        .unwrap()
        .unwrap();
    let ChallengeOutcome::Issued { handle, .. } = rig
        .store
        .start_password_recovery(&address, None)
        .await
        .unwrap()
    else {
        panic!("fixture issuance")
    };
    let code = rig.code(&handle, "reset_password").await;
    let operation = Uuid::now_v7();
    sqlx::query("ALTER TABLE email_challenges ADD CONSTRAINT fixture_reject_receipt CHECK (reset_operation_id IS NULL)")
        .execute(&pool).await.unwrap();
    let reset = || {
        rig.store.complete_password_recovery(
            &handle,
            &code,
            Password::parse("valid-fixture-password").unwrap(),
            operation,
        )
    };
    assert!(reset().await.is_err());
    assert_eq!(
        rig.store
            .password_recovery_status(&handle, operation)
            .await
            .unwrap(),
        Some(false)
    );
    assert!(
        rig.store
            .verify(&session.credential.encode())
            .await
            .unwrap()
            .is_ok()
    );
    let unchanged: (i32, bool) = sqlx::query_as(
        "SELECT p.version,c.consumed_at IS NULL FROM account_passwords p
        JOIN email_challenges c ON c.account_id=p.account_id WHERE c.id=$1",
    )
    .bind(handle.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unchanged, (1, true));
    sqlx::query("ALTER TABLE email_challenges DROP CONSTRAINT fixture_reject_receipt")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE email_challenges SET created_at=now()-interval '2 hours',expires_at=now()-interval '1 hour' WHERE id=$1")
        .bind(handle.id).execute(&pool).await.unwrap();
    assert!(reset().await.unwrap().is_err());
    assert_eq!(
        rig.store
            .password_recovery_status(&handle, operation)
            .await
            .unwrap(),
        None
    );
    assert!(
        rig.store
            .verify(&session.credential.encode())
            .await
            .unwrap()
            .is_ok()
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn recovery_rejects_an_earlier_mailbox_generation_and_other_challenges_after_commit(
    pool: PgPool,
) {
    let rig = Rig::new(&pool);
    let address = EmailAddress::parse(EMAIL).unwrap();
    let username = Username::parse("owner").unwrap();
    let password = Password::parse(PASSWORD).unwrap();
    let (registration, otp) = proof(&pool, &rig.store, &address).await;
    let session = rig
        .store
        .register_password(&address, &registration, &otp, Some(&username), &password)
        .await
        .unwrap()
        .unwrap();
    let store = AccountStore::new(
        pool.clone(),
        Policy {
            max_challenges_per_window: 20,
            ..Policy::default()
        },
        Arc::new(Notify::new()),
    );
    async fn request(
        store: &AccountStore,
        rig: &Rig,
        address: &EmailAddress,
    ) -> (ChallengeHandle, Code) {
        let ChallengeOutcome::Issued { handle, .. } =
            store.start_password_recovery(address, None).await.unwrap()
        else {
            panic!("fixture issuance")
        };
        let otp = rig.code(&handle, "reset_password").await;
        (handle, otp)
    }
    let (stale, otp) = request(&store, &rig, &address).await;
    for target in [
        EmailAddress::parse("new@example.test").unwrap(),
        address.clone(),
    ] {
        let credential = session.credential.encode();
        let vink_identity::outcome::EmailChangeStart::Issued(ChallengeOutcome::Issued {
            handle,
            ..
        }) = store
            .start_email_change(&credential, &target)
            .await
            .unwrap()
        else {
            panic!("fixture email change")
        };
        let proof = rig.code(&handle, "change_email").await;
        assert!(matches!(
            store
                .complete_email_change(&credential, &handle, &proof)
                .await
                .unwrap(),
            vink_identity::outcome::EmailChangeOutcome::Changed
        ));
    }
    assert!(
        store
            .complete_password_recovery(&stale, &otp, password.clone(), Uuid::now_v7())
            .await
            .unwrap()
            .is_err()
    );
    let (a, first) = request(&store, &rig, &address).await;
    let (b, second) = request(&store, &rig, &address).await;
    let (ra, rb) = tokio::join!(
        store.complete_password_recovery(
            &a,
            &first,
            Password::parse("first-fixture-password").unwrap(),
            Uuid::now_v7()
        ),
        store.complete_password_recovery(
            &b,
            &second,
            Password::parse("second-fixture-password").unwrap(),
            Uuid::now_v7()
        )
    );
    assert_ne!(ra.unwrap().is_ok(), rb.unwrap().is_ok());
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT version FROM account_passwords WHERE account_id=$1")
            .bind(session.account_id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        2
    );
}

#[cfg(feature = "recovery-fixture")]
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn recovery_rpc_requires_explicit_fixture_and_returns_no_session(pool: PgPool) {
    let mut rig = Rig::new(&pool);
    let path = "/identity/v1/password/reset";
    let address = EmailAddress::parse(EMAIL).unwrap();
    let username = Username::parse("rpc_fixture").unwrap();
    let (registration, otp) = proof(&pool, &rig.store, &address).await;
    let original = rig
        .store
        .register_password(
            &address,
            &registration,
            &otp,
            Some(&username),
            &Password::parse(PASSWORD).unwrap(),
        )
        .await
        .unwrap()
        .unwrap();
    let start = format!("{path}/challenges");
    async fn check_closed(rig: &Rig) {
        let handle = ChallengeHandle::generate(Uuid::now_v7()).unwrap().encode();
        let op = Uuid::now_v7();
        for (operation, body) in [
            ("challenges", json!({"email": EMAIL})),
            (
                "complete",
                json!({"challenge":handle,"code":"123456","password":PASSWORD,"operation_id":op}),
            ),
            ("status", json!({"challenge":handle,"operation_id":op})),
        ] {
            let (status, reply) = rig
                .rpc(&format!("/identity/v1/password/reset/{operation}"), body)
                .await;
            assert_eq!(status, StatusCode::NOT_IMPLEMENTED, "{operation}");
            assert_eq!(reply["error"]["code"], "authority_not_configured");
        }
    }
    check_closed(&rig).await;
    for (email_code, password) in [(true, false), (false, true)] {
        let authority = Authority::new_native(
            rig.store.clone(),
            MethodCapabilities {
                email_code,
                password,
            },
        );
        rig.http = router(
            IdentityState::new(pool.clone(), authority, Some(CALLER))
                .for_password_recovery_fixture(),
        )
        .layer(axum::Extension(ConnectInfo(Peer { uid: Some(CALLER) })));
        check_closed(&rig).await;
    }
    let authority = Authority::new_native(
        rig.store.clone(),
        MethodCapabilities {
            email_code: true,
            password: true,
        },
    );
    rig.http = router(
        IdentityState::new(pool.clone(), authority, Some(CALLER)).for_password_recovery_fixture(),
    )
    .layer(axum::Extension(ConnectInfo(Peer { uid: Some(CALLER) })));
    let (status, pending) = rig.rpc(&start, json!({"email":EMAIL})).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let handle = ChallengeHandle::parse(pending["challenge"].as_str().unwrap()).unwrap();
    let otp = rig.code(&handle, "reset_password").await;
    let op = Uuid::now_v7();
    let request = json!({"challenge":handle.encode(),"operation_id":op,"code":otp.expose(),"password":"fixture-after-recovery"});
    let complete = format!("{path}/complete");
    assert_eq!(
        rig.rpc(&complete, request.clone()).await,
        (StatusCode::NO_CONTENT, Value::Null)
    );
    assert_eq!(
        rig.rpc(
            &format!("{path}/status"),
            json!({"challenge":handle.encode(),"operation_id":op})
        )
        .await,
        (StatusCode::OK, json!(true))
    );
    assert_eq!(rig.rpc(&complete, request).await.0, StatusCode::CONFLICT);
    assert!(
        rig.store
            .verify(&original.credential.encode())
            .await
            .unwrap()
            .is_err()
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn three_stage_registration_issues_30m_session_preserves_on_username_collision_and_consumes_atomically(
    pool: PgPool,
) {
    let rig = Rig::new(&pool);
    // Seed an existing account to trigger username collision in Stage 3.
    let existing_user = Username::parse("taken_writer").unwrap();
    let existing_pass = Password::parse(PASSWORD).unwrap();
    let _ = register(&pool, &rig.store, &existing_user, &existing_pass)
        .await
        .unwrap()
        .unwrap();

    // Stage 1: request OTP.
    let email = "three-stage@example.test";
    let (status, issued) = rig
        .rpc(&format!("{PREFIX}/challenges"), json!({"email": email}))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let challenge = issued["challenge"].as_str().unwrap().to_owned();
    let handle = ChallengeHandle::parse(&challenge).unwrap();
    let otp = rig.code(&handle, "register_password").await;

    // Stage 2: wrong OTP is rejected without closing the challenge.
    let wrong_code = if otp.expose() == "000000" {
        "000001"
    } else {
        "000000"
    };
    let (status, bad) = rig
        .rpc(
            &format!("{PREFIX}/verify"),
            json!({"challenge": &challenge, "code": wrong_code}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bad["outcome"], "rejected");
    assert_eq!(bad["reason"], "invalid_code");

    // Stage 2: valid OTP consumes the OTP immediately and issues a 30-minute registration token.
    let (status, verified) = rig
        .rpc(
            &format!("{PREFIX}/verify"),
            json!({"challenge": &challenge, "code": otp.expose()}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(verified["outcome"], "verified");
    assert_eq!(verified["email"], email);
    let reg_token = verified["registration_token"].as_str().unwrap().to_owned();
    assert!(reg_token.starts_with("vink_r1_"));

    // Replaying the consumed OTP is immediately rejected.
    let (status, replay) = rig
        .rpc(
            &format!("{PREFIX}/verify"),
            json!({"challenge": &challenge, "code": otp.expose()}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(replay["outcome"], "rejected");
    assert_eq!(replay["reason"], "challenge_closed");

    // A registration token never authenticates as a Product or Staff session.
    let (status, verify_cred) = rig
        .rpc(
            "/identity/v1/verify-credential",
            json!({"credential": &reg_token}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(verify_cred["outcome"], "rejected");
    assert_eq!(verify_cred["reason"], "unknown");

    // A second tab replaced the shared cookie. Do not spend its proof for this form.
    let (status, mismatch) = rig
        .rpc(
            PREFIX,
            json!({
                "registration_token": &reg_token,
                "email": "other@example.test",
                "username": "fresh_writer",
                "password": PASSWORD,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mismatch["reason"], "registration_session_expired");

    // Stage 3: username collision rolls back and keeps the registration session usable.
    let (status, collision) = rig
        .rpc(
            PREFIX,
            json!({
                "registration_token": &reg_token,
                "username": "taken_writer",
                "password": PASSWORD,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(collision["outcome"], "rejected");
    assert_eq!(collision["reason"], "username_taken");

    // Stage 3: retry with a free username creates the account, consumes the registration session,
    // and issues a Product session atomically.
    let (status, created) = rig
        .rpc(
            PREFIX,
            json!({
                "registration_token": &reg_token,
                "email": email.to_uppercase(),
                "username": "fresh_writer",
                "password": PASSWORD,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(created["outcome"], "authenticated");
    let session_cred = created["session"]["credential"].as_str().unwrap();
    assert!(rig.store.verify(session_cred).await.unwrap().is_ok());

    // Replaying the consumed registration token fails as registration_session_expired.
    let (status, replay_reg) = rig
        .rpc(
            PREFIX,
            json!({
                "registration_token": &reg_token,
                "username": "another_writer",
                "password": PASSWORD,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(replay_reg["outcome"], "rejected");
    assert_eq!(replay_reg["reason"], "registration_session_expired");
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn registration_session_expiry_and_revocation_refuse_completion_and_stage2_detects_existing_email(
    pool: PgPool,
) {
    let rig = Rig::new(&pool);

    // 1. Absolute 30m expiry refuses Stage 3 completion without sliding renewal.
    let (status, issued) = rig
        .rpc(
            &format!("{PREFIX}/challenges"),
            json!({"email": "expired-stage3@example.test"}),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let challenge = issued["challenge"].as_str().unwrap().to_owned();
    let otp = rig
        .code(
            &ChallengeHandle::parse(&challenge).unwrap(),
            "register_password",
        )
        .await;
    let (_, verified) = rig
        .rpc(
            &format!("{PREFIX}/verify"),
            json!({"challenge": &challenge, "code": otp.expose()}),
        )
        .await;
    let expired_token = verified["registration_token"].as_str().unwrap().to_owned();
    sqlx::query(
        "UPDATE registration_sessions
            SET created_at = clock_timestamp() - interval '31 minutes',
                expires_at = clock_timestamp() - interval '1 minute'
          WHERE address = 'expired-stage3@example.test'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (status, res) = rig
        .rpc(
            PREFIX,
            json!({
                "registration_token": &expired_token,
                "username": "late_writer",
                "password": PASSWORD,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(res["outcome"], "rejected");
    assert_eq!(res["reason"], "registration_session_expired");

    // 2. Explicit revocation (email change in Stage 3) invalidates the proof server-side.
    let (status, issued) = rig
        .rpc(
            &format!("{PREFIX}/challenges"),
            json!({"email": "revoked-stage3@example.test"}),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let challenge = issued["challenge"].as_str().unwrap().to_owned();
    let otp = rig
        .code(
            &ChallengeHandle::parse(&challenge).unwrap(),
            "register_password",
        )
        .await;
    let (_, verified) = rig
        .rpc(
            &format!("{PREFIX}/verify"),
            json!({"challenge": &challenge, "code": otp.expose()}),
        )
        .await;
    let revoked_token = verified["registration_token"].as_str().unwrap().to_owned();
    let (status, revoked) = rig
        .rpc(
            &format!("{PREFIX}/revoke"),
            json!({"registration_token": &revoked_token}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(revoked["revoked"], true);
    let (status, res) = rig
        .rpc(
            PREFIX,
            json!({
                "registration_token": &revoked_token,
                "username": "changed_email_writer",
                "password": PASSWORD,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(res["outcome"], "rejected");
    assert_eq!(res["reason"], "registration_session_expired");

    // 3. Stage 1 gives uniform 202 for an existing email; Stage 2 reports already_registered
    //    only AFTER mailbox ownership is proven, without issuing a registration session.
    let occupied = "occupied-stage2@example.test";
    let (h, c) = proof(&pool, &rig.store, &EmailAddress::parse(occupied).unwrap()).await;
    let _ = rig
        .store
        .register_password(
            &EmailAddress::parse(occupied).unwrap(),
            &h,
            &c,
            Some(&Username::parse("owner_one").unwrap()),
            &Password::parse(PASSWORD).unwrap(),
        )
        .await
        .unwrap()
        .unwrap();
    let (status, issued) = rig
        .rpc(&format!("{PREFIX}/challenges"), json!({"email": occupied}))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let challenge = issued["challenge"].as_str().unwrap().to_owned();
    let otp = rig
        .code(
            &ChallengeHandle::parse(&challenge).unwrap(),
            "register_password",
        )
        .await;
    let (status, verify_existing) = rig
        .rpc(
            &format!("{PREFIX}/verify"),
            json!({"challenge": &challenge, "code": otp.expose()}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(verify_existing["outcome"], "already_registered");
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn email_otp_sign_in_for_new_email_requires_stage3_in_native_mode_while_legacy_otp_account_signs_in(
    pool: PgPool,
) {
    let rig = Rig::new(&pool);

    // Brand-new email via email-code sign-in in native mode: must NOT create a passwordless account.
    let new_email = "otp-brand-new@example.test";
    let (handle, otp) = rig.sign_in_proof(new_email).await;
    let (status, res) = rig
        .rpc(
            "/identity/v1/sign-in/complete",
            json!({"challenge": handle.encode(), "code": otp.expose()}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(res["outcome"], "registration_required");
    assert_eq!(res["email"], new_email);
    let reg_token = res["registration_token"].as_str().unwrap().to_owned();
    assert!(reg_token.starts_with("vink_r1_"));
    let accounts_count: i64 = sqlx::query_scalar("SELECT count(*) FROM accounts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        accounts_count, 0,
        "no passwordless account should be created"
    );

    // That registration token completes Stage 3 cleanly.
    let (status, completed) = rig
        .rpc(
            PREFIX,
            json!({
                "registration_token": &reg_token,
                "username": "from_otp_new",
                "password": PASSWORD,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(completed["outcome"], "authenticated");

    // Existing legacy OTP-only account (no account_passwords row) still signs in normally via OTP.
    let legacy_email = "legacy-otp-only@example.test";
    let legacy_id = Uuid::now_v7();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("INSERT INTO accounts (id) VALUES ($1)")
        .bind(legacy_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO account_emails (account_id, address, verified_at) VALUES ($1, $2, now())",
    )
    .bind(legacy_id)
    .bind(legacy_email)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();

    let (handle, otp) = rig.sign_in_proof(legacy_email).await;
    let (status, res) = rig
        .rpc(
            "/identity/v1/sign-in/complete",
            json!({"challenge": handle.encode(), "code": otp.expose()}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(res["outcome"], "authenticated");
    assert_eq!(res["subject"]["id"], legacy_id.to_string());
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn competing_registration_sessions_commit_only_one_account(pool: PgPool) {
    let rig = Rig::new(&pool);
    let mut proofs = Vec::new();
    for _ in 0..2 {
        let (handle, code) = rig.sign_in_proof(EMAIL).await;
        let (_, answer) = rig
            .rpc(
                "/identity/v1/sign-in/complete",
                json!({"challenge": handle.encode(), "code": code.expose()}),
            )
            .await;
        assert_eq!(answer["outcome"], "registration_required");
        proofs.push(answer["registration_token"].clone());
    }
    let complete = |index: usize, name: &str| {
        rig.rpc(
            PREFIX,
            json!({
                "registration_token": proofs[index],
                "email": EMAIL,
                "username": name,
                "password": PASSWORD,
            }),
        )
    };
    let ((a, first), (b, second)) =
        tokio::join!(complete(0, "first_writer"), complete(1, "second_writer"));
    assert_eq!((a, b), (StatusCode::OK, StatusCode::OK));
    let (success, refusal) = if first["outcome"] == "authenticated" {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(success["outcome"], "authenticated");
    assert_eq!(refusal["reason"], "registration_session_expired");
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM accounts), count(consumed_at), count(revoked_at)
           FROM registration_sessions",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(counts, (1, 1, 1));
}

#[cfg(feature = "recovery-fixture")]
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn registration_and_reset_accept_ten_characters_and_refuse_shorter_or_common(pool: PgPool) {
    const REFUSED: [&str; 3] = ["hiênnhàmẹ", "password123", "matkhau123"];
    let mut rig = Rig::new(&pool);
    let authority = Authority::new_native(
        rig.store.clone(),
        MethodCapabilities {
            email_code: true,
            password: true,
        },
    );
    rig.http = router(
        IdentityState::new(pool.clone(), authority, Some(CALLER)).for_password_recovery_fixture(),
    )
    .layer(axum::Extension(ConnectInfo(Peer { uid: Some(CALLER) })));

    let (_, pending) = rig
        .rpc(&format!("{PREFIX}/challenges"), json!({"email": EMAIL}))
        .await;
    let handle = ChallengeHandle::parse(pending["challenge"].as_str().unwrap()).unwrap();
    let code = rig.code(&handle, "register_password").await;
    let register = |password: &str| {
        json!({
            "email":EMAIL, "challenge":handle.encode(), "code":code.expose(),
            "username":"muoi_ky_tu", "password":password
        })
    };
    for password in REFUSED {
        let (status, reply) = rig.rpc(PREFIX, register(password)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{password}");
        assert_eq!(reply["error"]["code"], "invalid_password", "{password}");
    }
    // A refused password leaves the mailbox proof usable.
    let (status, reply) = rig.rpc(PREFIX, register("hiênnhàmẹ1")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reply["outcome"], "authenticated");

    let reset = "/identity/v1/password/reset";
    let (_, pending) = rig
        .rpc(&format!("{reset}/challenges"), json!({"email": EMAIL}))
        .await;
    let handle = ChallengeHandle::parse(pending["challenge"].as_str().unwrap()).unwrap();
    let code = rig.code(&handle, "reset_password").await;
    let operation = Uuid::now_v7();
    let complete = |password: &str| {
        json!({
            "challenge":handle.encode(), "code":code.expose(),
            "operation_id":operation, "password":password
        })
    };
    for password in REFUSED {
        let (status, reply) = rig
            .rpc(&format!("{reset}/complete"), complete(password))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{password}");
        assert_eq!(reply["error"]["code"], "invalid_password", "{password}");
    }
    assert_eq!(
        rig.rpc(&format!("{reset}/complete"), complete("hiênnhàmẹ2"))
            .await,
        (StatusCode::NO_CONTENT, Value::Null)
    );
    for (password, outcome) in [("hiênnhàmẹ1", "rejected"), ("hiênnhàmẹ2", "authenticated")]
    {
        let (status, reply) = rig
            .rpc(
                "/identity/v1/password/sign-in",
                json!({"username":"muoi_ky_tu", "password":password}),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(reply["outcome"], outcome);
    }
}
