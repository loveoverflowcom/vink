use super::*;

impl AccountStore {
    pub(crate) async fn factor_request(
        &self,
        req: &FactorRequest,
        allowed: impl Fn(&str) -> bool,
    ) -> Result<Answer, StoreError> {
        if matches!(req.operation, Op::Complete | Op::Cancel) {
            return self.finish_login(req, allowed).await;
        }
        let Some(token) = &req.credential else {
            return Ok(Answer::Unauthorized);
        };
        let Ok(session) = self.verify(token.expose()).await? else {
            return Ok(Answer::Unauthorized);
        };
        let account = session.account_id;
        let protected = matches!(
            req.operation,
            Op::Begin | Op::Rotate | Op::Regenerate | Op::Disable
        );
        let password = if protected && let Some(secret) = &req.password {
            match self
                .verify_password(
                    &PasswordSubject::Session {
                        account,
                        identifier: None,
                    },
                    secret.expose(),
                )
                .await?
            {
                Ok(proof) => Some(proof),
                Err(PasswordSignInRejection::RateLimited) => return Ok(Answer::Throttled),
                Err(_) => return Ok(Answer::Invalid),
            }
        } else {
            None
        };
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
            .await?;
        let Ok(session_expiry) = lock_session(&mut tx, &session).await? else {
            return Ok(Answer::Unauthorized);
        };
        let (address,has_password,enabled_at,generation):(String,bool,Option<OffsetDateTime>,Option<Uuid>)=
            sqlx::query_as(
                "SELECT e.address,p.account_id IS NOT NULL,t.enabled_at,t.generation FROM account_emails e
                 LEFT JOIN account_passwords p USING(account_id)
                 LEFT JOIN account_totp t USING(account_id) WHERE e.account_id=$1",
            )
                .bind(account).fetch_one(&mut *tx).await?;
        let id = session.session_id;
        if protected {
            let mut email = None;
            if (req.operation == Op::Begin) != generation.is_none() {
                return Ok(Answer::Closed);
            }
            if has_password {
                let Some(proof) = password else {
                    return Ok(Answer::Invalid);
                };
                if lock_proven_account(&mut tx, &proof, None).await? != Some(false) {
                    return Ok(Answer::Unauthorized);
                }
                clear_attempts(&mut tx, account).await?;
            } else {
                let (Some(handle), Some(code)) = (
                    req.challenge
                        .as_ref()
                        .and_then(|v| ChallengeHandle::parse(v.expose())),
                    req.code.as_ref().and_then(|v| Code::parse(v.expose())),
                ) else {
                    return Ok(Answer::Invalid);
                };
                let Some(row) = sqlx::query(
                    "WITH locked AS MATERIALIZED (SELECT * FROM email_challenges
                     WHERE id=$1 AND purpose='factor_management' AND account_id=$2 AND address=$3
                     AND factor_session_id=$4 FOR UPDATE)
                     SELECT code_hash,failed_attempts,consumed_at IS NOT NULL AS consumed,
                     expires_at<=clock_timestamp() AS expired FROM locked",
                )
                .bind(handle.id)
                .bind(account)
                .bind(&address)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?
                else {
                    return Ok(Answer::Closed);
                };
                if let Some(reason) = self.check(&mut tx, &handle, &code, &row).await? {
                    tx.commit().await?;
                    return Ok(if reason == ChallengeRejection::InvalidCode {
                        Answer::Invalid
                    } else {
                        Answer::Closed
                    });
                }
                email = Some(handle);
            }
            if generation.is_some() {
                let Some(input) = &req.factor else {
                    return Ok(Answer::Invalid);
                };
                // Commits the refused factor's attempt. The accepted email code stays unspent.
                if let Err(error) = self.consume_factor(&mut tx, account, input).await? {
                    tx.commit().await?;
                    return Ok(error);
                }
            }
            if let Some(handle) = &email
                && !spend(&mut tx, handle).await?
            {
                return Ok(Answer::Closed);
            }
        }
        let answer = match req.operation {
            Op::Status => Answer::Status {
                enabled_at,
                remaining: remaining(&mut tx, account).await?,
                has_password,
            },
            Op::EmailChallenge => {
                if has_password {
                    return Ok(Answer::Invalid);
                }
                let address = EmailAddress::parse(&address).ok_or(Unavailable)?;
                match self
                    .issue_challenge(
                        &mut tx,
                        &address,
                        ChallengeScope::Management(account, id),
                        true,
                    )
                    .await?
                {
                    ChallengeOutcome::Issued { handle, expires_at } => {
                        Answer::Challenge(handle, expires_at)
                    }
                    ChallengeOutcome::RateLimited(_) => Answer::Throttled,
                }
            }
            Op::Begin | Op::Rotate => {
                let mut seed = [0; 20];
                random(&mut seed)?;
                let new_generation = Uuid::now_v7();
                let (version, cipher) = self
                    .keys
                    .seal(account, new_generation, true, &seed)
                    .ok_or(Unavailable)?;
                let expires_at = sqlx::query_scalar(
                    "INSERT INTO totp_setups(account_id,session_id,generation,replaces,key_version,ciphertext,
                     expires_at)
                     VALUES ($1,$2,$3,$4,$5,$6,clock_timestamp()+interval '30 minutes')
                     ON CONFLICT(account_id) DO UPDATE SET session_id=$2,generation=$3,replaces=$4,
                     key_version=$5,ciphertext=$6,expires_at=excluded.expires_at,failures=0 RETURNING expires_at",
                )
                    .bind(account)
                    .bind(id)
                    .bind(new_generation)
                    .bind(generation)
                    .bind(version)
                    .bind(cipher)
                    .fetch_one(&mut *tx)
                    .await?;
                Answer::Setup {
                    key: data_encoding::BASE32_NOPAD.encode(&seed),
                    expires_at,
                }
            }
            Op::CancelSetup => {
                sqlx::query("DELETE FROM totp_setups WHERE account_id=$1 AND session_id=$2")
                    .bind(account)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                Answer::Completed
            }
            Op::Confirm => {
                // A rotation started before a key-ring change cannot bypass a missing old key.
                if let Some(active) = generation {
                    let (version, data): (i32, Vec<u8>) = sqlx::query_as(
                        "SELECT key_version, ciphertext FROM account_totp WHERE account_id=$1 AND generation=$2 FOR UPDATE"
                    )
                    .bind(account)
                    .bind(active)
                    .fetch_one(&mut *tx)
                    .await?;
                    self.keys
                        .open(account, active, false, version, &data)
                        .ok_or(Unavailable)?;
                }
                let Some(code) = &req.code else {
                    return Ok(Answer::Invalid);
                };
                let Some(row) = sqlx::query(
                    "SELECT generation,ciphertext,key_version,expires_at FROM totp_setups
                     WHERE account_id=$1 AND session_id=$2 AND failures<5 AND replaces IS NOT DISTINCT
                     FROM $3 FOR UPDATE",
                )
                    .bind(account)
                    .bind(id)
                    .bind(generation)
                    .fetch_optional(&mut *tx)
                    .await? else { return Ok(Answer::Closed); };
                let expires: OffsetDateTime = row.try_get("expires_at")?;
                if expires <= now(&mut tx).await? {
                    return Ok(Answer::Closed);
                }
                let Some(attempt) = reserve(&mut tx, account).await? else {
                    return Ok(Answer::Throttled);
                };
                let new_generation = row.try_get("generation")?;
                let seed = self
                    .keys
                    .open(
                        account,
                        new_generation,
                        true,
                        row.try_get("key_version")?,
                        row.try_get("ciphertext")?,
                    )
                    .ok_or(Unavailable)?;
                let totp::Check::Fresh(step) = totp::verify(
                    &seed,
                    code.expose(),
                    now(&mut tx).await?.unix_timestamp(),
                    -1,
                ) else {
                    let count: i32 = sqlx::query_scalar(
                        "UPDATE totp_setups SET failures=failures+1 WHERE account_id=$1 RETURNING failures",
                    ).bind(account).fetch_one(&mut *tx).await?;
                    tx.commit().await?;
                    return Ok(if count == 5 {
                        Answer::Closed
                    } else {
                        Answer::Invalid
                    });
                };
                release(&mut tx, attempt).await?;
                let (version, cipher) = self
                    .keys
                    .seal(account, new_generation, false, &seed)
                    .ok_or(Unavailable)?;
                close_other_sessions(&mut tx, account, Some(id)).await?;
                sqlx::query(
                    "INSERT INTO account_totp(account_id,generation,key_version,ciphertext,last_step)
                     VALUES ($1,$2,$3,$4,$5) ON CONFLICT(account_id) DO UPDATE SET generation=$2,
                     key_version=$3,ciphertext=$4,last_step=$5,enabled_at=clock_timestamp()",
                )
                    .bind(account)
                    .bind(new_generation)
                    .bind(version)
                    .bind(cipher)
                    .bind(step)
                    .execute(&mut *tx)
                    .await?;
                let result = if generation.is_none() {
                    notify(&mut tx, account, "enabled").await?;
                    replace_codes(&mut tx, account).await?
                } else {
                    notify(&mut tx, account, "rotated").await?;
                    Answer::Completed
                };
                if expires <= now(&mut tx).await? {
                    return Ok(Answer::Closed);
                }
                result
            }
            Op::Disable => {
                close_other_sessions(&mut tx, account, Some(id)).await?;
                sqlx::query("DELETE FROM account_totp WHERE account_id=$1")
                    .bind(account)
                    .execute(&mut *tx)
                    .await?;
                notify(&mut tx, account, "disabled").await?;
                Answer::Completed
            }
            Op::Regenerate => {
                notify(&mut tx, account, "regenerated").await?;
                replace_codes(&mut tx, account).await?
            }
            Op::Complete | Op::Cancel => return Err(Unavailable),
        };
        if now(&mut tx).await? >= session_expiry {
            return Ok(Answer::Unauthorized);
        }
        tx.commit().await?;
        self.wake.notify_one();
        Ok(answer)
    }
}

pub(super) async fn close_other_sessions(
    tx: &mut Tx<'_>,
    account: Uuid,
    keep: Option<Uuid>,
) -> Result<u64, StoreError> {
    // Logout also locks the session before deleting its setup.
    let revoked = sqlx::query(
        "UPDATE sessions SET revoked_at=clock_timestamp(), revoked_reason='factor_changed'
         WHERE account_id=$1 AND id IS DISTINCT FROM $2 AND revoked_at IS NULL",
    )
    .bind(account)
    .bind(keep)
    .execute(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM totp_setups WHERE account_id=$1")
        .bind(account)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM second_factor_challenges WHERE account_id=$1")
        .bind(account)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "UPDATE email_challenges SET consumed_at=clock_timestamp() WHERE account_id=$1
         AND purpose IN ('staff_sign_in','factor_management','factor_recovery') AND consumed_at IS NULL",
    )
    .bind(account)
    .execute(&mut **tx)
    .await?;
    Ok(revoked.rows_affected())
}
