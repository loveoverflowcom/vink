//! Dual JSON/Protobuf content negotiation and codecs for Notifications private sockets.

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use prost::Message;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::proto::error_envelope;
use vink_http_negotiation::MissingContentType;
pub use vink_http_negotiation::{MEDIA_TYPE_JSON, MEDIA_TYPE_PROTOBUF, WireFormat};

/// Negotiates response representation from `Accept` per RFC 9110 §12.5.1.
/// Missing or empty `Accept` defaults to `Json` for pre-PR-02 caller compatibility.
pub fn negotiate_accept(headers: &HeaderMap) -> Result<WireFormat, (&'static str, StatusCode)> {
    vink_http_negotiation::negotiate_accept(
        headers
            .get_all(header::ACCEPT)
            .iter()
            .map(|v| v.to_str().ok()),
        WireFormat::Json,
    )
    .map_err(|_| ("not_acceptable", StatusCode::NOT_ACCEPTABLE))
}

pub fn negotiate_accept_lenient(headers: &HeaderMap) -> WireFormat {
    negotiate_accept(headers).unwrap_or(WireFormat::Json)
}

/// Parses request `Content-Type`. Missing header defaults to `Json` for compatibility with
/// existing private socket callers; unknown or duplicate headers fail with `415`.
pub fn parse_content_type(headers: &HeaderMap) -> Result<WireFormat, (&'static str, StatusCode)> {
    vink_http_negotiation::parse_content_type(
        headers
            .get_all(header::CONTENT_TYPE)
            .iter()
            .map(|v| v.to_str().ok()),
        MissingContentType::DefaultJson,
    )
    .map_err(|_| ("unsupported_media_type", StatusCode::UNSUPPORTED_MEDIA_TYPE))
}

pub fn decode_body<J, P, Out>(
    headers: &HeaderMap,
    bytes: &[u8],
    map_proto: impl FnOnce(P) -> Result<Out, (&'static str, StatusCode)>,
) -> Result<Out, (&'static str, StatusCode)>
where
    J: DeserializeOwned + Into<Out>,
    P: Message + Default,
{
    match parse_content_type(headers)? {
        WireFormat::Json => serde_json::from_slice::<J>(bytes)
            .map(Into::into)
            .map_err(|_| ("invalid_request", StatusCode::BAD_REQUEST)),
        WireFormat::Protobuf => {
            let parsed =
                P::decode(bytes).map_err(|_| ("invalid_request", StatusCode::BAD_REQUEST))?;
            map_proto(parsed)
        }
    }
}

pub fn encode_ok<P: Message>(format: WireFormat, json_value: &Value, proto: P) -> Response {
    let bytes = match format {
        WireFormat::Json => serde_json::to_vec(json_value).unwrap_or_default(),
        WireFormat::Protobuf => proto.encode_to_vec(),
    };
    let mut response = (StatusCode::OK, Body::from(bytes)).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(format.media_type()),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

pub fn encode_error(
    format: WireFormat,
    status: StatusCode,
    code: &'static str,
    message: &'static str,
) -> Response {
    let actual_format = if status == StatusCode::NOT_ACCEPTABLE {
        WireFormat::Json
    } else {
        format
    };
    let bytes = match actual_format {
        WireFormat::Json => serde_json::to_vec(&serde_json::json!({
            "error": { "code": code, "message": message }
        }))
        .unwrap_or_default(),
        WireFormat::Protobuf => error_envelope(code, message).encode_to_vec(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::common_pb;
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
            Err(("not_acceptable", StatusCode::NOT_ACCEPTABLE))
        ));
    }

    #[test]
    fn accept_and_content_type_preserve_private_notifications_contract() {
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
            negotiate_accept_lenient(&headers(&[("accept", "text/plain")])),
            WireFormat::Json
        );
        let mut non_utf8 = HeaderMap::new();
        non_utf8.insert(header::ACCEPT, HeaderValue::from_bytes(b"\xff").unwrap());
        assert_eq!(
            negotiate_accept(&non_utf8),
            Err(("not_acceptable", StatusCode::NOT_ACCEPTABLE))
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
                Err(("unsupported_media_type", StatusCode::UNSUPPORTED_MEDIA_TYPE)),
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
            Err(("unsupported_media_type", StatusCode::UNSUPPORTED_MEDIA_TYPE))
        );
    }

    #[tokio::test]
    async fn decode_body_and_encode_error_preserve_codecs_and_never_echo_input() {
        #[derive(serde::Deserialize, Debug, PartialEq, Eq)]
        struct Input {
            command_key: String,
        }

        // Absent Content-Type decodes JSON cleanly.
        let ok: Input = decode_body::<Input, common_pb::ErrorEnvelope, Input>(
            &HeaderMap::new(),
            br#"{"command_key":"k1"}"#,
            |_| unreachable!(),
        )
        .unwrap();
        assert_eq!(ok.command_key, "k1");

        // Invalid JSON and invalid Protobuf both yield fixed 400 invalid_request without echoing input.
        let canary = "SECRET_BODY_CANARY_12345";
        let bad_json = format!(r#"{{"command_key":"{canary}""#);
        let err = decode_body::<Input, common_pb::ErrorEnvelope, Input>(
            &headers(&[("content-type", "application/json")]),
            bad_json.as_bytes(),
            |_| unreachable!(),
        )
        .unwrap_err();
        assert_eq!(err, ("invalid_request", StatusCode::BAD_REQUEST));

        let mut bad_proto = vec![0xff, 0xff];
        bad_proto.extend_from_slice(canary.as_bytes());
        let err = decode_body::<Input, common_pb::ErrorEnvelope, Input>(
            &headers(&[("content-type", "application/protobuf")]),
            &bad_proto,
            |_| unreachable!(),
        )
        .unwrap_err();
        assert_eq!(err, ("invalid_request", StatusCode::BAD_REQUEST));

        for format in [WireFormat::Json, WireFormat::Protobuf] {
            let resp = encode_error(
                format,
                err.1,
                err.0,
                "the request does not match the contract",
            );
            assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
            assert_eq!(resp.headers()[header::CONTENT_TYPE], format.media_type());
            assert_eq!(resp.headers()[header::CACHE_CONTROL], "no-store");
            let bytes = resp.into_body().collect().await.unwrap().to_bytes();
            assert!(!String::from_utf8_lossy(&bytes).contains(canary));
        }

        // 406 always encodes as JSON even when Protobuf is requested.
        let not_acceptable = encode_error(
            WireFormat::Protobuf,
            StatusCode::NOT_ACCEPTABLE,
            "not_acceptable",
            "the requested response media type is not supported",
        );
        assert_eq!(not_acceptable.status(), StatusCode::NOT_ACCEPTABLE);
        assert_eq!(
            not_acceptable.headers()[header::CONTENT_TYPE],
            MEDIA_TYPE_JSON
        );
        assert_eq!(not_acceptable.headers()[header::CACHE_CONTROL], "no-store");
    }
}
