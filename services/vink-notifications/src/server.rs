//! The Unix sockets and their accept loop (T-07 CHOICE-21 A). The same code serves the ingest
//! socket (App relay) and the inbox socket (App Gateway); each socket gets its own router and
//! its own caller check in `http`. Filesystem validation, stale-socket replacement and
//! inode-pinned removal come from [`vink_unix_socket`]; services do not import each other.
//!
//! Each connection is HTTP/1.1 through hyper with a header-read timeout, so a peer that stalls
//! before finishing its request head is closed instead of holding the server open. The peer's OS
//! user is attached to every request as [`ConnectInfo<Peer>`]. Shutdown first removes the socket
//! file while the listener still holds it (so its inode cannot have been reused by a successor),
//! then stops accepting, lets open requests finish for a bounded grace period and closes the rest.

use std::path::Path;
use std::time::Duration;

use axum::Router;
use axum::extract::connect_info::ConnectInfo;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::watch;
use tokio::task::JoinSet;
use tower::ServiceExt;
use vink_unix_socket::RemoveOutcome;
pub use vink_unix_socket::SocketError;

/// The OS user of the process on the other end of a connection, from `SO_PEERCRED`. It is the
/// only evidence of a caller: no header, body field or address counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peer {
    pub uid: Option<u32>,
}

/// A peer must send its whole request head within this time.
pub const HEADER_TIMEOUT: Duration = Duration::from_secs(2);
/// How long shutdown waits for open requests before closing them.
pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);

/// The socket file this process created, identified by device and inode.
#[derive(Debug)]
pub struct BoundSocket(vink_unix_socket::BoundSocket);

impl BoundSocket {
    /// Removes the socket only if the path still holds the file this process bound; a successor
    /// that replaced it keeps its socket. Call it while the listener is open: once it is closed the
    /// filesystem may give a successor's socket the same inode.
    pub fn remove(&self) {
        match self.0.remove() {
            RemoveOutcome::Removed | RemoveOutcome::AlreadyAbsent => {}
            RemoveOutcome::ReplacedBySuccessor => {
                tracing::info!("socket path now belongs to another instance; left in place");
            }
            RemoveOutcome::Failed(error) => {
                tracing::warn!(%error, "cannot remove the socket");
            }
        }
    }
}

/// Checks the directory, replaces only a socket nobody listens on, binds with mode `0660`.
/// The directory may grant group search (`x`) and read, never group write or anything to others.
pub fn bind(path: &Path) -> Result<(UnixListener, BoundSocket), SocketError> {
    let bound = vink_unix_socket::bind(path)?;
    if bound.replaced_stale {
        tracing::warn!(socket = %path.display(), "replacing a stale socket");
    }
    let listener = UnixListener::from_std(bound.listener).map_err(|error| {
        let _ = bound.bound.remove();
        SocketError::Unavailable(format!("cannot bind {}: {error}", path.display()))
    })?;
    Ok((listener, BoundSocket(bound.bound)))
}

/// Serves `router` until `shutdown` resolves, then removes the socket, stops accepting and drains
/// open connections for at most [`SHUTDOWN_GRACE`].
pub async fn serve(
    listener: UnixListener,
    bound: BoundSocket,
    router: Router,
    shutdown: impl Future<Output = ()>,
) {
    serve_with_timeouts(
        listener,
        bound,
        router,
        shutdown,
        HEADER_TIMEOUT,
        SHUTDOWN_GRACE,
    )
    .await;
}

async fn serve_with_timeouts(
    listener: UnixListener,
    bound: BoundSocket,
    router: Router,
    shutdown: impl Future<Output = ()>,
    header_timeout: Duration,
    shutdown_grace: Duration,
) {
    let (closing, _) = watch::channel(false);
    let mut connections = JoinSet::new();
    let mut shutdown = std::pin::pin!(shutdown);
    loop {
        tokio::select! {
            () = &mut shutdown => break,
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => {
                    connections.spawn(connection(
                        stream,
                        router.clone(),
                        closing.subscribe(),
                        header_timeout,
                    ));
                }
                Err(error) => {
                    tracing::warn!(%error, "accept failed");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            },
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
        }
    }
    bound.remove();
    drop(listener);
    let _ = closing.send(true);
    let drained = tokio::time::timeout(shutdown_grace, async {
        while connections.join_next().await.is_some() {}
    })
    .await;
    if drained.is_err() {
        tracing::warn!(
            open = connections.len(),
            "closing connections still open after the shutdown grace period"
        );
        connections.abort_all();
        while connections.join_next().await.is_some() {}
    }
}

async fn connection(
    stream: UnixStream,
    router: Router,
    mut closing: watch::Receiver<bool>,
    header_timeout: Duration,
) {
    let peer = Peer {
        uid: stream.peer_cred().ok().map(|cred| cred.uid()),
    };
    let service = hyper::service::service_fn(move |mut request: hyper::Request<_>| {
        request.extensions_mut().insert(ConnectInfo(peer));
        router.clone().oneshot(request)
    });
    let mut builder = http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        .header_read_timeout(header_timeout);
    let connection = builder.serve_connection(TokioIo::new(stream), service);
    let mut connection = std::pin::pin!(connection);
    tokio::select! {
        result = connection.as_mut() => {
            if let Err(error) = result {
                tracing::debug!(%error, "connection closed with an error");
            }
        }
        _ = closing.changed() => {
            connection.as_mut().graceful_shutdown();
            let _ = connection.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::path::PathBuf;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::sync::Notify;

    /// A private temporary directory with a short path (Unix socket paths are limited).
    fn private_dir(name: &str, mode: u32) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vink-nt-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
        dir
    }

    #[tokio::test]
    async fn directory_must_not_be_open_to_others_or_group_writable() {
        for mode in [0o755, 0o770, 0o701] {
            let dir = private_dir(&format!("mode{mode:o}"), mode);
            let result = bind(&dir.join("s.sock"));
            assert!(
                matches!(result, Err(SocketError::Unsuitable(_))),
                "{mode:o}"
            );
            std::fs::remove_dir_all(&dir).unwrap();
        }
        let dir = private_dir("mode750", 0o750);
        let (_listener, bound) = bind(&dir.join("s.sock")).unwrap();
        let mode = std::fs::metadata(dir.join("s.sock"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o660);
        bound.remove();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn only_a_stale_socket_is_replaced() {
        let dir = private_dir("stale", 0o700);
        let path = dir.join("s.sock");

        let (live, _bound) = bind(&path).unwrap();
        assert!(
            matches!(bind(&path), Err(SocketError::Unavailable(m)) if m.contains("already serving"))
        );
        drop(live); // the file stays, nobody listens: stale
        let (_again, bound) = bind(&path).unwrap();
        bound.remove();
        assert!(!path.exists());

        std::fs::write(&path, "data").unwrap();
        assert!(matches!(bind(&path), Err(SocketError::Unsuitable(_))));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "data");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The real accept loop with real peer credentials: the configured user reaches the contract
    /// on its own scope only, any other configuration refuses the same process (T-07).
    #[tokio::test]
    async fn the_peer_user_from_the_kernel_decides_who_may_call() {
        use axum::body::Bytes;
        use http_body_util::{BodyExt, Full};
        use hyper_util::rt::TokioIo;

        for (caller, expected) in [
            (true, StatusCode::BAD_REQUEST),
            (false, StatusCode::UNAUTHORIZED),
        ] {
            let dir = private_dir(&format!("peer{caller}"), 0o700);
            let path = dir.join("i.sock");
            let (listener, bound) = bind(&path).unwrap();
            let own_uid = std::fs::metadata(&path).unwrap().uid();
            let allowed = if caller {
                own_uid
            } else {
                own_uid.wrapping_add(1)
            };
            let pool =
                crate::persistence::lazy_pool("postgres://nobody:unused@127.0.0.1:1/none").unwrap();
            let router = crate::http::router(crate::http::NotificationState::new(
                pool,
                crate::http::Scope::Ingest,
                Some(allowed),
            ));
            let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
            let server = tokio::spawn(serve(listener, bound, router, async {
                let _ = stopped.await;
            }));
            let stream = UnixStream::connect(&path).await.unwrap();
            let (mut sender, connection) =
                hyper::client::conn::http1::handshake(TokioIo::new(stream))
                    .await
                    .unwrap();
            let driver = tokio::spawn(connection);
            let request = hyper::Request::post("/v1/ingest")
                .header("host", "notifications")
                .body(Full::new(Bytes::from_static(b"{\"events\":7}")))
                .unwrap();
            let response = sender.send_request(request).await.unwrap();
            assert_eq!(response.status(), expected, "caller configured: {caller}");
            let body = response.into_body().collect().await.unwrap().to_bytes();
            let code = if caller {
                "invalid_request"
            } else {
                "caller_unauthenticated"
            };
            assert!(String::from_utf8_lossy(&body).contains(code));
            drop(sender);
            driver.abort();
            let _ = stop.send(());
            server.await.unwrap();
            assert!(!path.exists(), "shutdown removes the socket");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// Separate ingest and inbox sockets isolate routes and negotiate Protobuf refusals over real
    /// Unix domain sockets.
    #[tokio::test]
    async fn separate_scopes_isolate_routes_and_negotiate_protobuf_over_real_sockets() {
        use axum::body::Bytes;
        use http_body_util::{BodyExt, Full};
        use hyper_util::rt::TokioIo;
        use prost::Message as _;

        let dir = private_dir("scopes", 0o700);
        let inbox_path = dir.join("inbox.sock");
        let (listener, bound) = bind(&inbox_path).unwrap();
        let own_uid = std::fs::metadata(&inbox_path).unwrap().uid();
        let pool =
            crate::persistence::lazy_pool("postgres://nobody:unused@127.0.0.1:1/none").unwrap();
        let router = crate::http::router(crate::http::NotificationState::new(
            pool,
            crate::http::Scope::Inbox,
            Some(own_uid),
        ));
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(serve(listener, bound, router, async {
            let _ = stopped.await;
        }));

        let stream = UnixStream::connect(&inbox_path).await.unwrap();
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .unwrap();
        let driver = tokio::spawn(connection);

        // Ingest route does not exist on the inbox socket -> 404 unknown_route in Protobuf.
        let req = hyper::Request::post("/v1/ingest")
            .header("host", "notifications")
            .header("accept", "application/protobuf")
            .body(Full::new(Bytes::new()))
            .unwrap();
        let resp = sender.send_request(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            resp.headers().get("content-type").unwrap(),
            "application/protobuf"
        );
        let err = crate::proto::common_pb::ErrorEnvelope::decode(
            resp.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(err.error.unwrap().code, "unknown_route");

        drop(sender);
        driver.abort();
        let _ = stop.send(());
        server.await.unwrap();
        assert!(!inbox_path.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn removal_spares_a_successor_socket() {
        let dir = private_dir("successor", 0o700);
        let path = dir.join("s.sock");
        let (_first, first_bound) = bind(&path).unwrap();
        // While the first listener is still open, something else replaces the path.
        std::fs::remove_file(&path).unwrap();
        let (_second, second_bound) = bind(&path).unwrap();
        first_bound.remove();
        assert!(
            path.exists(),
            "the first instance removed its successor's socket"
        );
        second_bound.remove();
        assert!(!path.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn shutdown_drains_in_flight_request_and_spares_successor_socket() {
        let dir = private_dir("drain", 0o700);
        let path = dir.join("nt.sock");
        let (listener, bound) = bind(&path).unwrap();

        let entered = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let entered_route = entered.clone();
        let release_route = release.clone();
        let router = Router::new().route(
            "/slow",
            axum::routing::get(move || {
                let entered = entered_route.clone();
                let release = release_route.clone();
                async move {
                    entered.notify_one();
                    release.notified().await;
                    "drained-ok"
                }
            }),
        );
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(serve_with_timeouts(
            listener,
            bound,
            router,
            async {
                let _ = stopped.await;
            },
            Duration::from_secs(2),
            Duration::from_secs(2),
        ));

        let mut client = UnixStream::connect(&path).await.unwrap();
        client
            .write_all(b"GET /slow HTTP/1.1\r\nHost: notifications\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        entered.notified().await;

        std::fs::remove_file(&path).unwrap();
        let (_successor_listener, successor_bound) = bind(&path).unwrap();

        let _ = stop.send(());
        tokio::time::sleep(Duration::from_millis(30)).await;
        release.notify_one();

        let mut response = Vec::new();
        client.read_to_end(&mut response).await.unwrap();
        let text = String::from_utf8_lossy(&response);
        assert!(
            text.contains("200 OK") && text.contains("drained-ok"),
            "{text}"
        );

        server.await.unwrap();
        assert!(path.exists(), "shutdown spared successor socket");
        successor_bound.remove();
        assert!(!path.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn header_timeout_closes_stalled_peer_and_grace_period_aborts_wedged_connection() {
        let dir = private_dir("timeouts", 0o700);
        let path = dir.join("nt.sock");
        let (listener, bound) = bind(&path).unwrap();
        let router = Router::new().route(
            "/wedged",
            axum::routing::get(|| async { std::future::pending::<&'static str>().await }),
        );
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(serve_with_timeouts(
            listener,
            bound,
            router,
            async {
                let _ = stopped.await;
            },
            Duration::from_millis(120),
            Duration::from_millis(120),
        ));

        let mut stalled = UnixStream::connect(&path).await.unwrap();
        stalled
            .write_all(b"GET /wedged HTTP/1.1\r\nHost: notifications\r\n")
            .await
            .unwrap();
        let mut buf = Vec::new();
        tokio::time::timeout(Duration::from_secs(2), stalled.read_to_end(&mut buf))
            .await
            .expect("stalled connection closed by header_read_timeout")
            .unwrap();

        let mut wedged = UnixStream::connect(&path).await.unwrap();
        wedged
            .write_all(b"GET /wedged HTTP/1.1\r\nHost: notifications\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(30)).await;
        let _ = stop.send(());
        tokio::time::timeout(Duration::from_secs(2), server)
            .await
            .expect("server terminated after shutdown grace period")
            .unwrap();
        assert!(!path.exists(), "socket removed on shutdown");
        drop(wedged);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
