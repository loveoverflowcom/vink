//! Pure HTTP `Accept` and `Content-Type` negotiation for JSON/Protobuf service contracts.
//!
//! Each service keeps its own error types, default representation, missing `Content-Type` policy,
//! body limits, codecs, error envelopes and response headers. This crate owns only the shared
//! RFC 9110 §12.5.1 media-range / qvalue negotiation and strict `Content-Type` header parsing so
//! the three HTTP services (`vink-app`, `vink-identity`, `vink-notifications`) cannot drift on
//! edge cases.

use std::fmt;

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

/// Service-owned policy when a request omits the `Content-Type` header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingContentType {
    /// Reject missing `Content-Type` with `415 Unsupported Media Type` (public HTTP API).
    Reject,
    /// Treat missing `Content-Type` as `application/json` (private RPC socket compatibility).
    DefaultJson,
}

/// The caller's `Accept` header is malformed or rejects every representation this service speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAcceptable;

impl fmt::Display for NotAcceptable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not acceptable")
    }
}

impl std::error::Error for NotAcceptable {}

/// The caller's `Content-Type` header is missing (when rejected), duplicated, malformed or
/// unsupported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsupportedMediaType;

impl fmt::Display for UnsupportedMediaType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unsupported media type")
    }
}

impl std::error::Error for UnsupportedMediaType {}

/// Negotiates response representation from `Accept` header values per RFC 9110 §12.5.1.
///
/// Each item in `values` is one `Accept` header line: `Some(raw)` for a valid UTF-8 value and
/// `None` for a non-UTF-8 header value (which fails closed with [`NotAcceptable`]).
///
/// Missing or empty `Accept` selects `default`. On equal `(qvalue, specificity)` ties, `default`
/// wins. An explicit `q=0` on a more specific range excludes that representation even when a
/// broader wildcard allows it.
pub fn negotiate_accept<'a>(
    values: impl IntoIterator<Item = Option<&'a str>>,
    default: WireFormat,
) -> Result<WireFormat, NotAcceptable> {
    let mut lines = values.into_iter().peekable();
    if lines.peek().is_none() {
        return Ok(default);
    }

    let mut json_score: Option<(u8, u16)> = None;
    let mut proto_score: Option<(u8, u16)> = None;
    let mut saw_range = false;

    for line in lines {
        let Some(raw) = line else {
            return Err(NotAcceptable);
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
                return Err(NotAcceptable);
            };
            match media_range.as_str() {
                MEDIA_TYPE_PROTOBUF => update_score(&mut proto_score, (3, q)),
                MEDIA_TYPE_JSON => update_score(&mut json_score, (3, q)),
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
            // Higher q wins; on equal q, higher specificity wins; on full tie, `default` wins.
            match p.1.cmp(&j.1).then_with(|| p.0.cmp(&j.0)) {
                std::cmp::Ordering::Greater => Ok(WireFormat::Protobuf),
                std::cmp::Ordering::Less => Ok(WireFormat::Json),
                std::cmp::Ordering::Equal => Ok(default),
            }
        }
        (Some(_), None) => Ok(WireFormat::Protobuf),
        (None, Some(_)) => Ok(WireFormat::Json),
        (None, None) => Err(NotAcceptable),
    }
}

/// Parses request `Content-Type` header values under the caller's [`MissingContentType`] policy.
///
/// Each item in `values` is one `Content-Type` header line (`None` represents a non-UTF-8 value).
/// Duplicate headers, unknown media types, parameters on `application/protobuf`, and any
/// parameter on `application/json` other than `charset=utf-8` (case-insensitive, optional quotes)
/// are rejected with [`UnsupportedMediaType`].
pub fn parse_content_type<'a>(
    values: impl IntoIterator<Item = Option<&'a str>>,
    missing: MissingContentType,
) -> Result<WireFormat, UnsupportedMediaType> {
    let mut iter = values.into_iter();
    let Some(first) = iter.next() else {
        return match missing {
            MissingContentType::Reject => Err(UnsupportedMediaType),
            MissingContentType::DefaultJson => Ok(WireFormat::Json),
        };
    };
    if iter.next().is_some() {
        return Err(UnsupportedMediaType);
    }
    let Some(raw) = first else {
        return Err(UnsupportedMediaType);
    };
    let (essence, params) = match raw.split_once(';') {
        Some((e, p)) => (e.trim(), Some(p)),
        None => (raw.trim(), None),
    };
    if essence.eq_ignore_ascii_case(MEDIA_TYPE_PROTOBUF) {
        if let Some(params) = params
            && !params.trim().is_empty()
        {
            return Err(UnsupportedMediaType);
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
                    return Err(UnsupportedMediaType);
                };
                if !k.trim().eq_ignore_ascii_case("charset")
                    || !v.trim().trim_matches('"').eq_ignore_ascii_case("utf-8")
                {
                    return Err(UnsupportedMediaType);
                }
            }
        }
        Ok(WireFormat::Json)
    } else {
        Err(UnsupportedMediaType)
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

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn lines<'a>(values: &'a [&'a str]) -> impl Iterator<Item = Option<&'a str>> {
        values.iter().copied().map(Some)
    }

    #[test]
    fn accept_handles_absent_empty_and_default_ties() {
        for default in [WireFormat::Json, WireFormat::Protobuf] {
            assert_eq!(negotiate_accept(lines(&[]), default), Ok(default));
            assert_eq!(negotiate_accept(lines(&[""]), default), Ok(default));
            assert_eq!(negotiate_accept(lines(&["  , ,  "]), default), Ok(default));
            assert_eq!(negotiate_accept(lines(&["*/*"]), default), Ok(default));
            assert_eq!(
                negotiate_accept(lines(&["application/*"]), default),
                Ok(default)
            );
            assert_eq!(
                negotiate_accept(lines(&["application/json, application/protobuf"]), default),
                Ok(default)
            );
        }
    }

    #[test]
    fn accept_follows_qvalue_and_specificity() {
        assert_eq!(
            negotiate_accept(
                lines(&["application/protobuf, application/json;q=0.5"]),
                WireFormat::Json
            ),
            Ok(WireFormat::Protobuf)
        );
        assert_eq!(
            negotiate_accept(
                lines(&["application/protobuf;q=0.4, application/json;q=0.9"]),
                WireFormat::Protobuf
            ),
            Ok(WireFormat::Json)
        );
        assert_eq!(
            negotiate_accept(
                lines(&["application/*, application/protobuf;q=0.8"]),
                WireFormat::Json
            ),
            Ok(WireFormat::Json)
        );
        assert_eq!(
            negotiate_accept(
                lines(&["application/*;q=0.8, application/protobuf;q=0.8"]),
                WireFormat::Json
            ),
            Ok(WireFormat::Protobuf)
        );
        assert_eq!(
            negotiate_accept(
                lines(&["APPLICATION/PROTOBUF; level=1; Q=0.875, application/json;q=0.874"]),
                WireFormat::Json
            ),
            Ok(WireFormat::Protobuf)
        );
        assert_eq!(
            negotiate_accept(
                lines(&["application/protobuf;q=1.000, application/json;q=0.999"]),
                WireFormat::Json
            ),
            Ok(WireFormat::Protobuf)
        );
        assert_eq!(
            negotiate_accept(
                lines(&["application/json;q=0, application/json;q=0.5"]),
                WireFormat::Protobuf
            ),
            Ok(WireFormat::Json)
        );
    }

    #[test]
    fn accept_exclusions_override_wildcards_regardless_of_order() {
        for headers in [
            vec!["*/*", "application/json;q=0"],
            vec!["application/json;q=0", "*/*"],
            vec!["application/*, application/json;q=0.000"],
        ] {
            assert_eq!(
                negotiate_accept(lines(&headers), WireFormat::Json),
                Ok(WireFormat::Protobuf),
                "{headers:?}"
            );
        }
        assert_eq!(
            negotiate_accept(
                lines(&["*/*", "application/protobuf;q=0"]),
                WireFormat::Protobuf
            ),
            Ok(WireFormat::Json)
        );
        assert_eq!(
            negotiate_accept(lines(&["*/*, application/*;q=0"]), WireFormat::Json),
            Err(NotAcceptable)
        );
    }

    #[test]
    fn accept_rejects_malformed_non_utf8_and_unacceptable_ranges() {
        assert_eq!(
            negotiate_accept([None], WireFormat::Json),
            Err(NotAcceptable)
        );
        assert_eq!(
            negotiate_accept([Some("application/json"), None], WireFormat::Json),
            Err(NotAcceptable)
        );
        for bad in [
            "text/html, application/xml",
            "application/protobuf;q=0",
            "application/json;q=0.000",
            "application",
            "application/",
            "/json",
            "application/ json",
            "application/json;q=1.1",
            "application/json;q=1.0000",
            "application/json;q=0.1234",
            "application/json;q=0.",
            "application/json;q=1.",
            "application/json;q=-0.5",
            "application/json;q=abc",
        ] {
            assert_eq!(
                negotiate_accept(lines(&[bad]), WireFormat::Json),
                Err(NotAcceptable),
                "{bad}"
            );
        }
    }

    #[test]
    fn content_type_applies_missing_policy_and_strict_parameters() {
        assert_eq!(
            parse_content_type(lines(&[]), MissingContentType::Reject),
            Err(UnsupportedMediaType)
        );
        assert_eq!(
            parse_content_type(lines(&[]), MissingContentType::DefaultJson),
            Ok(WireFormat::Json)
        );
        for missing in [MissingContentType::Reject, MissingContentType::DefaultJson] {
            assert_eq!(
                parse_content_type(lines(&["application/protobuf"]), missing),
                Ok(WireFormat::Protobuf)
            );
            assert_eq!(
                parse_content_type(lines(&["APPLICATION/PROTOBUF; "]), missing),
                Ok(WireFormat::Protobuf)
            );
            assert_eq!(
                parse_content_type(lines(&["application/json"]), missing),
                Ok(WireFormat::Json)
            );
            assert_eq!(
                parse_content_type(lines(&["application/json; charset=utf-8"]), missing),
                Ok(WireFormat::Json)
            );
            assert_eq!(
                parse_content_type(lines(&["APPLICATION/JSON; ; CHARSET=\"UTF-8\""]), missing),
                Ok(WireFormat::Json)
            );
            assert_eq!(
                parse_content_type([None], missing),
                Err(UnsupportedMediaType)
            );
            assert_eq!(
                parse_content_type(lines(&["application/json", "application/json"]), missing),
                Err(UnsupportedMediaType)
            );
            assert_eq!(
                parse_content_type(
                    lines(&["application/json", "application/protobuf"]),
                    missing
                ),
                Err(UnsupportedMediaType)
            );
            for bad in [
                "",
                "text/plain",
                "application/x-protobuf",
                "application/protobuf; charset=utf-8",
                "application/protobuf; version=1",
                "application/json; charset=latin1",
                "application/json; version=1",
                "application/json; bare",
            ] {
                assert_eq!(
                    parse_content_type(lines(&[bad]), missing),
                    Err(UnsupportedMediaType),
                    "{bad} ({missing:?})"
                );
            }
        }
    }

    proptest! {
        #[test]
        fn parsers_never_panic_on_arbitrary_header_lines(raws in proptest::collection::vec(".*", 0..5)) {
            let refs: Vec<Option<&str>> = raws.iter().map(|s| Some(s.as_str())).collect();
            let _ = negotiate_accept(refs.iter().copied(), WireFormat::Json);
            let _ = negotiate_accept(refs.iter().copied(), WireFormat::Protobuf);
            let _ = parse_content_type(refs.iter().copied(), MissingContentType::Reject);
            let _ = parse_content_type(refs.iter().copied(), MissingContentType::DefaultJson);
        }
    }
}
