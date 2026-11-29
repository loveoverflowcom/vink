//! Scratch-only TCP/HTTP mixed-load qualification. No external database or HTTP target is taken
//! from request arguments: SQLx provisions the database and the router binds a fresh loopback port.
use super::*;
use crate::reputation_http::{authors, fixture_handle, historical, project, public_router};
use hyper::client::conn::http1;
use hyper_util::rt::TokioIo;
use sqlx::AssertSqlSafe;
use std::sync::atomic::{AtomicBool, Ordering};
use vink_app::persistence::{
    reputation, reputation_projection,
    reputation_read::{ENTRIES_SQL, SCORE_SQL},
    reputation_statistics::refresh,
};

pub(super) async fn client(addr: SocketAddr) -> http1::SendRequest<Body> {
    let socket = tokio::net::TcpStream::connect(addr).await.unwrap();
    socket.set_nodelay(true).unwrap();
    let (send, conn) = http1::handshake(TokioIo::new(socket)).await.unwrap();
    tokio::spawn(conn);
    send
}

pub(super) fn traffic_request(kind: &str, actor: u128, start: i64, i: usize) -> Request<Body> {
    let handle = fixture_handle(100 + i as u128 % 200);
    let path = match kind {
        "write" => format!("/api/v1/works/{}/endorsement/me", dev_seed::SAMPLE_WORK),
        "score" => format!("/api/v1/reputation/authors/{handle}"),
        "board" => "/api/v1/reputation/boards/rating/week".into(),
        _ => format!("/api/v1/authors/{handle}"),
    };
    if kind == "write" {
        let order = start + i as i64;
        Request::put(path).header(header::HOST,"localhost").header(header::ORIGIN,ORIGIN)
                .header("x-test-principal",Uuid::from_u128(actor).to_string())
                .header(header::CONTENT_TYPE,"application/json").body(Body::from(json!({
                    "command_key":Uuid::now_v7(),"expected_order":order,"endorsed":order%2==1,"revision_id":dev_seed::SAMPLE_REVISION
                }).to_string())).unwrap()
    } else {
        Request::get(path)
            .header(header::HOST, "localhost")
            .body(Body::empty())
            .unwrap()
    }
}

async fn traffic(addr: SocketAddr, kind: &str, actor: u128, start: i64, count: usize) -> Vec<u128> {
    let mut send = client(addr).await;
    let mut times = Vec::with_capacity(count);
    for i in 0..count {
        let request = traffic_request(kind, actor, start, i);
        let clock = Instant::now();
        let resp = send.send_request(request).await.unwrap();
        let status = resp.status();
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        times.push(clock.elapsed().as_micros());
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    }
    times
}

fn quantiles(label: &str, mut times: Vec<u128>) {
    times.sort_unstable();
    let q = |p: usize| times[(times.len() * p).div_ceil(100) - 1];
    println!(
        "{label} n={} us p50={} p95={} p99={}",
        times.len(),
        q(50),
        q(95),
        q(99)
    );
}

async fn plans(pool: &PgPool, week: i64) {
    let generation:i64=sqlx::query_scalar("SELECT max(generation) FROM reputation_board_generations WHERE calendar='week' AND period=$1 AND board='rating'")
        .bind(week).fetch_one(pool).await.unwrap();
    let score = sqlx::query_scalar::<_, String>(AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, BUFFERS) {SCORE_SQL}"
    )))
    .bind(fixture_handle(100))
    .fetch_all(pool)
    .await
    .unwrap();
    let board = sqlx::query_scalar::<_, String>(AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, BUFFERS) {ENTRIES_SQL}"
    )))
    .bind("week")
    .bind(week)
    .bind("rating")
    .bind(generation)
    .bind(100_i64)
    .fetch_all(pool)
    .await
    .unwrap();
    println!(
        "score plan\n{}\nentries plan\n{}",
        score.join("\n"),
        board.join("\n")
    );
}

pub(super) async fn cpu_sample(pool: &PgPool) -> f64 {
    let mut ids: Vec<i32> =
        sqlx::query_scalar("SELECT pid FROM pg_stat_activity WHERE datname=current_database()")
            .fetch_all(pool)
            .await
            .unwrap();
    ids.push(std::process::id() as i32);
    let ps = std::process::Command::new("ps")
        .args([
            "-o",
            "time=",
            "-p",
            &ids.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(","),
        ])
        .output()
        .unwrap();
    assert!(ps.status.success());
    String::from_utf8(ps.stdout)
        .unwrap()
        .lines()
        .map(|s| {
            s.trim()
                .split(':')
                .fold(0.0, |acc, x| acc * 60.0 + x.parse::<f64>().unwrap())
        })
        .sum()
}

async fn measure(pool: PgPool, size: i32) {
    dev_seed::apply(&pool).await.unwrap();
    authors(&pool, size).await;
    project(&pool, size).await;
    let (week, _) = historical(&pool).await;
    sqlx::query("UPDATE principals SET created_at=now()-interval '30 days' WHERE id=ANY($1)")
        .bind(vec![Uuid::from_u128(1), Uuid::from_u128(2)])
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("ANALYZE").execute(&pool).await.unwrap();
    refresh(&pool, true).await.unwrap();
    sqlx::query("ANALYZE reputation_board_entries")
        .execute(&pool)
        .await
        .unwrap();
    plans(&pool, week).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    // App, worker and sampler use independent connections, as in the serving processes.
    use sqlx::ConnectOptions;
    let url = pool.connect_options().to_url_lossy();
    let serving = |name| {
        vink_store_postgres::connect(
            url.as_str(),
            vink_store_postgres::PoolSettings::serving(name),
        )
    };
    let app_db = serving("648 fixture app").await.unwrap();
    let worker_db = serving("648 fixture worker").await.unwrap();
    let app = public_router(&app_db, true);
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut order = 1;
    for enabled in [false, true] {
        if enabled {
            reputation::set_activation(&pool, true, "scratch mixed load")
                .await
                .unwrap();
        }
        let done = Arc::new(AtomicBool::new(false));
        let finished = done.clone();
        let monitor_db = pool.clone();
        let monitor = tokio::spawn(async move {
            let mut samples = 0;
            let mut waits = 0i64;
            let mut max_waiters = 0;
            let mut max_age_ms = 0i64;
            while !finished.load(Ordering::Acquire) {
                let (waiting,age):(i64,i64)=sqlx::query_as("SELECT
                    (SELECT count(*) FROM pg_stat_activity WHERE datname=current_database() AND wait_event_type='Lock'),
                    coalesce((SELECT (extract(epoch FROM clock_timestamp()-min(accepted_at))*1000)::bigint FROM reputation_events),0)")
                    .fetch_one(&monitor_db).await.unwrap();
                samples += 1;
                waits += i64::from(waiting > 0);
                max_waiters = max_waiters.max(waiting);
                max_age_ms = max_age_ms.max(age);
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            (samples, waits, max_waiters, max_age_ms)
        });
        let finished = done.clone();
        let worker_db = worker_db.clone();
        let worker = tokio::spawn(async move {
            let mut events = 0;
            if enabled {
                loop {
                    let r = reputation_projection::consume_batch(&worker_db, 64)
                        .await
                        .unwrap();
                    events += r.events;
                    if finished.load(Ordering::Acquire) && r.events == 0 {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }
            events
        });
        let (a, b) = tokio::join!(
            traffic(addr, "write", 1, order, 20),
            traffic(addr, "write", 2, order, 20)
        );
        assert_eq!(a.len() + b.len(), 40);
        order += 20;
        let wal: String = sqlx::query_scalar("SELECT pg_current_wal_insert_lsn()::text")
            .fetch_one(&pool)
            .await
            .unwrap();
        let cpu_before = cpu_sample(&pool).await;
        let start = Instant::now();
        let (mut a, b, profile, score, board) = tokio::join!(
            traffic(addr, "write", 1, order, 200),
            traffic(addr, "write", 2, order, 200),
            traffic(addr, "profile", 0, 0, 200),
            traffic(addr, if enabled { "score" } else { "profile" }, 0, 0, 200),
            traffic(addr, if enabled { "board" } else { "profile" }, 0, 0, 200)
        );
        order += 200;
        let elapsed = start.elapsed();
        done.store(true, Ordering::Release);
        let (samples, waits, max_waiters, age) = monitor.await.unwrap();
        let events = worker.await.unwrap();
        let drain = start.elapsed() - elapsed;
        let wal: i64 = sqlx::query_scalar(
            "SELECT pg_wal_lsn_diff(pg_current_wal_insert_lsn(),$1::text::pg_lsn)::bigint",
        )
        .bind(wal)
        .fetch_one(&pool)
        .await
        .unwrap();
        println!(
            "cpu_seconds_before={cpu_before:.2} after={:.2} (test process + connected scratch DB backends)",
            cpu_sample(&pool).await
        );
        let (ledger,deadlocks):(i64,i64)=sqlx::query_as("SELECT (SELECT count(*) FROM reputation_ledger),deadlocks FROM pg_stat_database WHERE datname=current_database()")
            .fetch_one(&pool).await.unwrap();
        println!("ledger_rows={ledger} deadlocks={deadlocks}");
        println!(
            "size={size} enabled={enabled} mixed_ms={} drain_upper_ms={} applied={events} wal_bytes={wal} sampled_lock_intervals={waits}/{samples} max_waiters={max_waiters} max_sampled_backlog_age_ms={age}",
            elapsed.as_millis(),
            drain.as_millis()
        );
        a.extend(b);
        quantiles("Tham HTTP", a);
        quantiles("author HTTP", profile);
        quantiles(
            if enabled {
                "score HTTP"
            } else {
                "reference profile B"
            },
            score,
        );
        quantiles(
            if enabled {
                "board HTTP"
            } else {
                "reference profile C"
            },
            board,
        );
        if enabled {
            assert_eq!(events, 440);
        }
    }
    server.abort();
    let _ = server.await;
}
#[sqlx::test(migrations = "./migrations")]
#[ignore = "scratch mixed load over loopback TCP"]
async fn mixed_http_10k(pool: PgPool) {
    measure(pool, 10_000).await;
}
#[sqlx::test(migrations = "./migrations")]
#[ignore = "scratch mixed load over loopback TCP"]
async fn mixed_http_100k(pool: PgPool) {
    measure(pool, 100_000).await;
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "balanced producer-only comparison on loopback TCP"]
async fn matched_producer_http(pool: PgPool) {
    dev_seed::apply(&pool).await.unwrap();
    authors(&pool, 10_000).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = public_router(&pool, false);
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut order = 1;
    let mut pooled = [Vec::new(), Vec::new()];
    // Two balanced ABBA blocks. The source stays in the same final state after each pair of writes.
    // No consumer or Reputation reads run. Every round uses identical legacy profile traffic.
    for (round, on) in [false, true, true, false, true, false, false, true]
        .into_iter()
        .enumerate()
    {
        reputation::set_activation(&pool, on, "matched source comparison")
            .await
            .unwrap();
        let (a, b, _) = tokio::join!(
            traffic(addr, "write", 1, order, 50),
            traffic(addr, "write", 2, order, 50),
            traffic(addr, "profile", 0, 0, 100)
        );
        assert_eq!(a.len() + b.len(), 100);
        order += 50;
        let wal: String = sqlx::query_scalar("SELECT pg_current_wal_insert_lsn()::text")
            .fetch_one(&pool)
            .await
            .unwrap();
        let (mut a, b, reads) = tokio::join!(
            traffic(addr, "write", 1, order, 500),
            traffic(addr, "write", 2, order, 500),
            traffic(addr, "profile", 0, 0, 1000)
        );
        order += 500;
        a.extend(b);
        pooled[usize::from(on)].extend_from_slice(&a);
        let bytes: i64 = sqlx::query_scalar(
            "SELECT pg_wal_lsn_diff(pg_current_wal_insert_lsn(),$1::text::pg_lsn)::bigint",
        )
        .bind(wal)
        .fetch_one(&pool)
        .await
        .unwrap();
        println!("matched round={round} enabled={on} wal_bytes={bytes}");
        quantiles("source HTTP", a);
        quantiles("matched profile HTTP", reads);
    }
    let [off, on] = pooled;
    quantiles("matched source OFF pooled", off);
    quantiles("matched source ON pooled", on);
    server.abort();
    let _ = server.await;
}

/// Exercise the production withdrawal producer and a real HTTP unlike while its worker holds
/// the projection transaction. An independently identified sentinel measures queue service next.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "scratch lifecycle fan-out over live entitlements"]
async fn withdrawal_fanout_and_concurrent_write(pool: PgPool) {
    const N: i32 = 2_000;
    dev_seed::apply(&pool).await.unwrap();
    authors(&pool, N).await;
    sqlx::query("UPDATE principals SET created_at=now()-interval '30 days'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO work_endorsements(work_id,revision_id,actor_id,selected,version,accepted_order)
        SELECT $1,$2,lpad(to_hex(n),32,'0')::uuid,true,2,2 FROM generate_series(1,$3) n")
        .bind(dev_seed::SAMPLE_WORK).bind(dev_seed::SAMPLE_REVISION).bind(N).execute(&pool).await.unwrap();
    reputation::set_activation(&pool, true, "scratch withdrawal")
        .await
        .unwrap();
    reputation_projection::backfill(&pool, true)
        .await
        .unwrap()
        .unwrap();
    let active = || {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM reputation_entitlements WHERE work_id=$1 AND effective",
        )
        .bind(dev_seed::SAMPLE_WORK)
        .fetch_one(&pool)
    };
    assert_eq!(active().await.unwrap(), i64::from(N));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = public_router(&pool, true);
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    sqlx::query("DELETE FROM publications WHERE work_id=$1")
        .bind(dev_seed::SAMPLE_WORK)
        .execute(&pool)
        .await
        .unwrap();
    let initial:time::OffsetDateTime=sqlx::query_scalar("SELECT accepted_at FROM reputation_events WHERE kind='work' AND work_id=$1 ORDER BY id LIMIT 1")
        .bind(dev_seed::SAMPLE_WORK).fetch_one(&pool).await.unwrap();
    let peer = pool.clone();
    let worker = tokio::spawn(async move {
        let start = Instant::now();
        assert_eq!(
            reputation_projection::consume_batch(&peer, 1)
                .await
                .unwrap()
                .events,
            1
        );
        start.elapsed()
    });
    tokio::time::timeout(Duration::from_secs(10),async{
        while !sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT FROM pg_locks WHERE locktype='advisory' AND granted AND database=(SELECT oid FROM pg_database WHERE datname=current_database()))")
            .fetch_one(&pool).await.unwrap(){tokio::task::yield_now().await;}
    }).await.unwrap();
    assert!(!worker.is_finished());
    let sentinel = Uuid::now_v7();
    let queued: time::OffsetDateTime = sqlx::query_scalar(
        "INSERT INTO reputation_events(kind,activation_epoch,work_id,work_public,accepted_at)
        VALUES('work',1,$1,true,now()) RETURNING accepted_at",
    )
    .bind(sentinel)
    .fetch_one(&pool)
    .await
    .unwrap();
    let latency = traffic(addr, "write", 1, 2, 1).await[0];
    let overlap = !worker.is_finished();
    let time = worker.await.unwrap();
    assert_eq!(active().await.unwrap(), 0);
    let applied: time::OffsetDateTime = sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(&pool)
        .await
        .unwrap();
    while reputation_projection::consume_batch(&pool, 64)
        .await
        .unwrap()
        .events
        > 0
    {}
    let observed: time::OffsetDateTime = sqlx::query_scalar(
        "SELECT clock_timestamp() FROM reputation_work_facts WHERE work_id=$1 AND work_public",
    )
    .bind(sentinel)
    .fetch_one(&pool)
    .await
    .unwrap();
    println!(
        "withdrawal active_before={N} active_after=0 service_ms={} accepted_to_observed_ms={} HTTP_unlike_us={latency} completed_during_worker={overlap} next_marker_lag_upper_ms={}",
        time.as_millis(),
        (applied - initial).whole_milliseconds(),
        (observed - queued).whole_milliseconds()
    );
    server.abort();
    let _ = server.await;
}
