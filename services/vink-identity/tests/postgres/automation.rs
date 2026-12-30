//! #1279: automation subjects and tokens on real PostgreSQL, through the operator functions, the
//! store and the real Identity router.

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::connect_info::ConnectInfo;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::Notify;
use tower::ServiceExt;
use uuid::Uuid;
use vink_identity::accounts::{
    AccountStore, IssuedAutomationToken, SubjectDisable, TokenIssue, TokenRevocation, TokenState,
    create_automation_subject, disable_automation_subject, issue_automation_token,
    list_automation_tokens, revoke_automation_token,
};
use vink_identity::authority::{Authority, MethodCapabilities};
use vink_identity::automation::{AutomationToken, Label, TokenLifetime};
use vink_identity::contract::{CredentialRejection, SessionPurpose};
use vink_identity::credential::ChallengeHandle;
use vink_identity::email_code::Policy;
use vink_identity::http::{IdentityState, Peer, router};
use vink_identity::password::{Password, Username};
use vink_identity::persistence::{SchemaState, migrate, schema_state};

use super::registration::{Rig, register};

const DOWN: &str =
    include_str!("../../migrations-rollback/20261223000000_automation_tokens.down.sql");

fn store(pool: &PgPool) -> AccountStore {
    AccountStore::new(pool.clone(), Policy::default(), Arc::new(Notify::new()))
}

fn label(raw: &str) -> Label {
    Label::parse(raw).unwrap()
}

async fn subject(pool: &PgPool) -> Uuid {
    create_automation_subject(pool, &label("bot kiểm duyệt"))
        .await
        .unwrap()
}

async fn try_issue(pool: &PgPool, subject: Uuid) -> TokenIssue {
    issue_automation_token(pool, subject, &label("máy chủ A"), TokenLifetime::default())
        .await
        .unwrap()
}

async fn issue(pool: &PgPool, subject: Uuid) -> IssuedAutomationToken {
    match try_issue(pool, subject).await {
        TokenIssue::Issued(issued) => issued,
        other => panic!("not issued: {other:?}"),
    }
}

async fn verify(pool: &PgPool, token: &AutomationToken) -> Result<Uuid, CredentialRejection> {
    store(pool)
        .verify_automation(&token.encode())
        .await
        .unwrap()
        .map(|active| active.subject_id)
}

/// A row as if issued `age_days` ago; only a test can write the past.
async fn insert_token(
    pool: &PgPool,
    subject: Uuid,
    token: &AutomationToken,
    age_days: u32,
    lifetime_days: u32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO automation_tokens (id, subject_id, label, token_hash, created_at, expires_at)
         VALUES ($1, $2, 'cũ', $3, now() - make_interval(secs => $4),
                 now() - make_interval(secs => $4) + make_interval(secs => $5))",
    )
    .bind(Uuid::now_v7())
    .bind(subject)
    .bind(token.hash().as_slice())
    .bind(f64::from(age_days) * 86_400.0)
    .bind(f64::from(lifetime_days) * 86_400.0)
    .execute(pool)
    .await
    .map(|_| ())
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn a_token_lasts_thirty_days_unless_asked_and_never_more_than_ninety(pool: PgPool) {
    for (days, lifetime) in [
        (30, TokenLifetime::default()),
        (1, TokenLifetime::from_days(1).unwrap()),
        (90, TokenLifetime::from_days(90).unwrap()),
    ] {
        let owner = subject(&pool).await;
        let TokenIssue::Issued(issued) =
            issue_automation_token(&pool, owner, &label("máy chủ A"), lifetime)
                .await
                .unwrap()
        else {
            panic!("not issued");
        };
        let seconds: i64 = sqlx::query_scalar(
            "SELECT extract(epoch FROM expires_at - created_at)::bigint
               FROM automation_tokens WHERE id = $1",
        )
        .bind(issued.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(seconds, days * 86_400);
    }

    let owner = subject(&pool).await;
    let refused = insert_token(&pool, owner, &AutomationToken::generate().unwrap(), 0, 91)
        .await
        .unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("automation_tokens_lifetime_check"),
        "{refused}"
    );

    let issued = issue(&pool, owner).await;
    let renewed = sqlx::query(
        "UPDATE automation_tokens SET expires_at = expires_at + interval '1 day' WHERE id = $1",
    )
    .bind(issued.id)
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(
        renewed.to_string().contains("fixed at issuance"),
        "{renewed}"
    );
    assert_eq!(
        revoke_automation_token(&pool, issued.id).await.unwrap(),
        TokenRevocation::Revoked
    );
    let restored = sqlx::query("UPDATE automation_tokens SET revoked_at = NULL WHERE id = $1")
        .bind(issued.id)
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(
        restored.to_string().contains("fixed at issuance"),
        "{restored}"
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn concurrent_issuance_never_passes_two_active_tokens(pool: PgPool) {
    check_issuance_limit(pool).await;
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn issuance_still_sees_the_winner_when_the_role_defaults_to_repeatable_read(pool: PgPool) {
    let options = pool
        .connect_options()
        .as_ref()
        .clone()
        .options([("default_transaction_isolation", "repeatable read")]);
    let issuers = sqlx::postgres::PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .unwrap();
    let isolation: String = sqlx::query_scalar("SHOW transaction_isolation")
        .fetch_one(&issuers)
        .await
        .unwrap();
    assert_eq!(isolation, "repeatable read");
    check_issuance_limit(issuers).await;
}

async fn check_issuance_limit(pool: PgPool) {
    let owner = subject(&pool).await;
    let first = issue(&pool, owner).await;

    // Both commands arrive while the subject row is held, then run one after the other.
    let mut gate = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM automation_subjects WHERE id = $1 FOR UPDATE")
        .bind(owner)
        .execute(&mut *gate)
        .await
        .unwrap();
    let racers: Vec<_> = (0..2)
        .map(|_| {
            let pool = pool.clone();
            tokio::spawn(async move { try_issue(&pool, owner).await })
        })
        .collect();
    let mut waiting = 0;
    for _ in 0..400 {
        waiting = sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM pg_stat_activity
              WHERE datname = current_database() AND cardinality(pg_blocking_pids(pid)) > 0",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if waiting == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(waiting, 2, "both issuers wait on the subject");
    gate.commit().await.unwrap();

    let mut issued = 0;
    let mut refused = 0;
    for racer in racers {
        match racer.await.unwrap() {
            TokenIssue::Issued(_) => issued += 1,
            TokenIssue::LimitReached => refused += 1,
            other => panic!("unexpected: {other:?}"),
        }
    }
    assert_eq!((issued, refused), (1, 1));

    // A revoked token frees its place.
    revoke_automation_token(&pool, first.id).await.unwrap();
    issue(&pool, owner).await;
    assert!(matches!(
        try_issue(&pool, owner).await,
        TokenIssue::LimitReached
    ));

    // Expired tokens never counted.
    let other = subject(&pool).await;
    for _ in 0..2 {
        insert_token(&pool, other, &AutomationToken::generate().unwrap(), 2, 1)
            .await
            .unwrap();
    }
    issue(&pool, other).await;
    issue(&pool, other).await;
    assert!(matches!(
        try_issue(&pool, other).await,
        TokenIssue::LimitReached
    ));
    assert!(matches!(
        try_issue(&pool, Uuid::now_v7()).await,
        TokenIssue::UnknownSubject
    ));
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn only_the_hash_is_stored_and_listing_never_shows_a_token(pool: PgPool) {
    let owner = subject(&pool).await;
    let issued = issue(&pool, owner).await;
    let token = issued.token.encode();
    let secret = token.strip_prefix("vink_a1_").unwrap();

    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT row_to_json(t)::text FROM automation_tokens t
          UNION ALL SELECT row_to_json(s)::text FROM automation_subjects s",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(
        rows.iter()
            .all(|row| !row.contains(secret) && !row.contains("vink_a1_"))
    );
    let stored: Vec<u8> =
        sqlx::query_scalar("SELECT token_hash FROM automation_tokens WHERE id = $1")
            .bind(issued.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, issued.token.hash());

    let listed = list_automation_tokens(&pool, owner).await.unwrap().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, issued.id);
    assert!(listed[0].label == "máy chủ A");
    assert_eq!(listed[0].expires_at, issued.expires_at);
    assert_eq!(listed[0].state, TokenState::Active);
    assert!(!format!("{listed:?}{issued:?}").contains(secret));
    assert_eq!(
        list_automation_tokens(&pool, Uuid::now_v7()).await.unwrap(),
        None
    );
}

async fn post(pool: &PgPool, path: &str, body: Value) -> (StatusCode, Value) {
    let authority = Authority::new_native(
        store(pool),
        MethodCapabilities {
            email_code: true,
            password: true,
        },
    );
    let response = router(IdentityState::new(pool.clone(), authority, Some(501)))
        .layer(axum::Extension(ConnectInfo(Peer { uid: Some(501) })))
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
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn a_token_with_seconds_left_keeps_its_exact_expiry(pool: PgPool) {
    let owner = subject(&pool).await;
    let token = AutomationToken::generate().unwrap();
    let expiry: time::OffsetDateTime = sqlx::query_scalar(
        "INSERT INTO automation_tokens (id, subject_id, label, token_hash, created_at, expires_at)
         VALUES ($1, $2, 'short', $3, now() - interval '29 days', now() + interval '5 seconds')
         RETURNING expires_at",
    )
    .bind(Uuid::now_v7())
    .bind(owner)
    .bind(token.hash().as_slice())
    .fetch_one(&pool)
    .await
    .unwrap();
    let (status, body) = post(
        &pool,
        "/identity/v1/verify-credential",
        json!({"credential": token.encode(), "purpose":"automation"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["session"]["expires_at"],
        expiry
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap()
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn each_credential_verifies_only_for_its_own_purpose(pool: PgPool) {
    const VERIFY: &str = "/identity/v1/verify-credential";
    let rig = Rig::new(&pool);
    let person = register(
        &pool,
        &rig.store,
        &Username::parse("nguoi_that").unwrap(),
        &Password::parse("mat-khau-dai-2026").unwrap(),
    )
    .await
    .unwrap()
    .unwrap();
    let owner = subject(&pool).await;
    let issued = issue(&pool, owner).await;
    let token = issued.token.encode();

    let (status, body) = post(
        &pool,
        VERIFY,
        json!({ "credential": token, "purpose": "automation" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "authenticated");
    assert_eq!(body["subject"]["authority"], "vink-automation");
    assert_eq!(body["subject"]["id"], owner.to_string());
    assert_eq!(body["session"]["id"], issued.id.to_string());
    assert_eq!(body["session"]["purpose"], "automation");
    assert!(body["session"]["expires_at"].is_string());

    for body in [
        json!({ "credential": token }),
        json!({ "credential": token, "purpose": "staff" }),
        json!({ "credential": person.credential.encode(), "purpose": "automation" }),
    ] {
        let (status, answer) = post(&pool, VERIFY, body).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            answer,
            json!({ "outcome": "rejected", "reason": "wrong_purpose" })
        );
    }
    for pasted in [format!(" {token}"), format!("{token}\n")] {
        assert_eq!(
            post(
                &pool,
                VERIFY,
                json!({ "credential": pasted, "purpose": "automation" })
            )
            .await
            .1,
            json!({ "outcome": "rejected", "reason": "unknown" })
        );
    }
    let (status, _) = post(
        &pool,
        "/identity/v1/sessions/revoke",
        json!({ "credential": token, "purpose": "automation" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let handle = ChallengeHandle::generate(Uuid::now_v7()).unwrap().encode();
    for (path, body) in [
        ("/identity/v1/email/verified", json!({"credential": token})),
        (
            "/identity/v1/email/verified",
            json!({"credential": token, "purpose": "automation"}),
        ),
        (
            "/identity/v1/staff/members/by-email",
            json!({"credential": token, "email": "person@example.org"}),
        ),
        (
            "/identity/v1/email-change/challenges",
            json!({"credential": token, "email": "person@example.org"}),
        ),
        (
            "/identity/v1/email-change/complete",
            json!({"credential": token, "challenge": handle, "code": "042917"}),
        ),
    ] {
        let (status, answer) = post(&pool, path, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(answer["error"]["code"], "credential_rejected", "{path}");
    }

    // Refused before storage is read: a closed pool still answers the purpose.
    let closed = store(&pool);
    pool.close().await;
    assert_eq!(
        closed
            .verify_automation(&person.credential.encode())
            .await
            .unwrap(),
        Err(CredentialRejection::WrongPurpose)
    );
    for purpose in [SessionPurpose::Product, SessionPurpose::Staff] {
        assert_eq!(
            closed.verify_for(&token, purpose).await.unwrap(),
            Err(CredentialRejection::WrongPurpose)
        );
    }
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn expiry_revocation_and_disable_apply_to_the_next_verification(pool: PgPool) {
    let owner = subject(&pool).await;
    let first = issue(&pool, owner).await;
    let second = issue(&pool, owner).await;
    let bystander_owner = subject(&pool).await;
    let bystander = issue(&pool, bystander_owner).await;
    let expired = AutomationToken::generate().unwrap();
    insert_token(&pool, owner, &expired, 2, 1).await.unwrap();

    assert_eq!(verify(&pool, &first.token).await, Ok(owner));
    assert_eq!(
        verify(&pool, &expired).await,
        Err(CredentialRejection::Expired)
    );
    assert_eq!(
        verify(&pool, &AutomationToken::generate().unwrap()).await,
        Err(CredentialRejection::Unknown)
    );

    assert_eq!(
        revoke_automation_token(&pool, first.id).await.unwrap(),
        TokenRevocation::Revoked
    );
    assert_eq!(
        verify(&pool, &first.token).await,
        Err(CredentialRejection::Revoked)
    );
    assert_eq!(verify(&pool, &second.token).await, Ok(owner));
    assert_eq!(
        revoke_automation_token(&pool, first.id).await.unwrap(),
        TokenRevocation::AlreadyRevoked
    );
    assert_eq!(
        revoke_automation_token(&pool, Uuid::now_v7())
            .await
            .unwrap(),
        TokenRevocation::UnknownToken
    );

    assert_eq!(
        disable_automation_subject(&pool, owner).await.unwrap(),
        SubjectDisable::Disabled
    );
    assert_eq!(
        verify(&pool, &second.token).await,
        Err(CredentialRejection::AccountDisabled)
    );
    assert_eq!(verify(&pool, &bystander.token).await, Ok(bystander_owner));
    assert!(matches!(
        try_issue(&pool, owner).await,
        TokenIssue::SubjectDisabled
    ));
    assert_eq!(
        disable_automation_subject(&pool, owner).await.unwrap(),
        SubjectDisable::AlreadyDisabled
    );
    let reenabled = sqlx::query("UPDATE automation_subjects SET disabled_at = NULL WHERE id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap_err();
    assert_eq!(
        reenabled.as_database_error().unwrap().code().as_deref(),
        Some("23514")
    );
    assert_eq!(
        verify(&pool, &second.token).await,
        Err(CredentialRejection::AccountDisabled)
    );
    assert_eq!(
        disable_automation_subject(&pool, Uuid::now_v7())
            .await
            .unwrap(),
        SubjectDisable::UnknownSubject
    );
    let states: Vec<_> = list_automation_tokens(&pool, owner)
        .await
        .unwrap()
        .unwrap()
        .into_iter()
        .map(|token| (token.id, token.state))
        .collect();
    assert!(states.contains(&(first.id, TokenState::Revoked)));
    assert!(states.contains(&(second.id, TokenState::SubjectDisabled)));
    assert!(
        states
            .iter()
            .any(|(_, state)| *state == TokenState::Expired)
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn automation_adds_no_account_session_or_mail(pool: PgPool) {
    let owner = subject(&pool).await;
    let issued = issue(&pool, owner).await;
    assert_eq!(verify(&pool, &issued.token).await, Ok(owner));
    // ANL-M-10 counts `accounts`; mail leaves only through a challenge and its delivery.
    let rows: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM accounts) + (SELECT count(*) FROM account_emails)
              + (SELECT count(*) FROM sessions) + (SELECT count(*) FROM email_challenges)
              + (SELECT count(*) FROM mail_deliveries)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 0);
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn the_rollback_removes_automation_and_migrating_forward_restores_it(pool: PgPool) {
    let owner = subject(&pool).await;
    issue(&pool, owner).await;
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(DOWN).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    let tables: i64 =
        sqlx::query_scalar("SELECT count(*) FROM pg_tables WHERE tablename LIKE 'automation\\_%'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(tables, 0);
    assert_eq!(schema_state(&pool).await.unwrap(), SchemaState::Pending);
    assert_eq!(migrate(&pool).await.unwrap().applied, [20261223000000]);
    assert_eq!(schema_state(&pool).await.unwrap(), SchemaState::Current);
}
