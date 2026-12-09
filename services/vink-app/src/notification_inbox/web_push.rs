//! Typed Protobuf calls on the existing peer-authenticated Notifications socket.

use super::{RpcCodec, SocketInbox, common_pb, inbox_pb as pb};
use axum::http::{Method, StatusCode};
use prost::Message;

pub(crate) use super::inbox_pb::{
    WebPushAuthority, WebPushCommand, WebPushConfigRequest, WebPushRegisterRequest,
    WebPushRevokeRequest, WebPushSubscription, WebPushUpdateRequest,
};

pub(crate) enum Request {
    Config(pb::WebPushConfigRequest),
    Register(pb::WebPushRegisterRequest),
    Update(pb::WebPushUpdateRequest),
    Revoke(pb::WebPushRevokeRequest),
}

pub(crate) enum Answer {
    Config(pb::WebPushConfig),
    Binding(pb::WebPushBinding),
}

pub(crate) type Failure = (StatusCode, &'static str);

pub(crate) const UNAVAILABLE: Failure = (StatusCode::SERVICE_UNAVAILABLE, "push_unavailable");

impl SocketInbox {
    pub(crate) async fn push(
        &self,
        recipient: super::PrincipalId,
        request: Request,
    ) -> Result<Answer, Failure> {
        let (method, path, bytes) = match request {
            Request::Config(value) => (Method::POST, "config", value.encode_to_vec()),
            Request::Register(value) => (Method::POST, "register", value.encode_to_vec()),
            Request::Update(value) => (Method::PUT, "update", value.encode_to_vec()),
            Request::Revoke(value) => (Method::POST, "revoke", value.encode_to_vec()),
        };
        let socket = self.clone().with_codec(RpcCodec::Protobuf);
        let response = tokio::time::timeout(
            socket.timeout,
            socket.exchange(
                method,
                format!("/v1/inboxes/{}/push/{path}", recipient.as_uuid()),
                Some(bytes),
            ),
        )
        .await
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE)?;
        let (status, media, body) = response;
        if media != Some(RpcCodec::Protobuf) {
            return Err(UNAVAILABLE);
        }
        if status == StatusCode::OK {
            return if path == "config" {
                pb::WebPushConfig::decode(body)
                    .map(Answer::Config)
                    .map_err(|_| UNAVAILABLE)
            } else {
                pb::WebPushBinding::decode(body)
                    .map(Answer::Binding)
                    .map_err(|_| UNAVAILABLE)
            };
        }
        let code = common_pb::ErrorEnvelope::decode(body)
            .ok()
            .and_then(|env| env.error)
            .map(|value| value.code)
            .ok_or(UNAVAILABLE)?;
        let known = match (status, code.as_str()) {
            (StatusCode::NOT_FOUND, "push_binding_not_found") => "push_binding_not_found",
            (StatusCode::CONFLICT, "push_binding_changed") => "push_binding_changed",
            (StatusCode::CONFLICT, "push_vapid_version_mismatch") => "push_vapid_version_mismatch",
            (StatusCode::CONFLICT, "push_subscription_conflict") => "push_subscription_conflict",
            (StatusCode::UNPROCESSABLE_ENTITY, "push_scope_mismatch") => "push_scope_mismatch",
            (StatusCode::UNPROCESSABLE_ENTITY, "idempotency_key_reused") => {
                "idempotency_key_reused"
            }
            (StatusCode::TOO_MANY_REQUESTS, "push_quota_exceeded") => "push_quota_exceeded",
            _ => return Err(UNAVAILABLE),
        };
        Err((status, known))
    }
}

impl SocketInbox {
    pub(crate) async fn deny_push_session(
        &self,
        environment: &str,
        session: uuid::Uuid,
        expiry: time::OffsetDateTime,
    ) -> Result<(), Failure> {
        let socket = self.clone().with_codec(RpcCodec::Protobuf);
        let request = pb::WebPushDenySessionRequest {
            environment: environment.into(),
            session_reference: session.to_string(),
            session_expiry_unix: expiry.unix_timestamp(),
        };
        let (status, media, response) = tokio::time::timeout(
            socket.timeout,
            socket.exchange(
                Method::POST,
                "/v1/push/deny-session".into(),
                Some(request.encode_to_vec()),
            ),
        )
        .await
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE)?;
        if status == StatusCode::OK
            && media == Some(RpcCodec::Protobuf)
            && pb::WebPushDenySessionResponse::decode(response)
                .is_ok_and(|response| response.recorded)
        {
            Ok(())
        } else {
            Err(UNAVAILABLE)
        }
    }
}
