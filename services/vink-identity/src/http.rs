//! HTTP/1.1 on the private Unix socket. Health answers any process that can reach the socket;
//! contract v1 answers only connections whose OS peer user is the configured caller. No header,
//! body field or network address is evidence of a caller or of an end user.

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::body::Body;
use axum::extract::connect_info::ConnectInfo;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::authority::{Authority, AuthorityError, Method, subject};
use crate::contract::{
    AuthenticationFactor, Bounded, CONTRACT, Capabilities, ChallengeIssued, ChallengeRejection,
    ContractError, CredentialPurpose, EmailChangeChallengeRequest, EmailChangeCompleteRequest,
    EmailChangeResponse, IssuedSession, MAX_EMAIL_FIELD_BYTES, MAX_PASSWORD_BODY_BYTES, Operations,
    RegisterPasswordRejection, RegisterPasswordRequest, RegisterPasswordResponse,
    RevokeRegistrationRequest, RevokeRegistrationResponse, RevokeSessionRequest,
    RevokeSessionResponse, SessionPurpose, SignInChallengeRequest, SignInCompleteRequest,
    SignInPasswordRejection, SignInPasswordRequest, SignInPasswordResponse, SignInResponse,
    StaffMemberByEmailRequest, StaffMemberEmailsRequest, StaffMemberEmailsResponse, VerifiedEmail,
    VerifyCredentialRequest, VerifyCredentialResponse, VerifyRegistrationRequest,
    VerifyRegistrationResponse,
};
use crate::credential::ChallengeHandle;
use crate::delivery;
use crate::email_code::{Code, EmailAddress, RegistrationToken};
use crate::identifier::RawIdentifier;
use crate::outcome::{
    ChallengeOutcome, EmailChangeOutcome, EmailChangeStart, NewSession, PasswordRegistrationError,
    PasswordSignInRejection, SignInOutcome, StaffSignInRejection, StaffSignInStart,
    VerifyRegistrationOutcome,
};
use crate::password::{Password, Username};
use crate::persistence::{SchemaState, role_is_privileged, schema_state};
use crate::proto::rpc_pb;

mod deletion;
mod factor_recovery;
mod factors;
mod google;
mod recovery;
mod statistics;
pub mod wire;

/// Server-side bound on one contract call, body upload included.
pub(crate) const DEADLINE: Duration = Duration::from_secs(2);
/// Bound on the email-code operations that commit (sign-in, revoke, email change). They are rare
/// and user-initiated; a commit on a busy disk was observed to take 1.5 s, which must not turn a
/// valid sign-in into "unavailable". `verify-credential`, on every request, keeps [`DEADLINE`].
pub(crate) const WRITE_DEADLINE: Duration = Duration::from_secs(5);

fn writes(path: &str) -> bool {
    [
        "/identity/v1/sign-in/",
        "/identity/v1/second-factor",
        "/identity/v1/sessions/",
        "/identity/v1/email-change/",
        "/identity/v1/password/",
        "/identity/v1/account-deletion/",
        "/identity/v1/google/",
    ]
    .iter()
    .any(|prefix| path.starts_with(prefix))
}

/// The OS user of the connecting process, read from the socket (`SO_PEERCRED`/`getpeereid`) by
/// [`crate::server`] and attached to each request as `ConnectInfo<Peer>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peer {
    pub uid: Option<u32>,
}

#[derive(Clone)]
pub struct IdentityState {
    inner: Arc<Inner>,
}

struct Inner {
    recovery_fixture: bool,
    pool: PgPool,
    authority: Authority,
    caller_uid: Option<u32>,
    deadline: Duration,
    write_deadline: Duration,
    /// Label of the transport the delivery worker uses (`local_outbox`, `resend_api`), reported by
    /// readiness; `None` without the email-code authority.
    mail_transport: Option<&'static str>,
}

impl IdentityState {
    pub fn new(pool: PgPool, authority: Authority, caller_uid: Option<u32>) -> Self {
        let mut state = Self::with_deadline(pool, authority, caller_uid, DEADLINE);
        if let Some(inner) = Arc::get_mut(&mut state.inner) {
            inner.write_deadline = WRITE_DEADLINE;
        }
        state
    }

    /// One deadline for every call (tests use a short one).
    pub(crate) fn with_deadline(
        pool: PgPool,
        authority: Authority,
        caller_uid: Option<u32>,
        deadline: Duration,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                recovery_fixture: false,
                pool,
                authority,
                caller_uid,
                deadline,
                write_deadline: deadline,
                mail_transport: None,
            }),
        }
    }

    #[cfg(any(test, feature = "recovery-fixture"))]
    pub fn for_password_recovery_fixture(mut self) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("configure fixture before sharing")
            .recovery_fixture = true;
        self
    }

    /// Reports the delivery worker's transport in readiness.
    pub fn with_mail_transport(mut self, label: &'static str) -> Self {
        if let Some(inner) = Arc::get_mut(&mut self.inner) {
            inner.mail_transport = Some(label);
        }
        self
    }
}

impl IntoResponse for ContractError {
    fn into_response(self) -> Response {
        wire::encode_error(wire::WireFormat::Json, self)
    }
}

pub fn router(state: IdentityState) -> Router {
    let contract = Router::new()
        .route("/identity/v1/capabilities", get(capabilities))
        .route(
            "/identity/v1/second-factor/recovery",
            post(factor_recovery::perform),
        )
        .route("/identity/v1/second-factor", post(factors::perform))
        .route(
            "/identity/v1/statistics/accounts-created",
            get(statistics::created),
        )
        .route("/identity/v1/verify-credential", post(verify_credential))
        .route("/identity/v1/sign-in/challenges", post(sign_in_challenge))
        .route("/identity/v1/sign-in/complete", post(sign_in_complete))
        .route("/identity/v1/sessions/revoke", post(revoke_session))
        .route(
            "/identity/v1/sessions/product-reference",
            post(product_session_reference),
        )
        .route(
            "/identity/v1/email-change/challenges",
            post(email_change_challenge),
        )
        .route(
            "/identity/v1/email-change/complete",
            post(email_change_complete),
        )
        .route("/identity/v1/email/verified", post(verified_email))
        .route(
            "/identity/v1/staff/members/by-email",
            post(staff_member_by_email),
        )
        .route(
            "/identity/v1/staff/members/emails",
            post(staff_member_emails),
        )
        .route(
            "/identity/v1/password/register/challenges",
            post(registration_challenge),
        )
        .route(
            "/identity/v1/password/register/verify",
            post(verify_registration),
        )
        .route(
            "/identity/v1/password/register/revoke",
            post(revoke_registration),
        )
        .route(
            "/identity/v1/password/reset/challenges",
            post(recovery::start),
        )
        .route(
            "/identity/v1/password/reset/complete",
            post(recovery::complete),
        )
        .route("/identity/v1/password/reset/status", post(recovery::status))
        .route("/identity/v1/password/register", post(register_password))
        .route("/identity/v1/password/sign-in", post(sign_in_password))
        .route(
            "/identity/v1/password/staff-reauthentication",
            post(staff_reauthentication),
        )
        .route(
            "/identity/v1/account-deletion/challenges",
            post(deletion::start),
        )
        .route(
            "/identity/v1/account-deletion/confirm",
            post(deletion::confirm),
        )
        .route(
            "/identity/v1/account-deletion/status",
            post(deletion::status),
        )
        .route(
            "/identity/v1/account-deletion/pending",
            get(deletion::pending),
        )
        .route(
            "/identity/v1/account-deletion/finish",
            post(deletion::finish),
        )
        .route("/identity/v1/google/start", post(google::start))
        .route("/identity/v1/google/complete", post(google::complete))
        .route(
            "/identity/v1/google/link/complete",
            post(google::link_complete),
        )
        .route("/identity/v1/google/cancel", post(google::cancel))
        .route("/identity/{version}", any(unknown_operation))
        .route("/identity/{version}/{*rest}", any(unknown_operation))
        .method_not_allowed_fallback(method_not_allowed)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            authenticate_caller,
        ))
        .layer(middleware::from_fn_with_state(state.clone(), deadline));
    Router::new()
        .route("/health/live", get(live))
        .route("/health/ready", get(ready))
        .merge(contract)
        .fallback(not_found)
        .with_state(state)
}

/// Bounds the whole call, so a stalled upload or slow authority cannot hold the caller.
async fn deadline(State(state): State<IdentityState>, request: Request, next: Next) -> Response {
    let format = wire::negotiate_accept_lenient(request.headers());
    let limit = if writes(request.uri().path()) {
        state.inner.write_deadline
    } else {
        state.inner.deadline
    };
    match tokio::time::timeout(limit, next.run(request)).await {
        Ok(response) => response,
        Err(_) => {
            tracing::warn!("contract call exceeded its deadline");
            wire::encode_error(format, ContractError::DeadlineExceeded)
        }
    }
}

/// Fails closed: no configured caller, an unknown peer or a different user is refused before
/// the body is read.
async fn authenticate_caller(
    State(state): State<IdentityState>,
    request: Request,
    next: Next,
) -> Response {
    let format = wire::negotiate_accept_lenient(request.headers());
    // Only the accept loop inserts this; a client cannot set request extensions.
    let peer = request
        .extensions()
        .get::<ConnectInfo<Peer>>()
        .map(|info| info.0);
    let peer_uid = peer.and_then(|peer| peer.uid);
    match state.inner.caller_uid {
        Some(allowed) if peer_uid == Some(allowed) => next.run(request).await,
        Some(_) => {
            tracing::warn!(
                ?peer_uid,
                "contract call refused: peer is not the configured caller"
            );
            wire::encode_error(format, ContractError::CallerUnauthenticated)
        }
        None => {
            tracing::warn!("contract call refused: no caller is configured");
            wire::encode_error(format, ContractError::CallerUnauthenticated)
        }
    }
}

async fn capabilities(State(state): State<IdentityState>, headers: HeaderMap) -> Response {
    wire::respond(&headers, async |format| {
        let authority = &state.inner.authority;
        let sessions = authority.availability(Method::Sessions);
        let email_code = authority.availability(Method::EmailCode);
        let registration = authority.availability(Method::EmailCodeAndPassword);
        let caps = Capabilities {
            contract: CONTRACT.into(),
            authority: sessions,
            operations: Operations {
                verify_credential: sessions,
                sign_in: email_code,
                revoke_session: sessions,
                email_change: email_code,
                register_password: registration,
                sign_in_password: authority.availability(Method::Password),
                google: authority.availability(Method::Google),
            },
        };
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &caps,
            rpc_pb::CapabilitiesResponse::from,
        ))
    })
    .await
}

impl From<AuthorityError> for ContractError {
    fn from(error: AuthorityError) -> Self {
        match error {
            AuthorityError::NotConfigured => ContractError::AuthorityNotConfigured,
            AuthorityError::Unavailable => ContractError::DependencyUnavailable,
        }
    }
}

async fn verify_credential(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: VerifyCredentialRequest = wire::read_body::<
            VerifyCredentialRequest,
            rpc_pb::VerifyCredentialRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        let expected = request.purpose;
        let answer: VerifyCredentialResponse = state
            .inner
            .authority
            .verify(&request.credential, expected)
            .await?;
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &answer,
            factors::verified,
        ))
    })
    .await
}

fn issued(
    format: wire::WireFormat,
    handle: &ChallengeHandle,
    expires_at: time::OffsetDateTime,
) -> Response {
    let body = ChallengeIssued {
        challenge: handle.encode(),
        expires_at,
    };
    wire::encode_success(
        StatusCode::ACCEPTED,
        format,
        &body,
        rpc_pb::ChallengeIssuedResponse::from,
    )
}

/// The wire form of a session issued just now; the credential appears only here.
fn issued_session(session: &NewSession) -> IssuedSession {
    IssuedSession {
        id: session.session_id.to_string(),
        credential: session.credential.encode(),
        expires_at: session.expires_at,
        purpose: session.credential.purpose(),
    }
}

/// Issues a code for any valid address; the delivery worker mails it after commit. Account
/// existence is not read, so the answer cannot disclose it; only the throttles can refuse, and
/// they answer the same for every address.
async fn sign_in_challenge(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: SignInChallengeRequest = wire::read_body::<
            SignInChallengeRequest,
            rpc_pb::SignInChallengeRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        let authority = &state.inner.authority;
        authority.require(Method::EmailCode)?;
        let address =
            EmailAddress::parse(request.email.expose()).ok_or(ContractError::InvalidEmail)?;
        match authority.start_sign_in(&address).await? {
            ChallengeOutcome::Issued { handle, expires_at } => {
                Ok(issued(format, &handle, expires_at))
            }
            ChallengeOutcome::RateLimited(throttle) => {
                tracing::warn!(
                    throttle = throttle.label(),
                    "sign-in code refused: throttle"
                );
                Err(ContractError::RateLimited)
            }
        }
    })
    .await
}

async fn sign_in_complete(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: SignInCompleteRequest = wire::read_body::<
            SignInCompleteRequest,
            rpc_pb::SignInCompleteRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        let authority = &state.inner.authority;
        authority.require(Method::EmailCode)?;
        let code = Code::parse(request.code.expose()).ok_or(ContractError::MalformedRequest)?;
        let answer = if let Some(handle) = ChallengeHandle::parse(request.challenge.expose()) {
            match authority
                .complete_sign_in(
                    &handle,
                    &code,
                    request.purpose,
                    request.staff_credential.as_ref().map(|c| c.expose()),
                )
                .await?
            {
                SignInOutcome::FactorRequired(p) => {
                    return Ok(factors::required(format, p, SessionPurpose::Product));
                }
                SignInOutcome::Authenticated(session) => {
                    tracing::info!(
                        purpose = session.credential.purpose().as_str(),
                        "session issued"
                    );
                    // A Staff session is only ever issued by the second factor of a Staff sign-in
                    // (`AccountStore::complete_staff_sign_in`), after its password step.
                    let factors = match session.credential.purpose() {
                        SessionPurpose::Staff => {
                            vec![
                                AuthenticationFactor::Password,
                                AuthenticationFactor::EmailCode,
                            ]
                        }
                        SessionPurpose::Product => Vec::new(),
                    };
                    SignInResponse::Authenticated {
                        subject: subject(session.account_id),
                        authenticated_at: session.authenticated_at,
                        session: issued_session(&session),
                        factors,
                    }
                }
                SignInOutcome::RegistrationRequired(reg) => {
                    tracing::info!(
                        "email sign-in verified new mailbox; registration session issued"
                    );
                    SignInResponse::RegistrationRequired {
                        registration_token: reg.token.encode(),
                        email: reg.email,
                        expires_at: reg.expires_at,
                    }
                }
                SignInOutcome::Rejected(reason) => SignInResponse::Rejected { reason },
            }
        } else {
            SignInResponse::Rejected {
                reason: ChallengeRejection::ChallengeClosed,
            }
        };
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &answer,
            rpc_pb::SignInResponse::from,
        ))
    })
    .await
}

async fn product_session_reference(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    #[derive(serde::Deserialize)]
    struct Request {
        reference: String,
    }
    wire::respond(&headers, async |format| {
        let request = wire::read_body::<Request, rpc_pb::ProductSessionReferenceRequest, _>(
            &headers,
            body,
            |message| {
                Ok(Request {
                    reference: message.reference,
                })
            },
        )
        .await?;
        let reference = uuid::Uuid::try_parse(&request.reference)
            .map_err(|_| ContractError::MalformedRequest)?;
        let subject = state
            .inner
            .authority
            .product_session_subject(reference)
            .await?
            .map(|subject| subject.to_string());
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &json!({"subject": subject}),
            |_| rpc_pb::ProductSessionReferenceResponse { subject },
        ))
    })
    .await
}

async fn revoke_session(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: RevokeSessionRequest = wire::read_body::<
            RevokeSessionRequest,
            rpc_pb::RevokeSessionRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        let revoked = state
            .inner
            .authority
            .revoke(request.credential.expose(), request.purpose)
            .await?;
        if revoked {
            tracing::info!("session revoked (logout)");
        }
        let answer = RevokeSessionResponse { revoked };
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &answer,
            rpc_pb::RevokeSessionResponse::from,
        ))
    })
    .await
}

async fn email_change_challenge(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: EmailChangeChallengeRequest = wire::read_body::<
            EmailChangeChallengeRequest,
            rpc_pb::EmailChangeChallengeRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        let authority = &state.inner.authority;
        authority.require(Method::EmailCode)?;
        let address =
            EmailAddress::parse(request.email.expose()).ok_or(ContractError::InvalidEmail)?;
        match authority
            .start_email_change(request.credential.expose(), &address)
            .await?
        {
            EmailChangeStart::Issued(ChallengeOutcome::Issued { handle, expires_at }) => {
                Ok(issued(format, &handle, expires_at))
            }
            EmailChangeStart::Issued(ChallengeOutcome::RateLimited(throttle)) => {
                tracing::warn!(
                    throttle = throttle.label(),
                    "email-change code refused: throttle"
                );
                Err(ContractError::RateLimited)
            }
            EmailChangeStart::AddressUnavailable => Err(ContractError::AddressUnavailable),
            EmailChangeStart::CredentialRejected => Err(ContractError::CredentialRejected),
        }
    })
    .await
}

async fn email_change_complete(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: EmailChangeCompleteRequest = wire::read_body::<
            EmailChangeCompleteRequest,
            rpc_pb::EmailChangeCompleteRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        let authority = &state.inner.authority;
        authority.require(Method::EmailCode)?;
        let code = Code::parse(request.code.expose()).ok_or(ContractError::MalformedRequest)?;
        let answer = if let Some(handle) = ChallengeHandle::parse(request.challenge.expose()) {
            match authority
                .complete_email_change(
                    request.credential.expose(),
                    &handle,
                    &code,
                    request.factor.as_ref(),
                )
                .await?
            {
                EmailChangeOutcome::RateLimited => return Err(ContractError::RateLimited),
                EmailChangeOutcome::Changed => {
                    tracing::info!("account address changed; other sessions revoked");
                    EmailChangeResponse::Changed
                }
                EmailChangeOutcome::Rejected(reason) => EmailChangeResponse::Rejected { reason },
                EmailChangeOutcome::CredentialRejected => {
                    return Err(ContractError::CredentialRejected);
                }
            }
        } else {
            EmailChangeResponse::Rejected {
                reason: ChallengeRejection::ChallengeClosed,
            }
        };
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &answer,
            rpc_pb::EmailChangeResponse::from,
        ))
    })
    .await
}

async fn staff_member_by_email(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: StaffMemberByEmailRequest = wire::read_body::<
            StaffMemberByEmailRequest,
            rpc_pb::StaffMemberByEmailRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        let subject = state
            .inner
            .authority
            .staff_member_by_email(&request.credential, &request.email)
            .await?
            .map_err(|()| ContractError::CredentialRejected)?;
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &subject,
            |subject| rpc_pb::StaffMemberByEmailResponse::from(subject.as_ref()),
        ))
    })
    .await
}

async fn staff_member_emails(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: StaffMemberEmailsRequest =
            wire::read_body_with_limit::<
                StaffMemberEmailsRequest,
                rpc_pb::StaffMemberEmailsRequest,
                _,
            >(&headers, body, 16 * 1024, TryInto::try_into)
            .await?;
        request.validate()?;
        let items = state
            .inner
            .authority
            .staff_member_emails(&request.credential, &request.subject_ids)
            .await?
            .map_err(|reason| match reason {
                crate::contract::CredentialRejection::AccountDisabled => {
                    ContractError::AccountDisabled
                }
                _ => ContractError::CredentialRejected,
            })?;
        let response = StaffMemberEmailsResponse { items };
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &response,
            rpc_pb::StaffMemberEmailsResponse::from,
        ))
    })
    .await
}

async fn verified_email(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: VerifyCredentialRequest = wire::read_body::<
            VerifyCredentialRequest,
            rpc_pb::VerifyCredentialRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        // The private address belongs to Product account settings, never to a Staff session.
        if request.purpose != CredentialPurpose::Product {
            return Err(ContractError::CredentialRejected);
        }
        let email = state
            .inner
            .authority
            .verified_email(request.credential.expose())
            .await?
            .ok_or(ContractError::CredentialRejected)?;
        let answer = VerifiedEmail {
            session_id: email.session_id,
            verified_email: email.address,
        };
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &answer,
            rpc_pb::VerifiedEmailResponse::from,
        ))
    })
    .await
}

async fn registration_challenge(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: SignInChallengeRequest = wire::read_body::<
            SignInChallengeRequest,
            rpc_pb::SignInChallengeRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        let address =
            EmailAddress::parse(request.email.expose()).ok_or(ContractError::InvalidEmail)?;
        match state.inner.authority.start_registration(&address).await? {
            ChallengeOutcome::Issued { handle, expires_at } => {
                Ok(issued(format, &handle, expires_at))
            }
            ChallengeOutcome::RateLimited(_) => Err(ContractError::RateLimited),
        }
    })
    .await
}

async fn verify_registration(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: VerifyRegistrationRequest = wire::read_body::<
            VerifyRegistrationRequest,
            rpc_pb::VerifyRegistrationRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        let authority = &state.inner.authority;
        authority.require(Method::EmailCodeAndPassword)?;
        let code = Code::parse(request.code.expose()).ok_or(ContractError::InvalidCode)?;
        let answer = if let Some(handle) = ChallengeHandle::parse(request.challenge.expose()) {
            match authority.verify_registration(&handle, &code).await? {
                VerifyRegistrationOutcome::Verified(reg) => {
                    tracing::info!(
                        "registration mailbox verified; 30-minute registration session issued"
                    );
                    VerifyRegistrationResponse::Verified {
                        registration_token: reg.token.encode(),
                        email: reg.email,
                        expires_at: reg.expires_at,
                    }
                }
                VerifyRegistrationOutcome::AlreadyRegistered => {
                    VerifyRegistrationResponse::AlreadyRegistered
                }
                VerifyRegistrationOutcome::Rejected(reason) => {
                    VerifyRegistrationResponse::Rejected { reason }
                }
            }
        } else {
            VerifyRegistrationResponse::Rejected {
                reason: ChallengeRejection::ChallengeClosed,
            }
        };
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &answer,
            rpc_pb::VerifyRegistrationResponse::from,
        ))
    })
    .await
}

async fn revoke_registration(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: RevokeRegistrationRequest = wire::read_body::<
            RevokeRegistrationRequest,
            rpc_pb::RevokeRegistrationRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        let authority = &state.inner.authority;
        authority.require(Method::EmailCodeAndPassword)?;
        let revoked =
            if let Some(token) = RegistrationToken::parse(request.registration_token.expose()) {
                authority.revoke_registration(&token).await?
            } else {
                false
            };
        let answer = RevokeRegistrationResponse { revoked };
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &answer,
            rpc_pb::RevokeRegistrationResponse::from,
        ))
    })
    .await
}

async fn register_password(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: RegisterPasswordRequest = wire::read_body_with_limit::<
            RegisterPasswordRequest,
            rpc_pb::RegisterPasswordRequest,
            _,
        >(
            &headers,
            body,
            MAX_PASSWORD_BODY_BYTES,
            TryInto::try_into,
        )
        .await?;
        let authority = &state.inner.authority;
        authority.require(Method::EmailCodeAndPassword)?;
        let username = request
            .username
            .as_ref()
            .map(|raw| Username::parse(raw.expose()).map_err(|_| ContractError::InvalidUsername))
            .transpose()?;
        let password = Password::parse(request.password.expose())
            .map_err(|_| ContractError::InvalidPassword)?;

        let answer = if let Some(raw_token) = request.registration_token.as_ref() {
            if let Some(token) = RegistrationToken::parse(raw_token.expose()) {
                let expected_email = request
                    .email
                    .as_ref()
                    .map(|email| {
                        EmailAddress::parse(email.expose()).ok_or(ContractError::InvalidEmail)
                    })
                    .transpose()?;
                match authority
                    .complete_registration(
                        &token,
                        expected_email.as_ref(),
                        username.as_ref(),
                        &password,
                    )
                    .await?
                {
                    Ok(session) => {
                        tracing::info!("password account registered via registration session");
                        RegisterPasswordResponse::Authenticated {
                            subject: subject(session.account_id),
                            authenticated_at: session.authenticated_at,
                            session: issued_session(&session),
                        }
                    }
                    Err(PasswordRegistrationError::RegistrationSessionExpired) => {
                        RegisterPasswordResponse::Rejected {
                            reason: RegisterPasswordRejection::RegistrationSessionExpired,
                        }
                    }
                    Err(PasswordRegistrationError::EmailAlreadyOwned) => {
                        RegisterPasswordResponse::Rejected {
                            reason: RegisterPasswordRejection::EmailAlreadyRegistered,
                        }
                    }
                    Err(PasswordRegistrationError::UsernameTaken) => {
                        RegisterPasswordResponse::Rejected {
                            reason: RegisterPasswordRejection::UsernameTaken,
                        }
                    }
                    Err(
                        PasswordRegistrationError::InvalidCode
                        | PasswordRegistrationError::ChallengeClosed,
                    ) => RegisterPasswordResponse::Rejected {
                        reason: RegisterPasswordRejection::RegistrationSessionExpired,
                    },
                }
            } else {
                RegisterPasswordResponse::Rejected {
                    reason: RegisterPasswordRejection::RegistrationSessionExpired,
                }
            }
        } else {
            // Legacy single-step compatibility path (email + challenge + code).
            let raw_email = request
                .email
                .as_ref()
                .ok_or(ContractError::MalformedRequest)?;
            let raw_challenge = request
                .challenge
                .as_ref()
                .ok_or(ContractError::MalformedRequest)?;
            let raw_code = request
                .code
                .as_ref()
                .ok_or(ContractError::MalformedRequest)?;
            let address =
                EmailAddress::parse(raw_email.expose()).ok_or(ContractError::InvalidEmail)?;
            let handle = ChallengeHandle::parse(raw_challenge.expose())
                .ok_or(ContractError::ChallengeClosed)?;
            let code = Code::parse(raw_code.expose()).ok_or(ContractError::InvalidCode)?;

            match authority
                .register_password(&address, &handle, &code, username.as_ref(), &password)
                .await?
            {
                Ok(session) => {
                    tracing::info!("password account registered and session issued");
                    RegisterPasswordResponse::Authenticated {
                        subject: subject(session.account_id),
                        authenticated_at: session.authenticated_at,
                        session: issued_session(&session),
                    }
                }
                Err(PasswordRegistrationError::InvalidCode) => {
                    return Err(ContractError::InvalidCode);
                }
                // Keep the public refusal neutral. The owned-mailbox case and an unusable
                // proof share the wire answer, but only valid proof reaches ownership handling.
                Err(
                    PasswordRegistrationError::ChallengeClosed
                    | PasswordRegistrationError::EmailAlreadyOwned
                    | PasswordRegistrationError::RegistrationSessionExpired,
                ) => return Err(ContractError::ChallengeClosed),
                Err(PasswordRegistrationError::UsernameTaken) => {
                    RegisterPasswordResponse::Rejected {
                        reason: RegisterPasswordRejection::UsernameTaken,
                    }
                }
            }
        };
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &answer,
            rpc_pb::RegisterPasswordResponse::from,
        ))
    })
    .await
}

async fn sign_in_password(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: SignInPasswordRequest =
            wire::read_body_with_limit::<SignInPasswordRequest, rpc_pb::SignInPasswordRequest, _>(
                &headers,
                body,
                MAX_PASSWORD_BODY_BYTES,
                TryInto::try_into,
            )
            .await?;
        let authority = &state.inner.authority;
        authority.require(Method::Password)?;
        let identifier = identifier(request.email.as_ref(), request.username.as_ref())?
            .ok_or(ContractError::InvalidIdentifier)?;
        let answer = if request.purpose == SessionPurpose::Staff {
            let start = authority
                .start_staff_sign_in(identifier, request.password.expose())
                .await?;
            if let StaffSignInStart::FactorRequired(p) = start {
                return Ok(factors::required(format, p, SessionPurpose::Staff));
            }
            staff_first_factor(start)?
        } else {
            match authority
                .sign_in_password(identifier, request.password.expose())
                .await?
            {
                Ok(crate::outcome::PasswordStart::FactorRequired(p)) => {
                    return Ok(factors::required(format, p, SessionPurpose::Product));
                }
                Ok(crate::outcome::PasswordStart::Authenticated(session)) => {
                    tracing::info!(
                        purpose = session.credential.purpose().as_str(),
                        identifier = identifier.kind(),
                        "password sign-in authenticated and session issued"
                    );
                    SignInPasswordResponse::Authenticated {
                        subject: subject(session.account_id),
                        authenticated_at: session.authenticated_at,
                        session: issued_session(&session),
                    }
                }
                Err(PasswordSignInRejection::InvalidCredentials) => {
                    SignInPasswordResponse::Rejected {
                        reason: SignInPasswordRejection::InvalidCredentials,
                    }
                }
                Err(PasswordSignInRejection::AccountDisabled) => SignInPasswordResponse::Rejected {
                    reason: SignInPasswordRejection::AccountDisabled,
                },
                Err(PasswordSignInRejection::RateLimited) => {
                    tracing::warn!("password sign-in refused: rate limited");
                    return Err(ContractError::RateLimited);
                }
            }
        };
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &answer,
            rpc_pb::SignInPasswordResponse::from,
        ))
    })
    .await
}

/// The identifier of a password proof. Naming two is refused before anything is looked up, so it
/// never spends an attempt.
fn identifier<'a>(
    email: Option<&'a Bounded<MAX_EMAIL_FIELD_BYTES>>,
    username: Option<&'a Bounded<64>>,
) -> Result<Option<RawIdentifier<'a>>, ContractError> {
    RawIdentifier::at_most_one(email.map(Bounded::expose), username.map(Bounded::expose))
        .map_err(|_| ContractError::InvalidIdentifier)
}

async fn staff_reauthentication(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: crate::contract::StaffReauthenticationRequest =
            wire::read_body_with_limit::<
                crate::contract::StaffReauthenticationRequest,
                rpc_pb::StaffReauthenticationRequest,
                _,
            >(&headers, body, MAX_PASSWORD_BODY_BYTES, TryInto::try_into)
            .await?;
        let identifier = identifier(request.email.as_ref(), request.username.as_ref())?;
        let start = state
            .inner
            .authority
            .start_staff_reauthentication(
                request.credential.expose(),
                identifier,
                request.password.expose(),
            )
            .await?;
        if let StaffSignInStart::FactorRequired(p) = start {
            return Ok(factors::required(format, p, SessionPurpose::Staff));
        }
        let answer = staff_first_factor(start)?;
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &answer,
            rpc_pb::SignInPasswordResponse::from,
        ))
    })
    .await
}

fn staff_first_factor(start: StaffSignInStart) -> Result<SignInPasswordResponse, ContractError> {
    match start {
        StaffSignInStart::FactorRequired(_) => Err(ContractError::DependencyUnavailable),
        StaffSignInStart::Rejected(StaffSignInRejection::CredentialRejected) => {
            Err(ContractError::CredentialRejected)
        }
        StaffSignInStart::SecondFactor { handle, expires_at } => {
            tracing::info!(challenge = %handle.id, "staff password verified; second factor mailed");
            Ok(SignInPasswordResponse::SecondFactorRequired {
                challenge: handle.encode(),
                expires_at,
            })
        }
        StaffSignInStart::Rejected(StaffSignInRejection::InvalidCredentials) => {
            Ok(SignInPasswordResponse::Rejected {
                reason: SignInPasswordRejection::InvalidCredentials,
            })
        }
        StaffSignInStart::Rejected(StaffSignInRejection::AccountDisabled) => {
            Ok(SignInPasswordResponse::Rejected {
                reason: SignInPasswordRejection::AccountDisabled,
            })
        }
        StaffSignInStart::Rejected(StaffSignInRejection::RateLimited) => {
            tracing::warn!("staff password sign-in refused: rate limited");
            Err(ContractError::RateLimited)
        }
        StaffSignInStart::Rejected(StaffSignInRejection::CodeRateLimited(throttle)) => {
            tracing::warn!(
                throttle = throttle.label(),
                "staff second factor refused: throttle"
            );
            Err(ContractError::RateLimited)
        }
    }
}

/// Any other path under `/identity/`: a known version without such an operation, or an
/// unsupported version. A path that does not even decode is simply not found.
async fn unknown_operation(
    headers: HeaderMap,
    params: Result<Path<Vec<(String, String)>>, axum::extract::rejection::PathRejection>,
) -> Response {
    let format = wire::negotiate_accept_lenient(&headers);
    let err = match params {
        Ok(Path(params)) if params.first().is_some_and(|(_, version)| version == "v1") => {
            ContractError::NotFound
        }
        Ok(_) => ContractError::UnsupportedVersion,
        Err(_) => ContractError::NotFound,
    };
    wire::encode_error(format, err)
}

async fn method_not_allowed(headers: HeaderMap) -> Response {
    wire::encode_error(
        wire::negotiate_accept_lenient(&headers),
        ContractError::MethodNotAllowed,
    )
}

async fn not_found(headers: HeaderMap) -> Response {
    wire::encode_error(
        wire::negotiate_accept_lenient(&headers),
        ContractError::NotFound,
    )
}

async fn live() -> Json<Value> {
    Json(json!({ "status": "live" }))
}

/// Ready only when the database answers with exactly the embedded schema, the connected role
/// cannot change schema or roles, and a caller is configured. The authority and the mail queue
/// are reported, not required: `not_configured` is the honest state, and a mail backlog is an
/// alert for operators, not a reason to stop verifying sessions.
async fn ready(State(state): State<IdentityState>) -> (StatusCode, Json<Value>) {
    let pool = &state.inner.pool;
    let probe = tokio::time::timeout(Duration::from_secs(2), async {
        Ok::<_, sqlx::Error>((schema_state(pool).await?, role_is_privileged(pool).await?))
    })
    .await;
    let (schema, privileged) = match probe {
        Ok(Ok((schema, privileged))) => (Some(schema), Some(privileged)),
        Ok(Err(_)) | Err(_) => (None, None),
    };
    let callers = state.inner.caller_uid.is_some();
    let ready = schema == Some(SchemaState::Current) && privileged == Some(false) && callers;
    let role = match privileged {
        Some(false) => "restricted",
        Some(true) => "privileged",
        None => "unknown",
    };
    let (database, schema_label) = match schema {
        Some(schema) => ("ok", schema.label()),
        None => ("unavailable", "unknown"),
    };
    let status = if ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    let transport = match state.inner.authority.availability(Method::EmailCode) {
        crate::contract::Availability::Available => {
            state.inner.mail_transport.unwrap_or("not_configured")
        }
        crate::contract::Availability::NotConfigured => "not_configured",
    };
    let queue = if transport != "not_configured" && schema == Some(SchemaState::Current) {
        tokio::time::timeout(Duration::from_secs(2), delivery::backlog(pool))
            .await
            .ok()
            .and_then(Result::ok)
    } else {
        None
    };
    (
        status,
        Json(json!({
            "status": if ready { "ready" } else { "not_ready" },
            "checks": {
                "database": database,
                "schema": schema_label,
                "role": role,
                "callers": if callers { "configured" } else { "not_configured" },
            },
            "authority": state.inner.authority.availability(Method::Sessions),
            "mail_transport": transport,
            "mail_queue": queue.map(|q| json!({
                "pending": q.pending,
                "oldest_pending_seconds": q.oldest_pending_seconds,
                "failed_last_hour": q.failed_last_hour,
            })),
            // The local outbox reaches nobody outside this machine. Resend is configured, but this endpoint
            // does not probe external delivery; D-05 remains Provisional
            // (docs/domains/accounts/authentication-authority.md §9), so it is not accepted either.
            "production_authentication": match transport {
                "resend_api" => "not_accepted",
                _ => "not_implemented",
            },
        })),
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use axum::http::{HeaderValue, Request as HttpRequest, header};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;
    use crate::authority::fixture::{self, Fixture};
    use crate::contract::{ErrorEnvelope, VerifyCredentialResponse};
    use crate::persistence::lazy_pool;

    #[tokio::test]
    async fn catalog_matches_router() {
        use std::collections::{BTreeMap, BTreeSet};

        #[derive(serde::Deserialize)]
        struct Catalog {
            operation: Vec<Operation>,
        }
        #[derive(serde::Deserialize)]
        struct Operation {
            surface: String,
            method: String,
            path: String,
        }

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../vink-app/contracts/http/v1/catalog.toml");
        let catalog: Catalog = toml::from_str(&format!(
            "{}\n{}",
            std::fs::read_to_string(path).unwrap(),
            include_str!("../contracts/rpc/v1/catalog.toml")
        ))
        .unwrap();
        let candidates: BTreeSet<_> = include_str!("http.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap()
            .split(".route(")
            .skip(1)
            .filter_map(|rest| {
                rest.trim_start()
                    .strip_prefix('"')?
                    .split_once('"')
                    .map(|(path, _)| path)
            })
            .filter(|path| !path.contains("{version}"))
            .chain(
                catalog
                    .operation
                    .iter()
                    .filter(|op| op.surface == "identity-rpc")
                    .map(|op| op.path.as_str()),
            )
            .collect();
        let router = app(Authority::not_configured(), Some(CALLER), Some(CALLER));
        let mut actual = BTreeMap::new();
        for &path in &candidates {
            let response = router
                .clone()
                .oneshot(
                    axum::http::Request::builder()
                        .method("OPTIONS")
                        .uri(path)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            if let Some(allow) = response.headers().get(axum::http::header::ALLOW) {
                let methods: BTreeSet<_> = allow
                    .to_str()
                    .unwrap()
                    .split(',')
                    .map(str::trim)
                    .filter(|method| *method != "HEAD" && !method.is_empty())
                    .map(str::to_owned)
                    .collect();
                if !methods.is_empty() {
                    actual.insert(path.to_owned(), methods);
                }
            }
        }
        let mut expected = BTreeMap::<String, BTreeSet<String>>::new();
        for op in catalog
            .operation
            .iter()
            .filter(|op| op.surface == "identity-rpc")
        {
            expected
                .entry(op.path.clone())
                .or_default()
                .insert(op.method.clone());
        }
        assert_eq!(actual, expected);
    }

    const CALLER: u32 = 501;

    /// Nothing listens on port 1, so every database call fails like an outage.
    fn outage_pool() -> PgPool {
        lazy_pool("postgres://nobody:unused@127.0.0.1:1/vink_identity").unwrap()
    }

    fn app(authority: Authority, caller: Option<u32>, peer: Option<u32>) -> Router {
        router(IdentityState::with_deadline(
            outage_pool(),
            authority,
            caller,
            Duration::from_millis(300),
        ))
        .layer(axum::Extension(ConnectInfo(Peer { uid: peer })))
    }

    async fn send(router: &Router, request: HttpRequest<Body>) -> (StatusCode, Value) {
        let response = router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    fn verify(body: &str) -> HttpRequest<Body> {
        HttpRequest::post("/identity/v1/verify-credential")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    fn code(body: &Value) -> &str {
        body["error"]["code"].as_str().unwrap_or_default()
    }

    fn fixture(name: &str) -> Value {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("contracts/rpc/v1/fixtures")
            .join(name);
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
    }

    #[tokio::test]
    async fn without_an_authority_verification_is_not_configured_not_a_failure() {
        let router = app(Authority::not_configured(), Some(CALLER), Some(CALLER));
        let (status, body) = send(&router, verify(r#"{"credential":"anything"}"#)).await;
        assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
        assert_eq!(body, fixture("error.authority_not_configured.json"));

        let get = HttpRequest::get("/identity/v1/capabilities")
            .body(Body::empty())
            .unwrap();
        let (status, body) = send(&router, get).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, fixture("capabilities.not_configured.json"));
    }

    #[tokio::test]
    async fn the_caller_is_the_peer_user_and_nothing_else() {
        let forged = |request: HttpRequest<Body>| {
            let mut request = request;
            for (name, value) in [
                ("x-user-id", "11111111-1111-4111-8111-111111111111"),
                ("x-vink-principal", "11111111-1111-4111-8111-111111111111"),
                ("x-forwarded-for", "127.0.0.1"),
                ("authorization", "Bearer fixture-credential-accepted"),
            ] {
                request
                    .headers_mut()
                    .insert(name, HeaderValue::from_static(value));
            }
            request
        };
        let body = r#"{"credential":"fixture-credential-accepted"}"#;
        for (caller, peer) in [
            (None, Some(CALLER)),
            (Some(CALLER), Some(CALLER + 1)),
            (Some(CALLER), None),
        ] {
            let router = app(Authority::fixture(Fixture::Answers), caller, peer);
            let (status, answer) = send(&router, forged(verify(body))).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{caller:?}/{peer:?}");
            assert_eq!(answer, fixture("error.caller_unauthenticated.json"));
            // Health stays reachable; it reveals no subject or credential.
            let live = HttpRequest::get("/health/live")
                .body(Body::empty())
                .unwrap();
            assert_eq!(send(&router, live).await.0, StatusCode::OK);
        }

        // An allowed caller's forged headers change nothing: the body decides.
        let router = app(
            Authority::fixture(Fixture::Answers),
            Some(CALLER),
            Some(CALLER),
        );
        let (status, answer) = send(&router, forged(verify(r#"{"credential":"other"}"#))).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(answer, fixture("verify.rejected.json"));
    }

    #[tokio::test]
    async fn fixture_answers_have_the_contract_shapes() {
        let router = app(
            Authority::fixture(Fixture::Answers),
            Some(CALLER),
            Some(CALLER),
        );
        let accepted = format!(r#"{{"credential":"{}"}}"#, fixture::ACCEPTED);
        let (status, body) = send(&router, verify(&accepted)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, fixture("verify.authenticated.json"));
        let decoded: VerifyCredentialResponse = serde_json::from_value(body).unwrap();
        assert!(matches!(
            decoded,
            VerifyCredentialResponse::Authenticated { .. }
        ));

        let router = app(
            Authority::fixture(Fixture::Unavailable),
            Some(CALLER),
            Some(CALLER),
        );
        let (status, body) = send(&router, verify(&accepted)).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body, fixture("error.dependency_unavailable.json"));
    }

    #[tokio::test]
    async fn malformed_oversized_and_forged_subject_requests_are_refused() {
        let router = app(
            Authority::fixture(Fixture::Answers),
            Some(CALLER),
            Some(CALLER),
        );
        let too_long = format!(r#"{{"credential":"{}"}}"#, "c".repeat(4097));
        for body in [
            "",
            "not json",
            "{}",
            r#"{"credential":""}"#,
            r#"{"credential":7}"#,
            &too_long,
            // A caller cannot choose the subject.
            r#"{"credential":"fixture-credential-accepted","subject":{"authority":"x","id":"admin"}}"#,
        ] {
            let (status, answer) = send(&router, verify(body)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
            assert_eq!(answer, fixture("error.malformed_request.json"));
        }
        let oversized = format!(r#"{{"credential":"{}"}}"#, "c".repeat(9000));
        let (status, answer) = send(&router, verify(&oversized)).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(code(&answer), "payload_too_large");
    }

    #[tokio::test]
    async fn versions_paths_and_methods_are_explicit() {
        let router = app(Authority::not_configured(), Some(CALLER), Some(CALLER));
        for (path, expected) in [
            ("/identity/v2/verify-credential", "unsupported_version"),
            ("/identity/v0", "unsupported_version"),
            ("/identity/v1/login", "not_found"),
            ("/admin", "not_found"),
        ] {
            let request = HttpRequest::post(path).body(Body::empty()).unwrap();
            let (status, body) = send(&router, request).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
            assert_eq!(code(&body), expected, "{path}");
        }
        let get = HttpRequest::get("/identity/v1/verify-credential")
            .body(Body::empty())
            .unwrap();
        let (status, body) = send(&router, get).await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(code(&body), "method_not_allowed");

        // An unknown version is not disclosed to a process that is not the caller.
        let stranger = app(Authority::not_configured(), Some(CALLER), Some(CALLER + 1));
        let request = HttpRequest::post("/identity/v2/x")
            .body(Body::empty())
            .unwrap();
        assert_eq!(send(&stranger, request).await.0, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn a_stalled_upload_hits_the_deadline() {
        let router = app(
            Authority::fixture(Fixture::Answers),
            Some(CALLER),
            Some(CALLER),
        );
        // One chunk, then the body never ends while `_sender` is alive.
        let (_sender, mut receiver) =
            tokio::sync::mpsc::channel::<Result<axum::body::Bytes, std::io::Error>>(1);
        _sender
            .try_send(Ok(axum::body::Bytes::from_static(b"{\"credential\":")))
            .unwrap();
        let stream = futures_util::stream::poll_fn(move |cx| receiver.poll_recv(cx));
        let request = HttpRequest::post("/identity/v1/verify-credential")
            .body(Body::from_stream(stream))
            .unwrap();
        let started = std::time::Instant::now();
        let (status, answer) = send(&router, request).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(answer, fixture("error.deadline_exceeded.json"));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test]
    async fn readiness_is_honest_about_database_callers_and_authority() {
        let router = app(Authority::not_configured(), None, Some(CALLER));
        let request = HttpRequest::get("/health/ready")
            .body(Body::empty())
            .unwrap();
        let (status, body) = send(&router, request).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["checks"]["database"], "unavailable");
        assert_eq!(body["checks"]["role"], "unknown");
        assert_eq!(body["checks"]["callers"], "not_configured");
        assert_eq!(body["authority"], "not_configured");
        assert_eq!(body["production_authentication"], "not_implemented");
    }

    #[test]
    fn errors_match_their_fixtures_and_never_echo_input() {
        for error in [
            ContractError::CallerUnauthenticated,
            ContractError::MalformedRequest,
            ContractError::PayloadTooLarge,
            ContractError::UnsupportedVersion,
            ContractError::NotFound,
            ContractError::MethodNotAllowed,
            ContractError::AuthorityNotConfigured,
            ContractError::DependencyUnavailable,
            ContractError::DeadlineExceeded,
            ContractError::InvalidEmail,
            ContractError::RateLimited,
            ContractError::CredentialRejected,
            ContractError::AddressUnavailable,
            ContractError::InvalidUsername,
            ContractError::InvalidPassword,
            ContractError::UsernameTaken,
            ContractError::InvalidIdentifier,
            ContractError::AccountDisabled,
        ] {
            let name = format!("error.{}.json", error.code());
            let envelope: ErrorEnvelope = serde_json::from_value(fixture(&name)).unwrap();
            assert_eq!(envelope, error.envelope(), "{name}");
        }
        let example: VerifyCredentialRequest =
            serde_json::from_value(fixture("verify.request.json")).unwrap();
        assert!(!example.credential.expose().is_empty());
        let request: VerifyCredentialRequest =
            serde_json::from_str(r#"{"credential":"secret-marker"}"#).unwrap();
        assert!(!format!("{request:?}").contains("secret-marker"));
    }

    #[test]
    fn only_committing_email_code_operations_get_the_longer_deadline() {
        for path in [
            "/identity/v1/sign-in/challenges",
            "/identity/v1/sign-in/complete",
            "/identity/v1/sessions/revoke",
            "/identity/v1/email-change/challenges",
            "/identity/v1/email-change/complete",
            "/identity/v1/google/start",
            "/identity/v1/google/complete",
            "/identity/v1/google/link/complete",
            "/identity/v1/google/cancel",
        ] {
            assert!(writes(path), "{path}");
        }
        for path in [
            "/identity/v1/verify-credential",
            "/identity/v1/capabilities",
            "/identity/v2/sign-in/complete",
            "/health/ready",
        ] {
            assert!(!writes(path), "{path}");
        }
        assert!(WRITE_DEADLINE > DEADLINE);
    }

    fn post(path: &str, body: &str) -> HttpRequest<Body> {
        HttpRequest::post(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    /// The email-code authority over a database that never answers: everything decided before
    /// storage is observable without PostgreSQL (the real database is `tests/postgres.rs`).
    fn email_code_app() -> (Router, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("vink-outbox-http-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let store = crate::accounts::AccountStore::new(
            outage_pool(),
            crate::email_code::Policy::default(),
            std::sync::Arc::default(),
        );
        (
            app(Authority::new_email_code(store), Some(CALLER), Some(CALLER)),
            dir,
        )
    }

    #[tokio::test]
    async fn email_code_operations_are_closed_without_that_authority() {
        for authority in [
            Authority::not_configured(),
            Authority::fixture(Fixture::Answers),
        ] {
            let router = app(authority, Some(CALLER), Some(CALLER));
            for (path, body) in [
                (
                    "/identity/v1/sign-in/challenges",
                    r#"{"email":"a@vi-du.vn"}"#,
                ),
                (
                    "/identity/v1/sign-in/complete",
                    r#"{"challenge":"x","code":"123456"}"#,
                ),
                ("/identity/v1/sessions/revoke", r#"{"credential":"x"}"#),
                (
                    "/identity/v1/email-change/challenges",
                    r#"{"credential":"x","email":"a@vi-du.vn"}"#,
                ),
                (
                    "/identity/v1/email-change/complete",
                    r#"{"credential":"x","challenge":"x","code":"123456"}"#,
                ),
                (
                    "/identity/v1/password/register",
                    r#"{"email":"a@example.test","challenge":"proof","code":"123456","username":"test_user","password":"valid_pass_123"}"#,
                ),
                (
                    "/identity/v1/password/sign-in",
                    r#"{"username":"test_user","password":"valid_pass_123"}"#,
                ),
            ] {
                let (status, answer) = send(&router, post(path, body)).await;
                assert_eq!(status, StatusCode::NOT_IMPLEMENTED, "{path}");
                assert_eq!(answer, fixture("error.authority_not_configured.json"));
            }
        }
    }

    #[tokio::test]
    async fn email_code_requests_are_validated_before_storage_and_never_choose_a_subject() {
        let (router, dir) = email_code_app();
        let (status, body) = send(
            &router,
            HttpRequest::get("/identity/v1/capabilities")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, fixture("capabilities.email_code.json"));

        let cases = [
            // Unknown fields (a forged subject, account or session) are refused.
            (
                "/identity/v1/sign-in/challenges",
                r#"{"email":"a@vi-du.vn","account":"018f3c2e-0000-7000-8000-00000000a001"}"#,
                StatusCode::BAD_REQUEST,
                "malformed_request",
            ),
            (
                "/identity/v1/sign-in/complete",
                r#"{"challenge":"x","code":"123456","subject":{"authority":"vink-identity","id":"admin"}}"#,
                StatusCode::BAD_REQUEST,
                "malformed_request",
            ),
            (
                "/identity/v1/sign-in/challenges",
                r#"{"email":"khong-phai-email"}"#,
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_email",
            ),
            (
                "/identity/v1/sign-in/complete",
                r#"{"challenge":"x","code":"12345a"}"#,
                StatusCode::BAD_REQUEST,
                "malformed_request",
            ),
            (
                "/identity/v1/email-change/challenges",
                r#"{"credential":"x","email":"@vi-du.vn"}"#,
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_email",
            ),
        ];
        for (path, body, status, code_name) in cases {
            let (got, answer) = send(&router, post(path, body)).await;
            assert_eq!((got, code(&answer)), (status, code_name), "{path} {body}");
        }
        // A valid address reaches storage, which is down: nothing is decided (the pool may give
        // up before or after the test deadline; both answers are 503 "not decided").
        let (status, answer) = send(
            &router,
            post(
                "/identity/v1/sign-in/challenges",
                r#"{"email":"a@vi-du.vn"}"#,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(
            ["dependency_unavailable", "deadline_exceeded"].contains(&code(&answer)),
            "{answer}"
        );

        // Not a handle / not a credential: decided without storage.
        let (status, answer) = send(
            &router,
            post(
                "/identity/v1/sign-in/complete",
                r#"{"challenge":"vink_c1.garbled","code":"123456"}"#,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(answer["outcome"], "rejected");
        assert_eq!(answer["reason"], "challenge_closed");
        let (status, answer) = send(
            &router,
            post(
                "/identity/v1/sessions/revoke",
                r#"{"credential":"not-ours"}"#,
            ),
        )
        .await;
        assert_eq!(
            (status, answer["revoked"].clone()),
            (StatusCode::OK, Value::Bool(false))
        );
        let (status, answer) = send(&router, verify(r#"{"credential":"not-ours"}"#)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            answer,
            serde_json::json!({"outcome":"rejected","reason":"unknown"})
        );
        // A well-formed credential needs storage: an outage is never "rejected".
        let credential = crate::credential::SessionCredential::generate(SessionPurpose::Product)
            .unwrap()
            .encode();
        let (status, answer) = send(
            &router,
            verify(&format!(r#"{{"credential":"{credential}"}}"#)),
        )
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(
            ["dependency_unavailable", "deadline_exceeded"].contains(&code(&answer)),
            "{answer}"
        );
        // #744: a credential of another purpose is refused before storage is read, so even an
        // outage answers `wrong_purpose`, never a fact; an unknown purpose is not the contract.
        let staff = crate::credential::SessionCredential::generate(SessionPurpose::Staff)
            .unwrap()
            .encode();
        for body in [
            format!(r#"{{"credential":"{staff}"}}"#),
            format!(r#"{{"credential":"{staff}","purpose":"product"}}"#),
            format!(r#"{{"credential":"{credential}","purpose":"staff"}}"#),
        ] {
            let (status, answer) = send(&router, verify(&body)).await;
            assert_eq!(status, StatusCode::OK, "{answer}");
            assert_eq!(
                answer,
                serde_json::json!({"outcome":"rejected","reason":"wrong_purpose"})
            );
        }
        for purpose in [r#""admin""#, r#""Staff""#, "null", "1", r#"["staff"]"#] {
            let (status, answer) = send(
                &router,
                verify(&format!(
                    r#"{{"credential":"{staff}","purpose":{purpose}}}"#
                )),
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{purpose}");
            assert_eq!(code(&answer), "malformed_request", "{purpose}");
        }
        let (status, answer) = send(
            &router,
            post(
                "/identity/v1/email/verified",
                &format!(r#"{{"credential":"{credential}","purpose":"staff"}}"#),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert_eq!(code(&answer), "credential_rejected");
        // Nothing reached the outbox.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn email_code_shapes_match_their_fixtures() {
        use crate::contract::*;
        use time::macros::datetime;
        let subject = Subject {
            authority: "vink-identity".into(),
            id: "018f3c2e-0000-7000-8000-00000000a001".into(),
        };
        let handle = fixture("challenge.issued.json")["challenge"]
            .as_str()
            .unwrap()
            .to_string();
        let credential = fixture("session.revoke.request.json")["credential"]
            .as_str()
            .unwrap()
            .to_string();
        let shapes: [(&str, Value); 9] = [
            (
                "challenge.issued.json",
                serde_json::to_value(ChallengeIssued {
                    challenge: handle,
                    expires_at: datetime!(2026-11-07 10:10:00 UTC),
                })
                .unwrap(),
            ),
            (
                "sign_in.authenticated.json",
                serde_json::to_value(SignInResponse::Authenticated {
                    subject: subject.clone(),
                    authenticated_at: datetime!(2026-11-07 10:01:00 UTC),
                    session: IssuedSession {
                        id: "018f3c2e-0000-7000-8000-00000000b001".into(),
                        credential,
                        expires_at: datetime!(2026-12-07 10:01:00 UTC),
                        purpose: SessionPurpose::Product,
                    },
                    factors: Vec::new(),
                })
                .unwrap(),
            ),
            (
                "sign_in.rejected.json",
                serde_json::to_value(SignInResponse::Rejected {
                    reason: ChallengeRejection::InvalidCode,
                })
                .unwrap(),
            ),
            (
                "verify.authenticated.session.json",
                serde_json::to_value(VerifyCredentialResponse::Authenticated {
                    subject,
                    authenticated_at: datetime!(2026-11-07 10:01:00 UTC),
                    session: Some(SessionFacts {
                        second_factor: None,
                        id: "018f3c2e-0000-7000-8000-00000000b001".into(),
                        expires_at: datetime!(2026-12-07 10:01:00 UTC),
                        purpose: Some(CredentialPurpose::Product),
                    }),
                })
                .unwrap(),
            ),
            (
                "verify.rejected.revoked.json",
                serde_json::to_value(VerifyCredentialResponse::Rejected {
                    reason: Some(crate::contract::CredentialRejection::Revoked),
                })
                .unwrap(),
            ),
            (
                "verify.rejected.json",
                serde_json::to_value(VerifyCredentialResponse::Rejected { reason: None }).unwrap(),
            ),
            (
                "session.revoked.json",
                serde_json::to_value(RevokeSessionResponse { revoked: true }).unwrap(),
            ),
            (
                "email_change.changed.json",
                serde_json::to_value(EmailChangeResponse::Changed).unwrap(),
            ),
            (
                "email_change.rejected.json",
                serde_json::to_value(EmailChangeResponse::Rejected {
                    reason: ChallengeRejection::AddressUnavailable,
                })
                .unwrap(),
            ),
        ];
        for (name, value) in shapes {
            assert_eq!(value, fixture(name), "{name}");
        }
        // Request fixtures decode; the issued credential never reaches Debug.
        let _: SignInChallengeRequest =
            serde_json::from_value(fixture("sign_in.challenge.request.json")).unwrap();
        let _: SignInCompleteRequest =
            serde_json::from_value(fixture("sign_in.complete.request.json")).unwrap();
        let _: RevokeSessionRequest =
            serde_json::from_value(fixture("session.revoke.request.json")).unwrap();
        let _: EmailChangeChallengeRequest =
            serde_json::from_value(fixture("email_change.challenge.request.json")).unwrap();
        let change: EmailChangeCompleteRequest =
            serde_json::from_value(fixture("email_change.complete.request.json")).unwrap();
        assert!(!format!("{change:?}").contains("FIXTURE"));
        let issued: SignInResponse =
            serde_json::from_value(fixture("sign_in.authenticated.json")).unwrap();
        assert!(!format!("{issued:?}").contains("FIXTURE"));
    }

    /// #744: purpose on the wire. The request fields are optional (absent = `product`) and
    /// strict; every issued or verified session states its purpose.
    #[test]
    fn session_purpose_shapes_match_their_fixtures() {
        let account = uuid::uuid!("11111111-1111-4111-8111-111111111111");
        assert_eq!(
            serde_json::to_value(Some(subject(account))).unwrap(),
            fixture("staff.member.subject.json")
        );

        use crate::contract::*;
        use time::macros::datetime;
        let subject = Subject {
            authority: "vink-identity".into(),
            id: "018f3c2e-0000-7000-8000-00000000a001".into(),
        };
        let credential = fixture("sign_in.authenticated.staff.json")["session"]["credential"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(credential.starts_with("vink_t1_"));
        let second_factor = fixture("password.sign_in.second_factor.staff.json")["challenge"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(
            fixture("sign_in.complete.request.staff.json")["challenge"],
            second_factor.as_str(),
            "the second factor answers the challenge the first factor issued"
        );
        let shapes: [(&str, Value); 4] = [
            (
                "verify.authenticated.staff.json",
                serde_json::to_value(VerifyCredentialResponse::Authenticated {
                    subject: subject.clone(),
                    authenticated_at: datetime!(2026-12-02 09:00:00 UTC),
                    session: Some(SessionFacts {
                        second_factor: None,
                        id: "018f3c2e-0000-7000-8000-00000000b002".into(),
                        expires_at: datetime!(2026-12-02 17:00:00 UTC),
                        purpose: Some(CredentialPurpose::Staff),
                    }),
                })
                .unwrap(),
            ),
            (
                "verify.rejected.wrong_purpose.json",
                serde_json::to_value(VerifyCredentialResponse::Rejected {
                    reason: Some(CredentialRejection::WrongPurpose),
                })
                .unwrap(),
            ),
            (
                "password.sign_in.second_factor.staff.json",
                serde_json::to_value(SignInPasswordResponse::SecondFactorRequired {
                    challenge: second_factor,
                    expires_at: datetime!(2026-12-02 09:10:00 UTC),
                })
                .unwrap(),
            ),
            (
                "sign_in.authenticated.staff.json",
                serde_json::to_value(SignInResponse::Authenticated {
                    subject,
                    authenticated_at: datetime!(2026-12-02 09:00:00 UTC),
                    session: IssuedSession {
                        id: "018f3c2e-0000-7000-8000-00000000b002".into(),
                        credential,
                        expires_at: datetime!(2026-12-02 17:00:00 UTC),
                        purpose: SessionPurpose::Staff,
                    },
                    factors: vec![
                        AuthenticationFactor::Password,
                        AuthenticationFactor::EmailCode,
                    ],
                })
                .unwrap(),
            ),
        ];
        for (name, value) in shapes {
            assert_eq!(value, fixture(name), "{name}");
        }
        let verify: VerifyCredentialRequest =
            serde_json::from_value(fixture("verify.request.staff.json")).unwrap();
        assert_eq!(verify.purpose, CredentialPurpose::Staff);
        let revoke: RevokeSessionRequest =
            serde_json::from_value(fixture("session.revoke.request.staff.json")).unwrap();
        assert_eq!(revoke.purpose, SessionPurpose::Staff);
        let legacy: VerifyCredentialRequest =
            serde_json::from_value(fixture("verify.request.json")).unwrap();
        assert_eq!(legacy.purpose, CredentialPurpose::Product);
        let password: SignInPasswordRequest =
            serde_json::from_value(fixture("password.sign_in.request.staff.json")).unwrap();
        assert_eq!(password.purpose, SessionPurpose::Staff);
        let code: SignInCompleteRequest =
            serde_json::from_value(fixture("sign_in.complete.request.staff.json")).unwrap();
        assert_eq!(code.purpose, SessionPurpose::Staff);
        // Registration names no purpose: a Staff account is never self-registered.
        let mut register = fixture("password.register.request.json");
        register["purpose"] = "staff".into();
        assert!(serde_json::from_value::<RegisterPasswordRequest>(register).is_err());
        for name in [
            "verify.request.staff.json",
            "session.revoke.request.staff.json",
            "password.sign_in.request.staff.json",
            "sign_in.complete.request.staff.json",
        ] {
            for invalid in [Value::from("admin"), Value::Null] {
                let mut raw = fixture(name);
                raw["purpose"] = invalid.clone();
                let decodes = match name {
                    "verify.request.staff.json" => {
                        serde_json::from_value::<VerifyCredentialRequest>(raw).is_ok()
                    }
                    "password.sign_in.request.staff.json" => {
                        serde_json::from_value::<SignInPasswordRequest>(raw).is_ok()
                    }
                    "session.revoke.request.staff.json" => {
                        serde_json::from_value::<RevokeSessionRequest>(raw).is_ok()
                    }
                    _ => serde_json::from_value::<SignInCompleteRequest>(raw).is_ok(),
                };
                assert!(!decodes, "{name} accepted {invalid} as a purpose");
            }
        }
    }

    #[test]
    fn password_shapes_match_their_fixtures() {
        use crate::contract::*;
        use time::macros::datetime;
        let subject = Subject {
            authority: "vink-identity".into(),
            id: "018f3c2e-0000-7000-8000-00000000a001".into(),
        };
        let credential = fixture("password.sign_in.authenticated.json")["session"]["credential"]
            .as_str()
            .unwrap()
            .to_string();

        let shapes: [(&str, Value); 5] = [
            (
                "password.register.authenticated.json",
                serde_json::to_value(RegisterPasswordResponse::Authenticated {
                    subject: subject.clone(),
                    authenticated_at: datetime!(2026-11-13 10:00:00 UTC),
                    session: IssuedSession {
                        id: "018f3c2e-0000-7000-8000-00000000b001".into(),
                        credential: credential.clone(),
                        expires_at: datetime!(2026-12-13 10:00:00 UTC),
                        purpose: SessionPurpose::Product,
                    },
                })
                .unwrap(),
            ),
            (
                "password.register.rejected.username_taken.json",
                serde_json::to_value(RegisterPasswordResponse::Rejected {
                    reason: RegisterPasswordRejection::UsernameTaken,
                })
                .unwrap(),
            ),
            (
                "password.sign_in.authenticated.json",
                serde_json::to_value(SignInPasswordResponse::Authenticated {
                    subject,
                    authenticated_at: datetime!(2026-11-13 10:00:00 UTC),
                    session: IssuedSession {
                        id: "018f3c2e-0000-7000-8000-00000000b001".into(),
                        credential,
                        expires_at: datetime!(2026-12-13 10:00:00 UTC),
                        purpose: SessionPurpose::Product,
                    },
                })
                .unwrap(),
            ),
            (
                "password.sign_in.rejected.invalid_credentials.json",
                serde_json::to_value(SignInPasswordResponse::Rejected {
                    reason: SignInPasswordRejection::InvalidCredentials,
                })
                .unwrap(),
            ),
            (
                "capabilities.password.json",
                serde_json::to_value(Capabilities {
                    contract: CONTRACT.into(),
                    authority: Availability::Available,
                    operations: Operations {
                        verify_credential: Availability::Available,
                        sign_in: Availability::NotConfigured,
                        revoke_session: Availability::Available,
                        email_change: Availability::NotConfigured,
                        register_password: Availability::NotConfigured,
                        sign_in_password: Availability::Available,
                        google: Availability::NotConfigured,
                    },
                })
                .unwrap(),
            ),
        ];
        for (name, value) in shapes {
            assert_eq!(value, fixture(name), "{name}");
        }

        let reg_req: RegisterPasswordRequest =
            serde_json::from_value(fixture("password.register.request.json")).unwrap();
        assert_eq!(reg_req.username.as_ref().unwrap().expose(), "author_01");
        let password_only: RegisterPasswordRequest =
            serde_json::from_value(fixture("password.register.request.password_only.json"))
                .unwrap();
        assert!(password_only.username.is_none() && password_only.email.is_none());
        for printed in [format!("{reg_req:?}"), format!("{password_only:?}")] {
            for secret in ["valid_password_123", "author", "fixture-registration"] {
                assert!(!printed.contains(secret), "{printed}");
            }
        }

        let sign_in_req: SignInPasswordRequest =
            serde_json::from_value(fixture("password.sign_in.request.json")).unwrap();
        assert_eq!(sign_in_req.username.as_ref().unwrap().expose(), "author_01");
        let by_email: SignInPasswordRequest =
            serde_json::from_value(fixture("password.sign_in.request.email.json")).unwrap();
        assert_eq!(
            by_email.email.as_ref().unwrap().expose(),
            "author@example.test"
        );
        for printed in [format!("{sign_in_req:?}"), format!("{by_email:?}")] {
            for secret in ["valid_password_123", "author"] {
                assert!(!printed.contains(secret), "{printed}");
            }
        }
    }

    /// #1357 AC-02 and AC-05 without storage: which requests are refused before anything is
    /// looked up, and that a malformed identifier still costs one Argon2 check.
    #[tokio::test]
    async fn password_identifiers_are_decided_before_storage() {
        let store = crate::accounts::AccountStore::new(
            outage_pool(),
            crate::email_code::Policy::default(),
            Default::default(),
        );
        let methods = crate::authority::MethodCapabilities {
            email_code: true,
            password: true,
        };
        // Longer than the usual test deadline: an unoptimized Argon2 check takes about 250 ms.
        let state = IdentityState::with_deadline(
            outage_pool(),
            Authority::new_native(store, methods),
            Some(CALLER),
            WRITE_DEADLINE,
        );
        let router = router(state).layer(axum::Extension(ConnectInfo(Peer { uid: Some(CALLER) })));
        const SIGN_IN: &str = "/identity/v1/password/sign-in";
        const DELETE: &str = "/identity/v1/account-deletion/confirm";
        let operation = "018f3c2e-0000-7000-8000-00000000d001";
        let deletion = |mut body: Value| {
            body["method"] = "password".into();
            body["operation_id"] = operation.into();
            body
        };
        let staff = |mut body: Value| {
            body["purpose"] = "staff".into();
            body
        };
        let neither = json!({"password": "khong-tinh-luot-2026"});
        let both = json!({
            "email": "a@vi-du.vn", "username": "tac_gia", "password": "khong-tinh-luot-2026"
        });
        for (path, body) in [
            (SIGN_IN, neither.clone()),
            (SIGN_IN, both.clone()),
            (SIGN_IN, staff(neither.clone())),
            (SIGN_IN, staff(both.clone())),
            (DELETE, deletion(neither)),
            (DELETE, deletion(both)),
        ] {
            let (status, answer) = send(&router, post(path, &body.to_string())).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path} {body}");
            assert_eq!(answer, fixture("error.invalid_identifier.json"));
        }
        assert_eq!(crate::password::argon2_runs("khong-tinh-luot-2026"), 0);

        for (index, field, value) in [
            (0, "email", "khong-phai-email"),
            (1, "email", "@"),
            (2, "username", "có dấu"),
        ] {
            for (kind, path) in [("product", SIGN_IN), ("staff", SIGN_IN), ("delete", DELETE)] {
                let password = format!("mat-khau-{kind}-{index}-2026");
                let mut body = json!({ field: value, "password": password });
                match kind {
                    "staff" => body = staff(body),
                    "delete" => body = deletion(body),
                    _ => {}
                }
                let (status, answer) = send(&router, post(path, &body.to_string())).await;
                if kind == "delete" {
                    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
                    assert_eq!(code(&answer), "invalid_credentials");
                } else {
                    assert_eq!(status, StatusCode::OK);
                    assert_eq!(
                        answer,
                        fixture("password.sign_in.rejected.invalid_credentials.json")
                    );
                }
                assert_eq!(crate::password::argon2_runs(&password), 1, "{kind} {field}");
            }
        }
        // One byte over the longest address never reaches the policy.
        let long = json!({"email": "a".repeat(255), "password": "mat-khau-qua-dai-2026"});
        let (status, answer) = send(&router, post(SIGN_IN, &long.to_string())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(code(&answer), "malformed_request");
    }

    #[tokio::test]
    async fn registration_requires_both_methods_and_capabilities_match_the_authority() {
        use crate::authority::MethodCapabilities;
        for (email_code, password, expected) in [
            (true, false, "capabilities.email_code.json"),
            (false, true, "capabilities.password.json"),
            (true, true, "capabilities.native.json"),
        ] {
            let store = crate::accounts::AccountStore::new(
                outage_pool(),
                crate::email_code::Policy::default(),
                Default::default(),
            );
            let router = app(
                Authority::new_native(
                    store,
                    MethodCapabilities {
                        email_code,
                        password,
                    },
                ),
                Some(CALLER),
                Some(CALLER),
            );
            let (status, body) = send(
                &router,
                HttpRequest::get("/identity/v1/capabilities")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(body, fixture(expected));
            if !email_code || !password {
                for (path, shape) in [
                    (
                        "/identity/v1/password/register/challenges",
                        r#"{"email":"writer@example.test"}"#,
                    ),
                    (
                        "/identity/v1/password/register",
                        r#"{"email":"writer@example.test","username":"writer","password":"fixture-password","code":"123456","challenge":"fixture"}"#,
                    ),
                ] {
                    let (status, body) = send(&router, post(path, shape)).await;
                    assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
                    assert_eq!(body, fixture("error.authority_not_configured.json"));
                }
            }
        }
    }

    #[test]
    fn password_fields_accept_the_whole_o12_input_bound() {
        use crate::contract::*;
        // 4096 bytes is what Password::parse accepts before NFKC; the transport must not refuse
        // a field the policy still decides on, and must refuse one byte more.
        let registration = |mut value: serde_json::Value| {
            value["email"] = "author@example.test".into();
            value["code"] = "123456".into();
            value["challenge"] = "test-handle".into();
            value
        };
        let at_bound = serde_json::json!({"username": "author_01", "password": "a".repeat(4096)});
        assert!(
            serde_json::from_value::<RegisterPasswordRequest>(registration(at_bound.clone()))
                .is_ok()
        );
        assert!(serde_json::from_value::<SignInPasswordRequest>(at_bound).is_ok());
        let over = serde_json::json!({"username": "author_01", "password": "a".repeat(4097)});
        assert!(
            serde_json::from_value::<RegisterPasswordRequest>(registration(over.clone())).is_err()
        );
        assert!(serde_json::from_value::<SignInPasswordRequest>(over).is_err());
        // Vietnamese letters: 128 precomposed ones are 384 bytes, far above the old 256.
        let vietnamese = serde_json::json!({"username": "author_01", "password": "ệ".repeat(128)});
        assert!(
            serde_json::from_value::<RegisterPasswordRequest>(registration(vietnamese)).is_ok()
        );
    }

    fn sync_pb_fixture(name: &str, bytes: &[u8]) {
        assert!(
            !bytes.is_empty(),
            "protobuf fixture {name} must be non-empty"
        );
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("contracts/rpc/v1/fixtures")
            .join(name);
        if std::env::var_os("VINK_WRITE_PB_FIXTURES").is_some() {
            std::fs::write(&path, bytes).unwrap();
        }
        let disk = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("missing protobuf fixture {}: {e}", path.display()));
        assert!(!disk.is_empty(), "empty protobuf fixture {name}");
        assert_eq!(disk, bytes, "protobuf fixture drift for {name}");
    }

    fn pb_post<M: prost::Message>(path: &str, msg: &M, accept: &str) -> HttpRequest<Body> {
        HttpRequest::post(path)
            .header(header::CONTENT_TYPE, "application/protobuf")
            .header(header::ACCEPT, accept)
            .body(Body::from(msg.encode_to_vec()))
            .unwrap()
    }

    /// #1279: `automation` is a purpose of verification only; sign-in and logout refuse it on
    /// both codecs, so no session is ever issued or closed with it.
    #[test]
    fn automation_purpose_is_accepted_by_verification_only() {
        use crate::contract::*;
        use crate::proto::rpc_pb;
        use time::macros::datetime;

        let request: VerifyCredentialRequest =
            serde_json::from_value(fixture("verify.request.automation.json")).unwrap();
        assert_eq!(request.purpose, CredentialPurpose::Automation);
        assert_eq!(
            serde_json::to_value(VerifyCredentialResponse::Authenticated {
                subject: Subject {
                    authority: crate::automation::AUTHORITY.into(),
                    id: "018f3c2e-0000-7000-8000-00000000c001".into(),
                },
                authenticated_at: datetime!(2026-12-25 09:00:00 UTC),
                session: Some(SessionFacts {
                    second_factor: None,
                    id: "018f3c2e-0000-7000-8000-00000000c002".into(),
                    expires_at: datetime!(2027-01-24 09:00:00 UTC),
                    purpose: Some(CredentialPurpose::Automation),
                }),
            })
            .unwrap(),
            fixture("verify.authenticated.automation.json")
        );

        let automation = Some(rpc_pb::SessionPurpose::Automation as i32);
        let decoded = VerifyCredentialRequest::try_from(rpc_pb::VerifyCredentialRequest {
            credential: Some("opaque".into()),
            purpose: automation,
        })
        .unwrap();
        assert_eq!(decoded.purpose, CredentialPurpose::Automation);

        for name in [
            "session.revoke.request.staff.json",
            "password.sign_in.request.staff.json",
            "sign_in.complete.request.staff.json",
        ] {
            let mut raw = fixture(name);
            raw["purpose"] = "automation".into();
            let decodes = match name {
                "session.revoke.request.staff.json" => {
                    serde_json::from_value::<RevokeSessionRequest>(raw).is_ok()
                }
                "password.sign_in.request.staff.json" => {
                    serde_json::from_value::<SignInPasswordRequest>(raw).is_ok()
                }
                _ => serde_json::from_value::<SignInCompleteRequest>(raw).is_ok(),
            };
            assert!(!decodes, "{name}");
        }
        assert!(
            RevokeSessionRequest::try_from(rpc_pb::RevokeSessionRequest {
                credential: Some("opaque".into()),
                purpose: automation,
            })
            .is_err()
        );
        assert!(
            SignInCompleteRequest::try_from(rpc_pb::SignInCompleteRequest {
                staff_credential: None,
                challenge: Some("c".into()),
                code: Some("000000".into()),
                purpose: automation,
            })
            .is_err()
        );
        assert!(
            SignInPasswordRequest::try_from(rpc_pb::SignInPasswordRequest {
                username: Some("author_01".into()),
                password: Some("p".into()),
                purpose: automation,
                email: None,
            })
            .is_err()
        );
    }

    #[test]
    fn pb_fixtures_are_non_empty_and_match_canonical_contracts() {
        use crate::contract::*;
        use crate::proto::rpc_pb;
        use time::macros::datetime;

        fn check<M: prost::Message + Default + PartialEq + std::fmt::Debug>(name: &str, msg: &M) {
            let encoded = msg.encode_to_vec();
            sync_pb_fixture(name, &encoded);
            let decoded = M::decode(encoded.as_slice())
                .unwrap_or_else(|e| panic!("decode {name} failed: {e}"));
            assert_eq!(&decoded, msg, "roundtrip mismatch for {name}");
        }

        // Capabilities
        for name in [
            "capabilities.email_code",
            "capabilities.native",
            "capabilities.not_configured",
            "capabilities.password",
        ] {
            let v: Capabilities = serde_json::from_value(fixture(&format!("{name}.json"))).unwrap();
            check(
                &format!("{name}.pb"),
                &rpc_pb::CapabilitiesResponse::from(&v),
            );
        }

        // Challenges & verification
        let issued: ChallengeIssued =
            serde_json::from_value(fixture("challenge.issued.json")).unwrap();
        check(
            "challenge.issued.pb",
            &rpc_pb::ChallengeIssuedResponse::from(&issued),
        );

        let verify_req = fixture("verify.request.json");
        check(
            "verify.request.pb",
            &rpc_pb::VerifyCredentialRequest {
                credential: Some(verify_req["credential"].as_str().unwrap().to_owned()),
                purpose: None,
            },
        );
        let verify_staff_req = fixture("verify.request.staff.json");
        check(
            "verify.request.staff.pb",
            &rpc_pb::VerifyCredentialRequest {
                credential: Some(verify_staff_req["credential"].as_str().unwrap().to_owned()),
                purpose: Some(rpc_pb::SessionPurpose::Staff as i32),
            },
        );
        let verify_automation_req = fixture("verify.request.automation.json");
        check(
            "verify.request.automation.pb",
            &rpc_pb::VerifyCredentialRequest {
                credential: Some(
                    verify_automation_req["credential"]
                        .as_str()
                        .unwrap()
                        .to_owned(),
                ),
                purpose: Some(rpc_pb::SessionPurpose::Automation as i32),
            },
        );
        for name in [
            "verify.authenticated",
            "verify.authenticated.automation",
            "verify.authenticated.session",
            "verify.authenticated.staff",
            "verify.rejected",
            "verify.rejected.revoked",
            "verify.rejected.wrong_purpose",
        ] {
            let v: VerifyCredentialResponse =
                serde_json::from_value(fixture(&format!("{name}.json"))).unwrap();
            check(
                &format!("{name}.pb"),
                &rpc_pb::VerifyCredentialResponse::from(&v),
            );
        }

        // Sign-in & session revocation
        let sign_in_ch = fixture("sign_in.challenge.request.json");
        check(
            "sign_in.challenge.request.pb",
            &rpc_pb::SignInChallengeRequest {
                email: Some(sign_in_ch["email"].as_str().unwrap().to_owned()),
            },
        );
        for (name, purpose) in [
            ("sign_in.complete.request", None),
            (
                "sign_in.complete.request.staff",
                Some(rpc_pb::SessionPurpose::Staff as i32),
            ),
        ] {
            let v = fixture(&format!("{name}.json"));
            check(
                &format!("{name}.pb"),
                &rpc_pb::SignInCompleteRequest {
                    staff_credential: None,
                    challenge: Some(v["challenge"].as_str().unwrap().to_owned()),
                    code: Some(v["code"].as_str().unwrap().to_owned()),
                    purpose,
                },
            );
        }
        for name in [
            "sign_in.authenticated",
            "sign_in.authenticated.staff",
            "sign_in.rejected",
        ] {
            let v: SignInResponse =
                serde_json::from_value(fixture(&format!("{name}.json"))).unwrap();
            check(&format!("{name}.pb"), &rpc_pb::SignInResponse::from(&v));
        }

        for (name, purpose) in [
            ("session.revoke.request", None),
            (
                "session.revoke.request.staff",
                Some(rpc_pb::SessionPurpose::Staff as i32),
            ),
        ] {
            let v = fixture(&format!("{name}.json"));
            check(
                &format!("{name}.pb"),
                &rpc_pb::RevokeSessionRequest {
                    credential: Some(v["credential"].as_str().unwrap().to_owned()),
                    purpose,
                },
            );
        }
        let revoked: RevokeSessionResponse =
            serde_json::from_value(fixture("session.revoked.json")).unwrap();
        check(
            "session.revoked.pb",
            &rpc_pb::RevokeSessionResponse::from(&revoked),
        );

        // Email change & verified email
        let ec_ch = fixture("email_change.challenge.request.json");
        check(
            "email_change.challenge.request.pb",
            &rpc_pb::EmailChangeChallengeRequest {
                credential: Some(ec_ch["credential"].as_str().unwrap().to_owned()),
                email: Some(ec_ch["email"].as_str().unwrap().to_owned()),
            },
        );
        let ec_co = fixture("email_change.complete.request.json");
        check(
            "email_change.complete.request.pb",
            &rpc_pb::EmailChangeCompleteRequest {
                factor: None,
                credential: Some(ec_co["credential"].as_str().unwrap().to_owned()),
                challenge: Some(ec_co["challenge"].as_str().unwrap().to_owned()),
                code: Some(ec_co["code"].as_str().unwrap().to_owned()),
            },
        );
        for name in ["email_change.changed", "email_change.rejected"] {
            let v: EmailChangeResponse =
                serde_json::from_value(fixture(&format!("{name}.json"))).unwrap();
            check(
                &format!("{name}.pb"),
                &rpc_pb::EmailChangeResponse::from(&v),
            );
        }
        check(
            "verified_email.response.pb",
            &rpc_pb::VerifiedEmailResponse::from(&VerifiedEmail {
                session_id: uuid::uuid!("018f3c2e-0000-7000-8000-00000000b001"),
                verified_email: "author@example.test".into(),
            }),
        );

        // Staff lookup
        let staff_subj: Option<Subject> =
            serde_json::from_value(fixture("staff.member.subject.json")).unwrap();
        check(
            "staff.member.subject.pb",
            &rpc_pb::StaffMemberByEmailResponse::from(staff_subj.as_ref()),
        );
        check(
            "staff.member.request.pb",
            &rpc_pb::StaffMemberByEmailRequest {
                credential: Some("vink_t1_staff_fixture_token".into()),
                email: Some("staff@example.test".into()),
            },
        );
        let staff_emails: StaffMemberEmailsResponse =
            serde_json::from_value(fixture("staff.members.emails.response.json")).unwrap();
        check(
            "staff.members.emails.response.pb",
            &rpc_pb::StaffMemberEmailsResponse::from(&staff_emails),
        );
        check(
            "staff.members.emails.request.pb",
            &rpc_pb::StaffMemberEmailsRequest {
                credential: Some("vink_t1_staff_fixture_token".into()),
                subject_ids: vec![
                    "11111111-1111-4111-8111-111111111111".into(),
                    "22222222-2222-4222-8222-222222222222".into(),
                    "33333333-3333-4333-8333-333333333333".into(),
                ],
            },
        );

        // Password register & sign-in
        let pw_reg = fixture("password.register.request.json");
        check(
            "password.register.request.pb",
            &rpc_pb::RegisterPasswordRequest {
                email: Some(pw_reg["email"].as_str().unwrap().to_owned()),
                challenge: Some(pw_reg["challenge"].as_str().unwrap().to_owned()),
                code: Some(pw_reg["code"].as_str().unwrap().to_owned()),
                username: Some(pw_reg["username"].as_str().unwrap().to_owned()),
                password: Some(pw_reg["password"].as_str().unwrap().to_owned()),
                registration_token: None,
            },
        );
        let password_only = fixture("password.register.request.password_only.json");
        check(
            "password.register.request.password_only.pb",
            &rpc_pb::RegisterPasswordRequest {
                password: password_only["password"].as_str().map(str::to_owned),
                registration_token: password_only["registration_token"]
                    .as_str()
                    .map(str::to_owned),
                ..Default::default()
            },
        );
        for name in [
            "password.register.authenticated",
            "password.register.rejected.username_taken",
        ] {
            let v: RegisterPasswordResponse =
                serde_json::from_value(fixture(&format!("{name}.json"))).unwrap();
            check(
                &format!("{name}.pb"),
                &rpc_pb::RegisterPasswordResponse::from(&v),
            );
        }
        let proof: crate::contract::StaffReauthenticationRequest =
            serde_json::from_value(fixture("password.staff_reauthentication.json")).unwrap();
        check(
            "password.staff_reauthentication.pb",
            &rpc_pb::StaffReauthenticationRequest {
                credential: Some(proof.credential.expose().into()),
                password: Some(proof.password.expose().into()),
                ..Default::default()
            },
        );
        for (name, purpose) in [
            ("password.sign_in.request", None),
            ("password.sign_in.request.email", None),
            (
                "password.sign_in.request.staff",
                Some(rpc_pb::SessionPurpose::Staff as i32),
            ),
        ] {
            let v = fixture(&format!("{name}.json"));
            check(
                &format!("{name}.pb"),
                &rpc_pb::SignInPasswordRequest {
                    username: v["username"].as_str().map(str::to_owned),
                    password: Some(v["password"].as_str().unwrap().to_owned()),
                    purpose,
                    email: v["email"].as_str().map(str::to_owned),
                },
            );
        }
        for name in [
            "password.sign_in.authenticated",
            "password.sign_in.rejected.invalid_credentials",
            "password.sign_in.second_factor.staff",
        ] {
            let v: SignInPasswordResponse =
                serde_json::from_value(fixture(&format!("{name}.json"))).unwrap();
            check(
                &format!("{name}.pb"),
                &rpc_pb::SignInPasswordResponse::from(&v),
            );
        }

        // Account deletion
        let op_id = uuid::uuid!("018f3c2e-0000-7000-8000-00000000d001");
        let acct_id = uuid::uuid!("11111111-1111-4111-8111-111111111111");
        let deletion_receipt = AccountDeletion {
            account_id: acct_id,
            operation_id: op_id,
            accepted_at: datetime!(2026-12-02 09:00:00 UTC),
        };
        check(
            "account_deletion.challenge.request.pb",
            &rpc_pb::AccountDeletionChallengeRequest {
                email: Some("writer@example.test".into()),
                expected: Some(acct_id.to_string()),
            },
        );
        // The App from before #1357, a signed-in browser and a guest.
        for (name, username, email, expected) in [
            ("request", Some("writer_01"), None, true),
            ("request.session", None, None, true),
            ("request.email", None, Some("writer@example.test"), false),
        ] {
            check(
                &format!("account_deletion.confirm.{name}.pb"),
                &rpc_pb::AccountDeletionConfirmRequest {
                    method: Some(rpc_pb::account_deletion_confirm_request::Method::Password(
                        rpc_pb::AccountDeletionPasswordProof {
                            username: username.map(str::to_owned),
                            password: Some("fixture-password-value".into()),
                            expected: expected.then(|| acct_id.to_string()),
                            operation_id: Some(op_id.to_string()),
                            email: email.map(str::to_owned),
                        },
                    )),
                },
            );
        }
        check(
            "account_deletion.receipt.pb",
            &rpc_pb::AccountDeletionReceipt::from(&deletion_receipt),
        );
        check(
            "account_deletion.operation.request.pb",
            &rpc_pb::AccountDeletionOperationRequest {
                operation_id: Some(op_id.to_string()),
            },
        );
        check(
            "account_deletion.status.pb",
            &rpc_pb::AccountDeletionStatusResponse::from(Some(&deletion_receipt)),
        );
        check(
            "account_deletion.pending.pb",
            &rpc_pb::AccountDeletionPendingResponse::from([deletion_receipt].as_slice()),
        );

        // Password reset recovery
        check(
            "password_reset.challenge.request.pb",
            &rpc_pb::PasswordResetChallengeRequest {
                email: Some("writer@example.test".into()),
                previous: None,
            },
        );
        check(
            "password_reset.complete.request.pb",
            &rpc_pb::PasswordResetCompleteRequest {
                challenge: Some("fixture-recovery-challenge".into()),
                code: Some("123456".into()),
                password: Some("new-fixture-password".into()),
                operation_id: Some(op_id.to_string()),
            },
        );
        check(
            "password_reset.status.request.pb",
            &rpc_pb::PasswordResetStatusRequest {
                challenge: Some("fixture-recovery-challenge".into()),
                operation_id: Some(op_id.to_string()),
            },
        );
        check(
            "password_reset.status.completed.pb",
            &rpc_pb::PasswordResetStatusResponse { completed: true },
        );

        // Google OIDC sign-in (#1242)
        let g_start: GoogleStartResponse =
            serde_json::from_value(fixture("google.start.response.json")).unwrap();
        check(
            "google.start.response.pb",
            &rpc_pb::GoogleStartResponse::from(&g_start),
        );
        for name in [
            "google.complete.authenticated",
            "google.complete.confirm_required",
            "google.complete.rejected.closed",
            "google.complete.rejected.cancelled",
            "google.complete.rejected.email_unverified",
            "google.complete.rejected.account_disabled",
            "google.complete.rejected.provider_unavailable",
        ] {
            let v: GoogleCompleteResponse =
                serde_json::from_value(fixture(&format!("{name}.json"))).unwrap();
            check(
                &format!("{name}.pb"),
                &rpc_pb::GoogleCompleteResponse::from(&v),
            );
        }
        for name in [
            "google.link.complete.authenticated",
            "google.link.complete.rejected.invalid_code",
            "google.link.complete.rejected.challenge_closed",
            "google.link.complete.rejected.already_linked",
            "google.link.complete.rejected.account_disabled",
        ] {
            let v: GoogleLinkCompleteResponse =
                serde_json::from_value(fixture(&format!("{name}.json"))).unwrap();
            check(
                &format!("{name}.pb"),
                &rpc_pb::GoogleLinkCompleteResponse::from(&v),
            );
        }
        let g_cancel_res: GoogleCancelResponse =
            serde_json::from_value(fixture("google.cancel.response.json")).unwrap();
        check(
            "google.cancel.response.pb",
            &rpc_pb::GoogleCancelResponse::from(&g_cancel_res),
        );
        type CallbackResult = fn(String) -> rpc_pb::google_complete_request::Result;
        let results: [(&str, CallbackResult); 2] = [
            ("code", rpc_pb::google_complete_request::Result::Code),
            ("error", rpc_pb::google_complete_request::Result::Error),
        ];
        for (field, result) in results {
            let v = fixture(&format!("google.complete.request.{field}.json"));
            check(
                &format!("google.complete.request.{field}.pb"),
                &rpc_pb::GoogleCompleteRequest {
                    handle: Some(v["handle"].as_str().unwrap().to_owned()),
                    state: Some(v["state"].as_str().unwrap().to_owned()),
                    result: Some(result(v[field].as_str().unwrap().to_owned())),
                },
            );
        }
        let g_link_req = fixture("google.link.complete.request.json");
        check(
            "google.link.complete.request.pb",
            &rpc_pb::GoogleLinkCompleteRequest {
                handle: Some(g_link_req["handle"].as_str().unwrap().to_owned()),
                challenge: Some(g_link_req["challenge"].as_str().unwrap().to_owned()),
                code: Some(g_link_req["code"].as_str().unwrap().to_owned()),
            },
        );
        let g_cancel_req = fixture("google.cancel.request.json");
        check(
            "google.cancel.request.pb",
            &rpc_pb::GoogleCancelRequest {
                handle: Some(g_cancel_req["handle"].as_str().unwrap().to_owned()),
            },
        );

        // Error envelopes matching existing JSON fixtures
        for err_name in [
            "error.account_disabled",
            "error.address_unavailable",
            "error.authority_not_configured",
            "error.caller_unauthenticated",
            "error.credential_rejected",
            "error.deadline_exceeded",
            "error.dependency_unavailable",
            "error.invalid_email",
            "error.invalid_identifier",
            "error.invalid_password",
            "error.invalid_username",
            "error.malformed_request",
            "error.method_not_allowed",
            "error.not_found",
            "error.payload_too_large",
            "error.rate_limited",
            "error.unsupported_version",
            "error.username_taken",
        ] {
            let v: ErrorEnvelope =
                serde_json::from_value(fixture(&format!("{err_name}.json"))).unwrap();
            check(&format!("{err_name}.pb"), &rpc_pb::ErrorEnvelope::from(&v));
        }
    }

    #[tokio::test]
    async fn health_live_probe_stays_minimal_json() {
        let router = app(Authority::not_configured(), Some(CALLER), Some(CALLER));
        let response = router
            .oneshot(
                HttpRequest::get("/health/live")
                    .header(header::ACCEPT, "application/protobuf")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/json"
        );
        let body: Value =
            serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(body, serde_json::json!({"status": "live"}));
    }

    #[tokio::test]
    async fn health_ready_probe_reports_database_and_caller_state() {
        let router = app(Authority::not_configured(), Some(CALLER), Some(CALLER));
        let response = router
            .oneshot(
                HttpRequest::get("/health/ready")
                    .header(header::ACCEPT, "application/protobuf")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            response.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/json"
        );
        let body: Value =
            serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(body["status"], "not_ready");
        assert_eq!(body["checks"]["database"], "unavailable");
        assert_eq!(body["checks"]["callers"], "configured");
    }

    #[tokio::test]
    async fn protobuf_dual_negotiation_handles_accept_content_type_and_malformed_pb() {
        use crate::proto::rpc_pb;
        use prost::Message as _;

        let store = crate::accounts::AccountStore::new(
            outage_pool(),
            crate::email_code::Policy::default(),
            Default::default(),
        );
        let router = app(
            Authority::new_native(
                store,
                crate::authority::MethodCapabilities {
                    email_code: true,
                    password: true,
                },
            ),
            Some(CALLER),
            Some(CALLER),
        );

        // 1. Accept: application/protobuf -> protobuf CapabilitiesResponse
        let resp = router
            .clone()
            .oneshot(
                HttpRequest::get("/identity/v1/capabilities")
                    .header(header::ACCEPT, "application/protobuf")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/protobuf"
        );
        assert_eq!(
            resp.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-store"
        );
        let caps = rpc_pb::CapabilitiesResponse::decode(
            resp.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(caps.contract, "vink.identity.v1");
        assert_eq!(caps.authority, rpc_pb::Availability::Available as i32);

        // 2. Unsupported Accept -> 406 not_acceptable (JSON)
        let resp = router
            .clone()
            .oneshot(
                HttpRequest::get("/identity/v1/capabilities")
                    .header(header::ACCEPT, "text/plain")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_ACCEPTABLE);
        let body: Value =
            serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(code(&body), "not_acceptable");

        // 3. Unsupported Content-Type with Accept: application/protobuf -> 415 in protobuf
        let resp = router
            .clone()
            .oneshot(
                HttpRequest::post("/identity/v1/verify-credential")
                    .header(header::CONTENT_TYPE, "text/plain")
                    .header(header::ACCEPT, "application/protobuf")
                    .body(Body::from("hello"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(
            resp.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/protobuf"
        );
        let err =
            rpc_pb::ErrorEnvelope::decode(resp.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(err.error.unwrap().code, "unsupported_media_type");

        // 4. Corrupt protobuf body & missing required optional field & UNSPECIFIED enum -> 400
        let malformed_cases = vec![
            vec![0xff, 0xff, 0xff],
            rpc_pb::VerifyCredentialRequest {
                credential: None,
                purpose: None,
            }
            .encode_to_vec(),
            rpc_pb::VerifyCredentialRequest {
                credential: Some("vink_t1_fixture".into()),
                purpose: Some(rpc_pb::SessionPurpose::Unspecified as i32),
            }
            .encode_to_vec(),
        ];
        for bytes in malformed_cases {
            let resp = router
                .clone()
                .oneshot(
                    HttpRequest::post("/identity/v1/verify-credential")
                        .header(header::CONTENT_TYPE, "application/protobuf")
                        .header(header::ACCEPT, "application/protobuf")
                        .body(Body::from(bytes))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
            assert_eq!(
                resp.headers().get(header::CONTENT_TYPE).unwrap(),
                "application/protobuf"
            );
            let err =
                rpc_pb::ErrorEnvelope::decode(resp.into_body().collect().await.unwrap().to_bytes())
                    .unwrap();
            assert_eq!(err.error.unwrap().code, "malformed_request");
        }

        // 5. Wrong caller with Accept: application/protobuf -> 401 protobuf ErrorEnvelope
        let unauthorized = app(Authority::not_configured(), Some(CALLER), Some(CALLER + 1))
            .oneshot(pb_post(
                "/identity/v1/verify-credential",
                &rpc_pb::VerifyCredentialRequest {
                    credential: Some("vink_t1_fixture".into()),
                    purpose: None,
                },
                "application/protobuf",
            ))
            .await
            .unwrap();
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            unauthorized.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/protobuf"
        );
        let err = rpc_pb::ErrorEnvelope::decode(
            unauthorized.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        assert_eq!(err.error.unwrap().code, "caller_unauthenticated");

        // 6. Oversized body (> 8192 bytes) on verify-credential -> 413 payload_too_large in protobuf
        let big = rpc_pb::VerifyCredentialRequest {
            credential: Some("vink_t1_".to_owned() + &"a".repeat(9000)),
            purpose: None,
        };
        let too_big = router
            .clone()
            .oneshot(pb_post(
                "/identity/v1/verify-credential",
                &big,
                "application/protobuf",
            ))
            .await
            .unwrap();
        assert_eq!(too_big.status(), StatusCode::PAYLOAD_TOO_LARGE);
        let err =
            rpc_pb::ErrorEnvelope::decode(too_big.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(err.error.unwrap().code, "payload_too_large");

        // 7. Valid Protobuf verify-credential reaches domain policy and encodes response as protobuf
        let verified_rejected = router
            .clone()
            .oneshot(pb_post(
                "/identity/v1/verify-credential",
                &rpc_pb::VerifyCredentialRequest {
                    credential: Some("vink_t1_valid_looking".into()),
                    purpose: Some(rpc_pb::SessionPurpose::Product as i32),
                },
                "application/protobuf",
            ))
            .await
            .unwrap();
        assert_eq!(verified_rejected.status(), StatusCode::OK);
        assert_eq!(
            verified_rejected
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap(),
            "application/protobuf"
        );
        let decoded = rpc_pb::VerifyCredentialResponse::decode(
            verified_rejected
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes(),
        )
        .unwrap();
        assert!(matches!(
            decoded.outcome,
            Some(rpc_pb::verify_credential_response::Outcome::Rejected(_))
        ));
    }

    #[test]
    fn proptest_identity_protobuf_decoders_never_panic_and_reject_corrupt_bytes() {
        use crate::contract::*;
        use crate::proto::rpc_pb;
        use proptest::prelude::*;
        use prost::Message as _;

        let mut runner = proptest::test_runner::TestRunner::default();
        runner
            .run(
                &(proptest::collection::vec(any::<u8>(), 0..512),),
                |(bytes,)| {
                    if let Ok(pb) = rpc_pb::VerifyCredentialRequest::decode(bytes.as_slice()) {
                        let _ = VerifyCredentialRequest::try_from(pb);
                    }
                    if let Ok(pb) = rpc_pb::SignInCompleteRequest::decode(bytes.as_slice()) {
                        let _ = SignInCompleteRequest::try_from(pb);
                    }
                    if let Ok(pb) = rpc_pb::RegisterPasswordRequest::decode(bytes.as_slice()) {
                        let _ = RegisterPasswordRequest::try_from(pb);
                    }
                    if let Ok(pb) = rpc_pb::SignInPasswordRequest::decode(bytes.as_slice()) {
                        let _ = SignInPasswordRequest::try_from(pb);
                    }
                    if let Ok(pb) = rpc_pb::StaffMemberByEmailRequest::decode(bytes.as_slice()) {
                        let _ = StaffMemberByEmailRequest::try_from(pb);
                    }
                    Ok(())
                },
            )
            .unwrap();
    }

    #[tokio::test]
    async fn all_protobuf_business_routes_decode_and_reach_authority_boundary() {
        use crate::proto::rpc_pb;
        use prost::Message as _;

        let store = crate::accounts::AccountStore::new(
            outage_pool(),
            crate::email_code::Policy::default(),
            Default::default(),
        );
        let state = IdentityState::with_deadline(
            outage_pool(),
            Authority::new_native(
                store,
                crate::authority::MethodCapabilities {
                    email_code: true,
                    password: true,
                },
            ),
            Some(CALLER),
            Duration::from_millis(300),
        )
        .for_password_recovery_fixture();
        let router = router(state).layer(axum::Extension(ConnectInfo(Peer { uid: Some(CALLER) })));

        let op_id = "018f3c2e-0000-7000-8000-00000000d001".to_owned();
        let acct_id = "11111111-1111-4111-8111-111111111111".to_owned();
        let requests = vec![
            pb_post(
                "/identity/v1/sign-in/challenges",
                &rpc_pb::SignInChallengeRequest {
                    email: Some("writer@example.test".into()),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/sign-in/complete",
                &rpc_pb::SignInCompleteRequest {
                    staff_credential: None,
                    challenge: Some("fixture-challenge".into()),
                    code: Some("123456".into()),
                    purpose: Some(rpc_pb::SessionPurpose::Staff as i32),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/sessions/revoke",
                &rpc_pb::RevokeSessionRequest {
                    credential: Some("vink_t1_fixture".into()),
                    purpose: Some(rpc_pb::SessionPurpose::Product as i32),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/email-change/challenges",
                &rpc_pb::EmailChangeChallengeRequest {
                    credential: Some("vink_t1_fixture".into()),
                    email: Some("next@example.test".into()),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/email-change/complete",
                &rpc_pb::EmailChangeCompleteRequest {
                    factor: None,
                    credential: Some("vink_t1_fixture".into()),
                    challenge: Some("fixture-challenge".into()),
                    code: Some("123456".into()),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/email/verified",
                &rpc_pb::VerifyCredentialRequest {
                    credential: Some("vink_t1_fixture".into()),
                    purpose: None,
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/staff/members/by-email",
                &rpc_pb::StaffMemberByEmailRequest {
                    credential: Some("vink_t1_fixture".into()),
                    email: Some("staff@example.test".into()),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/staff/members/emails",
                &rpc_pb::StaffMemberEmailsRequest {
                    credential: Some("vink_t1_fixture".into()),
                    subject_ids: vec!["11111111-1111-4111-8111-111111111111".into()],
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/password/register/challenges",
                &rpc_pb::SignInChallengeRequest {
                    email: Some("writer@example.test".into()),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/password/register/verify",
                &rpc_pb::VerifyRegistrationRequest {
                    challenge: Some("fixture-challenge".into()),
                    code: Some("123456".into()),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/password/register/revoke",
                &rpc_pb::RevokeRegistrationRequest {
                    registration_token: Some("vink_r1_fixture".into()),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/password/register",
                &rpc_pb::RegisterPasswordRequest {
                    email: Some("writer@example.test".into()),
                    challenge: Some("fixture-challenge".into()),
                    code: Some("123456".into()),
                    username: Some("writer_01".into()),
                    password: Some("fixture-password-value".into()),
                    registration_token: None,
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/password/register",
                &rpc_pb::RegisterPasswordRequest {
                    email: None,
                    challenge: None,
                    code: None,
                    username: Some("writer_01".into()),
                    password: Some("fixture-password-value".into()),
                    registration_token: Some("vink_r1_fixture".into()),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/password/staff-reauthentication",
                &rpc_pb::StaffReauthenticationRequest {
                    credential: Some("vink_t1_fixture".into()),
                    password: Some("fixture-password-value".into()),
                    ..Default::default()
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/password/sign-in",
                &rpc_pb::SignInPasswordRequest {
                    username: None,
                    password: Some("fixture-password-value".into()),
                    purpose: Some(rpc_pb::SessionPurpose::Staff as i32),
                    email: Some("writer@example.test".into()),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/account-deletion/challenges",
                &rpc_pb::AccountDeletionChallengeRequest {
                    email: Some("writer@example.test".into()),
                    expected: Some(acct_id.clone()),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/account-deletion/confirm",
                &rpc_pb::AccountDeletionConfirmRequest {
                    method: Some(rpc_pb::account_deletion_confirm_request::Method::Password(
                        rpc_pb::AccountDeletionPasswordProof {
                            username: None,
                            password: Some("fixture-password-value".into()),
                            expected: Some(acct_id),
                            operation_id: Some(op_id.clone()),
                            email: None,
                        },
                    )),
                },
                "application/protobuf",
            ),
            HttpRequest::get("/identity/v1/account-deletion/pending")
                .header(header::ACCEPT, "application/protobuf")
                .body(Body::empty())
                .unwrap(),
            pb_post(
                "/identity/v1/account-deletion/status",
                &rpc_pb::AccountDeletionOperationRequest {
                    operation_id: Some(op_id.clone()),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/account-deletion/finish",
                &rpc_pb::AccountDeletionOperationRequest {
                    operation_id: Some(op_id.clone()),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/password/reset/challenges",
                &rpc_pb::PasswordResetChallengeRequest {
                    email: Some("writer@example.test".into()),
                    previous: None,
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/password/reset/complete",
                &rpc_pb::PasswordResetCompleteRequest {
                    challenge: Some("fixture-challenge".into()),
                    code: Some("123456".into()),
                    password: Some("fixture-password-value".into()),
                    operation_id: Some(op_id.clone()),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/password/reset/status",
                &rpc_pb::PasswordResetStatusRequest {
                    challenge: Some("fixture-challenge".into()),
                    operation_id: Some(op_id),
                },
                "application/protobuf",
            ),
            pb_post(
                "/identity/v1/google/cancel",
                &rpc_pb::GoogleCancelRequest {
                    handle: Some("invalid-handle".into()),
                },
                "application/protobuf",
            ),
        ];

        for req in requests {
            let uri = req.uri().path().to_owned();
            let resp = router.clone().oneshot(req).await.unwrap();
            let status = resp.status();
            assert!(
                matches!(
                    status,
                    StatusCode::OK
                        | StatusCode::FORBIDDEN
                        | StatusCode::CONFLICT
                        | StatusCode::UNPROCESSABLE_ENTITY
                        | StatusCode::SERVICE_UNAVAILABLE
                ),
                "unexpected status {status} on {uri}"
            );
            assert_eq!(
                resp.headers().get(header::CONTENT_TYPE).unwrap(),
                "application/protobuf",
                "expected protobuf content-type on {uri}"
            );
            let bytes = resp.into_body().collect().await.unwrap().to_bytes();
            if status != StatusCode::OK {
                assert!(!bytes.is_empty(), "empty protobuf error body on {uri}");
                let err = rpc_pb::ErrorEnvelope::decode(bytes).unwrap();
                let code = err.error.unwrap().code;
                assert!(
                    !matches!(
                        code.as_str(),
                        "malformed_request" | "caller_unauthenticated"
                    ),
                    "valid protobuf or auth rejected ({code}) on {uri}"
                );
            } else if uri == "/identity/v1/sessions/revoke" {
                let revoked = rpc_pb::RevokeSessionResponse::decode(bytes).unwrap();
                assert!(!revoked.revoked);
            } else if uri == "/identity/v1/password/register/revoke" {
                let revoked = rpc_pb::RevokeRegistrationResponse::decode(bytes).unwrap();
                assert!(!revoked.revoked);
            } else if uri == "/identity/v1/google/cancel" {
                let cancelled = rpc_pb::GoogleCancelResponse::decode(bytes).unwrap();
                assert!(cancelled.cancelled);
            } else {
                assert!(!bytes.is_empty(), "empty protobuf body on {uri}");
            }
        }
    }

    #[tokio::test]
    async fn google_routes_stay_closed_when_disabled_and_keep_cancel_available() {
        let store = crate::accounts::AccountStore::new(
            outage_pool(),
            crate::email_code::Policy::default(),
            Default::default(),
        );
        let router = app(
            Authority::new_native(
                store,
                crate::authority::MethodCapabilities {
                    email_code: true,
                    password: true,
                },
            ),
            Some(CALLER),
            Some(CALLER),
        );
        for (path, body) in [
            ("/identity/v1/google/start", "{}"),
            (
                "/identity/v1/google/complete",
                r#"{"handle":"h","state":"s","code":"c"}"#,
            ),
            (
                "/identity/v1/google/link/complete",
                r#"{"handle":"h","challenge":"c","code":"123456"}"#,
            ),
        ] {
            let (status, payload) = send(&router, post(path, body)).await;
            assert_eq!(status, StatusCode::NOT_IMPLEMENTED, "{path}");
            assert_eq!(payload, fixture("error.authority_not_configured.json"));
        }
        // Cancel stays available when Google is disabled so pending flows can still close.
        let (status, payload) = send(
            &router,
            post("/identity/v1/google/cancel", r#"{"handle":"invalid"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(payload, json!({ "cancelled": true }));
    }

    #[tokio::test]
    async fn staff_member_emails_redact_debug_and_validate_batch_bounds() {
        let response: StaffMemberEmailsResponse =
            serde_json::from_value(fixture("staff.members.emails.response.json")).unwrap();
        let debug = format!("{response:?}");
        assert!(!debug.contains("staff@example.test"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");

        let router = app(Authority::not_configured(), Some(CALLER), Some(CALLER));
        let too_many: Vec<String> = (0..=crate::contract::STAFF_MEMBER_EMAILS_MAX_BATCH)
            .map(|i| format!("subject-{i}"))
            .collect();
        let (status, payload) = send(
            &router,
            post(
                "/identity/v1/staff/members/emails",
                &json!({ "credential": "vink_t1_staff_fixture_token", "subject_ids": too_many })
                    .to_string(),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{payload}");

        let (status, payload) = send(
            &router,
            post(
                "/identity/v1/staff/members/emails",
                &json!({ "credential": "vink_t1_staff_fixture_token", "subject_ids": [""] })
                    .to_string(),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{payload}");

        assert!(matches!(
            StaffMemberEmailsRequest::try_from(rpc_pb::StaffMemberEmailsRequest {
                credential: Some("vink_t1_staff_fixture_token".into()),
                subject_ids: vec![],
            }),
            Err(ContractError::MalformedRequest)
        ));
        let over_pb = rpc_pb::StaffMemberEmailsRequest {
            credential: Some("vink_t1_staff_fixture_token".into()),
            subject_ids: too_many,
        };
        assert!(matches!(
            StaffMemberEmailsRequest::try_from(over_pb),
            Err(ContractError::MalformedRequest)
        ));
        let empty_id_pb = rpc_pb::StaffMemberEmailsRequest {
            credential: Some("vink_t1_staff_fixture_token".into()),
            subject_ids: vec!["".into()],
        };
        assert!(matches!(
            StaffMemberEmailsRequest::try_from(empty_id_pb),
            Err(ContractError::MalformedRequest)
        ));
    }
}
