//! ACC-03 Google sign-in on the real `vink-identity` binary (#1242): configuration errors, routes
//! closed by default, and an enabled authority whose only way out is a CONNECT proxy that refuses
//! every tunnel. The default binary's Google endpoints are fixed and it refuses a fixture issuer;
//! successful exchanges are covered by the crate's fixture-issuer test and, with both binaries, by
//! `email_code/google_sign_in.rs`. Nothing reaches Google.

use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Run, expect, request, sql};

pub(super) const CLIENT_SECRET: &str = "vink-verify-google-secret-marker-51c8";
pub(super) const CODE: &str = "vink-verify-google-code-marker-b02d";
const CLIENT_ID: &str = "vink-verify.apps.googleusercontent.com";
pub(super) const REDIRECT_URI: &str = "https://vink.test/api/v1/auth/google/callback";

/// Accepts connections, records each request line and refuses the tunnel.
pub(super) fn refusing_proxy() -> Result<(String, mpsc::Receiver<String>), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    let (seen, requests) = mpsc::channel();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut line = String::new();
            let _ = BufReader::new(&stream).read_line(&mut line);
            let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
            if seen.send(line.trim_end().to_owned()).is_err() {
                return;
            }
        }
    });
    Ok((format!("http://{address}"), requests))
}

impl Run<'_> {
    fn google(&self, path: &str, body: &Value) -> Result<(u16, String), String> {
        let path = format!("/identity/v1/google/{path}");
        request(
            &self.socket,
            "POST",
            &path,
            &[],
            body.to_string().as_bytes(),
        )
    }

    /// Starts a sign-in and returns its handle and the `state` Google would echo.
    fn google_attempt(&self) -> Result<(String, String), String> {
        let (status, body) = self.google("start", &json!({}))?;
        let answer: Value =
            serde_json::from_str(&body).map_err(|e| format!("google start {status}: {e}"))?;
        let text = |key: &str| answer[key].as_str().unwrap_or_default().to_owned();
        let url = text("authorize_url");
        let state = url
            .strip_prefix("https://accounts.google.com/o/oauth2/v2/auth?")
            .and_then(|query| {
                query
                    .split('&')
                    .find_map(|pair| pair.strip_prefix("state="))
            })
            .unwrap_or_default()
            .to_owned();
        if status != 200
            || state.is_empty()
            || !url.contains("code_challenge_method=S256")
            || !url.contains(
                "redirect_uri=https%3A%2F%2Fvink.test%2Fapi%2Fv1%2Fauth%2Fgoogle%2Fcallback",
            )
        {
            return Err(format!(
                "google start: {status} without a usable authorize URL"
            ));
        }
        Ok((text("handle"), state))
    }

    pub(super) fn google_sign_in(&self) -> Result<(), String> {
        let uid = self.uid()?;
        let s = self.scratch;
        let private = |name: &str, mode: u32| {
            let path = self.dir.join(name);
            std::fs::write(&path, CLIENT_SECRET)
                .and_then(|()| {
                    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))
                })
                .map(|()| path.display().to_string())
                .map_err(|e| e.to_string())
        };
        let secret = private("google-secret", 0o600)?;
        let exposed = private("google-secret-exposed", 0o644)?;
        let outbox = self.dir.join("google-outbox");
        let _ = std::fs::remove_dir_all(&outbox);
        std::fs::create_dir_all(&outbox)
            .and_then(|()| {
                std::fs::set_permissions(&outbox, std::fs::Permissions::from_mode(0o700))
            })
            .map_err(|e| e.to_string())?;
        let outbox = outbox.display().to_string();
        let socket = self.socket.display().to_string();
        let uid_text = uid.to_string();

        let id = ("VINK_IDENTITY_GOOGLE_CLIENT_ID", CLIENT_ID);
        let file = ("VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE", secret.as_str());
        let redirect = ("VINK_IDENTITY_GOOGLE_REDIRECT_URI", REDIRECT_URI);
        let offline = ("VINK_IDENTITY_GOOGLE_PROXY", "http://127.0.0.1:9");
        for (label, authority, google, needle) in [
            (
                "google-direct",
                "native",
                vec![id, file, redirect],
                "VINK_IDENTITY_GOOGLE_PROXY: required",
            ),
            (
                "google-partial",
                "native",
                vec![id],
                "VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE: missing",
            ),
            (
                "google-inline-secret",
                "native",
                vec![
                    id,
                    file,
                    redirect,
                    ("VINK_IDENTITY_GOOGLE_CLIENT_SECRET", CLIENT_SECRET),
                ],
                "VINK_IDENTITY_GOOGLE_CLIENT_SECRET: not accepted",
            ),
            (
                "google-without-native",
                "email-code",
                vec![id, file, redirect],
                "only valid with VINK_IDENTITY_AUTHORITY=native",
            ),
            (
                "google-exposed-secret",
                "native",
                vec![
                    id,
                    ("VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE", exposed.as_str()),
                    redirect,
                    offline,
                ],
                "chmod 600",
            ),
            (
                "google-plain-http",
                "native",
                vec![
                    id,
                    file,
                    (
                        "VINK_IDENTITY_GOOGLE_REDIRECT_URI",
                        "http://vink.test/api/v1/auth/google/callback",
                    ),
                ],
                "redirect URI must use https://",
            ),
            (
                "google-fixture-in-default-build",
                "native",
                vec![
                    id,
                    file,
                    redirect,
                    (
                        "VINK_IDENTITY_GOOGLE_FIXTURE_TOKEN_URL",
                        "http://127.0.0.1:9/token",
                    ),
                    (
                        "VINK_IDENTITY_GOOGLE_FIXTURE_JWKS_URL",
                        "http://127.0.0.1:9/jwks",
                    ),
                ],
                "VINK_IDENTITY_GOOGLE_FIXTURE_*: not available in default builds",
            ),
        ] {
            let mut env = vec![
                ("VINK_IDENTITY_DATABASE_URL", s.identity_runtime.as_str()),
                ("VINK_IDENTITY_SOCKET", &socket),
                ("VINK_IDENTITY_CALLER_UID", &uid_text),
                ("VINK_IDENTITY_AUTHORITY", authority),
                ("VINK_IDENTITY_LOCAL_OUTBOX", &outbox),
            ];
            env.extend(google);
            self.exit_2(label, &["serve"], &env, needle)?;
        }

        let capability = |state: &str| {
            expect(
                &format!("google capability {state}"),
                request(&self.socket, "GET", "/identity/v1/capabilities", &[], b""),
                200,
                &format!(r#""google":"{state}""#),
            )
        };
        let callback = json!({ "handle": "h", "state": "s", "code": CODE });
        let native = [
            ("VINK_IDENTITY_AUTHORITY", OsStr::new("native")),
            ("VINK_IDENTITY_LOCAL_OUTBOX", OsStr::new(&outbox)),
        ];
        let server = self.start_with("google-off", &s.identity_runtime, Some(uid), &native)?;
        let checked = (|| {
            capability("not_configured")?;
            for (path, body) in [
                ("start", json!({})),
                ("complete", callback.clone()),
                (
                    "link/complete",
                    json!({ "handle": "h", "challenge": "c", "code": "123456" }),
                ),
            ] {
                expect(
                    &format!("google off {path}"),
                    self.google(path, &body),
                    501,
                    "authority_not_configured",
                )?;
            }
            expect(
                "google off cancel",
                self.google("cancel", &json!({ "handle": "h" })),
                200,
                r#""cancelled":true"#,
            )
        })();
        self.stop(server)?;
        checked?;

        let (proxy, requests) = refusing_proxy()?;
        let key = private("resend-key", 0o600)?;
        std::fs::write(&key, "re_local_only").map_err(|e| e.to_string())?;
        let deployment = [
            ("VINK_IDENTITY_AUTHORITY", "native"),
            ("VINK_IDENTITY_MAIL_TRANSPORT", "resend-api"),
            ("VINK_IDENTITY_RESEND_FROM", "no-reply@vink.test"),
            ("VINK_IDENTITY_RESEND_API_KEY_FILE", key.as_str()),
            ("VINK_IDENTITY_RESEND_PROXY", offline.1),
            ("VINK_IDENTITY_GOOGLE_PROXY", proxy.as_str()),
            ("VINK_IDENTITY_GOOGLE_REALM", "test"),
            id,
            file,
            redirect,
        ];
        let mut env = deployment.to_vec();
        env.extend([
            ("VINK_IDENTITY_DATABASE_URL", s.identity_runtime.as_str()),
            ("VINK_IDENTITY_SOCKET", &socket),
            ("VINK_IDENTITY_CALLER_UID", &uid_text),
        ]);
        std::fs::remove_file(&secret).map_err(|e| e.to_string())?;
        self.exit_2(
            "google-missing-mount",
            &["serve"],
            &env,
            "secret file is not readable",
        )?;
        let document = |realm: &str| {
            let doc = json!({"realm":realm, "client_id":CLIENT_ID, "redirect_uri":REDIRECT_URI, "client_secret":CLIENT_SECRET});
            std::fs::write(&secret, doc.to_string())
                .and_then(|()| {
                    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600))
                })
                .map_err(|e| e.to_string())
        };
        document("prod")?;
        self.exit_2(
            "google-cross-realm",
            &["serve"],
            &env,
            "does not match deployment",
        )?;
        document("test")?;
        let enabled = deployment.map(|(key, value)| (key, OsStr::new(value)));
        let server = self.start_with("google-on", &s.identity_runtime, Some(uid), &enabled)?;
        let checked = (|| {
            capability("available")?;
            expect(
                "ready without Google",
                request(&self.socket, "GET", "/health/ready", &[], b""),
                200,
                "ready",
            )?;
            let (handle, state) = self.google_attempt()?;
            let denied = json!({ "handle": handle, "state": state, "error": "access_denied" });
            for reason in ["cancelled", "closed"] {
                expect(
                    &format!("google access_denied is {reason}"),
                    self.google("complete", &denied),
                    200,
                    &format!(r#""reason":"{reason}""#),
                )?;
            }
            if let Ok(line) = requests.try_recv() {
                return Err(format!("Google was contacted without a code: {line}"));
            }

            let (handle, state) = self.google_attempt()?;
            let callback = json!({ "handle": handle, "state": state, "code": CODE });
            let started = Instant::now();
            expect(
                "google exchange behind a refusing proxy",
                self.google("complete", &callback),
                503,
                "dependency_unavailable",
            )?;
            if started.elapsed() > Duration::from_millis(4500) {
                return Err(format!("google answered after {:?}", started.elapsed()));
            }
            let line = requests
                .recv_timeout(Duration::from_secs(1))
                .map_err(|_| "the exchange did not use the configured proxy")?;
            if line != "CONNECT oauth2.googleapis.com:443 HTTP/1.1" {
                return Err(format!("unexpected Google egress: {line}"));
            }
            expect(
                "google code is never replayed",
                self.google("complete", &callback),
                200,
                r#""reason":"closed""#,
            )?;
            if let Ok(line) = requests.try_recv() {
                return Err(format!("a consumed attempt contacted Google again: {line}"));
            }
            let kept = sql(
                &s.admin_identity,
                "SELECT count(*) FROM external_sign_ins
                  WHERE consumed_at IS NOT NULL AND (nonce IS NOT NULL OR pkce_verifier IS NOT NULL)",
            )?;
            if kept != 0 {
                return Err(format!("{kept} consumed sign-in(s) kept their secrets"));
            }

            let (handle, state) = self.google_attempt()?;
            for _ in 0..2 {
                expect(
                    "google cancel is idempotent",
                    self.google("cancel", &json!({ "handle": handle })),
                    200,
                    r#""cancelled":true"#,
                )?;
            }
            expect(
                "google callback after cancel",
                self.google(
                    "complete",
                    &json!({ "handle": handle, "state": state, "code": CODE }),
                ),
                200,
                r#""reason":"closed""#,
            )?;
            expect(
                "password sign-in while Google is unreachable",
                request(
                    &self.socket,
                    "POST",
                    "/identity/v1/password/sign-in",
                    &[],
                    br#"{"username":"khong_co_ai","password":"mat-khau-thu-nghiem"}"#,
                ),
                200,
                "invalid_credentials",
            )
        })();
        self.stop(server)?;
        checked?;
        // Later steps count every sign-in on this scratch database.
        sql(&s.admin_identity, "DELETE FROM external_sign_ins")?;
        println!(
            "==> google sign-in: closed by default, exact configuration, egress only through the proxy to oauth2.googleapis.com, no replay, cancel always open"
        );
        Ok(())
    }
}
