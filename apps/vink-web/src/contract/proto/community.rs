//! Consumer mappings of Discovery, Author discovery, Following feed, Work views, Reputation,
//! Discussion, Endorsement, Product Moderation and Product Reports (Epic #884 PR 05).
//! Missing required messages or unknown enums fail closed.

use super::{discovery_pb, discussion_pb, endorsement_pb, reputation_pb};
use crate::contract::wire::{WireDecode, WireEncode};
use crate::contract::{
    AuthorProjection, CommentAuthor, CommentDto, CommentEndorsementRequest,
    CommentEndorsementSummary, CommentFormat, CommentOwnEndorsement, CommentStatus,
    CommentsSettings, CommentsSettingsRequest, DiscussionCapability, DiscussionPage,
    EndorsementSummaries, EndorsementSummary, EndorsementToken, EndorsementWrite, OwnComment,
    OwnCommentList, OwnEndorsement, OwnEndorsements, OwnPlacement, PublicAuthorPage, PublicComment,
    PublicDiscussionPage, PublicReplyList, PublicRootThread, PublicRootView, RemovedComment,
    ReplyList, ReplyTo, RootThread, RootView, SubmitCommentRequest, SubmittedComment, TagFilter,
    WorkCard, WorkEndorsementRequest, WorkEndorsementSummary, WorkFilters, WorkList,
};

type Refusal = &'static str;

fn required<T>(value: Option<T>, what: Refusal) -> Result<T, Refusal> {
    value.ok_or(what)
}

fn comment_format(raw: &str) -> Result<CommentFormat, Refusal> {
    match raw {
        "" | "plain" => Ok(CommentFormat::Plain),
        "markdown" => Ok(CommentFormat::Markdown),
        _ => Err("unknown comment body format"),
    }
}

fn comment_status(raw: &str) -> Result<CommentStatus, Refusal> {
    match raw {
        "pending" => Ok(CommentStatus::Pending),
        "approved" => Ok(CommentStatus::Approved),
        "rejected" => Ok(CommentStatus::Rejected),
        "removed" => Ok(CommentStatus::Removed),
        _ => Err("unknown comment status"),
    }
}

// ---------------------------------------------------------------------------------------------
// Discovery, Author discovery, Following feed.

impl From<discovery_pb::WorkCard> for WorkCard {
    fn from(pb: discovery_pb::WorkCard) -> Self {
        Self {
            work_id: pb.work_id,
            title: pb.title,
            excerpt: pb.excerpt,
            author_display_name: pb.author_display_name,
            author: pb.author.map(AuthorProjection::from),
            published_at: pb.published_at_rfc3339,
            first_published_at: pb.first_published_at_rfc3339,
            tags: pb.tags.into_iter().map(Into::into).collect(),
            child_tags: pb.child_tags.into_iter().map(Into::into).collect(),
            stats: pb.stats.map(Into::into),
        }
    }
}

impl From<discovery_pb::TagFilter> for TagFilter {
    fn from(pb: discovery_pb::TagFilter) -> Self {
        Self {
            requested: pb.requested,
            resolution: pb.resolution,
            tag: pb.tag.map(Into::into),
        }
    }
}

impl TryFrom<discovery_pb::WorkList> for WorkList {
    type Error = Refusal;
    fn try_from(pb: discovery_pb::WorkList) -> Result<Self, Refusal> {
        let filters = required(pb.filters, "missing work filters")?;
        Ok(Self {
            works: pb.works.into_iter().map(Into::into).collect(),
            filters: WorkFilters {
                q: filters.q,
                tags: filters.tags.into_iter().map(Into::into).collect(),
            },
            next_cursor: pb.next_cursor,
        })
    }
}

impl WireDecode for WorkList {
    type Proto = discovery_pb::WorkList;
}

impl TryFrom<discovery_pb::AuthorPage> for PublicAuthorPage {
    type Error = Refusal;
    fn try_from(pb: discovery_pb::AuthorPage) -> Result<Self, Refusal> {
        Ok(Self {
            authors: pb.authors.into_iter().map(Into::into).collect(),
            next_cursor: pb.next_cursor,
        })
    }
}

impl WireDecode for PublicAuthorPage {
    type Proto = discovery_pb::AuthorPage;
}

#[cfg(any(test, feature = "browser"))]
impl TryFrom<discovery_pb::FollowingFeedResponse> for crate::contract::FeedResponse {
    type Error = Refusal;
    fn try_from(pb: discovery_pb::FollowingFeedResponse) -> Result<Self, Refusal> {
        use discovery_pb::following_feed_response::State;
        match required(pb.state, "missing following feed state")? {
            State::Page(page) => Ok(Self::Page {
                viewer: page.viewer,
                has_following: page.has_following,
                works: page.works.into_iter().map(Into::into).collect(),
                retained: page.retained.into_iter().map(Into::into).collect(),
                next_cursor: page.next_cursor,
            }),
            State::Checked(checked) => Ok(Self::Checked {
                viewer: checked.viewer,
                retained: checked.retained.into_iter().map(Into::into).collect(),
            }),
            State::Restart(_) => Ok(Self::Restart),
        }
    }
}

#[cfg(any(test, feature = "browser"))]
impl WireDecode for crate::contract::FeedResponse {
    type Proto = discovery_pb::FollowingFeedResponse;
}

// ---------------------------------------------------------------------------------------------
// Reputation.

impl TryFrom<reputation_pb::CurrentScore> for crate::contract::reputation::Score {
    type Error = Refusal;
    fn try_from(pb: reputation_pb::CurrentScore) -> Result<Self, Refusal> {
        let rank = pb
            .rating_rank
            .and_then(|r| crate::contract::reputation::ranked(&r.state, r.position.map(i64::from)));
        Ok(Self {
            score: pb.score,
            rank,
        })
    }
}

impl WireDecode for crate::contract::reputation::Score {
    type Proto = reputation_pb::CurrentScore;
}

#[cfg(any(feature = "browser", test))]
impl TryFrom<reputation_pb::BoardEntry> for crate::contract::reputation::Row {
    type Error = Refusal;
    fn try_from(pb: reputation_pb::BoardEntry) -> Result<Self, Refusal> {
        use reputation_pb::board_entry::Value;
        let (score, growth_tenths) = match required(pb.value, "missing board entry value")? {
            Value::Rating(rating) => (rating.score, None),
            Value::Growth(growth) => (
                required(growth.score, "missing growth score")?,
                Some(growth.growth_tenths),
            ),
        };
        Ok(Self {
            handle: pb.handle,
            pen_name: pb.pen_name,
            avatar: pb.avatar.map(Into::into),
            score,
            growth_tenths,
        })
    }
}

#[cfg(any(feature = "browser", test))]
impl TryFrom<reputation_pb::BoardPage> for crate::contract::reputation::Page {
    type Error = Refusal;
    fn try_from(pb: reputation_pb::BoardPage) -> Result<Self, Refusal> {
        Ok(Self {
            snapshot: pb.snapshot,
            board: pb.board,
            calendar: pb.calendar,
            period_ends_at: pb.period_ends_at_rfc3339,
            entries: pb
                .entries
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, Refusal>>()?,
            next_cursor: pb.next_cursor,
        })
    }
}

#[cfg(any(feature = "browser", test))]
impl WireDecode for crate::contract::reputation::Page {
    type Proto = reputation_pb::BoardPage;
}

// ---------------------------------------------------------------------------------------------
// Discussion.

impl From<discussion_pb::CommentsSettings> for CommentsSettings {
    fn from(pb: discussion_pb::CommentsSettings) -> Self {
        Self {
            comments_open: pb.comments_open,
            generation: pb.generation,
        }
    }
}

impl WireDecode for CommentsSettings {
    type Proto = discussion_pb::CommentsSettings;
}

impl TryFrom<discussion_pb::CommentAuthor> for CommentAuthor {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::CommentAuthor) -> Result<Self, Refusal> {
        Ok(Self {
            attribution: required(pb.attribution, "missing comment author attribution")?.into(),
            is_moderator: pb.is_moderator,
        })
    }
}

impl TryFrom<discussion_pb::ReplyTo> for ReplyTo {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::ReplyTo) -> Result<Self, Refusal> {
        use discussion_pb::reply_to::Kind;
        match required(pb.kind, "missing reply_to kind")? {
            Kind::Root(_) => Ok(Self::Root),
            Kind::Reply(reply) => Ok(Self::Reply {
                comment_id: reply.comment_id,
                author_display_name: reply.author_display_name,
                author: reply.author.map(AuthorProjection::from),
            }),
            Kind::Unavailable(_) => Ok(Self::Unavailable),
        }
    }
}

impl TryFrom<discussion_pb::Comment> for CommentDto {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::Comment) -> Result<Self, Refusal> {
        Ok(Self {
            comment_id: pb.comment_id,
            visibility: pb.visibility,
            author_display_name: pb.author_display_name,
            author: pb.author.map(TryInto::try_into).transpose()?,
            body_format: comment_format(&pb.body_format)?,
            body: pb.body,
            created_at: pb.created_at_rfc3339,
            reply_to: pb.reply_to.map(TryInto::try_into).transpose()?,
            can_remove: pb.can_remove,
            rejection_reason: pb.rejection_reason,
        })
    }
}

impl TryFrom<discussion_pb::RootView> for RootView {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::RootView) -> Result<Self, Refusal> {
        use discussion_pb::root_view::Kind;
        match required(pb.kind, "missing root view kind")? {
            Kind::Comment(comment) => Ok(Self::Comment {
                comment: comment.try_into()?,
            }),
            Kind::Anchor(anchor) => Ok(Self::Anchor {
                comment_id: anchor.comment_id,
                created_at: anchor.created_at_rfc3339,
            }),
        }
    }
}

impl TryFrom<discussion_pb::RootThread> for RootThread {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::RootThread) -> Result<Self, Refusal> {
        Ok(Self {
            root: required(pb.root, "missing root thread")?.try_into()?,
            public_replies: pb.public_replies,
            preview: pb
                .preview
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, Refusal>>()?,
            preview_next_cursor: pb.preview_next_cursor,
        })
    }
}

impl TryFrom<discussion_pb::DiscussionPage> for DiscussionPage {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::DiscussionPage) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            settings: required(pb.settings, "missing discussion settings")?.into(),
            viewer_is_work_author: pb.viewer_is_work_author,
            roots: pb
                .roots
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, Refusal>>()?,
            next_cursor: pb.next_cursor,
        })
    }
}

impl WireDecode for DiscussionPage {
    type Proto = discussion_pb::DiscussionPage;
}

impl TryFrom<discussion_pb::DiscussionPage> for DiscussionCapability {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::DiscussionPage) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            viewer_is_work_author: pb.viewer_is_work_author,
            settings: pb.settings.map(Into::into),
        })
    }
}

impl WireDecode for DiscussionCapability {
    type Proto = discussion_pb::DiscussionPage;
}

impl TryFrom<discussion_pb::ReplyList> for ReplyList {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::ReplyList) -> Result<Self, Refusal> {
        Ok(Self {
            replies: pb
                .replies
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, Refusal>>()?,
            next_cursor: pb.next_cursor,
        })
    }
}

impl WireDecode for ReplyList {
    type Proto = discussion_pb::ReplyList;
}

impl TryFrom<discussion_pb::PublicComment> for PublicComment {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::PublicComment) -> Result<Self, Refusal> {
        Ok(Self {
            comment_id: pb.comment_id,
            author_display_name: pb.author_display_name,
            author: pb.author.map(TryInto::try_into).transpose()?,
            body_format: comment_format(&pb.body_format)?,
            body: pb.body,
            created_at: pb.created_at_rfc3339,
            reply_to: pb.reply_to.map(TryInto::try_into).transpose()?,
        })
    }
}

impl TryFrom<discussion_pb::PublicRootView> for PublicRootView {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::PublicRootView) -> Result<Self, Refusal> {
        use discussion_pb::public_root_view::Kind;
        match required(pb.kind, "missing public root view kind")? {
            Kind::Comment(comment) => Ok(Self::Comment {
                comment: comment.try_into()?,
            }),
            Kind::Anchor(anchor) => Ok(Self::Anchor {
                comment_id: anchor.comment_id,
                created_at: anchor.created_at_rfc3339,
            }),
        }
    }
}

impl TryFrom<discussion_pb::PublicRootThread> for PublicRootThread {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::PublicRootThread) -> Result<Self, Refusal> {
        Ok(Self {
            root: required(pb.root, "missing public root thread")?.try_into()?,
            public_replies: pb.public_replies,
            preview: pb
                .preview
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, Refusal>>()?,
            preview_next_cursor: pb.preview_next_cursor,
        })
    }
}

impl WireDecode for PublicRootThread {
    type Proto = discussion_pb::PublicRootThread;
}

impl TryFrom<discussion_pb::PublicDiscussionPage> for PublicDiscussionPage {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::PublicDiscussionPage) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            settings: required(pb.settings, "missing public discussion settings")?.into(),
            roots: pb
                .roots
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, Refusal>>()?,
            next_cursor: pb.next_cursor,
        })
    }
}

impl WireDecode for PublicDiscussionPage {
    type Proto = discussion_pb::PublicDiscussionPage;
}

impl TryFrom<discussion_pb::PublicReplyList> for PublicReplyList {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::PublicReplyList) -> Result<Self, Refusal> {
        Ok(Self {
            replies: pb
                .replies
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, Refusal>>()?,
            next_cursor: pb.next_cursor,
        })
    }
}

impl WireDecode for PublicReplyList {
    type Proto = discussion_pb::PublicReplyList;
}

impl TryFrom<discussion_pb::OwnPlacement> for OwnPlacement {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::OwnPlacement) -> Result<Self, Refusal> {
        use discussion_pb::own_placement::Kind;
        match required(pb.kind, "missing own comment placement")? {
            Kind::Root(_) => Ok(Self::Root),
            Kind::Reply(reply) => Ok(Self::Reply {
                root_id: reply.root_id,
                root_listed: reply.root_listed,
                reply_to: required(reply.reply_to, "missing own reply_to")?.try_into()?,
            }),
        }
    }
}

impl TryFrom<discussion_pb::OwnComment> for OwnComment {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::OwnComment) -> Result<Self, Refusal> {
        Ok(Self {
            comment_id: pb.comment_id,
            status: comment_status(&pb.status)?,
            body_format: comment_format(&pb.body_format)?,
            body: pb.body,
            created_at: pb.created_at_rfc3339,
            placement: required(pb.placement, "missing own placement")?.try_into()?,
            rejection_reason: pb.rejection_reason,
            can_remove: pb.can_remove,
        })
    }
}

impl TryFrom<discussion_pb::OwnCommentList> for OwnCommentList {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::OwnCommentList) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            comments: pb
                .comments
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, Refusal>>()?,
            next_cursor: pb.next_cursor,
        })
    }
}

impl WireDecode for OwnCommentList {
    type Proto = discussion_pb::OwnCommentList;
}

impl WireEncode for SubmitCommentRequest {
    type Proto = discussion_pb::SubmitCommentRequest;
    fn to_proto(&self) -> Self::Proto {
        let format = match self.body_format {
            CommentFormat::Plain => "plain",
            CommentFormat::Markdown => "markdown",
        };
        discussion_pb::SubmitCommentRequest {
            target_id: self.target_id.clone(),
            body_format: Some(format.to_owned()),
            body: Some(self.body.clone()),
            command_key: Some(self.command_key.clone()),
        }
    }
}

impl TryFrom<discussion_pb::SubmittedComment> for SubmittedComment {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::SubmittedComment) -> Result<Self, Refusal> {
        Ok(Self {
            comment_id: pb.comment_id,
            status: pb.status,
            replayed: pb.replayed,
        })
    }
}

impl WireDecode for SubmittedComment {
    type Proto = discussion_pb::SubmittedComment;
}

impl TryFrom<discussion_pb::RemovedComment> for RemovedComment {
    type Error = Refusal;
    fn try_from(pb: discussion_pb::RemovedComment) -> Result<Self, Refusal> {
        Ok(Self {
            comment_id: pb.comment_id,
            status: pb.status,
        })
    }
}

impl WireDecode for RemovedComment {
    type Proto = discussion_pb::RemovedComment;
}

impl WireEncode for CommentsSettingsRequest {
    type Proto = discussion_pb::CommentsSettingsRequest;
    fn to_proto(&self) -> Self::Proto {
        discussion_pb::CommentsSettingsRequest {
            expected_generation: Some(self.expected_generation),
            comments_open: Some(self.comments_open),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Endorsement.

impl From<endorsement_pb::EndorsementState> for EndorsementToken {
    fn from(pb: endorsement_pb::EndorsementState) -> Self {
        Self {
            selected: pb.selected,
            version: pb.version,
            order: pb.order,
        }
    }
}

impl From<endorsement_pb::OwnEndorsementState> for OwnEndorsement {
    fn from(pb: endorsement_pb::OwnEndorsementState) -> Self {
        Self {
            state: pb.state,
            version: pb.version,
            order: pb.order,
            can_endorse: pb.can_endorse,
            blocked_reason: pb.blocked_reason,
        }
    }
}

impl From<endorsement_pb::EndorsementSummary> for EndorsementSummary {
    fn from(pb: endorsement_pb::EndorsementSummary) -> Self {
        Self {
            status: pb.status,
            count: pb.count,
        }
    }
}

impl From<endorsement_pb::WorkEndorsementSummary> for WorkEndorsementSummary {
    fn from(pb: endorsement_pb::WorkEndorsementSummary) -> Self {
        Self {
            status: pb.status,
            count: pb.count,
            revision_id: pb.revision_id,
        }
    }
}

impl From<endorsement_pb::CommentEndorsementSummary> for CommentEndorsementSummary {
    fn from(pb: endorsement_pb::CommentEndorsementSummary) -> Self {
        Self {
            comment_id: pb.comment_id,
            status: pb.status,
            count: pb.count,
        }
    }
}

impl TryFrom<endorsement_pb::EndorsementSummaryList> for EndorsementSummaries {
    type Error = Refusal;
    fn try_from(pb: endorsement_pb::EndorsementSummaryList) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            work: required(pb.work, "missing work endorsement summary")?.into(),
            comments: pb.comments.into_iter().map(Into::into).collect(),
        })
    }
}

impl WireDecode for EndorsementSummaries {
    type Proto = endorsement_pb::EndorsementSummaryList;
}

impl TryFrom<endorsement_pb::OwnEndorsementList> for OwnEndorsements {
    type Error = Refusal;
    fn try_from(pb: endorsement_pb::OwnEndorsementList) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            revision_id: pb.revision_id,
            work: required(pb.work, "missing own work endorsement")?.into(),
            comments: pb
                .comments
                .into_iter()
                .map(|c| {
                    Ok(CommentOwnEndorsement {
                        comment_id: c.comment_id,
                        own: required(c.own, "missing comment own endorsement")?.into(),
                    })
                })
                .collect::<Result<_, Refusal>>()?,
        })
    }
}

impl WireDecode for OwnEndorsements {
    type Proto = endorsement_pb::OwnEndorsementList;
}

impl WireEncode for WorkEndorsementRequest {
    type Proto = endorsement_pb::WorkEndorsementRequest;
    fn to_proto(&self) -> Self::Proto {
        endorsement_pb::WorkEndorsementRequest {
            command_key: Some(self.command_key.clone()),
            expected_order: Some(self.expected_order),
            endorsed: Some(self.endorsed),
            revision_id: Some(self.revision_id.clone()),
        }
    }
}

impl WireEncode for CommentEndorsementRequest {
    type Proto = endorsement_pb::CommentEndorsementRequest;
    fn to_proto(&self) -> Self::Proto {
        endorsement_pb::CommentEndorsementRequest {
            command_key: Some(self.command_key.clone()),
            expected_order: Some(self.expected_order),
            endorsed: Some(self.endorsed),
        }
    }
}

impl TryFrom<endorsement_pb::EndorsementWrite> for EndorsementWrite {
    type Error = Refusal;
    fn try_from(pb: endorsement_pb::EndorsementWrite) -> Result<Self, Refusal> {
        Ok(Self {
            work_id: pb.work_id,
            revision_id: pb.revision_id,
            comment_id: pb.comment_id,
            outcome: pb.outcome,
            endorsement: required(pb.endorsement, "missing endorsement state")?.into(),
            committed: pb.committed.map(Into::into),
            summary: required(pb.summary, "missing endorsement summary")?.into(),
        })
    }
}

impl WireDecode for EndorsementWrite {
    type Proto = endorsement_pb::EndorsementWrite;
}

// ---------------------------------------------------------------------------------------------
// Product Moderation & Reports (contract bindings verified against provider fixtures).

#[cfg(test)]
mod governance {
    use super::super::{moderation_pb, reports_pb};
    use super::{Refusal, comment_format, required};
    use crate::contract::reports::{
        Disposition, ReportKind, ReportQueue, ReportReceipt, ReportResolution, ReportStatus,
        ReportSummary, ResolveReport, SubmitReport,
    };
    use crate::contract::wire::{WireDecode, WireEncode};
    use crate::contract::{
        CommentPostReview, ModerationDecision, ModerationDecisionRequest, ModerationQueue,
        QueueEntry, UnpublishedWork, WorkPostReview,
    };

    impl TryFrom<moderation_pb::WorkPostReview> for WorkPostReview {
        type Error = Refusal;
        fn try_from(pb: moderation_pb::WorkPostReview) -> Result<Self, Refusal> {
            Ok(Self {
                expected_revision_id: pb.expected_revision_id,
                expected_decision_version: pb.expected_decision_version,
            })
        }
    }

    impl WireDecode for WorkPostReview {
        type Proto = moderation_pb::WorkPostReview;
    }

    impl TryFrom<moderation_pb::CommentPostReview> for CommentPostReview {
        type Error = Refusal;
        fn try_from(pb: moderation_pb::CommentPostReview) -> Result<Self, Refusal> {
            Ok(Self {
                expected_version: pb.expected_version,
            })
        }
    }

    impl WireDecode for CommentPostReview {
        type Proto = moderation_pb::CommentPostReview;
    }

    impl TryFrom<moderation_pb::UnpublishedWork> for UnpublishedWork {
        type Error = Refusal;
        fn try_from(pb: moderation_pb::UnpublishedWork) -> Result<Self, Refusal> {
            Ok(Self {
                work_id: pb.work_id,
                revision_id: pb.revision_id,
                decision_version: pb.decision_version,
            })
        }
    }

    impl WireDecode for UnpublishedWork {
        type Proto = moderation_pb::UnpublishedWork;
    }

    impl TryFrom<moderation_pb::ModerationDecision> for ModerationDecision {
        type Error = Refusal;
        fn try_from(pb: moderation_pb::ModerationDecision) -> Result<Self, Refusal> {
            Ok(Self {
                comment_id: pb.comment_id,
                review: pb.review,
                removed: pb.removed,
                version: pb.version,
            })
        }
    }

    impl WireDecode for ModerationDecision {
        type Proto = moderation_pb::ModerationDecision;
    }

    impl TryFrom<moderation_pb::CommentModerationQueue> for ModerationQueue {
        type Error = Refusal;
        fn try_from(pb: moderation_pb::CommentModerationQueue) -> Result<Self, Refusal> {
            Ok(Self {
                pending_total: pb.pending_total,
                items: pb
                    .items
                    .into_iter()
                    .map(|e| {
                        Ok(QueueEntry {
                            comment_id: e.comment_id,
                            work_id: e.work_id,
                            work_title: e.work_title,
                            kind: e.kind,
                            author_display_name: e.author_display_name,
                            body_format: comment_format(&e.body_format)?,
                            body: e.body,
                            body_text: Some(e.body_text),
                            avatar: e.avatar.map(Into::into),
                            created_at: e.created_at_rfc3339,
                            version: e.version,
                            can_decide: e.can_decide,
                        })
                    })
                    .collect::<Result<_, Refusal>>()?,
                next_cursor: pb.next_cursor,
            })
        }
    }

    impl WireDecode for ModerationQueue {
        type Proto = moderation_pb::CommentModerationQueue;
    }

    impl WireEncode for ModerationDecisionRequest {
        type Proto = moderation_pb::ModerationDecisionRequest;
        fn to_proto(&self) -> Self::Proto {
            let action = match self.action.as_str() {
                "approve" => moderation_pb::ModerationAction::Approve,
                "reject" => moderation_pb::ModerationAction::Reject,
                "remove" => moderation_pb::ModerationAction::Remove,
                _ => moderation_pb::ModerationAction::Unspecified,
            };
            moderation_pb::ModerationDecisionRequest {
                expected_version: Some(self.expected_version),
                action: action as i32,
                reason: self.reason.clone(),
            }
        }
    }

    fn report_kind(raw: &str) -> Result<ReportKind, Refusal> {
        match raw {
            "content_work" => Ok(ReportKind::ContentWork),
            "content_comment" => Ok(ReportKind::ContentComment),
            "account_privacy_tech" => Ok(ReportKind::AccountPrivacyTech),
            _ => Err("unknown report kind"),
        }
    }

    fn report_status(raw: &str) -> Result<ReportStatus, Refusal> {
        match raw {
            "open" => Ok(ReportStatus::Open),
            "dismissed" => Ok(ReportStatus::Dismissed),
            "actioned" => Ok(ReportStatus::Actioned),
            "escalated" => Ok(ReportStatus::Escalated),
            "content_changed" => Ok(ReportStatus::ContentChanged),
            _ => Err("unknown report status"),
        }
    }

    impl WireEncode for SubmitReport {
        type Proto = reports_pb::SubmitReportRequest;
        fn to_proto(&self) -> Self::Proto {
            let kind = match self.kind {
                ReportKind::ContentWork => reports_pb::ReportKind::ContentWork,
                ReportKind::ContentComment => reports_pb::ReportKind::ContentComment,
                ReportKind::AccountPrivacyTech => reports_pb::ReportKind::AccountPrivacyTech,
            };
            reports_pb::SubmitReportRequest {
                kind: kind as i32,
                target_id: self.target_id.clone(),
                reason: Some(self.reason.clone()),
                details: self.details.clone(),
                command_key: Some(self.command_key.clone()),
            }
        }
    }

    impl TryFrom<reports_pb::ReportReceipt> for ReportReceipt {
        type Error = Refusal;
        fn try_from(pb: reports_pb::ReportReceipt) -> Result<Self, Refusal> {
            Ok(Self {
                report_id: pb.report_id,
            })
        }
    }

    impl WireDecode for ReportReceipt {
        type Proto = reports_pb::ReportReceipt;
    }

    impl TryFrom<reports_pb::ReportSummary> for ReportSummary {
        type Error = Refusal;
        fn try_from(pb: reports_pb::ReportSummary) -> Result<Self, Refusal> {
            Ok(Self {
                report_id: pb.report_id,
                kind: report_kind(&pb.kind)?,
                work_id: pb.work_id,
                revision_id: pb.revision_id,
                comment_id: pb.comment_id,
                observed_version: pb.observed_version,
                reason: pb.reason,
                status: report_status(&pb.status)?,
                version: pb.version,
                created_at: pb.created_at_rfc3339,
            })
        }
    }

    impl WireDecode for ReportSummary {
        type Proto = reports_pb::ReportSummary;
    }

    impl TryFrom<reports_pb::ReportQueue> for ReportQueue {
        type Error = Refusal;
        fn try_from(pb: reports_pb::ReportQueue) -> Result<Self, Refusal> {
            Ok(Self {
                items: pb
                    .items
                    .into_iter()
                    .map(TryInto::try_into)
                    .collect::<Result<_, Refusal>>()?,
                next_cursor: pb.next_cursor,
            })
        }
    }

    impl WireDecode for ReportQueue {
        type Proto = reports_pb::ReportQueue;
    }

    impl WireEncode for ResolveReport {
        type Proto = reports_pb::ResolveReportRequest;
        fn to_proto(&self) -> Self::Proto {
            let disposition = match self.disposition {
                Disposition::Dismissed => reports_pb::ReportDisposition::Dismissed,
                Disposition::Actioned => reports_pb::ReportDisposition::Actioned,
                Disposition::Escalated => reports_pb::ReportDisposition::Escalated,
                Disposition::ContentChanged => reports_pb::ReportDisposition::ContentChanged,
            };
            reports_pb::ResolveReportRequest {
                expected_version: Some(self.expected_version),
                disposition: disposition as i32,
                reason: Some(self.reason.clone()),
                related_decision_version: self.related_decision_version,
            }
        }
    }

    impl TryFrom<reports_pb::ReportResolution> for ReportResolution {
        type Error = Refusal;
        fn try_from(pb: reports_pb::ReportResolution) -> Result<Self, Refusal> {
            required(
                (!pb.report_id.is_empty()).then_some(()),
                "missing report_id",
            )?;
            Ok(Self {
                report_id: pb.report_id,
                status: report_status(&pb.status)?,
                version: pb.version,
            })
        }
    }

    impl WireDecode for ReportResolution {
        type Proto = reports_pb::ReportResolution;
    }
}
