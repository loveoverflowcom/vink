//! Recovery cannot issue a session or complete a deferred Google binding.
//! One account lock orders all writers, including successful sign-ins and
//! cancellations from a second connection. Never accept a time supplied by App.
use super::*;
use crate::contract::{FactorRecoveryRequest as Input, RecoveryOperation as Action};
use crate::factor_keys::CANCEL_DOMAIN;
use crate::outcome::FactorRecovery as ResultOfRecovery;
use time::Duration;

struct Window {
    id: Uuid,
    ready: OffsetDateTime,
    end: OffsetDateTime,
}

impl Window {
    fn new(id: Uuid, start: OffsetDateTime) -> Self {
        Self {
            id,
            ready: start + Duration::hours(168),
            end: start + Duration::hours(336),
        }
    }
    fn active(&self) -> ResultOfRecovery {
        ResultOfRecovery::Active {
            ready_at: self.ready,
            expires_at: self.end,
        }
    }
}

async fn locked_window(tx: &mut Tx<'_>, account: Uuid) -> Result<Option<Window>, StoreError> {
    let row: Option<(Uuid, OffsetDateTime, bool)> = sqlx::query_as(
        "SELECT r.id,r.requested_at,t.generation=r.generation AND e.generation=r.email_generation
         FROM factor_recoveries r JOIN account_totp t USING(account_id)
         JOIN account_emails e USING(account_id) WHERE r.account_id=$1 FOR UPDATE OF r",
    )
    .bind(account)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((id, start, matched)) = row else {
        return Ok(None);
    };
    let window = Window::new(id, start);
    if matched && now(tx).await? < window.end {
        return Ok(Some(window));
    }
    sqlx::query("SELECT cancel_factor_recovery($1)")
        .bind(account)
        .execute(&mut **tx)
        .await?;
    Ok(None)
}

async fn lock_account(tx: &mut Tx<'_>, account: Uuid) -> Result<bool, StoreError> {
    Ok(sqlx::query_scalar::<_, bool>(
        "SELECT disabled_at IS NULL AND NOT retired FROM accounts WHERE id=$1 FOR UPDATE",
    )
    .bind(account)
    .fetch_optional(&mut **tx)
    .await?
        == Some(true))
}

async fn cancel(tx: &mut Tx<'_>, account: Uuid) -> Result<ResultOfRecovery, StoreError> {
    let changed: bool = sqlx::query_scalar("SELECT cancel_factor_recovery($1)")
        .bind(account)
        .fetch_one(&mut **tx)
        .await?;
    Ok(if changed {
        ResultOfRecovery::Cancelled
    } else {
        ResultOfRecovery::Closed
    })
}

impl AccountStore {
    pub(crate) async fn factor_recovery(
        &self,
        req: &Input,
        allowed: impl Fn(&str) -> bool,
    ) -> Result<ResultOfRecovery, StoreError> {
        use ResultOfRecovery as R;
        let session = if let Some(c) = &req.credential {
            let Ok(s) = self.verify(c.expose()).await? else {
                return Ok(R::Closed);
            };
            Some(s)
        } else {
            None
        };
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
            .await?;
        let result = if req.operation == Action::Invalidate {
            // Admission is owned by App. The account lock and invalidation of
            // email proofs also fence requests already in flight on a lost socket.
            let account = req.subject_id.ok_or(Unavailable)?;
            sqlx::query("SELECT id FROM accounts WHERE id=$1 FOR UPDATE")
                .bind(account)
                .execute(&mut *tx)
                .await?;
            cancel(&mut tx, account).await?;
            sqlx::query(
                "UPDATE email_challenges SET consumed_at=clock_timestamp()
                WHERE purpose='factor_recovery' AND account_id=$1 AND consumed_at IS NULL",
            )
            .bind(account)
            .execute(&mut *tx)
            .await?;
            R::Cancelled
        } else if let Some(session) = session {
            if lock_session(&mut tx, &session).await?.is_err() {
                return Ok(R::Closed);
            }
            if req.operation == Action::Cancel {
                cancel(&mut tx, session.account_id).await?
            } else {
                locked_window(&mut tx, session.account_id)
                    .await?
                    .as_ref()
                    .map_or(R::Absent, Window::active)
            }
        } else if let Some(raw) = &req.cancel_key {
            let Some(key) = ChallengeHandle::parse(raw.expose()) else {
                return Ok(R::Closed);
            };
            let Some((owner, hash)) = sqlx::query_as::<_, (Uuid, Vec<u8>)>(
                "SELECT account_id,cancel_hash FROM factor_recoveries WHERE id=$1",
            )
            .bind(key.id)
            .fetch_optional(&mut *tx)
            .await?
            else {
                return Ok(R::Closed);
            };
            if !key.matches_in_domain(CANCEL_DOMAIN, owner.as_bytes(), &hash)
                || !lock_account(&mut tx, owner).await?
                || !locked_window(&mut tx, owner)
                    .await?
                    .is_some_and(|w| w.id == key.id)
            {
                return Ok(R::Closed);
            }
            cancel(&mut tx, owner).await?
        } else {
            self.recover_pending(&mut tx, req, allowed).await?
        };
        tx.commit().await?;
        self.wake.notify_one();
        Ok(result)
    }

    async fn recover_pending(
        &self,
        tx: &mut Tx<'_>,
        req: &Input,
        allowed: impl Fn(&str) -> bool,
    ) -> Result<ResultOfRecovery, StoreError> {
        use ResultOfRecovery as R;
        let Some(pending) = req
            .pending
            .as_ref()
            .and_then(|p| ChallengeHandle::parse(p.expose()))
        else {
            return Ok(R::Closed);
        };
        let Some(account) = sqlx::query_scalar::<_, Uuid>(
            "SELECT account_id FROM second_factor_challenges WHERE id=$1",
        )
        .bind(pending.id)
        .fetch_optional(&mut **tx)
        .await?
        else {
            return Ok(R::Closed);
        };
        if req.subject_id.is_some_and(|s| s != account) || !lock_account(tx, account).await? {
            return Ok(R::Closed);
        }
        let Some(row)=sqlx::query(
            "SELECT c.verifier,c.first_method,c.issued_at,c.expires_at,t.key_version,t.ciphertext,
             t.generation,e.address,e.generation AS email_generation
             FROM second_factor_challenges c JOIN account_totp t USING(account_id)
             JOIN account_emails e USING(account_id) LEFT JOIN account_passwords p USING(account_id)
             WHERE c.id=$1 AND c.account_id=$2 AND c.failures<5 AND c.generation=t.generation
             AND c.email_generation=e.generation AND c.first_method<>'staff'
             AND c.password_version IS NOT DISTINCT FROM p.version
             AND (c.sign_in_id IS NULL OR EXISTS (SELECT FROM external_sign_ins s WHERE s.id=c.sign_in_id
                AND s.consumed_at IS NOT NULL AND s.cancelled_at IS NULL AND s.issued_session_id IS NULL))
             FOR UPDATE OF c,t")
            .bind(pending.id).bind(account).fetch_optional(&mut **tx).await? else{return Ok(R::Closed)};
        let expires: OffsetDateTime = row.try_get("expires_at")?;
        if !allowed(row.try_get("first_method")?)
            || expires <= now(tx).await?
            || !pending.matches_in_domain(DOMAIN, account.as_bytes(), row.try_get("verifier")?)
        {
            return Ok(R::Closed);
        }
        let generation = row.try_get("generation")?;
        let version = row.try_get("key_version")?;
        self.keys
            .open(
                account,
                generation,
                false,
                version,
                row.try_get("ciphertext")?,
            )
            .ok_or(Unavailable)?;
        if req.operation == Action::Inspect {
            return Ok(R::Subject(account));
        }
        let current = locked_window(tx, account).await?;
        match req.operation {
            Action::Status => return Ok(current.as_ref().map_or(R::Absent, Window::active)),
            Action::Challenge => {
                let address = EmailAddress::parse(row.try_get("address")?).ok_or(Unavailable)?;
                let scope = ChallengeScope::FactorRecovery(
                    account,
                    pending.id,
                    current.as_ref().map(|w| w.id),
                );
                return Ok(
                    match self.issue_challenge(tx, &address, scope, true).await? {
                        ChallengeOutcome::Issued { handle, expires_at } => {
                            R::Challenge(handle, expires_at.min(expires))
                        }
                        ChallengeOutcome::RateLimited(_) => R::Throttled,
                    },
                );
            }
            Action::Request | Action::Complete => {}
            _ => return Ok(R::Closed),
        }
        let (Some(handle), Some(code)) = (
            req.challenge
                .as_ref()
                .and_then(|s| ChallengeHandle::parse(s.expose())),
            req.code.as_ref().and_then(|s| Code::parse(s.expose())),
        ) else {
            return Ok(R::Invalid);
        };
        let Some(proof)=sqlx::query(
            "WITH locked AS MATERIALIZED (SELECT * FROM email_challenges
             WHERE id=$1 AND purpose='factor_recovery' AND account_id=$2 AND recovery_pending=$3 FOR UPDATE)
             SELECT code_hash,failed_attempts,consumed_at IS NOT NULL AS consumed,
             expires_at<=clock_timestamp() AS expired,recovery_request,created_at FROM locked")
            .bind(handle.id).bind(account).bind(pending.id).fetch_optional(&mut **tx).await? else{return Ok(R::Invalid)};
        if self.attempt(tx, &handle, &code, &proof).await?.is_some() {
            return Ok(R::Invalid);
        }
        let bound: Option<Uuid> = proof.try_get("recovery_request")?;
        if expires <= now(tx).await? {
            return Ok(R::Closed);
        }
        if req.operation == Action::Complete {
            let Some(window) = current else {
                return Ok(R::Closed);
            };
            if bound != Some(window.id)
                || row.try_get::<OffsetDateTime, _>("issued_at")? < window.ready
                || proof.try_get::<OffsetDateTime, _>("created_at")? < window.ready
                || now(tx).await? < window.ready
                || now(tx).await? >= window.end
            {
                return Ok(R::Closed);
            }
            // Deleting first suppresses the cancellation trigger on the TOTP row.
            sqlx::query("DELETE FROM factor_recoveries WHERE id=$1")
                .bind(window.id)
                .execute(&mut **tx)
                .await?;
            remove(tx, account, "recovery_completed").await?;
            if now(tx).await? >= window.end.min(expires) {
                return Err(Unavailable);
            }
            return Ok(R::Completed);
        }
        if let Some(w) = current {
            return Ok(w.active());
        }
        if bound.is_some() {
            return Ok(R::Closed);
        }
        let origin = req.origin.as_ref().ok_or(Unavailable)?.expose();
        let url = reqwest::Url::parse(origin).map_err(|_| Unavailable)?;
        if url.origin().ascii_serialization() != origin
            || !(url.scheme() == "https"
                || (url.scheme() == "http"
                    && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))))
        {
            return Err(Unavailable);
        }
        let id = Uuid::now_v7();
        let key = self.keys.cancellation(version, id).ok_or(Unavailable)?;
        let start = sqlx::query_scalar(
            "INSERT INTO factor_recoveries
            (account_id,id,generation,email_generation,cancel_hash)
            VALUES ($1,$2,$3,$4,$5) RETURNING requested_at",
        )
        .bind(account)
        .bind(id)
        .bind(generation)
        .bind(row.try_get::<i64, _>("email_generation")?)
        .bind(
            key.hash_in_domain(CANCEL_DOMAIN, account.as_bytes())
                .as_slice(),
        )
        .fetch_one(&mut **tx)
        .await?;
        sqlx::query("INSERT INTO security_notices(id,address,event,recovery_id,due_at,recovery_version,recovery_origin)
            VALUES ($1,$2,'recovery_requested',$3,$4,$6,$7),($5,$2,'recovery_reminder',$3,$4::timestamptz+interval '144 hours',$6,$7)")
            .bind(Uuid::now_v7()).bind(row.try_get::<&str,_>("address")?).bind(id).bind(start)
            .bind(Uuid::now_v7()).bind(version).bind(origin).execute(&mut **tx).await?;
        if now(tx).await? >= expires {
            return Err(Unavailable);
        }
        Ok(Window::new(id, start).active())
    }
}

async fn remove(tx: &mut Tx<'_>, owner: Uuid, event: &str) -> Result<u64, StoreError> {
    let revoked = management::close_other_sessions(tx, owner, None).await?;
    let n = sqlx::query("DELETE FROM account_totp WHERE account_id=$1")
        .bind(owner)
        .execute(&mut **tx)
        .await?;
    if n.rows_affected() != 1 {
        return Err(Unavailable);
    }
    notify(tx, owner, event).await?;
    Ok(revoked)
}

pub enum Removal {
    Unknown,
    Unchanged,
    Removed { audit: Uuid, revoked: u64 },
}

pub async fn remove_two_factor(
    pool: &PgPool,
    owner: Uuid,
    reason: &str,
) -> Result<Removal, StoreError> {
    if reason.trim().is_empty()
        || reason.chars().count() > 100
        || reason.chars().any(char::is_control)
    {
        return Err(Unavailable);
    }
    let mut tx = pool.begin().await?;
    if !lock_account(&mut tx, owner).await? {
        return Ok(Removal::Unknown);
    }
    if !enabled(&mut tx, owner).await? {
        return Ok(Removal::Unchanged);
    }
    let revoked = remove(&mut tx, owner, "operator_removed").await?;
    let audit = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO factor_removal_audit(id,account_id,operator_uid,reason,sessions_revoked)
        VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(audit)
    .bind(owner)
    .bind(i64::from(rustix::process::geteuid().as_raw()))
    .bind(reason.trim())
    .bind(i64::try_from(revoked).map_err(|_| Unavailable)?)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Removal::Removed { audit, revoked })
}
