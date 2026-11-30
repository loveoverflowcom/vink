use super::*;
use crate::contract::{Bounded, MAX_PASSWORD_FIELD_BYTES};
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
    body: Body,
) -> Result<Response, ContractError> {
    let authority = available(&state)?;
    let request: Start = read_json(body).await?;
    let address = EmailAddress::parse(request.email.expose()).ok_or(ContractError::InvalidEmail)?;
    let previous = request
        .previous
        .as_ref()
        .and_then(|v| ChallengeHandle::parse(v.expose()));
    match authority
        .start_recovery(&address, previous.as_ref())
        .await?
    {
        ChallengeOutcome::Issued { handle, expires_at } => Ok(issued(&handle, expires_at)),
        ChallengeOutcome::RateLimited(_) => Err(ContractError::RateLimited),
    }
}

pub(super) async fn complete(
    State(state): State<IdentityState>,
    body: Body,
) -> Result<StatusCode, ContractError> {
    let authority = available(&state)?;
    let request: Confirm = read_json_with_limit(body, MAX_PASSWORD_BODY_BYTES).await?;
    let handle =
        ChallengeHandle::parse(request.challenge.expose()).ok_or(ContractError::ChallengeClosed)?;
    let code = Code::parse(request.code.expose()).ok_or(ContractError::InvalidCode)?;
    let password =
        Password::parse(request.password.expose()).map_err(|_| ContractError::InvalidPassword)?;
    if request.operation_id.is_nil() {
        return Err(ContractError::MalformedRequest);
    }
    match authority
        .complete_recovery(&handle, &code, password, request.operation_id)
        .await?
    {
        Ok(()) => Ok(StatusCode::NO_CONTENT),
        Err(ChallengeRejection::InvalidCode) => Err(ContractError::InvalidCode),
        Err(_) => Err(ContractError::ChallengeClosed),
    }
}

pub(super) async fn status(
    State(state): State<IdentityState>,
    body: Body,
) -> Result<Json<bool>, ContractError> {
    let authority = available(&state)?;
    let request: Status = read_json(body).await?;
    let handle =
        ChallengeHandle::parse(request.challenge.expose()).ok_or(ContractError::ChallengeClosed)?;
    if request.operation_id.is_nil() {
        return Err(ContractError::MalformedRequest);
    }
    authority
        .recovery_status(&handle, request.operation_id)
        .await?
        .map(Json)
        .ok_or(ContractError::ChallengeClosed)
}
