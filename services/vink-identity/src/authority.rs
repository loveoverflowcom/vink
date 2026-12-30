//! The authentication authority behind the contract.
//!
//! The application layer of Identity: the transport maps a request to one use case here, the use
//! case checks that the configuration serves its method and orchestrates the store, and the
//! store decides inside one transaction. Callers never receive the store.
//!
//! Configurations in a built binary:
//! - [`Authority::not_configured`] (default): every verification answers `authority_not_configured`.
//! - [`Authority::new_email_code`] (`VINK_IDENTITY_AUTHORITY=email-code`, D-05/S-03 spike):
//!   native accounts proven by a one-time code sent to the address, with opaque server-side sessions.
//! - [`Authority::new_password`] (`VINK_IDENTITY_AUTHORITY=password`, ACC-03, O-12):
//!   native accounts with username and Argon2id password credentials, without mail dependency.
//! - [`Authority::new_native`] with both methods, which also serves registration.
//!
//! Production authentication stays NOT_IMPLEMENTED until a real transport, edge rate limits
//! and an independent security review exist.
//!
//! The positive fixture below compiles only into this crate's unit tests; it proves response
//! shapes and is never a fallback.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::accounts::{AccountStore, StaffAccountEmail, StoreError};
use crate::automation;
use crate::contract::{
    Availability, Credential, CredentialPurpose, CredentialRejection, SessionFacts, SessionPurpose,
    StaffMemberEmailEntry, StaffMemberEmailStatus, Subject, VerifyCredentialResponse,
};
use crate::credential::{AUTHORITY, ChallengeHandle};
use crate::email_code::{Code, EmailAddress, RegistrationToken};
use crate::external::{ExternalProvider, ExternalSignInHandle};
use crate::google::{GoogleError, GoogleOidc};
use crate::identifier::{PasswordSubject, RawIdentifier, SignInIdentifier};
use crate::outcome::{
    ChallengeOutcome, DeletionReceipt, DeletionRejection, EmailChangeOutcome, EmailChangeStart,
    ExternalLinkOutcome, ExternalSignInCancel, ExternalSignInConsume, ExternalSignInOutcome,
    ExternalSignInRejection, NewSession, PasswordRegistrationError, PasswordSignInRejection,
    SessionEmail, SignInOutcome, StaffSignInRejection, StaffSignInStart, StartedExternalSignIn,
    VerifyRegistrationOutcome,
};
use crate::password::{Password, Username};

/// Latest moment of a Google callback at which its decision (T2) may still open. The App stops
/// waiting at 4.5 s, so this leaves T2 about a second to lock, commit and answer.
const GOOGLE_T2_CUTOFF: Duration = Duration::from_millis(3500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AuthorityError {
    /// No authority exists to ask; a configuration state, not an outage.
    NotConfigured,
    /// The authority or its storage could not answer; nothing was decided.
    Unavailable,
}

impl From<StoreError> for AuthorityError {
    fn from(StoreError::Unavailable: StoreError) -> Self {
        AuthorityError::Unavailable
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MethodCapabilities {
    pub email_code: bool,
    pub password: bool,
}

/// A group of operations that one configuration either serves or answers `not_configured`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
    /// Session operations of any native configuration: verify, revoke, verified address,
    /// deletion receipts.
    Sessions,
    /// Email-code sign-in, email change and the code proof for deletion.
    EmailCode,
    /// Username/password sign-in and the password proof for deletion.
    Password,
    /// Password registration and recovery: needs both native methods.
    EmailCodeAndPassword,
    /// Google OIDC sign-in: requires `native` (both password and email-code) and configured OIDC.
    Google,
}

/// The configured authority. Each use case checks its method before it reaches the store, so
/// a caller cannot run an operation the configuration does not serve, and the storage behind the
/// authority is not part of its interface.
#[derive(Debug)]
pub struct Authority {
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    NotConfigured,
    Native {
        store: Box<AccountStore>,
        methods: MethodCapabilities,
        google: Option<GoogleOidc>,
    },
    #[cfg(test)]
    Fixture(fixture::Fixture),
}

impl Authority {
    /// Every verification answers `authority_not_configured`.
    pub fn not_configured() -> Self {
        Self {
            kind: Kind::NotConfigured,
        }
    }

    pub fn new_email_code(store: AccountStore) -> Self {
        Self::new_native(
            store,
            MethodCapabilities {
                email_code: true,
                password: false,
            },
        )
    }

    pub fn new_password(store: AccountStore) -> Self {
        Self::new_native(
            store,
            MethodCapabilities {
                email_code: false,
                password: true,
            },
        )
    }

    pub fn new_native(store: AccountStore, methods: MethodCapabilities) -> Self {
        Self {
            kind: Kind::Native {
                store: Box::new(store),
                methods,
                google: None,
            },
        }
    }

    /// Enables Google OIDC sign-in on a `native` authority (both password and email-code).
    /// Ignored if the authority lacks either native method.
    pub fn with_google(mut self, oidc: GoogleOidc) -> Self {
        if let Kind::Native {
            methods, google, ..
        } = &mut self.kind
            && methods.email_code
            && methods.password
        {
            *google = Some(oidc);
        }
        self
    }

    #[cfg(test)]
    pub(crate) fn fixture(fixture: fixture::Fixture) -> Self {
        Self {
            kind: Kind::Fixture(fixture),
        }
    }

    /// What capabilities and readiness report for `method`. The test fixture reports the session
    /// operations as available although it serves only `verify`.
    pub(crate) fn availability(&self, method: Method) -> Availability {
        let available = match &self.kind {
            Kind::NotConfigured => false,
            Kind::Native {
                methods, google, ..
            } => serves(*methods, method, google.is_some()),
            #[cfg(test)]
            Kind::Fixture(_) => method == Method::Sessions,
        };
        if available {
            Availability::Available
        } else {
            Availability::NotConfigured
        }
    }

    /// `Err(NotConfigured)` unless `method` can run now. A transport calls this before it
    /// validates a request, so an unconfigured operation answers the same for every body.
    pub(crate) fn require(&self, method: Method) -> Result<(), AuthorityError> {
        self.native(method).map(|_| ())
    }

    fn native(&self, method: Method) -> Result<&AccountStore, AuthorityError> {
        match &self.kind {
            Kind::Native {
                store,
                methods,
                google,
            } if serves(*methods, method, google.is_some()) => Ok(store),
            _ => Err(AuthorityError::NotConfigured),
        }
    }

    fn google(&self) -> Result<(&AccountStore, &GoogleOidc), AuthorityError> {
        match &self.kind {
            Kind::Native {
                store,
                methods,
                google: Some(oidc),
            } if methods.email_code && methods.password => Ok((store, oidc)),
            _ => Err(AuthorityError::NotConfigured),
        }
    }

    pub(crate) async fn verify(
        &self,
        credential: &Credential,
        expected: CredentialPurpose,
    ) -> Result<VerifyCredentialResponse, AuthorityError> {
        match &self.kind {
            Kind::NotConfigured => Err(AuthorityError::NotConfigured),
            Kind::Native { store, .. } => match expected.session() {
                Some(purpose) => verify_session(store, credential, purpose).await,
                None => verify_automation(store, credential).await,
            },
            #[cfg(test)]
            Kind::Fixture(fixture) => fixture.verify(credential, expected),
        }
    }

    pub(crate) async fn product_session_subject(
        &self,
        reference: uuid::Uuid,
    ) -> Result<Option<uuid::Uuid>, AuthorityError> {
        Ok(self
            .native(Method::Sessions)?
            .product_session_subject(reference)
            .await?)
    }

    // --- Sessions ---

    /// Logout. `true` only when the credential names an active session of this purpose.
    pub(crate) async fn revoke(
        &self,
        credential: &str,
        purpose: SessionPurpose,
    ) -> Result<bool, AuthorityError> {
        Ok(self
            .native(Method::Sessions)?
            .revoke_for(credential, purpose)
            .await?)
    }

    pub(crate) async fn staff_member_by_email(
        &self,
        credential: &Credential,
        address: &str,
    ) -> Result<Result<Option<Subject>, ()>, AuthorityError> {
        let store = self.native(Method::Sessions)?;
        if store
            .verify_for(credential.expose(), SessionPurpose::Staff)
            .await?
            .is_err()
        {
            return Ok(Err(()));
        }
        let Some(email) = EmailAddress::parse(address) else {
            return Ok(Ok(None));
        };
        Ok(Ok(store
            .account_for_verified_email(&email)
            .await?
            .map(subject)))
    }

    pub(crate) async fn staff_member_emails(
        &self,
        credential: &Credential,
        subject_ids: &[String],
    ) -> Result<Result<Vec<StaffMemberEmailEntry>, CredentialRejection>, AuthorityError> {
        let store = self.native(Method::Sessions)?;
        if let Err(reason) = store
            .verify_for(credential.expose(), SessionPurpose::Staff)
            .await?
        {
            return Ok(Err(reason));
        }
        let mut seen = HashSet::with_capacity(subject_ids.len());
        let mut ordered = Vec::with_capacity(subject_ids.len());
        let mut uuids = Vec::with_capacity(subject_ids.len());
        for raw in subject_ids {
            if seen.insert(raw.as_str()) {
                let parsed = Uuid::parse_str(raw).ok();
                if let Some(id) = parsed {
                    uuids.push(id);
                }
                ordered.push((raw, parsed));
            }
        }
        let lookup = if uuids.is_empty() {
            std::collections::HashMap::new()
        } else {
            store.verified_emails_for_accounts(&uuids).await?
        };
        let mut items = Vec::with_capacity(ordered.len());
        for (raw, parsed) in ordered {
            let (status, verified_email) = match parsed.and_then(|id| lookup.get(&id)) {
                Some(StaffAccountEmail::Verified(email)) => {
                    (StaffMemberEmailStatus::Verified, Some(email.clone()))
                }
                Some(StaffAccountEmail::Deleted) => (StaffMemberEmailStatus::Deleted, None),
                Some(StaffAccountEmail::Absent) | None => (StaffMemberEmailStatus::Absent, None),
            };
            items.push(StaffMemberEmailEntry {
                subject_id: raw.clone(),
                status,
                verified_email,
            });
        }
        Ok(Ok(items))
    }

    pub(crate) async fn verified_email(
        &self,
        credential: &str,
    ) -> Result<Option<SessionEmail>, AuthorityError> {
        Ok(self
            .native(Method::Sessions)?
            .verified_email(credential)
            .await?)
    }

    // --- Email code ---

    pub(crate) async fn start_sign_in(
        &self,
        address: &EmailAddress,
    ) -> Result<ChallengeOutcome, AuthorityError> {
        Ok(self
            .native(Method::EmailCode)?
            .start_sign_in(address)
            .await?)
    }

    /// The code of a Product sign-in, or the second factor of a Staff sign-in (both methods).
    /// When password auth is configured (native mode), a brand-new email does not auto-provision
    /// a passwordless account; instead it receives a 30-minute registration session for Stage 3.
    pub(crate) async fn complete_sign_in(
        &self,
        handle: &ChallengeHandle,
        code: &Code,
        purpose: SessionPurpose,
        staff_credential: Option<&str>,
    ) -> Result<SignInOutcome, AuthorityError> {
        let method = match purpose {
            SessionPurpose::Product => Method::EmailCode,
            SessionPurpose::Staff => Method::EmailCodeAndPassword,
        };
        let (store, allow_passwordless_provision) = match &self.kind {
            Kind::Native {
                store,
                methods,
                google,
            } if serves(*methods, method, google.is_some()) => (store, !methods.password),
            _ => return Err(AuthorityError::NotConfigured),
        };
        if purpose == SessionPurpose::Staff {
            return Ok(store
                .complete_staff_challenge(handle, code, staff_credential)
                .await?);
        }
        Ok(store
            .complete_sign_in_for_policy(handle, code, purpose, allow_passwordless_provision)
            .await?)
    }

    pub(crate) async fn start_email_change(
        &self,
        credential: &str,
        address: &EmailAddress,
    ) -> Result<EmailChangeStart, AuthorityError> {
        Ok(self
            .native(Method::EmailCode)?
            .start_email_change(credential, address)
            .await?)
    }

    pub(crate) async fn complete_email_change(
        &self,
        credential: &str,
        handle: &ChallengeHandle,
        code: &Code,
        factor: Option<&crate::contract::FactorInput>,
    ) -> Result<EmailChangeOutcome, AuthorityError> {
        Ok(self
            .native(Method::EmailCode)?
            .email_change_with_factor(credential, handle, code, factor)
            .await?)
    }

    pub(crate) async fn factor_recovery(
        &self,
        req: &crate::contract::FactorRecoveryRequest,
    ) -> Result<crate::outcome::FactorRecovery, AuthorityError> {
        use crate::contract::RecoveryOperation::*;
        let method = match req.operation {
            Challenge | Request | Complete => Method::EmailCode,
            _ => Method::Sessions,
        };
        Ok(self
            .native(method)?
            .factor_recovery(req, |first| {
                let method = match first {
                    "email_code" => Method::EmailCode,
                    "password" => Method::Password,
                    "google" | "google_link" => Method::Google,
                    _ => return false,
                };
                self.availability(method) == Availability::Available
            })
            .await?)
    }

    pub(crate) async fn factor_request(
        &self,
        req: &crate::contract::FactorRequest,
    ) -> Result<crate::outcome::FactorOutcome, AuthorityError> {
        use crate::contract::FactorOperation;
        let method = match req.operation {
            FactorOperation::EmailChallenge => Method::EmailCode,
            FactorOperation::Begin
            | FactorOperation::Rotate
            | FactorOperation::Regenerate
            | FactorOperation::Disable => {
                if req.password.is_some() {
                    Method::Password
                } else {
                    Method::EmailCode
                }
            }
            _ => Method::Sessions,
        };
        // The first method may have been switched off between the two requests.
        let allowed = |first: &str| {
            let method = match first {
                "email_code" => Method::EmailCode,
                "password" => Method::Password,
                "staff" => Method::EmailCodeAndPassword,
                "google" | "google_link" => Method::Google,
                _ => return false,
            };
            self.availability(method) == Availability::Available
        };
        Ok(self.native(method)?.factor_request(req, allowed).await?)
    }

    // --- Password ---

    /// Signs in with an email or username and a password for a Product session. An identifier
    /// outside its policy is checked against the dummy hash first, so its answer takes as long as
    /// a wrong password for a real account.
    pub(crate) async fn sign_in_password(
        &self,
        identifier: RawIdentifier<'_>,
        password: &str,
    ) -> Result<Result<crate::outcome::PasswordStart, PasswordSignInRejection>, AuthorityError>
    {
        let store = self.native(Method::Password)?;
        let Some(identifier) = parse_identifier(identifier, password).await? else {
            return Ok(Err(PasswordSignInRejection::InvalidCredentials));
        };
        Ok(store.start_password(&identifier, password).await?)
    }

    /// First factor of a Staff sign-in (#747 Q14). Needs both native methods: the password
    /// here, the mailed code at [`Self::complete_sign_in`].
    pub(crate) async fn start_staff_sign_in(
        &self,
        identifier: RawIdentifier<'_>,
        password: &str,
    ) -> Result<StaffSignInStart, AuthorityError> {
        let store = self.native(Method::EmailCodeAndPassword)?;
        let Some(identifier) = parse_identifier(identifier, password).await? else {
            return Ok(StaffSignInStart::Rejected(
                StaffSignInRejection::InvalidCredentials,
            ));
        };
        Ok(store.start_staff_sign_in(&identifier, password).await?)
    }

    pub(crate) async fn start_staff_reauthentication(
        &self,
        credential: &str,
        identifier: Option<RawIdentifier<'_>>,
        password: &str,
    ) -> Result<StaffSignInStart, AuthorityError> {
        let store = self.native(Method::EmailCodeAndPassword)?;
        let identifier = match identifier {
            Some(raw) => match parse_identifier(raw, password).await? {
                Some(parsed) => Some(parsed),
                None => {
                    return Ok(StaffSignInStart::Rejected(
                        StaffSignInRejection::InvalidCredentials,
                    ));
                }
            },
            None => None,
        };
        Ok(store
            .start_staff_reauthentication(credential, identifier, password)
            .await?)
    }

    // --- Registration (both native methods) ---

    pub(crate) async fn start_registration(
        &self,
        address: &EmailAddress,
    ) -> Result<ChallengeOutcome, AuthorityError> {
        Ok(self
            .native(Method::EmailCodeAndPassword)?
            .start_registration(address)
            .await?)
    }

    pub(crate) async fn verify_registration(
        &self,
        handle: &ChallengeHandle,
        code: &Code,
    ) -> Result<VerifyRegistrationOutcome, AuthorityError> {
        Ok(self
            .native(Method::EmailCodeAndPassword)?
            .verify_registration_challenge(handle, code)
            .await?)
    }

    pub(crate) async fn complete_registration(
        &self,
        token: &RegistrationToken,
        expected_email: Option<&EmailAddress>,
        username: Option<&Username>,
        password: &Password,
    ) -> Result<Result<NewSession, PasswordRegistrationError>, AuthorityError> {
        Ok(self
            .native(Method::EmailCodeAndPassword)?
            .complete_registration_with_token(token, expected_email, username, password)
            .await?)
    }

    pub(crate) async fn revoke_registration(
        &self,
        token: &RegistrationToken,
    ) -> Result<bool, AuthorityError> {
        Ok(self
            .native(Method::EmailCodeAndPassword)?
            .revoke_registration_session(token)
            .await?)
    }

    pub(crate) async fn register_password(
        &self,
        address: &EmailAddress,
        handle: &ChallengeHandle,
        code: &Code,
        username: Option<&Username>,
        password: &Password,
    ) -> Result<Result<NewSession, PasswordRegistrationError>, AuthorityError> {
        Ok(self
            .native(Method::EmailCodeAndPassword)?
            .register_password(address, handle, code, username, password)
            .await?)
    }

    pub(crate) async fn start_recovery(
        &self,
        address: &EmailAddress,
        previous: Option<&ChallengeHandle>,
    ) -> Result<ChallengeOutcome, AuthorityError> {
        Ok(self
            .native(Method::EmailCodeAndPassword)?
            .start_password_recovery(address, previous)
            .await?)
    }

    pub(crate) async fn complete_recovery(
        &self,
        handle: &ChallengeHandle,
        code: &Code,
        password: Password,
        operation: Uuid,
    ) -> Result<Result<(), crate::contract::ChallengeRejection>, AuthorityError> {
        Ok(self
            .native(Method::EmailCodeAndPassword)?
            .complete_password_recovery(handle, code, password, operation)
            .await?)
    }

    pub(crate) async fn recovery_status(
        &self,
        handle: &ChallengeHandle,
        operation: Uuid,
    ) -> Result<Option<bool>, AuthorityError> {
        Ok(self
            .native(Method::EmailCodeAndPassword)?
            .password_recovery_status(handle, operation)
            .await?)
    }

    // --- Account deletion ---

    pub(crate) async fn start_deletion(
        &self,
        address: &EmailAddress,
        expected: Option<Uuid>,
    ) -> Result<ChallengeOutcome, AuthorityError> {
        Ok(self
            .native(Method::EmailCode)?
            .start_deletion(address, expected)
            .await?)
    }

    pub(crate) async fn confirm_deletion_code(
        &self,
        handle: &ChallengeHandle,
        code: &Code,
        expected: Option<Uuid>,
        operation_id: Uuid,
        factor: Option<&crate::contract::FactorInput>,
    ) -> Result<Result<DeletionReceipt, DeletionRejection>, AuthorityError> {
        Ok(self
            .native(Method::EmailCode)?
            .complete_deletion_code_factor(handle, code, expected, operation_id, factor)
            .await?)
    }

    /// `expected` is the account of the caller's session; without one the identifier names the
    /// account. A malformed identifier costs the same work as a wrong password.
    pub(crate) async fn confirm_deletion_password(
        &self,
        identifier: Option<RawIdentifier<'_>>,
        password: &str,
        expected: Option<Uuid>,
        operation_id: Uuid,
        factor: Option<&crate::contract::FactorInput>,
    ) -> Result<Result<DeletionReceipt, DeletionRejection>, AuthorityError> {
        let store = self.native(Method::Password)?;
        let identifier = match identifier {
            None => None,
            Some(raw) => match parse_identifier(raw, password).await? {
                Some(identifier) => Some(identifier),
                None => return Ok(Err(DeletionRejection::InvalidCredentials)),
            },
        };
        let subject = match (expected, identifier) {
            (Some(account), identifier) => PasswordSubject::Session {
                account,
                identifier,
            },
            (None, Some(identifier)) => PasswordSubject::Named(identifier),
            // Nobody to delete. The transport refuses this shape before it gets here.
            (None, None) => return Ok(Err(DeletionRejection::InvalidCredentials)),
        };
        Ok(store
            .complete_deletion_password_factor(&subject, password, operation_id, factor)
            .await?)
    }

    pub(crate) async fn deletion(
        &self,
        operation: Uuid,
    ) -> Result<Option<DeletionReceipt>, AuthorityError> {
        Ok(self.native(Method::Sessions)?.deletion(operation).await?)
    }

    pub(crate) async fn pending_deletions(
        &self,
        after: Option<Uuid>,
    ) -> Result<Vec<DeletionReceipt>, AuthorityError> {
        Ok(self
            .native(Method::Sessions)?
            .pending_deletions(after)
            .await?)
    }

    pub(crate) async fn finish_deletion(&self, operation: Uuid) -> Result<(), AuthorityError> {
        Ok(self
            .native(Method::Sessions)?
            .finish_deletion(operation)
            .await?)
    }

    // --- Google OIDC sign-in (#1242) ---

    pub(crate) async fn start_google_sign_in(
        &self,
    ) -> Result<(String, StartedExternalSignIn), AuthorityError> {
        let (store, oidc) = self.google()?;
        let started = store
            .start_external_sign_in(ExternalProvider::Google)
            .await?;
        let authorize_url =
            oidc.authorize_url(&started.state, &started.nonce, &started.pkce_verifier);
        Ok((authorize_url, started))
    }

    /// Runs T1 (commits before any Google I/O), exchanges `code` and verifies the ID token with
    /// no database connection held, then runs T2 on verified claims if there is still time for its
    /// answer to reach the App.
    pub(crate) async fn complete_google_sign_in(
        &self,
        handle: &ExternalSignInHandle,
        state: &str,
        code: &str,
    ) -> Result<ExternalSignInOutcome, AuthorityError> {
        let (store, oidc) = self.google()?;
        let cutoff = Instant::now() + GOOGLE_T2_CUTOFF;
        // Fail fast when saturated before burning the user's single-use sign-in handle.
        let _permit = oidc
            .try_acquire()
            .map_err(|_| AuthorityError::Unavailable)?;
        let consumed = match store
            .consume_external_sign_in(ExternalProvider::Google, handle, state)
            .await?
        {
            ExternalSignInConsume::Consumed(consumed) => consumed,
            ExternalSignInConsume::Closed => {
                return Ok(ExternalSignInOutcome::Rejected(
                    ExternalSignInRejection::Closed,
                ));
            }
        };
        let claims = match oidc
            .exchange_and_verify(code, &consumed.pkce_verifier, &consumed.nonce, cutoff)
            .await
        {
            Ok(claims) => claims,
            Err(GoogleError::InvalidToken) => {
                return Ok(ExternalSignInOutcome::Rejected(
                    ExternalSignInRejection::Closed,
                ));
            }
            Err(GoogleError::Unavailable) => return Err(AuthorityError::Unavailable),
        };
        if Instant::now() >= cutoff {
            tracing::warn!("google sign-in ran out of time before its decision");
            return Err(AuthorityError::Unavailable);
        }
        Ok(store.complete_external_sign_in(handle, &claims).await?)
    }

    pub(crate) async fn reject_google_callback(
        &self,
        handle: &ExternalSignInHandle,
        state: &str,
    ) -> Result<bool, AuthorityError> {
        let (store, _) = self.google()?;
        Ok(store
            .reject_external_sign_in_callback(ExternalProvider::Google, handle, state)
            .await?)
    }

    pub(crate) async fn complete_google_link(
        &self,
        handle: &ExternalSignInHandle,
        challenge: &ChallengeHandle,
        code: &Code,
    ) -> Result<ExternalLinkOutcome, AuthorityError> {
        let (store, _) = self.google()?;
        Ok(store
            .complete_external_link_challenge(handle, challenge, code)
            .await?)
    }

    /// Cancels an in-flight Google sign-in. Requires only `Method::Sessions` so disabling the
    /// Google flag never blocks cancellation of pending flows.
    pub(crate) async fn cancel_google_sign_in(
        &self,
        handle: &ExternalSignInHandle,
    ) -> Result<ExternalSignInCancel, AuthorityError> {
        Ok(self
            .native(Method::Sessions)?
            .cancel_external_sign_in(handle)
            .await?)
    }
}

/// `None` for an identifier outside its policy, after the same work as a wrong password.
async fn parse_identifier(
    raw: RawIdentifier<'_>,
    password: &str,
) -> Result<Option<SignInIdentifier>, AuthorityError> {
    let identifier = SignInIdentifier::parse(raw);
    if identifier.is_none() {
        crate::password::verify_sign_in(None, password)
            .await
            .map_err(|_| AuthorityError::Unavailable)?;
    }
    Ok(identifier)
}

fn serves(methods: MethodCapabilities, method: Method, google: bool) -> bool {
    match method {
        Method::Sessions => true,
        Method::EmailCode => methods.email_code,
        Method::Password => methods.password,
        Method::EmailCodeAndPassword => methods.email_code && methods.password,
        Method::Google => methods.email_code && methods.password && google,
    }
}

async fn verify_session(
    store: &AccountStore,
    credential: &Credential,
    expected: SessionPurpose,
) -> Result<VerifyCredentialResponse, AuthorityError> {
    Ok(
        match store.verify_for(credential.expose(), expected).await? {
            Ok(session) => VerifyCredentialResponse::Authenticated {
                subject: subject(session.account_id),
                authenticated_at: session.authenticated_at,
                session: Some(SessionFacts {
                    // Preserve the legacy Staff email reply byte-for-byte. The database
                    // still records its method for auditing.
                    second_factor: session
                        .second_factor
                        .filter(|method| method != "email_code"),
                    id: session.session_id.to_string(),
                    expires_at: session.expires_at,
                    purpose: Some(session.purpose.into()),
                }),
            },
            Err(reason) => VerifyCredentialResponse::Rejected {
                reason: Some(reason),
            },
        },
    )
}

/// The facts of a program's token (#1279): its own authority, subject, ID and expiry.
async fn verify_automation(
    store: &AccountStore,
    credential: &Credential,
) -> Result<VerifyCredentialResponse, AuthorityError> {
    Ok(match store.verify_automation(credential.expose()).await? {
        Ok(token) => VerifyCredentialResponse::Authenticated {
            subject: Subject {
                authority: automation::AUTHORITY.into(),
                id: token.subject_id.to_string(),
            },
            authenticated_at: token.issued_at,
            session: Some(SessionFacts {
                second_factor: None,
                id: token.token_id.to_string(),
                expires_at: token.expires_at,
                purpose: Some(CredentialPurpose::Automation),
            }),
        },
        Err(reason) => VerifyCredentialResponse::Rejected {
            reason: Some(reason),
        },
    })
}

/// The subject for an account of this authority.
pub(crate) fn subject(account: Uuid) -> Subject {
    Subject {
        authority: AUTHORITY.into(),
        id: account.to_string(),
    }
}

/// Labeled test authority (`authority: "test-fixture"`). Not compiled into binaries.
#[cfg(test)]
pub(crate) mod fixture {
    use time::macros::datetime;

    use crate::contract::{
        Credential, CredentialPurpose, CredentialRejection, Subject, VerifyCredentialResponse,
    };

    use super::AuthorityError;

    pub const AUTHORITY: &str = "test-fixture";
    pub const ACCEPTED: &str = "fixture-credential-accepted";
    pub const SUBJECT: &str = "fixture-subject-0001";

    #[derive(Debug)]
    pub enum Fixture {
        /// Accepts exactly [`ACCEPTED`] as [`SUBJECT`]; rejects anything else.
        Answers,
        Unavailable,
    }

    impl Fixture {
        /// Answers only for `product`: the fixture issues no purposes, so any other purpose is
        /// `wrong_purpose`, as the native authority answers a credential of another purpose.
        pub fn verify(
            &self,
            credential: &Credential,
            expected: CredentialPurpose,
        ) -> Result<VerifyCredentialResponse, AuthorityError> {
            match self {
                Fixture::Unavailable => Err(AuthorityError::Unavailable),
                Fixture::Answers if expected != CredentialPurpose::Product => {
                    Ok(VerifyCredentialResponse::Rejected {
                        reason: Some(CredentialRejection::WrongPurpose),
                    })
                }
                Fixture::Answers if credential.expose() == ACCEPTED => {
                    Ok(VerifyCredentialResponse::Authenticated {
                        subject: Subject {
                            authority: AUTHORITY.into(),
                            id: SUBJECT.into(),
                        },
                        authenticated_at: datetime!(2026-11-02 00:00:00 UTC),
                        session: None,
                    })
                }
                Fixture::Answers => Ok(VerifyCredentialResponse::Rejected { reason: None }),
            }
        }
    }
}
