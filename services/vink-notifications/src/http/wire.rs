//! Dual JSON/Protobuf content negotiation and codecs for Notifications private sockets.

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use prost::Message;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::proto::error_envelope;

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

/// Negotiates response representation from `Accept` per RFC 9110 §12.5.1.
/// Missing or empty `Accept` defaults to `Json` for pre-PR-02 caller compatibility.
pub fn negotiate_accept(headers: &HeaderMap) -> Result<WireFormat, (&'static str, StatusCode)> {
    let mut lines = headers.get_all(header::ACCEPT).iter().peekable();
    if lines.peek().is_none() {
        return Ok(WireFormat::Json);
    }

    let mut json_score: Option<(u8, u16)> = None;
    let mut proto_score: Option<(u8, u16)> = None;
    let mut saw_range = false;

    for line in lines {
        let Ok(raw) = line.to_str() else {
            return Err(("not_acceptable", StatusCode::NOT_ACCEPTABLE));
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
                return Err(("not_acceptable", StatusCode::NOT_ACCEPTABLE));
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
        return Ok(WireFormat::Json);
    }

    // A specific q=0 excludes that representation even when a wildcard allows it.
    let proto_score = proto_score.filter(|&(_, quality)| quality > 0);
    let json_score = json_score.filter(|&(_, quality)| quality > 0);
    match (proto_score, json_score) {
        (Some(p), Some(j)) => match p.1.cmp(&j.1).then_with(|| p.0.cmp(&j.0)) {
            std::cmp::Ordering::Greater => Ok(WireFormat::Protobuf),
            std::cmp::Ordering::Less | std::cmp::Ordering::Equal => Ok(WireFormat::Json),
        },
        (Some(_), None) => Ok(WireFormat::Protobuf),
        (None, Some(_)) => Ok(WireFormat::Json),
        (None, None) => Err(("not_acceptable", StatusCode::NOT_ACCEPTABLE)),
    }
}

pub fn negotiate_accept_lenient(headers: &HeaderMap) -> WireFormat {
    negotiate_accept(headers).unwrap_or(WireFormat::Json)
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

/// Parses request `Content-Type`. Missing header defaults to `Json` for compatibility with
/// existing private socket callers; unknown or duplicate headers fail with `415`.
pub fn parse_content_type(headers: &HeaderMap) -> Result<WireFormat, (&'static str, StatusCode)> {
    let mut values = headers.get_all(header::CONTENT_TYPE).iter();
    let Some(first) = values.next() else {
        return Ok(WireFormat::Json);
    };
    if values.next().is_some() {
        return Err(("unsupported_media_type", StatusCode::UNSUPPORTED_MEDIA_TYPE));
    }
    let Ok(raw) = first.to_str() else {
        return Err(("unsupported_media_type", StatusCode::UNSUPPORTED_MEDIA_TYPE));
    };
    let (essence, params) = match raw.split_once(';') {
        Some((e, p)) => (e.trim(), Some(p)),
        None => (raw.trim(), None),
    };
    if essence.eq_ignore_ascii_case(MEDIA_TYPE_PROTOBUF) {
        if let Some(params) = params
            && !params.trim().is_empty()
        {
            return Err(("unsupported_media_type", StatusCode::UNSUPPORTED_MEDIA_TYPE));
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
                    return Err(("unsupported_media_type", StatusCode::UNSUPPORTED_MEDIA_TYPE));
                };
                if !k.trim().eq_ignore_ascii_case("charset")
                    || !v.trim().trim_matches('"').eq_ignore_ascii_case("utf-8")
                {
                    return Err(("unsupported_media_type", StatusCode::UNSUPPORTED_MEDIA_TYPE));
                }
            }
        }
        Ok(WireFormat::Json)
    } else {
        Err(("unsupported_media_type", StatusCode::UNSUPPORTED_MEDIA_TYPE))
    }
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
}
