//! Google OIDC adapter for `vink-identity` (PR 3, #1242 / VDR-AUTH-GOOGLE-SIGN-IN@r1):
//! static Google endpoints, validated `VINK_IDENTITY_GOOGLE_*` settings, private secret file
//! reading (`O_NONBLOCK` + `fstat` mode `0600`), bounded concurrency (`8`, fail-fast), shared 3 s
//! I/O budget across token exchange and JWKS refresh, adapter-owned JWKS cache (`#1242 CHOICE-01`
//! Option B), and strict ID token verification via `jsonwebtoken` (`ring`).
//!
//! No network call runs at startup; Google outages never affect password or email-code sign-in.
//! Secrets, codes, verifiers, nonces, raw tokens, `sub` and emails never enter `Debug`, logs or
//! error variants.

use std::collections::HashMap;
use std::fmt;
use std::io::Read as _;
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use jsonwebtoken::jwk::{AlgorithmParameters, EllipticCurve, JwkSet, KeyAlgorithm, PublicKeyUse};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use reqwest::header::{CACHE_CONTROL, EXPIRES};
use reqwest::{Client, Response, Url};
use serde::Deserialize;
use serde_json::Value;
use subtle::ConstantTimeEq as _;
use tokio::sync::{Mutex, OwnedSemaphorePermit, RwLock, Semaphore};

use crate::email_code::EmailAddress;
use crate::external::{
    ExternalProvider, OAuthNonce, OAuthState, PkceVerifier, ProviderSubject,
    VerifiedExternalClaims,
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
const JWKS_REFRESH_COOLDOWN: Duration = Duration::from_secs(60);
const MAX_JWKS_CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_TOKEN_RESPONSE_BYTES: usize = 16 * 1024;
const MAX_JWKS_BYTES: usize = 64 * 1024;
const MAX_ID_TOKEN_BYTES: usize = 8 * 1024;
const MAX_CLIENT_SECRET_BYTES: u64 = 1024;
const CLOCK_SKEW_SECONDS: i64 = 30;
const MIN_RSA_MODULUS_BYTES: usize = 256;

#[derive(Clone, PartialEq, Eq)]
pub struct GoogleSettings {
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
    /// Google timed out, returned 5xx/network/TLS error, JWKS is expired/unavailable, the
    /// unknown-`kid` refresh cooldown blocked refetching, or the concurrency cap is saturated.
    Unavailable,
}

/// Holds one slot of [`GoogleOidc`]'s concurrency limiter for the duration of a callback flow.
pub(crate) struct GooglePermit(#[allow(dead_code)] OwnedSemaphorePermit);

#[derive(Clone)]
pub struct GoogleOidc {
    inner: Arc<Inner>,
}

struct Inner {
    client_id: String,
    client_secret_file: PathBuf,
    redirect_uri: String,
    authorize_endpoint: Url,
    token_endpoint: Url,
    jwks_endpoint: Url,
    http: Client,
    io_budget: Duration,
    concurrency: Arc<Semaphore>,
    jwks: RwLock<JwksCache>,
    refresh_lock: Mutex<()>,
    clock: Arc<dyn Fn() -> SystemTime + Send + Sync>,
}

#[derive(Default)]
struct JwksCache {
    keys: HashMap<String, CachedKey>,
    expires_at: Option<SystemTime>,
    last_forced_refresh: Option<SystemTime>,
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

#[derive(Debug, Deserialize)]
struct TokenResponse {
    id_token: String,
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
            Url::parse(GOOGLE_AUTHORIZE_ENDPOINT).expect("fixed Google authorize URL"),
            Url::parse(GOOGLE_TOKEN_ENDPOINT).expect("fixed Google token URL"),
            Url::parse(GOOGLE_JWKS_ENDPOINT).expect("fixed Google JWKS URL"),
            true,
            GOOGLE_IO_BUDGET,
            GOOGLE_MAX_CONCURRENCY,
            Arc::new(SystemTime::now),
        )
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn for_testing(
        settings: GoogleSettings,
        authorize_endpoint: Url,
        token_endpoint: Url,
        jwks_endpoint: Url,
        io_budget: Duration,
        max_concurrency: usize,
        clock: Arc<dyn Fn() -> SystemTime + Send + Sync>,
    ) -> Result<Self, &'static str> {
        Self::build(
            settings,
            authorize_endpoint,
            token_endpoint,
            jwks_endpoint,
            false,
            io_budget,
            max_concurrency,
            clock,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        settings: GoogleSettings,
        authorize_endpoint: Url,
        token_endpoint: Url,
        jwks_endpoint: Url,
        https_only: bool,
        io_budget: Duration,
        max_concurrency: usize,
        clock: Arc<dyn Fn() -> SystemTime + Send + Sync>,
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
        read_client_secret(&settings.client_secret_file)?;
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
                client_id: settings.client_id,
                client_secret_file: settings.client_secret_file,
                redirect_uri: settings.redirect_uri,
                authorize_endpoint,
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
        let mut url = self.inner.authorize_endpoint.clone();
        url.query_pairs_mut()
            .append_pair("client_id", &self.inner.client_id)
            .append_pair("redirect_uri", &self.inner.redirect_uri)
            .append_pair("response_type", "code")
            .append_pair("scope", "openid email")
            .append_pair("state", state.expose())
            .append_pair("nonce", nonce.expose())
            .append_pair("code_challenge", &verifier.s256_challenge())
            .append_pair("code_challenge_method", "S256");
        url.into()
    }

    /// Exchanges `code` once over TLS with PKCE `verifier`, then verifies the returned ID token
    /// against the cached/refreshed Google JWKS within a single shared I/O budget. Drops all
    /// tokens immediately after extracting [`VerifiedExternalClaims`].
    pub async fn exchange_and_verify(
        &self,
        code: &str,
        verifier: &PkceVerifier,
        expected_nonce: &OAuthNonce,
    ) -> Result<VerifiedExternalClaims, GoogleError> {
        let deadline = Instant::now() + self.inner.io_budget;
        let id_token = self.exchange_code(code, verifier, deadline).await?;
        self.verify_id_token(&id_token, expected_nonce, deadline)
            .await
    }

    async fn exchange_code(
        &self,
        code: &str,
        verifier: &PkceVerifier,
        deadline: Instant,
    ) -> Result<String, GoogleError> {
        let remaining = remaining_budget(deadline)?;
        let secret =
            read_client_secret(&self.inner.client_secret_file).map_err(|_| GoogleError::Unavailable)?;
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", self.inner.redirect_uri.as_str()),
            ("client_id", self.inner.client_id.as_str()),
            ("client_secret", secret.as_str()),
            ("code_verifier", verifier.expose()),
        ];
        let request = self
            .inner
            .http
            .post(self.inner.token_endpoint.clone())
            .form(&form)
            .send();
        let response = tokio::time::timeout(remaining, request)
            .await
            .map_err(|_| GoogleError::Unavailable)?
            .map_err(|_| GoogleError::Unavailable)?;
        let status = response.status();
        if status.is_redirection() {
            return Err(GoogleError::Unavailable);
        }
        if !status.is_success() {
            return Err(match status.as_u16() {
                400 | 401 => GoogleError::InvalidToken,
                _ => GoogleError::Unavailable,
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
        if token.is_empty()
            || token.len() > MAX_ID_TOKEN_BYTES
            || token.split('.').count() != 3
        {
            return Err(GoogleError::InvalidToken);
        }
        reject_embedded_key_headers(token)?;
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
        verify_claims(&data.claims, &self.inner.client_id, expected_nonce, now)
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
        {
            let cache = self.inner.jwks.read().await;
            if let Some(result) = lookup_fresh_key(&cache, kid, alg, now) {
                return result;
            }
            let cache_fresh = cache.expires_at.is_some_and(|exp| now < exp);
            if cache_fresh && !can_force_refresh(cache.last_forced_refresh, now) {
                return Err(GoogleError::Unavailable);
            }
        }

        let cache_was_fresh = {
            let mut cache = self.inner.jwks.write().await;
            let was_fresh = cache.expires_at.is_some_and(|exp| now < exp);
            if was_fresh {
                cache.last_forced_refresh = Some(now);
            }
            was_fresh
        };

        let fetched = self.fetch_jwks(deadline, now).await;
        match fetched {
            Ok((keys, expires_at)) => {
                let mut cache = self.inner.jwks.write().await;
                cache.keys = keys;
                cache.expires_at = expires_at;
                match cache.keys.get(kid) {
                    Some(CachedKey::Usable { alg: key_alg, key }) if *key_alg == alg => {
                        Ok(key.clone())
                    }
                    Some(CachedKey::Usable { .. })
                    | Some(CachedKey::Ambiguous)
                    | None => Err(GoogleError::InvalidToken),
                }
            }
            Err(_) => {
                let _ = cache_was_fresh;
                Err(GoogleError::Unavailable)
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
        if status.is_redirection() || !status.is_success() {
            return Err(GoogleError::Unavailable);
        }
        let ttl = jwks_cache_ttl(response.headers(), now);
        let body = read_bounded(response, MAX_JWKS_BYTES, deadline).await?;
        let set: JwkSet = serde_json::from_slice(&body).map_err(|_| GoogleError::Unavailable)?;
        let keys = build_key_map(set);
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

fn can_force_refresh(last_forced_refresh: Option<SystemTime>, now: SystemTime) -> bool {
    match last_forced_refresh {
        None => true,
        Some(last) => now
            .duration_since(last)
            .is_ok_and(|elapsed| elapsed >= JWKS_REFRESH_COOLDOWN),
    }
}

fn jwks_cache_ttl(headers: &reqwest::header::HeaderMap, now: SystemTime) -> Duration {
    if let Some(raw) = headers.get(CACHE_CONTROL).and_then(|v| v.to_str().ok()) {
        let mut max_age = None;
        for directive in raw.split(',').map(str::trim) {
            if directive.eq_ignore_ascii_case("no-store")
                || directive.eq_ignore_ascii_case("no-cache")
            {
                return Duration::ZERO;
            }
            if let Some((name, val)) = directive.split_once('=')
                && name.trim().eq_ignore_ascii_case("max-age")
            {
                let trimmed = val.trim().trim_matches('"');
                if !trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_digit()) {
                    max_age = trimmed.parse::<u64>().ok();
                } else {
                    return Duration::ZERO;
                }
            }
        }
        if let Some(secs) = max_age {
            return Duration::from_secs(secs).min(MAX_JWKS_CACHE_TTL);
        }
    }
    if let Some(raw) = headers.get(EXPIRES).and_then(|v| v.to_str().ok())
        && let Ok(expires) = httpdate::parse_http_date(raw.trim())
    {
        return expires
            .duration_since(now)
            .unwrap_or(Duration::ZERO)
            .min(MAX_JWKS_CACHE_TTL);
    }
    Duration::ZERO
}

fn build_key_map(set: JwkSet) -> HashMap<String, CachedKey> {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    let mut keys: HashMap<String, CachedKey> = HashMap::new();
    for jwk in set.keys {
        let Some(kid) = jwk
            .common
            .key_id
            .clone()
            .filter(|id| !id.is_empty() && id.len() <= 256)
        else {
            continue;
        };
        if keys.contains_key(&kid) {
            keys.insert(kid, CachedKey::Ambiguous);
            continue;
        }
        if jwk
            .common
            .public_key_use
            .as_ref()
            .is_some_and(|u| *u != PublicKeyUse::Signature)
        {
            continue;
        }
        let alg = match &jwk.algorithm {
            AlgorithmParameters::RSA(rsa) => {
                if let Some(declared) = jwk.common.key_algorithm
                    && declared != KeyAlgorithm::RS256
                {
                    continue;
                }
                let Ok(n_bytes) = URL_SAFE_NO_PAD.decode(&rsa.n) else {
                    continue;
                };
                if n_bytes.len() < MIN_RSA_MODULUS_BYTES {
                    continue;
                }
                Algorithm::RS256
            }
            AlgorithmParameters::EllipticCurve(ec) => {
                if ec.curve != EllipticCurve::P256 {
                    continue;
                }
                if let Some(declared) = jwk.common.key_algorithm
                    && declared != KeyAlgorithm::ES256
                {
                    continue;
                }
                Algorithm::ES256
            }
            AlgorithmParameters::OctetKey(_) | AlgorithmParameters::OctetKeyPair(_) => continue,
        };
        if let Ok(key) = DecodingKey::from_jwk(&jwk) {
            keys.insert(kid, CachedKey::Usable { alg, key });
        }
    }
    keys
}

/// Rejects JWT headers that try to inject a key or key URL (`jku`, `x5u`, `jwk`, `x5c`, `x5t`).
fn reject_embedded_key_headers(token: &str) -> Result<(), GoogleError> {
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
    let hosted_domain = claims.hd.as_ref().and_then(Value::as_str).map(str::to_owned);
    Ok(VerifiedExternalClaims {
        provider: ExternalProvider::Google,
        subject,
        email,
        email_verified,
        hosted_domain,
    })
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
    {
        return Err(
            "redirect URI must use https://<host>/api/v1/auth/google/callback without userinfo, query or fragment",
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

/// Reads the client secret via the same file descriptor validated for `0600` regular-file mode,
/// preventing rename races and hangs on accidental named pipes.
fn read_client_secret(path: &Path) -> Result<String, &'static str> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "Google client secret file is not readable")?;
    let meta = file
        .metadata()
        .map_err(|_| "Google client secret file metadata unavailable")?;
    if !meta.is_file() || meta.permissions().mode() & 0o077 != 0 {
        return Err("Google client secret must be a file without group or other access (chmod 600)");
    }
    let mut secret = String::new();
    file.take(MAX_CLIENT_SECRET_BYTES + 1)
        .read_to_string(&mut secret)
        .map_err(|_| "cannot read Google client secret file")?;
    let trimmed = secret.trim_end_matches(['\r', '\n']);
    if secret.len() > MAX_CLIENT_SECRET_BYTES as usize
        || trimmed.is_empty()
        || trimmed
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("Google client secret file must contain one non-empty secret");
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::Router;
    use axum::extract::Request;
    use axum::http::{HeaderValue, StatusCode};
    use axum::response::IntoResponse;
    use axum::routing::{get, post};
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
                client_id: CLIENT_ID.into(),
                client_secret_file: self.secret.clone(),
                redirect_uri: REDIRECT_URI.into(),
                proxy: None,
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
        jwk: Value,
    }

    impl Es256Key {
        fn generate(kid: &str) -> Self {
            let rng = SystemRandom::new();
            let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
                .unwrap();
            let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng)
                .unwrap();
            let pub_bytes = pair.public_key().as_ref();
            assert_eq!(pub_bytes.len(), 65);
            assert_eq!(pub_bytes[0], 0x04);
            let x = URL_SAFE_NO_PAD.encode(&pub_bytes[1..33]);
            let y = URL_SAFE_NO_PAD.encode(&pub_bytes[33..65]);
            Self {
                pair,
                jwk: json!({
                    "kty": "EC",
                    "crv": "P-256",
                    "use": "sig",
                    "alg": "ES256",
                    "kid": kid,
                    "x": x,
                    "y": y,
                }),
            }
        }

        fn sign(&self, header: &Value, claims: &Value) -> String {
            let h = URL_SAFE_NO_PAD.encode(serde_json::to_vec(header).unwrap());
            let c = URL_SAFE_NO_PAD.encode(serde_json::to_vec(claims).unwrap());
            let signing_input = format!("{h}.{c}");
            let rng = SystemRandom::new();
            let sig = self.pair.sign(&rng, signing_input.as_bytes()).unwrap();
            format!("{signing_input}.{}", URL_SAFE_NO_PAD.encode(sig.as_ref()))
        }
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

    async fn mock_issuer(
        jwks_body: Arc<RwLock<Value>>,
        token_body: Arc<RwLock<(StatusCode, Value)>>,
        jwks_hits: Arc<AtomicUsize>,
        token_delay: Arc<RwLock<Duration>>,
        cache_control: &'static str,
    ) -> (Url, Url, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = Router::new()
            .route(
                "/jwks",
                get({
                    let jwks_body = jwks_body.clone();
                    let jwks_hits = jwks_hits.clone();
                    move || {
                        let jwks_body = jwks_body.clone();
                        let jwks_hits = jwks_hits.clone();
                        async move {
                            jwks_hits.fetch_add(1, Ordering::SeqCst);
                            let body = jwks_body.read().await.to_string();
                            let mut resp = (StatusCode::OK, body).into_response();
                            resp.headers_mut()
                                .insert(CACHE_CONTROL, HeaderValue::from_static(cache_control));
                            resp
                        }
                    }
                }),
            )
            .route(
                "/token",
                post({
                    let token_body = token_body.clone();
                    let token_delay = token_delay.clone();
                    move |req: Request| {
                        let token_body = token_body.clone();
                        let token_delay = token_delay.clone();
                        async move {
                            let bytes = axum::body::to_bytes(req.into_body(), 8192).await.unwrap();
                            let form = String::from_utf8(bytes.to_vec()).unwrap();
                            assert!(form.contains("grant_type=authorization_code"));
                            assert!(form.contains("code_verifier="));
                            let delay = *token_delay.read().await;
                            if !delay.is_zero() {
                                tokio::time::sleep(delay).await;
                            }
                            let (status, body) = token_body.read().await.clone();
                            (status, body.to_string()).into_response()
                        }
                    }
                }),
            );
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (
            Url::parse(&format!("http://{addr}/token")).unwrap(),
            Url::parse(&format!("http://{addr}/jwks")).unwrap(),
            task,
        )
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
        assert_eq!(parsed.origin().ascii_serialization(), "https://accounts.google.com");
        assert_eq!(parsed.path(), "/o/oauth2/v2/auth");
        let params: HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(params.get("client_id").map(String::as_str), Some(CLIENT_ID));
        assert_eq!(params.get("redirect_uri").map(String::as_str), Some(REDIRECT_URI));
        assert_eq!(params.get("response_type").map(String::as_str), Some("code"));
        assert_eq!(params.get("scope").map(String::as_str), Some("openid email"));
        assert_eq!(params.get("state").map(String::as_str), Some(state.expose()));
        assert_eq!(params.get("nonce").map(String::as_str), Some(nonce.expose()));
        assert_eq!(
            params.get("code_challenge").map(String::as_str),
            Some(verifier.s256_challenge().as_str())
        );
        assert_eq!(params.get("code_challenge_method").map(String::as_str), Some("S256"));
        assert!(!raw.contains(verifier.expose()));
        assert!(!raw.contains("offline"));
        assert!(!format!("{oidc:?}").contains(FAKE_SECRET));
    }

    #[tokio::test]
    async fn verifies_id_token_rotates_jwks_with_cooldown_and_rejects_bad_claims() {
        let scratch = Scratch::new();
        let now_secs = 1_766_400_000i64;
        let clock_secs = Arc::new(Mutex::new(now_secs));
        let now_clock = Arc::new({
            let clock_secs = clock_secs.clone();
            move || {
                let s = *clock_secs.try_lock().unwrap();
                UNIX_EPOCH + Duration::from_secs(s as u64)
            }
        });

        let k1 = Es256Key::generate("kid-1");
        let k2 = Es256Key::generate("kid-2");
        let jwks = Arc::new(RwLock::new(json!({ "keys": [k1.jwk] })));
        let token_reply = Arc::new(RwLock::new((StatusCode::OK, json!({}))));
        let jwks_hits = Arc::new(AtomicUsize::new(0));
        let token_delay = Arc::new(RwLock::new(Duration::ZERO));
        let (token_url, jwks_url, server) = mock_issuer(
            jwks.clone(),
            token_reply.clone(),
            jwks_hits.clone(),
            token_delay.clone(),
            "public, max-age=300",
        )
        .await;

        let oidc = GoogleOidc::for_testing(
            scratch.settings(),
            Url::parse(GOOGLE_AUTHORIZE_ENDPOINT).unwrap(),
            token_url,
            jwks_url,
            Duration::from_millis(400),
            2,
            now_clock,
        )
        .unwrap();

        let nonce = OAuthNonce::generate().unwrap();
        let verifier = PkceVerifier::generate().unwrap();
        let valid_token = k1.sign(
            &json!({ "alg": "ES256", "typ": "JWT", "kid": "kid-1" }),
            &base_claims(nonce.expose(), now_secs),
        );
        *token_reply.write().await = (StatusCode::OK, json!({ "id_token": valid_token }));
        let claims = oidc
            .exchange_and_verify("auth-code", &verifier, &nonce)
            .await
            .unwrap();
        assert_eq!(claims.subject.as_str(), "109876543210CaseSensitive");
        assert!(claims.email_verified);
        assert_eq!(jwks_hits.load(Ordering::SeqCst), 1);

        // Cache hit: no second JWKS fetch.
        oidc.exchange_and_verify("auth-code", &verifier, &nonce)
            .await
            .unwrap();
        assert_eq!(jwks_hits.load(Ordering::SeqCst), 1);

        // Alternate issuer form `accounts.google.com` succeeds; wrong iss/aud/azp/nonce/exp/iat fail.
        let mut alt = base_claims(nonce.expose(), now_secs);
        alt["iss"] = json!("accounts.google.com");
        assert!(
            oidc.verify_id_token(
                &k1.sign(&json!({ "alg": "ES256", "kid": "kid-1" }), &alt),
                &nonce,
                Instant::now() + Duration::from_secs(1),
            )
            .await
            .is_ok()
        );

        let mut string_verified = base_claims(nonce.expose(), now_secs);
        string_verified["email_verified"] = json!("true");
        let parsed = oidc
            .verify_id_token(
                &k1.sign(&json!({ "alg": "ES256", "kid": "kid-1" }), &string_verified),
                &nonce,
                Instant::now() + Duration::from_secs(1),
            )
            .await
            .unwrap();
        assert!(!parsed.email_verified, "string \"true\" must never pass Rule 2");

        for (mutator, label) in [
            (Box::new(|c: &mut Value| c["iss"] = json!("https://evil.example")) as Box<dyn FnOnce(&mut Value)>, "iss"),
            (Box::new(|c: &mut Value| c["aud"] = json!("other-client")), "aud"),
            (Box::new(|c: &mut Value| c["aud"] = json!([CLIENT_ID, "other-client"])), "multi-aud"),
            (Box::new(|c: &mut Value| c["azp"] = json!("other-client")), "azp"),
            (Box::new(|c: &mut Value| c["nonce"] = json!("wrong-nonce")), "nonce"),
            (Box::new(|c: &mut Value| c["exp"] = json!(now_secs - 60)), "expired"),
            (Box::new(|c: &mut Value| c["iat"] = json!(now_secs + 120)), "future-iat"),
            (Box::new(|c: &mut Value| c["sub"] = json!("bad sub")), "bad-sub"),
        ] {
            let mut bad = base_claims(nonce.expose(), now_secs);
            mutator(&mut bad);
            let token = k1.sign(&json!({ "alg": "ES256", "kid": "kid-1" }), &bad);
            assert_eq!(
                oidc.verify_id_token(&token, &nonce, Instant::now() + Duration::from_secs(1))
                    .await,
                Err(GoogleError::InvalidToken),
                "{label}"
            );
        }

        // Embedded key headers and wrong signature are rejected without fetching anything.
        let jku_token = k1.sign(
            &json!({ "alg": "ES256", "kid": "kid-1", "jku": "https://evil.example/jwks" }),
            &base_claims(nonce.expose(), now_secs),
        );
        assert_eq!(
            oidc.verify_id_token(&jku_token, &nonce, Instant::now() + Duration::from_secs(1))
                .await,
            Err(GoogleError::InvalidToken)
        );
        let forged_sig = k2.sign(
            &json!({ "alg": "ES256", "kid": "kid-1" }),
            &base_claims(nonce.expose(), now_secs),
        );
        assert_eq!(
            oidc.verify_id_token(&forged_sig, &nonce, Instant::now() + Duration::from_secs(1))
                .await,
            Err(GoogleError::InvalidToken)
        );

        // Key rotation: unknown kid triggers one refresh immediately; a second unknown kid inside
        // 60 s is throttled (no extra HTTP hit).
        *jwks.write().await = json!({ "keys": [k1.jwk, k2.jwk] });
        let rotated = k2.sign(
            &json!({ "alg": "ES256", "kid": "kid-2" }),
            &base_claims(nonce.expose(), now_secs),
        );
        assert!(
            oidc.verify_id_token(&rotated, &nonce, Instant::now() + Duration::from_secs(1))
                .await
                .is_ok()
        );
        assert_eq!(jwks_hits.load(Ordering::SeqCst), 2);

        let unknown = k2.sign(
            &json!({ "alg": "ES256", "kid": "kid-never" }),
            &base_claims(nonce.expose(), now_secs),
        );
        assert_eq!(
            oidc.verify_id_token(&unknown, &nonce, Instant::now() + Duration::from_secs(1))
                .await,
            Err(GoogleError::Unavailable)
        );
        assert_eq!(jwks_hits.load(Ordering::SeqCst), 2);

        // Concurrency cap fails fast.
        let _p1 = oidc.try_acquire().unwrap();
        let _p2 = oidc.try_acquire().unwrap();
        assert_eq!(oidc.try_acquire().err(), Some(GoogleError::Unavailable));
        drop((_p1, _p2));

        // Token timeout returns Unavailable within the budget.
        *token_delay.write().await = Duration::from_millis(600);
        assert_eq!(
            oidc.exchange_and_verify("slow", &verifier, &nonce).await,
            Err(GoogleError::Unavailable)
        );

        // Insecure secret file permissions fail closed.
        *token_delay.write().await = Duration::ZERO;
        std::fs::set_permissions(&scratch.secret, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            oidc.exchange_and_verify("auth-code", &verifier, &nonce).await,
            Err(GoogleError::Unavailable)
        );
        assert!(GoogleOidc::new(scratch.settings()).is_err());

        server.abort();
    }
}
