//! Consumer fixture parity, refusal classification and forward-compatibility tests for
//! Epic #884 PR 05 (Discovery, Feed, Work views, Reputation, Discussion, Endorsement,
//! Product Moderation and Product Reports).

use std::fs;
use std::path::Path;

use prost::Message;
use serde::de::DeserializeOwned;

use super::{
    discovery_pb, discussion_pb, endorsement_pb, moderation_pb, reports_pb, reputation_pb,
};
use crate::contract::reports::{
    ReportQueue, ReportReceipt, ReportResolution, ReportSummary, ResolveReport, SubmitReport,
};
use crate::contract::reputation::{Fault, Page as ReputationPage, Score as ReputationScore};
use crate::contract::wire::{
    MEDIA_TYPE_PROTOBUF, WireCodec, WireDecode, WireEncode, decode_response,
};
use crate::contract::work_cases::{WorkCaseDetail, WorkCaseOutcome, WorkCasePage, WorkCaseVerdict};
use crate::contract::{
    ApiError, CommentEndorsementRequest, CommentPostReview, CommentsSettings,
    CommentsSettingsRequest, DiscussionCapability, DiscussionPage, EndorsementSummaries,
    EndorsementToken, EndorsementWrite, FeedResponse, ModerationDecision,
    ModerationDecisionRequest, ModerationQueue, OwnCommentList, OwnEndorsements, PublicAuthorPage,
    PublicDiscussionPage, PublicReplyList, PublicRootThread, RemovedComment, ReplyList,
    SubmitCommentRequest, SubmittedComment, UnpublishedWork, WorkEndorsementRequest, WorkList,
    WorkPostReview,
};

fn fixture_bytes(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../services/vink-app/contracts/http/v1/fixtures")
        .join(name);
    fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn read_json<T: DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&fixture_bytes(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn decode_pb<T: WireDecode>(name: &str) -> T {
    decode_response::<T, T::Proto>(
        WireCodec::Protobuf,
        200,
        Some(MEDIA_TYPE_PROTOBUF),
        &fixture_bytes(name),
    )
    .unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

fn assert_pair<T: WireDecode + PartialEq + std::fmt::Debug>(stem: &str) -> T {
    let from_json: T = read_json(&format!("{stem}.json"));
    let from_pb: T = decode_pb(&format!("{stem}.pb"));
    assert_eq!(from_pb, from_json, "{stem}");
    from_pb
}

fn assert_request_pair<T: DeserializeOwned + WireEncode>(json_name: &str, pb_name: &str) {
    let from_json: T = read_json(json_name);
    assert_eq!(
        from_json.to_proto().encode_to_vec(),
        fixture_bytes(pb_name),
        "{json_name} vs {pb_name}"
    );
}

#[test]
fn discovery_feed_work_views_and_reputation_fixtures_match_json() {
    let _: PublicAuthorPage = assert_pair("authors.search");
    for stem in [
        "works.list",
        "works.search",
        "works.search.children",
        "works.search.unmatched",
    ] {
        let _: WorkList = assert_pair(stem);
    }
    for stem in [
        "following-feed.page",
        "following-feed.checked",
        "following-feed.restart",
    ] {
        let _: FeedResponse = assert_pair(stem);
    }
    let view = discovery_pb::RecordWorkViewRequest::decode(
        fixture_bytes("work_views.record.request.pb").as_slice(),
    )
    .unwrap();
    assert_eq!(
        view.event_id.as_deref(),
        Some("0193a000-0000-7000-8000-000000000001")
    );
    let _: ReputationScore = assert_pair("reputation-score");
    let _: ReputationPage = assert_pair("reputation-rating");
    let _: ReputationPage = assert_pair("reputation-growth");
    for (file, status, expected) in [
        ("reputation.withheld.disabled.pb", 503, Fault::Disabled),
        ("reputation.withheld.not_found.pb", 404, Fault::Hidden),
        ("reputation.withheld.stale_cursor.pb", 409, Fault::Stale),
    ] {
        let withheld = reputation_pb::Withheld::decode(fixture_bytes(file).as_slice()).unwrap();
        assert_eq!(
            Fault::from_response(status, &withheld.state),
            expected,
            "{file}"
        );
    }
}

#[test]
fn discussion_and_endorsement_fixtures_match_json_and_classify_refusals() {
    let page: DiscussionPage = assert_pair("discussion.get");
    let cap: DiscussionCapability = decode_pb("discussion.get.pb");
    assert_eq!(cap.work_id, page.work_id);
    assert_eq!(cap.viewer_is_work_author, page.viewer_is_work_author);
    assert_eq!(cap.settings, Some(page.settings));

    let _: PublicDiscussionPage = assert_pair("discussion.public.get");
    let linked: PublicRootThread = decode_pb("discussion.public.linked.pb");
    assert_eq!(linked.public_replies, 4);
    let _: PublicReplyList = assert_pair("discussion.public.replies");
    let _: ReplyList = assert_pair("discussion.replies");
    let _: OwnCommentList = assert_pair("discussion.me.get");
    let _: OwnCommentList = assert_pair("discussion.me.ids");
    assert_request_pair::<SubmitCommentRequest>(
        "discussion.comment.submit.request.json",
        "discussion.comment.submit.request.pb",
    );
    let _: SubmittedComment = assert_pair("discussion.comment.submit.response");
    let _: RemovedComment = assert_pair("discussion.comment.remove.response");
    assert_request_pair::<CommentsSettingsRequest>(
        "discussion.settings.request.json",
        "discussion.settings.request.pb",
    );
    let _: CommentsSettings = assert_pair("discussion.settings.response");

    let _: EndorsementSummaries = assert_pair("endorsements.get");
    let _: OwnEndorsements = assert_pair("endorsements.me.get");
    assert_request_pair::<WorkEndorsementRequest>(
        "endorsement.work.put.request.json",
        "endorsement.work.put.request.pb",
    );
    let _: EndorsementWrite = assert_pair("endorsement.work.put.response");
    assert_request_pair::<CommentEndorsementRequest>(
        "endorsement.comment.put.request.json",
        "endorsement.comment.put.request.pb",
    );
    let _: EndorsementWrite = assert_pair("endorsement.comment.put.response");

    for (file, status, expected) in [
        ("error.comments_closed.pb", 409, ApiError::CommentsClosed),
        (
            "error.target_unavailable.pb",
            409,
            ApiError::TargetUnavailable,
        ),
        ("error.idempotency_key_reused.pb", 422, ApiError::KeyReused),
        ("error.not_comment_writer.pb", 403, ApiError::Forbidden),
        (
            "error.discussion_conflict.pb",
            409,
            ApiError::VersionConflict { current_version: 3 },
        ),
        (
            "error.endorsement_conflict.pb",
            409,
            ApiError::EndorsementConflict {
                observed: EndorsementToken {
                    selected: false,
                    version: 3,
                    order: 4,
                },
            },
        ),
        ("error.endorsement_key_reused.pb", 422, ApiError::KeyReused),
        (
            "error.endorsement_not_permitted.pb",
            403,
            ApiError::EndorsementNotPermitted,
        ),
        ("error.self_endorsement.pb", 403, ApiError::SelfEndorsement),
        (
            "error.revision_changed.pb",
            409,
            ApiError::RevisionChanged {
                current_revision_id: "0192f3a1-0000-7000-8000-000000000045".into(),
            },
        ),
    ] {
        let err = decode_response::<EndorsementWrite, endorsement_pb::EndorsementWrite>(
            WireCodec::Protobuf,
            status,
            Some(MEDIA_TYPE_PROTOBUF),
            &fixture_bytes(file),
        )
        .unwrap_err();
        assert_eq!(err, expected, "{file}");
    }
}

#[test]
fn moderation_and_reports_fixtures_match_json_and_reject_corrupt_payloads() {
    let _: WorkPostReview = assert_pair("moderation.work.post_review");
    let _: CommentPostReview = assert_pair("moderation.comment.post_review");
    let _: UnpublishedWork = assert_pair("moderation.unpublish.response");
    let _: ModerationDecision = assert_pair("moderation.hide.response");
    let _: ModerationDecision = assert_pair("moderation.restore.response");
    let _: ModerationQueue = assert_pair("moderation.queue");
    assert_request_pair::<ModerationDecisionRequest>(
        "moderation.decision.request.json",
        "moderation.decision.request.pb",
    );
    let _: ModerationDecision = assert_pair("moderation.decision.response");

    // Work moderation case/queue fixtures decode cleanly through generated bindings.
    let works_queue = moderation_pb::WorkModerationQueue::decode(
        fixture_bytes("moderation.works.queue.pb").as_slice(),
    )
    .unwrap();
    assert_eq!(works_queue.items.len(), 1);
    let works_page: WorkCasePage = assert_pair("moderation.works.page");
    assert!(works_page.next_cursor.is_some());
    assert_eq!(works_page.items[0].author_name, "Nhật Ánh");
    assert_eq!(
        works_page.items[0].review_level.as_deref(),
        Some("moderator")
    );
    assert_eq!(works_page.items[0].author_kind.as_deref(), Some("bot"));
    assert_eq!(
        works_page.items[0].excerpt.as_deref(),
        Some("Phố cũ mưa giăng sợi mỏng.")
    );
    let works_end: WorkCasePage = assert_pair("moderation.works.end");
    assert!(works_end.next_cursor.is_none());
    let empty_page = moderation_pb::WorkModerationPage::decode(
        fixture_bytes("moderation.queue.empty.pb").as_slice(),
    )
    .unwrap();
    assert!(empty_page.items.is_empty());
    let opened = moderation_pb::CaseOpened::decode(
        fixture_bytes("moderation.work_case.opened.pb").as_slice(),
    )
    .unwrap();
    assert_eq!(opened.version, 1);
    let detail = moderation_pb::CaseDetail::decode(
        fixture_bytes("moderation.work_case.detail.pb").as_slice(),
    )
    .unwrap();
    assert!(!detail.viewer_is_admin);
    let detail: WorkCaseDetail = assert_pair("moderation.work_case.detail");
    assert_eq!(detail.review_level.as_deref(), Some("moderator"));
    assert_eq!(detail.author_kind.as_deref(), Some("bot"));
    assert!(detail.document.is_some());
    assert_eq!(detail.avatar.unwrap().id, "mau");
    let status = moderation_pb::CaseStatus::decode(
        fixture_bytes("moderation.work_case.status.pb").as_slice(),
    )
    .unwrap();
    assert_eq!(status.status, "ok");
    let concluded = moderation_pb::ConcludeCaseOutcome::decode(
        fixture_bytes("moderation.work_case.conclude.response.pb").as_slice(),
    )
    .unwrap();
    let concluded = WorkCaseOutcome::try_from(concluded).unwrap();
    assert_eq!(concluded.verdict, WorkCaseVerdict::Rejected);
    // Neither codec lets an unknown verdict through.
    let unknown = moderation_pb::ConcludeCaseOutcome {
        status: "ok".into(),
        verdict: "escalated".into(),
    };
    assert!(WorkCaseOutcome::try_from(unknown).is_err());
    assert!(serde_json::from_str::<WorkCaseOutcome>(r#"{"verdict":"escalated"}"#).is_err());

    // Reports dual-side fixtures.
    for kind in ["work", "comment", "feedback"] {
        assert_request_pair::<SubmitReport>(
            &format!("reports.submit.{kind}.json"),
            &format!("reports.submit.{kind}.pb"),
        );
    }
    let _: ReportReceipt = assert_pair("reports.receipt");
    let _: ReportQueue = assert_pair("reports.product.page");
    let _: ReportSummary = assert_pair("reports.product.detail");
    assert_request_pair::<ResolveReport>(
        "reports.resolve.request.json",
        "reports.resolve.request.pb",
    );
    let _: ReportResolution = assert_pair("reports.resolve.response");
    let changed = ResolveReport {
        expected_version: 1,
        disposition: crate::contract::reports::Disposition::ContentChanged,
        reason: "Bài đã chuyển riêng tư".into(),
        related_decision_version: None,
    }
    .to_proto();
    assert_eq!(
        changed.disposition(),
        reports_pb::ReportDisposition::ContentChanged
    );
    assert_eq!(changed.related_decision_version, None);
    let saved = ReportResolution::try_from(reports_pb::ReportResolution {
        report_id: "report".into(),
        status: "content_changed".into(),
        version: 2,
    })
    .unwrap();
    assert_eq!(
        saved.status,
        crate::contract::reports::ReportStatus::ContentChanged
    );

    for (file, status, expected) in [
        ("error.not_moderator.pb", 403, ApiError::Forbidden),
        ("error.moderator_recused.pb", 403, ApiError::Forbidden),
        (
            "error.moderation_conflict.pb",
            409,
            ApiError::VersionConflict { current_version: 2 },
        ),
        ("error.author_suspended.pb", 409, ApiError::AuthorSuspended),
        ("error.comment_removed.pb", 409, ApiError::CommentRemoved),
        (
            "error.reports_rate_limited.pb",
            429,
            ApiError::Unexpected { status: 429 },
        ),
        ("error.report_key_reused.pb", 422, ApiError::KeyReused),
        (
            "error.report_version_stale.pb",
            409,
            ApiError::Unexpected { status: 409 },
        ),
        (
            "error.report_decision_mismatch.pb",
            409,
            ApiError::Unexpected { status: 409 },
        ),
        (
            "error.report_content_changed_ineligible.pb",
            409,
            ApiError::Unexpected { status: 409 },
        ),
    ] {
        let err = decode_response::<ReportResolution, reports_pb::ReportResolution>(
            WireCodec::Protobuf,
            status,
            Some(MEDIA_TYPE_PROTOBUF),
            &fixture_bytes(file),
        )
        .unwrap_err();
        assert_eq!(err, expected, "{file}");
    }

    // Fail closed on missing required submessages / empty oneofs.
    let empty_feed = discovery_pb::FollowingFeedResponse { state: None }.encode_to_vec();
    assert_eq!(
        decode_response::<FeedResponse, discovery_pb::FollowingFeedResponse>(
            WireCodec::Protobuf,
            200,
            Some(MEDIA_TYPE_PROTOBUF),
            &empty_feed,
        )
        .unwrap_err(),
        ApiError::Network
    );
    let empty_disc = discussion_pb::PublicDiscussionPage {
        work_id: "w".into(),
        settings: None,
        roots: vec![],
        next_cursor: None,
    }
    .encode_to_vec();
    assert_eq!(
        decode_response::<PublicDiscussionPage, discussion_pb::PublicDiscussionPage>(
            WireCodec::Protobuf,
            200,
            Some(MEDIA_TYPE_PROTOBUF),
            &empty_disc,
        )
        .unwrap_err(),
        ApiError::Network
    );

    // Forward compatibility: unknown additive field #99 on WorkList is ignored by reader.
    let mut with_unknown = fixture_bytes("works.list.pb");
    // Field 99, wire type 0 (varint) => tag = (99 << 3) | 0 = 792 => varint [0x98, 0x06], value 1.
    with_unknown.extend_from_slice(&[0x98, 0x06, 0x01]);
    let decoded: WorkList = decode_response::<WorkList, discovery_pb::WorkList>(
        WireCodec::Protobuf,
        200,
        Some(MEDIA_TYPE_PROTOBUF),
        &with_unknown,
    )
    .unwrap();
    assert_eq!(decoded, read_json::<WorkList>("works.list.json"));
}

#[test]
fn profile_rank_only_accepts_proven_positions_and_supports_older_servers() {
    for (state, position, expected) in [
        ("ranked", Some(1), Some(1)),
        ("ranked", Some(100), Some(100)),
        ("ranked", Some(0), None),
        ("ranked", Some(101), None),
        ("ranked", None, None),
        ("unavailable", Some(5), None),
        ("unranked", None, None),
        ("unknown", Some(2), None),
        ("", None, None),
    ] {
        let wire = reputation_pb::CurrentScore {
            score: 1000,
            rating_rank: (!state.is_empty()).then(|| reputation_pb::RatingRank {
                state: state.into(),
                position,
            }),
            ..Default::default()
        };
        let score = ReputationScore::try_from(wire).unwrap();
        assert_eq!((score.score, score.rank), (1000, expected));
    }
}
