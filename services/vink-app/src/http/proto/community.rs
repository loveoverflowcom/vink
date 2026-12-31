//! Provider mappings of Discovery, Feed, Work views, Reputation, Discussion, Endorsement,
//! Product Moderation and Product Reports (Epic #884 PR 05) between HTTP contract DTOs and
//! their Protobuf messages. Requests decode fail closed: an omitted required field or an
//! `UNSPECIFIED` enum is `422 validation_failed` naming that field.

use serde::Serialize;

use super::product::rfc3339;
use super::{
    discovery_pb, discussion_pb, endorsement_pb, moderation_pb, reports_pb, reputation_pb,
};
use crate::application::author_discovery::AuthorPage;
use crate::application::reputation::{BoardPage, BoardValue, CurrentScore, Entry};
use crate::domain::discussion::body::CommentFormat;
use crate::domain::moderation::WorkRejectionKind;
use crate::http::ApiError;
use crate::http::contract::{
    AddNoteReq, CaseDetailDto, CaseExpectedVersionReq, CaseOpenedDto, CaseStatusDto,
    CaseSummaryDto, CommentAuthor, CommentEndorsementRequest, CommentEndorsementSummary,
    CommentOwnEndorsement, CommentView1, CommentsSettings, CommentsSettingsRequest,
    ConcludeOutcomeDto, ConcludeReq, DiscussionPage, EndorsementStateView, EndorsementSummaryList,
    EndorsementSummaryView, EndorsementWriteResponse, ModerationActionDto,
    ModerationDecisionRequest, ModerationDecisionResponse, ModerationQueueResponse, NoteRecordDto,
    OwnCommentList, OwnCommentView, OwnEndorsementList, OwnEndorsementState, OwnPlacementView,
    PublicComment, PublicDiscussionPage, PublicReplyList, PublicRootThread, PublicRootView,
    QueueEntry, RemovedCommentResponse, ReplyList, ReplyTo, RootThread, RootView,
    SubmitCommentRequest, SubmittedCommentResponse, TagFilterView, WorkCard,
    WorkEndorsementRequest, WorkEndorsementSummary, WorkFilters, WorkList,
};
use crate::http::feed::FeedResponse;
use crate::http::moderation::{
    CommentPostReviewDto, PostCommentRequest, UnpublishRequest, UnpublishedWork, WorkPostReviewDto,
};
use crate::http::moderation_queue::QueuePage;
use crate::http::reports::{
    DetailDto, Kind as ReportKind, Outcome as ReportOutcome, QueueDto, ReportReceipt,
    ResolutionDto, ResolveRequest, SubmitRequest, SummaryDto,
};
use crate::http::reputation::Withheld as ReputationWithheld;
use crate::http::wire::{FromProto, ToProto, required};
use crate::http::work_views::RecordWorkViewRequest;

fn invalid(field: &'static str, message: &str) -> ApiError {
    ApiError::Validation {
        field,
        message: message.into(),
    }
}

// ---------------------------------------------------------------------------------------------
// Discovery, Author discovery, Following feed, Work views.

impl From<&WorkCard> for discovery_pb::WorkCard {
    fn from(card: &WorkCard) -> Self {
        Self {
            work_id: card.work_id.clone(),
            title: card.title.clone(),
            excerpt: card.excerpt.clone(),
            author_display_name: card.author_display_name.clone(),
            author: Some((&card.author).into()),
            published_at_rfc3339: rfc3339(card.published_at),
            first_published_at_rfc3339: card.first_published_at.map(rfc3339),
            tags: card.tags.iter().map(Into::into).collect(),
            child_tags: card.child_tags.iter().map(Into::into).collect(),
            stats: card.stats.as_ref().map(Into::into),
        }
    }
}

impl From<&TagFilterView> for discovery_pb::TagFilter {
    fn from(filter: &TagFilterView) -> Self {
        Self {
            requested: filter.requested.clone(),
            resolution: filter.resolution.to_owned(),
            tag: filter.tag.as_ref().map(Into::into),
        }
    }
}

impl From<&WorkFilters> for discovery_pb::WorkFilters {
    fn from(filters: &WorkFilters) -> Self {
        Self {
            q: filters.q.clone(),
            tags: filters.tags.iter().map(Into::into).collect(),
        }
    }
}

impl ToProto for WorkList {
    type Proto = discovery_pb::WorkList;
    fn to_proto(&self) -> Self::Proto {
        discovery_pb::WorkList {
            works: self.works.iter().map(Into::into).collect(),
            filters: Some((&self.filters).into()),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl ToProto for AuthorPage {
    type Proto = discovery_pb::AuthorPage;
    fn to_proto(&self) -> Self::Proto {
        discovery_pb::AuthorPage {
            authors: self.authors.iter().map(Into::into).collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl ToProto for FeedResponse {
    type Proto = discovery_pb::FollowingFeedResponse;
    fn to_proto(&self) -> Self::Proto {
        use discovery_pb::following_feed_response::State;
        let state = match self {
            FeedResponse::Page {
                viewer,
                has_following,
                works,
                retained,
                next_cursor,
            } => State::Page(discovery_pb::FollowingFeedPage {
                viewer: viewer.to_string(),
                has_following: *has_following,
                works: works.iter().map(Into::into).collect(),
                retained: retained.iter().map(Into::into).collect(),
                next_cursor: next_cursor.clone(),
            }),
            FeedResponse::Checked { viewer, retained } => {
                State::Checked(discovery_pb::FollowingFeedChecked {
                    viewer: viewer.to_string(),
                    retained: retained.iter().map(Into::into).collect(),
                })
            }
            FeedResponse::Restart => State::Restart(discovery_pb::FollowingFeedRestart {}),
        };
        discovery_pb::FollowingFeedResponse { state: Some(state) }
    }
}

impl FromProto for RecordWorkViewRequest {
    type Proto = discovery_pb::RecordWorkViewRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            event_id: required(pb.event_id, "event_id")?,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Reputation.

impl ToProto for ReputationWithheld {
    type Proto = reputation_pb::Withheld;
    fn to_proto(&self) -> Self::Proto {
        reputation_pb::Withheld {
            state: self.state.to_owned(),
        }
    }
}

impl ToProto for CurrentScore {
    type Proto = reputation_pb::CurrentScore;
    fn to_proto(&self) -> Self::Proto {
        reputation_pb::CurrentScore {
            state: self.state.to_owned(),
            score: self.score,
            formula_version: self.formula_version,
            as_of_rfc3339: rfc3339(self.as_of),
            rating_rank: Some(reputation_pb::RatingRank {
                state: self.rating_rank.state().to_owned(),
                position: self.rating_rank.position(),
            }),
        }
    }
}

impl From<&Entry> for reputation_pb::BoardEntry {
    fn from(entry: &Entry) -> Self {
        use reputation_pb::board_entry::Value;
        let value = match entry.value {
            BoardValue::Rating { score } => Value::Rating(reputation_pb::RatingValue { score }),
            BoardValue::Growth {
                growth_tenths,
                score,
            } => Value::Growth(reputation_pb::GrowthValue {
                growth_tenths,
                score,
            }),
        };
        Self {
            handle: entry.handle.clone(),
            pen_name: entry.pen_name.clone(),
            avatar: entry.avatar.as_ref().map(Into::into),
            value: Some(value),
        }
    }
}

impl ToProto for BoardPage {
    type Proto = reputation_pb::BoardPage;
    fn to_proto(&self) -> Self::Proto {
        reputation_pb::BoardPage {
            snapshot: self.snapshot.clone(),
            board: self.board.to_owned(),
            calendar: self.calendar.to_owned(),
            period: self.period,
            generation: self.generation,
            version: self.version,
            formula_version: self.formula_version,
            eligibility_policy_version: self.eligibility_policy_version,
            metric_version: self.metric_version,
            correction_revision: self.correction_revision,
            as_of_rfc3339: rfc3339(self.as_of),
            period_ends_at_rfc3339: rfc3339(self.period_ends_at),
            coverage: self.coverage.to_owned(),
            entries: self.entries.iter().map(Into::into).collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Discussion.

impl From<&CommentsSettings> for discussion_pb::CommentsSettings {
    fn from(settings: &CommentsSettings) -> Self {
        Self {
            comments_open: settings.comments_open,
            generation: settings.generation,
        }
    }
}

impl ToProto for CommentsSettings {
    type Proto = discussion_pb::CommentsSettings;
    fn to_proto(&self) -> Self::Proto {
        self.into()
    }
}

impl From<&CommentAuthor> for discussion_pb::CommentAuthor {
    fn from(author: &CommentAuthor) -> Self {
        Self {
            attribution: Some((&author.attribution).into()),
            is_moderator: author.is_moderator,
        }
    }
}

impl From<&ReplyTo> for discussion_pb::ReplyTo {
    fn from(reply_to: &ReplyTo) -> Self {
        use discussion_pb::reply_to::Kind;
        let kind = match reply_to {
            ReplyTo::Root => Kind::Root(discussion_pb::ReplyToRoot {}),
            ReplyTo::Reply {
                comment_id,
                author_display_name,
                author,
            } => Kind::Reply(discussion_pb::ReplyToReply {
                comment_id: comment_id.clone(),
                author_display_name: author_display_name.clone(),
                author: Some(author.into()),
            }),
            ReplyTo::Unavailable => Kind::Unavailable(discussion_pb::ReplyToUnavailable {}),
        };
        Self { kind: Some(kind) }
    }
}

impl From<&CommentView1> for discussion_pb::Comment {
    fn from(comment: &CommentView1) -> Self {
        Self {
            comment_id: comment.comment_id.clone(),
            visibility: comment.visibility.to_owned(),
            author_display_name: comment.author_display_name.clone(),
            author: Some((&comment.author).into()),
            body_format: comment.body_format.as_str().to_owned(),
            body: comment.body.clone(),
            created_at_rfc3339: rfc3339(comment.created_at),
            reply_to: comment.reply_to.as_ref().map(Into::into),
            can_remove: comment.can_remove,
            rejection_reason: comment.rejection_reason.clone(),
        }
    }
}

impl From<&RootView> for discussion_pb::RootView {
    fn from(root: &RootView) -> Self {
        use discussion_pb::root_view::Kind;
        let kind = match root {
            RootView::Comment { comment } => Kind::Comment(comment.into()),
            RootView::Anchor {
                comment_id,
                created_at,
            } => Kind::Anchor(discussion_pb::RootAnchor {
                comment_id: comment_id.clone(),
                created_at_rfc3339: rfc3339(*created_at),
            }),
        };
        Self { kind: Some(kind) }
    }
}

impl From<&RootThread> for discussion_pb::RootThread {
    fn from(thread: &RootThread) -> Self {
        Self {
            root: Some((&thread.root).into()),
            public_replies: thread.public_replies,
            preview: thread.preview.iter().map(Into::into).collect(),
            preview_next_cursor: thread.preview_next_cursor.clone(),
        }
    }
}

impl ToProto for DiscussionPage {
    type Proto = discussion_pb::DiscussionPage;
    fn to_proto(&self) -> Self::Proto {
        discussion_pb::DiscussionPage {
            work_id: self.work_id.clone(),
            settings: Some((&self.settings).into()),
            viewer_is_work_author: self.viewer_is_work_author,
            roots: self.roots.iter().map(Into::into).collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl ToProto for ReplyList {
    type Proto = discussion_pb::ReplyList;
    fn to_proto(&self) -> Self::Proto {
        discussion_pb::ReplyList {
            replies: self.replies.iter().map(Into::into).collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl From<&PublicComment> for discussion_pb::PublicComment {
    fn from(comment: &PublicComment) -> Self {
        Self {
            comment_id: comment.comment_id.clone(),
            author_display_name: comment.author_display_name.clone(),
            author: Some((&comment.author).into()),
            body_format: comment.body_format.as_str().to_owned(),
            body: comment.body.clone(),
            created_at_rfc3339: rfc3339(comment.created_at),
            reply_to: comment.reply_to.as_ref().map(Into::into),
        }
    }
}

impl From<&PublicRootView> for discussion_pb::PublicRootView {
    fn from(root: &PublicRootView) -> Self {
        use discussion_pb::public_root_view::Kind;
        let kind = match root {
            PublicRootView::Comment { comment } => Kind::Comment(comment.into()),
            PublicRootView::Anchor {
                comment_id,
                created_at,
            } => Kind::Anchor(discussion_pb::RootAnchor {
                comment_id: comment_id.clone(),
                created_at_rfc3339: rfc3339(*created_at),
            }),
        };
        Self { kind: Some(kind) }
    }
}

impl From<&PublicRootThread> for discussion_pb::PublicRootThread {
    fn from(thread: &PublicRootThread) -> Self {
        Self {
            root: Some((&thread.root).into()),
            public_replies: thread.public_replies,
            preview: thread.preview.iter().map(Into::into).collect(),
            preview_next_cursor: thread.preview_next_cursor.clone(),
        }
    }
}

impl ToProto for PublicRootThread {
    type Proto = discussion_pb::PublicRootThread;
    fn to_proto(&self) -> Self::Proto {
        self.into()
    }
}

impl ToProto for PublicDiscussionPage {
    type Proto = discussion_pb::PublicDiscussionPage;
    fn to_proto(&self) -> Self::Proto {
        discussion_pb::PublicDiscussionPage {
            work_id: self.work_id.clone(),
            settings: Some((&self.settings).into()),
            roots: self.roots.iter().map(Into::into).collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl ToProto for PublicReplyList {
    type Proto = discussion_pb::PublicReplyList;
    fn to_proto(&self) -> Self::Proto {
        discussion_pb::PublicReplyList {
            replies: self.replies.iter().map(Into::into).collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl From<&OwnPlacementView> for discussion_pb::OwnPlacement {
    fn from(placement: &OwnPlacementView) -> Self {
        use discussion_pb::own_placement::Kind;
        let kind = match placement {
            OwnPlacementView::Root => Kind::Root(discussion_pb::OwnRootPlacement {}),
            OwnPlacementView::Reply {
                root_id,
                root_listed,
                reply_to,
            } => Kind::Reply(discussion_pb::OwnReplyPlacement {
                root_id: root_id.clone(),
                root_listed: *root_listed,
                reply_to: Some(reply_to.into()),
            }),
        };
        Self { kind: Some(kind) }
    }
}

impl From<&OwnCommentView> for discussion_pb::OwnComment {
    fn from(comment: &OwnCommentView) -> Self {
        Self {
            comment_id: comment.comment_id.clone(),
            status: comment.status.to_owned(),
            body_format: comment.body_format.as_str().to_owned(),
            body: comment.body.clone(),
            created_at_rfc3339: rfc3339(comment.created_at),
            placement: Some((&comment.placement).into()),
            rejection_reason: comment.rejection_reason.clone(),
            can_remove: comment.can_remove,
        }
    }
}

impl ToProto for OwnCommentList {
    type Proto = discussion_pb::OwnCommentList;
    fn to_proto(&self) -> Self::Proto {
        discussion_pb::OwnCommentList {
            work_id: self.work_id.clone(),
            comments: self.comments.iter().map(Into::into).collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl FromProto for SubmitCommentRequest {
    type Proto = discussion_pb::SubmitCommentRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        let body_format = match pb.body_format.as_deref() {
            None | Some("plain") => CommentFormat::Plain,
            Some("markdown") => CommentFormat::Markdown,
            Some(_) => return Err(invalid("body_format", "invalid body_format")),
        };
        Ok(Self {
            target_id: pb.target_id,
            body_format,
            body: required(pb.body, "body")?,
            command_key: required(pb.command_key, "command_key")?,
        })
    }
}

impl ToProto for SubmittedCommentResponse {
    type Proto = discussion_pb::SubmittedComment;
    fn to_proto(&self) -> Self::Proto {
        discussion_pb::SubmittedComment {
            comment_id: self.comment_id.clone(),
            status: self.status.to_owned(),
            replayed: self.replayed,
        }
    }
}

impl ToProto for RemovedCommentResponse {
    type Proto = discussion_pb::RemovedComment;
    fn to_proto(&self) -> Self::Proto {
        discussion_pb::RemovedComment {
            comment_id: self.comment_id.clone(),
            status: self.status.to_owned(),
        }
    }
}

impl FromProto for CommentsSettingsRequest {
    type Proto = discussion_pb::CommentsSettingsRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            expected_generation: required(pb.expected_generation, "expected_generation")?,
            comments_open: required(pb.comments_open, "comments_open")?,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Endorsement.

impl From<&EndorsementStateView> for endorsement_pb::EndorsementState {
    fn from(state: &EndorsementStateView) -> Self {
        Self {
            selected: state.selected,
            version: state.version,
            order: state.order,
        }
    }
}

impl From<&OwnEndorsementState> for endorsement_pb::OwnEndorsementState {
    fn from(state: &OwnEndorsementState) -> Self {
        Self {
            state: state.state.to_owned(),
            version: state.version,
            order: state.order,
            can_endorse: state.can_endorse,
            blocked_reason: state.blocked_reason.map(str::to_owned),
        }
    }
}

impl From<&EndorsementSummaryView> for endorsement_pb::EndorsementSummary {
    fn from(summary: &EndorsementSummaryView) -> Self {
        Self {
            status: summary.status.to_owned(),
            count: summary.count,
        }
    }
}

impl From<&WorkEndorsementSummary> for endorsement_pb::WorkEndorsementSummary {
    fn from(summary: &WorkEndorsementSummary) -> Self {
        Self {
            status: summary.status.to_owned(),
            count: summary.count,
            revision_id: summary.revision_id.clone(),
        }
    }
}

impl From<&CommentEndorsementSummary> for endorsement_pb::CommentEndorsementSummary {
    fn from(summary: &CommentEndorsementSummary) -> Self {
        Self {
            comment_id: summary.comment_id.clone(),
            status: summary.status.to_owned(),
            count: summary.count,
        }
    }
}

impl ToProto for EndorsementSummaryList {
    type Proto = endorsement_pb::EndorsementSummaryList;
    fn to_proto(&self) -> Self::Proto {
        endorsement_pb::EndorsementSummaryList {
            work_id: self.work_id.clone(),
            work: Some((&self.work).into()),
            comments: self.comments.iter().map(Into::into).collect(),
        }
    }
}

impl From<&CommentOwnEndorsement> for endorsement_pb::CommentOwnEndorsement {
    fn from(item: &CommentOwnEndorsement) -> Self {
        Self {
            comment_id: item.comment_id.clone(),
            own: Some((&item.own).into()),
        }
    }
}

impl ToProto for OwnEndorsementList {
    type Proto = endorsement_pb::OwnEndorsementList;
    fn to_proto(&self) -> Self::Proto {
        endorsement_pb::OwnEndorsementList {
            work_id: self.work_id.clone(),
            revision_id: self.revision_id.clone(),
            work: Some((&self.work).into()),
            comments: self.comments.iter().map(Into::into).collect(),
        }
    }
}

impl FromProto for WorkEndorsementRequest {
    type Proto = endorsement_pb::WorkEndorsementRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            command_key: required(pb.command_key, "command_key")?,
            expected_order: required(pb.expected_order, "expected_order")?,
            endorsed: required(pb.endorsed, "endorsed")?,
            revision_id: required(pb.revision_id, "revision_id")?,
        })
    }
}

impl FromProto for CommentEndorsementRequest {
    type Proto = endorsement_pb::CommentEndorsementRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            command_key: required(pb.command_key, "command_key")?,
            expected_order: required(pb.expected_order, "expected_order")?,
            endorsed: required(pb.endorsed, "endorsed")?,
        })
    }
}

impl ToProto for EndorsementWriteResponse {
    type Proto = endorsement_pb::EndorsementWrite;
    fn to_proto(&self) -> Self::Proto {
        endorsement_pb::EndorsementWrite {
            work_id: self.work_id.clone(),
            revision_id: self.revision_id.clone(),
            comment_id: self.comment_id.clone(),
            outcome: self.outcome.to_owned(),
            endorsement: Some((&self.endorsement).into()),
            committed: self.committed.as_ref().map(Into::into),
            summary: Some((&self.summary).into()),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Product Moderation.

impl ToProto for WorkPostReviewDto {
    type Proto = moderation_pb::WorkPostReview;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::WorkPostReview {
            expected_revision_id: self.expected_revision_id.clone(),
            expected_decision_version: self.expected_decision_version,
        }
    }
}

impl ToProto for CommentPostReviewDto {
    type Proto = moderation_pb::CommentPostReview;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::CommentPostReview {
            expected_version: self.expected_version,
        }
    }
}

impl From<WorkRejectionKind> for super::common_pb::WorkRejectionKind {
    fn from(value: WorkRejectionKind) -> Self {
        match value {
            WorkRejectionKind::Editorial => Self::Editorial,
            WorkRejectionKind::Policy => Self::Policy,
        }
    }
}

fn rejection_kind(value: Option<i32>) -> Result<Option<WorkRejectionKind>, ApiError> {
    use super::common_pb::WorkRejectionKind as Wire;
    value
        .map(|value| match Wire::try_from(value) {
            Ok(Wire::Editorial) => Ok(WorkRejectionKind::Editorial),
            Ok(Wire::Policy) => Ok(WorkRejectionKind::Policy),
            _ => Err(invalid("reason_kind", "invalid rejection kind")),
        })
        .transpose()
}

impl FromProto for UnpublishRequest {
    type Proto = moderation_pb::UnpublishWorkRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            reason_kind: rejection_kind(pb.reason_kind)?,
            expected_revision_id: required(pb.expected_revision_id, "expected_revision_id")?,
            expected_decision_version: required(
                pb.expected_decision_version,
                "expected_decision_version",
            )?,
            reason: pb.reason,
        })
    }
}

impl ToProto for UnpublishedWork {
    type Proto = moderation_pb::UnpublishedWork;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::UnpublishedWork {
            work_id: self.work_id.clone(),
            revision_id: self.revision_id.clone(),
            decision_version: self.decision_version,
        }
    }
}

impl FromProto for PostCommentRequest {
    type Proto = moderation_pb::PostCommentReviewRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            expected_version: required(pb.expected_version, "expected_version")?,
            reason: pb.reason,
        })
    }
}

impl FromProto for ModerationDecisionRequest {
    type Proto = moderation_pb::ModerationDecisionRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        let action = match moderation_pb::ModerationAction::try_from(pb.action) {
            Ok(moderation_pb::ModerationAction::Approve) => ModerationActionDto::Approve,
            Ok(moderation_pb::ModerationAction::Reject) => ModerationActionDto::Reject,
            Ok(moderation_pb::ModerationAction::Remove) => ModerationActionDto::Remove,
            _ => return Err(invalid("action", "invalid or missing action")),
        };
        Ok(Self {
            expected_version: required(pb.expected_version, "expected_version")?,
            action,
            reason: pb.reason,
        })
    }
}

impl ToProto for ModerationDecisionResponse {
    type Proto = moderation_pb::ModerationDecision;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::ModerationDecision {
            comment_id: self.comment_id.clone(),
            review: self.review.to_owned(),
            removed: self.removed,
            version: self.version,
        }
    }
}

impl From<&QueueEntry> for moderation_pb::CommentQueueEntry {
    fn from(entry: &QueueEntry) -> Self {
        Self {
            comment_id: entry.comment_id.clone(),
            work_id: entry.work_id.clone(),
            work_title: entry.work_title.clone(),
            kind: entry.kind.to_owned(),
            author_display_name: entry.author_display_name.clone(),
            body_format: entry.body_format.as_str().to_owned(),
            body_text: entry.body_text.clone(),
            body: entry.body.clone(),
            created_at_rfc3339: rfc3339(entry.created_at),
            version: entry.version,
            can_decide: entry.can_decide,
            avatar: entry.avatar.as_ref().map(Into::into),
        }
    }
}

impl ToProto for ModerationQueueResponse {
    type Proto = moderation_pb::CommentModerationQueue;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::CommentModerationQueue {
            pending_total: self.pending_total,
            items: self.items.iter().map(Into::into).collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl From<&CaseSummaryDto> for moderation_pb::CaseSummary {
    fn from(summary: &CaseSummaryDto) -> Self {
        Self {
            title: summary.title.clone(),
            id: summary.id.clone(),
            subject_kind: summary.subject_kind.clone(),
            work_id: summary.work_id.clone(),
            revision_id: summary.revision_id.clone(),
            decision_version: summary.decision_version,
            origin: summary.origin.clone(),
            version: summary.version,
            state: summary.state.clone(),
            claimed_by: summary.claimed_by.clone(),
            created_at_rfc3339: rfc3339(summary.created_at),
            author_name: summary.author_name.clone(),
            avatar: summary.avatar.as_ref().map(Into::into),
            excerpt: summary.excerpt.clone(),
            review_level: Some(summary.review_level.to_owned()),
            author_kind: Some(summary.author_kind.to_owned()),
            author_standing: summary.author_standing.map(str::to_owned),
        }
    }
}

/// Transparent JSON array wrapper for `GET /api/v1/moderation/works/queue`.
#[derive(Serialize)]
#[serde(transparent)]
pub(in crate::http) struct WorkModerationQueue(pub Vec<CaseSummaryDto>);

impl ToProto for WorkModerationQueue {
    type Proto = moderation_pb::WorkModerationQueue;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::WorkModerationQueue {
            items: self.0.iter().map(Into::into).collect(),
        }
    }
}

impl ToProto for QueuePage<CaseSummaryDto> {
    type Proto = moderation_pb::WorkModerationPage;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::WorkModerationPage {
            authority_key: self.authority_key.clone(),
            items: self.items.iter().map(Into::into).collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl ToProto for CaseOpenedDto {
    type Proto = moderation_pb::CaseOpened;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::CaseOpened {
            case_id: self.case_id.clone(),
            version: self.version,
        }
    }
}

impl From<&NoteRecordDto> for moderation_pb::NoteRecord {
    fn from(note: &NoteRecordDto) -> Self {
        Self {
            id: note.id.clone(),
            author_id: note.author_id.clone(),
            note: note.note.clone(),
            created_at_rfc3339: rfc3339(note.created_at),
        }
    }
}

impl ToProto for CaseDetailDto {
    type Proto = moderation_pb::CaseDetail;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::CaseDetail {
            images: self.images.iter().map(ToProto::to_proto).collect(),
            viewer_is_admin: self.viewer_is_admin,
            id: self.id.clone(),
            subject_kind: self.subject_kind.clone(),
            work_id: self.work_id.clone(),
            revision_id: self.revision_id.clone(),
            content_digest: self.content_digest.clone(),
            title: self.title.clone(),
            document: self.document.as_ref().map(Into::into),
            author_id: self.author_id.clone(),
            author_name: self.author_name.clone(),
            avatar: self.avatar.as_ref().map(Into::into),
            decision_version: self.decision_version,
            origin: self.origin.clone(),
            version: self.version,
            state: self.state.clone(),
            claimed_by: self.claimed_by.clone(),
            notes: self.notes.iter().map(Into::into).collect(),
            created_at_rfc3339: rfc3339(self.created_at),
            review_level: Some(self.review_level.to_owned()),
            author_kind: Some(self.author_kind.to_owned()),
            author_standing: self.author_standing.map(str::to_owned),
        }
    }
}

impl FromProto for CaseExpectedVersionReq {
    type Proto = moderation_pb::CaseExpectedVersionRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            expected_version: required(pb.expected_version, "expected_version")?,
        })
    }
}

impl FromProto for AddNoteReq {
    type Proto = moderation_pb::AddCaseNoteRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            expected_version: required(pb.expected_version, "expected_version")?,
            note: required(pb.note, "note")?,
        })
    }
}

impl FromProto for ConcludeReq {
    type Proto = moderation_pb::ConcludeCaseRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            reason_kind: rejection_kind(pb.reason_kind)?,
            expected_version: required(pb.expected_version, "expected_version")?,
            verdict: required(pb.verdict, "verdict")?,
            reason: pb.reason,
        })
    }
}

impl ToProto for CaseStatusDto {
    type Proto = moderation_pb::CaseStatus;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::CaseStatus {
            status: self.status.to_owned(),
            version: self.version,
        }
    }
}

impl ToProto for ConcludeOutcomeDto {
    type Proto = moderation_pb::ConcludeCaseOutcome;
    fn to_proto(&self) -> Self::Proto {
        moderation_pb::ConcludeCaseOutcome {
            status: self.status.to_owned(),
            verdict: self.verdict.clone(),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Product Reports.

impl FromProto for SubmitRequest {
    type Proto = reports_pb::SubmitReportRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        let kind = match reports_pb::ReportKind::try_from(pb.kind) {
            Ok(reports_pb::ReportKind::ContentWork) => ReportKind::ContentWork,
            Ok(reports_pb::ReportKind::ContentComment) => ReportKind::ContentComment,
            Ok(reports_pb::ReportKind::AccountPrivacyTech) => ReportKind::AccountPrivacyTech,
            _ => return Err(invalid("kind", "invalid or missing kind")),
        };
        let target_id = pb
            .target_id
            .map(|raw| {
                uuid::Uuid::parse_str(&raw).map_err(|_| invalid("target_id", "invalid target_id"))
            })
            .transpose()?;
        Ok(Self {
            kind,
            target_id,
            reason: required(pb.reason, "reason")?,
            details: pb.details,
            command_key: required(pb.command_key, "command_key")?,
        })
    }
}

impl ToProto for ReportReceipt {
    type Proto = reports_pb::ReportReceipt;
    fn to_proto(&self) -> Self::Proto {
        reports_pb::ReportReceipt {
            report_id: self.report_id.to_string(),
        }
    }
}

impl From<&SummaryDto> for reports_pb::ReportSummary {
    fn from(summary: &SummaryDto) -> Self {
        debug_assert!(summary.target.is_none());
        Self {
            report_id: summary.report_id.to_string(),
            kind: summary.kind.clone(),
            work_id: summary.work_id.map(|id| id.to_string()),
            revision_id: summary.revision_id.map(|id| id.to_string()),
            comment_id: summary.comment_id.map(|id| id.to_string()),
            observed_version: summary.observed_version,
            reason: summary.reason.clone(),
            status: summary.status.clone(),
            version: summary.version,
            created_at_rfc3339: rfc3339(summary.created_at),
        }
    }
}

impl ToProto for QueueDto {
    type Proto = reports_pb::ReportQueue;
    fn to_proto(&self) -> Self::Proto {
        reports_pb::ReportQueue {
            items: self.items.iter().map(Into::into).collect(),
            next_cursor: self.next_cursor.map(|id| id.to_string()),
        }
    }
}

impl ToProto for DetailDto {
    type Proto = reports_pb::ReportSummary;
    fn to_proto(&self) -> Self::Proto {
        // Only the Product report route is negotiated in PR 05; Staff stays JSON until PR 06
        // and never exposes `staff` fields on Product's `ReportSummary`.
        debug_assert!(self.staff.is_none());
        (&self.report).into()
    }
}

impl FromProto for ResolveRequest {
    type Proto = reports_pb::ResolveReportRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        let disposition = match reports_pb::ReportDisposition::try_from(pb.disposition) {
            Ok(reports_pb::ReportDisposition::Dismissed) => ReportOutcome::Dismissed,
            Ok(reports_pb::ReportDisposition::Actioned) => ReportOutcome::Actioned,
            Ok(reports_pb::ReportDisposition::Escalated) => ReportOutcome::Escalated,
            Ok(reports_pb::ReportDisposition::ContentChanged) => ReportOutcome::ContentChanged,
            _ => return Err(invalid("disposition", "invalid or missing disposition")),
        };
        Ok(Self {
            expected_version: required(pb.expected_version, "expected_version")?,
            disposition,
            reason: required(pb.reason, "reason")?,
            related_decision_version: pb.related_decision_version,
        })
    }
}

impl ToProto for ResolutionDto {
    type Proto = reports_pb::ReportResolution;
    fn to_proto(&self) -> Self::Proto {
        reports_pb::ReportResolution {
            report_id: self.report_id.to_string(),
            status: self.status.to_owned(),
            version: self.version,
        }
    }
}
