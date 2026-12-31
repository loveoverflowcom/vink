//! Fresh proof for deletion, including disabled accounts. It never issues a session.
use super::{AccountStore, ChallengeOutcome, ChallengeScope, StoreError, lock_proven_account};
use crate::contract::ChallengeRejection;
use crate::credential::ChallengeHandle;
use crate::email_code::{Code, EmailAddress};
use crate::identifier::PasswordSubject;
use crate::outcome::{DeletionReceipt, DeletionRejection, PasswordSignInRejection};
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

/// Storage row of `account_deletions`; the receipt type stays free of SQL derives.
type ReceiptRow = (Uuid, Uuid, OffsetDateTime);

fn receipt((account_id, operation_id, accepted_at): ReceiptRow) -> DeletionReceipt {
    DeletionReceipt {
        account_id,
        operation_id,
        accepted_at,
    }
}

impl AccountStore {
    async fn deletion_factor(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        account: Uuid,
        factor: Option<&crate::contract::FactorInput>,
    ) -> Result<Result<Option<&'static str>, DeletionRejection>, StoreError> {
        if !super::factors::enabled(tx, account).await? {
            return Ok(Ok(None));
        }
        let Some(input) = factor else {
            return Ok(Err(DeletionRejection::InvalidCode));
        };
        Ok(match self.consume_factor(tx, account, input).await? {
            Ok(method) => Ok(Some(method.label())),
            Err(crate::outcome::FactorOutcome::Throttled) => Err(DeletionRejection::RateLimited),
            Err(_) => Err(DeletionRejection::InvalidCode),
        })
    }

    pub async fn start_deletion(
        &self,
        email: &EmailAddress,
        expected: Option<Uuid>,
    ) -> Result<ChallengeOutcome, StoreError> {
        let mut tx = self.pool.begin().await?;
        let account = lock_email_owner(&mut tx, email.as_str()).await?;
        let target = account.filter(|id| expected.is_none_or(|expected| *id == expected));
        let outcome = self
            .issue_challenge(
                &mut tx,
                email,
                ChallengeScope::DeleteAccount(target),
                target.is_some(),
            )
            .await?;
        tx.commit().await?;
        self.issued(&outcome);
        Ok(outcome)
    }

    pub async fn complete_deletion_code(
        &self,
        handle: &ChallengeHandle,
        code: &Code,
        expected: Option<Uuid>,
        operation_id: Uuid,
    ) -> Result<Result<DeletionReceipt, DeletionRejection>, StoreError> {
        self.complete_deletion_code_factor(handle, code, expected, operation_id, None)
            .await
    }
    pub(crate) async fn complete_deletion_code_factor(
        &self,
        handle: &ChallengeHandle,
        code: &Code,
        expected: Option<Uuid>,
        operation_id: Uuid,
        factor: Option<&crate::contract::FactorInput>,
    ) -> Result<Result<DeletionReceipt, DeletionRejection>, StoreError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
            .await?;
        let account: Option<Uuid> = sqlx::query_scalar(
            "SELECT account_id FROM email_challenges
              WHERE id = $1 AND purpose = 'delete_account' AND account_id IS NOT NULL",
        )
        .bind(handle.id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(account) = account.filter(|id| expected.is_none_or(|expected| *id == expected))
        else {
            return Ok(Err(DeletionRejection::ChallengeClosed));
        };
        lock_account(&mut tx, account).await?;
        let row = sqlx::query(
            "SELECT c.code_hash, c.failed_attempts, c.consumed_at IS NOT NULL AS consumed,
                    c.expires_at <= clock_timestamp() AS expired
               FROM email_challenges c JOIN account_emails e USING (account_id)
              WHERE c.id = $1 AND c.purpose = 'delete_account' AND c.account_id = $2
                AND c.address = e.address
              FOR UPDATE OF c",
        )
        .bind(handle.id)
        .bind(account)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return Ok(Err(DeletionRejection::ChallengeClosed));
        };
        if let Some(rejection) = self.check(&mut tx, handle, code, &row).await? {
            tx.commit().await?;
            return Ok(Err(match rejection {
                ChallengeRejection::InvalidCode => DeletionRejection::InvalidCode,
                _ => DeletionRejection::ChallengeClosed,
            }));
        }
        // Commits the refused factor's attempt. The accepted code stays unspent.
        let method = match self.deletion_factor(&mut tx, account, factor).await? {
            Ok(method) => method,
            Err(reason) => {
                tx.commit().await?;
                return Ok(Err(reason));
            }
        };
        if !super::spend(&mut tx, handle).await? {
            return Ok(Err(DeletionRejection::ChallengeClosed));
        }
        // A rejection here drops the transaction, so neither accepted code is spent.
        let operation = match retire(&mut tx, account, operation_id, method).await? {
            Ok(operation) => operation,
            Err(rejection) => return Ok(Err(rejection)),
        };
        tx.commit().await?;
        Ok(Ok(operation))
    }

    /// Retires the account whose password `subject` proves. With a session it can only be that
    /// session's account, whatever identifier or password was sent.
    pub async fn complete_deletion_password(
        &self,
        subject: &PasswordSubject,
        password: &str,
        operation_id: Uuid,
    ) -> Result<Result<DeletionReceipt, DeletionRejection>, StoreError> {
        self.complete_deletion_password_factor(subject, password, operation_id, None)
            .await
    }
    pub(crate) async fn complete_deletion_password_factor(
        &self,
        subject: &PasswordSubject,
        password: &str,
        operation_id: Uuid,
        factor: Option<&crate::contract::FactorInput>,
    ) -> Result<Result<DeletionReceipt, DeletionRejection>, StoreError> {
        let proof = match self.verify_password(subject, password).await? {
            Ok(proof) => proof,
            Err(PasswordSignInRejection::RateLimited) => {
                return Ok(Err(DeletionRejection::RateLimited));
            }
            Err(_) => return Ok(Err(DeletionRejection::InvalidCredentials)),
        };
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
            .await?;
        // A disabled account may still be deleted by its owner.
        if lock_proven_account(&mut tx, &proof, subject.identifier())
            .await?
            .is_none()
        {
            return Ok(Err(DeletionRejection::InvalidCredentials));
        }
        super::clear_attempts(&mut tx, proof.account_id).await?;
        let method = match self
            .deletion_factor(&mut tx, proof.account_id, factor)
            .await?
        {
            Ok(method) => method,
            Err(reason) => {
                tx.commit().await?;
                return Ok(Err(reason));
            }
        };
        let operation = match retire(&mut tx, proof.account_id, operation_id, method).await? {
            Ok(operation) => operation,
            Err(rejection) => {
                tx.rollback().await?;
                self.release_attempt(proof.attempt).await;
                return Ok(Err(rejection));
            }
        };
        tx.commit().await?;
        Ok(Ok(operation))
    }

    pub async fn deletion(&self, operation: Uuid) -> Result<Option<DeletionReceipt>, StoreError> {
        let row: Option<ReceiptRow> = sqlx::query_as(
            "SELECT account_id, operation_id, accepted_at FROM account_deletions
              WHERE operation_id = $1",
        )
        .bind(operation)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(receipt))
    }

    pub async fn pending_deletions(
        &self,
        after: Option<Uuid>,
    ) -> Result<Vec<DeletionReceipt>, StoreError> {
        let rows: Vec<ReceiptRow> = sqlx::query_as(
            "SELECT account_id, operation_id, accepted_at FROM account_deletions
              WHERE applied_at IS NULL AND ($1::uuid IS NULL OR operation_id > $1)
              ORDER BY operation_id LIMIT 32",
        )
        .bind(after)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(receipt).collect())
    }

    pub async fn finish_deletion(&self, operation: Uuid) -> Result<(), StoreError> {
        sqlx::query(
            "UPDATE account_deletions SET applied_at = clock_timestamp()
              WHERE operation_id = $1 AND applied_at IS NULL",
        )
        .bind(operation)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

async fn lock_account(tx: &mut Transaction<'_, Postgres>, account: Uuid) -> Result<(), StoreError> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

// Read address ownership again after any account lock wait.
pub(super) async fn lock_email_owner(
    tx: &mut Transaction<'_, Postgres>,
    address: &str,
) -> Result<Option<Uuid>, StoreError> {
    let owner: Option<Uuid> =
        sqlx::query_scalar("SELECT account_id FROM account_emails WHERE address = $1")
            .bind(address)
            .fetch_optional(&mut **tx)
            .await?;
    if let Some(owner) = owner {
        lock_account(tx, owner).await?;
        return Ok(sqlx::query_scalar(
            "SELECT account_id FROM account_emails WHERE address = $1 AND account_id = $2",
        )
        .bind(address)
        .bind(owner)
        .fetch_optional(&mut **tx)
        .await?);
    }
    Ok(None)
}

/// Retires `account` under `operation_id` in the caller's transaction. A rejection leaves the
/// transaction for the caller to drop: nothing it wrote may be committed.
async fn retire(
    tx: &mut Transaction<'_, Postgres>,
    account: Uuid,
    operation_id: Uuid,
    factor: Option<&str>,
) -> Result<Result<DeletionReceipt, DeletionRejection>, StoreError> {
    if operation_id.is_nil() {
        return Ok(Err(DeletionRejection::MalformedOperation));
    }
    let operation: Option<ReceiptRow> = if let Some(method) = factor {
        sqlx::query_as(
            "INSERT INTO account_deletions (account_id,operation_id,second_factor) VALUES ($1,$2,
             $3) ON CONFLICT DO NOTHING RETURNING account_id,operation_id,accepted_at",
        )
        .bind(account)
        .bind(operation_id)
        .bind(method)
        .fetch_optional(&mut **tx)
        .await?
    } else {
        sqlx::query_as(
            "INSERT INTO account_deletions (account_id, operation_id)
         VALUES ($1, $2) ON CONFLICT DO NOTHING RETURNING account_id, operation_id, accepted_at",
        )
        .bind(account)
        .bind(operation_id)
        .fetch_optional(&mut **tx)
        .await?
    };
    let Some(operation) = operation.map(receipt) else {
        return Ok(Err(DeletionRejection::ChallengeClosed));
    };
    sqlx::query("UPDATE accounts SET disabled_at = coalesce(disabled_at, now()) WHERE id = $1")
        .bind(account)
        .execute(&mut **tx)
        .await?;

    // Close all mailbox proofs before releasing the address. Offline legacy retirement
    // also runs on schemas predating registration_sessions.
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended(address, 0))
           FROM account_emails WHERE account_id = $1",
    )
    .bind(account)
    .execute(&mut **tx)
    .await?;
    if sqlx::query_scalar::<_, bool>("SELECT to_regclass('registration_sessions') IS NOT NULL")
        .fetch_one(&mut **tx)
        .await?
    {
        sqlx::query(
            "DELETE FROM registration_sessions WHERE address IN
           (SELECT address FROM account_emails WHERE account_id = $1)",
        )
        .bind(account)
        .execute(&mut **tx)
        .await?;
    }
    super::external::retire_external_links(tx, account).await?;
    // The offline legacy review also runs on schemas that only count by username.
    if sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT FROM pg_attribute
          WHERE attrelid = to_regclass('password_login_attempts') AND attname = 'account_id'
            AND NOT attisdropped)",
    )
    .fetch_one(&mut **tx)
    .await?
    {
        super::clear_attempts(tx, account).await?;
    }
    for statement in [
        "DELETE FROM email_challenges WHERE account_id = $1 OR address IN
           (SELECT address FROM account_emails WHERE account_id = $1)",
        "DELETE FROM sessions WHERE account_id = $1",
        "DELETE FROM password_login_attempts WHERE username IN
           (SELECT username FROM account_passwords WHERE account_id = $1)",
        "DELETE FROM account_passwords WHERE account_id = $1",
        "DELETE FROM account_emails WHERE account_id = $1",
    ] {
        sqlx::query(statement)
            .bind(account)
            .execute(&mut **tx)
            .await?;
    }
    Ok(Ok(operation))
}

/// Why the offline legacy-address review stopped. Nothing of the failing batch was committed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacyReviewError {
    /// The database could not answer.
    Unavailable,
    /// `account_emails` lacks the constraints that make retirement by address unambiguous.
    UnexpectedSchema,
    /// Retirement was refused for an account (a receipt for its operation already exists).
    Refused(DeletionRejection),
}

impl From<StoreError> for LegacyReviewError {
    fn from(StoreError::Unavailable: StoreError) -> Self {
        LegacyReviewError::Unavailable
    }
}

impl From<sqlx::Error> for LegacyReviewError {
    fn from(error: sqlx::Error) -> Self {
        StoreError::from(error).into()
    }
}

/// Offline cutover on the previous schema. Inspect the address using the same Rust policy
/// as issuance. Keep the legacy primary key, NOT NULL and unique constraints as prerequisites.
/// A batch locks both writers before reading, so ownership cannot change between inventory
/// and retirement. Each committed receipt is independently replayable by the App deletion reconciler.
pub async fn review_legacy_email_accounts(
    pool: &sqlx::PgPool,
    apply: bool,
) -> Result<(u64, u64), LegacyReviewError> {
    let mut cursor: Option<Uuid> = None;
    let mut examined = 0;
    let mut invalid = 0;
    loop {
        let mut tx = pool.begin().await?;
        if apply {
            sqlx::query("LOCK TABLE accounts, account_emails, account_deletions IN SHARE ROW EXCLUSIVE MODE")
                .execute(&mut *tx).await?;
        }
        // A divergent schema can make deleting by address ambiguous. Never run retirement
        // against such a database. The baseline also proves every binding has a verification time.
        let expected: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM pg_constraint WHERE conrelid='account_emails'::regclass
                 AND contype='p' AND pg_get_constraintdef(oid)='PRIMARY KEY (account_id)')
             AND EXISTS (SELECT FROM pg_constraint WHERE conrelid='account_emails'::regclass
                 AND contype='u' AND pg_get_constraintdef(oid)='UNIQUE (address)')
             AND 2=(SELECT count(*) FROM pg_attribute WHERE attrelid='account_emails'::regclass
                 AND attname IN ('address','verified_at') AND attnotnull AND NOT attisdropped)",
        )
        .fetch_one(&mut *tx)
        .await?;
        if !expected {
            return Err(LegacyReviewError::UnexpectedSchema);
        }
        let rows: Vec<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT a.id, e.address FROM accounts a
             LEFT JOIN account_emails e ON e.account_id = a.id
             WHERE NOT EXISTS (SELECT 1 FROM account_deletions d WHERE d.account_id = a.id)
               AND ($1::uuid IS NULL OR a.id > $1)
             ORDER BY a.id LIMIT 128",
        )
        .bind(cursor)
        .fetch_all(&mut *tx)
        .await?;
        if rows.is_empty() {
            return Ok((examined, invalid));
        }
        for (account, address) in rows {
            cursor = Some(account);
            examined += 1;
            if address.as_deref().is_some_and(|raw| {
                EmailAddress::parse(raw).is_some_and(|parsed| parsed.as_str() == raw)
            }) {
                continue;
            }
            invalid += 1;
            if apply {
                retire(&mut tx, account, Uuid::now_v7(), None)
                    .await?
                    .map_err(LegacyReviewError::Refused)?;
            }
        }
        tx.commit().await?;
    }
}
