//! Durable delivery of one-time codes: the transactional outbox (`mail_deliveries`), its pure
//! retry policy and the worker that `vink-identity serve` runs beside the contract.
//!
//! **Consistency.** [`enqueue`] runs inside the transaction that inserts the challenge, so a
//! committed challenge always has a delivery intent and a rolled-back one never mails a code. No
//! network call for a code happens inside a transaction. The worker claims due rows (`FOR UPDATE SKIP
//! LOCKED`, so any number of Identity processes share the queue without sending one claim twice
//! at the same time), commits the claim with a lease, sends, then records the outcome only if it
//! still holds the lease token. Recovery notices have a separate handoff: a row lock
//! orders the bounded send against cancellation of a scheduled reminder.
//!
//! **Guarantee: at least once, never exactly once.** A crash after the relay accepted a message
//! but before the outcome commits, or a send that outlives its lease, leads to one more attempt
//! with the same delivery key and payload. The provider deduplicates only within its published
//! window; a timeout is ambiguous, not proof of non-acceptance. The code still needs the secret
//! that only the requesting client holds. A message the relay accepted can still be lost later
//! (bounce, spam folder); bounce handling is not implemented.
//!
//! **Bounds.** Attempts are capped ([`DeliveryPolicy::max_attempts`]) with exponential backoff and
//! jitter and any longer provider retry minimum. A definitive refusal ends the delivery; a
//! code whose challenge expired or was used
//! is cancelled instead of sent. Every terminal state clears the stored code in the same
//! statement.

use std::sync::Arc;
use std::time::Duration;

use sqlx::{PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use tokio::sync::{Notify, watch};
use tokio::task::JoinSet;
use uuid::Uuid;

use crate::credential::random;
use crate::email_code::{Code, EmailAddress};
use crate::mail::{Failure, Message, Purpose, Transport};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryPolicy {
    /// Sends of one code, the first included.
    pub max_attempts: i32,
    pub base_backoff: Duration,
    pub max_backoff: Duration,
    /// How long a claim is exclusive. Longer than one send's bound, so a live worker never loses
    /// its claim to another; after a crash the row is due again when the lease ends.
    pub lease: Duration,
    /// Rows claimed together and sent concurrently.
    pub batch: i64,
    /// Upper bound on how long a due row waits when no wake-up arrives (another process
    /// enqueued it, or a retry came due).
    pub poll_interval: Duration,
}

impl Default for DeliveryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 5,
            base_backoff: Duration::from_secs(5),
            max_backoff: Duration::from_secs(60),
            lease: Duration::from_secs(45),
            batch: 16,
            poll_interval: Duration::from_secs(2),
        }
    }
}

/// What to do with a claimed row before sending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Claim {
    Send,
    /// The challenge was used or expired: the code is worthless, never send it.
    Cancel,
}

pub(crate) fn decide_claim(consumed: bool, expired: bool) -> Claim {
    if consumed || expired {
        Claim::Cancel
    } else {
        Claim::Send
    }
}

/// What to record after one send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Sent,
    Retry { after: Duration },
    Failed,
}

/// `attempts` counts this send. Pure: `jitter` comes from the caller.
pub(crate) fn decide_outcome(
    attempts: i32,
    result: Result<(), Failure>,
    policy: &DeliveryPolicy,
    jitter: Duration,
) -> Outcome {
    match result {
        Ok(()) => Outcome::Sent,
        Err(failure) if failure.is_permanent() => Outcome::Failed,
        Err(_) if attempts >= policy.max_attempts => Outcome::Failed,
        Err(failure) => Outcome::Retry {
            after: (backoff(attempts, policy) + jitter.min(policy.base_backoff)).max(
                match failure {
                    Failure::ProviderRetry { after, .. } => after,
                    _ => Duration::ZERO,
                },
            ),
        },
    }
}

/// `base · 2^(attempts−1)`, capped at `max_backoff`.
pub(crate) fn backoff(attempts: i32, policy: &DeliveryPolicy) -> Duration {
    let exponent = u32::try_from(attempts.saturating_sub(1))
        .unwrap_or(0)
        .min(16);
    policy
        .base_backoff
        .saturating_mul(1u32 << exponent)
        .min(policy.max_backoff)
}

/// Records the delivery intent of a challenge in the caller's transaction.
pub(crate) async fn enqueue(
    tx: &mut Transaction<'_, Postgres>,
    challenge: Uuid,
    purpose: Purpose,
    recipient: &EmailAddress,
    code: &Code,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO mail_deliveries (challenge_id, purpose, recipient, code)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(challenge)
    .bind(purpose.label())
    .bind(recipient.as_str())
    .bind(code.expose())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// A row this worker holds under `token`.
#[derive(Debug)]
pub struct Claimed {
    pub(crate) token: Uuid,
    pub(crate) attempts: i32,
    pub(crate) claim: Claim,
    pub message: Option<Message>,
    pub(crate) challenge: Uuid,
}

/// Claims up to `policy.batch` due rows and commits the claim (attempt counted, lease set).
pub async fn claim(pool: &PgPool, policy: &DeliveryPolicy) -> Result<Vec<Claimed>, sqlx::Error> {
    let token = Uuid::now_v7();
    let rows = sqlx::query(
        "WITH due AS (
             SELECT challenge_id FROM mail_deliveries
              WHERE state = 'pending' AND next_attempt_at <= now()
              ORDER BY next_attempt_at
              LIMIT $1
                FOR UPDATE SKIP LOCKED)
         UPDATE mail_deliveries d
            SET attempts = d.attempts + 1,
                next_attempt_at = now() + make_interval(secs => $2),
                lease_token = $3
           FROM due, email_challenges c
          WHERE d.challenge_id = due.challenge_id AND c.id = d.challenge_id
      RETURNING d.challenge_id, d.purpose, d.recipient, d.code, d.attempts, c.expires_at,
                c.consumed_at IS NOT NULL AS consumed, c.expires_at <= now() AS expired",
    )
    .bind(policy.batch)
    .bind(policy.lease.as_secs_f64())
    .bind(token)
    .fetch_all(pool)
    .await?;
    rows.iter()
        .map(|row| {
            let challenge: Uuid = row.try_get("challenge_id")?;
            let claim = decide_claim(row.try_get("consumed")?, row.try_get("expired")?);
            let purpose: String = row.try_get("purpose")?;
            let recipient: String = row.try_get("recipient")?;
            let code: Option<String> = row.try_get("code")?;
            let expires_at: OffsetDateTime = row.try_get("expires_at")?;
            // A row the schema allows but this version cannot read is failed, never guessed.
            let message = match (
                Purpose::from_label(&purpose),
                EmailAddress::parse(&recipient),
                code.as_deref().and_then(Code::parse),
            ) {
                (Some(purpose), Some(to), Some(code)) => Some(Message {
                    cancellation: None,
                    delivery: challenge,
                    to,
                    code,
                    purpose,
                    expires_at,
                }),
                _ => None,
            };
            Ok(Claimed {
                token,
                attempts: row.try_get("attempts")?,
                claim,
                message,
                challenge,
            })
        })
        .collect()
}

/// Final admission immediately before transport I/O. Re-check the DB clock, the challenge and
/// the lease after scheduling the task. Pin the exact wire payload before the first network
/// call: a timeout or a crash after that call cannot permit a different payload on replay.
/// No external I/O occurs while a row lock/transaction is held.
enum Admission {
    Send,
    Stale,
    Cancel,
    Fail,
}

async fn admit_send(
    pool: &PgPool,
    row: &Claimed,
    fingerprint: Option<[u8; 32]>,
    maximum: i32,
) -> Result<Admission, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE mail_deliveries d
            SET payload_fingerprint = COALESCE(d.payload_fingerprint, $3)
           FROM email_challenges c
          WHERE d.challenge_id = $1 AND d.lease_token = $2 AND d.state = 'pending'
            AND c.id = d.challenge_id AND d.next_attempt_at > clock_timestamp()
      RETURNING c.consumed_at IS NOT NULL OR c.expires_at <= clock_timestamp() AS ended,
                d.attempts <= $4 AND (d.payload_fingerprint IS NOT DISTINCT FROM $3) AS allowed",
    )
    .bind(row.challenge)
    .bind(row.token)
    .bind(fingerprint.as_ref().map(|digest| digest.as_slice()))
    .bind(maximum)
    .fetch_optional(pool)
    .await?;
    let Some(result) = result else {
        return Ok(Admission::Stale);
    };
    if result.try_get("ended")? {
        Ok(Admission::Cancel)
    } else if result.try_get("allowed")? {
        Ok(Admission::Send)
    } else {
        Ok(Admission::Fail)
    }
}

/// Terminal states. Each clears the code and the lease in the same statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Final {
    Sent,
    Failed(Option<Failure>),
    Cancelled,
}

/// `false`: the lease was lost (another claim owns the row now); nothing was written.
pub async fn finish(pool: &PgPool, claimed: &Claimed, outcome: Final) -> Result<bool, sqlx::Error> {
    let (state, error, status) = match outcome {
        Final::Sent => ("sent", None, None),
        Final::Failed(failure) => (
            "failed",
            Some(failure.map_or("permanent", Failure::label)),
            failure.and_then(Failure::status),
        ),
        Final::Cancelled => ("cancelled", Some("expired"), None),
    };
    let updated = sqlx::query(
        "UPDATE mail_deliveries
            SET state = $3, code = NULL, payload_fingerprint = NULL, lease_token = NULL, finished_at = now(),
                last_error = COALESCE($4, last_error), last_status = COALESCE($5, last_status)
          WHERE challenge_id = $1 AND lease_token = $2 AND state = 'pending'",
    )
    .bind(claimed.challenge)
    .bind(claimed.token)
    .bind(state)
    .bind(error)
    .bind(status.map(|s| s as i16))
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub(crate) async fn reschedule(
    pool: &PgPool,
    claimed: &Claimed,
    after: Duration,
    failure: Failure,
) -> Result<bool, sqlx::Error> {
    let updated = sqlx::query(
        "UPDATE mail_deliveries d
            SET next_attempt_at = now() + make_interval(secs => LEAST($3::float8,
                    GREATEST(0, EXTRACT(epoch FROM c.expires_at - now())::float8))),
                lease_token = NULL, last_error = $4, last_status = $5
           FROM email_challenges c
          WHERE d.challenge_id = $1 AND d.lease_token = $2 AND d.state = 'pending'
            AND d.challenge_id = c.id",
    )
    .bind(claimed.challenge)
    .bind(claimed.token)
    .bind(after.as_secs_f64())
    .bind(failure.label())
    .bind(failure.status().map(|s| s as i16))
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

/// Queue health for readiness and operators. Counts only; no address or code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backlog {
    pub pending: i64,
    pub oldest_pending_seconds: Option<i64>,
    pub failed_last_hour: i64,
}

pub async fn backlog(pool: &PgPool) -> Result<Backlog, sqlx::Error> {
    let row = sqlx::query(
        "SELECT count(*) FILTER (WHERE state = 'pending') AS pending,
                EXTRACT(EPOCH FROM now() - min(created_at) FILTER (WHERE state = 'pending'))::bigint
                    AS oldest,
                count(*) FILTER (WHERE state = 'failed' AND finished_at > now() - interval '1 hour')
                    AS failed
           FROM mail_deliveries",
    )
    .fetch_one(pool)
    .await?;
    Ok(Backlog {
        pending: row.try_get("pending")?,
        oldest_pending_seconds: row.try_get("oldest")?,
        failed_last_hour: row.try_get("failed")?,
    })
}

/// Sends due codes until `shutdown` turns true. Owns no request path: a slow or failing relay
/// never delays a contract call.
pub struct Worker {
    keys: crate::factor_keys::FactorKeys,
    pool: PgPool,
    transport: Transport,
    policy: DeliveryPolicy,
    wake: Arc<Notify>,
}

impl Worker {
    pub fn with_factor_keys(mut self, keys: crate::factor_keys::FactorKeys) -> Self {
        self.keys = keys;
        self
    }
    pub fn new(
        pool: PgPool,
        transport: Transport,
        policy: DeliveryPolicy,
        wake: Arc<Notify>,
    ) -> Self {
        Self {
            keys: Default::default(),
            pool,
            transport,
            policy,
            wake,
        }
    }

    /// Claims and sends one batch. Returns how many rows were claimed.
    pub async fn run_once(&self) -> Result<usize, sqlx::Error> {
        let batch = claim(&self.pool, &self.policy).await?;
        let claimed = batch.len();
        let mut sends = JoinSet::new();
        for row in batch {
            let pool = self.pool.clone();
            let transport = self.transport.clone();
            let policy = self.policy;
            sends.spawn(async move { deliver(&pool, &transport, &policy, row).await });
        }
        while let Some(joined) = sends.join_next().await {
            if let Ok(Err(_)) = joined {
                // The outcome could not be recorded; the lease expires and the row is retried.
                tracing::warn!("delivery outcome not recorded; the code will be retried");
            }
        }
        Ok(claimed + self.notice().await?)
    }

    // Claim one notice independently of the OTP queue. Reclaim after a crashed worker using
    // the same provider idempotency key. No challenge, code or sign-in URL is persisted here.
    async fn notice(&self) -> Result<usize, sqlx::Error> {
        if !sqlx::query_scalar::<_, bool>("SELECT to_regclass('security_notices') IS NOT NULL")
            .fetch_one(&self.pool)
            .await?
        {
            return Ok(0);
        }
        let lease = Uuid::now_v7();
        let Some(row) = sqlx::query(
            "WITH due AS (SELECT id FROM security_notices
             WHERE finished_at IS NULL AND due_at<=clock_timestamp() ORDER BY due_at LIMIT 1
             FOR UPDATE SKIP LOCKED)
             UPDATE security_notices n SET lease=$1,attempts=attempts+1,
             first_attempt_at=COALESCE(first_attempt_at,CASE WHEN attempts=0 THEN clock_timestamp() ELSE created_at END),
             due_at=clock_timestamp()+make_interval(secs=>$2)
             FROM due WHERE due.id=n.id RETURNING n.id,n.event,n.address,n.attempts,n.first_attempt_at",
        )
        .bind(lease)
        .bind(self.policy.lease.as_secs_f64())
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(0);
        };
        let id = row.try_get("id")?;
        let attempts = row.try_get("attempts")?;
        let event = crate::mail::SecurityEvent::parse(row.try_get("event")?)
            .ok_or(sqlx::Error::RowNotFound)?;
        // Only mail carrying a cancellation link needs this interlock.
        // Recheck the lease after claim. Do not take an account lock here:
        // close holds it before trying to suppress the notice.
        let mut handoff = None;
        let mut cancellation = None;
        if matches!(
            event,
            crate::mail::SecurityEvent::Requested | crate::mail::SecurityEvent::Reminder
        ) {
            let mut tx = self.pool.begin().await?;
            let Some(notice) = sqlx::query(
                "SELECT n.recovery_id,n.recovery_version,n.recovery_origin,
                        r.account_id,r.cancel_hash,
                        n.event='recovery_requested' OR COALESCE(
                            r.requested_at + interval '168 hours' > clock_timestamp(),false
                        ) AS timely
                 FROM security_notices n LEFT JOIN factor_recoveries r ON r.id=n.recovery_id
                 WHERE n.id=$1 AND n.lease=$2 AND n.finished_at IS NULL
                   AND n.due_at>clock_timestamp() FOR UPDATE OF n",
            )
            .bind(id)
            .bind(lease)
            .fetch_optional(&mut *tx)
            .await?
            else {
                return Ok(1);
            };
            if !notice.try_get::<bool, _>("timely")? {
                sqlx::query("UPDATE security_notices SET finished_at=clock_timestamp(),lease=NULL,delivered=false WHERE id=$1")
                    .bind(id).execute(&mut *tx).await?;
                tx.commit().await?;
                return Ok(1);
            }
            let key = self
                .keys
                .cancellation(
                    notice.try_get("recovery_version")?,
                    notice.try_get("recovery_id")?,
                )
                .ok_or(sqlx::Error::RowNotFound)?;
            // Reusing a version with different key bytes would otherwise silently
            // deliver an unusable cancellation link. Leave the claim recoverable.
            // An initial notification is still owed if the request already closed.
            if let Some(owner) = notice.try_get::<Option<Uuid>, _>("account_id")?
                && !key.matches_in_domain(
                    crate::factor_keys::CANCEL_DOMAIN,
                    owner.as_bytes(),
                    notice.try_get("cancel_hash")?,
                )
            {
                return Err(sqlx::Error::Protocol("recovery notice key mismatch".into()));
            }
            cancellation = Some((notice.try_get("recovery_origin")?, key));
            handoff = Some(tx);
        }
        let msg = Message {
            cancellation,
            delivery: id,
            purpose: Purpose::Notice(event),
            to: EmailAddress::parse(row.try_get("address")?).ok_or(sqlx::Error::RowNotFound)?,
            // The shared transport's code slot is ignored by both notice renderers.
            code: Code::parse("000000").expect("six digits"),
            // Day-six mail can spend days in the outbox before its first
            // handoff. The provider idempotency window starts at that attempt.
            expires_at: row.try_get::<OffsetDateTime, _>("first_attempt_at")?
                + time::Duration::hours(23),
        };
        let result = self.transport.send(&msg).await;
        let (done, delay) =
            match decide_outcome(attempts, result, &self.policy, jitter(&self.policy)) {
                Outcome::Sent => (Some(true), 0.0),
                Outcome::Failed => (Some(false), 0.0),
                Outcome::Retry { after } => (None, after.as_secs_f64()),
            };
        let finish = sqlx::query(
            "UPDATE security_notices SET delivered=$3,lease=NULL,
             due_at=clock_timestamp()+make_interval(secs=>$4),
             finished_at=CASE WHEN $3::boolean IS NULL THEN NULL ELSE clock_timestamp() END
             WHERE id=$1 AND lease=$2",
        )
        .bind(id)
        .bind(lease)
        .bind(done)
        .bind(delay);
        if let Some(mut tx) = handoff {
            finish.execute(&mut *tx).await?;
            tx.commit().await?;
        } else {
            finish.execute(&self.pool).await?;
        }
        Ok(1)
    }

    /// The loop of `serve`. On shutdown it stops claiming, lets the batch in flight finish
    /// (bounded by the transport timeout) and returns; rows it did not finish are retried by
    /// any process after their lease.
    pub async fn run(self, mut shutdown: watch::Receiver<bool>) {
        tracing::info!(
            transport = self.transport.label(),
            "mail delivery worker started"
        );
        let mut idle_backoff = self.policy.poll_interval;
        loop {
            if *shutdown.borrow() {
                break;
            }
            match self.run_once().await {
                Ok(claimed) if claimed > 0 => {
                    idle_backoff = self.policy.poll_interval;
                    continue;
                }
                Ok(_) => idle_backoff = self.policy.poll_interval,
                Err(_) => {
                    tracing::warn!("mail delivery worker cannot reach the database");
                    idle_backoff = (idle_backoff * 2).min(Duration::from_secs(30));
                }
            }
            tokio::select! {
                () = self.wake.notified() => {}
                () = tokio::time::sleep(idle_backoff) => {}
                _ = shutdown.changed() => {}
            }
        }
        tracing::info!("mail delivery worker stopped");
    }
}

fn jitter(policy: &DeliveryPolicy) -> Duration {
    let mut raw = [0u8; 4];
    if random(&mut raw).is_err() {
        return Duration::ZERO;
    }
    let millis = policy.base_backoff.as_millis().max(1) as u64;
    Duration::from_millis(u64::from(u32::from_le_bytes(raw)) % millis)
}

async fn deliver(
    pool: &PgPool,
    transport: &Transport,
    policy: &DeliveryPolicy,
    row: Claimed,
) -> Result<(), sqlx::Error> {
    let delivery = row.challenge.simple();
    let Some(message) = row.message.as_ref() else {
        tracing::error!(%delivery, "unreadable delivery row failed without sending");
        finish(pool, &row, Final::Failed(None)).await?;
        return Ok(());
    };
    if row.claim == Claim::Cancel {
        finish(pool, &row, Final::Cancelled).await?;
        tracing::info!(%delivery, "code not sent: its challenge is used or expired");
        return Ok(());
    }
    match admit_send(
        pool,
        &row,
        transport.payload_fingerprint(message),
        policy.max_attempts,
    )
    .await?
    {
        Admission::Stale => return Ok(()),
        Admission::Cancel => {
            finish(pool, &row, Final::Cancelled).await?;
            return Ok(());
        }
        Admission::Fail => {
            finish(
                pool,
                &row,
                Final::Failed(Some(Failure::Permanent { status: None })),
            )
            .await?;
            tracing::warn!(%delivery, "send withheld: exhausted attempts or changed payload");
            return Ok(());
        }
        Admission::Send => {}
    }
    let result = transport.send(message).await;
    let recorded = match decide_outcome(row.attempts, result, policy, jitter(policy)) {
        Outcome::Sent => {
            let kept = finish(pool, &row, Final::Sent).await?;
            tracing::info!(%delivery, attempts = row.attempts, transport = transport.label(), "transport accepted delivery");
            kept
        }
        Outcome::Retry { after } => {
            let failure = result.err().unwrap_or(Failure::Transient { status: None });
            tracing::warn!(
                %delivery,
                attempts = row.attempts,
                failure = failure.label(),
                status = ?failure.status(),
                retry_in_seconds = after.as_secs(),
                "code delivery failed; retrying"
            );
            reschedule(pool, &row, after, failure).await?
        }
        Outcome::Failed => {
            let failure = result.err();
            tracing::error!(
                %delivery,
                attempts = row.attempts,
                failure = failure.map_or("unknown", Failure::label),
                status = ?failure.and_then(Failure::status),
                "code delivery failed permanently"
            );
            finish(pool, &row, Final::Failed(failure)).await?
        }
    };
    if !recorded {
        tracing::warn!(%delivery, "delivery lease was lost; another claim owns the outcome");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn used_or_expired_codes_are_never_sent() {
        assert_eq!(decide_claim(false, false), Claim::Send);
        assert_eq!(decide_claim(true, false), Claim::Cancel);
        assert_eq!(decide_claim(false, true), Claim::Cancel);
        assert_eq!(decide_claim(true, true), Claim::Cancel);
    }

    #[test]
    fn provider_delay_is_a_floor_but_never_extends_the_attempt_budget() {
        let policy = DeliveryPolicy::default();
        for floor in [Duration::ZERO, Duration::from_secs(12), Duration::MAX] {
            let failure = Failure::ProviderRetry {
                status: 429,
                after: floor,
            };
            assert_eq!(
                decide_outcome(1, Err(failure), &policy, Duration::ZERO),
                Outcome::Retry {
                    after: policy.base_backoff.max(floor)
                }
            );
            assert_eq!(
                decide_outcome(policy.max_attempts, Err(failure), &policy, Duration::ZERO),
                Outcome::Failed
            );
        }
    }

    /// Every attempt count up to past the bound × every failure category: the delivery ends on
    /// success, on a permanent refusal or on the last attempt, and otherwise waits a bounded,
    /// non-decreasing time.
    #[test]
    fn outcomes_are_bounded_and_backoff_grows_to_its_cap() {
        let policy = DeliveryPolicy::default();
        let failures = [
            Failure::Timeout,
            Failure::Connect,
            Failure::Tls,
            Failure::Configuration,
            Failure::Transient { status: Some(451) },
            Failure::Permanent { status: Some(550) },
        ];
        let mut previous = Duration::ZERO;
        for attempts in 1..=policy.max_attempts + 2 {
            assert_eq!(
                decide_outcome(attempts, Ok(()), &policy, Duration::ZERO),
                Outcome::Sent
            );
            let wait = backoff(attempts, &policy);
            assert!(wait >= previous && wait <= policy.max_backoff, "{attempts}");
            previous = wait;
            for failure in failures {
                let outcome = decide_outcome(attempts, Err(failure), &policy, Duration::MAX);
                match outcome {
                    Outcome::Failed => {
                        assert!(failure.is_permanent() || attempts >= policy.max_attempts)
                    }
                    Outcome::Retry { after } => {
                        assert!(!failure.is_permanent() && attempts < policy.max_attempts);
                        assert!(after <= policy.max_backoff + policy.base_backoff);
                        assert!(after >= wait);
                    }
                    Outcome::Sent => panic!("a failure is never sent"),
                }
            }
        }
        assert_eq!(backoff(1, &policy), Duration::from_secs(5));
        assert_eq!(backoff(2, &policy), Duration::from_secs(10));
        assert_eq!(backoff(10, &policy), Duration::from_secs(60));
        assert_eq!(backoff(i32::MAX, &policy), Duration::from_secs(60));
        // The whole retry schedule fits well inside a code's 10-minute lifetime.
        let total: Duration = (1..policy.max_attempts)
            .map(|n| backoff(n, &policy) + policy.base_backoff)
            .sum();
        assert!(total < Duration::from_secs(300), "{total:?}");
    }
}
