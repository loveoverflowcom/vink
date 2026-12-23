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

pub const MEDIA_TYPE_JSON: &str = "application/json";
pub const MEDIA_TYPE_PROTOBUF: &str = "application/protobuf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireFormat {
    Json,
    Protobuf,
}

impl WireFormat {
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::Json => MEDIA_TYPE_JSON,
            Self::Protobuf => MEDIA_TYPE_PROTOBUF,
        }
    }
}

/// Negotiates response representation from `Accept` headers per RFC 9110 §12.5.1.
///
/// Missing `Accept` selects `default`. Explicit unacceptable lists return `406 Not Acceptable`.
pub fn negotiate_accept(headers: &HeaderMap, default: WireFormat) -> Result<WireFormat, ApiError> {
    let mut lines = headers.get_all(header::ACCEPT).iter().peekable();
    if lines.peek().is_none() {
        return Ok(default);
    }

    let mut json_score: Option<(u8, u16)> = None;
    let mut proto_score: Option<(u8, u16)> = None;
    let mut saw_range = false;

    for line in lines {
        let Ok(raw) = line.to_str() else {
            return Err(ApiError::NotAcceptable);
        };
        if raw.trim().is_empty() {
            continue;
        }
        for part in raw.split(',') {
            let item = part.trim();
            if item.is_empty() {
                continue;
            }
            saw_range = true;
            let Some((media_range, q)) = parse_media_range(item) else {
                return Err(ApiError::NotAcceptable);
            };
            match media_range.as_str() {
                "application/protobuf" => update_score(&mut proto_score, (3, q)),
                "application/json" => update_score(&mut json_score, (3, q)),
                "application/*" => {
                    update_score(&mut json_score, (2, q));
                    update_score(&mut proto_score, (2, q));
                }
                "*/*" => {
                    update_score(&mut json_score, (1, q));
                    update_score(&mut proto_score, (1, q));
                }
                _ => {}
            }
        }
    }

    if !saw_range {
        return Ok(default);
    }

    // A specific q=0 excludes that representation even when a wildcard allows it.
    let proto_score = proto_score.filter(|&(_, quality)| quality > 0);
    let json_score = json_score.filter(|&(_, quality)| quality > 0);
    match (proto_score, json_score) {
        (Some(p), Some(j)) => {
            // Higher q wins; on equal q, higher specificity wins; on full tie (e.g. `*/*`), `default` wins.
            match p.1.cmp(&j.1).then_with(|| p.0.cmp(&j.0)) {
                std::cmp::Ordering::Greater => Ok(WireFormat::Protobuf),
                std::cmp::Ordering::Less => Ok(WireFormat::Json),
                std::cmp::Ordering::Equal => Ok(default),
            }
        }
        (Some(_), None) => Ok(WireFormat::Protobuf),
        (None, Some(_)) => Ok(WireFormat::Json),
        (None, None) => Err(ApiError::NotAcceptable),
    }
}

fn update_score(slot: &mut Option<(u8, u16)>, candidate: (u8, u16)) {
    match slot {
        None => *slot = Some(candidate),
        Some(current) => {
            if candidate.0 > current.0 || (candidate.0 == current.0 && candidate.1 > current.1) {
                *current = candidate;
            }
        }
    }
}

fn parse_media_range(item: &str) -> Option<(String, u16)> {
    let mut segments = item.split(';');
    let range = segments.next()?.trim().to_ascii_lowercase();
    let (ty, sub) = range.split_once('/')?;
    if ty.is_empty()
        || sub.is_empty()
        || ty.contains(char::is_whitespace)
        || sub.contains(char::is_whitespace)
    {
        return None;
    }
    let mut q: u16 = 1000;
    for param in segments {
        let param = param.trim();
        if param.is_empty() {
            continue;
        }
        if let Some((k, v)) = param.split_once('=')
            && k.trim().eq_ignore_ascii_case("q")
        {
            q = parse_qvalue(v.trim())?;
        }
    }
    Some((range, q))
}

fn parse_qvalue(raw: &str) -> Option<u16> {
    if raw == "1" || raw == "1.0" || raw == "1.00" || raw == "1.000" {
        return Some(1000);
    }
    if raw == "0" {
        return Some(0);
    }
    let frac = raw.strip_prefix("0.")?;
    if frac.is_empty() || frac.len() > 3 || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut val = frac.parse::<u16>().ok()?;
    for _ in frac.len()..3 {
        val *= 10;
    }
    Some(val)
}

/// Parses request `Content-Type` strictly; unknown or missing media types yield `415`.
pub fn parse_content_type(headers: &HeaderMap) -> Result<WireFormat, ApiError> {
    let mut values = headers.get_all(header::CONTENT_TYPE).iter();
    let Some(first) = values.next() else {
        return Err(ApiError::UnsupportedMediaType);
    };
    if values.next().is_some() {
        return Err(ApiError::UnsupportedMediaType);
    }
    let Ok(raw) = first.to_str() else {
        return Err(ApiError::UnsupportedMediaType);
    };
    let (essence, params) = match raw.split_once(';') {
        Some((e, p)) => (e.trim(), Some(p)),
        None => (raw.trim(), None),
    };
    if essence.eq_ignore_ascii_case(MEDIA_TYPE_PROTOBUF) {
        if let Some(params) = params
            && !params.trim().is_empty()
        {
            return Err(ApiError::UnsupportedMediaType);
        }
        Ok(WireFormat::Protobuf)
    } else if essence.eq_ignore_ascii_case(MEDIA_TYPE_JSON) {
        if let Some(params) = params {
            for param in params.split(';') {
                let param = param.trim();
                if param.is_empty() {
                    continue;
                }
                let Some((k, v)) = param.split_once('=') else {
                    return Err(ApiError::UnsupportedMediaType);
                };
                if !k.trim().eq_ignore_ascii_case("charset")
                    || !v.trim().trim_matches('"').eq_ignore_ascii_case("utf-8")
                {
                    return Err(ApiError::UnsupportedMediaType);
                }
            }
        }
        Ok(WireFormat::Json)
    } else {
        Err(ApiError::UnsupportedMediaType)
    }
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
            vec![
                ("content-type", "application/json"),
                ("content-type", "application/protobuf"),
            ],
        ] {
            assert!(matches!(
                parse_content_type(&headers(&bad)),
                Err(ApiError::UnsupportedMediaType)
            ));
        }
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
