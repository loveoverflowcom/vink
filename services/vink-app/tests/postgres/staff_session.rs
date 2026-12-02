//! #744 Staff entrance on real PostgreSQL: Identity's answer is scripted (authentication only);
//! the App's bindings, suspensions, deletions, admin seats and grants are real rows, re-read on
//! every request. The Identity side (purpose-bound sessions, revocation, rollback) is
//! `services/vink-identity/tests/postgres/session_purpose.rs`; real binaries end to end are
//! `cargo xtask verify postgres` (`xtask/src/identity/staff_session.rs`).

use std::path::PathBuf;

use axum::routing::get;
use vink_app::domain::principal::SubjectKey;
use vink_app::http::{StaffAdmin, StaffEntrance};
use vink_app::identity::{IdentityClient, StaffCredential, StaffFuture};
use vink_app::persistence::moderation;

use super::*;

const STAFF_ORIGIN: &str = "http://localhost:3001";
const SESSION: &str = "/api/v1/staff/auth/session";
const MODERATOR: Uuid = uuid::uuid!("44444444-4444-4444-8444-444444444444");

/// Identity as the Staff entrance sees it: the cookie value names the subject, `down` is an
/// outage. Product resolution is anonymous here.
struct StaffIdentity;

impl IdentityResolver for StaffIdentity {
    fn resolve<'a>(&'a self, _: &'a Parts, _: Option<SocketAddr>) -> ResolveFuture<'a> {
        Box::pin(std::future::ready(Resolution::Anonymous))
    }

    fn verify_staff<'a>(&'a self, credential: &'a str) -> StaffFuture<'a> {
        let answer = match credential {
            "down" => StaffCredential::Unavailable,
            subject => SubjectKey::new("vink-identity", subject)
                .map_or(StaffCredential::Rejected, StaffCredential::Subject),
        };
        Box::pin(std::future::ready(answer))
    }
}

fn staff_state(pool: &PgPool) -> AppState {
    // The session read never calls Identity's client; sign-in is the real-binary E2E's job.
    let client = IdentityClient::new(PathBuf::from("/nonexistent/identity.sock"), 0);
    AppState::new(
        Vink::new(PgStore::new(pool.clone())),
        Arc::new(StaffIdentity),
        ORIGIN,
        std::path::Path::new("target/site"),
    )
    .with_staff(Some(StaffEntrance::new(STAFF_ORIGIN, client, true)))
}

async fn bind(pool: &PgPool, principal: Uuid, subject: &str) {
    sqlx::query(
        "INSERT INTO principal_bindings (principal_id, authority, subject_id)
         VALUES ($1, 'vink-identity', $2)",
    )
    .bind(principal)
    .bind(subject)
    .execute(pool)
    .await
    .unwrap();
}

async fn session(app: &Router, subject: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .uri(SESSION)
        .header(
            header::COOKIE,
            format!("__Host-vink_staff_session={subject}"),
        )
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

async fn state_of(app: &Router, subject: &str) -> String {
    let (status, body) = session(app, subject).await;
    assert_eq!(status, StatusCode::OK, "{subject}: {body}");
    body["state"].as_str().unwrap().to_string()
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_admission_rereads_binding_standing_and_admin_seat_on_every_request(pool: PgPool) {
    seed(&pool).await;
    let admin = dev_seed::OTHER_PRINCIPAL;
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, 'Kiểm duyệt viên')")
        .bind(MODERATOR)
        .execute(&pool)
        .await
        .unwrap();
    bind(&pool, admin, "admin-subject").await;
    bind(&pool, MODERATOR, "moderator-subject").await;
    let mut conn = pool.acquire().await.unwrap();
    moderation::add_admin_seat(&mut conn, "test", PrincipalId::from_uuid(admin), None)
        .await
        .unwrap();
    // A global moderation grant is not an admin seat (#747 keeps Moderator Staff access OPEN).
    sqlx::query(
        "INSERT INTO moderation_grants (id, grantee_kind, grantee_id, capability, scope_kind, origin)
         VALUES ($1, 'principal', $2, 'works', 'global', 'admin')",
    )
    .bind(Uuid::now_v7())
    .bind(MODERATOR)
    .execute(&pool)
    .await
    .unwrap();
    let app = router(staff_state(&pool));

    let (status, body) = session(&app, "admin-subject").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "state": "active",
            "staff": {
                "principal_id": admin.to_string(),
                "display_name": "Người viết khác (dữ liệu phát triển)"
            }
        })
    );
    assert_eq!(state_of(&app, "moderator-subject").await, "ineligible");
    assert_eq!(state_of(&app, "nobody-bound").await, "ineligible");
    let (status, body) = session(&app, "down").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");

    // Seat removed → the very next request is refused; re-added → admitted again.
    moderation::remove_admin_seat(&mut conn, "test", PrincipalId::from_uuid(admin), None)
        .await
        .unwrap();
    assert_eq!(state_of(&app, "admin-subject").await, "ineligible");
    moderation::add_admin_seat(&mut conn, "test", PrincipalId::from_uuid(admin), None)
        .await
        .unwrap();
    assert_eq!(state_of(&app, "admin-subject").await, "active");

    // Suspension and its lift.
    let suspension = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO principal_suspensions (id, principal_id, reason) VALUES ($1, $2, 't')",
    )
    .bind(suspension)
    .bind(admin)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(state_of(&app, "admin-subject").await, "ineligible");
    sqlx::query("UPDATE principal_suspensions SET lifted_at = now() WHERE id = $1")
        .bind(suspension)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(state_of(&app, "admin-subject").await, "active");

    // An accepted account deletion ends Staff access even while the seat row remains.
    sqlx::query(
        "INSERT INTO account_deletions (account_id, operation_id, accepted_at, principal_id)
         VALUES ($1, $2, now(), $3)",
    )
    .bind(Uuid::new_v4())
    .bind(Uuid::new_v4())
    .bind(admin)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(state_of(&app, "admin-subject").await, "ineligible");
}

/// The contract handed to #745: a route that takes [`StaffAdmin`] runs only for an admin now,
/// and never because of a Product credential.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn the_staff_admin_extractor_is_the_entrance_check_for_admin_routes(pool: PgPool) {
    seed(&pool).await;
    let admin = dev_seed::OTHER_PRINCIPAL;
    bind(&pool, admin, "admin-subject").await;
    bind(&pool, dev_seed::SAMPLE_AUTHOR, "author-subject").await;
    let mut conn = pool.acquire().await.unwrap();
    moderation::add_admin_seat(&mut conn, "test", PrincipalId::from_uuid(admin), None)
        .await
        .unwrap();
    let app = Router::new()
        .route(
            "/admin-only",
            get(|admin: StaffAdmin| async move { admin.seat.actor().to_string() }),
        )
        .with_state(staff_state(&pool));
    let call = |headers: Vec<(&'static str, String)>| {
        let app = app.clone();
        async move {
            let mut request = Request::builder().uri("/admin-only");
            for (name, value) in headers {
                request = request.header(name, value);
            }
            let response = app
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let body = response.into_body().collect().await.unwrap().to_bytes();
            (status, String::from_utf8_lossy(&body).into_owned())
        }
    };
    let cookie = |subject: &str| ("cookie", format!("__Host-vink_staff_session={subject}"));
    assert_eq!(
        call(vec![cookie("admin-subject")]).await,
        (StatusCode::OK, admin.to_string())
    );
    assert_eq!(
        call(vec![cookie("author-subject")]).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(call(vec![]).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(
        call(vec![("cookie", "__Host-vink_session=admin-subject".into())])
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(vec![
            cookie("admin-subject"),
            ("authorization", "Bearer admin-subject".into())
        ])
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(vec![cookie("down")]).await.0,
        StatusCode::SERVICE_UNAVAILABLE
    );
}
