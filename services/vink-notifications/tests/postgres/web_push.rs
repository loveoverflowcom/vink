//! Ingest obligations through the Notifications router on scratch PostgreSQL.

use std::sync::Arc;
use std::time::Instant;

use time::Duration;
use vink_notifications::web_push::Epoch;

use super::*;

const ENVIRONMENT: &str = "fixture";

async fn setup(pool: &PgPool) -> Arc<Epoch> {
    let activated_at = T0 - Duration::minutes(1);
    let id = id(0x11);
    sqlx::query(
        "INSERT INTO web_push_epoch (environment, epoch, activated_at) VALUES ($1, $2, $3)",
    )
    .bind(ENVIRONMENT)
    .bind(id)
    .bind(activated_at)
    .execute(pool)
    .await
    .unwrap();
    Arc::new(Epoch::new(ENVIRONMENT.into(), id, activated_at).unwrap())
}

fn ingest_socket(pool: &PgPool, epoch: Arc<Epoch>) -> Router {
    router(
        NotificationState::new(pool.clone(), Scope::Ingest, Some(CALLER))
            .with_push_epoch(epoch)
            .with_clock(Arc::new(|| T0)),
    )
}

async fn deliver(app: &Router, event: &str) -> Value {
    let envelope: Value = serde_json::from_str(event).unwrap();
    let request = Request::post("/v1/ingest")
        .header("content-type", "application/json")
        .extension(ConnectInfo(Peer { uid: Some(CALLER) }))
        .body(Body::from(
            json!({ "events": [{ "event_id": envelope["event_id"], "envelope": event }] })
                .to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let result: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    result["results"][0]["status"].clone()
}

async fn intents(pool: &PgPool) -> Vec<(Uuid, i64)> {
    sqlx::query_as(
        "SELECT recipient, count(*) FROM web_push_intents GROUP BY recipient ORDER BY recipient",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn push_intents_follow_each_recipients_committed_signal(pool: PgPool) {
    let app = ingest_socket(&pool, setup(&pool).await);
    let (a, b) = (id(0x0a), id(0x0b));
    let (actor, work, root, comment) = (id(1), id(2), id(3), id(4));
    let first = reply(event_id(), actor, vec![a], work, root, comment, T0);
    let second = reply(event_id(), actor, vec![a, b], work, root, comment, T0);
    assert_eq!(deliver(&app, &first).await, "applied");
    assert_eq!(deliver(&app, &second).await, "applied");
    assert_eq!(deliver(&app, &second).await, "already_applied");
    let mut mismatch: Value = serde_json::from_str(&second).unwrap();
    mismatch["actor_id"] = id(5).to_string().into();
    assert_eq!(deliver(&app, &sign(mismatch)).await, "payload_mismatch");
    assert_eq!(intents(&pool).await, vec![(a, 1), (b, 1)]);
    assert_eq!(badge(&pool, a, T0).await, 1);
    assert_eq!(badge(&pool, b, T0).await, 1);
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn a_failed_intent_rolls_back_both_inboxes_and_the_receipt(pool: PgPool) {
    let app = ingest_socket(&pool, setup(&pool).await);
    let (a, b) = (id(0x0a), id(0x0b));
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "ALTER TABLE web_push_intents ADD CHECK (recipient <> '{b}'::uuid)"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let event = reply(event_id(), id(1), vec![a, b], id(2), id(3), id(4), T0);
    assert_eq!(deliver(&app, &event).await, "transient_unavailable");
    assert!(intents(&pool).await.is_empty());
    assert_eq!(badge(&pool, a, T0).await, 0);
    assert_eq!(badge(&pool, b, T0).await, 0);
    let receipts: i64 = sqlx::query_scalar("SELECT count(*) FROM ingestion_receipts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(receipts, 0);
    sqlx::query("ALTER TABLE web_push_intents DROP CONSTRAINT web_push_intents_recipient_check")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(deliver(&app, &event).await, "applied");
    assert_eq!(intents(&pool).await, vec![(a, 1), (b, 1)]);
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn disabled_recovery_and_pre_activation_events_leave_the_inbox_available(pool: PgPool) {
    let epoch = setup(&pool).await;
    let app = ingest_socket(&pool, epoch);
    let owner = id(0x0a);
    let older = T0 - Duration::minutes(2);
    let event = root(event_id(), id(1), owner, id(2), id(3), 2, older);
    assert_eq!(deliver(&app, &event).await, "applied");
    store::set_recovery(&pool, true, "fixture restore")
        .await
        .unwrap();
    let event = root(event_id(), id(1), owner, id(4), id(5), 2, T0);
    assert_eq!(deliver(&app, &event).await, "applied");
    store::set_recovery(&pool, false, "fixture replay")
        .await
        .unwrap();
    let event = root(event_id(), id(1), owner, id(6), id(7), 2, T0);
    assert_eq!(
        send(&pool, &event, T0).await,
        (IngestStatus::Applied, Some(Effect::Signal))
    );
    assert_eq!(badge(&pool, owner, T0).await, 3);
    assert!(intents(&pool).await.is_empty());
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn measure_intent_ingest_and_backlog(pool: PgPool) {
    const EVENTS: u128 = 128;
    let app = ingest_socket(&pool, setup(&pool).await);
    let (a, b) = (id(0x0a), id(0x0b));
    let events: Vec<_> = (0..EVENTS)
        .map(|n| {
            reply(
                event_id(),
                id(1),
                vec![a, b],
                id(2),
                id(3),
                Uuid::from_u128(256 + n),
                T0,
            )
        })
        .collect();
    let mut elapsed = Vec::new();
    for event in events {
        let started = Instant::now();
        assert_eq!(deliver(&app, &event).await, "applied");
        elapsed.push(started.elapsed());
    }
    elapsed.sort_unstable();
    let backlog: i64 =
        sqlx::query_scalar("SELECT count(*) FROM web_push_intents WHERE fanned_at IS NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(backlog, (EVENTS * 2) as i64);
    let counts = intents(&pool).await;
    assert_eq!(counts, vec![(a, EVENTS as i64), (b, EVENTS as i64)]);
    println!(
        "#938 local PG: {EVENTS} sequential private RPC ingests, p50 {:?}, p95 {:?},          pending intents {backlog}, counts per synthetic recipient [{}, {}]",
        elapsed[elapsed.len() / 2],
        elapsed[elapsed.len() * 95 / 100],
        counts[0].1,
        counts[1].1,
    );
}

use prost::Message;
use vink_notifications::proto::{common_pb, inbox_pb as push_pb};
use vink_notifications::web_push::{bindings, queue};

fn public_point() -> Vec<u8> {
    ring::agreement::EphemeralPrivateKey::generate(
        &ring::agreement::ECDH_P256,
        &ring::rand::SystemRandom::new(),
    )
    .unwrap()
    .compute_public_key()
    .unwrap()
    .as_ref()
    .to_vec()
}

fn window(name: &str, opens: OffsetDateTime, closes: OffsetDateTime) -> bindings::KeyWindow {
    bindings::KeyWindow {
        id: name.into(),
        public: public_point(),
        opens,
        closes,
    }
}

fn fixture_epoch() -> Epoch {
    Epoch::new(ENVIRONMENT.into(), id(0x11), T0 - Duration::minutes(1)).unwrap()
}

async fn admit_key(pool: &PgPool, key: &bindings::KeyWindow) {
    sqlx::query(
        "INSERT INTO web_push_key_windows (environment, key_id, public_key, opens_at, closes_at)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(ENVIRONMENT)
    .bind(&key.id)
    .bind(&key.public)
    .bind(key.opens)
    .bind(key.closes)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("UPDATE web_push_epoch SET admission_key = $2 WHERE environment = $1")
        .bind(ENVIRONMENT)
        .bind(&key.id)
        .execute(pool)
        .await
        .unwrap();
}

async fn fixture_push(pool: &PgPool) -> bindings::Push {
    let key = window("current", T0 - Duration::hours(1), T0 + Duration::hours(1));
    admit_key(pool, &key).await;
    bindings::Push::new(fixture_epoch(), &[7; 32], key, None).unwrap()
}

fn scope(owner: u8, installation: u8, session: u8) -> bindings::Scope {
    let expires = T0 + Duration::days(60);
    bindings::Scope {
        recipient: id(owner),
        installation: id(installation),
        session_fence: format!("{}.0.{}", id(session), expires.unix_timestamp()),
        session_expires: expires,
    }
}

fn scope_pb(scope: &bindings::Scope) -> push_pb::WebPushAuthority {
    push_pb::WebPushAuthority {
        environment: ENVIRONMENT.into(),
        installation_ref: scope.installation.to_string(),
        session_fence_ref: scope.session_fence.clone(),
    }
}

fn subscription(suffix: &str, key_id: &str) -> bindings::Subscription {
    bindings::Subscription {
        endpoint: format!("https://fixture.invalid/{suffix}"),
        p256dh: public_point(),
        auth: vec![3; 16],
        expires_at: None,
        key_id: key_id.into(),
    }
}

fn subscription_pb(sub: bindings::Subscription) -> push_pb::WebPushSubscription {
    push_pb::WebPushSubscription {
        endpoint: sub.endpoint,
        p256dh: sub.p256dh,
        auth: sub.auth,
        expires_at_rfc3339: None,
        vapid_key_version: sub.key_id,
    }
}

async fn push_message<M: Message>(
    router: &Router,
    scope: &bindings::Scope,
    method: &str,
    operation: &str,
    request: M,
) -> (StatusCode, Vec<u8>) {
    let request = Request::builder()
        .method(method)
        .uri(format!("/v1/inboxes/{}/push/{operation}", scope.recipient))
        .header("accept", "application/protobuf")
        .header("content-type", "application/protobuf")
        .extension(ConnectInfo(Peer { uid: Some(CALLER) }))
        .body(Body::from(request.encode_to_vec()))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.headers()["cache-control"], "no-store");
    (
        response.status(),
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
}

async fn push_config(router: &Router, scope: &bindings::Scope) -> push_pb::WebPushConfig {
    let config = push_pb::WebPushConfigRequest {
        contract_version: 1,
        authority: Some(scope_pb(scope)),
    };
    let (status, bytes) = push_message(router, scope, "POST", "config", config).await;
    assert_eq!(status, StatusCode::OK);
    push_pb::WebPushConfig::decode(bytes.as_slice()).unwrap()
}

async fn register(
    pool: &PgPool,
    push: &bindings::Push,
    scope: &bindings::Scope,
    endpoint: &str,
    key: &str,
    now: OffsetDateTime,
) -> Result<bindings::Binding, bindings::Refusal> {
    let revision = bindings::config(pool, push, scope, now).await?.revision;
    bindings::command(
        pool,
        push,
        scope,
        bindings::Command {
            key: endpoint.into(),
            expected_revision: revision,
            expected_generation: None,
            action: bindings::Action::Register(subscription(endpoint, key)),
        },
        || now,
    )
    .await
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn push_private_rpc_serializes_exact_retry_and_hides_foreign_binding(pool: PgPool) {
    setup(&pool).await;
    let push = Arc::new(fixture_push(&pool).await);
    let router = router(
        NotificationState::new(pool.clone(), Scope::Inbox, Some(CALLER))
            .with_clock(Arc::new(|| T0))
            .with_push(push),
    );
    let a = scope(0xa1, 0x21, 0x31);
    let b = scope(0xa2, 0x21, 0x32);
    let config = push_config(&router, &a).await;
    let request = push_pb::WebPushRegisterRequest {
        command: Some(push_pb::WebPushCommand {
            contract_version: 1,
            command_key: "two-tabs".into(),
            authority: Some(scope_pb(&a)),
            expected_installation_revision: config.installation_revision,
            expected_binding_generation: None,
        }),
        subscription: Some(subscription_pb(subscription("device-1", "current"))),
    };
    let (left, right) = tokio::join!(
        push_message(&router, &a, "POST", "register", request.clone()),
        push_message(&router, &a, "POST", "register", request),
    );
    assert_eq!(left, right);
    assert_eq!(left.0, StatusCode::OK);
    let binding = push_pb::WebPushBinding::decode(left.1.as_slice()).unwrap();
    let current = push_config(&router, &a).await;
    assert_eq!(current.binding, Some(binding.clone()));
    let foreign = push_config(&router, &b).await;
    assert!(foreign.binding.is_none());
    let revoke = push_pb::WebPushRevokeRequest {
        command: Some(push_pb::WebPushCommand {
            contract_version: 1,
            command_key: "revoke".into(),
            authority: Some(scope_pb(&b)),
            expected_installation_revision: foreign.installation_revision,
            expected_binding_generation: Some(binding.generation.clone()),
        }),
    };
    let (status, error) = push_message(&router, &b, "POST", "revoke", revoke.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        common_pb::ErrorEnvelope::decode(error.as_slice())
            .unwrap()
            .error
            .unwrap()
            .code,
        "push_binding_not_found"
    );
    let mut revoke = revoke;
    let command = revoke.command.as_mut().unwrap();
    command.authority = Some(scope_pb(&a));
    command.expected_installation_revision = current.installation_revision;
    let first = push_message(&router, &a, "POST", "revoke", revoke.clone()).await;
    assert_eq!(first.0, StatusCode::OK);
    assert_eq!(
        first,
        push_message(&router, &a, "POST", "revoke", revoke).await
    );
    let stored: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM web_push_bindings),
                (SELECT count(*) FROM web_push_endpoint_tags WHERE expires_at IS NOT NULL)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, (0, 1));
}

struct FixtureAuthority;
impl queue::Authority for FixtureAuthority {
    fn check<'a>(&'a self, _: &'a queue::SignalAuthority) -> queue::Call<'a, queue::Permit> {
        Box::pin(std::future::ready(queue::Permit::Allowed))
    }
}

struct Fake {
    outcome: queue::Outcome,
    handed_off: std::sync::Mutex<Vec<(String, u32)>>,
}

impl queue::Transport for Fake {
    fn send<'a>(&'a self, attempt: queue::Delivery<'a>) -> queue::Call<'a, queue::Outcome> {
        assert_eq!(attempt.payload, br#"{"v":1}"#);
        assert_eq!(attempt.topic.len(), 32);
        assert!(attempt.topic.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_eq!(attempt.key_id, attempt.subscription.key_id);
        self.handed_off
            .lock()
            .unwrap()
            .push((attempt.key_id.into(), attempt.ttl_seconds));
        Box::pin(std::future::ready(self.outcome))
    }
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
#[ignore = "measurement: use a dedicated scratch PostgreSQL cluster with --ignored --nocapture"]
async fn web_push_ingest_and_queue_budget(pool: PgPool) {
    const SAMPLE: u8 = 100;
    let epoch = setup(&pool).await;
    let push = fixture_push(&pool).await;
    for n in 1..=SAMPLE {
        register(
            &pool,
            &push,
            &scope(n, n, n),
            &format!("budget-{n}"),
            "current",
            T0 - Duration::seconds(1),
        )
        .await
        .unwrap();
    }
    let transport = Fake {
        outcome: queue::Outcome::AcceptedByProvider,
        handed_off: Default::default(),
    };
    for (offset, mode) in [(SAMPLE, None), (0, Some(&epoch))] {
        let events = (1..=SAMPLE)
            .map(|n| {
                let event = event_id();
                (
                    event,
                    root(event, id(250), id(n + offset), id(251), id(252), 2, T0),
                )
            })
            .collect();
        let before_wal = budget::wal_lsn(&pool).await;
        let started = Instant::now();
        let (elapsed, latencies) = budget::drive(&pool, events, mode).await;
        let wal = budget::wal_bytes(&pool, &before_wal).await;
        let label = if mode.is_some() {
            "Web Push on"
        } else {
            "Web Push off"
        };
        budget::report(label, elapsed, &latencies, wal);
        let clock = || T0 + Duration::try_from(started.elapsed()).unwrap();
        let mut fanned = 0;
        loop {
            let count = queue::fan_out(&pool, &push, clock()).await.unwrap();
            if count == 0 {
                break;
            }
            fanned += count;
        }
        let mut ages = Vec::new();
        while let Some(claim) = queue::claim(&pool, &push, clock()).await.unwrap() {
            assert!(
                queue::dispatch(&pool, &push, &FixtureAuthority, &transport, &claim, clock)
                    .await
                    .unwrap()
            );
            ages.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        let expected = if mode.is_some() { SAMPLE.into() } else { 0 };
        assert_eq!(fanned, expected);
        assert_eq!(ages.len() as u64, expected);
        if let Some(oldest) = ages.last() {
            println!(
                "{label}: {} fake accepts, queue age p50 {:.1} ms, max {oldest:.1} ms",
                ages.len(),
                ages[ages.len() / 2]
            );
        } else {
            println!("{label}: zero queue entries");
        }
    }
    assert_eq!(
        transport.handed_off.lock().unwrap().len(),
        usize::from(SAMPLE)
    );
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn concurrent_workers_fence_reclaim_and_never_fan_out_to_late_opt_in(pool: PgPool) {
    setup(&pool).await;
    let push = fixture_push(&pool).await;
    let a = scope(0xa1, 0x21, 0x31);
    let late = scope(0xa1, 0x22, 0x31);
    let enabled = T0 - Duration::seconds(1);
    register(&pool, &push, &a, "early", "current", enabled)
        .await
        .unwrap();
    let event = root(event_id(), id(1), a.recipient, id(2), id(3), 2, T0);
    assert_eq!(
        store::ingest_with_push(&pool, event_id_of(&event), &event, T0, Some(push.epoch()))
            .await
            .effect,
        Some(Effect::Signal)
    );
    let after = T0 + Duration::seconds(1);
    register(&pool, &push, &late, "late", "current", after)
        .await
        .unwrap();
    let (left, right) = tokio::join!(
        queue::fan_out(&pool, &push, after),
        queue::fan_out(&pool, &push, after)
    );
    assert_eq!(left.unwrap() + right.unwrap(), 1);
    let (left, right) = tokio::join!(
        queue::claim(&pool, &push, after),
        queue::claim(&pool, &push, after)
    );
    let (left, right) = (left.unwrap(), right.unwrap());
    assert_ne!(left.is_some(), right.is_some());
    let old = left.or(right).unwrap();
    let after_lease = after + Duration::seconds(21);
    let current = queue::claim(&pool, &push, after_lease)
        .await
        .unwrap()
        .unwrap();
    assert!(
        !queue::finish(
            &pool,
            &push,
            &old,
            queue::Outcome::AcceptedByProvider,
            after_lease
        )
        .await
        .unwrap()
    );
    let fake = Fake {
        outcome: queue::Outcome::AcceptedByProvider,
        handed_off: Default::default(),
    };
    assert!(
        queue::dispatch(&pool, &push, &FixtureAuthority, &fake, &current, || {
            after_lease
        })
        .await
        .unwrap()
    );
    assert_eq!(
        *fake.handed_off.lock().unwrap(),
        vec![("current".into(), 278)]
    );
    assert!(
        queue::claim(&pool, &push, after_lease)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(intents(&pool).await, vec![(a.recipient, 1)]);
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn claim_collapses_pending_signals_per_generation_and_keeps_a_live_lease(pool: PgPool) {
    let app = ingest_socket(&pool, setup(&pool).await);
    let push = fixture_push(&pool).await;
    let first = scope(0xa1, 0x21, 0x31);
    let second = scope(0xa1, 0x22, 0x31);
    for (device, name) in [(&first, "first"), (&second, "second")] {
        register(
            &pool,
            &push,
            device,
            name,
            "current",
            T0 - Duration::seconds(1),
        )
        .await
        .unwrap();
    }
    let work = id(2);
    let event = root(event_id(), id(1), first.recipient, work, id(3), 2, T0);
    assert_eq!(deliver(&app, &event).await, "applied");
    assert_eq!(queue::fan_out(&pool, &push, T0).await.unwrap(), 1);
    let in_flight = queue::claim(&pool, &push, T0).await.unwrap().unwrap();

    for comment in [id(4), id(5)] {
        let event = root(event_id(), id(1), first.recipient, work, comment, 2, T0);
        assert_eq!(deliver(&app, &event).await, "applied");
    }
    assert_eq!(queue::fan_out(&pool, &push, T0).await.unwrap(), 2);
    let (left, right) = tokio::join!(
        queue::claim(&pool, &push, T0),
        queue::claim(&pool, &push, T0)
    );
    let fake = Fake {
        outcome: queue::Outcome::AcceptedByProvider,
        handed_off: Default::default(),
    };
    for claim in [left.unwrap().unwrap(), right.unwrap().unwrap(), in_flight] {
        assert!(
            queue::dispatch(&pool, &push, &FixtureAuthority, &fake, &claim, || T0)
                .await
                .unwrap()
        );
    }
    assert!(queue::claim(&pool, &push, T0).await.unwrap().is_none());
    assert_eq!(intents(&pool).await, vec![(first.recipient, 3)]);
    assert_eq!(badge(&pool, first.recipient, T0).await, 1);
    let outcomes: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT i.signal_version, j.terminal_outcome, count(*)
         FROM web_push_jobs j JOIN web_push_intents i ON i.id = j.intent_id
         GROUP BY i.signal_version, j.terminal_outcome ORDER BY i.signal_version, j.terminal_outcome",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        outcomes,
        [
            (1, "accepted_by_provider".into(), 1),
            (1, "discarded".into(), 1),
            (2, "discarded".into(), 2),
            (3, "accepted_by_provider".into(), 2),
        ]
    );
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn unapplied_key_material_cannot_claim_a_pinned_job(pool: PgPool) {
    let app = ingest_socket(&pool, setup(&pool).await);
    let push = fixture_push(&pool).await;
    let owner = scope(0xa1, 0x21, 0x31);
    register(
        &pool,
        &push,
        &owner,
        "pinned",
        "current",
        T0 - Duration::seconds(1),
    )
    .await
    .unwrap();
    let event = root(event_id(), id(1), owner.recipient, id(2), id(3), 2, T0);
    assert_eq!(deliver(&app, &event).await, "applied");
    assert_eq!(queue::fan_out(&pool, &push, T0).await.unwrap(), 1);
    let different = bindings::Push::new(
        fixture_epoch(),
        &[7; 32],
        window("current", T0 - Duration::hours(1), T0 + Duration::hours(1)),
        None,
    )
    .unwrap();
    assert!(queue::claim(&pool, &different, T0).await.unwrap().is_none());
    let claim = queue::claim(&pool, &push, T0).await.unwrap().unwrap();
    let fake = Fake {
        outcome: queue::Outcome::AcceptedByProvider,
        handed_off: Default::default(),
    };
    assert!(
        queue::dispatch(&pool, &push, &FixtureAuthority, &fake, &claim, || T0)
            .await
            .unwrap()
    );
    assert_eq!(fake.handed_off.into_inner().unwrap().len(), 1);
}

fn event_id_of(event: &str) -> Uuid {
    let value: Value = serde_json::from_str(event).unwrap();
    Uuid::try_parse(value["event_id"].as_str().unwrap()).unwrap()
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn work_decisions_dedup_by_committed_version_even_out_of_order(pool: PgPool) {
    let app = ingest_socket(&pool, setup(&pool).await);
    let owner = id(0xa1);
    for (version, rejected) in [(4, false), (3, true), (3, true), (4, false), (2, true)] {
        let event = decided(event_id(), owner, id(2), id(3), version, rejected, T0);
        assert_eq!(deliver(&app, &event).await, "applied");
    }
    let counts: Vec<(i64,)> =
        sqlx::query_as("SELECT decision_version FROM web_push_decisions ORDER BY decision_version")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(counts, [(2,), (3,), (4,)]);
    assert_eq!(intents(&pool).await, vec![(owner, 3)]);
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn a_closed_admission_window_preserves_both_pinned_sends(pool: PgPool) {
    setup(&pool).await;
    let close_old = T0 + Duration::minutes(1);
    let close_new = T0 + Duration::minutes(2);
    let old = window("old", T0 - Duration::hours(1), close_old);
    admit_key(&pool, &old).await;
    let previous = bindings::Push::new(
        fixture_epoch(),
        &[7; 32],
        bindings::KeyWindow {
            id: old.id.clone(),
            public: old.public.clone(),
            opens: old.opens,
            closes: old.closes,
        },
        None,
    )
    .unwrap();
    let a = scope(0xa1, 0x21, 0x31);
    let b = scope(0xa1, 0x22, 0x31);
    let c = scope(0xa1, 0x23, 0x31);
    register(&pool, &previous, &a, "old", "old", T0)
        .await
        .unwrap();
    let current = window("new", close_old, close_new);
    admit_key(&pool, &current).await;
    let push = bindings::Push::new(fixture_epoch(), &[7; 32], current, Some(old)).unwrap();
    register(&pool, &push, &b, "new", "new", close_old)
        .await
        .unwrap();
    assert_eq!(
        register(&pool, &push, &c, "third", "new", close_new)
            .await
            .unwrap_err(),
        bindings::Refusal::Unavailable
    );
    let event = root(event_id(), id(1), a.recipient, id(2), id(3), 2, close_new);
    assert_eq!(
        store::ingest_with_push(
            &pool,
            event_id_of(&event),
            &event,
            close_new,
            Some(push.epoch())
        )
        .await
        .effect,
        Some(Effect::Signal)
    );
    assert_eq!(queue::fan_out(&pool, &push, close_new).await.unwrap(), 1);
    let fake = Fake {
        outcome: queue::Outcome::AcceptedByProvider,
        handed_off: Default::default(),
    };
    let claim = queue::claim(&pool, &previous, close_new)
        .await
        .unwrap()
        .unwrap();
    assert!(
        queue::dispatch(&pool, &previous, &FixtureAuthority, &fake, &claim, || {
            close_new
        })
        .await
        .unwrap()
    );
    assert!(
        queue::claim(&pool, &previous, close_new)
            .await
            .unwrap()
            .is_none()
    );
    let claim = queue::claim(&pool, &push, close_new)
        .await
        .unwrap()
        .unwrap();
    assert!(
        queue::dispatch(&pool, &push, &FixtureAuthority, &fake, &claim, || close_new)
            .await
            .unwrap()
    );
    let mut handed_off = fake.handed_off.into_inner().unwrap();
    handed_off.sort();
    assert_eq!(handed_off, [("new".into(), 300), ("old".into(), 300)]);
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn retries_are_bounded_without_changing_badge_and_recovery_fences_the_old_epoch(
    pool: PgPool,
) {
    setup(&pool).await;
    let push = fixture_push(&pool).await;
    let owner = scope(0xa1, 0x21, 0x31);
    register(
        &pool,
        &push,
        &owner,
        "device",
        "current",
        T0 - Duration::seconds(1),
    )
    .await
    .unwrap();
    let event = root(event_id(), id(1), owner.recipient, id(2), id(3), 2, T0);
    assert_eq!(
        store::ingest_with_push(&pool, event_id_of(&event), &event, T0, Some(push.epoch()))
            .await
            .effect,
        Some(Effect::Signal)
    );
    queue::fan_out(&pool, &push, T0).await.unwrap();
    let fake = Fake {
        outcome: queue::RetryReason::ServerError.into(),
        handed_off: Default::default(),
    };
    for delay in [0, 3, 8, 17] {
        let now = T0 + Duration::seconds(delay);
        let claim = queue::claim(&pool, &push, now).await.unwrap().unwrap();
        assert!(
            queue::dispatch(&pool, &push, &FixtureAuthority, &fake, &claim, || now)
                .await
                .unwrap()
        );
        assert_eq!(badge(&pool, owner.recipient, now).await, 1);
    }
    let terminal: String = sqlx::query_scalar("SELECT terminal_outcome FROM web_push_jobs")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(terminal, "retry_exhausted");
    assert!(
        queue::claim(&pool, &push, T0 + Duration::seconds(60))
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(fake.handed_off.lock().unwrap().len(), 4);
    let now = T0 + Duration::seconds(60);
    let pending = root(event_id(), id(1), owner.recipient, id(2), id(4), 2, now);
    assert_eq!(
        store::ingest_with_push(
            &pool,
            event_id_of(&pending),
            &pending,
            now,
            Some(push.epoch())
        )
        .await
        .effect,
        Some(Effect::Signal)
    );
    queue::fan_out(&pool, &push, now).await.unwrap();
    let claim = queue::claim(&pool, &push, now).await.unwrap().unwrap();
    store::set_recovery(&pool, true, "fixture restore")
        .await
        .unwrap();
    assert_eq!(
        queue::dispatch(&pool, &push, &FixtureAuthority, &fake, &claim, || now)
            .await
            .unwrap_err(),
        bindings::Refusal::Recovering
    );
    store::set_recovery(&pool, false, "fixture inbox replay finished")
        .await
        .unwrap();
    assert_eq!(
        queue::claim(&pool, &push, now).await.err(),
        Some(bindings::Refusal::Recovering)
    );
    assert_eq!(fake.handed_off.lock().unwrap().len(), 4);
    assert_eq!(badge(&pool, owner.recipient, now).await, 1);
    let purged = store::purge(&pool, T0 + Duration::minutes(10), 32, 2)
        .await
        .unwrap();
    assert_eq!(purged.push_intents, 2);
    let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM web_push_jobs")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(jobs, 0);
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn standing_and_deletion_retire_only_older_binding_fences(pool: PgPool) {
    setup(&pool).await;
    let push = fixture_push(&pool).await;
    let older = scope(0xa1, 0x21, 0x31);
    let mut current = scope(0xa1, 0x22, 0x32);
    current.session_fence = format!(
        "{}.2.{}",
        id(0x32),
        current.session_expires.unix_timestamp()
    );
    register(&pool, &push, &older, "old-standing", "current", T0)
        .await
        .unwrap();
    register(&pool, &push, &current, "current-standing", "current", T0)
        .await
        .unwrap();
    let event = |order| {
        sign(json!({
            "event_id": event_id().to_string(), "event_type": "notification.invalidation",
            "schema_version": 1, "source_owner": "principal", "activation_epoch": 1,
            "source_order": order, "occurred_at": at(T0), "actor_id": null, "recipients": [],
            "target": {"kind": "principal", "principal_id": older.recipient},
            "semantic_kind": "invalidate", "action_required": false
        }))
    };
    let invalidation = event(1);
    let applied = store::ingest_with_push(
        &pool,
        event_id_of(&invalidation),
        &invalidation,
        T0,
        Some(push.epoch()),
    )
    .await;
    assert_eq!(applied.status, IngestStatus::Applied);
    assert!(
        bindings::config(&pool, &push, &older, T0)
            .await
            .unwrap()
            .binding
            .is_none()
    );
    assert!(
        bindings::config(&pool, &push, &current, T0)
            .await
            .unwrap()
            .binding
            .is_some()
    );
    let deletion = event(3);
    let applied = store::ingest_with_push(
        &pool,
        event_id_of(&deletion),
        &deletion,
        T0,
        Some(push.epoch()),
    )
    .await;
    assert_eq!(applied.status, IngestStatus::Applied);
    assert!(
        bindings::config(&pool, &push, &current, T0)
            .await
            .unwrap()
            .binding
            .is_none()
    );
    assert!(intents(&pool).await.is_empty());
    let tags: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM web_push_endpoint_tags WHERE expires_at IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(tags, 2);
    let horizon = T0 + Duration::days(30);
    assert_eq!(
        store::purge(&pool, horizon - Duration::seconds(1), 32, 2)
            .await
            .unwrap()
            .push_tags,
        0
    );
    assert_eq!(
        store::purge(&pool, horizon, 32, 2).await.unwrap().push_tags,
        2
    );
}

// Exercise the operator activation path. A third key cannot displace a key
// that an unexpired, committed binding still needs.
#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn rotation_pauses_admission_until_a_retiring_slot_can_be_released(pool: PgPool) {
    setup(&pool).await;
    let now = OffsetDateTime::now_utc().replace_nanosecond(0).unwrap();
    let mut old = window("old", now - Duration::hours(3), now - Duration::hours(2));
    let old_public = old.public.clone();
    let before = bindings::Push::new(fixture_epoch(), &[7; 32], old, None).unwrap();
    vink_notifications::web_push::runtime::activate(&pool, &before)
        .await
        .unwrap();
    let first = scope(0xa1, 0x21, 0x31);
    let first_binding = register(
        &pool,
        &before,
        &first,
        "retiring",
        "old",
        now - Duration::minutes(130),
    )
    .await
    .unwrap();
    old = bindings::KeyWindow {
        id: "old".into(),
        public: old_public,
        opens: now - Duration::hours(3),
        closes: now - Duration::hours(2),
    };

    let make_middle = |public| bindings::KeyWindow {
        id: "middle".into(),
        public,
        opens: now - Duration::hours(2),
        closes: now - Duration::hours(1),
    };
    let middle_public = public_point();
    let both = bindings::Push::new(
        fixture_epoch(),
        &[7; 32],
        make_middle(middle_public.clone()),
        Some(old),
    )
    .unwrap();
    vink_notifications::web_push::runtime::activate(&pool, &both)
        .await
        .unwrap();
    let second = scope(0xa1, 0x22, 0x31);
    let second_binding = register(
        &pool,
        &both,
        &second,
        "middle",
        "middle",
        now - Duration::minutes(70),
    )
    .await
    .unwrap();
    let third = bindings::Push::new(
        fixture_epoch(),
        &[7; 32],
        window("third", now - Duration::hours(1), now + Duration::hours(1)),
        Some(make_middle(middle_public)),
    )
    .unwrap();
    assert_eq!(
        vink_notifications::web_push::runtime::activate(&pool, &third)
            .await
            .unwrap_err(),
        bindings::Refusal::KeyVersion,
    );
    let second_config = bindings::config(&pool, &both, &second, now).await.unwrap();
    assert!(second_config.admission.is_none());
    assert_eq!(
        bindings::command(
            &pool,
            &both,
            &second,
            bindings::Command {
                key: "paused-replacement".into(),
                expected_revision: second_config.revision,
                expected_generation: Some(second_binding.generation),
                action: bindings::Action::Replace(subscription("fresh", "third")),
            },
            || now
        )
        .await
        .unwrap_err(),
        bindings::Refusal::Unavailable,
    );
    let first_config = bindings::config(&pool, &both, &first, now).await.unwrap();
    assert_eq!(
        first_config.binding.unwrap().generation,
        first_binding.generation
    );
    bindings::command(
        &pool,
        &both,
        &first,
        bindings::Command {
            key: "retire-old".into(),
            expected_revision: first_config.revision,
            expected_generation: Some(first_binding.generation),
            action: bindings::Action::Revoke,
        },
        || now,
    )
    .await
    .unwrap();
    vink_notifications::web_push::runtime::activate(&pool, &third)
        .await
        .unwrap();
    let candidate = scope(0xa1, 0x23, 0x31);
    assert!(
        register(&pool, &third, &candidate, "third", "third", now)
            .await
            .unwrap()
            .active
    );
    let config = bindings::config(&pool, &third, &second, now).await.unwrap();
    assert_eq!(
        config.binding.unwrap().generation,
        second_binding.generation
    );
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn retry_after_respects_ttl_and_provider_configuration_keeps_registrations(pool: PgPool) {
    setup(&pool).await;
    let push = fixture_push(&pool).await;
    let owner = scope(0xa1, 0x21, 0x31);
    let other = scope(0xa2, 0x22, 0x32);
    for (scope, endpoint) in [(&owner, "owner"), (&other, "other")] {
        register(
            &pool,
            &push,
            scope,
            endpoint,
            "current",
            T0 - Duration::seconds(1),
        )
        .await
        .unwrap();
        let event = root(event_id(), id(1), scope.recipient, id(2), id(3), 2, T0);
        assert_eq!(
            store::ingest_with_push(&pool, event_id_of(&event), &event, T0, Some(push.epoch()))
                .await
                .effect,
            Some(Effect::Signal),
        );
    }
    queue::fan_out(&pool, &push, T0).await.unwrap();
    let retry = queue::claim(&pool, &push, T0).await.unwrap().unwrap();
    let config = queue::claim(&pool, &push, T0).await.unwrap().unwrap();
    let retry_after = T0 + Duration::seconds(20);
    assert!(
        queue::finish(
            &pool,
            &push,
            &retry,
            queue::Outcome::Retry(queue::Retry {
                reason: queue::RetryReason::RateLimited,
                not_before: Some(retry_after),
            }),
            T0
        )
        .await
        .unwrap()
    );
    assert!(
        queue::finish(
            &pool,
            &push,
            &config,
            queue::Outcome::ProviderConfiguration,
            T0
        )
        .await
        .unwrap()
    );
    assert!(
        queue::claim(&pool, &push, retry_after - Duration::milliseconds(1))
            .await
            .unwrap()
            .is_none()
    );
    let retry_at: OffsetDateTime =
        sqlx::query_scalar("SELECT available_at FROM web_push_jobs WHERE state = 'pending'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!((retry_after..retry_after + Duration::seconds(1)).contains(&retry_at));
    let retry = queue::claim(&pool, &push, retry_at).await.unwrap().unwrap();
    assert!(
        queue::finish(
            &pool,
            &push,
            &retry,
            queue::Outcome::Retry(queue::Retry {
                reason: queue::RetryReason::ServerError,
                not_before: Some(T0 + Duration::seconds(300)),
            }),
            retry_after
        )
        .await
        .unwrap()
    );
    let outcomes: Vec<String> =
        sqlx::query_scalar("SELECT terminal_outcome FROM web_push_jobs ORDER BY terminal_outcome")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(outcomes, ["provider_configuration", "retry_exhausted"]);
    for scope in [&owner, &other] {
        assert!(
            bindings::config(&pool, &push, scope, retry_after)
                .await
                .unwrap()
                .binding
                .unwrap()
                .active
        );
        assert_eq!(badge(&pool, scope.recipient, retry_after).await, 1);
    }
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn a_gone_response_cannot_retire_the_replacement_generation(pool: PgPool) {
    struct DelayedGone {
        entered: tokio::sync::Notify,
        release: tokio::sync::Notify,
    }
    impl queue::Transport for DelayedGone {
        fn send<'a>(&'a self, _: queue::Delivery<'a>) -> queue::Call<'a, queue::Outcome> {
            Box::pin(async {
                self.entered.notify_one();
                self.release.notified().await;
                queue::Outcome::InvalidBinding
            })
        }
    }
    setup(&pool).await;
    let push = fixture_push(&pool).await;
    let owner = scope(0xa1, 0x21, 0x31);
    let old = register(
        &pool,
        &push,
        &owner,
        "old-endpoint",
        "current",
        T0 - Duration::seconds(1),
    )
    .await
    .unwrap();
    let event = root(event_id(), id(1), owner.recipient, id(2), id(3), 2, T0);
    assert_eq!(
        store::ingest_with_push(&pool, event_id_of(&event), &event, T0, Some(push.epoch()))
            .await
            .effect,
        Some(Effect::Signal),
    );
    queue::fan_out(&pool, &push, T0).await.unwrap();
    let claim = queue::claim(&pool, &push, T0).await.unwrap().unwrap();
    let gone = DelayedGone {
        entered: Default::default(),
        release: Default::default(),
    };
    let send = queue::dispatch(&pool, &push, &FixtureAuthority, &gone, &claim, || T0);
    let replace = async {
        tokio::time::timeout(std::time::Duration::from_secs(2), gone.entered.notified())
            .await
            .unwrap();
        let config = bindings::config(&pool, &push, &owner, T0).await.unwrap();
        let new = bindings::command(
            &pool,
            &push,
            &owner,
            bindings::Command {
                key: "new-endpoint".into(),
                expected_revision: config.revision,
                expected_generation: Some(old.generation),
                action: bindings::Action::Replace(subscription("new-endpoint", "current")),
            },
            || T0,
        )
        .await
        .unwrap();
        gone.release.notify_one();
        new
    };
    let (completed, new) = tokio::join!(send, replace);
    assert!(!completed.unwrap());
    assert_ne!(old.generation, new.generation);
    assert_eq!(
        bindings::config(&pool, &push, &owner, T0)
            .await
            .unwrap()
            .binding
            .unwrap()
            .generation,
        new.generation,
    );
    let later = T0 + Duration::seconds(1);
    let event = root(event_id(), id(1), owner.recipient, id(2), id(4), 3, later);
    assert_eq!(
        store::ingest_with_push(
            &pool,
            event_id_of(&event),
            &event,
            later,
            Some(push.epoch())
        )
        .await
        .effect,
        Some(Effect::Signal),
    );
    let unread = badge(&pool, owner.recipient, later).await;
    assert!(unread > 0);
    queue::fan_out(&pool, &push, later).await.unwrap();
    let current = queue::claim(&pool, &push, later).await.unwrap().unwrap();
    let gone = Fake {
        outcome: queue::Outcome::InvalidBinding,
        handed_off: Default::default(),
    };
    assert!(
        queue::dispatch(&pool, &push, &FixtureAuthority, &gone, &current, || later)
            .await
            .unwrap()
    );
    assert!(
        bindings::config(&pool, &push, &owner, later)
            .await
            .unwrap()
            .binding
            .is_none()
    );
    assert_eq!(badge(&pool, owner.recipient, later).await, unread);
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn provider_timeout_releases_the_lease_and_schedules_a_retry(pool: PgPool) {
    struct Unresponsive;
    impl queue::Transport for Unresponsive {
        fn send<'a>(&'a self, _: queue::Delivery<'a>) -> queue::Call<'a, queue::Outcome> {
            Box::pin(std::future::pending())
        }
    }
    setup(&pool).await;
    let push = fixture_push(&pool).await;
    let owner = scope(0xa1, 0x21, 0x31);
    register(
        &pool,
        &push,
        &owner,
        "device",
        "current",
        T0 - Duration::seconds(1),
    )
    .await
    .unwrap();
    let event = root(event_id(), id(1), owner.recipient, id(2), id(3), 2, T0);
    assert_eq!(
        store::ingest_with_push(&pool, event_id_of(&event), &event, T0, Some(push.epoch()))
            .await
            .effect,
        Some(Effect::Signal),
    );
    queue::fan_out(&pool, &push, T0).await.unwrap();
    let claim = queue::claim(&pool, &push, T0).await.unwrap().unwrap();
    assert!(
        tokio::time::timeout(
            std::time::Duration::from_secs(6),
            queue::dispatch(
                &pool,
                &push,
                &FixtureAuthority,
                &Unresponsive,
                &claim,
                || T0
            ),
        )
        .await
        .unwrap()
        .unwrap()
    );
    let state: (String, bool, OffsetDateTime) =
        sqlx::query_as("SELECT state, lease_token IS NULL, available_at FROM web_push_jobs")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((state.0.as_str(), state.1), ("pending", true));
    assert!((T0 + Duration::seconds(2)..T0 + Duration::seconds(3)).contains(&state.2));
    assert_eq!(badge(&pool, owner.recipient, T0).await, 1);
}

#[sqlx::test(migrator = "vink_notifications::persistence::MIGRATOR")]
async fn registration_crossing_admission_close_rolls_back_generation_and_tag(pool: PgPool) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    setup(&pool).await;
    let key = window(
        "current",
        T0 - Duration::hours(1),
        T0 + Duration::seconds(1),
    );
    admit_key(&pool, &key).await;
    let push = bindings::Push::new(fixture_epoch(), &[7; 32], key, None).unwrap();
    let owner = scope(0xa1, 0x21, 0x31);
    let revision = bindings::config(&pool, &push, &owner, T0)
        .await
        .unwrap()
        .revision;
    let calls = AtomicUsize::new(0);
    let answer = bindings::command(
        &pool,
        &push,
        &owner,
        bindings::Command {
            key: "commit-crosses-close".into(),
            expected_revision: revision,
            expected_generation: None,
            action: bindings::Action::Register(subscription("crossing-close", "current")),
        },
        || T0 + Duration::seconds(calls.fetch_add(1, Ordering::Relaxed) as i64),
    )
    .await;
    assert_eq!(answer.unwrap_err(), bindings::Refusal::Unavailable);
    let remaining: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM web_push_bindings),
                (SELECT count(*) FROM web_push_endpoint_tags),
                (SELECT count(*) FROM web_push_commands)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(remaining, (0, 0, 0));
}

#[sqlx::test(migrations = false)]
async fn provider_outcome_migration_preserves_prior_acceptances_on_upgrade_and_backout(
    pool: PgPool,
) {
    vink_notifications::persistence::MIGRATOR
        .run_to(20261209000000, &pool)
        .await
        .unwrap();
    setup(&pool).await;
    let push = fixture_push(&pool).await;
    let owner = scope(0xa1, 0x21, 0x31);
    register(
        &pool,
        &push,
        &owner,
        "device",
        "current",
        T0 - Duration::seconds(1),
    )
    .await
    .unwrap();
    let event = root(event_id(), id(1), owner.recipient, id(2), id(3), 2, T0);
    assert_eq!(
        store::ingest_with_push(&pool, event_id_of(&event), &event, T0, Some(push.epoch()))
            .await
            .effect,
        Some(Effect::Signal),
    );
    queue::fan_out(&pool, &push, T0).await.unwrap();
    sqlx::query("UPDATE web_push_jobs SET state = 'terminal', terminal_outcome = 'accepted'")
        .execute(&pool)
        .await
        .unwrap();
    migrate(&pool).await.unwrap();
    let outcome = || {
        sqlx::query_scalar::<_, String>("SELECT terminal_outcome FROM web_push_jobs")
            .fetch_one(&pool)
    };
    assert_eq!(outcome().await.unwrap(), "accepted_by_provider");

    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261209000001_web_push_provider_outcomes.down.sql"
    ))
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(outcome().await.unwrap(), "accepted");
    assert_eq!(migrate(&pool).await.unwrap().applied, [20261209000001]);
    assert_eq!(outcome().await.unwrap(), "accepted_by_provider");
}
