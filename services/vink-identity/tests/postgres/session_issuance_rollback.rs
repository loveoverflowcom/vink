//! AC-03 (#1466): aborting a transaction after `issue_session` writes to `sessions` leaves no
//! partial session, account or external identity link behind across all 8 issuance paths.

use sqlx::PgPool;
use vink_identity::accounts::StoreError;
use vink_identity::contract::SessionPurpose;
use vink_identity::email_code::EmailAddress;
use vink_identity::external::{
    ExternalProvider, ExternalSignInHandle, ProviderSubject, VerifiedExternalClaims,
};
use vink_identity::identifier::SignInIdentifier;
use vink_identity::outcome::{
    ChallengeOutcome, ExternalLinkOutcome, ExternalLinkRejection, ExternalSignInConsume,
    ExternalSignInOutcome, ExternalSignInRejection, StaffSignInStart, VerifyRegistrationOutcome,
};
use vink_identity::password::{Password, Username};

use super::registration::{Rig, register};

const PASSWORD: &str = "mat-khau-rollback-2026";

const ABORT_BEFORE_COMMIT: &str = "
CREATE SEQUENCE session_insert_hits;
CREATE FUNCTION abort_after_session_insert() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM nextval('session_insert_hits');
    RAISE EXCEPTION 'injected_abort_before_commit';
    RETURN NEW;
END $$;
CREATE CONSTRAINT TRIGGER abort_after_session_insert
    AFTER INSERT ON sessions
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION abort_after_session_insert();
";

const DROP_ABORT_BEFORE_COMMIT: &str = "
DROP TRIGGER abort_after_session_insert ON sessions;
DROP FUNCTION abort_after_session_insert;
DROP SEQUENCE session_insert_hits;
";

const EXPIRE_GOOGLE_AFTER_SESSION_INSERT: &str = "
CREATE SEQUENCE session_insert_hits;
CREATE FUNCTION expire_google_after_session_insert() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    expired_id uuid;
BEGIN
    PERFORM nextval('session_insert_hits');
    UPDATE external_sign_ins
       SET created_at = clock_timestamp() - interval '2 minutes',
           expires_at = clock_timestamp() - interval '1 second'
     WHERE consumed_at IS NOT NULL
       AND cancelled_at IS NULL
       AND issued_session_id IS NULL
       AND expires_at > clock_timestamp()
    RETURNING id INTO STRICT expired_id;
    RETURN NEW;
END $$;
CREATE TRIGGER expire_google_after_session_insert
    AFTER INSERT ON sessions
    FOR EACH ROW EXECUTE FUNCTION expire_google_after_session_insert();
";

const DROP_EXPIRE_GOOGLE: &str = "
DROP TRIGGER expire_google_after_session_insert ON sessions;
DROP FUNCTION expire_google_after_session_insert;
DROP SEQUENCE session_insert_hits;
";

async fn row_counts(pool: &PgPool) -> (i64, i64, i64) {
    sqlx::query_as(
        "SELECT
             (SELECT count(*) FROM sessions),
             (SELECT count(*) FROM accounts),
             (SELECT count(*) FROM account_external_identities)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

// Sequence increments survive both transaction abort and rollback to a savepoint.
async fn trigger_hits(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT CASE WHEN is_called THEN last_value ELSE 0 END FROM session_insert_hits",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn start_and_consume_google(rig: &Rig) -> ExternalSignInHandle {
    let started = rig
        .store
        .start_external_sign_in(ExternalProvider::Google)
        .await
        .unwrap();
    let ExternalSignInConsume::Consumed(_) = rig
        .store
        .consume_external_sign_in(
            ExternalProvider::Google,
            &started.handle,
            started.state.expose(),
        )
        .await
        .unwrap()
    else {
        panic!("expected google T1 consume to succeed");
    };
    started.handle
}

fn google_claims(subject: &str, email: &str) -> VerifiedExternalClaims {
    VerifiedExternalClaims {
        provider: ExternalProvider::Google,
        subject: ProviderSubject::parse(subject).unwrap(),
        email: Some(EmailAddress::parse(email).unwrap()),
        email_verified: true,
        hosted_domain: None,
    }
}

async fn register_with_email(rig: &Rig, raw_email: &str) {
    let address = EmailAddress::parse(raw_email).unwrap();
    let ChallengeOutcome::Issued { handle, .. } =
        rig.store.start_registration(&address).await.unwrap()
    else {
        panic!("expected registration challenge");
    };
    let code = rig.code(&handle, "register_password").await;
    let VerifyRegistrationOutcome::Verified(reg) = rig
        .store
        .verify_registration_challenge(&handle, &code)
        .await
        .unwrap()
    else {
        panic!("expected verified registration");
    };
    rig.store
        .complete_registration_with_token(
            &reg.token,
            Some(&address),
            None,
            &Password::parse(PASSWORD).unwrap(),
        )
        .await
        .unwrap()
        .unwrap();
}

/// Path 1: `complete_registration_with_token`.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn complete_registration_with_token_rolls_back_account_and_session_on_commit_abort(
    pool: PgPool,
) {
    let rig = Rig::new(&pool);
    let address = EmailAddress::parse("reg-token@example.test").unwrap();
    let ChallengeOutcome::Issued { handle, .. } =
        rig.store.start_registration(&address).await.unwrap()
    else {
        panic!("expected registration challenge");
    };
    let code = rig.code(&handle, "register_password").await;
    let VerifyRegistrationOutcome::Verified(reg) = rig
        .store
        .verify_registration_challenge(&handle, &code)
        .await
        .unwrap()
    else {
        panic!("expected verified registration");
    };
    let before = row_counts(&pool).await;

    sqlx::raw_sql(ABORT_BEFORE_COMMIT)
        .execute(&pool)
        .await
        .unwrap();
    let result = rig
        .store
        .complete_registration_with_token(
            &reg.token,
            Some(&address),
            None,
            &Password::parse(PASSWORD).unwrap(),
        )
        .await;
    assert_eq!(result.unwrap_err(), StoreError::Unavailable);
    assert_eq!(trigger_hits(&pool).await, 1);
    assert_eq!(row_counts(&pool).await, before);
}

/// Path 2: `register_password`.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn register_password_rolls_back_account_and_session_on_commit_abort(pool: PgPool) {
    let rig = Rig::new(&pool);
    let address = EmailAddress::parse("reg-otp@example.test").unwrap();
    let ChallengeOutcome::Issued { handle, .. } =
        rig.store.start_registration(&address).await.unwrap()
    else {
        panic!("expected registration challenge");
    };
    let code = rig.code(&handle, "register_password").await;
    let before = row_counts(&pool).await;

    sqlx::raw_sql(ABORT_BEFORE_COMMIT)
        .execute(&pool)
        .await
        .unwrap();
    let result = rig
        .store
        .register_password(
            &address,
            &handle,
            &code,
            None,
            &Password::parse(PASSWORD).unwrap(),
        )
        .await;
    assert_eq!(result.unwrap_err(), StoreError::Unavailable);
    assert_eq!(trigger_hits(&pool).await, 1);
    assert_eq!(row_counts(&pool).await, before);
}

/// Path 3: `sign_in_password`.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn sign_in_password_rolls_back_session_on_commit_abort(pool: PgPool) {
    let rig = Rig::new(&pool);
    let user = Username::parse("pwd_rollback").unwrap();
    register(
        &pool,
        &rig.store,
        &user,
        &Password::parse(PASSWORD).unwrap(),
    )
    .await
    .unwrap()
    .unwrap();
    let before = row_counts(&pool).await;

    sqlx::raw_sql(ABORT_BEFORE_COMMIT)
        .execute(&pool)
        .await
        .unwrap();
    let result = rig
        .store
        .sign_in_password(&SignInIdentifier::Username(user), PASSWORD)
        .await;
    assert_eq!(result.unwrap_err(), StoreError::Unavailable);
    assert_eq!(trigger_hits(&pool).await, 1);
    assert_eq!(row_counts(&pool).await, before);
}

/// Path 4: `complete_sign_in_for_policy` (existing account and passwordless new account).
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn complete_sign_in_for_policy_rolls_back_for_existing_and_passwordless_accounts(
    pool: PgPool,
) {
    let rig = Rig::new(&pool);
    register_with_email(&rig, "existing-otp@example.test").await;
    let (existing_handle, existing_code) = rig.sign_in_proof("existing-otp@example.test").await;
    let before_existing = row_counts(&pool).await;

    sqlx::raw_sql(ABORT_BEFORE_COMMIT)
        .execute(&pool)
        .await
        .unwrap();
    let existing_result = rig
        .store
        .complete_sign_in_for_policy(
            &existing_handle,
            &existing_code,
            SessionPurpose::Product,
            false,
        )
        .await;
    assert_eq!(existing_result.unwrap_err(), StoreError::Unavailable);
    assert_eq!(trigger_hits(&pool).await, 1);
    assert_eq!(row_counts(&pool).await, before_existing);
    sqlx::raw_sql(DROP_ABORT_BEFORE_COMMIT)
        .execute(&pool)
        .await
        .unwrap();

    let (new_handle, new_code) = rig.sign_in_proof("new-otp@example.test").await;
    let before_new = row_counts(&pool).await;

    sqlx::raw_sql(ABORT_BEFORE_COMMIT)
        .execute(&pool)
        .await
        .unwrap();
    let new_result = rig
        .store
        .complete_sign_in_for_policy(&new_handle, &new_code, SessionPurpose::Product, true)
        .await;
    assert_eq!(new_result.unwrap_err(), StoreError::Unavailable);
    assert_eq!(trigger_hits(&pool).await, 1);
    assert_eq!(row_counts(&pool).await, before_new);
}

/// Path 5: `complete_external_sign_in` Rule 1 (already-linked Google account).
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn complete_external_sign_in_linked_rolls_back_when_transaction_expires_after_session_insert(
    pool: PgPool,
) {
    let rig = Rig::new(&pool);
    let claims = google_claims("sub-rule-1", "linked@gmail.com");
    let first_sign_in = start_and_consume_google(&rig).await;
    assert!(matches!(
        rig.store
            .complete_external_sign_in(&first_sign_in, &claims)
            .await
            .unwrap(),
        ExternalSignInOutcome::Authenticated(_)
    ));

    let second_sign_in = start_and_consume_google(&rig).await;
    let before = row_counts(&pool).await;

    sqlx::raw_sql(EXPIRE_GOOGLE_AFTER_SESSION_INSERT)
        .execute(&pool)
        .await
        .unwrap();
    let outcome = rig
        .store
        .complete_external_sign_in(&second_sign_in, &claims)
        .await
        .unwrap();
    assert!(matches!(
        outcome,
        ExternalSignInOutcome::Rejected(ExternalSignInRejection::Closed)
    ));
    assert_eq!(trigger_hits(&pool).await, 1);
    assert_eq!(row_counts(&pool).await, before);
}

/// Path 6: `complete_external_sign_in` Rule 4 (new account created from authoritative Google mail).
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn complete_external_sign_in_new_account_rolls_back_when_transaction_expires_after_session_insert(
    pool: PgPool,
) {
    let rig = Rig::new(&pool);
    let sign_in = start_and_consume_google(&rig).await;
    let claims = google_claims("sub-rule-4", "new-google@gmail.com");
    let before = row_counts(&pool).await;

    sqlx::raw_sql(EXPIRE_GOOGLE_AFTER_SESSION_INSERT)
        .execute(&pool)
        .await
        .unwrap();
    let outcome = rig
        .store
        .complete_external_sign_in(&sign_in, &claims)
        .await
        .unwrap();
    assert!(matches!(
        outcome,
        ExternalSignInOutcome::Rejected(ExternalSignInRejection::Closed)
    ));
    assert_eq!(trigger_hits(&pool).await, 1);
    assert_eq!(row_counts(&pool).await, before);
}

/// Path 7: `complete_external_link_challenge` (`google_link` and `google_sign_up`).
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn complete_external_link_challenge_rolls_back_link_and_signup_when_transaction_expires(
    pool: PgPool,
) {
    let rig = Rig::new(&pool);
    register_with_email(&rig, "link-target@vi-du.vn").await;

    let link_sign_in = start_and_consume_google(&rig).await;
    let ExternalSignInOutcome::ConfirmRequired {
        challenge: link_challenge,
        ..
    } = rig
        .store
        .complete_external_sign_in(
            &link_sign_in,
            &google_claims("sub-link", "link-target@vi-du.vn"),
        )
        .await
        .unwrap()
    else {
        panic!("expected google_link confirmation");
    };
    let link_code = rig.code(&link_challenge, "google_link").await;
    let before_link = row_counts(&pool).await;

    sqlx::raw_sql(EXPIRE_GOOGLE_AFTER_SESSION_INSERT)
        .execute(&pool)
        .await
        .unwrap();
    let link_outcome = rig
        .store
        .complete_external_link_challenge(&link_sign_in, &link_challenge, &link_code)
        .await
        .unwrap();
    assert!(matches!(
        link_outcome,
        ExternalLinkOutcome::Rejected(ExternalLinkRejection::ChallengeClosed)
    ));
    assert_eq!(trigger_hits(&pool).await, 1);
    assert_eq!(row_counts(&pool).await, before_link);
    sqlx::raw_sql(DROP_EXPIRE_GOOGLE)
        .execute(&pool)
        .await
        .unwrap();

    let signup_sign_in = start_and_consume_google(&rig).await;
    let ExternalSignInOutcome::ConfirmRequired {
        challenge: signup_challenge,
        ..
    } = rig
        .store
        .complete_external_sign_in(
            &signup_sign_in,
            &google_claims("sub-signup", "signup@vi-du.vn"),
        )
        .await
        .unwrap()
    else {
        panic!("expected google_sign_up confirmation");
    };
    let signup_code = rig.code(&signup_challenge, "google_sign_up").await;
    let before_signup = row_counts(&pool).await;

    sqlx::raw_sql(EXPIRE_GOOGLE_AFTER_SESSION_INSERT)
        .execute(&pool)
        .await
        .unwrap();
    let signup_outcome = rig
        .store
        .complete_external_link_challenge(&signup_sign_in, &signup_challenge, &signup_code)
        .await
        .unwrap();
    assert!(matches!(
        signup_outcome,
        ExternalLinkOutcome::Rejected(ExternalLinkRejection::ChallengeClosed)
    ));
    assert_eq!(trigger_hits(&pool).await, 1);
    assert_eq!(row_counts(&pool).await, before_signup);
}

/// Path 8: `complete_staff_challenge`.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn complete_staff_challenge_rolls_back_session_on_commit_abort(pool: PgPool) {
    let rig = Rig::new(&pool);
    let user = Username::parse("staff_rollback").unwrap();
    register(
        &pool,
        &rig.store,
        &user,
        &Password::parse(PASSWORD).unwrap(),
    )
    .await
    .unwrap()
    .unwrap();
    let StaffSignInStart::SecondFactor { handle, .. } = rig
        .store
        .start_staff_sign_in(&SignInIdentifier::Username(user), PASSWORD)
        .await
        .unwrap()
    else {
        panic!("expected staff second factor");
    };
    let code = rig.code(&handle, "staff_sign_in").await;
    let before = row_counts(&pool).await;

    sqlx::raw_sql(ABORT_BEFORE_COMMIT)
        .execute(&pool)
        .await
        .unwrap();
    let result = rig
        .store
        .complete_staff_challenge(&handle, &code, None)
        .await;
    assert_eq!(result.unwrap_err(), StoreError::Unavailable);
    assert_eq!(trigger_hits(&pool).await, 1);
    assert_eq!(row_counts(&pool).await, before);
}
