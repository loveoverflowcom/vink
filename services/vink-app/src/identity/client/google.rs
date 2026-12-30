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
    Pending(IssuedChallenge),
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
    Pending(IssuedChallenge),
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

/// No `Debug`: `challenge` is a client-held secret handle.
#[derive(Deserialize)]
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
        if let Some(pending) = super::factors::pending(media, &bytes, SessionPurpose::Product)
            .map_err(GoogleCompleteError::Call)?
        {
            return Ok(GoogleCompleteOutcome::Pending(pending));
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
                let refusal = parse_google_complete_refusal(&reason).ok_or(
                    GoogleCompleteError::Call(CallError::Unavailable(Failure::MalformedResponse)),
                )?;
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
        if let Some(pending) = super::factors::pending(media, &bytes, SessionPurpose::Product)? {
            return Ok(GoogleLinkOutcome::Pending(pending));
        }
        match decode_google_link_complete(media, &bytes)? {
            WireGoogleLinkComplete::Authenticated { subject, session } => {
                Ok(GoogleLinkOutcome::Authenticated(
                    self.accept_issued(SessionPurpose::Product, subject, session)
                        .await?,
                ))
            }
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

/// Protobuf reads an absent string as empty; a missing secret or URL is a malformed answer.
fn present(raw: String) -> Option<String> {
    (!raw.is_empty()).then_some(raw)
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
                authorize_url: present(pb.authorize_url).ok_or_else(malformed)?,
                handle: present(pb.handle).ok_or_else(malformed)?,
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
                    challenge: present(c.challenge).ok_or_else(malformed)?,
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
            let start = decode_google_start(
                Some(codec),
                &fixture(&format!("google.start.response.{ext}")),
            )
            .unwrap();
            assert!(start.handle.starts_with("vink_g1."));
            assert!(!format!("{start:?}").contains(&start.handle));
            assert!(!format!("{start:?}").contains("fixture_state_value"));

            let WireGoogleComplete::ConfirmRequired { expires_at, .. } = decode_google_complete(
                Some(codec),
                &fixture(&format!("google.complete.confirm_required.{ext}")),
            )
            .unwrap() else {
                panic!("expected a confirmation");
            };
            assert_eq!(expires_at, rfc3339("2026-12-23T05:07:30Z").unwrap());

            for (name, expected) in [
                ("closed", GoogleCompleteRefusal::Closed),
                ("cancelled", GoogleCompleteRefusal::Cancelled),
                ("email_unverified", GoogleCompleteRefusal::EmailUnverified),
                ("account_disabled", GoogleCompleteRefusal::AccountDisabled),
                (
                    "provider_unavailable",
                    GoogleCompleteRefusal::ProviderUnavailable,
                ),
            ] {
                let bytes = fixture(&format!("google.complete.rejected.{name}.{ext}"));
                let Ok(WireGoogleComplete::Rejected { reason }) =
                    decode_google_complete(Some(codec), &bytes)
                else {
                    panic!("{name}.{ext}");
                };
                assert_eq!(parse_google_complete_refusal(&reason), Some(expected));
            }
            for (name, expected) in [
                ("invalid_code", GoogleLinkRefusal::InvalidCode),
                ("challenge_closed", GoogleLinkRefusal::ChallengeClosed),
                ("already_linked", GoogleLinkRefusal::AlreadyLinked),
                ("account_disabled", GoogleLinkRefusal::AccountDisabled),
            ] {
                let bytes = fixture(&format!("google.link.complete.rejected.{name}.{ext}"));
                let Ok(WireGoogleLinkComplete::Rejected { reason }) =
                    decode_google_link_complete(Some(codec), &bytes)
                else {
                    panic!("{name}.{ext}");
                };
                assert_eq!(parse_google_link_refusal(&reason), Some(expected));
            }

            assert!(
                decode_google_cancel(
                    Some(codec),
                    &fixture(&format!("google.cancel.response.{ext}")),
                )
                .unwrap()
            );
        }
    }

    #[test]
    fn incomplete_or_unknown_answers_are_malformed() {
        let malformed = CallError::Unavailable(Failure::MalformedResponse);
        let full =
            rpc_pb::GoogleStartResponse::decode(fixture("google.start.response.pb").as_slice())
                .unwrap();
        type Strip = fn(&mut rpc_pb::GoogleStartResponse);
        let strips: [Strip; 3] = [
            |pb| pb.authorize_url.clear(),
            |pb| pb.handle.clear(),
            |pb| pb.expires_at_rfc3339.clear(),
        ];
        for strip in strips {
            let mut pb = full.clone();
            strip(&mut pb);
            assert_eq!(
                decode_google_start(Some(RpcCodec::Protobuf), &pb.encode_to_vec()),
                Err(malformed)
            );
        }
        use rpc_pb::google_complete_response::Outcome;
        for outcome in [
            None,
            Some(Outcome::ConfirmRequired(
                rpc_pb::GoogleCompleteConfirmRequired {
                    challenge: String::new(),
                    expires_at_rfc3339: "2026-12-23T05:07:30Z".into(),
                },
            )),
            Some(Outcome::Rejected(rpc_pb::GoogleCompleteRejected {
                reason: 0,
            })),
            Some(Outcome::Rejected(rpc_pb::GoogleCompleteRejected {
                reason: 99,
            })),
        ] {
            let bytes = rpc_pb::GoogleCompleteResponse { outcome }.encode_to_vec();
            assert_eq!(
                decode_google_complete(Some(RpcCodec::Protobuf), &bytes).err(),
                Some(malformed)
            );
        }
        for raw in ["", "blocked"] {
            assert_eq!(parse_google_complete_refusal(raw), None);
            assert_eq!(parse_google_link_refusal(raw), None);
        }
        assert_eq!(
            decode_google_complete(Some(RpcCodec::Json), br#"{"outcome":"later"}"#).err(),
            Some(malformed)
        );
    }

    struct FakeIdentity {
        client: IdentityClient,
        revokes: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        dir: PathBuf,
        server: tokio::task::JoinHandle<()>,
    }

    impl Drop for FakeIdentity {
        fn drop(&mut self) {
            self.server.abort();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// Serves the provider's fixtures on a real Unix socket after `delay`; `purpose` replaces the
    /// one in issued sessions.
    fn fake_identity(codec: RpcCodec, purpose: &'static str, delay: Duration) -> FakeIdentity {
        use axum::{response::IntoResponse, routing::post};
        use std::os::unix::fs::MetadataExt as _;

        let ext = match codec {
            RpcCodec::Json => "json",
            RpcCodec::Protobuf => "pb",
        };
        let body = move |name: &str| {
            let bytes = fixture(&format!("{name}.{ext}"));
            if codec == RpcCodec::Json {
                let text = String::from_utf8(bytes).unwrap();
                return text
                    .replace("\"product\"", &format!("\"{purpose}\""))
                    .into_bytes();
            }
            let staff = purpose == "staff";
            let with_purpose = |session: &mut Option<rpc_pb::IssuedSession>| {
                if staff {
                    session.as_mut().unwrap().purpose = rpc_pb::SessionPurpose::Staff as i32;
                }
            };
            if name == "google.complete.authenticated" {
                use rpc_pb::google_complete_response::Outcome;
                let mut pb = rpc_pb::GoogleCompleteResponse::decode(bytes.as_slice()).unwrap();
                if let Some(Outcome::Authenticated(auth)) = pb.outcome.as_mut() {
                    with_purpose(&mut auth.session);
                }
                return pb.encode_to_vec();
            }
            if name == "google.link.complete.authenticated" {
                use rpc_pb::google_link_complete_response::Outcome;
                let mut pb = rpc_pb::GoogleLinkCompleteResponse::decode(bytes.as_slice()).unwrap();
                if let Some(Outcome::Authenticated(auth)) = pb.outcome.as_mut() {
                    with_purpose(&mut auth.session);
                }
                return pb.encode_to_vec();
            }
            bytes
        };
        let media = match codec {
            RpcCodec::Json => "application/json",
            RpcCodec::Protobuf => "application/protobuf",
        };
        let revokes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut app = axum::Router::new();
        for (path, name) in [
            ("/identity/v1/google/start", "google.start.response"),
            (
                "/identity/v1/google/complete",
                "google.complete.authenticated",
            ),
            (
                "/identity/v1/google/link/complete",
                "google.link.complete.authenticated",
            ),
            ("/identity/v1/google/cancel", "google.cancel.response"),
            ("/identity/v1/sessions/revoke", "session.revoked"),
        ] {
            let bytes = body(name);
            let revokes = revokes.clone();
            app = app.route(
                path,
                post(async move || {
                    if name == "session.revoked" {
                        revokes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    }
                    tokio::time::sleep(delay).await;
                    ([(header::CONTENT_TYPE, media)], bytes).into_response()
                }),
            );
        }
        let dir = std::env::temp_dir().join(format!("vink-id-gcli-{}", Uuid::now_v7().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("id.sock");
        let listener = tokio::net::UnixListener::bind(&sock).unwrap();
        let owner = std::fs::metadata(&sock).unwrap().uid();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let mut client = IdentityClient::new(sock, owner);
        client.codec = codec;
        FakeIdentity {
            client,
            revokes,
            dir,
            server,
        }
    }

    const CODE: GoogleCallbackInput<'static> = GoogleCallbackInput::Code {
        state: "st",
        code: "cd",
    };

    #[tokio::test]
    async fn every_google_call_waits_for_the_write_timeout_in_both_codecs() {
        for codec in [RpcCodec::Json, RpcCodec::Protobuf] {
            let mut identity = fake_identity(codec, "product", Duration::from_millis(80));
            assert_eq!(identity.client.write_timeout, WRITE_TIMEOUT);
            // Shorter than every answer: a call on the read timeout would fail.
            identity.client.timeout = Duration::from_millis(10);
            let client = &identity.client;
            let started = client.start_google_sign_in().await.unwrap();
            assert_eq!(started.expires_at, rfc3339("2026-12-23T05:10:00Z").unwrap());
            let GoogleCompleteOutcome::Authenticated(session) = client
                .complete_google_sign_in("handle", CODE)
                .await
                .unwrap()
            else {
                panic!("complete");
            };
            assert_eq!(session.authority, "vink-identity");
            assert_eq!(session.expires_at, rfc3339("2027-01-22T05:01:00Z").unwrap());
            assert!(matches!(
                client
                    .complete_google_link("handle", "challenge", "123456")
                    .await,
                Ok(GoogleLinkOutcome::Authenticated(_))
            ));
            assert_eq!(client.cancel_google_sign_in("handle").await, Ok(true));
            assert_eq!(
                identity.revokes.load(std::sync::atomic::Ordering::SeqCst),
                0
            );
        }
    }

    #[tokio::test]
    async fn a_staff_session_on_a_google_answer_is_revoked_and_refused() {
        let refused = CallError::Unavailable(Failure::PurposeUnconfirmed);
        for codec in [RpcCodec::Json, RpcCodec::Protobuf] {
            let identity = fake_identity(codec, "staff", Duration::ZERO);
            assert_eq!(
                identity
                    .client
                    .complete_google_sign_in("handle", CODE)
                    .await,
                Err(GoogleCompleteError::Call(refused))
            );
            assert_eq!(
                identity
                    .client
                    .complete_google_link("handle", "challenge", "123456")
                    .await,
                Err(refused)
            );
            assert_eq!(
                identity.revokes.load(std::sync::atomic::Ordering::SeqCst),
                2
            );
        }
    }
}
