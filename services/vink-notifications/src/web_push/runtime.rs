//! Explicit local-only fixture activation. No Web Push network transport is linked.

use std::path::PathBuf;
use std::sync::Arc;

use sqlx::PgPool;
use time::OffsetDateTime;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::sync::watch;
use uuid::Uuid;

use super::Epoch;
use super::bindings::{KeyWindow, Push, Refusal};
use super::queue::{self, Authority, Call, Delivery, Outcome, Permit, SignalAuthority, Transport};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    environment: String,
    epoch: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    activated_at: OffsetDateTime,
    custody_key: [u8; 32],
    current: Slot,
    retiring: Option<Slot>,
    authority_socket: PathBuf,
    authority_uid: u32,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Slot {
    id: String,
    public: Vec<u8>,
    #[serde(with = "time::serde::rfc3339")]
    opens: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    closes: OffsetDateTime,
}

impl From<Slot> for KeyWindow {
    fn from(slot: Slot) -> Self {
        Self {
            id: slot.id,
            public: slot.public,
            opens: slot.opens,
            closes: slot.closes,
        }
    }
}

pub struct Fixture {
    pub push: Arc<Push>,
    authority: SocketAuthority,
}

impl Fixture {
    pub fn from_env(database: &str) -> Result<Option<Self>, &'static str> {
        let Some(path) = std::env::var_os("VINK_WEB_PUSH_FAKE_CONFIG") else {
            return Ok(None);
        };
        let url =
            url::Url::parse(database).map_err(|_| "Web Push fixture needs loopback PostgreSQL")?;
        if !matches!(url.host_str(), Some("127.0.0.1" | "[::1]")) {
            return Err("Web Push fixture needs loopback PostgreSQL");
        }
        let file = std::fs::read(path).map_err(|_| "cannot read Web Push fixture configuration")?;
        let file: File =
            serde_json::from_slice(&file).map_err(|_| "invalid Web Push fixture configuration")?;
        if !file.environment.starts_with("local-") || !file.authority_socket.is_absolute() {
            return Err(
                "Web Push fixture needs a local- environment and an absolute authority socket",
            );
        }
        let epoch = Epoch::new(file.environment, file.epoch, file.activated_at)
            .ok_or("invalid Web Push fixture epoch")?;
        let push = Push::new(
            epoch,
            &file.custody_key,
            file.current.into(),
            file.retiring.map(Into::into),
        )
        .ok_or("invalid Web Push fixture key windows")?;
        Ok(Some(Self {
            push: Arc::new(push),
            authority: SocketAuthority {
                path: file.authority_socket,
                uid: file.authority_uid,
            },
        }))
    }

    /// An explicit operator activation, after replay has ended. Restart never runs this step.
    pub async fn activate(&self, pool: &PgPool) -> Result<(), Refusal> {
        let epoch = self.push.epoch();
        let mut tx = pool.begin().await?;
        let (recovering, revision, changed, now) =
            sqlx::query_as::<_, (bool, i64, OffsetDateTime, OffsetDateTime)>(
                "SELECT recovering, epoch, changed_at, clock_timestamp()
                 FROM recovery_state WHERE singleton FOR UPDATE",
            )
            .fetch_one(&mut *tx)
            .await?;
        if recovering || epoch.activated_at > now || (revision > 0 && epoch.activated_at < changed)
        {
            return Err(Refusal::Recovering);
        }
        let pinned: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT key_id FROM web_push_bindings
             WHERE environment = $1 AND epoch = $2 AND expires_at > $3",
        )
        .bind(&epoch.environment)
        .bind(epoch.id)
        .bind(now)
        .fetch_all(&mut *tx)
        .await?;
        if pinned.iter().any(|key| !self.push.sending_key(key)) {
            return Err(Refusal::KeyVersion);
        }
        let old: Option<(String, OffsetDateTime)> = sqlx::query_as(
            "SELECT k.key_id, k.closes_at FROM web_push_epoch e JOIN web_push_key_windows k
               ON k.environment = e.environment AND k.key_id = e.admission_key
             WHERE e.environment = $1",
        )
        .bind(&epoch.environment)
        .fetch_optional(&mut *tx)
        .await?;
        if old.is_some_and(|(id, closes)| {
            id != self.push.current.id && self.push.current.opens < closes
        }) {
            return Err(Refusal::KeyVersion);
        }
        for slot in std::iter::once(&self.push.current).chain(self.push.retiring.as_ref()) {
            sqlx::query(
                "INSERT INTO web_push_key_windows (environment, key_id, public_key, opens_at, closes_at)
                 VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
            )
            .bind(&epoch.environment).bind(&slot.id).bind(&slot.public).bind(slot.opens).bind(slot.closes)
            .execute(&mut *tx).await?;
            let admitted: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT FROM web_push_key_windows
                 WHERE environment = $1 AND key_id = $2 AND public_key = $3 AND opens_at = $4 AND closes_at = $5)",
            )
            .bind(&epoch.environment).bind(&slot.id).bind(&slot.public).bind(slot.opens).bind(slot.closes)
            .fetch_one(&mut *tx).await?;
            if !admitted {
                return Err(Refusal::KeyVersion);
            }
        }
        let result = sqlx::query(
            "INSERT INTO web_push_epoch (environment, epoch, activated_at, recovery_epoch, admission_key)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (environment) DO UPDATE SET epoch = EXCLUDED.epoch,
                 activated_at = EXCLUDED.activated_at, recovery_epoch = EXCLUDED.recovery_epoch,
                 admission_key = EXCLUDED.admission_key
             WHERE (web_push_epoch.epoch <> EXCLUDED.epoch
                        AND web_push_epoch.activated_at < EXCLUDED.activated_at)
                OR (web_push_epoch.epoch = EXCLUDED.epoch
                        AND web_push_epoch.activated_at = EXCLUDED.activated_at
                        AND web_push_epoch.recovery_epoch = EXCLUDED.recovery_epoch)",
        )
        .bind(&epoch.environment)
        .bind(epoch.id)
        .bind(epoch.activated_at)
        .bind(revision)
        .bind(&self.push.current.id)
        .execute(&mut *tx)
        .await?;
        if result.rows_affected() != 1 {
            return Err(Refusal::Recovering);
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn run(self, pool: PgPool, mut stopped: watch::Receiver<bool>) {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(1));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = interval.tick() => {}
                _ = stopped.changed() => return,
            }
            let now = OffsetDateTime::now_utc();
            match queue::fan_out(&pool, &self.push, now).await {
                Ok(_) => {}
                Err(Refusal::Recovering) => continue,
                Err(_) => {
                    tracing::warn!("local Web Push fan-out unavailable");
                    continue;
                }
            }
            for _ in 0..8 {
                if *stopped.borrow() {
                    return;
                }
                match queue::claim(&pool, &self.push, OffsetDateTime::now_utc()).await {
                    Ok(Some(claim)) => {
                        if queue::dispatch(
                            &pool,
                            &self.push,
                            &self.authority,
                            &FakeTransport,
                            &claim,
                            OffsetDateTime::now_utc,
                        )
                        .await
                        .is_err()
                        {
                            break;
                        }
                    }
                    Ok(None) | Err(_) => break,
                }
            }
        }
    }
}

struct SocketAuthority {
    path: PathBuf,
    uid: u32,
}

impl Authority for SocketAuthority {
    fn check<'a>(&'a self, signal: &'a SignalAuthority) -> Call<'a, Permit> {
        Box::pin(async move { self.exchange(signal).await.unwrap_or(Permit::Unavailable) })
    }
}

impl SocketAuthority {
    async fn exchange(&self, signal: &SignalAuthority) -> Option<Permit> {
        let payload = serde_json::to_vec(signal).ok()?;
        if payload.len() > 4096 {
            return Some(Permit::SignalDenied);
        }
        let mut stream = UnixStream::connect(&self.path).await.ok()?;
        if stream.peer_cred().ok()?.uid() != self.uid {
            return None;
        }
        stream.write_u32(payload.len() as u32).await.ok()?;
        stream.write_all(&payload).await.ok()?;
        Some(match stream.read_u8().await.ok()? {
            1 => Permit::Allowed,
            2 => Permit::SignalDenied,
            3 => Permit::BindingDenied,
            _ => Permit::Unavailable,
        })
    }
}

/// Delivers no network traffic. Process tests observe the persisted terminal attempt.
struct FakeTransport;

impl Transport for FakeTransport {
    fn send<'a>(&'a self, delivery: Delivery<'a>) -> Call<'a, Outcome> {
        let result = if delivery
            .subscription
            .endpoint
            .starts_with("https://retry.invalid/")
        {
            Outcome::Retry
        } else {
            Outcome::Accepted
        };
        Box::pin(std::future::ready(result))
    }
}
