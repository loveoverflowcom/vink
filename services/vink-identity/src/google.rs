//! Google OIDC adapter for `vink-identity` (PR 3, #1242 / VDR-AUTH-GOOGLE-SIGN-IN@r1):
//! static Google endpoints, validated `VINK_IDENTITY_GOOGLE_*` settings, private secret file
//! reading (`O_NONBLOCK` + `fstat` mode `0600`), bounded concurrency (`8`, fail-fast), shared 3 s
//! I/O budget across token exchange and JWKS refresh, adapter-owned JWKS cache (`#1242 CHOICE-01`
//! Option B), and strict ID token verification via `jsonwebtoken` (`ring`).
//!
//! No network call runs at startup; Google outages never affect password or email-code sign-in.
//! Secrets, codes, verifiers, nonces, raw tokens, `sub` and emails never enter `Debug`, logs or
//! error variants.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::File;
use std::io::Read as _;
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use jsonwebtoken::jwk::{AlgorithmParameters, EllipticCurve, Jwk, KeyAlgorithm, PublicKeyUse};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use reqwest::header::{AGE, CACHE_CONTROL, EXPIRES};
use reqwest::{Client, Response, StatusCode, Url};
use serde::Deserialize;
use serde_json::Value;
use subtle::ConstantTimeEq as _;
use tokio::sync::{Mutex, OwnedSemaphorePermit, RwLock, Semaphore};

use crate::email_code::EmailAddress;
use crate::external::{
    ExternalProvider, OAuthNonce, OAuthState, PkceVerifier, ProviderSubject, VerifiedExternalClaims,
};

pub const GOOGLE_AUTHORIZE_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const GOOGLE_TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";
pub const GOOGLE_JWKS_ENDPOINT: &str = "https://www.googleapis.com/oauth2/v3/certs";
pub const GOOGLE_CALLBACK_PATH: &str = "/api/v1/auth/google/callback";

const GOOGLE_ISSUERS: [&str; 2] = ["https://accounts.google.com", "accounts.google.com"];
/// Shared wall-clock budget for Google token exchange + JWKS refresh, inside Identity's 5 s write
/// deadline and App's 4.5 s write timeout.
pub const GOOGLE_IO_BUDGET: Duration = Duration::from_secs(3);
/// Cap simultaneous in-flight Google flows so a Google outage cannot starve password/OTP auth.
pub const GOOGLE_MAX_CONCURRENCY: usize = 8;
/// An unknown `kid` reloads a still-fresh key set at most once per minute.
const JWKS_REFRESH_COOLDOWN: Duration = Duration::from_secs(60);
/// After a failed key download, sign-ins share that failure instead of each asking Google again.
const JWKS_FAILURE_BACKOFF: Duration = Duration::from_secs(5);
/// A download cut short with less budget than this says nothing about Google's health.
const JWKS_FAILURE_MIN_BUDGET: Duration = Duration::from_secs(1);
const MAX_JWKS_CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_TOKEN_RESPONSE_BYTES: usize = 16 * 1024;
const MAX_JWKS_BYTES: usize = 64 * 1024;
const MAX_ID_TOKEN_BYTES: usize = 8 * 1024;
const MAX_CLIENT_SECRET_BYTES: u64 = 1024;
const CLOCK_SKEW_SECONDS: i64 = 30;
const MIN_RSA_MODULUS_BITS: usize = 2048;

#[derive(Clone, PartialEq, Eq)]
pub struct GoogleSettings {
    /// Deployment realm bound to the secret document. Local outbox uses a plain fixture file.
    pub realm: Option<String>,
    pub client_id: String,
    pub client_secret_file: PathBuf,
    pub redirect_uri: String,
    pub proxy: Option<String>,
}

impl fmt::Debug for GoogleSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GoogleSettings")
            .field("configured", &true)
            .field("proxy_configured", &self.proxy.is_some())
            .finish_non_exhaustive()
    }
}

/// Sanitized outcome of Google token exchange and ID token verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoogleError {
    /// Signature, header, issuer, audience, `azp`, expiry, `iat`, nonce, `sub` or token shape failed
    /// verification. The sign-in is already consumed and must close without entering T2.
    InvalidToken,
    /// Google timed out, returned 5xx/network/TLS error or refused our own client credentials,
    /// JWKS is expired/unavailable, a refresh cooldown blocked refetching, or the concurrency cap
    /// is saturated.
    Unavailable,
}

/// Holds one slot of [`GoogleOidc`]'s concurrency limiter for the duration of a callback flow.
pub(crate) struct GooglePermit(#[allow(dead_code)] OwnedSemaphorePermit);

pub type Clock = Arc<dyn Fn() -> SystemTime + Send + Sync>;

#[derive(Clone)]
pub struct GoogleOidc {
    inner: Arc<Inner>,
}

struct Inner {
    settings: GoogleSettings,
    token_endpoint: Url,
    jwks_endpoint: Url,
    http: Client,
    io_budget: Duration,
    concurrency: Arc<Semaphore>,
    jwks: RwLock<JwksCache>,
    refresh_lock: Mutex<()>,
    clock: Clock,
}

#[derive(Default)]
struct JwksCache {
    keys: HashMap<String, CachedKey>,
    expires_at: Option<SystemTime>,
    last_forced_refresh: Option<SystemTime>,
    last_failed_refresh: Option<SystemTime>,
}

#[derive(Clone)]
enum CachedKey {
    Usable {
        alg: Algorithm,
        key: DecodingKey,
    },
    /// Duplicate `kid` in the JWKS payload: fail closed for that `kid`.
    Ambiguous,
}

/// No `Debug`: it holds the raw ID token.
#[derive(Deserialize)]
struct TokenResponse {
    id_token: String,
}

#[derive(Deserialize)]
struct TokenErrorResponse {
    error: String,
}

/// Keys stay raw here so one entry this service cannot read never discards the whole set.
#[derive(Deserialize)]
struct RawJwks {
    keys: Vec<Value>,
}

#[derive(Deserialize)]
struct RawJwtHeader {
    #[serde(default)]
    jku: Option<Value>,
    #[serde(default)]
    x5u: Option<Value>,
    #[serde(default)]
    jwk: Option<Value>,
    #[serde(default)]
    x5c: Option<Value>,
    #[serde(default)]
    x5t: Option<Value>,
    #[serde(default, rename = "x5t#S256")]
    x5t_s256: Option<Value>,
    /// RFC 7515 §4.1.11: a verifier must refuse critical extensions it does not implement.
    #[serde(default)]
    crit: Option<Value>,
}

#[derive(Deserialize)]
struct IdTokenClaims {
    iss: String,
    aud: Value,
    #[serde(default)]
    azp: Option<Value>,
    exp: Value,
    iat: Value,
    #[serde(default)]
    nbf: Option<Value>,
    nonce: Value,
    sub: Value,
    #[serde(default)]
    email: Option<Value>,
    #[serde(default)]
    email_verified: Option<Value>,
    #[serde(default)]
    hd: Option<Value>,
}

impl fmt::Debug for GoogleOidc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GoogleOidc")
            .field("io_budget", &self.inner.io_budget)
            .field("max_concurrency", &GOOGLE_MAX_CONCURRENCY)
            .finish_non_exhaustive()
    }
}

impl GoogleOidc {
    /// Production constructor: enforces fixed Google HTTPS endpoints, exact callback path, TLS,
    /// HTTP/1.1, no redirects, no implicit proxy and a private `0600` client secret file.
    pub fn new(settings: GoogleSettings) -> Result<Self, &'static str> {
        Self::build(
            settings,
            Url::parse(GOOGLE_TOKEN_ENDPOINT).expect("fixed Google token URL"),
            Url::parse(GOOGLE_JWKS_ENDPOINT).expect("fixed Google JWKS URL"),
            true,
            GOOGLE_IO_BUDGET,
            GOOGLE_MAX_CONCURRENCY,
            Arc::new(SystemTime::now),
        )
    }

    /// Points token exchange and JWKS at a loopback fixture issuer over plain HTTP or HTTPS.
    /// Default builds omit this constructor and refuse fixture issuer env vars.
    #[cfg(any(test, feature = "google-fixture"))]
    pub fn for_fixture_issuer(
        settings: GoogleSettings,
        token_endpoint: Url,
        jwks_endpoint: Url,
        io_budget: Duration,
        max_concurrency: usize,
        clock: Clock,
    ) -> Result<Self, &'static str> {
        validate_fixture_endpoint(token_endpoint.as_str())?;
        validate_fixture_endpoint(jwks_endpoint.as_str())?;
        Self::build(
            settings,
            token_endpoint,
            jwks_endpoint,
            false,
            io_budget,
            max_concurrency,
            clock,
        )
    }

    fn build(
        settings: GoogleSettings,
        token_endpoint: Url,
        jwks_endpoint: Url,
        https_only: bool,
        io_budget: Duration,
        max_concurrency: usize,
        clock: Clock,
    ) -> Result<Self, &'static str> {
        if settings.client_id.is_empty()
            || settings.client_id.len() > 256
            || settings
                .client_id
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
        {
            return Err("client_id must be a non-empty identifier without whitespace");
        }
        validate_redirect_uri(&settings.redirect_uri, https_only)?;
        if https_only && settings.proxy.is_none() {
            return Err("Google HTTPS requires a CONNECT proxy");
        }
        settings.read_secret()?;
        if max_concurrency == 0 || io_budget.is_zero() {
            return Err("invalid Google OIDC limits");
        }
        let mut builder = Client::builder()
            .user_agent(concat!("vink-identity/", env!("CARGO_PKG_VERSION")))
            .no_proxy()
            .https_only(https_only)
            .http1_only()
            .redirect(reqwest::redirect::Policy::none())
            .connection_verbose(false)
            .connect_timeout(io_budget)
            .timeout(io_budget);
        if let Some(raw) = &settings.proxy {
            let proxy = validate_proxy_url(raw)?;
            builder =
                builder.proxy(reqwest::Proxy::https(proxy).map_err(|_| "invalid HTTPS proxy")?);
        }
        let http = builder
            .build()
            .map_err(|_| "cannot initialize Google HTTPS client")?;
        Ok(Self {
            inner: Arc::new(Inner {
                settings,
                token_endpoint,
                jwks_endpoint,
                http,
                io_budget,
                concurrency: Arc::new(Semaphore::new(max_concurrency)),
                jwks: RwLock::new(JwksCache::default()),
                refresh_lock: Mutex::new(()),
                clock,
            }),
        })
    }

    /// Fail-fast concurrency slot acquired before T1 so a saturated Google adapter answers `503`
    /// without consuming the user's sign-in handle.
    pub(crate) fn try_acquire(&self) -> Result<GooglePermit, GoogleError> {
        self.inner
            .concurrency
            .clone()
            .try_acquire_owned()
            .map(GooglePermit)
            .map_err(|_| GoogleError::Unavailable)
    }

    /// Builds the fixed Authorization Code + PKCE `S256` URL with `scope=openid email`.
    /// Never includes `code_verifier` or `access_type=offline`.
    pub fn authorize_url(
        &self,
        state: &OAuthState,
        nonce: &OAuthNonce,
        verifier: &PkceVerifier,
    ) -> String {
        let mut url = Url::parse(GOOGLE_AUTHORIZE_ENDPOINT).expect("fixed Google authorize URL");
        url.query_pairs_mut()
            .append_pair("client_id", &self.inner.settings.client_id)
            .append_pair("redirect_uri", &self.inner.settings.redirect_uri)
            .append_pair("response_type", "code")
            .append_pair("scope", "openid email")
            .append_pair("state", state.expose())
            .append_pair("nonce", nonce.expose())
            .append_pair("code_challenge", &verifier.s256_challenge())
            .append_pair("code_challenge_method", "S256");
        url.into()
    }

    /// Exchanges `code` once over TLS with PKCE `verifier`, then verifies the returned ID token
    /// against the cached/refreshed Google JWKS within a single shared I/O budget that also ends at
    /// the caller's `cutoff`. Drops all tokens immediately after extracting
    /// [`VerifiedExternalClaims`].
    pub async fn exchange_and_verify(
        &self,
        code: &str,
        verifier: &PkceVerifier,
        expected_nonce: &OAuthNonce,
        cutoff: Instant,
    ) -> Result<VerifiedExternalClaims, GoogleError> {
        let deadline = cutoff.min(Instant::now() + self.inner.io_budget);
        let id_token = self.exchange_code(code, verifier, deadline).await?;
        let result = self
            .verify_id_token(&id_token, expected_nonce, deadline)
            .await;
        if result == Err(GoogleError::InvalidToken) {
            tracing::warn!("google id token was refused");
        }
        result
    }

    async fn exchange_code(
        &self,
        code: &str,
        verifier: &PkceVerifier,
        deadline: Instant,
    ) -> Result<String, GoogleError> {
        let remaining = remaining_budget(deadline)?;
        let secret = self.inner.settings.read_secret().map_err(|reason| {
            // `reason` is fixed text. Startup accepted this file, so a rotation broke it.
            tracing::error!(reason, "google client secret was refused");
            GoogleError::Unavailable
        })?;
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", self.inner.settings.redirect_uri.as_str()),
            ("client_id", self.inner.settings.client_id.as_str()),
            ("client_secret", secret.as_str()),
            ("code_verifier", verifier.expose()),
        ];
        let request = self
            .inner
            .http
            .post(self.inner.token_endpoint.clone())
            .form(&form)
            .send();
        let Ok(Ok(response)) = tokio::time::timeout(remaining, request).await else {
            tracing::warn!("google token endpoint is unreachable");
            return Err(GoogleError::Unavailable);
        };
        let status = response.status();
        if !status.is_success() {
            // Only `invalid_grant` means this code is unusable. Refused client credentials, a
            // redirect or an outage is a dependency failure, not a stale sign-in.
            let stale_code = status == StatusCode::BAD_REQUEST
                && read_bounded(response, MAX_TOKEN_RESPONSE_BYTES, deadline)
                    .await
                    .ok()
                    .and_then(|body| serde_json::from_slice::<TokenErrorResponse>(&body).ok())
                    .is_some_and(|body| body.error == "invalid_grant");
            tracing::warn!(
                status = status.as_u16(),
                stale_code,
                "google token endpoint refused the exchange"
            );
            return Err(if stale_code {
                GoogleError::InvalidToken
            } else {
                GoogleError::Unavailable
            });
        }
        let body = read_bounded(response, MAX_TOKEN_RESPONSE_BYTES, deadline).await?;
        let parsed: TokenResponse =
            serde_json::from_slice(&body).map_err(|_| GoogleError::Unavailable)?;
        if parsed.id_token.is_empty() || parsed.id_token.len() > MAX_ID_TOKEN_BYTES {
            return Err(GoogleError::InvalidToken);
        }
        Ok(parsed.id_token)
    }

    pub(crate) async fn verify_id_token(
        &self,
        token: &str,
        expected_nonce: &OAuthNonce,
        deadline: Instant,
    ) -> Result<VerifiedExternalClaims, GoogleError> {
        if token.is_empty() || token.len() > MAX_ID_TOKEN_BYTES || token.split('.').count() != 3 {
            return Err(GoogleError::InvalidToken);
        }
        reject_unsupported_headers(token)?;
        let header = decode_header(token).map_err(|_| GoogleError::InvalidToken)?;
        if !matches!(header.alg, Algorithm::RS256 | Algorithm::ES256) {
            return Err(GoogleError::InvalidToken);
        }
        let kid = header
            .kid
            .as_deref()
            .filter(|kid| !kid.is_empty() && kid.len() <= 256)
            .ok_or(GoogleError::InvalidToken)?;

        let decoding_key = self.resolve_signing_key(kid, header.alg, deadline).await?;

        let mut validation = Validation::new(header.alg);
        validation.validate_exp = false;
        validation.validate_nbf = false;
        validation.validate_aud = false;
        validation.required_spec_claims.clear();
        let data = decode::<IdTokenClaims>(token, &decoding_key, &validation)
            .map_err(|_| GoogleError::InvalidToken)?;

        let now = self.now_unix_seconds()?;
        verify_claims(
            &data.claims,
            &self.inner.settings.client_id,
            expected_nonce,
            now,
        )
    }

    async fn resolve_signing_key(
        &self,
        kid: &str,
        alg: Algorithm,
        deadline: Instant,
    ) -> Result<DecodingKey, GoogleError> {
        let now = (self.inner.clock)();
        {
            let cache = self.inner.jwks.read().await;
            if let Some(result) = lookup_fresh_key(&cache, kid, alg, now) {
                return result;
            }
        }

        // Single-flight refresh bounded by the caller's remaining Google I/O budget.
        let remaining = remaining_budget(deadline)?;
        let _guard = tokio::time::timeout(remaining, self.inner.refresh_lock.lock())
            .await
            .map_err(|_| GoogleError::Unavailable)?;

        let now = (self.inner.clock)();
        let cache_fresh = {
            let cache = self.inner.jwks.read().await;
            if let Some(result) = lookup_fresh_key(&cache, kid, alg, now) {
                return result;
            }
            if !cooled_down(cache.last_failed_refresh, JWKS_FAILURE_BACKOFF, now) {
                return Err(GoogleError::Unavailable);
            }
            let cache_fresh = cache.expires_at.is_some_and(|exp| now < exp);
            if cache_fresh && !cooled_down(cache.last_forced_refresh, JWKS_REFRESH_COOLDOWN, now) {
                return Err(GoogleError::Unavailable);
            }
            cache_fresh
        };
        if cache_fresh {
            // Recorded before the request, so a cancelled or failed download still counts.
            self.inner.jwks.write().await.last_forced_refresh = Some(now);
        }

        let budget = remaining_budget(deadline)?;
        match self.fetch_jwks(deadline, now).await {
            Ok((keys, expires_at)) => {
                let key = match keys.get(kid) {
                    Some(CachedKey::Usable { alg: key_alg, key }) if *key_alg == alg => {
                        Ok(key.clone())
                    }
                    Some(CachedKey::Usable { .. } | CachedKey::Ambiguous) | None => {
                        Err(GoogleError::InvalidToken)
                    }
                };
                let mut cache = self.inner.jwks.write().await;
                cache.keys = keys;
                cache.expires_at = expires_at;
                cache.last_failed_refresh = None;
                key
            }
            Err(error) => {
                tracing::warn!("google signing keys are unavailable");
                if budget >= JWKS_FAILURE_MIN_BUDGET || remaining_budget(deadline).is_ok() {
                    self.inner.jwks.write().await.last_failed_refresh = Some((self.inner.clock)());
                }
                Err(error)
            }
        }
    }

    async fn fetch_jwks(
        &self,
        deadline: Instant,
        now: SystemTime,
    ) -> Result<(HashMap<String, CachedKey>, Option<SystemTime>), GoogleError> {
        let remaining = remaining_budget(deadline)?;
        let request = self.inner.http.get(self.inner.jwks_endpoint.clone()).send();
        let response = tokio::time::timeout(remaining, request)
            .await
            .map_err(|_| GoogleError::Unavailable)?
            .map_err(|_| GoogleError::Unavailable)?;
        let status = response.status();
        if !status.is_success() {
            return Err(GoogleError::Unavailable);
        }
        let ttl = jwks_cache_ttl(response.headers(), now);
        let body = read_bounded(response, MAX_JWKS_BYTES, deadline).await?;
        let set: RawJwks = serde_json::from_slice(&body).map_err(|_| GoogleError::Unavailable)?;
        let keys = build_key_map(set);
        // A set without one usable key must not replace keys that still verify.
        if !keys
            .values()
            .any(|key| matches!(key, CachedKey::Usable { .. }))
        {
            return Err(GoogleError::Unavailable);
        }
        let expires_at = if ttl.is_zero() {
            None
        } else {
            now.checked_add(ttl)
        };
        Ok((keys, expires_at))
    }

    fn now_unix_seconds(&self) -> Result<i64, GoogleError> {
        let duration = (self.inner.clock)()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| GoogleError::Unavailable)?;
        i64::try_from(duration.as_secs()).map_err(|_| GoogleError::Unavailable)
    }
}

fn remaining_budget(deadline: Instant) -> Result<Duration, GoogleError> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        Err(GoogleError::Unavailable)
    } else {
        Ok(remaining)
    }
}

async fn read_bounded(
    mut response: Response,
    limit: usize,
    deadline: Instant,
) -> Result<Vec<u8>, GoogleError> {
    let mut body = Vec::new();
    loop {
        let remaining = remaining_budget(deadline)?;
        let chunk = tokio::time::timeout(remaining, response.chunk())
            .await
            .map_err(|_| GoogleError::Unavailable)?
            .map_err(|_| GoogleError::Unavailable)?;
        let Some(chunk) = chunk else {
            return Ok(body);
        };
        if chunk.len() > limit - body.len() {
            return Err(GoogleError::Unavailable);
        }
        body.extend_from_slice(&chunk);
    }
}

fn lookup_fresh_key(
    cache: &JwksCache,
    kid: &str,
    alg: Algorithm,
    now: SystemTime,
) -> Option<Result<DecodingKey, GoogleError>> {
    if !cache.expires_at.is_some_and(|exp| now < exp) {
        return None;
    }
    match cache.keys.get(kid)? {
        CachedKey::Usable { alg: key_alg, key } if *key_alg == alg => Some(Ok(key.clone())),
        CachedKey::Usable { .. } | CachedKey::Ambiguous => Some(Err(GoogleError::InvalidToken)),
    }
}

/// A clock that moved backwards counts as elapsed: it must not block a refresh until it catches up.
fn cooled_down(last: Option<SystemTime>, wait: Duration, now: SystemTime) -> bool {
    last.is_none_or(|last| {
        now.duration_since(last)
            .map_or(true, |elapsed| elapsed >= wait)
    })
}

/// Remaining freshness of a JWKS response: `max-age` less `Age`, else `Expires`, capped at one day.
/// Anything missing, contradictory or forbidding storage is zero, so the set serves one sign-in.
fn jwks_cache_ttl(headers: &reqwest::header::HeaderMap, now: SystemTime) -> Duration {
    let mut max_age = None;
    for raw in headers.get_all(CACHE_CONTROL) {
        let Ok(raw) = raw.to_str() else {
            return Duration::ZERO;
        };
        for directive in raw.split(',').map(str::trim) {
            let (name, value) = directive.split_once('=').unwrap_or((directive, ""));
            let name = name.trim();
            if name.eq_ignore_ascii_case("no-store") || name.eq_ignore_ascii_case("no-cache") {
                return Duration::ZERO;
            }
            if name.eq_ignore_ascii_case("max-age") {
                let value = value.trim().trim_matches('"');
                if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Duration::ZERO;
                }
                let secs = value.parse::<u64>().unwrap_or(u64::MAX);
                max_age = Some(max_age.map_or(secs, |seen: u64| seen.min(secs)));
            }
        }
    }
    if let Some(max_age) = max_age {
        let age = match headers.get(AGE) {
            None => 0,
            Some(raw) => match raw.to_str().ok().and_then(|raw| raw.trim().parse().ok()) {
                Some(age) => age,
                None => return Duration::ZERO,
            },
        };
        return Duration::from_secs(max_age.saturating_sub(age)).min(MAX_JWKS_CACHE_TTL);
    }
    headers
        .get(EXPIRES)
        .and_then(|raw| raw.to_str().ok())
        .and_then(|raw| httpdate::parse_http_date(raw.trim()).ok())
        .and_then(|expires| expires.duration_since(now).ok())
        .unwrap_or(Duration::ZERO)
        .min(MAX_JWKS_CACHE_TTL)
}

/// Reads each key on its own: an unknown key type, curve or algorithm is skipped, and a `kid`
/// that appears more than once is unusable whatever the other entry holds.
fn build_key_map(set: RawJwks) -> HashMap<String, CachedKey> {
    let mut seen = HashSet::new();
    let mut keys = HashMap::new();
    for raw in set.keys {
        let Some(kid) = raw
            .get("kid")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty() && id.len() <= 256)
            .map(str::to_owned)
        else {
            continue;
        };
        if !seen.insert(kid.clone()) {
            keys.insert(kid, CachedKey::Ambiguous);
            continue;
        }
        if let Some(key) = usable_key(raw) {
            keys.insert(kid, key);
        }
    }
    keys
}

fn usable_key(raw: Value) -> Option<CachedKey> {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    let jwk: Jwk = serde_json::from_value(raw).ok()?;
    if jwk
        .common
        .public_key_use
        .as_ref()
        .is_some_and(|key_use| *key_use != PublicKeyUse::Signature)
    {
        return None;
    }
    let (alg, declared) = match &jwk.algorithm {
        AlgorithmParameters::RSA(rsa) => {
            let modulus = URL_SAFE_NO_PAD.decode(&rsa.n).ok()?;
            if modulus_bits(&modulus) < MIN_RSA_MODULUS_BITS {
                return None;
            }
            (Algorithm::RS256, KeyAlgorithm::RS256)
        }
        AlgorithmParameters::EllipticCurve(ec) if ec.curve == EllipticCurve::P256 => {
            (Algorithm::ES256, KeyAlgorithm::ES256)
        }
        _ => return None,
    };
    if jwk.common.key_algorithm.is_some_and(|alg| alg != declared) {
        return None;
    }
    let key = DecodingKey::from_jwk(&jwk).ok()?;
    Some(CachedKey::Usable { alg, key })
}

/// Bit length of a big-endian modulus; leading zero bytes do not count as key strength.
fn modulus_bits(modulus: &[u8]) -> usize {
    match modulus.iter().position(|byte| *byte != 0) {
        Some(first) => (modulus.len() - first) * 8 - modulus[first].leading_zeros() as usize,
        None => 0,
    }
}

/// Rejects JWT headers that try to inject a key or key URL (`jku`, `x5u`, `jwk`, `x5c`, `x5t`) or
/// demand an extension (`crit`).
fn reject_unsupported_headers(token: &str) -> Result<(), GoogleError> {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    let Some((header_b64, _)) = token.split_once('.') else {
        return Err(GoogleError::InvalidToken);
    };
    let header_bytes = URL_SAFE_NO_PAD
        .decode(header_b64)
        .map_err(|_| GoogleError::InvalidToken)?;
    let raw: RawJwtHeader =
        serde_json::from_slice(&header_bytes).map_err(|_| GoogleError::InvalidToken)?;
    if raw.jku.is_some()
        || raw.x5u.is_some()
        || raw.jwk.is_some()
        || raw.x5c.is_some()
        || raw.x5t.is_some()
        || raw.x5t_s256.is_some()
        || raw.crit.is_some()
    {
        return Err(GoogleError::InvalidToken);
    }
    Ok(())
}

fn verify_claims(
    claims: &IdTokenClaims,
    client_id: &str,
    expected_nonce: &OAuthNonce,
    now_secs: i64,
) -> Result<VerifiedExternalClaims, GoogleError> {
    if !GOOGLE_ISSUERS.contains(&claims.iss.as_str()) {
        return Err(GoogleError::InvalidToken);
    }
    let aud_ok = match &claims.aud {
        Value::String(aud) => aud == client_id,
        Value::Array(items) => items.len() == 1 && items[0].as_str() == Some(client_id),
        _ => false,
    };
    if !aud_ok {
        return Err(GoogleError::InvalidToken);
    }
    if let Some(azp) = &claims.azp
        && azp.as_str() != Some(client_id)
    {
        return Err(GoogleError::InvalidToken);
    }
    let exp = claims.exp.as_i64().ok_or(GoogleError::InvalidToken)?;
    let iat = claims.iat.as_i64().ok_or(GoogleError::InvalidToken)?;
    if exp <= now_secs.saturating_sub(CLOCK_SKEW_SECONDS) {
        return Err(GoogleError::InvalidToken);
    }
    if iat > now_secs.saturating_add(CLOCK_SKEW_SECONDS) || iat > exp {
        return Err(GoogleError::InvalidToken);
    }
    if let Some(nbf_val) = &claims.nbf {
        let nbf = nbf_val.as_i64().ok_or(GoogleError::InvalidToken)?;
        if nbf > now_secs.saturating_add(CLOCK_SKEW_SECONDS) {
            return Err(GoogleError::InvalidToken);
        }
    }
    let nonce = claims.nonce.as_str().ok_or(GoogleError::InvalidToken)?;
    if !bool::from(nonce.as_bytes().ct_eq(expected_nonce.expose().as_bytes())) {
        return Err(GoogleError::InvalidToken);
    }
    let raw_sub = claims.sub.as_str().ok_or(GoogleError::InvalidToken)?;
    let subject = ProviderSubject::parse(raw_sub).ok_or(GoogleError::InvalidToken)?;
    // Rule 1 matches an already-linked `sub` without examining email; Rules 2–5 require
    // `email_verified` to be JSON boolean `true` and a valid parsed mailbox.
    let email = claims
        .email
        .as_ref()
        .and_then(Value::as_str)
        .and_then(EmailAddress::parse);
    let email_verified = matches!(claims.email_verified, Some(Value::Bool(true)));
    let hosted_domain = claims
        .hd
        .as_ref()
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(VerifiedExternalClaims {
        provider: ExternalProvider::Google,
        subject,
        email,
        email_verified,
        hosted_domain,
    })
}

#[cfg(any(test, feature = "google-fixture"))]
pub(crate) fn validate_fixture_endpoint(raw: &str) -> Result<Url, &'static str> {
    if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("fixture issuer URL must not contain whitespace or control characters");
    }
    let url = Url::parse(raw).map_err(|_| "fixture issuer URL must be a valid URL")?;
    let loopback = match url.host_str() {
        Some(host) if host.eq_ignore_ascii_case("localhost") => true,
        Some(host) => {
            host.parse::<std::net::Ipv4Addr>()
                .is_ok_and(|ip| ip.is_loopback())
                || host
                    .strip_prefix('[')
                    .and_then(|s| s.strip_suffix(']'))
                    .and_then(|s| s.parse::<std::net::Ipv6Addr>().ok())
                    .is_some_and(|ip| ip.is_loopback())
        }
        None => false,
    };
    if !matches!(url.scheme(), "http" | "https")
        || !loopback
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(
            "fixture issuer URL must use http(s) on loopback without userinfo, query or fragment",
        );
    }
    Ok(url)
}

pub(crate) fn validate_redirect_uri(raw: &str, https_only: bool) -> Result<Url, &'static str> {
    if raw.contains('*') || raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("redirect URI must be an exact URL without wildcards");
    }
    let url = Url::parse(raw).map_err(|_| "redirect URI must be a valid URL")?;
    let scheme_ok = if https_only {
        url.scheme() == "https"
    } else {
        matches!(url.scheme(), "https" | "http")
    };
    if !scheme_ok
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != GOOGLE_CALLBACK_PATH
        // Google compares the string we send, so accept only the form a URL parser leaves alone.
        || url.as_str() != raw
    {
        return Err(
            "redirect URI must use https://<host>/api/v1/auth/google/callback in canonical form without userinfo, query or fragment",
        );
    }
    Ok(url)
}

pub(crate) fn validate_proxy_url(raw: &str) -> Result<Url, &'static str> {
    let proxy = Url::parse(raw).map_err(|_| "proxy must be http://host:port")?;
    if proxy.scheme() != "http"
        || proxy.host_str().is_none()
        || proxy.port_or_known_default().is_none_or(|port| port == 0)
        || !proxy.username().is_empty()
        || proxy.password().is_some()
        || proxy.path() != "/"
        || proxy.query().is_some()
        || proxy.fragment().is_some()
    {
        return Err("proxy must be http://host:port without credentials, path, query or fragment");
    }
    Ok(proxy)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeploymentSecret {
    realm: String,
    client_id: String,
    redirect_uri: String,
    client_secret: String,
}

impl GoogleSettings {
    // Validate the complete binding on the same read as the secret, including after atomic rotation.
    fn read_secret(&self) -> Result<String, &'static str> {
        let raw = read_client_secret(&self.client_secret_file)?;
        let secret = if let Some(expected) = &self.realm {
            let doc: DeploymentSecret =
                serde_json::from_str(&raw).map_err(|_| "invalid Google client secret document")?;
            if doc.realm != *expected
                || doc.client_id != self.client_id
                || doc.redirect_uri != self.redirect_uri
            {
                return Err("Google client secret does not match deployment");
            }
            doc.client_secret
        } else {
            if raw.starts_with('{') {
                return Err("deployment credentials are not accepted with local outbox");
            }
            raw.trim_end_matches(['\r', '\n']).to_owned()
        };
        if secret.len() > MAX_CLIENT_SECRET_BYTES as usize
            || secret.is_empty()
            || secret.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err("Google client secret must be one non-empty value");
        }
        Ok(secret)
    }
}

/// Reads the client secret via the same file descriptor validated for `0600` regular-file mode,
/// preventing rename races and hangs on accidental named pipes.
fn read_client_secret(path: &Path) -> Result<String, &'static str> {
    read_opened_secret(open_client_secret(path)?)
}

fn open_client_secret(path: &Path) -> Result<File, &'static str> {
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
        .map_err(|_| "Google client secret file is not readable")
}

fn read_opened_secret(file: File) -> Result<String, &'static str> {
    let meta = file
        .metadata()
        .map_err(|_| "Google client secret file metadata unavailable")?;
    if !meta.is_file()
        || meta.mode() & 0o7777 != 0o600
        || meta.uid() != rustix::process::geteuid().as_raw()
        // Zero links: rotation renamed a new file over this one after it was opened.
        || meta.nlink() > 1
    {
        return Err("Google client secret must be an Identity-owned regular file (chmod 600)");
    }
    const MAX_DOCUMENT_BYTES: u64 = 4096;
    let mut raw = String::new();
    file.take(MAX_DOCUMENT_BYTES + 1)
        .read_to_string(&mut raw)
        .map_err(|_| "cannot read Google client secret file")?;
    if raw.len() > MAX_DOCUMENT_BYTES as usize {
        return Err("Google client secret file too large");
    }
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::os::unix::fs::PermissionsExt as _;
    use std::sync::Mutex as StdMutex;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    use axum::Router;
    use axum::body::Bytes;
    use axum::extract::State;
    use axum::http::HeaderMap;
    use axum::response::{IntoResponse, Response as AxumResponse};
    use axum::routing::{any, get, post};
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use ring::rand::SystemRandom;
    use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
    use serde_json::json;
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;

    use super::*;

    const CLIENT_ID: &str = "vink-test-client.apps.googleusercontent.com";
    const REDIRECT_URI: &str = "https://vink.example/api/v1/auth/google/callback";
    const FAKE_SECRET: &str = "GOCSPX-do-not-print-secret";
    const NOW: i64 = 1_766_400_000;
    const FRESH: &str = "public, max-age=300";

    // RS256 vectors signed once with throwaway OpenSSL keys (never stored): claims of
    // `base_claims("rs256-vector-nonce", NOW)`.
    const RS256_NONCE: &str = "rs256-vector-nonce";
    const RSA_2048_N: &str = "r-KQbpn2yjDSvcbLUSf-Ohfd9MfoUnoMpAe_YhfIvogJHylyZLuw8FakOraI-wy92sJ-uOG570MvIUn1eb1Gp22GMnQCzH7uHxeWRV9UFesC2Z_YoynUo4qsr9ntEJ-tLSF1n3GAh9lCkO7ILglfYW9LS9nIIp6jQXDutgZX-ucwBRkRtdf41LL6dEE1uwjwCwGYQUOnJlS8zjOXtXrWQmdJigdCNoOHLLqXdn7nZhPD9QzdvYwYRHmC18x8BafA696kIeGUfErfLdyMV6zzGcVGY35m0BfBIW9K0Yh7IAezGW1-V5dfOSlIub0qInyTJiHAy4vy-nETpjyw-T4HKw";
    const RSA_2048_TOKEN: &str = "eyJhbGciOiJSUzI1NiIsImtpZCI6InJzYS0yMDQ4IiwidHlwIjoiSldUIn0.eyJpc3MiOiJodHRwczovL2FjY291bnRzLmdvb2dsZS5jb20iLCJhdWQiOiJ2aW5rLXRlc3QtY2xpZW50LmFwcHMuZ29vZ2xldXNlcmNvbnRlbnQuY29tIiwiYXpwIjoidmluay10ZXN0LWNsaWVudC5hcHBzLmdvb2dsZXVzZXJjb250ZW50LmNvbSIsImV4cCI6MTc2NjQwMDMwMCwiaWF0IjoxNzY2Mzk5OTk1LCJub25jZSI6InJzMjU2LXZlY3Rvci1ub25jZSIsInN1YiI6IjEwOTg3NjU0MzIxMENhc2VTZW5zaXRpdmUiLCJlbWFpbCI6InRhYy5naWFAZ21haWwuY29tIiwiZW1haWxfdmVyaWZpZWQiOnRydWV9.o3HKGVUJP9qwhG-PhKAQbycGCZG-A2e45LNlXmphmMqwsYfFWZ72uiADXT7MZUGAc6hR4vS26Sk70SDZsrWMqsXOCGXiKoKULZYJsnUKT4z2j_iGf9ze1q-YGGn7lYzD3VBM6eJ05xj8x4VkTGb7u_q4Vw5Jtk2WlGN1Mr5qt7meatCKnZrKsR1Yx1UfPEU1XMjfYazz6NY8fwafGGetCER3eVyl9ugffEAKVs3zzoG57eYTjPnWu9LcoE364fb3S-r0AVggTSq-0KpAytvJxy4IfOJ3VdofjcRa1RnWqE9os9rR_xpNEXC3vj3EN2zUCDIGcizEr-FiAWBk7fJlmw";
    const RSA_1024_N: &str = "vzoKMjltHiMrYzZ6YUBYuCFoJ0WfOJc3nzlYV5rlAmGuiGVJTy6fQk7T5Czj4JCdp7r9G4Gkzhq61G6nsbQ-e_glnZT4wT8QyL2u_LvG_Xiu6plJU1d4wGWD_49ZYmRht3-OQU17hEGVD_99GROKQq-k9uWSk3EDTjaLEtDFhFM";
    const RSA_1024_TOKEN: &str = "eyJhbGciOiJSUzI1NiIsImtpZCI6InJzYS0xMDI0IiwidHlwIjoiSldUIn0.eyJpc3MiOiJodHRwczovL2FjY291bnRzLmdvb2dsZS5jb20iLCJhdWQiOiJ2aW5rLXRlc3QtY2xpZW50LmFwcHMuZ29vZ2xldXNlcmNvbnRlbnQuY29tIiwiYXpwIjoidmluay10ZXN0LWNsaWVudC5hcHBzLmdvb2dsZXVzZXJjb250ZW50LmNvbSIsImV4cCI6MTc2NjQwMDMwMCwiaWF0IjoxNzY2Mzk5OTk1LCJub25jZSI6InJzMjU2LXZlY3Rvci1ub25jZSIsInN1YiI6IjEwOTg3NjU0MzIxMENhc2VTZW5zaXRpdmUiLCJlbWFpbCI6InRhYy5naWFAZ21haWwuY29tIiwiZW1haWxfdmVyaWZpZWQiOnRydWV9.D6gNHDJjVgKxVnvWnHZ2YbuWuvaYAhkAZLQpzF9Czd0GIo3BFw7ZN5mESHdgRwk8p9XTOHHSGsYSzJSi22sWrMTVcUanstZJoUSsaWpmDEXW16C4I0NHMnFoUjYBifz1Hly2iewgVyU6DoynchFkdAnwOM-JwprnXmIEHC_KLxU";

    struct Scratch {
        dir: PathBuf,
        secret: PathBuf,
    }

    impl Scratch {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("vink-google-{}", uuid::Uuid::now_v7()));
            std::fs::create_dir(&dir).unwrap();
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
            let secret = dir.join("client_secret");
            std::fs::write(&secret, format!("{FAKE_SECRET}\n")).unwrap();
            std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600)).unwrap();
            Self { dir, secret }
        }

        fn settings(&self) -> GoogleSettings {
            GoogleSettings {
                realm: None,
                client_id: CLIENT_ID.into(),
                client_secret_file: self.secret.clone(),
                redirect_uri: REDIRECT_URI.into(),
                proxy: Some("http://127.0.0.1:9".into()),
            }
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    struct Es256Key {
        pair: EcdsaKeyPair,
        kid: String,
        jwk: Value,
    }

    impl Es256Key {
        fn generate(kid: &str) -> Self {
            let rng = SystemRandom::new();
            let alg = &ECDSA_P256_SHA256_FIXED_SIGNING;
            let pkcs8 = EcdsaKeyPair::generate_pkcs8(alg, &rng).unwrap();
            let pair = EcdsaKeyPair::from_pkcs8(alg, pkcs8.as_ref(), &rng).unwrap();
            let point = pair.public_key().as_ref();
            assert_eq!((point.len(), point[0]), (65, 0x04));
            let jwk = json!({
                "kty": "EC",
                "crv": "P-256",
                "use": "sig",
                "alg": "ES256",
                "kid": kid,
                "x": URL_SAFE_NO_PAD.encode(&point[1..33]),
                "y": URL_SAFE_NO_PAD.encode(&point[33..65]),
            });
            Self {
                pair,
                kid: kid.into(),
                jwk,
            }
        }

        fn sign_with(&self, header: &Value, claims: &Value) -> String {
            let input = format!("{}.{}", segment(header), segment(claims));
            let signature = self
                .pair
                .sign(&SystemRandom::new(), input.as_bytes())
                .unwrap();
            format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature.as_ref()))
        }

        fn sign(&self, claims: &Value) -> String {
            self.sign_with(&json!({ "alg": "ES256", "kid": self.kid }), claims)
        }
    }

    fn segment(value: &Value) -> String {
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(value).unwrap())
    }

    fn rsa_jwk(kid: &str, n: &str) -> Value {
        json!({ "kty": "RSA", "use": "sig", "alg": "RS256", "kid": kid, "n": n, "e": "AQAB" })
    }

    fn base_claims(nonce: &str, now_secs: i64) -> Value {
        json!({
            "iss": "https://accounts.google.com",
            "aud": CLIENT_ID,
            "azp": CLIENT_ID,
            "exp": now_secs + 300,
            "iat": now_secs - 5,
            "nonce": nonce,
            "sub": "109876543210CaseSensitive",
            "email": "tac.gia@gmail.com",
            "email_verified": true,
        })
    }

    #[derive(Clone)]
    struct Reply {
        status: u16,
        header: Option<(&'static str, String)>,
        body: String,
        delay: Duration,
    }

    impl Reply {
        fn new(status: u16, body: impl ToString) -> Self {
            Self {
                status,
                header: None,
                body: body.to_string(),
                delay: Duration::ZERO,
            }
        }

        fn jwks(keys: &[&Value]) -> Self {
            Self::new(200, json!({ "keys": keys })).with("cache-control", FRESH)
        }

        fn id_token(token: &str) -> Self {
            Self::new(200, json!({ "id_token": token }))
        }

        fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
            self.header = Some((name, value.into()));
            self
        }

        fn after(mut self, delay: Duration) -> Self {
            self.delay = delay;
            self
        }
    }

    struct IssuerState {
        token: StdMutex<Reply>,
        jwks: StdMutex<Reply>,
        token_hits: AtomicUsize,
        jwks_hits: AtomicUsize,
        /// Requests that followed a redirect; must stay zero.
        followed: AtomicUsize,
        forms: StdMutex<Vec<String>>,
    }

    /// A Google stand-in on loopback plus an adapter on a movable clock.
    struct Rig {
        scratch: Scratch,
        oidc: GoogleOidc,
        issuer: Arc<IssuerState>,
        origin: String,
        now: Arc<AtomicU64>,
        nonce: OAuthNonce,
        server: JoinHandle<()>,
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            self.server.abort();
        }
    }

    async fn answer(reply: Reply) -> AxumResponse {
        tokio::time::sleep(reply.delay).await;
        let mut headers = HeaderMap::new();
        if let Some((name, value)) = reply.header {
            headers.insert(name, value.parse().unwrap());
        }
        (
            axum::http::StatusCode::from_u16(reply.status).unwrap(),
            headers,
            reply.body,
        )
            .into_response()
    }

    impl Rig {
        async fn new(jwks: Reply, io_budget: Duration) -> Self {
            let issuer = Arc::new(IssuerState {
                token: StdMutex::new(Reply::new(500, "")),
                jwks: StdMutex::new(jwks),
                token_hits: AtomicUsize::new(0),
                jwks_hits: AtomicUsize::new(0),
                followed: AtomicUsize::new(0),
                forms: StdMutex::new(Vec::new()),
            });
            let router = Router::new()
                .route(
                    "/jwks",
                    get(async |State(issuer): State<Arc<IssuerState>>| {
                        issuer.jwks_hits.fetch_add(1, Ordering::SeqCst);
                        let reply = issuer.jwks.lock().unwrap().clone();
                        answer(reply).await
                    }),
                )
                .route(
                    "/token",
                    post(
                        async |State(issuer): State<Arc<IssuerState>>, body: Bytes| {
                            issuer.token_hits.fetch_add(1, Ordering::SeqCst);
                            let form = String::from_utf8(body.to_vec()).unwrap();
                            issuer.forms.lock().unwrap().push(form);
                            let reply = issuer.token.lock().unwrap().clone();
                            answer(reply).await
                        },
                    ),
                )
                .route(
                    "/elsewhere",
                    any(async |State(issuer): State<Arc<IssuerState>>| {
                        issuer.followed.fetch_add(1, Ordering::SeqCst);
                    }),
                )
                .with_state(issuer.clone());
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
            let scratch = Scratch::new();
            let now = Arc::new(AtomicU64::new(NOW as u64));
            let clock = now.clone();
            let oidc = GoogleOidc::for_fixture_issuer(
                scratch.settings(),
                Url::parse(&format!("{origin}/token")).unwrap(),
                Url::parse(&format!("{origin}/jwks")).unwrap(),
                io_budget,
                2,
                Arc::new(move || UNIX_EPOCH + Duration::from_secs(clock.load(Ordering::SeqCst))),
            )
            .unwrap();
            Self {
                scratch,
                oidc,
                issuer,
                origin,
                now,
                nonce: OAuthNonce::generate().unwrap(),
                server,
            }
        }

        async fn with_keys(keys: &[&Value]) -> Self {
            Self::new(Reply::jwks(keys), Duration::from_secs(2)).await
        }

        fn claims(&self) -> Value {
            base_claims(self.nonce.expose(), NOW)
        }

        fn serve_jwks(&self, reply: Reply) {
            *self.issuer.jwks.lock().unwrap() = reply;
        }

        fn serve_token(&self, reply: Reply) {
            *self.issuer.token.lock().unwrap() = reply;
        }

        fn advance(&self, secs: u64) {
            self.now.fetch_add(secs, Ordering::SeqCst);
        }

        fn jwks_hits(&self) -> usize {
            self.issuer.jwks_hits.load(Ordering::SeqCst)
        }

        async fn verify(&self, token: &str) -> Result<VerifiedExternalClaims, GoogleError> {
            let deadline = Instant::now() + self.oidc.inner.io_budget;
            self.oidc
                .verify_id_token(token, &self.nonce, deadline)
                .await
        }

        async fn exchange(&self) -> Result<VerifiedExternalClaims, GoogleError> {
            let verifier = PkceVerifier::generate().unwrap();
            let cutoff = Instant::now() + Duration::from_secs(60);
            self.oidc
                .exchange_and_verify("auth-code", &verifier, &self.nonce, cutoff)
                .await
        }
    }

    #[test]
    fn authorize_url_uses_pkce_s256_openid_email_and_omits_verifier() {
        let scratch = Scratch::new();
        let oidc = GoogleOidc::new(scratch.settings()).unwrap();
        let state = OAuthState::generate().unwrap();
        let nonce = OAuthNonce::generate().unwrap();
        let verifier = PkceVerifier::generate().unwrap();
        let raw = oidc.authorize_url(&state, &nonce, &verifier);
        let parsed = Url::parse(&raw).unwrap();
        assert_eq!(
            parsed.origin().ascii_serialization(),
            "https://accounts.google.com"
        );
        assert_eq!(parsed.path(), "/o/oauth2/v2/auth");
        let params: HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        let challenge = verifier.s256_challenge();
        let expected = HashMap::from(
            [
                ("client_id", CLIENT_ID),
                ("redirect_uri", REDIRECT_URI),
                ("response_type", "code"),
                ("scope", "openid email"),
                ("state", state.expose()),
                ("nonce", nonce.expose()),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
            ]
            .map(|(key, value)| (key.to_owned(), value.to_owned())),
        );
        assert_eq!(params, expected);
        assert!(!raw.contains(verifier.expose()));
        assert!(!format!("{oidc:?}").contains(FAKE_SECRET));
        assert!(!format!("{:?}", scratch.settings()).contains("client_secret"));
    }

    #[tokio::test]
    async fn exchange_sends_the_code_once_with_pkce_and_the_fixed_redirect_uri() {
        let key = Es256Key::generate("kid-1");
        let rig = Rig::with_keys(&[&key.jwk]).await;
        rig.serve_token(Reply::id_token(&key.sign(&rig.claims())));
        let verifier = PkceVerifier::generate().unwrap();
        let cutoff = Instant::now() + Duration::from_secs(5);
        let claims = rig
            .oidc
            .exchange_and_verify("auth/code+1", &verifier, &rig.nonce, cutoff)
            .await
            .unwrap();
        assert_eq!(claims.subject.as_str(), "109876543210CaseSensitive");
        assert!(claims.email_verified);
        assert_eq!(claims.hosted_domain, None);
        let forms = rig.issuer.forms.lock().unwrap().clone();
        assert_eq!(forms.len(), 1);
        let form: HashMap<_, _> = Url::parse(&format!("http://form/?{}", forms[0]))
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect();
        let expected = HashMap::from(
            [
                ("grant_type", "authorization_code"),
                ("code", "auth/code+1"),
                ("redirect_uri", REDIRECT_URI),
                ("client_id", CLIENT_ID),
                ("client_secret", FAKE_SECRET),
                ("code_verifier", verifier.expose()),
            ]
            .map(|(key, value)| (key.to_owned(), value.to_owned())),
        );
        assert_eq!(form, expected);

        // Past the caller's cutoff nothing leaves the process.
        assert_eq!(
            rig.oidc
                .exchange_and_verify("late", &verifier, &rig.nonce, Instant::now())
                .await,
            Err(GoogleError::Unavailable)
        );
        assert_eq!(rig.issuer.token_hits.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn claims_must_match_this_client_attempt_and_time() {
        let key = Es256Key::generate("kid-1");
        let rig = Rig::with_keys(&[&key.jwk]).await;
        type Change = fn(&mut Value);
        let accepted: [(&str, Change); 5] = [
            ("bare issuer", |c| c["iss"] = json!("accounts.google.com")),
            ("single-item aud", |c| c["aud"] = json!([CLIENT_ID])),
            ("no azp", |c| c["azp"] = Value::Null),
            ("exp within skew", |c| {
                c["exp"] = json!(NOW - 29);
                c["iat"] = json!(NOW - 300);
            }),
            ("nbf within skew", |c| c["nbf"] = json!(NOW + 30)),
        ];
        for (label, change) in accepted {
            let mut claims = rig.claims();
            change(&mut claims);
            let result = rig.verify(&key.sign(&claims)).await;
            assert!(result.is_ok(), "{label}: {result:?}");
        }
        let refused: [(&str, Change); 21] = [
            ("iss", |c| c["iss"] = json!("https://evil.example")),
            ("iss slash", |c| {
                c["iss"] = json!("https://accounts.google.com/")
            }),
            ("aud", |c| {
                c["aud"] = json!("staging.apps.googleusercontent.com")
            }),
            ("multi-aud", |c| c["aud"] = json!([CLIENT_ID, "other"])),
            ("empty aud", |c| c["aud"] = json!([])),
            ("azp", |c| c["azp"] = json!("other-client")),
            ("azp type", |c| c["azp"] = json!([CLIENT_ID])),
            ("nonce", |c| c["nonce"] = json!("wrong-nonce")),
            ("nonce type", |c| c["nonce"] = json!(1)),
            ("no nonce", |c| {
                c.as_object_mut().unwrap().remove("nonce");
            }),
            ("expired", |c| {
                c["exp"] = json!(NOW - 30);
                c["iat"] = json!(NOW - 300);
            }),
            ("no exp", |c| {
                c.as_object_mut().unwrap().remove("exp");
            }),
            ("exp type", |c| c["exp"] = json!("9999999999")),
            ("future iat", |c| c["iat"] = json!(NOW + 31)),
            ("iat after exp", |c| {
                c["exp"] = json!(NOW + 1);
                c["iat"] = json!(NOW + 2);
            }),
            ("no iat", |c| {
                c.as_object_mut().unwrap().remove("iat");
            }),
            ("future nbf", |c| c["nbf"] = json!(NOW + 31)),
            ("sub space", |c| c["sub"] = json!("bad sub")),
            ("sub empty", |c| c["sub"] = json!("")),
            ("sub long", |c| c["sub"] = json!("1".repeat(256))),
            ("sub type", |c| c["sub"] = json!(109876543210i64)),
        ];
        for (label, change) in refused {
            let mut claims = rig.claims();
            change(&mut claims);
            assert_eq!(
                rig.verify(&key.sign(&claims)).await,
                Err(GoogleError::InvalidToken),
                "{label}"
            );
        }
        assert_eq!(rig.jwks_hits(), 1);
    }

    /// Rule 1 signs in a linked `sub` whatever the email says, so these tokens reach T2 with the
    /// email facts reduced to what Rules 2–5 may trust.
    #[tokio::test]
    async fn email_facts_never_block_a_verified_subject() {
        let key = Es256Key::generate("kid-1");
        let rig = Rig::with_keys(&[&key.jwk]).await;
        type Change = fn(&mut Value);
        let cases: [(&str, Change, bool, bool, Option<&str>); 7] = [
            (
                "no email",
                |c| {
                    c.as_object_mut().unwrap().remove("email");
                },
                false,
                true,
                None,
            ),
            (
                "bad email",
                |c| c["email"] = json!("not-an-address"),
                false,
                true,
                None,
            ),
            (
                "string true",
                |c| c["email_verified"] = json!("true"),
                true,
                false,
                None,
            ),
            (
                "number one",
                |c| c["email_verified"] = json!(1),
                true,
                false,
                None,
            ),
            (
                "absent verified",
                |c| {
                    c.as_object_mut().unwrap().remove("email_verified");
                },
                true,
                false,
                None,
            ),
            (
                "workspace",
                |c| c["hd"] = json!("toa-soan.vn"),
                true,
                true,
                Some("toa-soan.vn"),
            ),
            (
                "hd type",
                |c| c["hd"] = json!(["toa-soan.vn"]),
                true,
                true,
                None,
            ),
        ];
        for (label, change, has_email, verified, domain) in cases {
            let mut claims = rig.claims();
            change(&mut claims);
            let claims = rig.verify(&key.sign(&claims)).await.unwrap();
            assert_eq!(claims.email.is_some(), has_email, "{label}");
            assert_eq!(claims.email_verified, verified, "{label}");
            assert_eq!(claims.hosted_domain.as_deref(), domain, "{label}");
        }
    }

    #[tokio::test]
    async fn rs256_verifies_with_2048_bits_and_refuses_shorter_or_tampered() {
        let mut rig = Rig::with_keys(&[
            &rsa_jwk("rsa-2048", RSA_2048_N),
            &rsa_jwk("rsa-1024", RSA_1024_N),
        ])
        .await;
        rig.nonce = OAuthNonce::from_stored(RS256_NONCE.into());
        let claims = rig.verify(RSA_2048_TOKEN).await.unwrap();
        assert_eq!(claims.subject.as_str(), "109876543210CaseSensitive");

        let (input, signature) = RSA_2048_TOKEN.rsplit_once('.').unwrap();
        let (header, _) = input.split_once('.').unwrap();
        let mut bytes = URL_SAFE_NO_PAD.decode(signature).unwrap();
        bytes[40] ^= 1;
        let flipped = format!("{input}.{}", URL_SAFE_NO_PAD.encode(bytes));
        let mut other = base_claims(RS256_NONCE, NOW);
        other["sub"] = json!("someone-else");
        let swapped = format!("{header}.{}.{signature}", segment(&other));
        // The same RSA key named with another algorithm never reaches a signature check.
        let es256 = segment(&json!({ "alg": "ES256", "kid": "rsa-2048" }));
        let confused = format!("{es256}.{}", RSA_2048_TOKEN.split_once('.').unwrap().1);
        for (label, token) in [
            ("flipped", flipped.as_str()),
            ("swapped claims", &swapped),
            ("algorithm confusion", &confused),
        ] {
            assert_eq!(
                rig.verify(token).await,
                Err(GoogleError::InvalidToken),
                "{label}"
            );
        }
        assert_eq!(rig.jwks_hits(), 1);
        // A correctly signed token under a 1024-bit key finds no usable key.
        assert_eq!(
            rig.verify(RSA_1024_TOKEN).await,
            Err(GoogleError::InvalidToken)
        );
    }

    #[test]
    fn modulus_strength_ignores_leading_zeros() {
        assert_eq!(modulus_bits(&[]), 0);
        assert_eq!(modulus_bits(&[0, 0]), 0);
        assert_eq!(modulus_bits(&[0, 1]), 1);
        assert_eq!(modulus_bits(&[0x80; 256]), 2048);
        assert_eq!(modulus_bits(&[0x7f; 256]), 2047);
        let mut padded = vec![0; 128];
        padded.extend([0xff; 128]);
        assert_eq!(modulus_bits(&padded), 1024);
    }

    #[tokio::test]
    async fn forged_headers_and_signatures_are_refused_before_any_download() {
        let key = Es256Key::generate("kid-1");
        let rig = Rig::with_keys(&[&key.jwk]).await;
        let claims = rig.claims();
        for header in [
            json!({ "alg": "none", "kid": "kid-1" }),
            json!({ "alg": "HS256", "kid": "kid-1" }),
            json!({ "alg": "RS512", "kid": "kid-1" }),
            json!({ "alg": "EdDSA", "kid": "kid-1" }),
            json!({ "alg": "ES256" }),
            json!({ "alg": "ES256", "kid": "" }),
            json!({ "alg": "ES256", "kid": "k".repeat(257) }),
            json!({ "alg": "ES256", "kid": "kid-1", "jku": "https://evil.example/jwks" }),
            json!({ "alg": "ES256", "kid": "kid-1", "x5u": "https://evil.example/x5u" }),
            json!({ "alg": "ES256", "kid": "kid-1", "jwk": key.jwk }),
            json!({ "alg": "ES256", "kid": "kid-1", "x5c": ["AAAA"] }),
            json!({ "alg": "ES256", "kid": "kid-1", "x5t": "AAAA" }),
            json!({ "alg": "ES256", "kid": "kid-1", "x5t#S256": "AAAA" }),
            json!({ "alg": "ES256", "kid": "kid-1", "crit": ["exp"] }),
        ] {
            assert_eq!(
                rig.verify(&key.sign_with(&header, &claims)).await,
                Err(GoogleError::InvalidToken),
                "{header}"
            );
        }
        let valid = key.sign(&claims);
        for token in [
            "",
            "a.b",
            "a.b.c.d",
            "!.!.!",
            &format!("{valid}.x"),
            &"a".repeat(MAX_ID_TOKEN_BYTES + 1),
        ] {
            assert_eq!(rig.verify(token).await, Err(GoogleError::InvalidToken));
        }
        assert_eq!(rig.jwks_hits(), 0);

        let impostor = Es256Key::generate("kid-1");
        assert_eq!(
            rig.verify(&impostor.sign(&claims)).await,
            Err(GoogleError::InvalidToken)
        );
        let (unsigned, _) = valid.rsplit_once('.').unwrap();
        assert_eq!(
            rig.verify(&format!("{unsigned}.")).await,
            Err(GoogleError::InvalidToken)
        );
        assert!(rig.verify(&valid).await.is_ok());
        assert_eq!(rig.jwks_hits(), 1);
    }

    #[tokio::test]
    async fn one_unreadable_key_does_not_discard_the_set_and_duplicates_are_unusable() {
        let good = Es256Key::generate("good");
        let twice = Es256Key::generate("twice");
        let shadowed = Es256Key::generate("shadowed");
        let encryption = Es256Key::generate("enc");
        let mislabelled = Es256Key::generate("mislabelled");
        let mut enc_jwk = encryption.jwk.clone();
        enc_jwk["use"] = json!("enc");
        let mut wrong_alg = mislabelled.jwk.clone();
        wrong_alg["alg"] = json!("ES384");
        let rig = Rig::with_keys(&[
            &json!({ "kty": "AKP", "alg": "ML-DSA-65", "kid": "future", "pub": "AAAA" }),
            &json!({ "kty": "EC", "crv": "secp256k1", "kid": "curve", "x": "AA", "y": "AA" }),
            &json!({ "kty": "oct", "kid": "symmetric", "k": "c2VjcmV0" }),
            &json!({ "kid": 7 }),
            &json!("not a key"),
            &twice.jwk,
            &twice.jwk,
            // The first entry with this `kid` is unusable, which must not legitimise the second.
            &json!({ "kty": "AKP", "alg": "ML-DSA-65", "kid": "shadowed" }),
            &shadowed.jwk,
            &enc_jwk,
            &wrong_alg,
            &good.jwk,
        ])
        .await;
        let claims = rig.claims();
        assert!(rig.verify(&good.sign(&claims)).await.is_ok());
        for key in [&twice, &shadowed] {
            assert_eq!(
                rig.verify(&key.sign(&claims)).await,
                Err(GoogleError::InvalidToken),
                "{}",
                key.kid
            );
        }
        assert_eq!(rig.jwks_hits(), 1, "a known ambiguous kid never refetches");
        assert_eq!(
            rig.verify(&encryption.sign(&claims)).await,
            Err(GoogleError::InvalidToken)
        );
        assert_eq!(rig.jwks_hits(), 2);
        assert_eq!(
            rig.verify(&mislabelled.sign(&claims)).await,
            Err(GoogleError::Unavailable)
        );
        assert_eq!(rig.jwks_hits(), 2);
    }

    #[tokio::test]
    async fn rotation_reloads_once_and_unknown_kids_wait_a_minute() {
        let (old, new) = (Es256Key::generate("old"), Es256Key::generate("new"));
        let stranger = Es256Key::generate("stranger");
        let rig = Rig::with_keys(&[&old.jwk]).await;
        let claims = rig.claims();
        for _ in 0..2 {
            rig.verify(&old.sign(&claims)).await.unwrap();
        }
        assert_eq!(rig.jwks_hits(), 1);

        rig.serve_jwks(Reply::jwks(&[&old.jwk, &new.jwk]));
        rig.verify(&new.sign(&claims)).await.unwrap();
        assert_eq!(rig.jwks_hits(), 2);
        for _ in 0..3 {
            assert_eq!(
                rig.verify(&stranger.sign(&claims)).await,
                Err(GoogleError::Unavailable)
            );
        }
        rig.advance(59);
        let _ = rig.verify(&stranger.sign(&claims)).await;
        assert_eq!(rig.jwks_hits(), 2);
        rig.advance(1);
        assert_eq!(
            rig.verify(&stranger.sign(&claims)).await,
            Err(GoogleError::InvalidToken)
        );
        assert_eq!(rig.jwks_hits(), 3);
        // A clock set back must not lock key rotation until it catches up.
        rig.now.fetch_sub(30, Ordering::SeqCst);
        let _ = rig.verify(&stranger.sign(&claims)).await;
        assert_eq!(rig.jwks_hits(), 4);
    }

    #[tokio::test]
    async fn expired_keys_are_never_used_and_failures_back_off() {
        let key = Es256Key::generate("kid-1");
        let rig = Rig::with_keys(&[&key.jwk]).await;
        let claims = rig.claims();
        let token = key.sign(&claims);
        rig.verify(&token).await.unwrap();

        // The cached set expires while Google is down.
        rig.serve_jwks(Reply::new(503, "").after(Duration::from_millis(50)));
        rig.advance(300);
        let results = futures_util::future::join_all((0..6).map(|_| rig.verify(&token))).await;
        assert!(results.iter().all(|r| *r == Err(GoogleError::Unavailable)));
        assert_eq!(rig.jwks_hits(), 2, "queued sign-ins share one failure");
        rig.advance(4);
        assert_eq!(rig.verify(&token).await, Err(GoogleError::Unavailable));
        assert_eq!(rig.jwks_hits(), 2);

        // Google recovers: the next attempt after the back-off reloads and works at once.
        rig.serve_jwks(Reply::jwks(&[&key.jwk]));
        rig.advance(1);
        let mut later = claims.clone();
        later["exp"] = json!(NOW + 3600);
        rig.verify(&key.sign(&later)).await.unwrap();
        assert_eq!(rig.jwks_hits(), 3);
    }

    #[tokio::test]
    async fn a_failed_rotation_keeps_the_fresh_keys_serving() {
        let (old, new) = (Es256Key::generate("old"), Es256Key::generate("new"));
        let rig = Rig::with_keys(&[&old.jwk]).await;
        let claims = rig.claims();
        rig.verify(&old.sign(&claims)).await.unwrap();
        let oversized = json!({ "keys": [new.jwk], "pad": "x".repeat(MAX_JWKS_BYTES) });
        let bad_sets = [
            Reply::new(500, ""),
            Reply::new(200, "not json").with("cache-control", FRESH),
            Reply::new(200, json!({ "keys": [] })).with("cache-control", FRESH),
            Reply::new(200, oversized).with("cache-control", FRESH),
            Reply::new(302, "").with("location", format!("{}/elsewhere", rig.origin)),
        ];
        for (index, bad) in bad_sets.into_iter().enumerate() {
            rig.serve_jwks(bad);
            assert_eq!(
                rig.verify(&new.sign(&claims)).await,
                Err(GoogleError::Unavailable),
                "{index}"
            );
            assert_eq!(rig.jwks_hits(), index + 2);
            assert!(rig.verify(&old.sign(&claims)).await.is_ok(), "{index}");
            rig.now.fetch_add(60, Ordering::SeqCst);
            if index == 3 {
                // Stay inside the 300 s freshness of the first set.
                rig.now.store(NOW as u64 + 299, Ordering::SeqCst);
            }
        }
        assert_eq!(rig.issuer.followed.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn concurrent_cold_sign_ins_share_one_download() {
        let key = Es256Key::generate("kid-1");
        let rig = Rig::new(
            Reply::jwks(&[&key.jwk]).after(Duration::from_millis(50)),
            Duration::from_secs(2),
        )
        .await;
        let token = key.sign(&rig.claims());
        let results = futures_util::future::join_all((0..8).map(|_| rig.verify(&token))).await;
        assert!(results.iter().all(Result::is_ok));
        assert_eq!(rig.jwks_hits(), 1);
    }

    #[test]
    fn cache_lifetime_follows_http_freshness() {
        let now = UNIX_EPOCH + Duration::from_secs(NOW as u64);
        let ttl = |pairs: &[(&'static str, &str)]| {
            let mut headers = HeaderMap::new();
            for (name, value) in pairs {
                headers.append(*name, value.parse().unwrap());
            }
            jwks_cache_ttl(&headers, now).as_secs()
        };
        let cc = "cache-control";
        let in_ten = httpdate::fmt_http_date(now + Duration::from_secs(600));
        let past = httpdate::fmt_http_date(now - Duration::from_secs(600));
        for (headers, expected) in [
            (&[(cc, "public, max-age=300, must-revalidate")][..], 300),
            (&[(cc, "Max-Age=\"300\"")], 300),
            (&[(cc, "max-age=300"), ("age", "120")], 180),
            (&[(cc, "max-age=300"), ("age", "301")], 0),
            (&[(cc, "max-age=300"), ("age", "soon")], 0),
            (&[(cc, "max-age=300, max-age=10")], 10),
            (&[(cc, "max-age=99999999")], 86_400),
            (&[(cc, "max-age=99999999999999999999999")], 86_400),
            (&[(cc, "max-age=0")], 0),
            (&[(cc, "max-age=-1")], 0),
            (&[(cc, "max-age")], 0),
            (&[(cc, "no-store")], 0),
            (&[(cc, "max-age=300"), (cc, "no-store")], 0),
            (&[(cc, "no-cache=\"x\", max-age=300")], 0),
            (&[("expires", in_ten.as_str())], 600),
            (&[(cc, "public"), ("expires", in_ten.as_str())], 600),
            (&[(cc, "max-age=5"), ("expires", in_ten.as_str())], 5),
            (&[("expires", past.as_str())], 0),
            (&[("expires", "0")], 0),
            (&[], 0),
        ] {
            assert_eq!(ttl(headers), expected, "{headers:?}");
        }
    }

    #[tokio::test]
    async fn an_uncacheable_key_set_serves_only_the_sign_in_that_loaded_it() {
        let key = Es256Key::generate("kid-1");
        let rig = Rig::new(
            Reply::jwks(&[&key.jwk]).with("cache-control", "no-store"),
            Duration::from_secs(2),
        )
        .await;
        let token = key.sign(&rig.claims());
        for hits in 1..=3 {
            rig.verify(&token).await.unwrap();
            assert_eq!(rig.jwks_hits(), hits);
        }
    }

    #[tokio::test]
    async fn token_endpoint_failures_are_classified_and_never_followed() {
        let key = Es256Key::generate("kid-1");
        let rig = Rig::with_keys(&[&key.jwk]).await;
        let elsewhere = format!("{}/elsewhere", rig.origin);
        let good = json!({ "id_token": key.sign(&rig.claims()) });
        let mut oversized = good.clone();
        oversized["pad"] = json!("x".repeat(MAX_TOKEN_RESPONSE_BYTES));
        for (label, reply, expected) in [
            (
                "stale code",
                Reply::new(400, json!({ "error": "invalid_grant" })),
                GoogleError::InvalidToken,
            ),
            (
                "redirect uri mismatch",
                Reply::new(400, json!({ "error": "redirect_uri_mismatch" })),
                GoogleError::Unavailable,
            ),
            (
                "bad secret",
                Reply::new(401, json!({ "error": "invalid_client" })),
                GoogleError::Unavailable,
            ),
            (
                "rate limited",
                Reply::new(429, ""),
                GoogleError::Unavailable,
            ),
            ("outage", Reply::new(503, ""), GoogleError::Unavailable),
            (
                "302",
                Reply::new(302, "").with("location", elsewhere.clone()),
                GoogleError::Unavailable,
            ),
            (
                "307",
                Reply::new(307, "").with("location", elsewhere),
                GoogleError::Unavailable,
            ),
            (
                "oversized",
                Reply::new(200, oversized),
                GoogleError::Unavailable,
            ),
            (
                "not json",
                Reply::new(200, "<html>"),
                GoogleError::Unavailable,
            ),
            (
                "no id token",
                Reply::new(200, json!({ "access_token": "x" })),
                GoogleError::Unavailable,
            ),
            (
                "long id token",
                Reply::id_token(&"a".repeat(MAX_ID_TOKEN_BYTES + 1)),
                GoogleError::InvalidToken,
            ),
        ] {
            rig.serve_token(reply);
            assert_eq!(rig.exchange().await, Err(expected), "{label}");
        }
        assert_eq!(rig.issuer.followed.load(Ordering::SeqCst), 0);
        assert_eq!(rig.jwks_hits(), 0);
        rig.serve_token(Reply::new(200, good));
        assert!(rig.exchange().await.is_ok());
    }

    #[tokio::test]
    async fn token_and_key_requests_share_one_budget() {
        let key = Es256Key::generate("kid-1");
        let budget = Duration::from_millis(400);
        let slow = Duration::from_millis(250);
        let rig = Rig::new(Reply::jwks(&[&key.jwk]).after(slow), budget).await;
        rig.serve_token(Reply::id_token(&key.sign(&rig.claims())).after(slow));
        let started = Instant::now();
        assert_eq!(rig.exchange().await, Err(GoogleError::Unavailable));
        assert!(
            started.elapsed() < slow * 2,
            "each request fits the budget alone, both together must not: {:?}",
            started.elapsed()
        );
        assert_eq!(rig.jwks_hits(), 1);
        // The short leftover ended that download, so the next sign-in may ask again.
        rig.serve_jwks(Reply::jwks(&[&key.jwk]));
        rig.serve_token(Reply::id_token(&key.sign(&rig.claims())));
        assert!(rig.exchange().await.is_ok());
    }

    #[tokio::test]
    async fn saturation_fails_fast_and_releases_slots() {
        let rig = Rig::with_keys(&[]).await;
        let first = rig.oidc.try_acquire().unwrap();
        let _second = rig.oidc.try_acquire().unwrap();
        assert_eq!(rig.oidc.try_acquire().err(), Some(GoogleError::Unavailable));
        drop(first);
        assert!(rig.oidc.try_acquire().is_ok());
    }

    #[test]
    fn only_a_private_regular_file_supplies_the_secret() {
        let scratch = Scratch::new();
        assert!(GoogleOidc::new(scratch.settings()).is_ok());
        let chmod = |mode| {
            std::fs::set_permissions(&scratch.secret, std::fs::Permissions::from_mode(mode))
                .unwrap()
        };
        for mode in [0o400, 0o700, 0o640, 0o604, 0o644, 0o660, 0o000] {
            chmod(mode);
            assert!(GoogleOidc::new(scratch.settings()).is_err(), "{mode:o}");
        }
        chmod(0o600);
        for content in [
            "",
            "\n",
            "two words",
            "two\nlines",
            &"x".repeat(MAX_CLIENT_SECRET_BYTES as usize + 1),
        ] {
            std::fs::write(&scratch.secret, content).unwrap();
            let error = GoogleOidc::new(scratch.settings()).unwrap_err();
            assert!(content.trim().is_empty() || !error.contains(content));
        }
        std::fs::File::create(&scratch.secret)
            .unwrap()
            .write_all(b"rotated-secret\r\n")
            .unwrap();
        assert_eq!(scratch.settings().read_secret().unwrap(), "rotated-secret");

        // Rotation may rename over the path after it was opened: that file has no name left.
        let opened = open_client_secret(&scratch.secret).unwrap();
        let next = scratch.dir.join("next");
        std::fs::write(&next, "next-secret\n").unwrap();
        std::fs::set_permissions(&next, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::rename(&next, &scratch.secret).unwrap();
        assert_eq!(read_opened_secret(opened).unwrap(), "rotated-secret\r\n");
        assert_eq!(scratch.settings().read_secret().unwrap(), "next-secret");

        let link = scratch.dir.join("symlink");
        std::os::unix::fs::symlink(&scratch.secret, &link).unwrap();
        assert!(read_client_secret(&link).is_err());
        std::fs::hard_link(&scratch.secret, scratch.dir.join("alias")).unwrap();
        assert!(read_client_secret(&scratch.secret).is_err());

        // A pipe without a writer must neither hang nor count as a secret file.
        let pipe = scratch.dir.join("pipe");
        let made = std::process::Command::new("mkfifo")
            .args(["-m", "600"])
            .arg(&pipe)
            .status()
            .unwrap();
        assert!(made.success());
        assert!(read_client_secret(&pipe).is_err());
        assert!(read_client_secret(&scratch.dir).is_err());
        assert!(read_client_secret(&scratch.dir.join("missing")).is_err());
    }

    #[tokio::test]
    async fn deployment_checks_the_binding_at_startup_and_on_rotation() {
        let key = Es256Key::generate("kid-1");
        let mut rig = Rig::with_keys(&[&key.jwk]).await;
        let mut settings = rig.scratch.settings();
        settings.proxy = None;
        assert!(GoogleOidc::new(settings.clone()).is_err());
        settings.proxy = Some("http://vink-google-egress:3128".into());
        settings.realm = Some("test".into());
        assert!(GoogleOidc::new(settings.clone()).is_err());
        let rotate = |doc: &Value| {
            let next = rig.scratch.dir.join("next");
            let file = File::options()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&next)
                .unwrap();
            serde_json::to_writer(file, doc).unwrap();
            std::fs::rename(&next, &rig.scratch.secret).unwrap();
        };
        let mut valid = json!({
            "realm":"test", "client_id":CLIENT_ID, "redirect_uri":REDIRECT_URI, "client_secret":FAKE_SECRET
        });
        rotate(&valid);
        assert!(GoogleOidc::new(rig.scratch.settings()).is_err());
        let live = GoogleOidc::new(settings.clone()).unwrap();

        // Keep the adapter alive across replacements. Only the loopback issuer sees requests.
        let local = &rig.oidc.inner;
        rig.oidc = GoogleOidc::for_fixture_issuer(
            GoogleSettings {
                proxy: None,
                ..settings.clone()
            },
            local.token_endpoint.clone(),
            local.jwks_endpoint.clone(),
            local.io_budget,
            2,
            local.clock.clone(),
        )
        .unwrap();
        for (field, value) in [
            ("realm", "prod"),
            ("client_id", "other.apps.googleusercontent.com"),
            (
                "redirect_uri",
                "https://staging.vink.example/api/v1/auth/google/callback",
            ),
            (
                "redirect_uri",
                "https://staff.vink.example/api/v1/auth/google/callback",
            ),
            (
                "redirect_uri",
                "https://vink.example:8443/api/v1/auth/google/callback",
            ),
            (
                "redirect_uri",
                "https://vink.example/api/v1/auth/google/start",
            ),
            (
                "redirect_uri",
                "https://vink.example/api/v1/auth/google/callback/",
            ),
        ] {
            let mut wrong = valid.clone();
            wrong[field] = json!(value);
            rotate(&wrong);
            assert!(GoogleOidc::new(settings.clone()).is_err());
            let err = live.inner.settings.read_secret().unwrap_err();
            assert!(!err.contains(FAKE_SECRET));
            assert_eq!(rig.exchange().await, Err(GoogleError::Unavailable));
        }
        assert_eq!(rig.issuer.token_hits.load(Ordering::SeqCst), 0);

        valid["client_secret"] = json!("rotated-fixture");
        rotate(&valid);
        rig.serve_token(Reply::id_token(&key.sign(&rig.claims())));
        assert!(rig.exchange().await.is_ok());
        let forms = rig.issuer.forms.lock().unwrap();
        assert_eq!(forms.len(), 1);
        assert!(
            forms[0]
                .split('&')
                .filter_map(|pair| pair.strip_prefix("client_secret="))
                .eq(["rotated-fixture"])
        );
    }

    #[test]
    fn redirect_and_proxy_settings_are_exact() {
        assert!(validate_redirect_uri(REDIRECT_URI, true).is_ok());
        assert!(
            validate_redirect_uri(
                "https://staging.vink.example:8443/api/v1/auth/google/callback",
                true
            )
            .is_ok()
        );
        for bad in [
            "http://vink.example/api/v1/auth/google/callback",
            "https://VINK.example/api/v1/auth/google/callback",
            "https://vink.example:443/api/v1/auth/google/callback",
            "https://vink.example/api/v1/./auth/google/callback",
            "https:\\\\vink.example\\api\\v1\\auth\\google\\callback",
            "https://vink.example/api/v1/auth/google/callback/",
            "https://vink.example/api/v1/auth/google/callback?next=/me",
            "https://vink.example/api/v1/auth/google/callback#x",
            "https://user@vink.example/api/v1/auth/google/callback",
            "https://*.vink.example/api/v1/auth/google/callback",
            "https://vink.example/other",
            "/api/v1/auth/google/callback",
        ] {
            assert!(validate_redirect_uri(bad, true).is_err(), "{bad}");
        }
        assert!(validate_proxy_url("http://proxy.internal:3128").is_ok());
        for bad in [
            "https://proxy.internal:3128",
            "http://user:pass@proxy.internal:3128",
            "http://proxy.internal:3128/path",
            "http://proxy.internal:0",
            "proxy.internal:3128",
        ] {
            assert!(validate_proxy_url(bad).is_err(), "{bad}");
        }
    }

    #[derive(Clone, Default)]
    struct Captured(Arc<StdMutex<Vec<u8>>>);

    impl std::io::Write for Captured {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Every log level of this process, HTTP client included, over success and each failure.
    #[tokio::test]
    async fn logs_never_carry_secrets_tokens_or_identity() {
        let captured = Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        // With a single live dispatcher, `tracing` caches a new callsite's interest from the
        // registering thread's default: a parallel test reaching a line first would switch it
        // off here too. A second one makes registration ask every live dispatcher.
        let _second = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());
        let _guard = tracing::subscriber::set_default(subscriber);
        let key = Es256Key::generate("kid-1");
        let rig = Rig::with_keys(&[&key.jwk]).await;
        let verifier = PkceVerifier::generate().unwrap();
        let token = key.sign(&rig.claims());
        let mut wrong = rig.claims();
        wrong["nonce"] = json!("someone-elses-nonce");
        for reply in [
            Reply::id_token(&token),
            Reply::id_token(&key.sign(&wrong)),
            Reply::new(400, json!({ "error": "invalid_grant" })),
            Reply::new(
                401,
                json!({ "error": "invalid_client", "error_description": "leaky-description" }),
            ),
        ] {
            rig.serve_token(reply);
            let cutoff = Instant::now() + Duration::from_secs(5);
            let result = rig
                .oidc
                .exchange_and_verify("leaky-code", &verifier, &rig.nonce, cutoff)
                .await;
            tracing::info!(?result, oidc = ?rig.oidc, "outcome");
        }
        // Both end as `Unavailable`; only the log tells a lost route from a bad rotation.
        let unbound = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed = format!("http://{}", unbound.local_addr().unwrap());
        drop(unbound);
        let cut_off = GoogleOidc::for_fixture_issuer(
            rig.scratch.settings(),
            Url::parse(&format!("{closed}/token")).unwrap(),
            Url::parse(&format!("{closed}/jwks")).unwrap(),
            Duration::from_secs(2),
            1,
            Arc::new(SystemTime::now),
        )
        .unwrap();
        let cutoff = Instant::now() + Duration::from_secs(5);
        let lost = cut_off.exchange_and_verify("leaky-code", &verifier, &rig.nonce, cutoff);
        assert_eq!(lost.await, Err(GoogleError::Unavailable));
        std::fs::write(&rig.scratch.secret, format!("{{\"{FAKE_SECRET}\":1}}")).unwrap();
        assert_eq!(rig.exchange().await, Err(GoogleError::Unavailable));
        let logs = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        assert!(logs.contains("google token endpoint refused the exchange"));
        assert!(logs.contains("google id token was refused"));
        assert!(logs.contains("google token endpoint is unreachable"));
        assert!(logs.contains("google client secret was refused"));
        assert!(logs.contains("deployment credentials are not accepted with local outbox"));
        for secret in [
            FAKE_SECRET,
            "leaky-code",
            "leaky-description",
            verifier.expose(),
            rig.nonce.expose(),
            token.as_str(),
            token.rsplit('.').next().unwrap(),
            "109876543210CaseSensitive",
            "tac.gia@gmail.com",
        ] {
            assert!(!logs.contains(secret), "a log line carries {secret}");
        }
    }
}
