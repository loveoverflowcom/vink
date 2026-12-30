//! Private Identity RPC handlers for Google OIDC sign-in (#1242).
//!
//! `start`, `complete` and `link/complete` require `Method::Google` (`native` + configured
//! `VINK_IDENTITY_GOOGLE_*`); `cancel` requires only `Method::Sessions` so disabling the Google
//! flag still allows cancelling pending flows. Every path sits under `/identity/v1/google/` and
//! inherits [`WRITE_DEADLINE`] (5 s) from [`super::writes`].

use super::*;
use crate::contract::{
    GoogleCancelRequest, GoogleCancelResponse, GoogleCompleteRequest, GoogleCompleteResponse,
    GoogleLinkCompleteRequest, GoogleLinkCompleteResponse, GoogleLinkRejection,
    GoogleSignInRejection, GoogleStartResponse,
};
use crate::external::ExternalSignInHandle;
use crate::outcome::{
    ExternalLinkOutcome, ExternalLinkRejection, ExternalSignInOutcome, ExternalSignInRejection,
};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyStart {}

pub(super) async fn start(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let authority = &state.inner.authority;
        authority.require(Method::Google)?;
        let _req: EmptyStart =
            wire::read_body::<EmptyStart, rpc_pb::GoogleStartRequest, _>(&headers, body, |_| {
                Ok(EmptyStart {})
            })
            .await?;
        let (authorize_url, started) = authority.start_google_sign_in().await?;
        let answer = GoogleStartResponse {
            authorize_url,
            handle: started.handle.encode(),
            expires_at: started.expires_at,
        };
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &answer,
            rpc_pb::GoogleStartResponse::from,
        ))
    })
    .await
}

pub(super) async fn complete(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let authority = &state.inner.authority;
        authority.require(Method::Google)?;
        let request: GoogleCompleteRequest = wire::read_body::<
            GoogleCompleteRequest,
            rpc_pb::GoogleCompleteRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        let answer = match (request.code, request.error) {
            (Some(_), Some(_)) | (None, None) => return Err(ContractError::MalformedRequest),
            (None, Some(error)) => {
                let Some(handle) = ExternalSignInHandle::parse(request.handle.expose()) else {
                    return Ok(encode_complete(
                        format,
                        &GoogleCompleteResponse::Rejected {
                            reason: GoogleSignInRejection::Closed,
                        },
                    ));
                };
                let matched = authority
                    .reject_google_callback(&handle, request.state.expose())
                    .await?;
                let reason = if !matched {
                    GoogleSignInRejection::Closed
                } else if error.expose() == "access_denied" {
                    GoogleSignInRejection::Cancelled
                } else {
                    GoogleSignInRejection::ProviderUnavailable
                };
                GoogleCompleteResponse::Rejected { reason }
            }
            (Some(code), None) => {
                let Some(handle) = ExternalSignInHandle::parse(request.handle.expose()) else {
                    return Ok(encode_complete(
                        format,
                        &GoogleCompleteResponse::Rejected {
                            reason: GoogleSignInRejection::Closed,
                        },
                    ));
                };
                match authority
                    .complete_google_sign_in(&handle, request.state.expose(), code.expose())
                    .await?
                {
                    ExternalSignInOutcome::FactorRequired(p) => {
                        return Ok(super::factors::required(format, p, SessionPurpose::Product));
                    }
                    ExternalSignInOutcome::Authenticated(session) => {
                        tracing::info!(
                            purpose = session.credential.purpose().as_str(),
                            "google session issued"
                        );
                        GoogleCompleteResponse::Authenticated {
                            subject: subject(session.account_id),
                            authenticated_at: session.authenticated_at,
                            session: issued_session(&session),
                        }
                    }
                    // Preserve `min(challenge_expires_at, sign_in_expires_at)` verbatim (#1253).
                    ExternalSignInOutcome::ConfirmRequired {
                        challenge,
                        expires_at,
                    } => GoogleCompleteResponse::ConfirmRequired {
                        challenge: challenge.encode(),
                        expires_at,
                    },
                    ExternalSignInOutcome::Rejected(ExternalSignInRejection::Closed) => {
                        GoogleCompleteResponse::Rejected {
                            reason: GoogleSignInRejection::Closed,
                        }
                    }
                    ExternalSignInOutcome::Rejected(ExternalSignInRejection::EmailUnverified) => {
                        GoogleCompleteResponse::Rejected {
                            reason: GoogleSignInRejection::EmailUnverified,
                        }
                    }
                    ExternalSignInOutcome::Rejected(ExternalSignInRejection::AccountDisabled) => {
                        GoogleCompleteResponse::Rejected {
                            reason: GoogleSignInRejection::AccountDisabled,
                        }
                    }
                    ExternalSignInOutcome::Rejected(ExternalSignInRejection::RateLimited(
                        throttle,
                    )) => {
                        tracing::warn!(
                            throttle = throttle.label(),
                            "google sign-in confirmation code refused: throttle"
                        );
                        return Err(ContractError::RateLimited);
                    }
                }
            }
        };
        Ok(encode_complete(format, &answer))
    })
    .await
}

fn encode_complete(format: wire::WireFormat, answer: &GoogleCompleteResponse) -> Response {
    wire::encode_success(
        StatusCode::OK,
        format,
        answer,
        rpc_pb::GoogleCompleteResponse::from,
    )
}

pub(super) async fn link_complete(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let authority = &state.inner.authority;
        authority.require(Method::Google)?;
        let request: GoogleLinkCompleteRequest = wire::read_body::<
            GoogleLinkCompleteRequest,
            rpc_pb::GoogleLinkCompleteRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        let code = Code::parse(request.code.expose()).ok_or(ContractError::MalformedRequest)?;
        let answer = match (
            ExternalSignInHandle::parse(request.handle.expose()),
            ChallengeHandle::parse(request.challenge.expose()),
        ) {
            (Some(handle), Some(challenge)) => {
                match authority
                    .complete_google_link(&handle, &challenge, &code)
                    .await?
                {
                    ExternalLinkOutcome::FactorRequired(p) => {
                        return Ok(super::factors::required(format, p, SessionPurpose::Product));
                    }
                    ExternalLinkOutcome::Authenticated(session) => {
                        tracing::info!(
                            purpose = session.credential.purpose().as_str(),
                            "google link session issued"
                        );
                        GoogleLinkCompleteResponse::Authenticated {
                            subject: subject(session.account_id),
                            authenticated_at: session.authenticated_at,
                            session: issued_session(&session),
                        }
                    }
                    ExternalLinkOutcome::Rejected(ExternalLinkRejection::InvalidCode) => {
                        GoogleLinkCompleteResponse::Rejected {
                            reason: GoogleLinkRejection::InvalidCode,
                        }
                    }
                    ExternalLinkOutcome::Rejected(ExternalLinkRejection::ChallengeClosed) => {
                        GoogleLinkCompleteResponse::Rejected {
                            reason: GoogleLinkRejection::ChallengeClosed,
                        }
                    }
                    ExternalLinkOutcome::Rejected(ExternalLinkRejection::AlreadyLinked) => {
                        GoogleLinkCompleteResponse::Rejected {
                            reason: GoogleLinkRejection::AlreadyLinked,
                        }
                    }
                    ExternalLinkOutcome::Rejected(ExternalLinkRejection::AccountDisabled) => {
                        GoogleLinkCompleteResponse::Rejected {
                            reason: GoogleLinkRejection::AccountDisabled,
                        }
                    }
                }
            }
            _ => GoogleLinkCompleteResponse::Rejected {
                reason: GoogleLinkRejection::ChallengeClosed,
            },
        };
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &answer,
            rpc_pb::GoogleLinkCompleteResponse::from,
        ))
    })
    .await
}

pub(super) async fn cancel(
    State(state): State<IdentityState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    wire::respond(&headers, async |format| {
        let authority = &state.inner.authority;
        authority.require(Method::Sessions)?;
        let request: GoogleCancelRequest = wire::read_body::<
            GoogleCancelRequest,
            rpc_pb::GoogleCancelRequest,
            _,
        >(&headers, body, TryInto::try_into)
        .await?;
        if let Some(handle) = ExternalSignInHandle::parse(request.handle.expose()) {
            let _ = authority.cancel_google_sign_in(&handle).await?;
        }
        let answer = GoogleCancelResponse { cancelled: true };
        Ok(wire::encode_success(
            StatusCode::OK,
            format,
            &answer,
            rpc_pb::GoogleCancelResponse::from,
        ))
    })
    .await
}
