//! Fixture OIDC issuer on loopback (#1242, #1243). It signs its own ES256 tokens and, like Google's
//! token endpoint, binds each single-use code to the client, the redirect URI and the PKCE
//! verifier. Shared by `tests/postgres/google_rpc.rs` (in process) and
//! `examples/google_fixture_issuer.rs` (its own process, for the real binaries). It lives under
//! `tests/`, so no library, server binary or default build contains it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::Url;
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::Notify;
use uuid::Uuid;

pub const CLIENT_ID: &str = "vink-test.apps.googleusercontent.com";
pub const SECRET: &str = "fixture-client-secret";
pub const REDIRECT_URI: &str = "https://vink.example/api/v1/auth/google/callback";

/// What the issuer knows about one authorization code.
struct Grant {
    code_challenge: String,
    claims: Value,
}

pub struct Issuer {
    key: EcdsaKeyPair,
    grants: Mutex<HashMap<String, Grant>>,
    pub token_hits: AtomicUsize,
    /// While set, the token endpoint holds every request until notified.
    pub hold: Mutex<Option<Arc<Notify>>>,
}

impl Issuer {
    pub fn generate() -> Arc<Self> {
        let rng = SystemRandom::new();
        let alg = &ECDSA_P256_SHA256_FIXED_SIGNING;
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(alg, &rng).unwrap();
        Arc::new(Self {
            key: EcdsaKeyPair::from_pkcs8(alg, pkcs8.as_ref(), &rng).unwrap(),
            grants: Mutex::new(HashMap::new()),
            token_hits: AtomicUsize::new(0),
            hold: Mutex::new(None),
        })
    }

    /// The token and JWKS endpoints.
    pub fn router(self: &Arc<Self>) -> Router {
        Router::new()
            .route("/token", post(token))
            .route("/jwks", get(jwks))
            .with_state(self.clone())
    }

    /// The user approves at Google: returns the code of the callback. `facts` adds or replaces
    /// claims of the ID token.
    pub fn approve(&self, code_challenge: &str, nonce: &str, sub: &str, facts: &Value) -> String {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let mut claims = json!({
            "iss": "https://accounts.google.com", "aud": CLIENT_ID, "azp": CLIENT_ID,
            "iat": now, "exp": now + 300, "nonce": nonce, "sub": sub,
        });
        for (key, value) in facts.as_object().unwrap() {
            claims[key] = value.clone();
        }
        let code = format!("code-{}", Uuid::now_v7());
        let grant = Grant {
            code_challenge: code_challenge.to_owned(),
            claims,
        };
        self.grants.lock().unwrap().insert(code.clone(), grant);
        code
    }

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
