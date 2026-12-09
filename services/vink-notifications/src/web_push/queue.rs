//! Durable fan-out and leases. Authority and transport calls run outside transactions.

use std::{future::Future, pin::Pin};

use serde_json::Value;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::bindings::{Push, Refusal, Subscription, fence};

const MAX_FAN_OUT: i64 = 32;
const LEASE: Duration = Duration::seconds(20);
const MAX_ATTEMPTS: i16 = 4;
const CALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(4);

pub async fn fan_out(pool: &PgPool, push: &Push, now: OffsetDateTime) -> Result<u64, Refusal> {
    let mut tx = pool.begin().await?;
    fence(&mut tx, &push.epoch).await?;
    let result = sqlx::query(
        "WITH batch AS (
            SELECT id FROM web_push_intents
            WHERE environment = $1 AND epoch = $2 AND fanned_at IS NULL AND expires_at > $3
            ORDER BY occurred_at, id LIMIT $4 FOR UPDATE SKIP LOCKED
        ), expanded AS (
            INSERT INTO web_push_jobs
                (intent_id, binding_generation, state, available_at, expires_at)
            SELECT i.id, b.generation, 'pending', $3, LEAST(i.expires_at, b.expires_at)
            FROM batch JOIN web_push_intents i USING (id)
            JOIN web_push_bindings b ON b.environment = i.environment AND b.epoch = i.epoch
                                    AND b.recipient = i.recipient
            WHERE b.activation_seq < i.signal_version
              AND b.activated_at < i.occurred_at AND b.expires_at > $3
            ON CONFLICT DO NOTHING
        )
        UPDATE web_push_intents SET fanned_at = $3 FROM batch WHERE web_push_intents.id = batch.id",
    )
    .bind(&push.epoch.environment)
    .bind(push.epoch.id)
    .bind(now)
    .bind(MAX_FAN_OUT)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(result.rows_affected())
}

#[derive(sqlx::FromRow)]
pub struct Claim {
    intent_id: Uuid,
    binding_generation: Uuid,
    lease_token: Uuid,
    attempts: i16,
}

pub async fn claim(
    pool: &PgPool,
    push: &Push,
    now: OffsetDateTime,
) -> Result<Option<Claim>, Refusal> {
    let mut tx = pool.begin().await?;
    fence(&mut tx, &push.epoch).await?;
    // A running worker can have an unapplied configuration. Match the provisioned
    // signing key material as well as the ID, independently of admission time.
    // A superseded pending job cannot be claimed while the newest is pending.
    // Lock the newest and discard the older pending jobs in the same statement.
    let claim = sqlx::query_as(
        "WITH usable_keys AS (
            SELECT key_id FROM web_push_key_windows
            WHERE environment = $1 AND (key_id, public_key) IN (($7, $8), ($9, $10))
        ), next AS (
            SELECT j.intent_id, j.binding_generation, j.state, i.recipient,
                   i.group_id, i.signal_version
            FROM web_push_jobs j JOIN web_push_intents i ON i.id = j.intent_id
            JOIN web_push_bindings b ON b.generation = j.binding_generation
            JOIN usable_keys k ON k.key_id = b.key_id
            WHERE i.environment = $1 AND i.epoch = $2 AND j.expires_at > $3
              AND j.attempts < $4 AND (
                  (j.state = 'pending' AND j.available_at <= $3 AND NOT EXISTS (
                    SELECT FROM web_push_intents newer
                    JOIN web_push_jobs candidate ON candidate.intent_id = newer.id
                    WHERE newer.environment = i.environment AND newer.epoch = i.epoch
                      AND newer.recipient = i.recipient AND newer.group_id = i.group_id
                      AND newer.signal_version > i.signal_version
                      AND candidate.binding_generation = j.binding_generation
                      AND candidate.state = 'pending' AND candidate.expires_at > $3
                  )) OR (j.state = 'leased' AND j.lease_until <= $3)
              )
            ORDER BY j.available_at, j.intent_id, j.binding_generation
            LIMIT 1 FOR UPDATE OF j SKIP LOCKED
        ), collapsed AS (
            UPDATE web_push_jobs older
            SET state = 'terminal', terminal_outcome = 'discarded'
            FROM next JOIN web_push_intents previous
                ON previous.environment = $1 AND previous.epoch = $2
                AND previous.recipient = next.recipient AND previous.group_id = next.group_id
                AND previous.signal_version < next.signal_version
            WHERE next.state = 'pending' AND older.state = 'pending'
              AND older.intent_id = previous.id AND older.binding_generation = next.binding_generation
        )
        UPDATE web_push_jobs j
        SET state = 'leased', attempts = j.attempts + 1, lease_token = $5, lease_until = $6
        FROM next WHERE (j.intent_id, j.binding_generation) = (next.intent_id, next.binding_generation)
        RETURNING j.intent_id, j.binding_generation, j.lease_token, j.attempts",
    )
    .bind(&push.epoch.environment).bind(push.epoch.id).bind(now).bind(MAX_ATTEMPTS)
    .bind(Uuid::now_v7())
    .bind(now + LEASE)
    .bind(&push.current.id)
    .bind(&push.current.public)
    .bind(push.retiring.as_ref().map(|slot| slot.id.as_str()))
    .bind(push.retiring.as_ref().map(|slot| slot.public.as_slice()))
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(claim)
}

#[derive(sqlx::FromRow, serde::Serialize)]
pub struct SignalAuthority {
    pub recipient: Uuid,
    pub session_fence: String,
    pub event_type: String,
    pub target: Value,
    pub semantic: String,
    pub source_order: i64,
    pub publication_epoch: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct Dispatch {
    #[sqlx(flatten)]
    authority: SignalAuthority,
    installation: Uuid,
    key_id: String,
    group_id: Uuid,
    sealed_subscription: Vec<u8>,
    expires_at: OffsetDateTime,
}

async fn prepare(
    pool: &PgPool,
    push: &Push,
    claim: &Claim,
    now: OffsetDateTime,
) -> Result<Option<Dispatch>, Refusal> {
    let mut tx = pool.begin().await?;
    fence(&mut tx, &push.epoch).await?;
    let result = sqlx::query_as::<_, Dispatch>(
        "SELECT i.recipient, b.session_fence, i.event_type, i.target, i.semantic, i.source_order,
                i.publication_epoch, b.installation, b.key_id, i.group_id,
                b.sealed_subscription, j.expires_at
         FROM web_push_jobs j JOIN web_push_intents i ON i.id = j.intent_id
         JOIN web_push_bindings b ON b.generation = j.binding_generation
         JOIN notification_groups g ON g.group_id = i.group_id
         WHERE i.environment = $1 AND i.epoch = $2 AND j.intent_id = $3
           AND j.binding_generation = $4 AND j.lease_token = $5
           AND j.state = 'leased' AND j.lease_until > $6 AND j.expires_at > $6
           AND b.epoch = i.epoch AND b.recipient = i.recipient
           AND b.activation_seq < i.signal_version AND b.activated_at < i.occurred_at
           AND b.expires_at > $6 AND g.expires_at > $6
           AND g.actor_count + g.item_count > 0",
    )
    .bind(&push.epoch.environment)
    .bind(push.epoch.id)
    .bind(claim.intent_id)
    .bind(claim.binding_generation)
    .bind(claim.lease_token)
    .bind(now)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(result)
}

#[derive(Clone, Copy)]
pub enum Permit {
    Allowed,
    SignalDenied,
    BindingDenied,
    Unavailable,
}

pub struct Delivery<'a> {
    pub subscription: Subscription,
    pub key_id: &'a str,
    pub topic: String,
    pub ttl_seconds: u32,
    pub payload: &'static [u8],
}

#[derive(Clone, Copy)]
pub enum Outcome {
    AcceptedByProvider,
    InvalidBinding,
    Retry(Retry),
    MessageRejected,
    ProviderConfiguration,
    EndpointRefused,
    Discard,
}

#[derive(Clone, Copy)]
pub struct Retry {
    pub reason: RetryReason,
    pub not_before: Option<OffsetDateTime>,
}

#[derive(Clone, Copy, Debug)]
pub enum RetryReason {
    AuthorityUnavailable,
    Network,
    Paused,
    RateLimited,
    ServerError,
    Timeout,
}

impl From<RetryReason> for Outcome {
    fn from(reason: RetryReason) -> Self {
        Self::Retry(Retry {
            reason,
            not_before: None,
        })
    }
}

impl Outcome {
    fn terminal(self) -> &'static str {
        match self {
            Self::AcceptedByProvider => "accepted_by_provider",
            Self::Retry(_) => "retry_exhausted",
            Self::MessageRejected => "message_rejected",
            Self::ProviderConfiguration => "provider_configuration",
            Self::EndpointRefused => "endpoint_refused",
            Self::InvalidBinding | Self::Discard => "discarded",
        }
    }

    fn record(self) {
        match self {
            Self::ProviderConfiguration => tracing::warn!(
                outcome = "provider_configuration",
                "Web Push provider rejected credentials or signing configuration is unavailable"
            ),
            Self::Retry(retry) => {
                tracing::debug!(reason = ?retry.reason, "Web Push retry considered")
            }
            Self::InvalidBinding => {
                tracing::debug!(outcome = "invalid_binding", "Web Push attempt completed")
            }
            _ => tracing::debug!(outcome = self.terminal(), "Web Push attempt completed"),
        }
    }
}

fn retry_at(claim: &Claim, retry: Retry, now: OffsetDateTime) -> OffsetDateTime {
    // Reclaim gets an independent lease token. Keep jitter below one second and honor
    // Retry-After as a floor, even when that makes the job ineligible before expiry.
    let random = claim.lease_token.as_bytes();
    let jitter = u16::from_be_bytes([random[14], random[15]]) % 1000;
    let local = now + Duration::seconds(1_i64 << claim.attempts);
    let floor = retry.not_before.map_or(local, |until| local.max(until));
    floor + Duration::milliseconds(jitter.into())
}

pub type Call<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait Authority: Send + Sync {
    fn check<'a>(&'a self, signal: &'a SignalAuthority) -> Call<'a, Permit>;
}

pub trait Transport: Send + Sync {
    fn send<'a>(&'a self, delivery: Delivery<'a>) -> Call<'a, Outcome>;
}

/// Ends one attempt only while its lease is current. Reclaim replaces the token.
pub async fn finish(
    pool: &PgPool,
    push: &Push,
    claim: &Claim,
    outcome: Outcome,
    now: OffsetDateTime,
) -> Result<bool, Refusal> {
    let mut tx = pool.begin().await?;
    fence(&mut tx, &push.epoch).await?;
    let (retry, available_at) = match outcome {
        Outcome::Retry(retry) => (true, retry_at(claim, retry, now)),
        _ => (false, now),
    };
    let result = sqlx::query(
        "UPDATE web_push_jobs SET
             state = CASE WHEN $5 AND attempts < $6 AND expires_at > $7
                          THEN 'pending' ELSE 'terminal' END,
             terminal_outcome = CASE WHEN $5 AND attempts < $6 AND expires_at > $7
                                     THEN NULL ELSE $8 END,
             available_at = $7, lease_token = NULL, lease_until = NULL
         WHERE intent_id = $1 AND binding_generation = $2 AND lease_token = $3
           AND state = 'leased' AND lease_until > $4",
    )
    .bind(claim.intent_id)
    .bind(claim.binding_generation)
    .bind(claim.lease_token)
    .bind(now)
    .bind(retry)
    .bind(MAX_ATTEMPTS)
    .bind(available_at)
    .bind(outcome.terminal())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let updated = result.rows_affected() == 1;
    if updated {
        outcome.record();
    }
    Ok(updated)
}

pub async fn dispatch(
    pool: &PgPool,
    push: &Push,
    authority: &dyn Authority,
    transport: &dyn Transport,
    claim: &Claim,
    clock: impl Fn() -> OffsetDateTime,
) -> Result<bool, Refusal> {
    let Some(candidate) = prepare(pool, push, claim, clock()).await? else {
        return finish(pool, push, claim, Outcome::Discard, clock()).await;
    };
    let permit = tokio::time::timeout(CALL_TIMEOUT, authority.check(&candidate.authority))
        .await
        .unwrap_or(Permit::Unavailable);
    let outcome = match permit {
        Permit::Allowed => {
            let Some(current) = prepare(pool, push, claim, clock()).await? else {
                return finish(pool, push, claim, Outcome::Discard, clock()).await;
            };
            let remaining = (current.expires_at - clock()).whole_seconds().clamp(0, 300);
            if remaining == 0 || !push.sending_key(&current.key_id) {
                Outcome::Discard
            } else {
                match push.open(claim.binding_generation, current.sealed_subscription) {
                    Ok(subscription) => {
                        let delivery = Delivery {
                            subscription,
                            key_id: &current.key_id,
                            topic: push.topic(claim.binding_generation, current.group_id),
                            ttl_seconds: remaining as u32,
                            payload: br#"{"v":1}"#,
                        };
                        tokio::time::timeout(CALL_TIMEOUT, transport.send(delivery))
                            .await
                            .unwrap_or_else(|_| RetryReason::Timeout.into())
                    }
                    Err(_) => Outcome::ProviderConfiguration,
                }
            }
        }
        Permit::SignalDenied => Outcome::Discard,
        Permit::BindingDenied => Outcome::InvalidBinding,
        Permit::Unavailable => RetryReason::AuthorityUnavailable.into(),
    };
    if matches!(outcome, Outcome::InvalidBinding) {
        let invalidated = invalidate(pool, push, claim, candidate.installation, clock()).await?;
        if invalidated {
            outcome.record();
        }
        return Ok(invalidated);
    }
    finish(pool, push, claim, outcome, clock()).await
}

async fn invalidate(
    pool: &PgPool,
    push: &Push,
    claim: &Claim,
    installation: Uuid,
    now: OffsetDateTime,
) -> Result<bool, Refusal> {
    let mut tx = pool.begin().await?;
    fence(&mut tx, &push.epoch).await?;
    super::bindings::install_fence(&mut tx, &push.epoch, installation).await?;
    let Some(binding) = super::bindings::read_binding(&mut tx, &push.epoch, installation)
        .await?
        .filter(|binding| binding.generation == claim.binding_generation)
    else {
        return Ok(false);
    };
    let held: Option<bool> = sqlx::query_scalar(
        "SELECT true FROM web_push_jobs
         WHERE intent_id = $1 AND binding_generation = $2 AND lease_token = $3
           AND lease_until > $4 AND state = 'leased' FOR UPDATE",
    )
    .bind(claim.intent_id)
    .bind(claim.binding_generation)
    .bind(claim.lease_token)
    .bind(now)
    .fetch_optional(&mut *tx)
    .await?;
    if held.is_none() {
        return Ok(false);
    }
    super::bindings::retire(&mut tx, &push.epoch, &binding, now).await?;
    super::bindings::advance_fence(&mut tx, &push.epoch, installation, Uuid::now_v7()).await?;
    tx.commit().await?;
    Ok(true)
}

/// Aggregate only this epoch's queue state, with no subscription or account identifiers.
pub(super) async fn observe(
    pool: &PgPool,
    push: &Push,
    now: OffsetDateTime,
) -> Result<(), Refusal> {
    let (oldest, pending, retrying, expired): (Option<OffsetDateTime>, i64, i64, i64) =
        sqlx::query_as(
            "WITH backlog AS (
                 SELECT occurred_at, expires_at, 0 AS attempts
                 FROM web_push_intents
                 WHERE environment = $1 AND epoch = $2 AND fanned_at IS NULL
                 UNION ALL
                 SELECT i.occurred_at, j.expires_at, j.attempts
                 FROM web_push_intents i JOIN web_push_jobs j ON i.id = j.intent_id
                 WHERE i.environment = $1 AND i.epoch = $2 AND j.state <> 'terminal'
             )
             SELECT min(occurred_at) FILTER (WHERE expires_at > $3),
                    count(*) FILTER (WHERE expires_at > $3),
                    count(*) FILTER (WHERE expires_at > $3 AND attempts > 0),
                    count(*) FILTER (WHERE expires_at <= $3)
             FROM backlog",
        )
        .bind(&push.epoch.environment)
        .bind(push.epoch.id)
        .bind(now)
        .fetch_one(pool)
        .await?;
    tracing::info!(
        queue_age_seconds = oldest.map_or(0, |time| (now - time).whole_seconds().max(0)),
        pending,
        retrying,
        expired,
        "Web Push queue"
    );
    Ok(())
}
