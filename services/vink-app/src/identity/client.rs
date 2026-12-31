//! The App's client for the private Identity contract v1 (`vink.identity.v1`, owned by
//! `services/vink-identity/contracts/rpc/v1`). The App keeps its own representation of the wire
//! types here and never imports the Identity crate; `tests` decode the provider's fixtures.
//!
//! Transport: HTTP/1.1 on the Unix socket `VINK_IDENTITY_SOCKET`. Before sending anything the
//! client checks that the process serving the socket runs as `VINK_IDENTITY_SERVER_UID`, so a
//! socket planted by another user is never trusted. Every call has a deadline shorter than the
//! server's own and a response size limit.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use axum::body::Bytes;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::{BodyExt, Full, Limited};
use hyper_util::rt::TokioIo;
use prost::Message;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use tokio::net::UnixStream;
use uuid::Uuid;

use super::proto::rpc_pb;
pub use crate::config::RpcCodec;
use crate::domain::principal::AUTOMATION_AUTHORITY;

mod deletion;
pub(crate) mod factor_recovery;
pub(crate) mod factors;
mod google;
mod recovery;
mod statistics;
pub use deletion::{AccountDeletion, AccountDeletionProof, DeletionError};
pub use google::{
    GoogleCallbackInput, GoogleCompleteError, GoogleCompleteOutcome, GoogleCompleteRefusal,
    GoogleLinkOutcome, GoogleLinkRefusal, GoogleSignInStart, IdentityCapabilities,
};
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
const MAX_EMAIL_FIELD_BYTES: usize = 254;
const MAX_PASSWORD_FIELD_BYTES: usize = 4096;
const MAX_RESPONSE_BYTES: usize = 16 * 1024;
const STAFF_EMAILS_PATH: &str = "/identity/v1/staff/members/emails";
// 100 addresses of up to 254 bytes, JSON escaping, subjects and envelope.
const MAX_STAFF_EMAILS_RESPONSE_BYTES: usize = 64 * 1024;

/// What a credential is verified as (#744): the App's own copy of the contract's `purpose`.
/// `Product` requests keep the pre-#744 wire byte for byte (no field); `Staff` and `Automation`
/// requests name the purpose and require Identity to confirm it in the answer, so a verifier
/// that cannot distinguish purposes never yields a Staff or program subject. `Automation` (#1279)
/// is a program's token: it is only verified, never issued or revoked as a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionPurpose {
    Product,
    Staff,
    Automation,
}

impl SessionPurpose {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Product => "product",
            Self::Staff => "staff",
            Self::Automation => "automation",
        }
    }

    /// Whether an answer's `purpose` confirms this purpose. A Product answer from an Identity
    /// written before purposes has none; a Staff or Automation answer must state its own.
    fn confirmed_by(self, echoed: Option<&str>) -> bool {
        match (self, echoed) {
            (Self::Product, None) => true,
            (purpose, Some(echoed)) => echoed == purpose.as_str(),
            (Self::Staff | Self::Automation, None) => false,
        }
    }

    /// Whether the facts of an answer can belong to this purpose. Only a program's answer names
    /// the automation authority, and it is usable only whole: with the token's ID and expiry.
    fn facts_fit(
        self,
        authority: &str,
        subject: &str,
        session_id: Option<Uuid>,
        expires_at: Option<OffsetDateTime>,
    ) -> bool {
        match self {
            Self::Automation => {
                authority == AUTOMATION_AUTHORITY
                    && Uuid::try_parse(subject)
                        .is_ok_and(|id| !id.is_nil() && id.to_string() == subject)
                    && session_id.is_some_and(|id| !id.is_nil())
                    && expires_at.is_some()
            }
            Self::Product | Self::Staff => authority != AUTOMATION_AUTHORITY,
        }
    }

    /// Issuance and logout only operate on human sessions, even if a caller passes the
    /// verification-only purpose. Reject locally before sending any credential.
    fn require_session(self) -> Result<(), CallError> {
        match self {
            Self::Product | Self::Staff => Ok(()),
            Self::Automation => Err(CallError::Unavailable(Failure::PurposeUnconfirmed)),
        }
    }

    /// The request body: `purpose` only when it is not Product.
    fn body(self, mut value: serde_json::Value) -> serde_json::Value {
        if self != Self::Product {
            value["purpose"] = serde_json::Value::from(self.as_str());
        }
        value
    }

    fn proto_opt(self) -> Option<i32> {
        match self {
            Self::Product => None,
            Self::Staff => Some(rpc_pb::SessionPurpose::Staff as i32),
            Self::Automation => Some(rpc_pb::SessionPurpose::Automation as i32),
        }
    }
}

fn decode_proto_purpose(raw: i32) -> Option<&'static str> {
    match rpc_pb::SessionPurpose::try_from(raw) {
        Ok(rpc_pb::SessionPurpose::Product) => Some("product"),
        Ok(rpc_pb::SessionPurpose::Staff) => Some("staff"),
        Ok(rpc_pb::SessionPurpose::Automation) => Some("automation"),
        Ok(rpc_pb::SessionPurpose::Unspecified) | Err(_) => None,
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
        /// For `Automation`, when the token was issued.
        authenticated_at: Option<OffsetDateTime>,
        /// The session's or token's absolute expiry, when Identity states it; always present
        /// for `Automation`.
        expires_at: Option<OffsetDateTime>,
        /// Opaque reference for checking a Product session without its credential; for
        /// `Automation`, the token ID and always present.
        session_id: Option<Uuid>,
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

/// A 30-minute registration session issued after proving mailbox control. Handed to the browser
/// only in an HttpOnly `SameSite=Strict` cookie; never logged.
#[derive(Clone, PartialEq, Eq)]
pub struct IssuedRegistrationSession {
    pub token: String,
    pub email: String,
    pub expires_at: OffsetDateTime,
}

impl std::fmt::Debug for IssuedRegistrationSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssuedRegistrationSession")
            .field("token", &"<redacted>")
            .field("email", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyRegistration {
    Verified(IssuedRegistrationSession),
    AlreadyRegistered,
    Refused(ChallengeRefusal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignIn {
    Pending(IssuedChallenge),
    Authenticated(IssuedSession),
    RegistrationRequired(IssuedRegistrationSession),
    Refused(ChallengeRefusal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordRegisterOutcome {
    Authenticated(IssuedSession),
    UsernameTaken,
    RegistrationSessionExpired,
    EmailAlreadyRegistered,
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
    Pending(IssuedChallenge),
    Authenticated(IssuedSession),
    InvalidCredentials,
    AccountDisabled,
}

/// The first factor of a Staff sign-in (#747 Q14). `SecondFactor` carries the client-held
/// handle of the code Identity mailed to the account's verified address; no session exists yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaffFirstFactor {
    Pending(IssuedChallenge),
    CredentialRejected,
    SecondFactor(IssuedChallenge),
    InvalidCredentials,
    AccountDisabled,
}

/// What a password proof names its account by (#1357). One value, so the App can never send both
/// fields; `Username` goes away with #1360.
#[derive(Clone, PartialEq, Eq)]
pub enum LoginIdentifier {
    Email(String),
    Username(String),
}

impl LoginIdentifier {
    fn email(&self) -> Option<&str> {
        match self {
            Self::Email(value) => Some(value),
            Self::Username(_) => None,
        }
    }

    fn username(&self) -> Option<&str> {
        match self {
            Self::Username(value) => Some(value),
            Self::Email(_) => None,
        }
    }

    /// Whether Identity's byte bounds accept it; its own policy decides the rest.
    pub fn fits_wire(&self) -> bool {
        match self {
            Self::Email(value) => fits_wire_field(value, MAX_EMAIL_FIELD_BYTES),
            Self::Username(value) => fits_wire_field(value, MAX_USERNAME_FIELD_BYTES),
        }
    }

    /// Adds the one field to a JSON body. The other stays absent rather than null, so an
    /// Identity from before #1357 still reads a username sign-in.
    fn name_in(&self, body: &mut serde_json::Value) {
        let (field, value) = match self {
            Self::Email(value) => ("email", value),
            Self::Username(value) => ("username", value),
        };
        body[field] = value.as_str().into();
    }
}

impl std::fmt::Debug for LoginIdentifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LoginIdentifier(<redacted>)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordLoginError {
    InvalidIdentifier,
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

/// Verified email resolution returned by Identity for a Staff Admin batch read.
/// `Debug` redacts the address.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum StaffIdentityEmail {
    Verified(String),
    Absent,
    Deleted,
}

impl std::fmt::Debug for StaffIdentityEmail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Verified(_) => f.debug_tuple("Verified").field(&"<redacted>").finish(),
            Self::Absent => f.write_str("Absent"),
            Self::Deleted => f.write_str("Deleted"),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum WireStaffMemberEmailStatus {
    Verified,
    Absent,
    Deleted,
}

#[derive(Deserialize)]
struct WireStaffMemberEmailEntry {
    subject_id: String,
    status: WireStaffMemberEmailStatus,
    #[serde(default)]
    verified_email: Option<String>,
}

#[derive(Deserialize)]
struct WireStaffMemberEmailsResponse {
    items: Vec<WireStaffMemberEmailEntry>,
}

fn decode_staff_member_emails(
    media: Option<RpcCodec>,
    bytes: &[u8],
) -> Option<HashMap<String, StaffIdentityEmail>> {
    match media {
        Some(RpcCodec::Json) => {
            let parsed: WireStaffMemberEmailsResponse = serde_json::from_slice(bytes).ok()?;
            let mut out = HashMap::with_capacity(parsed.items.len());
            for entry in parsed.items {
                let state = match (entry.status, entry.verified_email) {
                    (WireStaffMemberEmailStatus::Verified, Some(addr))
                        if !addr.is_empty() && addr.len() <= MAX_EMAIL_FIELD_BYTES =>
                    {
                        StaffIdentityEmail::Verified(addr)
                    }
                    (WireStaffMemberEmailStatus::Absent, None) => StaffIdentityEmail::Absent,
                    (WireStaffMemberEmailStatus::Deleted, None) => StaffIdentityEmail::Deleted,
                    _ => return None,
                };
                if out.insert(entry.subject_id, state).is_some() {
                    return None;
                }
            }
            Some(out)
        }
        Some(RpcCodec::Protobuf) => {
            let pb = rpc_pb::StaffMemberEmailsResponse::decode(bytes).ok()?;
            let mut out = HashMap::with_capacity(pb.items.len());
            for entry in pb.items {
                let status = rpc_pb::StaffMemberEmailStatus::try_from(entry.status).ok()?;
                let state = match (status, entry.verified_email) {
                    (rpc_pb::StaffMemberEmailStatus::Verified, Some(addr))
                        if !addr.is_empty() && addr.len() <= MAX_EMAIL_FIELD_BYTES =>
                    {
                        StaffIdentityEmail::Verified(addr)
                    }
                    (rpc_pb::StaffMemberEmailStatus::Absent, None) => StaffIdentityEmail::Absent,
                    (rpc_pb::StaffMemberEmailStatus::Deleted, None) => StaffIdentityEmail::Deleted,
                    _ => return None,
                };
                if out.insert(entry.subject_id, state).is_some() {
                    return None;
                }
            }
            Some(out)
        }
        None => None,
    }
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
    second_factor: Option<String>,
    #[serde(default)]
    id: Option<String>,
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
    RegistrationRequired {
        registration_token: String,
        email: String,
        #[serde(with = "time::serde::rfc3339")]
        expires_at: OffsetDateTime,
    },
    Rejected {
        reason: String,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
enum WireVerifyRegistration {
    Verified {
        registration_token: String,
        email: String,
        #[serde(with = "time::serde::rfc3339")]
        expires_at: OffsetDateTime,
    },
    AlreadyRegistered,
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
    codec: RpcCodec,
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
            codec: RpcCodec::Protobuf,
        }
    }

    pub fn with_codec(mut self, codec: RpcCodec) -> Self {
        self.codec = codec;
        self
    }

    pub fn codec(&self) -> RpcCodec {
        self.codec
    }

    fn encode_body<P: Message>(
        &self,
        json_val: serde_json::Value,
        proto: P,
    ) -> Result<Vec<u8>, CallError> {
        match self.codec {
            RpcCodec::Protobuf => Ok(proto.encode_to_vec()),
            RpcCodec::Json => serde_json::to_vec(&json_val)
                .map_err(|_| CallError::Unavailable(Failure::Transport)),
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
        let body = self.encode_body(
            purpose.body(serde_json::json!({ "credential": credential })),
            rpc_pb::VerifyCredentialRequest {
                credential: Some(credential.to_owned()),
                purpose: purpose.proto_opt(),
            },
        )?;
        let (status, media, bytes) = self
            .call(Method::POST, "/identity/v1/verify-credential", body)
            .await?;
        match status {
            StatusCode::OK => decode_verification(purpose, media, &bytes),
            status => Err(error_for(status, media, &bytes)),
        }
    }

    /// Checks current Product authority by its non-login reference, without a browser credential.
    pub(crate) async fn product_session_subject(
        &self,
        reference: Uuid,
    ) -> Result<Option<Uuid>, CallError> {
        let socket = self.clone().with_codec(RpcCodec::Protobuf);
        let body = rpc_pb::ProductSessionReferenceRequest {
            reference: reference.to_string(),
        }
        .encode_to_vec();
        let (status, media, bytes) = socket
            .call(
                Method::POST,
                "/identity/v1/sessions/product-reference",
                body,
            )
            .await?;
        if status != StatusCode::OK {
            return Err(error_for(status, media, &bytes));
        }
        let malformed = || CallError::Unavailable(Failure::MalformedResponse);
        if media != Some(RpcCodec::Protobuf) {
            return Err(malformed());
        }
        let answer =
            rpc_pb::ProductSessionReferenceResponse::decode(bytes).map_err(|_| malformed())?;
        answer
            .subject
            .map(|value| Uuid::try_parse(&value).map_err(|_| malformed()))
            .transpose()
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
        let body = self
            .encode_body(
                serde_json::json!({ "email": email }),
                rpc_pb::SignInChallengeRequest {
                    email: Some(email.to_owned()),
                },
            )
            .map_err(StartError::Call)?;
        let (status, media, bytes) = self
            .call_within(self.write_timeout, Method::POST, path, body)
            .await
            .map_err(StartError::Call)?;
        match (status.as_u16(), error_code(media, &bytes).as_str()) {
            (202, _) => decode_challenge(media, &bytes).map_err(StartError::Call),
            (422, "invalid_email") => Err(StartError::InvalidEmail),
            (429, "rate_limited") => Err(StartError::RateLimited),
            _ => Err(StartError::Call(error_for(status, media, &bytes))),
        }
    }

    /// `POST /identity/v1/sign-in/complete` for a Product session. A refusal is an answer, not
    /// an outage.
    pub async fn complete_sign_in(&self, handle: &str, code: &str) -> Result<SignIn, CallError> {
        self.complete_sign_in_for(handle, code, SessionPurpose::Product, None)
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
        self.complete_sign_in_for(handle, code, SessionPurpose::Staff, None)
            .await
    }

    pub(crate) async fn complete_staff_challenge(
        &self,
        handle: &str,
        code: &str,
        credential: Option<&str>,
    ) -> Result<SignIn, CallError> {
        self.complete_sign_in_for(handle, code, SessionPurpose::Staff, credential)
            .await
    }

    async fn complete_sign_in_for(
        &self,
        handle: &str,
        code: &str,
        purpose: SessionPurpose,
        credential: Option<&str>,
    ) -> Result<SignIn, CallError> {
        purpose.require_session()?;
        let mut json = purpose.body(serde_json::json!({ "challenge": handle, "code": code }));
        if let Some(token) = credential {
            json["staff_credential"] = token.into();
        }
        let body = self.encode_body(
            json,
            rpc_pb::SignInCompleteRequest {
                staff_credential: credential.map(str::to_owned),
                challenge: Some(handle.to_owned()),
                code: Some(code.to_owned()),
                purpose: purpose.proto_opt(),
            },
        )?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/sign-in/complete",
                body,
            )
            .await?;
        if status != StatusCode::OK {
            return Err(error_for(status, media, &bytes));
        }
        let malformed = CallError::Unavailable(Failure::MalformedResponse);
        if let Some(pending) = factors::pending(media, &bytes, purpose)? {
            if purpose != SessionPurpose::Product {
                return Err(malformed);
            }
            return Ok(SignIn::Pending(pending));
        }
        let parsed = match media {
            Some(RpcCodec::Json) => {
                serde_json::from_slice::<WireSignIn>(&bytes).map_err(|_| malformed)?
            }
            Some(RpcCodec::Protobuf) => {
                let pb = rpc_pb::SignInResponse::decode(bytes).map_err(|_| malformed)?;
                wire_sign_in_from_proto(pb).ok_or(malformed)?
            }
            None => return Err(malformed),
        };
        match parsed {
            WireSignIn::Authenticated {
                subject,
                session,
                factors,
            } => {
                let both = factors.len() == 2
                    && ["password", "email_code"]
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
            WireSignIn::RegistrationRequired {
                registration_token,
                email,
                expires_at,
            } => {
                if purpose == SessionPurpose::Staff {
                    return Err(malformed);
                }
                Ok(SignIn::RegistrationRequired(IssuedRegistrationSession {
                    token: registration_token,
                    email,
                    expires_at,
                }))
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

    /// Stage 2: `POST /identity/v1/password/register/verify`.
    pub async fn verify_registration(
        &self,
        handle: &str,
        code: &str,
    ) -> Result<VerifyRegistration, CallError> {
        let body = self.encode_body(
            serde_json::json!({ "challenge": handle, "code": code }),
            rpc_pb::VerifyRegistrationRequest {
                challenge: Some(handle.to_owned()),
                code: Some(code.to_owned()),
            },
        )?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/password/register/verify",
                body,
            )
            .await?;
        if status != StatusCode::OK {
            return Err(error_for(status, media, &bytes));
        }
        let malformed = CallError::Unavailable(Failure::MalformedResponse);
        let parsed = match media {
            Some(RpcCodec::Json) => {
                serde_json::from_slice::<WireVerifyRegistration>(&bytes).map_err(|_| malformed)?
            }
            Some(RpcCodec::Protobuf) => {
                let pb =
                    rpc_pb::VerifyRegistrationResponse::decode(bytes).map_err(|_| malformed)?;
                wire_verify_registration_from_proto(pb).ok_or(malformed)?
            }
            None => return Err(malformed),
        };
        match parsed {
            WireVerifyRegistration::Verified {
                registration_token,
                email,
                expires_at,
            } => Ok(VerifyRegistration::Verified(IssuedRegistrationSession {
                token: registration_token,
                email,
                expires_at,
            })),
            WireVerifyRegistration::AlreadyRegistered => Ok(VerifyRegistration::AlreadyRegistered),
            WireVerifyRegistration::Rejected { reason } => {
                Ok(VerifyRegistration::Refused(match reason.as_str() {
                    "invalid_code" => ChallengeRefusal::InvalidCode,
                    "challenge_closed" => ChallengeRefusal::ChallengeClosed,
                    _ => return Err(malformed),
                }))
            }
        }
    }

    /// Stage 3: `POST /identity/v1/password/register` using the 30-minute registration token.
    pub async fn complete_registration_with_token(
        &self,
        registration_token: &str,
        expected_email: Option<&str>,
        username: Option<&str>,
        password: &str,
    ) -> Result<PasswordRegisterOutcome, PasswordRegisterError> {
        if username.is_some_and(|name| !fits_wire_field(name, MAX_USERNAME_FIELD_BYTES)) {
            return Err(PasswordRegisterError::InvalidUsername);
        }
        if !fits_wire_field(password, MAX_PASSWORD_FIELD_BYTES) {
            return Err(PasswordRegisterError::InvalidPassword);
        }
        let body = self
            .encode_body(
                serde_json::json!({
                    "registration_token": registration_token,
                    "email": expected_email,
                    "username": username,
                    "password": password,
                }),
                rpc_pb::RegisterPasswordRequest {
                    email: expected_email.map(str::to_owned),
                    challenge: None,
                    code: None,
                    username: username.map(str::to_owned),
                    password: Some(password.to_owned()),
                    registration_token: Some(registration_token.to_owned()),
                },
            )
            .map_err(PasswordRegisterError::Call)?;
        self.call_register_password(body).await
    }

    /// `POST /identity/v1/password/register/revoke`: invalidate an open registration session.
    pub async fn revoke_registration(&self, registration_token: &str) -> Result<bool, CallError> {
        let body = self.encode_body(
            serde_json::json!({ "registration_token": registration_token }),
            rpc_pb::RevokeRegistrationRequest {
                registration_token: Some(registration_token.to_owned()),
            },
        )?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/password/register/revoke",
                body,
            )
            .await?;
        if status != StatusCode::OK {
            return Err(error_for(status, media, &bytes));
        }
        let malformed = CallError::Unavailable(Failure::MalformedResponse);
        match media {
            Some(RpcCodec::Json) => serde_json::from_slice::<WireRevoked>(&bytes)
                .map(|r| r.revoked)
                .map_err(|_| malformed),
            Some(RpcCodec::Protobuf) => rpc_pb::RevokeRegistrationResponse::decode(bytes)
                .map(|r| r.revoked)
                .map_err(|_| malformed),
            None => Err(malformed),
        }
    }

    /// `POST /identity/v1/password/register` (legacy single-step compatibility).
    pub async fn register_password(
        &self,
        email: &str,
        challenge: &str,
        code: &str,
        username: Option<&str>,
        password: &str,
    ) -> Result<PasswordRegisterOutcome, PasswordRegisterError> {
        if username.is_some_and(|name| !fits_wire_field(name, MAX_USERNAME_FIELD_BYTES)) {
            return Err(PasswordRegisterError::InvalidUsername);
        }
        if !fits_wire_field(password, MAX_PASSWORD_FIELD_BYTES) {
            return Err(PasswordRegisterError::InvalidPassword);
        }
        let body = self
            .encode_body(
                serde_json::json!({
                    "email": email, "challenge": challenge, "code": code,
                    "username": username,
                    "password": password,
                }),
                rpc_pb::RegisterPasswordRequest {
                    email: Some(email.to_owned()),
                    challenge: Some(challenge.to_owned()),
                    code: Some(code.to_owned()),
                    username: username.map(str::to_owned),
                    password: Some(password.to_owned()),
                    registration_token: None,
                },
            )
            .map_err(PasswordRegisterError::Call)?;
        self.call_register_password(body).await
    }

    async fn call_register_password(
        &self,
        body: Vec<u8>,
    ) -> Result<PasswordRegisterOutcome, PasswordRegisterError> {
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/password/register",
                body,
            )
            .await
            .map_err(PasswordRegisterError::Call)?;
        match (status.as_u16(), error_code(media, &bytes).as_str()) {
            (200, _) => {
                let malformed =
                    PasswordRegisterError::Call(CallError::Unavailable(Failure::MalformedResponse));
                let parsed = match media {
                    Some(RpcCodec::Json) => serde_json::from_slice::<WirePasswordRegister>(&bytes)
                        .map_err(|_| malformed)?,
                    Some(RpcCodec::Protobuf) => {
                        let pb = rpc_pb::RegisterPasswordResponse::decode(bytes)
                            .map_err(|_| malformed)?;
                        wire_password_register_from_proto(pb).ok_or(malformed)?
                    }
                    None => return Err(malformed),
                };
                match parsed {
                    WirePasswordRegister::Authenticated { subject, session } => self
                        .accept_issued(SessionPurpose::Product, subject, session)
                        .await
                        .map(PasswordRegisterOutcome::Authenticated)
                        .map_err(PasswordRegisterError::Call),
                    WirePasswordRegister::Rejected { reason } => match reason.as_str() {
                        "username_taken" => Ok(PasswordRegisterOutcome::UsernameTaken),
                        "registration_session_expired" => {
                            Ok(PasswordRegisterOutcome::RegistrationSessionExpired)
                        }
                        "email_already_registered" => {
                            Ok(PasswordRegisterOutcome::EmailAlreadyRegistered)
                        }
                        _ => Err(malformed),
                    },
                }
            }
            (422, "invalid_code") => Err(PasswordRegisterError::InvalidCode),
            (422, "invalid_email") => Err(PasswordRegisterError::InvalidEmail),
            (409, "challenge_closed") => Err(PasswordRegisterError::ChallengeClosed),
            (422, "invalid_username") => Err(PasswordRegisterError::InvalidUsername),
            (422, "invalid_password") => Err(PasswordRegisterError::InvalidPassword),
            (409, "username_taken") => Ok(PasswordRegisterOutcome::UsernameTaken),
            (429, "rate_limited") => Err(PasswordRegisterError::RateLimited),
            _ => Err(PasswordRegisterError::Call(error_for(
                status, media, &bytes,
            ))),
        }
    }

    /// `POST /identity/v1/password/sign-in` for a Product session.
    pub async fn login_password(
        &self,
        identifier: &LoginIdentifier,
        password: &str,
    ) -> Result<PasswordLoginOutcome, PasswordLoginError> {
        let (media, bytes) = self
            .password_sign_in(identifier, password, SessionPurpose::Product)
            .await?;
        let malformed =
            PasswordLoginError::Call(CallError::Unavailable(Failure::MalformedResponse));
        if let Some(pending) = factors::pending(media, &bytes, SessionPurpose::Product)
            .map_err(PasswordLoginError::Call)?
        {
            return Ok(PasswordLoginOutcome::Pending(pending));
        }
        match decode_password_sign_in(media, bytes).ok_or(malformed)? {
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
        identifier: &LoginIdentifier,
        password: &str,
    ) -> Result<StaffFirstFactor, PasswordLoginError> {
        let (media, bytes) = self
            .password_sign_in(identifier, password, SessionPurpose::Staff)
            .await?;
        self.staff_factor(media, bytes).await
    }

    pub(crate) async fn start_staff_reauthentication(
        &self,
        credential: &str,
        identifier: Option<&LoginIdentifier>,
        password: &str,
    ) -> Result<StaffFirstFactor, PasswordLoginError> {
        if !fits_wire_field(password, MAX_PASSWORD_FIELD_BYTES) {
            return Err(PasswordLoginError::InvalidPassword);
        }
        let mut json = serde_json::json!({"credential":credential,"password":password});
        if let Some(name) = identifier {
            if !name.fits_wire() {
                return Err(PasswordLoginError::InvalidIdentifier);
            }
            name.name_in(&mut json);
        }
        let body = self
            .encode_body(
                json,
                rpc_pb::StaffReauthenticationRequest {
                    credential: Some(credential.to_owned()),
                    password: Some(password.to_owned()),
                    email: identifier
                        .and_then(LoginIdentifier::email)
                        .map(str::to_owned),
                    username: identifier
                        .and_then(LoginIdentifier::username)
                        .map(str::to_owned),
                },
            )
            .map_err(PasswordLoginError::Call)?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/password/staff-reauthentication",
                body,
            )
            .await
            .map_err(PasswordLoginError::Call)?;
        match (status.as_u16(), error_code(media, &bytes).as_str()) {
            (200, _) => self.staff_factor(media, bytes).await,
            (403, "credential_rejected") => Ok(StaffFirstFactor::CredentialRejected),
            (429, "rate_limited") => Err(PasswordLoginError::RateLimited),
            _ => Err(PasswordLoginError::Call(error_for(status, media, &bytes))),
        }
    }

    async fn staff_factor(
        &self,
        media: Option<RpcCodec>,
        bytes: Bytes,
    ) -> Result<StaffFirstFactor, PasswordLoginError> {
        let malformed =
            PasswordLoginError::Call(CallError::Unavailable(Failure::MalformedResponse));
        if let Some(pending) = factors::pending(media, &bytes, SessionPurpose::Staff)
            .map_err(PasswordLoginError::Call)?
        {
            return Ok(StaffFirstFactor::Pending(pending));
        }
        match decode_password_sign_in(media, bytes).ok_or(malformed)? {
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
        identifier: &LoginIdentifier,
        password: &str,
        purpose: SessionPurpose,
    ) -> Result<(Option<RpcCodec>, Bytes), PasswordLoginError> {
        purpose
            .require_session()
            .map_err(PasswordLoginError::Call)?;
        if !identifier.fits_wire() {
            return Err(PasswordLoginError::InvalidIdentifier);
        }
        if !fits_wire_field(password, MAX_PASSWORD_FIELD_BYTES) {
            return Err(PasswordLoginError::InvalidPassword);
        }
        let mut json = serde_json::json!({ "password": password });
        identifier.name_in(&mut json);
        let body = self
            .encode_body(
                purpose.body(json),
                rpc_pb::SignInPasswordRequest {
                    username: identifier.username().map(str::to_owned),
                    password: Some(password.to_owned()),
                    purpose: purpose.proto_opt(),
                    email: identifier.email().map(str::to_owned),
                },
            )
            .map_err(PasswordLoginError::Call)?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/password/sign-in",
                body,
            )
            .await
            .map_err(PasswordLoginError::Call)?;
        match (status.as_u16(), error_code(media, &bytes).as_str()) {
            (200, _) => Ok((media, bytes)),
            (422, "invalid_username") => Err(PasswordLoginError::InvalidIdentifier),
            (422, "invalid_password") => Err(PasswordLoginError::InvalidPassword),
            (429, "rate_limited") => Err(PasswordLoginError::RateLimited),
            _ => Err(PasswordLoginError::Call(error_for(status, media, &bytes))),
        }
    }

    pub(crate) async fn staff_member_by_email(
        &self,
        credential: &str,
        email: &str,
    ) -> Result<Option<crate::domain::principal::SubjectKey>, VerifiedEmailError> {
        let body = self
            .encode_body(
                serde_json::json!({ "credential": credential, "email": email }),
                rpc_pb::StaffMemberByEmailRequest {
                    credential: Some(credential.to_owned()),
                    email: Some(email.to_owned()),
                },
            )
            .map_err(VerifiedEmailError::Call)?;
        let (status, media, bytes) = self
            .call(Method::POST, "/identity/v1/staff/members/by-email", body)
            .await
            .map_err(VerifiedEmailError::Call)?;
        match (status.as_u16(), error_code(media, &bytes).as_str()) {
            (200, _) => {}
            (403, "credential_rejected") => return Err(VerifiedEmailError::CredentialRejected),
            (403, "account_disabled") => return Err(VerifiedEmailError::AccountDisabled),
            _ => return Err(VerifiedEmailError::Call(error_for(status, media, &bytes))),
        }
        let malformed =
            || VerifiedEmailError::Call(CallError::Unavailable(Failure::MalformedResponse));
        let subject: Option<WireSubject> = match media {
            Some(RpcCodec::Json) => serde_json::from_slice(&bytes).map_err(|_| malformed())?,
            Some(RpcCodec::Protobuf) => {
                let pb =
                    rpc_pb::StaffMemberByEmailResponse::decode(bytes).map_err(|_| malformed())?;
                pb.subject.map(|s| WireSubject {
                    authority: s.authority,
                    id: s.id,
                })
            }
            None => return Err(malformed()),
        };
        subject
            .map(|s| {
                crate::domain::principal::SubjectKey::new(&s.authority, &s.id).ok_or_else(malformed)
            })
            .transpose()
    }

    /// Resolve verified emails for a batch of Identity subjects in one RPC (Staff Admin only).
    pub(crate) async fn staff_member_emails(
        &self,
        credential: &str,
        subject_ids: &[String],
    ) -> Result<HashMap<String, StaffIdentityEmail>, VerifiedEmailError> {
        if subject_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let body = self
            .encode_body(
                serde_json::json!({ "credential": credential, "subject_ids": subject_ids }),
                rpc_pb::StaffMemberEmailsRequest {
                    credential: Some(credential.to_owned()),
                    subject_ids: subject_ids.to_vec(),
                },
            )
            .map_err(VerifiedEmailError::Call)?;
        let (status, media, bytes) = self
            .call(Method::POST, STAFF_EMAILS_PATH, body)
            .await
            .map_err(VerifiedEmailError::Call)?;
        match (status.as_u16(), error_code(media, &bytes).as_str()) {
            (200, _) => {}
            (403, "credential_rejected") => return Err(VerifiedEmailError::CredentialRejected),
            (403, "account_disabled") => return Err(VerifiedEmailError::AccountDisabled),
            _ => return Err(VerifiedEmailError::Call(error_for(status, media, &bytes))),
        }
        decode_staff_member_emails(media, &bytes)
            .filter(|map| {
                map.len() == subject_ids.len() && subject_ids.iter().all(|id| map.contains_key(id))
            })
            .ok_or(VerifiedEmailError::Call(CallError::Unavailable(
                Failure::MalformedResponse,
            )))
    }

    pub async fn verified_email(
        &self,
        credential: &str,
    ) -> Result<VerifiedEmail, VerifiedEmailError> {
        let body = self
            .encode_body(
                serde_json::json!({ "credential": credential }),
                rpc_pb::VerifyCredentialRequest {
                    credential: Some(credential.to_owned()),
                    purpose: None,
                },
            )
            .map_err(VerifiedEmailError::Call)?;
        let (status, media, bytes) = self
            .call(Method::POST, "/identity/v1/email/verified", body)
            .await
            .map_err(VerifiedEmailError::Call)?;
        match (status.as_u16(), error_code(media, &bytes).as_str()) {
            (200, _) => {
                let malformed =
                    || VerifiedEmailError::Call(CallError::Unavailable(Failure::MalformedResponse));
                match media {
                    Some(RpcCodec::Json) => serde_json::from_slice(&bytes).map_err(|_| malformed()),
                    Some(RpcCodec::Protobuf) => {
                        let pb = rpc_pb::VerifiedEmailResponse::decode(bytes)
                            .map_err(|_| malformed())?;
                        let session_id =
                            Uuid::try_parse(&pb.session_id).map_err(|_| malformed())?;
                        Ok(VerifiedEmail {
                            session_id,
                            verified_email: pb.verified_email,
                        })
                    }
                    None => Err(malformed()),
                }
            }
            (403, "credential_rejected") => Err(VerifiedEmailError::CredentialRejected),
            (403, "account_disabled") => Err(VerifiedEmailError::AccountDisabled),
            _ => Err(VerifiedEmailError::Call(error_for(status, media, &bytes))),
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
        purpose.require_session()?;
        if subject.authority == AUTOMATION_AUTHORITY {
            return Err(CallError::Unavailable(Failure::MalformedResponse));
        }
        let confirmed = match (self.codec, purpose, session.purpose.as_deref()) {
            (RpcCodec::Protobuf, SessionPurpose::Product, None) => false,
            _ => purpose.confirmed_by(session.purpose.as_deref()),
        };
        if !confirmed {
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
        purpose.require_session()?;
        let body = self.encode_body(
            purpose.body(serde_json::json!({ "credential": credential })),
            rpc_pb::RevokeSessionRequest {
                credential: Some(credential.to_owned()),
                purpose: purpose.proto_opt(),
            },
        )?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/sessions/revoke",
                body,
            )
            .await?;
        if status != StatusCode::OK {
            return Err(error_for(status, media, &bytes));
        }
        let malformed = CallError::Unavailable(Failure::MalformedResponse);
        match media {
            Some(RpcCodec::Json) => serde_json::from_slice::<WireRevoked>(&bytes)
                .map(|wire| wire.revoked)
                .map_err(|_| malformed),
            Some(RpcCodec::Protobuf) => rpc_pb::RevokeSessionResponse::decode(bytes)
                .map(|pb| pb.revoked)
                .map_err(|_| malformed),
            None => Err(malformed),
        }
    }

    /// `GET /identity/v1/capabilities`, for readiness reporting.
    pub async fn authority(&self) -> Result<Authority, CallError> {
        let (status, media, bytes) = self
            .call(Method::GET, "/identity/v1/capabilities", Vec::new())
            .await?;
        if status != StatusCode::OK {
            return Err(error_for(status, media, &bytes));
        }
        decode_capabilities(media, &bytes)
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        body: Vec<u8>,
    ) -> Result<(StatusCode, Option<RpcCodec>, Bytes), CallError> {
        self.call_within(self.timeout, method, path, body).await
    }

    async fn call_within(
        &self,
        limit: Duration,
        method: Method,
        path: &str,
        body: Vec<u8>,
    ) -> Result<(StatusCode, Option<RpcCodec>, Bytes), CallError> {
        tokio::time::timeout(limit, self.exchange(method, path, body))
            .await
            .unwrap_or(Err(CallError::Unavailable(Failure::Timeout)))
    }

    async fn exchange(
        &self,
        method: Method,
        path: &str,
        body: Vec<u8>,
    ) -> Result<(StatusCode, Option<RpcCodec>, Bytes), CallError> {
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
        let accept = match self.codec {
            RpcCodec::Protobuf => "application/protobuf, application/json;q=0.5",
            RpcCodec::Json => "application/json",
        };
        let mut builder = Request::builder()
            .method(method.clone())
            .uri(path)
            .header(header::HOST, "identity")
            .header(header::ACCEPT, accept);
        if method != Method::GET {
            let content_type = match self.codec {
                RpcCodec::Protobuf => "application/protobuf",
                RpcCodec::Json => "application/json",
            };
            builder = builder.header(header::CONTENT_TYPE, content_type);
        }
        let request = builder
            .body(Full::new(Bytes::from(body)))
            .map_err(|_| unavailable(Failure::Transport))?;
        let result = async {
            let response = sender
                .send_request(request)
                .await
                .map_err(|_| unavailable(Failure::Transport))?;
            let status = response.status();
            let media = response_media_type(response.headers());
            let max_bytes = if path == STAFF_EMAILS_PATH {
                MAX_STAFF_EMAILS_RESPONSE_BYTES
            } else {
                MAX_RESPONSE_BYTES
            };
            let bytes = Limited::new(response.into_body(), max_bytes)
                .collect()
                .await
                .map_err(|_| unavailable(Failure::MalformedResponse))?
                .to_bytes();
            Ok((status, media, bytes))
        }
        .await;
        drop(sender);
        driver.abort();
        result
    }
}

fn response_media_type(headers: &HeaderMap) -> Option<RpcCodec> {
    let mut values = headers.get_all(header::CONTENT_TYPE).iter();
    let Some(first) = values.next() else {
        return Some(RpcCodec::Json);
    };
    if values.next().is_some() {
        return None;
    }
    let raw = first.to_str().ok()?;
    let essence = raw.split(';').next().unwrap_or("").trim();
    if essence.eq_ignore_ascii_case("application/protobuf") {
        Some(RpcCodec::Protobuf)
    } else if essence.eq_ignore_ascii_case("application/json") {
        Some(RpcCodec::Json)
    } else {
        None
    }
}

fn decode_verification(
    purpose: SessionPurpose,
    media: Option<RpcCodec>,
    bytes: &[u8],
) -> Result<Verification, CallError> {
    let malformed = || CallError::Unavailable(Failure::MalformedResponse);
    match media.ok_or_else(malformed)? {
        RpcCodec::Json => match serde_json::from_slice::<WireVerification>(bytes) {
            Ok(WireVerification::Authenticated {
                subject,
                authenticated_at,
                session,
            }) => {
                factors::check_verified_method(
                    session.as_ref().and_then(|s| s.second_factor.as_deref()),
                )?;
                let echoed = session.as_ref().and_then(|facts| facts.purpose.as_deref());
                if !purpose.confirmed_by(echoed) {
                    return Err(CallError::Unavailable(Failure::PurposeUnconfirmed));
                }
                let session_id = session
                    .as_ref()
                    .and_then(|facts| facts.id.as_deref())
                    .and_then(|id| Uuid::try_parse(id).ok());
                let expires_at = session
                    .as_ref()
                    .and_then(|facts| facts.expires_at.as_deref())
                    .and_then(rfc3339);
                if !purpose.facts_fit(&subject.authority, &subject.id, session_id, expires_at) {
                    return Err(malformed());
                }
                Ok(Verification::Authenticated {
                    authority: subject.authority,
                    subject: subject.id,
                    authenticated_at: rfc3339(&authenticated_at),
                    session_id,
                    expires_at,
                })
            }
            Ok(WireVerification::Rejected) => Ok(Verification::Rejected),
            Err(_) => Err(malformed()),
        },
        RpcCodec::Protobuf => {
            let extended =
                rpc_pb::FactorVerificationResponse::decode(bytes).map_err(|_| malformed())?;
            if extended.authenticated.is_some() && extended.rejected.is_some() {
                return Err(malformed());
            }
            factors::check_verified_method(
                extended
                    .authenticated
                    .as_ref()
                    .and_then(|a| a.session.as_ref())
                    .and_then(|s| s.second_factor.as_deref()),
            )?;
            let pb = rpc_pb::VerifyCredentialResponse::decode(bytes).map_err(|_| malformed())?;
            use rpc_pb::verify_credential_response::Outcome;
            match pb.outcome.ok_or_else(malformed)? {
                Outcome::Authenticated(auth) => {
                    let subject = auth.subject.ok_or_else(malformed)?;
                    let echoed = match auth.session.as_ref().and_then(|s| s.purpose) {
                        Some(raw) => Some(decode_proto_purpose(raw).ok_or_else(malformed)?),
                        None => None,
                    };
                    if !purpose.confirmed_by(echoed) {
                        return Err(CallError::Unavailable(Failure::PurposeUnconfirmed));
                    }
                    let session_id = auth
                        .session
                        .as_ref()
                        .and_then(|facts| Uuid::try_parse(&facts.id).ok());
                    let expires_at = auth
                        .session
                        .as_ref()
                        .and_then(|s| rfc3339(&s.expires_at_rfc3339));
                    if !purpose.facts_fit(&subject.authority, &subject.id, session_id, expires_at) {
                        return Err(malformed());
                    }
                    Ok(Verification::Authenticated {
                        authority: subject.authority,
                        subject: subject.id,
                        authenticated_at: rfc3339(&auth.authenticated_at_rfc3339),
                        session_id,
                        expires_at,
                    })
                }
                Outcome::Rejected(rej) => {
                    if let Some(raw) = rej.reason
                        && matches!(
                            rpc_pb::CredentialRejection::try_from(raw),
                            Ok(rpc_pb::CredentialRejection::Unspecified) | Err(_)
                        )
                    {
                        return Err(malformed());
                    }
                    Ok(Verification::Rejected)
                }
            }
        }
    }
}

fn decode_challenge(media: Option<RpcCodec>, bytes: &[u8]) -> Result<IssuedChallenge, CallError> {
    let malformed = || CallError::Unavailable(Failure::MalformedResponse);
    match media.ok_or_else(malformed)? {
        RpcCodec::Json => serde_json::from_slice::<WireChallenge>(bytes)
            .map(|wire| IssuedChallenge {
                handle: wire.challenge,
                expires_at: wire.expires_at,
            })
            .map_err(|_| malformed()),
        RpcCodec::Protobuf => {
            let pb = rpc_pb::ChallengeIssuedResponse::decode(bytes).map_err(|_| malformed())?;
            let expires_at = rfc3339(&pb.expires_at_rfc3339).ok_or_else(malformed)?;
            Ok(IssuedChallenge {
                handle: pb.challenge,
                expires_at,
            })
        }
    }
}

fn decode_capabilities(media: Option<RpcCodec>, bytes: &[u8]) -> Result<Authority, CallError> {
    let malformed = || CallError::Unavailable(Failure::MalformedResponse);
    match media.ok_or_else(malformed)? {
        RpcCodec::Json => match serde_json::from_slice::<WireCapabilities>(bytes) {
            Ok(caps) if caps.contract == "vink.identity.v1" => Ok(match caps.authority {
                WireAvailability::Available => Authority::Available,
                WireAvailability::NotConfigured => Authority::NotConfigured,
            }),
            _ => Err(malformed()),
        },
        RpcCodec::Protobuf => {
            let pb = rpc_pb::CapabilitiesResponse::decode(bytes).map_err(|_| malformed())?;
            if pb.contract != "vink.identity.v1" {
                return Err(malformed());
            }
            match rpc_pb::Availability::try_from(pb.authority) {
                Ok(rpc_pb::Availability::Available) => Ok(Authority::Available),
                Ok(rpc_pb::Availability::NotConfigured) => Ok(Authority::NotConfigured),
                Ok(rpc_pb::Availability::Unspecified) | Err(_) => Err(malformed()),
            }
        }
    }
}

fn wire_issued_session_from_proto(pb: rpc_pb::IssuedSession) -> Option<WireIssuedSession> {
    let expires_at = rfc3339(&pb.expires_at_rfc3339)?;
    let purpose = match rpc_pb::SessionPurpose::try_from(pb.purpose) {
        Ok(rpc_pb::SessionPurpose::Product) => Some("product".to_owned()),
        Ok(rpc_pb::SessionPurpose::Staff) => Some("staff".to_owned()),
        Ok(rpc_pb::SessionPurpose::Unspecified) => None,
        // No session is ever issued for `automation`: such an answer is outside the contract.
        Ok(rpc_pb::SessionPurpose::Automation) | Err(_) => return None,
    };
    Some(WireIssuedSession {
        credential: pb.credential,
        expires_at,
        purpose,
    })
}

fn wire_sign_in_from_proto(pb: rpc_pb::SignInResponse) -> Option<WireSignIn> {
    use rpc_pb::sign_in_response::Outcome;
    match pb.outcome? {
        Outcome::Authenticated(auth) => {
            let subject = auth.subject?;
            let session = wire_issued_session_from_proto(auth.session?)?;
            let mut factors = Vec::with_capacity(auth.factors.len());
            for raw in auth.factors {
                let name = match rpc_pb::AuthenticationFactor::try_from(raw) {
                    Ok(rpc_pb::AuthenticationFactor::Password) => "password",
                    Ok(rpc_pb::AuthenticationFactor::EmailCode) => "email_code",
                    Ok(rpc_pb::AuthenticationFactor::Unspecified) | Err(_) => return None,
                };
                factors.push(name.to_owned());
            }
            Some(WireSignIn::Authenticated {
                subject: WireSubject {
                    authority: subject.authority,
                    id: subject.id,
                },
                session,
                factors,
            })
        }
        Outcome::Rejected(rej) => {
            let reason = match rpc_pb::ChallengeRejection::try_from(rej.reason) {
                Ok(rpc_pb::ChallengeRejection::InvalidCode) => "invalid_code",
                Ok(rpc_pb::ChallengeRejection::ChallengeClosed) => "challenge_closed",
                Ok(rpc_pb::ChallengeRejection::AccountDisabled) => "account_disabled",
                _ => return None,
            };
            Some(WireSignIn::Rejected {
                reason: reason.to_owned(),
            })
        }
        Outcome::RegistrationRequired(reg) => Some(WireSignIn::RegistrationRequired {
            registration_token: reg.registration_token,
            email: reg.email,
            expires_at: rfc3339(&reg.expires_at_rfc3339)?,
        }),
    }
}

fn wire_verify_registration_from_proto(
    pb: rpc_pb::VerifyRegistrationResponse,
) -> Option<WireVerifyRegistration> {
    use rpc_pb::verify_registration_response::Outcome;
    match pb.outcome? {
        Outcome::Verified(v) => Some(WireVerifyRegistration::Verified {
            registration_token: v.registration_token,
            email: v.email,
            expires_at: rfc3339(&v.expires_at_rfc3339)?,
        }),
        Outcome::AlreadyRegistered(_) => Some(WireVerifyRegistration::AlreadyRegistered),
        Outcome::Rejected(rej) => {
            let reason = match rpc_pb::ChallengeRejection::try_from(rej.reason) {
                Ok(rpc_pb::ChallengeRejection::InvalidCode) => "invalid_code",
                Ok(rpc_pb::ChallengeRejection::ChallengeClosed) => "challenge_closed",
                _ => return None,
            };
            Some(WireVerifyRegistration::Rejected {
                reason: reason.to_owned(),
            })
        }
    }
}

fn wire_password_register_from_proto(
    pb: rpc_pb::RegisterPasswordResponse,
) -> Option<WirePasswordRegister> {
    use rpc_pb::register_password_response::Outcome;
    match pb.outcome? {
        Outcome::Authenticated(auth) => {
            let subject = auth.subject?;
            let session = wire_issued_session_from_proto(auth.session?)?;
            Some(WirePasswordRegister::Authenticated {
                subject: WireSubject {
                    authority: subject.authority,
                    id: subject.id,
                },
                session,
            })
        }
        Outcome::Rejected(rej) => {
            let reason = match rpc_pb::RegisterPasswordRejection::try_from(rej.reason) {
                Ok(rpc_pb::RegisterPasswordRejection::UsernameTaken) => "username_taken",
                Ok(rpc_pb::RegisterPasswordRejection::RegistrationSessionExpired) => {
                    "registration_session_expired"
                }
                Ok(rpc_pb::RegisterPasswordRejection::EmailAlreadyRegistered) => {
                    "email_already_registered"
                }
                _ => return None,
            };
            Some(WirePasswordRegister::Rejected {
                reason: reason.to_owned(),
            })
        }
    }
}

fn decode_password_sign_in(media: Option<RpcCodec>, bytes: Bytes) -> Option<WirePasswordSignIn> {
    match media? {
        RpcCodec::Json => serde_json::from_slice::<WirePasswordSignIn>(&bytes).ok(),
        RpcCodec::Protobuf => {
            let pb = rpc_pb::SignInPasswordResponse::decode(bytes).ok()?;
            use rpc_pb::sign_in_password_response::Outcome;
            match pb.outcome? {
                Outcome::Authenticated(auth) => {
                    let subject = auth.subject?;
                    let session = wire_issued_session_from_proto(auth.session?)?;
                    Some(WirePasswordSignIn::Authenticated {
                        subject: WireSubject {
                            authority: subject.authority,
                            id: subject.id,
                        },
                        session,
                    })
                }
                Outcome::SecondFactorRequired(sf) => {
                    let expires_at = rfc3339(&sf.expires_at_rfc3339)?;
                    Some(WirePasswordSignIn::SecondFactorRequired {
                        challenge: sf.challenge,
                        expires_at,
                    })
                }
                Outcome::Rejected(rej) => {
                    let reason = match rpc_pb::SignInPasswordRejection::try_from(rej.reason) {
                        Ok(rpc_pb::SignInPasswordRejection::InvalidCredentials) => {
                            "invalid_credentials"
                        }
                        Ok(rpc_pb::SignInPasswordRejection::AccountDisabled) => "account_disabled",
                        _ => return None,
                    };
                    Some(WirePasswordSignIn::Rejected {
                        reason: reason.to_owned(),
                    })
                }
            }
        }
    }
}

/// Matches Identity's non-empty, byte-bounded wire fields. Identity applies the credential policy.
fn fits_wire_field(value: &str, max_bytes: usize) -> bool {
    (1..=max_bytes).contains(&value.len())
}

fn error_code(media: Option<RpcCodec>, bytes: &[u8]) -> String {
    match media {
        Some(RpcCodec::Json) => serde_json::from_slice::<WireError>(bytes)
            .map(|error| error.error.code)
            .unwrap_or_default(),
        Some(RpcCodec::Protobuf) => rpc_pb::ErrorEnvelope::decode(bytes)
            .ok()
            .and_then(|env| env.error.map(|e| e.code))
            .unwrap_or_default(),
        None => String::new(),
    }
}

/// Error answers by status and `code`; anything outside the contract is malformed.
fn error_for(status: StatusCode, media: Option<RpcCodec>, bytes: &[u8]) -> CallError {
    let code = error_code(media, bytes);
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
    fn account_days_require_the_complete_ordered_window() {
        use crate::domain::analytics::period::DayRange;
        use time::macros::date;
        let range = DayRange::new(date!(2026 - 12 - 01), date!(2026 - 12 - 03)).unwrap();
        for (codec, file) in [
            (RpcCodec::Json, "accounts_created.json"),
            (RpcCodec::Protobuf, "accounts_created.pb"),
        ] {
            let bytes = fixture(file);
            assert_eq!(
                statistics::decode(range, codec, &bytes),
                Some(vec![1, 2, 0])
            );
            assert_eq!(
                statistics::decode(range.previous().unwrap(), codec, &bytes),
                None
            );
            assert_eq!(
                statistics::decode(range, codec, &bytes[..bytes.len() / 2]),
                None
            );
        }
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
    fn staff_member_emails_decode_fixtures_and_redact_debug() {
        let json = fixture("staff.members.emails.response.json");
        let pb = fixture("staff.members.emails.response.pb");
        let from_json = decode_staff_member_emails(Some(RpcCodec::Json), &json).unwrap();
        let from_pb = decode_staff_member_emails(Some(RpcCodec::Protobuf), &pb).unwrap();
        assert_eq!(from_json, from_pb);
        assert_eq!(
            from_json.get("11111111-1111-4111-8111-111111111111"),
            Some(&StaffIdentityEmail::Verified("staff@example.test".into()))
        );
        assert_eq!(
            from_json.get("22222222-2222-4222-8222-222222222222"),
            Some(&StaffIdentityEmail::Absent)
        );
        assert_eq!(
            from_json.get("33333333-3333-4333-8333-333333333333"),
            Some(&StaffIdentityEmail::Deleted)
        );
        let debug = format!("{from_json:?}");
        assert!(!debug.contains("staff@example.test"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");

        // Fail closed on inconsistent status/address combinations.
        let bad_verified = br#"{"items":[{"subject_id":"a","status":"verified"}]}"#;
        assert!(decode_staff_member_emails(Some(RpcCodec::Json), bad_verified).is_none());
        let bad_absent =
            br#"{"items":[{"subject_id":"a","status":"absent","verified_email":"x@example.test"}]}"#;
        assert!(decode_staff_member_emails(Some(RpcCodec::Json), bad_absent).is_none());
        let bad_pb = rpc_pb::StaffMemberEmailsResponse {
            items: vec![rpc_pb::StaffMemberEmailEntry {
                subject_id: "a".into(),
                status: rpc_pb::StaffMemberEmailStatus::Unspecified as i32,
                verified_email: None,
            }],
        }
        .encode_to_vec();
        assert!(decode_staff_member_emails(Some(RpcCodec::Protobuf), &bad_pb).is_none());
    }

    #[tokio::test]
    async fn staff_member_emails_allow_a_full_page_of_long_addresses_in_both_codecs() {
        use axum::{Json, response::IntoResponse, routing::post};
        use std::os::unix::fs::MetadataExt;

        let socket = PathBuf::from(format!("/tmp/vink-{}.sock", Uuid::new_v4().simple()));
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let owner = std::fs::metadata(&socket).unwrap().uid();
        let subjects: Vec<_> = (0..100).map(|_| Uuid::now_v7().to_string()).collect();
        let ids = subjects.clone();
        let peer = axum::Router::new().route(
            STAFF_EMAILS_PATH,
            post(move |headers: HeaderMap| {
                let ids = ids.clone();
                async move {
                    let address = |i: usize| {
                        format!(
                            "{i:064}@{}.{}.{}.test",
                            "b".repeat(63),
                            "c".repeat(63),
                            "d".repeat(56)
                        )
                    };
                    if headers[header::CONTENT_TYPE] == "application/json" {
                        let items = ids.iter().enumerate().map(|(i,id)| serde_json::json!({
                        "subject_id":id, "status":"verified", "verified_email":address(i)
                    })).collect::<Vec<_>>();
                        return Json(serde_json::json!({"items":items})).into_response();
                    }
                    let reply = rpc_pb::StaffMemberEmailsResponse {
                        items: ids
                            .into_iter()
                            .enumerate()
                            .map(|(i, subject_id)| rpc_pb::StaffMemberEmailEntry {
                                subject_id,
                                status: rpc_pb::StaffMemberEmailStatus::Verified as i32,
                                verified_email: Some(address(i)),
                            })
                            .collect(),
                    };
                    assert!(!format!("{reply:?}").contains(".test"));
                    (
                        [(header::CONTENT_TYPE, "application/protobuf")],
                        reply.encode_to_vec(),
                    )
                        .into_response()
                }
            }),
        );
        let server = tokio::spawn(async move { axum::serve(listener, peer).await });
        for codec in [RpcCodec::Json, RpcCodec::Protobuf] {
            let client = IdentityClient::new(socket.clone(), owner).with_codec(codec);
            let batch = client
                .staff_member_emails("fixture", &subjects)
                .await
                .unwrap();
            assert_eq!(batch.len(), 100);
            assert!(batch.values().all(|result| matches!(result, StaffIdentityEmail::Verified(address) if address.len() == 254)));
        }
        server.abort();
        std::fs::remove_file(socket).unwrap();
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
            assert_eq!(error_code(Some(RpcCodec::Json), &fixture(name)), code);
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
            assert_eq!(error_code(Some(RpcCodec::Json), &fixture(name)), code);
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
            assert_eq!(error_code(Some(RpcCodec::Json), &fixture(name)), code);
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
            assert_eq!(
                error_for(status, Some(RpcCodec::Json), &fixture(name)),
                expected,
                "{name}"
            );
        }
        // A 501 that is not the contract's code is not mistaken for "no authority".
        assert_eq!(
            error_for(
                StatusCode::NOT_IMPLEMENTED,
                Some(RpcCodec::Json),
                b"<html>proxy</html>"
            ),
            CallError::Unavailable(Failure::MalformedResponse)
        );
        // Unknown media type never falls back to JSON.
        assert_eq!(
            error_for(StatusCode::NOT_IMPLEMENTED, None, b"{}"),
            CallError::Unavailable(Failure::MalformedResponse)
        );
    }

    #[test]
    fn pb_provider_fixtures_decode_into_the_app_representation() {
        let caps =
            rpc_pb::CapabilitiesResponse::decode(fixture("capabilities.native.pb").as_slice())
                .unwrap();
        assert_eq!(caps.contract, "vink.identity.v1");
        assert_eq!(caps.authority, rpc_pb::Availability::Available as i32);

        let verify = decode_verification(
            SessionPurpose::Staff,
            Some(RpcCodec::Protobuf),
            &fixture("verify.authenticated.staff.pb"),
        )
        .unwrap();
        assert!(matches!(
            verify,
            Verification::Authenticated {
                authenticated_at: Some(_),
                expires_at: Some(_),
                ..
            }
        ));

        let rej = decode_verification(
            SessionPurpose::Staff,
            Some(RpcCodec::Protobuf),
            &fixture("verify.rejected.wrong_purpose.pb"),
        )
        .unwrap();
        assert_eq!(rej, Verification::Rejected);

        let sign_in_pb =
            rpc_pb::SignInResponse::decode(fixture("sign_in.authenticated.staff.pb").as_slice())
                .unwrap();
        match wire_sign_in_from_proto(sign_in_pb).unwrap() {
            WireSignIn::Authenticated {
                session, factors, ..
            } => {
                assert_eq!(session.purpose.as_deref(), Some("staff"));
                assert_eq!(factors, ["password", "email_code"]);
            }
            other => panic!("{other:?}"),
        }

        let reg_pb = rpc_pb::RegisterPasswordResponse::decode(
            fixture("password.register.authenticated.pb").as_slice(),
        )
        .unwrap();
        assert!(matches!(
            wire_password_register_from_proto(reg_pb).unwrap(),
            WirePasswordRegister::Authenticated { .. }
        ));

        assert!(matches!(
            decode_password_sign_in(
                Some(RpcCodec::Protobuf),
                Bytes::from(fixture("password.sign_in.second_factor.staff.pb")),
            )
            .unwrap(),
            WirePasswordSignIn::SecondFactorRequired { .. }
        ));

        assert_eq!(
            error_for(
                StatusCode::UNAUTHORIZED,
                Some(RpcCodec::Protobuf),
                &fixture("error.caller_unauthenticated.pb"),
            ),
            CallError::Unavailable(Failure::CallerRefused)
        );
        assert_eq!(
            error_for(
                StatusCode::NOT_IMPLEMENTED,
                Some(RpcCodec::Protobuf),
                &fixture("error.authority_not_configured.pb"),
            ),
            CallError::NoAuthority
        );
        assert_eq!(
            error_for(
                StatusCode::SERVICE_UNAVAILABLE,
                Some(RpcCodec::Protobuf),
                &fixture("error.deadline_exceeded.pb"),
            ),
            CallError::Unavailable(Failure::DependencyUnavailable)
        );
        // Corrupt protobuf error payload never falls back to JSON
        assert_eq!(
            error_for(StatusCode::NOT_IMPLEMENTED, Some(RpcCodec::Protobuf), b"{}"),
            CallError::Unavailable(Failure::MalformedResponse)
        );
    }

    /// #1279: an automation answer is used only when it confirms the purpose and carries the
    /// token's own facts, the same on both codecs.
    /// #1357: an Identity from before this change refuses unknown fields, null included, so a
    /// username sign-in must keep its old JSON body.
    #[test]
    fn a_json_proof_carries_only_the_identifier_it_has() {
        for (identifier, expected) in [
            (
                LoginIdentifier::Username("tac_gia".into()),
                serde_json::json!({"password": "p", "username": "tac_gia"}),
            ),
            (
                LoginIdentifier::Email("a@vi-du.vn".into()),
                serde_json::json!({"password": "p", "email": "a@vi-du.vn"}),
            ),
        ] {
            let mut body = serde_json::json!({"password": "p"});
            identifier.name_in(&mut body);
            assert_eq!(body, expected);
            assert!(identifier.fits_wire());
        }
        for (identifier, bound) in [
            (LoginIdentifier::Email as fn(String) -> LoginIdentifier, 254),
            (LoginIdentifier::Username, 64),
        ] {
            assert!(identifier("x".repeat(bound)).fits_wire());
            assert!(!identifier("x".repeat(bound + 1)).fits_wire());
            assert!(!identifier(String::new()).fits_wire());
        }
    }

    #[test]
    fn automation_verification_needs_a_confirmed_and_complete_answer() {
        use SessionPurpose::{Automation, Product, Staff};
        let json = fixture("verify.authenticated.automation.json");
        let pb = fixture("verify.authenticated.automation.pb");
        let decoded = decode_verification(Automation, Some(RpcCodec::Json), &json).unwrap();
        assert_eq!(
            decode_verification(Automation, Some(RpcCodec::Protobuf), &pb).unwrap(),
            decoded
        );
        assert!(matches!(
            &decoded,
            Verification::Authenticated {
                authority,
                expires_at: Some(_),
                session_id: Some(_),
                ..
            } if authority == AUTOMATION_AUTHORITY
        ));
        // A program's answer is never a person's.
        for purpose in [Product, Staff] {
            assert_eq!(
                decode_verification(purpose, Some(RpcCodec::Json), &json),
                Err(CallError::Unavailable(Failure::PurposeUnconfirmed)),
                "{purpose:?}"
            );
        }

        let whole: serde_json::Value = serde_json::from_slice(&json).unwrap();
        let decode = |value: &serde_json::Value| {
            decode_verification(
                Automation,
                Some(RpcCodec::Json),
                &serde_json::to_vec(value).unwrap(),
            )
        };
        // An Identity that predates purposes states none: nothing is granted.
        let mut unconfirmed = whole.clone();
        unconfirmed["session"]
            .as_object_mut()
            .unwrap()
            .remove("purpose");
        let mut absent = whole.clone();
        absent.as_object_mut().unwrap().remove("session");
        for value in [unconfirmed, absent] {
            assert_eq!(
                decode(&value),
                Err(CallError::Unavailable(Failure::PurposeUnconfirmed))
            );
        }
        for (field, key) in [
            ("session", "expires_at"),
            ("session", "id"),
            ("subject", "id"),
        ] {
            let mut partial = whole.clone();
            partial[field].as_object_mut().unwrap().remove(key);
            assert_eq!(
                decode(&partial),
                Err(CallError::Unavailable(Failure::MalformedResponse)),
                "{key}"
            );
        }
        let mut person = whole.clone();
        person["subject"]["authority"] = "vink-identity".into();
        assert_eq!(
            decode(&person),
            Err(CallError::Unavailable(Failure::MalformedResponse))
        );
        for invalid in ["", "not-a-uuid", "00000000-0000-0000-0000-000000000000"] {
            let mut partial = whole.clone();
            partial["subject"]["id"] = invalid.into();
            assert_eq!(
                decode(&partial),
                Err(CallError::Unavailable(Failure::MalformedResponse))
            );
        }
        let mut partial = rpc_pb::VerifyCredentialResponse::decode(pb.as_slice()).unwrap();
        let Some(rpc_pb::verify_credential_response::Outcome::Authenticated(auth)) =
            &mut partial.outcome
        else {
            panic!("expected authenticated fixture")
        };
        auth.subject.as_mut().unwrap().id.clear();
        assert_eq!(
            decode_verification(
                Automation,
                Some(RpcCodec::Protobuf),
                &partial.encode_to_vec()
            ),
            Err(CallError::Unavailable(Failure::MalformedResponse))
        );
        // An Identity older than #1279 refuses the unknown purpose: unavailable, not a pass.
        for (codec, file) in [
            (RpcCodec::Json, "error.malformed_request.json"),
            (RpcCodec::Protobuf, "error.malformed_request.pb"),
        ] {
            assert_eq!(
                error_for(StatusCode::BAD_REQUEST, Some(codec), &fixture(file)),
                CallError::Unavailable(Failure::UnexpectedStatus)
            );
        }

        assert_eq!(
            Automation.body(serde_json::json!({}))["purpose"],
            "automation"
        );
        assert_eq!(
            Automation.proto_opt(),
            Some(rpc_pb::SessionPurpose::Automation as i32)
        );
    }

    #[tokio::test]
    async fn automation_authority_cannot_claim_a_human_purpose() {
        let client = IdentityClient::new("unused.sock".into(), 0);
        for purpose in [SessionPurpose::Product, SessionPurpose::Staff] {
            let mut answer: serde_json::Value =
                serde_json::from_slice(&fixture("verify.authenticated.automation.json")).unwrap();
            answer["session"]["purpose"] = purpose.as_str().into();
            let malformed = CallError::Unavailable(Failure::MalformedResponse);
            assert_eq!(
                decode_verification(
                    purpose,
                    Some(RpcCodec::Json),
                    &serde_json::to_vec(&answer).unwrap()
                ),
                Err(malformed)
            );
            let subject = serde_json::from_value(answer["subject"].clone()).unwrap();
            let issued = WireIssuedSession {
                credential: "opaque".into(),
                expires_at: time::macros::datetime!(2027-01-24 09:00:00 UTC),
                purpose: Some(purpose.as_str().into()),
            };
            assert_eq!(
                client
                    .accept_issued(purpose, subject, issued)
                    .await
                    .unwrap_err(),
                malformed
            );
        }
    }

    #[tokio::test]
    async fn automation_is_verification_only_and_legacy_product_still_skips_the_echo() {
        use SessionPurpose::{Automation, Product, Staff};
        let refused = CallError::Unavailable(Failure::PurposeUnconfirmed);
        for (codec, suffix) in [(RpcCodec::Json, "json"), (RpcCodec::Protobuf, "pb")] {
            let client = IdentityClient::new("unused.sock".into(), 0).with_codec(codec);
            assert_eq!(client.revoke_for("opaque", Automation).await, Err(refused));
            assert_eq!(
                client
                    .complete_sign_in_for("handle", "000000", Automation, None)
                    .await
                    .unwrap_err(),
                refused
            );
            assert_eq!(
                client
                    .password_sign_in(
                        &LoginIdentifier::Username("user".into()),
                        "password",
                        Automation
                    )
                    .await
                    .unwrap_err(),
                PasswordLoginError::Call(refused)
            );
            let legacy = fixture(&format!("verify.authenticated.{suffix}"));
            assert!(matches!(decode_verification(Product, Some(codec), &legacy),
                Ok(Verification::Authenticated {authority, ..}) if authority == "test-fixture"));
            for purpose in [Staff, Automation] {
                assert_eq!(
                    decode_verification(purpose, Some(codec), &legacy),
                    Err(refused)
                );
            }
        }
    }

    #[tokio::test]
    async fn real_unix_socket_exercises_protobuf_default_json_rollback_wrong_uid_timeout_and_mfa() {
        use axum::{body::Bytes, extract::Request, http::header, response::IntoResponse, routing};
        use std::os::unix::fs::MetadataExt;
        use std::sync::{
            Arc,
            atomic::{AtomicBool, AtomicUsize, Ordering},
        };

        let dir = std::env::temp_dir().join(format!("vink-id-cli-{}", Uuid::now_v7().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("id.sock");
        let listener = tokio::net::UnixListener::bind(&sock).unwrap();
        let owner = std::fs::metadata(&sock).unwrap().uid();

        let requests_seen = Arc::new(AtomicUsize::new(0));
        let stall = Arc::new(AtomicBool::new(false));
        let corrupt = Arc::new(AtomicBool::new(false));
        let missing_staff_purpose = Arc::new(AtomicBool::new(false));
        let revoked_calls = Arc::new(AtomicUsize::new(0));

        let seen_cap = requests_seen.clone();
        let seen_ver = requests_seen.clone();
        let stall_c = stall.clone();
        let corrupt_c = corrupt.clone();
        let purpose_c = missing_staff_purpose.clone();
        let revoke_c = revoked_calls.clone();

        let app =
            axum::Router::new()
                .route(
                    "/identity/v1/capabilities",
                    routing::get(move |req: Request| {
                        let seen_c = seen_cap.clone();
                        async move {
                            seen_c.fetch_add(1, Ordering::SeqCst);
                            let accept = req
                                .headers()
                                .get(header::ACCEPT)
                                .and_then(|v| v.to_str().ok())
                                .unwrap_or("");
                            if accept == "application/protobuf" {
                                (
                                    [(header::CONTENT_TYPE, "application/protobuf")],
                                    Bytes::from(fixture("capabilities.native.pb")),
                                )
                                    .into_response()
                            } else {
                                (
                                    [(header::CONTENT_TYPE, "application/json")],
                                    Bytes::from(fixture("capabilities.native.json")),
                                )
                                    .into_response()
                            }
                        }
                    }),
                )
                .route(
                    "/identity/v1/verify-credential",
                    routing::post(move |req: Request| {
                        let seen_c = seen_ver.clone();
                        let stall_c = stall_c.clone();
                        let corrupt_c = corrupt_c.clone();
                        async move {
                            seen_c.fetch_add(1, Ordering::SeqCst);
                            if stall_c.load(Ordering::SeqCst) {
                                tokio::time::sleep(Duration::from_millis(300)).await;
                            }
                            if corrupt_c.load(Ordering::SeqCst) {
                                return (
                                    [(header::CONTENT_TYPE, "application/protobuf")],
                                    Bytes::from_static(b"\xff\xff\xff"),
                                )
                                    .into_response();
                            }
                            let ct = req
                                .headers()
                                .get(header::CONTENT_TYPE)
                                .and_then(|v| v.to_str().ok())
                                .unwrap_or("")
                                .to_owned();
                            let body = axum::body::to_bytes(req.into_body(), 8192).await.unwrap();
                            if ct == "application/protobuf" {
                                let pb = rpc_pb::VerifyCredentialRequest::decode(body).unwrap();
                                assert!(pb.credential.is_some());
                                (
                                    [(header::CONTENT_TYPE, "application/protobuf")],
                                    Bytes::from(fixture("verify.authenticated.staff.pb")),
                                )
                                    .into_response()
                            } else {
                                let _: serde_json::Value = serde_json::from_slice(&body).unwrap();
                                (
                                    [(header::CONTENT_TYPE, "application/json")],
                                    Bytes::from(fixture("verify.authenticated.staff.json")),
                                )
                                    .into_response()
                            }
                        }
                    }),
                )
                .route(
                    "/identity/v1/sign-in/complete",
                    routing::post(move |_req: Request| {
                        let purpose_c = purpose_c.clone();
                        async move {
                            let mut pb = rpc_pb::SignInResponse::decode(
                                fixture("sign_in.authenticated.staff.pb").as_slice(),
                            )
                            .unwrap();
                            if purpose_c.load(Ordering::SeqCst)
                                && let Some(rpc_pb::sign_in_response::Outcome::Authenticated(
                                    ref mut a,
                                )) = pb.outcome
                                && let Some(ref mut s) = a.session
                            {
                                s.purpose = rpc_pb::SessionPurpose::Product as i32;
                            }
                            (
                                [(header::CONTENT_TYPE, "application/protobuf")],
                                pb.encode_to_vec(),
                            )
                                .into_response()
                        }
                    }),
                )
                .route(
                    "/identity/v1/sessions/revoke",
                    routing::post(move |req: Request| {
                        let revoke_c = revoke_c.clone();
                        async move {
                            revoke_c.fetch_add(1, Ordering::SeqCst);
                            assert_eq!(
                                req.headers().get(header::CONTENT_TYPE).unwrap(),
                                "application/protobuf"
                            );
                            (
                                [(header::CONTENT_TYPE, "application/protobuf")],
                                rpc_pb::RevokeSessionResponse { revoked: true }.encode_to_vec(),
                            )
                                .into_response()
                        }
                    }),
                );
        let server = tokio::spawn(async move { axum::serve(listener, app).await });

        // Answered calls get the production deadline: a cold first connection on a busy CI host
        // exceeded 120 ms (#1022). Only the stalled step below needs a short deadline.
        const SHORT: Duration = Duration::from_millis(120);

        // 1. Default client uses Protobuf
        let pb_client = IdentityClient::with_timeout(sock.clone(), owner, CALL_TIMEOUT);
        assert_eq!(pb_client.codec(), RpcCodec::Protobuf);
        assert_eq!(pb_client.authority().await.unwrap(), Authority::Available);
        assert!(matches!(
            pb_client
                .verify_for("vink_t1_staff_fixture", SessionPurpose::Staff)
                .await
                .unwrap(),
            Verification::Authenticated { .. }
        ));

        // 2. Rollback client uses JSON
        let json_client = pb_client.clone().with_codec(RpcCodec::Json);
        assert_eq!(json_client.authority().await.unwrap(), Authority::Available);
        assert!(matches!(
            json_client
                .verify_for("vink_t1_staff_fixture", SessionPurpose::Staff)
                .await
                .unwrap(),
            Verification::Authenticated { .. }
        ));

        // 3. Wrong server UID checks SO_PEERCRED BEFORE sending any request/credential
        let before_wrong_uid = requests_seen.load(Ordering::SeqCst);
        let wrong_uid = IdentityClient::with_timeout(sock.clone(), owner.wrapping_add(1), SHORT);
        assert_eq!(
            wrong_uid.verify("vink_t1_secret_never_sent").await,
            Err(CallError::Unavailable(Failure::ServerIdentity))
        );
        assert_eq!(requests_seen.load(Ordering::SeqCst), before_wrong_uid);

        // 4. Corrupt protobuf response fails closed
        corrupt.store(true, Ordering::SeqCst);
        assert_eq!(
            pb_client
                .verify_for("vink_t1_staff_fixture", SessionPurpose::Staff)
                .await,
            Err(CallError::Unavailable(Failure::MalformedResponse))
        );
        corrupt.store(false, Ordering::SeqCst);

        // 5. Purpose mismatch on Staff sign-in triggers automatic revoke and PurposeUnconfirmed
        missing_staff_purpose.store(true, Ordering::SeqCst);
        assert_eq!(
            pb_client.complete_staff_sign_in("handle", "123456").await,
            Err(CallError::Unavailable(Failure::PurposeUnconfirmed))
        );
        assert_eq!(revoked_calls.load(Ordering::SeqCst), 1);
        missing_staff_purpose.store(false, Ordering::SeqCst);

        // 6. Stalled server triggers Timeout. A late deadline only delays this failure, so a
        // short one cannot flake here.
        stall.store(true, Ordering::SeqCst);
        let impatient = IdentityClient::with_timeout(sock.clone(), owner, SHORT);
        assert_eq!(
            impatient
                .verify_for("vink_t1_staff_fixture", SessionPurpose::Staff)
                .await,
            Err(CallError::Unavailable(Failure::Timeout))
        );
        stall.store(false, Ordering::SeqCst);

        // 7. Closed server -> Connect failure
        server.abort();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            pb_client.authority().await,
            Err(CallError::Unavailable(Failure::Connect))
        );
    }
}
