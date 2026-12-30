use super::*;
use crate::contract::{AccountDeletion, Bounded, MAX_EMAIL_FIELD_BYTES};
use crate::outcome::{DeletionReceipt, DeletionRejection};
use crate::proto::{opt_bounded, opt_uuid, req_bounded, req_uuid, rpc_pb};
use axum::extract::Query;
use axum::http::HeaderMap;
use uuid::Uuid;

fn wire(receipt: DeletionReceipt) -> AccountDeletion {
    AccountDeletion {
        account_id: receipt.account_id,
        operation_id: receipt.operation_id,
        accepted_at: receipt.accepted_at,
    }
}

impl From<DeletionRejection> for ContractError {
    fn from(rejection: DeletionRejection) -> Self {
        match rejection {
            DeletionRejection::MalformedOperation => ContractError::MalformedRequest,
            DeletionRejection::InvalidCode => ContractError::InvalidCode,
            DeletionRejection::ChallengeClosed => ContractError::ChallengeClosed,
            DeletionRejection::InvalidCredentials => ContractError::InvalidCredentials,
            DeletionRejection::RateLimited => ContractError::RateLimited,
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Start {
    email: Bounded<254>,
    expected: Option<Uuid>,
}

#[derive(serde::Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Confirm {
    /// With `expected` (the caller's session) the identifier may be left out; without it exactly
    /// one names the account.
    Password {
        #[serde(default)]
        email: Option<Bounded<MAX_EMAIL_FIELD_BYTES>>,
        #[serde(default)]
        username: Option<Bounded<64>>,
        password: Bounded<{ crate::contract::MAX_PASSWORD_FIELD_BYTES }>,
        expected: Option<Uuid>,
        operation_id: Uuid,
        factor: Option<crate::contract::FactorInput>,
    },
    EmailCode {
        challenge: Bounded<256>,
        code: Bounded<16>,
        expected: Option<Uuid>,
        operation_id: Uuid,
        factor: Option<crate::contract::FactorInput>,
    },
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Operation {
    operation_id: Uuid,
}

pub(super) async fn start(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: Start = wire::read_body::<Start, rpc_pb::AccountDeletionChallengeRequest, _>(
            &headers,
            body,
            |pb| {
                Ok(Start {
                    email: req_bounded(pb.email)?,
                    expected: opt_uuid(pb.expected)?,
                })
            },
        )
        .await?;
        let authority = &state.inner.authority;
        authority.require(Method::EmailCode)?;
        let address =
            EmailAddress::parse(request.email.expose()).ok_or(ContractError::InvalidEmail)?;
        match authority.start_deletion(&address, request.expected).await? {
            ChallengeOutcome::Issued { handle, expires_at } => {
                Ok(issued(format, &handle, expires_at))
            }
            ChallengeOutcome::RateLimited(_) => Err(ContractError::RateLimited),
        }
    })
    .await
}

pub(super) async fn confirm(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: Confirm = wire::read_body_with_limit::<
            Confirm,
            rpc_pb::FactorDeletionRequest,
            _,
        >(&headers, body, MAX_PASSWORD_BODY_BYTES, |pb| {
            use rpc_pb::factor_deletion_request::Method as PbMethod;
            let factor = pb.factor.map(TryInto::try_into).transpose()?;
            match pb.method.ok_or(ContractError::MalformedRequest)? {
                PbMethod::Password(p) => Ok(Confirm::Password {
                    email: opt_bounded(p.email)?,
                    username: opt_bounded(p.username)?,
                    password: req_bounded(p.password)?,
                    expected: opt_uuid(p.expected)?,
                    factor,
                    operation_id: req_uuid(p.operation_id)?,
                }),
                PbMethod::EmailCode(c) => Ok(Confirm::EmailCode {
                    challenge: req_bounded(c.challenge)?,
                    code: req_bounded(c.code)?,
                    expected: opt_uuid(c.expected)?,
                    factor,
                    operation_id: req_uuid(c.operation_id)?,
                }),
            }
        })
        .await?;
        let authority = &state.inner.authority;
        let receipt = match request {
            Confirm::Password {
                email,
                username,
                password,
                expected,
                operation_id,
                factor,
            } => {
                authority.require(Method::Password)?;
                let identifier = identifier(email.as_ref(), username.as_ref())?;
                if identifier.is_none() && expected.is_none() {
                    return Err(ContractError::InvalidIdentifier);
                }
                authority
                    .confirm_deletion_password(
                        identifier,
                        password.expose(),
                        expected,
                        operation_id,
                        factor.as_ref(),
                    )
                    .await?
            }
            Confirm::EmailCode {
                challenge,
                code,
                expected,
                operation_id,
                factor,
            } => {
                let handle = ChallengeHandle::parse(challenge.expose())
                    .ok_or(ContractError::ChallengeClosed)?;
                let code = Code::parse(code.expose()).ok_or(ContractError::InvalidCode)?;
                authority
                    .confirm_deletion_code(&handle, &code, expected, operation_id, factor.as_ref())
                    .await?
            }
        };
        let receipt = wire(receipt?);
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &receipt,
            rpc_pb::AccountDeletionReceipt::from,
        ))
    })
    .await
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pending {
    after: Option<Uuid>,
}

pub(super) async fn pending(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    query: Result<Query<Pending>, axum::extract::rejection::QueryRejection>,
) -> Response {
    wire::respond(&headers, async |format| {
        let Query(query) = query.map_err(|_| ContractError::MalformedRequest)?;
        let receipts: Vec<AccountDeletion> = state
            .inner
            .authority
            .pending_deletions(query.after)
            .await?
            .into_iter()
            .map(wire)
            .collect();
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &receipts,
            |items| rpc_pb::AccountDeletionPendingResponse::from(items.as_slice()),
        ))
    })
    .await
}

pub(super) async fn status(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let request: Operation = wire::read_body::<
            Operation,
            rpc_pb::AccountDeletionOperationRequest,
            _,
        >(&headers, body, |pb| {
            Ok(Operation {
                operation_id: req_uuid(pb.operation_id)?,
            })
        })
        .await?;
        let receipt = state
            .inner
            .authority
            .deletion(request.operation_id)
            .await?
            .map(wire);
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &receipt,
            |item| rpc_pb::AccountDeletionStatusResponse::from(item.as_ref()),
        ))
    })
    .await
}

pub(super) async fn finish(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |_format| {
        let request: Operation = wire::read_body::<
            Operation,
            rpc_pb::AccountDeletionOperationRequest,
            _,
        >(&headers, body, |pb| {
            Ok(Operation {
                operation_id: req_uuid(pb.operation_id)?,
            })
        })
        .await?;
        state
            .inner
            .authority
            .finish_deletion(request.operation_id)
            .await?;
        Ok(StatusCode::NO_CONTENT.into_response())
    })
    .await
}
