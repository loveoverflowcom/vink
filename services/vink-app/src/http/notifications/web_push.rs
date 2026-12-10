//! Product-only registration commands, with session-bound scope and no browser owner IDs.

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, State, rejection::BytesRejection};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{post, put};
use prost::Message;
use time::OffsetDateTime;
use tower_http::set_header::SetResponseHeaderLayer;
use uuid::Uuid;

use super::{AppState, PrivateSession, pb, token_mac, verify};
use crate::domain::principal::{Standing, SubjectKey};
use crate::http::proto::common_pb;
use crate::http::{cookie, cookie_values, single_cookie, wire};
use crate::identity::{self, client::Verification};
use crate::notification_inbox::{self, web_push as rpc};

const VERSION: u32 = 1;
const INSTALLATION: &str = "__Host-vink_push_installation";
const COOKIE_AGE: i64 = 31_536_000;
const SCOPE_SECONDS: i64 = 300;
const FORMAT: wire::WireFormat = wire::WireFormat::Protobuf;
const AUTH: rpc::Failure = (StatusCode::UNAUTHORIZED, "unauthenticated");
const FORBIDDEN: rpc::Failure = (StatusCode::FORBIDDEN, "forbidden");
const SCOPE: rpc::Failure = (StatusCode::UNPROCESSABLE_ENTITY, "push_scope_mismatch");
const UNKNOWN_VERSION: rpc::Failure =
    (StatusCode::UNPROCESSABLE_ENTITY, "push_unsupported_version");

type Input = Result<Bytes, BytesRejection>;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/me/notifications/push/config", post(config))
        .route("/me/notifications/push/register", post(register))
        .route("/me/notifications/push/update", put(update))
        .route("/me/notifications/push/revoke", post(revoke))
        .layer(DefaultBodyLimit::max(4096))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

struct Caller {
    session: PrivateSession,
    authority: rpc::WebPushAuthority,
    issue_cookie: bool,
}

async fn caller(
    state: &AppState,
    headers: &HeaderMap,
    config: bool,
) -> Result<Caller, rpc::Failure> {
    let mut origins = headers.get_all(header::ORIGIN).iter();
    if origins.next().and_then(|origin| origin.to_str().ok()) != Some(state.public_origin.as_ref())
        || origins.next().is_some()
    {
        return Err(FORBIDDEN);
    }

    if headers.contains_key(header::AUTHORIZATION)
        || cookie_values(headers, identity::STAFF_SESSION_COOKIE)
            .next()
            .is_some()
    {
        return Err(AUTH);
    }
    let credential = single_cookie(headers, identity::SESSION_COOKIE).ok_or(AUTH)?;
    let client = state.sign_in.as_ref().ok_or(rpc::UNAVAILABLE)?;
    let verified = client
        .verify(credential)
        .await
        .map_err(|_| rpc::UNAVAILABLE)?;
    let Verification::Authenticated {
        authority,
        subject,
        session_id: Some(id),
        expires_at: Some(expires),
        ..
    } = verified
    else {
        return Err(AUTH);
    };
    if expires <= OffsetDateTime::now_utc() {
        return Err(AUTH);
    }
    let subject = SubjectKey::new(&authority, &subject).ok_or(AUTH)?;
    let owner = state
        .directory
        .lookup(&subject)
        .await
        .map_err(|_| rpc::UNAVAILABLE)?
        .ok_or(AUTH)?;
    if owner.standing != Standing::Active {
        return Err(FORBIDDEN);
    }
    let session = PrivateSession::from_credential(owner.principal, credential);
    let header_values = headers.get_all("x-vink-notification-scope");
    let mut scopes = header_values.iter();
    if !scopes
        .next()
        .and_then(|value| value.to_str().ok())
        .is_some_and(|scope| verify(&session, b"browser-scope", b"", scope))
        || scopes.next().is_some()
    {
        return Err(AUTH);
    }
    let standing = state
        .vink
        .store()
        .notification_push_standing(owner.principal)
        .await
        .map_err(|_| rpc::UNAVAILABLE)?
        .ok_or(FORBIDDEN)?;
    let supplied = single_cookie(headers, INSTALLATION);
    let (installation, issue_cookie) = match supplied.or_else(|| {
        if cookie_values(headers, INSTALLATION).next().is_some() {
            Some("")
        } else {
            None
        }
    }) {
        Some(value) => (Uuid::try_parse(value).map_err(|_| SCOPE)?, false),
        None if config => (Uuid::now_v7(), true),
        None => return Err(SCOPE),
    };
    let environment = state
        .push_environment
        .as_deref()
        .unwrap_or("disabled")
        .to_owned();
    Ok(Caller {
        session,
        issue_cookie,
        authority: rpc::WebPushAuthority {
            environment,
            installation_ref: installation.to_string(),
            session_fence_ref: format!("{id}.{standing}.{}", expires.unix_timestamp()),
        },
    })
}

fn decode<M: Message + Default>(headers: &HeaderMap, body: Input) -> Result<M, rpc::Failure> {
    let accept = wire::negotiate_accept(headers, FORMAT)
        .map_err(|_| (StatusCode::NOT_ACCEPTABLE, "not_acceptable"))?;
    if accept != FORMAT {
        return Err((StatusCode::NOT_ACCEPTABLE, "not_acceptable"));
    }
    let types = headers.get_all(header::CONTENT_TYPE);
    let mut types = types.iter();
    if types.next().and_then(|value| value.to_str().ok()) != Some(wire::MEDIA_TYPE_PROTOBUF)
        || types.next().is_some()
    {
        return Err((StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type"));
    }
    let bytes = body.map_err(|error| {
        if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            (StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large")
        } else {
            (StatusCode::BAD_REQUEST, "invalid_request")
        }
    })?;
    M::decode(bytes).map_err(|_| (StatusCode::BAD_REQUEST, "invalid_request"))
}

fn reply<M: Message>(answer: Result<M, rpc::Failure>) -> Response {
    let (status, bytes) = match answer {
        Ok(answer) => (StatusCode::OK, answer.encode_to_vec()),
        Err((status, code)) => {
            let error = common_pb::ErrorEnvelope {
                error: Some(common_pb::ErrorBody {
                    code: code.into(),
                    message: "Yêu cầu Web Push bị từ chối.".into(),
                    ..Default::default()
                }),
            };
            (status, error.encode_to_vec())
        }
    };
    (
        status,
        [(header::CONTENT_TYPE, wire::MEDIA_TYPE_PROTOBUF)],
        Body::from(bytes),
    )
        .into_response()
}

fn binding(
    value: notification_inbox::inbox_pb::WebPushBinding,
) -> Result<pb::WebPushBinding, rpc::Failure> {
    let state = pb::WebPushBindingState::try_from(value.state)
        .ok()
        .filter(|state| *state != pb::WebPushBindingState::Unspecified)
        .ok_or(rpc::UNAVAILABLE)?;
    Ok(pb::WebPushBinding {
        generation: value.generation,
        state: state as i32,
        expires_at_rfc3339: value.expires_at_rfc3339,
    })
}

fn scoped_tag(caller: &Caller, revision: &str, expires: i64) -> String {
    let authority = &caller.authority;
    let context = format!(
        "{}|{}|{}|{revision}|{expires}",
        authority.environment, authority.installation_ref, authority.session_fence_ref
    );
    token_mac(
        &caller.session,
        b"web-push-installation",
        context.as_bytes(),
    )
}

async fn config(State(state): State<AppState>, headers: HeaderMap, body: Input) -> Response {
    let result = async {
        let caller = caller(&state, &headers, true).await?;
        let request = decode::<pb::WebPushConfigRequest>(&headers, body)?;
        if request.contract_version != VERSION {
            return Err(UNKNOWN_VERSION);
        }
        let answer = if let Some(transport) = state
            .push_socket
            .as_ref()
            .filter(|_| state.push_admits(caller.session.actor))
        {
            let request = rpc::WebPushConfigRequest {
                contract_version: VERSION,
                authority: Some(caller.authority.clone()),
            };
            match transport
                .push(caller.session.actor, rpc::Request::Config(request))
                .await?
            {
                rpc::Answer::Config(config) if config.contract_version == VERSION => config,
                _ => return Err(rpc::UNAVAILABLE),
            }
        } else {
            notification_inbox::inbox_pb::WebPushConfig {
                contract_version: VERSION,
                capability: pb::WebPushCapability::Disabled as i32,
                installation_revision: format!("{}~{}", Uuid::nil(), Uuid::nil()),
                ..Default::default()
            }
        };

        let expires = OffsetDateTime::now_utc().unix_timestamp() + SCOPE_SECONDS;
        let capability = pb::WebPushCapability::try_from(answer.capability)
            .ok()
            .filter(|capability| *capability != pb::WebPushCapability::Unspecified)
            .ok_or(rpc::UNAVAILABLE)?;
        let installation_scope = (capability != pb::WebPushCapability::Recovering).then(|| {
            let revision = &answer.installation_revision;
            format!(
                "{revision}.{expires}.{}",
                scoped_tag(&caller, revision, expires)
            )
        });
        let message = pb::WebPushConfig {
            contract_version: VERSION,
            capability: capability as i32,
            environment: caller.authority.environment,
            vapid_key: answer.vapid_key.map(|key| pb::WebPushVapidKey {
                version: key.version,
                public_key: key.public_key,
            }),
            service_worker_path: "/vink-service-worker.js".into(),
            service_worker_scope: "/".into(),
            installation_scope,
            binding: answer.binding.map(binding).transpose()?,
        };
        let set = caller
            .issue_cookie
            .then(|| {
                cookie(
                    INSTALLATION,
                    &caller.authority.installation_ref,
                    "Strict",
                    COOKIE_AGE,
                )
            })
            .flatten();
        Ok((message, set))
    }
    .await;
    match result {
        Ok((message, set)) => {
            let mut response = reply(Ok(message));
            if let Some(set) = set {
                response.headers_mut().insert(header::SET_COOKIE, set);
            }
            response
        }
        Err(error) => reply::<pb::WebPushConfig>(Err(error)),
    }
}

fn command(
    caller: Caller,
    command: Option<pb::WebPushCommand>,
) -> Result<rpc::WebPushCommand, rpc::Failure> {
    let command = command.ok_or(SCOPE)?;
    if command.contract_version != VERSION {
        return Err(UNKNOWN_VERSION);
    }
    let mut fields = command.installation_scope.split('.');
    let revision = fields
        .next()
        .filter(|value| {
            value.split_once('~').is_some_and(|(epoch, revision)| {
                Uuid::try_parse(epoch).is_ok() && Uuid::try_parse(revision).is_ok()
            })
        })
        .ok_or(SCOPE)?;
    let expires: i64 = fields
        .next()
        .and_then(|field| field.parse().ok())
        .ok_or(SCOPE)?;
    let tag = fields.next().ok_or(SCOPE)?;
    let now = OffsetDateTime::now_utc().unix_timestamp();
    if fields.next().is_some() || expires <= now || expires > now + SCOPE_SECONDS {
        return Err(SCOPE);
    }
    let authority = &caller.authority;
    let context = format!(
        "{}|{}|{}|{revision}|{expires}",
        authority.environment, authority.installation_ref, authority.session_fence_ref
    );
    if !verify(
        &caller.session,
        b"web-push-installation",
        context.as_bytes(),
        tag,
    ) {
        return Err(SCOPE);
    }
    Ok(rpc::WebPushCommand {
        contract_version: VERSION,
        command_key: command.command_key,
        authority: Some(caller.authority),
        expected_installation_revision: revision.into(),
        expected_binding_generation: command.expected_binding_generation,
    })
}

fn subscription(
    sub: Option<pb::WebPushSubscription>,
) -> Result<rpc::WebPushSubscription, rpc::Failure> {
    let sub = sub.ok_or(SCOPE)?;
    if sub.service_worker_scope != "/" {
        return Err(SCOPE);
    }
    Ok(rpc::WebPushSubscription {
        endpoint: sub.endpoint,
        p256dh: sub.p256dh,
        auth: sub.auth,
        expires_at_rfc3339: sub.expires_at_rfc3339,
        vapid_key_version: sub.vapid_key_version,
    })
}

async fn registration(
    state: &AppState,
    headers: &HeaderMap,
    build: impl FnOnce(Caller) -> Result<rpc::Request, rpc::Failure>,
) -> Result<pb::WebPushBinding, rpc::Failure> {
    let caller = caller(state, headers, false).await?;
    let actor = caller.session.actor;
    let request = build(caller)?;
    if !matches!(&request, rpc::Request::Revoke(_)) && !state.push_admits(actor) {
        return Err(rpc::UNAVAILABLE);
    }
    let transport = state
        .push_socket
        .as_ref()
        .filter(|_| state.push_environment.is_some())
        .ok_or(rpc::UNAVAILABLE)?;
    match transport.push(actor, request).await? {
        rpc::Answer::Binding(value) => binding(value),
        _ => Err(rpc::UNAVAILABLE),
    }
}

async fn register(State(state): State<AppState>, headers: HeaderMap, body: Input) -> Response {
    reply(
        registration(&state, &headers, |caller| {
            let request = decode::<pb::WebPushRegisterRequest>(&headers, body)?;
            Ok(rpc::Request::Register(rpc::WebPushRegisterRequest {
                command: Some(command(caller, request.command)?),
                subscription: Some(subscription(request.subscription)?),
            }))
        })
        .await,
    )
}

async fn update(State(state): State<AppState>, headers: HeaderMap, body: Input) -> Response {
    reply(
        registration(&state, &headers, |caller| {
            let request = decode::<pb::WebPushUpdateRequest>(&headers, body)?;
            Ok(rpc::Request::Update(rpc::WebPushUpdateRequest {
                command: Some(command(caller, request.command)?),
                subscription: Some(subscription(request.subscription)?),
            }))
        })
        .await,
    )
}

async fn revoke(State(state): State<AppState>, headers: HeaderMap, body: Input) -> Response {
    reply(
        registration(&state, &headers, |caller| {
            let request = decode::<pb::WebPushRevokeRequest>(&headers, body)?;
            Ok(rpc::Request::Revoke(rpc::WebPushRevokeRequest {
                command: Some(command(caller, request.command)?),
            }))
        })
        .await,
    )
}
