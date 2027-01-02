//! Browser-facing Google OIDC sign-in routes for Product (#1243, PR 4).
//!
//! `POST /api/v1/auth/google/start`, `POST /api/v1/auth/google/link/complete` and
//! `DELETE /api/v1/auth/google` sit inside `wire::negotiate` and inherit `require_same_origin`.
//! `GET /api/v1/auth/google/callback` sits outside `wire::negotiate` so browser navigations with
//! `Accept: text/html` succeed. Axum also dispatches `HEAD` to a `GET` route, so the handler itself
//! refuses every other method before it reads the cookie or reaches T1. Every response of these
//! handlers carries `Cache-Control: no-store` and `Referrer-Policy: no-referrer`.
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
// The bounds Identity puts on the same fields (`contract::GoogleCompleteRequest`): a longer value is
// malformed input (`closed`), not a `400` from Identity that would read as an outage.
const MAX_STATE_BYTES: usize = 256;
const MAX_CODE_BYTES: usize = 2048;
const MAX_ERROR_BYTES: usize = 128;
const CAPABILITY_TIMEOUT: Duration = Duration::from_secs(1);
const CAPABILITY_AVAILABLE_TTL: Duration = Duration::from_secs(10);
const CAPABILITY_UNAVAILABLE_TTL: Duration = Duration::from_secs(5);
const REFERRER_POLICY_NO_REFERRER: &str = "no-referrer";

/// Encodes `next` inside the `GOOGLE_COOKIE` value using only RFC 6265 cookie-safe characters,
/// keeping `~` reserved as the single separator between handle and `next`.
const COOKIE_NEXT_ENCODE: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.');

/// Short-TTL, single-flight cache of Identity's `operations.google` capability (`CHOICE-01`).
/// Only the holder of `refresh` writes `entry`, and a timed-out call is dropped, so a late answer
/// can never overwrite a newer one.
#[derive(Default)]
pub(in crate::http) struct CapabilityCache {
    entry: StdMutex<Option<(Instant, bool, Duration)>>,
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
        *self.entry.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((Instant::now(), available, ttl));
        available.then_some(true)
    }

    fn fresh_entry(&self) -> Option<bool> {
        let (recorded_at, available, ttl) =
            (*self.entry.lock().unwrap_or_else(|e| e.into_inner()))?;
        (recorded_at.elapsed() < ttl).then_some(available)
    }

    fn last_value(&self) -> Option<bool> {
        self.entry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .map(|(_, available, _)| available)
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

#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub struct GoogleSignInStarted {
    pub authorize_url: String,
}

/// `authorize_url` carries `state` and `nonce`.
impl std::fmt::Debug for GoogleSignInStarted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleSignInStarted")
            .field("authorize_url", &"<redacted>")
            .finish()
    }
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

fn google_client(state: &AppState) -> Result<&IdentityClient, ApiError> {
    state
        .sign_in
        .as_ref()
        .filter(|_| state.sign_in_enabled && state.google_enabled)
        .ok_or(ApiError::AuthorityNotConfigured)
}

pub(super) fn clear_google_cookies(headers: &mut axum::http::HeaderMap) {
    headers.append(
        header::SET_COOKIE,
        clear_with_same_site(GOOGLE_COOKIE, "Lax"),
    );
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

#[derive(PartialEq, Eq)]
struct GoogleCookie {
    handle: String,
    next: Option<String>,
}

/// `handle` carries the browser secret of the attempt.
impl std::fmt::Debug for GoogleCookie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleCookie")
            .field("handle", &"<redacted>")
            .field("next", &self.next)
            .finish()
    }
}

#[derive(Debug, PartialEq, Eq)]
enum GoogleCookieState {
    Missing,
    Ambiguous,
    Present(GoogleCookie),
}

fn read_google_cookie(headers: &axum::http::HeaderMap) -> GoogleCookieState {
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

/// Cancels the Google sign-in this browser still holds, whatever `VINK_AUTH_GOOGLE` says and
/// whether or not there is a session. `Ok(true)`: temporary Google cookies were presented and can
/// be cleared. An error keeps the handle so the person can retry.
///
/// Only the handle matters here. A single value Identity could never have issued names nothing to
/// cancel, so it is cleared instead of blocking sign-in and logout until it expires. Repeated
/// cookies stay refused: no browser sends the same `__Host-` name twice.
pub(super) async fn cancel_pending_google(
    state: &AppState,
    headers: &axum::http::HeaderMap,
) -> Result<bool, ApiError> {
    let mut values = cookie_values(headers, GOOGLE_COOKIE);
    let Some(raw) = values.next() else {
        return Ok(cookie_values(headers, GOOGLE_CONFIRM_COOKIE)
            .next()
            .is_some());
    };
    if values.next().is_some() {
        return Err(ApiError::Validation {
            field: "google",
            message: "ambiguous google sign-in cookie".into(),
        });
    }
    let handle = raw.split('~').next().unwrap_or_default();
    if acceptable_handle(handle) {
        state
            .sign_in
            .as_ref()
            .ok_or(ApiError::AuthorityNotConfigured)?
            .cancel_google_sign_in(handle)
            .await
            .map_err(unavailable)?;
    }
    Ok(true)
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
        let (slot, max_bytes) = match key.as_ref() {
            "state" => (&mut state, MAX_STATE_BYTES),
            "code" => (&mut code, MAX_CODE_BYTES),
            "error" => (&mut error, MAX_ERROR_BYTES),
            _ => continue,
        };
        if slot.is_some() || !valid_param(&value, max_bytes) {
            return None;
        }
        *slot = Some(value.into_owned());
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
    let headers = parts.headers.clone();
    let req: StartGoogleRequest = wire_json(parts, body).await?;
    let next = req.next.as_deref().and_then(safe_internal_next);
    cancel_pending_google(&state, &headers).await?;
    let started = client.start_google_sign_in().await.map_err(unavailable)?;
    if !started.authorize_url.starts_with(GOOGLE_AUTHORIZE_PREFIX) {
        tracing::error!("identity returned an unexpected google authorize endpoint");
        return Err(ApiError::DependencyUnavailable);
    }
    let encoded = encode_google_cookie(&started.handle, next.as_deref())
        .ok_or(ApiError::DependencyUnavailable)?;
    let max_age = seconds_until(started.expires_at).min(MAX_GOOGLE_COOKIE_AGE_SECONDS);
    let set =
        cookie(GOOGLE_COOKIE, &encoded, "Lax", max_age).ok_or(ApiError::DependencyUnavailable)?;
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

/// `GET /api/v1/auth/google/callback`: mounted outside `wire::negotiate` so browsers navigate
/// directly with `Accept: text/html`. Axum routes `HEAD` here too, so it is refused before anything
/// is read or consumed.
pub(super) async fn callback(
    State(state): State<AppState>,
    method: Method,
    request: axum::extract::Request,
) -> Response {
    if method != Method::GET {
        return with_security_headers(
            (StatusCode::METHOD_NOT_ALLOWED, [(header::ALLOW, "GET")]).into_response(),
        );
    }
    let (parts, _) = request.into_parts();
    let google_cookie = read_google_cookie(&parts.headers);
    // The attempt is untouched on the next three answers, so its `next` still applies.
    let pending_next = match &google_cookie {
        GoogleCookieState::Present(cookie) => cookie.next.as_deref(),
        GoogleCookieState::Missing | GoogleCookieState::Ambiguous => None,
    };
    let Ok(client) = google_client(&state) else {
        return redirect("unavailable", pending_next, false, &[]);
    };
    match admit(&state, &parts, &GOOGLE_CALLBACK).await {
        Ok(()) => {}
        Err(ApiError::RateLimited { .. }) => return redirect("limited", pending_next, false, &[]),
        Err(_) => return redirect("unavailable", pending_next, false, &[]),
    }
    let Some(query) = parse_callback_query(parts.uri.query()) else {
        return redirect("closed", None, false, &[]);
    };
    let GoogleCookieState::Present(google_cookie) = &google_cookie else {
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
        Err(_) => return redirect("unavailable", next, false, &[]),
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
        GoogleCompleteOutcome::Pending(challenge) => match factors::pending_cookie(&challenge) {
            Ok(set) => redirect("second_factor_required", next, true, &[set]),
            Err(_) => redirect("unavailable", next, false, &[]),
        },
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
    let (GoogleCookieState::Present(google_cookie), ConfirmCookieState::Present(confirm_handle)) =
        (read_google_cookie(&headers), read_confirm_cookie(&headers))
    else {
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
        Ok(GoogleLinkOutcome::Pending(challenge)) => {
            let mut response = factors::pending(challenge, false)?;
            clear_google_cookies(response.headers_mut());
            return Ok(with_security_headers(response));
        }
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
    // T3 spent the code, so the attempt is over whatever the App decides about the new session:
    // keeping the cookies on a `503` would only let the person retype a dead code.
    Ok(
        match establish_session(&state, client, session, None, Exchange::Direct).await {
            Ok(mut response) => {
                clear_google_cookies(response.headers_mut());
                with_security_headers(response)
            }
            Err(error) => closed_with_clear(error),
        },
    )
}

/// `DELETE /api/v1/auth/google`: cancels a pending Google sign-in attempt without requiring the
/// Google feature flag or a session cookie. Never unlinks an existing account link.
pub(super) async fn cancel(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let (parts, _) = request.into_parts();
    admit(&state, &parts, &GOOGLE_CANCEL).await?;
    cancel_pending_google(&state, &parts.headers).await?;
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
        // The browser holds this value, so an edited `next` is checked again when it comes back.
        let read = |value: &str| {
            let mut headers = axum::http::HeaderMap::new();
            headers.append(
                header::COOKIE,
                HeaderValue::from_str(&format!("{GOOGLE_COOKIE}={value}")).unwrap(),
            );
            read_google_cookie(&headers)
        };
        let long = format!("%2Fdesk%3Fpad%3D{}", "a".repeat(600));
        for tampered in [
            "https%3A%2F%2Fevil.example",
            "%2F%2Fevil.example",
            "%2F%252Fevil.example",
            "%2F%25252Fevil.example",
            "%2F%40t%C3%A1c-gi%E1%BA%A3",
            "%2Fdesk%0D%0ALocation%3A%20x",
            "%FF%FE",
            "",
            long.as_str(),
        ] {
            assert_eq!(
                read(&format!("{handle}~{tampered}")),
                GoogleCookieState::Present(GoogleCookie {
                    handle: handle.into(),
                    next: None,
                }),
                "{tampered}"
            );
        }
        for malformed in ["", "~%2Fdesk", "a=b", &format!("{handle}~%2Fdesk~x")] {
            assert_eq!(read(malformed), GoogleCookieState::Ambiguous, "{malformed}");
        }
        assert!(!format!("{:?}", read(handle)).contains(handle));
        let started = GoogleSignInStarted {
            authorize_url: format!("{GOOGLE_AUTHORIZE_PREFIX}state=marker"),
        };
        assert!(!format!("{started:?}").contains("marker"));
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
        // Anything Identity would refuse as malformed stops here.
        for (field, max) in [
            ("state", MAX_STATE_BYTES),
            ("code", MAX_CODE_BYTES),
            ("error", MAX_ERROR_BYTES),
        ] {
            let query = |len: usize| {
                let value = "a".repeat(len);
                match field {
                    "state" => format!("state={value}&code=c1"),
                    other => format!("state=s1&{other}={value}"),
                }
            };
            assert!(parse_callback_query(Some(&query(max))).is_some(), "{field}");
            assert!(
                parse_callback_query(Some(&query(max + 1))).is_none(),
                "{field}"
            );
        }
    }

    #[test]
    fn sketch_destination_survives_cookie_and_callback_once() {
        let handle = "vink_g1.018f3c2e00007000800000000000c001.abcDEF012_-xyz";
        let target = "/desk/new?sketch=00000000-1519-4000-8000-000000000001";
        let encoded = encode_google_cookie(handle, Some(target)).unwrap();
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(
            header::COOKIE,
            format!("{GOOGLE_COOKIE}={encoded}").parse().unwrap(),
        );
        let GoogleCookieState::Present(cookie) = read_google_cookie(&headers) else {
            panic!()
        };
        assert_eq!(cookie.next.as_deref(), Some(target));
        for outcome in ["ok", "confirm", "second_factor_required"] {
            assert_eq!(
                callback_location(outcome, cookie.next.as_deref()),
                format!(
                    "/me?google={outcome}&next=%2Fdesk%2Fnew%3Fsketch%3D00000000-1519-4000-8000-000000000001"
                )
            );
        }
        assert_eq!(
            encode_google_cookie(handle, Some(&format!("{target}&next=//example.org"))).unwrap(),
            handle
        );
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
