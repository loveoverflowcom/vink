//! The Staff entrance (#744): platform administration's own sign-in, session and logout, served
//! only when `VINK_STAFF_ORIGIN` is configured, and the [`StaffAdmin`] gate for its routes.
//!
//! One account may hold a Product session and a Staff session at once; they are independent.
//! Identity issues and verifies the purpose (`staff`) and answers for authentication only. Every
//! Staff request then re-reads, in the App, the subject's binding and standing and the admin seat
//! *now* (`moderation_admin_seats`, suspensions, deletions). A moderation grant alone is not a seat.
//! Nothing is cached and nothing the browser sends (host, path, scope, role) grants anything.
//!
//! Credential carrier: only the `__Host-vink_staff_session` cookie (Secure, HttpOnly, Path=/,
//! no Domain, `SameSite=Strict`) on the Staff host. A Bearer header, Cookie plus Bearer, or two
//! Staff cookies are refused as a whole, never resolved by trying another method. Every request
//! that carries `Origin` must carry the Staff origin, and unsafe methods must carry it.
//!
//! Sign-in (#747 Q14) needs two factors of an existing account: the password
//! (`POST /staff/auth/login`), then TOTP or a recovery code for enrolled accounts, email otherwise
//! (`POST /staff/auth/sign-in/complete`). It never registers or provisions an account or
//! principal, and no Product session is ever exchanged for a Staff one. Identity issues Staff
//! sessions for eight hours. New Staff sessions also need `VINK_STAFF_SIGN_IN` (production
//! default `disabled` until the Q14 gates are verified); logout and verification never depend on it.
//!
//! Sensitive operations ([`SensitiveOperation`]) additionally need a recent sign-in
//! ([`REAUTHENTICATION_WINDOW`]); signing in again issues a fresh Staff session.

use std::sync::Arc;

use axum::extract::{FromRequestParts, Request};
use axum::http::Method;
use axum::middleware::{self, Next};

use super::*;
use crate::domain::moderation::authority::AdminSeat;
use crate::http::proto::{rfc3339, vink::staff::auth::v1 as pb};
use crate::http::wire::{FromProto, ToProto, Wired, negotiate_staff, required};
use crate::identity::client::StaffFirstFactor;
use crate::identity::{
    STAFF_SESSION_COOKIE, SessionPurpose, StaffCredential, StaffPresented, StaffSessionFacts,
    presented_staff_credential,
};
use crate::persistence::moderation as moderation_store;
use crate::persistence::moderation_directory;

/// Holds the email-code challenge handle on the Staff host between the two steps.
pub const STAFF_CHALLENGE_COOKIE: &str = "__Host-vink_staff_sign_in";

// Staff sign-in has its own per-network windows, tighter than Product's, so neither surface can
// exhaust the other's budget.
const STAFF_COMPLETE: RateLimit = RateLimit {
    bucket: "staff.sign_in.complete",
    limit: 15,
    ..SIGN_IN_COMPLETE
};
const STAFF_LOGIN: RateLimit = RateLimit {
    bucket: "staff.password.login",
    limit: 10,
    ..PASSWORD_LOGIN
};

/// The configured Staff entrance. Its client is the same Identity process that verifies
/// Product sessions; only the purpose differs.
#[derive(Clone)]
pub struct StaffEntrance {
    origin: Arc<str>,
    client: IdentityClient,
    sign_in_enabled: bool,
}

impl StaffEntrance {
    pub fn new(origin: &str, client: IdentityClient, sign_in_enabled: bool) -> Self {
        Self {
            origin: Arc::from(origin),
            client,
            sign_in_enabled,
        }
    }

    pub(in crate::http) fn client(&self) -> &IdentityClient {
        &self.client
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub(in crate::http) fn sign_in_enabled(&self) -> bool {
        self.sign_in_enabled
    }
}

impl std::fmt::Debug for StaffEntrance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StaffEntrance")
            .field("origin", &self.origin)
            .field("sign_in_enabled", &self.sign_in_enabled)
            .finish_non_exhaustive()
    }
}

/// How recent a sign-in must be for a [`SensitiveOperation`] (#747 Q14, chosen by the owner on
/// 02/12/2026: five minutes after the last two-factor sign-in, whether first or repeated).
pub const REAUTHENTICATION_WINDOW: time::Duration = time::Duration::minutes(5);

/// Whether a session signed in at `authenticated_at` is inside the window at `now` (inclusive).
fn recently_authenticated(authenticated_at: OffsetDateTime, now: OffsetDateTime) -> bool {
    authenticated_at <= now && now <= authenticated_at + REAUTHENTICATION_WINDOW
}

/// Staff operations that need a recent sign-in (#747 Q14, owner decision 02/12/2026): changes to
/// moderation grants and groups, resuming automated moderation, concluding an appeal and
/// proactively correcting a decision. Pausing
/// automation (MOD-14 emergency stop), claim/release/takeover and ordinary review do not. Seat
/// changes require the same five-minute window. The last removal also consumes its dedicated proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SensitiveOperation {
    GrantChange,
    AdminSeatChange,
    GroupChange,
    AutomationResume,
    AppealConclusion,
    ProactiveCorrection,
}

impl SensitiveOperation {
    pub const fn label(self) -> &'static str {
        match self {
            Self::AdminSeatChange => "admin_seat_change",
            Self::GrantChange => "grant_change",
            Self::GroupChange => "group_change",
            Self::AutomationResume => "automation_resume",
            Self::AppealConclusion => "appeal_conclusion",
            Self::ProactiveCorrection => "proactive_correction",
        }
    }
}

pub(in super::super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/reauthentication", post(reauthenticate))
        .route("/auth/sign-in/complete", post(complete_sign_in))
        .route("/auth/session", get(session).delete(sign_out))
        .layer(DefaultBodyLimit::max(AUTH_BODY_LIMIT))
}

pub(in super::super) fn with_staff_policy(
    routes: Router<AppState>,
    state: &AppState,
) -> Router<AppState> {
    routes
        .fallback(|| async { ApiError::NotFound })
        .layer(middleware::from_fn_with_state(
            state.clone(),
            require_staff_origin,
        ))
        .route_layer(middleware::from_fn(negotiate_staff))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

/// Origin seam of the Staff entrance: a request that names an origin must name the Staff
/// origin (reads included), and an unsafe request must name it.
pub async fn require_staff_origin(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let mut origins = request.headers().get_all(header::ORIGIN).iter();
    let origin = origins.next();
    let unsafe_method = !matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    let allowed = origins.next().is_none()
        && match (state.staff.as_ref(), origin) {
            (None, _) => false,
            (Some(staff), Some(origin)) => origin == staff.origin(),
            (Some(_), None) => !unsafe_method,
        };
    if allowed {
        next.run(request).await
    } else {
        (
            [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
            ApiError::Forbidden,
        )
            .into_response()
    }
}

/// What the Staff entrance decided about a request, right now.
enum Admission {
    Anonymous,
    /// A valid Staff session whose account may not administer now.
    Ineligible,
    Admin(StaffAdmin),
}

/// Evidence that this request comes with an active Staff-purpose session of a principal who
/// holds a live admin seat now. It is the entrance check for platform-administration routes
/// (#745); it does not replace the per-command check each admin command repeats at its commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaffAdmin {
    pub principal: PrincipalId,
    pub seat: AdminSeat,
    /// When this Staff session's two factors were checked (Identity's issuance time).
    pub authenticated_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
}

impl StaffAdmin {
    /// The end of the reauthentication window of this session.
    pub fn recent_until(&self) -> OffsetDateTime {
        (self.authenticated_at + REAUTHENTICATION_WINDOW).min(self.expires_at)
    }

    /// Admits `operation` only within [`REAUTHENTICATION_WINDOW`] of the session's sign-in.
    /// Authority is still rechecked by the command at its commit.
    pub fn require_recent_authentication(
        &self,
        operation: SensitiveOperation,
        now: OffsetDateTime,
    ) -> Result<(), ApiError> {
        if now < self.expires_at && recently_authenticated(self.authenticated_at, now) {
            return Ok(());
        }
        tracing::info!(
            principal = %self.principal,
            operation = operation.label(),
            "staff operation refused: reauthentication required"
        );
        Err(ApiError::ReauthenticationRequired)
    }
}

impl FromRequestParts<AppState> for StaffAdmin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        // The business router admits once per request. Handlers reuse that same
        // proof, while the writer independently checks durable authority.
        if let Some(admin) = parts.extensions.get::<Self>() {
            return Ok(*admin);
        }
        match admission(state, parts).await? {
            Admission::Admin(admin) => {
                parts.extensions.insert(admin);
                Ok(admin)
            }
            Admission::Anonymous => Err(ApiError::Unauthenticated),
            Admission::Ineligible => Err(ApiError::StaffIneligible),
        }
    }
}

fn ambiguous() -> ApiError {
    ApiError::Validation {
        field: "session",
        message: "ambiguous session credential".into(),
    }
}

async fn admission(state: &AppState, parts: &Parts) -> Result<Admission, ApiError> {
    if state.staff.is_none() {
        return Ok(Admission::Anonymous);
    }
    let credential = match presented_staff_credential(parts) {
        StaffPresented::None => return Ok(Admission::Anonymous),
        StaffPresented::Ambiguous => return Err(ambiguous()),
        StaffPresented::Cookie(credential) => credential,
    };
    match state.identity.verify_staff(credential).await {
        StaffCredential::Subject(facts) => admit_subject(state, facts).await,
        StaffCredential::Rejected => Ok(Admission::Anonymous),
        StaffCredential::Unavailable => Err(ApiError::DependencyUnavailable),
    }
}

/// The App's decision for an authenticated Staff subject: bound, active, and seated now.
async fn admit_subject(state: &AppState, facts: StaffSessionFacts) -> Result<Admission, ApiError> {
    let StaffSessionFacts {
        subject,
        authenticated_at,
        expires_at,
    } = facts;
    let lookup = state.directory.lookup(&subject).await;
    let principal = match bind(subject, lookup) {
        Resolution::Principal(principal) => principal,
        Resolution::Unbound(_) | Resolution::Suspended(_) | Resolution::Anonymous => {
            return Ok(Admission::Ineligible);
        }
        Resolution::Unavailable => return Err(ApiError::DependencyUnavailable),
    };
    let mut conn = state
        .vink
        .store()
        .pool()
        .acquire()
        .await
        .map_err(|_| ApiError::DependencyUnavailable)?;
    match moderation_directory::admin_seat_now(&mut conn, principal, OffsetDateTime::now_utc())
        .await
    {
        Ok(Ok(seat)) => Ok(Admission::Admin(StaffAdmin {
            principal,
            seat,
            authenticated_at,
            expires_at,
        })),
        Ok(Err(_)) => Ok(Admission::Ineligible),
        Err(_) => Err(ApiError::DependencyUnavailable),
    }
}

/// `GET /staff/auth/session`: the minimal Staff projection for an active admin. It is for
/// display only and authorizes nothing later.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct StaffSession {
    pub state: StaffSessionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staff: Option<StaffAccount>,
    /// `active` only: when the session signed in, until when a sensitive operation is admitted
    /// without signing in again, and its absolute expiry. Display only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<StaffSessionTimes>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct StaffSessionTimes {
    #[serde(with = "time::serde::rfc3339")]
    pub authenticated_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub recent_until: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StaffSessionKind {
    Anonymous,
    Ineligible,
    Active,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct StaffAccount {
    pub principal_id: String,
    pub display_name: String,
}

/// Login needs one name. A legacy name only constrains a last-seat proof.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StaffLogin {
    email: Option<String>,
    username: Option<String>,
    password: String,
}

impl FromProto for StaffLogin {
    type Proto = pb::LoginRequest;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            email: value.email,
            username: value.username,
            password: required(value.password, "password")?,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StaffReauthentication {
    password: String,
}

impl FromProto for StaffReauthentication {
    type Proto = pb::ReauthenticationRequest;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            password: required(value.password, "password")?,
        })
    }
}

#[derive(Deserialize)]
#[serde(transparent)]
struct StaffComplete(CompleteSignInRequest);

impl FromProto for StaffComplete {
    type Proto = pb::CompleteSignInRequest;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self(CompleteSignInRequest {
            code: required(value.code, "code")?,
        }))
    }
}

#[derive(Serialize)]
pub(in crate::http) struct StaffChallenge {
    #[serde(flatten)]
    challenge: ChallengeSent,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    methods: Vec<&'static str>,
}

impl StaffChallenge {
    fn new(expires_at: OffsetDateTime, enrolled: bool) -> Self {
        Self {
            challenge: ChallengeSent { expires_at },
            methods: if enrolled {
                crate::identity::client::factors::METHODS.to_vec()
            } else {
                vec![]
            },
        }
    }
}

impl ToProto for StaffChallenge {
    type Proto = crate::http::proto::vink::staff::factor::v1::ChallengeSent;

    fn to_proto(&self) -> Self::Proto {
        Self::Proto {
            expires_at: rfc3339(self.challenge.expires_at),
            methods: self.methods.iter().map(|m| m.to_string()).collect(),
        }
    }
}

impl ToProto for StaffSession {
    type Proto = pb::SessionResponse;

    fn to_proto(&self) -> Self::Proto {
        use pb::session_response::State;
        let state = match self.state {
            StaffSessionKind::Anonymous => State::Anonymous(pb::AnonymousSession {}),
            StaffSessionKind::Ineligible => State::Ineligible(pb::IneligibleSession {}),
            StaffSessionKind::Active => State::Active(pb::ActiveSession {
                staff: self.staff.as_ref().map(|staff| pb::StaffAccount {
                    principal_id: staff.principal_id.clone(),
                    display_name: staff.display_name.clone(),
                }),
                session: self.session.as_ref().map(|session| pb::SessionTimes {
                    authenticated_at: rfc3339(session.authenticated_at),
                    recent_until: rfc3339(session.recent_until),
                    expires_at: rfc3339(session.expires_at),
                }),
            }),
        };
        pb::SessionResponse { state: Some(state) }
    }
}

async fn projection(state: &AppState, admin: StaffAdmin) -> Result<StaffSession, ApiError> {
    let display_name = state
        .vink
        .principal_display_name(admin.principal)
        .await
        .map_err(|_| ApiError::DependencyUnavailable)?;
    Ok(StaffSession {
        state: StaffSessionKind::Active,
        staff: Some(StaffAccount {
            principal_id: admin.principal.to_string(),
            display_name,
        }),
        session: Some(StaffSessionTimes {
            authenticated_at: admin.authenticated_at,
            recent_until: admin.recent_until(),
            expires_at: admin.expires_at,
        }),
    })
}

async fn session(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Wired<StaffSession>, ApiError> {
    let (parts, _) = request.into_parts();
    Ok(Wired(match admission(&state, &parts).await? {
        Admission::Admin(admin) => projection(&state, admin).await?,
        Admission::Anonymous => StaffSession {
            state: StaffSessionKind::Anonymous,
            staff: None,
            session: None,
        },
        Admission::Ineligible => StaffSession {
            state: StaffSessionKind::Ineligible,
            staff: None,
            session: None,
        },
    }))
}

/// The Staff sign-in client, only while new Staff sessions may start.
fn staff_client(state: &AppState) -> Result<&IdentityClient, ApiError> {
    state
        .staff
        .as_ref()
        .filter(|staff| staff.sign_in_enabled)
        .map(|staff| &staff.client)
        .ok_or(ApiError::AuthorityNotConfigured)
}

/// The current Staff cookie may be replaced after a new sign-in. The caller still needs
/// separate proof, and an ambiguous carrier is refused before sign-in starts.
fn previous_credential(parts: &Parts) -> Result<Option<String>, ApiError> {
    match presented_staff_credential(parts) {
        StaffPresented::None => Ok(None),
        StaffPresented::Cookie(credential) => Ok(Some(credential.to_string())),
        StaffPresented::Ambiguous => Err(ambiguous()),
    }
}

fn staff_cookie(credential: &str, max_age: i64) -> Option<HeaderValue> {
    cookie(STAFF_SESSION_COOKIE, credential, "Strict", max_age)
}

fn clear_staff(name: &str) -> HeaderValue {
    cookie(name, "", "Strict", 0).expect("static cookie")
}

/// `POST /staff/auth/login`: the first factor (#747 Q14). A verified password makes Identity
/// choose TOTP/recovery or mail a code. The handle goes into the Staff host's
/// challenge cookie and the answer is `202` with its expiry. No session yet.
async fn login(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let client = staff_client(&state)?;
    let (parts, body) = request.into_parts();
    previous_credential(&parts)?;
    admit(&state, &parts, &STAFF_LOGIN).await?;
    let request: StaffLogin = wire_json(parts, body).await?;
    let identifier =
        one_identifier(request.email, request.username)?.ok_or_else(identifier_required)?;
    challenge_response(
        false,
        client
            .start_staff_sign_in(&identifier, &request.password)
            .await,
    )
}

// Authenticate the cookie and current seat independently of the request body. The RPC
// verifies the very same credential again under the lock that commits the mail intent.
async fn reauthenticate(
    State(state): State<AppState>,
    _admin: StaffAdmin,
    request: Request,
) -> Result<Response, ApiError> {
    let client = staff_client(&state)?;
    let (parts, body) = request.into_parts();
    let credential = previous_credential(&parts)?.ok_or(ApiError::Unauthenticated)?;
    admit(&state, &parts, &STAFF_LOGIN).await?;
    let request: StaffReauthentication = wire_json(parts, body).await?;
    challenge_response(
        true,
        client
            .start_staff_reauthentication(&credential, None, &request.password)
            .await,
    )
}

fn challenge_response(
    reauth: bool,
    result: Result<StaffFirstFactor, PasswordLoginError>,
) -> Result<Response, ApiError> {
    let (challenge, enrolled) = second_factor(result)?;
    // A replacement login may also carry a previous Staff session. Only reauth binds it.
    let handle = if enrolled {
        format!(
            "{}{}",
            if reauth { "reauth." } else { "factor." },
            challenge.handle
        )
    } else {
        challenge.handle
    };
    let set = cookie(
        STAFF_CHALLENGE_COOKIE,
        &handle,
        "Strict",
        seconds_until(challenge.expires_at),
    )
    .ok_or(ApiError::DependencyUnavailable)?;
    Ok((
        StatusCode::ACCEPTED,
        [(header::SET_COOKIE, set)],
        Wired(StaffChallenge::new(challenge.expires_at, enrolled)),
    )
        .into_response())
}

fn second_factor(
    result: Result<StaffFirstFactor, PasswordLoginError>,
) -> Result<(crate::identity::client::IssuedChallenge, bool), ApiError> {
    match result {
        Ok(StaffFirstFactor::CredentialRejected) => Err(ApiError::Unauthenticated),
        Ok(StaffFirstFactor::SecondFactor(challenge)) => Ok((challenge, false)),
        Ok(StaffFirstFactor::Pending(challenge)) => Ok((challenge, true)),
        Ok(StaffFirstFactor::InvalidCredentials) => Err(ApiError::InvalidCredentials),
        Ok(StaffFirstFactor::AccountDisabled) => Err(ApiError::AccountDisabled),
        Err(PasswordLoginError::InvalidIdentifier | PasswordLoginError::InvalidPassword) => {
            Err(ApiError::InvalidCredentials)
        }
        Err(PasswordLoginError::RateLimited) => Err(ApiError::RateLimited {
            retry_after_seconds: None,
        }),
        Err(PasswordLoginError::Call(error)) => Err(unavailable(error)),
    }
}

pub(in crate::http) async fn start_last_seat(
    State(state): State<AppState>,
    admin: StaffAdmin,
    axum::extract::Path(raw): axum::extract::Path<String>,
    request: Request,
) -> Result<(StatusCode, Wired<StaffChallenge>), ApiError> {
    let target = PrincipalId::parse(&raw).ok_or(ApiError::NotFound)?;
    if target != admin.principal {
        return Err(ApiError::CaseConflict("not_last_seat"));
    }
    admin.require_recent_authentication(
        SensitiveOperation::AdminSeatChange,
        OffsetDateTime::now_utc(),
    )?;
    let (parts, body) = request.into_parts();
    let credential = previous_credential(&parts)?.ok_or(ApiError::Unauthenticated)?;
    let session = staff_digest(&parts)?;
    admit(&state, &parts, &STAFF_LOGIN).await?;
    let request: StaffLogin = wire_json(parts, body).await?;
    if !moderation_store::staff::is_only_seat(state.vink.store().pool(), admin.principal).await? {
        return Err(ApiError::CaseConflict("not_last_seat"));
    }
    let identifier = one_identifier(request.email, request.username)?;
    let (challenge, enrolled) = second_factor(
        staff_client(&state)?
            .start_staff_reauthentication(&credential, identifier.as_ref(), &request.password)
            .await,
    )?;
    let expires_at = challenge
        .expires_at
        .min(OffsetDateTime::now_utc() + REAUTHENTICATION_WINDOW);
    let handle = if enrolled {
        format!("reauth.{}", challenge.handle)
    } else {
        challenge.handle
    };
    moderation_store::staff::begin_last_seat_intent(
        state.vink.store().pool(),
        admin.principal,
        target,
        &session,
        &handle,
        expires_at,
    )
    .await?;
    Ok((
        StatusCode::ACCEPTED,
        Wired(StaffChallenge::new(expires_at, enrolled)),
    ))
}

pub(in crate::http) fn staff_digest(parts: &Parts) -> Result<[u8; 32], ApiError> {
    use sha2::{Digest, Sha256};
    let StaffPresented::Cookie(session) = presented_staff_credential(parts) else {
        return Err(ApiError::Unauthenticated);
    };
    Ok(Sha256::digest(session.as_bytes()).into())
}

/// Redeem the separate challenge without delivering a new general-purpose session.
pub(in crate::http) async fn last_seat_proof(
    state: &AppState,
    admin: StaffAdmin,
    target: PrincipalId,
    session: &[u8],
    parts: &Parts,
    code: &str,
) -> Result<Uuid, ApiError> {
    admit(state, parts, &STAFF_COMPLETE).await?;
    let (intent, handle) = moderation_store::staff::pending_last_seat(
        state.vink.store().pool(),
        admin.principal,
        target,
        session,
    )
    .await?
    .ok_or(ApiError::ReauthenticationRequired)?;
    let client = staff_client(state)?;
    let issued = redeem(
        client,
        &handle,
        code,
        previous_credential(parts)?.as_deref(),
    )
    .await?;
    if !client
        .revoke_for(&issued.credential, SessionPurpose::Staff)
        .await
        .map_err(unavailable)?
    {
        return Err(ApiError::StaffIneligible);
    }
    let subject = SubjectKey::new(&issued.authority, &issued.subject)
        .ok_or(ApiError::DependencyUnavailable)?;
    let lookup = state.directory.lookup(&subject).await;
    match bind(subject, lookup) {
        Resolution::Principal(p) if p == admin.principal => Ok(intent),
        Resolution::Unavailable => Err(ApiError::DependencyUnavailable),
        _ => Err(ApiError::StaffIneligible),
    }
}

/// The private handle selects a single RPC. Never try email after a failed second factor.
async fn redeem(
    client: &IdentityClient,
    handle: &str,
    code: &str,
    previous: Option<&str>,
) -> Result<IssuedSession, ApiError> {
    use crate::identity::client::factors::{Answer, Request as FactorRequest};
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let digits = code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit());
    if let Some(challenge) = handle
        .strip_prefix("factor.")
        .or_else(|| handle.strip_prefix("reauth."))
    {
        let credential = if handle.starts_with("reauth.") {
            Some(previous.ok_or(ApiError::ChallengeClosed)?)
        } else {
            None
        };
        let method = if digits { "totp" } else { "recovery_code" }.to_owned();
        let factor = factors::normalize(factors::Proof { method, code })?;
        let request = FactorRequest {
            factor: Some(factor),
            challenge: Some(challenge),
            credential,
            ..Default::default()
        };
        return match client
            .factor("complete", SessionPurpose::Staff, request)
            .await
            .map_err(factors::refusal)?
        {
            Answer::Authenticated(session) => Ok(session),
            _ => Err(ApiError::DependencyUnavailable),
        };
    }
    if !digits {
        return Err(ApiError::Validation {
            field: "code",
            message: "code must be the six digits from the email".into(),
        });
    }
    match client
        .complete_staff_challenge(handle, &code, previous)
        .await
        .map_err(unavailable)?
    {
        SignIn::Authenticated(issued) => Ok(issued),
        SignIn::Refused(ChallengeRefusal::InvalidCode) => Err(ApiError::CodeRejected),
        SignIn::Refused(ChallengeRefusal::AccountDisabled) => Err(ApiError::AccountDisabled),
        SignIn::Refused(ChallengeRefusal::ChallengeClosed) | SignIn::RegistrationRequired(_) => {
            Err(ApiError::ChallengeClosed)
        }
        SignIn::Pending(_) => Err(ApiError::DependencyUnavailable),
    }
}

/// `POST /staff/auth/sign-in/complete`: the second factor, the code for the challenge of the
/// password step. Only then does Identity issue the Staff session (both factors confirmed).
async fn complete_sign_in(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let client = staff_client(&state)?;
    let (parts, body) = request.into_parts();
    let previous = previous_credential(&parts)?;
    admit(&state, &parts, &STAFF_COMPLETE).await?;
    let handle = single_cookie(&parts.headers, STAFF_CHALLENGE_COOKIE).map(str::to_string);
    let StaffComplete(request) = wire_json(parts, body).await?;
    let cleared = |error: ApiError| {
        let mut response = error.into_response();
        response
            .headers_mut()
            .append(header::SET_COOKIE, clear_staff(STAFF_CHALLENGE_COOKIE));
        response
    };
    let Some(handle) = handle else {
        return Ok(cleared(ApiError::ChallengeClosed));
    };
    let session = match redeem(client, &handle, &request.code, previous.as_deref()).await {
        Ok(session) => session,
        Err(e @ (ApiError::ChallengeClosed | ApiError::AccountDisabled)) => return Ok(cleared(e)),
        Err(e) => return Err(e),
    };
    establish(&state, client, session, previous).await
}

/// Delivers a fresh Staff session only to an account that may administer now; otherwise the
/// session is revoked before anything leaves the server. A replaced Staff session is revoked
/// after the replacement response is prepared.
async fn establish(
    state: &AppState,
    client: &IdentityClient,
    session: IssuedSession,
    previous: Option<String>,
) -> Result<Response, ApiError> {
    let revoke = || async {
        if client
            .revoke_for(&session.credential, SessionPurpose::Staff)
            .await
            .is_err()
        {
            tracing::warn!("could not revoke an undelivered staff session; it expires on its own");
        }
    };
    let Some(subject) = SubjectKey::new(&session.authority, &session.subject) else {
        revoke().await;
        return Err(ApiError::DependencyUnavailable);
    };
    let refused = |error: ApiError| {
        let mut response = error.into_response();
        response
            .headers_mut()
            .append(header::SET_COOKIE, clear_staff(STAFF_CHALLENGE_COOKIE));
        response
    };
    // Identity just issued it: its own issuance time and expiry, verified on the next request.
    let facts = StaffSessionFacts {
        subject,
        authenticated_at: OffsetDateTime::now_utc(),
        expires_at: session.expires_at,
    };
    let admin = match admit_subject(state, facts).await {
        Ok(Admission::Admin(admin)) => admin,
        Ok(Admission::Ineligible | Admission::Anonymous) => {
            revoke().await;
            tracing::info!("staff sign-in refused: not an active platform admin");
            return Ok(refused(ApiError::StaffIneligible));
        }
        Err(error) => {
            revoke().await;
            return Err(error);
        }
    };
    let projection = match projection(state, admin).await {
        Ok(projection) => projection,
        Err(error) => {
            revoke().await;
            return Err(error);
        }
    };
    let Some(set) = staff_cookie(&session.credential, seconds_until(session.expires_at)) else {
        revoke().await;
        return Err(ApiError::DependencyUnavailable);
    };
    tracing::info!(principal = %admin.principal, "staff session issued");
    let mut response = Wired(projection).into_response();
    let headers = response.headers_mut();
    headers.append(header::SET_COOKIE, set);
    headers.append(header::SET_COOKIE, clear_staff(STAFF_CHALLENGE_COOKIE));
    if let Some(previous) = previous.filter(|previous| *previous != session.credential)
        && client
            .revoke_for(&previous, SessionPurpose::Staff)
            .await
            .is_err()
    {
        tracing::warn!("could not revoke the staff session replaced by a new sign-in");
    }
    Ok(response)
}

/// `DELETE /staff/auth/session`: logs out the Staff session only. During an outage the cookie
/// stays so the person can retry; the session authorizes nothing it cannot verify meanwhile.
async fn sign_out(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let (parts, _) = request.into_parts();
    match presented_staff_credential(&parts) {
        StaffPresented::Ambiguous => return Err(ambiguous()),
        StaffPresented::None => {}
        StaffPresented::Cookie(credential) => {
            if let Some(staff) = state.staff.as_ref() {
                match staff
                    .client
                    .revoke_for(credential, SessionPurpose::Staff)
                    .await
                {
                    Ok(_) | Err(CallError::NoAuthority) => {}
                    Err(error) => return Err(unavailable(error)),
                }
            }
        }
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    response
        .headers_mut()
        .append(header::SET_COOKIE, clear_staff(STAFF_SESSION_COOKIE));
    Ok(response)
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
    fn factor_challenge_is_compatible_and_every_sensitive_action_expires() {
        use crate::domain::moderation::authority::{DirectoryFacts, ModerationDirectory};
        use crate::http::proto_fixtures::assert_pair;
        let now = time::macros::datetime!(2027-01-20 10:30 UTC);
        let challenge = StaffChallenge::new(now, true);
        assert_pair(
            "staff.factor.challenge.json",
            "staff.factor.challenge.pb",
            &challenge,
        );
        use prost::Message;
        let old =
            pb::ChallengeSent::decode(challenge.to_proto().encode_to_vec().as_slice()).unwrap();
        assert_eq!(old.expires_at, rfc3339(now));
        let old: ChallengeSent =
            serde_json::from_value(serde_json::to_value(challenge).unwrap()).unwrap();
        assert_eq!(old.expires_at, now);
        let principal = PrincipalId::from_uuid(Uuid::new_v4());
        let seat = ModerationDirectory::restore(DirectoryFacts {
            admins: vec![principal],
            suspended: vec![],
            grants: vec![],
            groups: vec![],
        })
        .unwrap()
        .require_admin(principal, now)
        .unwrap();
        let admin = StaffAdmin {
            principal,
            seat,
            authenticated_at: now,
            expires_at: now + time::Duration::hours(8),
        };
        use SensitiveOperation::*;
        for op in [
            GrantChange,
            AdminSeatChange,
            GroupChange,
            AutomationResume,
            AppealConclusion,
            ProactiveCorrection,
        ] {
            admin
                .require_recent_authentication(op, now + REAUTHENTICATION_WINDOW)
                .unwrap();
            assert!(matches!(
                admin.require_recent_authentication(
                    op,
                    now + REAUTHENTICATION_WINDOW + time::Duration::milliseconds(1)
                ),
                Err(ApiError::ReauthenticationRequired)
            ));
        }
    }

    #[test]
    fn staff_shapes_and_errors_match_their_fixtures() {
        for (name, value) in [
            (
                "staff.session.anonymous.json",
                StaffSession {
                    state: StaffSessionKind::Anonymous,
                    staff: None,
                    session: None,
                },
            ),
            (
                "staff.session.ineligible.json",
                StaffSession {
                    state: StaffSessionKind::Ineligible,
                    staff: None,
                    session: None,
                },
            ),
            (
                "staff.session.active.json",
                StaffSession {
                    state: StaffSessionKind::Active,
                    staff: Some(StaffAccount {
                        principal_id: "22222222-2222-4222-8222-222222222222".into(),
                        display_name: "Quản trị viên mẫu".into(),
                    }),
                    session: Some(StaffSessionTimes {
                        authenticated_at: time::macros::datetime!(2026-12-02 09:00:00 UTC),
                        recent_until: time::macros::datetime!(2026-12-02 09:05:00 UTC),
                        expires_at: time::macros::datetime!(2026-12-02 17:00:00 UTC),
                    }),
                },
            ),
        ] {
            assert_eq!(
                serde_json::to_value(&value).unwrap(),
                fixture(name),
                "{name}"
            );
            assert_eq!(
                serde_json::from_value::<StaffSession>(fixture(name)).unwrap(),
                value
            );
        }
        for (error, name) in [
            (ApiError::StaffIneligible, "error.staff_ineligible.json"),
            (
                ApiError::ReauthenticationRequired,
                "error.reauthentication_required.json",
            ),
        ] {
            assert_eq!(error.status(), StatusCode::FORBIDDEN);
            assert_eq!(
                serde_json::to_value(error.envelope()).unwrap(),
                fixture(name)
            );
        }
        // #747 Q14: the password step answers only the code's expiry (the handle is a cookie).
        assert_eq!(
            serde_json::to_value(ChallengeSent {
                expires_at: time::macros::datetime!(2026-12-02 09:10:00 UTC),
            })
            .unwrap(),
            fixture("staff.login.second_factor.json")
        );
        // The dedicated route never accepts an account selector.
        let _: StaffLogin = serde_json::from_value(fixture("auth.login.request.json")).unwrap();
        for (field, value) in [("purpose", "staff"), ("account_id", "other")] {
            let mut raw = fixture("auth.login.request.json");
            raw[field] = value.into();
            assert!(
                serde_json::from_value::<StaffLogin>(raw).is_err(),
                "{field}"
            );
        }
    }

    #[test]
    fn staff_auth_protobuf_matches_the_provider_contract() {
        use prost::Message;

        let bytes = |name: &str| {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("contracts/http/v1/fixtures")
                .join(name);
            std::fs::read(path).unwrap()
        };
        for state in ["active", "anonymous", "ineligible"] {
            let json = fixture(&format!("staff.session.{state}.json"));
            let session: StaffSession = serde_json::from_value(json).unwrap();
            assert_eq!(
                session.to_proto().encode_to_vec(),
                bytes(&format!("staff.auth.session.{state}.pb"))
            );
        }
        let login: StaffLogin =
            crate::http::wire::decode_proto(&bytes("staff.auth.login.request.pb")).unwrap();
        let expected: StaffLogin =
            serde_json::from_value(fixture("auth.login.request.json")).unwrap();
        assert_eq!(login.email, expected.email);
        assert_eq!(login.username, expected.username);
        let email: StaffLogin =
            crate::http::wire::decode_proto(&bytes("auth.login.request.email.pb")).unwrap();
        let named: StaffLogin =
            serde_json::from_value(fixture("auth.login.request.email.json")).unwrap();
        assert!(
            email.email == named.email
                && email.username.is_none()
                && email.password == named.password
        );
        let seat: StaffLogin =
            crate::http::wire::decode_proto(&bytes("staff.auth.last_seat.pb")).unwrap();
        assert!(
            seat.username.is_none()
                && seat.email.is_none()
                && seat.password == fixture("staff.auth.last_seat.json")["password"]
        );
        let proof: StaffReauthentication =
            crate::http::wire::decode_proto(&bytes("staff.auth.reauthentication.pb")).unwrap();
        // Unknown fields must not select a subject. Only the credential from the
        // Staff extractor can do so, even when an old/new peer adds a name.
        let mut extended = bytes("staff.auth.reauthentication.pb");
        for key in [0x12, 0x1a, 0x22] {
            extended.extend_from_slice(&[key, 5]);
            extended.extend_from_slice(b"other");
        }
        let decoded: StaffReauthentication = crate::http::wire::decode_proto(&extended).unwrap();
        assert!(decoded.password == proof.password);
        let mut raw = fixture("staff.auth.reauthentication.json");
        assert!(proof.password == raw["password"]);
        for field in ["email", "username", "account_id"] {
            raw[field] = "other".into();
            assert!(serde_json::from_value::<StaffReauthentication>(raw.clone()).is_err());
            raw.as_object_mut().unwrap().remove(field);
        }
        assert!(login.password == expected.password);
        let complete: StaffComplete =
            crate::http::wire::decode_proto(&bytes("staff.auth.complete.request.pb")).unwrap();
        let expected: CompleteSignInRequest =
            serde_json::from_value(fixture("auth.complete.request.json")).unwrap();
        assert_eq!(complete.0.code, expected.code);

        let challenge: ChallengeSent =
            serde_json::from_value(fixture("staff.login.second_factor.json")).unwrap();
        assert_eq!(
            StaffChallenge::new(challenge.expires_at, false)
                .to_proto()
                .encode_to_vec(),
            bytes("staff.auth.challenge.pb")
        );
        assert!(crate::http::wire::decode_proto::<StaffLogin>(&[]).is_err());
        assert!(crate::http::wire::decode_proto::<StaffComplete>(&[0x0a]).is_err());
    }

    /// #747 Q14: five minutes after the two-factor sign-in, sensitive operations need a new
    /// sign-in; the boundary instant itself is still inside the window.
    #[test]
    fn sensitive_operations_need_a_sign_in_within_five_minutes() {
        use time::macros::datetime;
        let signed_in = datetime!(2026-12-02 09:00:00 UTC);
        for (now, admitted) in [
            (datetime!(2026-12-02 08:59:59 UTC), false),
            (datetime!(2026-12-02 09:00:00 UTC), true),
            (datetime!(2026-12-02 09:05:00 UTC), true),
            (datetime!(2026-12-02 09:05:01 UTC), false),
            (datetime!(2026-12-02 16:59:59 UTC), false),
        ] {
            assert_eq!(recently_authenticated(signed_in, now), admitted, "{now}");
        }
        assert_eq!(
            ApiError::ReauthenticationRequired.envelope().error.code,
            "reauthentication_required"
        );
    }

    #[test]
    fn staff_cookies_are_strict_and_host_prefixed() {
        assert_eq!(
            staff_cookie("vink_t1_x", 60).unwrap(),
            "__Host-vink_staff_session=vink_t1_x; Path=/; Secure; HttpOnly; SameSite=Strict; \
             Max-Age=60"
        );
        assert_eq!(
            clear_staff(STAFF_CHALLENGE_COOKIE),
            "__Host-vink_staff_sign_in=; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=0"
        );
    }
}
