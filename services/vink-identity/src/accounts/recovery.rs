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
