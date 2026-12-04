//! The App's client for the private Identity contract v1 (`vink.identity.v1`, owned by
//! `services/vink-identity/contracts/rpc/v1`). The App keeps its own representation of the wire
//! types here and never imports the Identity crate; `tests` decode the provider's fixtures.
//!
//! Transport: HTTP/1.1 on the Unix socket `VINK_IDENTITY_SOCKET`. Before sending anything the
//! client checks that the process serving the socket runs as `VINK_IDENTITY_SERVER_UID`, so a
//! socket planted by another user is never trusted. Every call has a deadline shorter than the
//! server's own and a response size limit.

use std::path::PathBuf;
use std::time::Duration;

use axum::body::Bytes;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::{BodyExt, Full, Limited};
use hyper_util::rt::TokioIo;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use tokio::net::UnixStream;
use uuid::Uuid;

mod deletion;
mod recovery;
pub use deletion::{AccountDeletion, DeletionError};
pub use recovery::RecoveryError;

/// Below the server's 2 s deadline, so the client gives up first.
pub const CALL_TIMEOUT: Duration = Duration::from_millis(1500);
/// Sign-in, logout and other committing operations: below the server's 5 s write deadline. Rare
/// and user-initiated, so a slow commit is waited for rather than reported as an outage.
pub const WRITE_TIMEOUT: Duration = Duration::from_millis(4500);
/// Longest credential the contract accepts, in bytes.
pub const MAX_CREDENTIAL_BYTES: usize = 4096;
// Byte limits of the Identity RPC fields, before policy validation.
const MAX_USERNAME_FIELD_BYTES: usize = 64;
const MAX_PASSWORD_FIELD_BYTES: usize = 4096;
const MAX_RESPONSE_BYTES: usize = 16 * 1024;

/// The surface a session is issued for and verified at (#744): the App's own copy of the
/// contract's `purpose`. `Product` requests keep the pre-#744 wire byte for byte (no field);
/// `Staff` requests name the purpose and require Identity to confirm it in the answer, so a
/// verifier that cannot distinguish purposes never yields a Staff subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionPurpose {
    Product,
    Staff,
}

impl SessionPurpose {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Product => "product",
            Self::Staff => "staff",
        }
    }

    /// Whether an answer's `purpose` confirms this purpose. A Product answer from an Identity
    /// written before purposes has none; a Staff answer must state `staff`.
    fn confirmed_by(self, echoed: Option<&str>) -> bool {
        match (self, echoed) {
            (Self::Product, None) => true,
            (purpose, Some(echoed)) => echoed == purpose.as_str(),
            (Self::Staff, None) => false,
        }
    }

    /// The request body: `purpose` only when it is not Product.
    fn body(self, mut value: serde_json::Value) -> serde_json::Value {
        if self == Self::Staff {
            value["purpose"] = serde_json::Value::from(self.as_str());
        }
        value
    }
}

/// What the Identity service decided about a presented credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verification {
    /// An authentication fact for `authority`/`subject`. It is not a session and grants nothing
    /// until the App maps the subject to a principal (not implemented).
    Authenticated {
        authority: String,
        subject: String,
        /// When the session was issued, i.e. when its sign-in proofs were checked. Staff
        /// verification requires it (#747 Q14 recent authentication); Product ignores it.
        authenticated_at: Option<OffsetDateTime>,
        /// The session's absolute expiry, when Identity states it.
        expires_at: Option<OffsetDateTime>,
    },
    Rejected,
}

/// Why no decision was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallError {
    /// Identity answered that no authority is configured: nobody can be authenticated.
    NoAuthority,
    /// Identity could not be asked or did not give a contract answer; nothing was decided.
    Unavailable(Failure),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Connect,
    ServerIdentity,
    Timeout,
    Transport,
    CallerRefused,
    DependencyUnavailable,
    UnexpectedStatus,
    MalformedResponse,
    /// The answer did not confirm the purpose asked for (#744): an Identity that cannot
    /// distinguish purposes, or a contract violation. Nothing is granted.
    PurposeUnconfirmed,
    /// A Staff sign-in answer did not confirm both factors (#747 Q14): an Identity that predates
    /// Staff MFA, or a contract violation. Any session it issued is revoked; nothing is granted.
    FactorsUnconfirmed,
}

impl Failure {
    pub fn label(self) -> &'static str {
        match self {
            Failure::Connect => "connect",
            Failure::ServerIdentity => "server_identity",
            Failure::Timeout => "timeout",
            Failure::Transport => "transport",
            Failure::CallerRefused => "caller_refused",
            Failure::DependencyUnavailable => "dependency_unavailable",
            Failure::UnexpectedStatus => "unexpected_status",
            Failure::MalformedResponse => "malformed_response",
            Failure::PurposeUnconfirmed => "purpose_unconfirmed",
            Failure::FactorsUnconfirmed => "factors_unconfirmed",
        }
    }
}

/// A sign-in challenge: the handle is a client-held secret (it goes into an HttpOnly cookie).
#[derive(Clone, PartialEq, Eq)]
pub struct IssuedChallenge {
    pub handle: String,
    pub expires_at: OffsetDateTime,
}

impl std::fmt::Debug for IssuedChallenge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssuedChallenge")
            .field("handle", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// Why a challenge was not issued.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartError {
    InvalidEmail,
    RateLimited,
    Call(CallError),
}

/// Current Identity mailbox binding, scoped to the presenting session. The session ID is
/// public context, not a credential. The address is private to the authenticated account.
#[derive(Serialize, Deserialize)]
pub struct VerifiedEmail {
    pub session_id: Uuid,
    pub verified_email: String,
}

/// Read only the public ID of the private wire handle. Identity owns secret decoding and
/// verification; App rejects a form from another tab before forwarding an OTP.
pub fn challenge_handle_id(handle: &str) -> Option<Uuid> {
    let (id, secret) = handle.strip_prefix("vink_c1.")?.split_once('.')?;
    if id.len() != 32
        || secret.len() != 43
        || !secret
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return None;
    }
    Uuid::try_parse(id).ok()
}

/// A new session for an authenticated subject. The credential is handed to the client once.
#[derive(Clone, PartialEq, Eq)]
pub struct IssuedSession {
    pub authority: String,
    pub subject: String,
    pub credential: String,
    pub expires_at: OffsetDateTime,
}

impl std::fmt::Debug for IssuedSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssuedSession")
            .field("authority", &self.authority)
            .field("subject", &self.subject)
            .field("credential", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// Identity's reason for not completing a challenge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChallengeRefusal {
    /// Wrong code; another attempt is allowed.
    InvalidCode,
    /// Expired, used, out of attempts or unknown: request a new code.
    ChallengeClosed,
    AccountDisabled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignIn {
    Authenticated(IssuedSession),
    Refused(ChallengeRefusal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordRegisterOutcome {
    Authenticated(IssuedSession),
    UsernameTaken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordRegisterError {
    InvalidCode,
    ChallengeClosed,
    InvalidEmail,
    InvalidUsername,
    InvalidPassword,
    RateLimited,
    Call(CallError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordLoginOutcome {
    Authenticated(IssuedSession),
    InvalidCredentials,
    AccountDisabled,
}

/// The first factor of a Staff sign-in (#747 Q14). `SecondFactor` carries the client-held
/// handle of the code Identity mailed to the account's verified address; no session exists yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaffFirstFactor {
    SecondFactor(IssuedChallenge),
    InvalidCredentials,
    AccountDisabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordLoginError {
    InvalidUsername,
    InvalidPassword,
    RateLimited,
    Call(CallError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifiedEmailError {
    CredentialRejected,
    AccountDisabled,
    Call(CallError),
}

/// Availability reported by `GET /identity/v1/capabilities`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Authority {
    Available,
    NotConfigured,
}

// --- The App's representation of the wire types (consumer side). ---

#[derive(Debug, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
enum WireVerification {
    Authenticated {
        subject: WireSubject,
        authenticated_at: String,
        #[serde(default)]
        session: Option<WireSessionFacts>,
    },
    Rejected,
}

/// The part of `session` this consumer reads: the purpose (#744) and the expiry (#747).
#[derive(Debug, Deserialize)]
struct WireSessionFacts {
    #[serde(default)]
    purpose: Option<String>,
    #[serde(default)]
    expires_at: Option<String>,
}

fn rfc3339(raw: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(raw, &time::format_description::well_known::Rfc3339).ok()
}

#[derive(Debug, Deserialize)]
struct WireSubject {
    authority: String,
    id: String,
}

#[derive(Deserialize)]
struct WireChallenge {
    challenge: String,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
enum WireSignIn {
    Authenticated {
        subject: WireSubject,
        session: WireIssuedSession,
        /// #747 Q14: `["password", "email_code"]` on a Staff sign-in; absent on Product.
        #[serde(default)]
        factors: Vec<String>,
    },
    Rejected {
        reason: String,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
enum WirePasswordRegister {
    Authenticated {
        subject: WireSubject,
        session: WireIssuedSession,
    },
    Rejected {
        reason: String,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
enum WirePasswordSignIn {
    Authenticated {
        subject: WireSubject,
        session: WireIssuedSession,
    },
    /// #747 Q14, Staff only: the first factor verified; the code went to the account's address.
    SecondFactorRequired {
        challenge: String,
        #[serde(with = "time::serde::rfc3339")]
        expires_at: OffsetDateTime,
    },
    Rejected {
        reason: String,
    },
}

#[derive(Deserialize)]
struct WireIssuedSession {
    credential: String,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
    #[serde(default)]
    purpose: Option<String>,
}

impl std::fmt::Debug for WireIssuedSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WireIssuedSession(<redacted>)")
    }
}

#[derive(Debug, Deserialize)]
struct WireRevoked {
    revoked: bool,
}

#[derive(Debug, Deserialize)]
struct WireCapabilities {
    contract: String,
    authority: WireAvailability,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WireAvailability {
    Available,
    NotConfigured,
}

#[derive(Debug, Deserialize)]
struct WireError {
    error: WireErrorBody,
}

#[derive(Debug, Deserialize)]
struct WireErrorBody {
    code: String,
}

#[derive(Debug, Clone)]
pub struct IdentityClient {
    socket: PathBuf,
    server_uid: u32,
    timeout: Duration,
    write_timeout: Duration,
}

impl IdentityClient {
    pub fn new(socket: PathBuf, server_uid: u32) -> Self {
        Self {
            write_timeout: WRITE_TIMEOUT,
            ..Self::with_timeout(socket, server_uid, CALL_TIMEOUT)
        }
    }

    /// One timeout for every call (tests use a short one).
    pub fn with_timeout(socket: PathBuf, server_uid: u32, timeout: Duration) -> Self {
        Self {
            socket,
            server_uid,
            timeout,
            write_timeout: timeout,
        }
    }

    /// `POST /identity/v1/verify-credential` for a Product session. The credential is sent once
    /// and never logged.
    pub async fn verify(&self, credential: &str) -> Result<Verification, CallError> {
        self.verify_for(credential, SessionPurpose::Product).await
    }

    /// [`Self::verify`] at `purpose`'s surface. A credential of another purpose is `Rejected`;
    /// an answer that does not confirm the purpose is `Unavailable`, never a subject.
    pub async fn verify_for(
        &self,
        credential: &str,
        purpose: SessionPurpose,
    ) -> Result<Verification, CallError> {
        let body =
            serde_json::to_vec(&purpose.body(serde_json::json!({ "credential": credential })))
                .map_err(|_| CallError::Unavailable(Failure::Transport))?;
        let (status, bytes) = self
            .call(Method::POST, "/identity/v1/verify-credential", body)
            .await?;
        match status {
            StatusCode::OK => match serde_json::from_slice::<WireVerification>(&bytes) {
                Ok(WireVerification::Authenticated {
                    subject,
                    authenticated_at,
                    session,
                }) => {
                    let echoed = session.as_ref().and_then(|facts| facts.purpose.as_deref());
                    if !purpose.confirmed_by(echoed) {
                        return Err(CallError::Unavailable(Failure::PurposeUnconfirmed));
                    }
                    Ok(Verification::Authenticated {
                        authority: subject.authority,
                        subject: subject.id,
                        authenticated_at: rfc3339(&authenticated_at),
                        expires_at: session
                            .as_ref()
                            .and_then(|facts| facts.expires_at.as_deref())
                            .and_then(rfc3339),
                    })
                }
                Ok(WireVerification::Rejected) => Ok(Verification::Rejected),
                Err(_) => Err(CallError::Unavailable(Failure::MalformedResponse)),
            },
            status => Err(error_for(status, &bytes)),
        }
    }

    /// `POST /identity/v1/sign-in/challenges`. Identity sends the code; the answer never says
    /// whether an account exists.
    pub async fn start_sign_in(&self, email: &str) -> Result<IssuedChallenge, StartError> {
        self.start_email_challenge("/identity/v1/sign-in/challenges", email)
            .await
    }

    pub async fn start_registration(&self, email: &str) -> Result<IssuedChallenge, StartError> {
        self.start_email_challenge("/identity/v1/password/register/challenges", email)
            .await
    }

    async fn start_email_challenge(
        &self,
        path: &str,
        email: &str,
    ) -> Result<IssuedChallenge, StartError> {
        let body = serde_json::to_vec(&serde_json::json!({ "email": email }))
            .map_err(|_| StartError::Call(CallError::Unavailable(Failure::Transport)))?;
        let (status, bytes) = self
            .call_within(self.write_timeout, Method::POST, path, body)
            .await
            .map_err(StartError::Call)?;
        match (status.as_u16(), error_code(&bytes).as_str()) {
            (202, _) => serde_json::from_slice::<WireChallenge>(&bytes)
                .map(|wire| IssuedChallenge {
                    handle: wire.challenge,
                    expires_at: wire.expires_at,
                })
                .map_err(|_| StartError::Call(CallError::Unavailable(Failure::MalformedResponse))),
            (422, "invalid_email") => Err(StartError::InvalidEmail),
            (429, "rate_limited") => Err(StartError::RateLimited),
            _ => Err(StartError::Call(error_for(status, &bytes))),
        }
    }

    /// `POST /identity/v1/sign-in/complete` for a Product session. A refusal is an answer, not
    /// an outage.
    pub async fn complete_sign_in(&self, handle: &str, code: &str) -> Result<SignIn, CallError> {
        self.complete_sign_in_for(handle, code, SessionPurpose::Product)
            .await
    }

    /// The second factor of a Staff sign-in (#747 Q14): the mailed code for the handle that
    /// [`Self::start_staff_sign_in`] returned. The answer must confirm the `staff` purpose and
    /// both factors; otherwise the issued session is revoked and nothing is granted.
    pub async fn complete_staff_sign_in(
        &self,
        handle: &str,
        code: &str,
    ) -> Result<SignIn, CallError> {
        self.complete_sign_in_for(handle, code, SessionPurpose::Staff)
            .await
    }

    async fn complete_sign_in_for(
        &self,
        handle: &str,
        code: &str,
        purpose: SessionPurpose,
    ) -> Result<SignIn, CallError> {
        let body = serde_json::to_vec(
            &purpose.body(serde_json::json!({ "challenge": handle, "code": code })),
        )
        .map_err(|_| CallError::Unavailable(Failure::Transport))?;
        let (status, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/sign-in/complete",
                body,
            )
            .await?;
        if status != StatusCode::OK {
            return Err(error_for(status, &bytes));
        }
        let malformed = CallError::Unavailable(Failure::MalformedResponse);
        match serde_json::from_slice::<WireSignIn>(&bytes).map_err(|_| malformed)? {
            WireSignIn::Authenticated {
                subject,
                session,
                factors,
            } => {
                let both = ["password", "email_code"]
                    .iter()
                    .all(|factor| factors.iter().any(|named| named == factor));
                if purpose == SessionPurpose::Staff && !both {
                    self.discard_staff(&session.credential).await;
                    return Err(CallError::Unavailable(Failure::FactorsUnconfirmed));
                }
                Ok(SignIn::Authenticated(
                    self.accept_issued(purpose, subject, session).await?,
                ))
            }
            WireSignIn::Rejected { reason } => Ok(SignIn::Refused(match reason.as_str() {
                "invalid_code" => ChallengeRefusal::InvalidCode,
                "challenge_closed" => ChallengeRefusal::ChallengeClosed,
                "account_disabled" => ChallengeRefusal::AccountDisabled,
                // An unknown reason is outside the contract: nothing is decided.
                _ => return Err(malformed),
            })),
        }
    }

    /// A Staff credential that must not be delivered (best effort: it never left the server).
    async fn discard_staff(&self, credential: &str) {
        if self
            .revoke_for(credential, SessionPurpose::Staff)
            .await
            .is_err()
        {
            tracing::warn!("could not revoke an undelivered staff session; it expires on its own");
        }
    }

    /// `POST /identity/v1/password/register`.
    pub async fn register_password(
        &self,
        email: &str,
        challenge: &str,
        code: &str,
        username: &str,
        password: &str,
    ) -> Result<PasswordRegisterOutcome, PasswordRegisterError> {
        if !fits_wire_field(username, MAX_USERNAME_FIELD_BYTES) {
            return Err(PasswordRegisterError::InvalidUsername);
        }
        if !fits_wire_field(password, MAX_PASSWORD_FIELD_BYTES) {
            return Err(PasswordRegisterError::InvalidPassword);
        }
        let body = serde_json::to_vec(&serde_json::json!({
            "email": email, "challenge": challenge, "code": code,
            "username": username,
            "password": password,
        }))
        .map_err(|_| PasswordRegisterError::Call(CallError::Unavailable(Failure::Transport)))?;
        let (status, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/password/register",
                body,
            )
            .await
            .map_err(PasswordRegisterError::Call)?;
        match (status.as_u16(), error_code(&bytes).as_str()) {
            (200, _) => {
                let malformed =
                    PasswordRegisterError::Call(CallError::Unavailable(Failure::MalformedResponse));
                match serde_json::from_slice::<WirePasswordRegister>(&bytes)
                    .map_err(|_| malformed)?
                {
                    WirePasswordRegister::Authenticated { subject, session } => {
                        Ok(PasswordRegisterOutcome::Authenticated(IssuedSession {
                            authority: subject.authority,
                            subject: subject.id,
                            credential: session.credential,
                            expires_at: session.expires_at,
                        }))
                    }
                    WirePasswordRegister::Rejected { reason } if reason == "username_taken" => {
                        Ok(PasswordRegisterOutcome::UsernameTaken)
                    }
                    _ => Err(malformed),
                }
            }
            (422, "invalid_code") => Err(PasswordRegisterError::InvalidCode),
            (422, "invalid_email") => Err(PasswordRegisterError::InvalidEmail),
            (409, "challenge_closed") => Err(PasswordRegisterError::ChallengeClosed),
            (422, "invalid_username") => Err(PasswordRegisterError::InvalidUsername),
            (422, "invalid_password") => Err(PasswordRegisterError::InvalidPassword),
            (409, "username_taken") => Ok(PasswordRegisterOutcome::UsernameTaken),
            (429, "rate_limited") => Err(PasswordRegisterError::RateLimited),
            _ => Err(PasswordRegisterError::Call(error_for(status, &bytes))),
        }
    }

    /// `POST /identity/v1/password/sign-in` for a Product session.
    pub async fn login_password(
        &self,
        username: &str,
        password: &str,
    ) -> Result<PasswordLoginOutcome, PasswordLoginError> {
        let bytes = self
            .password_sign_in(username, password, SessionPurpose::Product)
            .await?;
        let malformed =
            PasswordLoginError::Call(CallError::Unavailable(Failure::MalformedResponse));
        match serde_json::from_slice::<WirePasswordSignIn>(&bytes).map_err(|_| malformed)? {
            WirePasswordSignIn::Authenticated { subject, session } => {
                Ok(PasswordLoginOutcome::Authenticated(
                    self.accept_issued(SessionPurpose::Product, subject, session)
                        .await
                        .map_err(PasswordLoginError::Call)?,
                ))
            }
            WirePasswordSignIn::SecondFactorRequired { .. } => Err(malformed),
            WirePasswordSignIn::Rejected { reason } => match reason.as_str() {
                "invalid_credentials" => Ok(PasswordLoginOutcome::InvalidCredentials),
                "account_disabled" => Ok(PasswordLoginOutcome::AccountDisabled),
                _ => Err(malformed),
            },
        }
    }

    /// The first factor of a Staff sign-in (#747 Q14): `password/sign-in` with the `staff`
    /// purpose. Identity mails a code and answers its handle. A session in the answer means an
    /// Identity that predates Staff MFA: it is revoked at once and nothing is granted.
    pub async fn start_staff_sign_in(
        &self,
        username: &str,
        password: &str,
    ) -> Result<StaffFirstFactor, PasswordLoginError> {
        let bytes = self
            .password_sign_in(username, password, SessionPurpose::Staff)
            .await?;
        let malformed =
            PasswordLoginError::Call(CallError::Unavailable(Failure::MalformedResponse));
        match serde_json::from_slice::<WirePasswordSignIn>(&bytes).map_err(|_| malformed)? {
            WirePasswordSignIn::SecondFactorRequired {
                challenge,
                expires_at,
            } => Ok(StaffFirstFactor::SecondFactor(IssuedChallenge {
                handle: challenge,
                expires_at,
            })),
            WirePasswordSignIn::Authenticated { session, .. } => {
                self.discard_staff(&session.credential).await;
                Err(PasswordLoginError::Call(CallError::Unavailable(
                    Failure::FactorsUnconfirmed,
                )))
            }
            WirePasswordSignIn::Rejected { reason } => match reason.as_str() {
                "invalid_credentials" => Ok(StaffFirstFactor::InvalidCredentials),
                "account_disabled" => Ok(StaffFirstFactor::AccountDisabled),
                _ => Err(malformed),
            },
        }
    }

    /// One `password/sign-in` call; the `200` body is decoded by the caller for its purpose.
    async fn password_sign_in(
        &self,
        username: &str,
        password: &str,
        purpose: SessionPurpose,
    ) -> Result<Bytes, PasswordLoginError> {
        if !fits_wire_field(username, MAX_USERNAME_FIELD_BYTES) {
            return Err(PasswordLoginError::InvalidUsername);
        }
        if !fits_wire_field(password, MAX_PASSWORD_FIELD_BYTES) {
            return Err(PasswordLoginError::InvalidPassword);
        }
        let body = serde_json::to_vec(&purpose.body(serde_json::json!({
            "username": username,
            "password": password,
        })))
        .map_err(|_| PasswordLoginError::Call(CallError::Unavailable(Failure::Transport)))?;
        let (status, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/password/sign-in",
                body,
            )
            .await
            .map_err(PasswordLoginError::Call)?;
        match (status.as_u16(), error_code(&bytes).as_str()) {
            (200, _) => Ok(bytes),
            (422, "invalid_username") => Err(PasswordLoginError::InvalidUsername),
            (422, "invalid_password") => Err(PasswordLoginError::InvalidPassword),
            (429, "rate_limited") => Err(PasswordLoginError::RateLimited),
            _ => Err(PasswordLoginError::Call(error_for(status, &bytes))),
        }
    }

    pub(crate) async fn staff_member_by_email(
        &self,
        credential: &str,
        email: &str,
    ) -> Result<Option<crate::domain::principal::SubjectKey>, VerifiedEmailError> {
        let body =
            serde_json::to_vec(&serde_json::json!({ "credential": credential, "email": email }))
                .map_err(|_| {
                    VerifiedEmailError::Call(CallError::Unavailable(Failure::Transport))
                })?;
        let (status, bytes) = self
            .call(Method::POST, "/identity/v1/staff/members/by-email", body)
            .await
            .map_err(VerifiedEmailError::Call)?;
        match (status.as_u16(), error_code(&bytes).as_str()) {
            (200, _) => {}
            (403, "credential_rejected") => return Err(VerifiedEmailError::CredentialRejected),
            (403, "account_disabled") => return Err(VerifiedEmailError::AccountDisabled),
            _ => return Err(VerifiedEmailError::Call(error_for(status, &bytes))),
        }
        let malformed =
            || VerifiedEmailError::Call(CallError::Unavailable(Failure::MalformedResponse));
        let subject: Option<WireSubject> =
            serde_json::from_slice(&bytes).map_err(|_| malformed())?;
        subject
            .map(|s| {
                crate::domain::principal::SubjectKey::new(&s.authority, &s.id).ok_or_else(malformed)
            })
            .transpose()
    }

    pub async fn verified_email(
        &self,
        credential: &str,
    ) -> Result<VerifiedEmail, VerifiedEmailError> {
        let body = serde_json::to_vec(&serde_json::json!({ "credential": credential }))
            .map_err(|_| VerifiedEmailError::Call(CallError::Unavailable(Failure::Transport)))?;
        let (status, bytes) = self
            .call(Method::POST, "/identity/v1/email/verified", body)
            .await
            .map_err(VerifiedEmailError::Call)?;
        match (status.as_u16(), error_code(&bytes).as_str()) {
            (200, _) => serde_json::from_slice(&bytes).map_err(|_| {
                VerifiedEmailError::Call(CallError::Unavailable(Failure::MalformedResponse))
            }),
            (403, "credential_rejected") => Err(VerifiedEmailError::CredentialRejected),
            (403, "account_disabled") => Err(VerifiedEmailError::AccountDisabled),
            _ => Err(VerifiedEmailError::Call(error_for(status, &bytes))),
        }
    }

    /// A session issued just now, kept only if the answer confirms the purpose asked for.
    /// Otherwise it is revoked at once (best effort: it never left the server) and nothing is
    /// granted, so an Identity that cannot tell purposes apart issues no usable Staff session.
    async fn accept_issued(
        &self,
        purpose: SessionPurpose,
        subject: WireSubject,
        session: WireIssuedSession,
    ) -> Result<IssuedSession, CallError> {
        if !purpose.confirmed_by(session.purpose.as_deref()) {
            // This credential came directly from issuance, so try both purposes for cleanup.
            // Start with the legacy wire in case this Identity cannot distinguish purposes.
            if !matches!(self.revoke(&session.credential).await, Ok(true))
                && !matches!(
                    self.revoke_for(&session.credential, SessionPurpose::Staff)
                        .await,
                    Ok(true)
                )
            {
                tracing::warn!("could not revoke a session whose purpose was not confirmed");
            }
            return Err(CallError::Unavailable(Failure::PurposeUnconfirmed));
        }
        Ok(IssuedSession {
            authority: subject.authority,
            subject: subject.id,
            credential: session.credential,
            expires_at: session.expires_at,
        })
    }

    /// Logout of the Product session named by the credential, with the pre-#744 wire.
    pub async fn revoke(&self, credential: &str) -> Result<bool, CallError> {
        self.revoke_for(credential, SessionPurpose::Product).await
    }

    pub(crate) async fn revoke_for(
        &self,
        credential: &str,
        purpose: SessionPurpose,
    ) -> Result<bool, CallError> {
        let body =
            serde_json::to_vec(&purpose.body(serde_json::json!({ "credential": credential })))
                .map_err(|_| CallError::Unavailable(Failure::Transport))?;
        let (status, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/sessions/revoke",
                body,
            )
            .await?;
        if status != StatusCode::OK {
            return Err(error_for(status, &bytes));
        }
        serde_json::from_slice::<WireRevoked>(&bytes)
            .map(|wire| wire.revoked)
            .map_err(|_| CallError::Unavailable(Failure::MalformedResponse))
    }

    /// `GET /identity/v1/capabilities`, for readiness reporting.
    pub async fn authority(&self) -> Result<Authority, CallError> {
        let (status, bytes) = self
            .call(Method::GET, "/identity/v1/capabilities", Vec::new())
            .await?;
        if status != StatusCode::OK {
            return Err(error_for(status, &bytes));
        }
        match serde_json::from_slice::<WireCapabilities>(&bytes) {
            Ok(caps) if caps.contract == "vink.identity.v1" => Ok(match caps.authority {
                WireAvailability::Available => Authority::Available,
                WireAvailability::NotConfigured => Authority::NotConfigured,
            }),
            _ => Err(CallError::Unavailable(Failure::MalformedResponse)),
        }
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        body: Vec<u8>,
    ) -> Result<(StatusCode, Bytes), CallError> {
        self.call_within(self.timeout, method, path, body).await
    }

    async fn call_within(
        &self,
        limit: Duration,
        method: Method,
        path: &str,
        body: Vec<u8>,
    ) -> Result<(StatusCode, Bytes), CallError> {
        tokio::time::timeout(limit, self.exchange(method, path, body))
            .await
            .unwrap_or(Err(CallError::Unavailable(Failure::Timeout)))
    }

    async fn exchange(
        &self,
        method: Method,
        path: &str,
        body: Vec<u8>,
    ) -> Result<(StatusCode, Bytes), CallError> {
        let unavailable = CallError::Unavailable;
        let stream = UnixStream::connect(&self.socket)
            .await
            .map_err(|_| unavailable(Failure::Connect))?;
        match stream.peer_cred() {
            Ok(cred) if cred.uid() == self.server_uid => {}
            _ => return Err(unavailable(Failure::ServerIdentity)),
        }
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .map_err(|_| unavailable(Failure::Transport))?;
        let driver = tokio::spawn(connection);
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, "identity")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Full::new(Bytes::from(body)))
            .map_err(|_| unavailable(Failure::Transport))?;
        let result = async {
            let response = sender
                .send_request(request)
                .await
                .map_err(|_| unavailable(Failure::Transport))?;
            let status = response.status();
            let bytes = Limited::new(response.into_body(), MAX_RESPONSE_BYTES)
                .collect()
                .await
                .map_err(|_| unavailable(Failure::MalformedResponse))?
                .to_bytes();
            Ok((status, bytes))
        }
        .await;
        drop(sender);
        driver.abort();
        result
    }
}

/// Matches Identity's non-empty, byte-bounded wire fields. Identity applies the credential policy.
fn fits_wire_field(value: &str, max_bytes: usize) -> bool {
    (1..=max_bytes).contains(&value.len())
}

fn error_code(bytes: &[u8]) -> String {
    serde_json::from_slice::<WireError>(bytes)
        .map(|error| error.error.code)
        .unwrap_or_default()
}

/// Error answers by status and `code`; anything outside the contract is malformed.
fn error_for(status: StatusCode, bytes: &[u8]) -> CallError {
    let code = error_code(bytes);
    match (status.as_u16(), code.as_str()) {
        (501, "authority_not_configured") => CallError::NoAuthority,
        (503, "dependency_unavailable" | "deadline_exceeded") => {
            CallError::Unavailable(Failure::DependencyUnavailable)
        }
        (401, "caller_unauthenticated") => CallError::Unavailable(Failure::CallerRefused),
        (_, "") => CallError::Unavailable(Failure::MalformedResponse),
        _ => CallError::Unavailable(Failure::UnexpectedStatus),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// Provider fixtures, read as files: the App never links the Identity crate.
    fn fixture(name: &str) -> Vec<u8> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../vink-identity/contracts/rpc/v1/fixtures")
            .join(name);
        std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[test]
    fn provider_fixtures_decode_into_the_app_representation() {
        let authenticated: WireVerification =
            serde_json::from_slice(&fixture("verify.authenticated.json")).unwrap();
        assert!(matches!(
            authenticated,
            WireVerification::Authenticated { ref subject, .. } if !subject.id.is_empty() && !subject.authority.is_empty()
        ));
        assert!(matches!(
            serde_json::from_slice::<WireVerification>(&fixture("verify.rejected.json")).unwrap(),
            WireVerification::Rejected
        ));
        let caps: WireCapabilities =
            serde_json::from_slice(&fixture("capabilities.not_configured.json")).unwrap();
        assert_eq!(caps.contract, "vink.identity.v1");
        assert!(matches!(caps.authority, WireAvailability::NotConfigured));
    }

    #[test]
    fn email_code_fixtures_decode_into_the_app_representation() {
        let matched: Option<WireSubject> =
            serde_json::from_slice(&fixture("staff.member.subject.json")).unwrap();
        let subject = matched.unwrap();
        assert_eq!(subject.authority, "vink-identity");
        assert_eq!(subject.id, "11111111-1111-4111-8111-111111111111");

        let challenge: WireChallenge =
            serde_json::from_slice(&fixture("challenge.issued.json")).unwrap();
        assert!(challenge.challenge.starts_with("vink_c1."));
        match serde_json::from_slice::<WireSignIn>(&fixture("sign_in.authenticated.json")).unwrap()
        {
            WireSignIn::Authenticated {
                subject,
                session,
                factors,
            } => {
                assert_eq!(subject.authority, "vink-identity");
                assert!(session.credential.starts_with("vink_s1_"));
                assert!(!format!("{session:?}").contains("vink_s1_"));
                assert!(factors.is_empty(), "Product sign-in names no factors");
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            serde_json::from_slice::<WireSignIn>(&fixture("sign_in.rejected.json")).unwrap(),
            WireSignIn::Rejected { ref reason } if reason == "invalid_code"
        ));
        // Additive v1 fields on verify are ignored by this consumer; the outcome is unchanged.
        assert!(matches!(
            serde_json::from_slice::<WireVerification>(&fixture(
                "verify.authenticated.session.json"
            ))
            .unwrap(),
            WireVerification::Authenticated { .. }
        ));
        assert!(matches!(
            serde_json::from_slice::<WireVerification>(&fixture("verify.rejected.revoked.json"))
                .unwrap(),
            WireVerification::Rejected
        ));
        let revoked: WireRevoked =
            serde_json::from_slice(&fixture("session.revoked.json")).unwrap();
        assert!(revoked.revoked);
        let caps: WireCapabilities =
            serde_json::from_slice(&fixture("capabilities.email_code.json")).unwrap();
        assert!(matches!(caps.authority, WireAvailability::Available));
        for (name, code) in [
            ("error.invalid_email.json", "invalid_email"),
            ("error.rate_limited.json", "rate_limited"),
        ] {
            assert_eq!(error_code(&fixture(name)), code);
        }
    }

    #[test]
    fn password_fixtures_decode_into_the_app_representation() {
        match serde_json::from_slice::<WirePasswordRegister>(&fixture(
            "password.register.authenticated.json",
        ))
        .unwrap()
        {
            WirePasswordRegister::Authenticated { subject, session } => {
                assert_eq!(subject.authority, "vink-identity");
                assert!(session.credential.starts_with("vink_s1_"));
                assert!(!format!("{session:?}").contains("vink_s1_"));
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            serde_json::from_slice::<WirePasswordRegister>(&fixture("password.register.rejected.username_taken.json")).unwrap(),
            WirePasswordRegister::Rejected { ref reason } if reason == "username_taken"
        ));

        match serde_json::from_slice::<WirePasswordSignIn>(&fixture(
            "password.sign_in.authenticated.json",
        ))
        .unwrap()
        {
            WirePasswordSignIn::Authenticated { subject, session } => {
                assert_eq!(subject.authority, "vink-identity");
                assert!(session.credential.starts_with("vink_s1_"));
                assert!(!format!("{session:?}").contains("vink_s1_"));
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            serde_json::from_slice::<WirePasswordSignIn>(&fixture("password.sign_in.rejected.invalid_credentials.json")).unwrap(),
            WirePasswordSignIn::Rejected { ref reason } if reason == "invalid_credentials"
        ));

        let caps: WireCapabilities =
            serde_json::from_slice(&fixture("capabilities.password.json")).unwrap();
        assert!(matches!(caps.authority, WireAvailability::Available));

        for (name, code) in [
            ("error.invalid_username.json", "invalid_username"),
            ("error.invalid_password.json", "invalid_password"),
            ("error.username_taken.json", "username_taken"),
        ] {
            assert_eq!(error_code(&fixture(name)), code);
        }
    }

    /// #747 Q14: the Staff first factor answers a handle, never a session; the second factor
    /// names both factors and the Staff purpose; verification states when and until when.
    #[test]
    fn staff_second_factor_fixtures_decode_into_the_app_representation() {
        match serde_json::from_slice::<WirePasswordSignIn>(&fixture(
            "password.sign_in.second_factor.staff.json",
        ))
        .unwrap()
        {
            WirePasswordSignIn::SecondFactorRequired { challenge, .. } => {
                assert!(challenge.starts_with("vink_c1."));
            }
            other => panic!("{other:?}"),
        }
        match serde_json::from_slice::<WireSignIn>(&fixture("sign_in.authenticated.staff.json"))
            .unwrap()
        {
            WireSignIn::Authenticated {
                session, factors, ..
            } => {
                assert_eq!(session.purpose.as_deref(), Some("staff"));
                assert_eq!(factors, ["password", "email_code"]);
                assert_eq!(
                    session.expires_at - time::macros::datetime!(2026-12-02 09:00:00 UTC),
                    time::Duration::hours(8)
                );
            }
            other => panic!("{other:?}"),
        }
        match serde_json::from_slice::<WireVerification>(&fixture(
            "verify.authenticated.staff.json",
        ))
        .unwrap()
        {
            WireVerification::Authenticated {
                authenticated_at,
                session,
                ..
            } => {
                assert!(rfc3339(&authenticated_at).is_some());
                assert!(
                    session
                        .and_then(|facts| facts.expires_at)
                        .as_deref()
                        .and_then(rfc3339)
                        .is_some()
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn account_error_fixtures_decode_into_the_app_representation() {
        for (name, code) in [
            ("error.account_disabled.json", "account_disabled"),
            ("error.credential_rejected.json", "credential_rejected"),
            ("error.address_unavailable.json", "address_unavailable"),
        ] {
            assert_eq!(error_code(&fixture(name)), code);
        }
    }

    #[test]
    fn provider_error_fixtures_map_to_distinct_outcomes() {
        let cases = [
            (
                501,
                "error.authority_not_configured.json",
                CallError::NoAuthority,
            ),
            (
                503,
                "error.dependency_unavailable.json",
                CallError::Unavailable(Failure::DependencyUnavailable),
            ),
            (
                503,
                "error.deadline_exceeded.json",
                CallError::Unavailable(Failure::DependencyUnavailable),
            ),
            (
                401,
                "error.caller_unauthenticated.json",
                CallError::Unavailable(Failure::CallerRefused),
            ),
            (
                400,
                "error.malformed_request.json",
                CallError::Unavailable(Failure::UnexpectedStatus),
            ),
            (
                404,
                "error.unsupported_version.json",
                CallError::Unavailable(Failure::UnexpectedStatus),
            ),
        ];
        for (status, name, expected) in cases {
            let status = StatusCode::from_u16(status).unwrap();
            assert_eq!(error_for(status, &fixture(name)), expected, "{name}");
        }
        // A 501 that is not the contract's code is not mistaken for "no authority".
        assert_eq!(
            error_for(StatusCode::NOT_IMPLEMENTED, b"<html>proxy</html>"),
            CallError::Unavailable(Failure::MalformedResponse)
        );
    }
}
