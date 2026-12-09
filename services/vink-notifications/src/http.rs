//! The private contract v1 (`contracts/rpc/v1`), served as two routers on two Unix sockets
//! (T-07 CHOICE-21 A):
//!
//! - **ingest** (App relay, `vink-worker`): `POST /v1/ingest`.
//! - **inbox** (App Gateway, `vink-app`): `/v1/inboxes/{recipient}/…` count, groups, seen, read,
//!   mark-all-read.
//!
//! Each socket answers only connections whose OS peer user is its configured caller; a header,
//! body field or address is never evidence of a caller, and a route of one scope does not exist
//! on the other socket. Both expose `/health/live` and `/health/ready`. The recipient in an inbox
//! path is the principal the Gateway resolved from the session; the service cannot check it and
//! trusts only the authenticated Gateway to choose it (K5).

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::connect_info::ConnectInfo;
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::postgres::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::persistence::{self, SchemaState};
use crate::proto::{
    inbox_pb, ingest_pb, mark_all_read_answer_to_proto, page_to_proto, read_answer_to_proto,
    seen_answer_to_proto,
};
use crate::rollup::MAX_STALENESS_SECONDS;
use crate::server::Peer;
use crate::store::{self, Command, InboxError};
use crate::web_push::{Epoch, bindings::Push};

mod web_push;

pub mod wire;

/// Bound on one call, below the relay's send timeout (10 s) and the Gateway's call budget.
pub const DEADLINE: Duration = Duration::from_secs(5);
/// Events per ingest call; equals the relay's `MAX_BATCH`.
pub const MAX_BATCH: usize = 100;
/// Request body limit: a full batch of maximal envelopes plus framing.
pub const MAX_BODY_BYTES: usize = 1024 * 1024;
const MAX_COMMAND_KEY: usize = 128;

/// Which socket a router serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Ingest,
    Inbox,
}

impl Scope {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ingest => "ingest",
            Self::Inbox => "inbox",
        }
    }
}

pub type Clock = Arc<dyn Fn() -> OffsetDateTime + Send + Sync>;

#[derive(Clone)]
pub struct NotificationState {
    pool: PgPool,
    caller_uid: Option<u32>,
    scope: Scope,
    clock: Clock,
    deadline: Duration,
    push_epoch: Option<Arc<Epoch>>,
    push: Option<Arc<Push>>,
}

impl NotificationState {
    pub fn new(pool: PgPool, scope: Scope, caller_uid: Option<u32>) -> Self {
        Self {
            pool,
            caller_uid,
            scope,
            clock: Arc::new(OffsetDateTime::now_utc),
            deadline: DEADLINE,
            push_epoch: None,
            push: None,
        }
    }

    /// Replaces the wall clock (tests of retention and late delivery).
    pub fn with_clock(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    pub fn with_deadline(mut self, deadline: Duration) -> Self {
        self.deadline = deadline;
        self
    }

    pub fn with_push_epoch(mut self, epoch: Arc<Epoch>) -> Self {
        self.push_epoch = Some(epoch);
        self
    }

    pub fn with_push(mut self, push: Arc<Push>) -> Self {
        self.push = Some(push);
        self
    }

    fn now(&self) -> OffsetDateTime {
        (self.clock)()
    }
}

fn error_message(code: &'static str) -> &'static str {
    match code {
        "caller_unauthenticated" => "this socket answers only its configured caller",
        "invalid_request" => "the request does not match the contract",
        "batch_too_large" => "too many events in one call",
        "invalid_snapshot" => "unknown or future inbox snapshot",
        "invalid_cursor" => "unknown cursor",
        "invalid_group_version" => "the group never had that version",
        "idempotency_key_reused" => "this command key was used for another command",
        "not_found" => "no such group in this inbox",
        "deadline_exceeded" => "the call did not finish in time",
        "unknown_route" => "this socket has no such route",
        "recovering" => "the inbox is being reconciled after a restore",
        "unsupported_media_type" => "the request content type is not supported",
        "not_acceptable" => "the requested response media type is not supported",
        _ => "the notification store is unavailable",
    }
}

/// A contract error: fixed code and message, never echoing input.
#[cfg(test)]
fn error(status: StatusCode, code: &'static str) -> Response {
    error_in(wire::WireFormat::Json, status, code)
}

fn error_in(format: wire::WireFormat, status: StatusCode, code: &'static str) -> Response {
    wire::encode_error(format, status, code, error_message(code))
}

fn ok(body: Value) -> Response {
    let mut response = (StatusCode::OK, axum::Json(body)).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn fallback_unknown_route(headers: HeaderMap) -> Response {
    error_in(
        wire::negotiate_accept_lenient(&headers),
        StatusCode::NOT_FOUND,
        "unknown_route",
    )
}

/// The router for one socket.
pub fn router(state: NotificationState) -> Router {
    let contract = match state.scope {
        Scope::Ingest => Router::new().route("/v1/ingest", post(ingest)),
        Scope::Inbox => Router::new()
            .route("/v1/inboxes/{recipient}/count", get(count))
            .route("/v1/inboxes/{recipient}/groups", get(groups))
            .route("/v1/inboxes/{recipient}/seen", post(seen))
            .route("/v1/inboxes/{recipient}/read", post(read))
            .route("/v1/inboxes/{recipient}/mark-all-read", post(mark_all_read))
            .merge(web_push::routes()),
    }
    .layer(middleware::from_fn_with_state(state.clone(), deadline))
    .layer(middleware::from_fn_with_state(
        state.clone(),
        authenticate_caller,
    ))
    .layer(DefaultBodyLimit::max(MAX_BODY_BYTES));
    Router::new()
        .route(
            "/health/live",
            get(|| async { ok(json!({ "status": "live" })) }),
        )
        .route("/health/ready", get(ready))
        .merge(contract)
        .fallback(|headers: HeaderMap| async move { fallback_unknown_route(headers) })
        .with_state(state)
}

/// Fails closed: no configured caller, an unknown peer or another user is refused before the
/// body is read.
async fn authenticate_caller(
    State(state): State<NotificationState>,
    request: Request,
    next: Next,
) -> Response {
    let format = wire::negotiate_accept_lenient(request.headers());
    let peer = request
        .extensions()
        .get::<ConnectInfo<Peer>>()
        .map(|info| info.0);
    let peer_uid = peer.and_then(|peer| peer.uid);
    match state.caller_uid {
        Some(allowed) if peer_uid == Some(allowed) => next.run(request).await,
        Some(_) => {
            tracing::warn!(
                scope = state.scope.label(),
                ?peer_uid,
                "call refused: peer is not the configured caller"
            );
            error_in(format, StatusCode::UNAUTHORIZED, "caller_unauthenticated")
        }
        None => {
            tracing::warn!(
                scope = state.scope.label(),
                "call refused: no caller is configured"
            );
            error_in(format, StatusCode::UNAUTHORIZED, "caller_unauthenticated")
        }
    }
}

/// Bounds the whole call; a dropped transaction rolls back, so a timed-out ingest applied nothing
/// unless it already committed (the relay then gets `already_applied` on retry).
async fn deadline(
    State(state): State<NotificationState>,
    request: Request,
    next: Next,
) -> Response {
    let format = wire::negotiate_accept_lenient(request.headers());
    match tokio::time::timeout(state.deadline, next.run(request)).await {
        Ok(response) => response,
        Err(_) => error_in(format, StatusCode::SERVICE_UNAVAILABLE, "deadline_exceeded"),
    }
}

/// While an operator reconciles after a restore, inbox reads and commands are refused with
/// `503 recovering`: a projection that may be behind or ahead of the App is never served as
/// current (contract §1.3 step 5). Ingest is not gated, so the App relay's replay can run.
/// Called by each inbox handler after its own request checks, so a malformed request is still
/// `400` before any database call.
async fn recovery_gate(format: wire::WireFormat, state: &NotificationState) -> Option<Response> {
    match store::recovery(&state.pool).await {
        Ok(recovery) if !recovery.recovering => None,
        Ok(_) => Some(error_in(
            format,
            StatusCode::SERVICE_UNAVAILABLE,
            "recovering",
        )),
        Err(failure) => {
            tracing::warn!(
                error = store::error_class(&failure),
                "recovery gate unreadable"
            );
            Some(error_in(
                format,
                StatusCode::SERVICE_UNAVAILABLE,
                "dependency_unavailable",
            ))
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IngestRequest {
    events: Vec<IngestItem>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IngestItem {
    event_id: Uuid,
    envelope: String,
}

/// Applies each event in its own transaction, in order, and answers one result per event.
async fn ingest(
    State(state): State<NotificationState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let format = match wire::negotiate_accept(&headers) {
        Ok(format) => format,
        Err((code, status)) => return error_in(wire::WireFormat::Json, status, code),
    };
    let request = match wire::decode_body::<IngestRequest, ingest_pb::IngestRequest, _>(
        &headers,
        &body,
        |pb| {
            let mut events = Vec::with_capacity(pb.events.len());
            for item in pb.events {
                let raw_id = item
                    .event_id
                    .ok_or(("invalid_request", StatusCode::BAD_REQUEST))?;
                let event_id = Uuid::try_parse(&raw_id)
                    .map_err(|_| ("invalid_request", StatusCode::BAD_REQUEST))?;
                let envelope = item
                    .envelope
                    .ok_or(("invalid_request", StatusCode::BAD_REQUEST))?;
                events.push(IngestItem { event_id, envelope });
            }
            Ok(IngestRequest { events })
        },
    ) {
        Ok(request) => request,
        Err((code, status)) => return error_in(format, status, code),
    };
    if request.events.len() > MAX_BATCH {
        return error_in(format, StatusCode::PAYLOAD_TOO_LARGE, "batch_too_large");
    }
    let mut results = Vec::with_capacity(request.events.len());
    let mut pb_results = Vec::with_capacity(request.events.len());
    let mut applied = 0usize;
    let mut signals = 0usize;
    for item in &request.events {
        let ingested = store::ingest_with_push(
            &state.pool,
            item.event_id,
            &item.envelope,
            state.now(),
            state
                .push
                .as_deref()
                .map(Push::epoch)
                .or(state.push_epoch.as_deref()),
        )
        .await;
        if ingested.status == store::IngestStatus::Applied {
            applied += 1;
        }
        if ingested.effect == Some(store::Effect::Signal) {
            signals += 1;
        }
        results.push(json!({ "event_id": item.event_id, "status": ingested.status.code() }));
        pb_results.push(ingest_pb::IngestItemResult {
            event_id: item.event_id.to_string(),
            status: ingest_pb::IngestStatus::from(ingested.status) as i32,
        });
    }
    tracing::debug!(
        events = results.len(),
        applied,
        signals,
        "ingest call answered"
    );
    wire::encode_ok(
        format,
        &json!({ "results": results }),
        ingest_pb::IngestResponse {
            results: pb_results,
        },
    )
}

fn recipient(raw: &str) -> Option<Uuid> {
    let id = Uuid::try_parse(raw).ok()?;
    (id.hyphenated().to_string() == raw).then_some(id)
}

fn inbox_error(format: wire::WireFormat, error_kind: InboxError) -> Response {
    match error_kind {
        InboxError::InvalidSnapshot => {
            error_in(format, StatusCode::UNPROCESSABLE_ENTITY, "invalid_snapshot")
        }
        InboxError::InvalidCursor => {
            error_in(format, StatusCode::UNPROCESSABLE_ENTITY, "invalid_cursor")
        }
        InboxError::InvalidVersion => error_in(
            format,
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_group_version",
        ),
        InboxError::IdempotencyKeyReused => error_in(
            format,
            StatusCode::UNPROCESSABLE_ENTITY,
            "idempotency_key_reused",
        ),
        InboxError::NotFound => error_in(format, StatusCode::NOT_FOUND, "not_found"),
        InboxError::Unavailable => error_in(
            format,
            StatusCode::SERVICE_UNAVAILABLE,
            "dependency_unavailable",
        ),
    }
}

async fn count(
    State(state): State<NotificationState>,
    headers: HeaderMap,
    Path(raw): Path<String>,
) -> Response {
    let format = match wire::negotiate_accept(&headers) {
        Ok(format) => format,
        Err((code, status)) => return error_in(wire::WireFormat::Json, status, code),
    };
    let Some(recipient) = recipient(&raw) else {
        return error_in(format, StatusCode::BAD_REQUEST, "invalid_request");
    };
    if let Some(refused) = recovery_gate(format, &state).await {
        return refused;
    }
    match store::count(&state.pool, recipient, state.now()).await {
        Ok(count) => wire::encode_ok(
            format,
            &json!({
                "status": "fresh",
                "unseen_group_count": count.unseen_group_count,
                "as_of_snapshot": count.as_of.token(),
                "max_staleness_seconds": MAX_STALENESS_SECONDS,
            }),
            inbox_pb::CountResponse::from(&count),
        ),
        Err(kind) => inbox_error(format, kind),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageQuery {
    limit: Option<i64>,
    cursor: Option<String>,
}

async fn groups(
    State(state): State<NotificationState>,
    headers: HeaderMap,
    Path(raw): Path<String>,
    query: Result<Query<PageQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let format = match wire::negotiate_accept(&headers) {
        Ok(format) => format,
        Err((code, status)) => return error_in(wire::WireFormat::Json, status, code),
    };
    let (Some(recipient), Ok(Query(query))) = (recipient(&raw), query) else {
        return error_in(format, StatusCode::BAD_REQUEST, "invalid_request");
    };
    let limit = query.limit.unwrap_or(20);
    if !(1..=store::MAX_PAGE).contains(&limit) {
        return error_in(format, StatusCode::BAD_REQUEST, "invalid_request");
    }
    if let Some(refused) = recovery_gate(format, &state).await {
        return refused;
    }
    match store::page(
        &state.pool,
        recipient,
        limit,
        query.cursor.as_deref(),
        state.now(),
    )
    .await
    {
        Ok(page) => {
            if format == wire::WireFormat::Protobuf {
                let Some(proto) = page_to_proto(&page) else {
                    return error_in(
                        format,
                        StatusCode::SERVICE_UNAVAILABLE,
                        "dependency_unavailable",
                    );
                };
                wire::encode_ok(format, &Value::Null, proto)
            } else {
                wire::encode_ok(
                    format,
                    &json!({
                        "inbox_snapshot": page.snapshot.token(),
                        "seen_snapshot": page.seen.token(),
                        "groups": page.groups.iter().map(store::GroupView::json).collect::<Vec<_>>(),
                        "next_cursor": page.next_cursor,
                    }),
                    inbox_pb::GroupsResponse::default(),
                )
            }
        }
        Err(kind) => inbox_error(format, kind),
    }
}

fn command_key(raw: &str) -> bool {
    (1..=MAX_COMMAND_KEY).contains(&raw.len()) && raw.bytes().all(|b| b.is_ascii_graphic())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotCommand {
    command_key: String,
    up_to_snapshot: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadCommand {
    command_key: String,
    group_id: Uuid,
    observed_group_version: i64,
}

async fn run<P: prost::Message>(
    format: wire::WireFormat,
    state: &NotificationState,
    raw: &str,
    key: &str,
    command: Command,
    to_proto: impl FnOnce(&Value) -> Option<P>,
) -> Response {
    let Some(recipient) = recipient(raw) else {
        return error_in(format, StatusCode::BAD_REQUEST, "invalid_request");
    };
    if !command_key(key) {
        return error_in(format, StatusCode::BAD_REQUEST, "invalid_request");
    }
    if let Some(refused) = recovery_gate(format, state).await {
        return refused;
    }
    match store::command(&state.pool, recipient, key, &command, state.now()).await {
        Ok(answer) => {
            if format == wire::WireFormat::Protobuf {
                let Some(proto) = to_proto(&answer) else {
                    return error_in(
                        format,
                        StatusCode::SERVICE_UNAVAILABLE,
                        "dependency_unavailable",
                    );
                };
                wire::encode_ok(format, &Value::Null, proto)
            } else {
                wire::encode_ok(format, &answer, inbox_pb::SeenResponse::default())
            }
        }
        Err(kind) => inbox_error(format, kind),
    }
}

async fn seen(
    State(state): State<NotificationState>,
    headers: HeaderMap,
    Path(raw): Path<String>,
    body: Bytes,
) -> Response {
    let format = match wire::negotiate_accept(&headers) {
        Ok(format) => format,
        Err((code, status)) => return error_in(wire::WireFormat::Json, status, code),
    };
    let request = match wire::decode_body::<SnapshotCommand, inbox_pb::SeenRequest, _>(
        &headers,
        &body,
        |pb| {
            Ok(SnapshotCommand {
                command_key: pb
                    .command_key
                    .ok_or(("invalid_request", StatusCode::BAD_REQUEST))?,
                up_to_snapshot: pb
                    .up_to_snapshot
                    .ok_or(("invalid_request", StatusCode::BAD_REQUEST))?,
            })
        },
    ) {
        Ok(request) => request,
        Err((code, status)) => return error_in(format, status, code),
    };
    let command = Command::Seen {
        up_to: request.up_to_snapshot,
    };
    run(
        format,
        &state,
        &raw,
        &request.command_key,
        command,
        seen_answer_to_proto,
    )
    .await
}

async fn read(
    State(state): State<NotificationState>,
    headers: HeaderMap,
    Path(raw): Path<String>,
    body: Bytes,
) -> Response {
    let format = match wire::negotiate_accept(&headers) {
        Ok(format) => format,
        Err((code, status)) => return error_in(wire::WireFormat::Json, status, code),
    };
    let request =
        match wire::decode_body::<ReadCommand, inbox_pb::ReadRequest, _>(&headers, &body, |pb| {
            let group_raw = pb
                .group_id
                .ok_or(("invalid_request", StatusCode::BAD_REQUEST))?;
            let group_id = Uuid::try_parse(&group_raw)
                .map_err(|_| ("invalid_request", StatusCode::BAD_REQUEST))?;
            Ok(ReadCommand {
                command_key: pb
                    .command_key
                    .ok_or(("invalid_request", StatusCode::BAD_REQUEST))?,
                group_id,
                observed_group_version: pb
                    .observed_group_version
                    .ok_or(("invalid_request", StatusCode::BAD_REQUEST))?,
            })
        }) {
            Ok(request) => request,
            Err((code, status)) => return error_in(format, status, code),
        };
    let command = Command::Read {
        group_id: request.group_id,
        observed_version: request.observed_group_version,
    };
    run(
        format,
        &state,
        &raw,
        &request.command_key,
        command,
        read_answer_to_proto,
    )
    .await
}

async fn mark_all_read(
    State(state): State<NotificationState>,
    headers: HeaderMap,
    Path(raw): Path<String>,
    body: Bytes,
) -> Response {
    let format = match wire::negotiate_accept(&headers) {
        Ok(format) => format,
        Err((code, status)) => return error_in(wire::WireFormat::Json, status, code),
    };
    let request = match wire::decode_body::<SnapshotCommand, inbox_pb::MarkAllReadRequest, _>(
        &headers,
        &body,
        |pb| {
            Ok(SnapshotCommand {
                command_key: pb
                    .command_key
                    .ok_or(("invalid_request", StatusCode::BAD_REQUEST))?,
                up_to_snapshot: pb
                    .up_to_snapshot
                    .ok_or(("invalid_request", StatusCode::BAD_REQUEST))?,
            })
        },
    ) {
        Ok(request) => request,
        Err((code, status)) => return error_in(format, status, code),
    };
    let command = Command::MarkAllRead {
        up_to: request.up_to_snapshot,
    };
    run(
        format,
        &state,
        &raw,
        &request.command_key,
        command,
        mark_all_read_answer_to_proto,
    )
    .await
}

/// Ready only when the database answers with the current schema, the role cannot change schema
/// or roles, and this socket has a caller.
async fn ready(State(state): State<NotificationState>) -> Response {
    let probe = tokio::time::timeout(Duration::from_secs(2), async {
        let schema = persistence::schema_state(&state.pool).await?;
        let privileged = persistence::role_is_privileged(&state.pool).await?;
        Ok::<_, sqlx::Error>((schema, privileged))
    })
    .await;
    let (database, schema, role) = match probe {
        Ok(Ok((schema, privileged))) => (
            "ok",
            Some(schema),
            if privileged {
                "privileged"
            } else {
                "least_privileged"
            },
        ),
        Ok(Err(_)) | Err(_) => ("unavailable", None, "unknown"),
    };
    let callers = state.caller_uid.is_some();
    let ready = schema == Some(SchemaState::Current) && role == "least_privileged" && callers;
    // Reported, not a readiness condition: ingest must stay up for the replay, and a gated inbox
    // already answers `503 recovering` per call.
    let recovery = if schema == Some(SchemaState::Current) {
        match store::recovery(&state.pool).await {
            Ok(recovery) if recovery.recovering => "recovering",
            Ok(_) => "serving",
            Err(_) => "unknown",
        }
    } else {
        "unknown"
    };
    let body = json!({
        "status": if ready { "ready" } else { "not_ready" },
        "scope": state.scope.label(),
        "checks": {
            "database": database,
            "schema": schema.map_or("unknown", SchemaState::label),
            "role": role,
            "callers": if callers { "configured" } else { "not_configured" },
            "recovery": recovery,
        },
    });
    let mut response = (
        if ready {
            StatusCode::OK
        } else {
            StatusCode::SERVICE_UNAVAILABLE
        },
        axum::Json(body),
    )
        .into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[cfg(test)]
mod tests {

    mod web_push_contract {
        use crate::proto::{common_pb as common, inbox_pb as pb};
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/contracts/rpc/v1/tests/web_push.rs"
        ));
    }

    use super::*;
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn catalog_matches_router() {
        use std::collections::{BTreeMap, BTreeSet};

        #[derive(serde::Deserialize)]
        struct Catalog {
            operation: Vec<Operation>,
        }
        #[derive(serde::Deserialize)]
        struct Operation {
            surface: String,
            method: String,
            path: String,
            mount: Option<String>,
        }

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../vink-app/contracts/http/v1/catalog.toml");
        let catalog: Catalog = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let candidates: BTreeSet<_> = include_str!("http.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap()
            .split(".route(")
            .skip(1)
            .filter_map(|rest| {
                rest.trim_start()
                    .strip_prefix('"')?
                    .split_once('"')
                    .map(|(path, _)| path)
            })
            .filter(|path| !path.contains("{version}"))
            .chain(
                catalog
                    .operation
                    .iter()
                    .filter(|op| op.surface == "notifications-rpc")
                    .map(|op| op.path.as_str()),
            )
            .collect();
        for (router, _scope) in [
            (app(Scope::Ingest, Some(501), Some(501)), "ingest_socket"),
            (app(Scope::Inbox, Some(501), Some(501)), "inbox_socket"),
        ] {
            let mut actual = BTreeMap::new();
            for &path in &candidates {
                let url = path.replace("{recipient}", "22222222-2222-4222-8222-22222222222b");
                let response = router
                    .clone()
                    .oneshot(
                        axum::http::Request::builder()
                            .method("OPTIONS")
                            .uri(url)
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                if let Some(allow) = response.headers().get(axum::http::header::ALLOW) {
                    let methods: BTreeSet<_> = allow
                        .to_str()
                        .unwrap()
                        .split(',')
                        .map(str::trim)
                        .filter(|method| *method != "HEAD" && !method.is_empty())
                        .map(str::to_owned)
                        .collect();
                    if !methods.is_empty() {
                        actual.insert(path.to_owned(), methods);
                    }
                }
            }
            let mut expected = BTreeMap::<String, BTreeSet<String>>::new();
            for op in catalog.operation.iter().filter(|op| {
                op.surface == "notifications-rpc"
                    && op.mount.as_deref().is_none_or(|mount| mount == _scope)
            }) {
                expected
                    .entry(op.path.clone())
                    .or_default()
                    .insert(op.method.clone());
            }
            assert_eq!(actual, expected, "{_scope}");
        }
    }

    fn app(scope: Scope, caller: Option<u32>, peer: Option<u32>) -> Router {
        // Nothing listens on port 1: only routes that never reach the database are exercised.
        let pool = persistence::lazy_pool("postgres://nobody:unused@127.0.0.1:1/none").unwrap();
        router(NotificationState::new(pool, scope, caller))
            .layer(axum::Extension(ConnectInfo(Peer { uid: peer })))
    }

    async fn call(router: Router, method: &str, uri: &str, body: &str) -> (StatusCode, Value) {
        let response = router
            .oneshot(
                axum::http::Request::builder()
                    .method(method)
                    .uri(uri)
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        assert_eq!(
            response.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-store"
        );
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[tokio::test]
    async fn refusal_fixtures_keep_status_and_envelope() {
        let cases = [
            (
                None,
                StatusCode::UNAUTHORIZED,
                include_str!("../contracts/rpc/v1/fixtures/error.caller_unauthenticated.json"),
            ),
            (
                Some(501),
                StatusCode::BAD_REQUEST,
                include_str!("../contracts/rpc/v1/fixtures/error.invalid_request.json"),
            ),
        ];
        for (peer, status, fixture) in cases {
            let actual = call(
                app(Scope::Ingest, Some(501), peer),
                "POST",
                "/v1/ingest",
                "{}",
            )
            .await;
            assert_eq!(actual, (status, serde_json::from_str(fixture).unwrap()));
        }
    }

    #[tokio::test]
    async fn every_other_rpc_error_matches_its_fixture() {
        let cases = [
            (
                StatusCode::PAYLOAD_TOO_LARGE,
                "batch_too_large",
                include_str!("../contracts/rpc/v1/fixtures/error.batch_too_large.json"),
            ),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_cursor",
                include_str!("../contracts/rpc/v1/fixtures/error.invalid_cursor.json"),
            ),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_group_version",
                include_str!("../contracts/rpc/v1/fixtures/error.invalid_group_version.json"),
            ),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "idempotency_key_reused",
                include_str!("../contracts/rpc/v1/fixtures/error.idempotency_key_reused.json"),
            ),
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "deadline_exceeded",
                include_str!("../contracts/rpc/v1/fixtures/error.deadline_exceeded.json"),
            ),
            (
                StatusCode::NOT_FOUND,
                "unknown_route",
                include_str!("../contracts/rpc/v1/fixtures/error.unknown_route.json"),
            ),
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "dependency_unavailable",
                include_str!("../contracts/rpc/v1/fixtures/error.dependency_unavailable.json"),
            ),
        ];
        for (status, code, raw) in cases {
            let response = error(status, code);
            assert_eq!(response.status(), status, "{code}");
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            let body = response.into_body().collect().await.unwrap().to_bytes();
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                serde_json::from_str::<Value>(raw).unwrap(),
                "{code}"
            );
        }
    }

    const INBOX: &str = "/v1/inboxes/22222222-2222-4222-8222-22222222222b/count";

    #[tokio::test]
    async fn only_the_configured_peer_user_reaches_the_contract() {
        for (caller, peer) in [(None, Some(501)), (Some(501), None), (Some(501), Some(502))] {
            let (status, body) =
                call(app(Scope::Ingest, caller, peer), "POST", "/v1/ingest", "{}").await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{caller:?}/{peer:?}");
            assert_eq!(body["error"]["code"], "caller_unauthenticated");
        }
        let (status, _) = call(app(Scope::Inbox, Some(501), Some(502)), "GET", INBOX, "").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        // The right caller with a malformed body is a contract error, not an auth error.
        let (status, body) = call(
            app(Scope::Ingest, Some(501), Some(501)),
            "POST",
            "/v1/ingest",
            "{\"events\":1}",
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "invalid_request");
    }

    #[tokio::test]
    async fn a_route_of_one_scope_does_not_exist_on_the_other_socket() {
        let (status, body) = call(
            app(Scope::Inbox, Some(501), Some(501)),
            "POST",
            "/v1/ingest",
            "{}",
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"]["code"], "unknown_route");
        let (status, _) = call(app(Scope::Ingest, Some(501), Some(501)), "GET", INBOX, "").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn batches_and_paths_are_bounded_before_any_database_call() {
        let item = r#"{"event_id":"019a9b10-0001-7000-8000-000000000101","envelope":"{}"}"#;
        let body = format!("{{\"events\":[{}]}}", vec![item; MAX_BATCH + 1].join(","));
        let (status, body) = call(
            app(Scope::Ingest, Some(501), Some(501)),
            "POST",
            "/v1/ingest",
            &body,
        )
        .await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(body["error"]["code"], "batch_too_large");
        let upper = "/v1/inboxes/22222222-2222-4222-8222-22222222222B/count";
        let (status, _) = call(app(Scope::Inbox, Some(501), Some(501)), "GET", upper, "").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = call(
            app(Scope::Inbox, Some(501), Some(501)),
            "POST",
            "/v1/inboxes/22222222-2222-4222-8222-22222222222b/seen",
            r#"{"command_key":"has space","up_to_snapshot":"s1"}"#,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn an_unreachable_database_is_an_explicit_outage_never_zero() {
        let (status, body) = call(app(Scope::Inbox, Some(501), Some(501)), "GET", INBOX, "").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["error"]["code"], "dependency_unavailable");
        let (status, body) = call(
            app(Scope::Inbox, Some(501), Some(501)),
            "GET",
            "/health/ready",
            "",
        )
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["checks"]["database"], "unavailable");
        assert_eq!(body["scope"], "inbox");
    }

    fn sync_pb_fixture(name: &str, bytes: &[u8]) {
        assert!(
            !bytes.is_empty(),
            "protobuf fixture {name} must be non-empty"
        );
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("contracts/rpc/v1/fixtures")
            .join(name);
        if std::env::var_os("VINK_WRITE_PB_FIXTURES").is_some() {
            std::fs::write(&path, bytes).unwrap();
        }
        let disk = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("missing protobuf fixture {}: {e}", path.display()));
        assert!(!disk.is_empty(), "empty protobuf fixture {name}");
        assert_eq!(disk, bytes, "protobuf fixture drift for {name}");
    }

    fn json_fixture(name: &str) -> Value {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("contracts/rpc/v1/fixtures")
            .join(name);
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
    }

    #[test]
    fn pb_fixtures_are_non_empty_and_match_canonical_contracts() {
        use crate::proto::{
            common_pb, error_envelope, inbox_pb, ingest_pb, mark_all_read_answer_to_proto,
            read_answer_to_proto, seen_answer_to_proto, target_to_proto,
        };

        fn check<M: prost::Message + Default + PartialEq + std::fmt::Debug>(name: &str, msg: &M) {
            let encoded = msg.encode_to_vec();
            sync_pb_fixture(name, &encoded);
            let decoded = M::decode(encoded.as_slice())
                .unwrap_or_else(|e| panic!("decode {name} failed: {e}"));
            assert_eq!(&decoded, msg, "roundtrip mismatch for {name}");
        }

        // Ingest request & response
        let ingest_req = json_fixture("ingest.request.json");
        check(
            "ingest.request.pb",
            &ingest_pb::IngestRequest {
                events: ingest_req["events"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|item| ingest_pb::IngestItem {
                        event_id: Some(item["event_id"].as_str().unwrap().to_owned()),
                        envelope: Some(item["envelope"].as_str().unwrap().to_owned()),
                    })
                    .collect(),
            },
        );
        let ingest_resp = json_fixture("ingest.response.json");
        check(
            "ingest.response.pb",
            &ingest_pb::IngestResponse {
                results: ingest_resp["results"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|item| ingest_pb::IngestItemResult {
                        event_id: item["event_id"].as_str().unwrap().to_owned(),
                        status: match item["status"].as_str().unwrap() {
                            "applied" => ingest_pb::IngestStatus::Applied as i32,
                            "already_applied" => ingest_pb::IngestStatus::AlreadyApplied as i32,
                            "payload_mismatch" => ingest_pb::IngestStatus::PayloadMismatch as i32,
                            "rejected_invalid" => ingest_pb::IngestStatus::RejectedInvalid as i32,
                            other => panic!("unexpected status {other}"),
                        },
                    })
                    .collect(),
            },
        );

        // Count
        let count = json_fixture("count.response.json");
        check(
            "count.response.pb",
            &inbox_pb::CountResponse {
                status: count["status"].as_str().unwrap().to_owned(),
                unseen_group_count: count["unseen_group_count"].as_i64().unwrap(),
                as_of_snapshot: count["as_of_snapshot"].as_str().unwrap().to_owned(),
                max_staleness_seconds: u32::try_from(
                    count["max_staleness_seconds"].as_u64().unwrap(),
                )
                .unwrap(),
            },
        );

        // Groups populated (non-empty) & empty-inbox page with snapshot tokens
        let empty_groups = json_fixture("groups.response.json");
        check(
            "groups.response.pb",
            &inbox_pb::GroupsResponse {
                inbox_snapshot: empty_groups["inbox_snapshot"].as_str().unwrap().to_owned(),
                seen_snapshot: empty_groups["seen_snapshot"].as_str().unwrap().to_owned(),
                groups: Vec::new(),
                next_cursor: empty_groups["next_cursor"].as_str().map(str::to_owned),
            },
        );
        let populated = json_fixture("groups.populated.response.json");
        let groups: Vec<inbox_pb::GroupView> = populated["groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| inbox_pb::GroupView {
                group_id: g["group_id"].as_str().unwrap().to_owned(),
                event_type: g["event_type"].as_str().unwrap().to_owned(),
                target: Some(target_to_proto(&g["target"]).unwrap()),
                group_version: g["group_version"].as_i64().unwrap(),
                signal_version: g["signal_version"].as_i64().unwrap(),
                unread: g["unread"].as_bool().unwrap(),
                unseen: g["unseen"].as_bool().unwrap(),
                actor_count: i32::try_from(g["actor_count"].as_i64().unwrap()).unwrap(),
                item_count: i32::try_from(g["item_count"].as_i64().unwrap()).unwrap(),
                actors_preview: g["actors_preview"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap().to_owned())
                    .collect(),
                contributions: g.get("contributions").and_then(|c| {
                    if c.is_null() {
                        None
                    } else {
                        Some(inbox_pb::Contributions {
                            newest: c["newest"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .map(|pair| inbox_pb::Contribution {
                                    comment_id: pair["comment_id"].as_str().unwrap().to_owned(),
                                    actor_id: pair["actor_id"].as_str().unwrap().to_owned(),
                                })
                                .collect(),
                            total: c["total"].as_i64().unwrap(),
                        })
                    }
                }),
                action_required: g["action_required"].as_bool().unwrap(),
                publication_epoch: g.get("publication_epoch").and_then(|v| v.as_i64()),
                created_at_rfc3339: g["created_at"].as_str().unwrap().to_owned(),
                last_signal_at_rfc3339: g["last_signal_at"].as_str().unwrap().to_owned(),
                expires_at_rfc3339: g["expires_at"].as_str().unwrap().to_owned(),
            })
            .collect();
        check(
            "groups.populated.response.pb",
            &inbox_pb::GroupsResponse {
                inbox_snapshot: populated["inbox_snapshot"].as_str().unwrap().to_owned(),
                seen_snapshot: populated["seen_snapshot"].as_str().unwrap().to_owned(),
                groups,
                next_cursor: populated["next_cursor"].as_str().map(str::to_owned),
            },
        );

        // Seen / Read / MarkAllRead
        let seen_req = json_fixture("seen.request.json");
        check(
            "seen.request.pb",
            &inbox_pb::SeenRequest {
                command_key: Some(seen_req["command_key"].as_str().unwrap().to_owned()),
                up_to_snapshot: Some(seen_req["up_to_snapshot"].as_str().unwrap().to_owned()),
            },
        );
        let seen_resp = json_fixture("seen.response.json");
        check(
            "seen.response.pb",
            &seen_answer_to_proto(&seen_resp).unwrap(),
        );

        let read_req = json_fixture("read.request.json");
        check(
            "read.request.pb",
            &inbox_pb::ReadRequest {
                command_key: Some(read_req["command_key"].as_str().unwrap().to_owned()),
                group_id: Some(read_req["group_id"].as_str().unwrap().to_owned()),
                observed_group_version: Some(read_req["observed_group_version"].as_i64().unwrap()),
            },
        );
        let read_resp = json_fixture("read.response.json");
        check(
            "read.response.pb",
            &read_answer_to_proto(&read_resp).unwrap(),
        );

        let mar_req = json_fixture("mark_all_read.request.json");
        check(
            "mark_all_read.request.pb",
            &inbox_pb::MarkAllReadRequest {
                command_key: Some(mar_req["command_key"].as_str().unwrap().to_owned()),
                up_to_snapshot: Some(mar_req["up_to_snapshot"].as_str().unwrap().to_owned()),
            },
        );
        let mar_resp = json_fixture("mark_all_read.response.json");
        check(
            "mark_all_read.response.pb",
            &mark_all_read_answer_to_proto(&mar_resp).unwrap(),
        );

        // Error envelopes matching existing JSON fixtures
        for err_name in [
            "error.batch_too_large",
            "error.caller_unauthenticated",
            "error.deadline_exceeded",
            "error.dependency_unavailable",
            "error.idempotency_key_reused",
            "error.invalid_cursor",
            "error.invalid_group_version",
            "error.invalid_request",
            "error.invalid_snapshot",
            "error.not_found",
            "error.recovering",
            "error.unknown_route",
        ] {
            let v = json_fixture(&format!("{err_name}.json"));
            let msg: common_pb::ErrorEnvelope = error_envelope(
                v["error"]["code"].as_str().unwrap(),
                v["error"]["message"].as_str().unwrap(),
            );
            check(&format!("{err_name}.pb"), &msg);
        }
    }

    #[tokio::test]
    async fn health_live_probe_stays_minimal_json() {
        for scope in [Scope::Ingest, Scope::Inbox] {
            let resp = app(scope, Some(501), Some(501))
                .oneshot(
                    axum::http::Request::builder()
                        .method("GET")
                        .uri("/health/live")
                        .header(header::ACCEPT, "application/protobuf")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::OK);
            assert_eq!(
                resp.headers().get(header::CONTENT_TYPE).unwrap(),
                "application/json"
            );
            assert_eq!(
                resp.headers().get(header::CACHE_CONTROL).unwrap(),
                "no-store"
            );
        }
    }

    #[tokio::test]
    async fn health_ready_probe_reports_scope_database_and_caller_state() {
        for (scope, expected_scope) in [(Scope::Ingest, "ingest"), (Scope::Inbox, "inbox")] {
            let resp = app(scope, Some(501), Some(501))
                .oneshot(
                    axum::http::Request::builder()
                        .method("GET")
                        .uri("/health/ready")
                        .header(header::ACCEPT, "application/protobuf")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(
                resp.headers().get(header::CONTENT_TYPE).unwrap(),
                "application/json"
            );
            let body: Value =
                serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes())
                    .unwrap();
            assert_eq!(body["scope"], expected_scope);
            assert_eq!(body["checks"]["database"], "unavailable");
        }
    }

    #[tokio::test]
    async fn protobuf_dual_negotiation_and_routes_fail_closed() {
        use crate::proto::{common_pb, inbox_pb, ingest_pb};
        use prost::Message as _;

        // Unsupported Accept -> 406 not_acceptable
        let resp = app(Scope::Inbox, Some(501), Some(501))
            .oneshot(
                axum::http::Request::builder()
                    .method("GET")
                    .uri(INBOX)
                    .header(header::ACCEPT, "text/plain")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_ACCEPTABLE);
        let body: Value =
            serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(body["error"]["code"], "not_acceptable");

        // Unsupported Content-Type -> 415 with Accept: application/protobuf
        let resp = app(Scope::Ingest, Some(501), Some(501))
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/v1/ingest")
                    .header(header::CONTENT_TYPE, "text/plain")
                    .header(header::ACCEPT, "application/protobuf")
                    .body(Body::from("x"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(
            resp.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/protobuf"
        );
        let err =
            common_pb::ErrorEnvelope::decode(resp.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(err.error.unwrap().code, "unsupported_media_type");

        // Corrupt protobuf -> 400 invalid_request in protobuf
        let resp = app(Scope::Ingest, Some(501), Some(501))
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/v1/ingest")
                    .header(header::CONTENT_TYPE, "application/protobuf")
                    .header(header::ACCEPT, "application/protobuf")
                    .body(Body::from(vec![0xff, 0xff]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        let err =
            common_pb::ErrorEnvelope::decode(resp.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(err.error.unwrap().code, "invalid_request");

        // Batch too large over Protobuf -> 413 batch_too_large before DB
        let oversized = ingest_pb::IngestRequest {
            events: vec![
                ingest_pb::IngestItem {
                    event_id: Some("019a9b10-0001-7000-8000-000000000101".into()),
                    envelope: Some("{}".into()),
                };
                MAX_BATCH + 1
            ],
        };
        let resp = app(Scope::Ingest, Some(501), Some(501))
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/v1/ingest")
                    .header(header::CONTENT_TYPE, "application/protobuf")
                    .header(header::ACCEPT, "application/protobuf")
                    .body(Body::from(oversized.encode_to_vec()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
        let err =
            common_pb::ErrorEnvelope::decode(resp.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(err.error.unwrap().code, "batch_too_large");

        // All valid inbox protobuf requests reach DB outage boundary cleanly (503 in protobuf)
        let inbox_reqs = [
            ("GET", INBOX.to_owned(), Vec::new()),
            (
                "GET",
                "/v1/inboxes/22222222-2222-4222-8222-22222222222b/groups".to_owned(),
                Vec::new(),
            ),
            (
                "POST",
                "/v1/inboxes/22222222-2222-4222-8222-22222222222b/seen".to_owned(),
                inbox_pb::SeenRequest {
                    command_key: Some("cmd-1".into()),
                    up_to_snapshot: Some("s1".into()),
                }
                .encode_to_vec(),
            ),
            (
                "POST",
                "/v1/inboxes/22222222-2222-4222-8222-22222222222b/read".to_owned(),
                inbox_pb::ReadRequest {
                    command_key: Some("cmd-2".into()),
                    group_id: Some("55555555-5555-4555-8555-555555555555".into()),
                    observed_group_version: Some(1),
                }
                .encode_to_vec(),
            ),
            (
                "POST",
                "/v1/inboxes/22222222-2222-4222-8222-22222222222b/mark-all-read".to_owned(),
                inbox_pb::MarkAllReadRequest {
                    command_key: Some("cmd-3".into()),
                    up_to_snapshot: Some("s1".into()),
                }
                .encode_to_vec(),
            ),
        ];
        for (method, uri, bytes) in inbox_reqs {
            let mut builder = axum::http::Request::builder()
                .method(method)
                .uri(&uri)
                .header(header::ACCEPT, "application/protobuf");
            if !bytes.is_empty() {
                builder = builder.header(header::CONTENT_TYPE, "application/protobuf");
            }
            let resp = app(Scope::Inbox, Some(501), Some(501))
                .oneshot(builder.body(Body::from(bytes)).unwrap())
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE, "{uri}");
            assert_eq!(
                resp.headers().get(header::CONTENT_TYPE).unwrap(),
                "application/protobuf",
                "{uri}"
            );
            let err = common_pb::ErrorEnvelope::decode(
                resp.into_body().collect().await.unwrap().to_bytes(),
            )
            .unwrap();
            assert_eq!(err.error.unwrap().code, "dependency_unavailable", "{uri}");
        }
    }

    #[test]
    fn proptest_notifications_protobuf_decoders_never_panic_on_arbitrary_bytes() {
        use crate::proto::{inbox_pb, ingest_pb};
        use proptest::prelude::*;
        use prost::Message as _;

        let mut runner = proptest::test_runner::TestRunner::default();
        runner
            .run(
                &(proptest::collection::vec(any::<u8>(), 0..512),),
                |(bytes,)| {
                    let _ = ingest_pb::IngestRequest::decode(bytes.as_slice());
                    let _ = inbox_pb::SeenRequest::decode(bytes.as_slice());
                    let _ = inbox_pb::ReadRequest::decode(bytes.as_slice());
                    let _ = inbox_pb::MarkAllReadRequest::decode(bytes.as_slice());
                    let _ = inbox_pb::GroupsResponse::decode(bytes.as_slice());
                    Ok(())
                },
            )
            .unwrap();
    }
}
