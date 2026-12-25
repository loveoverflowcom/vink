//! Automation subjects and their tokens (#1279). Verification only reads. Issuing locks the
//! subject row, so the limit of active tokens holds across concurrent operator commands. Time is
//! the database clock.

use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{AccountStore, StoreError};
use crate::automation::{AutomationToken, Label, MAX_ACTIVE_TOKENS, TokenLifetime};
use crate::contract::CredentialRejection;
use crate::email_code::SessionCredential;
use crate::outcome::ActiveAutomationToken;

impl AccountStore {
    /// The token a credential names, if it is active now. A session credential is
    /// `wrong_purpose` before storage is read; anything else that is not a token is `unknown`.
    pub async fn verify_automation(
        &self,
        credential: &str,
    ) -> Result<Result<ActiveAutomationToken, CredentialRejection>, StoreError> {
        let Some(token) = AutomationToken::parse(credential) else {
            return Ok(Err(if SessionCredential::parse(credential).is_some() {
                CredentialRejection::WrongPurpose
            } else {
                CredentialRejection::Unknown
            }));
        };
        let row = sqlx::query(
            "SELECT t.id, t.subject_id, t.created_at, t.expires_at,
                    t.revoked_at IS NOT NULL AS revoked, t.expires_at <= clock_timestamp() AS expired,
                    s.disabled_at IS NOT NULL AS disabled
               FROM automation_tokens t JOIN automation_subjects s ON s.id = t.subject_id
              WHERE t.token_hash = $1",
        )
        .bind(token.hash().as_slice())
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(Err(CredentialRejection::Unknown));
        };
        // The subject's state is the authority over each of its tokens.
        if row.try_get::<bool, _>("disabled")? {
            return Ok(Err(CredentialRejection::AccountDisabled));
        }
        if row.try_get::<bool, _>("revoked")? {
            return Ok(Err(CredentialRejection::Revoked));
        }
        if row.try_get::<bool, _>("expired")? {
            return Ok(Err(CredentialRejection::Expired));
        }
        let active = ActiveAutomationToken {
            token_id: row.try_get("id")?,
            subject_id: row.try_get("subject_id")?,
            issued_at: row.try_get("created_at")?,
            expires_at: row.try_get("expires_at")?,
        };
        // Last use is not stored: verification stays read-only. The token ID in the log is how an
        // operator finds a token that nothing uses.
        tracing::info!(
            token_id = %active.token_id,
            subject_id = %active.subject_id,
            "automation token verified"
        );
        Ok(Ok(active))
    }
}

pub async fn create_automation_subject(pool: &PgPool, label: &Label) -> Result<Uuid, StoreError> {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO automation_subjects (id, label) VALUES ($1, $2)")
        .bind(id)
        .bind(label.as_str())
        .execute(pool)
        .await?;
    Ok(id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubjectDisable {
    Disabled,
    AlreadyDisabled,
    UnknownSubject,
}

/// Disables a subject: none of its tokens verifies from the next call on. There is no way back.
pub async fn disable_automation_subject(
    pool: &PgPool,
    subject: Uuid,
) -> Result<SubjectDisable, StoreError> {
    let changed = sqlx::query(
        "UPDATE automation_subjects SET disabled_at = clock_timestamp()
          WHERE id = $1 AND disabled_at IS NULL",
    )
    .bind(subject)
    .execute(pool)
    .await?
    .rows_affected();
    if changed == 1 {
        return Ok(SubjectDisable::Disabled);
    }
    Ok(if subject_exists(pool, subject).await? {
        SubjectDisable::AlreadyDisabled
    } else {
        SubjectDisable::UnknownSubject
    })
}

async fn subject_exists(pool: &PgPool, subject: Uuid) -> Result<bool, StoreError> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM automation_subjects WHERE id = $1)")
            .bind(subject)
            .fetch_one(pool)
            .await?,
    )
}

/// A token issued just now. The token appears only here.
#[derive(Debug)]
pub struct IssuedAutomationToken {
    pub id: Uuid,
    pub token: AutomationToken,
    pub expires_at: OffsetDateTime,
}

#[derive(Debug)]
pub enum TokenIssue {
    Issued(IssuedAutomationToken),
    UnknownSubject,
    SubjectDisabled,
    /// The subject already holds [`MAX_ACTIVE_TOKENS`]; revoke one first.
    LimitReached,
}

/// Issues a token in one transaction. Expired and revoked tokens do not count to the limit.
pub async fn issue_automation_token(
    pool: &PgPool,
    subject: Uuid,
    label: &Label,
    lifetime: TokenLifetime,
) -> Result<TokenIssue, StoreError> {
    let token = AutomationToken::generate()?;
    let id = Uuid::now_v7();
    // The count needs a fresh snapshot after waiting for the subject lock. A connection
    // defaulting to REPEATABLE READ would still see the state before the winner committed.
    let mut tx = pool
        .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
        .await?;
    let disabled: Option<bool> = sqlx::query_scalar(
        "SELECT disabled_at IS NOT NULL FROM automation_subjects WHERE id = $1 FOR UPDATE",
    )
    .bind(subject)
    .fetch_optional(&mut *tx)
    .await?;
    match disabled {
        None => return Ok(TokenIssue::UnknownSubject),
        Some(true) => return Ok(TokenIssue::SubjectDisabled),
        Some(false) => {}
    }
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM automation_tokens
          WHERE subject_id = $1 AND revoked_at IS NULL AND expires_at > clock_timestamp()",
    )
    .bind(subject)
    .fetch_one(&mut *tx)
    .await?;
    if active >= MAX_ACTIVE_TOKENS {
        return Ok(TokenIssue::LimitReached);
    }
    let expires_at: OffsetDateTime = sqlx::query_scalar(
        "INSERT INTO automation_tokens (id, subject_id, label, token_hash, created_at, expires_at)
         SELECT $1, $2, $3, $4, clock.issued, clock.issued + make_interval(secs => $5)
           FROM (SELECT clock_timestamp() AS issued) AS clock
         RETURNING expires_at",
    )
    .bind(id)
    .bind(subject)
    .bind(label.as_str())
    .bind(token.hash().as_slice())
    .bind(lifetime.seconds())
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(TokenIssue::Issued(IssuedAutomationToken {
        id,
        token,
        expires_at,
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenState {
    Active,
    Expired,
    Revoked,
    SubjectDisabled,
}

impl TokenState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
            Self::SubjectDisabled => "subject_disabled",
        }
    }
}

/// What `list` shows of a token: never the token or its hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomationTokenRecord {
    pub id: Uuid,
    pub label: String,
    pub created_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
    pub state: TokenState,
}

/// Every token of a subject, oldest first. `None`: there is no such subject.
pub async fn list_automation_tokens(
    pool: &PgPool,
    subject: Uuid,
) -> Result<Option<Vec<AutomationTokenRecord>>, StoreError> {
    if !subject_exists(pool, subject).await? {
        return Ok(None);
    }
    let rows = sqlx::query(
        "SELECT t.id, t.label, t.created_at, t.expires_at,
                t.revoked_at IS NOT NULL AS revoked, t.expires_at <= clock_timestamp() AS expired,
                s.disabled_at IS NOT NULL AS disabled
           FROM automation_tokens t JOIN automation_subjects s ON s.id = t.subject_id
          WHERE t.subject_id = $1
          ORDER BY t.created_at, t.id",
    )
    .bind(subject)
    .fetch_all(pool)
    .await?;
    let records = rows
        .into_iter()
        .map(|row| {
            let state = if row.try_get("revoked")? {
                TokenState::Revoked
            } else if row.try_get("expired")? {
                TokenState::Expired
            } else if row.try_get("disabled")? {
                TokenState::SubjectDisabled
            } else {
                TokenState::Active
            };
            Ok(AutomationTokenRecord {
                id: row.try_get("id")?,
                label: row.try_get("label")?,
                created_at: row.try_get("created_at")?,
                expires_at: row.try_get("expires_at")?,
                state,
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()?;
    Ok(Some(records))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenRevocation {
    Revoked,
    AlreadyRevoked,
    UnknownToken,
}

/// Revokes one token by ID, effective from the next verification. Other tokens are untouched.
pub async fn revoke_automation_token(
    pool: &PgPool,
    token: Uuid,
) -> Result<TokenRevocation, StoreError> {
    let changed = sqlx::query(
        "UPDATE automation_tokens SET revoked_at = clock_timestamp()
          WHERE id = $1 AND revoked_at IS NULL",
    )
    .bind(token)
    .execute(pool)
    .await?
    .rows_affected();
    if changed == 1 {
        return Ok(TokenRevocation::Revoked);
    }
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM automation_tokens WHERE id = $1)")
            .bind(token)
            .fetch_one(pool)
            .await?;
    Ok(if exists {
        TokenRevocation::AlreadyRevoked
    } else {
        TokenRevocation::UnknownToken
    })
}
