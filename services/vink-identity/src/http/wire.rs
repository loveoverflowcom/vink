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
pub fn negotiate_accept(headers: &HeaderMap) -> Result<WireFormat, ContractError> {
    let mut lines = headers.get_all(header::ACCEPT).iter().peekable();
    if lines.peek().is_none() {
        return Ok(WireFormat::Json);
    }

    let mut json_score: Option<(u8, u16)> = None;
    let mut proto_score: Option<(u8, u16)> = None;
    let mut saw_range = false;

    for line in lines {
        let Ok(raw) = line.to_str() else {
            return Err(ContractError::NotAcceptable);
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
                return Err(ContractError::NotAcceptable);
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
        (None, None) => Err(ContractError::NotAcceptable),
    }
}

/// Best-effort `Accept` negotiation for middleware errors (401/503), falling back to JSON on 406.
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
pub fn parse_content_type(headers: &HeaderMap) -> Result<WireFormat, ContractError> {
    let mut values = headers.get_all(header::CONTENT_TYPE).iter();
    let Some(first) = values.next() else {
        return Ok(WireFormat::Json);
    };
    if values.next().is_some() {
        return Err(ContractError::UnsupportedMediaType);
    }
    let Ok(raw) = first.to_str() else {
        return Err(ContractError::UnsupportedMediaType);
    };
    let (essence, params) = match raw.split_once(';') {
        Some((e, p)) => (e.trim(), Some(p)),
        None => (raw.trim(), None),
    };
    if essence.eq_ignore_ascii_case(MEDIA_TYPE_PROTOBUF) {
        if let Some(params) = params
            && !params.trim().is_empty()
        {
            return Err(ContractError::UnsupportedMediaType);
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
                    return Err(ContractError::UnsupportedMediaType);
                };
                if !k.trim().eq_ignore_ascii_case("charset")
                    || !v.trim().trim_matches('"').eq_ignore_ascii_case("utf-8")
                {
                    return Err(ContractError::UnsupportedMediaType);
                }
            }
        }
        Ok(WireFormat::Json)
    } else {
        Err(ContractError::UnsupportedMediaType)
    }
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
}
