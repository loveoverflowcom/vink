//! Reusable HTTP content negotiation, body limits and Protobuf/JSON wire codecs.

use axum::body::Body;
use axum::extract::rejection::BytesRejection;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use prost::Message;
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::ApiError;
use super::proto::{common_pb, vink::staff::common::v1 as staff_pb};
use vink_http_negotiation::MissingContentType;
pub use vink_http_negotiation::{MEDIA_TYPE_JSON, MEDIA_TYPE_PROTOBUF, WireFormat};

/// Negotiates response representation from `Accept` headers per RFC 9110 §12.5.1.
///
/// Missing `Accept` selects `default`. Explicit unacceptable lists return `406 Not Acceptable`.
pub fn negotiate_accept(headers: &HeaderMap, default: WireFormat) -> Result<WireFormat, ApiError> {
    vink_http_negotiation::negotiate_accept(
        headers
            .get_all(header::ACCEPT)
            .iter()
            .map(|v| v.to_str().ok()),
        default,
    )
    .map_err(|_| ApiError::NotAcceptable)
}

/// Parses request `Content-Type` strictly; unknown or missing media types yield `415`.
pub fn parse_content_type(headers: &HeaderMap) -> Result<WireFormat, ApiError> {
    vink_http_negotiation::parse_content_type(
        headers
            .get_all(header::CONTENT_TYPE)
            .iter()
            .map(|v| v.to_str().ok()),
        MissingContentType::Reject,
    )
    .map_err(|_| ApiError::UnsupportedMediaType)
}

/// Decodes a bounded JSON or Protobuf request body into the handler's domain/application input.
pub fn decode_request_body<J, P, Out>(
    headers: &HeaderMap,
    body: Result<axum::body::Bytes, BytesRejection>,
    max_bytes: usize,
    map_proto: impl FnOnce(P) -> Result<Out, ApiError>,
) -> Result<Out, ApiError>
where
    J: DeserializeOwned + Into<Out>,
    P: Message + Default,
{
    let bytes = body.map_err(|rejection| {
        if matches!(rejection, BytesRejection::FailedToBufferBody(_)) {
            ApiError::PayloadTooLarge
        } else {
            ApiError::Validation {
                field: "body",
                message: "invalid request body".into(),
            }
        }
    })?;
    if bytes.len() > max_bytes {
        return Err(ApiError::PayloadTooLarge);
    }
    match parse_content_type(headers)? {
        WireFormat::Json => {
            let parsed: J = serde_json::from_slice(&bytes).map_err(|err| ApiError::Validation {
                field: "body",
                message: format!("invalid JSON body: {err}"),
            })?;
            Ok(parsed.into())
        }
        WireFormat::Protobuf => {
            let parsed = P::decode(bytes).map_err(|_| ApiError::Validation {
                field: "body",
                message: "invalid protobuf body".into(),
            })?;
            map_proto(parsed)
        }
    }
}

pub fn encode_payload<J: Serialize, P: Message>(
    format: WireFormat,
    json_value: &J,
    to_proto: impl FnOnce(&J) -> P,
) -> Result<Vec<u8>, ApiError> {
    match format {
        WireFormat::Json => serde_json::to_vec(json_value).map_err(|error| {
            tracing::error!(%error, "JSON response serialization failed");
            ApiError::Internal
        }),
        WireFormat::Protobuf => Ok(to_proto(json_value).encode_to_vec()),
    }
}

pub fn encode_success<J: Serialize, P: Message>(
    format: WireFormat,
    json_value: &J,
    to_proto: impl FnOnce(&J) -> P,
    vary_accept: bool,
) -> Result<Response, ApiError> {
    let bytes = encode_payload(format, json_value, to_proto)?;
    let mut response = (StatusCode::OK, Body::from(bytes)).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(format.media_type()),
    );
    if vary_accept {
        headers.insert(header::VARY, HeaderValue::from_static("Accept"));
    }
    Ok(response)
}

pub fn encode_error(format: WireFormat, error: ApiError, vary_accept: bool) -> Response {
    let status = error.status();
    let envelope = error.envelope();
    let retry_after = error.retry_after_seconds();

    // 406 Not Acceptable always answers in canonical JSON so the caller can read the refusal.
    let actual_format = if status == StatusCode::NOT_ACCEPTABLE {
        WireFormat::Json
    } else {
        format
    };

    let body = match actual_format {
        WireFormat::Json => serde_json::to_vec(&envelope).unwrap_or_default(),
        WireFormat::Protobuf if STAFF_ERRORS.try_with(|_| ()).is_ok() => staff_pb::ErrorEnvelope {
            error: Some(staff_pb::ErrorBody {
                code: envelope.error.code.into(),
                message: envelope.error.message,
                current_version: envelope.error.current_version,
                field: envelope.error.field.map(str::to_owned),
                current_revision_id: envelope.error.current_revision_id,
            }),
        }
        .encode_to_vec(),
        WireFormat::Protobuf => common_pb::ErrorEnvelope::from(&envelope).encode_to_vec(),
    };
    let mut response = (status, Body::from(body)).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(actual_format.media_type()),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if vary_accept {
        headers.insert(header::VARY, HeaderValue::from_static("Accept"));
    }
    if let Some(seconds) = retry_after
        && let Ok(value) = HeaderValue::from_str(&seconds.to_string())
    {
        headers.insert(header::RETRY_AFTER, value);
    }
    response
}

// ---------------------------------------------------------------------------------------------
// Negotiated routers (Epic #884 PR 03).
//
// A router whose operations are `protobuf_dual` adds [`negotiate`] as a route layer. The layer
// settles the response representation from `Accept` once, before any extractor or handler runs,
// and scopes it to that request's future. [`Wired`] answers, [`ApiError`] envelopes and
// [`conditional::respond_wired`](super::conditional::respond_wired) read the scoped format, so a
// handler keeps its status codes, cookies and authority order and only changes how the body is
// encoded. Outside a negotiated router the format is always JSON.

tokio::task_local! {
    static NEGOTIATED: WireFormat;
    static STAFF_ERRORS: ();
}

/// The response representation negotiated for the current request (`Json` outside [`negotiate`]).
pub fn negotiated() -> WireFormat {
    NEGOTIATED
        .try_with(|format| *format)
        .unwrap_or(WireFormat::Json)
}

/// Whether the current request runs inside a negotiated router.
pub fn negotiating() -> bool {
    NEGOTIATED.try_with(|_| ()).is_ok()
}

/// Route layer of a negotiated router: `406` for an unacceptable `Accept`, then `Vary: Accept` on
/// every answer of the route, including refusals of its extractors.
pub async fn negotiate(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let format = match negotiate_accept(request.headers(), WireFormat::Json) {
        Ok(format) => format,
        Err(err) => return encode_error(WireFormat::Json, err, true),
    };
    vary_accept(NEGOTIATED.scope(format, next.run(request)).await)
}

fn vary_accept(mut response: Response) -> Response {
    let headers = response.headers_mut();
    let varies = headers.get_all(header::VARY).iter().any(|value| {
        value.to_str().is_ok_and(|v| {
            v.split(',')
                .any(|t| t.trim().eq_ignore_ascii_case("accept"))
        })
    });
    if !varies {
        headers.append(header::VARY, HeaderValue::from_static("Accept"));
    }
    response
}

/// Route layer of a route that answers raw bytes: `Accept` only picks the codec of a refusal, so an
/// `Accept` that names the bytes' own type is not a `406`.
pub async fn negotiate_refusals(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let format = negotiate_accept(request.headers(), WireFormat::Json).unwrap_or(WireFormat::Json);
    vary_accept(NEGOTIATED.scope(format, next.run(request)).await)
}

/// Keeps Staff error bindings and Product error bindings on their own surfaces.
pub async fn negotiate_staff(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let path = request.uri().path();
    if path.contains("/images/") && path.ends_with("/content") {
        STAFF_ERRORS
            .scope((), negotiate_refusals(request, next))
            .await
    } else {
        STAFF_ERRORS.scope((), negotiate(request, next)).await
    }
}

/// Provider-owned mapping from an HTTP contract value to its Protobuf message.
pub trait ToProto {
    type Proto: Message;
    fn to_proto(&self) -> Self::Proto;
}

/// Provider-owned, fail-closed mapping from a decoded Protobuf request to the handler's input.
/// A missing required field or an `UNSPECIFIED` discriminator is `422 validation_failed`.
pub trait FromProto: Sized {
    type Proto: Message + Default;
    fn from_proto(proto: Self::Proto) -> Result<Self, ApiError>;
}

/// A success body in the negotiated representation.
pub struct Wired<T>(pub T);

impl<T: Serialize + ToProto> IntoResponse for Wired<T> {
    fn into_response(self) -> Response {
        match negotiated() {
            WireFormat::Json => axum::Json(self.0).into_response(),
            WireFormat::Protobuf => (
                [(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static(MEDIA_TYPE_PROTOBUF),
                )],
                self.0.to_proto().encode_to_vec(),
            )
                .into_response(),
        }
    }
}

/// Detects Protobuf before delegating other requests to their legacy JSON readers.
pub(crate) fn is_protobuf_request(headers: &HeaderMap) -> Result<bool, ApiError> {
    let mut values = headers.get_all(header::CONTENT_TYPE).iter();
    let Some(value) = values.next() else {
        return Ok(false);
    };
    if values.next().is_some() {
        return Err(ApiError::UnsupportedMediaType);
    }
    Ok(value.to_str().is_ok_and(|raw| {
        raw.split(';')
            .next()
            .is_some_and(|essence| essence.trim().eq_ignore_ascii_case(MEDIA_TYPE_PROTOBUF))
    }))
}

/// Decodes a Protobuf request body already bounded by the route's body limit.
pub fn decode_proto<T: FromProto>(bytes: &[u8]) -> Result<T, ApiError> {
    let proto = T::Proto::decode(bytes).map_err(|_| ApiError::Validation {
        field: "body",
        message: "invalid protobuf body".into(),
    })?;
    T::from_proto(proto)
}

/// Refusal of [`WireBody`]: the legacy JSON extractor's own rejection, or a Protobuf refusal.
#[derive(Debug)]
pub enum WireBodyRejection {
    Json(axum::extract::rejection::JsonRejection),
    Api(ApiError),
}

impl WireBodyRejection {
    /// The route's historical JSON mapping (`422 validation_failed`, field `body`).
    pub fn into_api(self) -> ApiError {
        match self {
            Self::Json(rejection) => ApiError::Validation {
                field: "body",
                message: rejection.body_text(),
            },
            Self::Api(error) => error,
        }
    }
}

impl IntoResponse for WireBodyRejection {
    fn into_response(self) -> Response {
        match self {
            Self::Json(rejection) => rejection.into_response(),
            Self::Api(error) => error.into_response(),
        }
    }
}

/// The request body of a negotiated command. `Content-Type: application/protobuf` (exactly one
/// header, no parameters) decodes the Protobuf message; any other request keeps the route's
/// legacy JSON extractor, so existing JSON callers see the same refusals as before.
pub struct WireBody<T>(pub T);

impl<S, T> axum::extract::FromRequest<S> for WireBody<T>
where
    S: Send + Sync,
    T: DeserializeOwned + FromProto,
{
    type Rejection = WireBodyRejection;

    async fn from_request(
        request: axum::extract::Request,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        if !is_protobuf_request(request.headers()).map_err(WireBodyRejection::Api)? {
            return axum::Json::<T>::from_request(request, state)
                .await
                .map(|axum::Json(value)| Self(value))
                .map_err(WireBodyRejection::Json);
        }
        parse_content_type(request.headers()).map_err(WireBodyRejection::Api)?;
        let bytes = axum::body::Bytes::from_request(request, state)
            .await
            .map_err(|rejection| {
                WireBodyRejection::Api(match rejection {
                    BytesRejection::FailedToBufferBody(_) => ApiError::PayloadTooLarge,
                    _ => ApiError::Validation {
                        field: "body",
                        message: "invalid request body".into(),
                    },
                })
            })?;
        decode_proto::<T>(&bytes)
            .map(Self)
            .map_err(WireBodyRejection::Api)
    }
}

/// Required presence of a Protobuf request field.
pub fn required<T>(value: Option<T>, field: &'static str) -> Result<T, ApiError> {
    value.ok_or_else(|| ApiError::Validation {
        field,
        message: format!("missing {field}"),
    })
}

/// A required UUID string field of a Protobuf request.
pub fn required_uuid(value: Option<String>, field: &'static str) -> Result<uuid::Uuid, ApiError> {
    uuid::Uuid::parse_str(&required(value, field)?).map_err(|_| ApiError::Validation {
        field,
        message: format!("invalid {field} UUID"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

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
    fn accept_negotiation_follows_specificity_and_q_values() {
        assert_eq!(
            negotiate_accept(&HeaderMap::new(), WireFormat::Json).unwrap(),
            WireFormat::Json
        );
        assert_eq!(
            negotiate_accept(
                &headers(&[("accept", "application/protobuf, application/json;q=0.5")]),
                WireFormat::Json
            )
            .unwrap(),
            WireFormat::Protobuf
        );
        assert_eq!(
            negotiate_accept(
                &headers(&[(
                    "accept",
                    "application/protobuf;q=0.4, application/json;q=0.9"
                )]),
                WireFormat::Protobuf
            )
            .unwrap(),
            WireFormat::Json
        );
        assert_eq!(
            negotiate_accept(&headers(&[("accept", "*/*")]), WireFormat::Json).unwrap(),
            WireFormat::Json
        );
        assert_eq!(
            negotiate_accept(
                &headers(&[("accept", "application/*, application/protobuf;q=0.8")]),
                WireFormat::Json
            )
            .unwrap(),
            WireFormat::Json
        );
        assert!(matches!(
            negotiate_accept(
                &headers(&[("accept", "text/html, application/xml")]),
                WireFormat::Json
            ),
            Err(ApiError::NotAcceptable)
        ));
        assert!(matches!(
            negotiate_accept(
                &headers(&[("accept", "application/protobuf;q=0")]),
                WireFormat::Json
            ),
            Err(ApiError::NotAcceptable)
        ));
    }

    #[test]
    fn explicit_accept_exclusions_override_wildcards() {
        let accepted = headers(&[("accept", "*/*"), ("accept", "application/json;q=0")]);
        assert_eq!(
            negotiate_accept(&accepted, WireFormat::Json).unwrap(),
            WireFormat::Protobuf
        );

        let rejected = headers(&[("accept", "*/*, application/*;q=0")]);
        assert!(matches!(
            negotiate_accept(&rejected, WireFormat::Json),
            Err(ApiError::NotAcceptable)
        ));
    }

    #[test]
    fn content_type_parser_rejects_unknown_missing_and_duplicate_headers() {
        assert_eq!(
            parse_content_type(&headers(&[("content-type", "application/protobuf")])).unwrap(),
            WireFormat::Protobuf
        );
        assert_eq!(
            parse_content_type(&headers(&[(
                "content-type",
                "application/json; charset=utf-8"
            )]))
            .unwrap(),
            WireFormat::Json
        );
        for bad in [
            vec![],
            vec![("content-type", "text/plain")],
            vec![("content-type", "application/x-protobuf")],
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
            assert!(
                matches!(
                    parse_content_type(&headers(&bad)),
                    Err(ApiError::UnsupportedMediaType)
                ),
                "{bad:?}"
            );
        }

        let mut non_utf8 = HeaderMap::new();
        non_utf8.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_bytes(b"application/\xff").unwrap(),
        );
        assert!(matches!(
            parse_content_type(&non_utf8),
            Err(ApiError::UnsupportedMediaType)
        ));
    }

    #[test]
    fn app_decode_and_error_envelopes_preserve_limits_codecs_and_surfaces() {
        #[derive(serde::Deserialize)]
        struct BodyInput {
            name: String,
        }

        // Valid JSON with explicit Content-Type succeeds.
        let ok = decode_request_body::<BodyInput, common_pb::Empty, BodyInput>(
            &headers(&[("content-type", "application/json; charset=utf-8")]),
            Ok(axum::body::Bytes::from_static(br#"{"name":"ok"}"#)),
            64,
            |_| unreachable!(),
        )
        .unwrap();
        assert_eq!(ok.name, "ok");

        // Missing Content-Type fails with 415 on App's strict decoder.
        let err = decode_request_body::<BodyInput, common_pb::Empty, BodyInput>(
            &HeaderMap::new(),
            Ok(axum::body::Bytes::from_static(br#"{"name":"ok"}"#)),
            64,
            |_| unreachable!(),
        )
        .err()
        .unwrap();
        assert!(matches!(err, ApiError::UnsupportedMediaType));

        // Exceeding max_bytes yields 413 before content-type parsing.
        let err = decode_request_body::<BodyInput, common_pb::Empty, BodyInput>(
            &HeaderMap::new(),
            Ok(axum::body::Bytes::from(vec![b'a'; 65])),
            64,
            |_| unreachable!(),
        )
        .err()
        .unwrap();
        assert!(matches!(err, ApiError::PayloadTooLarge));

        // Invalid JSON and invalid Protobuf both map to 422 Validation on field "body".
        let err = decode_request_body::<BodyInput, common_pb::Empty, BodyInput>(
            &headers(&[("content-type", "application/json")]),
            Ok(axum::body::Bytes::from_static(b"{not-json")),
            64,
            |_| unreachable!(),
        )
        .err()
        .unwrap();
        assert!(matches!(err, ApiError::Validation { field: "body", .. }));

        let err = decode_request_body::<BodyInput, common_pb::Empty, BodyInput>(
            &headers(&[("content-type", "application/protobuf")]),
            Ok(axum::body::Bytes::from_static(&[0xff, 0xff])),
            64,
            |_| unreachable!(),
        )
        .err()
        .unwrap();
        assert!(matches!(err, ApiError::Validation { field: "body", .. }));

        // Non-UTF-8 Accept yields 406.
        let mut bad_accept = HeaderMap::new();
        bad_accept.insert(header::ACCEPT, HeaderValue::from_bytes(b"\xff").unwrap());
        assert!(matches!(
            negotiate_accept(&bad_accept, WireFormat::Protobuf),
            Err(ApiError::NotAcceptable)
        ));

        // 406 always responds in JSON with Vary: Accept and Cache-Control: no-store.
        let resp = encode_error(WireFormat::Protobuf, ApiError::NotAcceptable, true);
        assert_eq!(resp.status(), StatusCode::NOT_ACCEPTABLE);
        assert_eq!(resp.headers()[header::CONTENT_TYPE], MEDIA_TYPE_JSON);
        assert_eq!(resp.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(resp.headers()[header::VARY], "Accept");
    }

    #[tokio::test]
    async fn staff_scope_uses_staff_protobuf_error_envelope() {
        use http_body_util::BodyExt;

        let resp = STAFF_ERRORS
            .scope((), async {
                encode_error(WireFormat::Protobuf, ApiError::Forbidden, true)
            })
            .await;
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
        assert_eq!(resp.headers()[header::CONTENT_TYPE], MEDIA_TYPE_PROTOBUF);
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let envelope = staff_pb::ErrorEnvelope::decode(bytes).unwrap();
        assert_eq!(envelope.error.unwrap().code, "forbidden");
    }

    proptest! {
        #[test]
        fn accept_and_content_type_parsers_never_panic_on_arbitrary_headers(raw in ".*") {
            if let Ok(val) = HeaderValue::from_str(&raw) {
                let mut map = HeaderMap::new();
                map.insert(header::ACCEPT, val.clone());
                let _ = negotiate_accept(&map, WireFormat::Json);
                let mut ct_map = HeaderMap::new();
                ct_map.insert(header::CONTENT_TYPE, val);
                let _ = parse_content_type(&ct_map);
            }
        }
    }
}
