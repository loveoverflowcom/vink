//! Protobuf-only Web Push routes on the authenticated inbox socket.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State, rejection::BytesRejection};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use axum::routing::{post, put};
use prost::Message;
use serde_json::Value;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use super::{NotificationState, error_in, wire};
use crate::proto::inbox_pb as pb;
use crate::web_push::bindings::{self, Action, Binding, Command, Refusal, Scope, Subscription};

const FORMAT: wire::WireFormat = wire::WireFormat::Protobuf;
const VERSION: u32 = 1;

type Body = Result<Bytes, BytesRejection>;
type Failure = (StatusCode, &'static str);

pub(super) fn routes() -> Router<NotificationState> {
    Router::new()
        .route("/v1/inboxes/{recipient}/push/config", post(config))
        .route("/v1/inboxes/{recipient}/push/register", post(register))
        .route("/v1/inboxes/{recipient}/push/update", put(update))
        .route("/v1/inboxes/{recipient}/push/revoke", post(revoke))
        .route("/v1/push/deny-session", post(deny_session))
        .layer(DefaultBodyLimit::max(4096))
}

fn decode<M: Message + Default>(headers: &HeaderMap, body: Body) -> Result<M, Failure> {
    let accept = wire::negotiate_accept(headers).map_err(|(code, status)| (status, code))?;
    if accept != FORMAT {
        return Err((StatusCode::NOT_ACCEPTABLE, "not_acceptable"));
    }
    let actual = headers.get_all(header::CONTENT_TYPE);
    let mut content_type = actual.iter();
    if content_type.next().and_then(|value| value.to_str().ok()) != Some(wire::MEDIA_TYPE_PROTOBUF)
        || content_type.next().is_some()
    {
        return Err((StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type"));
    }
    let body = body.map_err(|error| match error.status() {
        StatusCode::PAYLOAD_TOO_LARGE => (StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large"),
        _ => (StatusCode::BAD_REQUEST, "invalid_request"),
    })?;
    M::decode(body).map_err(|_| (StatusCode::BAD_REQUEST, "invalid_request"))
}

fn authority(
    who: String,
    environment: &str,
    version: u32,
    authority: Option<pb::WebPushAuthority>,
    now: OffsetDateTime,
) -> Result<Scope, Failure> {
    if version != VERSION {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "push_unsupported_version"));
    }
    let refused = (StatusCode::UNAUTHORIZED, "caller_unauthenticated");
    let authority = authority.ok_or(refused)?;
    if !environment.is_empty() && authority.environment != environment {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "push_scope_mismatch"));
    }
    let (_, expiry) = authority
        .session_fence_ref
        .rsplit_once('.')
        .ok_or(refused)?;
    let session_expires = expiry
        .parse()
        .ok()
        .and_then(|seconds| OffsetDateTime::from_unix_timestamp(seconds).ok())
        .filter(|expiry| *expiry > now)
        .ok_or(refused)?;
    Ok(Scope {
        recipient: Uuid::try_parse(&who).map_err(|_| refused)?,
        installation: Uuid::try_parse(&authority.installation_ref).map_err(|_| refused)?,
        session_fence: authority.session_fence_ref,
        session_expires,
    })
}

fn refuse(error: Refusal) -> Failure {
    match error {
        Refusal::Authority => (StatusCode::UNAUTHORIZED, "caller_unauthenticated"),
        Refusal::NotFound => (StatusCode::NOT_FOUND, "push_binding_not_found"),
        Refusal::Changed => (StatusCode::CONFLICT, "push_binding_changed"),
        Refusal::KeyVersion => (StatusCode::CONFLICT, "push_vapid_version_mismatch"),
        Refusal::SubscriptionConflict => (StatusCode::CONFLICT, "push_subscription_conflict"),
        Refusal::KeyReused => (StatusCode::UNPROCESSABLE_ENTITY, "idempotency_key_reused"),
        Refusal::Quota => (StatusCode::TOO_MANY_REQUESTS, "push_quota_exceeded"),
        Refusal::Recovering => (StatusCode::SERVICE_UNAVAILABLE, "recovering"),
        Refusal::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "push_unavailable"),
        Refusal::ScopeMismatch => (StatusCode::UNPROCESSABLE_ENTITY, "push_scope_mismatch"),
    }
}

fn bound(binding: Binding) -> pb::WebPushBinding {
    pb::WebPushBinding {
        generation: binding.generation.to_string(),
        state: if binding.active {
            pb::WebPushBindingState::Active
        } else {
            pb::WebPushBindingState::Revoked
        } as i32,
        expires_at_rfc3339: binding
            .expires_at
            .and_then(|expiry| expiry.format(&Rfc3339).ok()),
    }
}

fn respond<M: Message>(result: Result<M, Failure>) -> Response {
    match result {
        Ok(message) => wire::encode_ok(FORMAT, &Value::Null, message),
        Err((status, code)) => error_in(FORMAT, status, code),
    }
}

async fn config(
    State(state): State<NotificationState>,
    Path(who): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    respond(
        async {
            let request = decode::<pb::WebPushConfigRequest>(&headers, body)?;
            let now = state.now();
            let environment = state
                .push
                .as_ref()
                .map_or("", |push| push.epoch().environment());
            let scope = authority(
                who,
                environment,
                request.contract_version,
                request.authority,
                now,
            )?;
            let Some(push) = &state.push else {
                return Ok(pb::WebPushConfig {
                    contract_version: VERSION,
                    capability: pb::WebPushCapability::Disabled as i32,
                    installation_revision: format!("{}~{}", Uuid::nil(), Uuid::nil()),
                    ..Default::default()
                });
            };
            let config = bindings::config(&state.pool, push, &scope, now)
                .await
                .map_err(refuse)?;
            let capability = match (config.recovering, config.admission) {
                (true, _) => pb::WebPushCapability::Recovering,
                (_, Some(_)) => pb::WebPushCapability::Available,
                _ => pb::WebPushCapability::Disabled,
            };
            Ok(pb::WebPushConfig {
                contract_version: VERSION,
                capability: capability as i32,
                vapid_key: config.admission.map(|key| pb::WebPushVapidKey {
                    version: key.id.clone(),
                    public_key: key.public.clone(),
                }),
                installation_revision: format!("{}~{}", push.epoch().id(), config.revision),
                binding: config.binding.map(bound),
            })
        }
        .await,
    )
}

fn subscription(value: Option<pb::WebPushSubscription>) -> Result<Subscription, Failure> {
    let invalid = (StatusCode::CONFLICT, "push_subscription_conflict");
    let value = value.ok_or(invalid)?;
    let expires_at = value
        .expires_at_rfc3339
        .map(|time| OffsetDateTime::parse(&time, &Rfc3339).map_err(|_| invalid))
        .transpose()?;
    Ok(Subscription {
        endpoint: value.endpoint,
        p256dh: value.p256dh,
        auth: value.auth,
        expires_at,
        key_id: value.vapid_key_version,
    })
}

async fn register(
    State(state): State<NotificationState>,
    Path(who): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    respond(
        async {
            let request = decode::<pb::WebPushRegisterRequest>(&headers, body)?;
            execute(
                state,
                who,
                request.command,
                Action::Register(subscription(request.subscription)?),
            )
            .await
        }
        .await,
    )
}

async fn update(
    State(state): State<NotificationState>,
    Path(who): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    respond(
        async {
            let request = decode::<pb::WebPushUpdateRequest>(&headers, body)?;
            execute(
                state,
                who,
                request.command,
                Action::Replace(subscription(request.subscription)?),
            )
            .await
        }
        .await,
    )
}

async fn revoke(
    State(state): State<NotificationState>,
    Path(who): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    respond(
        async {
            let request = decode::<pb::WebPushRevokeRequest>(&headers, body)?;
            execute(state, who, request.command, Action::Revoke).await
        }
        .await,
    )
}

async fn execute(
    state: NotificationState,
    who: String,
    command: Option<pb::WebPushCommand>,
    action: Action,
) -> Result<pb::WebPushBinding, Failure> {
    let push = state.push.as_ref();
    let now = state.now();
    let invalid = (StatusCode::UNPROCESSABLE_ENTITY, "push_scope_mismatch");
    let command = command.ok_or(invalid)?;
    let scope = authority(
        who,
        push.map_or("", |push| push.epoch().environment()),
        command.contract_version,
        command.authority,
        now,
    )?;
    let push = push.ok_or((StatusCode::SERVICE_UNAVAILABLE, "push_unavailable"))?;
    let (epoch, revision) = command
        .expected_installation_revision
        .split_once('~')
        .ok_or(invalid)?;
    if Uuid::try_parse(epoch).map_err(|_| invalid)? != push.epoch().id() {
        return Err((StatusCode::CONFLICT, "push_binding_changed"));
    }
    let expected_revision = Uuid::try_parse(revision).map_err(|_| invalid)?;
    let expected_generation = command
        .expected_binding_generation
        .map(|value| Uuid::try_parse(&value).map_err(|_| invalid))
        .transpose()?;
    let binding = bindings::command(
        &state.pool,
        push,
        &scope,
        Command {
            key: command.command_key,
            expected_revision,
            expected_generation,
            action,
        },
        || state.now(),
    )
    .await
    .map_err(refuse)?;
    Ok(bound(binding))
}

async fn deny_session(
    State(state): State<NotificationState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    respond(
        async {
            let request = decode::<pb::WebPushDenySessionRequest>(&headers, body)?;
            let push = state
                .push
                .as_ref()
                .ok_or((StatusCode::SERVICE_UNAVAILABLE, "push_unavailable"))?;
            let invalid = (StatusCode::UNPROCESSABLE_ENTITY, "push_scope_mismatch");
            if request.environment != push.epoch().environment() {
                return Err(invalid);
            }
            let id = Uuid::try_parse(&request.session_reference).map_err(|_| invalid)?;
            let expiry = OffsetDateTime::from_unix_timestamp(request.session_expiry_unix)
                .map_err(|_| invalid)?;
            bindings::deny_session(&state.pool, push, id, expiry, state.now())
                .await
                .map_err(refuse)?;
            Ok(pb::WebPushDenySessionResponse { recorded: true })
        }
        .await,
    )
}
