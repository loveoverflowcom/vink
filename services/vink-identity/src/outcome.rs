//! Outcomes of the authority's use cases: the vocabulary shared by the store that decides them
//! inside a transaction ([`crate::accounts`]), the authority that gates and orchestrates them
//! ([`crate::authority`]) and the transport that maps them to wire answers ([`crate::http`]).
//!
//! Nothing here depends on SQL, Axum or a transport, so the HTTP adapter can map outcomes without
//! knowing how they are stored. Wire spellings stay in [`crate::contract`]; the rejection reasons
//! that are themselves part of the contract (`ChallengeRejection`, `CredentialRejection`) are
//! reused rather than copied.

use time::OffsetDateTime;
use uuid::Uuid;

use crate::contract::ChallengeRejection;
use crate::credential::{ChallengeHandle, SessionCredential};
use crate::email_code::RegistrationToken;
use crate::external::{ExternalSignInHandle, OAuthNonce, OAuthState, PkceVerifier};

#[derive(Debug)]
pub enum ChallengeOutcome {
    Issued {
        handle: ChallengeHandle,
        expires_at: OffsetDateTime,
    },
    RateLimited(Throttle),
}

/// Which ceiling refused a challenge. Logged by label; the contract answer is the same for all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Throttle {
    /// Codes per address, any purpose.
    Address,
    /// Verified email changes started per account.
    Account,
    /// Codes across all addresses: caps mail volume when requests rotate addresses and networks.
    Global,
}

impl Throttle {
    pub fn label(self) -> &'static str {
        match self {
            Throttle::Address => "address",
            Throttle::Account => "account",
            Throttle::Global => "global",
        }
    }
}

/// A session verified now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveSession {
    pub second_factor: Option<String>,
    pub session_id: Uuid,
    pub account_id: Uuid,
    pub authenticated_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
    pub purpose: crate::contract::SessionPurpose,
}

/// An automation token that is active now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveAutomationToken {
    pub token_id: Uuid,
    pub subject_id: Uuid,
    pub issued_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
}

#[derive(Debug)]
pub struct NewSession {
    pub session_id: Uuid,
    pub account_id: Uuid,
    pub credential: SessionCredential,
    pub authenticated_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
}

/// A newly issued 30-minute registration session proving mailbox control for Stage 3.
#[derive(Debug)]
pub struct NewRegistrationSession {
    pub session_id: Uuid,
    pub token: RegistrationToken,
    pub email: String,
    pub expires_at: OffsetDateTime,
}

#[derive(Debug)]
pub enum VerifyRegistrationOutcome {
    Verified(NewRegistrationSession),
    /// The OTP succeeded (proving mailbox ownership) and this email already belongs to an account.
    AlreadyRegistered,
    Rejected(ChallengeRejection),
}

#[derive(Debug)]
pub enum SignInOutcome {
    FactorRequired(PendingFactor),
    Authenticated(NewSession),
    /// Email-code sign-in verified a mailbox with no existing account in native mode: direct the
    /// user to Stage 3 account setup with a 30-minute registration session instead of creating a
    /// passwordless account.
    RegistrationRequired(NewRegistrationSession),
    Rejected(ChallengeRejection),
}

#[derive(Debug)]
pub enum EmailChangeStart {
    Issued(ChallengeOutcome),
    /// The address is already this account's own. An address of ANOTHER account is not reported:
    /// the answer is `Issued` and no mail is sent, so the operation cannot probe who is registered.
    AddressUnavailable,
    CredentialRejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailChangeOutcome {
    RateLimited,
    Changed,
    Rejected(ChallengeRejection),
    CredentialRejected,
}

/// The verified address of the account behind an active session (`POST …/email/verified`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEmail {
    pub session_id: Uuid,
    pub address: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordRegistrationError {
    InvalidCode,
    ChallengeClosed,
    /// The 30-minute registration session is missing, expired, consumed or revoked.
    RegistrationSessionExpired,
    /// A valid registration proof was spent without changing the mailbox owner.
    EmailAlreadyOwned,
    UsernameTaken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordSignInRejection {
    InvalidCredentials,
    AccountDisabled,
    RateLimited,
}

/// The first step of a Staff sign-in (#747 Q14): the password verified and a second-factor code
/// went to the account's verified address, or why not. No session exists yet in any case.
#[derive(Debug)]
pub enum StaffSignInStart {
    FactorRequired(PendingFactor),
    SecondFactor {
        handle: ChallengeHandle,
        expires_at: OffsetDateTime,
    },
    Rejected(StaffSignInRejection),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaffSignInRejection {
    CredentialRejected,
    InvalidCredentials,
    AccountDisabled,
    /// Too many wrong passwords for this username.
    RateLimited,
    /// The password verified, but a code ceiling refused another code.
    CodeRateLimited(Throttle),
}

/// Replayable receipt of an accepted account deletion. The stable operation ID links the Identity
/// commit with the App's later commit; the wire form is `contract::AccountDeletion`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeletionReceipt {
    pub account_id: Uuid,
    pub operation_id: Uuid,
    pub accepted_at: OffsetDateTime,
}

/// Why a deletion proof did not retire the account. Nothing was retired in any case; a wrong code
/// is still recorded against its challenge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeletionRejection {
    /// The operation ID is the nil UUID.
    MalformedOperation,
    /// Wrong code; the challenge still accepts another attempt.
    InvalidCode,
    /// Expired, used, out of attempts, not the expected account's, or the operation ID was
    /// already accepted.
    ChallengeClosed,
    /// The password (or the expected account) did not verify.
    InvalidCredentials,
    RateLimited,
}

/// Persisted single-use external OAuth sign-in transaction, returned before provider redirect.
#[derive(Debug)]
pub struct StartedExternalSignIn {
    pub handle: ExternalSignInHandle,
    pub state: OAuthState,
    pub nonce: OAuthNonce,
    pub pkce_verifier: PkceVerifier,
    pub expires_at: OffsetDateTime,
}

/// Secrets returned once by T1 (`consume_external_sign_in`) to exchange the authorization code.
#[derive(Debug)]
pub struct ConsumedExternalSignIn {
    pub sign_in_id: Uuid,
    pub nonce: OAuthNonce,
    pub pkce_verifier: PkceVerifier,
}

/// Outcome of T1 (`consume_external_sign_in`).
#[derive(Debug)]
pub enum ExternalSignInConsume {
    Consumed(ConsumedExternalSignIn),
    Closed,
}

/// Outcome of T2 (`complete_external_sign_in`) after verifying the provider's ID token.
#[derive(Debug)]
pub enum ExternalSignInOutcome {
    FactorRequired(PendingFactor),
    /// Rules 1 or 4: a Product session was issued atomically.
    Authenticated(NewSession),
    /// Rules 3 (`google_link`) or 5 (`google_sign_up`): mailbox OTP required.
    /// Deliberately indistinguishable before the code is verified.
    ConfirmRequired {
        challenge: ChallengeHandle,
        expires_at: OffsetDateTime,
    },
    Rejected(ExternalSignInRejection),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalSignInRejection {
    /// Missing, not past T1, cancelled, expired, already issued, unlinked in-flight, or
    /// unresolved contention after bounded retry.
    Closed,
    /// Rule 2: `email_verified` is not `true`, or no valid email was supplied for an unlinked sub.
    EmailUnverified,
    /// Rule 1: the linked Vink account is disabled or retired.
    AccountDisabled,
    /// Rules 3 or 5: per-address or global OTP ceiling reached.
    RateLimited(Throttle),
}

/// Outcome of T3 (`complete_external_link_challenge`).
#[derive(Debug)]
pub enum ExternalLinkOutcome {
    FactorRequired(PendingFactor),
    Authenticated(NewSession),
    Rejected(ExternalLinkRejection),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalLinkRejection {
    /// Wrong 6-digit code; attempts remain.
    InvalidCode,
    /// Expired, consumed, out of attempts, cancelled, sign-in mismatch, email/generation changed,
    /// email already owned on sign-up, or unlinked in-flight.
    ChallengeClosed,
    /// After a valid code, the target account already has another Google link or this `sub` is
    /// already linked elsewhere.
    AlreadyLinked,
    /// After a valid code, the target account is disabled.
    AccountDisabled,
}

/// Outcome of `cancel_external_sign_in`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalSignInCancel {
    /// Handle matched; the sign-in is cancelled (idempotent).
    Cancelled {
        session_revoked: bool,
        proof_closed: bool,
    },
    /// Handle id or secret did not match any row; nothing was modified.
    NotFound,
}

/// Outcome of operator command `vink-identity account unlink google <subject-uuid> <sub >`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalIdentityUnlink {
    Unlinked {
        audit_id: Uuid,
        sessions_revoked: u64,
        proofs_closed: u64,
    },
    /// The account does not exist or does not hold that exact `(provider, provider_subject)` link.
    NotLinked,
}

#[derive(Debug)]
pub struct PendingFactor {
    pub handle: ChallengeHandle,
    pub expires_at: OffsetDateTime,
}
#[derive(Debug)]
pub enum PasswordStart {
    Authenticated(NewSession),
    FactorRequired(PendingFactor),
}

pub enum FactorOutcome {
    Status {
        enabled_at: Option<OffsetDateTime>,
        remaining: i64,
        has_password: bool,
    },
    Setup {
        key: String,
        expires_at: OffsetDateTime,
    },
    Codes(Vec<String>),
    Challenge(ChallengeHandle, OffsetDateTime),
    Completed,
    SignedIn {
        session: NewSession,
        first: String,
        second: crate::credential::SecondMethod,
        remaining: i64,
    },
    Invalid,
    Reused,
    Closed,
    Throttled,
    Unauthorized,
}
impl std::fmt::Debug for FactorOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FactorOutcome(<redacted>)")
    }
}

pub(crate) enum FactorRecovery {
    Subject(Uuid),
    Challenge(ChallengeHandle, OffsetDateTime),
    Absent,
    Active {
        ready_at: OffsetDateTime,
        expires_at: OffsetDateTime,
    },
    Completed,
    Cancelled,
    Invalid,
    Closed,
    Throttled,
}
