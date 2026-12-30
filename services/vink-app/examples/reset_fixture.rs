//! Loopback-only reset qualification. Never linked into serve-api.
use std::{
    env,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
};
use vink_app::{
    application::Vink,
    http::{AppState, api_router},
    identity::{IdentityClient, NoAuthority},
    persistence::PgStore,
};

#[tokio::main]
async fn main() {
    let bind: SocketAddr = env::var("VINK_BIND").unwrap().parse().unwrap();
    assert!(bind.ip().is_loopback());
    let url = env::var("DATABASE_URL").unwrap();
    let options = url
        .parse::<sqlx::postgres::PgConnectOptions>()
        .expect("database options");
    assert!(matches!(
        options.get_host(),
        "localhost" | "127.0.0.1" | "::1"
    ));
    assert!(options.get_database() == Some("vink_verify_api_app"));
    let pool = sqlx::postgres::PgPoolOptions::new().connect_lazy_with(options);
    let socket = PathBuf::from(env::var_os("VINK_IDENTITY_SOCKET").unwrap());
    let uid = env::var("VINK_IDENTITY_SERVER_UID")
        .unwrap()
        .parse()
        .unwrap();
    let state = AppState::new(
        Vink::new(PgStore::new(pool)),
        Arc::new(NoAuthority),
        &format!("http://{bind}"),
        Path::new("target/site"),
    )
    .with_sign_in(Some(IdentityClient::new(socket, uid)))
    .for_password_recovery_fixture();
    axum::serve(
        tokio::net::TcpListener::bind(bind).await.unwrap(),
        api_router(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .unwrap();
}
