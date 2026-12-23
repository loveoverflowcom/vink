//! App consumer client and decoders for Identity's Google OIDC private RPCs (#1242).
//!
//! Every Google RPC uses `self.write_timeout` (4.5 s) to stay above Google's 3 s I/O budget and
//! below Identity's 5 s write deadline. Issued sessions are accepted only as `product` sessions
//! via [`IdentityClient::accept_issued`], and missing/unknown `operations.google` capabilities
//! fail closed to `Authority::NotConfigured`.

use std::fmt;

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdentityCapabilities {
    pub authority: Authority,
    pub google: Authority,
}

/// Started Google OIDC transaction returned by `POST /identity/v1/google/start`.
/// `authorize_url` contains `state`/`nonce` and `handle` carries a browser secret.
#[derive(Clone, PartialEq, Eq)]
pub struct GoogleSignInStart {
    pub authorize_url: String,
    pub handle: String,
    pub expires_at: OffsetDateTime,
}

impl fmt::Debug for GoogleSignInStart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GoogleSignInStart")
            .field("authorize_url", &"<redacted>")
            .field("handle", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GoogleCallbackInput<'a> {
    Code { state: &'a str, code: &'a str },
    Error { state: &'a str, error: &'a str },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoogleCompleteRefusal {
    Closed,
    Cancelled,
    EmailUnverified,
    AccountDisabled,
    ProviderUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoogleCompleteOutcome {
    Authenticated(IssuedSession),
    /// Carries Identity's exact `expires_at` (`min(challenge_expires_at, sign_in_expires_at)`).
    ConfirmRequired(IssuedChallenge),
    Refused(GoogleCompleteRefusal),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoogleCompleteError {
    RateLimited,
    Call(CallError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoogleLinkRefusal {
    InvalidCode,
    ChallengeClosed,
    AlreadyLinked,
    AccountDisabled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoogleLinkOutcome {
    Authenticated(IssuedSession),
    Refused(GoogleLinkRefusal),
}

#[derive(Deserialize)]
struct WireGoogleStart {
    authorize_url: String,
    handle: String,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
enum WireGoogleComplete {
    Authenticated {
        subject: WireSubject,
        session: WireIssuedSession,
    },
    ConfirmRequired {
        challenge: String,
        #[serde(with = "time::serde::rfc3339")]
        expires_at: OffsetDateTime,
    },
    Rejected {
        reason: String,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
enum WireGoogleLinkComplete {
    Authenticated {
        subject: WireSubject,
        session: WireIssuedSession,
    },
    Rejected {
        reason: String,
    },
}

#[derive(Debug, Deserialize)]
struct WireGoogleCancel {
    cancelled: bool,
}

#[derive(Debug, Deserialize)]
struct WireCapabilitiesFull {
    contract: String,
    authority: WireAvailability,
    #[serde(default)]
    operations: Option<WireOperations>,
}

#[derive(Debug, Deserialize)]
struct WireOperations {
    #[serde(default)]
    google: Option<String>,
}

fn decode_google_capability_json(raw: Option<&str>) -> Authority {
    match raw {
        Some("available") => Authority::Available,
        _ => Authority::NotConfigured,
    }
}

fn decode_google_capability_proto(ops: Option<&rpc_pb::Operations>) -> Authority {
    match ops.and_then(|o| rpc_pb::Availability::try_from(o.google).ok()) {
        Some(rpc_pb::Availability::Available) => Authority::Available,
        _ => Authority::NotConfigured,
    }
}

pub(super) fn decode_identity_capabilities(
    media: Option<RpcCodec>,
    bytes: &[u8],
) -> Result<IdentityCapabilities, CallError> {
    let malformed = || CallError::Unavailable(Failure::MalformedResponse);
    match media.ok_or_else(malformed)? {
        RpcCodec::Json => {
            let caps: WireCapabilitiesFull =
                serde_json::from_slice(bytes).map_err(|_| malformed())?;
            if caps.contract != "vink.identity.v1" {
                return Err(malformed());
            }
            let authority = match caps.authority {
                WireAvailability::Available => Authority::Available,
                WireAvailability::NotConfigured => Authority::NotConfigured,
            };
            let google = decode_google_capability_json(
                caps.operations.as_ref().and_then(|o| o.google.as_deref()),
            );
            Ok(IdentityCapabilities { authority, google })
        }
        RpcCodec::Protobuf => {
            let pb = rpc_pb::CapabilitiesResponse::decode(bytes).map_err(|_| malformed())?;
            if pb.contract != "vink.identity.v1" {
                return Err(malformed());
            }
            let authority = match rpc_pb::Availability::try_from(pb.authority) {
                Ok(rpc_pb::Availability::Available) => Authority::Available,
                Ok(rpc_pb::Availability::NotConfigured) => Authority::NotConfigured,
                Ok(rpc_pb::Availability::Unspecified) | Err(_) => return Err(malformed()),
            };
            let google = decode_google_capability_proto(pb.operations.as_ref());
            Ok(IdentityCapabilities { authority, google })
        }
    }
}

impl IdentityClient {
    /// `GET /identity/v1/capabilities` including `operations.google` (fails closed when absent
    /// or unrecognized so older Identity binaries simply hide Google sign-in).
    pub async fn capabilities(&self) -> Result<IdentityCapabilities, CallError> {
        let (status, media, bytes) = self
            .call(Method::GET, "/identity/v1/capabilities", Vec::new())
            .await?;
        if status != StatusCode::OK {
            return Err(error_for(status, media, &bytes));
        }
        decode_identity_capabilities(media, &bytes)
    }

    pub async fn start_google_sign_in(&self) -> Result<GoogleSignInStart, CallError> {
        let body = self.encode_body(serde_json::json!({}), rpc_pb::GoogleStartRequest {})?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/google/start",
                body,
            )
            .await?;
        if status != StatusCode::OK {
            return Err(error_for(status, media, &bytes));
        }
        decode_google_start(media, &bytes)
    }

    pub async fn complete_google_sign_in(
        &self,
        handle: &str,
        input: GoogleCallbackInput<'_>,
    ) -> Result<GoogleCompleteOutcome, GoogleCompleteError> {
        let (json_val, proto) = match input {
            GoogleCallbackInput::Code { state, code } => (
                serde_json::json!({ "handle": handle, "state": state, "code": code }),
                rpc_pb::GoogleCompleteRequest {
                    handle: Some(handle.to_owned()),
                    state: Some(state.to_owned()),
                    result: Some(rpc_pb::google_complete_request::Result::Code(
                        code.to_owned(),
                    )),
                },
            ),
            GoogleCallbackInput::Error { state, error } => (
                serde_json::json!({ "handle": handle, "state": state, "error": error }),
                rpc_pb::GoogleCompleteRequest {
                    handle: Some(handle.to_owned()),
                    state: Some(state.to_owned()),
                    result: Some(rpc_pb::google_complete_request::Result::Error(
                        error.to_owned(),
                    )),
                },
            ),
        };
        let body = self
            .encode_body(json_val, proto)
            .map_err(GoogleCompleteError::Call)?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/google/complete",
                body,
            )
            .await
            .map_err(GoogleCompleteError::Call)?;
        match (status.as_u16(), error_code(media, &bytes).as_str()) {
            (200, _) => {}
            (429, "rate_limited") => return Err(GoogleCompleteError::RateLimited),
            _ => return Err(GoogleCompleteError::Call(error_for(status, media, &bytes))),
        }
        let parsed = decode_google_complete(media, &bytes).map_err(GoogleCompleteError::Call)?;
        match parsed {
            WireGoogleComplete::Authenticated { subject, session } => {
                let accepted = self
                    .accept_issued(SessionPurpose::Product, subject, session)
                    .await
                    .map_err(GoogleCompleteError::Call)?;
                Ok(GoogleCompleteOutcome::Authenticated(accepted))
            }
            WireGoogleComplete::ConfirmRequired {
                challenge,
                expires_at,
            } => Ok(GoogleCompleteOutcome::ConfirmRequired(IssuedChallenge {
                handle: challenge,
                expires_at,
            })),
            WireGoogleComplete::Rejected { reason } => {
                let refusal = parse_google_complete_refusal(&reason)
                    .ok_or(GoogleCompleteError::Call(CallError::Unavailable(
                        Failure::MalformedResponse,
                    )))?;
                Ok(GoogleCompleteOutcome::Refused(refusal))
            }
        }
    }

    pub async fn complete_google_link(
        &self,
        handle: &str,
        challenge: &str,
        code: &str,
    ) -> Result<GoogleLinkOutcome, CallError> {
        let body = self.encode_body(
            serde_json::json!({ "handle": handle, "challenge": challenge, "code": code }),
            rpc_pb::GoogleLinkCompleteRequest {
                handle: Some(handle.to_owned()),
                challenge: Some(challenge.to_owned()),
                code: Some(code.to_owned()),
            },
        )?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/google/link/complete",
                body,
            )
            .await?;
        if status != StatusCode::OK {
            return Err(error_for(status, media, &bytes));
        }
        match decode_google_link_complete(media, &bytes)? {
            WireGoogleLinkComplete::Authenticated { subject, session } => Ok(
                GoogleLinkOutcome::Authenticated(
                    self.accept_issued(SessionPurpose::Product, subject, session)
                        .await?,
                ),
            ),
            WireGoogleLinkComplete::Rejected { reason } => {
                let refusal = parse_google_link_refusal(&reason)
                    .ok_or(CallError::Unavailable(Failure::MalformedResponse))?;
                Ok(GoogleLinkOutcome::Refused(refusal))
            }
        }
    }

    pub async fn cancel_google_sign_in(&self, handle: &str) -> Result<bool, CallError> {
        let body = self.encode_body(
            serde_json::json!({ "handle": handle }),
            rpc_pb::GoogleCancelRequest {
                handle: Some(handle.to_owned()),
            },
        )?;
        let (status, media, bytes) = self
            .call_within(
                self.write_timeout,
                Method::POST,
                "/identity/v1/google/cancel",
                body,
            )
            .await?;
        if status != StatusCode::OK {
            return Err(error_for(status, media, &bytes));
        }
        decode_google_cancel(media, &bytes)
    }
}

fn parse_google_complete_refusal(raw: &str) -> Option<GoogleCompleteRefusal> {
    match raw {
        "closed" => Some(GoogleCompleteRefusal::Closed),
        "cancelled" => Some(GoogleCompleteRefusal::Cancelled),
        "email_unverified" => Some(GoogleCompleteRefusal::EmailUnverified),
        "account_disabled" => Some(GoogleCompleteRefusal::AccountDisabled),
        "provider_unavailable" => Some(GoogleCompleteRefusal::ProviderUnavailable),
        _ => None,
    }
}

fn parse_google_link_refusal(raw: &str) -> Option<GoogleLinkRefusal> {
    match raw {
        "invalid_code" => Some(GoogleLinkRefusal::InvalidCode),
        "challenge_closed" => Some(GoogleLinkRefusal::ChallengeClosed),
        "already_linked" => Some(GoogleLinkRefusal::AlreadyLinked),
        "account_disabled" => Some(GoogleLinkRefusal::AccountDisabled),
        _ => None,
    }
}

fn decode_google_start(
    media: Option<RpcCodec>,
    bytes: &[u8],
) -> Result<GoogleSignInStart, CallError> {
    let malformed = || CallError::Unavailable(Failure::MalformedResponse);
    match media.ok_or_else(malformed)? {
        RpcCodec::Json => {
            let wire: WireGoogleStart = serde_json::from_slice(bytes).map_err(|_| malformed())?;
            Ok(GoogleSignInStart {
                authorize_url: wire.authorize_url,
                handle: wire.handle,
                expires_at: wire.expires_at,
            })
        }
        RpcCodec::Protobuf => {
            let pb = rpc_pb::GoogleStartResponse::decode(bytes).map_err(|_| malformed())?;
            let expires_at = rfc3339(&pb.expires_at_rfc3339).ok_or_else(malformed)?;
            Ok(GoogleSignInStart {
                authorize_url: pb.authorize_url,
                handle: pb.handle,
                expires_at,
            })
        }
    }
}

fn decode_google_complete(
    media: Option<RpcCodec>,
    bytes: &[u8],
) -> Result<WireGoogleComplete, CallError> {
    let malformed = || CallError::Unavailable(Failure::MalformedResponse);
    match media.ok_or_else(malformed)? {
        RpcCodec::Json => serde_json::from_slice(bytes).map_err(|_| malformed()),
        RpcCodec::Protobuf => {
            let pb = rpc_pb::GoogleCompleteResponse::decode(bytes).map_err(|_| malformed())?;
            use rpc_pb::google_complete_response::Outcome;
            match pb.outcome.ok_or_else(malformed)? {
                Outcome::Authenticated(auth) => {
                    let subject = auth.subject.ok_or_else(malformed)?;
                    let session =
                        wire_issued_session_from_proto(auth.session.ok_or_else(malformed)?)
                            .ok_or_else(malformed)?;
                    Ok(WireGoogleComplete::Authenticated {
                        subject: WireSubject {
                            authority: subject.authority,
                            id: subject.id,
                        },
                        session,
                    })
                }
                Outcome::ConfirmRequired(c) => Ok(WireGoogleComplete::ConfirmRequired {
                    challenge: c.challenge,
                    expires_at: rfc3339(&c.expires_at_rfc3339).ok_or_else(malformed)?,
                }),
                Outcome::Rejected(rej) => {
                    let reason = match rpc_pb::GoogleSignInRejection::try_from(rej.reason) {
                        Ok(rpc_pb::GoogleSignInRejection::Closed) => "closed",
                        Ok(rpc_pb::GoogleSignInRejection::Cancelled) => "cancelled",
                        Ok(rpc_pb::GoogleSignInRejection::EmailUnverified) => "email_unverified",
                        Ok(rpc_pb::GoogleSignInRejection::AccountDisabled) => "account_disabled",
                        Ok(rpc_pb::GoogleSignInRejection::ProviderUnavailable) => {
                            "provider_unavailable"
                        }
                        Ok(rpc_pb::GoogleSignInRejection::Unspecified) | Err(_) => {
                            return Err(malformed());
                        }
                    };
                    Ok(WireGoogleComplete::Rejected {
                        reason: reason.to_owned(),
                    })
                }
            }
        }
    }
}

fn decode_google_link_complete(
    media: Option<RpcCodec>,
    bytes: &[u8],
) -> Result<WireGoogleLinkComplete, CallError> {
    let malformed = || CallError::Unavailable(Failure::MalformedResponse);
    match media.ok_or_else(malformed)? {
        RpcCodec::Json => serde_json::from_slice(bytes).map_err(|_| malformed()),
        RpcCodec::Protobuf => {
            let pb = rpc_pb::GoogleLinkCompleteResponse::decode(bytes).map_err(|_| malformed())?;
            use rpc_pb::google_link_complete_response::Outcome;
            match pb.outcome.ok_or_else(malformed)? {
                Outcome::Authenticated(auth) => {
                    let subject = auth.subject.ok_or_else(malformed)?;
                    let session =
                        wire_issued_session_from_proto(auth.session.ok_or_else(malformed)?)
                            .ok_or_else(malformed)?;
                    Ok(WireGoogleLinkComplete::Authenticated {
                        subject: WireSubject {
                            authority: subject.authority,
                            id: subject.id,
                        },
                        session,
                    })
                }
                Outcome::Rejected(rej) => {
                    let reason = match rpc_pb::GoogleLinkRejection::try_from(rej.reason) {
                        Ok(rpc_pb::GoogleLinkRejection::InvalidCode) => "invalid_code",
                        Ok(rpc_pb::GoogleLinkRejection::ChallengeClosed) => "challenge_closed",
                        Ok(rpc_pb::GoogleLinkRejection::AlreadyLinked) => "already_linked",
                        Ok(rpc_pb::GoogleLinkRejection::AccountDisabled) => "account_disabled",
                        Ok(rpc_pb::GoogleLinkRejection::Unspecified) | Err(_) => {
                            return Err(malformed());
                        }
                    };
                    Ok(WireGoogleLinkComplete::Rejected {
                        reason: reason.to_owned(),
                    })
                }
            }
        }
    }
}

fn decode_google_cancel(media: Option<RpcCodec>, bytes: &[u8]) -> Result<bool, CallError> {
    let malformed = || CallError::Unavailable(Failure::MalformedResponse);
    match media.ok_or_else(malformed)? {
        RpcCodec::Json => serde_json::from_slice::<WireGoogleCancel>(bytes)
            .map(|w| w.cancelled)
            .map_err(|_| malformed()),
        RpcCodec::Protobuf => rpc_pb::GoogleCancelResponse::decode(bytes)
            .map(|pb| pb.cancelled)
            .map_err(|_| malformed()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../vink-identity/contracts/rpc/v1/fixtures")
                .join(name),
        )
        .unwrap()
    }

    #[test]
    fn missing_or_unknown_google_capability_fails_closed() {
        let old_json = br#"{"contract":"vink.identity.v1","authority":"available","operations":{"verify_credential":"available"}}"#;
        let caps = decode_identity_capabilities(Some(RpcCodec::Json), old_json).unwrap();
        assert_eq!(caps.authority, Authority::Available);
        assert_eq!(caps.google, Authority::NotConfigured);

        let unknown_json = br#"{"contract":"vink.identity.v1","authority":"available","operations":{"google":"beta"}}"#;
        assert_eq!(
            decode_identity_capabilities(Some(RpcCodec::Json), unknown_json)
                .unwrap()
                .google,
            Authority::NotConfigured
        );

        let old_pb = rpc_pb::CapabilitiesResponse {
            contract: "vink.identity.v1".into(),
            authority: rpc_pb::Availability::Available as i32,
            operations: Some(rpc_pb::Operations {
                verify_credential: rpc_pb::Availability::Available as i32,
                sign_in: rpc_pb::Availability::Available as i32,
                revoke_session: rpc_pb::Availability::Available as i32,
                email_change: rpc_pb::Availability::Available as i32,
                register_password: rpc_pb::Availability::Available as i32,
                sign_in_password: rpc_pb::Availability::Available as i32,
                google: rpc_pb::Availability::Unspecified as i32,
            }),
        }
        .encode_to_vec();
        assert_eq!(
            decode_identity_capabilities(Some(RpcCodec::Protobuf), &old_pb)
                .unwrap()
                .google,
            Authority::NotConfigured
        );

        let enabled_pb = rpc_pb::CapabilitiesResponse {
            contract: "vink.identity.v1".into(),
            authority: rpc_pb::Availability::Available as i32,
            operations: Some(rpc_pb::Operations {
                verify_credential: rpc_pb::Availability::Available as i32,
                sign_in: rpc_pb::Availability::Available as i32,
                revoke_session: rpc_pb::Availability::Available as i32,
                email_change: rpc_pb::Availability::Available as i32,
                register_password: rpc_pb::Availability::Available as i32,
                sign_in_password: rpc_pb::Availability::Available as i32,
                google: rpc_pb::Availability::Available as i32,
            }),
        }
        .encode_to_vec();
        assert_eq!(
            decode_identity_capabilities(Some(RpcCodec::Protobuf), &enabled_pb)
                .unwrap()
                .google,
            Authority::Available
        );
    }

    #[test]
    fn google_fixtures_decode_both_codecs_and_preserve_expires_at() {
        for (codec, ext) in [(RpcCodec::Json, "json"), (RpcCodec::Protobuf, "pb")] {
            let start =
                decode_google_start(Some(codec), &fixture(&format!("google.start.response.{ext}")))
                    .unwrap();
            assert!(start.handle.starts_with("vink_g1."));
            assert!(!format!("{start:?}").contains(&start.handle));
            assert!(!format!("{start:?}").contains("fixture_state_value"));

            let confirm = decode_google_complete(
                Some(codec),
                &fixture(&format!("google.complete.confirm_required.{ext}")),
            )
            .unwrap();
            match confirm {
                WireGoogleComplete::ConfirmRequired { expires_at, .. } => {
                    assert_eq!(expires_at, rfc3339("2026-12-23T05:07:30Z").unwrap());
                }
                other => panic!("{other:?}"),
            }

            assert!(matches!(
                decode_google_complete(
                    Some(codec),
                    &fixture(&format!("google.complete.rejected.cancelled.{ext}")),
                )
                .unwrap(),
                WireGoogleComplete::Rejected { ref reason } if reason == "cancelled"
            ));

            assert!(matches!(
                decode_google_link_complete(
                    Some(codec),
                    &fixture(&format!("google.link.complete.rejected.already_linked.{ext}")),
                )
                .unwrap(),
                WireGoogleLinkComplete::Rejected { ref reason } if reason == "already_linked"
            ));

            assert!(
                decode_google_cancel(
                    Some(codec),
                    &fixture(&format!("google.cancel.response.{ext}")),
                )
                .unwrap()
            );
        }
    }

    #[tokio::test]
    async fn google_client_uses_write_timeout_and_rejects_staff_purpose() {
        use axum::{extract::Request, http::header, response::IntoResponse, routing};
        use std::os::unix::fs::MetadataExt as _;

        let dir = std::env::temp_dir().join(format!("vink-id-gcli-{}", Uuid::now_v7().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("id.sock");
        let listener = tokio::net::UnixListener::bind(&sock).unwrap();
        let owner = std::fs::metadata(&sock).unwrap().uid();

        let revokes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let revokes_c = revokes.clone();
        let app = axum::Router::new()
            .route(
                "/identity/v1/google/complete",
                routing::post(|_req: Request| async move {
                    // Return a Staff-purpose session on a Google RPC: App must revoke and fail closed.
                    let mut pb = rpc_pb::GoogleCompleteResponse::decode(
                        fixture("google.complete.authenticated.pb").as_slice(),
                    )
                    .unwrap();
                    if let Some(rpc_pb::google_complete_response::Outcome::Authenticated(ref mut a)) =
                        pb.outcome
                        && let Some(ref mut s) = a.session
                    {
                        s.purpose = rpc_pb::SessionPurpose::Staff as i32;
                    }
                    (
                        [(header::CONTENT_TYPE, "application/protobuf")],
                        pb.encode_to_vec(),
                    )
                        .into_response()
                }),
            )
            .route(
                "/identity/v1/sessions/revoke",
                routing::post(move |_req: Request| {
                    let revokes_c = revokes_c.clone();
                    async move {
                        revokes_c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        (
                            [(header::CONTENT_TYPE, "application/protobuf")],
                            rpc_pb::RevokeSessionResponse { revoked: true }.encode_to_vec(),
                        )
                            .into_response()
                    }
                }),
            );
        let server = tokio::spawn(async move { axum::serve(listener, app).await });

        let client = IdentityClient::new(sock, owner);
        assert_eq!(client.write_timeout, WRITE_TIMEOUT);
        assert_eq!(
            client
                .complete_google_sign_in(
                    "vink_g1.handle",
                    GoogleCallbackInput::Code {
                        state: "st",
                        code: "cd"
                    }
                )
                .await,
            Err(GoogleCompleteError::Call(CallError::Unavailable(
                Failure::PurposeUnconfirmed
            )))
        );
        assert_eq!(revokes.load(std::sync::atomic::Ordering::SeqCst), 1);

        server.abort();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
