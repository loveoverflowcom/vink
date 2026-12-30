//! External OAuth/OIDC sign-in persistence (PR 2, #1241 / VDR-AUTH-GOOGLE-SIGN-IN@r1):
//! single-use sign-in transactions (`external_sign_ins`), one-to-one provider links
//! (`account_external_identities`), mailbox-confirmation proofs (`external_link_proofs`),
//! unlink revocation fences (`external_identity_unlinks`), T1–T3, cancel, prune and operator
//! unlink.
//!
//! Global lock order shared with [`super`], [`super::deletion`] and [`super::recovery`]:
//! `accounts` (ascending UUID) -> mailbox advisory lock -> `external_sign_ins` (ascending id) ->
//! `external_link_proofs` / `email_challenges` (ascending id) -> `mail_deliveries` -> `sessions`.
//! T3 waits for the unique address while it holds its sign-in, so a writer that claims an address
//! closes the sign-up proofs of that address (sign-in rows) before it writes `account_emails`.
//!
//! Contention strategy (`#1241 CHOICE-01` Option A): follow the owner lock order without a
//! separate `sub` lock, and retry T2 at most once after a confirmed rollback if a concurrent
//! writer wins a unique email/link constraint or changes mailbox ownership mid-flight.

use sqlx::{PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{AccountStore, ChallengeScope, StoreError, is_unique_violation};
use crate::contract::ChallengeRejection;
use crate::credential::{ChallengeHandle, SessionPurpose};
use crate::email_code::Code;
use crate::external::{
    ExternalProvider, ExternalSignInHandle, OAuthNonce, OAuthState, PkceVerifier, ProviderSubject,
    VerifiedExternalClaims, hash_oauth_state, is_google_authoritative_email,
};
use crate::outcome::{
    ChallengeOutcome, ConsumedExternalSignIn, ExternalIdentityUnlink, ExternalLinkOutcome,
    ExternalLinkRejection, ExternalSignInCancel, ExternalSignInConsume, ExternalSignInOutcome,
    ExternalSignInRejection, StartedExternalSignIn,
};
use crate::session_policy::{AuthenticationProof, SessionDecision, decide_session_issuance};

/// Upper bound enforced by `external_sign_ins` schema CHECK (`expires_at <= created_at + 10m`).
const MAX_SIGN_IN_TTL_SECONDS: f64 = 600.0;

struct LockedSignIn {
    expires_at: OffsetDateTime,
}

enum OpenSignIn {
    Open(LockedSignIn),
    Closed,
}

impl AccountStore {
    /// Persists a single-use browser-bound external sign-in transaction before redirecting to the
    /// provider. Only `browser_hash` and `state_hash` are stored; raw secrets return once.
    pub async fn start_external_sign_in(
        &self,
        provider: ExternalProvider,
    ) -> Result<StartedExternalSignIn, StoreError> {
        let sign_in_id = Uuid::now_v7();
        let handle = ExternalSignInHandle::generate(sign_in_id)?;
        let state = OAuthState::generate()?;
        let nonce = OAuthNonce::generate()?;
        let pkce_verifier = PkceVerifier::generate()?;
        let ttl = self
            .policy
            .external_sign_in_ttl
            .as_seconds_f64()
            .clamp(1.0, MAX_SIGN_IN_TTL_SECONDS);
        let expires_at: OffsetDateTime = sqlx::query_scalar(
            "WITH ts AS (SELECT clock_timestamp() AS now)
             INSERT INTO external_sign_ins
                 (id, provider, browser_hash, state_hash, nonce, pkce_verifier, created_at, expires_at)
             SELECT $1, $2, $3, $4, $5, $6, ts.now, ts.now + make_interval(secs => $7)
               FROM ts
             RETURNING expires_at",
        )
        .bind(sign_in_id)
        .bind(provider.as_str())
        .bind(handle.browser_hash().as_slice())
        .bind(state.hash().as_slice())
        .bind(nonce.expose())
        .bind(pkce_verifier.expose())
        .bind(ttl)
        .fetch_one(&self.pool)
        .await?;
        Ok(StartedExternalSignIn {
            handle,
            state,
            nonce,
            pkce_verifier,
            expires_at,
        })
    }

    /// T1 (success callback): atomically consumes a matching, open, unexpired sign-in and clears
    /// its stored `nonce` and `pkce_verifier`. Commits before any network I/O to Google.
    /// Wrong state, wrong browser secret, replay or expiry returns `Closed` without touching any
    /// other sign-in row.
    pub async fn consume_external_sign_in(
        &self,
        provider: ExternalProvider,
        handle: &ExternalSignInHandle,
        raw_state: &str,
    ) -> Result<ExternalSignInConsume, StoreError> {
        let state_hash = hash_oauth_state(raw_state);
        let row = sqlx::query(
            "WITH t AS MATERIALIZED (
                 SELECT id, nonce, pkce_verifier
                   FROM external_sign_ins
                  WHERE id = $1
                    AND provider = $2
                    AND browser_hash = $3
                    AND state_hash = $4
                    AND consumed_at IS NULL
                    AND cancelled_at IS NULL
                    FOR UPDATE
             )
             UPDATE external_sign_ins s
                SET consumed_at = clock_timestamp(),
                    nonce = NULL,
                    pkce_verifier = NULL
               FROM t
              WHERE s.id = t.id
                AND s.expires_at > clock_timestamp()
             RETURNING t.nonce, t.pkce_verifier",
        )
        .bind(handle.id)
        .bind(provider.as_str())
        .bind(handle.browser_hash().as_slice())
        .bind(state_hash.as_slice())
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(ExternalSignInConsume::Closed);
        };
        let nonce: Option<String> = row.try_get("nonce")?;
        let pkce_verifier: Option<String> = row.try_get("pkce_verifier")?;
        let (Some(nonce), Some(pkce_verifier)) = (nonce, pkce_verifier) else {
            return Ok(ExternalSignInConsume::Closed);
        };
        Ok(ExternalSignInConsume::Consumed(ConsumedExternalSignIn {
            sign_in_id: handle.id,
            nonce: OAuthNonce::from_stored(nonce),
            pkce_verifier: PkceVerifier::from_stored(pkce_verifier),
        }))
    }

    /// T1 (provider error / `access_denied` callback): when `state` and `browser_hash` match an
    /// open unexpired sign-in, marks it consumed and cancelled in one committed statement without
    /// exchanging any code. Returns `true` if this sign-in matched and was cancelled.
    pub async fn reject_external_sign_in_callback(
        &self,
        provider: ExternalProvider,
        handle: &ExternalSignInHandle,
        raw_state: &str,
    ) -> Result<bool, StoreError> {
        let state_hash = hash_oauth_state(raw_state);
        let cancelled: Option<Uuid> = sqlx::query_scalar(
            "WITH t AS MATERIALIZED (
                 SELECT id
                   FROM external_sign_ins
                  WHERE id = $1
                    AND provider = $2
                    AND browser_hash = $3
                    AND state_hash = $4
                    AND consumed_at IS NULL
                    AND cancelled_at IS NULL
                    FOR UPDATE
             )
             UPDATE external_sign_ins s
                SET consumed_at = clock_timestamp(),
                    cancelled_at = clock_timestamp(),
                    nonce = NULL,
                    pkce_verifier = NULL
               FROM t
              WHERE s.id = t.id
                AND s.expires_at > clock_timestamp()
             RETURNING s.id",
        )
        .bind(handle.id)
        .bind(provider.as_str())
        .bind(handle.browser_hash().as_slice())
        .bind(state_hash.as_slice())
        .fetch_optional(&self.pool)
        .await?;
        Ok(cancelled.is_some())
    }

    /// T2: applies the five ordered rules of `docs/domains/accounts/google-sign-in.md` §2 to an
    /// already-consumed sign-in and a verified ID token. Never holds a database connection across
    /// network I/O, never calls `provision_account()`, and never issues a Staff session.
    pub async fn complete_external_sign_in(
        &self,
        handle: &ExternalSignInHandle,
        claims: &VerifiedExternalClaims,
    ) -> Result<ExternalSignInOutcome, StoreError> {
        let subject_hash = claims.provider.subject_hash(&claims.subject);

        // CHOICE-01 Option A: initial attempt + at most one retry after a confirmed rollback.
        for _attempt in 0..2 {
            let mut tx = self
                .pool
                .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
                .await?;

            // Pre-read only to determine which account (if any) must be locked first.
            let linked_hint: Option<Uuid> = sqlx::query_scalar(
                "SELECT account_id FROM account_external_identities
                  WHERE provider = $1 AND provider_subject = $2",
            )
            .bind(claims.provider.as_str())
            .bind(claims.subject.as_str())
            .fetch_optional(&mut *tx)
            .await?;

            // --- Rule 1: `sub` already linked -> sign into that account only, ignore email ---
            if let Some(account_id) = linked_hint {
                lock_account(&mut tx, account_id).await?;
                let OpenSignIn::Open(_) =
                    lock_open_sign_in(&mut tx, handle, claims.provider, &subject_hash).await?
                else {
                    tx.commit().await?;
                    return Ok(ExternalSignInOutcome::Rejected(
                        ExternalSignInRejection::Closed,
                    ));
                };
                // Re-read link and account standing under locks. If the link disappeared while
                // waiting, close the sign-in and NEVER fall through to email rules.
                let row = sqlx::query(
                    "SELECT a.disabled_at IS NOT NULL AS disabled, a.retired
                       FROM account_external_identities l
                       JOIN accounts a ON a.id = l.account_id
                      WHERE l.provider = $1 AND l.provider_subject = $2 AND l.account_id = $3",
                )
                .bind(claims.provider.as_str())
                .bind(claims.subject.as_str())
                .bind(account_id)
                .fetch_optional(&mut *tx)
                .await?;
                let Some(row) = row else {
                    mark_sign_in_cancelled(&mut tx, handle.id).await?;
                    tx.commit().await?;
                    return Ok(ExternalSignInOutcome::Rejected(
                        ExternalSignInRejection::Closed,
                    ));
                };
                if row.try_get::<bool, _>("disabled")? || row.try_get::<bool, _>("retired")? {
                    mark_sign_in_cancelled(&mut tx, handle.id).await?;
                    tx.commit().await?;
                    return Ok(ExternalSignInOutcome::Rejected(
                        ExternalSignInRejection::AccountDisabled,
                    ));
                }
                if let Some(pending) = self
                    .pending(
                        &mut tx,
                        account_id,
                        "google",
                        None,
                        Some((handle.id, claims.subject.as_str())),
                    )
                    .await?
                {
                    if !sign_in_still_open_and_unexpired(&mut tx, handle.id).await? {
                        return Ok(ExternalSignInOutcome::Rejected(
                            ExternalSignInRejection::Closed,
                        ));
                    }
                    tx.commit().await?;
                    return Ok(ExternalSignInOutcome::FactorRequired(pending));
                }
                let grant = match decide_session_issuance(
                    account_id,
                    SessionPurpose::Product,
                    AuthenticationProof::LinkedExternalIdentity,
                ) {
                    SessionDecision::Issue(grant) => grant,
                    SessionDecision::Denied(_) => return Err(StoreError::Unavailable),
                };
                let session = self.issue_session(&mut tx, grant).await?;
                if !bind_issued_session(&mut tx, handle.id, session.session_id).await? {
                    tx.rollback().await?;
                    return Ok(ExternalSignInOutcome::Rejected(
                        ExternalSignInRejection::Closed,
                    ));
                }
                tx.commit().await?;
                return Ok(ExternalSignInOutcome::Authenticated(session));
            }

            // --- Rule 2: unlinked `sub` requires `email_verified == true` and a valid email ---
            let Some(email) = claims.email.as_ref().filter(|_| claims.email_verified) else {
                let OpenSignIn::Open(_) =
                    lock_open_sign_in(&mut tx, handle, claims.provider, &subject_hash).await?
                else {
                    tx.commit().await?;
                    return Ok(ExternalSignInOutcome::Rejected(
                        ExternalSignInRejection::Closed,
                    ));
                };
                // Check if another transaction linked `sub` right before we locked `external_sign_ins`.
                let raced_link: Option<Uuid> = sqlx::query_scalar(
                    "SELECT account_id FROM account_external_identities
                      WHERE provider = $1 AND provider_subject = $2",
                )
                .bind(claims.provider.as_str())
                .bind(claims.subject.as_str())
                .fetch_optional(&mut *tx)
                .await?;
                if raced_link.is_some() {
                    tx.rollback().await?;
                    continue;
                }
                mark_sign_in_cancelled(&mut tx, handle.id).await?;
                tx.commit().await?;
                return Ok(ExternalSignInOutcome::Rejected(
                    ExternalSignInRejection::EmailUnverified,
                ));
            };

            // Take the account lock in the lookup itself: both OTP paths make one round trip.
            // Lock only the account before the mailbox. Recheck the owner below after waiting.
            let owner_hint: Option<Uuid> = sqlx::query_scalar(
                "SELECT a.id FROM account_emails e JOIN accounts a ON a.id = e.account_id
                  WHERE e.address = $1 FOR UPDATE OF a",
            )
            .bind(email.as_str())
            .fetch_optional(&mut *tx)
            .await?;
            lock_mailbox(&mut tx, email.as_str()).await?;
            let OpenSignIn::Open(sign_in) =
                lock_open_sign_in(&mut tx, handle, claims.provider, &subject_hash).await?
            else {
                tx.commit().await?;
                return Ok(ExternalSignInOutcome::Rejected(
                    ExternalSignInRejection::Closed,
                ));
            };

            // Re-read link and mailbox owner under locks.
            let raced_link: Option<Uuid> = sqlx::query_scalar(
                "SELECT account_id FROM account_external_identities
                  WHERE provider = $1 AND provider_subject = $2",
            )
            .bind(claims.provider.as_str())
            .bind(claims.subject.as_str())
            .fetch_optional(&mut *tx)
            .await?;
            if raced_link.is_some() {
                tx.rollback().await?;
                continue;
            }

            let actual_owner: Option<(Uuid, i64)> = sqlx::query_as(
                "SELECT account_id, generation FROM account_emails WHERE address = $1",
            )
            .bind(email.as_str())
            .fetch_optional(&mut *tx)
            .await?;

            // If email ownership changed or a new owner appeared, rollback before taking another
            // account lock so the global lock order is never violated.
            if let Some((actual_id, _)) = actual_owner
                && owner_hint != Some(actual_id)
            {
                tx.rollback().await?;
                continue;
            }

            // --- Rule 3: email already owned by a Vink account -> `google_link` OTP ---
            // Pre-OTP response, timing path, ceilings and error shape stay identical to Rule 5
            // even when the target account is disabled or already linked to another Google `sub`.
            if let Some((target_account_id, email_generation)) = actual_owner {
                let outcome = self
                    .issue_challenge(&mut tx, email, ChallengeScope::GoogleLink, true)
                    .await?;
                match outcome {
                    ChallengeOutcome::RateLimited(throttle) => {
                        mark_sign_in_cancelled(&mut tx, handle.id).await?;
                        tx.commit().await?;
                        return Ok(ExternalSignInOutcome::Rejected(
                            ExternalSignInRejection::RateLimited(throttle),
                        ));
                    }
                    ChallengeOutcome::Issued {
                        handle: challenge,
                        expires_at: challenge_expires_at,
                    } => {
                        sqlx::query(
                            "INSERT INTO external_link_proofs
                                 (challenge_id, sign_in_id, purpose, provider, provider_subject,
                                  target_account_id, email_generation)
                             VALUES ($1, $2, 'google_link', $3, $4, $5, $6)",
                        )
                        .bind(challenge.id)
                        .bind(handle.id)
                        .bind(claims.provider.as_str())
                        .bind(claims.subject.as_str())
                        .bind(target_account_id)
                        .bind(email_generation)
                        .execute(&mut *tx)
                        .await?;
                        if !sign_in_still_open_and_unexpired(&mut tx, handle.id).await? {
                            tx.rollback().await?;
                            return Ok(ExternalSignInOutcome::Rejected(
                                ExternalSignInRejection::Closed,
                            ));
                        }
                        tx.commit().await?;
                        self.wake.notify_one();
                        return Ok(ExternalSignInOutcome::ConfirmRequired {
                            challenge,
                            expires_at: challenge_expires_at.min(sign_in.expires_at),
                        });
                    }
                }
            }

            // --- Rule 4: free Gmail or matching Google Workspace `hd` -> atomic create + link ---
            if is_google_authoritative_email(email, claims.hosted_domain.as_deref()) {
                let account_id = Uuid::now_v7();
                sqlx::query("INSERT INTO accounts (id) VALUES ($1)")
                    .bind(account_id)
                    .execute(&mut *tx)
                    .await?;
                let email_insert = sqlx::query(
                    "INSERT INTO account_emails (account_id, address, verified_at)
                     VALUES ($1, $2, clock_timestamp())",
                )
                .bind(account_id)
                .bind(email.as_str())
                .execute(&mut *tx)
                .await;
                match email_insert {
                    Ok(_) => {}
                    Err(error) if is_unique_violation(&error) => {
                        // Confirmed rollback drops the candidate account row; retry once from Rule 1.
                        tx.rollback().await?;
                        continue;
                    }
                    Err(error) => return Err(error.into()),
                }
                let link_insert = sqlx::query(
                    "INSERT INTO account_external_identities (provider, provider_subject, account_id)
                     VALUES ($1, $2, $3)",
                )
                .bind(claims.provider.as_str())
                .bind(claims.subject.as_str())
                .bind(account_id)
                .execute(&mut *tx)
                .await;
                match link_insert {
                    Ok(_) => {}
                    Err(error) if is_unique_violation(&error) => {
                        // Confirmed rollback drops both candidate account and email; retry once from Rule 1.
                        tx.rollback().await?;
                        continue;
                    }
                    Err(error) => return Err(error.into()),
                }
                let grant = match decide_session_issuance(
                    account_id,
                    SessionPurpose::Product,
                    AuthenticationProof::NewlyCreatedAccount,
                ) {
                    SessionDecision::Issue(grant) => grant,
                    SessionDecision::Denied(_) => return Err(StoreError::Unavailable),
                };
                let session = self.issue_session(&mut tx, grant).await?;
                if !bind_issued_session(&mut tx, handle.id, session.session_id).await? {
                    tx.rollback().await?;
                    return Ok(ExternalSignInOutcome::Rejected(
                        ExternalSignInRejection::Closed,
                    ));
                }
                tx.commit().await?;
                return Ok(ExternalSignInOutcome::Authenticated(session));
            }

            // --- Rule 5: free third-party mailbox -> `google_sign_up` OTP ---
            let outcome = self
                .issue_challenge(&mut tx, email, ChallengeScope::GoogleSignUp, true)
                .await?;
            match outcome {
                ChallengeOutcome::RateLimited(throttle) => {
                    mark_sign_in_cancelled(&mut tx, handle.id).await?;
                    tx.commit().await?;
                    return Ok(ExternalSignInOutcome::Rejected(
                        ExternalSignInRejection::RateLimited(throttle),
                    ));
                }
                ChallengeOutcome::Issued {
                    handle: challenge,
                    expires_at: challenge_expires_at,
                } => {
                    sqlx::query(
                        "INSERT INTO external_link_proofs
                             (challenge_id, sign_in_id, purpose, provider, provider_subject,
                              target_account_id, email_generation)
                         VALUES ($1, $2, 'google_sign_up', $3, $4, NULL, NULL)",
                    )
                    .bind(challenge.id)
                    .bind(handle.id)
                    .bind(claims.provider.as_str())
                    .bind(claims.subject.as_str())
                    .execute(&mut *tx)
                    .await?;
                    if !sign_in_still_open_and_unexpired(&mut tx, handle.id).await? {
                        tx.rollback().await?;
                        return Ok(ExternalSignInOutcome::Rejected(
                            ExternalSignInRejection::Closed,
                        ));
                    }
                    tx.commit().await?;
                    self.wake.notify_one();
                    return Ok(ExternalSignInOutcome::ConfirmRequired {
                        challenge,
                        expires_at: challenge_expires_at.min(sign_in.expires_at),
                    });
                }
            }
        }

        // Contention persisted past the single bounded retry: close the sign-in cleanly.
        let _ = sqlx::query(
            "UPDATE external_sign_ins
                SET cancelled_at = COALESCE(cancelled_at, clock_timestamp())
              WHERE id = $1 AND provider = $2 AND browser_hash = $3
                AND consumed_at IS NOT NULL AND issued_session_id IS NULL",
        )
        .bind(handle.id)
        .bind(claims.provider.as_str())
        .bind(handle.browser_hash().as_slice())
        .execute(&self.pool)
        .await;
        Ok(ExternalSignInOutcome::Rejected(
            ExternalSignInRejection::Closed,
        ))
    }

    /// T3: verifies a 6-digit OTP for a `google_link` or `google_sign_up` proof bound to both the
    /// browser's sign-in handle and the separate challenge handle. Never accepts email, `sub`,
    /// purpose or account from the caller, never switches purpose or target account, and never
    /// issues a Staff session.
    pub async fn complete_external_link_challenge(
        &self,
        sign_in_handle: &ExternalSignInHandle,
        challenge_handle: &ChallengeHandle,
        code: &Code,
    ) -> Result<ExternalLinkOutcome, StoreError> {
        let closed = Ok(ExternalLinkOutcome::Rejected(
            ExternalLinkRejection::ChallengeClosed,
        ));
        let browser_hash = sign_in_handle.browser_hash();

        // Pre-read hints to acquire account locks in ascending UUID order before mailbox/sign-in.
        let hint = sqlx::query(
            "SELECT p.provider, p.provider_subject, p.target_account_id, c.address
               FROM external_link_proofs p
               JOIN email_challenges c ON c.id = p.challenge_id AND c.purpose = p.purpose
               JOIN external_sign_ins s ON s.id = p.sign_in_id
              WHERE p.challenge_id = $1
                AND p.sign_in_id = $2
                AND s.browser_hash = $3",
        )
        .bind(challenge_handle.id)
        .bind(sign_in_handle.id)
        .bind(browser_hash.as_slice())
        .fetch_optional(&self.pool)
        .await?;
        let Some(hint) = hint else {
            return closed;
        };
        let hint_provider: String = hint.try_get("provider")?;
        let hint_subject: String = hint.try_get("provider_subject")?;
        let hint_target: Option<Uuid> = hint.try_get("target_account_id")?;
        let hint_address: String = hint.try_get("address")?;

        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
            .await?;

        // Collect all potentially involved account IDs and lock in strict ascending UUID order.
        let mut accounts_to_lock: Vec<Uuid> = Vec::with_capacity(3);
        if let Some(id) = hint_target {
            accounts_to_lock.push(id);
        }
        if let Some(email_owner) = sqlx::query_scalar::<_, Uuid>(
            "SELECT account_id FROM account_emails WHERE address = $1",
        )
        .bind(&hint_address)
        .fetch_optional(&mut *tx)
        .await?
        {
            accounts_to_lock.push(email_owner);
        }
        if let Some(sub_owner) = sqlx::query_scalar::<_, Uuid>(
            "SELECT account_id FROM account_external_identities
              WHERE provider = $1 AND provider_subject = $2",
        )
        .bind(&hint_provider)
        .bind(&hint_subject)
        .fetch_optional(&mut *tx)
        .await?
        {
            accounts_to_lock.push(sub_owner);
        }
        accounts_to_lock.sort_unstable();
        accounts_to_lock.dedup();
        for account_id in accounts_to_lock {
            lock_account(&mut tx, account_id).await?;
        }

        lock_mailbox(&mut tx, &hint_address).await?;

        let sign_in_row = sqlx::query(
            "SELECT created_at, expires_at,
                    consumed_at IS NOT NULL AS consumed,
                    cancelled_at IS NOT NULL AS cancelled,
                    issued_session_id IS NOT NULL AS issued
               FROM external_sign_ins
              WHERE id = $1 AND browser_hash = $2
                FOR UPDATE",
        )
        .bind(sign_in_handle.id)
        .bind(browser_hash.as_slice())
        .fetch_optional(&mut *tx)
        .await?;
        let Some(sign_in_row) = sign_in_row else {
            return closed;
        };
        let sign_in_created_at: OffsetDateTime = sign_in_row.try_get("created_at")?;
        if !sign_in_row.try_get::<bool, _>("consumed")?
            || sign_in_row.try_get::<bool, _>("cancelled")?
            || sign_in_row.try_get::<bool, _>("issued")?
        {
            return closed;
        }

        let row = sqlx::query(
            "SELECT p.purpose, p.provider, p.provider_subject, p.target_account_id,
                    p.email_generation, c.address, c.code_hash, c.failed_attempts,
                    c.consumed_at IS NOT NULL AS consumed,
                    (c.expires_at <= clock_timestamp() OR s.expires_at <= clock_timestamp()) AS expired
               FROM external_link_proofs p
               JOIN email_challenges c ON c.id = p.challenge_id AND c.purpose = p.purpose
               JOIN external_sign_ins s ON s.id = p.sign_in_id
              WHERE p.challenge_id = $1
                AND p.sign_in_id = $2
                AND s.browser_hash = $3
                FOR UPDATE OF p, c",
        )
        .bind(challenge_handle.id)
        .bind(sign_in_handle.id)
        .bind(browser_hash.as_slice())
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return closed;
        };

        let purpose: String = row.try_get("purpose")?;
        let provider_raw: String = row.try_get("provider")?;
        let provider_subject_raw: String = row.try_get("provider_subject")?;
        let target_account_id: Option<Uuid> = row.try_get("target_account_id")?;
        let expected_generation: Option<i64> = row.try_get("email_generation")?;
        let address: String = row.try_get("address")?;

        // Check code attempt (max 5 failures, 10m expiry or sign-in expiry, never extends).
        if let Some(rejection) = self.attempt(&mut tx, challenge_handle, code, &row).await? {
            if rejection != ChallengeRejection::InvalidCode {
                // Exhausted 5th attempt, expired, or already closed: clean up proof & sign-in.
                cleanup_proof_and_cancel_sign_in(&mut tx, challenge_handle.id, sign_in_handle.id)
                    .await?;
            }
            tx.commit().await?;
            return Ok(ExternalLinkOutcome::Rejected(match rejection {
                ChallengeRejection::InvalidCode => ExternalLinkRejection::InvalidCode,
                _ => ExternalLinkRejection::ChallengeClosed,
            }));
        }

        // The 6-digit code matched and `email_challenges.consumed_at` is now set in `tx`.
        // From here on, any rejection rolls back state mutations via savepoint, closes the proof
        // and commits the consumed challenge so the code cannot be replayed.
        let (Some(provider), Some(provider_subject)) = (
            ExternalProvider::parse(&provider_raw),
            ProviderSubject::parse(&provider_subject_raw),
        ) else {
            cleanup_proof_and_cancel_sign_in(&mut tx, challenge_handle.id, sign_in_handle.id)
                .await?;
            tx.commit().await?;
            return closed;
        };
        let subject_hash = provider.subject_hash(&provider_subject);

        if is_unlinked_since(&mut tx, provider, &subject_hash, sign_in_created_at).await? {
            cleanup_proof_and_cancel_sign_in(&mut tx, challenge_handle.id, sign_in_handle.id)
                .await?;
            tx.commit().await?;
            return closed;
        }

        sqlx::query("SAVEPOINT external_link_apply")
            .execute(&mut *tx)
            .await?;

        // Check direction 1: is `(provider, provider_subject)` already linked anywhere?
        let existing_sub_owner: Option<Uuid> = sqlx::query_scalar(
            "SELECT account_id FROM account_external_identities
              WHERE provider = $1 AND provider_subject = $2",
        )
        .bind(provider.as_str())
        .bind(provider_subject.as_str())
        .fetch_optional(&mut *tx)
        .await?;
        if existing_sub_owner.is_some() {
            return finish_rejected_after_code(
                tx,
                challenge_handle.id,
                sign_in_handle.id,
                ExternalLinkRejection::AlreadyLinked,
            )
            .await;
        }

        let (session_account_id, proof) = match purpose.as_str() {
            "google_link" => {
                let (Some(target_id), Some(expected_gen)) =
                    (target_account_id, expected_generation)
                else {
                    return finish_rejected_after_code(
                        tx,
                        challenge_handle.id,
                        sign_in_handle.id,
                        ExternalLinkRejection::ChallengeClosed,
                    )
                    .await;
                };
                let target_row = sqlx::query(
                    "SELECT a.disabled_at IS NOT NULL AS disabled, a.retired,
                            e.address, e.generation
                       FROM accounts a
                       LEFT JOIN account_emails e ON e.account_id = a.id
                      WHERE a.id = $1",
                )
                .bind(target_id)
                .fetch_optional(&mut *tx)
                .await?;
                let Some(target_row) = target_row else {
                    return finish_rejected_after_code(
                        tx,
                        challenge_handle.id,
                        sign_in_handle.id,
                        ExternalLinkRejection::ChallengeClosed,
                    )
                    .await;
                };
                let retired: bool = target_row.try_get("retired")?;
                let disabled: bool = target_row.try_get("disabled")?;
                let current_address: Option<String> = target_row.try_get("address")?;
                let current_gen: Option<i64> = target_row.try_get("generation")?;
                if retired
                    || current_address.as_deref() != Some(address.as_str())
                    || current_gen != Some(expected_gen)
                {
                    return finish_rejected_after_code(
                        tx,
                        challenge_handle.id,
                        sign_in_handle.id,
                        ExternalLinkRejection::ChallengeClosed,
                    )
                    .await;
                }
                if disabled {
                    return finish_rejected_after_code(
                        tx,
                        challenge_handle.id,
                        sign_in_handle.id,
                        ExternalLinkRejection::AccountDisabled,
                    )
                    .await;
                }
                // Check direction 2: does `target_id` already have a Google link?
                let target_has_provider: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                         SELECT 1 FROM account_external_identities
                          WHERE account_id = $1 AND provider = $2
                     )",
                )
                .bind(target_id)
                .bind(provider.as_str())
                .fetch_one(&mut *tx)
                .await?;
                if target_has_provider {
                    return finish_rejected_after_code(
                        tx,
                        challenge_handle.id,
                        sign_in_handle.id,
                        ExternalLinkRejection::AlreadyLinked,
                    )
                    .await;
                }
                if let Some(pending) = self
                    .pending(
                        &mut tx,
                        target_id,
                        "google_link",
                        None,
                        Some((sign_in_handle.id, provider_subject.as_str())),
                    )
                    .await?
                {
                    let spent=sqlx::query(
                        "DELETE FROM external_link_proofs p USING email_challenges c WHERE p.challenge_id=$1
                         AND p.challenge_id=c.id AND c.expires_at>clock_timestamp()",
                    ).bind(challenge_handle.id).execute(&mut *tx).await?;
                    if spent.rows_affected() != 1
                        || !sign_in_still_open_and_unexpired(&mut tx, sign_in_handle.id).await?
                    {
                        return closed;
                    }
                    tx.commit().await?;
                    return Ok(ExternalLinkOutcome::FactorRequired(pending));
                }
                let insert_link = sqlx::query(
                    "INSERT INTO account_external_identities (provider, provider_subject, account_id)
                     VALUES ($1, $2, $3)",
                )
                .bind(provider.as_str())
                .bind(provider_subject.as_str())
                .bind(target_id)
                .execute(&mut *tx)
                .await;
                match insert_link {
                    Ok(_) => (
                        target_id,
                        AuthenticationProof::ExternalIdentityLinkedWithEmailCode,
                    ),
                    Err(error) if is_unique_violation(&error) => {
                        return finish_rejected_after_code(
                            tx,
                            challenge_handle.id,
                            sign_in_handle.id,
                            ExternalLinkRejection::AlreadyLinked,
                        )
                        .await;
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            "google_sign_up" => {
                // Address must still be free; never switch to `google_link` or attach to another
                // account that registered this address in the meantime.
                let existing_owner: Option<Uuid> =
                    sqlx::query_scalar("SELECT account_id FROM account_emails WHERE address = $1")
                        .bind(&address)
                        .fetch_optional(&mut *tx)
                        .await?;
                if existing_owner.is_some() {
                    return finish_rejected_after_code(
                        tx,
                        challenge_handle.id,
                        sign_in_handle.id,
                        ExternalLinkRejection::ChallengeClosed,
                    )
                    .await;
                }
                let account_id = Uuid::now_v7();
                sqlx::query("INSERT INTO accounts (id) VALUES ($1)")
                    .bind(account_id)
                    .execute(&mut *tx)
                    .await?;
                let email_insert = sqlx::query(
                    "INSERT INTO account_emails (account_id, address, verified_at)
                     VALUES ($1, $2, clock_timestamp())",
                )
                .bind(account_id)
                .bind(&address)
                .execute(&mut *tx)
                .await;
                match email_insert {
                    Ok(_) => {}
                    Err(error) if is_unique_violation(&error) => {
                        return finish_rejected_after_code(
                            tx,
                            challenge_handle.id,
                            sign_in_handle.id,
                            ExternalLinkRejection::ChallengeClosed,
                        )
                        .await;
                    }
                    Err(error) => return Err(error.into()),
                }
                let link_insert = sqlx::query(
                    "INSERT INTO account_external_identities (provider, provider_subject, account_id)
                     VALUES ($1, $2, $3)",
                )
                .bind(provider.as_str())
                .bind(provider_subject.as_str())
                .bind(account_id)
                .execute(&mut *tx)
                .await;
                match link_insert {
                    Ok(_) => (account_id, AuthenticationProof::NewlyCreatedAccount),
                    Err(error) if is_unique_violation(&error) => {
                        return finish_rejected_after_code(
                            tx,
                            challenge_handle.id,
                            sign_in_handle.id,
                            ExternalLinkRejection::AlreadyLinked,
                        )
                        .await;
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            _ => {
                return finish_rejected_after_code(
                    tx,
                    challenge_handle.id,
                    sign_in_handle.id,
                    ExternalLinkRejection::ChallengeClosed,
                )
                .await;
            }
        };

        // Proof is spent on completion.
        sqlx::query("DELETE FROM external_link_proofs WHERE challenge_id = $1")
            .bind(challenge_handle.id)
            .execute(&mut *tx)
            .await?;

        let grant =
            match decide_session_issuance(session_account_id, SessionPurpose::Product, proof) {
                SessionDecision::Issue(grant) => grant,
                SessionDecision::Denied(_) => return Err(StoreError::Unavailable),
            };
        let session = self.issue_session(&mut tx, grant).await?;

        // Conditional bind on the sign-in row + final wall-clock expiry check after lock waits.
        let bound = sqlx::query(
            "UPDATE external_sign_ins s
                SET issued_session_id = $2
               FROM email_challenges c
              WHERE s.id = $1
                AND c.id = $3
                AND s.consumed_at IS NOT NULL
                AND s.cancelled_at IS NULL
                AND s.issued_session_id IS NULL
                AND s.expires_at > clock_timestamp()
                AND c.expires_at > clock_timestamp()",
        )
        .bind(sign_in_handle.id)
        .bind(session.session_id)
        .bind(challenge_handle.id)
        .execute(&mut *tx)
        .await?;
        if bound.rows_affected() != 1 {
            return finish_rejected_after_code(
                tx,
                challenge_handle.id,
                sign_in_handle.id,
                ExternalLinkRejection::ChallengeClosed,
            )
            .await;
        }

        tx.commit().await?;
        Ok(ExternalLinkOutcome::Authenticated(session))
    }

    /// Cancels a browser-bound external sign-in. Locks the sign-in row by `id` and `browser_hash`,
    /// clears `nonce` and `pkce_verifier`, closes any open proof and pending mail, and revokes the
    /// Product session issued for this sign-in if T2/T3 already committed. Does not undo an
    /// already-committed account or link. Safe and idempotent to repeat.
    pub async fn cancel_external_sign_in(
        &self,
        handle: &ExternalSignInHandle,
    ) -> Result<ExternalSignInCancel, StoreError> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            "SELECT issued_session_id
               FROM external_sign_ins
              WHERE id = $1 AND browser_hash = $2
                FOR UPDATE",
        )
        .bind(handle.id)
        .bind(handle.browser_hash().as_slice())
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return Ok(ExternalSignInCancel::NotFound);
        };
        let issued_session_id: Option<Uuid> = row.try_get("issued_session_id")?;

        sqlx::query(
            "UPDATE external_sign_ins
                SET cancelled_at = COALESCE(cancelled_at, clock_timestamp()),
                    consumed_at = COALESCE(consumed_at, clock_timestamp()),
                    nonce = NULL,
                    pkce_verifier = NULL
              WHERE id = $1",
        )
        .bind(handle.id)
        .execute(&mut *tx)
        .await?;

        // Close any proof attached to this sign-in (order: external_sign_ins -> proofs -> mail).
        let proof_challenge: Option<Uuid> = sqlx::query_scalar(
            "SELECT challenge_id FROM external_link_proofs WHERE sign_in_id = $1 FOR UPDATE",
        )
        .bind(handle.id)
        .fetch_optional(&mut *tx)
        .await?;
        let proof_closed = if let Some(challenge_id) = proof_challenge {
            close_single_proof(&mut tx, challenge_id).await?;
            true
        } else {
            false
        };

        // Revoke only a Product session issued by this sign-in (never Staff).
        let session_revoked = if let Some(session_id) = issued_session_id {
            sqlx::query(
                "UPDATE sessions
                    SET revoked_at = clock_timestamp(), revoked_reason = 'logout'
                  WHERE id = $1 AND purpose = 'product' AND revoked_at IS NULL",
            )
            .bind(session_id)
            .execute(&mut *tx)
            .await?
            .rows_affected()
                == 1
        } else {
            false
        };

        tx.commit().await?;
        Ok(ExternalSignInCancel::Cancelled {
            session_revoked,
            proof_closed,
        })
    }
}

/// Operator-only command (`vink-identity account unlink google <subject-uuid> <provider-subject>`).
/// Requires an exact `(account_id, provider, provider_subject)` match. Atomically removes the
/// link, records a hash-only audit/revocation fence (invalidating even in-flight callbacks still
/// exchanging a code with Google), closes pending proofs and mail, and revokes open Product
/// sessions of the account without touching Staff sessions.
pub async fn unlink_external_identity(
    pool: &PgPool,
    account: Uuid,
    provider: ExternalProvider,
    subject: &ProviderSubject,
) -> Result<ExternalIdentityUnlink, StoreError> {
    let mut tx = pool.begin().await?;
    let account_exists: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM accounts WHERE id = $1 FOR UPDATE")
            .bind(account)
            .fetch_optional(&mut *tx)
            .await?;
    if account_exists.is_none() {
        return Ok(ExternalIdentityUnlink::NotLinked);
    }

    let deleted = sqlx::query(
        "DELETE FROM account_external_identities
          WHERE account_id = $1 AND provider = $2 AND provider_subject = $3",
    )
    .bind(account)
    .bind(provider.as_str())
    .bind(subject.as_str())
    .execute(&mut *tx)
    .await?;
    if deleted.rows_affected() != 1 {
        tx.rollback().await?;
        return Ok(ExternalIdentityUnlink::NotLinked);
    }

    let audit_id = Uuid::now_v7();
    let subject_hash = provider.subject_hash(subject);
    sqlx::query(
        "INSERT INTO external_identity_unlinks
             (id, provider, provider_subject_hash, account_id, unlinked_at)
         VALUES ($1, $2, $3, $4, clock_timestamp())",
    )
    .bind(audit_id)
    .bind(provider.as_str())
    .bind(subject_hash.as_slice())
    .bind(account)
    .execute(&mut *tx)
    .await?;

    // Close proofs targeting this account or matching `(provider, subject)` before revoking sessions.
    let proofs_closed = close_proofs_for_unlink(&mut tx, account, provider, subject).await?;

    // Revoke open Product sessions only; Staff sessions stay untouched.
    let sessions_revoked = sqlx::query(
        "UPDATE sessions
            SET revoked_at = clock_timestamp(), revoked_reason = 'logout'
          WHERE account_id = $1 AND purpose = 'product' AND revoked_at IS NULL",
    )
    .bind(account)
    .execute(&mut *tx)
    .await?
    .rows_affected();

    tx.commit().await?;
    tracing::info!(
        %audit_id,
        account = %account,
        provider = provider.as_str(),
        sessions_revoked,
        proofs_closed,
        "external identity unlinked"
    );
    Ok(ExternalIdentityUnlink::Unlinked {
        audit_id,
        sessions_revoked,
        proofs_closed,
    })
}

/// Closes all pending `external_link_proofs` targeting `account_id` (used by `disable_account`,
/// `enable_account`, `complete_email_change` and `retire`). Caller must already hold the lock on
/// `accounts(account_id)`. No-op on schemas predating `20261222000000_google_sign_in`.
pub(super) async fn close_proofs_for_account(
    tx: &mut Transaction<'_, Postgres>,
    account_id: Uuid,
) -> Result<u64, StoreError> {
    if !has_external_tables(tx).await? {
        return Ok(0);
    }
    let pairs: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT sign_in_id, challenge_id
           FROM external_link_proofs
          WHERE target_account_id = $1
          ORDER BY sign_in_id, challenge_id",
    )
    .bind(account_id)
    .fetch_all(&mut **tx)
    .await?;
    close_proof_pairs(tx, &pairs).await
}

/// Closes pending `google_sign_up` proofs for `address` when another flow claims that mailbox
/// (`complete_email_change`, `complete_registration_with_token`, `register_password`, `retire`).
/// Call it before writing the address: T3 holds the sign-in row while it waits for that write.
pub(super) async fn close_signup_proofs_for_address(
    tx: &mut Transaction<'_, Postgres>,
    address: &str,
) -> Result<u64, StoreError> {
    if !has_external_tables(tx).await? {
        return Ok(0);
    }
    let pairs: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT p.sign_in_id, p.challenge_id
           FROM external_link_proofs p
           JOIN email_challenges c ON c.id = p.challenge_id AND c.purpose = p.purpose
          WHERE p.purpose = 'google_sign_up' AND c.address = $1
          ORDER BY p.sign_in_id, p.challenge_id",
    )
    .bind(address)
    .fetch_all(&mut **tx)
    .await?;
    close_proof_pairs(tx, &pairs).await
}

/// Records hash-only unlink fences for all external links of an account being retired, closes any
/// proofs targeting the account or its mailbox before `retire()` deletes `account_emails`, and
/// closes the sign-ins that issued its sessions before `retire()` deletes those (the foreign key
/// writes the sign-in rows after the sessions, the reverse of cancel).
pub(super) async fn retire_external_links(
    tx: &mut Transaction<'_, Postgres>,
    account_id: Uuid,
) -> Result<(), StoreError> {
    if !has_external_tables(tx).await? {
        return Ok(());
    }
    let links: Vec<(String, String)> = sqlx::query_as(
        "SELECT provider, provider_subject
           FROM account_external_identities
          WHERE account_id = $1",
    )
    .bind(account_id)
    .fetch_all(&mut **tx)
    .await?;
    for (provider_raw, subject_raw) in links {
        if let (Some(provider), Some(subject)) = (
            ExternalProvider::parse(&provider_raw),
            ProviderSubject::parse(&subject_raw),
        ) {
            let subject_hash = provider.subject_hash(&subject);
            sqlx::query(
                "INSERT INTO external_identity_unlinks
                     (id, provider, provider_subject_hash, account_id, unlinked_at)
                 VALUES ($1, $2, $3, $4, clock_timestamp())",
            )
            .bind(Uuid::now_v7())
            .bind(provider.as_str())
            .bind(subject_hash.as_slice())
            .bind(account_id)
            .execute(&mut **tx)
            .await?;
        }
    }
    close_proofs_for_account(tx, account_id).await?;
    let address: Option<String> =
        sqlx::query_scalar("SELECT address FROM account_emails WHERE account_id = $1")
            .bind(account_id)
            .fetch_optional(&mut **tx)
            .await?;
    if let Some(address) = address {
        close_signup_proofs_for_address(tx, &address).await?;
    }
    sqlx::query(
        "WITH issued AS MATERIALIZED (
             SELECT i.id
               FROM external_sign_ins i
              WHERE i.issued_session_id IN (SELECT id FROM sessions WHERE account_id = $1)
              ORDER BY i.id
                FOR UPDATE OF i
         )
         UPDATE external_sign_ins s
            SET cancelled_at = COALESCE(s.cancelled_at, clock_timestamp())
           FROM issued
          WHERE s.id = issued.id",
    )
    .bind(account_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Retention maintenance for external sign-ins and proofs (`accounts::prune`):
/// 1. Immediately clears `nonce` and `pkce_verifier` on expired unconsumed sign-ins.
/// 2. Immediately closes proofs whose sign-in or challenge expired/cancelled, cancelling pending
///    mail while keeping `email_challenges` rows for anti-abuse rate-limit retention. Sign-ins
///    are locked first; one in use by a callback, code or cancel is skipped until the next run.
/// 3. Deletes `external_sign_ins` rows older than `retention` (default 1 day).
/// 4. Forgets the subject digests of deleted accounts after the same period, once no callback
///    started before the deletion can remain. Operator unlinks of living accounts stay as audit.
pub(super) async fn prune_external(
    pool: &PgPool,
    sign_in_retention: time::Duration,
) -> Result<(u64, u64), StoreError> {
    let exists: bool = sqlx::query_scalar("SELECT to_regclass('external_sign_ins') IS NOT NULL")
        .fetch_one(pool)
        .await?;
    if !exists {
        return Ok((0, 0));
    }

    sqlx::query(
        "UPDATE external_sign_ins
            SET consumed_at = clock_timestamp(),
                cancelled_at = COALESCE(cancelled_at, clock_timestamp()),
                nonce = NULL,
                pkce_verifier = NULL
          WHERE consumed_at IS NULL AND expires_at <= clock_timestamp()",
    )
    .execute(pool)
    .await?;

    let proofs_closed = sqlx::query(
        "WITH expired_proofs AS MATERIALIZED (
             SELECT p.challenge_id, p.sign_in_id
               FROM external_link_proofs p
               JOIN external_sign_ins s ON s.id = p.sign_in_id
               JOIN email_challenges c ON c.id = p.challenge_id AND c.purpose = p.purpose
              WHERE s.expires_at <= clock_timestamp()
                 OR s.cancelled_at IS NOT NULL
                 OR c.expires_at <= clock_timestamp()
                 OR c.consumed_at IS NOT NULL
              ORDER BY s.id
                FOR UPDATE OF s SKIP LOCKED
         ),
         closed_challenges AS (
             UPDATE email_challenges c
                SET consumed_at = COALESCE(c.consumed_at, clock_timestamp())
               FROM expired_proofs ep
              WHERE c.id = ep.challenge_id
         ),
         cancelled_mail AS (
             UPDATE mail_deliveries d
                SET state = 'cancelled',
                    code = NULL,
                    payload_fingerprint = NULL,
                    lease_token = NULL,
                    finished_at = clock_timestamp(),
                    last_error = COALESCE(d.last_error, 'expired')
               FROM expired_proofs ep
              WHERE d.challenge_id = ep.challenge_id
                AND d.state = 'pending'
         ),
         cancelled_sign_ins AS (
             UPDATE external_sign_ins s
                SET cancelled_at = COALESCE(s.cancelled_at, clock_timestamp())
               FROM expired_proofs ep
              WHERE s.id = ep.sign_in_id
                AND s.consumed_at IS NOT NULL
                AND s.issued_session_id IS NULL
         )
         DELETE FROM external_link_proofs p
          USING expired_proofs ep
          WHERE p.challenge_id = ep.challenge_id",
    )
    .execute(pool)
    .await?
    .rows_affected();

    let sign_ins_deleted = sqlx::query(
        "DELETE FROM external_sign_ins WHERE expires_at < now() - make_interval(secs => $1)",
    )
    .bind(sign_in_retention.as_seconds_f64())
    .execute(pool)
    .await?
    .rows_affected();

    sqlx::query(
        "DELETE FROM external_identity_unlinks u
          USING accounts a
          WHERE a.id = u.account_id AND a.retired
            AND u.unlinked_at < now() - make_interval(secs => $1)",
    )
    .bind(sign_in_retention.as_seconds_f64())
    .execute(pool)
    .await?;

    Ok((sign_ins_deleted, proofs_closed))
}

async fn has_external_tables(tx: &mut Transaction<'_, Postgres>) -> Result<bool, StoreError> {
    Ok(
        sqlx::query_scalar("SELECT to_regclass('external_link_proofs') IS NOT NULL")
            .fetch_one(&mut **tx)
            .await?,
    )
}

async fn lock_account(tx: &mut Transaction<'_, Postgres>, account: Uuid) -> Result<(), StoreError> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn lock_mailbox(tx: &mut Transaction<'_, Postgres>, address: &str) -> Result<(), StoreError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(address)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn lock_open_sign_in(
    tx: &mut Transaction<'_, Postgres>,
    handle: &ExternalSignInHandle,
    provider: ExternalProvider,
    subject_hash: &[u8; 32],
) -> Result<OpenSignIn, StoreError> {
    let row = sqlx::query(
        "SELECT created_at, expires_at,
                consumed_at IS NOT NULL AS consumed,
                cancelled_at IS NOT NULL AS cancelled,
                issued_session_id IS NOT NULL AS issued,
                expires_at <= clock_timestamp() AS expired,
                EXISTS (SELECT 1 FROM external_link_proofs p WHERE p.sign_in_id = external_sign_ins.id)
                    AS has_proof
           FROM external_sign_ins
          WHERE id = $1 AND provider = $2 AND browser_hash = $3
            FOR UPDATE",
    )
    .bind(handle.id)
    .bind(provider.as_str())
    .bind(handle.browser_hash().as_slice())
    .fetch_optional(&mut **tx)
    .await?;
    let Some(row) = row else {
        return Ok(OpenSignIn::Closed);
    };
    if !row.try_get::<bool, _>("consumed")?
        || row.try_get::<bool, _>("cancelled")?
        || row.try_get::<bool, _>("issued")?
        || row.try_get::<bool, _>("expired")?
        || row.try_get::<bool, _>("has_proof")?
    {
        return Ok(OpenSignIn::Closed);
    }
    let created_at: OffsetDateTime = row.try_get("created_at")?;
    let expires_at: OffsetDateTime = row.try_get("expires_at")?;
    if is_unlinked_since(tx, provider, subject_hash, created_at).await? {
        mark_sign_in_cancelled(tx, handle.id).await?;
        return Ok(OpenSignIn::Closed);
    }
    Ok(OpenSignIn::Open(LockedSignIn { expires_at }))
}

pub(super) async fn is_unlinked_since(
    tx: &mut Transaction<'_, Postgres>,
    provider: ExternalProvider,
    subject_hash: &[u8; 32],
    sign_in_created_at: OffsetDateTime,
) -> Result<bool, StoreError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM external_identity_unlinks
              WHERE provider = $1
                AND provider_subject_hash = $2
                AND unlinked_at >= $3
         )",
    )
    .bind(provider.as_str())
    .bind(subject_hash.as_slice())
    .bind(sign_in_created_at)
    .fetch_one(&mut **tx)
    .await?)
}

async fn mark_sign_in_cancelled(
    tx: &mut Transaction<'_, Postgres>,
    sign_in_id: Uuid,
) -> Result<(), StoreError> {
    sqlx::query(
        "UPDATE external_sign_ins
            SET cancelled_at = COALESCE(cancelled_at, clock_timestamp()),
                consumed_at = COALESCE(consumed_at, clock_timestamp()),
                nonce = NULL,
                pkce_verifier = NULL
          WHERE id = $1",
    )
    .bind(sign_in_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(super) async fn bind_issued_session(
    tx: &mut Transaction<'_, Postgres>,
    sign_in_id: Uuid,
    session_id: Uuid,
) -> Result<bool, StoreError> {
    let updated = sqlx::query(
        "UPDATE external_sign_ins
            SET issued_session_id = $2
          WHERE id = $1
            AND consumed_at IS NOT NULL
            AND cancelled_at IS NULL
            AND issued_session_id IS NULL
            AND expires_at > clock_timestamp()",
    )
    .bind(sign_in_id)
    .bind(session_id)
    .execute(&mut **tx)
    .await?;
    Ok(updated.rows_affected() == 1)
}

async fn sign_in_still_open_and_unexpired(
    tx: &mut Transaction<'_, Postgres>,
    sign_in_id: Uuid,
) -> Result<bool, StoreError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM external_sign_ins
              WHERE id = $1
                AND consumed_at IS NOT NULL
                AND cancelled_at IS NULL
                AND issued_session_id IS NULL
                AND expires_at > clock_timestamp()
         )",
    )
    .bind(sign_in_id)
    .fetch_one(&mut **tx)
    .await?)
}

async fn close_single_proof(
    tx: &mut Transaction<'_, Postgres>,
    challenge_id: Uuid,
) -> Result<(), StoreError> {
    sqlx::query(
        "UPDATE email_challenges
            SET consumed_at = COALESCE(consumed_at, clock_timestamp())
          WHERE id = $1",
    )
    .bind(challenge_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE mail_deliveries
            SET state = 'cancelled',
                code = NULL,
                payload_fingerprint = NULL,
                lease_token = NULL,
                finished_at = clock_timestamp()
          WHERE challenge_id = $1 AND state = 'pending'",
    )
    .bind(challenge_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM external_link_proofs WHERE challenge_id = $1")
        .bind(challenge_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn cleanup_proof_and_cancel_sign_in(
    tx: &mut Transaction<'_, Postgres>,
    challenge_id: Uuid,
    sign_in_id: Uuid,
) -> Result<(), StoreError> {
    mark_sign_in_cancelled(tx, sign_in_id).await?;
    close_single_proof(tx, challenge_id).await?;
    Ok(())
}

async fn finish_rejected_after_code(
    mut tx: Transaction<'_, Postgres>,
    challenge_id: Uuid,
    sign_in_id: Uuid,
    rejection: ExternalLinkRejection,
) -> Result<ExternalLinkOutcome, StoreError> {
    sqlx::query("ROLLBACK TO SAVEPOINT external_link_apply")
        .execute(&mut *tx)
        .await?;
    cleanup_proof_and_cancel_sign_in(&mut tx, challenge_id, sign_in_id).await?;
    tx.commit().await?;
    Ok(ExternalLinkOutcome::Rejected(rejection))
}

async fn close_proofs_for_unlink(
    tx: &mut Transaction<'_, Postgres>,
    account: Uuid,
    provider: ExternalProvider,
    subject: &ProviderSubject,
) -> Result<u64, StoreError> {
    let pairs: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT sign_in_id, challenge_id
           FROM external_link_proofs
          WHERE target_account_id = $1
             OR (provider = $2 AND provider_subject = $3)
          ORDER BY sign_in_id, challenge_id",
    )
    .bind(account)
    .bind(provider.as_str())
    .bind(subject.as_str())
    .fetch_all(&mut **tx)
    .await?;
    close_proof_pairs(tx, &pairs).await
}

async fn close_proof_pairs(
    tx: &mut Transaction<'_, Postgres>,
    pairs: &[(Uuid, Uuid)],
) -> Result<u64, StoreError> {
    let mut closed = 0;
    for &(sign_in_id, challenge_id) in pairs {
        // Lock in strict global order: `external_sign_ins` -> `external_link_proofs` -> `email_challenges`.
        sqlx::query("SELECT 1 FROM external_sign_ins WHERE id = $1 FOR UPDATE")
            .bind(sign_in_id)
            .execute(&mut **tx)
            .await?;
        let exists: Option<Uuid> = sqlx::query_scalar(
            "SELECT challenge_id FROM external_link_proofs WHERE challenge_id = $1 FOR UPDATE",
        )
        .bind(challenge_id)
        .fetch_optional(&mut **tx)
        .await?;
        if exists.is_some() {
            mark_sign_in_cancelled(tx, sign_in_id).await?;
            close_single_proof(tx, challenge_id).await?;
            closed += 1;
        }
    }
    Ok(closed)
}
