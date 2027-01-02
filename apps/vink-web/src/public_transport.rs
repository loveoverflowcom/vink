//! Conditional HTTP transport and wire refusal classification for public reads (READ-01/READ-02).
//!
//! Keeps browser HTTP cache revalidation (`cache: "no-cache"`, single `cache: "reload"` fallback
//! on raw 304, negotiated codec and 64 KiB bounded refusal decoding) below the public read
//! coordinator so transport never depends on `public_reads`, `public_persistence`, `api` or SSR.

use prost::Message;

use crate::contract::wire::WireCodec;
use crate::contract::{ErrorEnvelope, proto::common_pb};
use crate::freshness::{Rejection, classify_rejection};

#[cfg(any(feature = "browser", test))]
use crate::contract::WorkList;
#[cfg(any(feature = "browser", test))]
use crate::contract::wire::{WireDecode, decode_response};
#[cfg(any(feature = "browser", test))]
use crate::freshness::{LoadError, Outcome, PublicStatus, public_status, retry_after_ms};

/// Maps an optional HTTP error envelope cleanly to a semantic public-read rejection using only
/// `status + error.code + error.field` (never `error.message`).
pub fn classify_public_read_envelope(status: u16, envelope: Option<&ErrorEnvelope>) -> Rejection {
    let body = envelope.map(|e| &e.error);
    classify_rejection(
        status,
        body.map(|b| b.code.as_str()),
        body.and_then(|b| b.field.as_deref()),
    )
}

const MAX_ERROR_BYTES: usize = 64 * 1024;

/// Match the negotiated wire decoder: only a missing Content-Type permits implicit JSON.
/// Unknown media types cannot turn arbitrary bytes into an instruction to restart a cursor.
#[cfg_attr(not(any(test, feature = "browser")), allow(dead_code))]
pub fn classify_public_read_wire(
    status: u16,
    content_type: Option<&str>,
    body: Option<&[u8]>,
) -> Rejection {
    match content_type.map(WireCodec::from_content_type) {
        None | Some(Some(WireCodec::Json)) => return classify_public_read_bytes(status, body),
        Some(None) => return Rejection::Fallback,
        Some(Some(WireCodec::Protobuf)) => {}
    }
    let envelope = body
        .filter(|bytes| bytes.len() <= MAX_ERROR_BYTES)
        .and_then(|bytes| common_pb::ErrorEnvelope::decode(bytes).ok())
        .and_then(|pb| ErrorEnvelope::try_from(pb).ok());
    classify_public_read_envelope(status, envelope.as_ref())
}

pub fn classify_public_read_bytes(status: u16, body: Option<&[u8]>) -> Rejection {
    let envelope = body
        .filter(|bytes| bytes.len() <= MAX_ERROR_BYTES)
        .and_then(|bytes| serde_json::from_slice::<ErrorEnvelope>(bytes).ok());
    classify_public_read_envelope(status, envelope.as_ref())
}

/// Browser HTTP cache mode used for a public read attempt.
#[cfg(any(feature = "browser", test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PublicCacheMode {
    /// Revalidate with origin while allowing browser HTTP cache to send `If-None-Match`.
    NoCache,
    /// Single unconditional retry when a raw `304` leaks through without a merged body.
    Reload,
}

#[cfg(any(feature = "browser", test))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RawPublicResponse {
    pub status: u16,
    pub content_type: Option<String>,
    pub retry_after: Option<String>,
    pub body: Option<Vec<u8>>,
}

/// Executes a negotiated public read over an injected HTTP sender:
/// tries `NoCache` first, retries at most once with `Reload` on raw `304`, and decodes strictly
/// by actual `Content-Type` without ever parsing a `304` body.
#[cfg(any(feature = "browser", test))]
pub(crate) async fn fetch_public_with<T, F, Fut>(codec: WireCodec, mut send: F) -> Outcome<T>
where
    T: WireDecode,
    F: FnMut(PublicCacheMode) -> Fut,
    Fut: std::future::Future<Output = Option<RawPublicResponse>>,
{
    let temporary = Outcome::Temporary { retry_after: None };
    for cache in [PublicCacheMode::NoCache, PublicCacheMode::Reload] {
        let Some(response) = send(cache).await else {
            return temporary;
        };
        match public_status(response.status) {
            PublicStatus::Body => {
                let Some(bytes) = response.body else {
                    return temporary;
                };
                return decode_response::<T, T::Proto>(
                    codec,
                    response.status,
                    response.content_type.as_deref(),
                    &bytes,
                )
                .map_or(temporary, Outcome::Fresh);
            }
            PublicStatus::Unconditional => continue,
            PublicStatus::Removed => return Outcome::Removed,
            PublicStatus::Rejected => {
                let rejection = classify_public_read_wire(
                    response.status,
                    response.content_type.as_deref(),
                    response.body.as_deref(),
                );
                return Outcome::Rejected(rejection);
            }
            PublicStatus::Temporary => {
                let retry_after = response.retry_after.as_deref().and_then(retry_after_ms);
                return Outcome::Temporary { retry_after };
            }
        }
    }
    temporary
}

/// Maps a cursor continuation read's transport outcome to the mounted page chain boundary.
#[cfg(any(feature = "browser", test))]
pub(crate) fn continuation_outcome(outcome: Outcome<WorkList>) -> Result<WorkList, LoadError> {
    match outcome {
        Outcome::Fresh(page) if !page.works.is_empty() => Ok(page),
        Outcome::Fresh(_) | Outcome::Removed => Err(LoadError::Invalid(Rejection::RestartCursor)),
        Outcome::Rejected(error) => Err(LoadError::Invalid(error)),
        Outcome::Temporary { .. } => Err(LoadError::Unavailable),
    }
}

/// The codec of every migrated Product call, chosen before sending: Protobuf unless the page
/// carries `<meta name="vink-api-codec" content="json">` (rollback switch, Epic #884).
#[cfg(feature = "browser")]
pub(crate) fn api_codec() -> WireCodec {
    codec_from_document(WireCodec::Protobuf)
}

#[cfg(feature = "browser")]
pub(crate) fn codec_from_document(default: WireCodec) -> WireCodec {
    let raw = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| {
            document
                .query_selector("meta[name='vink-api-codec']")
                .ok()
                .flatten()
        })
        .and_then(|el| el.get_attribute("content"));
    crate::contract::wire::parse_codec_override(raw.as_deref(), default)
}

/// One public read in the negotiated codec: the browser HTTP cache keeps one representation per
/// `Accept` (`Vary: Accept`), and the answer decodes by its actual `Content-Type`.
#[cfg(feature = "browser")]
pub(crate) async fn fetch_public<T: WireDecode>(path: &str) -> Outcome<T> {
    use gloo_net::http::Request;
    use web_sys::RequestCache;

    let codec = api_codec();
    fetch_public_with::<T, _, _>(codec, |mode| async move {
        let cache = match mode {
            PublicCacheMode::NoCache => RequestCache::NoCache,
            PublicCacheMode::Reload => RequestCache::Reload,
        };
        let deadline = vink_web_auth::browser::Deadline::new()?;
        let signal = deadline.signal();
        let response = Request::get(path)
            .cache(cache)
            .abort_signal(Some(&signal))
            .header("accept", codec.accept_header())
            .send()
            .await
            .ok()?;
        let status = response.status();
        let content_type = response.headers().get("content-type");
        let retry_after = response.headers().get("retry-after");
        let body = match public_status(status) {
            PublicStatus::Body => Some(response.binary().await.ok()?),
            PublicStatus::Rejected => response.binary().await.ok(),
            PublicStatus::Unconditional | PublicStatus::Removed | PublicStatus::Temporary => None,
        };
        Some(RawPublicResponse {
            status,
            content_type,
            retry_after,
            body,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use super::*;
    use crate::contract::wire::{MEDIA_TYPE_JSON, MEDIA_TYPE_PROTOBUF};
    use crate::contract::{ReaderResponse, WorkFilters};
    use crate::freshness::InputField;

    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../services/vink-app/contracts/http/v1/fixtures"
    );

    fn resolve_now<F: Future>(fut: F) -> F::Output {
        let mut fut = pin!(fut);
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(out) => out,
            Poll::Pending => panic!("synthetic transport test future must resolve synchronously"),
        }
    }

    #[test]
    fn classifies_public_read_error_matrix_without_parsing_messages() {
        let fixture =
            std::fs::read(format!("{FIXTURES}/error.validation_failed.json")).expect("fixture");
        assert_eq!(
            classify_public_read_bytes(422, Some(&fixture)),
            Rejection::Fallback
        );

        let payload = |code: &str, field: Option<&str>, msg: &str| {
            serde_json::to_vec(&serde_json::json!({
                "error": {
                    "code": code,
                    "message": msg,
                    "field": field,
                }
            }))
            .unwrap()
        };

        // Valid 422 discovery field matrix (ignores misleading message text completely).
        assert_eq!(
            classify_public_read_bytes(
                422,
                Some(&payload("validation_failed", Some("cursor"), "not valid")),
            ),
            Rejection::RestartCursor
        );
        for (field, expected) in [
            ("q", InputField::Query),
            ("tag", InputField::Tag),
            ("limit", InputField::Limit),
            ("query", InputField::Parameter),
        ] {
            assert_eq!(
                classify_public_read_bytes(
                    422,
                    Some(&payload(
                        "validation_failed",
                        Some(field),
                        "cursor expired!"
                    )),
                ),
                Rejection::InvalidInput(expected),
                "{field}"
            );
        }

        let cursor = payload("validation_failed", Some("cursor"), "ignored");
        for (header, expected) in [
            (None, Rejection::RestartCursor),
            (
                Some("application/json; charset=UTF-8"),
                Rejection::RestartCursor,
            ),
            (Some("text/html"), Rejection::Fallback),
            (Some(MEDIA_TYPE_PROTOBUF), Rejection::Fallback),
        ] {
            assert_eq!(
                classify_public_read_wire(422, header, Some(&cursor)),
                expected,
                "{header:?}"
            );
        }

        // Protobuf ErrorEnvelope classifies identically by status + code + field.
        let pb_cursor = common_pb::ErrorEnvelope {
            error: Some(common_pb::ErrorBody {
                code: "validation_failed".into(),
                message: "ignored".into(),
                field: Some("cursor".into()),
                ..Default::default()
            }),
        }
        .encode_to_vec();
        assert_eq!(
            classify_public_read_wire(422, Some(MEDIA_TYPE_PROTOBUF), Some(&pb_cursor)),
            Rejection::RestartCursor
        );
        let pb_tag = common_pb::ErrorEnvelope {
            error: Some(common_pb::ErrorBody {
                code: "validation_failed".into(),
                message: "cursor expired!".into(),
                field: Some("tag".into()),
                ..Default::default()
            }),
        }
        .encode_to_vec();
        assert_eq!(
            classify_public_read_wire(422, Some(MEDIA_TYPE_PROTOBUF), Some(&pb_tag)),
            Rejection::InvalidInput(InputField::Tag)
        );
        assert_eq!(
            classify_public_read_wire(422, Some(MEDIA_TYPE_PROTOBUF), Some(&[0xff, 0xff])),
            Rejection::Fallback
        );

        // Unknown codes (even mentioning field="cursor"), unknown fields, malformed/empty JSON,
        // HTML error pages, and oversized payloads fall back finitely without resetting cursors.
        assert_eq!(
            classify_public_read_bytes(
                422,
                Some(&payload("future_reason", Some("cursor"), "restart cursor")),
            ),
            Rejection::Fallback
        );
        assert_eq!(
            classify_public_read_bytes(
                422,
                Some(&payload("validation_failed", Some("other"), "invalid")),
            ),
            Rejection::Fallback
        );
        for raw in [
            None,
            Some(b"".as_slice()),
            Some(b"{}".as_slice()),
            Some(b"{not-json".as_slice()),
            Some(b"<html>422</html>".as_slice()),
        ] {
            assert_eq!(classify_public_read_bytes(422, raw), Rejection::Fallback);
        }
        let huge = vec![b' '; 70 * 1024];
        assert_eq!(
            classify_public_read_bytes(422, Some(&huge)),
            Rejection::Fallback
        );
        assert_eq!(
            classify_public_read_wire(422, Some(MEDIA_TYPE_PROTOBUF), Some(&huge)),
            Rejection::Fallback
        );
        assert_eq!(classify_public_read_bytes(400, None), Rejection::Fallback);
    }

    #[test]
    fn raw_304_triggers_exactly_one_unconditional_reload_and_second_304_backs_off() {
        let works_json = std::fs::read(format!("{FIXTURES}/works.list.json")).expect("fixture");
        let expected: WorkList = serde_json::from_slice(&works_json).unwrap();

        // 304 on NoCache -> Reload returns 200 -> Fresh with exactly 2 attempts.
        let modes = RefCell::new(Vec::new());
        let outcome = resolve_now(fetch_public_with::<WorkList, _, _>(
            WireCodec::Protobuf,
            |mode| {
                modes.borrow_mut().push(mode);
                let body = works_json.clone();
                async move {
                    match mode {
                        PublicCacheMode::NoCache => Some(RawPublicResponse {
                            status: 304,
                            content_type: Some(MEDIA_TYPE_JSON.into()),
                            retry_after: None,
                            // Even a syntactically valid payload on 304 must be ignored.
                            body: Some(body),
                        }),
                        PublicCacheMode::Reload => Some(RawPublicResponse {
                            status: 200,
                            content_type: Some(MEDIA_TYPE_JSON.into()),
                            retry_after: None,
                            body: Some(body),
                        }),
                    }
                }
            },
        ));
        assert_eq!(
            modes.into_inner(),
            vec![PublicCacheMode::NoCache, PublicCacheMode::Reload]
        );
        assert_eq!(outcome, Outcome::Fresh(expected));

        // 304 on NoCache AND 304 on Reload -> stops at 2 attempts with Temporary.
        let modes = RefCell::new(Vec::new());
        let outcome = resolve_now(fetch_public_with::<WorkList, _, _>(
            WireCodec::Protobuf,
            |mode| {
                modes.borrow_mut().push(mode);
                async move {
                    Some(RawPublicResponse {
                        status: 304,
                        content_type: None,
                        retry_after: None,
                        body: None,
                    })
                }
            },
        ));
        assert_eq!(
            modes.into_inner(),
            vec![PublicCacheMode::NoCache, PublicCacheMode::Reload]
        );
        assert_eq!(outcome, Outcome::Temporary { retry_after: None });
    }

    #[test]
    fn public_transport_maps_removal_rejection_retry_after_corrupt_200_and_network_failure() {
        // 404 -> Removed in one attempt.
        let calls = RefCell::new(0usize);
        let outcome = resolve_now(fetch_public_with::<ReaderResponse, _, _>(
            WireCodec::Protobuf,
            |_| {
                *calls.borrow_mut() += 1;
                async {
                    Some(RawPublicResponse {
                        status: 404,
                        content_type: None,
                        retry_after: None,
                        body: None,
                    })
                }
            },
        ));
        assert_eq!(calls.into_inner(), 1);
        assert_eq!(outcome, Outcome::Removed);

        // 422 cursor -> Rejected(RestartCursor) in one attempt.
        let pb_cursor = common_pb::ErrorEnvelope {
            error: Some(common_pb::ErrorBody {
                code: "validation_failed".into(),
                message: String::new(),
                field: Some("cursor".into()),
                ..Default::default()
            }),
        }
        .encode_to_vec();
        let outcome = resolve_now(fetch_public_with::<WorkList, _, _>(
            WireCodec::Protobuf,
            |_| {
                let bytes = pb_cursor.clone();
                async move {
                    Some(RawPublicResponse {
                        status: 422,
                        content_type: Some(MEDIA_TYPE_PROTOBUF.into()),
                        retry_after: None,
                        body: Some(bytes),
                    })
                }
            },
        ));
        assert_eq!(outcome, Outcome::Rejected(Rejection::RestartCursor));

        // 429 with numeric Retry-After -> Temporary { retry_after: Some(15_000.0) }.
        let outcome = resolve_now(fetch_public_with::<WorkList, _, _>(
            WireCodec::Protobuf,
            |_| async {
                Some(RawPublicResponse {
                    status: 429,
                    content_type: None,
                    retry_after: Some("15".into()),
                    body: None,
                })
            },
        ));
        assert_eq!(
            outcome,
            Outcome::Temporary {
                retry_after: Some(15_000.0)
            }
        );

        // Corrupt 200 Protobuf fails closed to Temporary without retrying Reload.
        let calls = RefCell::new(0usize);
        let outcome = resolve_now(fetch_public_with::<WorkList, _, _>(
            WireCodec::Protobuf,
            |_| {
                *calls.borrow_mut() += 1;
                async {
                    Some(RawPublicResponse {
                        status: 200,
                        content_type: Some(MEDIA_TYPE_PROTOBUF.into()),
                        retry_after: None,
                        body: Some(vec![0xff, 0xff]),
                    })
                }
            },
        ));
        assert_eq!(calls.into_inner(), 1);
        assert_eq!(outcome, Outcome::Temporary { retry_after: None });

        // Network/deadline failure -> Temporary in one attempt.
        let calls = RefCell::new(0usize);
        let outcome = resolve_now(fetch_public_with::<WorkList, _, _>(
            WireCodec::Protobuf,
            |_| {
                *calls.borrow_mut() += 1;
                async { None }
            },
        ));
        assert_eq!(calls.into_inner(), 1);
        assert_eq!(outcome, Outcome::Temporary { retry_after: None });
    }

    #[test]
    fn continuation_outcome_restarts_on_empty_or_removed_and_preserves_rejections() {
        let works: WorkList = serde_json::from_str(
            &std::fs::read_to_string(format!("{FIXTURES}/works.list.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            continuation_outcome(Outcome::Fresh(works.clone())),
            Ok(works)
        );
        let empty = WorkList {
            works: vec![],
            filters: WorkFilters {
                q: None,
                tags: vec![],
            },
            next_cursor: None,
        };
        assert_eq!(
            continuation_outcome(Outcome::Fresh(empty)),
            Err(LoadError::Invalid(Rejection::RestartCursor))
        );
        assert_eq!(
            continuation_outcome(Outcome::Removed),
            Err(LoadError::Invalid(Rejection::RestartCursor))
        );
        assert_eq!(
            continuation_outcome(Outcome::Rejected(Rejection::InvalidInput(InputField::Tag))),
            Err(LoadError::Invalid(Rejection::InvalidInput(InputField::Tag)))
        );
        assert_eq!(
            continuation_outcome(Outcome::Temporary {
                retry_after: Some(5_000.0)
            }),
            Err(LoadError::Unavailable)
        );
    }
}
