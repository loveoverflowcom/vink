//! Dual JSON/Protobuf content negotiation and bounded body codecs for the private Identity
//! socket. Parse errors are never logged or echoed back because bodies carry credentials and codes.

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use prost::Message;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::contract::{ContractError, MAX_BODY_BYTES};
use crate::proto::rpc_pb;
use vink_http_negotiation::MissingContentType;
pub use vink_http_negotiation::{MEDIA_TYPE_JSON, MEDIA_TYPE_PROTOBUF, WireFormat};

/// Negotiates response representation from `Accept` per RFC 9110 §12.5.1.
/// Missing or empty `Accept` defaults to `Json` for pre-PR-02 caller compatibility.
pub fn negotiate_accept(headers: &HeaderMap) -> Result<WireFormat, ContractError> {
    vink_http_negotiation::negotiate_accept(
        headers
            .get_all(header::ACCEPT)
            .iter()
            .map(|v| v.to_str().ok()),
        WireFormat::Json,
    )
    .map_err(|_| ContractError::NotAcceptable)
}

/// Best-effort `Accept` negotiation for middleware errors (401/503), falling back to JSON on 406.
pub fn negotiate_accept_lenient(headers: &HeaderMap) -> WireFormat {
    negotiate_accept(headers).unwrap_or(WireFormat::Json)
}

/// Parses request `Content-Type`. Missing header defaults to `Json` for compatibility with
/// existing private socket callers; unknown or duplicate headers fail with `415`.
pub fn parse_content_type(headers: &HeaderMap) -> Result<WireFormat, ContractError> {
    vink_http_negotiation::parse_content_type(
        headers
            .get_all(header::CONTENT_TYPE)
            .iter()
            .map(|v| v.to_str().ok()),
        MissingContentType::DefaultJson,
    )
    .map_err(|_| ContractError::UnsupportedMediaType)
}

pub async fn read_body<J, P, Out>(
    headers: &HeaderMap,
    body: Body,
    map_proto: impl FnOnce(P) -> Result<Out, ContractError>,
) -> Result<Out, ContractError>
where
    J: DeserializeOwned + Into<Out>,
    P: Message + Default,
{
    read_body_with_limit::<J, P, Out>(headers, body, MAX_BODY_BYTES, map_proto).await
}

pub async fn read_body_with_limit<J, P, Out>(
    headers: &HeaderMap,
    body: Body,
    limit: usize,
    map_proto: impl FnOnce(P) -> Result<Out, ContractError>,
) -> Result<Out, ContractError>
where
    J: DeserializeOwned + Into<Out>,
    P: Message + Default,
{
    let codec = parse_content_type(headers)?;
    let bytes = match axum::body::to_bytes(body, limit).await {
        Ok(bytes) => bytes,
        Err(error) => {
            let too_large = std::error::Error::source(&error)
                .is_some_and(|source| source.is::<http_body_util::LengthLimitError>());
            return Err(if too_large {
                ContractError::PayloadTooLarge
            } else {
                ContractError::MalformedRequest
            });
        }
    };
    match codec {
        WireFormat::Json => serde_json::from_slice::<J>(&bytes)
            .map(Into::into)
            .map_err(|_| ContractError::MalformedRequest),
        WireFormat::Protobuf => {
            let parsed = P::decode(bytes).map_err(|_| ContractError::MalformedRequest)?;
            map_proto(parsed)
        }
    }
}

pub fn encode_success<'a, J: Serialize, P: Message>(
    status: StatusCode,
    format: WireFormat,
    json_value: &'a J,
    to_proto: impl FnOnce(&'a J) -> P,
) -> Response {
    let bytes = match format {
        WireFormat::Json => match serde_json::to_vec(json_value) {
            Ok(bytes) => bytes,
            Err(_) => return encode_error(WireFormat::Json, ContractError::DependencyUnavailable),
        },
        WireFormat::Protobuf => to_proto(json_value).encode_to_vec(),
    };
    let mut response = (status, Body::from(bytes)).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(format.media_type()),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

pub fn error_status(error: ContractError) -> StatusCode {
    match error {
        ContractError::CallerUnauthenticated => StatusCode::UNAUTHORIZED,
        ContractError::MalformedRequest => StatusCode::BAD_REQUEST,
        ContractError::PayloadTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
        ContractError::UnsupportedVersion | ContractError::NotFound => StatusCode::NOT_FOUND,
        ContractError::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
        ContractError::NotAcceptable => StatusCode::NOT_ACCEPTABLE,
        ContractError::UnsupportedMediaType => StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ContractError::AuthorityNotConfigured => StatusCode::NOT_IMPLEMENTED,
        ContractError::DependencyUnavailable | ContractError::DeadlineExceeded => {
            StatusCode::SERVICE_UNAVAILABLE
        }
        ContractError::InvalidEmail
        | ContractError::InvalidUsername
        | ContractError::InvalidIdentifier
        | ContractError::InvalidPassword
        | ContractError::InvalidCredentials
        | ContractError::InvalidCode => StatusCode::UNPROCESSABLE_ENTITY,
        ContractError::RateLimited => StatusCode::TOO_MANY_REQUESTS,
        ContractError::CredentialRejected | ContractError::AccountDisabled => StatusCode::FORBIDDEN,
        ContractError::AddressUnavailable
        | ContractError::UsernameTaken
        | ContractError::ChallengeClosed => StatusCode::CONFLICT,
    }
}

pub fn encode_error(format: WireFormat, error: ContractError) -> Response {
    let actual_format = if error == ContractError::NotAcceptable {
        WireFormat::Json
    } else {
        format
    };
    let status = error_status(error);
    let envelope = error.envelope();
    let bytes = match actual_format {
        WireFormat::Json => serde_json::to_vec(&envelope).unwrap_or_default(),
        WireFormat::Protobuf => rpc_pb::ErrorEnvelope::from(&envelope).encode_to_vec(),
    };
    let mut response = (status, Body::from(bytes)).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(actual_format.media_type()),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

pub async fn respond<F>(headers: &HeaderMap, handler: F) -> Response
where
    F: AsyncFnOnce(WireFormat) -> Result<Response, ContractError>,
{
    let format = match negotiate_accept(headers) {
        Ok(format) => format,
        Err(err) => return encode_error(WireFormat::Json, err),
    };
    match handler(format).await {
        Ok(response) => response,
        Err(err) => encode_error(format, err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(
                header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        map
    }

    #[test]
    fn explicit_accept_exclusions_override_wildcards() {
        let mut headers = HeaderMap::new();
        headers.append(header::ACCEPT, HeaderValue::from_static("*/*"));
        headers.append(
            header::ACCEPT,
            HeaderValue::from_static("application/json;q=0"),
        );
        assert_eq!(negotiate_accept(&headers).unwrap(), WireFormat::Protobuf);

        headers.insert(
            header::ACCEPT,
            HeaderValue::from_static("*/*, application/*;q=0"),
        );
        assert!(matches!(
            negotiate_accept(&headers),
            Err(ContractError::NotAcceptable)
        ));
    }

    #[test]
    fn accept_and_content_type_preserve_private_identity_contract() {
        assert_eq!(negotiate_accept(&HeaderMap::new()), Ok(WireFormat::Json));
        assert_eq!(
            negotiate_accept(&headers(&[(
                "accept",
                "application/protobuf, application/json;q=0.5"
            )])),
            Ok(WireFormat::Protobuf)
        );
        assert_eq!(
            negotiate_accept(&headers(&[("accept", "*/*")])),
            Ok(WireFormat::Json)
        );
        assert_eq!(
            negotiate_accept_lenient(&headers(&[("accept", "text/html")])),
            WireFormat::Json
        );
        let mut non_utf8 = HeaderMap::new();
        non_utf8.insert(header::ACCEPT, HeaderValue::from_bytes(b"\xff").unwrap());
        assert_eq!(
            negotiate_accept(&non_utf8),
            Err(ContractError::NotAcceptable)
        );

        // Private socket compatibility: absent Content-Type defaults to JSON.
        assert_eq!(parse_content_type(&HeaderMap::new()), Ok(WireFormat::Json));
        assert_eq!(
            parse_content_type(&headers(&[("content-type", "application/protobuf")])),
            Ok(WireFormat::Protobuf)
        );
        assert_eq!(
            parse_content_type(&headers(&[(
                "content-type",
                "application/json; charset=\"UTF-8\""
            )])),
            Ok(WireFormat::Json)
        );
        for bad in [
            vec![("content-type", "text/plain")],
            vec![("content-type", "application/protobuf; charset=utf-8")],
            vec![("content-type", "application/json; charset=latin1")],
            vec![
                ("content-type", "application/json"),
                ("content-type", "application/json"),
            ],
            vec![
                ("content-type", "application/json"),
                ("content-type", "application/protobuf"),
            ],
        ] {
            assert_eq!(
                parse_content_type(&headers(&bad)),
                Err(ContractError::UnsupportedMediaType),
                "{bad:?}"
            );
        }
        let mut bad_ct = HeaderMap::new();
        bad_ct.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_bytes(b"application/\xff").unwrap(),
        );
        assert_eq!(
            parse_content_type(&bad_ct),
            Err(ContractError::UnsupportedMediaType)
        );
    }

    #[tokio::test]
    async fn read_body_enforces_limits_defaults_missing_content_type_and_never_echoes_secrets() {
        #[derive(serde::Deserialize, Debug, PartialEq, Eq)]
        struct Input {
            credential: String,
        }

        // Absent Content-Type decodes JSON for legacy callers.
        let parsed: Input = read_body_with_limit::<Input, rpc_pb::RevokeSessionRequest, Input>(
            &HeaderMap::new(),
            Body::from(r#"{"credential":"ok"}"#),
            64,
            |_| unreachable!(),
        )
        .await
        .unwrap();
        assert_eq!(parsed.credential, "ok");

        // Body over limit returns 413 PayloadTooLarge.
        let err = read_body_with_limit::<Input, rpc_pb::RevokeSessionRequest, Input>(
            &headers(&[("content-type", "application/json")]),
            Body::from(vec![b'x'; 65]),
            64,
            |_| unreachable!(),
        )
        .await
        .unwrap_err();
        assert_eq!(err, ContractError::PayloadTooLarge);

        // Secret canary in invalid JSON or invalid Protobuf must never leak into error envelopes.
        let canary = "SECRET_PASSWORD_CANARY_987654";
        let bad_json = format!(r#"{{"credential":"{canary}""#);
        let err = read_body_with_limit::<Input, rpc_pb::RevokeSessionRequest, Input>(
            &headers(&[("content-type", "application/json")]),
            Body::from(bad_json),
            256,
            |_| unreachable!(),
        )
        .await
        .unwrap_err();
        assert_eq!(err, ContractError::MalformedRequest);

        let mut bad_proto = vec![0xff, 0xff];
        bad_proto.extend_from_slice(canary.as_bytes());
        let proto_err = read_body_with_limit::<Input, rpc_pb::RevokeSessionRequest, Input>(
            &headers(&[("content-type", "application/protobuf")]),
            Body::from(bad_proto),
            256,
            |_| unreachable!(),
        )
        .await
        .unwrap_err();
        assert_eq!(proto_err, ContractError::MalformedRequest);

        for format in [WireFormat::Json, WireFormat::Protobuf] {
            let resp = encode_error(format, err);
            assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
            assert_eq!(resp.headers()[header::CONTENT_TYPE], format.media_type());
            assert_eq!(resp.headers()[header::CACHE_CONTROL], "no-store");
            let bytes = resp.into_body().collect().await.unwrap().to_bytes();
            assert!(!String::from_utf8_lossy(&bytes).contains(canary));
        }

        // 406 always encodes as JSON even if Protobuf is passed.
        let not_acceptable = encode_error(WireFormat::Protobuf, ContractError::NotAcceptable);
        assert_eq!(not_acceptable.status(), StatusCode::NOT_ACCEPTABLE);
        assert_eq!(
            not_acceptable.headers()[header::CONTENT_TYPE],
            MEDIA_TYPE_JSON
        );
        assert_eq!(not_acceptable.headers()[header::CACHE_CONTROL], "no-store");
    }
}
