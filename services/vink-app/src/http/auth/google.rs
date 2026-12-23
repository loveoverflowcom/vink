//! Browser-facing Google OIDC sign-in routes for Product (#1243, PR 4).
//!
//! `POST /api/v1/auth/google/start`, `POST /api/v1/auth/google/link/complete` and
//! `DELETE /api/v1/auth/google` sit inside `wire::negotiate` and inherit `require_same_origin`.
//! `GET /api/v1/auth/google/callback` sits outside `wire::negotiate` so browser navigations with
//! `Accept: text/html` succeed, and is mounted with `MethodFilter::GET` so `HEAD` never triggers
//! T1 or consumes a sign-in attempt. Every response carries `Cache-Control: no-store` and
//! `Referrer-Policy: no-referrer`.
//!
//! CHOICE-01 (#1243): `google_available` on guest `GET /api/v1/auth/session` uses an App-owned
//! short-TTL single-flight cache of `IdentityClient::capabilities()` (10 s available / 5 s
//! unavailable, 1 s timeout). Disabling `VINK_AUTH_GOOGLE` or `VINK_AUTH_SIGN_IN` bypasses the
//! cache immediately with zero UDS RPCs; disabling Identity's Google flag stops appearing within
//! one TTL and is still enforced on every mutating route and callback.

use std::sync::Mutex as StdMutex;
use std::time::{Duration, Instant};

use axum::http::Method;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use vink_public_url::safe_internal_next;

use super::*;
use crate::domain::abuse::{GOOGLE_CALLBACK, GOOGLE_CANCEL, GOOGLE_LINK_COMPLETE, GOOGLE_START};
use crate::identity::SessionPurpose;
use crate::identity::client::{
    Authority, GoogleCallbackInput, GoogleCompleteError, GoogleCompleteOutcome,
    GoogleCompleteRefusal, GoogleLinkOutcome, GoogleLinkRefusal,
};

/// Holds the Google transaction handle and optional validated `next` path (`SameSite=Lax` so the
/// cross-site OAuth redirect back from Google carries it). Max lifetime is 10 minutes.
pub const GOOGLE_COOKIE: &str = "__Host-vink_google";

/// Holds the email-confirmation challenge handle when Google requires a 6-digit OTP
/// (`SameSite=Strict`: only sent by same-origin `POST /api/v1/auth/google/link/complete`).
pub const GOOGLE_CONFIRM_COOKIE: &str = "__Host-vink_google_confirm";

const GOOGLE_AUTHORIZE_PREFIX: &str = "https://accounts.google.com/o/oauth2/v2/auth?";
const MAX_GOOGLE_COOKIE_AGE_SECONDS: i64 = 10 * 60;
const MAX_HANDLE_BYTES: usize = 256;
const MAX_QUERY_BYTES: usize = 8 * 1024;
const MAX_STATE_BYTES: usize = 512;
const MAX_CODE_BYTES: usize = 4096;
const MAX_ERROR_BYTES: usize = 128;
const CAPABILITY_TIMEOUT: Duration = Duration::from_secs(1);
const CAPABILITY_AVAILABLE_TTL: Duration = Duration::from_secs(10);
const CAPABILITY_UNAVAILABLE_TTL: Duration = Duration::from_secs(5);
const REFERRER_POLICY_NO_REFERRER: &str = "no-referrer";

/// Encodes `next` inside the `GOOGLE_COOKIE` value using only RFC 6265 cookie-safe characters,
/// keeping `~` reserved as the single separator between handle and `next`.
const COOKIE_NEXT_ENCODE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.');

#[derive(Default)]
struct CacheSlot {
    generation: u64,
    entry: Option<(Instant, bool, Duration)>,
}

/// Short-TTL, single-flight cache of Identity's `operations.google` capability (`CHOICE-01`).
#[derive(Default)]
pub(in crate::http) struct CapabilityCache {
    slot: StdMutex<CacheSlot>,
    refresh: tokio::sync::Mutex<()>,
}

impl CapabilityCache {
    /// Returns `Some(true)` only when App flags are on and Identity reports both `authority` and
    /// `operations.google` as `available`; otherwise `None` (so disabled/unavailable answers keep
    /// the historical `{"state":"anonymous"}` wire shape and Web hides the Google button).
    /// Never stalls guest session reads past `CAPABILITY_TIMEOUT` and sends zero RPCs while App
    /// gates are off.
    pub(super) async fn guest_availability(&self, state: &AppState) -> Option<bool> {
        let client = state
            .sign_in
            .as_ref()
            .filter(|_| state.sign_in_enabled && state.google_enabled)?;
        if let Some(cached) = self.fresh_entry() {
            return cached.then_some(true);
        }
        let Ok(_guard) = self.refresh.try_lock() else {
            return self.last_value().filter(|v| *v);
        };
        if let Some(cached) = self.fresh_entry() {
            return cached.then_some(true);
        }
        let generation = {
            let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
            slot.generation = slot.generation.wrapping_add(1);
            slot.generation
        };
        let available = match tokio::time::timeout(CAPABILITY_TIMEOUT, client.capabilities()).await
        {
            Ok(Ok(caps)) => {
                caps.authority == Authority::Available && caps.google == Authority::Available
            }
            Ok(Err(_)) | Err(_) => false,
        };
        let ttl = if available {
            CAPABILITY_AVAILABLE_TTL
        } else {
            CAPABILITY_UNAVAILABLE_TTL
        };
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        if slot.generation == generation {
            slot.entry = Some((Instant::now(), available, ttl));
        }
        available.then_some(true)
    }

    fn fresh_entry(&self) -> Option<bool> {
        let slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        let (recorded_at, available, ttl) = slot.entry?;
        (recorded_at.elapsed() < ttl).then_some(available)
    }

    fn last_value(&self) -> Option<bool> {
        let slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        slot.entry.map(|(_, available, _)| available)
    }
}

pub(super) async fn guest_available(state: &AppState) -> Option<bool> {
    state.google_capabilities.guest_availability(state).await
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartGoogleRequest {
    #[serde(default)]
    pub next: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoogleSignInStarted {
    pub authorize_url: String,
}

impl FromProto for StartGoogleRequest {
    type Proto = auth_pb::GoogleSignInStartRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self { next: pb.next })
    }
}

impl ToProto for GoogleSignInStarted {
    type Proto = auth_pb::GoogleSignInStarted;
    fn to_proto(&self) -> Self::Proto {
        auth_pb::GoogleSignInStarted {
            authorize_url: self.authorize_url.clone(),
        }
    }
}

pub(super) fn google_client(state: &AppState) -> Result<&IdentityClient, ApiError> {
    state
        .sign_in
        .as_ref()
        .filter(|_| state.sign_in_enabled && state.google_enabled)
        .ok_or(ApiError::AuthorityNotConfigured)
}

pub(super) fn clear_google_cookies(headers: &mut axum::http::HeaderMap) {
    headers.append(header::SET_COOKIE, clear_with_same_site(GOOGLE_COOKIE, "Lax"));
    headers.append(
        header::SET_COOKIE,
        clear_with_same_site(GOOGLE_CONFIRM_COOKIE, "Strict"),
    );
}

fn with_security_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static(REFERRER_POLICY_NO_REFERRER),
    );
    response
}

fn acceptable_handle(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_HANDLE_BYTES
        && !value
            .bytes()
            .any(|b| b <= 0x20 || b == 0x7f || matches!(b, b';' | b'=' | b'~'))
}

fn encode_google_cookie(handle: &str, next: Option<&str>) -> Option<String> {
    if !acceptable_handle(handle) {
        return None;
    }
    match next.and_then(safe_internal_next) {
        Some(target) => {
            let encoded = utf8_percent_encode(&target, COOKIE_NEXT_ENCODE);
            Some(format!("{handle}~{encoded}"))
        }
        None => Some(handle.to_owned()),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct GoogleCookie {
    pub(super) handle: String,
    pub(super) next: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum GoogleCookieState {
    Missing,
    Ambiguous,
    Present(GoogleCookie),
}

pub(super) fn read_google_cookie(headers: &axum::http::HeaderMap) -> GoogleCookieState {
    let mut values = cookie_values(headers, GOOGLE_COOKIE);
    let Some(raw) = values.next() else {
        return GoogleCookieState::Missing;
    };
    if values.next().is_some() || raw.is_empty() {
        return GoogleCookieState::Ambiguous;
    }
    let (handle, encoded_next) = match raw.split_once('~') {
        Some((h, n)) => {
            if n.contains('~') {
                return GoogleCookieState::Ambiguous;
            }
            (h, Some(n))
        }
        None => (raw, None),
    };
    if !acceptable_handle(handle) {
        return GoogleCookieState::Ambiguous;
    }
    let next = encoded_next
        .and_then(|n| percent_decode_str(n).decode_utf8().ok())
        .and_then(|decoded| safe_internal_next(&decoded));
    GoogleCookieState::Present(GoogleCookie {
        handle: handle.to_owned(),
        next,
    })
}

enum ConfirmCookieState<'a> {
    Missing,
    Ambiguous,
    Present(&'a str),
}

fn read_confirm_cookie(headers: &axum::http::HeaderMap) -> ConfirmCookieState<'_> {
    let mut values = cookie_values(headers, GOOGLE_CONFIRM_COOKIE);
    let Some(raw) = values.next() else {
        return ConfirmCookieState::Missing;
    };
    if values.next().is_some() || !acceptable_handle(raw) {
        return ConfirmCookieState::Ambiguous;
    }
    ConfirmCookieState::Present(raw)
}

/// Cancels any pending Google sign-in bound to the browser cookie, without requiring
/// `VINK_AUTH_GOOGLE` or a session cookie. Returns `Ok(true)` when temporary Google cookies
/// should be cleared from the response.
pub(super) async fn cancel_pending_google(
    state: &AppState,
    headers: &axum::http::HeaderMap,
) -> Result<bool, ApiError> {
    let has_confirm = cookie_values(headers, GOOGLE_CONFIRM_COOKIE).next().is_some();
    match read_google_cookie(headers) {
        GoogleCookieState::Missing => Ok(has_confirm),
        GoogleCookieState::Ambiguous => Err(ApiError::Validation {
            field: "google",
            message: "ambiguous google sign-in cookie".into(),
        }),
        GoogleCookieState::Present(parsed) => {
            let client = state
                .sign_in
                .as_ref()
                .ok_or(ApiError::AuthorityNotConfigured)?;
            client
                .cancel_google_sign_in(&parsed.handle)
                .await
                .map_err(unavailable)?;
            Ok(true)
        }
    }
}

enum CallbackQuery {
    Code { state: String, code: String },
    Error { state: String, error: String },
}

fn valid_param(raw: &str, max_bytes: usize) -> bool {
    !raw.is_empty() && raw.len() <= max_bytes && !raw.bytes().any(|b| b <= 0x1f || b == 0x7f)
}

/// Parses Google's callback query strictly: exactly one `state`, exactly one of `code` or
/// `error`, no duplicates, bounded lengths. Unknown extension parameters are ignored and
/// `error_description` / `error_uri` are never read.
fn parse_callback_query(raw: Option<&str>) -> Option<CallbackQuery> {
    let raw = raw?;
    if raw.len() > MAX_QUERY_BYTES {
        return None;
    }
    let mut state = None;
    let mut code = None;
    let mut error = None;
    for (key, value) in form_urlencoded::parse(raw.as_bytes()) {
        match key.as_ref() {
            "state" => {
                if !valid_param(&value, MAX_STATE_BYTES)
                    || state.replace(value.into_owned()).is_some()
                {
                    return None;
                }
            }
            "code" => {
                if !valid_param(&value, MAX_CODE_BYTES)
                    || code.replace(value.into_owned()).is_some()
                {
                    return None;
                }
            }
            "error" => {
                if !valid_param(&value, MAX_ERROR_BYTES)
                    || error.replace(value.into_owned()).is_some()
                {
                    return None;
                }
            }
            _ => {}
        }
    }
    let state = state?;
    match (code, error) {
        (Some(code), None) => Some(CallbackQuery::Code { state, code }),
        (None, Some(error)) => Some(CallbackQuery::Error { state, error }),
        _ => None,
    }
}

fn callback_location(result: &str, next: Option<&str>) -> HeaderValue {
    let mut query = form_urlencoded::Serializer::new(String::new());
    query.append_pair("google", result);
    if let Some(target) = next.and_then(safe_internal_next) {
        query.append_pair("next", &target);
    }
    HeaderValue::from_str(&format!("/me?{}", query.finish())).expect("valid redirect location")
}

fn redirect(
    result: &str,
    next: Option<&str>,
    clear_google: bool,
    extra_cookies: &[HeaderValue],
) -> Response {
    let mut response = StatusCode::SEE_OTHER.into_response();
    let headers = response.headers_mut();
    headers.insert(header::LOCATION, callback_location(result, next));
    for cookie_value in extra_cookies {
        headers.append(header::SET_COOKIE, cookie_value.clone());
    }
    if clear_google {
        clear_google_cookies(headers);
    }
    with_security_headers(response)
}

/// `POST /api/v1/auth/google/start`: cancels any prior pending Google attempt, asks Identity to
/// create a fresh single-use OIDC transaction, stores the handle and validated `next` in
/// `__Host-vink_google` (`SameSite=Lax`), and returns only `authorize_url`.
pub(super) async fn start(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let client = google_client(&state)?;
    let (parts, body) = request.into_parts();
    admit(&state, &parts, &GOOGLE_START).await?;
    require_registration_guest(client, &parts).await?;
    let previous = match read_google_cookie(&parts.headers) {
        GoogleCookieState::Missing => None,
        GoogleCookieState::Ambiguous => {
            return Err(ApiError::Validation {
                field: "google",
                message: "ambiguous google sign-in cookie".into(),
            });
        }
        GoogleCookieState::Present(parsed) => Some(parsed.handle),
    };
    let req: StartGoogleRequest = wire_json(parts, body).await?;
    let next = req.next.as_deref().and_then(safe_internal_next);
    if let Some(prev) = previous {
        client
            .cancel_google_sign_in(&prev)
            .await
            .map_err(unavailable)?;
    }
    let started = client.start_google_sign_in().await.map_err(unavailable)?;
    if !started.authorize_url.starts_with(GOOGLE_AUTHORIZE_PREFIX) {
        tracing::error!("identity returned an unexpected google authorize endpoint");
        return Err(ApiError::DependencyUnavailable);
    }
    let encoded = encode_google_cookie(&started.handle, next.as_deref())
        .ok_or(ApiError::DependencyUnavailable)?;
    let max_age = seconds_until(started.expires_at).min(MAX_GOOGLE_COOKIE_AGE_SECONDS);
    let set = cookie(GOOGLE_COOKIE, &encoded, "Lax", max_age)
        .ok_or(ApiError::DependencyUnavailable)?;
    let mut response = Wired(GoogleSignInStarted {
        authorize_url: started.authorize_url,
    })
    .into_response();
    let headers = response.headers_mut();
    headers.append(header::SET_COOKIE, set);
    headers.append(
        header::SET_COOKIE,
        clear_with_same_site(GOOGLE_CONFIRM_COOKIE, "Strict"),
    );
    Ok(with_security_headers(response))
}

/// `GET /api/v1/auth/google/callback`: mounted outside `wire::negotiate` with `MethodFilter::GET`
/// so browsers navigate directly with `Accept: text/html` and `HEAD` can never consume T1.
pub(super) async fn callback(
    State(state): State<AppState>,
    method: Method,
    request: axum::extract::Request,
) -> Response {
    if method != Method::GET {
        return with_security_headers(StatusCode::METHOD_NOT_ALLOWED.into_response());
    }
    let (parts, _) = request.into_parts();
    let Ok(client) = google_client(&state) else {
        return redirect("unavailable", None, false, &[]);
    };
    match admit(&state, &parts, &GOOGLE_CALLBACK).await {
        Ok(()) => {}
        Err(ApiError::RateLimited { .. }) => return redirect("limited", None, false, &[]),
        Err(_) => return redirect("unavailable", None, false, &[]),
    }
    let Some(query) = parse_callback_query(parts.uri.query()) else {
        return redirect("closed", None, false, &[]);
    };
    let GoogleCookieState::Present(google_cookie) = read_google_cookie(&parts.headers) else {
        return redirect("closed", None, false, &[]);
    };
    let next = google_cookie.next.as_deref();
    // Guest check runs before T1 so a signed-in tab never loses its session and an outage never
    // consumes the Google attempt.
    match require_registration_guest(client, &parts).await {
        Ok(()) => {}
        Err(ApiError::AlreadySignedIn) => {
            return match client.cancel_google_sign_in(&google_cookie.handle).await {
                Ok(_) => redirect("closed", None, true, &[]),
                Err(_) => redirect("unavailable", None, false, &[]),
            };
        }
        Err(ApiError::Validation { .. }) => return redirect("closed", None, false, &[]),
        Err(_) => return redirect("unavailable", None, false, &[]),
    }
    let input = match &query {
        CallbackQuery::Code { state, code } => GoogleCallbackInput::Code { state, code },
        CallbackQuery::Error { state, error } => GoogleCallbackInput::Error { state, error },
    };
    let outcome = match client
        .complete_google_sign_in(&google_cookie.handle, input)
        .await
    {
        Ok(outcome) => outcome,
        Err(GoogleCompleteError::RateLimited) => return redirect("limited", next, false, &[]),
        Err(GoogleCompleteError::Call(_)) => return redirect("unavailable", next, false, &[]),
    };
    match outcome {
        GoogleCompleteOutcome::Authenticated(session) => {
            establish_callback_session(&state, client, session, next).await
        }
        GoogleCompleteOutcome::ConfirmRequired(challenge) => {
            let Some(confirm) = cookie(
                GOOGLE_CONFIRM_COOKIE,
                &challenge.handle,
                "Strict",
                seconds_until(challenge.expires_at),
            ) else {
                return redirect("unavailable", next, false, &[]);
            };
            redirect("confirm", next, false, &[confirm])
        }
        GoogleCompleteOutcome::Refused(GoogleCompleteRefusal::Closed) => {
            // Do not clear `__Host-vink_google`: a stale callback must never wipe a newer attempt.
            redirect("closed", None, false, &[])
        }
        GoogleCompleteOutcome::Refused(GoogleCompleteRefusal::Cancelled) => {
            redirect("cancelled", next, true, &[])
        }
        GoogleCompleteOutcome::Refused(GoogleCompleteRefusal::EmailUnverified) => {
            redirect("unverified", next, true, &[])
        }
        GoogleCompleteOutcome::Refused(GoogleCompleteRefusal::AccountDisabled) => {
            redirect("disabled", next, true, &[])
        }
        GoogleCompleteOutcome::Refused(GoogleCompleteRefusal::ProviderUnavailable) => {
            redirect("unavailable", next, true, &[])
        }
    }
}

async fn establish_callback_session(
    state: &AppState,
    client: &IdentityClient,
    session: IssuedSession,
    next: Option<&str>,
) -> Response {
    let revoke = || async {
        if client
            .revoke_for(&session.credential, SessionPurpose::Product)
            .await
            .is_err()
        {
            tracing::warn!("could not revoke an undelivered google session; it expires on its own");
        }
    };
    let Some(subject) = SubjectKey::new(&session.authority, &session.subject) else {
        revoke().await;
        return redirect("unavailable", next, true, &[]);
    };
    let lookup = state.directory.lookup(&subject).await;
    match bind(subject, lookup) {
        Resolution::Principal(_) | Resolution::Unbound(_) => {}
        Resolution::Suspended(_) => {
            revoke().await;
            return redirect("suspended", next, true, &[]);
        }
        Resolution::Anonymous | Resolution::Unavailable => {
            revoke().await;
            return redirect("unavailable", next, true, &[]);
        }
    }
    let Some(set) = cookie(
        SESSION_COOKIE,
        &session.credential,
        "Lax",
        seconds_until(session.expires_at),
    ) else {
        revoke().await;
        return redirect("unavailable", next, true, &[]);
    };
    redirect("ok", next, true, &[set])
}

/// `POST /api/v1/auth/google/link/complete`: completes the 6-digit email confirmation for either
/// `google_sign_up` or `google_link` using both temporary cookies (`__Host-vink_google` and
/// `__Host-vink_google_confirm`). Never replaces an existing session cookie.
pub(super) async fn link_complete(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let client = google_client(&state)?;
    let (parts, body) = request.into_parts();
    admit(&state, &parts, &GOOGLE_LINK_COMPLETE).await?;
    require_registration_guest(client, &parts).await?;
    let headers = parts.headers.clone();
    let request: CompleteSignInRequest = wire_json(parts, body).await?;
    let code: String = request
        .code
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ApiError::Validation {
            field: "code",
            message: "code must be the six digits from the email".into(),
        });
    }
    let (GoogleCookieState::Present(google_cookie), ConfirmCookieState::Present(confirm_handle)) = (
        read_google_cookie(&headers),
        read_confirm_cookie(&headers),
    ) else {
        return Ok(with_security_headers(
            ApiError::ChallengeClosed.into_response(),
        ));
    };
    let closed_with_clear = |error: ApiError| {
        let mut response = error.into_response();
        clear_google_cookies(response.headers_mut());
        with_security_headers(response)
    };
    let session = match client
        .complete_google_link(&google_cookie.handle, confirm_handle, &code)
        .await
    {
        Ok(GoogleLinkOutcome::Authenticated(session)) => session,
        Ok(GoogleLinkOutcome::Refused(GoogleLinkRefusal::InvalidCode)) => {
            return Ok(with_security_headers(
                ApiError::CodeRejected.into_response(),
            ));
        }
        Ok(GoogleLinkOutcome::Refused(GoogleLinkRefusal::ChallengeClosed)) => {
            return Ok(closed_with_clear(ApiError::ChallengeClosed));
        }
        Ok(GoogleLinkOutcome::Refused(GoogleLinkRefusal::AlreadyLinked)) => {
            return Ok(closed_with_clear(ApiError::GoogleAlreadyLinked));
        }
        Ok(GoogleLinkOutcome::Refused(GoogleLinkRefusal::AccountDisabled)) => {
            return Ok(closed_with_clear(ApiError::AccountDisabled));
        }
        Err(error) => return Err(unavailable(error)),
    };
    let mut response = establish_session(&state, client, session, None, false).await?;
    if response.status() == StatusCode::OK || response.status() == StatusCode::FORBIDDEN {
        clear_google_cookies(response.headers_mut());
    }
    Ok(with_security_headers(response))
}

/// `DELETE /api/v1/auth/google`: cancels a pending Google sign-in attempt without requiring the
/// Google feature flag or a session cookie. Never unlinks an existing account link.
pub(super) async fn cancel(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let (parts, _) = request.into_parts();
    admit(&state, &parts, &GOOGLE_CANCEL).await?;
    match read_google_cookie(&parts.headers) {
        GoogleCookieState::Missing => {}
        GoogleCookieState::Ambiguous => {
            return Err(ApiError::Validation {
                field: "google",
                message: "ambiguous google sign-in cookie".into(),
            });
        }
        GoogleCookieState::Present(parsed) => {
            let client = state
                .sign_in
                .as_ref()
                .ok_or(ApiError::AuthorityNotConfigured)?;
            client
                .cancel_google_sign_in(&parsed.handle)
                .await
                .map_err(unavailable)?;
        }
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    clear_google_cookies(response.headers_mut());
    Ok(with_security_headers(response))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_cookie_round_trips_and_refuses_tampering_or_duplicates() {
        let handle = "vink_g1.018f3c2e00007000800000000000c001.abcDEF012_-xyz";
        let encoded = encode_google_cookie(handle, Some("/desk?tab=drafts")).unwrap();
        let mut headers = axum::http::HeaderMap::new();
        headers.append(
            header::COOKIE,
            HeaderValue::from_str(&format!("{GOOGLE_COOKIE}={encoded}")).unwrap(),
        );
        assert_eq!(
            read_google_cookie(&headers),
            GoogleCookieState::Present(GoogleCookie {
                handle: handle.into(),
                next: Some("/desk?tab=drafts".into()),
            })
        );
        // External `next` is dropped at encode time.
        let stripped = encode_google_cookie(handle, Some("https://evil.example")).unwrap();
        assert_eq!(stripped, handle);
        // Duplicate cookie is ambiguous.
        headers.append(
            header::COOKIE,
            HeaderValue::from_str(&format!("{GOOGLE_COOKIE}={handle}")).unwrap(),
        );
        assert_eq!(read_google_cookie(&headers), GoogleCookieState::Ambiguous);
    }

    #[test]
    fn callback_query_parser_is_strict() {
        assert!(matches!(
            parse_callback_query(Some("state=s1&code=c1&scope=openid+email")),
            Some(CallbackQuery::Code { state, code }) if state == "s1" && code == "c1"
        ));
        assert!(matches!(
            parse_callback_query(Some("state=s1&error=access_denied&error_description=ignored")),
            Some(CallbackQuery::Error { state, error }) if state == "s1" && error == "access_denied"
        ));
        for bad in [
            None,
            Some(""),
            Some("state=s1"),
            Some("code=c1"),
            Some("state=s1&code=c1&error=access_denied"),
            Some("state=s1&state=s2&code=c1"),
            Some("state=s1&code=c1&code=c2"),
            Some("state=s1&error=a&error=b"),
            Some("state=&code=c1"),
            Some("state=s1&code="),
            Some("state=s1&error="),
        ] {
            assert!(parse_callback_query(bad).is_none(), "should reject {bad:?}");
        }
    }

    #[test]
    fn callback_location_encodes_next_once_and_drops_unsafe_targets() {
        assert_eq!(
            callback_location("ok", Some("/desk?tab=drafts")),
            "/me?google=ok&next=%2Fdesk%3Ftab%3Ddrafts"
        );
        assert_eq!(
            callback_location("ok", Some("https://evil.example")),
            "/me?google=ok"
        );
        assert_eq!(callback_location("closed", None), "/me?google=closed");
    }

    #[test]
    fn google_fixtures_match_json_and_protobuf() {
        use crate::http::proto_fixtures::{assert_pair, request};
        use prost::Message as _;
        let req: StartGoogleRequest = request(
            "auth.google.start.request.pb",
            auth_pb::GoogleSignInStartRequest {
                next: Some("/desk?tab=drafts".into()),
            },
        );
        assert_eq!(req.next.as_deref(), Some("/desk?tab=drafts"));
        let start_url = "https://accounts.google.com/o/oauth2/v2/auth?client_id=client&redirect_uri=https%3A%2F%2Fvink.example%2Fapi%2Fv1%2Fauth%2Fgoogle%2Fcallback&response_type=code&scope=openid+email&state=fixture_state&nonce=fixture_nonce&code_challenge=fixture_challenge&code_challenge_method=S256";
        assert_pair(
            "auth.google.start.response.json",
            "auth.google.start.response.pb",
            &GoogleSignInStarted {
                authorize_url: start_url.into(),
            },
        );
        assert_pair(
            "auth.session.anonymous.google_available.json",
            "auth.session.anonymous.google_available.pb",
            &SessionState {
                state: SessionStateKind::Anonymous,
                principal_id: None,
                account: None,
                registration_required: None,
                google_available: Some(true),
            },
        );
        let err_pb = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("contracts/http/v1/fixtures/error.google_already_linked.pb"),
        )
        .unwrap();
        let decoded = crate::http::proto::common_pb::ErrorEnvelope::decode(err_pb.as_slice())
            .unwrap()
            .error
            .unwrap();
        let env = ApiError::GoogleAlreadyLinked.envelope();
        assert_eq!(decoded.code, env.error.code);
        assert_eq!(decoded.message, env.error.message);
    }
}
