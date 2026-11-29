use super::*;

/// Versions observed while holding the account lock, also used by login and email change.
#[derive(Clone, Copy)]
pub(super) struct RecoveryBinding {
    pub account: Uuid,
    pub password_version: i32,
    pub email_generation: i64,
}

impl AccountStore {
    /// Records an anonymous request. Only a live subject with a password receives mail.
    /// Issuance alone grants no credential or session authority.
    pub async fn start_password_recovery(
        &self,
        address: &EmailAddress,
        previous: Option<&ChallengeHandle>,
    ) -> Result<ChallengeOutcome, StoreError> {
        let mut tx = self.pool.begin().await?;
        let owner = deletion::lock_email_owner(&mut tx, address.as_str()).await?;
        let binding = sqlx::query_as::<_, (Uuid, i32, i64)>(
            "SELECT a.id, p.version, e.generation FROM accounts a
             JOIN account_passwords p ON p.account_id = a.id
             JOIN account_emails e ON e.account_id = a.id
             WHERE a.id = $1 AND e.address = $2 AND a.disabled_at IS NULL AND NOT a.retired",
        )
        .bind(owner)
        .bind(address.as_str())
        .fetch_optional(&mut *tx)
        .await?
        .map(
            |(account, password_version, email_generation)| RecoveryBinding {
                account,
                password_version,
                email_generation,
            },
        );
        let outcome = self
            .issue_challenge(
                &mut tx,
                address,
                ChallengeScope::ResetPassword(binding),
                binding.is_some(),
            )
            .await?;
        if let (ChallengeOutcome::Issued { .. }, Some(previous)) = (&outcome, previous) {
            // A browser can only supersede its own proof for this address. A throttled
            // resend preserves the old request and its queued mail.
            let closed = sqlx::query(
                "UPDATE email_challenges SET consumed_at = clock_timestamp()
                 WHERE id = $1 AND purpose = 'reset_password' AND address = $2
                   AND reset_handle_hash = $3 AND consumed_at IS NULL",
            )
            .bind(previous.id)
            .bind(address.as_str())
            .bind(previous.recovery_hash().as_slice())
            .execute(&mut *tx)
            .await?;
            if closed.rows_affected() == 1 {
                sqlx::query(
                    "UPDATE mail_deliveries SET state = 'cancelled', code = NULL,
                             finished_at = clock_timestamp(), lease_token = NULL
                             WHERE challenge_id = $1 AND state = 'pending'",
                )
                .bind(previous.id)
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await?;
        self.issued(&outcome);
        Ok(outcome)
    }
}

impl AccountStore {
    /// Qualifies the proposed O-11 revoke-all contract at the store boundary.
    /// No production route selects this operation while the release gate is pending.
    pub async fn complete_password_recovery(
        &self,
        handle: &ChallengeHandle,
        code: &Code,
        password: Password,
        operation: Uuid,
    ) -> Result<Result<(), ChallengeRejection>, StoreError> {
        let closed = Ok(Err(ChallengeRejection::ChallengeClosed));
        let handle_hash = handle.recovery_hash();
        let address: Option<String> = sqlx::query_scalar(
            "SELECT address FROM email_challenges WHERE id = $1 AND purpose = 'reset_password'
             AND reset_handle_hash = $2",
        )
        .bind(handle.id)
        .bind(handle_hash.as_slice())
        .fetch_optional(&self.pool)
        .await?;
        let Some(address) = address else {
            return closed;
        };
        let password_hash = crate::password::hash_credential(password)
            .await
            .map_err(|_| StoreError::Unavailable)?;
        let mut tx = self.pool.begin().await?;
        let owner = deletion::lock_email_owner(&mut tx, &address).await?;
        // Serialize with anonymous sign-in issuance, including when no subject is eligible.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(&address)
            .execute(&mut *tx)
            .await?;
        let row = sqlx::query(
            "WITH proof AS MATERIALIZED (
                SELECT * FROM email_challenges WHERE id=$1 AND purpose='reset_password'
                  AND reset_handle_hash=$2 FOR UPDATE
             ) SELECT account_id, reset_password_version, reset_email_generation, code_hash,
                      failed_attempts, consumed_at IS NOT NULL AS consumed,
                      expires_at <= clock_timestamp() AS expired FROM proof",
        )
        .bind(handle.id)
        .bind(handle_hash.as_slice())
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return closed;
        };
        if let Some(rejection) = self.attempt(&mut tx, handle, code, &row).await? {
            tx.commit().await?;
            return Ok(Err(rejection));
        }
        let bound: Option<Uuid> = row.try_get("account_id")?;
        let Some(account) = bound.filter(|id| Some(*id) == owner) else {
            return closed;
        };
        let changed = sqlx::query(
            "UPDATE account_passwords p SET password_hash=$2, version=p.version+1, updated_at=clock_timestamp()
             FROM accounts a, account_emails e, email_challenges c
             WHERE p.account_id=$1 AND a.id=p.account_id AND a.disabled_at IS NULL AND NOT a.retired
               AND e.account_id=a.id AND c.id=$3 AND e.address=c.address
               AND e.generation=c.reset_email_generation AND p.version=c.reset_password_version
               AND c.expires_at > clock_timestamp()",
        ).bind(account).bind(password_hash).bind(handle.id).execute(&mut *tx).await?;
        if changed.rows_affected() != 1 {
            return closed;
        }

        sqlx::query(
            "UPDATE sessions SET revoked_at=clock_timestamp(), revoked_reason='password_reset'
                     WHERE account_id=$1 AND revoked_at IS NULL",
        )
        .bind(account)
        .execute(&mut *tx)
        .await?;
        // The account lock also serializes existing-subject sign-in completion.
        sqlx::query(
            "UPDATE email_challenges SET consumed_at=clock_timestamp()
                     WHERE consumed_at IS NULL AND (account_id=$1 OR
                     (address=$2 AND purpose IN ('sign_in','register_password')))",
        )
        .bind(account)
        .bind(&address)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE email_challenges SET reset_operation_id=$2 WHERE id=$1")
            .bind(handle.id)
            .bind(operation)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Ok(()))
    }

    /// None means the browser lost its context or its reconciliation window ended.
    pub async fn password_recovery_status(
        &self,
        handle: &ChallengeHandle,
        operation: Uuid,
    ) -> Result<Option<bool>, StoreError> {
        Ok(sqlx::query_scalar(
            "SELECT COALESCE(reset_operation_id=$2, false)
            FROM email_challenges WHERE id=$1 AND purpose='reset_password' AND reset_handle_hash=$3
            AND expires_at > clock_timestamp()",
        )
        .bind(handle.id)
        .bind(operation)
        .bind(handle.recovery_hash().as_slice())
        .fetch_optional(&self.pool)
        .await?)
    }
}
