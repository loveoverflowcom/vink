//! Canonical wire types of the private Identity contract v1, owned by this service. The text and
//! fixtures live in `contracts/rpc/v1/`; consumers keep their own representation and never import
//! this crate. Messages are fixed strings: nothing a caller sends is echoed back or logged.

use std::fmt;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

/// Replayable receipt. The stable operation ID links the two database commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountDeletion {
    pub account_id: uuid::Uuid,
    pub operation_id: uuid::Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub accepted_at: OffsetDateTime,
}

pub const CONTRACT: &str = "vink.identity.v1";
/// Largest request body accepted by RPCs without a password field.
pub const MAX_BODY_BYTES: usize = 8 * 1024;
/// Longest credential accepted, in bytes.
pub const MAX_CREDENTIAL_BYTES: usize = 4096;
/// Longest raw password field accepted, in bytes: the O-12@r5 input bound
/// ([`crate::password::MAX_PASSWORD_INPUT_BYTES`]). New password policy is decided
/// by `Password::parse`, never by this transport bound.
pub const MAX_PASSWORD_FIELD_BYTES: usize = crate::password::MAX_PASSWORD_INPUT_BYTES;
/// Email identifier of a password proof: the longest address [`crate::email_code::EmailAddress`]
/// accepts.
pub const MAX_EMAIL_FIELD_BYTES: usize = 254;
/// Allow six JSON bytes per raw password byte (e.g. a control character), plus credential,
/// challenge and envelope. Keep the smaller existing body limit on the other RPCs.
pub const MAX_PASSWORD_BODY_BYTES: usize = 32 * 1024;

/// The session purpose (#744) is credential policy owned by [`crate::credential`]; it is part of
/// this wire contract as a snake_case string (`product` | `staff`).
pub use crate::credential::SessionPurpose;

/// What a verification asks a credential to be: a session of one [`SessionPurpose`], or a
/// program's automation token (#1279). Sign-in and revocation take [`SessionPurpose`] only, so no
/// session can be issued or logged out as `automation`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialPurpose {
    #[default]
    Product,
    Staff,
    Automation,
}

impl CredentialPurpose {
    /// The session purpose asked for; `None` for `automation`, which names no session.
    pub const fn session(self) -> Option<SessionPurpose> {
        match self {
            Self::Product => Some(SessionPurpose::Product),
            Self::Staff => Some(SessionPurpose::Staff),
            Self::Automation => None,
        }
    }
}

impl From<SessionPurpose> for CredentialPurpose {
    fn from(purpose: SessionPurpose) -> Self {
        match purpose {
            SessionPurpose::Product => Self::Product,
            SessionPurpose::Staff => Self::Staff,
        }
    }
}

/// Body of `POST /identity/v1/verify-credential`. Unknown fields, such as a caller-chosen
/// `subject`, are rejected rather than ignored. `purpose` (added within v1) is what the caller
/// verifies for; absent is `product`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerifyCredentialRequest {
    pub credential: Credential,
    #[serde(default)]
    pub purpose: CredentialPurpose,
}

/// An opaque credential an end user presented to the caller (for example a session token issued
/// by the future authority). Never logged, echoed or printed by `Debug`.
#[derive(Deserialize)]
#[serde(try_from = "String")]
pub struct Credential(String);

impl TryFrom<String> for Credential {
    type Error = &'static str;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        if raw.is_empty() {
            Err("credential is empty")
        } else if raw.len() > MAX_CREDENTIAL_BYTES {
            Err("credential is too long")
        } else {
            Ok(Self(raw))
        }
    }
}

impl Credential {
    /// The raw value, for the authority adapter only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Credential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Credential(<redacted>)")
    }
}

/// A decision the authority made about one credential.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum VerifyCredentialResponse {
    /// An authentication fact: who the authority says presented the credential, and when it
    /// checked. It is not a session and grants no Vink permission; mapping a subject to a Vink
    /// principal and authorizing it belong to the App.
    Authenticated {
        subject: Subject,
        #[serde(with = "time::serde::rfc3339")]
        authenticated_at: OffsetDateTime,
        /// Added within v1 by the email-code authority: the session the credential names.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<SessionFacts>,
    },
    /// The authority checked the credential and does not accept it.
    Rejected {
        /// Added within v1; informational. Every reason means "no authenticated subject".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<CredentialRejection>,
    },
}

/// Facts about a session or, for `automation`, about the token presented; the credential itself
/// is never repeated after issuance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionFacts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_factor: Option<String>,
    pub id: String,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    /// Added within v1 (#744): the purpose the credential was issued for, always equal to the
    /// purpose the caller verified for. A caller that needs `staff` or `automation` requires it
    /// to be present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<CredentialPurpose>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialRejection {
    /// Not a credential this authority issued.
    Unknown,
    Expired,
    /// Logged out, or closed by a verified email change.
    Revoked,
    AccountDisabled,
    /// Added within v1 (#744): an active credential of another purpose than the one asked for.
    WrongPurpose,
}

/// Stable identifier of a person within one authority. Never an email or pen name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subject {
    pub authority: String,
    pub id: String,
}

/// Body of `GET /identity/v1/capabilities`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub contract: String,
    pub authority: Availability,
    pub operations: Operations,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Operations {
    pub verify_credential: Availability,
    /// Added within v1 (email-code authority).
    pub sign_in: Availability,
    pub revoke_session: Availability,
    pub email_change: Availability,
    /// Added within v1 (password authority).
    pub register_password: Availability,
    pub sign_in_password: Availability,
    /// Added within v1 (Google OIDC sign-in; #1242).
    #[serde(default = "default_not_configured")]
    pub google: Availability,
}

fn default_not_configured() -> Availability {
    Availability::NotConfigured
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Available,
    NotConfigured,
}

/// Every error the contract returns. Callers branch on `code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractError {
    CallerUnauthenticated,
    MalformedRequest,
    PayloadTooLarge,
    UnsupportedVersion,
    NotFound,
    MethodNotAllowed,
    AuthorityNotConfigured,
    DependencyUnavailable,
    DeadlineExceeded,
    /// Added within v1 for the email-code operations.
    InvalidEmail,
    RateLimited,
    CredentialRejected,
    AddressUnavailable,
    /// Added within v1 for password operations.
    InvalidUsername,
    InvalidPassword,
    UsernameTaken,
    InvalidCredentials,
    InvalidCode,
    ChallengeClosed,
    AccountDisabled,
    /// Added within v1 for sign-in by email (#1357): both an email and a username, or neither.
    InvalidIdentifier,
    /// Added for dual JSON/Protobuf RPC content negotiation (Epic #884).
    UnsupportedMediaType,
    NotAcceptable,
}

impl ContractError {
    pub fn code(self) -> &'static str {
        match self {
            Self::CallerUnauthenticated => "caller_unauthenticated",
            Self::MalformedRequest => "malformed_request",
            Self::PayloadTooLarge => "payload_too_large",
            Self::UnsupportedVersion => "unsupported_version",
            Self::NotFound => "not_found",
            Self::MethodNotAllowed => "method_not_allowed",
            Self::AuthorityNotConfigured => "authority_not_configured",
            Self::DependencyUnavailable => "dependency_unavailable",
            Self::DeadlineExceeded => "deadline_exceeded",
            Self::InvalidEmail => "invalid_email",
            Self::RateLimited => "rate_limited",
            Self::CredentialRejected => "credential_rejected",
            Self::AddressUnavailable => "address_unavailable",
            Self::InvalidUsername => "invalid_username",
            Self::InvalidPassword => "invalid_password",
            Self::UsernameTaken => "username_taken",
            Self::InvalidCredentials => "invalid_credentials",
            Self::InvalidCode => "invalid_code",
            Self::ChallengeClosed => "challenge_closed",
            Self::AccountDisabled => "account_disabled",
            Self::InvalidIdentifier => "invalid_identifier",
            Self::UnsupportedMediaType => "unsupported_media_type",
            Self::NotAcceptable => "not_acceptable",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::CallerUnauthenticated => "the connecting process is not an allowed caller",
            Self::MalformedRequest => "the request body does not match the contract",
            Self::PayloadTooLarge => "the request body exceeds 8192 bytes",
            Self::UnsupportedVersion => "this contract version is not served",
            Self::NotFound => "no such operation",
            Self::MethodNotAllowed => "method not allowed for this operation",
            Self::AuthorityNotConfigured => {
                "no authentication authority is configured; nothing was verified"
            }
            Self::DependencyUnavailable => {
                "the authority or its storage is unavailable; nothing was decided"
            }
            Self::DeadlineExceeded => {
                "the request did not complete within its deadline; nothing was decided"
            }
            Self::InvalidEmail => "the address is not a deliverable mailbox address",
            Self::RateLimited => "too many codes were requested; try later",
            Self::CredentialRejected => "the session credential is not valid; nothing was changed",
            Self::AddressUnavailable => "the address cannot be used for this account",
            Self::InvalidUsername => "the username must be 3-30 ASCII characters (a-z, 0-9, _, .)",
            Self::InvalidPassword => {
                "the password must be 10-128 characters and not a common password"
            }
            Self::UsernameTaken => "the username is already taken",
            Self::InvalidCredentials => "the current password was not verified",
            Self::InvalidCode => "the code did not verify",
            Self::ChallengeClosed => "the challenge is no longer usable",
            Self::AccountDisabled => "the account is disabled; nothing was changed",
            Self::InvalidIdentifier => "send exactly one of email and username",
            Self::UnsupportedMediaType => "the request content type is not supported",
            Self::NotAcceptable => "the requested response media type is not supported",
        }
    }

    pub fn envelope(self) -> ErrorEnvelope {
        ErrorEnvelope {
            error: ErrorBody {
                code: self.code().into(),
                message: self.message().into(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorEnvelope {
    pub error: ErrorBody,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
}

// --- Email-code authority operations (added within v1; D-05/S-03 spike). ---

/// Body of `POST /identity/v1/sign-in/challenges`. Whether an account exists is not consulted
/// and never disclosed: every valid address gets the same answer and the same mail.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignInChallengeRequest {
    pub email: Bounded<320>,
}

/// `202` answer of both challenge operations. `challenge` is a client-held secret handle.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChallengeIssued {
    pub challenge: String,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

/// Body of `POST /identity/v1/sign-in/complete`. `purpose` (added within v1, absent =
/// `product`) is the session to issue; `staff` never provisions an account.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignInCompleteRequest {
    pub staff_credential: Option<Credential>,
    pub challenge: Bounded<256>,
    pub code: Bounded<16>,
    #[serde(default)]
    pub purpose: SessionPurpose,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum SignInResponse {
    /// Mailbox control proven: the subject and a new session. The `session.credential` appears
    /// here once and is never logged; the caller hands it to the client and keeps no copy.
    Authenticated {
        subject: Subject,
        #[serde(with = "time::serde::rfc3339")]
        authenticated_at: OffsetDateTime,
        session: IssuedSession,
        /// Added within v1 (#747 Q14), `staff` only: the factors this sign-in proved, always
        /// `["password", "email_code"]`. A caller that needs two factors requires it; a binary
        /// that predates Staff MFA never sends it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        factors: Vec<AuthenticationFactor>,
    },
    /// Mailbox control proven for an address with no existing account (native mode): a 30-minute
    /// registration session was issued so the user can complete Stage 3 account setup.
    RegistrationRequired {
        registration_token: String,
        email: String,
        #[serde(with = "time::serde::rfc3339")]
        expires_at: OffsetDateTime,
    },
    Rejected {
        reason: ChallengeRejection,
    },
}

/// One proof a sign-in consumed (#747 Q14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthenticationFactor {
    Password,
    EmailCode,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssuedSession {
    pub id: String,
    pub credential: String,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    /// Added within v1 (#744): the purpose the session was issued for.
    pub purpose: SessionPurpose,
}

impl std::fmt::Debug for IssuedSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssuedSession")
            .field("id", &self.id)
            .field("credential", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .field("purpose", &self.purpose)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeRejection {
    /// Wrong code; the challenge still accepts another attempt.
    InvalidCode,
    /// Expired, already used, out of attempts or not a challenge: request a new code.
    ChallengeClosed,
    /// The mailbox was proven but its account is disabled; no session was issued.
    AccountDisabled,
    /// Email change only: another account verified the address first.
    AddressUnavailable,
}

/// Body of `POST /identity/v1/sessions/revoke`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevokeSessionRequest {
    pub credential: Credential,
    #[serde(default)]
    pub purpose: SessionPurpose,
}

/// `revoked: false` when no active session matches both the credential and the purpose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevokeSessionResponse {
    pub revoked: bool,
}

/// Body of `POST /identity/v1/email-change/challenges`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailChangeChallengeRequest {
    pub credential: Credential,
    pub email: Bounded<320>,
}

/// Body of `POST /identity/v1/email-change/complete`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailChangeCompleteRequest {
    pub factor: Option<FactorInput>,
    pub credential: Credential,
    pub challenge: Bounded<256>,
    pub code: Bounded<16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum EmailChangeResponse {
    /// The account's address changed; the subject did not. Other sessions were revoked.
    Changed,
    Rejected {
        reason: ChallengeRejection,
    },
}

// --- Password authority operations (added within v1; ACC-03, O-12). ---

/// Body of `POST /identity/v1/password/register/verify` (Stage 2: verify OTP, issue 30m session).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerifyRegistrationRequest {
    pub challenge: Bounded<256>,
    pub code: Bounded<16>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum VerifyRegistrationResponse {
    Verified {
        registration_token: String,
        email: String,
        #[serde(with = "time::serde::rfc3339")]
        expires_at: OffsetDateTime,
    },
    AlreadyRegistered,
    Rejected {
        reason: ChallengeRejection,
    },
}

/// Body of `POST /identity/v1/password/register/revoke` (invalidate Stage 3 session on email change).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevokeRegistrationRequest {
    pub registration_token: Bounded<256>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevokeRegistrationResponse {
    pub revoked: bool,
}

/// Body of `POST /identity/v1/password/register`.
/// Either `registration_token` (3-stage flow, Stage 3) or legacy `(email, challenge, code)`
/// must be supplied together with `password`. In Stage 3 an optional
/// `email` asserts the mailbox expected by the form. Only the token can prove it.
/// `username` is deprecated (#1357): an account created without one stores none.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterPasswordRequest {
    #[serde(default)]
    pub email: Option<Bounded<254>>,
    #[serde(default)]
    pub challenge: Option<Bounded<256>>,
    #[serde(default)]
    pub code: Option<Bounded<16>>,
    #[serde(default)]
    pub username: Option<Bounded<64>>,
    pub password: Bounded<MAX_PASSWORD_FIELD_BYTES>,
    #[serde(default)]
    pub registration_token: Option<Bounded<256>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum RegisterPasswordResponse {
    Authenticated {
        subject: Subject,
        #[serde(with = "time::serde::rfc3339")]
        authenticated_at: OffsetDateTime,
        session: IssuedSession,
    },
    Rejected {
        reason: RegisterPasswordRejection,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegisterPasswordRejection {
    UsernameTaken,
    RegistrationSessionExpired,
    EmailAlreadyRegistered,
}

/// POST /identity/v1/password/staff-reauthentication. Optional names only constrain a legacy proof.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaffReauthenticationRequest {
    pub credential: Credential,
    pub password: Bounded<MAX_PASSWORD_FIELD_BYTES>,
    pub email: Option<Bounded<MAX_EMAIL_FIELD_BYTES>>,
    pub username: Option<Bounded<64>>,
}

/// Body of `POST /identity/v1/password/sign-in`. `purpose` as in [`SignInCompleteRequest`]:
/// `staff` (#747 Q14) is only the first factor and answers `second_factor_required`.
/// Exactly one of `email` and the deprecated `username` names the account (#1357).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignInPasswordRequest {
    #[serde(default)]
    pub email: Option<Bounded<MAX_EMAIL_FIELD_BYTES>>,
    #[serde(default)]
    pub username: Option<Bounded<64>>,
    pub password: Bounded<MAX_PASSWORD_FIELD_BYTES>,
    #[serde(default)]
    pub purpose: SessionPurpose,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum SignInPasswordResponse {
    /// `product` only.
    Authenticated {
        subject: Subject,
        #[serde(with = "time::serde::rfc3339")]
        authenticated_at: OffsetDateTime,
        session: IssuedSession,
    },
    /// Added within v1 (#747 Q14), `staff` only: the password verified and a code went to the
    /// account's verified address. `challenge` is the client-held handle that
    /// `sign-in/complete` with `purpose: staff` needs together with the code. No session yet.
    SecondFactorRequired {
        challenge: String,
        #[serde(with = "time::serde::rfc3339")]
        expires_at: OffsetDateTime,
    },
    Rejected {
        reason: SignInPasswordRejection,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignInPasswordRejection {
    InvalidCredentials,
    AccountDisabled,
}

#[derive(Serialize)]
pub struct VerifiedEmail {
    pub session_id: Uuid,
    pub verified_email: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaffMemberByEmailRequest {
    pub credential: Credential,
    pub email: String,
}

/// Maximum number of subjects resolved in one Staff member email batch RPC.
pub const STAFF_MEMBER_EMAILS_MAX_BATCH: usize = 100;

/// Status of a member's verified email inside Identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StaffMemberEmailStatus {
    Verified,
    Absent,
    Deleted,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaffMemberEmailsRequest {
    pub credential: Credential,
    pub subject_ids: Vec<String>,
}

impl StaffMemberEmailsRequest {
    pub(crate) fn validate(&self) -> Result<(), ContractError> {
        if !(1..=STAFF_MEMBER_EMAILS_MAX_BATCH).contains(&self.subject_ids.len())
            || self
                .subject_ids
                .iter()
                .any(|id| id.is_empty() || id.len() > 64)
        {
            return Err(ContractError::MalformedRequest);
        }
        Ok(())
    }
}

/// One resolved email entry for a Staff Admin batch read. `Debug` redacts the address.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffMemberEmailEntry {
    pub subject_id: String,
    pub status: StaffMemberEmailStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_email: Option<String>,
}

impl fmt::Debug for StaffMemberEmailEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StaffMemberEmailEntry")
            .field("subject_id", &self.subject_id)
            .field("status", &self.status)
            .field(
                "verified_email",
                &self.verified_email.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffMemberEmailsResponse {
    pub items: Vec<StaffMemberEmailEntry>,
}

/// A non-empty string of at most `N` bytes whose content is never printed (addresses, handles
/// and codes are personal data or secrets).
#[derive(Deserialize)]
#[serde(try_from = "String")]
pub struct Bounded<const N: usize>(String);

impl<const N: usize> TryFrom<String> for Bounded<N> {
    type Error = &'static str;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        if raw.is_empty() || raw.len() > N {
            Err("value is empty or too long")
        } else {
            Ok(Self(raw))
        }
    }
}

impl<const N: usize> Bounded<N> {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl<const N: usize> fmt::Debug for Bounded<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

// --- Google OIDC sign-in operations (added within v1; #1242). ---

/// Response payload for `POST /identity/v1/google/start`. `authorize_url` contains `state` and
/// `nonce` and `handle` carries a browser secret, so `Debug` redacts both.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoogleStartResponse {
    pub authorize_url: String,
    pub handle: String,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

impl fmt::Debug for GoogleStartResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GoogleStartResponse")
            .field("authorize_url", &"<redacted>")
            .field("handle", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// Request payload for `POST /identity/v1/google/complete`. Accepts either `code` or `error`,
/// never both and never neither.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoogleCompleteRequest {
    pub handle: Bounded<256>,
    pub state: Bounded<256>,
    #[serde(default)]
    pub code: Option<Bounded<2048>>,
    #[serde(default)]
    pub error: Option<Bounded<128>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoogleSignInRejection {
    Closed,
    Cancelled,
    EmailUnverified,
    AccountDisabled,
    ProviderUnavailable,
}

/// No `Debug`: `challenge` is a client-held secret handle.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum GoogleCompleteResponse {
    Authenticated {
        subject: Subject,
        #[serde(with = "time::serde::rfc3339")]
        authenticated_at: OffsetDateTime,
        session: IssuedSession,
    },
    ConfirmRequired {
        challenge: String,
        /// Effective confirmation expiry (`min(challenge_expires_at, sign_in_expires_at)`).
        #[serde(with = "time::serde::rfc3339")]
        expires_at: OffsetDateTime,
    },
    Rejected {
        reason: GoogleSignInRejection,
    },
}

/// Request payload for `POST /identity/v1/google/link/complete`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoogleLinkCompleteRequest {
    pub handle: Bounded<256>,
    pub challenge: Bounded<256>,
    pub code: Bounded<16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoogleLinkRejection {
    InvalidCode,
    ChallengeClosed,
    AlreadyLinked,
    AccountDisabled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum GoogleLinkCompleteResponse {
    Authenticated {
        subject: Subject,
        #[serde(with = "time::serde::rfc3339")]
        authenticated_at: OffsetDateTime,
        session: IssuedSession,
    },
    Rejected {
        reason: GoogleLinkRejection,
    },
}

/// Request payload for `POST /identity/v1/google/cancel`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoogleCancelRequest {
    pub handle: Bounded<256>,
}

/// Response payload for `POST /identity/v1/google/cancel`. Never returns account facts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoogleCancelResponse {
    pub cancelled: bool,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FactorOperation {
    Status,
    EmailChallenge,
    Begin,
    Rotate,
    Confirm,
    CancelSetup,
    Disable,
    Regenerate,
    Complete,
    Cancel,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct FactorInput {
    pub method: crate::credential::SecondMethod,
    pub code: Bounded<128>,
}
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct FactorRequest {
    pub operation: FactorOperation,
    pub credential: Option<Credential>,
    pub password: Option<Bounded<MAX_PASSWORD_FIELD_BYTES>>,
    pub challenge: Option<Bounded<256>>,
    pub code: Option<Bounded<16>>,
    pub factor: Option<FactorInput>,
}

impl fmt::Debug for ChallengeIssued {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChallengeIssued(<redacted>)")
    }
}

impl fmt::Debug for SignInResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SignInResponse(<redacted>)")
    }
}

impl fmt::Debug for SignInPasswordResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SignInPasswordResponse(<redacted>)")
    }
}

impl fmt::Debug for VerifyRegistrationResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("VerifyRegistrationResponse(<redacted>)")
    }
}

#[derive(Debug, Deserialize, Copy, Clone, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RecoveryOperation {
    Inspect,
    Challenge,
    Request,
    Status,
    Complete,
    Cancel,
    Invalidate,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FactorRecoveryRequest {
    pub operation: RecoveryOperation,
    pub pending: Option<Bounded<256>>,
    pub credential: Option<Credential>,
    pub challenge: Option<Bounded<256>>,
    pub code: Option<Bounded<16>>,
    pub cancel_key: Option<Bounded<256>>,
    pub subject_id: Option<Uuid>,
    pub origin: Option<Bounded<512>>,
}
