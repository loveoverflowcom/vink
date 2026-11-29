//! Scratch-only SQLx timings scoped to one measured synthetic PUT. Store records in memory
//! and emit them after the foreground and worker windows have ended.
use super::*;
use axum::{extract::Request as HttpRequest, middleware::Next, response::Response};
use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::Mutex,
};
use tracing::{
    Event, Subscriber,
    field::{Field, Visit},
};
use tracing_subscriber::{Layer, layer::Context, prelude::*};

tokio::task_local! {
    static CALLS: RefCell<Vec<(u64, u64, u64)>>;
    static ORIGIN: Instant;
}

#[derive(Clone, Default)]
pub(super) struct Probe {
    names: Arc<Mutex<HashMap<u64, String>>>,
    requests: Arc<Mutex<Vec<Value>>>,
}

#[derive(Default)]
struct Timing {
    summary: String,
    sql: String,
    elapsed_ns: Option<u64>,
}

impl Visit for Timing {
    fn record_f64(&mut self, field: &Field, value: f64) {
        if matches!(field.name(), "elapsed_secs" | "acquired_after_secs") {
            self.elapsed_ns = Some((value * 1e9).round() as u64);
        }
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        match field.name() {
            "db.statement" => self.sql = value.trim().to_owned(),
            "summary" => self.summary = value.to_owned(),
            _ => {}
        }
    }
    fn record_debug(&mut self, _: &Field, _: &dyn std::fmt::Debug) {}
}

impl<S: Subscriber> Layer<S> for Probe {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let Ok(observed) = ORIGIN.try_with(|start| start.elapsed().as_nanos() as u64) else {
            return;
        };
        let mut data = Timing::default();
        event.record(&mut data);
        let Some(ns) = data.elapsed_ns else { return };
        let label = if event.metadata().target() == "sqlx::pool::acquire" {
            "acquire"
        } else if data.sql.is_empty() {
            &data.summary
        } else {
            &data.sql
        };
        let mut hash = DefaultHasher::new();
        label.hash(&mut hash);
        let id = hash.finish();
        self.names
            .lock()
            .unwrap()
            .entry(id)
            .or_insert_with(|| label.to_owned());
        CALLS.with(|calls| calls.borrow_mut().push((id, ns, observed)));
    }
}

impl Probe {
    pub(super) fn router(&self, router: Router, pool: PgPool) -> Router {
        let probe = self.clone();
        let filter = tracing_subscriber::filter::filter_fn(|m| {
            matches!(m.target(), "sqlx::query" | "sqlx::pool::acquire")
        });
        tracing::subscriber::set_global_default(
            tracing_subscriber::registry().with(self.clone().with_filter(filter)),
        )
        .expect("one instrumented cell per test process");
        router.layer(axum::middleware::from_fn(
            move |request: HttpRequest, next: Next| {
                let (probe, pool) = (probe.clone(), pool.clone());
                async move {
                    let Some(index) = request
                        .headers()
                        .get("x-bench-write")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.parse::<usize>().ok())
                    else {
                        return next.run(request).await;
                    };
                    let start = Instant::now();
                    let size = pool.size();
                    let idle = pool.num_idle();
                    let (response, calls) = ORIGIN
                        .scope(
                            start,
                            CALLS.scope(RefCell::new(Vec::new()), async {
                                let response: Response = next.run(request).await;
                                (response, CALLS.with(RefCell::take))
                            }),
                        )
                        .await;
                    let elapsed_ns = start.elapsed().as_nanos() as u64;
                    probe
                        .requests
                        .lock()
                        .unwrap()
                        .push(json!([index, size, idle, elapsed_ns, calls]));
                    response
                }
            },
        ))
    }
    pub(super) fn report(&self) {
        let requests = self.requests.lock().unwrap();
        assert_eq!(requests.len(), 400);
        let names = self.names.lock().unwrap();
        let required = ["acquire", "COMMIT"].map(|label| {
            *names
                .iter()
                .find(|(_, name)| name.as_str() == label)
                .unwrap_or_else(|| panic!("missing {label} timing"))
                .0
        });
        let mut indices = Vec::new();
        for request in requests.iter() {
            indices.push(request[0].as_u64().unwrap());
            let calls = request[4].as_array().unwrap();
            assert!(
                required
                    .iter()
                    .all(|id| calls.iter().any(|c| c[0].as_u64() == Some(*id)))
            );
        }
        indices.sort_unstable();
        assert!(indices.into_iter().eq(0..400));
        println!(
            "WRITE_TIMING {}",
            json!({"names":*names,"requests":*requests})
        );
    }
}
