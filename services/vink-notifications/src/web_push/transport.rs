//! The only Web Push HTTP boundary. The socket consumes a policy-checked numeric address.

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Bytes;
use axum::http::{HeaderMap, Request, StatusCode, header};
use http_body_util::Full;
use hyper_util::rt::TokioIo;
use time::{Duration, OffsetDateTime};
use tokio::net::TcpStream;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::Instant;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::{ClientConfig, RootCertStore, pki_types::ServerName};
use url::{Host, Url};

use super::protocol::Keys;
use super::queue::{Call, Delivery, Outcome, Retry, RetryReason, Transport};

// Adding an origin requires browser/provider evidence for RFC 8292 restriction per contract r3.
pub(super) const VERIFIED_ROUTES: &[(&str, &[&str])] = &[];
const MAX_ADDRESSES: usize = 32;
const PROVIDER_LIMIT: usize = 2;

#[derive(Clone, Copy)]
pub(super) enum EndpointPolicy {
    Fixture,
    Verified(&'static [&'static str]),
}

impl EndpointPolicy {
    pub(super) fn endpoint(self, raw: &str) -> Option<Url> {
        if raw.len() > 2048 || !raw.starts_with("https://") {
            return None;
        }
        let endpoint = Url::parse(raw).ok()?;
        let Host::Domain(host) = endpoint.host()? else {
            return None;
        };
        let authority = raw["https://".len()..].split(['/', '?', '#']).next()?;
        let original_host = authority.strip_suffix(":443").unwrap_or(authority);
        if !original_host.eq_ignore_ascii_case(host) {
            return None;
        }
        let allowed = match self {
            Self::Fixture => host.ends_with(".invalid"),
            Self::Verified(hosts) => hosts.contains(&host),
        };
        (allowed
            && endpoint.username().is_empty()
            && endpoint.password().is_none()
            && endpoint.fragment().is_none()
            && endpoint.port().is_none()
            && !raw.contains('\\')
            && !raw
                .bytes()
                .any(|byte| byte.is_ascii_control() || byte == b' '))
        .then_some(endpoint)
    }
}

#[derive(Clone, Default)]
pub(super) struct KillSwitch(pub(super) Option<PathBuf>);

impl KillSwitch {
    pub(super) fn paused(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|path| match std::fs::symlink_metadata(path) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    !path.parent().is_some_and(|parent| parent.is_dir())
                }
                _ => true,
            })
    }
}

// Conservative unicast policy based on the IANA IPv4/IPv6 special-purpose
// registries. IPv6 translation/transition space is excluded along with local ranges.
fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !matches!(
                (a, b, c),
                (0 | 10 | 127 | 224..=255, _, _)
                    | (100, 64..=127, _)
                    | (169, 254, _)
                    | (172, 16..=31, _)
                    | (192, 0, 0 | 2)
                    | (192, 88, 99)
                    | (192, 168, _)
                    | (198, 18 | 19, _)
                    | (198, 51, 100)
                    | (203, 0, 113)
            )
        }
        IpAddr::V6(ip) => {
            let [a, b, ..] = ip.segments();
            (0x2000..=0x3fff).contains(&a)
                && !matches!(
                    (a, b),
                    (0x2001, 0..=0x1ff | 0xdb8) | (0x2002, _) | (0x3fff, 0..=0xfff)
                )
        }
    }
}

struct Response {
    status: StatusCode,
    headers: HeaderMap,
}

trait Wire: Send + Sync {
    fn resolve<'a>(&'a self, host: &'a str) -> Call<'a, Result<Vec<IpAddr>, RetryReason>>;
    fn post<'a>(
        &'a self,
        host: &'a str,
        address: SocketAddr,
        request: Request<Vec<u8>>,
    ) -> Call<'a, Result<Response, RetryReason>>;
}

struct Https(TlsConnector);

impl Https {
    fn new() -> Option<Self> {
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let config = ClientConfig::builder_with_provider(Arc::new(
            tokio_rustls::rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .ok()?
        .with_root_certificates(roots)
        .with_no_client_auth();
        Some(Self(TlsConnector::from(Arc::new(config))))
    }

    async fn exchange(
        &self,
        host: &str,
        address: SocketAddr,
        request: Request<Vec<u8>>,
    ) -> Option<Response> {
        let tcp = TcpStream::connect(address).await.ok()?;
        let name = ServerName::try_from(host.to_owned()).ok()?;
        let tls = self.0.connect(name, tcp).await.ok()?;
        let (mut sender, connection) = hyper::client::conn::http1::Builder::new()
            .max_headers(32)
            .handshake(TokioIo::new(tls))
            .await
            .ok()?;
        // Dropping the attempt, including on timeout, aborts the driver and closes the socket.
        let mut driver = JoinSet::new();
        driver.spawn(connection);
        let response = sender
            .send_request(request.map(|body| Full::new(Bytes::from(body))))
            .await
            .ok()?;
        let (parts, _) = response.into_parts();
        Some(Response {
            status: parts.status,
            headers: parts.headers,
        })
    }
}

impl Wire for Https {
    fn resolve<'a>(&'a self, host: &'a str) -> Call<'a, Result<Vec<IpAddr>, RetryReason>> {
        Box::pin(async move {
            let absolute_dns_name = format!("{host}.");
            tokio::net::lookup_host((absolute_dns_name.as_str(), 443))
                .await
                .map(|answers| {
                    answers
                        .take(MAX_ADDRESSES + 1)
                        .map(|address| address.ip())
                        .collect()
                })
                .map_err(|_| RetryReason::Network)
        })
    }

    fn post<'a>(
        &'a self,
        host: &'a str,
        address: SocketAddr,
        request: Request<Vec<u8>>,
    ) -> Call<'a, Result<Response, RetryReason>> {
        Box::pin(async move {
            self.exchange(host, address, request)
                .await
                .ok_or(RetryReason::Network)
        })
    }
}

/// Exercise the same envelope and egress policy in a local worker without DNS or sockets.
struct Synthetic;

impl Wire for Synthetic {
    fn resolve<'a>(&'a self, _: &'a str) -> Call<'a, Result<Vec<IpAddr>, RetryReason>> {
        Box::pin(async { Ok(vec![IpAddr::from([23, 200, 10, 2])]) })
    }

    fn post<'a>(
        &'a self,
        host: &'a str,
        _: SocketAddr,
        _: Request<Vec<u8>>,
    ) -> Call<'a, Result<Response, RetryReason>> {
        Box::pin(async move {
            let status = match host {
                "retry.invalid" => StatusCode::SERVICE_UNAVAILABLE,
                "expired.invalid" => StatusCode::GONE,
                "unauthorized.invalid" => StatusCode::UNAUTHORIZED,
                _ => StatusCode::CREATED,
            };
            Ok(Response {
                status,
                headers: HeaderMap::new(),
            })
        })
    }
}

pub(super) struct Provider {
    wire: Box<dyn Wire>,
    policy: EndpointPolicy,
    keys: Keys,
    limits: BTreeMap<&'static str, Semaphore>,
    kill: KillSwitch,
}

impl Provider {
    pub(super) fn new(keys: Keys, policy: EndpointPolicy, kill: KillSwitch) -> Option<Self> {
        match policy {
            EndpointPolicy::Fixture => Some(Self::with_wire(
                keys,
                policy,
                kill,
                Box::new(Synthetic),
                &["fixture"],
            )),
            EndpointPolicy::Verified(hosts) => Some(Self::with_wire(
                keys,
                policy,
                kill,
                Box::new(Https::new()?),
                hosts,
            )),
        }
    }

    fn with_wire(
        keys: Keys,
        policy: EndpointPolicy,
        kill: KillSwitch,
        wire: Box<dyn Wire>,
        providers: &[&'static str],
    ) -> Self {
        Self {
            wire,
            policy,
            keys,
            limits: providers
                .iter()
                .map(|&host| (host, Semaphore::new(PROVIDER_LIMIT)))
                .collect(),
            kill,
        }
    }

    async fn send_once(&self, delivery: Delivery<'_>) -> Result<Outcome, Outcome> {
        let start = Instant::now();
        let endpoint = self
            .policy
            .endpoint(&delivery.subscription.endpoint)
            .ok_or(Outcome::EndpointRefused)?;
        let host = endpoint.host_str().ok_or(Outcome::EndpointRefused)?;
        let lane = match self.policy {
            EndpointPolicy::Fixture => "fixture",
            EndpointPolicy::Verified(_) => host,
        };
        let _permit = self
            .limits
            .get(lane)
            .ok_or(Outcome::EndpointRefused)?
            .acquire()
            .await
            .map_err(|_| Outcome::ProviderConfiguration)?;
        if self.kill.paused() {
            return Err(RetryReason::Paused.into());
        }
        let answers = self.wire.resolve(host).await.map_err(Outcome::from)?;
        if answers.len() > MAX_ADDRESSES || answers.iter().any(|&ip| !public(ip)) {
            return Err(Outcome::EndpointRefused);
        }
        let address = answers
            .first()
            .ok_or_else(|| Outcome::from(RetryReason::Network))?;
        let ttl = std::time::Duration::from_secs(delivery.ttl_seconds.into())
            .saturating_sub(start.elapsed())
            .as_secs() as u32;
        if ttl == 0 {
            return Err(Outcome::Discard);
        }
        let now = OffsetDateTime::now_utc();
        let request = self.keys.request(&endpoint, &delivery, ttl, now)?;
        if self.kill.paused() {
            return Err(RetryReason::Paused.into());
        }
        let response = self
            .wire
            .post(host, SocketAddr::new(*address, 443), request)
            .await
            .map_err(Outcome::from)?;
        Ok(classify(response, OffsetDateTime::now_utc()))
    }
}

impl Transport for Provider {
    fn send<'a>(&'a self, delivery: Delivery<'a>) -> Call<'a, Outcome> {
        Box::pin(async move {
            match self.send_once(delivery).await {
                Ok(outcome) | Err(outcome) => outcome,
            }
        })
    }
}

fn classify(response: Response, now: OffsetDateTime) -> Outcome {
    let reason = match response.status.as_u16() {
        200..=299 => return Outcome::AcceptedByProvider,
        404 | 410 => return Outcome::InvalidBinding,
        401 | 403 => return Outcome::ProviderConfiguration,
        400 | 413 => return Outcome::MessageRejected,
        429 => RetryReason::RateLimited,
        408 => RetryReason::Timeout,
        500..=599 => RetryReason::ServerError,
        _ => return Outcome::EndpointRefused,
    };
    let retry_at = response.headers.get(header::RETRY_AFTER).and_then(|value| {
        let value = value.to_str().ok()?.trim();
        if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
            // Any delay beyond this program's TTL is terminal, including very large values.
            let count = value.parse::<i64>().unwrap_or(i64::MAX).min(301);
            return Some(now + Duration::seconds(count));
        }
        let date = httpdate::parse_http_date(value).ok()?;
        Some(OffsetDateTime::from(date))
    });
    Outcome::Retry(Retry {
        reason,
        not_before: retry_at,
    })
}

#[cfg(test)]
mod tests;
