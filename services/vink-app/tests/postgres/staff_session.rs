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

const SESSION: &str = "/api/v1/staff/auth/session";
const MODERATOR: Uuid = uuid::uuid!("44444444-4444-4444-8444-444444444444");

/// Identity as the Staff entrance sees it: the cookie value names the subject, `down` is an
/// outage. Product resolution is anonymous here.
struct StaffIdentity;

const ADMIN_ID: &str = "11111111-1111-4111-8111-111111111470";

fn native_subject(label: &str) -> &str {
    if label == "admin-subject" {
        ADMIN_ID
    } else {
        label
    }
}

impl IdentityResolver for StaffIdentity {
    fn resolve<'a>(&'a self, _: &'a Parts, _: Option<SocketAddr>) -> ResolveFuture<'a> {
        Box::pin(std::future::ready(Resolution::Anonymous))
    }

    fn verify_staff<'a>(&'a self, credential: &'a str) -> StaffFuture<'a> {
        let answer = match credential {
            "down" => StaffCredential::Unavailable,
            value => {
                let (stale, subject) = match value.strip_prefix("stale:") {
                    Some(subject) => (true, subject),
                    None => (false, value),
                };
                SubjectKey::new("vink-identity", native_subject(subject))
                    .map_or(StaffCredential::Rejected, |subject| {
                        StaffCredential::Subject(staff_session_facts(subject, stale))
                    })
            }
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
    .bind(native_subject(subject))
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
    let response = exchange(app, request).await;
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
    moderation::grant_admin_seat(
        &mut conn,
        "test",
        PrincipalId::from_uuid(admin),
        None,
        Some(&FixtureInvalidation(Uuid::parse_str(ADMIN_ID).unwrap())),
    )
    .await
    .unwrap();
    // A global moderation grant is not an admin seat (#747 keeps Moderator Staff access OPEN).
    sqlx::query(
        "INSERT INTO moderation_grants (id, grantee_kind, grantee_id, capability, scope_kind, origin)
         VALUES ($1, 'principal', $2, 'moderator', 'global', 'admin')",
    )
    .bind(Uuid::now_v7())
    .bind(MODERATOR)
    .execute(&pool)
    .await
    .unwrap();
    let app = router(staff_state(&pool));

    let (status, body) = session(&app, "admin-subject").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["state"], "active");
    assert_eq!(
        body["staff"],
        json!({
            "principal_id": admin.to_string(),
            "display_name": "Người viết khác (dữ liệu phát triển)"
        })
    );
    // #747 Q14: display-only times of this session, as Identity stated them.
    let at = |name: &str| {
        time::OffsetDateTime::parse(
            body["session"][name].as_str().unwrap(),
            &time::format_description::well_known::Rfc3339,
        )
        .unwrap()
    };
    assert_eq!(
        at("recent_until") - at("authenticated_at"),
        time::Duration::minutes(5)
    );
    assert_eq!(
        at("expires_at") - at("authenticated_at"),
        time::Duration::hours(8)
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
    moderation::grant_admin_seat(
        &mut conn,
        "test",
        PrincipalId::from_uuid(admin),
        None,
        Some(&FixtureInvalidation(Uuid::parse_str(ADMIN_ID).unwrap())),
    )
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
    moderation::grant_admin_seat(
        &mut conn,
        "test",
        PrincipalId::from_uuid(admin),
        None,
        Some(&FixtureInvalidation(Uuid::parse_str(ADMIN_ID).unwrap())),
    )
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
            let response = exchange(&app, request.body(Body::empty()).unwrap()).await;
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

/// Inventory of business methods under Staff. Shared routes remain reachable on Product only
/// through grants. The unprefixed copies of the other routes must stay retired.
const STAFF_ROUTES: &[(&str, &str, bool)] = &[
    ("GET", "/moderation/works/queue", true),
    ("GET", "/moderation/works/queue/page", true),
    ("POST", "/moderation/works/{id}/revisions/{id}/cases", true),
    ("GET", "/moderation/works/cases/{id}", true),
    ("POST", "/moderation/works/cases/{id}/claim", true),
    ("POST", "/moderation/works/cases/{id}/release", true),
    ("POST", "/moderation/works/cases/{id}/note", true),
    ("POST", "/moderation/works/cases/{id}/escalate", true),
    ("POST", "/moderation/works/cases/{id}/conclude", true),
    ("GET", "/moderation/comments", true),
    ("POST", "/moderation/comments/{id}/decisions", true),
    ("POST", "/moderation/works/cases/{id}/takeover", false),
    ("GET", "/moderation/grants", false),
    ("POST", "/moderation/grants", false),
    ("POST", "/moderation/grants/{id}/revoke", false),
    ("GET", "/members", false),
    ("GET", "/moderation/groups", false),
    ("GET", "/moderation/groups/{id}", false),
    ("POST", "/members/{id}/moderator", false),
    ("PATCH", "/members/{id}/moderator", false),
    ("DELETE", "/members/{id}/moderator", false),
    ("GET", "/admin-seats", false),
    ("POST", "/admin-seats", false),
    ("DELETE", "/admin-seats/{id}", false),
    ("POST", "/admin-seats/{id}/reauth", false),
    ("POST", "/moderation/groups", false),
    ("POST", "/moderation/groups/{id}/members", false),
    ("DELETE", "/moderation/groups/{id}/members/{id}", false),
    ("GET", "/system/audit", false),
    ("GET", "/system/status", false),
    ("GET", "/analytics/overview", false),
    ("GET", "/moderation/automation", false),
    ("POST", "/moderation/automation/mode", false),
    ("GET", "/moderation/appeals", false),
    ("GET", "/moderation/appeals/page", false),
    ("GET", "/moderation/appeals/{id}", false),
    ("POST", "/moderation/appeals/{id}/conclude", false),
];

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn api_only_staff_methods_admit_one_purpose_and_retire_platform_aliases(pool: PgPool) {
    seed(&pool).await;
    let admin = dev_seed::OTHER_PRINCIPAL;
    let author = dev_seed::SAMPLE_AUTHOR;
    let state = AppState::new(
        Vink::new(PgStore::new(pool.clone())),
        Arc::new(HeaderIdentity),
        ORIGIN,
        std::path::Path::new("target/site"),
    )
    .with_directory(Arc::new(StaffTestDirectory(Vink::new(PgStore::new(
        pool.clone(),
    )))));
    let closed = vink_app::http::api_router(state.clone());
    let app = vink_app::http::api_router(state.with_staff(Some(staff_test_entrance())));
    moderation::add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        PrincipalId::from_uuid(admin),
        None,
    )
    .await
    .unwrap();

    let staff_author = format!("{STAFF_SESSION_COOKIE}=staff-{author}");
    let staff_admin = format!("{STAFF_SESSION_COOKIE}=staff-{admin}");
    let product_admin = admin.to_string();
    let mixed = format!("__Host-vink_session=product; {staff_author}");
    for &(method, path, shared) in STAFF_ROUTES {
        let path = path.replace("{id}", &Uuid::nil().to_string());
        let staff_path = format!("/api/v1/staff{path}");
        let product_path = format!("/api/v1{path}");
        let send = async |app: &Router, path: &str, origin: &str, headers: &[(&str, &str)]| {
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::ORIGIN, origin);
            for &(name, value) in headers {
                request = request.header(name, value);
            }
            exchange(app, request.body(Body::empty()).unwrap()).await
        };
        for (label, origin, headers, status) in [
            ("guest", STAFF_ORIGIN, vec![], StatusCode::UNAUTHORIZED),
            (
                "wrong origin",
                ORIGIN,
                vec![("cookie", staff_admin.as_str())],
                StatusCode::FORBIDDEN,
            ),
            (
                "Product",
                STAFF_ORIGIN,
                vec![("x-test-principal", product_admin.as_str())],
                StatusCode::UNAUTHORIZED,
            ),
            (
                "Bearer",
                STAFF_ORIGIN,
                vec![("authorization", "Bearer product")],
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (
                "wrong purpose",
                STAFF_ORIGIN,
                vec![("cookie", "__Host-vink_staff_session=product")],
                StatusCode::UNAUTHORIZED,
            ),
            (
                "Identity outage",
                STAFF_ORIGIN,
                vec![("cookie", "__Host-vink_staff_session=down")],
                StatusCode::SERVICE_UNAVAILABLE,
            ),
            (
                "Product cookie alongside ineligible Staff",
                STAFF_ORIGIN,
                vec![("cookie", mixed.as_str())],
                StatusCode::FORBIDDEN,
            ),
            (
                "no seat",
                STAFF_ORIGIN,
                vec![("cookie", staff_author.as_str())],
                StatusCode::FORBIDDEN,
            ),
        ] {
            let response = send(&app, &staff_path, origin, &headers).await;
            assert_eq!(response.status(), status, "{method} {path}: {label}");
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        }
        let response = send(&closed, &staff_path, ORIGIN, &[]).await;
        assert_eq!(
            response.status(),
            StatusCode::NOT_FOUND,
            "{method} {path}: disabled"
        );
        if !shared {
            let response = send(
                &app,
                &product_path,
                ORIGIN,
                &[("x-test-principal", &product_admin)],
            )
            .await;
            assert_eq!(
                response.status(),
                StatusCode::NOT_FOUND,
                "{method} {path}: old alias"
            );
        }
    }

    for suffix in ["/works/queue", "/works/queue/page", "/comments"] {
        let path = format!("/api/v1/moderation{suffix}");
        let (status, cache, _) = call(&app, "GET", &path, Some(admin), None, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "Product admin {path}");
        assert_eq!(cache.as_deref(), Some("no-store"));
        let path = format!("/api/v1/staff/moderation{suffix}");
        let (status, cache, _) = call(&app, "GET", &path, Some(admin), None, None).await;
        assert_eq!(status, StatusCode::OK, "Staff admin {path}");
        assert_eq!(cache.as_deref(), Some("no-store"));
    }
    // Use each route's own origin and session so the write-origin guard cannot mask a mounted route.
    for (prefix, origin, header, credential) in [
        (
            "/api/v1/staff",
            STAFF_ORIGIN,
            "cookie",
            staff_admin.as_str(),
        ),
        (
            "/api/v1",
            ORIGIN,
            "x-test-principal",
            product_admin.as_str(),
        ),
    ] {
        for (method, suffix) in [("GET", ""), ("POST", "/decisions")] {
            let path = format!("{prefix}/moderation/collection-metadata{suffix}");
            let request = Request::builder()
                .method(method)
                .uri(&path)
                .header(header::ORIGIN, origin)
                .header(header, credential)
                .body(Body::empty())
                .unwrap();
            assert_eq!(
                exchange(&app, request).await.status(),
                StatusCode::NOT_FOUND,
                "retired collection review route must stay unmounted: {method} {path}"
            );
        }
    }
    let (status, _, _) = call(&app, "GET", "/api/v1/staff/drafts", Some(admin), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = call(&app, "GET", "/api/v1/works", None, None, None).await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_automation_rechecks_the_seat_after_request_admission(pool: PgPool) {
    let app = app(&pool).await;
    let admin = dev_seed::OTHER_PRINCIPAL;
    moderation::add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "test",
        PrincipalId::from_uuid(admin),
        None,
    )
    .await
    .unwrap();
    let mut revoking = pool.begin().await.unwrap();
    let blocker = backend_pid(&mut revoking).await;
    sqlx::query("DELETE FROM moderation_admin_seats WHERE principal_id = $1")
        .bind(admin)
        .execute(&mut *revoking)
        .await
        .unwrap();
    let command = json!({"expected_version":1,"mode":"paused","reason":"Kiểm chứng thu hồi"});
    let writing = tokio::spawn(async move {
        call(
            &app,
            "POST",
            "/api/v1/staff/moderation/automation/mode",
            Some(admin),
            Some(ORIGIN),
            Some(command),
        )
        .await
    });
    wait_blocked_by(&pool, blocker).await;
    revoking.commit().await.unwrap();
    let (status, _, body) = writing.await.unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(json(&body)["error"]["code"], "not_admin");
    let version: i64 =
        sqlx::query_scalar("SELECT version FROM moderation_automation_state WHERE id = 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(version, 1);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_automation_and_suspension_serialize_at_commit(pool: PgPool) {
    use vink_app::domain::principal::SuspensionReason;
    use vink_app::persistence::{reinstate_principal, suspend_principal};

    let app = app(&pool).await;
    let admin = dev_seed::OTHER_PRINCIPAL;
    let actor = PrincipalId::from_uuid(admin);
    moderation::add_admin_seat(&mut pool.acquire().await.unwrap(), "test", actor, None)
        .await
        .unwrap();

    let change_mode = || {
        let app = app.clone();
        tokio::spawn(async move {
            call(
                &app,
                "POST",
                "/api/v1/staff/moderation/automation/mode",
                Some(admin),
                Some(ORIGIN),
                Some(json!({"expected_version":1,"mode":"paused","reason":"Kiểm tra đình chỉ"})),
            )
            .await
        })
    };
    let mut suspending = pool.begin().await.unwrap();
    let blocker = backend_pid(&mut suspending).await;
    sqlx::query(
        "INSERT INTO principal_suspensions (id, principal_id, reason)
         VALUES ($1, $2, 'Đình chỉ trong ca kiểm thử Staff')",
    )
    .bind(Uuid::now_v7())
    .bind(admin)
    .execute(&mut *suspending)
    .await
    .unwrap();
    let writing = change_mode();
    wait_blocked_by(&pool, blocker).await;
    suspending.commit().await.unwrap();
    let (status, cache, body) = writing.await.unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(json(&body)["error"]["code"], "principal_suspended");
    let untouched: (i64, i64) = sqlx::query_as(
        "SELECT version, (SELECT count(*) FROM moderation_automation_audit)
         FROM moderation_automation_state WHERE id = 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(untouched, (1, 0));

    reinstate_principal(&pool, actor).await.unwrap();
    let mut pausing = pool.begin().await.unwrap();
    let blocker = backend_pid(&mut pausing).await;
    sqlx::query("SELECT id FROM moderation_automation_state WHERE id = 1 FOR UPDATE")
        .execute(&mut *pausing)
        .await
        .unwrap();
    let writing = change_mode();
    wait_blocked_by(&pool, blocker).await;
    let suspend = {
        let pool = pool.clone();
        tokio::spawn(async move {
            let reason = SuspensionReason::parse("Đình chỉ trong ca kiểm thử Staff").unwrap();
            suspend_principal(&pool, actor, &reason).await
        })
    };
    wait_blocked(&pool, 2).await;
    pausing.rollback().await.unwrap();
    let (status, _, body) = writing.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");
    suspend.await.unwrap().unwrap();

    let audit: (Uuid, i64) =
        sqlx::query_as("SELECT admin_id, version FROM moderation_automation_audit")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(audit, (admin, 2));
}

/// #747 Q14 on the real Staff router and PostgreSQL: a session signed in more than five minutes
/// ago may still read and pause automation (MOD-14), but changing grants or groups, resuming
/// automation and concluding an appeal answer `403 reauthentication_required` and write nothing.
/// A fresh sign-in is admitted and each command still checks the seat at its commit.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn sensitive_staff_operations_need_a_recent_sign_in(pool: PgPool) {
    seed(&pool).await;
    let admin = dev_seed::OTHER_PRINCIPAL;
    bind(&pool, admin, "admin-subject").await;
    let mut conn = pool.acquire().await.unwrap();
    moderation::grant_admin_seat(
        &mut conn,
        "test",
        PrincipalId::from_uuid(admin),
        None,
        Some(&FixtureInvalidation(Uuid::parse_str(ADMIN_ID).unwrap())),
    )
    .await
    .unwrap();
    let app = router(staff_state(&pool));
    let call = |method: &'static str, path: String, cookie: &'static str, body: Value| {
        let app = app.clone();
        async move {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::ORIGIN, STAFF_ORIGIN)
                .header(header::CONTENT_TYPE, "application/json")
                .header(
                    header::COOKIE,
                    format!("__Host-vink_staff_session={cookie}"),
                )
                .body(Body::from(body.to_string()))
                .unwrap();
            let response = exchange(&app, request).await;
            let status = response.status();
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }
    };
    let reauth = |(status, body): (StatusCode, Value)| {
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["error"]["code"], "reauthentication_required");
    };
    let grants = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM moderation_grants")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let grant = json!({
        "grantee_kind": "principal", "grantee_id": dev_seed::SAMPLE_AUTHOR.to_string(),
        "capability": "works", "scope_kind": "global"
    });
    let staff = "/api/v1/staff/moderation";

    // Reads and the emergency stop never wait for a sign-in.
    let (status, state) = call(
        "GET",
        format!("{staff}/automation"),
        "stale:admin-subject",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{state}");
    let (status, paused) = call(
        "POST",
        format!("{staff}/automation/mode"),
        "stale:admin-subject",
        json!({"mode": "paused", "expected_version": state["version"], "reason": "dừng khẩn cấp"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paused}");
    assert_eq!(paused["mode"], "paused");

    // Sensitive commands refuse a stale session before touching anything.
    let before = grants().await;
    reauth(
        call(
            "POST",
            format!("{staff}/grants"),
            "stale:admin-subject",
            grant.clone(),
        )
        .await,
    );
    assert_eq!(grants().await, before);
    reauth(
        call(
            "POST",
            format!("{staff}/automation/mode"),
            "stale:admin-subject",
            json!({"mode": "enabled", "expected_version": paused["version"], "reason": "bật lại"}),
        )
        .await,
    );
    for policy in ["ai", "hybrid"] {
        reauth(call(
            "POST", format!("{staff}/automation/mode"), "stale:admin-subject",
            json!({"work_review_policy": policy, "expected_version": paused["version"], "reason": "Thử cấu hình"}),
        ).await);
    }
    reauth(
        call(
            "POST",
            format!("{staff}/groups"),
            "stale:admin-subject",
            json!({"name": "Nhóm"}),
        )
        .await,
    );
    reauth(
        call(
            "POST",
            format!("{staff}/grants/{}/revoke", Uuid::now_v7()),
            "stale:admin-subject",
            Value::Null,
        )
        .await,
    );
    reauth(
        call(
            "POST",
            format!("{staff}/appeals/{}/conclude", Uuid::now_v7()),
            "stale:admin-subject",
            json!({"expected_decision_version": 1, "verdict": "uphold", "reason": "giữ nguyên"}),
        )
        .await,
    );
    let (_, still) = call(
        "GET",
        format!("{staff}/automation"),
        "admin-subject",
        Value::Null,
    )
    .await;
    assert_eq!(still["mode"], "paused", "a refused resume wrote nothing");

    // A fresh sign-in is admitted for the same commands.
    let (status, created) = call("POST", format!("{staff}/grants"), "admin-subject", grant).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{created}");
    assert_eq!(grants().await, before);
    let (status, resumed) = call(
        "POST",
        format!("{staff}/automation/mode"),
        "admin-subject",
        json!({"mode": "enabled", "expected_version": paused["version"], "reason": "bật lại"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{resumed}");
    assert_eq!(resumed["mode"], "enabled");
    assert_eq!(resumed["work_review_policy"], "hybrid");
    let mode_path = format!("{staff}/automation/mode");
    let (status, missed_cas) = call(
        "POST",
        mode_path.clone(),
        "admin-subject",
        json!({
            "work_review_policy":"ai", "expected_version":paused["version"], "reason":"Thử CAS"
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(missed_cas["error"]["code"], "automation_version_stale");
    for invalid in [
        json!({"work_review_policy":"ai","expected_version":resumed["version"]}),
        json!({"work_review_policy":"ai","expected_version":resumed["version"],"reason":"Thử","evaluator_readiness":"qualified_#182"}),
        json!({"mode":"paused","work_review_policy":"ai","expected_version":resumed["version"],"reason":"Thử"}),
    ] {
        let (status, body) = call("POST", mode_path.clone(), "admin-subject", invalid).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    let (status, mock_only) = call("POST", mode_path, "admin-subject", json!({
        "work_review_policy":"ai", "expected_version":resumed["version"], "reason":"Thử cấu hình"
    })).await;
    assert_eq!(status, StatusCode::OK, "{mock_only}");
    assert_eq!(mock_only["evaluator_readiness"], "mock_#536");
    assert_eq!(mock_only["work_routing"], "scripted_mock");

    // The seat is still checked at commit: a fresh session of a removed seat is refused.
    moderation::remove_admin_seat(&mut conn, "test", PrincipalId::from_uuid(admin), None)
        .await
        .unwrap();
    let (status, _) = call(
        "POST",
        format!("{staff}/groups"),
        "admin-subject",
        json!({"name": "Nhóm"}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[path = "staff_session/system.rs"]
mod system;

#[path = "staff_session/analytics.rs"]
mod analytics;

#[path = "staff_session/members.rs"]
mod members;

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn recovery_checks_the_current_seat_and_aborts_a_grant_without_identity(pool: PgPool) {
    seed(&pool).await;
    let id = dev_seed::OTHER_PRINCIPAL;
    let principal = PrincipalId::from_uuid(id);
    let subject = Uuid::parse_str(ADMIN_ID).unwrap();
    bind(&pool, id, ADMIN_ID).await;
    let mut conn = pool.acquire().await.unwrap();
    assert!(
        moderation::add_admin_seat(&mut conn, "test", principal, None)
            .await
            .is_err()
    );
    let (tx, held) = moderation::recovery_admission(&pool, subject)
        .await
        .unwrap();
    assert!(!held);
    tx.commit().await.unwrap();
    assert!(
        moderation::grant_admin_seat(
            &mut conn,
            "test",
            principal,
            None,
            Some(&FixtureInvalidation(Uuid::parse_str(ADMIN_ID).unwrap()))
        )
        .await
        .unwrap()
    );
    let (tx, held) = moderation::recovery_admission(&pool, subject)
        .await
        .unwrap();
    assert!(held);
    tx.commit().await.unwrap();
    let mut busy = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE moderation_admin_seats IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *busy)
        .await
        .unwrap();
    assert!(
        moderation::recovery_admission(&pool, subject)
            .await
            .is_err()
    );
    busy.rollback().await.unwrap();
}
