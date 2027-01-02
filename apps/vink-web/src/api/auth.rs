//! Product auth bindings at the browser boundary. The headless auth package owns request
//! lifetime and session fencing, while this adapter owns HTTP representation and operation types.

use prost::Message;

use super::wire::{WireCodec, WireDecode};
use crate::contract::{decode_success, proto::common_pb};
use crate::session::AuthError;

fn decode_auth<T: WireDecode>(
    codec: WireCodec,
    status: u16,
    expected: &[u16],
    content_type: Option<&str>,
    retry_after: Option<&str>,
    body: &[u8],
) -> Result<T, AuthError> {
    let format = match content_type {
        Some(value) => WireCodec::from_content_type(value),
        None => Some(WireCodec::Json),
    };
    if (200..300).contains(&status) {
        if !expected.contains(&status) {
            return Err(AuthError::Unexpected { status });
        }
        let answer: Option<T> = match format {
            Some(WireCodec::Json) => std::str::from_utf8(body).ok().and_then(decode_success),
            Some(WireCodec::Protobuf) if codec == WireCodec::Protobuf => T::Proto::decode(body)
                .ok()
                .and_then(|pb| pb.try_into().ok()),
            _ => None,
        };
        return answer
            .filter(|reply| reply.matches_status(status))
            .ok_or(AuthError::Unexpected { status });
    }

    let (code, field) = match format {
        Some(WireCodec::Protobuf) => common_pb::ErrorEnvelope::decode(body)
            .ok()
            .and_then(|envelope| envelope.error)
            .map(|error| (Some(error.code), error.field))
            .unwrap_or_default(),
        Some(WireCodec::Json) => {
            let envelope = serde_json::from_slice::<serde_json::Value>(body).unwrap_or_default();
            let error = &envelope["error"];
            (
                error["code"].as_str().map(str::to_owned),
                error["field"].as_str().map(str::to_owned),
            )
        }
        None => (None, None),
    };
    Err(AuthError::from_response(
        status,
        code.as_deref(),
        field.as_deref(),
        retry_after,
    ))
}

#[cfg(feature = "browser")]
mod browser {
    use gloo_net::http::Response;
    use vink_web_auth::{Observation, browser as transport};

    use super::{AuthError, WireCodec, WireDecode, decode_auth};
    use crate::contract::wire::{WireEncode, encode_body};
    use crate::contract::{
        ChallengeSent, CompleteSignInRequest, CurrentAccount, DeletionChallenge, DeletionProof,
        DeletionReceipt, DeletionStatus, GoogleSignInStartRequest, GoogleSignInStarted,
        PasswordCredentials, ProvisionPrincipalRequest, ProvisionedPrincipal, RecoveryChallenge,
        RecoveryProof, RecoveryReceipt, RecoveryStart, Registration, RegistrationVerified,
        SessionState, SessionStateKind, StartSignInRequest, VerifiedEmail,
        VerifyRegistrationCodeRequest, proto::operations::*,
    };
    use crate::public_transport::codec_from_document;

    // #892: keep the prior Auth default until the cross-version and performance gates pass.
    fn auth_codec() -> WireCodec {
        codec_from_document(WireCodec::Json)
    }

    async fn read<T: WireDecode>(
        response: Response,
        codec: WireCodec,
        expected: &[u16],
    ) -> Result<T, AuthError> {
        let status = response.status();
        let content_type = response.headers().get("content-type");
        let retry_after = response.headers().get("retry-after");
        let body = match response.binary().await {
            Ok(body) => body,
            Err(_) if (200..300).contains(&status) => return Err(AuthError::Network),
            Err(_) => Vec::new(),
        };
        decode_auth(
            codec,
            status,
            expected,
            content_type.as_deref(),
            retry_after.as_deref(),
            &body,
        )
    }

    async fn call<B: WireEncode, T: WireDecode>(
        operation: &OperationMeta,
        expected: &[u16],
        body: Option<&B>,
        headers: &[(&str, &str)],
    ) -> Result<T, AuthError> {
        let codec = auth_codec();
        let body = body
            .map(|body| encode_body(codec, body).map(|bytes| (codec.content_type(), bytes)))
            .transpose()
            .map_err(|_| AuthError::Unexpected { status: 0 })?;
        transport::request(
            operation.method,
            operation.path_template,
            codec.accept_header(),
            body,
            headers,
            async |response| read(response, codec, expected).await,
        )
        .await
    }

    pub(crate) async fn observe() -> (Observation<CurrentAccount>, bool) {
        let mut google_available = false;
        let observation = transport::observe(
            async |use_preflight| {
                let preflight = if use_preflight {
                    match transport::take_preflight().await {
                        Some(response) => Some(read(response, auth_codec(), &[200]).await),
                        None => None,
                    }
                } else {
                    None
                };
                let answer: Result<SessionState, AuthError> = match preflight {
                    Some(answer) if !matches!(answer, Err(AuthError::Network)) => answer,
                    _ => call::<(), SessionState>(&PRODUCT_AUTH_SESSION, &[200], None, &[]).await,
                };
                google_available = answer.as_ref().is_ok_and(|state| {
                    state.state == SessionStateKind::Anonymous && state.is_google_available()
                });
                answer
            },
            async || call::<(), CurrentAccount>(&PRODUCT_AUTH_ACCOUNT, &[200], None, &[]).await,
        )
        .await;
        let google_available = google_available && observation == Observation::Anonymous;
        (observation, google_available)
    }

    pub(crate) async fn google_start(
        next: Option<String>,
    ) -> Result<GoogleSignInStarted, AuthError> {
        call(
            &PRODUCT_AUTH_GOOGLE_START,
            &[200],
            Some(&GoogleSignInStartRequest { next }),
            &[],
        )
        .await
    }

    pub(crate) async fn google_link_complete(code: String) -> Result<SessionState, AuthError> {
        call(
            &PRODUCT_AUTH_GOOGLE_LINK_COMPLETE,
            &[200],
            Some(&CompleteSignInRequest { code }),
            &[],
        )
        .await
    }

    pub(crate) async fn google_cancel() -> Result<(), AuthError> {
        call::<(), ()>(&PRODUCT_AUTH_GOOGLE_CANCEL, &[204], None, &[]).await
    }

    pub(crate) async fn login(input: &PasswordCredentials) -> Result<SessionState, AuthError> {
        call(&PRODUCT_AUTH_LOGIN, &[200], Some(input), &[]).await
    }

    pub(crate) async fn sign_out() -> Result<(), AuthError> {
        call::<(), ()>(&PRODUCT_AUTH_LOGOUT, &[204], None, &[]).await
    }

    pub(crate) async fn request_sign_in_code(email: String) -> Result<ChallengeSent, AuthError> {
        call(
            &PRODUCT_AUTH_START,
            &[202],
            Some(&StartSignInRequest { email }),
            &[],
        )
        .await
    }

    pub(crate) async fn complete_sign_in(code: String) -> Result<SessionState, AuthError> {
        call(
            &PRODUCT_AUTH_COMPLETE,
            &[200],
            Some(&CompleteSignInRequest { code }),
            &[],
        )
        .await
    }

    pub(crate) async fn register_password(input: Registration) -> Result<SessionState, AuthError> {
        call(&PRODUCT_AUTH_PASSWORD_REGISTER, &[200], Some(&input), &[]).await
    }

    pub(crate) async fn registration_code(email: String) -> Result<ChallengeSent, AuthError> {
        call(
            &PRODUCT_AUTH_REGISTRATION_CHALLENGE,
            &[202],
            Some(&StartSignInRequest { email }),
            &[],
        )
        .await
    }

    pub(crate) async fn verify_registration_code(
        code: String,
    ) -> Result<RegistrationVerified, AuthError> {
        call(
            &PRODUCT_AUTH_REGISTRATION_VERIFY,
            &[200],
            Some(&VerifyRegistrationCodeRequest { code }),
            &[],
        )
        .await
    }

    pub(crate) async fn revoke_registration_session() -> Result<(), AuthError> {
        call::<(), ()>(&PRODUCT_AUTH_REGISTRATION_SESSION_REVOKE, &[204], None, &[]).await
    }

    pub(crate) async fn provision_principal(
        pen_name: String,
    ) -> Result<ProvisionedPrincipal, AuthError> {
        call(
            &PRODUCT_AUTH_PRINCIPAL,
            &[200, 201],
            Some(&ProvisionPrincipalRequest { pen_name }),
            &[],
        )
        .await
    }

    pub(crate) async fn verified_email() -> Result<VerifiedEmail, AuthError> {
        call::<(), VerifiedEmail>(&PRODUCT_AUTH_EMAIL, &[200], None, &[]).await
    }

    pub(crate) async fn start_recovery(
        email: String,
        previous_request_id: Option<String>,
    ) -> Result<RecoveryChallenge, AuthError> {
        call(
            &PRODUCT_AUTH_RESET_CHALLENGES,
            &[202],
            Some(&RecoveryStart {
                email,
                previous_request_id,
            }),
            &[],
        )
        .await
    }

    pub(crate) async fn complete_recovery(proof: RecoveryProof) -> Result<(), AuthError> {
        call(&PRODUCT_AUTH_RESET_COMPLETE, &[204], Some(&proof), &[]).await
    }

    pub(crate) async fn recovery_status(
        request: &str,
        operation: &str,
    ) -> Result<RecoveryReceipt, AuthError> {
        call::<(), RecoveryReceipt>(
            &PRODUCT_AUTH_RESET_STATUS,
            &[200],
            None,
            &[
                ("x-vink-request-id", request),
                ("x-vink-operation-id", operation),
            ],
        )
        .await
    }

    pub(crate) async fn start_deletion(email: String) -> Result<DeletionChallenge, AuthError> {
        call(
            &PRODUCT_AUTH_DELETION_CHALLENGES,
            &[202],
            Some(&StartSignInRequest { email }),
            &[],
        )
        .await
    }

    pub(crate) async fn confirm_deletion(
        proof: DeletionProof,
    ) -> Result<DeletionReceipt, AuthError> {
        call(
            &PRODUCT_AUTH_DELETION_CONFIRM,
            &[200, 202],
            Some(&proof),
            &[],
        )
        .await
    }

    pub(crate) async fn deletion_status(
        operation_id: String,
    ) -> Result<DeletionReceipt, AuthError> {
        call(
            &PRODUCT_AUTH_DELETION_STATUS,
            &[200, 202],
            Some(&DeletionStatus { operation_id }),
            &[],
        )
        .await
    }
}

#[cfg(feature = "browser")]
pub(crate) use browser::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{SessionState, SessionStateKind};

    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../services/vink-app/contracts/http/v1/fixtures"
    );

    #[test]
    fn auth_replies_decode_the_negotiated_codec_and_keep_refusals_typed() {
        let read = |name| std::fs::read(format!("{FIXTURES}/{name}")).unwrap();
        for (media, file) in [
            ("application/protobuf", "auth.session.active.pb"),
            ("application/json", "auth.session.active.json"),
        ] {
            let answer: SessionState = decode_auth(
                WireCodec::Protobuf,
                200,
                &[200],
                Some(media),
                None,
                &read(file),
            )
            .unwrap();
            assert_eq!(answer.state, SessionStateKind::Active);
        }
        for (media, file) in [
            ("application/protobuf", "error.invalid_credentials.pb"),
            ("application/json", "error.invalid_credentials.json"),
        ] {
            assert_eq!(
                decode_auth::<SessionState>(
                    WireCodec::Protobuf,
                    401,
                    &[200],
                    Some(media),
                    None,
                    &read(file)
                ),
                Err(AuthError::InvalidCredentials),
            );
        }
        assert_eq!(
            decode_auth::<SessionState>(WireCodec::Protobuf, 429, &[200], None, Some("17"), b""),
            Err(AuthError::RateLimited {
                retry_after_seconds: Some(17)
            }),
        );
        assert!(
            decode_auth::<SessionState>(
                WireCodec::Protobuf,
                200,
                &[200],
                Some("application/protobuf"),
                None,
                b""
            )
            .unwrap_err()
            .uncertain()
        );
        assert!(
            decode_auth::<SessionState>(
                WireCodec::Json,
                200,
                &[200],
                Some("application/protobuf"),
                None,
                &read("auth.session.active.pb")
            )
            .unwrap_err()
            .uncertain()
        );
        assert_eq!(
            decode_auth::<()>(WireCodec::Protobuf, 204, &[204], None, None, b""),
            Ok(())
        );
    }

    #[test]
    fn deletion_receipt_auth_decoder_matches_json_and_protobuf_and_fails_closed() {
        use crate::contract::proto::auth_pb;
        use crate::contract::{DeletionReceipt, DeletionStage};

        let read = |name| std::fs::read(format!("{FIXTURES}/{name}")).unwrap();
        let accepted_pb = read("auth.deletion.receipt.accepted.pb");
        let deleted_pb = read("auth.deletion.receipt.deleted.pb");

        for (codec, status, media, body, expected) in [
            (
                WireCodec::Json,
                202,
                Some("application/json"),
                br#"{"state":"accepted"}"#.as_slice(),
                DeletionStage::Accepted,
            ),
            (
                WireCodec::Json,
                200,
                Some("application/json"),
                br#"{"state":"deleted"}"#.as_slice(),
                DeletionStage::Deleted,
            ),
            (
                WireCodec::Protobuf,
                202,
                Some("application/protobuf"),
                accepted_pb.as_slice(),
                DeletionStage::Accepted,
            ),
            (
                WireCodec::Protobuf,
                200,
                Some("application/protobuf"),
                deleted_pb.as_slice(),
                DeletionStage::Deleted,
            ),
            // Negotiated Protobuf still accepts a JSON response from an older server.
            (
                WireCodec::Protobuf,
                202,
                Some("application/json"),
                br#"{"state":"accepted"}"#.as_slice(),
                DeletionStage::Accepted,
            ),
        ] {
            let decoded: DeletionReceipt =
                decode_auth(codec, status, &[200, 202], media, None, body).unwrap();
            assert_eq!(decoded, DeletionReceipt { state: expected });
        }

        // Unspecified (0 / empty), unknown enum numbers, corrupt bytes, unrequested protobuf,
        // unknown JSON values and unexpected 2xx statuses all become uncertain failures.
        let unknown_pb = auth_pb::AccountDeletionReceipt { state: 99 }.encode_to_vec();
        for (codec, status, media, body) in [
            // A contradictory success must leave the operation available for lookup.
            (
                WireCodec::Json,
                202,
                Some("application/json"),
                br#"{"state":"deleted"}"#.as_slice(),
            ),
            (
                WireCodec::Json,
                200,
                Some("application/json"),
                br#"{"state":"accepted"}"#.as_slice(),
            ),
            (
                WireCodec::Protobuf,
                202,
                Some("application/protobuf"),
                deleted_pb.as_slice(),
            ),
            (
                WireCodec::Protobuf,
                200,
                Some("application/protobuf"),
                accepted_pb.as_slice(),
            ),
            (
                WireCodec::Protobuf,
                202,
                Some("application/protobuf"),
                b"".as_slice(),
            ),
            (
                WireCodec::Protobuf,
                200,
                Some("application/protobuf"),
                unknown_pb.as_slice(),
            ),
            (
                WireCodec::Protobuf,
                200,
                Some("application/protobuf"),
                &[0xff, 0xff, 0x00][..],
            ),
            (
                WireCodec::Json,
                202,
                Some("application/protobuf"),
                accepted_pb.as_slice(),
            ),
            (
                WireCodec::Json,
                202,
                Some("application/json"),
                br#"{"state":"unspecified"}"#.as_slice(),
            ),
            (
                WireCodec::Json,
                200,
                Some("application/json"),
                br#"{"state":"completed"}"#.as_slice(),
            ),
            (
                WireCodec::Json,
                200,
                Some("application/json"),
                b"".as_slice(),
            ),
            (
                WireCodec::Json,
                204,
                Some("application/json"),
                br#"{"state":"deleted"}"#.as_slice(),
            ),
        ] {
            let err = decode_auth::<DeletionReceipt>(codec, status, &[200, 202], media, None, body)
                .unwrap_err();
            assert_eq!(err, AuthError::Unexpected { status });
            assert!(err.uncertain(), "status={status}");
        }

        // Definitive refusals stay typed (not uncertain) across both codecs.
        for (media, file) in [
            ("application/protobuf", "error.challenge_closed.pb"),
            ("application/json", "error.challenge_closed.json"),
        ] {
            let err = decode_auth::<DeletionReceipt>(
                WireCodec::Protobuf,
                409,
                &[200, 202],
                Some(media),
                None,
                &read(file),
            )
            .unwrap_err();
            assert_eq!(err, AuthError::ChallengeClosed);
            assert!(!err.uncertain());
        }
    }
}
