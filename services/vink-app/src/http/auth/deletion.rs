//! The browser-facing deletion ceremony. A proof never yields an ordinary session.
use super::*;
use crate::http::wire::required_uuid;
use crate::identity::client::{AccountDeletion, AccountDeletionProof, DeletionError};

const DELETE_COOKIE: &str = "__Host-vink_delete_account";
const ISSUE_LIMIT: RateLimit = RateLimit {
    bucket: "account_delete.challenge",
    ..SIGN_IN_CHALLENGE
};
const CODE_LIMIT: RateLimit = RateLimit {
    bucket: "account_delete.code",
    ..SIGN_IN_COMPLETE
};
const STATUS_LIMIT: RateLimit = RateLimit {
    bucket: "account_delete.status",
    ..SIGN_IN_COMPLETE
};
const PASSWORD_LIMIT: RateLimit = RateLimit {
    bucket: "account_delete.password",
    ..PASSWORD_LOGIN
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Start {
    email: String,
}

#[derive(Serialize)]
struct Sent {
    challenge_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
}

#[derive(Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Confirm {
    /// A browser with a session sends only `password`; a guest also names the account.
    Password {
        factor: Option<factors::Proof>,
        operation_id: Uuid,
        #[serde(default)]
        email: Option<String>,
        #[serde(default)]
        username: Option<String>,
        password: String,
    },
    EmailCode {
        factor: Option<factors::Proof>,
        operation_id: Uuid,
        challenge_id: Uuid,
        code: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Operation {
    operation_id: Uuid,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    Accepted,
    Deleted,
}

#[derive(Serialize)]
struct DeletionReceipt {
    state: Stage,
}

impl ToProto for DeletionReceipt {
    type Proto = auth_pb::AccountDeletionReceipt;
    fn to_proto(&self) -> Self::Proto {
        let state = match self.state {
            Stage::Accepted => auth_pb::AccountDeletionStage::Accepted,
            Stage::Deleted => auth_pb::AccountDeletionStage::Deleted,
        };
        auth_pb::AccountDeletionReceipt {
            state: state as i32,
        }
    }
}

impl ToProto for Sent {
    type Proto = auth_pb::AccountDeletionChallenge;
    fn to_proto(&self) -> Self::Proto {
        auth_pb::AccountDeletionChallenge {
            challenge_id: self.challenge_id.to_string(),
            expires_at_rfc3339: rfc3339(self.expires_at),
        }
    }
}

impl FromProto for Start {
    type Proto = auth_pb::EmailChallengeRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            email: required(pb.email, "email")?,
        })
    }
}

impl FromProto for Confirm {
    type Proto = factors::pb::DeletionRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        use factors::pb::deletion_request::Method;
        Ok(match required(pb.method, "method")? {
            Method::Password(proof) => Self::Password {
                factor: pb.factor.map(Into::into),
                operation_id: required_uuid(proof.operation_id, "operation_id")?,
                email: proof.email,
                username: proof.username,
                password: required(proof.password, "password")?,
            },
            Method::EmailCode(proof) => Self::EmailCode {
                factor: pb.factor.map(Into::into),
                operation_id: required_uuid(proof.operation_id, "operation_id")?,
                challenge_id: required_uuid(proof.challenge_id, "challenge_id")?,
                code: required(proof.code, "code")?,
            },
        })
    }
}

impl FromProto for Operation {
    type Proto = auth_pb::AccountDeletionStatusRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            operation_id: required_uuid(pb.operation_id, "operation_id")?,
        })
    }
}

fn refusal(error: DeletionError) -> ApiError {
    match error {
        DeletionError::InvalidEmail => ApiError::Validation {
            field: "email",
            message: "invalid email address".into(),
        },
        DeletionError::InvalidCredentials => ApiError::InvalidCredentials,
        DeletionError::InvalidCode => ApiError::CodeRejected,
        DeletionError::Closed => ApiError::ChallengeClosed,
        DeletionError::RateLimited => ApiError::RateLimited {
            retry_after_seconds: None,
        },
        DeletionError::Call(error) => unavailable(error),
    }
}

/// The signed-in ceremony can only affect the presenting account. An expired/revoked cookie
/// cannot authorize anything, so disabled users use the same dedicated proof as a guest.
async fn expected_account(
    client: &IdentityClient,
    parts: &Parts,
) -> Result<Option<Uuid>, ApiError> {
    let Some(credential) = presented_credential(parts) else {
        return Ok(None);
    };
    match client.verify(credential).await.map_err(unavailable)? {
        Verification::Authenticated {
            authority, subject, ..
        } if authority == "vink-identity" => Ok(Some(
            Uuid::parse_str(&subject).map_err(|_| ApiError::DependencyUnavailable)?,
        )),
        Verification::Rejected => Ok(None),
        Verification::Authenticated { .. } => Err(ApiError::AuthorityNotConfigured),
    }
}

pub(super) async fn start(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let client = sign_in_client(&state)?;
    let (parts, body) = request.into_parts();
    admit(&state, &parts, &ISSUE_LIMIT).await?;
    let expected = expected_account(client, &parts).await?;
    let request: Start = wire_json(parts, body).await?;
    if request.email.len() > 254 {
        return Err(refusal(DeletionError::InvalidEmail));
    }
    let issued = client
        .start_account_deletion(&request.email, expected)
        .await
        .map_err(refusal)?;
    let challenge_id =
        challenge_handle_id(&issued.handle).ok_or(ApiError::DependencyUnavailable)?;
    let cookie = cookie(
        DELETE_COOKIE,
        &issued.handle,
        "Strict",
        seconds_until(issued.expires_at),
    )
    .ok_or(ApiError::DependencyUnavailable)?;
    Ok((
        StatusCode::ACCEPTED,
        [(header::SET_COOKIE, cookie)],
        Wired(Sent {
            challenge_id,
            expires_at: issued.expires_at,
        }),
    )
        .into_response())
}

pub(super) async fn confirm(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let client = sign_in_client(&state)?;
    let (parts, body) = request.into_parts();
    let expected = expected_account(client, &parts).await?;
    let challenge = single_cookie(&parts.headers, DELETE_COOKIE)
        .filter(|handle| handle.len() <= 256)
        .map(str::to_owned);
    let net = network(&state, &parts).ok_or(ApiError::DependencyUnavailable)?;
    let request: Confirm = wire_json(parts, body).await?;
    let (limit, factor, proof) = match request {
        Confirm::Password {
            factor,
            operation_id,
            email,
            username,
            password,
        } => {
            let identifier = one_identifier(email, username)?;
            if identifier.is_none() && expected.is_none() {
                return Err(identifier_required());
            }
            if operation_id.is_nil()
                || !identifier.as_ref().is_none_or(LoginIdentifier::fits_wire)
                || !(1..=MAX_CREDENTIAL_BYTES).contains(&password.len())
            {
                return Err(ApiError::InvalidCredentials);
            }
            (
                &PASSWORD_LIMIT,
                factor,
                AccountDeletionProof::Password {
                    operation_id,
                    expected,
                    identifier,
                    password,
                },
            )
        }
        Confirm::EmailCode {
            factor,
            operation_id,
            challenge_id,
            code,
        } if !operation_id.is_nil() && code.len() <= 16 => {
            let handle = challenge
                .filter(|handle| challenge_handle_id(handle) == Some(challenge_id))
                .ok_or(ApiError::ChallengeClosed)?;
            (
                &CODE_LIMIT,
                factor,
                AccountDeletionProof::EmailCode {
                    operation_id,
                    expected,
                    challenge: handle,
                    code,
                },
            )
        }
        Confirm::EmailCode { .. } => return Err(ApiError::ChallengeClosed),
    };
    admit_network(&state, net, limit).await?;
    let operation = client
        .confirm_account_deletion(proof, factor.map(factors::normalize).transpose()?)
        .await
        .map_err(refusal)?;

    // Identity has revoked the proof's sessions already. Let the receipt's background consumer
    // finish if App is temporarily slow, the request disconnects, or this process restarts.
    let applied = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        state.vink.store().apply_account_deletion(operation),
    )
    .await
    .is_ok_and(|result| result.is_ok());
    Ok(receipt(applied))
}

pub(super) async fn status(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Response, ApiError> {
    let client = state
        .sign_in
        .as_ref()
        .ok_or(ApiError::AuthorityNotConfigured)?;
    let (parts, body) = request.into_parts();
    let expected = expected_account(client, &parts).await?;
    admit(&state, &parts, &STATUS_LIMIT).await?;
    let request: Operation = wire_json(parts, body).await?;
    let operation: AccountDeletion = client
        .account_deletion_status(request.operation_id)
        .await
        .map_err(refusal)?
        .filter(|op| expected.is_none_or(|expected| expected == op.account_id))
        .ok_or(ApiError::ChallengeClosed)?;
    let applied = state
        .vink
        .store()
        .account_deletion_applied(operation.operation_id)
        .await
        .unwrap_or(false);
    Ok(receipt(applied))
}

fn receipt(applied: bool) -> Response {
    let (status, state) = if applied {
        (StatusCode::OK, Stage::Deleted)
    } else {
        (StatusCode::ACCEPTED, Stage::Accepted)
    };
    let mut response = (status, Wired(DeletionReceipt { state })).into_response();
    for name in [
        SESSION_COOKIE,
        DELETE_COOKIE,
        CHALLENGE_COOKIE,
        REGISTER_COOKIE,
    ] {
        response
            .headers_mut()
            .append(header::SET_COOKIE, clear(name));
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::proto_fixtures::{assert_pb, request};
    use time::macros::datetime;

    const OPERATION: &str = "018f3c2e-0000-7000-8000-00000000d001";
    const CHALLENGE: &str = "018f3c2e-0000-7000-8000-00000000d002";

    #[test]
    fn deletion_protobuf_fixtures_decode_like_json() {
        assert_pb(
            "auth.deletion.challenge.pb",
            &Sent {
                challenge_id: Uuid::parse_str(CHALLENGE).unwrap(),
                expires_at: datetime!(2026-11-07 10:10:00 UTC),
            },
        );
        assert_pb(
            "auth.deletion.receipt.accepted.pb",
            &DeletionReceipt {
                state: Stage::Accepted,
            },
        );
        assert_pb(
            "auth.deletion.receipt.deleted.pb",
            &DeletionReceipt {
                state: Stage::Deleted,
            },
        );
        assert_eq!(
            serde_json::to_value(DeletionReceipt {
                state: Stage::Accepted
            })
            .unwrap(),
            serde_json::json!({ "state": "accepted" })
        );
        use factors::pb::deletion_request::Method;
        for (name, email, username) in [
            ("password.request", None, Some("trieu_nguyen")),
            ("password.request.session", None, None),
            (
                "password.request.email",
                Some("trieu.nguyen@vi-du.vn"),
                None,
            ),
        ] {
            let password: Confirm = request(
                &format!("auth.deletion.confirm.{name}.pb"),
                factors::pb::DeletionRequest {
                    factor: None,
                    method: Some(Method::Password(auth_pb::AccountDeletionPasswordProof {
                        operation_id: Some(OPERATION.into()),
                        username: username.map(str::to_owned),
                        password: Some("correct-horse-battery-staple".into()),
                        email: email.map(str::to_owned),
                    })),
                },
            );
            let Confirm::Password {
                operation_id,
                factor: None,
                email: decoded_email,
                username: decoded_username,
                password,
            } = password
            else {
                panic!("{name}");
            };
            assert_eq!(operation_id.to_string(), OPERATION);
            assert_eq!(decoded_email.as_deref(), email, "{name}");
            assert_eq!(decoded_username.as_deref(), username, "{name}");
            assert_eq!(password, "correct-horse-battery-staple");
        }
        let code: Confirm = request(
            "auth.deletion.confirm.email_code.request.pb",
            factors::pb::DeletionRequest {
                factor: None,
                method: Some(Method::EmailCode(auth_pb::AccountDeletionEmailCodeProof {
                    operation_id: Some(OPERATION.into()),
                    challenge_id: Some(CHALLENGE.into()),
                    code: Some("123456".into()),
                })),
            },
        );
        let json: Confirm = serde_json::from_value(serde_json::json!({
            "method": "email_code",
            "operation_id": OPERATION,
            "challenge_id": CHALLENGE,
            "code": "123456",
        }))
        .unwrap();
        match (code, json) {
            (
                Confirm::EmailCode {
                    operation_id: a,
                    factor: None,
                    challenge_id: b,
                    code: c,
                },
                Confirm::EmailCode {
                    operation_id: x,
                    factor: None,
                    challenge_id: y,
                    code: z,
                },
            ) => assert_eq!((a, b, c), (x, y, z)),
            _ => panic!("email code proof"),
        }
        let status: Operation = request(
            "auth.deletion.status.request.pb",
            auth_pb::AccountDeletionStatusRequest {
                operation_id: Some(OPERATION.into()),
            },
        );
        assert_eq!(status.operation_id.to_string(), OPERATION);
        assert!(Confirm::from_proto(factors::pb::DeletionRequest::default()).is_err());
    }
}
