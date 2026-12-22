//! `vink-worker` — background process entrypoint.
//!
//! Jobs: the discussion outbox (DISC-04, #120; `vink_worker::outbox_worker`), with separate consumers
//! for shadow admission observations and explicit operator post-review (never approval), and
//! an hourly housekeeping pass: expired sign-in rate-limit windows (D-05) and discussion events
//! whose deliveries all finished more than [`EVENT_RETENTION_DAYS`] days ago and owe no review
//! finalization. Admission post-review has no producer. The work evaluation consumer
//! (`vink_worker::evaluation_worker`) runs the scripted mock approve by default (#536);
//! `VINK_EVALUATOR=manual` routes every job to people and `VINK_EVALUATOR=openai-moderation` asks
//! the free OpenAI moderation endpoint (`vink_worker::openai_moderation`).
//! Acknowledged Notifications v1 events (#346) are pruned after their replay horizon, and work
//! view windows and receipts (#341) once older than 24 hours (VIEW-11). The Ấn consumer
//! (`vink_worker::reputation_worker`, #646) applies `reputation_events` once a backfill set readiness
//! (`VINK_WORKER_REPUTATION=disabled` stops it). The Staff analytics job
//! (`vink_worker::analytics_worker`, #1028) rolls site-wide views up per Vietnam day every five
//! minutes (`VINK_WORKER_ANALYTICS=disabled` stops it); a failed pass only delays its numbers. The
//! media job (`vink_worker::media_worker`, #1217) compares private images with their store every
//! 15 minutes when `VINK_MEDIA_ROOT` is set; it only reports unless `VINK_WORKER_MEDIA=reclaim`.
//! `vink-worker media-audit` runs one full read-only comparison, prints it as JSON and exits; the
//! restore fence does not stop it. The
//! notification relay (`vink_worker::notification_relay`, T-02 CHOICE-16 A) is a loop of this
//! process; it starts when `VINK_NOTIFICATIONS_INGEST_SOCKET` and `VINK_NOTIFICATIONS_SERVER_UID`
//! name the Notification Service's ingest socket (#347, T-07 CHOICE-21 A) and is supervised like
//! the outbox loop.
//! Identity's mail outbox is delivered by `vink-identity serve`, never here: the App does not read
//! the Identity database.
//!
//! Supervision: the outbox loop is a task this process owns and joins. On SIGINT/SIGTERM it stops
//! claiming and drains within its bound; if the loop itself ends or panics before a shutdown was
//! requested, the process exits with a failure so that its service manager restarts it.
//! A production worker refuses to run the outbox with a privileged database role, and no worker
//! starts on a closed restore fence (`vink-app recovery`, #691 AC-06).

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use vink_worker::application::Vink;
use vink_worker::config::{Config, Profile};
use vink_worker::media_worker::{MediaSettings, MediaWorker};
use vink_worker::notification_relay::{NotificationRelay, RelaySettings};
use vink_worker::notification_transport::{RelayTransport, SocketSink};
use vink_worker::outbox_worker::{OutboxSettings, OutboxWorker};
use vink_worker::persistence::{
    PgStore, SchemaState, lazy_pool, notification, outbox, recovery, role_is_privileged,
    schema_state,
};
use vink_worker::runtime;

const PRUNE_INTERVAL: Duration = Duration::from_secs(3600);
/// How often a running worker rereads the restore fence (#691 AC-06).
const FENCE_INTERVAL: Duration = Duration::from_secs(5);
/// Finished events are kept this long for audit and incident review.
const EVENT_RETENTION_DAYS: i32 = 30;
/// Events deleted per statement, so retention never holds locks long.
const PRUNE_BATCH: i64 = 1_000;

fn main() -> ExitCode {
    let audit = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("media-audit") => true,
        Some(other) => {
            eprintln!("vink-worker: unknown command `{other}`; expected none or `media-audit`");
            return ExitCode::from(2);
        }
    };
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("vink-worker: {error}");
            return ExitCode::from(2);
        }
    };
    let outbox = match OutboxSettings::from_lookup(|key| std::env::var(key).ok()) {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("vink-worker: invalid configuration: {error}");
            return ExitCode::from(2);
        }
    };
    let evaluation = match vink_worker::evaluation_worker::EvaluationSettings::from_lookup(
        config.profile,
        |key| std::env::var(key).ok(),
    ) {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("vink-worker: invalid configuration: {error}");
            return ExitCode::from(2);
        }
    };
    // Built before anything starts, so a missing or readable-by-others key file fails startup.
    let openai = match vink_worker::openai_moderation::OpenAiModeration::from_lookup(
        config.profile,
        &evaluation,
        |key| std::env::var(key).ok(),
    ) {
        Ok(openai) => openai,
        Err(error) => {
            eprintln!("vink-worker: invalid configuration: {error}");
            return ExitCode::from(2);
        }
    };
    let reputation = match vink_worker::reputation_worker::ReputationSettings::from_lookup(|key| {
        std::env::var(key).ok()
    }) {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("vink-worker: invalid configuration: {error}");
            return ExitCode::from(2);
        }
    };
    let analytics = match vink_worker::analytics_worker::AnalyticsSettings::from_lookup(|key| {
        std::env::var(key).ok()
    }) {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("vink-worker: invalid configuration: {error}");
            return ExitCode::from(2);
        }
    };
    let media =
        match MediaSettings::from_lookup(config.media_root.as_deref(), &config.site_root, |key| {
            std::env::var(key).ok()
        }) {
            Ok(settings) => settings,
            Err(error) => {
                eprintln!("vink-worker: invalid configuration: {error}");
                return ExitCode::from(2);
            }
        };
    let relay = match RelayTransport::from_lookup(|key| std::env::var(key).ok()) {
        Ok(transport) => transport,
        Err(error) => {
            eprintln!("vink-worker: invalid configuration: {error}");
            return ExitCode::from(2);
        }
    };
    runtime::init_tracing(config.log_format);
    let tokio = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(error) => {
            tracing::error!(%error, "cannot start async runtime");
            return ExitCode::FAILURE;
        }
    };
    if audit {
        return tokio.block_on(media_audit(&config, &media));
    }
    tokio.block_on(run(
        config,
        outbox,
        (evaluation, openai),
        reputation,
        analytics,
        media,
        relay,
    ))
}

/// Exit codes: 0 when every recorded image is intact, 1 when one is not, 2 when it cannot tell.
async fn media_audit(config: &Config, media: &MediaSettings) -> ExitCode {
    let result = async {
        let pool = lazy_pool(&config.database_url).map_err(|_| "DATABASE_URL is not usable")?;
        let state = schema_state(&pool)
            .await
            .map_err(|_| "the database is unavailable")?;
        if state != SchemaState::Current {
            return Err(format!("the database schema is {}", state.label()));
        }
        vink_worker::media_worker::run_audit(&pool, media).await
    }
    .await;
    let audit = match result {
        Ok(audit) => audit,
        Err(error) => {
            eprintln!("vink-worker: media-audit: {error}");
            return ExitCode::from(2);
        }
    };
    match serde_json::to_string_pretty(&audit) {
        Ok(json) => println!("{json}"),
        Err(error) => {
            eprintln!("vink-worker: media-audit: {error}");
            return ExitCode::from(2);
        }
    }
    if audit.intact() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// What the startup probe found. `ready` is logged only when the queue tables answered.
async fn outbox_status(
    pool: &sqlx::PgPool,
    profile: Profile,
    settings: &OutboxSettings,
) -> &'static str {
    if !settings.enabled {
        return "disabled";
    }
    let probe = tokio::time::timeout(Duration::from_secs(5), async {
        Ok::<_, sqlx::Error>((schema_state(pool).await?, role_is_privileged(pool).await?))
    })
    .await;
    match probe {
        Ok(Ok((_, true))) if profile == Profile::Production => "refused_privileged_role",
        Ok(Ok((SchemaState::Current, _))) => match outbox::backlog(pool, &[]).await {
            Ok(_) => "ready",
            Err(_) => "unavailable",
        },
        Ok(Ok(_)) => "schema_not_current",
        Ok(Err(_)) | Err(_) => "unavailable",
    }
}

async fn run(
    config: Config,
    settings: OutboxSettings,
    (eval_settings, openai): (
        vink_worker::evaluation_worker::EvaluationSettings,
        Option<vink_worker::openai_moderation::OpenAiModeration>,
    ),
    reputation_settings: vink_worker::reputation_worker::ReputationSettings,
    analytics_settings: vink_worker::analytics_worker::AnalyticsSettings,
    media_settings: MediaSettings,
    relay_transport: Option<RelayTransport>,
) -> ExitCode {
    // Listen for SIGINT/SIGTERM before any probe, so a signal during startup is a clean stop.
    let (stop, mut stopped) = watch::channel(false);
    let signals = tokio::spawn(async move {
        runtime::shutdown_signal().await;
        let _ = stop.send(true);
    });
    tokio::task::yield_now().await;
    let probe = match lazy_pool(&config.database_url) {
        Ok(pool) => pool,
        Err(error) => {
            tracing::error!(%error, "DATABASE_URL is not usable");
            return ExitCode::from(2);
        }
    };
    let mut admitted = match recovery::check_open(&probe, "vink-worker").await {
        Ok(open) => open,
        Err(message) => {
            tracing::error!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let database = match tokio::time::timeout(Duration::from_secs(5), schema_state(&probe)).await {
        Ok(Ok(state)) => state.label(),
        Ok(Err(_)) | Err(_) => "unavailable",
    };
    let status = outbox_status(&probe, config.profile, &settings).await;
    tracing::info!(
        database,
        outbox = status,
        recovery_open = admitted,
        outbox_concurrency = settings.concurrency,
        // #536: the scripted mock approves without reading content; it is not an AI review.
        evaluation = if eval_settings.enabled {
            "enabled"
        } else {
            "disabled"
        },
        evaluator = eval_settings.evaluator.as_str(),
        evaluation_mock = eval_settings.default_scenario().unwrap_or("none"),
        consumers = vink_worker::domain::discussion::outbox::Consumer::ALL
            .map(|consumer| consumer.code())
            .join(","),
        jobs = "discussion_outbox,rate_limit_prune,outbox_retention,notification_retention,work_view_retention,work_evaluation,reputation,analytics,media",
        reputation = if reputation_settings.enabled {
            "enabled"
        } else {
            "disabled"
        },
        analytics = if analytics_settings.enabled {
            "enabled"
        } else {
            "disabled"
        },
        media = media_settings.status(),
        // #346: producers write only while `vink-app notifications activate` is in force; the
        // relay sends to the Notification Service's ingest socket when one is configured (#347).
        notification_relay = if relay_transport.is_some() {
            "socket"
        } else {
            "no_transport"
        },
        post_review = "operator_rereview.v1",
        admission_post_review = "no_producer",
        ai_moderation = if openai.is_some() {
            vink_worker::openai_moderation::MODEL
        } else {
            "not_implemented"
        },
        "vink-worker started"
    );
    if status == "refused_privileged_role" {
        tracing::error!(
            "the outbox needs the restricted runtime role, not a migrator or superuser; exiting"
        );
        return ExitCode::from(2);
    }
    // An unavailable or pending schema may recover without restarting this process.
    // No consumer starts until the supervisor sees an open, current database.
    while !admitted && !*stopped.borrow() {
        tokio::select! {
            _ = stopped.changed() => {}
            _ = tokio::time::sleep(FENCE_INTERVAL) => {
                match recovery::check_open(&probe, "vink-worker").await {
                    Ok(open) => admitted = open,
                    Err(message) => {
                        tracing::error!("{message}");
                        return ExitCode::FAILURE;
                    }
                }
            }
        }
    }
    if *stopped.borrow() {
        tracing::info!("vink-worker stopped");
        return ExitCode::SUCCESS;
    }
    // The supervisor's result never authorizes a different session after reconnect.
    let pool =
        match recovery::serving_pool(&config.database_url, config.profile == Profile::Production) {
            Ok(pool) => pool,
            Err(error) => {
                tracing::error!(%error, "DATABASE_URL is not usable");
                return ExitCode::from(2);
            }
        };
    let mut outbox = settings.enabled.then(|| {
        let worker = OutboxWorker::production(pool.clone(), settings)
            .require_restricted_role(config.profile == Profile::Production);
        tokio::spawn(worker.run(stopped.clone()))
    });
    let mut taxonomy = config.taxonomy_playground(std::env::var("VINK_TAXONOMY_PLAYGROUND").ok().as_deref()).then(|| {
        let pool = pool.clone();
        let mut stop = stopped.clone();
        tokio::spawn(async move {
            while !*stop.borrow() {
                match vink_worker::taxonomy_worker::process_one(&pool).await {
                    Ok(true) => continue,
                    Err(_) => tracing::warn!("taxonomy scratch worker could not finish a step"),
                    Ok(false) => {}
                }
                tokio::select! { _ = stop.changed() => {}, _ = tokio::time::sleep(Duration::from_millis(250)) => {} }
            }
        })
    });
    let mut evaluation = eval_settings.enabled.then(|| {
        let worker = vink_worker::evaluation_worker::EvaluationWorker::new(
            pool.clone(),
            eval_settings,
            openai,
        );
        tokio::spawn(worker.run(stopped.clone()))
    });
    let mut reputation = reputation_settings.enabled.then(|| {
        let worker = vink_worker::reputation_worker::ReputationWorker::new(
            pool.clone(),
            reputation_settings,
        );
        tokio::spawn(worker.run(stopped.clone()))
    });
    // Disabled, the job only records that it is off and ends.
    let mut analytics = Some(tokio::spawn(
        vink_worker::analytics_worker::AnalyticsWorker::new(pool.clone(), analytics_settings)
            .run(stopped.clone()),
    ));
    // Without a store, or disabled, the job says so and ends.
    let mut media = Some(tokio::spawn(
        MediaWorker::new(pool.clone(), media_settings).run(stopped.clone()),
    ));
    let mut relay = match relay_transport {
        None => None,
        Some(transport) => {
            let settings = RelaySettings::default();
            let sink = Arc::new(SocketSink::new(transport, settings));
            match NotificationRelay::new(pool.clone(), sink, settings) {
                Ok(relay) => Some(tokio::spawn(relay.run(stopped.clone()))),
                Err(error) => {
                    tracing::error!(%error, "notification relay settings are invalid");
                    pool.close().await;
                    return ExitCode::from(2);
                }
            }
        }
    };
    let vink = Vink::new(PgStore::new(pool.clone()));
    let mut prune = tokio::time::interval(PRUNE_INTERVAL);
    prune.tick().await;
    let mut fence = tokio::time::interval(FENCE_INTERVAL);
    fence.tick().await;
    let mut fenced = false;
    let mut code = ExitCode::SUCCESS;
    while !*stopped.borrow() {
        tokio::select! {
            _ = stopped.changed() => {}
            _ = fence.tick() => {
                if let Err(message) = recovery::check_open(&probe, "vink-worker").await {
                    tracing::error!("{message}");
                    fenced = true;
                    break;
                }
            }
            joined = async { outbox.as_mut().expect("guarded").await }, if outbox.is_some() => {
                match joined {
                    Ok(()) => tracing::error!("outbox loop ended without a shutdown request"),
                    Err(error) => tracing::error!(panicked = error.is_panic(), "outbox loop failed"),
                }
                outbox = None;
                code = ExitCode::FAILURE;
                break;
            }
            joined = async { relay.as_mut().expect("guarded").await }, if relay.is_some() => {
                relay = None;
                match joined {
                    // The relay saw the same shutdown first and drained: a normal stop.
                    Ok(()) if *stopped.borrow() => break,
                    Ok(()) => tracing::error!("notification relay ended without a shutdown request"),
                    Err(error) => tracing::error!(panicked = error.is_panic(), "notification relay failed"),
                }
                code = ExitCode::FAILURE;
                break;
            }
            joined = async { taxonomy.as_mut().expect("guarded").await }, if taxonomy.is_some() => {
                taxonomy = None;
                if joined.is_err() || !*stopped.borrow() { code = ExitCode::FAILURE; }
                break;
            }
            joined = async { reputation.as_mut().expect("guarded").await }, if reputation.is_some() => {
                match joined {
                    Ok(()) => tracing::info!("reputation consumer loop finished"),
                    Err(error) => tracing::error!(panicked = error.is_panic(), "reputation consumer loop failed"),
                }
                reputation = None;
            }
            joined = async { analytics.as_mut().expect("guarded").await }, if analytics.is_some() => {
                match joined {
                    Ok(()) => tracing::info!("analytics job loop finished"),
                    Err(error) => tracing::error!(panicked = error.is_panic(), "analytics job loop failed"),
                }
                analytics = None;
            }
            joined = async { media.as_mut().expect("guarded").await }, if media.is_some() => {
                match joined {
                    Ok(()) => tracing::info!("media job loop finished"),
                    Err(error) => tracing::error!(panicked = error.is_panic(), "media job loop failed"),
                }
                media = None;
            }
            joined = async { evaluation.as_mut().expect("guarded").await }, if evaluation.is_some() => {
                match joined {
                    Ok(()) => tracing::info!("evaluation worker loop finished"),
                    Err(error) => tracing::error!(panicked = error.is_panic(), "evaluation worker loop failed"),
                }
                evaluation = None;
            }
            _ = prune.tick() => {
                match vink.prune_rate_limits().await {
                    Ok(rows) => tracing::info!(rows, "rate-limit windows pruned"),
                    Err(_) => tracing::warn!("rate-limit prune could not reach the database"),
                }
                match outbox::prune(&pool, EVENT_RETENTION_DAYS, PRUNE_BATCH).await {
                    Ok(rows) => tracing::info!(rows, "finished outbox events pruned"),
                    Err(_) => tracing::warn!("outbox retention could not reach the database"),
                }
                match notification::prune(&pool, notification::REPLAY_HORIZON_DAYS, PRUNE_BATCH).await {
                    Ok(rows) => tracing::info!(rows, "acknowledged notification events pruned"),
                    Err(_) => tracing::warn!("notification retention could not reach the database"),
                }
                match vink.prune_work_views(time::OffsetDateTime::now_utc(), PRUNE_BATCH).await {
                    Ok(pruned) => tracing::info!(
                        windows = pruned.windows,
                        receipts = pruned.receipts,
                        drained = pruned.drained,
                        "expired work view windows and receipts pruned"
                    ),
                    Err(_) => tracing::warn!("work view retention could not reach the database"),
                }
            }
        }
    }
    if fenced {
        // A database restored underneath: stop every job now; open transactions roll back.
        for task in [
            &outbox,
            &relay,
            &evaluation,
            &reputation,
            &analytics,
            &media,
            &taxonomy,
        ]
        .into_iter()
        .flatten()
        {
            task.abort();
        }
        signals.abort();
        pool.close().await;
        return ExitCode::FAILURE;
    }
    if let Some(task) = taxonomy {
        task.abort();
        let _ = task.await;
    }
    // The outbox loop sees the same signal; wait for its drain.
    if let Some(task) = outbox
        && let Err(error) = task.await
    {
        tracing::error!(
            panicked = error.is_panic(),
            "outbox loop failed during drain"
        );
        code = ExitCode::FAILURE;
    }
    if let Some(task) = relay
        && let Err(error) = task.await
    {
        tracing::error!(
            panicked = error.is_panic(),
            "notification relay failed during drain"
        );
        code = ExitCode::FAILURE;
    }
    if let Some(task) = evaluation
        && let Err(error) = task.await
    {
        tracing::error!(
            panicked = error.is_panic(),
            "evaluation loop failed during drain"
        );
        code = ExitCode::FAILURE;
    }
    if let Some(task) = reputation
        && let Err(error) = task.await
    {
        tracing::error!(
            panicked = error.is_panic(),
            "reputation consumer failed during drain"
        );
        code = ExitCode::FAILURE;
    }
    if let Some(task) = analytics
        && let Err(error) = task.await
    {
        tracing::error!(
            panicked = error.is_panic(),
            "analytics job failed during drain"
        );
        code = ExitCode::FAILURE;
    }
    if let Some(task) = media
        && let Err(error) = task.await
    {
        tracing::error!(panicked = error.is_panic(), "media job failed during drain");
        code = ExitCode::FAILURE;
    }
    signals.abort();
    pool.close().await;
    tracing::info!("vink-worker stopped");
    code
}
