//! ACC-03 Google sign-in through the real `vink-app serve-api` and the real `vink-identity` built
//! with `google-fixture`, against the fixture issuer of #1242 in its own process (#1243). This
//! client keeps a cookie jar exactly as the App sets it, so tabs, stale callbacks and logout are
//! replayed over TCP, the Unix socket and both databases. Nothing reaches Google and no browser
//! runs here: the order in which a real browser applies two `Set-Cookie` answers is not covered.

mod integration;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use prost::Message;
use serde_json::{Value, json};

use super::super::google::{CODE, REDIRECT_URI, refusing_proxy};
use super::{Client, Flow, OsStr, PermissionsExt, Reply, Run, exchange, operator, send, sql};
use crate::lifecycle::{self, Guard};

const GOOGLE: &str = "__Host-vink_google";
const CONFIRM: &str = "__Host-vink_google_confirm";
const SESSION: &str = "__Host-vink_session";
const START: &str = "/api/v1/auth/google/start";
const LINK: &str = "/api/v1/auth/google/link/complete";
const CANCEL: &str = "/api/v1/auth/google";
const PASSWORD_OWNER: &str = "mat.khau.google@vi-du.vn";
const AUTHOR: &str = "tac.gia.google@gmail.com";
const PASSWORD: &str = "google-live-fixture-password";
/// `next` as the App puts it in `Location`.
const NEXT: &str = "&next=%2Fdesk%3Ftab%3Ddrafts";

#[derive(Clone, PartialEq, Message)]
struct Started {
    #[prost(string, tag = "1")]
    authorize_url: String,
}

/// The cookies one browser holds; its tabs share them.
#[derive(Clone, Default)]
struct Jar(BTreeMap<String, String>);

impl Jar {
    fn keep(&mut self, reply: &Reply) {
        for (name, value) in &reply.cookies {
            if value.is_empty() {
                self.0.remove(name);
            } else {
                self.0.insert(name.clone(), value.clone());
            }
        }
    }

    fn header(&self) -> String {
        let pairs: Vec<_> = self.0.iter().map(|(k, v)| format!("{k}={v}")).collect();
        pairs.join("; ")
    }

    fn get(&self, name: &str) -> Result<&str, String> {
        self.0
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("the browser has no {name}"))
    }

    fn without(&self, name: &str) -> Self {
        let mut jar = self.clone();
        jar.0.remove(name);
        jar
    }

    fn with(&self, name: &str, value: &str) -> Self {
        let mut jar = self.clone();
        jar.0.insert(name.into(), value.into());
        jar
    }
}

struct Issuer {
    port: u16,
    client_id: String,
    redirect_uri: String,
    client_secret: String,
}

impl Issuer {
    fn control(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
        let body = body.map(Value::to_string);
        let reply = exchange(self.port, method, path, &[], body.as_deref())?;
        if reply.status != 200 {
            return Err(format!("fixture issuer {path}: {}", reply.status));
        }
        Ok(reply.json())
    }

    fn token_hits(&self) -> Result<u64, String> {
        self.control("GET", "/token-hits", None)?["token_hits"]
            .as_u64()
            .ok_or_else(|| "fixture issuer has no counter".into())
    }
}

/// What the browser carries to Google and back.
struct Attempt {
    state: String,
    nonce: String,
    code_challenge: String,
}

impl Attempt {
    fn parse(authorize_url: &str) -> Result<Self, String> {
        let query = authorize_url
            .strip_prefix("https://accounts.google.com/o/oauth2/v2/auth?")
            .ok_or("the App returned another authorize endpoint")?;
        let value = |key: &str| {
            query
                .split('&')
                .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
                .map(str::to_owned)
                .ok_or_else(|| format!("authorize URL has no {key}"))
        };
        Ok(Self {
            state: value("state")?,
            nonce: value("nonce")?,
            code_challenge: value("code_challenge")?,
        })
    }

    fn callback(&self, answer: &str) -> String {
        format!(
            "/api/v1/auth/google/callback?state={}&{answer}&scope=openid+email",
            self.state
        )
    }
}

fn gmail(email: &str) -> Value {
    json!({ "email": email, "email_verified": true })
}

fn header<'a>(reply: &'a Reply, wanted: &str) -> Option<&'a str> {
    reply.head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case(wanted).then(|| value.trim())
    })
}

fn private(reply: &Reply, what: &str) -> Result<(), String> {
    for (name, value) in [
        ("cache-control", "no-store"),
        ("referrer-policy", "no-referrer"),
    ] {
        if header(reply, name) != Some(value) {
            return Err(format!("{what}: missing or unexpected {name}"));
        }
    }
    Ok(())
}

/// A callback answers one redirect to `/me` and nothing else.
fn landed(reply: &Reply, what: &str, expected: &str) -> Result<(), String> {
    private(reply, what)?;
    let location = header(reply, "location").unwrap_or_default();
    if reply.status != 303 || location != format!("/me?google={expected}") || !reply.body.is_empty()
    {
        return Err(format!(
            "{what}: expected 303 google={expected}, got {} (Location and body omitted)",
            reply.status
        ));
    }
    Ok(())
}

fn no_cookies(reply: &Reply, what: &str) -> Result<(), String> {
    if reply.cookies.is_empty() {
        Ok(())
    } else {
        let names: Vec<_> = reply.cookies.iter().map(|(name, _)| name).collect();
        Err(format!("{what}: unexpected cookies {names:?}"))
    }
}

fn check(holds: bool, what: &str) -> Result<(), String> {
    if holds { Ok(()) } else { Err(what.into()) }
}

/// Top-level navigation from Google: no `Origin`, a browser's `Accept`.
fn navigate(port: u16, client: &str, jar: &Jar, method: &str, path: &str) -> Result<Reply, String> {
    let cookie = jar.header();
    let mut headers = vec![
        ("Accept", "text/html,application/xhtml+xml;q=0.9"),
        ("Sec-Fetch-Site", "cross-site"),
        ("X-Forwarded-For", client),
    ];
    if !cookie.is_empty() {
        headers.push(("Cookie", &cookie));
    }
    exchange(port, method, path, &headers, None)
}

impl Run<'_> {
    pub(in crate::identity) fn google_end_to_end(&self) -> Result<(), String> {
        let s = self.scratch;
        let uid = self.uid()?;
        let outbox = self.dir.join("google-live-outbox");
        std::fs::create_dir(&outbox).map_err(|e| e.to_string())?;
        std::fs::set_permissions(&outbox, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
        let (issuer_process, issuer) = self.start_issuer()?;
        let secret = self.dir.join("google-live-secret");
        std::fs::write(&secret, &issuer.client_secret)
            .and_then(|()| {
                std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600))
            })
            .map_err(|e| e.to_string())?;
        let token_url = format!("http://127.0.0.1:{}/token", issuer.port);
        let jwks_url = format!("http://127.0.0.1:{}/jwks", issuer.port);
        let native = [
            ("VINK_IDENTITY_AUTHORITY", OsStr::new("native")),
            ("VINK_IDENTITY_LOCAL_OUTBOX", outbox.as_os_str()),
        ];
        let google = [
            (
                "VINK_IDENTITY_GOOGLE_CLIENT_ID",
                OsStr::new(&issuer.client_id),
            ),
            (
                "VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE",
                secret.as_os_str(),
            ),
            (
                "VINK_IDENTITY_GOOGLE_REDIRECT_URI",
                OsStr::new(&issuer.redirect_uri),
            ),
            (
                "VINK_IDENTITY_GOOGLE_FIXTURE_TOKEN_URL",
                OsStr::new(&token_url),
            ),
            (
                "VINK_IDENTITY_GOOGLE_FIXTURE_JWKS_URL",
                OsStr::new(&jwks_url),
            ),
        ];
        self.fixture_refusals(&native, &google)?;

        let mut enabled = native.to_vec();
        enabled.extend(google);
        let identity = self.start_with(
            "google-live-identity",
            &s.identity_runtime,
            Some(uid),
            &enabled,
        )?;
        let open = [
            ("VINK_AUTH_SIGN_IN", "enabled"),
            ("VINK_TRUSTED_PROXIES", "127.0.0.1"),
        ];
        let flow = |port: u16| Flow {
            run: self,
            port,
            origin: format!("http://127.0.0.1:{port}"),
            outbox: &outbox,
            client: "198.51.100.120".into(),
            secrets: vec![issuer.client_secret.clone(), PASSWORD.into(), AUTHOR.into()],
        };
        // Identity offers Google, the App has not been told to.
        let (app, port) =
            self.start_app_with("google-live-app-closed", &s.app_runtime, uid, &open)?;
        let checked = flow(port).check_google_closed();
        self.stop(app)?;
        checked?;

        let mut with_google = open.to_vec();
        with_google.push(("VINK_AUTH_GOOGLE", "enabled"));
        let (app, port) =
            self.start_app_with("google-live-app", &s.app_runtime, uid, &with_google)?;
        let mut flow = flow(port);
        let checked = flow.check_google(&issuer);
        self.stop(identity)?;
        let checked = checked.and_then(|(pending, callback, delivered)| {
            // Restart with the normal fixed endpoints, no issuer override and a refusing proxy.
            let (proxy, requests) = refusing_proxy()?;
            let mut blocked = native.to_vec();
            blocked.extend([
                google[0],
                google[1],
                (
                    "VINK_IDENTITY_GOOGLE_REDIRECT_URI",
                    OsStr::new(REDIRECT_URI),
                ),
                ("VINK_IDENTITY_GOOGLE_PROXY", OsStr::new(&proxy)),
            ]);
            let identity =
                self.start_with("google-blocked", &s.identity_runtime, Some(uid), &blocked)?;
            let checked = flow.check_google_outage();
            self.stop(identity)?;
            checked?;
            check(
                requests.try_iter().collect::<Vec<_>>()
                    == ["CONNECT oauth2.googleapis.com:443 HTTP/1.1"],
                "expected exactly one denied Google tunnel",
            )?;
            // Rollback order of the spec: Identity's flag goes first, the App still runs.
            let identity = self.start_with(
                "google-live-identity-off",
                &s.identity_runtime,
                Some(uid),
                &native,
            )?;
            let checked = flow.check_google_off(&pending, &callback, &delivered);
            self.stop(identity)?;
            checked?;
            flow.check_identity_down(&pending, &callback)
        });
        self.stop(app)?;
        drop(issuer_process);
        checked?;
        for name in [
            "google-live-identity",
            "google-live-identity-off",
            "google-blocked",
            "google-live-app-closed",
            "google-live-app",
        ] {
            let log = std::fs::read_to_string(self.log(name)).map_err(|e| e.to_string())?;
            if flow.secrets.iter().any(|secret| log.contains(secret)) {
                return Err(format!(
                    "{name}.log contains a Google sign-in secret or identifier"
                ));
            }
        }
        // Later scenarios count sign-ins on this scratch database.
        sql(&s.admin_identity, "DELETE FROM external_sign_ins")?;
        println!(
            "==> google sign-in, two real binaries: gate, five rules, both codes, tabs, logout, suspension, rollback and logs"
        );
        Ok(())
    }

    fn start_issuer(&self) -> Result<(Guard, Issuer), String> {
        let binary = lifecycle::binary(self.scratch.root, "examples/google-fixture-issuer");
        let log = std::fs::File::create(self.log("google-issuer")).map_err(|e| e.to_string())?;
        let mut child = Command::new(binary)
            .env_clear()
            .stdout(Stdio::piped())
            .stderr(log)
            .spawn()
            .map_err(|e| format!("spawn google-fixture-issuer: {e}"))?;
        let stdout = child.stdout.take().ok_or("fixture issuer has no stdout")?;
        let guard = Guard(Some(child));
        let mut line = String::new();
        BufReader::new(stdout)
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        let ready: Value =
            serde_json::from_str(&line).map_err(|e| format!("fixture issuer: {e}"))?;
        let text = |key: &str| ready[key].as_str().unwrap_or_default().to_owned();
        let port = ready["port"]
            .as_u64()
            .and_then(|port| port.try_into().ok())
            .ok_or("fixture issuer announced no port")?;
        Ok((
            guard,
            Issuer {
                port,
                client_id: text("client_id"),
                redirect_uri: text("redirect_uri"),
                client_secret: text("client_secret"),
            },
        ))
    }

    /// Even the fixture build only talks to a complete loopback pair, without a proxy or real mail.
    fn fixture_refusals(
        &self,
        native: &[(&str, &OsStr)],
        google: &[(&str, &OsStr)],
    ) -> Result<(), String> {
        let socket = self.socket.display().to_string();
        let uid = self.uid()?.to_string();
        let token = "VINK_IDENTITY_GOOGLE_FIXTURE_TOKEN_URL";
        let jwks = "VINK_IDENTITY_GOOGLE_FIXTURE_JWKS_URL";
        for (label, change, needle) in [
            (
                "google-fixture-half",
                vec![(jwks, "")],
                "VINK_IDENTITY_GOOGLE_FIXTURE_JWKS_URL: missing",
            ),
            (
                "google-fixture-remote",
                vec![(token, "http://issuer.example/token")],
                "on loopback",
            ),
            (
                "google-fixture-proxy",
                vec![("VINK_IDENTITY_GOOGLE_PROXY", "http://127.0.0.1:9")],
                "VINK_IDENTITY_GOOGLE_PROXY: not used",
            ),
            (
                "google-fixture-real-mail",
                vec![
                    ("VINK_IDENTITY_MAIL_TRANSPORT", "resend-api"),
                    ("VINK_IDENTITY_LOCAL_OUTBOX", ""),
                    ("VINK_IDENTITY_RESEND_API_KEY_FILE", "/nonexistent"),
                    ("VINK_IDENTITY_RESEND_FROM", "no-reply@vink.test"),
                ],
                "with local-outbox",
            ),
        ] {
            let mut env: BTreeMap<&str, String> = native
                .iter()
                .chain(google)
                .map(|(key, value)| (*key, value.to_string_lossy().into_owned()))
                .collect();
            env.insert(
                "VINK_IDENTITY_DATABASE_URL",
                self.scratch.identity_runtime.clone(),
            );
            env.insert("VINK_IDENTITY_SOCKET", socket.clone());
            env.insert("VINK_IDENTITY_CALLER_UID", uid.clone());
            for (key, value) in change {
                env.insert(key, value.to_owned());
            }
            let env: Vec<_> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
            self.exit_2(label, &["serve"], &env, needle)?;
        }
        Ok(())
    }
}

impl Flow<'_> {
    fn browse(
        &self,
        jar: &mut Jar,
        method: &str,
        path: &str,
        body: Option<&str>,
    ) -> Result<Reply, String> {
        let cookie = jar.header();
        let cookie = (!cookie.is_empty()).then_some(cookie.as_str());
        let reply = self.call(method, path, cookie, body)?;
        jar.keep(&reply);
        Ok(reply)
    }

    fn arrive(&self, jar: &mut Jar, path: &str) -> Result<Reply, String> {
        let reply = navigate(self.port, &self.client, jar, "GET", path)?;
        jar.keep(&reply);
        Ok(reply)
    }

    /// `state` of the session this jar presents.
    fn state_of(&self, jar: &Jar) -> Result<Value, String> {
        let reply = self.browse(&mut jar.clone(), "GET", "/api/v1/auth/session", None)?;
        reply.expect("session", 200, "state")?;
        Ok(reply.json())
    }

    fn start(&mut self, jar: &mut Jar) -> Result<Attempt, String> {
        self.next_client();
        let reply = self.browse(jar, "POST", START, Some(r#"{"next":"/desk?tab=drafts"}"#))?;
        reply.expect("google start", 200, "authorize_url")?;
        private(&reply, "google start")?;
        let set = reply
            .head
            .lines()
            .find(|line| line.contains(&format!("{GOOGLE}=")))
            .ok_or("google start set no cookie")?;
        for attribute in ["Path=/;", "Secure;", "HttpOnly;", "SameSite=Lax;"] {
            check(
                set.contains(attribute),
                &format!("{GOOGLE} lacks {attribute}"),
            )?;
        }
        let cookie = jar.get(GOOGLE)?.to_owned();
        let handle = cookie.split('~').next().unwrap_or_default().to_owned();
        check(
            !reply.body.contains(&handle),
            "the Google handle reached the body",
        )?;
        self.secrets.push(handle);
        let url = reply.json()["authorize_url"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        self.attempt(&url)
    }

    fn attempt(&mut self, authorize_url: &str) -> Result<Attempt, String> {
        let attempt = Attempt::parse(authorize_url)?;
        self.secrets
            .extend([attempt.state.clone(), attempt.nonce.clone()]);
        Ok(attempt)
    }

    /// The person picks an account at Google; returns the callback the browser is sent to.
    fn approve(
        &mut self,
        issuer: &Issuer,
        attempt: &Attempt,
        sub: &str,
        facts: Value,
    ) -> Result<String, String> {
        let answer = issuer.control(
            "POST",
            "/approve",
            Some(&json!({
                "code_challenge": attempt.code_challenge, "nonce": attempt.nonce,
                "sub": sub, "facts": facts,
            })),
        )?;
        let code = answer["code"].as_str().ok_or("fixture issuer: no code")?;
        self.secrets.extend([code.to_owned(), sub.to_owned()]);
        Ok(attempt.callback(&format!("code={code}")))
    }

    /// Track IDs from Identity itself, independently of the names or format of log fields.
    /// Use accounts that only sign in via Google, once for T2 and once for T3.
    fn track_google_session(&mut self, jar: &Jar) -> Result<String, String> {
        let credential = jar.get(SESSION)?;
        let (status, body) = self.identity_rpc(
            "/identity/v1/verify-credential",
            &json!({"credential": credential}).to_string(),
        )?;
        let facts: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
        let (200, Some(subject), Some(session)) = (
            status,
            facts["subject"]["id"].as_str(),
            facts["session"]["id"].as_str(),
        ) else {
            return Err("expected a verified Google session".into());
        };
        self.secrets.extend([
            credential.to_owned(),
            subject.to_owned(),
            session.to_owned(),
        ]);
        Ok(subject.to_owned())
    }

    /// Start, approve and return: the callback's reply, with the jar as the browser keeps it.
    fn google(
        &mut self,
        issuer: &Issuer,
        jar: &mut Jar,
        sub: &str,
        facts: Value,
    ) -> Result<Reply, String> {
        let attempt = self.start(jar)?;
        let path = self.approve(issuer, &attempt, sub, facts)?;
        let reply = self.arrive(jar, &path)?;
        if let Some(session) = reply.cookie(SESSION) {
            self.secrets.push(session.to_owned());
        }
        Ok(reply)
    }

    fn check_google_closed(&mut self) -> Result<(), String> {
        let mut jar = Jar::default();
        let guest = self.state_of(&jar)?;
        check(
            guest == json!({ "state": "anonymous" }),
            "a closed App advertised Google",
        )?;
        let reply = self.browse(&mut jar, "POST", START, Some("{}"))?;
        reply.expect("closed start", 501, "authority_not_configured")?;
        private(&reply, "closed start")?;
        let reply = self.arrive(&mut jar, "/api/v1/auth/google/callback?state=s&code=c")?;
        landed(&reply, "closed callback", "unavailable")?;
        self.browse(&mut jar, "DELETE", CANCEL, None)?
            .expect("closed cancel", 204, "")
    }

    /// Keep a pending attempt and a signed-in browser for the rollback checks.
    fn check_google(&mut self, issuer: &Issuer) -> Result<(Jar, String, Jar), String> {
        let guest = self.state_of(&Jar::default())?;
        check(
            guest == json!({ "state": "anonymous", "google_available": true }),
            "an open App does not advertise Google",
        )?;
        self.call("POST", "/api/v1/staff/auth/google/start", None, Some("{}"))?
            .expect("no Staff route", 404, "")?;
        exchange(
            self.port,
            "POST",
            START,
            &[("Origin", "https://staff.example")],
            Some("{}"),
        )?
        .expect("another origin", 403, "forbidden")?;

        let (mut author, principal) = self.check_callback(issuer)?;
        self.check_signed_in_browser(issuer, &mut author)?;
        self.check_logout(issuer, author)?;
        self.check_two_tabs(issuer, &principal)?;
        self.check_refusals(issuer, &principal)?;
        self.check_confirmation(issuer)?;
        self.check_protobuf(issuer)?;
        self.check_network_limit()?;
        self.check_logout_during_exchange(issuer)?;
        self.check_directory_failure(issuer)?;
        self.check_private_confirmations(issuer)?;
        let delivered = self.check_lost_response(issuer)?;

        let s = self.run.scratch;
        let staff = sql(
            &s.admin_identity,
            "SELECT count(*) FROM sessions WHERE purpose <> 'product'
                AND id IN (SELECT issued_session_id FROM external_sign_ins)",
        )?;
        let kept = sql(
            &s.admin_identity,
            "SELECT count(*) FROM external_sign_ins
              WHERE consumed_at IS NOT NULL AND (nonce IS NOT NULL OR pkce_verifier IS NOT NULL)",
        )?;
        check(staff == 0, "Google issued a session that is not Product")?;
        check(kept == 0, "a finished attempt kept its secrets")?;
        let mut pending = Jar::default();
        let attempt = self.start(&mut pending)?;
        let callback = self.approve(issuer, &attempt, "Sub-Author", json!({}))?;
        Ok((pending, callback, delivered))
    }

    /// AC-02: nothing but the browser's own GET spends the attempt, and it works exactly once.
    fn check_callback(&mut self, issuer: &Issuer) -> Result<(Jar, String), String> {
        let mut jar = Jar::default();
        let attempt = self.start(&mut jar)?;
        let mut stranger = Jar::default();
        let other = self.start(&mut stranger)?;
        let path = self.approve(issuer, &attempt, "Sub-Author", gmail(AUTHOR))?;

        let head = navigate(self.port, &self.client, &jar, "HEAD", &path)?;
        check(head.status == 405, "HEAD reached the callback")?;
        no_cookies(&head, "HEAD callback")?;
        let twice = Jar::default().with(GOOGLE, &format!("{0}; {GOOGLE}={0}", jar.get(GOOGLE)?));
        for (what, jar, path) in [
            ("no cookie", &Jar::default(), path.clone()),
            ("another browser", &stranger, path.clone()),
            ("repeated cookie", &twice, path.clone()),
            ("another state", &jar, other.callback("code=c")),
            (
                "code and error",
                &jar,
                format!("{path}&error=access_denied"),
            ),
            (
                "repeated state",
                &jar,
                format!("{path}&state={}", other.state),
            ),
            ("repeated code", &jar, format!("{path}&code=c")),
            ("empty code", &jar, attempt.callback("code=")),
            ("neither", &jar, attempt.callback("x=1")),
            (
                "oversized code",
                &jar,
                attempt.callback(&format!("code={}", "c".repeat(2049))),
            ),
        ] {
            let reply = navigate(self.port, &self.client, jar, "GET", &path)?;
            landed(&reply, what, "closed")?;
            no_cookies(&reply, what)?;
        }
        check(
            issuer.token_hits()? == 0,
            "a refused callback reached the issuer",
        )?;

        let held = jar.clone();
        let reply = self.arrive(&mut jar, &path)?;
        landed(&reply, "callback", &format!("ok{NEXT}"))?;
        self.secrets.push(jar.get(SESSION)?.to_owned());
        check(jar.get(GOOGLE).is_err(), "the spent handle was kept")?;
        check(
            self.state_of(&jar)? == json!({ "state": "needs_principal" }),
            "a new Google account must still choose a pen name",
        )?;
        let replay = navigate(self.port, &self.client, &held, "GET", &path)?;
        landed(&replay, "replayed callback", "closed")?;
        no_cookies(&replay, "replayed callback")?;
        check(issuer.token_hits()? == 1, "a replay reached the issuer")?;

        let provisioned = self.browse(
            &mut jar,
            "POST",
            "/api/v1/auth/principal",
            Some(r#"{"pen_name":"Người Dùng Google"}"#),
        )?;
        provisioned.expect("pen name", 201, r#""created":true"#)?;
        let principal = provisioned.json()["principal_id"]
            .as_str()
            .ok_or("no principal id")?
            .to_owned();
        Ok((jar, principal))
    }

    /// A browser that already has a session keeps it, whatever arrives from Google.
    fn check_signed_in_browser(&mut self, issuer: &Issuer, author: &mut Jar) -> Result<(), String> {
        self.next_client();
        let refused = self.browse(author, "POST", START, Some("{}"))?;
        refused.expect("start while signed in", 409, "already_signed_in")?;
        no_cookies(&refused, "start while signed in")?;

        // The attempt began as a guest in another tab, then this tab signed in.
        let mut tab = Jar::default();
        let attempt = self.start(&mut tab)?;
        let path = self.approve(issuer, &attempt, "Sub-Late", gmail("den.muon@gmail.com"))?;
        let hits = issuer.token_hits()?;
        let mut both = author.with(GOOGLE, tab.get(GOOGLE)?);
        let reply = self.arrive(&mut both, &path)?;
        landed(&reply, "callback while signed in", "closed")?;
        check(
            reply.cookie(SESSION).is_none() && both.get(GOOGLE).is_err(),
            "the callback touched the session or kept the attempt",
        )?;
        check(
            self.state_of(author)?["state"] == "active",
            "the callback ended another tab's session",
        )?;
        landed(
            &self.arrive(&mut tab, &path)?,
            "callback after it was closed",
            "closed",
        )?;
        check(
            issuer.token_hits()? == hits,
            "a closed attempt reached the issuer",
        )
    }

    fn check_logout(&mut self, issuer: &Issuer, mut author: Jar) -> Result<(), String> {
        let before = author.clone();
        self.browse(&mut author, "DELETE", "/api/v1/auth/session", None)?
            .expect("logout", 204, "")?;
        check(author.0.is_empty(), "logout left cookies")?;
        check(
            self.state_of(&before)?["state"] == "anonymous",
            "the cookie works after logout",
        )?;

        // Logout before any session exists still ends the attempt the browser holds.
        let mut guest = Jar::default();
        let attempt = self.start(&mut guest)?;
        let path = self.approve(issuer, &attempt, "Sub-Author", gmail(AUTHOR))?;
        let mut held = guest.clone();
        let hits = issuer.token_hits()?;
        self.browse(&mut guest, "DELETE", "/api/v1/auth/session", None)?
            .expect("guest logout", 204, "")?;
        check(guest.0.is_empty(), "guest logout left cookies")?;
        let reply = self.arrive(&mut held, &path)?;
        landed(&reply, "callback after logout", "closed")?;
        no_cookies(&reply, "callback after logout")?;

        // A new start ends the previous attempt of the same browser.
        let mut tab = Jar::default();
        let first = self.start(&mut tab)?;
        let first_path = self.approve(issuer, &first, "Sub-Author", gmail(AUTHOR))?;
        let mut old = tab.clone();
        self.start(&mut tab)?;
        landed(
            &self.arrive(&mut old, &first_path)?,
            "replaced attempt",
            "closed",
        )?;
        let kept = tab.get(GOOGLE)?.to_owned();
        let stale = self.arrive(&mut tab, &first_path)?;
        landed(&stale, "stale callback", "closed")?;
        check(
            tab.get(GOOGLE)? == kept,
            "a stale callback cleared the newer attempt",
        )?;
        self.browse(&mut tab, "DELETE", CANCEL, None)?
            .expect("cancel", 204, "")?;
        check(tab.0.is_empty(), "cancel left cookies")?;
        check(
            issuer.token_hits()? == hits,
            "a cancelled attempt reached the issuer",
        )
    }

    /// Asks for an email code in the browser of `jar`; [`Self::enter_code`] signs in with it.
    fn ask_code(&mut self, jar: &Jar, email: &str) -> Result<(Jar, String), String> {
        let handle = self.challenge(email)?;
        let code = self.code(&handle)?;
        Ok((jar.with("__Host-vink_sign_in", &handle), code))
    }

    fn enter_code(&self, (mut jar, code): (Jar, String)) -> Result<(Reply, Jar), String> {
        let reply = self.browse(
            &mut jar,
            "POST",
            "/api/v1/auth/sign-in/complete",
            Some(&format!(r#"{{"code":"{code}"}}"#)),
        )?;
        Ok((reply, jar))
    }

    /// Park a callback at the issuer, after T1 committed and before T2 can run.
    fn while_exchanging<T>(
        &self,
        issuer: &Issuer,
        tabs: &Jar,
        path: &str,
        while_held: impl FnOnce() -> Result<T, String>,
    ) -> Result<(Reply, T), String> {
        let hits = issuer.token_hits()?;
        issuer.control("POST", "/hold", None)?;
        let (port, client) = (self.port, self.client.clone());
        std::thread::scope(|scope| {
            let tab_a = scope.spawn(|| navigate(port, &client, tabs, "GET", path));
            let deadline = Instant::now() + Duration::from_secs(2);
            let answered = (|| {
                while issuer.token_hits()? == hits {
                    check(
                        Instant::now() < deadline,
                        "the callback never reached the issuer",
                    )?;
                    std::thread::sleep(Duration::from_millis(5));
                }
                while_held()
            })();
            let released = issuer.control("POST", "/release", None);
            let late = tab_a.join().map_err(|_| "tab A panicked".to_owned())?;
            released?;
            Ok::<_, String>((late?, answered?))
        })
    }

    fn check_two_tabs(&mut self, issuer: &Issuer, principal: &str) -> Result<(), String> {
        // Tab A waits for Google while tab B signs in with a code: B wins, A delivers nothing.
        let mut tabs = Jar::default();
        let attempt = self.start(&mut tabs)?;
        let path = self.approve(issuer, &attempt, "Sub-Author", gmail(AUTHOR))?;
        let mailed = self.ask_code(&tabs, AUTHOR)?;
        let (late, (reply, tab_b)) =
            self.while_exchanging(issuer, &tabs, &path, || self.enter_code(mailed))?;
        reply.expect("tab B signs in", 200, principal)?;
        self.secrets.push(tab_b.get(SESSION)?.to_owned());
        check(tab_b.get(GOOGLE).is_err(), "tab B kept the attempt")?;
        landed(&late, "tab A after tab B signed in", "closed")?;
        no_cookies(&late, "tab A after tab B signed in")?;
        check(
            self.state_of(&tab_b)?["state"] == "active",
            "tab A ended tab B's session",
        )?;

        // The other order: Google had already answered A when B, whose request still carried the
        // attempt, signed in. A's session is revoked, so whichever cookie the browser applies
        // last it holds B's session or none.
        let mut tab_a = Jar::default();
        let attempt = self.start(&mut tab_a)?;
        let path = self.approve(issuer, &attempt, "Sub-Author", gmail(AUTHOR))?;
        let mailed = self.ask_code(&tab_a, AUTHOR)?;
        landed(
            &self.arrive(&mut tab_a, &path)?,
            "tab A first",
            &format!("ok{NEXT}"),
        )?;
        self.secrets.push(tab_a.get(SESSION)?.to_owned());
        let (reply, tab_b) = self.enter_code(mailed)?;
        reply.expect("tab B second", 200, principal)?;
        self.secrets.push(tab_b.get(SESSION)?.to_owned());
        check(
            self.state_of(&tab_a)?["state"] == "anonymous"
                && self.state_of(&tab_b)?["state"] == "active",
            "the replaced attempt left its session open",
        )
    }

    /// The refusals of the spec's section 6, each with its own outcome.
    fn check_refusals(&mut self, issuer: &Issuer, principal: &str) -> Result<(), String> {
        for (error, outcome) in [
            ("access_denied", "cancelled"),
            ("server_error", "unavailable"),
        ] {
            let mut jar = Jar::default();
            let attempt = self.start(&mut jar)?;
            let mut held = jar.clone();
            let path = attempt.callback(&format!("error={error}"));
            landed(
                &self.arrive(&mut jar, &path)?,
                error,
                &format!("{outcome}{NEXT}"),
            )?;
            check(jar.0.is_empty(), "a finished attempt left cookies")?;
            landed(&self.arrive(&mut held, &path)?, "error replayed", "closed")?;
        }
        let unverified = json!({ "email": "chua.xac.minh@gmail.com", "email_verified": false });
        let reply = self.google(issuer, &mut Jar::default(), "Sub-Unverified", unverified)?;
        landed(&reply, "unverified email", &format!("unverified{NEXT}"))?;

        let s = self.run.scratch;
        let open_sessions = || {
            sql(
                &s.admin_identity,
                "SELECT count(*) FROM sessions WHERE revoked_at IS NULL",
            )
        };
        let mut author = Jar::default();
        let reply = self.google(issuer, &mut author, "Sub-Author", json!({}))?;
        landed(&reply, "return visit", &format!("ok{NEXT}"))?;
        check(
            self.state_of(&author)?["principal_id"] == principal,
            "the link leads to another principal",
        )?;
        let origin = self.origin.clone();
        let app_db = [
            ("DATABASE_URL", s.app_runtime.as_str()),
            ("VINK_PUBLIC_ORIGIN", origin.as_str()),
        ];
        let open = open_sessions()?;
        operator(
            self.run,
            "vink-app",
            &app_db,
            &["principal", "suspend", principal, "Kiểm", "thử", "#1243"],
        )?;
        let mut jar = Jar::default();
        let reply = self.google(issuer, &mut jar, "Sub-Author", json!({}))?;
        operator(
            self.run,
            "vink-app",
            &app_db,
            &["principal", "reinstate", principal],
        )?;
        landed(&reply, "suspended", &format!("suspended{NEXT}"))?;
        check(jar.0.is_empty(), "a suspended principal received a cookie")?;
        check(
            open_sessions()? == open,
            "the undelivered session was not revoked",
        )?;

        let subject = self.subject_of(&Client {
            session: author.get(SESSION)?.to_owned(),
        })?;
        let identity_db = [("VINK_IDENTITY_DATABASE_URL", s.identity_runtime.as_str())];
        operator(
            self.run,
            "vink-identity",
            &identity_db,
            &["account", "disable", &subject],
        )?;
        let mut jar = Jar::default();
        let reply = self.google(issuer, &mut jar, "Sub-Author", json!({}));
        operator(
            self.run,
            "vink-identity",
            &identity_db,
            &["account", "enable", &subject],
        )?;
        landed(&reply?, "disabled", &format!("disabled{NEXT}"))?;
        check(jar.0.is_empty(), "a disabled account received a cookie")
    }

    /// Google cannot vouch for these mailboxes: both purposes look the same until the code.
    fn check_confirmation(&mut self, issuer: &Issuer) -> Result<(), String> {
        let mut shapes = Vec::new();
        let mut confirm = |flow: &mut Self, sub: &str, email: &str| {
            let mut jar = Jar::default();
            let reply = flow.google(issuer, &mut jar, sub, gmail(email))?;
            landed(&reply, "confirm", &format!("confirm{NEXT}"))?;
            check(jar.get(SESSION).is_err(), "a session before the code")?;
            check(
                reply
                    .head
                    .lines()
                    .any(|line| line.contains(CONFIRM) && line.contains("SameSite=Strict")),
                "the confirmation cookie is not Strict",
            )?;
            shapes.push(
                reply
                    .cookies
                    .iter()
                    .map(|(name, _)| name.clone())
                    .collect::<Vec<_>>(),
            );
            let handle = jar.get(CONFIRM)?.to_owned();
            flow.secrets.extend([handle.clone(), email.to_owned()]);
            let code = flow.code(&handle)?;
            Ok::<_, String>((jar, code))
        };

        // Rule 5: a new account.
        let (mut jar, code) = confirm(self, "Sub-Yahoo", "ban.doc.google@yahoo.com")?;
        let wrong = if code == "000000" { "000001" } else { "000000" };
        let body = |code: &str| format!(r#"{{"code":"{code}"}}"#);
        let held = jar.clone();
        let reply = self.browse(&mut jar, "POST", LINK, Some(&body(wrong)))?;
        reply.expect("wrong code", 422, "code_rejected")?;
        private(&reply, "wrong code")?;
        no_cookies(&reply, "wrong code")?;
        let mut stolen = held.without(GOOGLE);
        self.browse(&mut stolen, "POST", LINK, Some(&body(&code)))?
            .expect("code without the attempt", 409, "challenge_closed")?;
        let reply = self.browse(&mut jar, "POST", LINK, Some(&body(&code)))?;
        reply.expect("new account", 200, "needs_principal")?;
        private(&reply, "new account")?;
        self.track_google_session(&jar)?;
        check(
            jar.0.keys().eq([SESSION]),
            "the finished attempt left its cookies",
        )?;
        let mut replay = held;
        self.browse(&mut replay, "POST", LINK, Some(&body(&code)))?
            .expect("replayed code", 409, "challenge_closed")?;
        check(replay.0.is_empty(), "a closed attempt left its cookies")?;

        // Rule 3 on an account that already has another Google account.
        let (mut jar, code) = confirm(self, "Sub-Second", AUTHOR)?;
        self.browse(&mut jar, "POST", LINK, Some(&body(&code)))?
            .expect("already linked", 409, "google_already_linked")?;
        check(jar.0.is_empty(), "a refused link left its cookies")?;

        // Rule 3 on a password account: the same subject, reached by Google from now on.
        let owner = PASSWORD_OWNER;
        let (reply, _) = self.sign_in(owner)?;
        reply.expect("new mailbox", 200, "registration_required")?;
        let mut member = Jar::default();
        member.keep(&reply);
        self.secrets
            .push(member.get("__Host-vink_reg_session")?.to_owned());
        self.browse(
            &mut member,
            "POST",
            "/api/v1/auth/password/register",
            Some(&format!(
                r#"{{"email":"{owner}","username":"google_live_writer","password":"{PASSWORD}"}}"#
            )),
        )?
        .expect("password account", 200, "needs_principal")?;
        let session = |jar: &Jar| {
            Ok::<_, String>(Client {
                session: jar.get(SESSION)?.to_owned(),
            })
        };
        self.secrets.push(member.get(SESSION)?.to_owned());
        let subject = self.subject_of(&session(&member)?)?;
        let (mut jar, code) = confirm(self, "Sub-Linked", owner)?;
        self.browse(&mut jar, "POST", LINK, Some(&body(&code)))?
            .expect("link", 200, "needs_principal")?;
        self.secrets.push(jar.get(SESSION)?.to_owned());
        check(
            self.subject_of(&session(&jar)?)? == subject,
            "the link created another account",
        )?;
        let mut again = Jar::default();
        let reply = self.google(issuer, &mut again, "Sub-Linked", json!({}))?;
        landed(&reply, "linked account", &format!("ok{NEXT}"))?;
        check(
            self.subject_of(&session(&again)?)? == subject,
            "the link leads to another account",
        )?;
        check(
            shapes.iter().all(|shape| *shape == shapes[0]),
            "the confirmation step tells a new account from an existing one",
        )
    }

    /// The same routes in the other codec, from the same binaries.
    fn check_protobuf(&mut self, issuer: &Issuer) -> Result<(), String> {
        self.next_client();
        let origin = self.origin.clone();
        let client = self.client.clone();
        let call = |method: &str, path: &str, jar: &mut Jar, body: &[u8]| {
            let cookie = jar.header();
            let mut headers = vec![
                ("Origin", origin.as_str()),
                ("X-Forwarded-For", client.as_str()),
                ("Accept", "application/protobuf"),
            ];
            if method == "POST" {
                headers.push(("Content-Type", "application/protobuf"));
            }
            if !cookie.is_empty() {
                headers.push(("Cookie", &cookie));
            }
            let raw = send(self.port, method, path, &headers, body)?;
            let reply = Reply::parse(&raw)?;
            jar.keep(&reply);
            let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(0);
            Ok::<_, String>((reply, raw[split + 4..].to_vec()))
        };
        let mut jar = Jar::default();
        let (reply, bytes) = call("GET", "/api/v1/auth/session", &mut jar, b"")?;
        // SessionState { state: ANONYMOUS, google_available: true }
        check(
            reply.status == 200 && bytes == [0x08, 0x01, 0x28, 0x01],
            "guest session in Protobuf",
        )?;
        // GoogleSignInStartRequest { next: "/desk?tab=drafts" }
        let next = Started {
            authorize_url: "/desk?tab=drafts".into(),
        };
        let (reply, bytes) = call("POST", START, &mut jar, &next.encode_to_vec())?;
        check(
            reply.status == 200 && header(&reply, "content-type") == Some("application/protobuf"),
            "start in Protobuf",
        )?;
        let started = Started::decode(bytes.as_slice()).map_err(|e| e.to_string())?;
        let mut refused = Jar::default().with(SESSION, "not-a-session");
        let (reply, _) = call(
            "POST",
            LINK,
            &mut refused,
            &[0x0a, 0x06, 48, 48, 48, 48, 48, 48],
        )?;
        check(
            reply.status == 409 && header(&reply, "content-type") == Some("application/protobuf"),
            "a refused code in Protobuf",
        )?;
        let mut other = Jar::default();
        let (reply, _) = call("POST", START, &mut other, b"")?;
        check(reply.status == 200, "start with an empty Protobuf body")?;
        let (reply, _) = call("DELETE", CANCEL, &mut other, b"")?;
        check(
            reply.status == 204 && other.0.is_empty(),
            "cancel in Protobuf",
        )?;
        let attempt = self.attempt(&started.authorize_url)?;
        let path = self.approve(issuer, &attempt, "Sub-Author", json!({}))?;
        landed(
            &self.arrive(&mut jar, &path)?,
            "callback of a Protobuf start",
            &format!("ok{NEXT}"),
        )?;
        self.secrets.push(jar.get(SESSION)?.to_owned());
        Ok(())
    }

    fn check_network_limit(&mut self) -> Result<(), String> {
        self.next_client();
        let mut jar = Jar::default();
        let path = "/api/v1/auth/google/callback?state=s&code=c";
        for _ in 0..30 {
            landed(
                &self.arrive(&mut jar, path)?,
                "within the ceiling",
                "closed",
            )?;
        }
        landed(&self.arrive(&mut jar, path)?, "31st callback", "limited")?;

        // Keep the same network. A full callback bucket must not close any other operation.
        for (route, method, body, limit, status) in [
            (START, "POST", Some("{}"), 15, 200),
            (LINK, "POST", Some(r#"{"code":"000000"}"#), 30, 409),
            (CANCEL, "DELETE", None, 30, 204),
        ] {
            for _ in 0..limit {
                let reply = self.browse(&mut jar, method, route, body)?;
                check(reply.status == status, "Google rate limit fired too early")?;
                if route == START {
                    self.secrets.push(jar.get(GOOGLE)?.to_owned());
                    self.attempt(reply.json()["authorize_url"].as_str().unwrap_or_default())?;
                }
            }
            let reply = self.browse(&mut jar, method, route, body)?;
            private(&reply, "network limit")?;
            no_cookies(&reply, "network limit")?;
            check(
                reply.status == 429 && reply.retry_after.is_some(),
                "missing Google network limit or Retry-After",
            )?;
        }
        Ok(())
    }

    fn check_google_outage(&mut self) -> Result<(), String> {
        let mut jar = Jar::default();
        let attempt = self.start(&mut jar)?;
        let reply = self.arrive(&mut jar, &attempt.callback(&format!("code={CODE}")))?;
        landed(&reply, "proxy outage", &format!("unavailable{NEXT}"))?;
        check(!jar.0.contains_key(SESSION), "outage issued a session")?;
        let login = self.browse(
            &mut jar,
            "POST",
            "/api/v1/auth/password/login",
            Some(&format!(
                r#"{{"username":"google_live_writer","password":"{PASSWORD}"}}"#
            )),
        )?;
        login.expect("password during Google outage", 200, "needs_principal")?;
        let password = Client {
            session: jar.get(SESSION)?.to_owned(),
        };
        self.secrets.push(password.session.clone());
        let (reply, email) = self.sign_in(PASSWORD_OWNER)?;
        reply.expect("email during Google outage", 200, "needs_principal")?;
        let email = email.ok_or("no email session during Google outage")?;
        check(
            self.subject_of(&password)? == self.subject_of(&email)?,
            "fallback account changed",
        )?;
        println!(
            "==> Google proxy refused: password and local email OTP both established the same Product subject"
        );
        Ok(())
    }

    /// Identity's own flag is off while the App still offers Google.
    fn check_google_off(
        &mut self,
        pending: &Jar,
        callback: &str,
        delivered: &Jar,
    ) -> Result<(), String> {
        check(
            self.state_of(delivered)?["state"] == "needs_principal",
            "disabling Google invalidated an already delivered session",
        )?;
        self.next_client();
        self.browse(&mut Jar::default(), "POST", START, Some("{}"))?
            .expect("start with Google off", 501, "authority_not_configured")?;
        let mut browser = pending.clone();
        let reply = self.arrive(&mut browser, callback)?;
        landed(
            &reply,
            "callback with Google off",
            &format!("unavailable{NEXT}"),
        )?;
        no_cookies(&reply, "callback with Google off")?;
        let open = || {
            sql(
                &self.run.scratch.admin_identity,
                "SELECT count(*) FROM external_sign_ins WHERE consumed_at IS NULL",
            )
        };
        let before = open()?;
        self.browse(&mut browser, "DELETE", CANCEL, None)?.expect(
            "cancel with Google off",
            204,
            "",
        )?;
        check(browser.0.is_empty(), "cancel left cookies")?;
        check(open()? == before - 1, "cancel closed no attempt")?;
        // CHOICE-01: the button may outlive the flag by one cache lifetime, no longer.
        let deadline = Instant::now() + Duration::from_secs(12);
        while self.state_of(&Jar::default())? != json!({ "state": "anonymous" }) {
            check(
                Instant::now() < deadline,
                "the App still advertises Google after its cache expired",
            )?;
            std::thread::sleep(Duration::from_millis(250));
        }
        Ok(())
    }

    fn check_identity_down(&mut self, pending: &Jar, callback: &str) -> Result<(), String> {
        for path in [CANCEL, "/api/v1/auth/session"] {
            let reply = self.browse(&mut pending.clone(), "DELETE", path, None)?;
            reply.expect("unconfirmed cancel", 503, "dependency_unavailable")?;
            no_cookies(&reply, "unconfirmed cancel")?;
        }
        let reply = self.arrive(&mut pending.clone(), callback)?;
        landed(
            &reply,
            "callback with Identity down",
            &format!("unavailable{NEXT}"),
        )?;
        no_cookies(&reply, "callback with Identity down")?;
        check(
            self.state_of(&Jar::default())? == json!({ "state": "anonymous" }),
            "guests cannot read their session while Identity is down",
        )
    }
}
