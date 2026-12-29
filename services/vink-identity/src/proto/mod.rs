//! Provider-side Protobuf bindings (`cargo xtask proto generate`) and explicit mapping to the
//! canonical Identity contract types (`crate::contract`).

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::contract::{
    AccountDeletion, AuthenticationFactor, Availability, Bounded, Capabilities, ChallengeIssued,
    ChallengeRejection, ContractError, Credential, CredentialPurpose, CredentialRejection,
    EmailChangeChallengeRequest, EmailChangeCompleteRequest, EmailChangeResponse, ErrorEnvelope,
    GoogleCancelRequest, GoogleCancelResponse, GoogleCompleteRequest, GoogleCompleteResponse,
    GoogleLinkCompleteRequest, GoogleLinkCompleteResponse, GoogleLinkRejection,
    GoogleSignInRejection, GoogleStartResponse, IssuedSession, Operations,
    RegisterPasswordRejection, RegisterPasswordRequest, RegisterPasswordResponse,
    RevokeRegistrationRequest, RevokeRegistrationResponse, RevokeSessionRequest,
    RevokeSessionResponse, SessionFacts, SessionPurpose, SignInChallengeRequest,
    SignInCompleteRequest, SignInPasswordRejection, SignInPasswordRequest, SignInPasswordResponse,
    SignInResponse, STAFF_MEMBER_EMAILS_MAX_BATCH, StaffMemberByEmailRequest,
    StaffMemberEmailStatus, StaffMemberEmailsRequest,
    StaffMemberEmailsResponse, Subject, VerifiedEmail, VerifyCredentialRequest,
    VerifyCredentialResponse, VerifyRegistrationRequest, VerifyRegistrationResponse,
};

#[allow(clippy::all, dead_code)]
pub mod vink {
    pub mod identity {
        pub mod rpc {
            pub mod v1 {
                include!("generated/vink.identity.rpc.v1.rs");
            }
        }
    }
}

#[allow(dead_code)]
pub mod operations {
    include!("generated/operations.rs");
}

pub use vink::identity::rpc::v1 as rpc_pb;

pub(crate) fn format_rfc3339(ts: OffsetDateTime) -> String {
    ts.format(&Rfc3339).expect("valid RFC 3339 timestamp")
}

pub(crate) fn req_str(opt: Option<String>) -> Result<String, ContractError> {
    opt.ok_or(ContractError::MalformedRequest)
}

pub(crate) fn req_uuid(opt: Option<String>) -> Result<Uuid, ContractError> {
    let raw = req_str(opt)?;
    Uuid::try_parse(&raw).map_err(|_| ContractError::MalformedRequest)
}

pub(crate) fn opt_uuid(opt: Option<String>) -> Result<Option<Uuid>, ContractError> {
    opt.map(|raw| Uuid::try_parse(&raw).map_err(|_| ContractError::MalformedRequest))
        .transpose()
}

pub(crate) fn parse_purpose(opt: Option<i32>) -> Result<SessionPurpose, ContractError> {
    match opt {
        None => Ok(SessionPurpose::Product),
        Some(raw) => match rpc_pb::SessionPurpose::try_from(raw) {
            Ok(rpc_pb::SessionPurpose::Product) => Ok(SessionPurpose::Product),
            Ok(rpc_pb::SessionPurpose::Staff) => Ok(SessionPurpose::Staff),
            // `automation` names no session: sign-in and logout refuse it.
            Ok(rpc_pb::SessionPurpose::Automation | rpc_pb::SessionPurpose::Unspecified)
            | Err(_) => Err(ContractError::MalformedRequest),
        },
    }
}

/// The purpose of a verification, which may also be `automation` (#1279).
pub(crate) fn parse_credential_purpose(
    opt: Option<i32>,
) -> Result<CredentialPurpose, ContractError> {
    if opt == Some(rpc_pb::SessionPurpose::Automation as i32) {
        return Ok(CredentialPurpose::Automation);
    }
    parse_purpose(opt).map(Into::into)
}

pub(crate) fn req_bounded<const N: usize>(
    opt: Option<String>,
) -> Result<Bounded<N>, ContractError> {
    Bounded::try_from(req_str(opt)?).map_err(|_| ContractError::MalformedRequest)
}

pub(crate) fn opt_bounded<const N: usize>(
    opt: Option<String>,
) -> Result<Option<Bounded<N>>, ContractError> {
    opt.map(|raw| Bounded::try_from(raw).map_err(|_| ContractError::MalformedRequest))
        .transpose()
}

pub(crate) fn req_credential(opt: Option<String>) -> Result<Credential, ContractError> {
    Credential::try_from(req_str(opt)?).map_err(|_| ContractError::MalformedRequest)
}

impl From<SessionPurpose> for rpc_pb::SessionPurpose {
    fn from(purpose: SessionPurpose) -> Self {
        match purpose {
            SessionPurpose::Product => Self::Product,
            SessionPurpose::Staff => Self::Staff,
        }
    }
}

impl From<CredentialPurpose> for rpc_pb::SessionPurpose {
    fn from(purpose: CredentialPurpose) -> Self {
        match purpose {
            CredentialPurpose::Product => Self::Product,
            CredentialPurpose::Staff => Self::Staff,
            CredentialPurpose::Automation => Self::Automation,
        }
    }
}

impl From<Availability> for rpc_pb::Availability {
    fn from(avail: Availability) -> Self {
        match avail {
            Availability::Available => Self::Available,
            Availability::NotConfigured => Self::NotConfigured,
        }
    }
}

impl From<CredentialRejection> for rpc_pb::CredentialRejection {
    fn from(reason: CredentialRejection) -> Self {
        match reason {
            CredentialRejection::Unknown => Self::Unknown,
            CredentialRejection::Expired => Self::Expired,
            CredentialRejection::Revoked => Self::Revoked,
            CredentialRejection::AccountDisabled => Self::AccountDisabled,
            CredentialRejection::WrongPurpose => Self::WrongPurpose,
        }
    }
}

impl From<AuthenticationFactor> for rpc_pb::AuthenticationFactor {
    fn from(factor: AuthenticationFactor) -> Self {
        match factor {
            AuthenticationFactor::Password => Self::Password,
            AuthenticationFactor::EmailCode => Self::EmailCode,
        }
    }
}

impl From<ChallengeRejection> for rpc_pb::ChallengeRejection {
    fn from(reason: ChallengeRejection) -> Self {
        match reason {
            ChallengeRejection::InvalidCode => Self::InvalidCode,
            ChallengeRejection::ChallengeClosed => Self::ChallengeClosed,
            ChallengeRejection::AccountDisabled => Self::AccountDisabled,
            ChallengeRejection::AddressUnavailable => Self::AddressUnavailable,
        }
    }
}

impl From<RegisterPasswordRejection> for rpc_pb::RegisterPasswordRejection {
    fn from(reason: RegisterPasswordRejection) -> Self {
        match reason {
            RegisterPasswordRejection::UsernameTaken => Self::UsernameTaken,
            RegisterPasswordRejection::RegistrationSessionExpired => {
                Self::RegistrationSessionExpired
            }
            RegisterPasswordRejection::EmailAlreadyRegistered => Self::EmailAlreadyRegistered,
        }
    }
}

impl From<SignInPasswordRejection> for rpc_pb::SignInPasswordRejection {
    fn from(reason: SignInPasswordRejection) -> Self {
        match reason {
            SignInPasswordRejection::InvalidCredentials => Self::InvalidCredentials,
            SignInPasswordRejection::AccountDisabled => Self::AccountDisabled,
        }
    }
}

impl From<&ErrorEnvelope> for rpc_pb::ErrorEnvelope {
    fn from(env: &ErrorEnvelope) -> Self {
        Self {
            error: Some(rpc_pb::ErrorBody {
                code: env.error.code.clone(),
                message: env.error.message.clone(),
            }),
        }
    }
}

impl From<&Subject> for rpc_pb::Subject {
    fn from(subject: &Subject) -> Self {
        Self {
            authority: subject.authority.clone(),
            id: subject.id.clone(),
        }
    }
}

impl From<&SessionFacts> for rpc_pb::SessionFacts {
    fn from(facts: &SessionFacts) -> Self {
        Self {
            id: facts.id.clone(),
            expires_at_rfc3339: format_rfc3339(facts.expires_at),
            purpose: facts
                .purpose
                .map(|p| rpc_pb::SessionPurpose::from(p) as i32),
        }
    }
}

impl From<&IssuedSession> for rpc_pb::IssuedSession {
    fn from(session: &IssuedSession) -> Self {
        Self {
            id: session.id.clone(),
            credential: session.credential.clone(),
            expires_at_rfc3339: format_rfc3339(session.expires_at),
            purpose: rpc_pb::SessionPurpose::from(session.purpose) as i32,
        }
    }
}

impl From<&Operations> for rpc_pb::Operations {
    fn from(ops: &Operations) -> Self {
        Self {
            verify_credential: rpc_pb::Availability::from(ops.verify_credential) as i32,
            sign_in: rpc_pb::Availability::from(ops.sign_in) as i32,
            revoke_session: rpc_pb::Availability::from(ops.revoke_session) as i32,
            email_change: rpc_pb::Availability::from(ops.email_change) as i32,
            register_password: rpc_pb::Availability::from(ops.register_password) as i32,
            sign_in_password: rpc_pb::Availability::from(ops.sign_in_password) as i32,
            google: rpc_pb::Availability::from(ops.google) as i32,
        }
    }
}

impl From<&Capabilities> for rpc_pb::CapabilitiesResponse {
    fn from(caps: &Capabilities) -> Self {
        Self {
            contract: caps.contract.clone(),
            authority: rpc_pb::Availability::from(caps.authority) as i32,
            operations: Some((&caps.operations).into()),
        }
    }
}

impl TryFrom<rpc_pb::VerifyCredentialRequest> for VerifyCredentialRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::VerifyCredentialRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            credential: req_credential(req.credential)?,
            purpose: parse_credential_purpose(req.purpose)?,
        })
    }
}

impl From<&VerifyCredentialResponse> for rpc_pb::VerifyCredentialResponse {
    fn from(res: &VerifyCredentialResponse) -> Self {
        use rpc_pb::verify_credential_response::Outcome;
        let outcome = match res {
            VerifyCredentialResponse::Authenticated {
                subject,
                authenticated_at,
                session,
            } => Outcome::Authenticated(rpc_pb::VerifyCredentialAuthenticated {
                subject: Some(subject.into()),
                authenticated_at_rfc3339: format_rfc3339(*authenticated_at),
                session: session.as_ref().map(Into::into),
            }),
            VerifyCredentialResponse::Rejected { reason } => {
                Outcome::Rejected(rpc_pb::VerifyCredentialRejected {
                    reason: reason.map(|r| rpc_pb::CredentialRejection::from(r) as i32),
                })
            }
        };
        Self {
            outcome: Some(outcome),
        }
    }
}

impl TryFrom<rpc_pb::SignInChallengeRequest> for SignInChallengeRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::SignInChallengeRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            email: req_bounded(req.email)?,
        })
    }
}

impl From<&ChallengeIssued> for rpc_pb::ChallengeIssuedResponse {
    fn from(issued: &ChallengeIssued) -> Self {
        Self {
            challenge: issued.challenge.clone(),
            expires_at_rfc3339: format_rfc3339(issued.expires_at),
        }
    }
}

impl TryFrom<rpc_pb::SignInCompleteRequest> for SignInCompleteRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::SignInCompleteRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            staff_credential: req
                .staff_credential
                .map(|c| req_credential(Some(c)))
                .transpose()?,
            challenge: req_bounded(req.challenge)?,
            code: req_bounded(req.code)?,
            purpose: parse_purpose(req.purpose)?,
        })
    }
}

impl From<&SignInResponse> for rpc_pb::SignInResponse {
    fn from(res: &SignInResponse) -> Self {
        use rpc_pb::sign_in_response::Outcome;
        let outcome = match res {
            SignInResponse::Authenticated {
                subject,
                authenticated_at,
                session,
                factors,
            } => Outcome::Authenticated(rpc_pb::SignInAuthenticated {
                subject: Some(subject.into()),
                authenticated_at_rfc3339: format_rfc3339(*authenticated_at),
                session: Some(session.into()),
                factors: factors
                    .iter()
                    .copied()
                    .map(|f| rpc_pb::AuthenticationFactor::from(f) as i32)
                    .collect(),
            }),
            SignInResponse::RegistrationRequired {
                registration_token,
                email,
                expires_at,
            } => Outcome::RegistrationRequired(rpc_pb::SignInRegistrationRequired {
                registration_token: registration_token.clone(),
                email: email.clone(),
                expires_at_rfc3339: format_rfc3339(*expires_at),
            }),
            SignInResponse::Rejected { reason } => Outcome::Rejected(rpc_pb::SignInRejected {
                reason: rpc_pb::ChallengeRejection::from(*reason) as i32,
            }),
        };
        Self {
            outcome: Some(outcome),
        }
    }
}

impl TryFrom<rpc_pb::RevokeSessionRequest> for RevokeSessionRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::RevokeSessionRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            credential: req_credential(req.credential)?,
            purpose: parse_purpose(req.purpose)?,
        })
    }
}

impl From<&RevokeSessionResponse> for rpc_pb::RevokeSessionResponse {
    fn from(res: &RevokeSessionResponse) -> Self {
        Self {
            revoked: res.revoked,
        }
    }
}

impl TryFrom<rpc_pb::EmailChangeChallengeRequest> for EmailChangeChallengeRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::EmailChangeChallengeRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            credential: req_credential(req.credential)?,
            email: req_bounded(req.email)?,
        })
    }
}

impl TryFrom<rpc_pb::EmailChangeCompleteRequest> for EmailChangeCompleteRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::EmailChangeCompleteRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            credential: req_credential(req.credential)?,
            challenge: req_bounded(req.challenge)?,
            code: req_bounded(req.code)?,
        })
    }
}

impl From<&EmailChangeResponse> for rpc_pb::EmailChangeResponse {
    fn from(res: &EmailChangeResponse) -> Self {
        use rpc_pb::email_change_response::Outcome;
        let outcome = match res {
            EmailChangeResponse::Changed => Outcome::Changed(rpc_pb::EmailChangeChanged {}),
            EmailChangeResponse::Rejected { reason } => {
                Outcome::Rejected(rpc_pb::EmailChangeRejected {
                    reason: rpc_pb::ChallengeRejection::from(*reason) as i32,
                })
            }
        };
        Self {
            outcome: Some(outcome),
        }
    }
}

impl From<&VerifiedEmail> for rpc_pb::VerifiedEmailResponse {
    fn from(email: &VerifiedEmail) -> Self {
        Self {
            session_id: email.session_id.to_string(),
            verified_email: email.verified_email.clone(),
        }
    }
}

impl TryFrom<rpc_pb::StaffMemberByEmailRequest> for StaffMemberByEmailRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::StaffMemberByEmailRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            credential: req_credential(req.credential)?,
            email: req_str(req.email)?,
        })
    }
}

impl From<Option<&Subject>> for rpc_pb::StaffMemberByEmailResponse {
    fn from(subject: Option<&Subject>) -> Self {
        Self {
            subject: subject.map(Into::into),
        }
    }
}

impl From<StaffMemberEmailStatus> for rpc_pb::StaffMemberEmailStatus {
    fn from(status: StaffMemberEmailStatus) -> Self {
        match status {
            StaffMemberEmailStatus::Verified => Self::Verified,
            StaffMemberEmailStatus::Absent => Self::Absent,
            StaffMemberEmailStatus::Deleted => Self::Deleted,
        }
    }
}

impl TryFrom<rpc_pb::StaffMemberEmailsRequest> for StaffMemberEmailsRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::StaffMemberEmailsRequest) -> Result<Self, Self::Error> {
        let credential = req_credential(req.credential)?;
        if req.subject_ids.len() > STAFF_MEMBER_EMAILS_MAX_BATCH
            || req
                .subject_ids
                .iter()
                .any(|id| id.is_empty() || id.len() > 64)
        {
            return Err(ContractError::MalformedRequest);
        }
        Ok(Self {
            credential,
            subject_ids: req.subject_ids,
        })
    }
}

impl From<&StaffMemberEmailsResponse> for rpc_pb::StaffMemberEmailsResponse {
    fn from(res: &StaffMemberEmailsResponse) -> Self {
        Self {
            items: res
                .items
                .iter()
                .map(|entry| rpc_pb::StaffMemberEmailEntry {
                    subject_id: entry.subject_id.clone(),
                    status: rpc_pb::StaffMemberEmailStatus::from(entry.status) as i32,
                    verified_email: entry.verified_email.clone(),
                })
                .collect(),
        }
    }
}

impl TryFrom<rpc_pb::VerifyRegistrationRequest> for VerifyRegistrationRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::VerifyRegistrationRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            challenge: req_bounded(req.challenge)?,
            code: req_bounded(req.code)?,
        })
    }
}

impl From<&VerifyRegistrationResponse> for rpc_pb::VerifyRegistrationResponse {
    fn from(res: &VerifyRegistrationResponse) -> Self {
        use rpc_pb::verify_registration_response::Outcome;
        let outcome = match res {
            VerifyRegistrationResponse::Verified {
                registration_token,
                email,
                expires_at,
            } => Outcome::Verified(rpc_pb::VerifyRegistrationVerified {
                registration_token: registration_token.clone(),
                email: email.clone(),
                expires_at_rfc3339: format_rfc3339(*expires_at),
            }),
            VerifyRegistrationResponse::AlreadyRegistered => {
                Outcome::AlreadyRegistered(rpc_pb::VerifyRegistrationAlreadyRegistered {})
            }
            VerifyRegistrationResponse::Rejected { reason } => {
                Outcome::Rejected(rpc_pb::VerifyRegistrationRejected {
                    reason: rpc_pb::ChallengeRejection::from(*reason) as i32,
                })
            }
        };
        Self {
            outcome: Some(outcome),
        }
    }
}

impl TryFrom<rpc_pb::RevokeRegistrationRequest> for RevokeRegistrationRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::RevokeRegistrationRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            registration_token: req_bounded(req.registration_token)?,
        })
    }
}

impl From<&RevokeRegistrationResponse> for rpc_pb::RevokeRegistrationResponse {
    fn from(res: &RevokeRegistrationResponse) -> Self {
        Self {
            revoked: res.revoked,
        }
    }
}

impl TryFrom<rpc_pb::RegisterPasswordRequest> for RegisterPasswordRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::RegisterPasswordRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            email: opt_bounded(req.email)?,
            challenge: opt_bounded(req.challenge)?,
            code: opt_bounded(req.code)?,
            username: opt_bounded(req.username)?,
            password: req_bounded(req.password)?,
            registration_token: opt_bounded(req.registration_token)?,
        })
    }
}

impl From<&RegisterPasswordResponse> for rpc_pb::RegisterPasswordResponse {
    fn from(res: &RegisterPasswordResponse) -> Self {
        use rpc_pb::register_password_response::Outcome;
        let outcome = match res {
            RegisterPasswordResponse::Authenticated {
                subject,
                authenticated_at,
                session,
            } => Outcome::Authenticated(rpc_pb::RegisterPasswordAuthenticated {
                subject: Some(subject.into()),
                authenticated_at_rfc3339: format_rfc3339(*authenticated_at),
                session: Some(session.into()),
            }),
            RegisterPasswordResponse::Rejected { reason } => {
                Outcome::Rejected(rpc_pb::RegisterPasswordRejected {
                    reason: rpc_pb::RegisterPasswordRejection::from(*reason) as i32,
                })
            }
        };
        Self {
            outcome: Some(outcome),
        }
    }
}

impl TryFrom<rpc_pb::StaffReauthenticationRequest>
    for crate::contract::StaffReauthenticationRequest
{
    type Error = ContractError;

    fn try_from(req: rpc_pb::StaffReauthenticationRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            credential: req_credential(req.credential)?,
            password: req_bounded(req.password)?,
            email: opt_bounded(req.email)?,
            username: opt_bounded(req.username)?,
        })
    }
}

impl TryFrom<rpc_pb::SignInPasswordRequest> for SignInPasswordRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::SignInPasswordRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            email: opt_bounded(req.email)?,
            username: opt_bounded(req.username)?,
            password: req_bounded(req.password)?,
            purpose: parse_purpose(req.purpose)?,
        })
    }
}

impl From<&SignInPasswordResponse> for rpc_pb::SignInPasswordResponse {
    fn from(res: &SignInPasswordResponse) -> Self {
        use rpc_pb::sign_in_password_response::Outcome;
        let outcome = match res {
            SignInPasswordResponse::Authenticated {
                subject,
                authenticated_at,
                session,
            } => Outcome::Authenticated(rpc_pb::SignInPasswordAuthenticated {
                subject: Some(subject.into()),
                authenticated_at_rfc3339: format_rfc3339(*authenticated_at),
                session: Some(session.into()),
            }),
            SignInPasswordResponse::SecondFactorRequired {
                challenge,
                expires_at,
            } => Outcome::SecondFactorRequired(rpc_pb::SignInPasswordSecondFactorRequired {
                challenge: challenge.clone(),
                expires_at_rfc3339: format_rfc3339(*expires_at),
            }),
            SignInPasswordResponse::Rejected { reason } => {
                Outcome::Rejected(rpc_pb::SignInPasswordRejected {
                    reason: rpc_pb::SignInPasswordRejection::from(*reason) as i32,
                })
            }
        };
        Self {
            outcome: Some(outcome),
        }
    }
}

impl From<&AccountDeletion> for rpc_pb::AccountDeletionReceipt {
    fn from(receipt: &AccountDeletion) -> Self {
        Self {
            account_id: receipt.account_id.to_string(),
            operation_id: receipt.operation_id.to_string(),
            accepted_at_rfc3339: format_rfc3339(receipt.accepted_at),
        }
    }
}

impl From<Option<&AccountDeletion>> for rpc_pb::AccountDeletionStatusResponse {
    fn from(receipt: Option<&AccountDeletion>) -> Self {
        Self {
            receipt: receipt.map(Into::into),
        }
    }
}

impl From<&[AccountDeletion]> for rpc_pb::AccountDeletionPendingResponse {
    fn from(receipts: &[AccountDeletion]) -> Self {
        Self {
            receipts: receipts.iter().map(Into::into).collect(),
        }
    }
}

impl From<GoogleSignInRejection> for rpc_pb::GoogleSignInRejection {
    fn from(reason: GoogleSignInRejection) -> Self {
        match reason {
            GoogleSignInRejection::Closed => Self::Closed,
            GoogleSignInRejection::Cancelled => Self::Cancelled,
            GoogleSignInRejection::EmailUnverified => Self::EmailUnverified,
            GoogleSignInRejection::AccountDisabled => Self::AccountDisabled,
            GoogleSignInRejection::ProviderUnavailable => Self::ProviderUnavailable,
        }
    }
}

impl From<GoogleLinkRejection> for rpc_pb::GoogleLinkRejection {
    fn from(reason: GoogleLinkRejection) -> Self {
        match reason {
            GoogleLinkRejection::InvalidCode => Self::InvalidCode,
            GoogleLinkRejection::ChallengeClosed => Self::ChallengeClosed,
            GoogleLinkRejection::AlreadyLinked => Self::AlreadyLinked,
            GoogleLinkRejection::AccountDisabled => Self::AccountDisabled,
        }
    }
}

impl From<&GoogleStartResponse> for rpc_pb::GoogleStartResponse {
    fn from(res: &GoogleStartResponse) -> Self {
        Self {
            authorize_url: res.authorize_url.clone(),
            handle: res.handle.clone(),
            expires_at_rfc3339: format_rfc3339(res.expires_at),
        }
    }
}

impl TryFrom<rpc_pb::GoogleCompleteRequest> for GoogleCompleteRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::GoogleCompleteRequest) -> Result<Self, Self::Error> {
        let (code, error) = match req.result.ok_or(ContractError::MalformedRequest)? {
            rpc_pb::google_complete_request::Result::Code(raw) => (
                Some(Bounded::try_from(raw).map_err(|_| ContractError::MalformedRequest)?),
                None,
            ),
            rpc_pb::google_complete_request::Result::Error(raw) => (
                None,
                Some(Bounded::try_from(raw).map_err(|_| ContractError::MalformedRequest)?),
            ),
        };
        Ok(Self {
            handle: req_bounded(req.handle)?,
            state: req_bounded(req.state)?,
            code,
            error,
        })
    }
}

impl From<&GoogleCompleteResponse> for rpc_pb::GoogleCompleteResponse {
    fn from(res: &GoogleCompleteResponse) -> Self {
        use rpc_pb::google_complete_response::Outcome;
        let outcome = match res {
            GoogleCompleteResponse::Authenticated {
                subject,
                authenticated_at,
                session,
            } => Outcome::Authenticated(rpc_pb::GoogleCompleteAuthenticated {
                subject: Some(subject.into()),
                authenticated_at_rfc3339: format_rfc3339(*authenticated_at),
                session: Some(session.into()),
            }),
            GoogleCompleteResponse::ConfirmRequired {
                challenge,
                expires_at,
            } => Outcome::ConfirmRequired(rpc_pb::GoogleCompleteConfirmRequired {
                challenge: challenge.clone(),
                expires_at_rfc3339: format_rfc3339(*expires_at),
            }),
            GoogleCompleteResponse::Rejected { reason } => {
                Outcome::Rejected(rpc_pb::GoogleCompleteRejected {
                    reason: rpc_pb::GoogleSignInRejection::from(*reason) as i32,
                })
            }
        };
        Self {
            outcome: Some(outcome),
        }
    }
}

impl TryFrom<rpc_pb::GoogleLinkCompleteRequest> for GoogleLinkCompleteRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::GoogleLinkCompleteRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            handle: req_bounded(req.handle)?,
            challenge: req_bounded(req.challenge)?,
            code: req_bounded(req.code)?,
        })
    }
}

impl From<&GoogleLinkCompleteResponse> for rpc_pb::GoogleLinkCompleteResponse {
    fn from(res: &GoogleLinkCompleteResponse) -> Self {
        use rpc_pb::google_link_complete_response::Outcome;
        let outcome = match res {
            GoogleLinkCompleteResponse::Authenticated {
                subject,
                authenticated_at,
                session,
            } => Outcome::Authenticated(rpc_pb::GoogleCompleteAuthenticated {
                subject: Some(subject.into()),
                authenticated_at_rfc3339: format_rfc3339(*authenticated_at),
                session: Some(session.into()),
            }),
            GoogleLinkCompleteResponse::Rejected { reason } => {
                Outcome::Rejected(rpc_pb::GoogleLinkRejected {
                    reason: rpc_pb::GoogleLinkRejection::from(*reason) as i32,
                })
            }
        };
        Self {
            outcome: Some(outcome),
        }
    }
}

impl TryFrom<rpc_pb::GoogleCancelRequest> for GoogleCancelRequest {
    type Error = ContractError;

    fn try_from(req: rpc_pb::GoogleCancelRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            handle: req_bounded(req.handle)?,
        })
    }
}

impl From<&GoogleCancelResponse> for rpc_pb::GoogleCancelResponse {
    fn from(res: &GoogleCancelResponse) -> Self {
        Self {
            cancelled: res.cancelled,
        }
    }
}
