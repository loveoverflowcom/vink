//! The edge policy on the production router: which operations a bot token reaches, which carriers
//! are refused, when `Origin` may be missing, and what is counted. No database answers here, so
//! an operation that was admitted ends in its own validation or dependency error.

use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::StatusCode;
use axum::http::request::Parts;
use tower::ServiceExt;

use super::*;
use crate::application::Vink;
use crate::application::ports::BoundPrincipal;
use crate::domain::abuse::RateLimit;
use crate::domain::principal::{Standing, SubjectKey};
use crate::http::{AdmitFuture, SignInLimiter, StaffEntrance};
use crate::identity::{
    AutomationFuture, DirectoryFuture, DirectoryUnavailable, IdentityClient, IdentityResolver,
    PrincipalDirectory, ResolveFuture, SESSION_COOKIE, STAFF_SESSION_COOKIE, StaffCredential,
    StaffFuture, StaffSessionFacts,
};
use crate::persistence::PgStore;

const ORIGIN: &str = "https://product.example";
const STAFF_ORIGIN: &str = "https://staff.example";
const GOOD: &str = "vink_a1_good";
const WORK: &str = "018f3c2e-0000-7000-8000-00000000b001";

fn uuid(last: u8) -> uuid::Uuid {
    uuid::Uuid::from_u128(0x018f_3c2e_0000_7000_8000_0000_0000_c000 + u128::from(last))
}

/// Identity, directory and limiter of one test; records what each was asked.
#[derive(Default)]
struct Script {
    verified: Mutex<Vec<String>>,
    counted: Mutex<Vec<&'static str>>,
    refuse: Option<&'static str>,
    counter_down: bool,
}

impl Script {
    fn take_verified(&self) -> usize {
        std::mem::take(&mut *self.verified.lock().unwrap()).len()
    }

    fn take_counted(&self) -> Vec<&'static str> {
        std::mem::take(&mut *self.counted.lock().unwrap())
    }

    fn count(&self, limit: &RateLimit) -> AdmitFuture<'_> {
        self.counted.lock().unwrap().push(limit.bucket);
        let answer = if self.counter_down {
            Err(StoreError::Unavailable("counter down".into()))
        } else if self.refuse == Some(limit.bucket) {
            Ok(Admission::Refused {
                retry_after_seconds: 42,
            })
        } else {
            Ok(Admission::Admitted)
        };
        Box::pin(std::future::ready(answer))
    }
}

impl IdentityResolver for Script {
    /// Everyone is this member by any product means, so a bot request that were read as a guest
    /// or as a cookie's owner would show up as a success.
    fn resolve<'a>(&'a self, _: &'a Parts, _: Option<SocketAddr>) -> ResolveFuture<'a> {
        Box::pin(std::future::ready(Resolution::Principal(
            PrincipalId::from_uuid(uuid(9)),
        )))
    }

    fn verify_staff<'a>(&'a self, credential: &'a str) -> StaffFuture<'a> {
        let answer = if credential == "staff" {
            let now = time::OffsetDateTime::now_utc();
            SubjectKey::new("vink-identity", "staff-subject").map_or(
                StaffCredential::Rejected,
                |subject| {
                    StaffCredential::Subject(StaffSessionFacts {
                        subject,
                        authenticated_at: now,
                        expires_at: now + time::Duration::hours(8),
                    })
                },
            )
        } else {
            StaffCredential::Rejected
        };
        Box::pin(std::future::ready(answer))
    }

    fn verify_automation<'a>(&'a self, token: &'a str) -> AutomationFuture<'a> {
        self.verified.lock().unwrap().push(token.to_owned());
        let subject = |last| AutomationCredential::Subject {
            subject: SubjectKey::automation(uuid(last)),
            expires_at: time::macros::datetime!(2027-01-24 09:00 UTC),
        };
        Box::pin(std::future::ready(match token {
            GOOD => subject(1),
            "vink_a1_suspended" => subject(2),
            "vink_a1_unbound" => subject(3),
            "vink_a1_directory" => subject(4),
            "vink_a1_down" => AutomationCredential::Unavailable,
            _ => AutomationCredential::Rejected,
        }))
    }
}

impl PrincipalDirectory for Script {
    fn lookup<'a>(&'a self, subject: &'a SubjectKey) -> DirectoryFuture<'a> {
        let bound = |standing| {
            Ok(Some(BoundPrincipal {
                principal: PrincipalId::from_uuid(uuid(8)),
                standing,
            }))
        };
        let id = |last| uuid(last).to_string();
        Box::pin(std::future::ready(match subject.id() {
            s if s == id(1) => bound(Standing::Active),
            s if s == id(2) => bound(Standing::Suspended),
            s if s == id(4) => Err(DirectoryUnavailable),
            _ => Ok(None),
        }))
    }
}

impl SignInLimiter for Script {
    fn admit<'a>(&'a self, limit: &'a RateLimit, _: Network) -> AdmitFuture<'a> {
        self.count(limit)
    }

    fn admit_principal<'a>(&'a self, limit: &'a RateLimit, _: PrincipalId) -> AdmitFuture<'a> {
        self.count(limit)
    }
}

fn router(script: &Arc<Script>, enabled: bool) -> Router {
    let pool = crate::persistence::lazy_pool("postgres://unused@127.0.0.1:1/unused").unwrap();
    let staff = StaffEntrance::new(
        STAFF_ORIGIN,
        IdentityClient::with_timeout(
            "unused.sock".into(),
            0,
            std::time::Duration::from_millis(10),
        ),
        true,
    );
    let state = AppState::new(
        Vink::new(PgStore::new(pool)),
        script.clone(),
        ORIGIN,
        Path::new("target/site"),
    )
    .with_directory(script.clone())
    .with_limiter(script.clone())
    .with_staff(Some(staff))
    .with_reputation_reads(true)
    .with_automation_enabled(enabled);
    crate::http::api_router(state).layer(axum::Extension(ConnectInfo(SocketAddr::from((
        [203, 0, 113, 9],
        50_000,
    )))))
}

#[derive(Debug, PartialEq)]
struct Answer {
    body: Option<serde_json::Value>,
    cookies: Vec<HeaderValue>,
    status: StatusCode,
    code: String,
    no_store: bool,
    retry_after: Option<String>,
}

async fn send(router: &Router, method: &str, path: &str, headers: &[(&str, &str)]) -> Answer {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::from("{}")).unwrap())
        .await
        .unwrap();
    let (parts, body) = response.into_parts();
    let body = axum::body::to_bytes(body, 64 * 1024).await.unwrap();
    let body = serde_json::from_slice::<serde_json::Value>(&body).ok();
    let code = body
        .as_ref()
        .and_then(|value| value["error"]["code"].as_str().map(str::to_owned))
        .unwrap_or_default();
    Answer {
        body,
        cookies: parts
            .headers
            .get_all(header::SET_COOKIE)
            .iter()
            .cloned()
            .collect(),
        status: parts.status,
        code,
        no_store: parts
            .headers
            .get(header::CACHE_CONTROL)
            .is_some_and(|v| v == "no-store"),
        retry_after: parts
            .headers
            .get(header::RETRY_AFTER)
            .map(|v| v.to_str().unwrap().to_owned()),
    }
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

#[derive(serde::Deserialize)]
struct Catalog {
    operation: Vec<Operation>,
}

#[derive(serde::Deserialize)]
struct Operation {
    method: String,
    path: String,
}

/// Every catalogued operation, plus URLs outside the catalog. Read at run time, as in
/// `catalog_tests`.
fn operations() -> Vec<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts/http/v1/catalog.toml");
    let catalog: Catalog = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    catalog
        .operation
        .into_iter()
        .map(|op| (op.method, op.path))
        .collect()
}

fn url(template: &str) -> String {
    template
        .split('/')
        .map(|part| if part.starts_with('{') { WORK } else { part })
        .collect::<Vec<_>>()
        .join("/")
}

/// AC-02: written out on purpose, so a change of the policy table has to be made twice.
const V1: [(&str, &str); 12] = [
    ("GET", "/api/v1/auth/session/account"),
    ("GET", "/api/v1/author/works"),
    ("GET", "/api/v1/works/{work_id}/publication/state"),
    ("GET", "/api/v1/works/{work_id}/publication/review"),
    ("POST", "/api/v1/drafts"),
    ("GET", "/api/v1/drafts/{work_id}"),
    ("PUT", "/api/v1/drafts/{work_id}"),
    ("GET", "/api/v1/drafts/{work_id}/tags"),
    ("PUT", "/api/v1/drafts/{work_id}/tags"),
    ("POST", "/api/v1/works/{work_id}/snapshots"),
    ("POST", "/api/v1/works/{work_id}/publication/request-public"),
    ("POST", "/api/v1/works/{work_id}/publication/set-private"),
];

#[tokio::test]
async fn exactly_twelve_catalogued_operations_accept_a_bot_token() {
    let script = Arc::new(Script::default());
    let router = router(&script, true);
    let token = bearer(GOOD);
    let mut accepted = Vec::new();
    for (method, path) in operations() {
        // No `Origin`: an admitted write also shows that the exemption applies to it.
        let answer = send(&router, &method, &url(&path), &[("authorization", &token)]).await;
        assert!(answer.no_store, "{method} {path}");
        let verified = script.take_verified();
        let writes = script.take_counted();
        if verified == 0 {
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{method} {path}");
            assert_eq!(answer.code, "forbidden", "{method} {path}");
            assert!(
                writes.is_empty(),
                "{method} {path}: refused before counting"
            );
            continue;
        }
        assert!(
            ![
                StatusCode::UNAUTHORIZED,
                StatusCode::FORBIDDEN,
                StatusCode::NOT_FOUND
            ]
            .contains(&answer.status),
            "{method} {path} was admitted but answered {}",
            answer.status
        );
        let expected: &[&str] = if method == "GET" {
            &[]
        } else {
            &["automation.write"]
        };
        assert_eq!(writes, expected, "{method} {path}");
        accepted.push((method, path));
    }
    let mut expected: Vec<_> = V1.map(|(m, p)| (m.to_owned(), p.to_owned())).into();
    accepted.sort();
    expected.sort();
    assert_eq!(accepted, expected);
}

#[tokio::test]
async fn head_follows_get_and_near_misses_stay_closed() {
    let script = Arc::new(Script::default());
    let router = router(&script, true);
    let token = bearer(GOOD);
    for (method, path) in V1 {
        let head = send(&router, "HEAD", &url(path), &[("authorization", &token)]).await;
        let read = V1.contains(&("GET", path));
        assert_eq!(script.take_verified(), usize::from(read), "HEAD {path}");
        assert_eq!(head.status == StatusCode::FORBIDDEN, !read, "HEAD {path}");

        let exact = url(path);
        for near in [
            format!("{exact}/"),
            exact.replace("/api/v1", "/API/v1"),
            exact.replace("/api/v1", "/api//v1"),
            exact.replacen("/api/v1/", "/api/v1/%61", 1),
            exact.replace("/api/v1", "/api/v1/staff"),
        ] {
            let answer = send(&router, method, &near, &[("authorization", &token)]).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{method} {near}");
            assert_eq!(script.take_verified(), 0, "{method} {near}");
        }
    }
    for (method, path) in [
        ("OPTIONS", "/api/v1/drafts"),
        ("PATCH", "/api/v1/drafts"),
        ("GET", "/api/v1/khong-co"),
        ("GET", "/health/live"),
        ("GET", "/sitemap.xml"),
        ("GET", "/w/018f3c2e-0000-7000-8000-00000000b001"),
        ("GET", "/"),
    ] {
        let answer = send(&router, method, path, &[("authorization", &token)]).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{method} {path}");
        assert_eq!(script.take_verified(), 0, "{method} {path}");
    }
}

/// AC-01: with the gate off nothing is asked or counted, on public routes too.
#[tokio::test]
async fn a_closed_gate_refuses_every_bot_token_and_changes_nobody_else() {
    let script = Arc::new(Script::default());
    let closed = router(&script, false);
    let open = router(&script, true);
    let token = bearer(GOOD);
    for (method, path) in operations() {
        let answer = send(&closed, &method, &url(&path), &[("authorization", &token)]).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{method} {path}");
        assert_eq!(answer.code, "unauthenticated", "{method} {path}");
        assert!(answer.no_store, "{method} {path}");
    }
    assert_eq!(script.take_verified(), 0);
    assert!(script.take_counted().is_empty());

    // Each request waits for the absent database, so the pairs run together.
    let cookie = format!("{SESSION_COOKIE}=member");
    let mut pairs = tokio::task::JoinSet::new();
    for headers in [
        vec![],
        vec![("cookie", cookie.clone())],
        vec![("cookie", cookie.clone()), ("origin", ORIGIN.into())],
        vec![("authorization", bearer("member")), ("cookie", cookie)],
        vec![("authorization", "Basic bWVtYmVy".into())],
    ] {
        for (method, path) in [
            ("GET", "/api/v1/works"),
            ("GET", "/api/v1/auth/session"),
            ("GET", "/api/v1/drafts"),
            ("PUT", "/api/v1/drafts/018f3c2e-0000-7000-8000-00000000b001"),
            ("GET", "/health/live"),
        ] {
            let (closed, open, headers) = (closed.clone(), open.clone(), headers.clone());
            pairs.spawn(async move {
                let headers: Vec<_> = headers.iter().map(|(n, v)| (*n, v.as_str())).collect();
                let (off, on) = tokio::join!(
                    send(&closed, method, path, &headers),
                    send(&open, method, path, &headers)
                );
                assert_eq!(
                    (off.status, off.code, off.no_store),
                    (on.status, on.code, on.no_store),
                    "{method} {path} {headers:?}"
                );
            });
        }
    }
    check_staff_with_both_gates(&closed, &open).await;
    while let Some(pair) = pairs.join_next().await {
        pair.unwrap();
    }
    assert_eq!(
        script.take_verified(),
        0,
        "no member or staff credential is a program's"
    );
    assert!(script.take_counted().is_empty());
}

async fn check_staff_with_both_gates(closed: &Router, open: &Router) {
    // The scripted Staff subject has no binding here. PostgreSQL covers the active admin.
    let session = "/api/v1/staff/auth/session";
    let members = "/api/v1/staff/members";
    let staff_cookie = format!("{STAFF_SESSION_COOKIE}=staff");
    let bad_cookie = format!("{STAFF_SESSION_COOKIE}=wrong");
    let cookie = ("cookie", staff_cookie.as_str());
    let staff_origin = ("origin", STAFF_ORIGIN);
    let product_origin = ("origin", ORIGIN);
    let same = async |method: &str,
                      path: &str,
                      headers: &[(&str, &str)],
                      status: StatusCode,
                      code: &str| {
        let off = send(closed, method, path, headers).await;
        let on = send(open, method, path, headers).await;
        assert_eq!(off, on, "{method} {path}");
        assert_eq!(
            (off.status, off.code.as_str()),
            (status, code),
            "{method} {path}"
        );
        assert!(off.no_store, "{method} {path}");
        if status != StatusCode::NO_CONTENT {
            assert!(off.cookies.is_empty());
        }
        off
    };
    for headers in [&[][..], &[("cookie", bad_cookie.as_str())]] {
        let guest = same("GET", session, headers, StatusCode::OK, "").await;
        assert_eq!(guest.body.unwrap()["state"], "anonymous");
        same(
            "GET",
            members,
            headers,
            StatusCode::UNAUTHORIZED,
            "unauthenticated",
        )
        .await;
    }
    for headers in [&[cookie][..], &[cookie, staff_origin]] {
        let staff = same("GET", session, headers, StatusCode::OK, "").await;
        assert_eq!(staff.body.unwrap()["state"], "ineligible");
        same(
            "GET",
            members,
            headers,
            StatusCode::FORBIDDEN,
            "staff_ineligible",
        )
        .await;
    }
    for path in [session, members] {
        same(
            "GET",
            path,
            &[cookie, product_origin],
            StatusCode::FORBIDDEN,
            "forbidden",
        )
        .await;
    }
    for headers in [
        &[][..],
        &[("cookie", bad_cookie.as_str())],
        &[cookie],
        &[cookie, product_origin],
        &[cookie, staff_origin, staff_origin],
    ] {
        same(
            "DELETE",
            session,
            headers,
            StatusCode::FORBIDDEN,
            "forbidden",
        )
        .await;
    }
    // Logout uses the Staff RPC client, not verify_staff. An outage must keep the cookie.
    same(
        "DELETE",
        session,
        &[cookie, staff_origin],
        StatusCode::SERVICE_UNAVAILABLE,
        "dependency_unavailable",
    )
    .await;
    let logout = same(
        "DELETE",
        session,
        &[staff_origin],
        StatusCode::NO_CONTENT,
        "",
    )
    .await;
    assert_eq!(
        logout.cookies,
        ["__Host-vink_staff_session=; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=0"]
    );
}

/// AC-03: the script answers any product credential as a member, so nothing here may succeed.
#[tokio::test]
async fn only_one_bearer_without_cookies_is_a_bot_credential() {
    let script = Arc::new(Script::default());
    let router = router(&script, true);
    let good = bearer(GOOD);
    let session = format!("{SESSION_COOKIE}=member");
    let in_session = format!("{SESSION_COOKIE}={GOOD}");
    let in_staff = format!("{STAFF_SESSION_COOKIE}={GOOD}");
    let shapes: Vec<Vec<(&str, &str)>> = vec![
        vec![("authorization", &good), ("authorization", &good)],
        vec![("authorization", &good), ("authorization", "Bearer member")],
        vec![("authorization", "Bearer member"), ("authorization", &good)],
        vec![("authorization", &good), ("cookie", &session)],
        vec![("authorization", &good), ("cookie", "theme=dark")],
        vec![("authorization", &good), ("cookie", "")],
        vec![("authorization", "Bearer member"), ("cookie", &in_session)],
        vec![("cookie", &in_session)],
        vec![("cookie", &in_staff)],
        vec![("authorization", GOOD)],
        vec![("authorization", "Basic vink_a1_good")],
        vec![("authorization", "bearer vink_a1_good")],
        vec![("authorization", "Bearer  vink_a1_good")],
        vec![("authorization", "Bearer xvink_a1_good")],
        vec![("authorization", "Bearer vink_a1_go od")],
        vec![("authorization", "Bearer vink_a1_good,")],
    ];
    for headers in &shapes {
        for (method, path) in [
            ("GET", "/api/v1/auth/session/account"),
            ("GET", "/api/v1/works"),
            ("POST", "/api/v1/drafts"),
        ] {
            let mut headers = headers.clone();
            headers.push(("origin", ORIGIN));
            let answer = send(&router, method, path, &headers).await;
            assert_eq!(
                answer.status,
                StatusCode::UNAUTHORIZED,
                "{path} {headers:?}"
            );
            assert_eq!(answer.code, "unauthenticated");
            assert_eq!(script.take_verified(), 0, "{headers:?}");
            assert_eq!(script.take_counted(), ["automation.rejected"]);
        }
    }
}

/// AC-04: only a confirmed bot may omit `Origin`; a foreign one is refused for everybody.
#[tokio::test]
async fn origin_may_be_missing_only_after_identity_confirmed_the_bot() {
    let script = Arc::new(Script::default());
    let router = router(&script, true);
    let path = "/api/v1/drafts";
    let good = bearer(GOOD);
    for (origins, refused) in [
        (vec![], false),
        (vec![ORIGIN], false),
        (vec!["https://evil.example"], true),
        (vec!["null"], true),
        (vec![""], true),
        (vec![STAFF_ORIGIN], true),
        (vec![ORIGIN, ORIGIN], true),
    ] {
        let mut headers = vec![("authorization", good.as_str())];
        headers.extend(origins.iter().map(|origin| ("origin", *origin)));
        let answer = send(&router, "POST", path, &headers).await;
        assert_eq!(
            answer.status == StatusCode::FORBIDDEN,
            refused,
            "{origins:?}"
        );
    }
    // A member's write keeps the rule, and the prefix alone buys nothing.
    for (credential, status) in [
        ("Bearer member", StatusCode::FORBIDDEN),
        ("Bearer vink_a1_member", StatusCode::UNAUTHORIZED),
    ] {
        let answer = send(&router, "POST", path, &[("authorization", credential)]).await;
        assert_eq!(answer.status, status, "{credential}");
    }
}

/// AC-06, AC-07: one `401` for every refused token, counted; nothing else is counted as one.
#[tokio::test]
async fn outcomes_are_distinct_and_only_refused_tokens_are_counted() {
    let script = Arc::new(Script::default());
    let router = router(&script, true);
    let path = "/api/v1/auth/session/account";
    for (token, status, code, counted) in [
        ("vink_a1_wrong", 401, "unauthenticated", true),
        ("vink_a1_", 401, "unauthenticated", true),
        ("vink_a1_unbound", 401, "unauthenticated", false),
        ("vink_a1_suspended", 403, "principal_suspended", false),
        ("vink_a1_down", 503, "dependency_unavailable", false),
        ("vink_a1_directory", 503, "dependency_unavailable", false),
        (GOOD, 503, "dependency_unavailable", false),
    ] {
        let answer = send(&router, "GET", path, &[("authorization", &bearer(token))]).await;
        assert_eq!(answer.status.as_u16(), status, "{token}");
        assert_eq!(answer.code, code, "{token}");
        assert!(answer.no_store, "{token}");
        let expected: &[&str] = if counted {
            &["automation.rejected"]
        } else {
            &[]
        };
        assert_eq!(script.take_counted(), expected, "{token}");
        assert_eq!(script.take_verified(), 1, "{token}");
    }
    for path in ["/api/v1/works", "/api/v1/staff/auth/session"] {
        for token in [
            "vink_a1_wrong",
            "vink_a1_unbound",
            "vink_a1_suspended",
            "vink_a1_down",
            GOOD,
        ] {
            let answer = send(&router, "GET", path, &[("authorization", &bearer(token))]).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{path} {token}");
            assert_eq!(answer.code, "forbidden", "{path} {token}");
            assert!(answer.no_store, "{path} {token}");
            assert_eq!(script.take_verified(), 0, "{path} {token}");
            assert!(script.take_counted().is_empty(), "{path} {token}");
        }
    }
}

#[tokio::test]
async fn ceilings_answer_429_with_a_wait_and_an_uncountable_one_is_503() {
    let wrong = bearer("vink_a1_wrong");
    let good = bearer(GOOD);
    let cases = [
        ("automation.rejected", "GET", &wrong),
        ("automation.write", "POST", &good),
    ];
    for (bucket, method, token) in cases {
        let path = if method == "GET" {
            "/api/v1/author/works"
        } else {
            "/api/v1/drafts"
        };
        let script = Arc::new(Script {
            refuse: Some(bucket),
            ..Script::default()
        });
        let answer = send(
            &router(&script, true),
            method,
            path,
            &[("authorization", token)],
        )
        .await;
        assert_eq!(answer.status, StatusCode::TOO_MANY_REQUESTS, "{bucket}");
        assert_eq!(answer.code, "rate_limited");
        assert_eq!(answer.retry_after.as_deref(), Some("42"));

        let script = Arc::new(Script {
            counter_down: true,
            ..Script::default()
        });
        let answer = send(
            &router(&script, true),
            method,
            path,
            &[("authorization", token)],
        )
        .await;
        assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE, "{bucket}");
    }
}

/// Refusals follow `Accept`, on the Staff surface too: both envelopes share these fields.
#[tokio::test]
async fn refusals_are_negotiated() {
    use http_body_util::BodyExt;
    use prost::Message;
    let script = Arc::new(Script::default());
    let router = router(&script, true);
    for path in ["/api/v1/works", "/api/v1/staff/session"] {
        let request = Request::get(path)
            .header(header::AUTHORIZATION, bearer(GOOD))
            .header(header::ACCEPT, "application/protobuf")
            .body(Body::empty())
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "application/protobuf"
        );
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let product = crate::http::proto::common_pb::ErrorEnvelope::decode(bytes.clone()).unwrap();
        assert_eq!(product.error.unwrap().code, "forbidden");
        let staff =
            crate::http::proto::vink::staff::common::v1::ErrorEnvelope::decode(bytes).unwrap();
        assert_eq!(staff.error.unwrap().code, "forbidden");
    }
}
