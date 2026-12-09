//! Explicit epoch activation and isolated Web Push worker. HTTPS routes require qualification.

use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;

use sqlx::PgPool;
use time::OffsetDateTime;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::sync::watch;
use tokio::task::JoinSet;
use uuid::Uuid;

use super::Epoch;
use super::bindings::{KeyWindow, Push, Refusal};
use super::protocol::Keys;
use super::queue::{
    self, Authority, Call, Delivery, Outcome, Permit, RetryReason, SignalAuthority, Transport,
};
use super::transport::{EndpointPolicy, KillSwitch, Provider, VERIFIED_ROUTES};

const GLOBAL_LIMIT: usize = 8;
const MAX_CONFIG_BYTES: u64 = 16 * 1024;
const FIXTURE_CONTACT: &str = "mailto:web-push@example.invalid";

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
    kill_file: Option<PathBuf>,
    contact: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Slot {
    id: String,
    public: Vec<u8>,
    private_pkcs8: Option<Vec<u8>>,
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

pub struct Worker {
    pub push: Arc<Push>,
    authority: Arc<SocketAuthority>,
    transport: Arc<dyn Transport>,
    kill: KillSwitch,
}

impl Worker {
    pub fn from_env(database: &str) -> Result<Option<Self>, &'static str> {
        let local = std::env::var_os("VINK_WEB_PUSH_FAKE_CONFIG");
        let verified = std::env::var_os("VINK_WEB_PUSH_CONFIG");
        let (path, fixture) = match (local, verified) {
            (None, None) => return Ok(None),
            (Some(path), None) => (path, true),
            (None, Some(path)) => (path, false),
            (Some(_), Some(_)) => return Err("choose one Web Push configuration"),
        };
        if !fixture && VERIFIED_ROUTES.is_empty() {
            return Err("no qualified Web Push provider routes");
        }
        if fixture {
            let url = url::Url::parse(database)
                .map_err(|_| "Web Push fixture needs loopback PostgreSQL")?;
            if !matches!(url.host_str(), Some("127.0.0.1" | "[::1]")) {
                return Err("Web Push fixture needs loopback PostgreSQL");
            }
        }
        let config = std::fs::File::open(path).map_err(|_| "cannot open Web Push configuration")?;
        let info = config
            .metadata()
            .map_err(|_| "cannot inspect Web Push configuration")?;
        if !info.is_file()
            || info.permissions().mode() & 0o077 != 0
            || info.len() > MAX_CONFIG_BYTES
        {
            return Err("Web Push configuration must be a private, bounded regular file");
        }
        let mut bytes = Vec::new();
        config
            .take(MAX_CONFIG_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "cannot read Web Push configuration")?;
        if bytes.len() as u64 > MAX_CONFIG_BYTES {
            return Err("Web Push configuration is too large");
        }
        let mut file: File =
            serde_json::from_slice(&bytes).map_err(|_| "invalid Web Push configuration")?;
        if fixture != file.environment.starts_with("local-")
            || !file.authority_socket.is_absolute()
            || file
                .kill_file
                .as_ref()
                .is_some_and(|path| !path.is_absolute())
            || (!fixture && file.kill_file.is_none())
        {
            return Err("invalid Web Push environment or control paths");
        }
        let policy = if fixture {
            EndpointPolicy::Fixture
        } else {
            let (_, hosts) = VERIFIED_ROUTES
                .iter()
                .find(|(environment, hosts)| *environment == file.environment && !hosts.is_empty())
                .ok_or("no qualified Web Push provider route for this environment")?;
            EndpointPolicy::Verified(hosts)
        };
        let epoch = Epoch::new(file.environment, file.epoch, file.activated_at)
            .ok_or("invalid Web Push epoch")?;
        let current_private = file.current.private_pkcs8.take();
        let retiring_private = file
            .retiring
            .as_mut()
            .and_then(|slot| slot.private_pkcs8.take());
        let mut push = Push::new(
            epoch,
            &file.custody_key,
            file.current.into(),
            file.retiring.map(Into::into),
        )
        .ok_or("invalid Web Push key windows")?;
        push.endpoint_policy = policy;
        let kill = KillSwitch(file.kill_file);
        let transport: Arc<dyn Transport> = match current_private {
            None if fixture && retiring_private.is_none() => Arc::new(FakeTransport),
            Some(private) => {
                let retiring = match (&push.retiring, retiring_private.as_deref()) {
                    (None, None) => None,
                    (Some(window), Some(secret)) => Some((window, secret)),
                    _ => return Err("missing or unexpected retiring Web Push signing key"),
                };
                let contact = file
                    .contact
                    .or_else(|| fixture.then(|| FIXTURE_CONTACT.into()))
                    .ok_or("missing Web Push contact")?;
                let keys = Keys::new((&push.current, &private), retiring, contact)
                    .ok_or("invalid Web Push signing keys or contact")?;
                Arc::new(
                    Provider::new(keys, policy, kill.clone())
                        .ok_or("invalid Web Push TLS settings")?,
                )
            }
            None => return Err("missing current Web Push signing key"),
        };
        Ok(Some(Self {
            push: Arc::new(push),
            authority: Arc::new(SocketAuthority {
                path: file.authority_socket,
                uid: file.authority_uid,
            }),
            transport,
            kill,
        }))
    }

    pub async fn run(self, pool: PgPool, mut stopped: watch::Receiver<bool>) {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(1));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut tasks = JoinSet::new();
        let mut next_observation = OffsetDateTime::now_utc();
        while !*stopped.borrow() {
            tokio::select! {
                _ = interval.tick() => {}
                _ = stopped.changed() => break,
            }
            let now = OffsetDateTime::now_utc();
            while tasks.try_join_next().is_some() {}
            if now >= next_observation {
                next_observation = now + time::Duration::seconds(30);
                if queue::observe(&pool, &self.push, now).await.is_err() {
                    tracing::warn!("Web Push queue observation unavailable");
                }
            }
            if self.kill.paused() {
                continue;
            }
            match queue::fan_out(&pool, &self.push, now).await {
                Ok(_) => {}
                Err(Refusal::Recovering) => continue,
                Err(_) => {
                    tracing::warn!("Web Push fan-out unavailable");
                    continue;
                }
            }
            while tasks.len() < GLOBAL_LIMIT && !*stopped.borrow() && !self.kill.paused() {
                let Ok(Some(claim)) =
                    queue::claim(&pool, &self.push, OffsetDateTime::now_utc()).await
                else {
                    break;
                };
                let pool = pool.clone();
                let push = self.push.clone();
                let authority = self.authority.clone();
                let transport = self.transport.clone();
                let kill = self.kill.clone();
                tasks.spawn(async move {
                    let guarded = GuardedTransport {
                        inner: transport.as_ref(),
                        kill: &kill,
                    };
                    let result = queue::dispatch(
                        &pool,
                        &push,
                        authority.as_ref(),
                        &guarded,
                        &claim,
                        OffsetDateTime::now_utc,
                    )
                    .await;
                    if result.is_err() {
                        tracing::debug!("Web Push dispatch unavailable");
                    }
                });
            }
        }
        tasks.shutdown().await;
        pool.close().await;
    }
}

struct GuardedTransport<'a> {
    inner: &'a dyn Transport,
    kill: &'a KillSwitch,
}

impl Transport for GuardedTransport<'_> {
    fn send<'a>(&'a self, delivery: Delivery<'a>) -> Call<'a, Outcome> {
        if self.kill.paused() {
            Box::pin(std::future::ready(RetryReason::Paused.into()))
        } else {
            self.inner.send(delivery)
        }
    }
}

/// An explicit operator activation, after replay has ended. Restart never runs this step.
pub async fn activate(pool: &PgPool, push: &Push) -> Result<(), Refusal> {
    let epoch = push.epoch();
    let mut tx = pool.begin().await?;
    let (recovering, revision, changed, now) =
        sqlx::query_as::<_, (bool, i64, OffsetDateTime, OffsetDateTime)>(
            "SELECT recovering, epoch, changed_at, clock_timestamp()
             FROM recovery_state WHERE singleton FOR UPDATE",
        )
        .fetch_one(&mut *tx)
        .await?;
    if recovering || epoch.activated_at > now || (revision > 0 && epoch.activated_at < changed) {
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
    if pinned.iter().any(|key| !push.sending_key(key)) {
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
    if old.is_some_and(|(id, closes)| id != push.current.id && push.current.opens < closes) {
        return Err(Refusal::KeyVersion);
    }
    for slot in std::iter::once(&push.current).chain(push.retiring.as_ref()) {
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
    .bind(&push.current.id)
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() != 1 {
        return Err(Refusal::Recovering);
    }
    tx.commit().await?;
    Ok(())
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
            RetryReason::ServerError.into()
        } else {
            Outcome::AcceptedByProvider
        };
        Box::pin(std::future::ready(result))
    }
}
