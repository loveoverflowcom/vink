//! Reusable HTTP Protobuf/JSON typed client wire layer for `vink-web`.
//!
//! Pure Rust so host unit tests and property tests verify representation negotiation,
//! `Content-Type`-driven decoding, `OperationMeta` parity and fail-closed refusal handling
//! without needing a browser runtime.

use prost::Message;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::contract::proto::common_pb;
use crate::contract::proto::operations::OperationMeta;
use crate::contract::{ApiError, ErrorEnvelope};

pub const MEDIA_TYPE_JSON: &str = "application/json";
pub const MEDIA_TYPE_PROTOBUF: &str = "application/protobuf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireCodec {
    Json,
    Protobuf,
}

impl WireCodec {
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    pub const fn accept_header(self) -> &'static str {
        match self {
            Self::Json => "application/json",
            // Allows an older JSON-only server to answer 200 JSON during rolling rollout,
            // while preferring binary Protobuf when the server supports it.
            Self::Protobuf => "application/protobuf, application/json;q=0.5",
        }
    }

    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Json => MEDIA_TYPE_JSON,
            Self::Protobuf => MEDIA_TYPE_PROTOBUF,
        }
    }

    pub fn from_content_type(raw: &str) -> Option<Self> {
        let essence = raw.split(';').next()?.trim();
        if essence.eq_ignore_ascii_case(MEDIA_TYPE_PROTOBUF) {
            Some(Self::Protobuf)
        } else if essence.eq_ignore_ascii_case(MEDIA_TYPE_JSON) {
            Some(Self::Json)
        } else {
            None
        }
    }
}

/// Resolves an explicit codec override (e.g. `<meta name="vink-api-codec" content="json">`)
/// before sending any request. Unknown or absent values retain `default`.
pub fn parse_codec_override(value: Option<&str>, default: WireCodec) -> WireCodec {
    match value.map(str::trim) {
        Some(v) if v.eq_ignore_ascii_case("json") => WireCodec::Json,
        Some(v) if v.eq_ignore_ascii_case("protobuf") => WireCodec::Protobuf,
        _ => default,
    }
}

/// A response type with a generated Protobuf binding (Epic #884). JSON stays its serde form.
pub trait WireDecode: DeserializeOwned + Sized {
    type Proto: Message + Default + TryInto<Self>;

    /// An auth receipt may bind a particular state to just one of the allowed success codes.
    #[cfg(any(test, feature = "browser"))]
    fn matches_status(&self, _status: u16) -> bool {
        true
    }
}

/// A request type with a generated Protobuf binding. `()` is the empty body of a read.
pub trait WireEncode: Serialize {
    type Proto: Message;
    fn to_proto(&self) -> Self::Proto;
}

impl WireEncode for () {
    type Proto = common_pb::Empty;
    fn to_proto(&self) -> Self::Proto {
        common_pb::Empty {}
    }
}

/// Encodes a request body in `codec`, without catalog limits (callers bound their own bodies).
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
pub fn encode_body<B: WireEncode>(codec: WireCodec, body: &B) -> Result<Vec<u8>, ApiError> {
    match codec {
        WireCodec::Json => serde_json::to_vec(body).map_err(|_| ApiError::Unexpected { status: 0 }),
        WireCodec::Protobuf => Ok(body.to_proto().encode_to_vec()),
    }
}

/// Binds a typed client call to its generated catalog metadata (`OperationMeta`).
#[derive(Debug, Clone, Copy)]
pub struct TypedCall {
    pub meta: &'static OperationMeta,
    pub codec: WireCodec,
}

impl TypedCall {
    pub const fn new(meta: &'static OperationMeta, codec: WireCodec) -> Self {
        Self { meta, codec }
    }

    pub fn build_path(&self, params: &[(&str, &str)], query: Option<&str>) -> String {
        let mut path = self.meta.path_template.to_owned();
        for (key, encoded_value) in params {
            path = path.replace(&format!("{{{key}}}"), encoded_value);
        }
        if let Some(q) = query
            && !q.is_empty()
        {
            path.push('?');
            path.push_str(q);
        }
        path
    }
}

/// Encodes a request body before transmission; returns `(Content-Type, bytes)`.
pub fn encode_request<J, P>(
    call: TypedCall,
    value: &J,
    to_proto: impl FnOnce(&J) -> P,
) -> Result<(&'static str, Vec<u8>), ApiError>
where
    J: Serialize,
    P: Message,
{
    let bytes = match call.codec {
        WireCodec::Json => {
            serde_json::to_vec(value).map_err(|_| ApiError::Unexpected { status: 0 })?
        }
        WireCodec::Protobuf => to_proto(value).encode_to_vec(),
    };
    if let Some(limit) = call.meta.max_request_bytes
        && bytes.len() > limit
    {
        return Err(ApiError::Invalid {
            field: Some("body".into()),
        });
    }
    Ok((call.codec.content_type(), bytes))
}

/// Decodes a response purely by its actual `Content-Type` header.
///
/// - A `2xx` response that cannot be decoded or uses an unrequested binary codec yields
///   `ApiError::Network` (ambiguous outcome: the caller reconciles by `command_id`/receipt and
///   never resends the mutation in another codec).
/// - A non-`2xx` response decodes `ErrorEnvelope` from either JSON or Protobuf when valid.
#[cfg_attr(not(test), allow(dead_code))]
pub fn decode_response<T, P>(
    requested: WireCodec,
    status: u16,
    content_type: Option<&str>,
    body: &[u8],
) -> Result<T, ApiError>
where
    T: DeserializeOwned,
    P: Message + Default + TryInto<T>,
{
    decode_response_with_error_code::<T, P>(requested, status, content_type, body)
        .map_err(|(err, _)| err)
}

/// Like [`decode_response`], also returning the decoded `error.code` for auth refusal reporting.
pub fn decode_response_with_error_code<T, P>(
    requested: WireCodec,
    status: u16,
    content_type: Option<&str>,
    body: &[u8],
) -> Result<T, (ApiError, Option<String>)>
where
    T: DeserializeOwned,
    P: Message + Default + TryInto<T>,
{
    let format = match content_type {
        // Missing Content-Type keeps historical JSON reading only for JSON-compatible answers.
        None => Some(WireCodec::Json),
        Some(raw) => WireCodec::from_content_type(raw),
    };
    if (200..300).contains(&status) {
        return match (format, requested) {
            (Some(WireCodec::Json), _) => {
                let text = std::str::from_utf8(body).map_err(|_| (ApiError::Network, None))?;
                crate::contract::decode_success(text).ok_or((ApiError::Network, None))
            }
            (Some(WireCodec::Protobuf), WireCodec::Protobuf) => {
                let msg = P::decode(body).map_err(|_| (ApiError::Network, None))?;
                msg.try_into().map_err(|_| (ApiError::Network, None))
            }
            _ => Err((ApiError::Network, None)),
        };
    }

    let envelope = match format {
        Some(WireCodec::Json) => serde_json::from_slice::<ErrorEnvelope>(body).ok(),
        Some(WireCodec::Protobuf) => common_pb::ErrorEnvelope::decode(body)
            .ok()
            .and_then(|pb| ErrorEnvelope::try_from(pb).ok()),
        None => None,
    };
    let code = envelope.as_ref().map(|e| e.error.code.clone());
    Err((ApiError::from_response(status, envelope), code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::follow::{
        FollowDirection, PublicRelationshipList, SetFollowRequest, SetFollowResponse,
    };
    use crate::contract::proto::follow_pb;
    use crate::contract::proto::operations::{
        PRODUCT_FOLLOW_PUBLIC_FOLLOWERS, PRODUCT_FOLLOW_SET_FOLLOW,
    };
    use proptest::prelude::*;

    #[test]
    fn typed_call_uses_catalog_generated_operation_metadata() {
        let followers = TypedCall::new(&PRODUCT_FOLLOW_PUBLIC_FOLLOWERS, WireCodec::Protobuf);
        assert_eq!(followers.meta.method, "GET");
        assert!(followers.meta.cacheable);
        assert_eq!(
            followers.build_path(&[("name", "an-may-27")], Some("cursor=c1")),
            "/api/v1/authors/an-may-27/followers?cursor=c1"
        );

        let set_follow = TypedCall::new(&PRODUCT_FOLLOW_SET_FOLLOW, WireCodec::Protobuf);
        assert_eq!(set_follow.meta.method, "PUT");
        assert!(!set_follow.meta.cacheable);
        assert_eq!(set_follow.meta.max_request_bytes, Some(4096));
        assert_eq!(
            set_follow.build_path(&[("name", "an-may-27")], None),
            "/api/v1/authors/an-may-27/relationship/me"
        );
    }

    #[test]
    fn codec_override_allows_pre_send_selection_and_rollback_to_json() {
        assert_eq!(
            parse_codec_override(None, WireCodec::Protobuf),
            WireCodec::Protobuf
        );
        assert_eq!(
            parse_codec_override(Some("json"), WireCodec::Protobuf),
            WireCodec::Json
        );
        assert_eq!(
            parse_codec_override(Some("protobuf"), WireCodec::Json),
            WireCodec::Protobuf
        );
        assert_eq!(
            parse_codec_override(Some("xml"), WireCodec::Protobuf),
            WireCodec::Protobuf
        );
    }

    #[test]
    fn decode_response_respects_actual_content_type_and_fails_closed_on_corrupt_success() {
        let json_list = include_bytes!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/author.relationship.list.public.json"
        );
        // Client requested Protobuf (with JSON fallback in Accept), older server answered JSON.
        let decoded: PublicRelationshipList =
            decode_response::<PublicRelationshipList, follow_pb::PublicRelationshipListResponse>(
                WireCodec::Protobuf,
                200,
                Some("application/json"),
                json_list,
            )
            .unwrap();
        assert!(matches!(
            decoded,
            PublicRelationshipList::Page {
                direction: FollowDirection::Followers,
                ..
            }
        ));

        // Corrupt 200 Protobuf body must produce ApiError::Network (triggers receipt reconciliation, never resends PUT).
        let err = decode_response::<SetFollowResponse, follow_pb::SetFollowResponse>(
            WireCodec::Protobuf,
            200,
            Some("application/protobuf"),
            &[0xff, 0xff, 0x00],
        )
        .unwrap_err();
        assert_eq!(err, ApiError::Network);

        // Unrequested Protobuf when client asked for JSON is rejected as ambiguous.
        let pb_bytes = follow_pb::SetFollowResponse {
            target_handle: "an-may-27".into(),
            outcome: follow_pb::SetFollowOutcome::Accepted as i32,
            following: true,
            mutual: false,
            pair_version: 1,
            accepted_order: 1,
            committed: None,
            relationships: None,
        }
        .encode_to_vec();
        let err = decode_response::<SetFollowResponse, follow_pb::SetFollowResponse>(
            WireCodec::Json,
            200,
            Some("application/protobuf"),
            &pb_bytes,
        )
        .unwrap_err();
        assert_eq!(err, ApiError::Network);

        // Definitive 415/406/413 errors never turn into Network.
        for status in [406u16, 413, 415] {
            let err = decode_response::<SetFollowResponse, follow_pb::SetFollowResponse>(
                WireCodec::Protobuf,
                status,
                Some("application/json"),
                br#"{"error":{"code":"unsupported_media_type","message":"bad"}}"#,
            )
            .unwrap_err();
            assert_eq!(err, ApiError::Unexpected { status });
        }

        // Oversized request is refused locally before sending.
        let huge = SetFollowRequest {
            command_id: "x".repeat(5000),
            expected_order: 0,
            following: true,
        };
        let call = TypedCall::new(&PRODUCT_FOLLOW_SET_FOLLOW, WireCodec::Protobuf);
        assert!(encode_request(call, &huge, |r| follow_pb::SetFollowRequest::from(r)).is_err());
    }

    #[test]
    fn consumer_decodes_all_golden_pb_fixtures_and_rejects_regression_vectors() {
        use std::fs;
        use std::path::Path;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../services/vink-app/contracts/http/v1/fixtures");
        let reg_dir = dir.join("proto-regression");

        let json_list: PublicRelationshipList = serde_json::from_slice(
            &fs::read(dir.join("author.relationship.list.public.json")).unwrap(),
        )
        .unwrap();
        let pb_list: PublicRelationshipList =
            decode_response::<PublicRelationshipList, follow_pb::PublicRelationshipListResponse>(
                WireCodec::Protobuf,
                200,
                Some(MEDIA_TYPE_PROTOBUF),
                &fs::read(dir.join("follow.public_followers.page.pb")).unwrap(),
            )
            .unwrap();
        assert_eq!(pb_list, json_list);

        let restart: PublicRelationshipList =
            decode_response::<PublicRelationshipList, follow_pb::PublicRelationshipListResponse>(
                WireCodec::Protobuf,
                200,
                Some(MEDIA_TYPE_PROTOBUF),
                &fs::read(dir.join("follow.public_followers.restart.pb")).unwrap(),
            )
            .unwrap();
        assert!(matches!(restart, PublicRelationshipList::Restart { .. }));

        let alias: PublicRelationshipList =
            decode_response::<PublicRelationshipList, follow_pb::PublicRelationshipListResponse>(
                WireCodec::Protobuf,
                200,
                Some(MEDIA_TYPE_PROTOBUF),
                &fs::read(dir.join("follow.public_followers.alias.pb")).unwrap(),
            )
            .unwrap();
        assert_eq!(
            alias,
            PublicRelationshipList::Alias {
                href: "/@an-moi".into()
            }
        );

        let json_set: SetFollowResponse =
            serde_json::from_slice(&fs::read(dir.join("author.relationship.set.json")).unwrap())
                .unwrap();
        let pb_set: SetFollowResponse =
            decode_response::<SetFollowResponse, follow_pb::SetFollowResponse>(
                WireCodec::Protobuf,
                200,
                Some(MEDIA_TYPE_PROTOBUF),
                &fs::read(dir.join("follow.set_follow.response.accepted.pb")).unwrap(),
            )
            .unwrap();
        assert_eq!(pb_set, json_set);

        let pb_replayed: SetFollowResponse =
            decode_response::<SetFollowResponse, follow_pb::SetFollowResponse>(
                WireCodec::Protobuf,
                200,
                Some(MEDIA_TYPE_PROTOBUF),
                &fs::read(dir.join("follow.set_follow.response.replayed.pb")).unwrap(),
            )
            .unwrap();
        assert_eq!(pb_replayed.outcome, "replayed");
        assert!(pb_replayed.committed.is_some());

        for (file, status, expected) in [
            (
                "error.follow_version_conflict.pb",
                409,
                ApiError::FollowConflict {
                    observed: crate::contract::follow::FollowObserved {
                        target_handle: "an-may-27".into(),
                        following: false,
                        mutual: false,
                        pair_version: 2,
                        accepted_order: 2,
                    },
                },
            ),
            ("error.follow_key_reused.pb", 422, ApiError::FollowKeyReused),
            ("error.self_follow.pb", 403, ApiError::SelfFollow),
            (
                "error.relationship_list_private.pb",
                403,
                ApiError::RelationshipListPrivate,
            ),
            ("error.profile_gone.pb", 410, ApiError::ProfileGone),
            (
                "error.unsupported_media_type.pb",
                415,
                ApiError::Unexpected { status: 415 },
            ),
            (
                "error.not_acceptable.pb",
                406,
                ApiError::Unexpected { status: 406 },
            ),
            (
                "error.payload_too_large.pb",
                413,
                ApiError::Unexpected { status: 413 },
            ),
        ] {
            let err = decode_response::<SetFollowResponse, follow_pb::SetFollowResponse>(
                WireCodec::Protobuf,
                status,
                Some(MEDIA_TYPE_PROTOBUF),
                &fs::read(dir.join(file)).unwrap(),
            )
            .unwrap_err();
            assert_eq!(err, expected, "{file}");
        }

        // Regression vectors fail closed on consumer decode.
        for bad in [
            "malformed.truncated_varint.pb",
            "malformed.invalid_utf8.pb",
            "malformed.unknown_enum_direction.pb",
            "malformed.empty_oneof_state.pb",
            "malformed.deep_nesting.pb",
        ] {
            let err = decode_response::<
                PublicRelationshipList,
                follow_pb::PublicRelationshipListResponse,
            >(
                WireCodec::Protobuf,
                200,
                Some(MEDIA_TYPE_PROTOBUF),
                &fs::read(reg_dir.join(bad)).unwrap(),
            )
            .unwrap_err();
            assert_eq!(err, ApiError::Network, "{bad}");
        }

        // Additive unknown field #99 is tolerated on the forward-compatible read path.
        let additive =
            decode_response::<PublicRelationshipList, follow_pb::PublicRelationshipListResponse>(
                WireCodec::Protobuf,
                200,
                Some(MEDIA_TYPE_PROTOBUF),
                &fs::read(reg_dir.join("compat.additive_unknown_field_99.pb")).unwrap(),
            )
            .unwrap();
        assert_eq!(additive, json_list);
    }

    proptest! {
        #[test]
        fn decoders_never_panic_on_arbitrary_bytes(
            bytes in prop::collection::vec(any::<u8>(), 0..=4096),
            status in prop_oneof![Just(200u16), Just(403), Just(406), Just(409), Just(415), Just(422), Just(503)],
            is_proto in any::<bool>(),
        ) {
            let ct = if is_proto { Some("application/protobuf") } else { Some("application/json") };
            let _ = decode_response::<PublicRelationshipList, follow_pb::PublicRelationshipListResponse>(
                WireCodec::Protobuf,
                status,
                ct,
                &bytes,
            );
            let _ = decode_response::<SetFollowResponse, follow_pb::SetFollowResponse>(
                WireCodec::Protobuf,
                status,
                ct,
                &bytes,
            );
        }
    }
}
