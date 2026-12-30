use super::*;
use std::fmt;

pub use crate::application::account::AccountDeletion;

#[derive(Clone, PartialEq, Eq)]
pub enum AccountDeletionProof {
    Password {
        operation_id: Uuid,
        /// The account of the browser session, when there is one.
        expected: Option<Uuid>,
        /// Optional only with `expected`.
        identifier: Option<LoginIdentifier>,
        password: String,
    },
    EmailCode {
        operation_id: Uuid,
        expected: Option<Uuid>,
        challenge: String,
        code: String,
    },
}

impl fmt::Debug for AccountDeletionProof {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Password {
                operation_id,
                expected,
                ..
            } => f
                .debug_struct("AccountDeletionProof::Password")
                .field("operation_id", operation_id)
                .field("expected", expected)
                .field("identifier", &"<redacted>")
                .field("password", &"<redacted>")
                .finish(),
            Self::EmailCode {
                operation_id,
                expected,
                ..
            } => f
                .debug_struct("AccountDeletionProof::EmailCode")
                .field("operation_id", operation_id)
                .field("expected", expected)
                .field("challenge", &"<redacted>")
                .field("code", &"<redacted>")
                .finish(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeletionError {
    InvalidEmail,
    InvalidCredentials,
    InvalidCode,
    Closed,
    RateLimited,
    Call(CallError),
}

fn receipt_from_proto(pb: rpc_pb::AccountDeletionReceipt) -> Option<AccountDeletion> {
    Some(AccountDeletion {
        account_id: Uuid::try_parse(&pb.account_id).ok()?,
        operation_id: Uuid::try_parse(&pb.operation_id).ok()?,
        accepted_at: rfc3339(&pb.accepted_at_rfc3339)?,
    })
}

impl IdentityClient {
    pub async fn start_account_deletion(
        &self,
        email: &str,
        expected: Option<Uuid>,
    ) -> Result<IssuedChallenge, DeletionError> {
        let body = self
            .encode_body(
                serde_json::json!({ "email": email, "expected": expected }),
                rpc_pb::AccountDeletionChallengeRequest {
                    email: Some(email.to_owned()),
                    expected: expected.map(|id| id.to_string()),
                },
            )
            .map_err(DeletionError::Call)?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/account-deletion/challenges",
                body,
            )
            .await
            .map_err(DeletionError::Call)?;
        if status.is_success() {
            return decode_challenge(media, &bytes).map_err(DeletionError::Call);
        }
        Err(map_deletion_error(status, media, &bytes))
    }

    pub(crate) async fn confirm_account_deletion(
        &self,
        proof: AccountDeletionProof,
        factor: Option<factors::Proof>,
    ) -> Result<AccountDeletion, DeletionError> {
        let (mut json_val, proto) = match proof {
            AccountDeletionProof::Password {
                operation_id,
                expected,
                identifier,
                password,
            } => {
                let mut json = serde_json::json!({
                    "method": "password",
                    "operation_id": operation_id,
                    "expected": expected,
                    "password": password,
                });
                if let Some(identifier) = &identifier {
                    identifier.name_in(&mut json);
                }
                let named = identifier.as_ref();
                (
                    json,
                    rpc_pb::AccountDeletionConfirmRequest {
                        method: Some(rpc_pb::account_deletion_confirm_request::Method::Password(
                            rpc_pb::AccountDeletionPasswordProof {
                                username: named
                                    .and_then(LoginIdentifier::username)
                                    .map(str::to_owned),
                                password: Some(password),
                                expected: expected.map(|id| id.to_string()),
                                operation_id: Some(operation_id.to_string()),
                                email: named.and_then(LoginIdentifier::email).map(str::to_owned),
                            },
                        )),
                    },
                )
            }
            AccountDeletionProof::EmailCode {
                operation_id,
                expected,
                challenge,
                code,
            } => (
                serde_json::json!({
                    "method": "email_code",
                    "operation_id": operation_id,
                    "expected": expected,
                    "challenge": challenge,
                    "code": code,
                }),
                rpc_pb::AccountDeletionConfirmRequest {
                    method: Some(rpc_pb::account_deletion_confirm_request::Method::EmailCode(
                        rpc_pb::AccountDeletionEmailCodeProof {
                            challenge: Some(challenge),
                            code: Some(code),
                            expected: expected.map(|id| id.to_string()),
                            operation_id: Some(operation_id.to_string()),
                        },
                    )),
                },
            ),
        };
        if let Some(proof) = &factor {
            json_val["factor"] = serde_json::json!(proof);
        }
        use rpc_pb::{
            account_deletion_confirm_request::Method as Old, factor_deletion_request::Method as New,
        };
        let proto = rpc_pb::FactorDeletionRequest {
            method: proto.method.map(|m| match m {
                Old::Password(v) => New::Password(v),
                Old::EmailCode(v) => New::EmailCode(v),
            }),
            factor: factor.map(Into::into),
        };
        let body = self
            .encode_body(json_val, proto)
            .map_err(DeletionError::Call)?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/account-deletion/confirm",
                body,
            )
            .await
            .map_err(DeletionError::Call)?;
        decode_deletion(status, media, &bytes, |pb_bytes| {
            let pb = rpc_pb::AccountDeletionReceipt::decode(pb_bytes).ok()?;
            receipt_from_proto(pb)
        })
    }

    pub async fn account_deletion_status(
        &self,
        operation_id: Uuid,
    ) -> Result<Option<AccountDeletion>, DeletionError> {
        let body = self
            .encode_body(
                serde_json::json!({ "operation_id": operation_id }),
                rpc_pb::AccountDeletionOperationRequest {
                    operation_id: Some(operation_id.to_string()),
                },
            )
            .map_err(DeletionError::Call)?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/account-deletion/status",
                body,
            )
            .await
            .map_err(DeletionError::Call)?;
        decode_deletion(status, media, &bytes, |pb_bytes| {
            let pb = rpc_pb::AccountDeletionStatusResponse::decode(pb_bytes).ok()?;
            Some(match pb.receipt {
                Some(r) => Some(receipt_from_proto(r)?),
                None => None,
            })
        })
    }

    pub async fn pending_account_deletions(
        &self,
        after: Option<Uuid>,
    ) -> Result<Vec<AccountDeletion>, DeletionError> {
        let path = "/identity/v1/account-deletion/pending";
        let path = after.map_or_else(
            || path.to_owned(),
            |cursor| format!("{path}?after={cursor}"),
        );
        let (status, media, bytes) = self
            .call(Method::GET, &path, vec![])
            .await
            .map_err(DeletionError::Call)?;
        decode_deletion(status, media, &bytes, |pb_bytes| {
            let pb = rpc_pb::AccountDeletionPendingResponse::decode(pb_bytes).ok()?;
            pb.receipts
                .into_iter()
                .map(receipt_from_proto)
                .collect::<Option<Vec<_>>>()
        })
    }

    pub async fn finish_account_deletion(&self, operation_id: Uuid) -> Result<(), DeletionError> {
        let body = self
            .encode_body(
                serde_json::json!({ "operation_id": operation_id }),
                rpc_pb::AccountDeletionOperationRequest {
                    operation_id: Some(operation_id.to_string()),
                },
            )
            .map_err(DeletionError::Call)?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/account-deletion/finish",
                body,
            )
            .await
            .map_err(DeletionError::Call)?;
        if status != StatusCode::NO_CONTENT {
            return Err(DeletionError::Call(error_for(status, media, &bytes)));
        }
        Ok(())
    }
}

fn map_deletion_error(status: StatusCode, media: Option<RpcCodec>, bytes: &[u8]) -> DeletionError {
    match (status.as_u16(), error_code(media, bytes).as_str()) {
        (422, "invalid_email") => DeletionError::InvalidEmail,
        (422, "invalid_credentials") => DeletionError::InvalidCredentials,
        (422, "invalid_code") => DeletionError::InvalidCode,
        (409, "challenge_closed") => DeletionError::Closed,
        (429, "rate_limited") => DeletionError::RateLimited,
        _ => DeletionError::Call(error_for(status, media, bytes)),
    }
}

fn decode_deletion<T: serde::de::DeserializeOwned>(
    status: StatusCode,
    media: Option<RpcCodec>,
    bytes: &[u8],
    decode_pb: impl FnOnce(&[u8]) -> Option<T>,
) -> Result<T, DeletionError> {
    if status.is_success() {
        let malformed = || DeletionError::Call(CallError::Unavailable(Failure::MalformedResponse));
        return match media.ok_or_else(malformed)? {
            RpcCodec::Json => serde_json::from_slice(bytes).map_err(|_| malformed()),
            RpcCodec::Protobuf => decode_pb(bytes).ok_or_else(malformed),
        };
    }
    Err(map_deletion_error(status, media, bytes))
}
