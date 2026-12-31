//! Identity on real PostgreSQL. Each test gets a fresh database (`#[sqlx::test]`) from the test
//! harness credential that `cargo xtask verify postgres` passes as `DATABASE_URL`. Role
//! separation and the real Unix socket are exercised by the lane's process checks.

use axum::Router;
use axum::body::Body;
use axum::extract::connect_info::ConnectInfo;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;
use vink_identity::authority::Authority;
use vink_identity::http::{IdentityState, Peer, router};
use vink_identity::persistence::{SchemaState, migrate, schema_state};

const CALLER: u32 = 501;

#[path = "postgres/automation.rs"]
mod automation;
#[path = "postgres/delivery.rs"]
mod delivery;
#[path = "postgres/email_code.rs"]
mod email_code;
#[path = "postgres/email_password.rs"]
mod email_password;
#[cfg(feature = "google-fixture")]
#[path = "support/google_issuer.rs"]
mod google_issuer;
#[cfg(feature = "google-fixture")]
#[path = "postgres/google_rpc.rs"]
mod google_rpc;
#[path = "postgres/google_sign_in.rs"]
mod google_sign_in;
#[path = "postgres/password.rs"]
mod password;
#[path = "postgres/password_cutover.rs"]
mod password_cutover;
#[path = "postgres/registration.rs"]
mod registration;
#[path = "postgres/session_issuance_rollback.rs"]
mod session_issuance_rollback;
#[path = "postgres/session_purpose.rs"]
mod session_purpose;

fn app(pool: PgPool, caller: Option<u32>) -> Router {
    router(IdentityState::new(
        pool,
        Authority::not_configured(),
        caller,
    ))
    .layer(axum::Extension(ConnectInfo(Peer { uid: Some(CALLER) })))
}

async fn ready(router: &Router) -> (StatusCode, Value) {
    let response = router
        .clone()
        .oneshot(Request::get("/health/ready").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[sqlx::test(migrations = false)]
async fn serve_is_not_ready_until_identity_migrates_and_migrating_twice_is_a_no_op(pool: PgPool) {
    let router = app(pool.clone(), Some(CALLER));
    let (status, body) = ready(&router).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["checks"]["database"], "ok");
    assert_eq!(body["checks"]["schema"], "pending_migrations");

    let first = migrate(&pool).await.unwrap();
    assert_eq!(
        first.applied,
        vec![
            20261102000000,
            20261107000000,
            20261112000000,
            20261113000000,
            20261114000000,
            20261119000000,
            20261120000000,
            20261205000000,
            20261206000000,
            20261207000000,
            20261208000000,
            20261209000000,
            20261210000000,
            20261211000000,
            20261214000000,
            20261222000000,
            20261223000000,
            20261228000000,
            20261228010000,
            20261231000000,
            20261231010000,
        ]
    );
    assert!(migrate(&pool).await.unwrap().applied.is_empty());

    // The schema is now current, but this pool is the test harness superuser: serving with a
    // privileged role is refused. Ready (200) with the provisioned runtime role is checked by
    // `verify postgres` against the real binary.
    let (status, body) = ready(&router).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["checks"]["schema"], "current");
    assert_eq!(body["checks"]["role"], "privileged");
    assert_eq!(body["authority"], "not_configured");
    assert_eq!(body["production_authentication"], "not_implemented");
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn a_current_schema_without_a_caller_is_still_not_ready(pool: PgPool) {
    assert_eq!(schema_state(&pool).await.unwrap(), SchemaState::Current);
    let (status, body) = ready(&app(pool, None)).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["checks"]["schema"], "current");
    assert_eq!(body["checks"]["callers"], "not_configured");
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn identity_owns_only_credential_and_session_tables(pool: PgPool) {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT tablename::text FROM pg_tables WHERE schemaname = 'public' ORDER BY 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    // No principal, permission, work or draft: those are the App's.
    assert_eq!(
        tables,
        [
            "_sqlx_migrations",
            "account_deletions",
            "account_emails",
            "account_external_identities",
            "account_passwords",
            "account_recovery_codes",
            "account_totp",
            "accounts",
            "automation_subjects",
            "automation_tokens",
            "email_challenges",
            "external_identity_unlinks",
            "external_link_proofs",
            "external_sign_ins",
            "factor_recoveries",
            "factor_removal_audit",
            "mail_deliveries",
            "password_login_attempts",
            "registration_sessions",
            "second_factor_attempts",
            "second_factor_challenges",
            "security_notices",
            "sessions",
            "totp_setups"
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn an_app_history_in_the_database_is_diverged_not_current(pool: PgPool) {
    // As if Identity were pointed at the App database: a version Identity does not embed.
    sqlx::query(
        "CREATE TABLE _sqlx_migrations (version BIGINT PRIMARY KEY, description TEXT NOT NULL,
             installed_on TIMESTAMPTZ NOT NULL DEFAULT now(), success BOOLEAN NOT NULL,
             checksum BYTEA NOT NULL, execution_time BIGINT NOT NULL)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
         VALUES (20261030000000, 'literary core', true, '\\x00', 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (status, body) = ready(&app(pool.clone(), Some(CALLER))).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["checks"]["schema"], "diverged");
    assert!(
        migrate(&pool).await.is_err(),
        "a foreign history is never migrated"
    );
}

#[sqlx::test]
async fn accounts_created_by_vietnam_day(pool: PgPool) {
    let mut rollback = pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO accounts (id, created_at) VALUES (gen_random_uuid(), '2026-12-02 17:00Z')",
    )
    .execute(&mut *rollback)
    .await
    .unwrap();
    rollback.rollback().await.unwrap();
    sqlx::query("WITH created AS (INSERT INTO accounts (id, created_at, disabled_at) VALUES
        (gen_random_uuid(), '2026-12-01 16:59:59.999999Z', now()),
        (gen_random_uuid(), '2026-12-01 17:00Z', NULL),
        (gen_random_uuid(), '2026-12-02 16:59Z', NULL),
        (gen_random_uuid(), '2026-12-03 17:00Z', NULL) RETURNING *) INSERT INTO account_emails SELECT id, id::text || '@example.test', created_at FROM created")
        .execute(&pool).await.unwrap();
    // An automation subject and token in the measured period must not change
    // either wire fixture. The placeholder digest has no issued credential.
    sqlx::query(
        "WITH bot AS (
             INSERT INTO automation_subjects (id, label, created_at)
             VALUES (gen_random_uuid(), 'Fixture', '2026-12-02 17:00Z') RETURNING id, created_at
         )
         INSERT INTO automation_tokens (id, subject_id, label, token_hash, created_at, expires_at)
         SELECT gen_random_uuid(), id, 'Fixture', decode(repeat('00', 32), 'hex'),
                created_at, created_at + interval '1 day' FROM bot",
    )
    .execute(&pool)
    .await
    .unwrap();
    let get = |uid, until: &str, accept: &'static str| {
        let uri = format!("/identity/v1/statistics/accounts-created?from=2026-12-01&until={until}");
        app(pool.clone(), Some(uid)).oneshot(
            Request::get(uri)
                .header("accept", accept)
                .body(Body::empty())
                .unwrap(),
        )
    };
    let json = "application/json";
    assert_eq!(
        get(CALLER + 1, "2026-12-04", json).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    for until in [
        "2026-12-01",
        "2027-03-02",
        "2026-12-32",
        "2026-12-02&email=a",
    ] {
        assert_eq!(
            get(CALLER, until, json).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
    }
    for accept in [json, "application/protobuf"] {
        let response = get(CALLER, "2026-12-04", accept).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["cache-control"], "no-store");
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        if accept == json {
            assert_eq!(
                serde_json::from_slice::<Value>(&bytes).unwrap(),
                serde_json::from_str::<Value>(include_str!(
                    "../contracts/rpc/v1/fixtures/accounts_created.json"
                ))
                .unwrap()
            );
        } else {
            assert_eq!(
                &bytes[..],
                include_bytes!("../contracts/rpc/v1/fixtures/accounts_created.pb")
            );
        }
    }
}
