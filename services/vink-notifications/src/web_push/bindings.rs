//! Installation and command fences for the private Gateway RPC.

use ring::{
    aead::{self, Aad, LessSafeKey, Nonce, UnboundKey},
    agreement, hmac,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::{Epoch, transport::EndpointPolicy};

const MAX_DEVICES: i64 = 8;
const TAG_HORIZON: Duration = Duration::days(30);
const COMMAND_HORIZON: Duration = Duration::days(7);

pub struct KeyWindow {
    pub id: String,
    pub public: Vec<u8>,
    pub opens: OffsetDateTime,
    pub closes: OffsetDateTime,
}

impl KeyWindow {
    fn valid(&self) -> bool {
        bounded_token(&self.id, 64)
            && valid_point(&self.public)
            && self.closes > self.opens
            && self.closes - self.opens <= Duration::days(28)
    }
}

/// Configuration is supplied by the operator, independently of the database snapshot.
pub struct Push {
    pub(super) epoch: Epoch,
    seal: LessSafeKey,
    tags: hmac::Key,
    pub(super) endpoint_policy: EndpointPolicy,
    pub(super) current: KeyWindow,
    pub(super) retiring: Option<KeyWindow>,
}

impl Push {
    pub fn new(
        epoch: Epoch,
        custody_key: &[u8; 32],
        current: KeyWindow,
        retiring: Option<KeyWindow>,
    ) -> Option<Self> {
        if !current.valid()
            || retiring.as_ref().is_some_and(|key| {
                !key.valid()
                    || key.id == current.id
                    || key.public == current.public
                    || key.closes > current.opens
            })
        {
            return None;
        }
        let root = hmac::Key::new(hmac::HMAC_SHA256, custody_key);
        let seal_key = hmac::sign(&root, b"vink:web-push:v1:seal");
        let tag_key = hmac::sign(&root, b"vink:web-push:v1:tags");
        Some(Self {
            epoch,
            endpoint_policy: EndpointPolicy::Fixture,
            seal: LessSafeKey::new(UnboundKey::new(&aead::AES_256_GCM, seal_key.as_ref()).ok()?),
            tags: hmac::Key::new(hmac::HMAC_SHA256, tag_key.as_ref()),
            current,
            retiring,
        })
    }

    pub fn epoch(&self) -> &Epoch {
        &self.epoch
    }

    pub(super) fn sending_key(&self, id: &str) -> bool {
        self.current.id == id || self.retiring.as_ref().is_some_and(|key| key.id == id)
    }

    pub(super) fn topic(&self, generation: Uuid, group: Uuid) -> String {
        let tag = self.digest(b"topic", &[generation.as_bytes(), group.as_bytes()]);
        tag[..16].iter().map(|byte| format!("{byte:02x}")).collect()
    }

    async fn admission(
        &self,
        tx: &mut Tx<'_>,
        now: OffsetDateTime,
    ) -> Result<Option<&KeyWindow>, sqlx::Error> {
        let active: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM web_push_epoch e JOIN web_push_key_windows k
               ON k.environment = e.environment AND k.key_id = e.admission_key
             WHERE e.environment = $1 AND e.admission_key = $2 AND k.public_key = $3
               AND k.opens_at = $4 AND k.closes_at = $5 AND k.opens_at <= $6 AND k.closes_at > $6",
        )
        .bind(&self.epoch.environment)
        .bind(&self.current.id)
        .bind(&self.current.public)
        .bind(self.current.opens)
        .bind(self.current.closes)
        .bind(now)
        .fetch_optional(&mut **tx)
        .await?;
        Ok(active.map(|_| &self.current))
    }

    fn digest(&self, purpose: &[u8], fields: &[&[u8]]) -> Vec<u8> {
        let mut mac = hmac::Context::with_key(&self.tags);
        mac.update(purpose);
        mac.update(self.epoch.environment.as_bytes());
        for field in fields {
            mac.update(&(field.len() as u64).to_be_bytes());
            mac.update(field);
        }
        mac.sign().as_ref().to_vec()
    }

    fn seal(&self, generation: Uuid, payload: &[u8]) -> Result<Vec<u8>, Refusal> {
        let mut nonce = [0; 12];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| Refusal::Unavailable)?;
        let mut encrypted = payload.to_vec();
        self.seal
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(generation.as_bytes()),
                &mut encrypted,
            )
            .map_err(|_| Refusal::Unavailable)?;
        Ok([nonce.as_slice(), &encrypted].concat())
    }

    pub(super) fn open(
        &self,
        generation: Uuid,
        encrypted: Vec<u8>,
    ) -> Result<Subscription, Refusal> {
        let (nonce, payload) = encrypted.split_at_checked(12).ok_or(Refusal::Unavailable)?;
        let mut payload = payload.to_vec();
        let plain = self
            .seal
            .open_in_place(
                Nonce::try_assume_unique_for_key(nonce).map_err(|_| Refusal::Unavailable)?,
                Aad::from(generation.as_bytes()),
                &mut payload,
            )
            .map_err(|_| Refusal::Unavailable)?;
        serde_json::from_slice(plain).map_err(|_| Refusal::Unavailable)
    }
}

fn valid_point(key: &[u8]) -> bool {
    if key.len() != 65 || key.first() != Some(&4) {
        return false;
    }
    agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &SystemRandom::new())
        .and_then(|private| {
            agreement::agree_ephemeral(
                private,
                &agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, key),
                |_| (),
            )
        })
        .is_ok()
}

fn bounded_token(value: &str, length: usize) -> bool {
    !value.is_empty()
        && value.len() <= length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
}

/// Authority asserted by the authenticated Gateway, never taken from the Product request body.
pub struct Scope {
    pub recipient: Uuid,
    pub installation: Uuid,
    pub session_fence: String,
    pub session_expires: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
pub struct Subscription {
    pub endpoint: String,
    pub p256dh: Vec<u8>,
    pub auth: Vec<u8>,
    pub expires_at: Option<OffsetDateTime>,
    pub key_id: String,
}

impl Subscription {
    fn validate(&mut self, now: OffsetDateTime, policy: EndpointPolicy) -> Result<(), Refusal> {
        self.endpoint = policy
            .endpoint(&self.endpoint)
            .ok_or(Refusal::SubscriptionConflict)?
            .into();
        if !valid_point(&self.p256dh)
            || self.auth.len() != 16
            || self.expires_at.is_some_and(|expiry| expiry <= now)
        {
            return Err(Refusal::SubscriptionConflict);
        }
        Ok(())
    }
}

pub struct Command {
    pub key: String,
    pub expected_revision: Uuid,
    pub expected_generation: Option<Uuid>,
    pub action: Action,
}

pub enum Action {
    Register(Subscription),
    Replace(Subscription),
    Revoke,
}

#[derive(sqlx::FromRow)]
pub(super) struct StoredBinding {
    pub(super) generation: Uuid,
    recipient: Uuid,
    epoch: Uuid,
    session_fence: String,
    endpoint_tag: Vec<u8>,
    expires_at: OffsetDateTime,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Binding {
    pub generation: Uuid,
    pub active: bool,
    pub expires_at: Option<OffsetDateTime>,
}

pub struct Config<'a> {
    pub recovering: bool,
    pub admission: Option<&'a KeyWindow>,
    pub revision: Uuid,
    pub binding: Option<Binding>,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Refusal {
    Authority,
    NotFound,
    Changed,
    KeyVersion,
    SubscriptionConflict,
    KeyReused,
    Quota,
    Recovering,
    Unavailable,
    ScopeMismatch,
}

impl From<sqlx::Error> for Refusal {
    fn from(error: sqlx::Error) -> Self {
        tracing::warn!(
            error = crate::store::error_class(&error),
            "Web Push store unavailable"
        );
        Self::Unavailable
    }
}

type Tx<'a> = Transaction<'a, Postgres>;

pub(super) async fn fence(tx: &mut Tx<'_>, epoch: &Epoch) -> Result<(), Refusal> {
    if super::active_epoch(tx, epoch).await? {
        Ok(())
    } else {
        Err(Refusal::Recovering)
    }
}

fn session_ref(scope: &Scope) -> Option<(Uuid, i64)> {
    let (session, tail) = scope.session_fence.split_once('.')?;
    let (version, expiry) = tail.split_once('.')?;
    let session = Uuid::try_parse(session).ok()?;
    if session.is_nil() || expiry.parse::<i64>().ok()? != scope.session_expires.unix_timestamp() {
        return None;
    }
    let version = version.parse::<i64>().ok().filter(|number| *number >= 0)?;
    Some((session, version))
}

async fn lock_session(tx: &mut Tx<'_>, environment: &str, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1 || ':' || $2, 938))")
        .bind(environment)
        .bind(id.to_string())
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn ensure_session(tx: &mut Tx<'_>, epoch: &Epoch, scope: &Scope) -> Result<(), Refusal> {
    let (id, _) = session_ref(scope).ok_or(Refusal::Authority)?;
    lock_session(tx, &epoch.environment, id).await?;
    let denied: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM web_push_revoked_sessions WHERE environment = $1 AND session_id = $2)",
    )
    .bind(&epoch.environment).bind(id).fetch_one(&mut **tx).await?;
    if denied {
        return Err(Refusal::Authority);
    }
    Ok(())
}

fn check_scope(scope: &Scope, now: OffsetDateTime) -> Result<(), Refusal> {
    if session_ref(scope).is_none()
        || scope.installation.is_nil()
        || scope.recipient.is_nil()
        || scope.session_expires <= now
        || scope.session_fence.is_empty()
        || scope.session_fence.len() > 192
        || !scope
            .session_fence
            .bytes()
            .all(|byte| byte.is_ascii_graphic())
    {
        return Err(Refusal::Authority);
    }
    Ok(())
}

pub async fn config<'a>(
    pool: &PgPool,
    push: &'a Push,
    scope: &Scope,
    now: OffsetDateTime,
) -> Result<Config<'a>, Refusal> {
    check_scope(scope, now)?;
    let mut tx = pool.begin().await?;
    match fence(&mut tx, &push.epoch).await {
        Ok(()) => {}
        Err(Refusal::Recovering) => {
            return Ok(Config {
                recovering: true,
                admission: None,
                revision: Uuid::nil(),
                binding: None,
            });
        }
        Err(error) => return Err(error),
    }
    ensure_session(&mut tx, &push.epoch, scope).await?;
    let revision: Option<Uuid> = sqlx::query_scalar(
        "SELECT revision FROM web_push_installations
         WHERE environment = $1 AND installation = $2 FOR SHARE",
    )
    .bind(&push.epoch.environment)
    .bind(scope.installation)
    .fetch_optional(&mut *tx)
    .await?;
    let binding = read_binding(&mut tx, &push.epoch, scope.installation).await?;
    let binding = binding
        .filter(|binding| owns(binding, &push.epoch, scope) && binding.expires_at > now)
        .map(|binding| Binding {
            generation: binding.generation,
            active: true,
            expires_at: Some(binding.expires_at),
        });
    Ok(Config {
        recovering: false,
        admission: push.admission(&mut tx, now).await?,
        revision: revision.unwrap_or_default(),
        binding,
    })
}

fn owns(binding: &StoredBinding, epoch: &Epoch, scope: &Scope) -> bool {
    binding.recipient == scope.recipient
        && binding.session_fence == scope.session_fence
        && binding.epoch == epoch.id
}

pub(super) async fn read_binding(
    tx: &mut Tx<'_>,
    epoch: &Epoch,
    installation: Uuid,
) -> Result<Option<StoredBinding>, sqlx::Error> {
    sqlx::query_as(
        "SELECT generation, recipient, epoch, session_fence, endpoint_tag, expires_at
         FROM web_push_bindings WHERE environment = $1 AND installation = $2",
    )
    .bind(&epoch.environment)
    .bind(installation)
    .fetch_optional(&mut **tx)
    .await
}

pub(super) async fn install_fence(
    tx: &mut Tx<'_>,
    epoch: &Epoch,
    installation: Uuid,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query(
        "INSERT INTO web_push_installations (environment, installation, revision)
         VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(&epoch.environment)
    .bind(installation)
    .bind(Uuid::nil())
    .execute(&mut **tx)
    .await?;
    sqlx::query_scalar(
        "SELECT revision FROM web_push_installations
         WHERE environment = $1 AND installation = $2 FOR UPDATE",
    )
    .bind(&epoch.environment)
    .bind(installation)
    .fetch_one(&mut **tx)
    .await
}

pub(super) async fn retire(
    tx: &mut Tx<'_>,
    epoch: &Epoch,
    binding: &StoredBinding,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM web_push_bindings WHERE generation = $1")
        .bind(binding.generation)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "UPDATE web_push_endpoint_tags SET expires_at = $3
         WHERE environment = $1 AND tag = $2 AND expires_at IS NULL",
    )
    .bind(&epoch.environment)
    .bind(&binding.endpoint_tag)
    .bind(now + TAG_HORIZON)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Receipt {
    fingerprint: Vec<u8>,
    result_revision: Uuid,
    result_generation: Uuid,
    result_active: bool,
    result_expiry: Option<OffsetDateTime>,
}

pub async fn command(
    pool: &PgPool,
    push: &Push,
    scope: &Scope,
    mut command: Command,
    clock: impl Fn() -> OffsetDateTime,
) -> Result<Binding, Refusal> {
    let now = clock();
    check_scope(scope, now)?;
    if command.key.is_empty()
        || command.key.len() > 128
        || !command.key.bytes().all(|byte| matches!(byte, b' '..=b'~'))
    {
        return Err(Refusal::ScopeMismatch);
    }

    let operation: &[u8] = match &command.action {
        Action::Register(_) => b"register",
        Action::Replace(_) => b"replace",
        Action::Revoke => b"revoke",
    };
    let payload = match &mut command.action {
        Action::Register(subscription) | Action::Replace(subscription) => {
            subscription.validate(now, push.endpoint_policy)?;
            serde_json::to_vec(subscription).map_err(|_| Refusal::Unavailable)?
        }
        Action::Revoke => Vec::new(),
    };

    let epoch = &push.epoch;
    let command_scope = push.digest(
        b"command-scope",
        &[
            epoch.id.as_bytes(),
            scope.installation.as_bytes(),
            scope.recipient.as_bytes(),
            scope.session_fence.as_bytes(),
        ],
    );
    let expected = command.expected_generation.unwrap_or_default();
    let fingerprint = push.digest(
        b"command-request",
        &[operation, expected.as_bytes(), &payload],
    );

    let mut tx = pool.begin().await?;
    fence(&mut tx, epoch).await?;
    ensure_session(&mut tx, epoch, scope).await?;
    let revision = install_fence(&mut tx, epoch, scope.installation).await?;
    let stored = read_binding(&mut tx, epoch, scope.installation).await?;
    let receipt: Option<Receipt> = sqlx::query_as(
        "SELECT fingerprint, result_revision, result_generation, result_active, result_expiry
         FROM web_push_commands WHERE command_scope = $1 AND command_key = $2 AND expires_at > $3",
    )
    .bind(&command_scope)
    .bind(&command.key)
    .bind(now)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(receipt) = receipt {
        if receipt.fingerprint != fingerprint {
            return Err(Refusal::KeyReused);
        }
        let current = if receipt.result_active {
            stored.as_ref().is_some_and(|binding| {
                owns(binding, epoch, scope)
                    && binding.generation == receipt.result_generation
                    && binding.expires_at > now
            })
        } else {
            stored.is_none()
        };
        if current && receipt.result_revision == revision {
            return Ok(Binding {
                generation: receipt.result_generation,
                active: receipt.result_active,
                expires_at: receipt.result_expiry,
            });
        }
        return Err(Refusal::Changed);
    }

    let applicable = stored
        .as_ref()
        .filter(|binding| owns(binding, epoch, scope) && binding.expires_at > now);
    match &command.action {
        Action::Register(_) if command.expected_generation.is_some() => {
            return Err(Refusal::ScopeMismatch);
        }
        Action::Register(_) if applicable.is_some() => return Err(Refusal::Changed),
        Action::Register(_)
            if stored
                .as_ref()
                .is_some_and(|binding| binding.epoch == epoch.id && binding.expires_at > now) =>
        {
            return Err(Refusal::NotFound);
        }
        Action::Register(_) => {}
        _ if applicable.is_none() => return Err(Refusal::NotFound),
        _ if applicable.map(|binding| binding.generation) != command.expected_generation => {
            return Err(Refusal::Changed);
        }
        _ => {}
    }
    if revision != command.expected_revision {
        return Err(Refusal::Changed);
    }

    let next_revision = Uuid::now_v7();
    let result =
        if let Action::Register(subscription) | Action::Replace(subscription) = &command.action {
            let key = push
                .admission(&mut tx, now)
                .await?
                .ok_or(Refusal::Unavailable)?;
            if key.id != subscription.key_id {
                return Err(Refusal::KeyVersion);
            }
            let tag = push.digest(b"endpoint", &[subscription.endpoint.as_bytes()]);
            let available = sqlx::query(
                "INSERT INTO web_push_endpoint_tags (environment, tag) VALUES ($1, $2)
             ON CONFLICT (environment, tag) DO UPDATE SET expires_at = NULL
             WHERE web_push_endpoint_tags.expires_at <= $3",
            )
            .bind(&epoch.environment)
            .bind(&tag)
            .bind(now)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if available == 0 {
                return Err(Refusal::SubscriptionConflict);
            }

            if let Some(binding) = &stored {
                retire(&mut tx, epoch, binding, now).await?;
            }
            create_binding(&mut tx, push, scope, &tag, &payload, subscription, now).await?
        } else {
            let binding = applicable.ok_or(Refusal::NotFound)?;
            retire(&mut tx, epoch, binding, now).await?;
            Binding {
                generation: binding.generation,
                active: false,
                expires_at: None,
            }
        };
    advance_fence(&mut tx, epoch, scope.installation, next_revision).await?;
    sqlx::query(
        "INSERT INTO web_push_commands
             (command_scope, command_key, fingerprint, result_revision, result_generation,
              result_active, result_expiry, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (command_scope, command_key) DO UPDATE SET
             fingerprint = EXCLUDED.fingerprint, result_revision = EXCLUDED.result_revision,
             result_generation = EXCLUDED.result_generation, result_active = EXCLUDED.result_active,
             result_expiry = EXCLUDED.result_expiry, expires_at = EXCLUDED.expires_at",
    )
    .bind(command_scope)
    .bind(&command.key)
    .bind(fingerprint)
    .bind(next_revision)
    .bind(result.generation)
    .bind(result.active)
    .bind(result.expires_at)
    .bind(now + COMMAND_HORIZON)
    .execute(&mut *tx)
    .await?;
    if result.active {
        // A lock wait or the transaction work itself can cross the admission boundary.
        // Roll back the new generation, endpoint tag and command receipt together.
        let commit_at = clock();
        check_scope(scope, commit_at)?;
        if push.admission(&mut tx, commit_at).await?.is_none() {
            return Err(Refusal::Unavailable);
        }
    }
    tx.commit().await?;
    Ok(result)
}

async fn create_binding(
    tx: &mut Tx<'_>,
    push: &Push,
    scope: &Scope,
    tag: &[u8],
    payload: &[u8],
    subscription: &Subscription,
    now: OffsetDateTime,
) -> Result<Binding, Refusal> {
    let epoch = &push.epoch;
    let generation = Uuid::now_v7();
    let expires_at = subscription
        .expires_at
        .unwrap_or(scope.session_expires)
        .min(scope.session_expires);
    sqlx::query(
        "INSERT INTO inboxes (recipient, created_at, updated_at) VALUES ($1, $2, $2)
         ON CONFLICT DO NOTHING",
    )
    .bind(scope.recipient)
    .bind(now)
    .execute(&mut **tx)
    .await?;
    let sequence: i64 =
        sqlx::query_scalar("SELECT last_seq FROM inboxes WHERE recipient = $1 FOR UPDATE")
            .bind(scope.recipient)
            .fetch_one(&mut **tx)
            .await?;
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM web_push_bindings
         WHERE environment = $1 AND epoch = $2 AND recipient = $3 AND expires_at > $4",
    )
    .bind(&epoch.environment)
    .bind(epoch.id)
    .bind(scope.recipient)
    .bind(now)
    .fetch_one(&mut **tx)
    .await?;
    if count >= MAX_DEVICES {
        return Err(Refusal::Quota);
    }
    sqlx::query(
        "INSERT INTO web_push_bindings
             (generation, environment, epoch, installation, recipient, session_fence,
              endpoint_tag, sealed_subscription, key_id, activated_at, activation_seq, expires_at, session_id, standing_version)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(generation)
    .bind(&epoch.environment)
    .bind(epoch.id)
    .bind(scope.installation)
    .bind(scope.recipient)
    .bind(&scope.session_fence)
    .bind(tag)
    .bind(push.seal(generation, payload)?)
    .bind(&subscription.key_id)
    .bind(now)
    .bind(sequence)
    .bind(expires_at)
    .bind(session_ref(scope).ok_or(Refusal::Authority)?.0)
    .bind(session_ref(scope).ok_or(Refusal::Authority)?.1)
    .execute(&mut **tx)
    .await?;
    Ok(Binding {
        generation,
        active: true,
        expires_at: Some(expires_at),
    })
}

pub(super) async fn advance_fence(
    tx: &mut Tx<'_>,
    epoch: &Epoch,
    installation: Uuid,
    next_revision: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE web_push_installations SET revision = $3
         WHERE environment = $1 AND installation = $2",
    )
    .bind(&epoch.environment)
    .bind(installation)
    .bind(next_revision)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Applies the App's committed standing/deletion fence to older grants only.
pub(crate) async fn invalidate_recipient(
    tx: &mut Tx<'_>,
    recipient: Uuid,
    version: i64,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "WITH locks AS MATERIALIZED (
            SELECT i.environment, i.installation FROM web_push_installations i
            JOIN web_push_bindings b USING (environment, installation)
            WHERE b.recipient = $1 AND b.standing_version < $2
            ORDER BY i.environment, i.installation FOR UPDATE OF i
        ), retired AS (
            DELETE FROM web_push_bindings b USING locks
            WHERE b.environment = locks.environment AND b.installation = locks.installation
              AND b.recipient = $1 AND b.standing_version < $2
            RETURNING b.environment, b.endpoint_tag, b.installation
        ), tagged AS (
            UPDATE web_push_endpoint_tags e SET expires_at = $3
            FROM retired r WHERE e.environment = r.environment AND e.tag = r.endpoint_tag
              AND e.expires_at IS NULL
        )
        UPDATE web_push_installations i SET revision = $4 FROM retired r
        WHERE i.environment = r.environment AND i.installation = r.installation",
    )
    .bind(recipient)
    .bind(version)
    .bind(now + TAG_HORIZON)
    .bind(Uuid::now_v7())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(crate) async fn purge_expired(
    pool: &PgPool,
    now: OffsetDateTime,
    limit: i64,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "WITH batch AS (
            SELECT generation FROM web_push_bindings WHERE expires_at <= $1
            ORDER BY expires_at LIMIT $2 FOR UPDATE SKIP LOCKED
        ), retired AS (
            DELETE FROM web_push_bindings b USING batch WHERE b.generation = batch.generation
            RETURNING b.environment, b.endpoint_tag, b.expires_at
        )
        UPDATE web_push_endpoint_tags e SET expires_at = r.expires_at + interval '30 days'
        FROM retired r WHERE e.environment = r.environment AND e.tag = r.endpoint_tag
          AND e.expires_at IS NULL",
    )
    .bind(now)
    .bind(limit)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Fence every binding of the verified App session before logout or replacement is acknowledged.
pub async fn deny_session(
    pool: &PgPool,
    push: &Push,
    session_id: Uuid,
    expires: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<(), Refusal> {
    let epoch = &push.epoch;
    let mut tx = pool.begin().await?;
    lock_session(&mut tx, &epoch.environment, session_id).await?;
    sqlx::query(
        "INSERT INTO web_push_revoked_sessions (environment, session_id, expires_at)
         VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(&epoch.environment)
    .bind(session_id)
    .bind(expires)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "WITH locks AS MATERIALIZED (
            SELECT i.installation FROM web_push_installations i
            JOIN web_push_bindings b USING (environment, installation)
            WHERE b.environment = $1 AND b.session_id = $2
            ORDER BY i.installation FOR UPDATE OF i
        ), retired AS (
            DELETE FROM web_push_bindings b USING locks
            WHERE b.environment = $1 AND b.session_id = $2 AND b.installation = locks.installation
            RETURNING b.endpoint_tag, b.installation
        ), tagged AS (
            UPDATE web_push_endpoint_tags e SET expires_at = $3
            FROM retired r WHERE e.environment = $1 AND e.tag = r.endpoint_tag AND e.expires_at IS NULL
        )
        UPDATE web_push_installations i SET revision = $4 FROM retired r
        WHERE i.environment = $1 AND i.installation = r.installation",
    )
    .bind(&epoch.environment).bind(session_id).bind(now + TAG_HORIZON).bind(Uuid::now_v7())
    .execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}
