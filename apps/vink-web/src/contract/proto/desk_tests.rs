//! Caller side of the Epic #884 PR 04 fixtures: the Web decodes each provider `.pb` into the same
//! value as its JSON twin, encodes its requests into the provider's bytes, and reads every typed
//! refusal (including the tag conflict's stored tags) identically in both codecs.

use std::fmt::Debug;
use std::path::PathBuf;

use prost::Message;
use serde::de::DeserializeOwned;

use super::*;
use crate::contract::ApiError;
use crate::contract::wire::{
    MEDIA_TYPE_PROTOBUF, WireCodec, WireDecode, WireEncode, decode_response,
};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../services/vink-app/contracts/http/v1/fixtures")
}

fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn json<T: DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&bytes(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn pb<T: WireDecode>(name: &str) -> T {
    decode_response::<T, T::Proto>(
        WireCodec::Protobuf,
        200,
        Some(MEDIA_TYPE_PROTOBUF),
        &bytes(name),
    )
    .unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

/// The `.pb` and `.json` fixtures of one stem decode into one value.
fn twin<T: WireDecode + PartialEq + Debug>(stem: &str) -> T {
    let from_pb = pb::<T>(&format!("{stem}.pb"));
    assert_eq!(from_pb, json::<T>(&format!("{stem}.json")), "{stem}");
    from_pb
}

fn encodes<B: WireEncode>(name: &str, body: &B) {
    assert_eq!(
        body.to_proto().encode_to_vec(),
        bytes(name),
        "{name}: the Web encodes what the provider decodes"
    );
}

fn refusal(name: &str, status: u16) -> ApiError {
    decode_response::<crate::contract::Draft, writing_pb::Draft>(
        WireCodec::Protobuf,
        status,
        Some(MEDIA_TYPE_PROTOBUF),
        &bytes(name),
    )
    .unwrap_err()
}

fn json_refusal(name: &str, status: u16) -> ApiError {
    ApiError::from_response(status, Some(json(name)))
}

#[test]
fn image_commands_match_the_provider() {
    use crate::contract::{DraftImage, DraftImageState, ReserveDraftImageRequest};
    let request: ReserveDraftImageRequest = json("draft.image.reserve.request.json");
    encodes("draft.image.reserve.request.pb", &request);
    let awaiting: DraftImage = twin("draft.image.awaiting");
    let ready: DraftImage = twin("draft.image.ready");
    assert_eq!(awaiting.state, DraftImageState::AwaitingBytes);
    assert_eq!(ready.state, DraftImageState::Ready);
    assert_eq!(ready.asset_id, awaiting.asset_id);
}

#[test]
fn draft_reads_and_writes_match_the_provider() {
    use crate::contract::{
        CreateDraftRequest, DocumentFormatDto, Draft, DraftList, SaveDraftRequest, SavedDraft,
    };
    let draft: Draft = twin("draft.get");
    // Blank lines and stanza indentation are the exact source text (AC-02).
    assert!(draft.document.source.contains("\n\n\n&#32;"));
    let _: DraftList = twin("drafts.page");
    let _: SavedDraft = twin("draft.save.response");
    // #1216/#1220: a draft that links images keeps its exact source and the facts a reader places
    // them by; a save names the images it linked; a refused reference keeps the text in the editor.
    let draft: Draft = twin("draft.get.images");
    assert!(draft.document.source.contains("](vink-media:"));
    let linked = &draft.images[0];
    let facts = linked.image.as_ref().expect("a linked image is ready");
    assert!(facts.width > 0 && facts.height > 0);
    let saved: SavedDraft = twin("draft.save.images.response");
    assert!(saved.image_ids.contains(&linked.asset_id));
    for stem in [
        "error.image_reference_unusable",
        "error.images_not_reviewable",
    ] {
        let refused = refusal(&format!("{stem}.pb"), 422);
        assert_eq!(
            refused,
            json_refusal(&format!("{stem}.json"), 422),
            "{stem}"
        );
        match refused {
            ApiError::ImagesUnusable { asset_ids } => {
                assert!(!asset_ids.is_empty(), "{stem} names the refused images")
            }
            other => assert_eq!(other, ApiError::Invalid { field: None }, "{stem}"),
        }
    }
    let request: SaveDraftRequest = json("draft.save.request.json");
    encodes("draft.save.request.pb", &request);
    encodes(
        "draft.create.request.pb",
        &json::<CreateDraftRequest>("draft.create.request.json"),
    );
    // NFC and NFD Vietnamese, blank lines and indentation survive byte for byte.
    let source = "Phố cũ mưa giăng,\n\n\n    Mưa\u{0300} rơi \u{1EF9} — e\u{0301}m.\n";
    encodes(
        "draft.save.unicode.request.pb",
        &SaveDraftRequest {
            expected_version: 7,
            title: None,
            document: crate::contract::DocumentDto {
                format: DocumentFormatDto::Markdown,
                source: source.into(),
            },
        },
    );
    // An unknown format fails closed, like JSON: never guessed as `default`.
    let unknown = writing_pb::Draft {
        document: Some(writing_pb::Document {
            format: "asciidoc".into(),
            source: String::new(),
        }),
        ..writing_pb::Draft::decode(bytes("draft.get.pb").as_slice()).unwrap()
    };
    assert_eq!(
        decode_response::<Draft, writing_pb::Draft>(
            WireCodec::Protobuf,
            200,
            Some(MEDIA_TYPE_PROTOBUF),
            &unknown.encode_to_vec(),
        ),
        Err(ApiError::Network)
    );
}

#[test]
fn author_works_keep_every_summary_field() {
    use crate::contract::author_works::AuthorWorkList;
    for stem in [
        "author.works.page",
        "author.works.views",
        "author.works.views-not-started",
    ] {
        let _: AuthorWorkList = twin(stem);
    }
}

#[test]
fn author_works_review_context_presence_across_codecs_and_legacy_bytes() {
    use crate::contract::author_works::AuthorWorkList;

    let decode_pb = |raw: &[u8]| -> AuthorWorkList {
        decode_response::<AuthorWorkList, writing_pb::AuthorWorkList>(
            WireCodec::Protobuf,
            200,
            Some(MEDIA_TYPE_PROTOBUF),
            raw,
        )
        .unwrap_or_else(|e| panic!("AuthorWorkList decode failed: {e:?}"))
    };
    let review_ctx = |list: &AuthorWorkList, idx: usize| {
        list.works[idx]
            .publication
            .as_ref()
            .unwrap()
            .has_review_context
    };

    // 1. Current JSON/PB twins distinguish confirmed true, confirmed false, and JSON-omitted None.
    let views_pb = decode_pb(&bytes("author.works.views.pb"));
    let views_json: AuthorWorkList = json("author.works.views.json");
    assert_eq!(views_pb, views_json);
    assert_eq!(review_ctx(&views_pb, 0), Some(true));
    assert!(views_pb.works[0].shows_review_action());
    assert_eq!(review_ctx(&views_pb, 4), Some(false));
    assert!(!views_pb.works[4].shows_review_action());

    let mut omitted_json_val: serde_json::Value = json("author.works.views.json");
    omitted_json_val["works"][4]["publication"]
        .as_object_mut()
        .unwrap()
        .remove("has_review_context");
    let omitted_json: AuthorWorkList = serde_json::from_value(omitted_json_val).unwrap();
    assert_eq!(review_ctx(&omitted_json, 4), None);
    assert!(omitted_json.works[4].shows_review_action());

    // 2. Pinned legacy Protobuf bytes (develop@328aa093079a81b0690f534e964043ac94ebe251,
    //    before additive tag 12): legacy `true` stays `Some(true)`, while legacy `false`/absent
    //    cannot be told apart and falls back conservatively to `None` (keeping review reachable).
    let legacy_pb = decode_pb(&bytes("author.works.views.legacy.pb"));
    assert_eq!(review_ctx(&legacy_pb, 0), Some(true));
    assert!(legacy_pb.works[0].shows_review_action());
    assert_eq!(review_ctx(&legacy_pb, 4), None);
    assert!(legacy_pb.works[4].shows_review_action());

    // 3. Explicit `review_context_present = Some(false)` vs absent on the wire.
    let base_pb =
        writing_pb::AuthorWorkList::decode(bytes("author.works.views.pb").as_slice()).unwrap();
    let draft_card = base_pb.works[4].clone();
    let draft_pub = draft_card.publication.as_ref().unwrap();
    assert!(!draft_pub.has_review_context);
    assert_eq!(draft_pub.review_context_present, Some(false));

    let mut absent_pub = draft_pub.clone();
    absent_pub.review_context_present = None;
    let explicit_bytes = draft_pub.encode_to_vec();
    let absent_bytes = absent_pub.encode_to_vec();
    assert_ne!(explicit_bytes, absent_bytes);
    // Tag 12, wire type 0 (varint) => (12 << 3) | 0 = 0x60; value false => 0x00.
    assert!(explicit_bytes.ends_with(&[0x60, 0x00]));

    let wrap_pub = |pub_msg: writing_pb::PublicationSummary| -> Vec<u8> {
        let mut card = draft_card.clone();
        card.publication = Some(pub_msg);
        writing_pb::AuthorWorkList {
            works: vec![card],
            next_cursor: None,
            tab_counts: None,
        }
        .encode_to_vec()
    };

    let explicit_decoded = decode_pb(&wrap_pub(draft_pub.clone()));
    assert_eq!(review_ctx(&explicit_decoded, 0), Some(false));
    assert!(!explicit_decoded.works[0].shows_review_action());

    let absent_decoded = decode_pb(&wrap_pub(absent_pub));
    assert_eq!(review_ctx(&absent_decoded, 0), None);
    assert!(absent_decoded.works[0].shows_review_action());

    // 4. Deterministic precedence when tag 12 and tag 9 disagree + unknown trailing field tolerance.
    let prefer_explicit_false = decode_pb(&wrap_pub(writing_pb::PublicationSummary {
        has_review_context: true,
        review_context_present: Some(false),
        ..draft_pub.clone()
    }));
    assert_eq!(review_ctx(&prefer_explicit_false, 0), Some(false));
    assert!(!prefer_explicit_false.works[0].shows_review_action());

    let prefer_explicit_true = decode_pb(&wrap_pub(writing_pb::PublicationSummary {
        has_review_context: false,
        review_context_present: Some(true),
        ..draft_pub.clone()
    }));
    assert_eq!(review_ctx(&prefer_explicit_true, 0), Some(true));
    assert!(prefer_explicit_true.works[0].shows_review_action());

    // Append unknown field tag 99, wire type 0 (varint) = (99 << 3) | 0 = 792 -> [0x98, 0x06, 0x01]
    // to `PublicationSummary` (field 5 on AuthorWorkCard, field 1 on AuthorWorkList).
    let mut pub_with_unknown = explicit_bytes;
    pub_with_unknown.extend_from_slice(&[0x98, 0x06, 0x01]);
    let mut card_with_unknown = draft_card.clone();
    card_with_unknown.publication = None;
    let mut card_bytes = card_with_unknown.encode_to_vec();
    card_bytes.push((5 << 3) | 2);
    prost::encode_length_delimiter(pub_with_unknown.len(), &mut card_bytes).unwrap();
    card_bytes.extend_from_slice(&pub_with_unknown);
    let mut list_bytes = Vec::new();
    list_bytes.push((1 << 3) | 2);
    prost::encode_length_delimiter(card_bytes.len(), &mut list_bytes).unwrap();
    list_bytes.extend_from_slice(&card_bytes);
    let with_unknown = decode_pb(&list_bytes);
    assert_eq!(review_ctx(&with_unknown, 0), Some(false));
    assert!(!with_unknown.works[0].shows_review_action());

    // 5. Old decoder compatibility and expected lossy new -> old -> new roundtrip.
    #[derive(Clone, PartialEq, ::prost::Message)]
    struct LegacyPublicationSummary {
        #[prost(string, tag = "1")]
        audience: String,
        #[prost(string, tag = "2")]
        lifecycle: String,
        #[prost(int64, tag = "3")]
        generation: i64,
        #[prost(string, optional, tag = "4")]
        intent_revision_id: Option<String>,
        #[prost(string, optional, tag = "5")]
        intent_moderation: Option<String>,
        #[prost(string, optional, tag = "6")]
        latest_revision_id: Option<String>,
        #[prost(string, optional, tag = "7")]
        latest_moderation: Option<String>,
        #[prost(bool, tag = "8")]
        review_withdrawn: bool,
        #[prost(bool, tag = "9")]
        has_review_context: bool,
        #[prost(bool, optional, tag = "10")]
        has_draft_changes: Option<bool>,
        #[prost(message, optional, tag = "11")]
        current_public: Option<writing_pb::CurrentPublicSummary>,
    }
    #[derive(Clone, PartialEq, ::prost::Message)]
    struct LegacyAuthorWorkCard {
        #[prost(string, tag = "1")]
        work_id: String,
        #[prost(string, tag = "2")]
        title: String,
        #[prost(int64, optional, tag = "3")]
        draft_version: Option<i64>,
        #[prost(string, tag = "4")]
        updated_at_rfc3339: String,
        #[prost(message, optional, tag = "5")]
        publication: Option<LegacyPublicationSummary>,
        #[prost(message, optional, tag = "6")]
        views: Option<writing_pb::WorkViews>,
    }
    #[derive(Clone, PartialEq, ::prost::Message)]
    struct LegacyAuthorWorkList {
        #[prost(message, repeated, tag = "1")]
        works: Vec<LegacyAuthorWorkCard>,
        #[prost(string, optional, tag = "2")]
        next_cursor: Option<String>,
    }

    let old_decoded = LegacyAuthorWorkList::decode(bytes("author.works.views.pb").as_slice())
        .expect("old decoder ignores additive tag 12");
    assert!(
        old_decoded.works[0]
            .publication
            .as_ref()
            .unwrap()
            .has_review_context
    );
    assert!(
        !old_decoded.works[4]
            .publication
            .as_ref()
            .unwrap()
            .has_review_context
    );

    // Re-encoding through the old client strips tag 12; the new decoder treats legacy `false`
    // conservatively as `None` (does not claim full 3-state parity across an old hop).
    let roundtripped = decode_pb(&old_decoded.encode_to_vec());
    assert_eq!(review_ctx(&roundtripped, 0), Some(true));
    assert_eq!(review_ctx(&roundtripped, 4), None);
    assert!(roundtripped.works[4].shows_review_action());
}

#[test]
fn tag_reads_writes_and_refusals_match_the_provider() {
    use crate::contract::{
        DraftTags, SaveDraftTagsRequest, SavedDraftTags, StoredTags, TagList, TagResolution,
        TagSuggestions,
    };
    let _: TagList = twin("tags.list");
    let branch: TagList = twin("tags.list.children");
    assert!(branch.parent.is_some() && branch.next_cursor.is_some());
    let _: TagSuggestions = twin("tags.suggestions");
    for stem in [
        "tag.resolve.child",
        "tag.resolve.redirect",
        "tag.resolve.retired",
    ] {
        let _: TagResolution = twin(stem);
    }
    let draft: DraftTags = twin("draft.tags.get");
    assert_eq!(draft.themes[1].status, "retired");
    let _: SavedDraftTags = twin("draft.tags.put.response");
    let request: SaveDraftTagsRequest = json("draft.tags.put.request.json");
    encodes("draft.tags.put.request.pb", &request);
    // A cleared form is explicit; an empty theme list is the same clear JSON sends.
    let cleared = SaveDraftTagsRequest {
        expected_version: 4,
        form: None,
        themes: vec![],
    }
    .to_proto();
    assert_eq!(
        cleared.form_choice,
        Some(tags_pb::save_draft_tags_request::FormChoice::FormClear(
            true
        ))
    );

    // The conflict carries the stored tags in both codecs, so a lost acknowledgement reconciles.
    let conflict = refusal("error.tag_version_conflict.pb", 409);
    assert_eq!(
        conflict,
        json_refusal("error.tag_version_conflict.json", 409)
    );
    assert!(matches!(
        conflict,
        ApiError::TagConflict {
            current_version: 5,
            stored: StoredTags { ref themes, .. },
        } if themes.len() == 2
    ));
    for (stem, status) in [
        ("error.unknown_tag", 422),
        ("error.tag_retired", 409),
        ("error.wrong_facet", 422),
        ("error.too_many_themes", 422),
    ] {
        assert_eq!(
            refusal(&format!("{stem}.pb"), status),
            json_refusal(&format!("{stem}.json"), status),
            "{stem}"
        );
    }
}

#[test]
fn reader_images_are_additive_for_old_and_new_readers() {
    use crate::contract::ReaderResponse;
    let ReaderResponse::Published(current) = twin("reader.images") else {
        panic!("published")
    };
    assert_eq!(current.images[0].image.as_ref().unwrap().height, 1754);
    // Decode with just the original Reader and Publication fields a text client used.
    #[derive(prost::Message)]
    struct OldReader {
        #[prost(message, optional, tag = "1")]
        published: Option<OldPublication>,
    }
    #[derive(prost::Message)]
    struct OldPublication {
        #[prost(string, tag = "3")]
        title: String,
        #[prost(message, optional, tag = "7")]
        document: Option<writing_pb::Document>,
    }
    #[derive(serde::Deserialize)]
    struct OldJson {
        status: String,
        title: String,
        document: crate::contract::DocumentDto,
    }
    let old_json: OldJson = json("reader.images.json");
    let old_pb = OldReader::decode(bytes("reader.images.pb").as_slice())
        .unwrap()
        .published
        .unwrap();
    assert_eq!(old_json.status, "published");
    assert_eq!(old_json.title, current.title);
    assert_eq!(old_pb.title, current.title);
    assert_eq!(old_json.document, current.document);
    assert_eq!(old_pb.document.unwrap().source, current.document.source);
    let ReaderResponse::Published(old) = pb::<ReaderResponse>("reader.published.pb") else {
        panic!("legacy")
    };
    assert!(old.images.is_empty());
}

#[test]
fn publication_reads_match_the_provider() {
    use crate::contract::{Publication, ReaderResponse};
    let _: Publication = twin("publication.get");
    let children: Publication = twin("publication.children");
    assert!(!children.child_tags.is_empty());
    let hidden: ReaderResponse = twin("reader.hidden");
    assert!(matches!(hidden, ReaderResponse::Hidden { .. }));
    let ReaderResponse::Published(work) = pb::<ReaderResponse>("reader.published.pb") else {
        panic!("published");
    };
    assert_eq!(
        work.document.source,
        "# Mưa trên phố cũ\n\nPhố cũ mưa giăng sợi mỏng,\nmái ngói rêu xanh.\n\nThơ.\n"
    );
    assert!(work.author.as_ref().is_some_and(|a| a.is_linked()));
    assert!(matches!(
        pb::<ReaderResponse>("reader.review_withdrawn.pb"),
        ReaderResponse::ReviewWithdrawn { ref author_name, .. } if author_name == "Nhật Ánh"
    ));
    assert!(matches!(
        pb::<ReaderResponse>("reader.author_deleted.pb"),
        ReaderResponse::AuthorDeleted { .. }
    ));
    // A reader answer without a status is unreadable, never an empty publication.
    assert_eq!(
        decode_response::<ReaderResponse, publication_pb::ReaderResponse>(
            WireCodec::Protobuf,
            200,
            Some(MEDIA_TYPE_PROTOBUF),
            &[],
        ),
        Err(ApiError::Network)
    );
    assert_eq!(
        refusal("error.not_found.pb", 404),
        json_refusal("error.not_found.json", 404)
    );
}

#[test]
fn reader_account_kind_distinguishes_absence_and_unknown_values_in_both_codecs() {
    use crate::contract::ReaderResponse;
    // AC-03 / AC-05 / AC-06: absent stays None, "bot" decodes as Bot, unknown values never become Member.
    assert!(matches!(
        pb::<ReaderResponse>("reader.review_withdrawn.pb"),
        ReaderResponse::ReviewWithdrawn {
            account_kind: None,
            ..
        }
    ));
    for (raw, expected) in [
        (None, None),
        (Some("bot"), Some(crate::contract::AccountKind::Bot)),
        (Some("member"), Some(crate::contract::AccountKind::Member)),
        (
            Some("future_agent"),
            Some(crate::contract::AccountKind::Unknown),
        ),
        (Some(""), Some(crate::contract::AccountKind::Unknown)),
    ] {
        let mut json_author = serde_json::json!({
            "pen_name": "Gợi Chuyện",
            "handle": "goi-chuyen-bot1",
            "href": "/@goi-chuyen-bot1",
        });
        if let Some(value) = raw {
            json_author["account_kind"] = serde_json::Value::String(value.to_owned());
        }
        let decoded_ref: crate::contract::PublicAuthorRef =
            serde_json::from_value(json_author.clone()).unwrap();
        assert_eq!(decoded_ref.account_kind, expected, "json ref {raw:?}");

        let pb_ref = common_pb::PublicAuthorRef {
            pen_name: "Gợi Chuyện".into(),
            handle: "goi-chuyen-bot1".into(),
            href: "/@goi-chuyen-bot1".into(),
            avatar: None,
            is_moderator: None,
            account_kind: raw.map(str::to_owned),
        };
        assert_eq!(
            crate::contract::PublicAuthorRef::from(pb_ref).account_kind,
            expected,
            "pb ref {raw:?}"
        );

        let withdrawn_pb = publication_pb::ReaderResponse {
            status: Some(publication_pb::reader_response::Status::ReviewWithdrawn(
                publication_pb::ReaderReviewWithdrawn {
                    work_id: "33333333-3333-4333-8333-333333333333".into(),
                    author_name: "Gợi Chuyện".into(),
                    account_kind: raw.map(str::to_owned),
                },
            )),
        }
        .encode_to_vec();
        let ReaderResponse::ReviewWithdrawn { account_kind, .. } =
            decode_response::<ReaderResponse, publication_pb::ReaderResponse>(
                WireCodec::Protobuf,
                200,
                Some(MEDIA_TYPE_PROTOBUF),
                &withdrawn_pb,
            )
            .unwrap()
        else {
            panic!("expected review_withdrawn");
        };
        assert_eq!(account_kind, expected, "pb withdrawn {raw:?}");
        let mut withdrawn_json = serde_json::json!({
            "status": "review_withdrawn",
            "work_id": "33333333-3333-4333-8333-333333333333",
            "author_name": "Gợi Chuyện",
        });
        if let Some(value) = raw {
            withdrawn_json["account_kind"] = serde_json::Value::String(value.to_owned());
        }
        let ReaderResponse::ReviewWithdrawn { account_kind, .. } =
            serde_json::from_value(withdrawn_json).unwrap()
        else {
            panic!("expected review_withdrawn");
        };
        assert_eq!(account_kind, expected, "json withdrawn {raw:?}");

        let unavailable_pb = common_pb::AuthorProjection {
            kind: Some(common_pb::author_projection::Kind::Unavailable(
                common_pb::AuthorLabel {
                    label: "Gợi Chuyện".into(),
                    account_kind: raw.map(str::to_owned),
                },
            )),
        };
        let crate::contract::AuthorProjection::Unavailable { account_kind, .. } =
            crate::contract::AuthorProjection::from(unavailable_pb)
        else {
            panic!("expected unavailable");
        };
        assert_eq!(account_kind, expected, "pb unavailable {raw:?}");
    }
    // Old-shape Web decoder (cached bundle without account_kind) reads new bot JSON cleanly.
    #[derive(serde::Deserialize)]
    struct OldPublicAuthorRef {
        pen_name: String,
        handle: String,
    }
    let old: OldPublicAuthorRef = serde_json::from_value(serde_json::json!({
        "pen_name": "Gợi Chuyện",
        "handle": "goi-chuyen-bot1",
        "href": "/@goi-chuyen-bot1",
        "account_kind": "bot",
    }))
    .unwrap();
    assert_eq!(
        (old.pen_name.as_str(), old.handle.as_str()),
        ("Gợi Chuyện", "goi-chuyen-bot1")
    );
}

#[test]
fn rejection_kinds_reach_the_author_in_both_codecs() {
    use crate::contract::moderation::AuthorWorkReview;
    use crate::contract::proto::common_pb::WorkRejectionKind as Wire;
    use crate::contract::publication::WorkRejectionKind as Kind;
    let mut pb =
        publication_pb::AuthorWorkReview::decode(bytes("publication.review.pb").as_slice())
            .unwrap();
    let mut json: serde_json::Value = json("publication.review.json");
    assert_eq!(pb.decisions[0].reason_kind, None);
    for (name, tag, expected) in [
        ("editorial", Wire::Editorial as i32, Kind::Editorial),
        ("policy", Wire::Policy as i32, Kind::Policy),
        ("future", 93, Kind::Unknown),
    ] {
        json["decisions"][0]["reason_kind"] = name.into();
        json["state"]["revisions"][0]["reason_kind"] = name.into();
        pb.decisions[0].reason_kind = Some(tag);
        pb.state.as_mut().unwrap().revisions[0].reason_kind = Some(tag);
        let from_json: AuthorWorkReview = serde_json::from_value(json.clone()).unwrap();
        for review in [from_json, AuthorWorkReview::try_from(pb.clone()).unwrap()] {
            assert_eq!(review.decisions[0].reason_kind, Some(expected));
            assert_eq!(review.state.revisions[0].reason_kind, Some(expected));
        }
    }
}

#[test]
fn publication_commands_state_and_review_match_the_provider() {
    use crate::contract::moderation::{AuthorWorkReview, FileAppealRequest, Filed};
    use crate::contract::publication::{
        AuthorPublicationState, CaptureSnapshotRequest, CapturedSnapshot, RequestPublicReceipt,
        RequestPublicRequest, SetPrivateReceipt, SetPrivateRequest,
    };
    for stem in [
        "publication.state.private",
        "publication.state.public_r1_pending_r2",
        "publication.state.public_rejected",
    ] {
        let _: AuthorPublicationState = twin(stem);
    }
    let review: AuthorWorkReview = pb("publication.review.pb");
    let json_review: AuthorWorkReview = json("publication.review.json");
    assert_eq!(review.state, json_review.state);
    assert_eq!(review.appeals, json_review.appeals);
    assert_eq!(review.decisions.len(), json_review.decisions.len());
    for (a, b) in review.decisions.iter().zip(&json_review.decisions) {
        assert_eq!(
            (
                &a.revision_id,
                a.decision_version,
                a.outcome,
                a.is_current,
                a.action_required,
                a.can_appeal,
                &a.reason,
                &a.reason_message,
                &a.reason_code,
                &a.decided_at
            ),
            (
                &b.revision_id,
                b.decision_version,
                b.outcome,
                b.is_current,
                b.action_required,
                b.can_appeal,
                &b.reason,
                &b.reason_message,
                &b.reason_code,
                &b.decided_at
            )
        );
        assert_eq!((a.decided_by, &a.reviewer), (b.decided_by, &b.reviewer));
        assert!(a.decided_by.is_some());
    }

    encodes(
        "snapshot.capture.request.pb",
        &json::<CaptureSnapshotRequest>("snapshot.capture.request.json"),
    );
    let _: CapturedSnapshot = twin("snapshot.capture.response");
    encodes(
        "publication.request_public.request.pb",
        &json::<RequestPublicRequest>("publication.request_public.request.json"),
    );
    let first: RequestPublicReceipt = twin("publication.request_public.response");
    let replay: RequestPublicReceipt = twin("publication.request_public.response.replayed");
    assert!(first.ticket_id.is_some() && replay.replayed && replay.ticket_id.is_none());
    for stem in ["publication.set_private", "publication.delete"] {
        encodes(
            &format!("{stem}.request.pb"),
            &json::<SetPrivateRequest>(&format!("{stem}.request.json")),
        );
        let _: SetPrivateReceipt = twin(&format!("{stem}.response"));
    }
    let _: SetPrivateReceipt = twin("publication.delete.response.replayed");
    // PUB-SUBMITTED-READ-01 (#1002): the author's submitted revision reads the same in both codecs.
    let submitted: crate::contract::publication::SubmittedRevision =
        twin("publication.submitted_revision");
    assert!(submitted.document.source.contains("Phố cũ"));

    encodes(
        "appeal.file.request.pb",
        &FileAppealRequest {
            expected_decision_version: 2,
            author_reason: Some("Xin xem lại đoạn đã gửi.".into()),
        },
    );
    let filed: Filed = pb("appeal.filed.pb");
    assert_eq!(
        filed.appeal,
        json::<crate::contract::moderation::Appeal>("appeal.open.json")
    );
    assert!(!filed.replayed);
    let own = publication_pb::OwnAppeals::decode(bytes("appeal.own.pb").as_slice()).unwrap();
    assert_eq!(
        crate::contract::moderation::Appeal::from(own.appeals[0].clone()),
        filed.appeal
    );

    for (stem, status) in [
        ("error.snapshot_draft_conflict", 409),
        ("error.snapshot_metadata_conflict", 409),
        ("error.generation_conflict", 409),
        ("error.revision_rejected", 409),
        ("error.unknown_revision", 404),
        ("error.work_unavailable", 409),
        ("error.submission_validation_failed", 422),
        ("error.publication_key_reused", 422),
        ("error.version_conflict", 409),
    ] {
        assert_eq!(
            refusal(&format!("{stem}.pb"), status),
            json_refusal(&format!("{stem}.json"), status),
            "{stem}"
        );
    }
}

#[test]
fn saved_works_match_the_provider() {
    use crate::contract::{SavedWorkRow, SavedWorkState, SavedWorksPage};
    let state: SavedWorkState = twin("saved-work.state");
    assert!(state.saved);
    let page: SavedWorksPage = twin("saved-works.page");
    assert!(matches!(&page.items[0],
        SavedWorkRow::Readable { published_at: Some(at), .. } if at == "2026-11-20T07:30:00Z"));
    assert!(matches!(&page.items[0],
        SavedWorkRow::Readable { excerpt: Some(text), .. } if text == "Mưa rơi nhẹ qua phố cũ."));
    for (stem, status) in [
        ("error.saved-work-conflict", 409),
        ("error.saved-works-limit", 409),
    ] {
        let json_error = json_refusal(&format!("{stem}.json"), status);
        assert_eq!(refusal(&format!("{stem}.pb"), status), json_error, "{stem}");
    }
}

#[test]
fn collections_match_the_provider() {
    use crate::contract::collections::{
        Audience, Command, Listing, MemberStatus, Metadata, OwnerCollection, OwnerListing, Page,
        PublicCollection, ReadingContext, Receipt,
    };
    let _: PublicCollection = twin("collections.public-page");
    let owner: Page<OwnerListing> = pb("collections.owner-list.pb");
    assert_eq!(owner.next_cursor.as_deref(), Some("c1"));
    let mut wire =
        collections_pb::SummaryPage::decode(bytes("collections.owner-list.pb").as_slice()).unwrap();
    for expected in [Some(0), None] {
        wire.items[0].member_count = expected;
        let page = Page::<OwnerListing>::try_from(wire.clone()).unwrap();
        assert_eq!(page.items[0].member_count, expected.map(|n| n as usize));
    }
    let detail: OwnerCollection = pb("collections.owner-detail.pb");
    assert_eq!(detail.audience, Audience::Public);
    assert_eq!(owner.items[0].member_count, Some(detail.members.len()));
    assert_eq!(detail.members[1].title, None);
    assert_eq!(detail.members[0].status, Some(MemberStatus::Pending));
    assert_eq!(detail.members[1].status, None);
    // A legacy server omits the field and a newer one may name a state this page lacks.
    let mut wire =
        collections_pb::OwnerCollection::decode(bytes("collections.owner-detail.pb").as_slice())
            .unwrap();
    for (sent, expected) in [
        (None, None),
        (Some("later".to_owned()), Some(MemberStatus::Unknown)),
    ] {
        wire.members[0].status = sent;
        let detail = OwnerCollection::try_from(wire.clone()).unwrap();
        assert_eq!(detail.members[0].status, expected);
    }
    let listing: Page<Listing> = pb("collections.listing-page.pb");
    assert_eq!(listing.items[0].readable_count, 1);
    let context: Option<ReadingContext> = pb("collections.context.pb");
    assert_eq!(
        context.map(|c| (c.position, c.readable_count)),
        Some((2, 3))
    );
    // JSON `null` is the empty message.
    assert_eq!(
        decode_response::<Option<ReadingContext>, collections_pb::ReadingContextResponse>(
            WireCodec::Protobuf,
            200,
            Some(MEDIA_TYPE_PROTOBUF),
            &[],
        ),
        Ok(None)
    );
    let receipt: Receipt = pb("collections.receipt.pb");
    assert!(receipt.applied);
    encodes(
        "collections.create.request.pb",
        &Metadata {
            name: "Vệt mưa".into(),
            description: Some("Những bài viết về mưa.".into()),
        },
    );
    encodes(
        "collections.command.reorder.pb",
        &Command::Reorder {
            expected_order_version: 3,
            work_ids: vec![
                "33333333-3333-4333-8333-333333333333".into(),
                "44444444-4444-4444-8444-444444444444".into(),
            ],
        },
    );
    encodes(
        "collections.command.set_audience.pb",
        &Command::SetAudience {
            expected_metadata_version: 2,
            audience: Audience::Public,
        },
    );
    encodes(
        "collections.command.edit.pb",
        &Command::Edit {
            expected_metadata_version: 2,
            expected_audience: Audience::Public,
            metadata: Metadata {
                name: "Vệt mưa".into(),
                description: Some("Những bài viết về mưa.".into()),
            },
        },
    );
}

#[test]
fn recent_reads_match_the_provider() {
    let page = twin::<crate::contract::RecentReads>("recent-reads");
    let visit = json::<crate::contract::RecordRead>("record-read.json");
    encodes("record-read.pb", &visit);
    assert_eq!(page.items[0].work_id, visit.work_id);
    assert_eq!(
        page.items[0].excerpt.as_deref(),
        Some("Mưa rơi nhẹ qua phố cũ.")
    );
    assert_eq!(
        refusal("error.unauthenticated.pb", 401),
        ApiError::Unauthenticated
    );
}
