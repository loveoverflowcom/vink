//! All mutations start with the account row. A reservation is kept only on rejection.
//! A success is committed with its effect, including notifications and Google binding.
use super::*;
use crate::backup;
use crate::contract::{FactorInput, FactorOperation as Op, FactorRequest};
use crate::credential::{SecondMethod, random};
use crate::external::{ExternalProvider, ProviderSubject};
use crate::outcome::{FactorOutcome as Answer, PendingFactor};
use crate::totp;
use StoreError::Unavailable;
type Tx<'a> = Transaction<'a, Postgres>;

// Historical migrations are also exercised with the old mailbox-only schema.
// Never treat a missing relation in a migrated database as an unenrolled account.
async fn predates_factors(tx: &mut Tx<'_>) -> Result<bool, StoreError> {
    Ok(sqlx::query_scalar(
        "SELECT to_regclass('account_totp') IS NULL
        AND (SELECT max(version) FROM _sqlx_migrations)<20261231000000",
    )
    .fetch_one(&mut **tx)
    .await?)
}

pub(super) async fn enabled(tx: &mut Tx<'_>, account: Uuid) -> Result<bool, StoreError> {
    if predates_factors(tx).await? {
        return Ok(false);
    }
    Ok(
        sqlx::query_scalar("SELECT EXISTS(SELECT FROM account_totp WHERE account_id=$1)")
            .bind(account)
            .fetch_one(&mut **tx)
            .await?,
    )
}

async fn now(tx: &mut Tx<'_>) -> Result<OffsetDateTime, StoreError> {
    Ok(sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(&mut **tx)
        .await?)
}

async fn reserve(tx: &mut Tx<'_>, account: Uuid) -> Result<Option<Uuid>, StoreError> {
    Ok(sqlx::query_scalar(
        "INSERT INTO second_factor_attempts(id,account_id)
         SELECT $1,$2 WHERE (SELECT count(*) FROM second_factor_attempts WHERE account_id=$2
         AND attempted_at>clock_timestamp()-interval '15 minutes')<10 RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(account)
    .fetch_optional(&mut **tx)
    .await?)
}

async fn release(tx: &mut Tx<'_>, attempt: Uuid) -> Result<(), StoreError> {
    sqlx::query("DELETE FROM second_factor_attempts WHERE id=$1")
        .bind(attempt)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn notify(tx: &mut Tx<'_>, account: Uuid, event: &str) -> Result<(), StoreError> {
    let n = sqlx::query(
        "INSERT INTO security_notices(id,address,event) SELECT $1,address,$3
         FROM account_emails WHERE account_id=$2",
    )
    .bind(Uuid::now_v7())
    .bind(account)
    .bind(event)
    .execute(&mut **tx)
    .await?;
    if n.rows_affected() != 1 {
        return Err(Unavailable);
    }
    Ok(())
}

async fn remaining(tx: &mut Tx<'_>, account: Uuid) -> Result<i64, StoreError> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM account_recovery_codes WHERE account_id=$1 AND used_at IS NULL",
    )
    .bind(account)
    .fetch_one(&mut **tx)
    .await?)
}

async fn replace_codes(tx: &mut Tx<'_>, account: Uuid) -> Result<Answer, StoreError> {
    let codes = backup::generate(account).await.map_err(|_| Unavailable)?;
    sqlx::query("DELETE FROM account_recovery_codes WHERE account_id=$1")
        .bind(account)
        .execute(&mut **tx)
        .await?;
    let mut plain = Vec::new();
    for (code, hash) in codes {
        sqlx::query("INSERT INTO account_recovery_codes(id,account_id,verifier) VALUES ($1,$2,$3)")
            .bind(Uuid::now_v7())
            .bind(account)
            .bind(hash)
            .execute(&mut **tx)
            .await?;
        plain.push(code);
    }
    Ok(Answer::Codes(plain))
}

const DOMAIN: &[u8] = b"vink-identity/second-factor/v1\0";

impl AccountStore {
    pub(super) async fn pending(
        &self,
        tx: &mut Tx<'_>,
        account: Uuid,
        first: &str,
        staff: Option<Uuid>,
        google: Option<(Uuid, &str)>,
    ) -> Result<Option<PendingFactor>, StoreError> {
        if predates_factors(tx).await? {
            return Ok(None);
        }
        let Some((generation, version, cipher)) = sqlx::query_as::<_, (Uuid, i32, Vec<u8>)>(
            "SELECT generation,key_version,ciphertext FROM account_totp WHERE account_id=$1 FOR UPDATE",
        ).bind(account).fetch_optional(&mut **tx).await? else { return Ok(None); };
        self.keys
            .open(account, generation, false, version, &cipher)
            .ok_or(Unavailable)?;
        let handle = ChallengeHandle::generate(Uuid::now_v7())?;
        if let Some(id) = staff {
            sqlx::query(
                "DELETE FROM second_factor_challenges WHERE account_id=$1 AND staff_session_id=$2",
            )
            .bind(account)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        }
        let expires_at = sqlx::query_scalar(
            "INSERT INTO second_factor_challenges
             (id,account_id,verifier,first_method,password_version,email_generation,generation,
             staff_session_id,sign_in_id,provider_subject,expires_at)
             SELECT $1,$2,$3,$4,p.version,e.generation,$5,$6,$7,$8,
             least(clock_timestamp()+interval '5 minutes',s.expires_at)
             FROM account_emails e LEFT JOIN account_passwords p USING(account_id)
             LEFT JOIN external_sign_ins s ON s.id=$7
             WHERE e.account_id=$2 RETURNING expires_at",
        )
        .bind(handle.id)
        .bind(account)
        .bind(handle.hash_in_domain(DOMAIN, account.as_bytes()).as_slice())
        .bind(first)
        .bind(generation)
        .bind(staff)
        .bind(google.map(|g| g.0))
        .bind(google.map(|g| g.1))
        .fetch_one(&mut **tx)
        .await?;
        Ok(Some(PendingFactor { handle, expires_at }))
    }

    // Callers already hold the account lock. A missing key rejects recovery too.
    pub(super) async fn consume_factor(
        &self,
        tx: &mut Tx<'_>,
        account: Uuid,
        input: &FactorInput,
    ) -> Result<Result<SecondMethod, Answer>, StoreError> {
        let Some((generation, version, cipher, last)) =
            sqlx::query_as::<_, (Uuid, i32, Vec<u8>, i64)>(
                "SELECT generation,key_version,ciphertext,last_step FROM account_totp
             WHERE account_id=$1 FOR UPDATE",
            )
            .bind(account)
            .fetch_optional(&mut **tx)
            .await?
        else {
            return Ok(Err(Answer::Closed));
        };
        let seed = self
            .keys
            .open(account, generation, false, version, &cipher)
            .ok_or(Unavailable)?;
        let Some(attempt) = reserve(tx, account).await? else {
            return Ok(Err(Answer::Throttled));
        };
        match input.method {
            SecondMethod::Totp => {
                let step = match totp::verify(
                    &seed,
                    input.code.expose(),
                    now(tx).await?.unix_timestamp(),
                    last,
                ) {
                    totp::Check::Invalid => return Ok(Err(Answer::Invalid)),
                    totp::Check::Reused => return Ok(Err(Answer::Reused)),
                    totp::Check::Fresh(step) => step,
                };
                let updated = sqlx::query(
                    "UPDATE account_totp SET last_step=$2 WHERE account_id=$1 AND last_step<$2",
                )
                .bind(account)
                .bind(step)
                .execute(&mut **tx)
                .await?;
                if updated.rows_affected() != 1 {
                    return Err(Unavailable);
                }
            }
            SecondMethod::RecoveryCode => {
                let hashes = sqlx::query_as(
                    "SELECT id,verifier FROM account_recovery_codes WHERE account_id=$1
                     AND used_at IS NULL FOR UPDATE",
                )
                .bind(account)
                .fetch_all(&mut **tx)
                .await?;
                let Some(id) = backup::find(account, input.code.expose(), hashes)
                    .await
                    .map_err(|_| Unavailable)?
                else {
                    return Ok(Err(Answer::Invalid));
                };
                let updated = sqlx::query(
                    "UPDATE account_recovery_codes SET used_at=clock_timestamp() WHERE id=$1
                     AND account_id=$2 AND used_at IS NULL",
                )
                .bind(id)
                .bind(account)
                .execute(&mut **tx)
                .await?;
                if updated.rows_affected() != 1 {
                    return Err(Unavailable);
                }
                notify(tx, account, "used").await?;
            }
        }
        release(tx, attempt).await?;
        Ok(Ok(input.method))
    }

    async fn finish_login(
        &self,
        req: &FactorRequest,
        allowed: impl Fn(&str) -> bool,
    ) -> Result<Answer, StoreError> {
        let Some(handle) = req
            .challenge
            .as_ref()
            .and_then(|v| ChallengeHandle::parse(v.expose()))
        else {
            return Ok(Answer::Closed);
        };
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
            .await?;
        let hint: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT account_id,sign_in_id FROM second_factor_challenges WHERE id=$1",
        )
        .bind(handle.id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((account, google)) = hint else {
            return Ok(Answer::Closed);
        };
        let active: Option<bool> = sqlx::query_scalar(
            "SELECT disabled_at IS NULL AND NOT retired FROM accounts WHERE id=$1 FOR UPDATE",
        )
        .bind(account)
        .fetch_optional(&mut *tx)
        .await?;
        if active != Some(true) {
            return Ok(Answer::Closed);
        }
        let mut started = None;
        if let Some(id) = google {
            started = sqlx::query_scalar(
                "SELECT created_at FROM external_sign_ins WHERE id=$1 AND consumed_at IS NOT NULL
                 AND cancelled_at IS NULL AND issued_session_id IS NULL FOR UPDATE",
            )
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
            if started.is_none() {
                return Ok(Answer::Closed);
            }
        }
        let Some(row) = sqlx::query(
            "SELECT c.verifier,c.expires_at,c.first_method,c.staff_session_id,c.provider_subject
             FROM second_factor_challenges c JOIN account_totp t USING(account_id) JOIN account_emails
             e USING(account_id)
             LEFT JOIN account_passwords p USING(account_id)
             WHERE c.id=$1 AND c.account_id=$2 AND c.failures<5 AND c.generation=t.generation
             AND c.email_generation=e.generation
             AND c.password_version IS NOT DISTINCT FROM p.version FOR UPDATE OF c,t",
        )
            .bind(handle.id)
            .bind(account)
            .fetch_optional(&mut *tx)
            .await? else { return Ok(Answer::Closed); };
        if !handle.matches_in_domain(DOMAIN, account.as_bytes(), row.try_get("verifier")?) {
            return Ok(Answer::Closed);
        }
        if req.operation == Op::Cancel {
            sqlx::query("DELETE FROM second_factor_challenges WHERE id=$1")
                .bind(handle.id)
                .execute(&mut *tx)
                .await?;
            if let Some(id) = google {
                sqlx::query(
                    "UPDATE external_sign_ins SET cancelled_at=clock_timestamp() WHERE id=$1",
                )
                .bind(id)
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
            return Ok(Answer::Completed);
        }
        let first: String = row.try_get("first_method")?;
        if !allowed(&first) {
            return Err(Unavailable);
        }
        let staff: Option<Uuid> = row.try_get("staff_session_id")?;
        if let Some(id) = staff {
            let Some(token) = req
                .credential
                .as_ref()
                .and_then(|v| SessionCredential::parse(v.expose()))
                .filter(|v| v.purpose() == SessionPurpose::Staff)
            else {
                return Ok(Answer::Closed);
            };
            if !lock_live_staff_session(&mut tx, account, id).await?
                || !sqlx::query_scalar::<_, bool>(
                    "SELECT EXISTS(SELECT FROM sessions WHERE id=$1 AND token_hash=$2)",
                )
                .bind(id)
                .bind(token.hash().as_slice())
                .fetch_one(&mut *tx)
                .await?
            {
                return Ok(Answer::Closed);
            }
        } else if req.credential.is_some() {
            return Ok(Answer::Closed);
        }
        let expires: OffsetDateTime = row.try_get("expires_at")?;
        if expires <= now(&mut tx).await? {
            return Ok(Answer::Closed);
        }
        let Some(input) = &req.factor else {
            return Ok(Answer::Invalid);
        };
        let second = match self.consume_factor(&mut tx, account, input).await? {
            Ok(method) => method,
            Err(mut e) => {
                if matches!(e, Answer::Invalid | Answer::Reused) {
                    let count: i32 = sqlx::query_scalar(
                        "UPDATE second_factor_challenges SET failures=failures+1 WHERE id=$1 RETURNING failures",
                    ).bind(handle.id).fetch_one(&mut *tx).await?;
                    if count >= 5 {
                        e = Answer::Closed
                    }
                }
                tx.commit().await?;
                return Ok(e);
            }
        };
        if let Some(started) = started {
            let sub = row.try_get::<&str, _>("provider_subject")?;
            let hash = ExternalProvider::Google
                .subject_hash(&ProviderSubject::parse(sub).ok_or(Unavailable)?);
            if external::is_unlinked_since(&mut tx, ExternalProvider::Google, &hash, started)
                .await?
            {
                return Ok(Answer::Closed);
            }
            let bound = if first == "google_link" {
                sqlx::query(
                    "INSERT INTO account_external_identities(provider,provider_subject,account_id)
                     VALUES ('google',$1,$2) ON CONFLICT DO NOTHING",
                )
                .bind(sub)
                .bind(account)
                .execute(&mut *tx)
                .await?
                .rows_affected()
                    == 1
            } else {
                sqlx::query_scalar(
                    "SELECT EXISTS(SELECT FROM account_external_identities WHERE provider='google'
                     AND provider_subject=$1 AND account_id=$2)",
                )
                .bind(sub)
                .bind(account)
                .fetch_one(&mut *tx)
                .await?
            };
            if !bound {
                return Ok(Answer::Closed);
            }
        }
        let (purpose, proof) = if first == "staff" {
            (
                SessionPurpose::Staff,
                AuthenticationProof::StaffWithFactor(second),
            )
        } else {
            (
                SessionPurpose::Product,
                AuthenticationProof::ProductWithFactor(second),
            )
        };
        let SessionDecision::Issue(grant) = decide_session_issuance(account, purpose, proof) else {
            return Err(Unavailable);
        };
        let session = self.issue_session(&mut tx, grant).await?;
        if let Some(id) = google
            && !external::bind_issued_session(&mut tx, id, session.session_id).await?
        {
            return Ok(Answer::Closed);
        }
        let remaining = remaining(&mut tx, account).await?;
        if let Some(id) = staff
            && !lock_live_staff_session(&mut tx, account, id).await?
        {
            return Ok(Answer::Closed);
        }
        if sqlx::query(
            "DELETE FROM second_factor_challenges WHERE id=$1 AND expires_at>clock_timestamp()",
        )
        .bind(handle.id)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            != 1
        {
            return Ok(Answer::Closed);
        }
        tx.commit().await?;
        self.wake.notify_one();
        Ok(Answer::SignedIn {
            session,
            first,
            second,
            remaining,
        })
    }
}

mod management;

mod recovery;
pub use recovery::{Removal, remove_two_factor};
