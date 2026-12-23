//! PR 3 (#1242): the four Google RPCs over the real Unix socket and real PostgreSQL, against a
//! fixture OIDC issuer on loopback that signs its own tokens. Compiled only with the
//! `google-fixture` feature, which `cargo xtask verify postgres` passes for this target; the real
//! binary cannot be pointed at another issuer. No request leaves this machine.

use std::collections::HashMap;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use prost::Message;
use reqwest::Url;
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, UnixStream};
use tokio::sync::{Notify, oneshot};
use tokio::task::JoinHandle;
use uuid::Uuid;
use vink_identity::accounts::AccountStore;
use vink_identity::authority::{Authority, MethodCapabilities};
use vink_identity::delivery::{DeliveryPolicy, Worker};
use vink_identity::email_code::{ChallengeHandle, Policy};
use vink_identity::google::{GOOGLE_IO_BUDGET, GOOGLE_MAX_CONCURRENCY, GoogleOidc, GoogleSettings};
use vink_identity::http::{IdentityState, router};
use vink_identity::mail::LocalOutbox;
use vink_identity::proto::rpc_pb;
use vink_identity::server;

const CLIENT_ID: &str = "vink-test.apps.googleusercontent.com";
const SECRET: &str = "fixture-client-secret";
const REDIRECT_URI: &str = "https://vink.example/api/v1/auth/google/callback";
const START: &str = "/identity/v1/google/start";
const COMPLETE: &str = "/identity/v1/google/complete";
const LINK: &str = "/identity/v1/google/link/complete";
const CANCEL: &str = "/identity/v1/google/cancel";
const VERIFY: &str = "/identity/v1/verify-credential";

/// What the issuer knows about one authorization code.
struct Grant {
    code_challenge: String,
    claims: Value,
}

struct Issuer {
    key: EcdsaKeyPair,
    grants: Mutex<HashMap<String, Grant>>,
    token_hits: AtomicUsize,
    /// While set, the token endpoint holds every request until notified.
    hold: Mutex<Option<Arc<Notify>>>,
}

impl Issuer {
    fn sign(&self, claims: &Value) -> String {
        let part = |value: &Value| URL_SAFE_NO_PAD.encode(serde_json::to_vec(value).unwrap());
        let input = format!(
            "{}.{}",
            part(&json!({ "alg": "ES256", "kid": "fixture", "typ": "JWT" })),
            part(claims)
        );
        let signature = self
            .key
            .sign(&SystemRandom::new(), input.as_bytes())
            .unwrap();
        format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature.as_ref()))
    }
}

async fn token(State(issuer): State<Arc<Issuer>>, body: Bytes) -> Response {
    issuer.token_hits.fetch_add(1, Ordering::SeqCst);
    let hold = issuer.hold.lock().unwrap().clone();
    if let Some(hold) = hold {
        hold.notified().await;
    }
    let form = Url::parse("http://form/").map(|mut url| {
        url.set_query(std::str::from_utf8(&body).ok());
        url.query_pairs().into_owned().collect::<HashMap<_, _>>()
    });
    let form = form.unwrap();
    // Codes are single use, bound to the client, the redirect URI and the PKCE verifier.
    let grant = issuer.grants.lock().unwrap().remove(&form["code"]);
    let verifier = URL_SAFE_NO_PAD.encode(Sha256::digest(form["code_verifier"].as_bytes()));
    match grant {
        Some(grant)
            if form["grant_type"] == "authorization_code"
                && form["client_id"] == CLIENT_ID
                && form["client_secret"] == SECRET
                && form["redirect_uri"] == REDIRECT_URI
                && grant.code_challenge == verifier =>
        {
            axum::Json(json!({
                "access_token": "unused",
                "token_type": "Bearer",
                "id_token": issuer.sign(&grant.claims),
            }))
            .into_response()
        }
        _ => (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({ "error": "invalid_grant" })),
        )
            .into_response(),
    }
}

async fn jwks(State(issuer): State<Arc<Issuer>>) -> Response {
    let point = issuer.key.public_key().as_ref();
    (
        [(header::CACHE_CONTROL, "public, max-age=600")],
        axum::Json(json!({ "keys": [{
            "kty": "EC", "crv": "P-256", "use": "sig", "alg": "ES256", "kid": "fixture",
            "x": URL_SAFE_NO_PAD.encode(&point[1..33]),
            "y": URL_SAFE_NO_PAD.encode(&point[33..65]),
        }]})),
    )
        .into_response()
}

struct Live {
    dir: PathBuf,
    socket: PathBuf,
    issuer: Arc<Issuer>,
    worker: Worker,
    issuer_task: JoinHandle<()>,
    stop: Option<oneshot::Sender<()>>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.issuer_task.abort();
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A started sign-in: Identity's handle plus what the browser carries to Google and back.
struct Attempt {
    handle: String,
    state: String,
    nonce: String,
    code_challenge: String,
    expires_at: String,
}

impl Live {
    /// `pool` serves the RPCs; the caller may give it a single connection.
    async fn new(pool: PgPool, caller: Option<u32>) -> Self {
        // Short path: a Unix socket path is limited to about 100 bytes.
        let dir = std::env::temp_dir().join(format!("vg-{}", Uuid::now_v7().simple()));
        let outbox = dir.join("outbox");
        for path in [&dir, &outbox] {
            std::fs::DirBuilder::new().mode(0o700).create(path).unwrap();
        }
        let secret = dir.join("secret");
        std::fs::write(&secret, SECRET).unwrap();
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600)).unwrap();

        let rng = SystemRandom::new();
        let alg = &ECDSA_P256_SHA256_FIXED_SIGNING;
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(alg, &rng).unwrap();
        let issuer = Arc::new(Issuer {
            key: EcdsaKeyPair::from_pkcs8(alg, pkcs8.as_ref(), &rng).unwrap(),
            grants: Mutex::new(HashMap::new()),
            token_hits: AtomicUsize::new(0),
            hold: Mutex::new(None),
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let routes = Router::new()
            .route("/token", post(token))
            .route("/jwks", get(jwks))
            .with_state(issuer.clone());
        let issuer_task = tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });

        let oidc = GoogleOidc::for_fixture_issuer(
            GoogleSettings {
                client_id: CLIENT_ID.into(),
                client_secret_file: secret,
                redirect_uri: REDIRECT_URI.into(),
                proxy: None,
            },
            Url::parse(&format!("{origin}/token")).unwrap(),
            Url::parse(&format!("{origin}/jwks")).unwrap(),
            GOOGLE_IO_BUDGET,
            GOOGLE_MAX_CONCURRENCY,
            Arc::new(SystemTime::now),
        )
        .unwrap();
        let wake = Arc::new(Notify::new());
        let store = AccountStore::new(pool.clone(), Policy::default(), wake.clone());
        let transport = Arc::new(LocalOutbox::open(&outbox).unwrap());
        let worker = Worker::new(pool.clone(), transport, DeliveryPolicy::default(), wake);
        let authority = Authority::new_native(
            store,
            MethodCapabilities {
                email_code: true,
                password: true,
            },
        )
        .with_google(oidc);
        let socket = dir.join("id.sock");
        let (listener, bound) = server::bind(&socket).unwrap();
        let uid = std::fs::metadata(&dir).unwrap().uid();
        let app = router(IdentityState::new(pool, authority, caller.or(Some(uid))));
        let (stop, stopped) = oneshot::channel::<()>();
        tokio::spawn(server::serve(listener, bound, app, async {
            let _ = stopped.await;
        }));
        Self {
            dir,
            socket,
            issuer,
            worker,
            issuer_task,
            stop: Some(stop),
        }
    }

    /// One HTTP/1.1 exchange on the socket, as the App makes it.
    async fn exchange(&self, method: &str, path: &str, media: &str, body: &[u8]) -> (u16, Vec<u8>) {
        let mut stream = UnixStream::connect(&self.socket).await.unwrap();
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: identity\r\nConnection: close\r\nAccept: {media}\r\nContent-Type: {media}\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(body).await.unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.unwrap();
        let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&raw[..split]).to_lowercase();
        assert!(head.contains("cache-control: no-store"), "{head}");
        assert!(head.contains(&format!("content-type: {media}")), "{head}");
        (head[9..12].parse().unwrap(), raw[split + 4..].to_vec())
    }

    async fn json(&self, path: &str, body: Value) -> (u16, Value) {
        let (status, bytes) = self
            .exchange(
                "POST",
                path,
                "application/json",
                body.to_string().as_bytes(),
            )
            .await;
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    async fn proto<P: Message + Default>(&self, path: &str, body: impl Message) -> (u16, P) {
        let (status, bytes) = self
            .exchange("POST", path, "application/protobuf", &body.encode_to_vec())
            .await;
        (status, P::decode(bytes.as_slice()).unwrap())
    }

    async fn start(&self) -> Attempt {
        let (status, body) = self.json(START, json!({})).await;
        assert_eq!(status, 200, "{body}");
        let url = Url::parse(body["authorize_url"].as_str().unwrap()).unwrap();
        assert_eq!(url.host_str(), Some("accounts.google.com"));
        let query: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(query["redirect_uri"], REDIRECT_URI);
        assert_eq!(query["code_challenge_method"], "S256");
        Attempt {
            handle: body["handle"].as_str().unwrap().into(),
            state: query["state"].clone(),
            nonce: query["nonce"].clone(),
            code_challenge: query["code_challenge"].clone(),
            expires_at: body["expires_at"].as_str().unwrap().into(),
        }
    }

    /// The user approves at Google: returns the code of the callback.
    fn approve(&self, attempt: &Attempt, sub: &str, facts: Value) -> String {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let mut claims = json!({
            "iss": "https://accounts.google.com", "aud": CLIENT_ID, "azp": CLIENT_ID,
            "iat": now, "exp": now + 300, "nonce": attempt.nonce, "sub": sub,
        });
        for (key, value) in facts.as_object().unwrap() {
            claims[key] = value.clone();
        }
        let code = format!("code-{}", Uuid::now_v7());
        let grant = Grant {
            code_challenge: attempt.code_challenge.clone(),
            claims,
        };
        self.issuer
            .grants
            .lock()
            .unwrap()
            .insert(code.clone(), grant);
        code
    }

    async fn complete(&self, attempt: &Attempt, code: &str) -> (u16, Value) {
        self.json(
            COMPLETE,
            json!({ "handle": attempt.handle, "state": attempt.state, "code": code }),
        )
        .await
    }

    async fn sign_in(&self, sub: &str, facts: Value) -> (u16, Value) {
        let attempt = self.start().await;
        let code = self.approve(&attempt, sub, facts);
        self.complete(&attempt, &code).await
    }

    async fn cancel(&self, handle: &str) -> (u16, Value) {
        self.json(CANCEL, json!({ "handle": handle })).await
    }

    async fn verified(&self, answer: &Value) -> bool {
        let credential = &answer["session"]["credential"];
        let (status, body) = self.json(VERIFY, json!({ "credential": credential })).await;
        assert_eq!(status, 200);
        body["outcome"] == "authenticated"
    }

    async fn mailed_code(&self, challenge: &str) -> String {
        self.worker.run_once().await.unwrap();
        let id = ChallengeHandle::parse(challenge).unwrap().id;
        let path = self.dir.join(format!("outbox/{}.txt", id.simple()));
        std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .find_map(|line| line.strip_prefix("X-Vink-Code: ").map(str::to_owned))
            .unwrap()
    }
}

fn gmail(email: &str) -> Value {
    json!({ "email": email, "email_verified": true })
}

fn rejected(reason: &str) -> Value {
    json!({ "outcome": "rejected", "reason": reason })
}

async fn accounts(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM accounts")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn start_complete_and_return_visits_follow_the_five_rules(pool: PgPool) {
    let live = Live::new(pool.clone(), None).await;
    let (status, caps) = live
        .exchange("GET", "/identity/v1/capabilities", "application/json", b"")
        .await;
    let caps: Value = serde_json::from_slice(&caps).unwrap();
    assert_eq!(
        (status, &caps["operations"]["google"]),
        (200, &json!("available"))
    );

    // Rule 4: a new Gmail address creates the account and a Product session at once.
    let attempt = live.start().await;
    let code = live.approve(&attempt, "Sub-A", gmail("tac.gia@gmail.com"));
    let (status, first) = live.complete(&attempt, &code).await;
    assert_eq!(status, 200, "{first}");
    assert_eq!(first["outcome"], "authenticated");
    assert_eq!(first["session"]["purpose"], "product");
    assert!(live.verified(&first).await);
    let account = first["subject"].clone();

    // Replaying the callback or its code issues nothing and asks Google nothing.
    let hits = live.issuer.token_hits.load(Ordering::SeqCst);
    assert_eq!(
        live.complete(&attempt, &code).await,
        (200, rejected("closed"))
    );
    assert_eq!(live.issuer.token_hits.load(Ordering::SeqCst), hits);

    // Rule 1 decides before any email rule: absent, unverified or someone else's address.
    let (_, other) = live.sign_in("Sub-B", gmail("nguoi.khac@gmail.com")).await;
    assert_ne!(other["subject"], account);
    for facts in [
        json!({}),
        json!({ "email": "moi@gmail.com", "email_verified": false }),
        gmail("nguoi.khac@gmail.com"),
    ] {
        let (_, again) = live.sign_in("Sub-A", facts).await;
        assert_eq!(again["outcome"], "authenticated");
        assert_eq!(again["subject"], account);
    }
    assert_eq!(accounts(&pool).await, 2);

    // Rule 2, and `sub` is case-sensitive: these are new subjects.
    for facts in [
        json!({ "email": "moi@gmail.com", "email_verified": "true" }),
        json!({}),
    ] {
        assert_eq!(
            live.sign_in("sub-a", facts).await,
            (200, rejected("email_unverified"))
        );
    }
    // Workspace needs a matching `hd` in the signed token.
    let workspace =
        |hd: &str| json!({ "email": "bien.tap@toa-soan.vn", "email_verified": true, "hd": hd });
    let (_, unproven) = live.sign_in("Sub-W", workspace("khac.vn")).await;
    assert_eq!(unproven["outcome"], "confirm_required");
    let (_, proven) = live.sign_in("Sub-W", workspace("toa-soan.vn")).await;
    assert_eq!(proven["outcome"], "authenticated");
    assert_eq!(accounts(&pool).await, 3);
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn mailbox_confirmation_completes_over_protobuf(pool: PgPool) {
    let live = Live::new(pool.clone(), None).await;
    let (_, owner) = live.sign_in("Sub-A", gmail("tac.gia@gmail.com")).await;

    // Same address, another Google account (rule 3) and a third-party mailbox (rule 5) look alike.
    let attempt = live.start().await;
    let code = live.approve(&attempt, "Sub-Other", gmail("tac.gia@gmail.com"));
    let (status, link) = live.complete(&attempt, &code).await;
    assert_eq!(
        (status, &link["outcome"]),
        (200, &json!("confirm_required"))
    );
    let challenge = link["challenge"].as_str().unwrap();
    let otp = live.mailed_code(challenge).await;
    let (_, answer) = live
        .json(
            LINK,
            json!({ "handle": attempt.handle, "challenge": challenge, "code": otp }),
        )
        .await;
    assert_eq!(answer, rejected("already_linked"));
    assert!(live.verified(&owner).await);

    let (status, started): (_, rpc_pb::GoogleStartResponse) =
        live.proto(START, rpc_pb::GoogleStartRequest {}).await;
    assert_eq!(status, 200);
    let query: HashMap<_, _> = Url::parse(&started.authorize_url)
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect();
    let attempt = Attempt {
        handle: started.handle,
        state: query["state"].clone(),
        nonce: query["nonce"].clone(),
        code_challenge: query["code_challenge"].clone(),
        expires_at: started.expires_at_rfc3339,
    };
    let code = live.approve(&attempt, "Sub-Y", gmail("ban.doc@yahoo.com"));
    use rpc_pb::google_complete_response::Outcome;
    let (status, answer): (_, rpc_pb::GoogleCompleteResponse) = live
        .proto(
            COMPLETE,
            rpc_pb::GoogleCompleteRequest {
                handle: Some(attempt.handle.clone()),
                state: Some(attempt.state.clone()),
                result: Some(rpc_pb::google_complete_request::Result::Code(code)),
            },
        )
        .await;
    assert_eq!(status, 200);
    let Some(Outcome::ConfirmRequired(confirm)) = answer.outcome else {
        panic!("expected a confirmation");
    };
    // Both last ten minutes and the sign-in began first, so its expiry is the effective one.
    assert_eq!(confirm.expires_at_rfc3339, attempt.expires_at);
    assert_eq!(accounts(&pool).await, 1);

    let otp = live.mailed_code(&confirm.challenge).await;
    let wrong = if otp == "000000" { "000001" } else { "000000" };
    use rpc_pb::google_link_complete_response::Outcome as Link;
    let submit = async |handle: &str, code: &str| {
        let request = rpc_pb::GoogleLinkCompleteRequest {
            handle: Some(handle.to_owned()),
            challenge: Some(confirm.challenge.clone()),
            code: Some(code.to_owned()),
        };
        let (status, answer): (_, rpc_pb::GoogleLinkCompleteResponse) =
            live.proto(LINK, request).await;
        assert_eq!(status, 200);
        answer.outcome.unwrap()
    };
    let refusal = |reason: rpc_pb::GoogleLinkRejection| {
        Link::Rejected(rpc_pb::GoogleLinkRejected {
            reason: reason as i32,
        })
    };
    assert_eq!(
        submit(&attempt.handle, wrong).await,
        refusal(rpc_pb::GoogleLinkRejection::InvalidCode)
    );
    // The right code from another browser is useless.
    let stranger = live.start().await;
    assert_eq!(
        submit(&stranger.handle, &otp).await,
        refusal(rpc_pb::GoogleLinkRejection::ChallengeClosed)
    );
    let Link::Authenticated(session) = submit(&attempt.handle, &otp).await else {
        panic!("expected a session");
    };
    let session = session.session.unwrap();
    assert_eq!(session.purpose, rpc_pb::SessionPurpose::Product as i32);
    assert_eq!(accounts(&pool).await, 2);
    assert_eq!(
        submit(&attempt.handle, &otp).await,
        refusal(rpc_pb::GoogleLinkRejection::ChallengeClosed)
    );
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn refused_callbacks_never_reach_a_decision(pool: PgPool) {
    let live = Live::new(pool.clone(), None).await;
    let hits = || live.issuer.token_hits.load(Ordering::SeqCst);

    // A wrong state or browser consumes nothing: the real callback still works afterwards.
    let attempt = live.start().await;
    let stranger = live.start().await;
    let code = live.approve(&attempt, "Sub-A", gmail("tac.gia@gmail.com"));
    for (handle, state) in [
        (&attempt.handle, &stranger.state),
        (&stranger.handle, &attempt.state),
        (&"vink_g1.not-a-handle".to_owned(), &attempt.state),
    ] {
        for result in ["code", "error"] {
            let mut body = json!({ "handle": handle, "state": state });
            body[result] = json!("access_denied");
            assert_eq!(live.json(COMPLETE, body).await, (200, rejected("closed")));
        }
    }
    assert_eq!(hits(), 0);
    let (_, answer) = live.complete(&attempt, &code).await;
    assert_eq!(answer["outcome"], "authenticated");

    // Provider errors close the attempt without an exchange, and stay closed.
    for (error, reason) in [
        ("access_denied", "cancelled"),
        ("server_error", "provider_unavailable"),
    ] {
        let attempt = live.start().await;
        let body = json!({ "handle": attempt.handle, "state": attempt.state, "error": error });
        assert_eq!(
            live.json(COMPLETE, body.clone()).await,
            (200, rejected(reason))
        );
        assert_eq!(live.json(COMPLETE, body).await, (200, rejected("closed")));
    }
    assert_eq!(hits(), 1);
    let attempt = live.start().await;
    for body in [
        json!({ "handle": attempt.handle, "state": attempt.state }),
        json!({ "handle": attempt.handle, "state": attempt.state, "code": "a", "error": "b" }),
        json!({ "handle": attempt.handle, "state": attempt.state, "code": "" }),
        json!({ "handle": attempt.handle, "state": attempt.state, "code": "a", "purpose": "staff" }),
    ] {
        assert_eq!(live.json(COMPLETE, body).await.0, 400);
    }

    // Tokens for another attempt, client or time never reach the account rules.
    let before = accounts(&pool).await;
    for change in [
        json!({ "nonce": "another-attempt" }),
        json!({ "aud": "staging.apps.googleusercontent.com" }),
        json!({ "iss": "https://accounts.google.example" }),
        json!({ "exp": 1 }),
    ] {
        let mut facts = gmail("moi@gmail.com");
        for (key, value) in change.as_object().unwrap() {
            facts[key] = value.clone();
        }
        assert_eq!(
            live.sign_in("Sub-New", facts).await,
            (200, rejected("closed")),
            "{change}"
        );
    }
    // A code injected from another attempt fails PKCE at the issuer.
    let (victim, attacker) = (live.start().await, live.start().await);
    let stolen = live.approve(&victim, "Sub-V", gmail("nan.nhan@gmail.com"));
    assert_eq!(
        live.complete(&attacker, &stolen).await,
        (200, rejected("closed"))
    );
    assert_eq!(accounts(&pool).await, before);
}

/// One pool connection: if the callback kept it while waiting for Google, every other call would
/// time out.
#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn a_stalled_google_holds_no_connection_and_cancel_wins(pool: PgPool) {
    let single = PgPoolOptions::new()
        .max_connections(1)
        .connect_with((*pool.connect_options()).clone())
        .await
        .unwrap();
    let live = Live::new(single, None).await;
    let (_, signed_in) = live.sign_in("Sub-A", gmail("tac.gia@gmail.com")).await;
    let release = Arc::new(Notify::new());
    *live.issuer.hold.lock().unwrap() = Some(release.clone());

    let hits = live.issuer.token_hits.load(Ordering::SeqCst);
    let mut stalled = Vec::new();
    for index in 0..GOOGLE_MAX_CONCURRENCY {
        let attempt = live.start().await;
        let code = live.approve(
            &attempt,
            &format!("Sub-{index}"),
            gmail(&format!("moi.{index}@gmail.com")),
        );
        stalled.push((attempt, code));
    }
    let spare = live.start().await;
    let spare_code = live.approve(&spare, "Sub-Spare", gmail("du.phong@gmail.com"));

    let callbacks = futures_util::future::join_all(
        stalled
            .iter()
            .map(|(attempt, code)| live.complete(attempt, code)),
    );
    let meanwhile = async {
        while live.issuer.token_hits.load(Ordering::SeqCst) < hits + GOOGLE_MAX_CONCURRENCY {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let started = Instant::now();
        assert!(live.verified(&signed_in).await);
        // The ninth callback is refused at once and keeps its attempt.
        let (status, body) = live.complete(&spare, &spare_code).await;
        assert_eq!(status, 503, "{body}");
        // Cancelling during the exchange wins over the late answer.
        assert_eq!(
            live.cancel(&stalled[0].0.handle).await,
            (200, json!({ "cancelled": true }))
        );
        assert!(started.elapsed() < Duration::from_secs(1));
        *live.issuer.hold.lock().unwrap() = None;
        release.notify_waiters();
    };
    let (answers, ()) = tokio::join!(callbacks, meanwhile);
    assert_eq!(answers[0], (200, rejected("closed")));
    for (status, answer) in &answers[1..] {
        assert_eq!(
            (*status, &answer["outcome"]),
            (200, &json!("authenticated"))
        );
    }
    let (_, answer) = live.complete(&spare, &spare_code).await;
    assert_eq!(answer["outcome"], "authenticated");
    // 1 first account + 7 uncancelled + the spare.
    assert_eq!(accounts(&pool).await, 9);

    // Cancel after issuance revokes that session, repeats safely and reveals nothing.
    assert!(live.verified(&answer).await);
    for handle in [&spare.handle, &spare.handle, &"unknown".to_owned()] {
        assert_eq!(
            live.cancel(handle).await,
            (200, json!({ "cancelled": true }))
        );
    }
    assert!(!live.verified(&answer).await);
    assert!(live.verified(&signed_in).await);
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn slow_google_or_slow_storage_ends_before_the_app_gives_up(pool: PgPool) {
    let live = Live::new(pool.clone(), None).await;
    let budget = Duration::from_millis(4500);

    // Storage: T1 waits behind a row lock until the callback has no time left for a decision.
    let late = live.start().await;
    let late_code = live.approve(&late, "Sub-Late", gmail("tre@gmail.com"));
    let mut lock = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM external_sign_ins FOR UPDATE")
        .fetch_all(&mut *lock)
        .await
        .unwrap();
    let blocked = async {
        let started = Instant::now();
        let answer = live.complete(&late, &late_code).await;
        (answer, started.elapsed())
    };
    let unlock = async {
        tokio::time::sleep(Duration::from_millis(3600)).await;
        lock.commit().await.unwrap();
    };
    let (((status, _), took), ()) = tokio::join!(blocked, unlock);
    assert_eq!(status, 503);
    assert!(took < budget, "{took:?}");
    assert_eq!(live.issuer.token_hits.load(Ordering::SeqCst), 0);

    // Google: no answer within its own three seconds.
    *live.issuer.hold.lock().unwrap() = Some(Arc::new(Notify::new()));
    let started = Instant::now();
    let (status, body) = live.sign_in("Sub-Slow", gmail("cham@gmail.com")).await;
    let took = started.elapsed();
    assert_eq!(
        (status, &body["error"]["code"]),
        (503, &json!("dependency_unavailable"))
    );
    assert!(
        took >= Duration::from_millis(2900) && took < budget,
        "{took:?}"
    );
    assert_eq!(accounts(&pool).await, 0);
}

#[sqlx::test(migrator = "vink_identity::persistence::MIGRATOR")]
async fn another_os_user_is_refused_on_every_google_route(pool: PgPool) {
    let uid = std::fs::metadata(std::env::temp_dir()).unwrap().uid();
    let live = Live::new(pool.clone(), Some(uid.wrapping_add(4242))).await;
    for path in [START, COMPLETE, LINK, CANCEL] {
        let (status, body) = live.json(path, json!({})).await;
        assert_eq!(status, 401, "{path}");
        assert_eq!(body["error"]["code"], "caller_unauthenticated", "{path}");
    }
    let started: i64 = sqlx::query_scalar("SELECT count(*) FROM external_sign_ins")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(started, 0);
}
