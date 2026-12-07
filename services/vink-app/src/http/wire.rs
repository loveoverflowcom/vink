//! Reusable HTTP content negotiation, body limits and Protobuf/JSON wire codecs.

use axum::body::Body;
use axum::extract::rejection::BytesRejection;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use prost::Message;
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::ApiError;
use super::proto::common_pb;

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
            if q == 0 {
                continue;
            }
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
    let retry_after = match error {
        ApiError::RateLimited {
            retry_after_seconds: Some(seconds),
        }
        | ApiError::ReportRateLimited(seconds) => Some(seconds),
        _ => None,
    };

    // 406 Not Acceptable always answers in canonical JSON so the caller can read the refusal.
    let actual_format = if status == StatusCode::NOT_ACCEPTABLE {
        WireFormat::Json
    } else {
        format
    };

    let body = match actual_format {
        WireFormat::Json => serde_json::to_vec(&envelope).unwrap_or_default(),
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
