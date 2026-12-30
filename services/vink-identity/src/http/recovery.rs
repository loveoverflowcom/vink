use super::*;
use crate::contract::{Bounded, MAX_PASSWORD_FIELD_BYTES};
use crate::proto::{req_bounded, req_uuid, rpc_pb};
use axum::http::HeaderMap;
use uuid::Uuid;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    email: Bounded<254>,
    previous: Option<Bounded<256>>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirm {
    challenge: Bounded<256>,
    code: Bounded<16>,
    password: Bounded<MAX_PASSWORD_FIELD_BYTES>,
    operation_id: Uuid,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Status {
    challenge: Bounded<256>,
    operation_id: Uuid,
}

fn available(state: &IdentityState) -> Result<&Authority, ContractError> {
    if !state.inner.recovery_fixture {
        return Err(ContractError::AuthorityNotConfigured);
    }
    state
        .inner
        .authority
        .require(Method::EmailCodeAndPassword)?;
    Ok(&state.inner.authority)
}

pub(super) async fn start(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let authority = available(&state)?;
        let request: Start = wire::read_body::<Start, rpc_pb::PasswordResetChallengeRequest, _>(
            &headers,
            body,
            |pb| {
                let previous = pb
                    .previous
                    .map(|raw| Bounded::try_from(raw).map_err(|_| ContractError::MalformedRequest))
                    .transpose()?;
                Ok(Start {
                    email: req_bounded(pb.email)?,
                    previous,
                })
            },
        )
        .await?;
        let address =
            EmailAddress::parse(request.email.expose()).ok_or(ContractError::InvalidEmail)?;
        let previous = request
            .previous
            .as_ref()
            .and_then(|v| ChallengeHandle::parse(v.expose()));
        match authority
            .start_recovery(&address, previous.as_ref())
            .await?
        {
            ChallengeOutcome::Issued { handle, expires_at } => {
                Ok(issued(format, &handle, expires_at))
            }
            ChallengeOutcome::RateLimited(_) => Err(ContractError::RateLimited),
        }
    })
    .await
}

pub(super) async fn complete(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |_format| {
        let authority = available(&state)?;
        let request: Confirm = wire::read_body_with_limit::<
            Confirm,
            rpc_pb::PasswordResetCompleteRequest,
            _,
        >(&headers, body, MAX_PASSWORD_BODY_BYTES, |pb| {
            Ok(Confirm {
                challenge: req_bounded(pb.challenge)?,
                code: req_bounded(pb.code)?,
                password: req_bounded(pb.password)?,
                operation_id: req_uuid(pb.operation_id)?,
            })
        })
        .await?;
        let handle = ChallengeHandle::parse(request.challenge.expose())
            .ok_or(ContractError::ChallengeClosed)?;
        let code = Code::parse(request.code.expose()).ok_or(ContractError::InvalidCode)?;
        let password = Password::parse(request.password.expose())
            .map_err(|_| ContractError::InvalidPassword)?;
        if request.operation_id.is_nil() {
            return Err(ContractError::MalformedRequest);
        }
        match authority
            .complete_recovery(&handle, &code, password, request.operation_id)
            .await?
        {
            Ok(()) => Ok((
                StatusCode::NO_CONTENT,
                [(axum::http::header::CACHE_CONTROL, "no-store")],
            )
                .into_response()),
            Err(ChallengeRejection::InvalidCode) => Err(ContractError::InvalidCode),
            Err(_) => Err(ContractError::ChallengeClosed),
        }
    })
    .await
}

pub(super) async fn status(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let authority = available(&state)?;
        let request: Status = wire::read_body::<Status, rpc_pb::PasswordResetStatusRequest, _>(
            &headers,
            body,
            |pb| {
                Ok(Status {
                    challenge: req_bounded(pb.challenge)?,
                    operation_id: req_uuid(pb.operation_id)?,
                })
            },
        )
        .await?;
        let handle = ChallengeHandle::parse(request.challenge.expose())
            .ok_or(ContractError::ChallengeClosed)?;
        if request.operation_id.is_nil() {
            return Err(ContractError::MalformedRequest);
        }
        let completed = authority
            .recovery_status(&handle, request.operation_id)
            .await?
            .ok_or(ContractError::ChallengeClosed)?;
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &completed,
            |&completed| rpc_pb::PasswordResetStatusResponse { completed },
        ))
    })
    .await
}
