use super::*;
use crate::web_push::bindings::{KeyWindow, Subscription};
use ring::{
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

struct FakeWire {
    addresses: Vec<IpAddr>,
    resolves: AtomicUsize,
    posts: Mutex<Vec<SocketAddr>>,
    status: StatusCode,
    release: Option<Semaphore>,
}

impl FakeWire {
    fn new(addresses: &[&str], status: StatusCode) -> Arc<Self> {
        Arc::new(Self {
            addresses: addresses
                .iter()
                .map(|value| value.parse().unwrap())
                .collect(),
            resolves: 0.into(),
            posts: Mutex::new(Vec::new()),
            status,
            release: None,
        })
    }
}

impl Wire for Arc<FakeWire> {
    fn resolve<'a>(&'a self, _: &'a str) -> Call<'a, Result<Vec<IpAddr>, RetryReason>> {
        self.resolves.fetch_add(1, Ordering::Relaxed);
        Box::pin(async { Ok(self.addresses.clone()) })
    }

    fn post<'a>(
        &'a self,
        host: &'a str,
        address: SocketAddr,
        request: Request<Vec<u8>>,
    ) -> Call<'a, Result<Response, RetryReason>> {
        assert_eq!(request.headers()[header::HOST], host);
        assert!(request.headers()[header::AUTHORIZATION].is_sensitive());
        self.posts.lock().unwrap().push(address);
        Box::pin(async {
            if let Some(gate) = &self.release {
                gate.acquire().await.unwrap().forget();
            }
            let mut headers = HeaderMap::new();
            headers.insert(
                header::LOCATION,
                "https://other.invalid/ignored".parse().unwrap(),
            );
            Ok(Response {
                status: self.status,
                headers,
            })
        })
    }
}

fn adapter(
    wire: Arc<FakeWire>,
    hosts: &'static [&'static str],
    kill: KillSwitch,
) -> (Provider, Vec<u8>) {
    let rng = SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
    let key =
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng).unwrap();
    let public = key.public_key().as_ref().to_vec();
    let window = KeyWindow {
        id: "slot".into(),
        public: public.clone(),
        opens: OffsetDateTime::UNIX_EPOCH,
        closes: OffsetDateTime::UNIX_EPOCH + Duration::days(1),
    };
    let keys = Keys::new(
        (&window, pkcs8.as_ref()),
        None,
        "mailto:fixture@example.invalid".into(),
    )
    .unwrap();
    (
        Provider::with_wire(
            keys,
            EndpointPolicy::Verified(hosts),
            kill,
            Box::new(wire),
            hosts,
        ),
        public,
    )
}

fn job(endpoint: &str, key: &[u8]) -> Delivery<'static> {
    Delivery {
        subscription: Subscription {
            endpoint: endpoint.into(),
            p256dh: key.into(),
            auth: vec![1; 16],
            expires_at: None,
            key_id: "slot".into(),
        },
        key_id: "slot",
        topic: "synthetic".into(),
        ttl_seconds: 12,
        payload: b"fixture",
    }
}

#[tokio::test]
async fn refuses_unapproved_origins_and_nonpublic_answers_before_connecting() {
    let probe = FakeWire::new(&["23.200.10.2"], StatusCode::CREATED);
    let (provider, key) = adapter(probe.clone(), &["fixture.invalid"], KillSwitch::default());
    for endpoint in [
        "http://fixture.invalid/x",
        "https://another.invalid/x",
        "https://fixture.invalid:444/x",
        "https://@fixture.invalid/x",
        "https:///fixture.invalid/x",
        "https://fixture.invalid/x#ignored",
    ] {
        assert!(matches!(
            provider.send(job(endpoint, &key)).await,
            Outcome::EndpointRefused
        ));
    }
    assert_eq!(probe.resolves.load(Ordering::Relaxed), 0);
    for blocked in [
        "127.0.0.1",
        "10.1.2.3",
        "100.64.0.1",
        "169.254.0.1",
        "192.0.2.1",
        "198.18.0.1",
        "224.0.0.1",
        "::",
        "::1",
        "::ffff:23.200.10.2",
        "fc00::1",
        "fe80::1",
        "2001:db8::1",
        "2002:1234::1",
        "3fff::1",
    ] {
        let probe = FakeWire::new(&["23.200.10.2", blocked], StatusCode::CREATED);
        let (provider, key) = adapter(probe.clone(), &["fixture.invalid"], KillSwitch::default());
        assert!(matches!(
            provider.send(job("https://fixture.invalid/x", &key)).await,
            Outcome::EndpointRefused
        ));
        assert_eq!(probe.resolves.load(Ordering::Relaxed), 1);
        assert!(probe.posts.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn posts_once_to_the_policy_checked_numeric_address_and_ignores_redirect() {
    for (answer, status) in [
        ("23.200.10.2", StatusCode::CREATED),
        ("2600:1234::1", StatusCode::FOUND),
    ] {
        let probe = FakeWire::new(&[answer], status);
        let (provider, key) = adapter(
            probe.clone(),
            &["fixture.invalid", "other.invalid"],
            KillSwitch::default(),
        );
        let outcome = provider.send(job("https://fixture.invalid/x", &key)).await;
        assert!(match status {
            StatusCode::CREATED => matches!(outcome, Outcome::AcceptedByProvider),
            _ => matches!(outcome, Outcome::EndpointRefused),
        });
        assert_eq!(probe.resolves.load(Ordering::Relaxed), 1);
        assert_eq!(
            *probe.posts.lock().unwrap(),
            [SocketAddr::new(answer.parse().unwrap(), 443)]
        );
    }
}

#[tokio::test]
async fn each_provider_has_its_own_concurrency_limit() {
    let mut probe = FakeWire::new(&["23.200.10.2"], StatusCode::CREATED);
    Arc::get_mut(&mut probe).unwrap().release = Some(Semaphore::new(0));
    let (provider, key) = adapter(
        probe.clone(),
        &["fixture.invalid", "other.invalid"],
        KillSwitch::default(),
    );
    let provider = Arc::new(provider);
    let mut tasks = JoinSet::new();
    for host in [
        "fixture.invalid",
        "fixture.invalid",
        "fixture.invalid",
        "other.invalid",
    ] {
        let job = job(&format!("https://{host}/x"), &key);
        let provider = provider.clone();
        tasks.spawn(async move { provider.send(job).await });
    }
    tokio::time::timeout(std::time::Duration::from_secs(1), async {
        while probe.posts.lock().unwrap().len() < 3 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(probe.posts.lock().unwrap().len(), 3);
    probe.release.as_ref().unwrap().add_permits(4);
    for _ in 0..4 {
        assert!(matches!(
            tasks.join_next().await.unwrap().unwrap(),
            Outcome::AcceptedByProvider
        ));
    }
    assert_eq!(probe.posts.lock().unwrap().len(), 4);
}

#[test]
fn separates_provider_statuses_and_parses_retry_after_without_provider_data_in_outcomes() {
    let now = time::macros::datetime!(2026-12-09 10:05 UTC);
    let reply = |status, header: &str| {
        let mut headers = HeaderMap::new();
        headers.insert(header::RETRY_AFTER, header.parse().unwrap());
        classify(
            Response {
                status: StatusCode::from_u16(status).unwrap(),
                headers,
            },
            now,
        )
    };
    assert!(matches!(reply(204, ""), Outcome::AcceptedByProvider));
    assert!(matches!(reply(400, ""), Outcome::MessageRejected));
    for status in [401, 403] {
        assert!(matches!(reply(status, ""), Outcome::ProviderConfiguration));
    }
    for status in [404, 410] {
        assert!(matches!(reply(status, ""), Outcome::InvalidBinding));
    }
    assert!(matches!(reply(429, "11"), Outcome::Retry(Retry {
        reason: RetryReason::RateLimited, not_before: Some(at),
    }) if at == now + Duration::seconds(11)));
    assert!(
        matches!(reply(503, "Wed, 09 Dec 2026 10:05:15 GMT"), Outcome::Retry(Retry {
        reason: RetryReason::ServerError, not_before: Some(at),
    }) if at == now + Duration::seconds(15))
    );
    assert!(matches!(
        reply(408, "bad"),
        Outcome::Retry(Retry {
            reason: RetryReason::Timeout,
            not_before: None,
        })
    ));
    assert!(
        matches!(reply(429, "999999999999999999999999"), Outcome::Retry(Retry {
        not_before: Some(at), ..
    }) if at > now + Duration::seconds(300))
    );
}

#[tokio::test]
async fn kill_file_stops_before_dns_and_allows_later_attempts() {
    let path = std::env::temp_dir().join(format!("vink-939-kill-{}", uuid::Uuid::now_v7()));
    std::fs::File::create(&path).unwrap();
    let probe = FakeWire::new(&["23.200.10.2"], StatusCode::CREATED);
    let (provider, key) = adapter(
        probe.clone(),
        &["fixture.invalid"],
        KillSwitch(Some(path.clone())),
    );
    let outcome = provider.send(job("https://fixture.invalid/x", &key)).await;
    std::fs::remove_file(path).unwrap();
    assert!(matches!(
        outcome,
        Outcome::Retry(Retry {
            reason: RetryReason::Paused,
            ..
        })
    ));
    assert_eq!(probe.resolves.load(Ordering::Relaxed), 0);
    assert!(probe.posts.lock().unwrap().is_empty());
    assert!(matches!(
        provider.send(job("https://fixture.invalid/x", &key)).await,
        Outcome::AcceptedByProvider
    ));
}

// A closed loopback transport fixture exercises TLS on the real socket implementation.
// Policy refusal and address pinning are tested separately with FakeWire above.
#[tokio::test]
async fn socket_http_requires_tls_with_the_original_hostname() {
    use hyper::server::conn::http1;
    use std::convert::Infallible;
    use tokio::net::TcpListener;
    use tokio_rustls::TlsAcceptor;
    use tokio_rustls::rustls::{
        ServerConfig, crypto::ring::default_provider, pki_types::PrivatePkcs8KeyDer,
    };

    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(vec!["fixture.invalid".into()]).unwrap();
    let cert = cert.der().clone();
    let key = PrivatePkcs8KeyDer::from(signing_key.serialize_der()).into();
    let mut roots = RootCertStore::empty();
    roots.add(cert.clone()).unwrap();
    let client = ClientConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let client = Https(TlsConnector::from(Arc::new(client)));
    let server = ServerConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(server));
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let pinned = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let tls = acceptor.accept(stream).await.unwrap();
        let respond =
            hyper::service::service_fn(|request: Request<hyper::body::Incoming>| async move {
                assert_eq!(request.uri(), "/fixture");
                assert_eq!(request.headers()[header::HOST], "fixture.invalid");
                Ok::<_, Infallible>(
                    axum::http::Response::builder()
                        .status(StatusCode::CREATED)
                        .body(Full::new(Bytes::new()))
                        .unwrap(),
                )
            });
        // The client drops the connection once it has the response head.
        let _ = http1::Builder::new()
            .serve_connection(TokioIo::new(tls), respond)
            .await;
        let (stream, _) = listener.accept().await.unwrap();
        assert!(acceptor.accept(stream).await.is_err());
    });
    let request = || {
        Request::post("/fixture")
            .header(header::HOST, "fixture.invalid")
            .header(header::CONNECTION, "close")
            .body(vec![])
            .unwrap()
    };
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        let response = client
            .exchange("fixture.invalid", pinned, request())
            .await
            .unwrap();
        assert_eq!(response.status, StatusCode::CREATED);
        assert!(
            client
                .exchange("wrong.invalid", pinned, request())
                .await
                .is_none()
        );
        server.await.unwrap();
    })
    .await
    .unwrap();
}
