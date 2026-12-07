//! One fresh SQLx database per arm. Record HTTP dispatch/service times so another arm can
//! replay the same offered arrivals without violating per-actor order or dropping requests.
use super::reputation_http::{authors, historical, project, public_router};
use super::reputation_load::{client, cpu_sample, traffic_request};
use super::*;
use sqlx::ConnectOptions;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use vink_app::persistence::{reputation, reputation_projection, reputation_statistics::refresh};

#[derive(Clone, Copy)]
struct Arm {
    producer: bool,
    worker: bool,
    reads: bool,
}

impl Arm {
    fn named(name: &str) -> Self {
        let (producer, worker, reads) = match name {
            "off" => (false, false, false),
            "producer" => (true, false, false),
            "worker" => (true, true, false),
            "reads" => (true, false, true),
            "all" => (true, true, true),
            _ => panic!("unknown factorial arm"),
        };
        Self {
            producer,
            worker,
            reads,
        }
    }

    fn routes(self) -> [&'static str; 5] {
        [
            "write",
            "write",
            "profile",
            if self.reads { "score" } else { "profile" },
            if self.reads { "board" } else { "profile" },
        ]
    }
}

#[path = "write_timing.rs"]
mod write_timing;

/// Measured requests per stream. The default keeps the historical 200; longer windows let a
/// separately launched worker reach its production cadence (batch 200, 0.5–10 s idle backoff).
fn requests() -> usize {
    let n = std::env::var("VINK_BENCH_REQUESTS").map_or(200, |s| s.parse().unwrap());
    assert!(
        (1..=20_000).contains(&n),
        "VINK_BENCH_REQUESTS out of range"
    );
    n
}

/// `process` runs the real `vink-worker` binary in its own OS process with its default
/// settings for the jobs each arm enables. Inline mode keeps the historical 64-event / 20 ms consumer.
fn process_worker() -> bool {
    match std::env::var("VINK_BENCH_WORKER").as_deref() {
        Err(_) | Ok("inline") => false,
        Ok("process") => true,
        _ => panic!("VINK_BENCH_WORKER: expected inline or process"),
    }
}

/// The launched worker is terminated even when an assertion fails.
struct WorkerProcess {
    child: Child,
    ready: Arc<AtomicBool>,
    applied: Arc<AtomicUsize>,
    clock_ticks: Option<f64>,
    logs: Option<std::thread::JoinHandle<()>>,
}

impl WorkerProcess {
    fn spawn(database_url: &str, reputation_enabled: bool) -> Self {
        let clock_ticks = cfg!(target_os = "linux").then(|| {
            let output = Command::new("getconf").arg("CLK_TCK").output().unwrap();
            assert!(output.status.success(), "getconf CLK_TCK failed");
            std::str::from_utf8(&output.stdout)
                .unwrap()
                .trim()
                .parse()
                .unwrap()
        });
        let mut child = Command::new(env!("CARGO_BIN_EXE_vink-worker"))
            .env_clear()
            .env("DATABASE_URL", database_url)
            .env("VINK_PROFILE", "local")
            .env("VINK_PUBLIC_ORIGIN", "https://vink.example")
            .env(
                "VINK_WORKER_REPUTATION",
                if reputation_enabled {
                    "enabled"
                } else {
                    "disabled"
                },
            )
            .env(
                "RUST_LOG",
                "warn,vink_worker=info,vink_app::reputation_worker=info",
            )
            .env("VINK_LOG_FORMAT", "json")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stderr = child.stderr.take().unwrap();
        let applied = Arc::new(AtomicUsize::new(0));
        let counter = applied.clone();
        let ready = Arc::new(AtomicBool::new(false));
        let started = ready.clone();
        let logs = std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines() {
                let line = line.expect("read worker log");
                let record = serde_json::from_str::<Value>(&line).unwrap_or(Value::Null);
                let fields = &record["fields"];
                match fields["message"].as_str() {
                    Some("reputation batch applied") => {
                        let events = fields["events"].as_u64().expect("worker event count");
                        counter.fetch_add(usize::try_from(events).unwrap(), Ordering::Release);
                    }
                    Some("vink-worker started") => {
                        eprintln!("WORKER {line}");
                        let expected = if reputation_enabled {
                            "enabled"
                        } else {
                            "disabled"
                        };
                        let admitted = fields["database"] == "current"
                            && fields["outbox"] == "ready"
                            && fields["recovery_open"] == true
                            && fields["reputation"] == expected;
                        started.store(admitted, Ordering::Release);
                    }
                    _ => eprintln!("WORKER {line}"),
                }
            }
        });
        Self {
            child,
            ready,
            applied,
            clock_ticks,
            logs: Some(logs),
        }
    }

    async fn wait_for_events(&mut self, expected: usize) -> usize {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let status = self.child.try_wait().unwrap();
            assert!(status.is_none(), "worker exited: {status:?}");
            let applied = self.applied.load(Ordering::Acquire);
            let ready = self.ready.load(Ordering::Acquire);
            if ready && applied >= expected {
                return applied;
            }
            assert!(
                Instant::now() < deadline,
                "worker timed out: ready={ready}, applied {applied}/{expected} events"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// User + system CPU seconds for this worker, at the host clock's sampling resolution.
    fn cpu_s(&self) -> f64 {
        let pid = self.child.id();
        if let Some(clock_ticks) = self.clock_ticks {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
            let fields: Vec<_> = stat
                .rsplit_once(')')
                .unwrap()
                .1
                .split_whitespace()
                .collect();
            let user: f64 = fields[11].parse().unwrap();
            let system: f64 = fields[12].parse().unwrap();
            return (user + system) / clock_ticks;
        }
        let output = Command::new("ps")
            .args(["-o", "time=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        assert!(output.status.success(), "cannot sample worker process CPU");
        let time = std::str::from_utf8(&output.stdout).unwrap().trim();
        let (days, rest) = time.split_once('-').unwrap_or(("0", time));
        days.parse::<f64>().unwrap() * 86_400.0
            + rest.split(':').fold(0.0, |seconds, part| {
                seconds * 60.0 + part.parse::<f64>().unwrap()
            })
    }
}

impl Drop for WorkerProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(logs) = self.logs.take() {
            let _ = logs.join();
        }
    }
}

async fn streams(
    addr: SocketAddr,
    arm: Arm,
    order: i64,
    count: usize,
    schedule: &[Vec<u64>],
) -> Vec<Value> {
    let profile_writes = order == 21 && std::env::var_os("VINK_BENCH_WRITE_TIMING").is_some();
    let barrier = Arc::new(tokio::sync::Barrier::new(6));
    let origin = Arc::new(std::sync::OnceLock::<Instant>::new());
    let mut tasks = Vec::new();
    for (i, kind) in arm.routes().into_iter().enumerate() {
        let mut send = client(addr).await;
        let synchronize = barrier.clone();
        let epoch = origin.clone();
        let times = schedule.get(i).cloned().unwrap_or_default();
        assert!(times.is_empty() || times.len() == count);
        tasks.push(tokio::spawn(async move {
            synchronize.wait().await;
            let start = *epoch.get().unwrap();
            let mut offsets = Vec::with_capacity(count);
            let mut durations = Vec::with_capacity(count);
            for j in 0..count {
                if let Some(offset) = times.get(j) {
                    let due = start + Duration::from_micros(*offset);
                    if Instant::now() < due {
                        tokio::time::sleep_until(due.into()).await;
                    }
                }
                let mut req = traffic_request(kind, (i + 1) as u128, order, j);
                if profile_writes && kind == "write" {
                    req.headers_mut()
                        .insert("x-bench-write", (i * count + j).into());
                }
                let sent = Instant::now();
                let resp = send.send_request(req).await.unwrap();
                let status = resp.status();
                let body = resp.into_body().collect().await.unwrap().to_bytes();
                let elapsed = sent.elapsed().as_micros() as u64;
                assert_eq!(
                    status,
                    StatusCode::OK,
                    "{kind}: {}",
                    String::from_utf8_lossy(&body)
                );
                offsets.push((sent - start).as_micros() as u64);
                durations.push(elapsed);
            }
            json!({"route":kind,"start_us":offsets,"service_us":durations})
        }));
    }
    origin.set(Instant::now()).unwrap();
    barrier.wait().await;
    let mut results = Vec::new();
    for task in tasks {
        results.push(task.await.unwrap());
    }
    results
}

async fn sample(pool: PgPool, stop: Arc<AtomicBool>) -> (i64, i64, BTreeMap<String, i64>, usize) {
    let mut waits = BTreeMap::new();
    let mut max_age = 0;
    let mut peak_backlog = 0;
    let mut n = 0;
    while !stop.load(Ordering::Acquire) {
        let rows:Vec<(String,i64)>=sqlx::query_as(
            "SELECT application_name || '/' || coalesce(wait_event_type || '/' || wait_event,'on CPU or runnable'),count(*)
             FROM pg_stat_activity WHERE datname=current_database() AND pid<>pg_backend_pid()
             AND state='active' GROUP BY 1")
             .fetch_all(&pool).await.unwrap();
        for (key, count) in rows {
            *waits.entry(key).or_default() += count;
        }
        let (left, age): (i64, i64) = sqlx::query_as(
            "SELECT count(*), coalesce(extract(epoch FROM clock_timestamp()-min(accepted_at))*1000,0)::bigint
             FROM reputation_events",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        max_age = max_age.max(age);
        peak_backlog = peak_backlog.max(left);
        n += 1;
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    (max_age, peak_backlog, waits, n)
}

async fn db_stats(pool: &PgPool) -> Value {
    let raw:String=sqlx::query_scalar("SELECT json_build_object('lsn',pg_current_wal_insert_lsn()::text,
        'wal_write',wal_write,'wal_sync',wal_sync,'wal_write_ms',wal_write_time,'wal_sync_ms',wal_sync_time,
        'deadlocks',(SELECT deadlocks FROM pg_stat_database WHERE datname=current_database()))::text FROM pg_stat_wal")
        .fetch_one(pool).await.unwrap();
    serde_json::from_str(&raw).unwrap()
}

async fn statement_profile(pool: &PgPool) {
    let rows:Vec<String>=sqlx::query_scalar("SELECT json_build_object('id',queryid,'sql',left(regexp_replace(query,'[[:space:]]+',' ','g'),220),
        'calls',calls,'exec_ms',total_exec_time,'wal',wal_bytes,'hits',shared_blks_hit,'reads',shared_blks_read,
        'read_ms',shared_blk_read_time,'write_ms',shared_blk_write_time,'dirtied',shared_blks_dirtied,
        'writes',shared_blks_written,'temp_reads',temp_blks_read,'temp_writes',temp_blks_written)::text
        FROM pg_stat_statements WHERE dbid=(SELECT oid FROM pg_database WHERE datname=current_database()) AND calls>0
        ORDER BY total_exec_time DESC").fetch_all(pool).await.unwrap();
    for row in rows {
        println!("SQLSTAT {row}");
    }
}

async fn window(pool: PgPool, size: i32, arm: Arm) {
    dev_seed::apply(&pool).await.unwrap();
    authors(&pool, size).await;
    project(&pool, size).await;
    historical(&pool).await;
    sqlx::query("UPDATE principals SET created_at=now()-interval '30 days' WHERE id=ANY($1)")
        .bind(vec![Uuid::from_u128(1), Uuid::from_u128(2)])
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("CREATE EXTENSION pg_stat_statements")
        .execute(&pool)
        .await
        .unwrap();
    if arm.producer {
        reputation::set_activation(&pool, true, "scratch warmup")
            .await
            .unwrap();
    }
    refresh(&pool, true).await.unwrap();
    sqlx::query("ANALYZE").execute(&pool).await.unwrap();
    let url = pool.connect_options().to_url_lossy();
    let serving = |name| {
        vink_store_postgres::connect(
            url.as_str(),
            vink_store_postgres::PoolSettings::serving(name),
        )
    };
    let probe = std::env::var_os("VINK_BENCH_WRITE_TIMING").map(|_| write_timing::Probe::default());
    let app_db = if probe.is_some() {
        let settings = vink_store_postgres::PoolSettings::serving("648 app");
        let options = pool
            .connect_options()
            .as_ref()
            .clone()
            .application_name(settings.application_name);
        PgPoolOptions::new()
            .max_connections(settings.max_connections)
            .acquire_timeout(settings.acquire_timeout)
            .acquire_time_level("debug".parse().unwrap())
            .connect_with(options)
            .await
            .unwrap()
    } else {
        serving("648 app").await.unwrap()
    };
    let worker_db = serving("648 worker").await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = public_router(&app_db, true);
    let router = match &probe {
        Some(probe) => probe.router(router, app_db.clone()),
        None => router,
    };
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    // Each arm starts after identical warm source commands with zero outstanding debt.
    // Keep the other worker jobs and process overhead in every process-mode arm.
    let mut launched = process_worker().then(|| WorkerProcess::spawn(url.as_str(), arm.worker));
    if let Some(worker) = launched.as_mut() {
        assert_eq!(worker.wait_for_events(0).await, 0);
    }
    streams(addr, arm, 1, 20, &[]).await;
    let warm = if arm.producer { 40 } else { 0 };
    let reputation_process = launched.is_some() && arm.worker;
    let warmed = if let Some(worker) = launched.as_mut().filter(|_| reputation_process) {
        worker.wait_for_events(warm).await
    } else {
        reputation_projection::consume_batch(&worker_db, 64)
            .await
            .unwrap()
            .events
    };
    assert_eq!(warmed, warm);
    refresh(&pool, true).await.unwrap();
    sqlx::query("SELECT pg_stat_statements_reset(0,(SELECT oid FROM pg_database WHERE datname=current_database()),0)")
        .execute(&pool).await.unwrap();
    let worker_cpu = launched.as_ref().map(WorkerProcess::cpu_s);
    let n = requests();
    let produced = if arm.producer { 2 * n as i64 } else { 0 };
    let schedule: Vec<Vec<u64>> = std::env::var("VINK_BENCH_ARRIVALS")
        .ok()
        .map(|s| serde_json::from_str(&s).unwrap())
        .unwrap_or_default();
    assert!(schedule.is_empty() || schedule.len() == 5);
    let before = db_stats(&pool).await;
    let cpu = cpu_sample(&pool).await;
    let stop = Arc::new(AtomicBool::new(false));
    let monitor = tokio::spawn(sample(pool.clone(), stop.clone()));
    let done = Arc::new(AtomicBool::new(false));
    let finished = done.clone();
    let consumer = worker_db.clone();
    let background = tokio::spawn(async move {
        let mut applied = 0;
        if arm.worker && !reputation_process {
            loop {
                let n = reputation_projection::consume_batch(&consumer, 64)
                    .await
                    .unwrap()
                    .events;
                applied += n;
                if finished.load(Ordering::Acquire) && n == 0 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
        applied
    });
    let start = Instant::now();
    let requests = streams(addr, arm, 21, n, &schedule).await;
    let foreground = start.elapsed();
    done.store(true, Ordering::Release);
    let applied = if let Some(worker) = launched.as_mut().filter(|_| reputation_process) {
        worker.wait_for_events(warm + produced as usize).await - warm
    } else {
        background.await.unwrap()
    };
    let drain = start.elapsed() - foreground;
    stop.store(true, Ordering::Release);
    let (age, peak_backlog, waits, samples) = monitor.await.unwrap();
    let after = db_stats(&pool).await;
    let cpu = cpu_sample(&pool).await - cpu;
    assert_eq!(after["deadlocks"], before["deadlocks"], "scratch deadlock");
    let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM reputation_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(applied as i64 + remaining, produced);
    if arm.worker {
        assert_eq!(remaining, 0);
    }
    let wal: i64 =
        sqlx::query_scalar("SELECT pg_wal_lsn_diff($1::text::pg_lsn,$2::text::pg_lsn)::bigint")
            .bind(after["lsn"].as_str())
            .bind(before["lsn"].as_str())
            .fetch_one(&pool)
            .await
            .unwrap();
    println!(
        "WINDOW {}",
        json!({"foreground_us":foreground.as_micros() as u64,"drain_us":drain.as_micros() as u64,
        "wal_bytes":wal,"before":before,"after":after,"cpu_s":cpu,"max_sampled_age_ms":age,
        "sampled_states":waits,"samples":samples,"applied":applied,"remaining":remaining,
        "peak_sampled_backlog":peak_backlog,
        "worker":if reputation_process {"process"} else if arm.worker {"inline"} else {"none"},
        "worker_cpu_s":launched.as_ref().map(WorkerProcess::cpu_s).zip(worker_cpu).map(|(a,b)|a-b),
        "streams":requests})
    );
    if let Some(probe) = probe {
        probe.report();
    }
    statement_profile(&pool).await;
    server.abort();
    let _ = server.await;
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "factorial producer/worker/read qualification; requires scratch pg_stat_statements"]
async fn mixed_factorial(pool: PgPool) {
    let size = std::env::var("VINK_BENCH_AUTHORS")
        .unwrap_or_else(|_| "10000".into())
        .parse()
        .unwrap();
    assert!(matches!(size, 10_000 | 100_000 | 1_000_000));
    let arm = Arm::named(&std::env::var("VINK_BENCH_ARM").unwrap_or_else(|_| "all".into()));
    match std::env::var("VINK_BENCH_RUNTIME").as_deref() {
        Ok("multi") => {
            // Give network sockets and every pool the same multithreaded executor.
            let options = pool.connect_options().as_ref().clone();
            tokio::task::spawn_blocking(move || {
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(4)
                    .enable_all()
                    .build()
                    .unwrap()
                    .block_on(async {
                        let pool = PgPoolOptions::new()
                            .max_connections(5)
                            .connect_with(options)
                            .await
                            .unwrap();
                        window(pool, size, arm).await;
                    })
            })
            .await
            .unwrap();
        }
        Err(_) | Ok("single") => window(pool, size, arm).await,
        _ => panic!("unknown benchmark runtime"),
    }
}
