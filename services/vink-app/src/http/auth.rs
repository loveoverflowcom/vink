//! Sign-in API (D-05/S-03 spike): the browser-facing side of the native email-code authority.
//!
//! The browser never reaches Identity. These routes forward to it through the App's client and
//! keep every secret out of page scripts: the challenge handle and the session credential travel
//! only in `__Host-` cookies (`Secure`, `HttpOnly`, `Path=/`); response bodies never contain them.
//! Unsafe methods inherit the API's same-origin check, and all answers are `no-store`.
//!
//! Authentication (Identity) is kept apart from authorization (the App): completing a challenge
//! yields a session for a *subject*; the App then reads its own binding and suspension list.
//! A new subject gets no principal until `POST /auth/principal` provisions one with a pen name.
//!
//! Abuse protection: asking for and answering codes are counted per client network
//! ([`crate::domain::abuse`]) in the App database before Identity is called; a refused or
//! uncountable request never reaches Identity. Identity adds its own per-address, per-account and
//! global ceilings. Production activation is explicit (`VINK_AUTH_SIGN_IN`).

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;

use axum::extract::rejection::JsonRejection;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequest, State};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use tower_http::set_header::SetResponseHeaderLayer;
use uuid::Uuid;

use super::proto::{auth_pb, rfc3339};
use super::wire::{FromProto, ToProto, WireBody, WireBodyRejection, Wired, required};
use super::{Actor, ApiError, AppState, client_network, cookie, cookie_values, single_cookie};
use crate::application::Vink;
use crate::application::account::AccountError;
use crate::application::ports::{RateLimitStore, StoreError};
use crate::application::profile::ModeratorCapabilities;
use crate::domain::abuse::{
    Admission, Network, PASSWORD_LOGIN, PASSWORD_REGISTER, REGISTER_CHALLENGE, REGISTER_VERIFY,
    RateLimit, SIGN_IN_CHALLENGE, SIGN_IN_COMPLETE,
};
use crate::domain::ids::PrincipalId;
use crate::domain::principal::{PrincipalKind, Standing, SubjectKey};
use crate::identity::client::{
    CallError, ChallengeRefusal, IssuedSession, LoginIdentifier, MAX_CREDENTIAL_BYTES,
    PasswordLoginError, PasswordLoginOutcome, PasswordRegisterError, PasswordRegisterOutcome,
    SignIn, StartError, Verification, VerifiedEmail, VerifiedEmailError, VerifyRegistration,
    challenge_handle_id,
};
use crate::identity::{IdentityClient, Resolution, SESSION_COOKIE, bind, presented_credential};

mod deletion;
mod factors;
pub(super) mod google;
mod recovery;
pub(super) mod staff;

/// Holds the challenge handle between "send me a code" and "here is the code". `Strict`: the
/// completion is a same-origin request, so no cross-site navigation ever carries it.
pub const CHALLENGE_COOKIE: &str = "__Host-vink_sign_in";

/// Registration OTP proof is scoped independently of login and deletion.
pub const REGISTER_COOKIE: &str = "__Host-vink_register";

/// Independent 30-minute registration session issued after proving mailbox control (Stage 2 or
/// new-mailbox email OTP sign-in). `Strict`, `Secure`, `HttpOnly`, fixed expiry, never a login session.
pub const REGISTER_SESSION_COOKIE: &str = "__Host-vink_reg_session";
// Allows a 4096-byte password even when JSON uses six bytes per byte of input. Also the
// `max_request_bytes` of every negotiated auth command.
pub(super) const AUTH_BODY_LIMIT: usize = 32 * 1024;

pub(super) fn google_routes() -> Router<AppState> {
    Router::new()
        .route("/auth/google/start", post(google::start))
        .route("/auth/google/link/complete", post(google::link_complete))
        .route("/auth/google", axum::routing::delete(google::cancel))
        .route_layer(axum::middleware::from_fn(super::wire::negotiate))
        // Only the browser redirect accepts text/html. The handler refuses HEAD.
        .route("/auth/google/callback", get(google::callback))
        .layer(DefaultBodyLimit::max(AUTH_BODY_LIMIT))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

pub fn routes() -> Router<AppState> {
    let negotiated = Router::new()
        .merge(factors::routes())
        .route("/auth/sign-in/challenges", post(start_sign_in))
        .route("/auth/sign-in/complete", post(complete_sign_in))
        .route("/auth/password/register", post(register))
        .route("/auth/login", post(login))
        .route("/auth/email", get(verified_email))
        .route(
            "/auth/password/register/challenges",
            post(start_registration),
        )
        .route("/auth/password/register/verify", post(verify_registration))
        .route(
            "/auth/password/register/session",
            axum::routing::delete(revoke_registration_session),
        )
        .route("/auth/password/reset/challenges", post(recovery::start))
        .route("/auth/password/reset/complete", post(recovery::complete))
        .route("/auth/password/reset/status", get(recovery::status))
        .route("/auth/account-deletion/challenges", post(deletion::start))
        .route("/auth/account-deletion/confirm", post(deletion::confirm))
        .route("/auth/account-deletion/status", post(deletion::status))
        .route("/auth/session", get(session_state).delete(sign_out))
        .route("/auth/session/account", get(current_account))
        .route("/auth/principal", post(provision_principal))
        .route_layer(axum::middleware::from_fn(super::wire::negotiate));
    // JSON-only aliases kept for cached and rollback Web revisions (`compat_alias_pending_retire`).
    // Retirement criteria: #824.
    let aliases = Router::new()
        .route("/auth/register", post(register))
        .route("/auth/password/login", post(login));
    negotiated
        .merge(aliases)
        .layer(DefaultBodyLimit::max(AUTH_BODY_LIMIT))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartSignInRequest {
    pub email: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChallengeSent {
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompleteSignInRequest {
    pub code: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerifyRegistrationCodeRequest {
    pub code: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegistrationVerified {
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    pub masked_email: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegistrationRequired {
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    pub masked_email: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterRequest {
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub code: Option<String>,
    /// Only a Web from before #1357 sends one.
    #[serde(default)]
    pub username: Option<String>,
    pub password: String,
}

impl std::fmt::Debug for RegisterRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RegisterRequest")
            .field("email", &"<redacted>")
            .field("username", &"<redacted>")
            .field("password", &"<redacted>")
            .finish()
    }
}

/// Exactly one of `email` and the deprecated `username`; [`one_identifier`] decides.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    pub password: String,
}

impl std::fmt::Debug for LoginRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginRequest")
            .field("email", &"<redacted>")
            .field("username", &"<redacted>")
            .field("password", &"<redacted>")
            .finish()
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvisionPrincipalRequest {
    pub pen_name: String,
}

/// What the server decided about the presented session. Never contains a credential.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionState {
    pub state: SessionStateKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub principal_id: Option<String>,
    /// `GET /auth/session` only: the active account from the same resolution (#492), so a
    /// private page needs one round trip. Absent when it could not be read; `state` still holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<CurrentAccount>,
    /// `POST /auth/sign-in/complete` only: present when a brand-new mailbox verified via OTP in
    /// native mode must finish Stage 3 account setup with its 30-minute registration session cookie.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registration_required: Option<RegistrationRequired>,
    /// `GET /auth/session` for anonymous guests only: whether Google sign-in is currently enabled
    /// and reported available by Identity. Omitted on signed-in answers; `true` only enables the
    /// UI hint and never replaces server-side checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub google_available: Option<bool>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SessionStateKind {
    Anonymous,
    /// Signed in, no Vink principal yet: provision one with a pen name.
    NeedsPrincipal,
    Suspended,
    Active,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CurrentAccount {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moderation: Option<ModeratorCapabilities>,
    principal_id: String,
    display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    avatar: Option<crate::application::profile::AvatarRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notification_scope: Option<String>,
    /// This member may register Web Push in this environment (canary admission included).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    web_push_available: bool,
    account_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    automation: Option<AutomationContext>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
struct AutomationContext {
    #[serde(with = "time::serde::rfc3339")]
    token_expires_at: OffsetDateTime,
    new_works_remaining_today: u32,
    pending_reviews: u32,
    max_pending_reviews: u32,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProvisionedPrincipal {
    pub principal_id: String,
    /// `false`: the subject already had this principal (a retry); the pen name was not changed.
    pub created: bool,
}

pub type AdmitFuture<'a> = Pin<Box<dyn Future<Output = Result<Admission, StoreError>> + Send + 'a>>;

/// Counts one sign-in request of a network and decides. Shared by every App process when backed
/// by the App database ([`Vink`]); replaceable in tests.
pub trait SignInLimiter: Send + Sync + 'static {
    fn admit<'a>(&'a self, limit: &'a RateLimit, network: Network) -> AdmitFuture<'a>;

    /// Counts one request of a principal, whichever credential it used (#1280).
    fn admit_principal<'a>(
        &'a self,
        limit: &'a RateLimit,
        principal: PrincipalId,
    ) -> AdmitFuture<'a>;
}

impl<S> SignInLimiter for Vink<S>
where
    S: RateLimitStore + 'static,
{
    fn admit<'a>(&'a self, limit: &'a RateLimit, network: Network) -> AdmitFuture<'a> {
        Box::pin(async move { Vink::admit(self, limit, &network).await })
    }

    fn admit_principal<'a>(
        &'a self,
        limit: &'a RateLimit,
        principal: PrincipalId,
    ) -> AdmitFuture<'a> {
        Box::pin(async move { Vink::admit_principal(self, limit, principal).await })
    }
}

/// The sign-in client, only while new sessions may be started.
fn sign_in_client(state: &AppState) -> Result<&IdentityClient, ApiError> {
    state
        .sign_in
        .as_ref()
        .filter(|_| state.sign_in_enabled)
        .ok_or(ApiError::AuthorityNotConfigured)
}

/// The client network of a request: the TCP peer, or behind a trusted proxy the right-most
/// untrusted `X-Forwarded-For` hop.
fn network(state: &AppState, parts: &Parts) -> Option<Network> {
    let peer = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0);
    client_network(state, &parts.headers, peer)
}

/// Counts this request against `limit`. Fails closed: an unknown peer or an unreachable counter
/// is `503`, never an unlimited request.
async fn admit(state: &AppState, parts: &Parts, limit: &RateLimit) -> Result<(), ApiError> {
    let Some(network) = network(state, parts) else {
        tracing::error!("sign-in request without a peer address; refused");
        return Err(ApiError::DependencyUnavailable);
    };
    admit_network(state, network, limit).await
}

async fn admit_network(
    state: &AppState,
    network: Network,
    limit: &RateLimit,
) -> Result<(), ApiError> {
    match state.limiter.admit(limit, network).await {
        Ok(Admission::Admitted) => Ok(()),
        Ok(Admission::Refused {
            retry_after_seconds,
        }) => {
            tracing::warn!(
                bucket = limit.bucket,
                "sign-in request refused: network ceiling"
            );
            Err(ApiError::RateLimited {
                retry_after_seconds: Some(retry_after_seconds),
            })
        }
        Err(_) => {
            tracing::warn!(
                bucket = limit.bucket,
                "sign-in rate limit cannot be counted"
            );
            Err(ApiError::DependencyUnavailable)
        }
    }
}

pub(super) async fn json<T: serde::de::DeserializeOwned>(
    parts: Parts,
    body: axum::body::Body,
) -> Result<T, ApiError> {
    let request = axum::extract::Request::from_parts(parts, body);
    json_body(<Json<T> as FromRequest<()>>::from_request(request, &()).await)
}

/// The body of a negotiated auth command: Protobuf by `Content-Type` inside a negotiated route,
/// otherwise the historical JSON reading of [`json`].
pub(super) async fn wire_json<T: serde::de::DeserializeOwned + FromProto>(
    parts: Parts,
    body: axum::body::Body,
) -> Result<T, ApiError> {
    if !super::wire::negotiating() {
        return json(parts, body).await;
    }
    let request = axum::extract::Request::from_parts(parts, body);
    match <WireBody<T> as FromRequest<()>>::from_request(request, &()).await {
        Ok(WireBody(value)) => Ok(value),
        Err(WireBodyRejection::Json(rejection)) => json_body(Err(rejection)),
        Err(WireBodyRejection::Api(error)) => Err(error),
    }
}

/// Masks a verified mailbox address (`minhan@example.com` → `m***@example.com`).
/// Called *only* after the person has proven mailbox ownership via 6-digit OTP; never used for
/// pre-verification lookups or `@handle` lookups.
pub(crate) fn mask_email(address: &str) -> String {
    let Some((local, domain)) = address.split_once('@') else {
        return "***".to_owned();
    };
    let mut chars = local.chars();
    let Some(first) = chars.next() else {
        return format!("***@{domain}");
    };
    if chars.next().is_some() {
        format!("{first}***@{domain}")
    } else {
        format!("***@{domain}")
    }
}

fn clear(name: &str) -> HeaderValue {
    clear_with_same_site(name, "Lax")
}

fn clear_with_same_site(name: &str, same_site: &str) -> HeaderValue {
    cookie(name, "", same_site, 0).expect("static cookie")
}

fn seconds_until(at: OffsetDateTime) -> i64 {
    (at - OffsetDateTime::now_utc()).whole_seconds().max(0)
}

fn json_body<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, ApiError> {
    body.map(|Json(body)| body)
        .map_err(|_| ApiError::Validation {
            field: "body",
            message: "invalid or oversized JSON request body".into(),
        })
}

fn unavailable(error: CallError) -> ApiError {
    match error {
        CallError::NoAuthority => ApiError::AuthorityNotConfigured,
        CallError::Unavailable(failure) => {
            tracing::warn!(
                reason = failure.label(),
                "identity could not answer sign-in"
            );
            ApiError::DependencyUnavailable
        }
    }
}

/// `POST /auth/sign-in/challenges`: Identity issues a code (mailed by its worker); the handle
/// goes into a cookie.
async fn start_sign_in(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    start_guest_challenge(state, request, false).await
}

async fn start_registration(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    start_guest_challenge(state, request, true).await
}

async fn start_guest_challenge(
    state: AppState,
    request: axum::extract::Request,
    registration: bool,
) -> Result<Response, ApiError> {
    let client = sign_in_client(&state)?;
    let (parts, body) = request.into_parts();
    admit(
        &state,
        &parts,
        if registration {
            &REGISTER_CHALLENGE
        } else {
            &SIGN_IN_CHALLENGE
        },
    )
    .await?;
    if registration {
        require_registration_guest(client, &parts).await?;
    }
    let request: StartSignInRequest = wire_json(parts, body).await?;
    let challenge = match if registration {
        client.start_registration(request.email.trim()).await
    } else {
        client.start_sign_in(request.email.trim()).await
    } {
        Ok(challenge) => challenge,
        Err(StartError::InvalidEmail) => {
            return Err(ApiError::Validation {
                field: "email",
                message: "email must be a mailbox address".into(),
            });
        }
        Err(StartError::RateLimited) => {
            return Err(ApiError::RateLimited {
                retry_after_seconds: None,
            });
        }
        Err(StartError::Call(error)) => return Err(unavailable(error)),
    };
    let set = cookie(
        if registration {
            REGISTER_COOKIE
        } else {
            CHALLENGE_COOKIE
        },
        &challenge.handle,
        "Strict",
        seconds_until(challenge.expires_at),
    )
    .ok_or(ApiError::DependencyUnavailable)?;
    Ok((
        StatusCode::ACCEPTED,
        [(header::SET_COOKIE, set)],
        Wired(ChallengeSent {
            expires_at: challenge.expires_at,
        }),
    )
        .into_response())
}

/// `POST /auth/sign-in/complete`: answers the challenge in the cookie. On success the session
/// credential is set as a cookie and the App reports whether a principal is bound. A suspended
/// principal or an undecidable directory revokes the fresh session and sets no cookie. A session
/// the browser presented before is revoked once the new one is delivered, so signing in again
/// never leaves an orphaned session behind.
async fn complete_sign_in(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let client = sign_in_client(&state)?;
    let (parts, body) = request.into_parts();
    admit(&state, &parts, &SIGN_IN_COMPLETE).await?;
    let previous = single_cookie(&parts.headers, SESSION_COOKIE).map(str::to_string);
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
    let Some(handle) = single_cookie(&headers, CHALLENGE_COOKIE) else {
        return Ok(closed());
    };
    let session = match client.complete_sign_in(handle, &code).await {
        Ok(SignIn::Pending(challenge)) => return factors::pending(challenge, true),
        Ok(SignIn::Authenticated(session)) => session,
        Ok(SignIn::RegistrationRequired(reg)) => {
            let clear_google = match google::cancel_pending_google(&state, &headers).await {
                Ok(clear_google) => clear_google,
                Err(error) => {
                    let _ = client.revoke_registration(&reg.token).await;
                    return Err(error);
                }
            };
            let set = cookie(
                REGISTER_SESSION_COOKIE,
                &reg.token,
                "Strict",
                seconds_until(reg.expires_at),
            )
            .ok_or(ApiError::DependencyUnavailable)?;
            let mut response = Wired(SessionState {
                state: SessionStateKind::Anonymous,
                principal_id: None,
                account: None,
                registration_required: Some(RegistrationRequired {
                    expires_at: reg.expires_at,
                    masked_email: mask_email(&reg.email),
                }),
                google_available: None,
            })
            .into_response();
            let headers = response.headers_mut();
            headers.append(header::SET_COOKIE, set);
            headers.append(header::SET_COOKIE, clear(CHALLENGE_COOKIE));
            if clear_google {
                google::clear_google_cookies(headers);
            }
            return Ok(response);
        }
        Ok(SignIn::Refused(ChallengeRefusal::InvalidCode)) => return Err(ApiError::CodeRejected),
        Ok(SignIn::Refused(ChallengeRefusal::ChallengeClosed)) => return Ok(closed()),
        Ok(SignIn::Refused(ChallengeRefusal::AccountDisabled)) => {
            return Ok(with_cleared(ApiError::AccountDisabled.into_response()));
        }
        Err(error) => return Err(unavailable(error)),
    };
    let clear_google = match google::cancel_pending_google(&state, &headers).await {
        Ok(clear_google) => clear_google,
        Err(error) => {
            let _ = client
                .revoke_for(
                    &session.credential,
                    crate::identity::SessionPurpose::Product,
                )
                .await;
            return Err(error);
        }
    };
    let mut response =
        establish_session(&state, client, session, previous, Exchange::Email).await?;
    if clear_google {
        google::clear_google_cookies(response.headers_mut());
    }
    Ok(response)
}

/// `POST /auth/password/register/verify`: Stage 2 of 3-stage registration. Verifies the 6-digit
/// OTP, consumes it immediately and either tells the verified mailbox owner that an account
/// already exists (`409 email_already_registered`) or issues a 30-minute `SameSite=Strict`
/// registration session cookie (`__Host-vink_reg_session`) for Stage 3.
async fn verify_registration(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let client = sign_in_client(&state)?;
    let (parts, body) = request.into_parts();
    admit(&state, &parts, &REGISTER_VERIFY).await?;
    require_registration_guest(client, &parts).await?;
    let handle = single_cookie(&parts.headers, REGISTER_COOKIE).map(str::to_owned);
    let request: VerifyRegistrationCodeRequest = wire_json(parts, body).await?;
    let code: String = request
        .code
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ApiError::Validation {
            field: "code",
            message: "code must contain six digits".into(),
        });
    }
    let Some(handle) = handle else {
        let mut response = ApiError::ChallengeClosed.into_response();
        response
            .headers_mut()
            .append(header::SET_COOKIE, clear(REGISTER_COOKIE));
        return Ok(response);
    };
    match client.verify_registration(&handle, &code).await {
        Ok(VerifyRegistration::Verified(reg)) => {
            let set = cookie(
                REGISTER_SESSION_COOKIE,
                &reg.token,
                "Strict",
                seconds_until(reg.expires_at),
            )
            .ok_or(ApiError::DependencyUnavailable)?;
            let mut response = Wired(RegistrationVerified {
                expires_at: reg.expires_at,
                masked_email: mask_email(&reg.email),
            })
            .into_response();
            let headers = response.headers_mut();
            headers.append(header::SET_COOKIE, set);
            headers.append(header::SET_COOKIE, clear(REGISTER_COOKIE));
            Ok(response)
        }
        Ok(VerifyRegistration::AlreadyRegistered) => {
            let mut response = ApiError::EmailAlreadyRegistered.into_response();
            response
                .headers_mut()
                .append(header::SET_COOKIE, clear(REGISTER_COOKIE));
            Ok(response)
        }
        Ok(VerifyRegistration::Refused(ChallengeRefusal::InvalidCode)) => {
            Err(ApiError::CodeRejected)
        }
        Ok(VerifyRegistration::Refused(
            ChallengeRefusal::ChallengeClosed | ChallengeRefusal::AccountDisabled,
        )) => {
            let mut response = ApiError::ChallengeClosed.into_response();
            response
                .headers_mut()
                .append(header::SET_COOKIE, clear(REGISTER_COOKIE));
            Ok(response)
        }
        Err(error) => Err(unavailable(error)),
    }
}

/// `DELETE /auth/password/register/session`: invalidates the active 30-minute registration
/// session server-side (e.g. when changing email in Stage 3) and clears both registration cookies.
async fn revoke_registration_session(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let (parts, _) = request.into_parts();
    if let Some(token) = single_cookie(&parts.headers, REGISTER_SESSION_COOKIE) {
        // A missing or unreachable authority cannot confirm revocation. Keep the cookie for retry.
        let client = state
            .sign_in
            .as_ref()
            .ok_or(ApiError::AuthorityNotConfigured)?;
        client
            .revoke_registration(token)
            .await
            .map_err(unavailable)?;
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    let headers = response.headers_mut();
    headers.append(header::SET_COOKIE, clear(REGISTER_SESSION_COOKIE));
    headers.append(header::SET_COOKIE, clear(REGISTER_COOKIE));
    Ok(response)
}

/// `POST /auth/register` (and `/auth/password/register`): native password registration.
/// Stage 3 uses the `__Host-vink_reg_session` cookie (30-minute fixed registration session);
/// legacy `{email, code, password}` with `__Host-vink_register` stays supported during
/// rolling rollout and always uses its own challenge.
async fn register(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let client = sign_in_client(&state)?;
    let (parts, body) = request.into_parts();
    admit(&state, &parts, &PASSWORD_REGISTER).await?;
    require_registration_guest(client, &parts).await?;
    let reg_session = single_cookie(&parts.headers, REGISTER_SESSION_COOKIE).map(str::to_owned);
    let legacy_handle = single_cookie(&parts.headers, REGISTER_COOKIE).map(str::to_owned);
    let headers = parts.headers.clone();
    let request: RegisterRequest = wire_json(parts, body).await?;
    // A legacy OTP request must never spend a registration cookie from another tab.
    let outcome = if request.code.is_none() {
        let Some(token) = reg_session else {
            let mut response = ApiError::RegistrationSessionExpired.into_response();
            response
                .headers_mut()
                .append(header::SET_COOKIE, clear(REGISTER_SESSION_COOKIE));
            return Ok(response);
        };
        client
            .complete_registration_with_token(
                &token,
                request.email.as_deref(),
                request.username.as_deref().map(str::trim),
                &request.password,
            )
            .await
    } else {
        let handle = legacy_handle.ok_or(ApiError::ChallengeClosed)?;
        let email = request.email.ok_or(ApiError::Validation {
            field: "email",
            message: "email must be a mailbox address".into(),
        })?;
        let raw_code = request.code.ok_or(ApiError::Validation {
            field: "code",
            message: "code must contain six digits".into(),
        })?;
        let code: String = raw_code.chars().filter(|c| !c.is_whitespace()).collect();
        if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ApiError::Validation {
                field: "code",
                message: "code must contain six digits".into(),
            });
        }
        client
            .register_password(
                &email,
                &handle,
                &code,
                request.username.as_deref().map(str::trim),
                &request.password,
            )
            .await
    };

    let session = match outcome {
        Ok(PasswordRegisterOutcome::Authenticated(session)) => session,
        Ok(PasswordRegisterOutcome::UsernameTaken) => return Err(ApiError::UsernameTaken),
        Ok(PasswordRegisterOutcome::RegistrationSessionExpired) => {
            let mut response = ApiError::RegistrationSessionExpired.into_response();
            response
                .headers_mut()
                .append(header::SET_COOKIE, clear(REGISTER_SESSION_COOKIE));
            return Ok(response);
        }
        Ok(PasswordRegisterOutcome::EmailAlreadyRegistered) => {
            let mut response = ApiError::EmailAlreadyRegistered.into_response();
            response
                .headers_mut()
                .append(header::SET_COOKIE, clear(REGISTER_SESSION_COOKIE));
            return Ok(response);
        }
        Err(PasswordRegisterError::InvalidCode) => return Err(ApiError::CodeRejected),
        Err(PasswordRegisterError::ChallengeClosed) => return Err(ApiError::ChallengeClosed),
        Err(PasswordRegisterError::InvalidEmail) => {
            return Err(ApiError::Validation {
                field: "email",
                message: "email must be a mailbox address".into(),
            });
        }
        Err(PasswordRegisterError::InvalidUsername) => {
            return Err(ApiError::Validation {
                field: "username",
                message:
                    "username must be 3-30 characters of lowercase letters, digits, '_' or '.'"
                        .into(),
            });
        }
        Err(PasswordRegisterError::InvalidPassword) => {
            return Err(ApiError::Validation {
                field: "password",
                message: "password must be 10-128 characters and not a common password".into(),
            });
        }
        Err(PasswordRegisterError::RateLimited) => {
            return Err(ApiError::RateLimited {
                retry_after_seconds: None,
            });
        }
        Err(PasswordRegisterError::Call(error)) => return Err(unavailable(error)),
    };
    let clear_google = match google::cancel_pending_google(&state, &headers).await {
        Ok(clear_google) => clear_google,
        Err(error) => {
            let _ = client
                .revoke_for(
                    &session.credential,
                    crate::identity::SessionPurpose::Product,
                )
                .await;
            return Err(error);
        }
    };
    let mut response = establish_session(&state, client, session, None, Exchange::Direct).await?;
    let headers = response.headers_mut();
    headers.append(header::SET_COOKIE, clear(REGISTER_SESSION_COOKIE));
    headers.append(header::SET_COOKIE, clear(REGISTER_COOKIE));
    if clear_google {
        google::clear_google_cookies(headers);
    }
    Ok(response)
}

/// A Bearer header may take precedence for reads, but cannot make registration ignore a valid
/// browser session it would replace. A valid session needs no principal to stop registration.
async fn require_registration_guest(
    client: &IdentityClient,
    parts: &Parts,
) -> Result<(), ApiError> {
    let mut cookies = cookie_values(&parts.headers, SESSION_COOKIE);
    let browser = cookies.next();
    if cookies.next().is_some() || parts.headers.get_all(header::AUTHORIZATION).iter().count() > 1 {
        return Err(ApiError::Validation {
            field: "session",
            message: "ambiguous session credential".into(),
        });
    }
    let presented = presented_credential(parts);
    let browser = browser.filter(|value| {
        Some(*value) != presented && !value.is_empty() && value.len() <= MAX_CREDENTIAL_BYTES
    });
    for credential in [presented, browser].into_iter().flatten() {
        match client.verify(credential).await {
            Ok(Verification::Authenticated { .. }) => return Err(ApiError::AlreadySignedIn),
            Ok(Verification::Rejected) => {}
            Err(error) => return Err(unavailable(error)),
        }
    }
    Ok(())
}

/// At most one identifier from a password proof, trimmed as typed. Both at once is refused before
/// Identity is called, so it never spends a sign-in attempt.
fn one_identifier(
    email: Option<String>,
    username: Option<String>,
) -> Result<Option<LoginIdentifier>, ApiError> {
    match (email, username) {
        (Some(_), Some(_)) => Err(ApiError::Validation {
            field: "email",
            message: "send either email or username, not both".into(),
        }),
        (Some(email), None) => Ok(Some(LoginIdentifier::Email(email.trim().into()))),
        (None, Some(username)) => Ok(Some(LoginIdentifier::Username(username.trim().into()))),
        (None, None) => Ok(None),
    }
}

fn identifier_required() -> ApiError {
    ApiError::Validation {
        field: "email",
        message: "email is required".into(),
    }
}

/// `POST /auth/login`: native sign-in with an email (or an old username) and a password.
async fn login(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let client = sign_in_client(&state)?;
    let (parts, body) = request.into_parts();
    admit(&state, &parts, &PASSWORD_LOGIN).await?;
    let previous = single_cookie(&parts.headers, SESSION_COOKIE).map(str::to_string);
    let headers = parts.headers.clone();
    let request: LoginRequest = wire_json(parts, body).await?;
    let identifier =
        one_identifier(request.email, request.username)?.ok_or_else(identifier_required)?;
    let session = match client.login_password(&identifier, &request.password).await {
        Ok(PasswordLoginOutcome::Pending(challenge)) => return factors::pending(challenge, false),
        Ok(PasswordLoginOutcome::Authenticated(session)) => session,
        Ok(PasswordLoginOutcome::InvalidCredentials) => return Err(ApiError::InvalidCredentials),
        Ok(PasswordLoginOutcome::AccountDisabled) => return Err(ApiError::AccountDisabled),
        Err(PasswordLoginError::InvalidIdentifier | PasswordLoginError::InvalidPassword) => {
            return Err(ApiError::InvalidCredentials);
        }
        Err(PasswordLoginError::RateLimited) => {
            return Err(ApiError::RateLimited {
                retry_after_seconds: None,
            });
        }
        Err(PasswordLoginError::Call(error)) => return Err(unavailable(error)),
    };
    let clear_google = match google::cancel_pending_google(&state, &headers).await {
        Ok(clear_google) => clear_google,
        Err(error) => {
            let _ = client
                .revoke_for(
                    &session.credential,
                    crate::identity::SessionPurpose::Product,
                )
                .await;
            return Err(error);
        }
    };
    let mut response =
        establish_session(&state, client, session, previous, Exchange::Direct).await?;
    if clear_google {
        google::clear_google_cookies(response.headers_mut());
    }
    Ok(response)
}

#[derive(Serialize)]
struct EmailStatus {
    principal_id: String,
    #[serde(flatten)]
    binding: VerifiedEmail,
}

/// Read only the presenting browser session’s private email.
async fn email_read_credential<'a>(
    state: &AppState,
    parts: &'a Parts,
) -> Result<(&'a str, PrincipalId), ApiError> {
    if parts.headers.contains_key(header::AUTHORIZATION) {
        return Err(ApiError::Unauthenticated);
    }
    let credential = presented_credential(parts).ok_or(ApiError::Unauthenticated)?;
    match resolve(state, parts).await {
        Resolution::Principal(id) => Ok((credential, id)),
        Resolution::Unbound(_) => Err(ApiError::Forbidden),
        Resolution::Suspended(_) => Err(ApiError::PrincipalSuspended),
        Resolution::Anonymous => Err(ApiError::Unauthenticated),
        Resolution::Unavailable => Err(ApiError::DependencyUnavailable),
    }
}

async fn verified_email(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Wired<EmailStatus>, ApiError> {
    let client = sign_in_client(&state)?;
    let (parts, _) = request.into_parts();
    let (credential, principal_id) = email_read_credential(&state, &parts).await?;
    let binding = client
        .verified_email(credential)
        .await
        .map_err(|err| match err {
            VerifiedEmailError::CredentialRejected => ApiError::Unauthenticated,
            VerifiedEmailError::AccountDisabled => ApiError::AccountDisabled,
            VerifiedEmailError::Call(error) => unavailable(error),
        })?;
    Ok(Wired(EmailStatus {
        principal_id: principal_id.to_string(),
        binding,
    }))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Exchange {
    Direct,
    Email,
    SecondFactor,
}

async fn establish_session(
    state: &AppState,
    client: &IdentityClient,
    session: IssuedSession,
    previous: Option<String>,
    exchange: Exchange,
) -> Result<Response, ApiError> {
    let clear_challenge = exchange == Exchange::Email;
    let revoke = || async {
        if client.revoke(&session.credential).await.is_err() {
            // The credential never left the server; it cannot be presented by anyone.
            tracing::warn!("could not revoke an undelivered session; it expires on its own");
        }
    };
    let Some(subject) = SubjectKey::new(&session.authority, &session.subject) else {
        revoke().await;
        return Err(ApiError::DependencyUnavailable);
    };
    let lookup = state.directory.lookup(&subject).await;
    let (kind, principal) = match bind(subject, lookup) {
        Resolution::Principal(id) => (SessionStateKind::Active, Some(id.to_string())),
        Resolution::Unbound(_) => (SessionStateKind::NeedsPrincipal, None),
        Resolution::Suspended(_) => {
            revoke().await;
            let resp = ApiError::PrincipalSuspended.into_response();
            return Ok(if clear_challenge {
                with_cleared(resp)
            } else {
                resp
            });
        }
        Resolution::Anonymous | Resolution::Unavailable => {
            revoke().await;
            return Err(ApiError::DependencyUnavailable);
        }
    };
    let Some(set) = cookie(
        SESSION_COOKIE,
        &session.credential,
        "Lax",
        seconds_until(session.expires_at),
    ) else {
        revoke().await;
        return Err(ApiError::DependencyUnavailable);
    };
    let mut response = Wired(SessionState {
        state: kind,
        principal_id: principal,
        account: None,
        registration_required: None,
        google_available: None,
    })
    .into_response();
    let headers = response.headers_mut();
    headers.append(header::SET_COOKIE, set);
    if clear_challenge {
        headers.append(header::SET_COOKIE, clear(CHALLENGE_COOKIE));
    }
    if let Some(previous) = previous.filter(|previous| *previous != session.credential) {
        let push_session = deny_push_session(state, client, &previous).await;
        if client.revoke(&previous).await.is_err() {
            if push_session || exchange == Exchange::SecondFactor {
                revoke().await;
                return Err(ApiError::DependencyUnavailable);
            }
            tracing::warn!("could not revoke the session replaced by a new sign-in");
        }
    }
    Ok(response)
}

fn closed() -> Response {
    with_cleared(ApiError::ChallengeClosed.into_response())
}

fn with_cleared(mut response: Response) -> Response {
    response
        .headers_mut()
        .append(header::SET_COOKIE, clear(CHALLENGE_COOKIE));
    response
}

async fn resolve(state: &AppState, parts: &Parts) -> Resolution {
    let peer = parts
        .extensions
        .get::<ConnectInfo<std::net::SocketAddr>>()
        .map(|info| info.0);
    state.identity.resolve(parts, peer).await
}

/// `GET /auth/session`: what the server decides about the presented credential, right now.
async fn session_state(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Wired<SessionState>, ApiError> {
    let (parts, _) = request.into_parts();
    let (kind, principal, account, google_available) = match resolve(&state, &parts).await {
        // A partial outage after the standing was decided leaves the account out; the client
        // then reads `/auth/session/account`, which answers for itself.
        Resolution::Principal(id) => (
            SessionStateKind::Active,
            Some(id),
            account(&state, &parts, id).await.ok(),
            None,
        ),
        Resolution::Anonymous => (
            SessionStateKind::Anonymous,
            None,
            None,
            google::guest_available(&state).await,
        ),
        Resolution::Unbound(_) => (SessionStateKind::NeedsPrincipal, None, None, None),
        Resolution::Suspended(id) => (SessionStateKind::Suspended, Some(id), None, None),
        Resolution::Unavailable => return Err(ApiError::DependencyUnavailable),
    };
    Ok(Wired(SessionState {
        state: kind,
        principal_id: principal.map(|id| id.to_string()),
        account,
        registration_required: None,
        google_available,
    }))
}

async fn current_account(
    State(state): State<AppState>,
    Actor(actor): Actor,
    request: axum::extract::Request,
) -> Result<Wired<CurrentAccount>, ApiError> {
    let principal = actor.ok_or(ApiError::Unauthenticated)?;
    let (parts, _) = request.into_parts();
    Ok(Wired(account(&state, &parts, principal).await?))
}

/// The account of the principal this request acts as, with the notification scope of the
/// credential it presents.
async fn account(
    state: &AppState,
    parts: &Parts,
    principal: PrincipalId,
) -> Result<CurrentAccount, ApiError> {
    let identity = state
        .vink
        .store()
        .account_identity(principal)
        .await
        .map_err(|_| ApiError::DependencyUnavailable)?;
    // A bot has no inbox and no browser: neither the scope nor Web Push applies to it.
    let (kind, automation) = match (
        parts.extensions.get::<super::automation::AutomationActor>(),
        identity.bot_submissions,
    ) {
        (None, None) => (PrincipalKind::Member, None),
        (Some(actor), Some(counts)) => (
            PrincipalKind::Bot,
            Some(AutomationContext {
                token_expires_at: actor.expires_at,
                new_works_remaining_today: counts.new_works_remaining_today,
                pending_reviews: counts.pending_reviews,
                max_pending_reviews: counts.max_pending_reviews,
            }),
        ),
        // A token and its bound principal must agree. Never fall back to member data.
        _ => return Err(ApiError::DependencyUnavailable),
    };
    let member = kind == PrincipalKind::Member;
    let notification_scope = presented_credential(parts)
        .filter(|_| member)
        .map(|credential| {
            super::notifications::browser_scope(&super::PrivateSession::from_credential(
                principal, credential,
            ))
        });
    Ok(CurrentAccount {
        moderation: identity.moderation.filter(|_| member),
        account_kind: kind.as_str().into(),
        automation,
        principal_id: principal.to_string(),
        display_name: identity.display_name,
        avatar: identity.avatar,
        notification_scope,
        web_push_available: member && state.push_socket.is_some() && state.push_admits(principal),
    })
}

/// Returns whether replacing this session requires the stricter Web Push logout fence.
async fn deny_push_session(state: &AppState, client: &IdentityClient, credential: &str) -> bool {
    let (Some(socket), Some(environment)) = (&state.push_socket, &state.push_environment) else {
        return false;
    };
    let verification = match client.verify(credential).await {
        Ok(verification) => verification,
        Err(_) => return true,
    };
    let Verification::Authenticated {
        authority,
        subject,
        session_id: Some(id),
        expires_at: Some(expiry),
        ..
    } = verification
    else {
        return false;
    };
    if state.push_canary.is_some() {
        let Some(key) = SubjectKey::new(&authority, &subject) else {
            return true;
        };
        let Ok(owner) = state.directory.lookup(&key).await else {
            return true;
        };
        if owner.is_none_or(|owner| !state.push_admits(owner.principal)) {
            return false;
        }
    }
    if socket
        .deny_push_session(environment, id, expiry)
        .await
        .is_err()
    {
        tracing::warn!("Web Push retirement unavailable; send authority will use Identity");
    }
    true
}

/// `DELETE /auth/session`: logout. Succeeds only when Identity revoked the session (or there was
/// nothing to revoke); during an outage the cookie stays so the person can retry, and the session
/// cannot authorize anything meanwhile because it cannot be verified.
async fn sign_out(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let (parts, _) = request.into_parts();
    // Cancel any pending Google sign-in first (even without a session cookie). Unconfirmed
    // cancellation keeps all cookies so the user can retry instead of hearing "signed out".
    let clear_google = google::cancel_pending_google(&state, &parts.headers).await?;
    let clear_pending = factors::cancel_for_logout(&state, &parts.headers).await?;
    if let (Some(credential), Some(client)) = (presented_credential(&parts), state.sign_in.as_ref())
    {
        deny_push_session(&state, client, credential).await;
        match client.revoke(credential).await {
            Ok(_) | Err(CallError::NoAuthority) => {}
            Err(error) => return Err(unavailable(error)),
        }
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    let headers = response.headers_mut();
    headers.append(header::SET_COOKIE, clear(SESSION_COOKIE));
    if let Some(name) = clear_pending {
        headers.append(header::SET_COOKIE, clear_with_same_site(name, "Strict"));
    }
    if clear_google {
        google::clear_google_cookies(headers);
    }
    Ok(response)
}

/// `POST /auth/principal`: gives an authenticated, unbound subject its Vink principal. Idempotent:
/// a bound subject gets its existing principal back (`200`, pen name unchanged).
async fn provision_principal(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let (parts, body) = request.into_parts();
    let subject = match resolve(&state, &parts).await {
        Resolution::Unbound(subject) => subject,
        Resolution::Principal(id) => {
            return Ok(Wired(ProvisionedPrincipal {
                principal_id: id.to_string(),
                created: false,
            })
            .into_response());
        }
        Resolution::Suspended(_) => return Err(ApiError::PrincipalSuspended),
        Resolution::Anonymous => return Err(ApiError::Unauthenticated),
        Resolution::Unavailable => return Err(ApiError::DependencyUnavailable),
    };
    // Authentication is decided before the body is inspected.
    let pen_name = wire_json::<ProvisionPrincipalRequest>(parts, body)
        .await?
        .pen_name;
    let provisioned = state
        .vink
        .provision_principal(&subject, &pen_name)
        .await
        .map_err(|error| match error {
            AccountError::InvalidPenName => ApiError::Validation {
                field: "pen_name",
                message: error.to_string(),
            },
            AccountError::Unavailable => ApiError::DependencyUnavailable,
        })?;
    if provisioned.bound.standing == Standing::Suspended {
        return Err(ApiError::PrincipalSuspended);
    }
    let status = if provisioned.created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    if provisioned.created {
        tracing::info!(principal = %provisioned.bound.principal, "principal provisioned");
    }
    Ok((
        status,
        Wired(ProvisionedPrincipal {
            principal_id: provisioned.bound.principal.to_string(),
            created: provisioned.created,
        }),
    )
        .into_response())
}

// ---------------------------------------------------------------------------------------------
// Protobuf mappings (Epic #884 PR 03). The JSON shape stays each type's serde form.

impl FromProto for StartSignInRequest {
    type Proto = auth_pb::EmailChallengeRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            email: required(pb.email, "email")?,
        })
    }
}

impl FromProto for CompleteSignInRequest {
    type Proto = auth_pb::CompleteSignInRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            code: required(pb.code, "code")?,
        })
    }
}

impl FromProto for VerifyRegistrationCodeRequest {
    type Proto = auth_pb::VerifyRegistrationCodeRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            code: required(pb.code, "code")?,
        })
    }
}

impl ToProto for RegistrationVerified {
    type Proto = auth_pb::RegistrationVerified;
    fn to_proto(&self) -> Self::Proto {
        auth_pb::RegistrationVerified {
            expires_at_rfc3339: rfc3339(self.expires_at),
            masked_email: self.masked_email.clone(),
        }
    }
}

impl FromProto for RegisterRequest {
    type Proto = auth_pb::RegisterRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            email: pb.email,
            code: pb.code,
            username: pb.username,
            password: required(pb.password, "password")?,
        })
    }
}

impl FromProto for LoginRequest {
    type Proto = auth_pb::LoginRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            email: pb.email,
            username: pb.username,
            password: required(pb.password, "password")?,
        })
    }
}

impl FromProto for ProvisionPrincipalRequest {
    type Proto = auth_pb::ProvisionPrincipalRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            pen_name: required(pb.pen_name, "pen_name")?,
        })
    }
}

impl ToProto for ChallengeSent {
    type Proto = auth_pb::ChallengeSent;
    fn to_proto(&self) -> Self::Proto {
        auth_pb::ChallengeSent {
            expires_at_rfc3339: rfc3339(self.expires_at),
        }
    }
}

impl From<SessionStateKind> for auth_pb::SessionStateKind {
    fn from(kind: SessionStateKind) -> Self {
        match kind {
            SessionStateKind::Anonymous => Self::Anonymous,
            SessionStateKind::NeedsPrincipal => Self::NeedsPrincipal,
            SessionStateKind::Suspended => Self::Suspended,
            SessionStateKind::Active => Self::Active,
        }
    }
}

impl ToProto for CurrentAccount {
    type Proto = auth_pb::CurrentAccount;
    fn to_proto(&self) -> Self::Proto {
        auth_pb::CurrentAccount {
            moderation: self.moderation.map(|m| auth_pb::ModeratorCapabilities {
                works: m.works,
                comments: m.comments,
            }),
            principal_id: self.principal_id.clone(),
            display_name: self.display_name.clone(),
            avatar: self.avatar.as_ref().map(Into::into),
            notification_scope: self.notification_scope.clone(),
            web_push_available: self.web_push_available,
            account_kind: self.account_kind.clone(),
            automation: self
                .automation
                .as_ref()
                .map(|context| auth_pb::AutomationContext {
                    token_expires_at_rfc3339: rfc3339(context.token_expires_at),
                    new_works_remaining_today: Some(context.new_works_remaining_today),
                    pending_reviews: Some(context.pending_reviews),
                    max_pending_reviews: Some(context.max_pending_reviews),
                }),
        }
    }
}

impl ToProto for SessionState {
    type Proto = auth_pb::SessionState;
    fn to_proto(&self) -> Self::Proto {
        auth_pb::SessionState {
            state: auth_pb::SessionStateKind::from(self.state) as i32,
            principal_id: self.principal_id.clone(),
            account: self.account.as_ref().map(ToProto::to_proto),
            registration_required: self.registration_required.as_ref().map(|req| {
                auth_pb::RegistrationRequired {
                    expires_at_rfc3339: rfc3339(req.expires_at),
                    masked_email: req.masked_email.clone(),
                }
            }),
            google_available: self.google_available,
        }
    }
}

impl ToProto for EmailStatus {
    type Proto = auth_pb::VerifiedEmail;
    fn to_proto(&self) -> Self::Proto {
        auth_pb::VerifiedEmail {
            principal_id: self.principal_id.clone(),
            session_id: self.binding.session_id.to_string(),
            verified_email: self.binding.verified_email.clone(),
        }
    }
}

impl ToProto for ProvisionedPrincipal {
    type Proto = auth_pb::ProvisionedPrincipal;
    fn to_proto(&self) -> Self::Proto {
        auth_pb::ProvisionedPrincipal {
            principal_id: self.principal_id.clone(),
            created: self.created,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;

    use super::*;

    fn fixture(name: &str) -> Value {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("contracts/http/v1/fixtures")
            .join(name);
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
    }

    #[test]
    fn auth_shapes_and_errors_match_their_fixtures() {
        use time::macros::datetime;
        let shapes = [
            (
                "auth.challenge.response.json",
                serde_json::to_value(ChallengeSent {
                    expires_at: datetime!(2026-11-07 10:10:00 UTC),
                })
                .unwrap(),
            ),
            (
                "auth.registration.verified.json",
                serde_json::to_value(RegistrationVerified {
                    expires_at: datetime!(2026-11-07 10:30:00 UTC),
                    masked_email: "t***@vi-du.vn".into(),
                })
                .unwrap(),
            ),
            (
                "auth.session.needs_principal.json",
                serde_json::to_value(SessionState {
                    state: SessionStateKind::NeedsPrincipal,
                    principal_id: None,
                    account: None,
                    registration_required: None,
                    google_available: None,
                })
                .unwrap(),
            ),
            (
                "auth.session.active.json",
                serde_json::to_value(SessionState {
                    state: SessionStateKind::Active,
                    principal_id: Some("018f3c2e-0000-7000-8000-00000000c001".into()),
                    account: None,
                    registration_required: None,
                    google_available: None,
                })
                .unwrap(),
            ),
            (
                "auth.session.active_account.json",
                serde_json::to_value(SessionState {
                    state: SessionStateKind::Active,
                    principal_id: Some("11111111-1111-4111-8111-111111111111".into()),
                    account: Some(CurrentAccount {
                        moderation: None,
                        avatar: None,
                        notification_scope: None,
                        web_push_available: false,
                        account_kind: "member".into(),
                        automation: None,
                        principal_id: "11111111-1111-4111-8111-111111111111".into(),
                        display_name: "An Nhiên".into(),
                    }),
                    registration_required: None,
                    google_available: None,
                })
                .unwrap(),
            ),
            (
                // Same principal, presented credential: Web fences private reads on the scope.
                "auth.session.active_account_notifications.json",
                serde_json::to_value(SessionState {
                    state: SessionStateKind::Active,
                    principal_id: Some("11111111-1111-4111-8111-111111111111".into()),
                    account: Some(CurrentAccount {
                        moderation: Some(ModeratorCapabilities {
                            works: true,
                            comments: true,
                        }),
                        avatar: None,
                        notification_scope: Some("Sk0yXVvhXl4tW0kQ2c8n1g".into()),
                        web_push_available: false,
                        account_kind: "member".into(),
                        automation: None,
                        principal_id: "11111111-1111-4111-8111-111111111111".into(),
                        display_name: "An Nhiên".into(),
                    }),
                    registration_required: None,
                    google_available: None,
                })
                .unwrap(),
            ),
            (
                "auth.session.account.json",
                serde_json::to_value(CurrentAccount {
                    moderation: None,
                    avatar: None,
                    notification_scope: None,
                    web_push_available: false,
                    account_kind: "member".into(),
                    automation: None,
                    principal_id: "11111111-1111-4111-8111-111111111111".into(),
                    display_name: "An Nhiên".into(),
                })
                .unwrap(),
            ),
            (
                "auth.principal.response.json",
                serde_json::to_value(ProvisionedPrincipal {
                    principal_id: "018f3c2e-0000-7000-8000-00000000c001".into(),
                    created: true,
                })
                .unwrap(),
            ),
        ];
        for (name, value) in shapes {
            assert_eq!(value, fixture(name), "{name}");
        }
        let _: StartSignInRequest =
            serde_json::from_value(fixture("auth.challenge.request.json")).unwrap();
        let _: CompleteSignInRequest =
            serde_json::from_value(fixture("auth.complete.request.json")).unwrap();
        let _: RegisterRequest =
            serde_json::from_value(fixture("auth.register.request.json")).unwrap();
        let _: LoginRequest = serde_json::from_value(fixture("auth.login.request.json")).unwrap();
        let _: ProvisionPrincipalRequest =
            serde_json::from_value(fixture("auth.principal.request.json")).unwrap();
        // A client cannot name its subject, principal or role.
        for (name, field) in [
            ("auth.complete.request.json", "subject"),
            ("auth.register.request.json", "role"),
            ("auth.login.request.json", "role"),
            ("auth.principal.request.json", "principal_id"),
            ("auth.principal.request.json", "role"),
        ] {
            let mut raw = fixture(name);
            raw[field] = Value::from("admin");
            let decoded = match name {
                "auth.complete.request.json" => {
                    serde_json::from_value::<CompleteSignInRequest>(raw).is_ok()
                }
                "auth.register.request.json" => {
                    serde_json::from_value::<RegisterRequest>(raw).is_ok()
                }
                "auth.login.request.json" => serde_json::from_value::<LoginRequest>(raw).is_ok(),
                _ => serde_json::from_value::<ProvisionPrincipalRequest>(raw).is_ok(),
            };
            assert!(!decoded, "{name} accepted {field}");
        }
        for (name, error, status) in [
            (
                "error.authority_not_configured.json",
                ApiError::AuthorityNotConfigured,
                501,
            ),
            (
                "error.rate_limited.json",
                ApiError::RateLimited {
                    retry_after_seconds: Some(60),
                },
                429,
            ),
            ("error.code_rejected.json", ApiError::CodeRejected, 422),
            (
                "error.invalid_credentials.json",
                ApiError::InvalidCredentials,
                401,
            ),
            ("error.username_taken.json", ApiError::UsernameTaken, 409),
            (
                "error.challenge_closed.json",
                ApiError::ChallengeClosed,
                409,
            ),
            (
                "error.registration_session_expired.json",
                ApiError::RegistrationSessionExpired,
                409,
            ),
            (
                "error.email_already_registered.json",
                ApiError::EmailAlreadyRegistered,
                409,
            ),
            (
                "error.google_already_linked.json",
                ApiError::GoogleAlreadyLinked,
                409,
            ),
            (
                "error.account_disabled.json",
                ApiError::AccountDisabled,
                403,
            ),
            (
                "error.principal_suspended.json",
                ApiError::PrincipalSuspended,
                403,
            ),
            (
                "error.already_signed_in.json",
                ApiError::AlreadySignedIn,
                409,
            ),
        ] {
            assert_eq!(error.status().as_u16(), status, "{name}");
            assert_eq!(
                serde_json::to_value(error.envelope()).unwrap(),
                fixture(name),
                "{name}"
            );
        }
    }

    #[test]
    fn cookies_are_host_prefixed_secure_and_http_only() {
        let set = cookie(SESSION_COOKIE, "vink_s1_x", "Lax", 60).unwrap();
        assert_eq!(
            set,
            "__Host-vink_session=vink_s1_x; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=60"
        );
        assert_eq!(
            clear(CHALLENGE_COOKIE),
            "__Host-vink_sign_in=; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=0"
        );
        // A value that could break the header is refused, not written.
        assert!(cookie(SESSION_COOKIE, "a\r\nSet-Cookie: x=y", "Lax", 1).is_none());
        let mut headers = axum::http::HeaderMap::new();
        headers.append(
            header::COOKIE,
            HeaderValue::from_static("a=1; __Host-vink_sign_in=h1"),
        );
        assert_eq!(single_cookie(&headers, CHALLENGE_COOKIE), Some("h1"));
        headers.append(
            header::COOKIE,
            HeaderValue::from_static("__Host-vink_sign_in=h2"),
        );
        assert_eq!(single_cookie(&headers, CHALLENGE_COOKIE), None);
    }

    #[test]
    fn old_account_readers_keep_the_six_fields_and_skip_bot_extensions() {
        use crate::http::proto::common_pb;
        use prost::Message;

        #[derive(Deserialize)]
        struct LegacyJson {
            moderation: Option<ModeratorCapabilities>,
            principal_id: String,
            display_name: String,
            avatar: Option<crate::application::profile::AvatarRef>,
            notification_scope: Option<String>,
            #[serde(default)]
            web_push_available: bool,
        }

        // The pre-#1287 reader knows only tags 1–6, even when every member field is set.
        #[derive(Clone, PartialEq, Message)]
        struct LegacyAccount {
            #[prost(message, optional, tag = "1")]
            moderation: Option<auth_pb::ModeratorCapabilities>,
            #[prost(string, tag = "2")]
            principal_id: String,
            #[prost(string, tag = "3")]
            display_name: String,
            #[prost(message, optional, tag = "4")]
            avatar: Option<common_pb::AvatarRef>,
            #[prost(string, optional, tag = "5")]
            notification_scope: Option<String>,
            #[prost(bool, tag = "6")]
            web_push_available: bool,
        }
        let member = CurrentAccount {
            moderation: Some(ModeratorCapabilities {
                works: true,
                comments: true,
            }),
            avatar: Some(crate::http::proto_fixtures::avatar()),
            notification_scope: Some("session-fence".into()),
            web_push_available: true,
            ..serde_json::from_value(fixture("auth.session.account.json")).unwrap()
        };
        let bot: CurrentAccount =
            serde_json::from_value(fixture("auth.session.account.bot.json")).unwrap();
        for value in [member, bot] {
            let json: LegacyJson =
                serde_json::from_value(serde_json::to_value(&value).unwrap()).unwrap();
            assert_eq!(json.moderation, value.moderation);
            assert_eq!(json.principal_id, value.principal_id);
            assert_eq!(json.display_name, value.display_name);
            assert_eq!(json.avatar, value.avatar);
            assert_eq!(json.notification_scope, value.notification_scope);
            assert_eq!(json.web_push_available, value.web_push_available);
            let bytes = value.to_proto().encode_to_vec();
            let old = LegacyAccount::decode(bytes.as_slice()).unwrap();
            assert_eq!(old.principal_id, value.principal_id);
            assert_eq!(old.display_name, value.display_name);
            assert_eq!(
                old.moderation.map(|m| (m.works, m.comments)),
                value.moderation.map(|m| (m.works, m.comments))
            );
            assert_eq!(old.avatar, value.avatar.as_ref().map(Into::into));
            assert_eq!(old.notification_scope, value.notification_scope);
            assert_eq!(old.web_push_available, value.web_push_available);
            let round_trip =
                auth_pb::CurrentAccount::decode(old.encode_to_vec().as_slice()).unwrap();
            assert!(round_trip.account_kind.is_empty() && round_trip.automation.is_none());
        }
        let bytes = include_bytes!("../../contracts/http/v1/fixtures/auth.session.account.bot.pb");
        let context = auth_pb::CurrentAccount::decode(bytes.as_slice())
            .unwrap()
            .automation
            .unwrap();
        assert_eq!(context.new_works_remaining_today, Some(0));
        assert_eq!(
            auth_pb::AutomationContext::decode(&[][..])
                .unwrap()
                .new_works_remaining_today,
            None
        );
    }

    /// Epic #884 PR 03: both codecs of every auth success carry the same value, and the Protobuf
    /// requests decode into the inputs the JSON fixtures yield.
    #[test]
    fn auth_protobuf_fixtures_share_their_json_values() {
        use crate::http::proto::auth_pb;
        use crate::http::proto_fixtures::{assert_pair, assert_pb, request};
        use time::macros::datetime;

        let active = "018f3c2e-0000-7000-8000-00000000c001";
        let principal = "11111111-1111-4111-8111-111111111111";
        let account = |moderation, scope: Option<&str>| CurrentAccount {
            moderation,
            avatar: None,
            notification_scope: scope.map(str::to_owned),
            web_push_available: false,
            account_kind: "member".into(),
            automation: None,
            principal_id: principal.into(),
            display_name: "An Nhiên".into(),
        };
        assert_pair(
            "auth.challenge.response.json",
            "auth.challenge.response.pb",
            &ChallengeSent {
                expires_at: datetime!(2026-11-07 10:10:00 UTC),
            },
        );
        assert_pair(
            "auth.session.needs_principal.json",
            "auth.session.needs_principal.pb",
            &SessionState {
                state: SessionStateKind::NeedsPrincipal,
                principal_id: None,
                account: None,
                registration_required: None,
                google_available: None,
            },
        );
        assert_pair(
            "auth.session.active.json",
            "auth.session.active.pb",
            &SessionState {
                state: SessionStateKind::Active,
                principal_id: Some(active.into()),
                account: None,
                registration_required: None,
                google_available: None,
            },
        );
        assert_pair(
            "auth.session.active_account.json",
            "auth.session.active_account.pb",
            &SessionState {
                state: SessionStateKind::Active,
                principal_id: Some(principal.into()),
                account: Some(account(None, None)),
                registration_required: None,
                google_available: None,
            },
        );
        assert_pair(
            "auth.session.active_account_notifications.json",
            "auth.session.active_account_notifications.pb",
            &SessionState {
                state: SessionStateKind::Active,
                principal_id: Some(principal.into()),
                account: Some(account(
                    Some(ModeratorCapabilities {
                        works: true,
                        comments: true,
                    }),
                    Some("Sk0yXVvhXl4tW0kQ2c8n1g"),
                )),
                registration_required: None,
                google_available: None,
            },
        );
        assert_pair(
            "auth.session.account.json",
            "auth.session.account.pb",
            &account(None, None),
        );
        assert_pair(
            "auth.session.account.bot.json",
            "auth.session.account.bot.pb",
            &CurrentAccount {
                account_kind: "bot".into(),
                automation: Some(AutomationContext {
                    token_expires_at: datetime!(2027-01-24 09:00 UTC),
                    new_works_remaining_today: 0,
                    pending_reviews: 1,
                    max_pending_reviews: 2,
                }),
                ..account(None, None)
            },
        );
        assert_pair(
            "auth.principal.response.json",
            "auth.principal.response.pb",
            &ProvisionedPrincipal {
                principal_id: active.into(),
                created: true,
            },
        );
        assert_pb(
            "auth.email.response.pb",
            &EmailStatus {
                principal_id: principal.into(),
                binding: VerifiedEmail {
                    session_id: Uuid::parse_str("018f3c2e-0000-7000-8000-00000000e001").unwrap(),
                    verified_email: "author@example.test".into(),
                },
            },
        );

        let start: StartSignInRequest = request(
            "auth.email_challenge.request.pb",
            auth_pb::EmailChallengeRequest {
                email: Some("tac.gia@vi-du.vn".into()),
            },
        );
        let json: StartSignInRequest =
            serde_json::from_value(fixture("auth.challenge.request.json")).unwrap();
        assert_eq!(start.email, json.email);
        let complete: CompleteSignInRequest = request(
            "auth.complete.request.pb",
            auth_pb::CompleteSignInRequest {
                code: Some(
                    serde_json::from_value::<CompleteSignInRequest>(fixture(
                        "auth.complete.request.json",
                    ))
                    .unwrap()
                    .code,
                ),
            },
        );
        assert_eq!(
            complete.code,
            fixture("auth.complete.request.json")["code"]
                .as_str()
                .unwrap()
        );
        for (name, username, email) in [
            ("auth.login.request", Some("trieu_nguyen"), None),
            (
                "auth.login.request.email",
                None,
                Some("trieu.nguyen@vi-du.vn"),
            ),
        ] {
            let login: LoginRequest = request(
                &format!("{name}.pb"),
                auth_pb::LoginRequest {
                    username: username.map(str::to_owned),
                    password: Some("correct-horse-battery-staple".into()),
                    email: email.map(str::to_owned),
                },
            );
            let json: LoginRequest =
                serde_json::from_value(fixture(&format!("{name}.json"))).unwrap();
            assert_eq!(
                (login.email, login.username, login.password),
                (json.email, json.username, json.password),
                "{name}"
            );
        }
        let register: RegisterRequest = request(
            "auth.register.request.pb",
            auth_pb::RegisterRequest {
                email: Some("author@example.test".into()),
                code: Some("123456".into()),
                username: Some("trieu_nguyen".into()),
                password: Some("correct-horse-battery-staple".into()),
            },
        );
        let json: RegisterRequest =
            serde_json::from_value(fixture("auth.register.request.json")).unwrap();
        assert_eq!(
            (
                register.email,
                register.code,
                register.username,
                register.password
            ),
            (json.email, json.code, json.username, json.password)
        );
        let password_only: RegisterRequest = request(
            "auth.register.request.password_only.pb",
            auth_pb::RegisterRequest {
                password: Some("correct-horse-battery-staple".into()),
                ..Default::default()
            },
        );
        let json: RegisterRequest =
            serde_json::from_value(fixture("auth.register.request.password_only.json")).unwrap();
        assert_eq!(password_only.password, json.password);
        for request in [password_only, json] {
            assert!(
                request.email.is_none() && request.code.is_none() && request.username.is_none()
            );
        }
        let principal_request: ProvisionPrincipalRequest = request(
            "auth.principal.request.pb",
            auth_pb::ProvisionPrincipalRequest {
                pen_name: Some("Nguyễn Thị Thơ".into()),
            },
        );
        let json: ProvisionPrincipalRequest =
            serde_json::from_value(fixture("auth.principal.request.json")).unwrap();
        assert_eq!(principal_request.pen_name, json.pen_name);

        // Proto3 defaults never stand in for a missing credential field.
        assert!(matches!(
            LoginRequest::from_proto(auth_pb::LoginRequest {
                username: Some("trieu_nguyen".into()),
                password: None,
                email: None,
            }),
            Err(ApiError::Validation {
                field: "password",
                ..
            })
        ));
    }

    /// #1357 AC-02: the four combinations of the two identifier fields.
    #[test]
    fn a_password_proof_names_exactly_one_identifier() {
        let value = |raw: &str| Some(raw.to_owned());
        assert_eq!(
            one_identifier(value(" a@vi-du.vn "), None).unwrap(),
            Some(LoginIdentifier::Email("a@vi-du.vn".into()))
        );
        assert_eq!(
            one_identifier(None, value(" tac_gia ")).unwrap(),
            Some(LoginIdentifier::Username("tac_gia".into()))
        );
        assert_eq!(one_identifier(None, None).unwrap(), None);
        for (email, username) in [("a@vi-du.vn", "tac_gia"), ("", "")] {
            assert!(matches!(
                one_identifier(value(email), value(username)),
                Err(ApiError::Validation { field: "email", .. })
            ));
        }
    }

    /// #1357 AC-07: a request that reaches a log line shows nothing a person typed.
    #[test]
    fn credential_requests_never_print_their_fields() {
        let login: LoginRequest = serde_json::from_value(serde_json::json!({
            "email": "dau-vet@vi-du.vn", "username": "dau-vet-ten", "password": "dau-vet-mat-khau"
        }))
        .unwrap();
        let register: RegisterRequest = serde_json::from_value(serde_json::json!({
            "email": "dau-vet@vi-du.vn", "code": "123456",
            "username": "dau-vet-ten", "password": "dau-vet-mat-khau"
        }))
        .unwrap();
        let proof = crate::identity::client::AccountDeletionProof::Password {
            operation_id: Uuid::nil(),
            expected: None,
            identifier: Some(LoginIdentifier::Email("dau-vet@vi-du.vn".into())),
            password: "dau-vet-mat-khau".into(),
        };
        for printed in [
            format!("{login:?}"),
            format!("{register:?}"),
            format!("{proof:?}"),
            format!("{:?}", LoginIdentifier::Username("dau-vet-ten".into())),
        ] {
            assert!(printed.contains("<redacted>"), "{printed}");
            assert!(!printed.contains("dau-vet"), "{printed}");
        }
    }

    #[test]
    fn email_masking_hides_local_part_while_preserving_domain() {
        assert_eq!(mask_email("minhan@example.com"), "m***@example.com");
        assert_eq!(mask_email("a@example.com"), "***@example.com");
        assert_eq!(mask_email("ánh@ví-dụ.vn"), "á***@ví-dụ.vn");
    }

    #[test]
    fn stage3_register_request_of_an_older_web_still_carries_a_username() {
        let json: RegisterRequest = serde_json::from_value(serde_json::json!({
            "username": "minhan_92",
            "password": "một-mật-khẩu-đủ-dài-15",
        }))
        .unwrap();
        assert_eq!(json.email, None);
        assert_eq!(json.code, None);
        assert_eq!(json.username.as_deref(), Some("minhan_92"));
        let pb = RegisterRequest::from_proto(auth_pb::RegisterRequest {
            email: None,
            code: None,
            username: Some("minhan_92".into()),
            password: Some("một-mật-khẩu-đủ-dài-15".into()),
        })
        .unwrap();
        assert_eq!(pb.email, None);
        assert_eq!(pb.code, None);
        assert_eq!(pb.username.as_deref(), Some("minhan_92"));
    }
}
