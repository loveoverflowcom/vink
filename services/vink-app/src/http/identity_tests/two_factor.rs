//! Browser requests go through the production router, codec negotiation and peer UID check.
//! One local server per test, no shared revocation counters.
use super::*;
use crate::config::RpcCodec;
use axum::response::Response;
use rpc_pb as pb;
use std::sync::Mutex;
use time::OffsetDateTime;

const ROOT: &str = "/api/v1/auth/two-factor";
const COMPLETE: &str = "/api/v1/auth/two-factor/sign-in/complete";
const PENDING: &str = "__Host-vink_second_factor";
const LOGIN: &str = r#"{"email":"fixture@vi-du.vn","password":"fixture"}"#;
const PROOF: &str = r#"{"method":"recovery_code","code":"abcde-fghij"}"#;
const HANDLE: &str =
    "vink_c1.00000000000000000000000000000001.AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
const CASES: [&str; 23] = [
    "recovery.absent",
    "recovery.active",
    "recovery.cancel",
    "recovery.cancelled",
    "recovery.challenge",
    "recovery.complete",
    "recovery.completed",
    "recovery.inspect",
    "recovery.invalidate",
    "recovery.issued",
    "recovery.request",
    "recovery.status",
    "recovery.subject",
    "request",
    "response",
    "status",
    "codes",
    "setup",
    "challenge",
    "required",
    "authenticated",
    "used",
    "verify",
];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../vink-identity/contracts/rpc/v1/fixtures")
}
fn fixture(name: &str, ext: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(format!("factor.{name}.{ext}"))).unwrap()
}
fn at(minutes: i64) -> String {
    super::super::proto::rfc3339(OffsetDateTime::now_utc() + time::Duration::minutes(minutes))
}

#[derive(Default)]
struct Script {
    case: Mutex<&'static str>,
    calls: Mutex<Vec<String>>,
    revoked: Mutex<Vec<String>>,
}
struct Socket {
    _owner: Fake,
    app: Router,
    script: Arc<Script>,
}
impl Socket {
    fn select(&self, case: &'static str) {
        *self.script.case.lock().unwrap() = case;
    }
    async fn new(codec: RpcCodec, enabled: bool) -> Self {
        let dir = std::env::temp_dir().join(format!("vf-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let socket = dir.join("i");
        let uid = std::fs::metadata(&dir).unwrap().uid();
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let script = Arc::new(Script::default());
        let fake = Router::new().fallback(reply).with_state(script.clone());
        tokio::spawn(async move { axum::serve(listener, fake).await });
        let client = IdentityClient::with_timeout(socket.clone(), uid, Duration::from_millis(400))
            .with_codec(codec);
        let state = state(&socket, uid);
        // This contract suite has no database. Fail admission deterministically
        // without a TCP retry loop or a dependency on what listens on port 1.
        state.vink.store().pool().close().await;
        let app = with_peer(
            state
                .with_sign_in(Some(client.clone()))
                .with_google_enabled(true)
                .with_two_factor_setup(enabled)
                .with_staff(Some(StaffEntrance::new(STAFF_ORIGIN, client, true))),
            PEER.into(),
        );
        Self {
            _owner: Fake { dir, socket, uid },
            app,
            script,
        }
    }
}

async fn reply(
    axum::extract::State(script): axum::extract::State<Arc<Script>>,
    uri: axum::http::Uri,
    headers: HeaderMap,
    bytes: axum::body::Bytes,
) -> Response {
    let name = *script.case.lock().unwrap();
    let binary = fake_is_pb(&headers);
    let path = uri.path();
    script.calls.lock().unwrap().push(path.into());
    if path == "/identity/v1/second-factor/recovery" {
        let op = if binary {
            pb::FactorRecoveryRequest::decode(bytes).unwrap().operation
        } else {
            serde_json::from_slice::<Value>(&bytes).unwrap()["operation"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        script.calls.lock().unwrap().push(op);
        match name {
            "invalid" => return fake_err(binary, StatusCode::UNPROCESSABLE_ENTITY, "invalid_code"),
            "closed" => return fake_err(binary, StatusCode::CONFLICT, "challenge_closed"),
            "limit" => return fake_err(binary, StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            "timeout" => {
                tokio::time::sleep(Duration::from_secs(1)).await;
                return StatusCode::NO_CONTENT.into_response();
            }
            "unknown" => {
                return fake_reply(
                    binary,
                    StatusCode::OK,
                    json!({"outcome":"future"}),
                    pb::FactorRecoveryResponse {
                        outcome: "future".into(),
                        ..Default::default()
                    },
                );
            }
            _ => {}
        }
        let base = match name {
            "expired" => "active",
            "stale_code" => "issued",
            _ => name,
        };
        let file = format!("recovery.{base}");
        let mut p = pb::FactorRecoveryResponse::decode(fixture(&file, "pb").as_slice()).unwrap();
        let mut j: Value = serde_json::from_slice(&fixture(&file, "json")).unwrap();
        if base == "active" {
            let end = OffsetDateTime::now_utc()
                + time::Duration::minutes(if name == "expired" { -1 } else { 60 });
            p.expires_at_rfc3339 = Some(super::super::proto::rfc3339(end));
            p.ready_at_rfc3339 = Some(super::super::proto::rfc3339(end - time::Duration::days(7)));
            j["expires_at"] = json!(p.expires_at_rfc3339);
            j["ready_at"] = json!(p.ready_at_rfc3339);
        }
        if base == "issued" {
            p.expires_at_rfc3339 = Some(at(if name == "stale_code" { -1 } else { 3 }));
            j["expires_at"] = json!(p.expires_at_rfc3339);
        }
        return fake_reply(binary, StatusCode::OK, j, p);
    }
    if path.ends_with("/sessions/revoke") {
        let credential = if binary {
            pb::RevokeSessionRequest::decode(bytes)
                .unwrap()
                .credential
                .unwrap()
        } else {
            serde_json::from_slice::<Value>(&bytes).unwrap()["credential"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        if name == "revoke_outage" && credential == "old" {
            return fake_err(
                binary,
                StatusCode::SERVICE_UNAVAILABLE,
                "dependency_unavailable",
            );
        }
        script.revoked.lock().unwrap().push(credential);
        return fake_reply(
            binary,
            StatusCode::OK,
            json!({"revoked":true}),
            pb::RevokeSessionResponse { revoked: true },
        );
    }
    if path.ends_with("/verify-credential") {
        let mut p =
            pb::FactorVerificationResponse::decode(fixture("verify", "pb").as_slice()).unwrap();
        let mut j: Value = serde_json::from_slice(&fixture("verify", "json")).unwrap();
        if name == "wrong" {
            p.authenticated
                .as_mut()
                .unwrap()
                .session
                .as_mut()
                .unwrap()
                .second_factor = Some("future".into());
            j["session"]["second_factor"] = json!("future");
        }
        return fake_reply(binary, StatusCode::OK, j, p);
    }
    if name == "invalid_password" {
        return fake_reply(
            binary,
            StatusCode::OK,
            json!({"outcome":"rejected","reason":"invalid_credentials"}),
            pb::SignInPasswordResponse {
                outcome: Some(pb::sign_in_password_response::Outcome::Rejected(
                    pb::SignInPasswordRejected {
                        reason: pb::SignInPasswordRejection::InvalidCredentials as i32,
                    },
                )),
            },
        );
    }
    if path != "/identity/v1/second-factor" {
        let mut p =
            pb::PendingFactorResponse::decode(fixture("required", "pb").as_slice()).unwrap();
        let ch = p.second_factor_required.as_mut().unwrap();
        let mut j: Value = serde_json::from_slice(&fixture("required", "json")).unwrap();
        ch.expires_at_rfc3339 = at(if name == "expired" { -1 } else { 4 });
        j["expires_at"] = json!(ch.expires_at_rfc3339);
        if name == "method" {
            ch.methods[0] = "future".into();
            j["methods"] = json!(ch.methods);
        }
        if name == "staff" {
            ch.purpose = pb::SessionPurpose::Staff as i32;
            j["purpose"] = json!("staff");
        }
        return fake_reply(binary, StatusCode::OK, j, p);
    }
    match name {
        "unauthorized" => return fake_err(binary, StatusCode::FORBIDDEN, "credential_rejected"),
        "invalid" => return fake_err(binary, StatusCode::UNPROCESSABLE_ENTITY, "invalid_code"),
        "closed" => return fake_err(binary, StatusCode::CONFLICT, "challenge_closed"),
        "limit" => return fake_err(binary, StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
        "outage" => {
            return fake_err(
                binary,
                StatusCode::SERVICE_UNAVAILABLE,
                "dependency_unavailable",
            );
        }
        "timeout" => {
            tokio::time::sleep(Duration::from_secs(1)).await;
            return StatusCode::NO_CONTENT.into_response();
        }
        "old" => return StatusCode::NOT_FOUND.into_response(),
        "bad" => {
            return (
                [(
                    header::CONTENT_TYPE,
                    if binary {
                        "application/protobuf"
                    } else {
                        "application/json"
                    },
                )],
                vec![0xff_u8],
            )
                .into_response();
        }
        "unknown" => {
            return fake_reply(
                binary,
                StatusCode::OK,
                json!({"outcome":"new"}),
                pb::FactorResponse {
                    outcome: "new".into(),
                    ..Default::default()
                },
            );
        }
        _ => {}
    }
    let base = match name {
        "suspended" | "missing" | "extra" | "wrong" | "expired_session" | "revoke_outage" => {
            "authenticated"
        }
        _ => name,
    };
    let mut j: Value = serde_json::from_slice(&fixture(base, "json")).unwrap();
    let mut p = pb::FactorResponse::decode(fixture(base, "pb").as_slice()).unwrap();
    if base == "authenticated" {
        if name == "authenticated" || name == "suspended" {
            if binary {
                assert!(bytes.as_ref() == fixture("request", "pb"))
            } else {
                assert!(
                    serde_json::from_slice::<Value>(&bytes).unwrap()
                        == serde_json::from_slice::<Value>(&fixture("request", "json")).unwrap()
                )
            }
        }
        let session = p.session.as_mut().unwrap();
        session.expires_at_rfc3339 = at(if name == "expired_session" { -1 } else { 60 });
        j["session"]["expires_at"] = json!(session.expires_at_rfc3339);
        p.authenticated_at_rfc3339 = Some(at(-2));
        j["authenticated_at"] = json!(p.authenticated_at_rfc3339);
        if name == "suspended" {
            p.subject.as_mut().unwrap().id = SUSPENDED.into();
            j["subject"]["id"] = json!(SUSPENDED);
        }
        if matches!(name, "missing" | "extra" | "wrong") {
            session.purpose = pb::SessionPurpose::Staff as i32;
            j["session"]["purpose"] = json!("staff");
            match name {
                "missing" => p.factors.truncate(1),
                "wrong" => p.factors[1] = "future".into(),
                _ => p.factors.push("email_code".into()),
            }
            j["factors"] = json!(p.factors);
        }
    }
    if matches!(name, "setup" | "challenge") {
        p.expires_at_rfc3339 = Some(at(4));
        j["expires_at"] = json!(p.expires_at_rfc3339);
        if name == "setup" {
            p.key = Some("A".repeat(32));
            j["key"] = json!(p.key);
        }
    }
    fake_reply(binary, StatusCode::OK, j, p)
}

#[tokio::test]
async fn first_factors_keep_the_current_session_and_never_expose_handles() {
    for codec in [RpcCodec::Protobuf, RpcCodec::Json] {
        let server = Socket::new(codec, false).await;
        let old = "__Host-vink_session=vink_s1_original";
        let email = "__Host-vink_session=vink_s1_original; __Host-vink_sign_in=email";
        let google = "__Host-vink_google=google~%2Fdesk; __Host-vink_google_confirm=confirm";
        let otp = r#"{"code":"123456"}"#;
        for (method, path, cookie, body) in [
            ("POST", "/api/v1/auth/login", old, Some(LOGIN)),
            ("POST", "/api/v1/auth/password/login", old, Some(LOGIN)),
            ("POST", "/api/v1/auth/sign-in/complete", email, Some(otp)),
            (
                "POST",
                "/api/v1/auth/google/link/complete",
                google,
                Some(otp),
            ),
            (
                "GET",
                "/api/v1/auth/google/callback?state=xyz&code=abc",
                google,
                None,
            ),
        ] {
            let (s, h, b) = call(
                &server.app,
                method,
                path,
                &[ORIGIN, ("cookie", cookie)],
                body,
            )
            .await;
            assert_eq!(h[header::CACHE_CONTROL], "no-store");
            if method == "GET" {
                assert_eq!(s, 303);
                assert_eq!(
                    h[header::LOCATION],
                    "/me?google=second_factor_required&next=%2Fdesk"
                );
            } else {
                assert_eq!(s, 202, "{path}");
                let j: Value = serde_json::from_str(&b).unwrap();
                assert_eq!(j["outcome"], "second_factor_required");
                assert_eq!(j["methods"], json!(["totp", "recovery_code"]));
                assert!(j["expires_at"].is_string());
            }
            assert!(!b.contains(HANDLE));
            let cookies = set_cookies(&h);
            assert!(
                cookies
                    .iter()
                    .any(|c| c.starts_with(&format!("{PENDING}={HANDLE};"))
                        && c.contains("Path=/; Secure; HttpOnly; SameSite=Strict;")
                        && !c.contains("Domain="))
            );
            assert!(
                !cookies
                    .iter()
                    .any(|c| c.starts_with("__Host-vink_session="))
            );
        }
        assert!(server.script.revoked.lock().unwrap().is_empty());
        for case in ["expired", "method", "staff"] {
            server.select(case);
            let (s, h, _) = call(
                &server.app,
                "POST",
                "/api/v1/auth/login",
                &[ORIGIN],
                Some(LOGIN),
            )
            .await;
            assert_eq!(s, 503);
            assert!(set_cookies(&h).is_empty());
        }
        server.select("invalid_password");
        let mut last = None;
        for name in ["enrolled", "ordinary", "unknown"] {
            let body = LOGIN.replace("fixture@", &format!("{name}@"));
            let answer = call(
                &server.app,
                "POST",
                "/api/v1/auth/login",
                &[ORIGIN],
                Some(&body),
            )
            .await;
            assert_eq!(answer.0, 401);
            if let Some(prev) = last {
                assert_eq!(answer, prev)
            }
            last = Some(answer);
        }
        server.select("staff");
        let (s, h, b) = call(
            &server.app,
            "POST",
            "/api/v1/staff/auth/login",
            &[STAFF],
            Some(LOGIN),
        )
        .await;
        assert_eq!(s, 202);
        assert!(b.contains("recovery_code") && !b.contains(HANDLE));
        assert!(set_cookies(&h)[0].contains("SameSite=Strict"));
    }
}

#[tokio::test]
async fn outcomes_fail_closed_and_only_terminal_decisions_clear_the_cookie() {
    let mut inventory = Vec::new();
    for entry in std::fs::read_dir(fixtures()).unwrap() {
        let file = entry.unwrap().file_name().into_string().unwrap();
        if file.starts_with("factor.") {
            inventory.push(file);
        }
    }
    let mut required: Vec<_> = CASES
        .iter()
        .flat_map(|name| ["pb", "json"].map(|ext| format!("factor.{name}.{ext}")))
        .collect();
    required.sort();
    inventory.sort();
    assert_eq!(inventory, required);
    for codec in [RpcCodec::Protobuf, RpcCodec::Json] {
        let server = Socket::new(codec, false).await;
        let cookie = format!(
            "{PENDING}={HANDLE}; __Host-vink_session=old; __Host-vink_sign_in=not-this-code"
        );
        for (case, status, error) in [
            ("invalid", 422, "code_rejected"),
            ("closed", 409, "challenge_closed"),
            ("used", 409, "already_used"),
            ("limit", 429, "rate_limited"),
            ("outage", 503, "dependency_unavailable"),
            ("bad", 503, "dependency_unavailable"),
            ("timeout", 503, "dependency_unavailable"),
            ("unknown", 503, "dependency_unavailable"),
            ("expired_session", 503, "dependency_unavailable"),
            ("suspended", 403, "suspended"),
            ("authenticated", 200, "needs_principal"),
        ] {
            server.select(case);
            let (s, h, b) = call(
                &server.app,
                "POST",
                COMPLETE,
                &[ORIGIN, ("cookie", &cookie)],
                Some(PROOF),
            )
            .await;
            assert_eq!(s, status, "{case}");
            assert!(b.contains(error), "{case}");
            let cookies = set_cookies(&h);
            assert_eq!(
                cookies
                    .iter()
                    .any(|v| v.starts_with("__Host-vink_session=")),
                status == 200
            );
            assert_eq!(
                cookies
                    .iter()
                    .any(|v| v.starts_with(PENDING) && v.contains("Max-Age=0")),
                matches!(case, "closed" | "suspended" | "authenticated")
            );
            assert!(
                !cookies
                    .iter()
                    .any(|v| v.starts_with("__Host-vink_sign_in="))
            );
        }
        let client = IdentityClient::with_timeout(
            server._owner.socket.clone(),
            server._owner.uid,
            Duration::from_millis(400),
        )
        .with_codec(codec);
        server.select("verify");
        assert!(matches!(
            client.verify("fixture").await,
            Ok(crate::identity::client::Verification::Authenticated { .. })
        ));
        server.select("wrong");
        assert!(client.verify("fixture").await.is_err());
        let staff_cookie = format!("__Host-vink_staff_sign_in=factor.{HANDLE}");
        for case in ["missing", "extra", "wrong"] {
            server.select(case);
            let (s, h, _) = call(
                &server.app,
                "POST",
                "/api/v1/staff/auth/sign-in/complete",
                &[STAFF, ("cookie", &staff_cookie)],
                Some(r#"{"code":"abcde-fghij"}"#),
            )
            .await;
            assert_eq!(s, 503);
            assert!(set_cookies(&h).is_empty());
        }
        {
            let revoked = server.script.revoked.lock().unwrap();
            assert_eq!(revoked.len(), 6);
            assert!(revoked[2] == "old" && revoked.iter().filter(|c| *c == "old").count() == 1);
        }
        server.select("revoke_outage");
        let (s, h, _) = call(
            &server.app,
            "POST",
            COMPLETE,
            &[ORIGIN, ("cookie", &cookie)],
            Some(PROOF),
        )
        .await;
        assert_eq!(s, 503);
        assert!(
            !set_cookies(&h)
                .iter()
                .any(|v| v.starts_with("__Host-vink_session="))
        );
        assert_eq!(server.script.revoked.lock().unwrap().len(), 7);
        server.select("response");
        let (s, h, _) = call(
            &server.app,
            "DELETE",
            &format!("{ROOT}/sign-in"),
            &[ORIGIN, ("cookie", &cookie)],
            None,
        )
        .await;
        assert_eq!(s, 204);
        assert!(set_cookies(&h)[0].contains("Max-Age=0"));
        let (s, h, _) = call(
            &server.app,
            "DELETE",
            "/api/v1/auth/session",
            &[ORIGIN, ("cookie", &cookie)],
            None,
        )
        .await;
        assert_eq!(s, 204);
        assert!(
            set_cookies(&h)
                .iter()
                .any(|v| v.starts_with(PENDING) && v.contains("Max-Age=0"))
        );
        // Connection lost before response; preserve the pending cookie exactly like a deadline.
        std::fs::remove_file(&server._owner.socket).unwrap();
        let (s, h, _) = call(
            &server.app,
            "POST",
            COMPLETE,
            &[ORIGIN, ("cookie", &cookie)],
            Some(PROOF),
        )
        .await;
        assert_eq!(s, 503);
        assert!(set_cookies(&h).is_empty());
    }
}

#[tokio::test]
async fn refused_factor_keeps_the_email_verification_cookie() {
    let cookies =
        format!("__Host-vink_session=vink_s1_private; __Host-vink_factor_verification={HANDLE}");
    let headers = [ORIGIN, ("cookie", cookies.as_str())];
    let path = format!("{ROOT}/disable");
    let body = r#"{"email_code":"123456","factor":{"method":"totp","code":"654321"}}"#;
    for codec in [RpcCodec::Json, RpcCodec::Protobuf] {
        let server = Socket::new(codec, true).await;
        for (case, status) in [("invalid", 422), ("used", 409), ("limit", 429)] {
            server.select(case);
            let (s, h, _) = call(&server.app, "POST", &path, &headers, Some(body)).await;
            assert_eq!(s, status, "{case}");
            assert!(set_cookies(&h).is_empty(), "{case}");
        }
        server.select("response");
        let (s, h, _) = call(&server.app, "POST", &path, &headers, Some(body)).await;
        assert_eq!(s, 204);
        assert!(set_cookies(&h).iter().any(|v| {
            v.starts_with("__Host-vink_factor_verification=") && v.contains("Max-Age=0")
        }));
    }
}

#[tokio::test]
async fn management_is_private_origin_bound_and_flag_only_gates_setup() {
    let cookie = ("cookie", "__Host-vink_session=vink_s1_private");
    let first = r#"{"password":"fixture"}"#;
    let both = r#"{"password":"fixture","factor":{"method":"totp","code":"123456"}}"#;
    for codec in [RpcCodec::Json, RpcCodec::Protobuf] {
        let server = Socket::new(codec, true).await;
        let off = Socket::new(codec, false).await;
        for (method, path, body, case, status) in [
            ("GET", "", None, "status", 200),
            (
                "POST",
                "/verification/challenges",
                Some("{}"),
                "challenge",
                202,
            ),
            ("POST", "/setup", Some(first), "setup", 200),
            (
                "POST",
                "/setup/confirm",
                Some(r#"{"code":"123456"}"#),
                "codes",
                200,
            ),
            ("DELETE", "/setup", None, "response", 204),
            ("POST", "/disable", Some(both), "response", 204),
            (
                "POST",
                "/recovery-codes/regenerate",
                Some(both),
                "codes",
                200,
            ),
        ] {
            let route = format!("{ROOT}{path}");
            server.select(case);
            off.select(case);
            let before = server.script.calls.lock().unwrap().len();
            for headers in [
                vec![ORIGIN, ("authorization", "Bearer member"), cookie],
                vec![ORIGIN, ("authorization", "Bearer vink_a1_bot")],
                vec![ORIGIN, ("cookie", "__Host-vink_session=vink_a1_bot")],
                vec![
                    ORIGIN,
                    ("cookie", "__Host-vink_staff_session=vink_t1_staff"),
                ],
                vec![STAFF, cookie],
                vec![("origin", "null"), cookie],
                vec![ORIGIN, ORIGIN, cookie],
                vec![ORIGIN, STAFF, cookie],
                vec![ORIGIN, cookie, cookie],
            ] {
                let (s, h, _) = call(&server.app, method, &route, &headers, body).await;
                assert!(s.is_client_error(), "{route} {s}");
                assert_eq!(h[header::CACHE_CONTROL], "no-store");
            }
            assert_eq!(server.script.calls.lock().unwrap().len(), before);
            // A browser omits `Origin` on a same-origin GET, never on a write.
            let (s, h, _) = call(&server.app, method, &route, &[cookie], body).await;
            assert_eq!(h[header::CACHE_CONTROL], "no-store");
            let read = method == "GET";
            assert_eq!(s, if read { 200 } else { 403 }, "{method} {route}");
            assert_eq!(
                server.script.calls.lock().unwrap().len(),
                before + usize::from(read)
            );
            let (s, h, b) = call(&server.app, method, &route, &[ORIGIN, cookie], body).await;
            assert_eq!(s, status, "{route}");
            assert_eq!(h[header::CACHE_CONTROL], "no-store");
            assert_eq!(b.contains("recovery_codes"), case == "codes");
            assert_eq!(b.contains("\"key\""), case == "setup");
            assert!(!b.contains(HANDLE));
            let (s, _, _) = call(&off.app, method, &route, &[ORIGIN, cookie], body).await;
            assert_eq!(
                s,
                if method == "POST" && path.starts_with("/setup") {
                    404
                } else {
                    status
                }
            );
        }
        server.select("unauthorized");
        let (s, h, _) = call(
            &server.app,
            "GET",
            ROOT,
            &[ORIGIN, ("cookie", "__Host-vink_session=vink_t1_staff")],
            None,
        )
        .await;
        assert_eq!(s, 401);
        assert!(set_cookies(&h).is_empty());
        server.select("old");
        let (s, _, _) = call(&server.app, "GET", ROOT, &[ORIGIN, cookie], None).await;
        assert_eq!(s, 404);
    }
}

#[tokio::test]
async fn recovery_routes_refuse_untrusted_or_unavailable_proofs() {
    use crate::identity::client::factor_recovery::{Answer, Proofs};
    let cookies = format!(
        "{PENDING}={HANDLE}; __Host-vink_factor_recovery={HANDLE}; __Host-vink_session=vink_s1_private"
    );
    let cookie = ("cookie", cookies.as_str());
    for codec in [RpcCodec::Json, RpcCodec::Protobuf] {
        let server = Socket::new(codec, true).await;
        let client = IdentityClient::with_timeout(
            server._owner.socket.clone(),
            server._owner.uid,
            Duration::from_millis(400),
        )
        .with_codec(codec);
        for (op, name) in [
            ("challenge", "issued"),
            ("inspect", "subject"),
            ("request", "active"),
            ("status", "active"),
            ("status", "absent"),
            ("complete", "completed"),
            ("cancel", "cancelled"),
            ("invalidate", "cancelled"),
        ] {
            server.select(name);
            let result = client
                .factor_recovery(
                    op,
                    Proofs {
                        pending: Some(HANDLE),
                        ..Default::default()
                    },
                )
                .await;
            assert!(matches!(
                (op, result),
                ("challenge", Ok(Answer::Challenge(_)))
                    | ("inspect", Ok(Answer::Subject(_)))
                    | ("request" | "status", Ok(Answer::Active(..)))
                    | ("status", Ok(Answer::Absent))
                    | ("complete", Ok(Answer::Completed))
                    | ("cancel" | "invalidate", Ok(Answer::Cancelled))
            ));
            for failure in ["expired", "stale_code", "unknown", "timeout"] {
                server.select(failure);
                assert!(client.factor_recovery(op, Proofs::default()).await.is_err());
            }
        }
        for (suffix, method, body) in [
            ("/challenges", "POST", None),
            ("/requests", "POST", Some(r#"{"code":"123456"}"#)),
            ("", "GET", None),
            ("/complete", "POST", Some(r#"{"code":"123456"}"#)),
            ("/cancel", "POST", Some("{}")),
        ] {
            let path = format!("{ROOT}/recovery{suffix}");
            let before = server.script.calls.lock().unwrap().len();
            for h in [
                vec![STAFF, cookie],
                vec![ORIGIN, ORIGIN, cookie],
                vec![ORIGIN, cookie, ("authorization", "Bearer invalid")],
                vec![ORIGIN],
            ] {
                let (s, h, _) = call(&server.app, method, &path, &h, body).await;
                assert!(s.is_client_error(), "{path} {s}");
                assert_eq!(h[header::CACHE_CONTROL], "no-store");
            }
            assert_eq!(server.script.calls.lock().unwrap().len(), before);
            // A browser omits `Origin` on a same-origin GET, never on a write.
            server.select("active");
            let (s, _, _) = call(&server.app, method, &path, &[cookie], body).await;
            let read = method == "GET";
            assert_eq!(s, if read { 200 } else { 403 }, "{method} {path}");
            let rpc: &[&str] = if read {
                &["/identity/v1/second-factor/recovery", "status"]
            } else {
                &[]
            };
            assert_eq!(&server.script.calls.lock().unwrap()[before..], rpc);
            for (name, status) in [
                ("invalid", 422),
                ("closed", 409),
                ("limit", 429),
                ("unknown", 503),
                ("expired", 503),
                ("timeout", 503),
            ] {
                server.select(name);
                let (s, h, b) = call(&server.app, method, &path, &[ORIGIN, cookie], body).await;
                assert_eq!(s, status, "{name} {path}");
                assert_eq!(h[header::CACHE_CONTROL], "no-store");
                assert!(set_cookies(&h).is_empty() && !b.contains(HANDLE));
            }
            if suffix == "/cancel" || suffix.is_empty() {
                server.select(if suffix.is_empty() {
                    "active"
                } else {
                    "cancelled"
                });
                let (s, h, _) = call(&server.app, method, &path, &[ORIGIN, cookie], body).await;
                assert!(s.is_success());
                assert!(set_cookies(&h).is_empty());
            } else {
                // An unavailable App database after successful inspection must
                // never reach the mutation RPC. Live tests cover admission.
                server.select("subject");
                let (s, _, _) = call(&server.app, method, &path, &[ORIGIN, cookie], body).await;
                assert_eq!(s, 503);
                assert_eq!(
                    server.script.calls.lock().unwrap().last().unwrap(),
                    "inspect"
                );
            }
        }
    }
}
