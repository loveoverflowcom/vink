use super::*;
use crate::http::wire::required_uuid;
use crate::identity::client::RecoveryError;

const COOKIE: &str = "__Host-vink_reset";
const ISSUE: RateLimit = RateLimit {
    bucket: "password.reset.challenge",
    ..SIGN_IN_CHALLENGE
};
const COMPLETE: RateLimit = RateLimit {
    bucket: "password.reset.complete",
    ..PASSWORD_LOGIN
};
const STATUS: RateLimit = RateLimit {
    bucket: "password.reset.status",
    ..SIGN_IN_COMPLETE
};

fn client(state: &AppState) -> Result<&IdentityClient, ApiError> {
    if !state.recovery_fixture {
        return Err(ApiError::AuthorityNotConfigured);
    }
    sign_in_client(state)
}

fn refused(error: RecoveryError) -> ApiError {
    match error {
        RecoveryError::Email => ApiError::Validation {
            field: "email",
            message: "invalid email".into(),
        },
        RecoveryError::Password => ApiError::Validation {
            field: "password",
            message: "invalid password".into(),
        },
        RecoveryError::Closed => ApiError::ChallengeClosed,
        RecoveryError::Code => ApiError::CodeRejected,
        RecoveryError::Limit => ApiError::RateLimited {
            retry_after_seconds: None,
        },
        RecoveryError::Call(error) => unavailable(error),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    email: String,
    previous_request_id: Option<Uuid>,
}

#[derive(Serialize)]
struct Pending {
    request_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
}

impl ToProto for Pending {
    type Proto = auth_pb::PasswordResetPending;
    fn to_proto(&self) -> Self::Proto {
        auth_pb::PasswordResetPending {
            request_id: self.request_id.to_string(),
            expires_at_rfc3339: rfc3339(self.expires_at),
        }
    }
}

#[derive(Serialize)]
pub(super) struct ResetStatus {
    completed: bool,
}

impl ToProto for ResetStatus {
    type Proto = auth_pb::PasswordResetStatus;
    fn to_proto(&self) -> Self::Proto {
        auth_pb::PasswordResetStatus {
            completed: self.completed,
        }
    }
}

impl FromProto for Start {
    type Proto = auth_pb::PasswordResetStartRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            email: required(pb.email, "email")?,
            previous_request_id: pb
                .previous_request_id
                .map(|raw| required_uuid(Some(raw), "previous_request_id"))
                .transpose()?,
        })
    }
}

impl FromProto for Complete {
    type Proto = auth_pb::PasswordResetCompleteRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            request_id: required_uuid(pb.request_id, "request_id")?,
            operation_id: required_uuid(pb.operation_id, "operation_id")?,
            code: required(pb.code, "code")?,
            password: required(pb.password, "password")?,
        })
    }
}

pub(super) async fn start(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let client = client(&state)?;
    let (parts, body) = request.into_parts();
    admit(&state, &parts, &ISSUE).await?;
    require_registration_guest(client, &parts).await?;
    let previous = single_cookie(&parts.headers, COOKIE).map(str::to_owned);
    let start: Start = wire_json(parts, body).await?;
    let previous = start
        .previous_request_id
        .map(|id| {
            previous
                .as_deref()
                .filter(|handle| challenge_handle_id(handle) == Some(id))
                .ok_or(ApiError::RecoveryContextChanged)
        })
        .transpose()?;
    let issued = client
        .start_recovery(start.email.trim(), previous)
        .await
        .map_err(refused)?;
    let request_id = challenge_handle_id(&issued.handle).ok_or(ApiError::DependencyUnavailable)?;
    let set = cookie(
        COOKIE,
        &issued.handle,
        "Strict",
        seconds_until(issued.expires_at),
    )
    .ok_or(ApiError::DependencyUnavailable)?;
    Ok((
        StatusCode::ACCEPTED,
        [(header::SET_COOKIE, set)],
        Wired(Pending {
            request_id,
            expires_at: issued.expires_at,
        }),
    )
        .into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Complete {
    request_id: Uuid,
    operation_id: Uuid,
    code: String,
    password: String,
}

fn context(cookie: Option<&str>, request: Uuid, operation: Uuid) -> Result<&str, ApiError> {
    cookie
        .filter(|h| !operation.is_nil() && challenge_handle_id(h) == Some(request))
        .ok_or(ApiError::RecoveryContextChanged)
}

pub(super) async fn complete(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<StatusCode, ApiError> {
    let client = client(&state)?;
    let (parts, body) = request.into_parts();
    admit(&state, &parts, &COMPLETE).await?;
    require_registration_guest(client, &parts).await?;
    let handle = single_cookie(&parts.headers, COOKIE).map(str::to_owned);
    let req: Complete = wire_json(parts, body).await?;
    let handle = context(handle.as_deref(), req.request_id, req.operation_id)?;
    client
        .complete_recovery(handle, &req.code, &req.password, req.operation_id)
        .await
        .map_err(refused)?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn status(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Wired<ResetStatus>, ApiError> {
    let client = client(&state)?;
    let (parts, _) = request.into_parts();
    admit(&state, &parts, &STATUS).await?;
    require_registration_guest(client, &parts).await?;
    let public_id = |name: &str| {
        let mut values = parts.headers.get_all(name).iter();
        let id = values
            .next()
            .and_then(|v| v.to_str().ok())
            .and_then(|v| Uuid::parse_str(v).ok());
        id.filter(|_| values.next().is_none())
            .ok_or(ApiError::RecoveryContextChanged)
    };
    let operation = public_id("x-vink-operation-id")?;
    let handle = context(
        single_cookie(&parts.headers, COOKIE),
        public_id("x-vink-request-id")?,
        operation,
    )?;
    let completed = client
        .recovery_status(handle, operation)
        .await
        .map_err(refused)?;
    Ok(Wired(ResetStatus { completed }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::proto_fixtures::{assert_pb, request};
    use time::macros::datetime;

    const REQUEST: &str = "018f3c2e-0000-7000-8000-00000000a001";
    const OPERATION: &str = "018f3c2e-0000-7000-8000-00000000a002";

    #[test]
    fn recovery_protobuf_fixtures_decode_like_json() {
        assert_pb(
            "auth.reset.pending.pb",
            &Pending {
                request_id: Uuid::parse_str(REQUEST).unwrap(),
                expires_at: datetime!(2026-11-07 10:10:00 UTC),
            },
        );
        assert_pb("auth.reset.status.pb", &ResetStatus { completed: true });
        let start: Start = request(
            "auth.reset.start.request.pb",
            auth_pb::PasswordResetStartRequest {
                email: Some("author@example.test".into()),
                previous_request_id: Some(REQUEST.into()),
            },
        );
        let json: Start = serde_json::from_value(serde_json::json!({
            "email": "author@example.test",
            "previous_request_id": REQUEST,
        }))
        .unwrap();
        assert_eq!(
            (start.email, start.previous_request_id),
            (json.email, json.previous_request_id)
        );
        let complete: Complete = request(
            "auth.reset.complete.request.pb",
            auth_pb::PasswordResetCompleteRequest {
                request_id: Some(REQUEST.into()),
                operation_id: Some(OPERATION.into()),
                code: Some("123456".into()),
                password: Some("correct-horse-battery-staple".into()),
            },
        );
        assert_eq!(complete.operation_id.to_string(), OPERATION);
        assert!(
            Complete::from_proto(auth_pb::PasswordResetCompleteRequest {
                operation_id: None,
                ..auth_pb::PasswordResetCompleteRequest::default()
            })
            .is_err()
        );
    }
}
