//! PostgreSQL side of the native authority: challenges, accounts, verified addresses, passwords
//! and sessions in the Identity database. Every decision that must be atomic (consume a challenge,
//! provision an account, issue a session; change an address and revoke the other sessions;
//! disable an account and revoke all its sessions) runs in one transaction with the rows locked,
//! so the transaction boundary stays here rather than in the use case above
//! ([`crate::authority`]). Results are the storage-free types of [`crate::outcome`].
//!
//! Time comparisons use the database clock, including wall-clock checks after lock waits.
//!
//! Issuing a challenge writes its delivery intent in the same transaction
//! ([`crate::delivery::enqueue`]); no mail is sent while a transaction is open.

use std::collections::HashMap;
use std::sync::Arc;

use sqlx::{PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use tokio::sync::Notify;
use uuid::Uuid;

use crate::automation::AutomationToken;
use crate::contract::{ChallengeRejection, CredentialRejection};
use crate::credential::{ChallengeHandle, RandomUnavailable, SessionCredential, SessionPurpose};
use crate::delivery;
use crate::email_code::{
    Attempt, ChallengeState, Code, EmailAddress, Policy, RegistrationToken, code_hash,
    code_matches, decide_attempt, recovery_hash,
};
use crate::identifier::{PasswordSubject, SignInIdentifier};
use crate::mail::Purpose;
use crate::outcome::{
    ActiveSession, ChallengeOutcome, EmailChangeOutcome, EmailChangeStart, NewRegistrationSession,
    NewSession, PasswordRegistrationError, PasswordSignInRejection, SessionEmail, SignInOutcome,
    StaffSignInRejection, StaffSignInStart, Throttle, VerifyRegistrationOutcome,
};
use crate::password::{Password, Username};
use crate::session_policy::{
    AuthenticationProof, SessionDecision, SessionGrant, decide_session_issuance,
};

mod automation;
mod factors;
use crate::factor_keys::FactorKeys;
use crate::outcome::PasswordStart;
pub use factors::{Removal, remove_two_factor};
mod deletion;
mod external;
mod recovery;
pub use automation::{
    AutomationTokenRecord, IssuedAutomationToken, SubjectDisable, TokenIssue, TokenRevocation,
    TokenState, create_automation_subject, disable_automation_subject, issue_automation_token,
    list_automation_tokens, revoke_automation_token,
};
pub use deletion::{LegacyReviewError, review_legacy_email_accounts};
pub use external::unlink_external_identity;

/// Result of resolving a single account's email for Staff Admin. `Debug` redacts the address.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum StaffAccountEmail {
    Verified(String),
    Absent,
    Deleted,
}

impl std::fmt::Debug for StaffAccountEmail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Verified(_) => f.debug_tuple("Verified").field(&"<redacted>").finish(),
            Self::Absent => f.write_str("Absent"),
            Self::Deleted => f.write_str("Deleted"),
        }
    }
}

// Lock after the account / challenge. Evaluate expiry after any wait for a revoker.
async fn lock_live_staff_session(
    tx: &mut Transaction<'_, Postgres>,
    account: Uuid,
    id: Uuid,
) -> Result<bool, StoreError> {
    let expires: Option<OffsetDateTime> = sqlx::query_scalar(
        "SELECT expires_at FROM sessions WHERE id = $1 AND account_id = $2
           AND purpose = 'staff' AND revoked_at IS NULL FOR UPDATE",
    )
    .bind(id)
    .bind(account)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(
        sqlx::query_scalar("SELECT COALESCE($1::timestamptz > clock_timestamp(), false)")
            .bind(expires)
            .fetch_one(&mut **tx)
            .await?,
    )
}

enum ChallengeScope {
    Management(Uuid, Uuid),
    FactorRecovery(Uuid, Uuid, Option<Uuid>),
    SignIn,
    DeleteAccount(Option<Uuid>),
    ChangeEmail(Uuid),
    RegisterPassword,
    ResetPassword(Option<recovery::RecoveryBinding>),
    /// Second factor of a Staff sign-in, after this account's password (at this version) and
    /// address (at this generation) were read under the account lock.
    StaffSignIn {
        account: Uuid,
        password_version: i32,
        email_generation: i64,
    },
    /// Mailbox proof for creating a new account from Google sign-in (third-party mailbox).
    GoogleSignUp,
    /// Mailbox proof for linking Google to an existing Vink account; target lives on
    /// `external_link_proofs`, not `email_challenges.account_id`.
    GoogleLink,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    /// The database, the random generator or mail delivery failed; nothing was decided.
    Unavailable,
}

impl From<sqlx::Error> for StoreError {
    fn from(_: sqlx::Error) -> Self {
        // The error may quote parameters; it is not logged or returned.
        StoreError::Unavailable
    }
}

impl From<RandomUnavailable> for StoreError {
    fn from(_: RandomUnavailable) -> Self {
        StoreError::Unavailable
    }
}

#[derive(Debug, Clone)]
pub struct AccountStore {
    keys: FactorKeys,
    pool: PgPool,
    policy: Policy,
    /// Woken after a challenge commits, so the delivery worker of this process sends at once.
    wake: Arc<Notify>,
}

/// Password checks allowed per account within [`PASSWORD_WINDOW_SECONDS`], over every identifier
/// that names it.
const PASSWORD_ATTEMPTS: i64 = 10;
const PASSWORD_WINDOW_SECONDS: f64 = 900.0;

/// What a password check is counted against.
enum AttemptKey {
    Account(Uuid),
    /// No account answers to the identifier: [`SignInIdentifier::unknown_key`].
    Unknown([u8; 32]),
}

/// The account a password check is about, read before the check.
struct Candidate {
    account_id: Uuid,
    disabled: bool,
    /// `None` for an account without a password (Google or email code only).
    credential: Option<(String, i32)>,
}

/// A password that verified outside any lock. It authorizes nothing until
/// [`lock_proven_account`] confirms it under the account lock.
struct PasswordProof {
    account_id: Uuid,
    version: i32,
    disabled: bool,
    attempt: Uuid,
}

impl AccountStore {
    pub fn new(pool: PgPool, policy: Policy, wake: Arc<Notify>) -> Self {
        Self {
            pool,
            policy,
            wake,
            keys: FactorKeys::default(),
        }
    }
    pub fn with_factor_keys(mut self, keys: FactorKeys) -> Self {
        self.keys = keys;
        self
    }

    /// Stage 2 of 3-stage registration: verify the 6-digit email OTP, consume it immediately, and
    /// either inform the verified mailbox owner that an account already exists or issue a fixed
    /// 30-minute registration session for Stage 3 account setup.
    pub async fn verify_registration_challenge(
        &self,
        handle: &ChallengeHandle,
        code: &Code,
    ) -> Result<VerifyRegistrationOutcome, StoreError> {
        let closed = Ok(VerifyRegistrationOutcome::Rejected(
            ChallengeRejection::ChallengeClosed,
        ));
        let mut tx = self.pool.begin().await?;
        let address: Option<String> = sqlx::query_scalar(
            "SELECT address FROM email_challenges WHERE id = $1 AND purpose = 'register_password'",
        )
        .bind(handle.id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(address) = address else {
            return closed;
        };
        // Account-before-challenge lock order matches deletion, OTP sign-in and registration.
        deletion::lock_email_owner(&mut tx, &address).await?;
        let row = sqlx::query(
            "SELECT code_hash, failed_attempts, consumed_at IS NOT NULL AS consumed,
                    expires_at <= clock_timestamp() AS expired
               FROM email_challenges WHERE id = $1 AND purpose = 'register_password' FOR UPDATE",
        )
        .bind(handle.id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return closed;
        };
        if let Some(rejection) = self.attempt(&mut tx, handle, code, &row).await? {
            tx.commit().await?;
            return Ok(VerifyRegistrationOutcome::Rejected(rejection));
        }
        // Mailbox ownership is now proven and the OTP is consumed. Safe to report an existing owner.
        let existing: Option<Uuid> =
            sqlx::query_scalar("SELECT account_id FROM account_emails WHERE address = $1")
                .bind(&address)
                .fetch_optional(&mut *tx)
                .await?;
        if existing.is_some() {
            tx.commit().await?;
            return Ok(VerifyRegistrationOutcome::AlreadyRegistered);
        }
        let reg_session = self.issue_registration_session(&mut tx, &address).await?;
        tx.commit().await?;
        Ok(VerifyRegistrationOutcome::Verified(reg_session))
    }

    /// Stage 3 of 3-stage registration: atomically verify the 30-minute registration session
    /// (fixed absolute expiry, no sliding renewal), create the account + verified email + password
    /// credentials, consume the registration session and issue a Product login session.
    /// `username` is only sent by a Web from before #1357; a collision rolls back so the
    /// registration session stays valid for a retry.
    pub async fn complete_registration_with_token(
        &self,
        token: &RegistrationToken,
        expected_email: Option<&EmailAddress>,
        username: Option<&Username>,
        password: &Password,
    ) -> Result<Result<NewSession, PasswordRegistrationError>, StoreError> {
        // Run Argon2id before taking any database lock.
        let password_hash = crate::password::hash_credential(password.clone())
            .await
            .map_err(|_| StoreError::Unavailable)?;
        let token_hash = token.hash();
        let mut tx = self.pool.begin().await?;
        let expired = Ok(Err(PasswordRegistrationError::RegistrationSessionExpired));
        let address: Option<String> =
            sqlx::query_scalar("SELECT address FROM registration_sessions WHERE token_hash = $1")
                .bind(token_hash.as_slice())
                .fetch_optional(&mut *tx)
                .await?;
        let Some(address) = address else {
            return expired;
        };
        // The HttpOnly cookie is shared by tabs. A form for a different mailbox must
        // re-verify its own address, never bind its credentials to the other tab's proof.
        if expected_email.is_some_and(|email| email.as_str() != address) {
            return expired;
        }
        // Account -> mailbox -> proof, as in deletion. Without the mailbox lock two
        // completions can each hold a different proof while the winner tries to revoke
        // the loser's proof and the loser waits for the unique email insert.
        deletion::lock_email_owner(&mut tx, &address).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(&address)
            .execute(&mut *tx)
            .await?;
        let row = sqlx::query(
            "SELECT id, consumed_at IS NOT NULL AS consumed, revoked_at IS NOT NULL AS revoked,
                    expires_at <= clock_timestamp() AS expired
               FROM registration_sessions WHERE token_hash = $1 FOR UPDATE",
        )
        .bind(token_hash.as_slice())
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return expired;
        };
        let reg_session_id: Uuid = row.try_get("id")?;
        if row.try_get::<bool, _>("consumed")?
            || row.try_get::<bool, _>("revoked")?
            || row.try_get::<bool, _>("expired")?
        {
            return expired;
        }
        external::close_signup_proofs_for_address(&mut tx, &address).await?;
        let account_id = Uuid::now_v7();
        sqlx::query("INSERT INTO accounts (id) VALUES ($1)")
            .bind(account_id)
            .execute(&mut *tx)
            .await?;
        let email = sqlx::query(
            "INSERT INTO account_emails (account_id, address, verified_at)
             VALUES ($1, $2, clock_timestamp()) ON CONFLICT (address) DO NOTHING",
        )
        .bind(account_id)
        .bind(&address)
        .execute(&mut *tx)
        .await?;
        if email.rows_affected() == 0 {
            sqlx::query("DELETE FROM accounts WHERE id = $1")
                .bind(account_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "UPDATE registration_sessions SET revoked_at = clock_timestamp()
                  WHERE id = $1 AND consumed_at IS NULL AND revoked_at IS NULL",
            )
            .bind(reg_session_id)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            return Ok(Err(PasswordRegistrationError::EmailAlreadyOwned));
        }
        let insert_result = sqlx::query(
            "INSERT INTO account_passwords (account_id, username, password_hash)
             VALUES ($1, $2, $3)",
        )
        .bind(account_id)
        .bind(username.map(Username::as_str))
        .bind(&password_hash)
        .execute(&mut *tx)
        .await;

        match insert_result {
            Ok(_) => {}
            Err(error) if is_unique_violation(&error) => {
                tx.rollback().await?;
                return Ok(Err(PasswordRegistrationError::UsernameTaken));
            }
            Err(error) => return Err(error.into()),
        }

        // Recheck absolute expiry after any lock wait.
        let consumed = sqlx::query(
            "UPDATE registration_sessions SET consumed_at = clock_timestamp()
              WHERE id = $1 AND consumed_at IS NULL AND revoked_at IS NULL
                AND expires_at > clock_timestamp()",
        )
        .bind(reg_session_id)
        .execute(&mut *tx)
        .await?;
        if consumed.rows_affected() != 1 {
            tx.rollback().await?;
            return expired;
        }
        // Close any other open registration sessions for the newly registered address.
        sqlx::query(
            "UPDATE registration_sessions SET revoked_at = clock_timestamp()
              WHERE address = $1 AND consumed_at IS NULL AND revoked_at IS NULL",
        )
        .bind(&address)
        .execute(&mut *tx)
        .await?;

        let grant = match decide_session_issuance(
            account_id,
            SessionPurpose::Product,
            AuthenticationProof::NewlyCreatedAccount,
        ) {
            SessionDecision::Issue(grant) => grant,
            SessionDecision::Denied(_) => return Err(StoreError::Unavailable),
        };
        let session = self.issue_session(&mut tx, grant).await?;
        tx.commit().await?;
        Ok(Ok(session))
    }

    /// Revokes an open registration session (e.g. when the person changes email in Stage 3).
    pub async fn revoke_registration_session(
        &self,
        token: &RegistrationToken,
    ) -> Result<bool, StoreError> {
        let revoked: Option<Uuid> = sqlx::query_scalar(
            "UPDATE registration_sessions SET revoked_at = clock_timestamp()
              WHERE token_hash = $1 AND consumed_at IS NULL AND revoked_at IS NULL
             RETURNING id",
        )
        .bind(token.hash().as_slice())
        .fetch_optional(&self.pool)
        .await?;
        Ok(revoked.is_some())
    }

    /// Consume a registration-only mailbox proof and create the complete credential set atomically.
    pub async fn register_password(
        &self,
        address: &EmailAddress,
        handle: &ChallengeHandle,
        code: &Code,
        username: Option<&Username>,
        password: &Password,
    ) -> Result<Result<NewSession, PasswordRegistrationError>, StoreError> {
        let password_hash = crate::password::hash_credential(password.clone())
            .await
            .map_err(|_| StoreError::Unavailable)?;
        let mut tx = self.pool.begin().await?;
        let closed = Ok(Err(PasswordRegistrationError::ChallengeClosed));
        // Take the same account-before-challenge lock order as deletion and OTP sign-in.
        deletion::lock_email_owner(&mut tx, address.as_str()).await?;
        let row = sqlx::query(
            "SELECT code_hash, failed_attempts, consumed_at IS NOT NULL AS consumed,
                    expires_at <= clock_timestamp() AS expired
               FROM email_challenges WHERE id = $1 AND address = $2 AND purpose = 'register_password'
               FOR UPDATE")
            .bind(handle.id).bind(address.as_str()).fetch_optional(&mut *tx).await?;
        let Some(row) = row else { return closed };
        if let Some(rejection) = self.attempt(&mut tx, handle, code, &row).await? {
            tx.commit().await?;
            return Ok(Err(if rejection == ChallengeRejection::InvalidCode {
                PasswordRegistrationError::InvalidCode
            } else {
                PasswordRegistrationError::ChallengeClosed
            }));
        }
        external::close_signup_proofs_for_address(&mut tx, address.as_str()).await?;
        let account_id = Uuid::now_v7();
        sqlx::query("INSERT INTO accounts (id) VALUES ($1)")
            .bind(account_id)
            .execute(&mut *tx)
            .await?;
        let email = sqlx::query(
            "INSERT INTO account_emails (account_id, address, verified_at)
             VALUES ($1, $2, clock_timestamp()) ON CONFLICT (address) DO NOTHING",
        )
        .bind(account_id)
        .bind(address.as_str())
        .execute(&mut *tx)
        .await?;
        if email.rows_affected() == 0 {
            // This transaction created the candidate. Keep the existing owner and spend the proof.
            sqlx::query("DELETE FROM accounts WHERE id = $1")
                .bind(account_id)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            return Ok(Err(PasswordRegistrationError::EmailAlreadyOwned));
        }
        let insert_result = sqlx::query(
            "INSERT INTO account_passwords (account_id, username, password_hash)
             VALUES ($1, $2, $3)",
        )
        .bind(account_id)
        .bind(username.map(Username::as_str))
        .bind(&password_hash)
        .execute(&mut *tx)
        .await;

        match insert_result {
            Ok(_) => {}
            Err(error) if is_unique_violation(&error) => {
                tx.rollback().await?;
                return Ok(Err(PasswordRegistrationError::UsernameTaken));
            }
            Err(error) => return Err(error.into()),
        }

        // Either unique index may have waited on another writer after the proof check.
        let still_valid: bool = sqlx::query_scalar(
            "SELECT expires_at > clock_timestamp() FROM email_challenges WHERE id = $1",
        )
        .bind(handle.id)
        .fetch_one(&mut *tx)
        .await?;
        if !still_valid {
            return closed;
        }
        // Registration is a Product flow: no Staff account or session is ever self-registered.
        let grant = match decide_session_issuance(
            account_id,
            SessionPurpose::Product,
            AuthenticationProof::NewlyCreatedAccount,
        ) {
            SessionDecision::Issue(grant) => grant,
            SessionDecision::Denied(_) => return Err(StoreError::Unavailable),
        };
        let session = self.issue_session(&mut tx, grant).await?;
        tx.commit().await?;
        Ok(Ok(session))
    }

    /// Shared password proof and throttle. Neither a valid hash nor an unlocked version
    /// authorizes a write without the caller rechecking with [`lock_proven_account`].
    ///
    /// The attempt is counted before the password is checked, so checks running at the same time,
    /// by email and by username alike, stay within one budget. The row of a wrong password simply
    /// remains; a caller that succeeds removes it. A request cancelled in between stays counted.
    async fn verify_password(
        &self,
        subject: &PasswordSubject,
        raw_password: &str,
    ) -> Result<Result<PasswordProof, PasswordSignInRejection>, StoreError> {
        let (key, candidate) = self.password_candidate(subject).await?;
        let Some(attempt) = self.reserve_attempt(&key).await? else {
            return Ok(Err(PasswordSignInRejection::RateLimited));
        };
        let (hash, proof) = match candidate {
            Some(Candidate {
                account_id,
                disabled,
                credential: Some((hash, version)),
            }) => (
                Some(hash),
                Some(PasswordProof {
                    account_id,
                    version,
                    disabled,
                    attempt,
                }),
            ),
            _ => (None, None),
        };
        // Without a hash this does the same work against a dummy one.
        let Ok(valid) = crate::password::verify_sign_in(hash, raw_password).await else {
            self.release_attempt(attempt).await;
            return Err(StoreError::Unavailable);
        };
        Ok(proof
            .filter(|_| valid)
            .ok_or(PasswordSignInRejection::InvalidCredentials))
    }

    /// Whom `subject` names and what its attempts count against. A session's attempts always
    /// count against its own account: naming somebody else is checked against no password, so it
    /// neither spends that person's budget nor tells whether the password was theirs.
    async fn password_candidate(
        &self,
        subject: &PasswordSubject,
    ) -> Result<(AttemptKey, Option<Candidate>), StoreError> {
        match subject {
            PasswordSubject::Named(identifier) => {
                let candidate = self.account_named(identifier).await?;
                let key = candidate.as_ref().map_or_else(
                    || AttemptKey::Unknown(identifier.unknown_key()),
                    |candidate| AttemptKey::Account(candidate.account_id),
                );
                Ok((key, candidate))
            }
            PasswordSubject::Session {
                account,
                identifier,
            } => {
                let own = match identifier {
                    Some(identifier) => self
                        .account_named(identifier)
                        .await?
                        .is_some_and(|named| named.account_id == *account),
                    None => true,
                };
                let candidate = if own {
                    self.candidate(
                        "SELECT a.id, a.disabled_at IS NOT NULL AS disabled, p.password_hash, p.version
                           FROM accounts a LEFT JOIN account_passwords p ON p.account_id = a.id
                          WHERE a.id = $1::uuid",
                        &account.to_string(),
                    )
                    .await?
                } else {
                    None
                };
                Ok((AttemptKey::Account(*account), candidate))
            }
        }
    }

    async fn account_named(
        &self,
        identifier: &SignInIdentifier,
    ) -> Result<Option<Candidate>, StoreError> {
        match identifier {
            SignInIdentifier::Email(address) => {
                self.candidate(
                    "SELECT a.id, a.disabled_at IS NOT NULL AS disabled, p.password_hash, p.version
                       FROM account_emails e JOIN accounts a ON a.id = e.account_id
                       LEFT JOIN account_passwords p ON p.account_id = a.id
                      WHERE e.address = $1",
                    address.as_str(),
                )
                .await
            }
            SignInIdentifier::Username(username) => {
                self.candidate(
                    "SELECT a.id, a.disabled_at IS NOT NULL AS disabled, p.password_hash, p.version
                       FROM account_passwords p JOIN accounts a ON a.id = p.account_id
                      WHERE p.username = $1",
                    username.as_str(),
                )
                .await
            }
        }
    }

    async fn candidate(
        &self,
        query: &'static str,
        key: &str,
    ) -> Result<Option<Candidate>, StoreError> {
        let row: Option<(Uuid, bool, Option<String>, Option<i32>)> = sqlx::query_as(query)
            .bind(key)
            .fetch_optional(&self.pool)
            .await?;
        Ok(
            row.map(|(account_id, disabled, password_hash, version)| Candidate {
                account_id,
                disabled,
                credential: password_hash.zip(version),
            }),
        )
    }

    /// Counts one password check against `key`, or `None` when its budget is spent. The advisory
    /// lock makes counting and inserting one step for concurrent checks of the same key.
    async fn reserve_attempt(&self, key: &AttemptKey) -> Result<Option<Uuid>, StoreError> {
        let (account, unknown) = match key {
            AttemptKey::Account(account) => (Some(*account), None),
            AttemptKey::Unknown(hash) => (None, Some(hash.as_slice())),
        };
        let lock = account.as_ref().map(Uuid::as_bytes).map(|id| &id[..]);
        let mut tx = self.pool.begin().await?;
        // Seed 1 keeps these keys apart from the mailbox locks, which use seed 0.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended(encode($1, 'hex'), 1))")
            .bind(lock.or(unknown))
            .execute(&mut *tx)
            .await?;
        let recent: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM password_login_attempts
              WHERE (account_id = $1 OR identifier_hash = $2)
                AND created_at > clock_timestamp() - make_interval(secs => $3)",
        )
        .bind(account)
        .bind(unknown)
        .bind(PASSWORD_WINDOW_SECONDS)
        .fetch_one(&mut *tx)
        .await?;
        if recent >= PASSWORD_ATTEMPTS {
            return Ok(None);
        }
        let attempt = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO password_login_attempts (id, account_id, identifier_hash, created_at)
             VALUES ($1, $2, $3, clock_timestamp())",
        )
        .bind(attempt)
        .bind(account)
        .bind(unknown)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(attempt))
    }

    /// Forgets a check that did not end in a wrong password. Best effort: a row left behind only
    /// spends budget.
    async fn release_attempt(&self, attempt: Uuid) {
        let _ = sqlx::query("DELETE FROM password_login_attempts WHERE id = $1")
            .bind(attempt)
            .execute(&self.pool)
            .await;
    }

    /// Compatibility entry point for callers that can only accept a Product session.
    /// Authentication stops if another step is required. RPCs use [`Self::start_password`].
    pub async fn sign_in_password(
        &self,
        identifier: &SignInIdentifier,
        raw_password: &str,
    ) -> Result<Result<NewSession, PasswordSignInRejection>, StoreError> {
        match self.start_password(identifier, raw_password).await? {
            Ok(PasswordStart::Authenticated(s)) => Ok(Ok(s)),
            Ok(PasswordStart::FactorRequired(_)) => Err(StoreError::Unavailable),
            Err(e) => Ok(Err(e)),
        }
    }

    pub async fn start_password(
        &self,
        identifier: &SignInIdentifier,
        raw_password: &str,
    ) -> Result<Result<PasswordStart, PasswordSignInRejection>, StoreError> {
        let subject = PasswordSubject::Named(identifier.clone());
        let proof = match self.verify_password(&subject, raw_password).await? {
            Ok(proof) => proof,
            Err(rejection) => return Ok(Err(rejection)),
        };
        if proof.disabled {
            self.release_attempt(proof.attempt).await;
            return Ok(Err(PasswordSignInRejection::AccountDisabled));
        }

        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
            .await?;
        let Some(disabled) = lock_proven_account(&mut tx, &proof, Some(identifier)).await? else {
            tx.rollback().await?;
            return Ok(Err(PasswordSignInRejection::InvalidCredentials));
        };
        if disabled {
            tx.rollback().await?;
            self.release_attempt(proof.attempt).await;
            return Ok(Err(PasswordSignInRejection::AccountDisabled));
        }
        clear_attempts(&mut tx, proof.account_id).await?;
        if let Some(pending) = self
            .pending(&mut tx, proof.account_id, "password", None, None)
            .await?
        {
            tx.commit().await?;
            return Ok(Ok(PasswordStart::FactorRequired(pending)));
        }
        let grant = match decide_session_issuance(
            proof.account_id,
            SessionPurpose::Product,
            AuthenticationProof::Password,
        ) {
            SessionDecision::Issue(grant) => grant,
            SessionDecision::Denied(_) => return Err(StoreError::Unavailable),
        };
        let session = self.issue_session(&mut tx, grant).await?;
        tx.commit().await?;
        Ok(Ok(PasswordStart::Authenticated(session)))
    }

    /// First step of a Staff sign-in (#747 Q14: password and email code). The password is
    /// verified with the Product throttle; then, under the account lock, a code bound to this
    /// password version and address generation is mailed to the account's verified address.
    /// No session is issued here.
    pub async fn start_staff_sign_in(
        &self,
        identifier: &SignInIdentifier,
        raw_password: &str,
    ) -> Result<StaffSignInStart, StoreError> {
        self.staff_password(
            &PasswordSubject::Named(identifier.clone()),
            raw_password,
            None,
        )
        .await
    }

    /// Resolve the subject before spending its budget. An old client's identifier is only
    /// a constraint on that same account, including under the final password lock.
    pub async fn start_staff_reauthentication(
        &self,
        credential: &str,
        identifier: Option<SignInIdentifier>,
        password: &str,
    ) -> Result<StaffSignInStart, StoreError> {
        let Ok(session) = self.verify_for(credential, SessionPurpose::Staff).await? else {
            return Ok(StaffSignInStart::Rejected(
                StaffSignInRejection::CredentialRejected,
            ));
        };
        let subject = PasswordSubject::Session {
            account: session.account_id,
            identifier,
        };
        self.staff_password(&subject, password, Some(session.session_id))
            .await
    }

    async fn staff_password(
        &self,
        subject: &PasswordSubject,
        raw_password: &str,
        session_id: Option<Uuid>,
    ) -> Result<StaffSignInStart, StoreError> {
        let reject = |reason| Ok(StaffSignInStart::Rejected(reason));
        let proof = match self.verify_password(subject, raw_password).await? {
            Ok(proof) => proof,
            Err(PasswordSignInRejection::InvalidCredentials) => {
                return reject(StaffSignInRejection::InvalidCredentials);
            }
            Err(PasswordSignInRejection::AccountDisabled) => {
                return reject(StaffSignInRejection::AccountDisabled);
            }
            Err(PasswordSignInRejection::RateLimited) => {
                return reject(StaffSignInRejection::RateLimited);
            }
        };
        if proof.disabled {
            self.release_attempt(proof.attempt).await;
            return reject(StaffSignInRejection::AccountDisabled);
        }
        let account_id = proof.account_id;
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
            .await?;
        let Some(disabled) = lock_proven_account(&mut tx, &proof, subject.identifier()).await?
        else {
            tx.rollback().await?;
            return reject(StaffSignInRejection::InvalidCredentials);
        };
        if disabled {
            tx.rollback().await?;
            self.release_attempt(proof.attempt).await;
            return reject(StaffSignInRejection::AccountDisabled);
        }
        let email: Option<(String, i64)> =
            sqlx::query_as("SELECT address, generation FROM account_emails WHERE account_id = $1")
                .bind(account_id)
                .fetch_optional(&mut *tx)
                .await?;
        // Every live account has exactly one verified address (`accounts.live_subject`
        // references it since 20261206000000_verified_email), so a missing or unparsable one is
        // broken storage: nothing is decided and nothing is mailed.
        let Some((address, email_generation)) = email else {
            return Err(StoreError::Unavailable);
        };
        let Some(address) = EmailAddress::parse(&address) else {
            return Err(StoreError::Unavailable);
        };
        // The password is proven; the failure counter of this account starts again.
        clear_attempts(&mut tx, account_id).await?;
        if let Some(pending) = self
            .pending(&mut tx, account_id, "staff", session_id, None)
            .await?
        {
            if let Some(id) = session_id
                && !lock_live_staff_session(&mut tx, account_id, id).await?
            {
                return reject(StaffSignInRejection::CredentialRejected);
            }
            tx.commit().await?;
            return Ok(StaffSignInStart::FactorRequired(pending));
        }
        let outcome = self
            .issue_challenge(
                &mut tx,
                &address,
                ChallengeScope::StaffSignIn {
                    account: account_id,
                    password_version: proof.version,
                    email_generation,
                },
                true,
            )
            .await?;
        if let (Some(id), ChallengeOutcome::Issued { handle, .. }) = (session_id, &outcome) {
            // Account lock serializes two tabs. A throttled send never invalidates a usable
            // challenge. The outbox entry and both updates roll back if revocation won.
            sqlx::query(
                "UPDATE email_challenges SET consumed_at = clock_timestamp()
                          WHERE account_id = $1 AND staff_session_id = $2 AND consumed_at IS NULL",
            )
            .bind(account_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE email_challenges SET staff_session_id = $1 WHERE id = $2")
                .bind(id)
                .bind(handle.id)
                .execute(&mut *tx)
                .await?;
            if !lock_live_staff_session(&mut tx, account_id, id).await? {
                tx.rollback().await?;
                self.release_attempt(proof.attempt).await;
                return reject(StaffSignInRejection::CredentialRejected);
            }
        }
        tx.commit().await?;
        self.issued(&outcome);
        Ok(match outcome {
            ChallengeOutcome::Issued { handle, expires_at } => {
                StaffSignInStart::SecondFactor { handle, expires_at }
            }
            ChallengeOutcome::RateLimited(throttle) => {
                StaffSignInStart::Rejected(StaffSignInRejection::CodeRateLimited(throttle))
            }
        })
    }

    /// Second step of a Staff sign-in: the code of a `staff_sign_in` challenge. Takes the account
    /// lock before the challenge (the order of every other code flow), then requires the account
    /// enabled, the password version and the address generation unchanged since the first step.
    /// Accounts with an authenticator use the separate, session-bound factor challenge.
    pub async fn complete_staff_sign_in(
        &self,
        handle: &ChallengeHandle,
        code: &Code,
    ) -> Result<SignInOutcome, StoreError> {
        self.complete_staff_challenge(handle, code, None).await
    }

    /// A session-bound OTP cannot be transferred, even to another session of the same Admin.
    pub async fn complete_staff_challenge(
        &self,
        handle: &ChallengeHandle,
        code: &Code,
        credential: Option<&str>,
    ) -> Result<SignInOutcome, StoreError> {
        let closed = Ok(SignInOutcome::Rejected(ChallengeRejection::ChallengeClosed));
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
            .await?;
        let account: Option<Uuid> = sqlx::query_scalar(
            "SELECT account_id FROM email_challenges WHERE id = $1 AND purpose = 'staff_sign_in'",
        )
        .bind(handle.id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(account_id) = account else {
            return closed;
        };
        let Some((disabled, password_version)) = lock_password_account(&mut tx, account_id).await?
        else {
            return closed;
        };
        let row = sqlx::query(
            "SELECT c.code_hash, c.failed_attempts, c.consumed_at IS NOT NULL AS consumed,
                    c.expires_at <= clock_timestamp() AS expired,
                    c.staff_password_version, c.staff_email_generation, c.staff_session_id,
                    (e.address = c.address AND e.generation = c.staff_email_generation)
                        IS TRUE AS same_address
               FROM email_challenges c
               LEFT JOIN account_emails e ON e.account_id = c.account_id
              WHERE c.id = $1 AND c.purpose = 'staff_sign_in' AND c.account_id = $2
                FOR UPDATE OF c",
        )
        .bind(handle.id)
        .bind(account_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return closed;
        };
        // Reject a missing or replaced session before consuming any of the code attempts.
        if let Some(id) = row.try_get::<Option<Uuid>, _>("staff_session_id")? {
            let Some(credential) = credential
                .and_then(SessionCredential::parse)
                .filter(|value| value.purpose() == SessionPurpose::Staff)
            else {
                return closed;
            };
            let matches: bool = sqlx::query_scalar(
                "SELECT EXISTS(
                SELECT 1 FROM sessions WHERE id = $1 AND token_hash = $2)",
            )
            .bind(id)
            .bind(credential.hash().as_slice())
            .fetch_one(&mut *tx)
            .await?;
            if !matches || !lock_live_staff_session(&mut tx, account_id, id).await? {
                return closed;
            }
        }
        if let Some(rejection) = self.attempt(&mut tx, handle, code, &row).await? {
            tx.commit().await?;
            return Ok(SignInOutcome::Rejected(rejection));
        }
        // The code is spent from here on, whatever the answer.
        if disabled {
            tx.commit().await?;
            return Ok(SignInOutcome::Rejected(ChallengeRejection::AccountDisabled));
        }
        let bound: i32 = row.try_get("staff_password_version")?;
        let same_address: bool = row.try_get("same_address")?;
        if bound != password_version
            || !same_address
            || factors::enabled(&mut tx, account_id).await?
        {
            tx.commit().await?;
            return closed;
        }
        let grant = match decide_session_issuance(
            account_id,
            SessionPurpose::Staff,
            AuthenticationProof::PasswordAndStaffEmailCode,
        ) {
            SessionDecision::Issue(grant) => grant,
            SessionDecision::Denied(_) => return Err(StoreError::Unavailable),
        };
        let session = self.issue_session(&mut tx, grant).await?;
        tx.commit().await?;
        Ok(SignInOutcome::Authenticated(session))
    }

    fn issued(&self, outcome: &ChallengeOutcome) {
        if matches!(outcome, ChallengeOutcome::Issued { .. }) {
            self.wake.notify_one();
        }
    }

    /// Resolve an exact verified address for the Staff directory's admitted private RPC.
    pub(crate) async fn account_for_verified_email(
        &self,
        email: &EmailAddress,
    ) -> Result<Option<Uuid>, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT account_id FROM account_emails WHERE address=$1")
                .bind(email.as_str())
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    /// Resolve verified emails for a batch of accounts in one query (Staff Admin only).
    pub(crate) async fn verified_emails_for_accounts(
        &self,
        account_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, StaffAccountEmail>, StoreError> {
        if account_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(Uuid, Option<String>, bool)> = sqlx::query_as(
            "SELECT a.id,
                    e.address,
                    EXISTS (SELECT 1 FROM account_deletions d WHERE d.account_id = a.id) AS deleted
             FROM accounts a
             LEFT JOIN account_emails e ON e.account_id = a.id AND e.verified_at IS NOT NULL
             WHERE a.id = ANY($1::uuid[])",
        )
        .bind(account_ids)
        .fetch_all(&self.pool)
        .await?;
        let mut out = HashMap::with_capacity(rows.len());
        for (id, address, deleted) in rows {
            let state = if deleted {
                StaffAccountEmail::Deleted
            } else if let Some(addr) = address {
                StaffAccountEmail::Verified(addr)
            } else {
                StaffAccountEmail::Absent
            };
            out.insert(id, state);
        }
        Ok(out)
    }

    /// The verified address of the account behind an active session. `None` for any credential
    /// that does not name an active session of an enabled account with a verified address.
    pub async fn verified_email(
        &self,
        credential: &str,
    ) -> Result<Option<SessionEmail>, StoreError> {
        // A Product account operation: a Staff credential never reads the private address.
        let Some(credential) = SessionCredential::parse(credential)
            .filter(|credential| credential.purpose() == SessionPurpose::Product)
        else {
            return Ok(None);
        };
        let row: Option<(Uuid, String)> = sqlx::query_as("SELECT s.id, e.address FROM sessions s
            JOIN accounts a ON a.id = s.account_id JOIN account_emails e ON e.account_id = a.id
            WHERE s.token_hash = $1 AND s.purpose = 'product' AND s.revoked_at IS NULL AND s.expires_at > clock_timestamp() AND a.disabled_at IS NULL")
            .bind(credential.hash().as_slice()).fetch_optional(&self.pool).await?;
        Ok(row.map(|(session_id, address)| SessionEmail {
            session_id,
            address,
        }))
    }

    pub async fn start_registration(
        &self,
        address: &EmailAddress,
    ) -> Result<ChallengeOutcome, StoreError> {
        let mut tx = self.pool.begin().await?;
        let outcome = self
            .issue_challenge(&mut tx, address, ChallengeScope::RegisterPassword, true)
            .await?;
        tx.commit().await?;
        self.issued(&outcome);
        Ok(outcome)
    }

    /// Issues a sign-in challenge for `address`. The account table is not read: the answer and
    /// the mail are the same for a new and an existing address.
    pub async fn start_sign_in(
        &self,
        address: &EmailAddress,
    ) -> Result<ChallengeOutcome, StoreError> {
        let mut tx = self.pool.begin().await?;
        let outcome = self
            .issue_challenge(&mut tx, address, ChallengeScope::SignIn, true)
            .await?;
        tx.commit().await?;
        self.issued(&outcome);
        Ok(outcome)
    }

    /// Answers a sign-in challenge with a Product session. On success the challenge is
    /// consumed, the account for the address is found or created (one account per address even
    /// under concurrent first sign-ins) and a session is issued, all in one transaction.
    pub async fn complete_sign_in(
        &self,
        handle: &ChallengeHandle,
        code: &Code,
    ) -> Result<SignInOutcome, StoreError> {
        self.complete_sign_in_for(handle, code, SessionPurpose::Product)
            .await
    }

    /// [`Self::complete_sign_in`] for `purpose`. A `staff` purpose only completes the second
    /// factor of [`Self::start_staff_sign_in`]: an email-code `sign_in` challenge never opens a
    /// Staff session, and a `staff_sign_in` challenge never opens a Product one.
    pub async fn complete_sign_in_for(
        &self,
        handle: &ChallengeHandle,
        code: &Code,
        purpose: SessionPurpose,
    ) -> Result<SignInOutcome, StoreError> {
        self.complete_sign_in_for_policy(handle, code, purpose, true)
            .await
    }

    /// Like [`Self::complete_sign_in_for`], with `allow_passwordless_provision`:
    /// - `false` (native mode where every new account must set a password): existing accounts
    ///   (including legacy OTP-only accounts) sign in normally; an unknown mailbox is NOT
    ///   provisioned passwordlessly — instead a 30-minute registration session is issued so the
    ///   person completes Stage 3 account setup.
    /// - `true` (legacy `email-code`-only mode without password auth): preserves `provision_account`.
    pub async fn complete_sign_in_for_policy(
        &self,
        handle: &ChallengeHandle,
        code: &Code,
        purpose: SessionPurpose,
        allow_passwordless_provision: bool,
    ) -> Result<SignInOutcome, StoreError> {
        if purpose == SessionPurpose::Staff {
            return self.complete_staff_sign_in(handle, code).await;
        }
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
            .await?;
        let address: Option<String> = sqlx::query_scalar(
            "SELECT address FROM email_challenges WHERE id = $1 AND purpose = 'sign_in'",
        )
        .bind(handle.id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(address) = address else {
            return Ok(SignInOutcome::Rejected(ChallengeRejection::ChallengeClosed));
        };
        deletion::lock_email_owner(&mut tx, &address).await?;
        let row = sqlx::query(
            "SELECT address, code_hash, failed_attempts, consumed_at IS NOT NULL AS consumed,
                    expires_at <= clock_timestamp() AS expired
               FROM email_challenges WHERE id = $1 AND purpose = 'sign_in' FOR UPDATE",
        )
        .bind(handle.id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return Ok(SignInOutcome::Rejected(ChallengeRejection::ChallengeClosed));
        };
        let address: String = row.try_get("address")?;
        if let Some(rejection) = self.attempt(&mut tx, handle, code, &row).await? {
            tx.commit().await?;
            return Ok(SignInOutcome::Rejected(rejection));
        }
        let (account_id, proof) = if allow_passwordless_provision {
            match provision_account(&mut tx, &address).await? {
                ProvisionedAccount::Existing(account_id) => {
                    (account_id, AuthenticationProof::EmailCode)
                }
                ProvisionedAccount::Created(account_id) => {
                    (account_id, AuthenticationProof::NewlyCreatedAccount)
                }
            }
        } else {
            let existing: Option<Uuid> =
                sqlx::query_scalar("SELECT account_id FROM account_emails WHERE address = $1")
                    .bind(&address)
                    .fetch_optional(&mut *tx)
                    .await?;
            match existing {
                Some(account_id) => (account_id, AuthenticationProof::EmailCode),
                None => {
                    let reg_session = self.issue_registration_session(&mut tx, &address).await?;
                    tx.commit().await?;
                    return Ok(SignInOutcome::RegistrationRequired(reg_session));
                }
            }
        };
        // Recheck the owner if it appeared while waiting on the mailbox.
        let disabled: bool = sqlx::query_scalar(
            "SELECT a.disabled_at IS NOT NULL FROM accounts a
             JOIN account_emails e ON e.account_id=a.id
             WHERE a.id=$1 AND e.address=$2 FOR UPDATE OF a",
        )
        .bind(account_id)
        .bind(&address)
        .fetch_one(&mut *tx)
        .await?;
        if disabled {
            // The code is spent either way; a disabled account gets no session.
            tx.commit().await?;
            return Ok(SignInOutcome::Rejected(ChallengeRejection::AccountDisabled));
        }
        if proof == AuthenticationProof::EmailCode
            && let Some(pending) = self
                .pending(&mut tx, account_id, "email_code", None, None)
                .await?
        {
            tx.commit().await?;
            return Ok(SignInOutcome::FactorRequired(pending));
        }
        let grant = match decide_session_issuance(account_id, SessionPurpose::Product, proof) {
            SessionDecision::Issue(grant) => grant,
            SessionDecision::Denied(_) => return Err(StoreError::Unavailable),
        };
        let session = self.issue_session(&mut tx, grant).await?;
        tx.commit().await?;
        Ok(SignInOutcome::Authenticated(session))
    }

    /// The Product session a credential names, if it is active now.
    pub async fn verify(
        &self,
        credential: &str,
    ) -> Result<Result<ActiveSession, CredentialRejection>, StoreError> {
        self.verify_for(credential, SessionPurpose::Product).await
    }

    /// The session a credential names, if it is active now *for `expected`*. A credential of
    /// another purpose is `wrong_purpose` before storage is read; an expired, revoked or disabled
    /// session is reported with its reason; nothing is changed.
    pub async fn verify_for(
        &self,
        credential: &str,
        expected: SessionPurpose,
    ) -> Result<Result<ActiveSession, CredentialRejection>, StoreError> {
        let Some(credential) = SessionCredential::parse(credential) else {
            // An automation token is a credential of another purpose, not an unknown one.
            return Ok(Err(if AutomationToken::parse(credential).is_some() {
                CredentialRejection::WrongPurpose
            } else {
                CredentialRejection::Unknown
            }));
        };
        if credential.purpose() != expected {
            return Ok(Err(CredentialRejection::WrongPurpose));
        }
        let row = sqlx::query(
            "SELECT s.id, s.account_id, s.created_at, s.expires_at, s.purpose,to_jsonb(s)->>'second_factor' AS second_factor,
                    s.revoked_at IS NOT NULL AS revoked, s.expires_at <= now() AS expired,
                    a.disabled_at IS NOT NULL AS disabled
               FROM sessions s JOIN accounts a ON a.id = s.account_id
              WHERE s.token_hash = $1",
        )
        .bind(credential.hash().as_slice())
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(Err(CredentialRejection::Unknown));
        };
        // The hash domain already separates purposes; a stored row disagreeing with its own
        // credential is not a session this authority issued.
        if row.try_get::<&str, _>("purpose")? != expected.as_str() {
            return Ok(Err(CredentialRejection::Unknown));
        }
        // Disabled first: disabling also revokes, but the account state is the authority.
        if row.try_get::<bool, _>("disabled")? {
            return Ok(Err(CredentialRejection::AccountDisabled));
        }
        if row.try_get::<bool, _>("revoked")? {
            return Ok(Err(CredentialRejection::Revoked));
        }
        if row.try_get::<bool, _>("expired")? {
            return Ok(Err(CredentialRejection::Expired));
        }
        Ok(Ok(ActiveSession {
            second_factor: row.try_get("second_factor")?,
            session_id: row.try_get("id")?,
            account_id: row.try_get("account_id")?,
            authenticated_at: row.try_get("created_at")?,
            expires_at: row.try_get("expires_at")?,
            purpose: expected,
        }))
    }

    /// Resolve a non-login Product session reference for the authenticated App process.
    pub(crate) async fn product_session_subject(
        &self,
        reference: Uuid,
    ) -> Result<Option<Uuid>, StoreError> {
        Ok(sqlx::query_scalar(
            "SELECT s.account_id FROM sessions s JOIN accounts a ON a.id = s.account_id
             WHERE s.id = $1 AND s.purpose = 'product' AND s.revoked_at IS NULL
               AND s.expires_at > clock_timestamp() AND a.disabled_at IS NULL",
        )
        .bind(reference)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Logout of a Product session.
    pub async fn revoke(&self, credential: &str) -> Result<bool, StoreError> {
        self.revoke_for(credential, SessionPurpose::Product).await
    }

    /// Logout of exactly the active session named by the credential at this surface.
    pub async fn revoke_for(
        &self,
        credential: &str,
        purpose: SessionPurpose,
    ) -> Result<bool, StoreError> {
        let Some(credential) = SessionCredential::parse(credential)
            .filter(|credential| credential.purpose() == purpose)
        else {
            return Ok(false);
        };
        let revoked: Option<Uuid> = sqlx::query_scalar(
            "UPDATE sessions SET revoked_at = now(), revoked_reason = 'logout'
              WHERE token_hash = $1 AND purpose = $2 AND revoked_at IS NULL AND expires_at > now()
             RETURNING id",
        )
        .bind(credential.hash().as_slice())
        .bind(purpose.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(revoked.is_some())
    }

    /// Starts a verified change of the session's account address. The code goes to the new
    /// address; the account keeps its subject.
    pub async fn start_email_change(
        &self,
        credential: &str,
        address: &EmailAddress,
    ) -> Result<EmailChangeStart, StoreError> {
        let Ok(session) = self.verify(credential).await? else {
            return Ok(EmailChangeStart::CredentialRejected);
        };
        let mut tx = self.pool.begin().await?;
        let holder: Option<Uuid> =
            sqlx::query_scalar("SELECT account_id FROM account_emails WHERE address = $1")
                .bind(address.as_str())
                .fetch_optional(&mut *tx)
                .await?;
        if holder == Some(session.account_id) {
            return Ok(EmailChangeStart::AddressUnavailable);
        }
        // Another account's address: same answer and same throttles as a free address, but no
        // mail, so nobody can learn whether an address is registered. Completing it would fail
        // on the unique address anyway.
        let deliver = holder.is_none();
        let outcome = self
            .issue_challenge(
                &mut tx,
                address,
                ChallengeScope::ChangeEmail(session.account_id),
                deliver,
            )
            .await?;
        tx.commit().await?;
        self.issued(&outcome);
        Ok(EmailChangeStart::Issued(outcome))
    }

    /// Completes an address change for the session's own account. The other sessions of the
    /// account are revoked (`email_changed`); the presenting session stays.
    pub async fn complete_email_change(
        &self,
        credential: &str,
        handle: &ChallengeHandle,
        code: &Code,
    ) -> Result<EmailChangeOutcome, StoreError> {
        self.email_change_with_factor(credential, handle, code, None)
            .await
    }
    pub(crate) async fn email_change_with_factor(
        &self,
        credential: &str,
        handle: &ChallengeHandle,
        code: &Code,
        factor: Option<&crate::contract::FactorInput>,
    ) -> Result<EmailChangeOutcome, StoreError> {
        let Ok(session) = self.verify(credential).await? else {
            return Ok(EmailChangeOutcome::CredentialRejected);
        };
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
            .await?;
        // Re-check the session under lock: a logout or disable racing this change either commits
        // first (and the change is refused) or waits for it.
        if lock_session(&mut tx, &session).await?.is_err() {
            return Ok(EmailChangeOutcome::CredentialRejected);
        }
        let row = sqlx::query(
            "SELECT address, code_hash, failed_attempts, consumed_at IS NOT NULL AS consumed,
                    expires_at <= clock_timestamp() AS expired
               FROM (SELECT * FROM email_challenges
              WHERE id = $1 AND purpose = 'change_email' AND account_id = $2 FOR UPDATE) locked",
        )
        .bind(handle.id)
        .bind(session.account_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return Ok(EmailChangeOutcome::Rejected(
                ChallengeRejection::ChallengeClosed,
            ));
        };
        let address: String = row.try_get("address")?;
        if let Some(rejection) = self.check(&mut tx, handle, code, &row).await? {
            tx.commit().await?;
            return Ok(EmailChangeOutcome::Rejected(rejection));
        }
        // The address may have been verified by another account since the challenge began.
        sqlx::query("SAVEPOINT address_change")
            .execute(&mut *tx)
            .await?;
        if factors::enabled(&mut tx, session.account_id).await? {
            let Some(input) = factor.filter(|f| f.method == crate::credential::SecondMethod::Totp)
            else {
                return Ok(EmailChangeOutcome::Rejected(
                    ChallengeRejection::InvalidCode,
                ));
            };
            if let Err(reason) = self
                .consume_factor(&mut tx, session.account_id, input)
                .await?
            {
                tx.commit().await?;
                return Ok(
                    if matches!(reason, crate::outcome::FactorOutcome::Throttled) {
                        EmailChangeOutcome::RateLimited
                    } else {
                        EmailChangeOutcome::Rejected(ChallengeRejection::InvalidCode)
                    },
                );
            }
            sqlx::query("SELECT set_config('vink.email_totp',$1,true)")
                .bind(session.account_id.to_string())
                .execute(&mut *tx)
                .await?;
        }
        if !spend(&mut tx, handle).await? {
            return Ok(EmailChangeOutcome::Rejected(
                ChallengeRejection::ChallengeClosed,
            ));
        }
        external::close_proofs_for_account(&mut tx, session.account_id).await?;
        external::close_signup_proofs_for_address(&mut tx, &address).await?;
        let updated = sqlx::query(
            "UPDATE account_emails SET address = $2, verified_at = now(), generation = generation + 1 WHERE account_id = $1",
        )
        .bind(session.account_id)
        .bind(&address)
        .execute(&mut *tx)
        .await;
        match updated {
            Ok(_) => {}
            Err(error) if is_unique_violation(&error) => {
                // Drop the failed update and the proofs it would have closed. Both proofs were
                // right, so the code is spent again.
                sqlx::query("ROLLBACK TO SAVEPOINT address_change")
                    .execute(&mut *tx)
                    .await?;
                spend(&mut tx, handle).await?;
                tx.commit().await?;
                return Ok(EmailChangeOutcome::Rejected(
                    ChallengeRejection::AddressUnavailable,
                ));
            }
            Err(error) => return Err(error.into()),
        }
        sqlx::query(
            "UPDATE sessions SET revoked_at = now(), revoked_reason = 'email_changed'
              WHERE account_id = $1 AND id <> $2 AND revoked_at IS NULL",
        )
        .bind(session.account_id)
        .bind(session.session_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(EmailChangeOutcome::Changed)
    }

    /// Records one attempt on a locked challenge row. `None`: accepted and consumed.
    async fn attempt(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        handle: &ChallengeHandle,
        code: &Code,
        row: &sqlx::postgres::PgRow,
    ) -> Result<Option<ChallengeRejection>, StoreError> {
        if let Some(rejection) = self.check(tx, handle, code, row).await? {
            return Ok(Some(rejection));
        }
        Ok((!spend(tx, handle).await?).then_some(ChallengeRejection::ChallengeClosed))
    }

    /// [`Self::attempt`] without spending an accepted code. A caller that also needs a second
    /// factor calls [`spend`] once that factor is accepted, so a refused factor leaves the code
    /// usable until it expires. The caller holds the row lock for both.
    async fn check(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        handle: &ChallengeHandle,
        code: &Code,
        row: &sqlx::postgres::PgRow,
    ) -> Result<Option<ChallengeRejection>, StoreError> {
        let stored: Vec<u8> = row.try_get("code_hash")?;
        let state = ChallengeState {
            consumed: row.try_get("consumed")?,
            expired: row.try_get("expired")?,
            failed_attempts: row.try_get("failed_attempts")?,
        };
        match decide_attempt(state, code_matches(handle, code, &stored), &self.policy) {
            Attempt::Closed => Ok(Some(ChallengeRejection::ChallengeClosed)),
            Attempt::Wrong { closes } => {
                sqlx::query(
                    "UPDATE email_challenges SET failed_attempts = failed_attempts + 1 WHERE id = $1",
                )
                .bind(handle.id)
                .execute(&mut **tx)
                .await?;
                Ok(Some(if closes {
                    ChallengeRejection::ChallengeClosed
                } else {
                    ChallengeRejection::InvalidCode
                }))
            }
            Attempt::Accept => Ok(None),
        }
    }

    /// Applies the ceilings, stores the verifier and, when `deliver`, the delivery intent, all in
    /// the caller's transaction. Nothing is sent here: the worker sends after commit.
    ///
    /// The per-address and per-account ceilings are exact (an advisory lock per address and the
    /// account row serialise them). The global ceiling is read without a lock, so
    /// concurrent requests can pass it by at most their number; it bounds mail volume, not a
    /// security property.
    async fn issue_challenge(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        address: &EmailAddress,
        scope: ChallengeScope,
        deliver: bool,
    ) -> Result<ChallengeOutcome, StoreError> {
        let recovery = match &scope {
            ChallengeScope::ResetPassword(binding) => *binding,
            _ => None,
        };
        let staff = match &scope {
            ChallengeScope::StaffSignIn {
                password_version,
                email_generation,
                ..
            } => Some((*password_version, *email_generation)),
            _ => None,
        };
        let binding = match &scope {
            ChallengeScope::FactorRecovery(_, pending, request) => Some((*pending, *request)),
            _ => None,
        };
        let management = match &scope {
            ChallengeScope::Management(_, session) => Some(*session),
            _ => None,
        };
        let (purpose, account) = match scope {
            ChallengeScope::FactorRecovery(account, ..) => (Purpose::FactorRecovery, Some(account)),
            ChallengeScope::Management(account, _) => (Purpose::Management, Some(account)),
            ChallengeScope::StaffSignIn { account, .. } => (Purpose::StaffSignIn, Some(account)),
            ChallengeScope::ResetPassword(binding) => {
                (Purpose::ResetPassword, binding.map(|b| b.account))
            }
            ChallengeScope::SignIn => (Purpose::SignIn, None),
            ChallengeScope::RegisterPassword => (Purpose::RegisterPassword, None),
            ChallengeScope::DeleteAccount(account) => (Purpose::DeleteAccount, account),
            ChallengeScope::ChangeEmail(account) => (Purpose::ChangeEmail, Some(account)),
            ChallengeScope::GoogleSignUp => (Purpose::GoogleSignUp, None),
            ChallengeScope::GoogleLink => (Purpose::GoogleLink, None),
        };
        if let Some(account) = account {
            sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR NO KEY UPDATE")
                .bind(account)
                .execute(&mut **tx)
                .await?;
        }
        // Serialise issuance per address so concurrent requests cannot both pass the throttle.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(address.as_str())
            .execute(&mut **tx)
            .await?;
        if let (Purpose::StaffSignIn, Some(account)) = (purpose, account) {
            // The Staff second factor has its own per-account ceiling (see the policy field).
            let staff_codes: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM email_challenges
                  WHERE account_id = $1 AND purpose = 'staff_sign_in'
                    AND created_at > now() - make_interval(secs => $2)",
            )
            .bind(account)
            .bind(self.policy.throttle_window.as_seconds_f64())
            .fetch_one(&mut **tx)
            .await?;
            if staff_codes >= self.policy.max_staff_codes_per_window {
                return Ok(ChallengeOutcome::RateLimited(Throttle::Account));
            }
        } else {
            let recent: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM email_challenges
                  WHERE address = $1 AND purpose <> 'staff_sign_in'
                    AND created_at > now() - make_interval(secs => $2)",
            )
            .bind(address.as_str())
            .bind(self.policy.throttle_window.as_seconds_f64())
            .fetch_one(&mut **tx)
            .await?;
            if recent >= self.policy.max_challenges_per_window {
                return Ok(ChallengeOutcome::RateLimited(Throttle::Address));
            }
        }
        // The per-account ceiling bounds address changes and deletions. A Staff second factor
        // keeps the per-address and global ceilings and the password throttle before it.
        if let Some(account) =
            account.filter(|_| !matches!(purpose, Purpose::ResetPassword | Purpose::StaffSignIn))
        {
            let changes: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM email_challenges
                  WHERE account_id = $1 AND purpose NOT IN ('reset_password', 'staff_sign_in')
                    AND created_at > now() - make_interval(secs => $2)",
            )
            .bind(account)
            .bind(self.policy.account_window.as_seconds_f64())
            .fetch_one(&mut **tx)
            .await?;
            if changes >= self.policy.max_email_changes_per_window {
                return Ok(ChallengeOutcome::RateLimited(Throttle::Account));
            }
        }
        let everywhere: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM email_challenges
              WHERE created_at > now() - make_interval(secs => $1)",
        )
        .bind(self.policy.global_window.as_seconds_f64())
        .fetch_one(&mut **tx)
        .await?;
        if everywhere >= self.policy.max_challenges_globally {
            return Ok(ChallengeOutcome::RateLimited(Throttle::Global));
        }
        let handle = ChallengeHandle::generate(Uuid::now_v7())?;
        let code = Code::generate()?;
        let verifier = code_hash(&handle, &code);
        let expires_at: OffsetDateTime = if purpose == Purpose::ResetPassword {
            sqlx::query_scalar(
                "INSERT INTO email_challenges (id, purpose, address, account_id, code_hash, expires_at,
                                               reset_handle_hash, reset_password_version, reset_email_generation)
                 VALUES ($1, 'reset_password', $2, $3, $4, clock_timestamp() + make_interval(secs => $5), $6, $7, $8)
                 RETURNING expires_at",
            )
            .bind(handle.id)
            .bind(address.as_str())
            .bind(account)
            .bind(verifier.as_slice())
            .bind(self.policy.challenge_ttl.as_seconds_f64())
            .bind(recovery_hash(&handle).as_slice())
            .bind(recovery.map(|binding| binding.password_version))
            .bind(recovery.map(|binding| binding.email_generation))
            .fetch_one(&mut **tx).await?
        } else if let Some((password_version, email_generation)) = staff {
            sqlx::query_scalar(
                "INSERT INTO email_challenges (id, purpose, address, account_id, code_hash, expires_at,
                                               staff_password_version, staff_email_generation)
                 VALUES ($1, 'staff_sign_in', $2, $3, $4, clock_timestamp() + make_interval(secs => $5), $6, $7)
                 RETURNING expires_at",
            )
            .bind(handle.id)
            .bind(address.as_str())
            .bind(account)
            .bind(verifier.as_slice())
            .bind(self.policy.challenge_ttl.as_seconds_f64())
            .bind(password_version)
            .bind(email_generation)
            .fetch_one(&mut **tx).await?
        } else if let Some((pending, request)) = binding {
            sqlx::query_scalar(
                "INSERT INTO email_challenges(id,purpose,address,account_id,code_hash,expires_at,recovery_pending,recovery_request)
                 VALUES ($1,'factor_recovery',$2,$3,$4,clock_timestamp()+make_interval(secs=>$5),$6,$7) RETURNING expires_at",
            ).bind(handle.id).bind(address.as_str()).bind(account).bind(verifier.as_slice())
                .bind(self.policy.challenge_ttl.as_seconds_f64()).bind(pending).bind(request)
                .fetch_one(&mut **tx).await?
        } else if let Some(management) = management {
            sqlx::query_scalar(
                "INSERT INTO email_challenges (id, purpose, address, account_id, code_hash, expires_at,factor_session_id)
                 VALUES ($1, $2, $3, $4, $5, clock_timestamp() + make_interval(secs => $6),$7)
                 RETURNING expires_at",
            )
            .bind(handle.id)
            .bind(purpose.label())
            .bind(address.as_str())
            .bind(account)
            .bind(verifier.as_slice())
            .bind(self.policy.challenge_ttl.as_seconds_f64())
            .bind(management).fetch_one(&mut **tx).await?
        } else {
            sqlx::query_scalar(
                "INSERT INTO email_challenges (id, purpose, address, account_id, code_hash, expires_at)
                 VALUES ($1, $2, $3, $4, $5, clock_timestamp() + make_interval(secs => $6))
                 RETURNING expires_at",
            )
            .bind(handle.id)
            .bind(purpose.label())
            .bind(address.as_str())
            .bind(account)
            .bind(verifier.as_slice())
            .bind(self.policy.challenge_ttl.as_seconds_f64())
            .fetch_one(&mut **tx).await?
        };
        if deliver {
            delivery::enqueue(tx, handle.id, purpose, address, &code).await?;
        }
        Ok(ChallengeOutcome::Issued { handle, expires_at })
    }

    async fn issue_registration_session(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        address: &str,
    ) -> Result<NewRegistrationSession, StoreError> {
        let token = RegistrationToken::generate()?;
        let session_id = Uuid::now_v7();
        let expires_at: OffsetDateTime = sqlx::query_scalar(
            "INSERT INTO registration_sessions (id, address, token_hash, expires_at)
             VALUES ($1, $2, $3, clock_timestamp() + make_interval(secs => $4))
             RETURNING expires_at",
        )
        .bind(session_id)
        .bind(address)
        .bind(token.hash().as_slice())
        .bind(self.policy.registration_session_ttl.as_seconds_f64())
        .fetch_one(&mut **tx)
        .await?;
        Ok(NewRegistrationSession {
            session_id,
            token,
            email: address.to_owned(),
            expires_at,
        })
    }

    async fn issue_session(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        grant: SessionGrant,
    ) -> Result<NewSession, StoreError> {
        let second = grant.second();
        let (account_id, purpose) = grant.into_parts();
        let credential = SessionCredential::generate(purpose)?;
        let session_id = Uuid::now_v7();
        // A Product row takes the column default, exactly as every binary before #744 wrote it,
        // so issuing Product sessions does not depend on the purpose migration having run.
        let insert = match (purpose, second) {
            (SessionPurpose::Product, None) => {
                "INSERT INTO sessions (id, account_id, token_hash, expires_at)
                 VALUES ($1, $2, $3, now() + make_interval(secs => $4))
                 RETURNING created_at, expires_at"
            }
            (_, Some(_)) => {
                "INSERT INTO sessions (id, account_id, token_hash, expires_at, purpose, second_factor)
                 VALUES ($1, $2, $3, now() + make_interval(secs => $4), $5, $6)
                 RETURNING created_at, expires_at"
            }
            (SessionPurpose::Staff, None) => return Err(StoreError::Unavailable),
        };
        let mut statement = sqlx::query(insert)
            .bind(session_id)
            .bind(account_id)
            .bind(credential.hash().as_slice())
            .bind(self.policy.session_ttl_for(purpose).as_seconds_f64());
        if let Some(method) = second {
            statement = statement.bind(purpose.as_str()).bind(method);
        }
        let row = statement.fetch_one(&mut **tx).await?;
        Ok(NewSession {
            session_id,
            account_id,
            credential,
            authenticated_at: row.try_get("created_at")?,
            expires_at: row.try_get("expires_at")?,
        })
    }
}

/// Locks the account and its password row (in that order, as every password write does) and
/// reads standing and password version after any wait. `None`: the account has no password.
async fn lock_password_account(
    tx: &mut Transaction<'_, Postgres>,
    account_id: Uuid,
) -> Result<Option<(bool, i32)>, StoreError> {
    let row = sqlx::query(
        "SELECT a.disabled_at IS NOT NULL AS disabled, ap.version
           FROM accounts a
           JOIN account_passwords ap ON ap.account_id = a.id
          WHERE a.id = $1
            FOR UPDATE OF a, ap",
    )
    .bind(account_id)
    .fetch_optional(&mut **tx)
    .await?;
    row.map(|row| Ok((row.try_get("disabled")?, row.try_get("version")?)))
        .transpose()
}

/// Confirms `proof` under the account lock and answers whether the account is disabled. `None`
/// when what was proven no longer holds: the account or its password is gone, the password was
/// reset, or `identifier` moved to another account while the hash was being checked.
async fn lock_proven_account(
    tx: &mut Transaction<'_, Postgres>,
    proof: &PasswordProof,
    identifier: Option<&SignInIdentifier>,
) -> Result<Option<bool>, StoreError> {
    let Some((disabled, version)) = lock_password_account(tx, proof.account_id).await? else {
        return Ok(None);
    };
    // A separate statement, so it reads what was committed during the lock wait above. An email
    // change takes the same account lock, so the answer holds until this transaction ends.
    let named: bool = match identifier {
        None => true,
        Some(SignInIdentifier::Email(address)) => {
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM account_emails WHERE account_id = $1 AND address = $2)",
            )
            .bind(proof.account_id)
            .bind(address.as_str())
            .fetch_one(&mut **tx)
            .await?
        }
        Some(SignInIdentifier::Username(username)) => {
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM account_passwords WHERE account_id = $1 AND username = $2)",
            )
            .bind(proof.account_id)
            .bind(username.as_str())
            .fetch_one(&mut **tx)
            .await?
        }
    };
    Ok((named && version == proof.version).then_some(disabled))
}

/// Spends an accepted code. The row is locked, so this always matches; the condition is a second
/// fence in case a caller ever reads the row without `FOR UPDATE`.
async fn spend(
    tx: &mut Transaction<'_, Postgres>,
    handle: &ChallengeHandle,
) -> Result<bool, StoreError> {
    let consumed = sqlx::query(
        "UPDATE email_challenges SET consumed_at = now()
          WHERE id = $1 AND consumed_at IS NULL",
    )
    .bind(handle.id)
    .execute(&mut **tx)
    .await?;
    Ok(consumed.rows_affected() == 1)
}

/// A proven password starts the failure counter of its account again.
async fn clear_attempts(
    tx: &mut Transaction<'_, Postgres>,
    account_id: Uuid,
) -> Result<(), StoreError> {
    sqlx::query("DELETE FROM password_login_attempts WHERE account_id = $1")
        .bind(account_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Account before session, as in disable. `NO KEY UPDATE` also allows another transaction to
/// insert a foreign-key reference to the account without contending with this standing check.
async fn lock_session(
    tx: &mut Transaction<'_, Postgres>,
    session: &ActiveSession,
) -> Result<Result<OffsetDateTime, CredentialRejection>, StoreError> {
    let disabled: Option<bool> = sqlx::query_scalar(
        "SELECT disabled_at IS NOT NULL FROM accounts WHERE id = $1 FOR NO KEY UPDATE",
    )
    .bind(session.account_id)
    .fetch_optional(&mut **tx)
    .await?;
    match disabled {
        None => return Ok(Err(CredentialRejection::Unknown)),
        Some(true) => return Ok(Err(CredentialRejection::AccountDisabled)),
        Some(false) => {}
    }
    // A time predicate inside the locking query can be evaluated before waiting for the row.
    let expires_at = sqlx::query_scalar(
        "WITH locked_session AS MATERIALIZED (
            SELECT expires_at FROM sessions
             WHERE id = $1 AND account_id = $2 AND revoked_at IS NULL
             FOR NO KEY UPDATE
        )
        SELECT expires_at FROM locked_session WHERE expires_at > clock_timestamp()",
    )
    .bind(session.session_id)
    .bind(session.account_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(expires_at.ok_or(CredentialRejection::Revoked))
}

enum ProvisionedAccount {
    Existing(Uuid),
    Created(Uuid),
}

/// The account that verified `address`, created if none has. Two first sign-ins for one address
/// race on `account_emails_address_key`: the loser removes its unreferenced account row and
/// reads the winner's, so exactly one account (and later one Vink principal) exists.
async fn provision_account(
    tx: &mut Transaction<'_, Postgres>,
    address: &str,
) -> Result<ProvisionedAccount, StoreError> {
    let existing: Option<Uuid> =
        sqlx::query_scalar("SELECT account_id FROM account_emails WHERE address = $1")
            .bind(address)
            .fetch_optional(&mut **tx)
            .await?;
    if let Some(account) = existing {
        return Ok(ProvisionedAccount::Existing(account));
    }
    let candidate = Uuid::now_v7();
    sqlx::query("INSERT INTO accounts (id) VALUES ($1)")
        .bind(candidate)
        .execute(&mut **tx)
        .await?;
    let inserted: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO account_emails (account_id, address, verified_at) VALUES ($1, $2, now())
         ON CONFLICT (address) DO NOTHING RETURNING account_id",
    )
    .bind(candidate)
    .bind(address)
    .fetch_optional(&mut **tx)
    .await?;
    if let Some(account) = inserted {
        return Ok(ProvisionedAccount::Created(account));
    }
    sqlx::query("DELETE FROM accounts WHERE id = $1")
        .bind(candidate)
        .execute(&mut **tx)
        .await?;
    let winner = sqlx::query_scalar("SELECT account_id FROM account_emails WHERE address = $1")
        .bind(address)
        .fetch_one(&mut **tx)
        .await?;
    Ok(ProvisionedAccount::Existing(winner))
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(db) if db.code().as_deref() == Some("23505"))
}

/// Operator result of `vink-identity account disable|enable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountChange {
    Changed { sessions_revoked: u64 },
    Unchanged,
    UnknownAccount,
}

/// Disables an account and revokes every open session in one transaction. Already disabled:
/// unchanged. Re-enabling never restores a revoked session.
pub async fn disable_account(pool: &PgPool, account: Uuid) -> Result<AccountChange, StoreError> {
    let mut tx = pool.begin().await?;
    let exists: Option<bool> =
        sqlx::query_scalar("SELECT disabled_at IS NOT NULL FROM accounts WHERE id = $1 FOR UPDATE")
            .bind(account)
            .fetch_optional(&mut *tx)
            .await?;
    let change = match exists {
        None => AccountChange::UnknownAccount,
        Some(true) => AccountChange::Unchanged,
        Some(false) => {
            sqlx::query("UPDATE accounts SET disabled_at = now() WHERE id = $1")
                .bind(account)
                .execute(&mut *tx)
                .await?;
            // Close pending external link proofs before revoking sessions (global lock order).
            external::close_proofs_for_account(&mut tx, account).await?;
            let revoked = sqlx::query(
                "UPDATE sessions SET revoked_at = now(), revoked_reason = 'account_disabled'
                  WHERE account_id = $1 AND revoked_at IS NULL",
            )
            .bind(account)
            .execute(&mut *tx)
            .await?;
            AccountChange::Changed {
                sessions_revoked: revoked.rows_affected(),
            }
        }
    };
    tx.commit().await?;
    Ok(change)
}

/// Operator command `vink-identity sessions revoke <purpose>`: closes every open session of one
/// purpose (`purpose_retired`) in one statement, e.g. before an App/Identity rollback that must
/// not see Staff sessions, or after a restore. Returns how many were closed; idempotent.
pub async fn revoke_purpose(pool: &PgPool, purpose: SessionPurpose) -> Result<u64, StoreError> {
    let revoked = sqlx::query(
        "UPDATE sessions SET revoked_at = clock_timestamp(), revoked_reason = 'purpose_retired'
          WHERE purpose = $1 AND revoked_at IS NULL",
    )
    .bind(purpose.as_str())
    .execute(pool)
    .await?;
    Ok(revoked.rows_affected())
}

pub async fn enable_account(pool: &PgPool, account: Uuid) -> Result<AccountChange, StoreError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT disabled_at IS NOT NULL AS disabled,
                EXISTS (SELECT 1 FROM account_deletions WHERE account_id = $1) AS retired
           FROM accounts WHERE id = $1 FOR UPDATE",
    )
    .bind(account)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Ok(AccountChange::UnknownAccount);
    };
    let disabled: bool = row.try_get("disabled")?;
    let retired: bool = row.try_get("retired")?;
    if !disabled || retired {
        return Ok(AccountChange::Unchanged);
    }
    sqlx::query("UPDATE accounts SET disabled_at = NULL WHERE id = $1")
        .bind(account)
        .execute(&mut *tx)
        .await?;
    // Close any external link proof issued while disabled so re-enabling cannot activate it.
    external::close_proofs_for_account(&mut tx, account).await?;
    tx.commit().await?;
    Ok(AccountChange::Changed {
        sessions_revoked: 0,
    })
}

/// How long closed records are kept before [`prune`] deletes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retention {
    /// After a challenge expires (its delivery row goes with it).
    pub challenges: time::Duration,
    /// After a session closed: expiry or revocation, whichever is later.
    pub sessions: time::Duration,
    /// After an external OAuth sign-in transaction expires.
    pub external_sign_ins: time::Duration,
}

impl Default for Retention {
    fn default() -> Self {
        Self {
            challenges: time::Duration::days(7),
            sessions: time::Duration::days(30),
            external_sign_ins: time::Duration::days(1),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pruned {
    pub challenges: u64,
    pub sessions: u64,
    pub external_sign_ins: u64,
    pub external_proofs_closed: u64,
}

/// Deletes expired challenges (and their deliveries), expired external sign-ins (clearing
/// secrets and closing proofs immediately on expiry), and long-closed sessions. Never touches an
/// account, a verified address, an external link, an open session or a challenge that could still
/// be answered. Idempotent; safe to run from several processes at once.
pub async fn prune(pool: &PgPool, retention: Retention) -> Result<Pruned, StoreError> {
    sqlx::query("DELETE FROM factor_recoveries WHERE requested_at + interval '336 hours'<=clock_timestamp()").execute(pool).await?;
    sqlx::query("DELETE FROM second_factor_challenges WHERE expires_at<=clock_timestamp()")
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM totp_setups WHERE expires_at<=clock_timestamp()")
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM second_factor_attempts WHERE attempted_at<=clock_timestamp()-interval '15 minutes'").execute(pool).await?;
    sqlx::query(
        "DELETE FROM security_notices WHERE finished_at<clock_timestamp()-interval '7 days'",
    )
    .execute(pool)
    .await?;
    let (external_sign_ins, external_proofs_closed) =
        external::prune_external(pool, retention.external_sign_ins).await?;
    let challenges = sqlx::query(
        "DELETE FROM email_challenges WHERE expires_at < now() - make_interval(secs => $1)",
    )
    .bind(retention.challenges.as_seconds_f64())
    .execute(pool)
    .await?
    .rows_affected();
    let sessions = sqlx::query(
        "DELETE FROM sessions
          WHERE GREATEST(expires_at, COALESCE(revoked_at, expires_at))
                < now() - make_interval(secs => $1)",
    )
    .bind(retention.sessions.as_seconds_f64())
    .execute(pool)
    .await?
    .rows_affected();
    sqlx::query(
        "DELETE FROM registration_sessions WHERE expires_at < now() - make_interval(secs => $1)",
    )
    .bind(retention.challenges.as_seconds_f64())
    .execute(pool)
    .await?;
    let _ = sqlx::query(
        "DELETE FROM password_login_attempts WHERE created_at < now() - INTERVAL '1 day'",
    )
    .execute(pool)
    .await;
    Ok(Pruned {
        challenges,
        sessions,
        external_sign_ins,
        external_proofs_closed,
    })
}
