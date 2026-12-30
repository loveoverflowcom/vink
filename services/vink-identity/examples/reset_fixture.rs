//! Unix-socket reset qualification with the real store, session policy and local mail worker.
use std::{env, path::PathBuf, sync::Arc};
use tokio::sync::{Notify, watch};
use vink_identity::{
    accounts::AccountStore,
    authority::{Authority, MethodCapabilities},
    delivery::{DeliveryPolicy, Worker},
    email_code::Policy,
    http::{IdentityState, router},
    mail::LocalOutbox,
    server,
};

#[tokio::main]
async fn main() {
    let url = env::var("VINK_IDENTITY_DATABASE_URL").unwrap();
    let options = url
        .parse::<sqlx::postgres::PgConnectOptions>()
        .expect("database options");
    assert!(matches!(
        options.get_host(),
        "localhost" | "127.0.0.1" | "::1"
    ));
    assert!(options.get_database() == Some("vink_verify_api_identity"));
    let pool = sqlx::postgres::PgPoolOptions::new().connect_lazy_with(options);
    let wake = Arc::new(Notify::new());
    let outbox = PathBuf::from(env::var_os("VINK_IDENTITY_LOCAL_OUTBOX").unwrap());
    let worker = Worker::new(
        pool.clone(),
        Arc::new(LocalOutbox::open(&outbox).unwrap()),
        DeliveryPolicy::default(),
        wake.clone(),
    );
    let authority = Authority::new_native(
        AccountStore::new(pool.clone(), Policy::default(), wake),
        MethodCapabilities {
            password: true,
            email_code: true,
        },
    );
    let socket = PathBuf::from(env::var_os("VINK_IDENTITY_SOCKET").unwrap());
    let (listener, bound) = server::bind(&socket).unwrap();
    let state = IdentityState::new(pool, authority, Some(rustix::process::geteuid().as_raw()))
        .for_password_recovery_fixture();
    let (_stop, stopped) = watch::channel(false);
    tokio::spawn(worker.run(stopped));
    server::serve(
        listener,
        bound,
        router(state),
        vink_identity::runtime::shutdown_signal(),
    )
    .await;
}
