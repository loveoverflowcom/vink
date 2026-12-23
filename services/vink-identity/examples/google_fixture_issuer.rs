//! Runs the fixture OIDC issuer as its own process, so the real `vink-app` and `vink-identity`
//! (`--features google-fixture`) can complete Google sign-ins without reaching Google (#1243).
//! Prints one JSON line with its loopback origin and the client settings it accepts, then serves
//! until it is stopped. `cargo xtask verify api live --scenario google-sign-in` builds and drives
//! it. Verification only: an example is never packaged with a service.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::Notify;

#[path = "../tests/support/google_issuer.rs"]
mod google_issuer;
use google_issuer::{CLIENT_ID, Issuer, REDIRECT_URI, SECRET};

async fn approve(State(issuer): State<Arc<Issuer>>, Json(request): Json<Value>) -> Json<Value> {
    let text = |key: &str| request[key].as_str().unwrap_or_default();
    let code = issuer.approve(
        text("code_challenge"),
        text("nonce"),
        text("sub"),
        &request["facts"],
    );
    Json(json!({ "code": code }))
}

async fn hold(State(issuer): State<Arc<Issuer>>) {
    *issuer.hold.lock().unwrap() = Some(Arc::new(Notify::new()));
}

async fn release(State(issuer): State<Arc<Issuer>>) {
    if let Some(hold) = issuer.hold.lock().unwrap().take() {
        hold.notify_waiters();
    }
}

async fn token_hits(State(issuer): State<Arc<Issuer>>) -> Json<Value> {
    Json(json!({ "token_hits": issuer.token_hits.load(Ordering::SeqCst) }))
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let issuer = Issuer::generate();
    let app = issuer.router().merge(
        Router::new()
            .route("/approve", post(approve))
            .route("/hold", post(hold))
            .route("/release", post(release))
            .route("/token-hits", get(token_hits))
            .with_state(issuer.clone()),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ready = json!({
        "port": listener.local_addr().unwrap().port(),
        "client_id": CLIENT_ID,
        "client_secret": SECRET,
        "redirect_uri": REDIRECT_URI,
    });
    println!("{ready}");
    axum::serve(listener, app).await.unwrap();
}
