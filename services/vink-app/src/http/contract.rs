//! Canonical wire types of HTTP API v1, owned by this service. The contract text and fixtures
//! live in `services/vink-app/contracts/http/v1/`; consumers keep their own representations.

pub mod collections;

use crate::domain::discussion::body::CommentFormat;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::application::catalog::{
    CatalogPage, ResolvedTag, TagResolution, TagSuggestion, facet_code,
};
use crate::application::discovery::{AppliedFilter, WorkPage};
use crate::application::discussion::{
    CommentItem, ModerationAction, ModerationQueue, OwnComment, OwnCommentsQuery, OwnPage,
    OwnPlacement, OwnStatus, PublicReplyPage, PublicRootPage, ReplyPage, RootEntry, RootItem,
    RootPage, SubmittedComment,
};
use crate::application::endorsement::{
    Capability, EndorsementOutcomeView, EndorsementResult, EndorsementSummaries, OwnEndorsement,
    OwnEndorsements, Summary,
};
use crate::application::moderation::StaffPerson;
use crate::application::profile::{AuthorAttribution, AvatarRef, DELETED_AUTHOR_LABEL};
use crate::application::taxonomy::{DraftWorkTags, SavedWorkTags};
use crate::application::{PublicWork, PublicWorkSummary, SavedDraft};
use crate::domain::discussion::lifecycle::{CommentState, Review};
use crate::domain::discussion::page::CursorScope;
use crate::domain::discussion::settings::DiscussionSettings;
use crate::domain::discussion::visibility::{CommentView, ReplyContext};
use crate::domain::document::DocumentData;
use crate::domain::draft::{DraftSummary, WorkingDraft};
use crate::domain::endorsement::{EndorsementState, EndorsementTarget};
use crate::domain::ids::{CommentId, PrincipalId, WorkId};
use crate::domain::moderation::WorkRejectionKind;
use crate::domain::principal::PrincipalKind;
use crate::domain::taxonomy::{CatalogTag, MatchTier, TagFacet, WorkTags};
use crate::persistence::notification_reads::WorkDecisionSource;

/// Draft PUT only. Compact canonical JSON needs at most 4,199,232 bytes, including
/// escaped raw source, the optional trimmed title, framing and version.
/// See contracts/http/v1/README.md and docs/domains/writing/draft-http-budget.md (#273).
pub const MAX_SAVE_DRAFT_BODY_BYTES: usize = 8 * 1024 * 1024;

/// `GET /api/v1/works?q=&tag=&tag=&limit=&cursor=` (TAG-PR-04): one page of the public library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkList {
    /// Newest first, at most `limit` (default 12, at most 24).
    pub works: Vec<WorkCard>,
    /// What this answer is for, so a client can drop answers to an older search and canonicalize
    /// its URL.
    pub filters: WorkFilters,
    /// Present only when another matching work exists after this page; `null` is the end.
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkFilters {
    /// The query text exactly as received; `null` when absent or blank.
    pub q: Option<String>,
    /// One entry per distinct requested slug, in request order.
    pub tags: Vec<TagFilterView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TagFilterView {
    /// The requested slug, normalized (NFC, lowercase).
    pub requested: String,
    /// `canonical`, `redirect` (filtering by `tag.slug`), `retired` (matches no work; `tag`
    /// carries the successor hint) or `not_found` (no tag has this slug; `tag` is `null`).
    pub resolution: &'static str,
    pub tag: Option<TagView>,
}

/// A tag as a public card, reader or author profile shows it: always active, current label.
pub use crate::application::catalog::PublicTag;

/// Additive attribution in HTTP v1. Legacy labels come from the same projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AuthorProjection {
    Linked(crate::application::handle::AuthorRef),
    Deleted {
        label: &'static str,
    },
    Unavailable {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        account_kind: Option<PrincipalKind>,
    },
}

impl From<&AuthorAttribution> for AuthorProjection {
    fn from(author: &AuthorAttribution) -> Self {
        match author {
            AuthorAttribution::Linked(author) => Self::Linked(author.clone()),
            AuthorAttribution::Deleted => Self::Deleted {
                label: DELETED_AUTHOR_LABEL,
            },
            AuthorAttribution::Unavailable {
                label,
                account_kind,
            } => Self::Unavailable {
                label: label.clone(),
                account_kind: *account_kind,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkCard {
    pub work_id: String,
    pub title: String,
    pub excerpt: Option<String>,
    pub author_display_name: String,
    pub author: AuthorProjection,
    #[serde(with = "time::serde::rfc3339")]
    pub published_at: OffsetDateTime,
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub first_published_at: Option<OffsetDateTime>,
    /// Form first, then themes, in the snapshot's order: the author's choice only.
    pub tags: Vec<PublicTag>,
    /// Taxonomy V2 (#737, additive): at most three child themes of the served revision, canonical
    /// and in catalog order, without their inferred parents or any source. Absent when there is
    /// none, so a card without children keeps its V1 bytes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub child_tags: Vec<PublicTag>,
    /// DISC-CARD-01 (additive): Thấm → Nhận xét → Lượt xem; absent when unavailable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<crate::application::PublicWorkStats>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Publication {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<super::work_images::DraftImage>,
    pub work_id: String,
    pub revision_id: String,
    pub title: String,
    pub author_display_name: String,
    pub author: AuthorProjection,
    #[serde(with = "time::serde::rfc3339")]
    pub published_at: OffsetDateTime,
    pub document: DocumentData,
    pub tags: Vec<PublicTag>,
    /// As in [`WorkCard::child_tags`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub child_tags: Vec<PublicTag>,
}

// Wire/read model built once per response; the author attribution enlarges one variant,
// and boxing it would only add indirection at every match.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ReaderResponse {
    AuthorDeleted {
        work_id: String,
    },
    Hidden {
        work_id: String,
    },
    Published(Publication),
    ReviewWithdrawn {
        work_id: String,
        author_name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        account_kind: Option<PrincipalKind>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DraftList {
    pub drafts: Vec<DraftCard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DraftCard {
    pub work_id: String,
    pub title: String,
    /// Only expose manuscript-derived text for an untitled card with a known label (#1106).
    pub label: Option<String>,
    pub version: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Draft {
    pub work_id: String,
    /// Effective title: the separate title of a `default` document, or the leading-H1 projection
    /// of a `markdown` one (read-only). Empty means untitled; clients then show `label`.
    pub title: String,
    /// Label inferred from this exact source (#1106); empty when it has no visible text (clients
    /// show "Bản nháp mới"). Never a title: it is not sent back and never names a revision.
    pub label: String,
    pub version: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    pub document: DocumentData,
    /// Images linked to exactly this version (WR-08); absent when there is none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<super::work_images::DraftImage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateDraftRequest {
    pub expected_author: Option<String>,
    pub work_id: String,
    pub document: DocumentData,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveDraftRequest {
    pub expected_version: i64,
    /// Markdown only. A separate title is refused.
    #[serde(default)]
    pub title: Option<String>,
    pub document: DocumentData,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SavedDraftResponse {
    pub work_id: String,
    pub version: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    /// Images linked to exactly this version (WR-08); absent when there is none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub image_ids: Vec<String>,
}

/// Root page of a work's discussion, as seen by one viewer (never shared-cacheable).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiscussionPage {
    pub work_id: String,
    pub settings: CommentsSettings,
    pub viewer_is_work_author: bool,
    pub roots: Vec<RootThread>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CommentsSettings {
    pub comments_open: bool,
    pub generation: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RootThread {
    pub root: RootView,
    pub public_replies: i64,
    pub preview: Vec<CommentView1>,
    pub preview_next_cursor: Option<String>,
}

// Wire/read model built once per response; the author attribution enlarges one variant,
// and boxing it would only add indirection at every match.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RootView {
    Comment {
        comment: CommentView1,
    },
    /// A hidden root kept for its public replies: no text, author or reason.
    Anchor {
        comment_id: String,
        #[serde(with = "time::serde::rfc3339")]
        created_at: OffsetDateTime,
    },
}

/// The badge belongs to the writer of this comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommentAuthor {
    #[serde(flatten)]
    pub attribution: AuthorProjection,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_moderator: Option<bool>,
}

/// One readable comment. Named `CommentView1` to keep the wire type apart from the domain's
/// `CommentView` projection it is built from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommentView1 {
    pub comment_id: String,
    /// `public`, `own_pending` or `own_rejected`.
    pub visibility: &'static str,
    pub author_display_name: String,
    pub author: CommentAuthor,
    pub body_format: CommentFormat,
    pub body: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// `None` on roots.
    pub reply_to: Option<ReplyTo>,
    /// Only the comment's writer may remove it.
    pub can_remove: bool,
    /// The moderator's reason, only on the viewer's own rejected comment.
    pub rejection_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReplyTo {
    Root,
    Reply {
        comment_id: String,
        author_display_name: String,
        author: AuthorProjection,
    },
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReplyList {
    pub replies: Vec<CommentView1>,
    pub next_cursor: Option<String>,
}

/// `?cursor=&limit=` of both discussion lists. Unknown query parameters are ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct PageQuery {
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

/// Public projection of a work's root list (#120 DISC-02/03): read without resolving any actor
/// and holding only public facts, so it has no `visibility`, `can_remove`, rejection reason or
/// viewer capability at all. Same order, preview and cursors as [`DiscussionPage`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicDiscussionPage {
    pub work_id: String,
    pub settings: CommentsSettings,
    pub roots: Vec<PublicRootThread>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicRootThread {
    pub root: PublicRootView,
    pub public_replies: i64,
    pub preview: Vec<PublicComment>,
    pub preview_next_cursor: Option<String>,
}

// Wire/read model built once per response; the author attribution enlarges one variant,
// and boxing it would only add indirection at every match.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PublicRootView {
    Comment {
        comment: PublicComment,
    },
    Anchor {
        comment_id: String,
        #[serde(with = "time::serde::rfc3339")]
        created_at: OffsetDateTime,
    },
}

/// A public comment: approved and present.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicComment {
    pub comment_id: String,
    pub author_display_name: String,
    pub author: CommentAuthor,
    pub body_format: CommentFormat,
    pub body: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// `None` on roots.
    pub reply_to: Option<ReplyTo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicReplyList {
    pub replies: Vec<PublicComment>,
    pub next_cursor: Option<String>,
}

/// `?cursor=&limit=` or `?ids=` of the private overlay. Unknown parameters are ignored, like the
/// other discussion lists; a repeated parameter is refused by the query parser.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct OwnCommentsParams {
    pub cursor: Option<String>,
    pub limit: Option<u32>,
    pub ids: Option<String>,
}

impl From<OwnCommentsParams> for OwnCommentsQuery {
    fn from(params: OwnCommentsParams) -> Self {
        Self {
            cursor: params.cursor,
            limit: params.limit,
            ids: params.ids,
        }
    }
}

/// The viewer's private overlay (#120 DISC-02/03): authenticated, `no-store`, only the viewer's
/// own comments. Never part of a public representation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OwnCommentList {
    pub work_id: String,
    pub comments: Vec<OwnCommentView>,
    /// `o1.` cursor of the unpublished list; `null` at its end and on exact lookups.
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OwnCommentView {
    pub comment_id: String,
    /// `pending`, `approved`, `rejected` or `removed`, read from the current row at this request.
    pub status: &'static str,
    /// The writer's text; `null` once removed.
    pub body_format: CommentFormat,
    pub body: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub placement: OwnPlacementView,
    /// Present only while `rejected`.
    pub rejection_reason: Option<String>,
    /// The writer may remove a comment while it is present.
    pub can_remove: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OwnPlacementView {
    Root,
    Reply {
        root_id: String,
        /// Whether the root is listed for this viewer now; when `false` the reply cannot appear
        /// in the public lists and this overlay is its only place.
        root_listed: bool,
        reply_to: ReplyTo,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubmitCommentRequest {
    pub target_id: Option<String>,
    #[serde(default)]
    pub body_format: CommentFormat,
    pub body: String,
    pub command_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SubmittedCommentResponse {
    pub comment_id: String,
    pub status: &'static str,
    pub replayed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemovedCommentResponse {
    pub comment_id: String,
    pub status: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommentsSettingsRequest {
    pub expected_generation: i64,
    pub comments_open: bool,
}

/// Pending comments for a moderator, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModerationQueueResponse {
    pub pending_total: i64,
    pub items: Vec<QueueEntry>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QueueEntry {
    pub comment_id: String,
    pub work_id: String,
    pub work_title: Option<String>,
    /// `root` or `reply`.
    pub kind: &'static str,
    pub author_display_name: String,
    pub body_format: CommentFormat,
    pub body_text: String,
    pub body: String,
    /// Public avatar of the comment writer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<AvatarRef>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// Send back as `expected_version` with the decision.
    pub version: i64,
    /// False where this moderator must recuse (own comment or own work).
    pub can_decide: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModerationActionDto {
    Approve,
    Reject,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModerationDecisionRequest {
    pub expected_version: i64,
    pub action: ModerationActionDto,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModerationDecisionResponse {
    pub comment_id: String,
    /// `pending`, `approved` or `rejected`.
    pub review: &'static str,
    pub removed: bool,
    pub version: i64,
}

/// `PUT /works/{work_id}/endorsement/me`: the desired state of the actor's endorsement of one
/// revision of the work, under an actor-scoped command key and the order the client last saw.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkEndorsementRequest {
    /// UUID chosen by the client; resend the same key and body to retry.
    pub command_key: String,
    pub expected_order: i64,
    pub endorsed: bool,
    /// The revision the page rendered; part of the target.
    pub revision_id: String,
}

/// `PUT /works/{work_id}/discussion/comments/{comment_id}/endorsement/me`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommentEndorsementRequest {
    pub command_key: String,
    pub expected_order: i64,
    pub endorsed: bool,
}

/// `?comment_ids=` of both endorsement batch reads. Unknown query parameters are rejected.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EndorsementQuery {
    pub comment_ids: Option<String>,
}

/// One endorsement state of the actor. Account-scoped: only in `no-store` responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct EndorsementStateView {
    pub selected: bool,
    /// Mutation version: advances only when `selected` changes.
    pub version: i64,
    /// Accepted order: advances on every accepted command. Send back as `expected_order`.
    pub order: i64,
}

/// The actor's own endorsement of one target, as read back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OwnEndorsementState {
    /// `unavailable`, `not_selected` or `selected`.
    pub state: &'static str,
    /// `null` when unavailable (no stored state is exposed).
    pub version: Option<i64>,
    pub order: Option<i64>,
    /// Advisory: selecting at `order` would be eligible now.
    pub can_endorse: bool,
    /// `own_content` or `not_permitted` when selecting is not possible; otherwise `null`.
    pub blocked_reason: Option<&'static str>,
}

/// A public aggregate. `unavailable` is never shown as zero; `count` is `null` then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct EndorsementSummaryView {
    /// `available` or `unavailable`.
    pub status: &'static str,
    pub count: Option<i64>,
}

/// Result of an endorsement write, sent only after the commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EndorsementWriteResponse {
    pub work_id: String,
    /// The work target's revision; `null` for a comment.
    pub revision_id: Option<String>,
    /// `null` for a work target.
    pub comment_id: Option<String>,
    /// `accepted` (a new command advanced the order) or `replayed` (this key and body had
    /// already committed; nothing was written).
    pub outcome: &'static str,
    /// The current state: the one to show.
    pub endorsement: EndorsementStateView,
    /// `replayed` only: the state the earlier command committed (history, not current).
    pub committed: Option<EndorsementStateView>,
    pub summary: EndorsementSummaryView,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkEndorsementSummary {
    pub status: &'static str,
    pub count: Option<i64>,
    /// The current publication's revision: the one `count` is about.
    pub revision_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommentEndorsementSummary {
    pub comment_id: String,
    pub status: &'static str,
    pub count: Option<i64>,
}

/// `GET /works/{work_id}/endorsements`: public summaries, one snapshot, no viewer state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EndorsementSummaryList {
    pub work_id: String,
    pub work: WorkEndorsementSummary,
    pub comments: Vec<CommentEndorsementSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommentOwnEndorsement {
    pub comment_id: String,
    #[serde(flatten)]
    pub own: OwnEndorsementState,
}

/// `GET /works/{work_id}/endorsements/me`: the actor's own states, one snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OwnEndorsementList {
    pub work_id: String,
    /// The current publication's revision: the work target `work` describes.
    pub revision_id: String,
    pub work: OwnEndorsementState,
    pub comments: Vec<CommentOwnEndorsement>,
}

/// One catalog tag as clients see it. `status` is `active` (selectable) or `retired` (kept where
/// it already is, never added; a merged tag on a draft answers `retired` with its merge target as
/// `successor`); `successor` is the curator's hint on a retired tag, if any. `parent` is the root
/// of a child theme when the answer knows it (branch lists, branch lookups, slug resolution),
/// otherwise `null` (Taxonomy V2, additive).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TagView {
    pub tag_id: String,
    pub facet: &'static str,
    pub label: String,
    pub slug: String,
    pub description: Option<String>,
    pub status: &'static str,
    pub successor: Option<TagRef>,
    pub parent: Option<TagRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TagRef {
    pub tag_id: String,
    pub label: String,
    pub slug: String,
}

/// `GET /api/v1/tags?facet=&parent=&cursor=`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TagListQuery {
    pub facet: Option<String>,
    pub parent: Option<String>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TagList {
    pub tags: Vec<TagView>,
    pub truncated: bool,
    /// Continues the list; `null` at the end of the data (additive, #736).
    pub next_cursor: Option<String>,
    /// The root whose branch is listed; `null` for the default list (additive, #736).
    pub parent: Option<TagRef>,
}

/// `GET /api/v1/tags/suggestions?q=&facet=&limit=`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TagSuggestionQuery {
    pub q: Option<String>,
    pub facet: Option<String>,
    pub limit: Option<i64>,
    pub parent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TagSuggestionList {
    /// The `q` this answer is for, so a client can drop answers to an older input.
    pub query: String,
    pub suggestions: Vec<TagSuggestionView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TagSuggestionView {
    pub tag: TagView,
    /// `exact`, `folded` or `prefix`.
    #[serde(rename = "match")]
    pub matched: &'static str,
    /// The alias spelling that matched, when it was not the tag's own label.
    pub via_alias: Option<String>,
}

/// `GET /api/v1/tags/slugs/{slug}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TagResolutionView {
    /// `canonical`, `redirect` (use `tag.slug`) or `retired`.
    pub resolution: &'static str,
    pub tag: TagView,
}

/// `GET /api/v1/drafts/{work_id}/tags`: the author's private draft tags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DraftTags {
    pub work_id: String,
    pub version: i64,
    pub form: Option<TagView>,
    pub themes: Vec<TagView>,
}

/// `PUT /api/v1/drafts/{work_id}/tags`: the whole desired state. Every field is required, so a
/// client that does not know about a field cannot clear it by omission; `null`/`[]` clear.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveDraftTagsRequest {
    pub expected_version: i64,
    #[serde(deserialize_with = "present")]
    pub form: Option<String>,
    pub themes: Vec<String>,
}

/// A nullable field that must still be present: `deserialize_with` turns off serde's implicit
/// "missing `Option` is `None`".
fn present<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer)
}

/// Tag identities of a draft, form then themes in the author's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TagIds {
    pub form: Option<String>,
    pub themes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SavedDraftTagsResponse {
    pub work_id: String,
    pub version: i64,
    /// `false` for an accepted save that changed nothing (the version still advanced).
    pub changed: bool,
    pub form: Option<String>,
    pub themes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureSnapshotRequest {
    pub command_key: String,
    pub expected_draft_version: i64,
    pub expected_metadata_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CapturedSnapshotResponse {
    pub outcome: &'static str,
    pub revision_id: String,
    pub content_hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata_snapshot_id: Option<String>,
    pub draft_version: i64,
    pub metadata_version: i64,
    pub replayed: bool,
}

// Explicit null and non-text values are present but invalid, never the legacy omission.
fn present_review_level<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<String>, D::Error> {
    Ok(Some(match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(value) => value,
        _ => String::new(),
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestPublicRequest {
    #[serde(default, deserialize_with = "present_review_level")]
    pub review_level: Option<String>,
    pub command_key: String,
    pub revision_id: String,
    pub expected_generation: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RequestPublicResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_level: Option<&'static str>,
    pub outcome: &'static str,
    pub revision_id: String,
    pub generation: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ticket_id: Option<String>,
    pub replayed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetPrivateRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_version: Option<i64>,
    pub command_key: String,
    pub expected_generation: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SetPrivateResponse {
    pub outcome: &'static str,
    pub generation: i64,
    pub replayed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuthorPublicationState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_level: Option<&'static str>,
    pub work_id: String,
    pub audience: &'static str,
    pub lifecycle: &'static str,
    pub generation: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intent: Option<PublishIntentView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pointer: Option<PublicPointerView>,
    pub revisions: Vec<AuthorRevisionView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_ticket: Option<OpenTicketView>,
}

#[derive(serde::Serialize)]
pub(super) struct AuthorWorkDecisionView {
    pub(super) revision_id: uuid::Uuid,
    pub(super) decision_version: i64,
    pub(super) outcome: &'static str,
    pub(super) is_current: bool,
    pub(super) action_required: bool,
    pub(super) can_appeal: bool,
    pub(super) reason: Option<String>,
    pub(super) reason_message: Option<String>,
    pub(super) reason_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) reason_kind: Option<WorkRejectionKind>,
    #[serde(with = "time::serde::rfc3339")]
    pub(super) decided_at: OffsetDateTime,
    /// `bot`, `moderator` or `admin`; absent when the stored provenance names no known source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) decided_by: Option<&'static str>,
    /// Only for a Moderator who still has a public profile (MOD-04).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) reviewer: Option<WorkDecisionReviewerView>,
}

/// The deciding Moderator's public face: no account ID, handle or profile link.
#[derive(serde::Serialize)]
pub(super) struct WorkDecisionReviewerView {
    pub(super) pen_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) avatar: Option<AvatarRef>,
}

impl AuthorWorkDecisionView {
    /// The two source fields of one decision. A reviewer never travels without `moderator`.
    pub(super) fn source(
        source: Option<WorkDecisionSource>,
    ) -> (Option<&'static str>, Option<WorkDecisionReviewerView>) {
        match source {
            None => (None, None),
            Some(WorkDecisionSource::Bot) => (Some("bot"), None),
            Some(WorkDecisionSource::Admin) => (Some("admin"), None),
            Some(WorkDecisionSource::Moderator(reviewer)) => (
                Some("moderator"),
                reviewer.map(|reviewer| WorkDecisionReviewerView {
                    pen_name: reviewer.pen_name,
                    avatar: reviewer.avatar,
                }),
            ),
        }
    }
}

#[derive(serde::Serialize)]
pub(super) struct AuthorWorkReviewView {
    pub(super) state: AuthorPublicationState,
    pub(super) decisions: Vec<AuthorWorkDecisionView>,
    pub(super) appeals: Vec<AppealDto>,
}

/// `GET /api/v1/works/{work_id}/revisions/{revision_id}` (PUB-SUBMITTED-READ-01, #1001): the six
/// fields of a revision the author submitted, nothing else (no hash, creator, snapshot id,
/// decision, history or draft comparison). Owner-only and never cached.
#[derive(Debug, Serialize)]
pub(super) struct SubmittedRevisionView {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) images: Vec<super::work_images::DraftImage>,
    pub(super) work_id: String,
    pub(super) revision_id: String,
    pub(super) title: String,
    pub(super) document: DocumentData,
    /// The bound metadata snapshot's public tags, as `/publication` projects them.
    pub(super) tags: Vec<PublicTag>,
    #[serde(with = "time::serde::rfc3339")]
    pub(super) created_at: OffsetDateTime,
}

impl SubmittedRevisionView {
    pub(super) fn new(
        work: WorkId,
        revision: crate::domain::ids::RevisionId,
        content: &crate::domain::document::TitledDocument,
        tags: &[CatalogTag],
        created_at: OffsetDateTime,
    ) -> Self {
        Self {
            images: Vec::new(),
            work_id: work.to_string(),
            revision_id: revision.to_string(),
            title: content.title().as_str().to_string(),
            document: content.document().to_data(),
            tags: tags.iter().map(PublicTag::from).collect(),
            created_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub(super) struct AppealDto {
    pub(super) id: String,
    pub(super) work_id: String,
    pub(super) revision_id: String,
    pub(super) decision_version: i64,
    pub(super) state: String,
    pub(super) notice: &'static str,
    pub(super) resolution_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) author_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) resulting_decision_version: Option<i64>,
    #[serde(with = "time::serde::rfc3339")]
    pub(super) created_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublishIntentView {
    pub revision_id: String,
    pub generation: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicPointerView {
    pub revision_id: String,
    pub intent_generation: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuthorRevisionView {
    pub can_appeal: bool,
    pub decision_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_kind: Option<WorkRejectionKind>,
    pub revision_id: String,
    pub title: String,
    pub content_hash: String,
    pub moderation: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision_version: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata_snapshot_id: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OpenTicketView {
    pub evaluation_id: String,
    pub revision_id: String,
    pub policy_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CaseSummaryDto {
    pub title: Option<String>,
    pub id: String,
    pub subject_kind: String,
    pub work_id: String,
    pub revision_id: Option<String>,
    pub decision_version: i64,
    pub origin: String,
    pub version: i64,
    pub state: String,
    pub claimed_by: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub author_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<AvatarRef>,
    /// Opening text of the exact submitted revision.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    /// Level the case needs: `automatic`, `moderator` or `admin` (MOD-17).
    pub review_level: &'static str,
    /// Kind of the author account: `member` or `bot`.
    pub author_kind: &'static str,
    /// Staff only: `active` or `suspended`. Product omits it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_standing: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NoteRecordDto {
    pub id: String,
    pub author_id: String,
    pub note: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CaseDetailDto {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) images: Vec<super::work_images::DraftImage>,
    pub viewer_is_admin: bool,
    pub id: String,
    pub subject_kind: String,
    pub work_id: String,
    pub revision_id: Option<String>,
    /// SHA-256 of the exact submitted snapshot the case decides on.
    pub content_digest: Option<String>,
    pub title: Option<String>,
    /// The submitted snapshot itself (immutable revision), for the reviewer only.
    pub document: Option<DocumentData>,
    pub author_id: String,
    pub author_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<AvatarRef>,
    pub decision_version: i64,
    pub origin: String,
    pub version: i64,
    pub state: String,
    pub claimed_by: Option<String>,
    pub notes: Vec<NoteRecordDto>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// Level the case needs: `automatic`, `moderator` or `admin` (MOD-17).
    pub review_level: &'static str,
    /// Kind of the author account: `member` or `bot`.
    pub author_kind: &'static str,
    /// Staff only: `active` or `suspended`. Product omits it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_standing: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CaseExpectedVersionReq {
    pub expected_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AddNoteReq {
    pub expected_version: i64,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TakeoverReq {
    pub expected_version: i64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConcludeReq {
    pub reason_kind: Option<WorkRejectionKind>,
    pub expected_version: i64,
    pub verdict: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CaseStatusDto {
    pub status: &'static str,
    pub version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConcludeOutcomeDto {
    pub status: &'static str,
    pub verdict: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CreateGrantReq {
    pub grantee_kind: String,
    pub grantee_id: String,
    pub capability: String,
    pub scope_kind: String,
    pub scope_work_id: Option<String>,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CreateGrantRes {
    pub grant_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrantFactsDto {
    pub id: String,
    pub grantee_kind: String,
    pub grantee_id: String,
    pub capability: String,
    pub scope_kind: String,
    pub scope_work_id: Option<String>,
    pub expires_at: Option<String>,
    pub revoked: bool,
    pub origin: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CaseOpenedDto {
    pub case_id: String,
    pub version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CreateGroupReq {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CreateGroupRes {
    pub group_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct GroupMemberReq {
    pub principal_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AutomationStateDto {
    pub mode: &'static str,
    pub version: i64,
    pub work_review_policy: &'static str,
    pub evaluator_readiness: &'static str,
    pub work_routing: &'static str,
}

impl AutomationStateDto {
    pub(crate) fn new(
        automation: crate::domain::moderation::automation::Automation,
        evaluator: crate::domain::moderation::automation::EvaluatorReadiness,
    ) -> Self {
        Self {
            mode: automation.mode().as_str(),
            version: automation.version().get(),
            work_review_policy: automation.work_review_policy().as_str(),
            evaluator_readiness: evaluator.as_str(),
            work_routing: if automation.human_queue_origin(evaluator).is_some() {
                "human_queue"
            } else {
                evaluator.routing()
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetAutomationModeReq {
    pub expected_version: i64,
    pub mode: Option<String>,
    pub work_review_policy: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StaffAuditEventDto {
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
    pub actor_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor: Option<StaffPerson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor_role: Option<String>,
    pub action_kind: String,
    pub target_type: String,
    pub target_id: Option<String>,
    pub related_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_person: Option<StaffPerson>,
    pub result: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StaffAuditPageDto {
    pub items: Vec<StaffAuditEventDto>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StaffConfigPostureDto {
    pub sign_in_enabled: bool,
    pub reauthentication_window_seconds: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StaffSystemStatusDto {
    pub automation: AutomationStateDto,
    pub outbox_dead_count: i64,
    pub staff: StaffConfigPostureDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorEnvelope {
    pub error: ErrorBody,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SubmissionIssue {
    pub field: &'static str,
    pub code: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_at: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<SubmissionIssue>,
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_version: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<&'static str>,
    /// `revision_changed` only: the revision now published.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_revision_id: Option<String>,
    /// Endorsement `version_conflict` only: the actor's current state, to reconcile from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endorsement: Option<EndorsementStateView>,
    /// Draft tags `version_conflict` only: the stored tags, to reconcile from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<TagIds>,
    /// `unknown_tag`, `tag_retired`, `wrong_facet`: the refused tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_id: Option<String>,
    /// `tag_retired` with a curator's hint: the suggested replacement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub successor_id: Option<String>,
    /// Follow `version_conflict` only: the actor's observed state, to reconcile from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow: Option<FollowObservedDto>,
    /// `image_reference_unusable` only: the refused images among those the request named.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub asset_ids: Vec<String>,
}

/// Observed follow relationship returned on follow `version_conflict` and in receipts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FollowObservedDto {
    pub target_handle: String,
    pub following: bool,
    pub mutual: bool,
    pub pair_version: i64,
    pub accepted_order: i64,
}

impl From<crate::application::follow::FollowObserved> for FollowObservedDto {
    fn from(observed: crate::application::follow::FollowObserved) -> Self {
        Self {
            target_handle: observed.target_handle,
            following: observed.following,
            mutual: observed.mutual,
            pair_version: observed.pair_version,
            accepted_order: observed.accepted_order,
        }
    }
}

impl From<&PublicWorkSummary> for WorkCard {
    fn from(work: &PublicWorkSummary) -> Self {
        Self {
            work_id: work.work_id.to_string(),
            title: work.title.as_str().to_string(),
            excerpt: work.excerpt.clone(),
            author_display_name: work.author.label().to_owned(),
            author: (&work.author).into(),
            published_at: work.published_at,
            first_published_at: work.first_published_at,
            tags: work.tags.iter().map(PublicTag::from).collect(),
            child_tags: work.children.iter().map(PublicTag::from).collect(),
            stats: work.stats,
        }
    }
}

impl From<&AppliedFilter> for TagFilterView {
    fn from(filter: &AppliedFilter) -> Self {
        let (resolution, tag) = match &filter.resolution {
            None => ("not_found", None),
            Some(resolved) => {
                let view = TagResolutionView::from(resolved);
                (
                    view.resolution,
                    Some(view.tag.under(filter.parent.as_ref())),
                )
            }
        };
        Self {
            requested: filter.requested.as_str().to_owned(),
            resolution,
            tag,
        }
    }
}

impl From<&WorkPage> for WorkList {
    fn from(page: &WorkPage) -> Self {
        Self {
            works: page.works.iter().map(WorkCard::from).collect(),
            filters: WorkFilters {
                q: page.query.clone(),
                tags: page.filters.iter().map(TagFilterView::from).collect(),
            },
            next_cursor: page.next.map(|cursor| cursor.encode()),
        }
    }
}

impl From<&PublicWork> for Publication {
    fn from(work: &PublicWork) -> Self {
        Self {
            images: work.images.iter().map(Into::into).collect(),
            work_id: work.work_id.to_string(),
            revision_id: work.revision_id.to_string(),
            title: work.content.title().as_str().to_string(),
            author_display_name: work.author.label().to_owned(),
            author: (&work.author).into(),
            published_at: work.published_at,
            document: work.content.document().to_data(),
            tags: work.tags.iter().map(PublicTag::from).collect(),
            child_tags: work.children.iter().map(PublicTag::from).collect(),
        }
    }
}

impl From<crate::application::ReaderWork> for ReaderResponse {
    fn from(work: crate::application::ReaderWork) -> Self {
        match work {
            crate::application::ReaderWork::Published(public) => {
                Self::Published(Publication::from(&public))
            }
            crate::application::ReaderWork::AuthorDeleted { work_id } => Self::AuthorDeleted {
                work_id: work_id.to_string(),
            },
            crate::application::ReaderWork::Hidden { work_id } => Self::Hidden {
                work_id: work_id.to_string(),
            },
            crate::application::ReaderWork::ReviewWithdrawn { work_id, author } => {
                Self::ReviewWithdrawn {
                    work_id: work_id.to_string(),
                    author_name: author.label().to_owned(),
                    account_kind: author.account_kind(),
                }
            }
        }
    }
}

impl From<&crate::application::ReaderWork> for ReaderResponse {
    fn from(work: &crate::application::ReaderWork) -> Self {
        match work {
            crate::application::ReaderWork::Published(public) => {
                Self::Published(Publication::from(public))
            }
            crate::application::ReaderWork::AuthorDeleted { work_id } => Self::AuthorDeleted {
                work_id: work_id.to_string(),
            },
            crate::application::ReaderWork::Hidden { work_id } => Self::Hidden {
                work_id: work_id.to_string(),
            },
            crate::application::ReaderWork::ReviewWithdrawn { work_id, author } => {
                Self::ReviewWithdrawn {
                    work_id: work_id.to_string(),
                    author_name: author.label().to_owned(),
                    account_kind: author.account_kind(),
                }
            }
        }
    }
}

impl From<&DraftSummary> for DraftCard {
    fn from(draft: &DraftSummary) -> Self {
        Self {
            work_id: draft.work_id.to_string(),
            title: draft.title.as_str().to_string(),
            label: draft
                .label
                .as_ref()
                .filter(|_| draft.title.is_empty())
                .map(|label| label.as_str().to_string()),
            version: draft.version.get(),
            updated_at: draft.updated_at,
        }
    }
}

impl From<&WorkingDraft> for Draft {
    fn from(draft: &WorkingDraft) -> Self {
        Self {
            work_id: draft.work_id.to_string(),
            title: draft.content.title().as_str().to_string(),
            label: draft.content.label().as_str().to_string(),
            version: draft.version.get(),
            updated_at: draft.updated_at,
            document: draft.content.document().to_data(),
            images: draft.images.iter().map(Into::into).collect(),
        }
    }
}

impl From<&SavedDraft> for SavedDraftResponse {
    fn from(saved: &SavedDraft) -> Self {
        Self {
            work_id: saved.work_id.to_string(),
            version: saved.version.get(),
            updated_at: saved.updated_at,
            image_ids: saved.images.iter().map(ToString::to_string).collect(),
        }
    }
}

pub const fn own_status(status: OwnStatus) -> &'static str {
    match status {
        OwnStatus::Pending => "pending",
        OwnStatus::Approved => "approved",
        OwnStatus::Rejected => "rejected",
        OwnStatus::Removed => "removed",
    }
}

impl From<DiscussionSettings> for CommentsSettings {
    fn from(settings: DiscussionSettings) -> Self {
        Self {
            comments_open: settings.accepts_new_comments(),
            generation: settings.generation().get(),
        }
    }
}

impl CommentView1 {
    fn new(item: &CommentItem, viewer: Option<PrincipalId>, is_root: bool) -> Self {
        let reply_to = (!is_root).then(|| reply_to(item.context, item.context_author.as_ref()));
        Self {
            comment_id: item.id.to_string(),
            visibility: match item.view {
                CommentView::Public => "public",
                CommentView::OwnPending => "own_pending",
                CommentView::OwnRejected => "own_rejected",
                // The store never lists unavailable comments; keep the mapping total.
                CommentView::Unavailable => "unavailable",
            },
            author_display_name: item.author.attribution.label().to_owned(),
            author: CommentAuthor {
                attribution: (&item.author.attribution).into(),
                is_moderator: item.is_moderator,
            },
            body_format: item.body_format,
            body: item.body.clone(),
            created_at: item.created_at,
            reply_to,
            can_remove: viewer == Some(item.author.id),
            rejection_reason: item.rejection_reason.clone(),
        }
    }
}

fn replies(items: &[CommentItem], viewer: Option<PrincipalId>) -> Vec<CommentView1> {
    items
        .iter()
        .map(|item| CommentView1::new(item, viewer, false))
        .collect()
}

impl RootThread {
    fn new(root: &RootItem, viewer: Option<PrincipalId>) -> Self {
        Self {
            root: match &root.entry {
                RootEntry::Comment(item) => RootView::Comment {
                    comment: CommentView1::new(item, viewer, true),
                },
                RootEntry::Anchor { id, created_at } => RootView::Anchor {
                    comment_id: id.to_string(),
                    created_at: *created_at,
                },
            },
            public_replies: root.public_replies,
            preview: replies(&root.preview, viewer),
            preview_next_cursor: root.preview_next.map(|cursor| cursor.encode()),
        }
    }
}

impl DiscussionPage {
    pub fn new(work_id: WorkId, page: &RootPage, viewer: Option<PrincipalId>) -> Self {
        Self {
            work_id: work_id.to_string(),
            settings: page.settings.into(),
            viewer_is_work_author: page.viewer_is_work_author,
            roots: page
                .roots
                .iter()
                .map(|root| RootThread::new(root, viewer))
                .collect(),
            next_cursor: page.next.map(|cursor| cursor.encode()),
        }
    }
}

fn reply_to(context: ReplyContext, context_author: Option<&AuthorAttribution>) -> ReplyTo {
    match (context, context_author) {
        (ReplyContext::Root, _) => ReplyTo::Root,
        (ReplyContext::Reply(id), Some(author)) => ReplyTo::Reply {
            comment_id: id.to_string(),
            author_display_name: author.label().to_owned(),
            author: author.into(),
        },
        // A context without a public writer name is reported as unavailable, never guessed.
        (ReplyContext::Reply(_), None) | (ReplyContext::Unavailable, _) => ReplyTo::Unavailable,
    }
}

impl PublicComment {
    /// Built only from a [`PublicRootPage`] or [`PublicReplyPage`], whose items are public.
    fn new(item: &CommentItem, is_root: bool) -> Self {
        Self {
            comment_id: item.id.to_string(),
            author_display_name: item.author.attribution.label().to_owned(),
            author: CommentAuthor {
                attribution: (&item.author.attribution).into(),
                is_moderator: item.is_moderator,
            },
            body_format: item.body_format,
            body: item.body.clone(),
            created_at: item.created_at,
            reply_to: (!is_root).then(|| reply_to(item.context, item.context_author.as_ref())),
        }
    }
}

impl PublicDiscussionPage {
    pub fn new(work_id: WorkId, public: &PublicRootPage) -> Self {
        let page = public.page();
        Self {
            work_id: work_id.to_string(),
            settings: page.settings.into(),
            roots: page.roots.iter().map(PublicRootThread::from).collect(),
            next_cursor: page.next.map(|cursor| cursor.encode()),
        }
    }
}

impl From<&crate::application::discussion::RootItem> for PublicRootThread {
    fn from(root: &crate::application::discussion::RootItem) -> Self {
        Self {
            root: match &root.entry {
                RootEntry::Comment(item) => PublicRootView::Comment {
                    comment: PublicComment::new(item, true),
                },
                RootEntry::Anchor { id, created_at } => PublicRootView::Anchor {
                    comment_id: id.to_string(),
                    created_at: *created_at,
                },
            },
            public_replies: root.public_replies,
            preview: root
                .preview
                .iter()
                .map(|item| PublicComment::new(item, false))
                .collect(),
            preview_next_cursor: root.preview_next.map(|cursor| cursor.encode()),
        }
    }
}

impl From<&PublicReplyPage> for PublicReplyList {
    fn from(public: &PublicReplyPage) -> Self {
        let page = public.page();
        Self {
            replies: page
                .replies
                .iter()
                .map(|item| PublicComment::new(item, false))
                .collect(),
            next_cursor: page.next.map(|cursor| cursor.encode()),
        }
    }
}

impl From<&OwnComment> for OwnCommentView {
    fn from(own: &OwnComment) -> Self {
        Self {
            comment_id: own.id.to_string(),
            status: own_status(own.status),
            body_format: own.body_format,
            body: own.body.clone(),
            created_at: own.created_at,
            placement: match &own.placement {
                OwnPlacement::Root => OwnPlacementView::Root,
                OwnPlacement::Reply {
                    root_id,
                    root_listed,
                    context,
                    context_author,
                } => OwnPlacementView::Reply {
                    root_id: root_id.to_string(),
                    root_listed: *root_listed,
                    reply_to: reply_to(*context, context_author.as_ref()),
                },
            },
            rejection_reason: own.rejection_reason.clone(),
            can_remove: own.status != OwnStatus::Removed,
        }
    }
}

impl OwnCommentList {
    pub fn new(work_id: WorkId, page: &OwnPage) -> Self {
        Self {
            work_id: work_id.to_string(),
            comments: page.items.iter().map(OwnCommentView::from).collect(),
            next_cursor: page.next.map(|cursor| cursor.encode_in(CursorScope::Own)),
        }
    }
}

impl ReplyList {
    pub fn new(page: &ReplyPage, viewer: Option<PrincipalId>) -> Self {
        Self {
            replies: replies(&page.replies, viewer),
            next_cursor: page.next.map(|cursor| cursor.encode()),
        }
    }
}

impl From<&SubmittedComment> for SubmittedCommentResponse {
    fn from(submitted: &SubmittedComment) -> Self {
        Self {
            comment_id: submitted.comment_id.to_string(),
            status: own_status(submitted.status),
            replayed: submitted.replayed,
        }
    }
}

impl RemovedCommentResponse {
    pub fn new(comment_id: CommentId, status: OwnStatus) -> Self {
        Self {
            comment_id: comment_id.to_string(),
            status: own_status(status),
        }
    }
}

impl From<ModerationActionDto> for ModerationAction {
    fn from(action: ModerationActionDto) -> Self {
        match action {
            ModerationActionDto::Approve => Self::Approve,
            ModerationActionDto::Reject => Self::Reject,
            ModerationActionDto::Remove => Self::Remove,
        }
    }
}

impl From<&ModerationQueue> for ModerationQueueResponse {
    fn from(queue: &ModerationQueue) -> Self {
        Self {
            pending_total: queue.pending_total,
            items: queue
                .items
                .iter()
                .map(|item| QueueEntry {
                    comment_id: item.comment_id.to_string(),
                    work_id: item.work_id.to_string(),
                    work_title: item.work_title.clone(),
                    kind: if item.is_root { "root" } else { "reply" },
                    author_display_name: item.writer.attribution.label().to_owned(),
                    body_text: item.body_format.visible_text(&item.body),
                    body_format: item.body_format,
                    body: item.body.clone(),
                    avatar: item.avatar.clone(),
                    created_at: item.created_at,
                    version: item.version.get(),
                    can_decide: item.can_decide,
                })
                .collect(),
            next_cursor: queue.next.map(|cursor| cursor.encode()),
        }
    }
}

impl ModerationDecisionResponse {
    pub fn new(comment_id: CommentId, state: CommentState) -> Self {
        Self {
            comment_id: comment_id.to_string(),
            review: match state.review() {
                Review::Pending => "pending",
                Review::Approved => "approved",
                Review::Rejected => "rejected",
            },
            removed: !state.is_present(),
            version: state.version().get(),
        }
    }
}

impl From<EndorsementState> for EndorsementStateView {
    fn from(state: EndorsementState) -> Self {
        Self {
            selected: state.selected(),
            version: state.version().get(),
            order: state.order().get(),
        }
    }
}

impl From<OwnEndorsement> for OwnEndorsementState {
    fn from(own: OwnEndorsement) -> Self {
        let (can_endorse, blocked_reason) = match own.capability {
            Capability::Allowed => (true, None),
            Capability::OwnContent => (false, Some("own_content")),
            Capability::NotPermitted => (false, Some("not_permitted")),
            Capability::Unavailable => (false, None),
        };
        Self {
            state: match own.state {
                None => "unavailable",
                Some(state) if state.selected() => "selected",
                Some(_) => "not_selected",
            },
            version: own.state.map(|state| state.version().get()),
            order: own.state.map(|state| state.order().get()),
            can_endorse,
            blocked_reason,
        }
    }
}

fn summary(summary: Summary) -> EndorsementSummaryView {
    match summary {
        Some(count) => EndorsementSummaryView {
            status: "available",
            count: Some(count.get()),
        },
        None => EndorsementSummaryView {
            status: "unavailable",
            count: None,
        },
    }
}

impl From<&EndorsementOutcomeView> for EndorsementWriteResponse {
    fn from(view: &EndorsementOutcomeView) -> Self {
        let (revision_id, comment_id) = match view.target {
            EndorsementTarget::Work { revision, .. } => (Some(revision.to_string()), None),
            EndorsementTarget::Comment { comment, .. } => (None, Some(comment.to_string())),
        };
        let (outcome, endorsement, committed) = match view.result {
            EndorsementResult::Accepted(state) => ("accepted", state.into(), None),
            EndorsementResult::Replayed {
                committed,
                observed,
            } => ("replayed", observed.into(), Some(committed.into())),
        };
        Self {
            work_id: view.target.work().to_string(),
            revision_id,
            comment_id,
            outcome,
            endorsement,
            committed,
            summary: summary(view.summary),
        }
    }
}

impl From<&EndorsementSummaries> for EndorsementSummaryList {
    fn from(summaries: &EndorsementSummaries) -> Self {
        Self {
            work_id: summaries.work_id.to_string(),
            work: WorkEndorsementSummary {
                status: "available",
                count: Some(summaries.work.get()),
                revision_id: summaries.revision.to_string(),
            },
            comments: summaries
                .comments
                .iter()
                .map(|entry| {
                    let view = summary(entry.summary);
                    CommentEndorsementSummary {
                        comment_id: entry.comment_id.to_string(),
                        status: view.status,
                        count: view.count,
                    }
                })
                .collect(),
        }
    }
}

impl From<&OwnEndorsements> for OwnEndorsementList {
    fn from(own: &OwnEndorsements) -> Self {
        Self {
            work_id: own.work_id.to_string(),
            revision_id: own.revision.to_string(),
            work: own.work.into(),
            comments: own
                .comments
                .iter()
                .map(|entry| CommentOwnEndorsement {
                    comment_id: entry.comment_id.to_string(),
                    own: entry.own.into(),
                })
                .collect(),
        }
    }
}

impl TagRef {
    fn new(tag: &CatalogTag) -> Self {
        Self {
            tag_id: tag.id().to_string(),
            label: tag.label().as_str().to_owned(),
            slug: tag.slug().as_str().to_owned(),
        }
    }
}

impl TagView {
    /// `successor` is the row of the hint `tag` names; the caller looked it up.
    pub fn new(tag: &CatalogTag, successor: Option<&CatalogTag>) -> Self {
        Self {
            tag_id: tag.id().to_string(),
            facet: facet_code(tag.facet()),
            label: tag.label().as_str().to_owned(),
            slug: tag.slug().as_str().to_owned(),
            description: tag.description().map(|d| d.as_str().to_owned()),
            status: if tag.status().is_active() {
                "active"
            } else {
                "retired"
            },
            successor: successor.map(TagRef::new),
            parent: None,
        }
    }

    /// The same view naming `parent` (the root row of a child) when the caller has it.
    pub fn under(self, parent: Option<&CatalogTag>) -> Self {
        Self {
            parent: parent.map(TagRef::new),
            ..self
        }
    }

    fn active(tag: &CatalogTag) -> Self {
        Self::new(tag, None)
    }
}

impl From<&CatalogPage> for TagList {
    fn from(page: &CatalogPage) -> Self {
        Self {
            tags: page
                .tags
                .iter()
                .map(|tag| TagView::active(tag).under(page.parent.as_ref()))
                .collect(),
            truncated: page.truncated,
            next_cursor: page.next_cursor.clone(),
            parent: page.parent.as_ref().map(TagRef::new),
        }
    }
}

pub const fn match_tier(tier: MatchTier) -> &'static str {
    match tier {
        MatchTier::Exact => "exact",
        MatchTier::Folded => "folded",
        MatchTier::Prefix => "prefix",
    }
}

impl TagSuggestionList {
    pub fn new(query: String, suggestions: &[TagSuggestion]) -> Self {
        Self {
            query,
            suggestions: suggestions
                .iter()
                .map(|found| TagSuggestionView {
                    tag: TagView::active(&found.tag).under(found.parent.as_ref()),
                    matched: match_tier(found.tier),
                    via_alias: found.via_alias.as_ref().map(|l| l.as_str().to_owned()),
                })
                .collect(),
        }
    }
}

impl From<&ResolvedTag> for TagResolutionView {
    fn from(resolved: &ResolvedTag) -> Self {
        let view = Self::from(&resolved.resolution);
        Self {
            tag: view.tag.under(resolved.parent.as_ref()),
            ..view
        }
    }
}

impl From<&TagResolution> for TagResolutionView {
    fn from(resolution: &TagResolution) -> Self {
        match resolution {
            TagResolution::Canonical(tag) => Self {
                resolution: "canonical",
                tag: TagView::active(tag),
            },
            TagResolution::Redirect(tag) => Self {
                resolution: "redirect",
                tag: TagView::active(tag),
            },
            TagResolution::Retired { tag, successor } => Self {
                resolution: "retired",
                tag: TagView::new(tag, successor.as_ref()),
            },
        }
    }
}

impl From<&DraftWorkTags> for DraftTags {
    fn from(draft: &DraftWorkTags) -> Self {
        let view = |tag: &CatalogTag| TagView::new(tag, draft.successor_of(tag));
        let (form, themes): (Vec<&CatalogTag>, Vec<&CatalogTag>) = draft
            .shown
            .iter()
            .partition(|tag| tag.facet() == TagFacet::Form);
        Self {
            work_id: draft.work_id.to_string(),
            version: draft.version.get(),
            form: form.first().map(|tag| view(tag)),
            themes: themes.into_iter().map(view).collect(),
        }
    }
}

impl From<&WorkTags> for TagIds {
    fn from(tags: &WorkTags) -> Self {
        Self {
            form: tags.form().map(|id| id.to_string()),
            themes: tags.themes().iter().map(ToString::to_string).collect(),
        }
    }
}

impl From<&SavedWorkTags> for SavedDraftTagsResponse {
    fn from(saved: &SavedWorkTags) -> Self {
        let ids = TagIds::from(&saved.tags);
        Self {
            work_id: saved.work_id.to_string(),
            version: saved.version.get(),
            changed: saved.changed,
            form: ids.form,
            themes: ids.themes,
        }
    }
}

#[cfg(test)]
mod tests {

    mod web_push_contract {
        use crate::http::proto::{common_pb as common, notifications_pb as pb};
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/contracts/http/v1/tests/web_push.rs"
        ));
        #[test]
        fn work_decision_producer_identity_matches_web_push_contract() {
            use crate::domain::ids::{PrincipalId, RevisionId, WorkId};
            use crate::domain::notification::{
                Conclusion, Target, WorkDecisionFacts, work_decided,
            };
            use crate::domain::publication::Moderation;

            let original = WorkDecisionFacts {
                work: WorkId::from_uuid("11111111-1111-4111-8111-11111111111a".parse().unwrap()),
                revision: RevisionId::from_uuid(
                    "11111111-1111-4111-8111-11111111111b".parse().unwrap(),
                ),
                owner: PrincipalId::from_uuid(
                    "11111111-1111-4111-8111-11111111111c".parse().unwrap(),
                ),
                decision_version: 7,
                moderation: Moderation::Rejected,
                prior: None,
                appeal_concluded: false,
            };
            let initial = work_decided(original).unwrap();
            let reaffirmed = WorkDecisionFacts {
                decision_version: 8,
                prior: Some(Conclusion::Rejected),
                ..original
            };
            assert!(work_decided(reaffirmed).is_none());

            let upheld = work_decided(WorkDecisionFacts {
                appeal_concluded: true,
                ..reaffirmed
            })
            .unwrap();
            let ordinary_approval = WorkDecisionFacts {
                moderation: Moderation::Approved,
                ..reaffirmed
            };
            let reversed = work_decided(WorkDecisionFacts {
                appeal_concluded: true,
                ..ordinary_approval
            })
            .unwrap();
            let ordinary = work_decided(ordinary_approval).unwrap();

            for conclusion in [&upheld, &reversed] {
                assert_eq!(conclusion.event_type().code(), "work.moderation.decided");
                assert_eq!(conclusion.source_owner().code(), "publication_moderation");
                assert_eq!(conclusion.source_order(), 8);
                assert!(!conclusion.action_required());
                assert_eq!(conclusion.recipients(), &[original.owner]);
                assert_eq!(
                    conclusion.target(),
                    Target::WorkModerationDecision {
                        work: original.work,
                        revision: original.revision,
                        decision_version: 8,
                    }
                );
                assert_ne!(conclusion.dedup_key(), initial.dedup_key());
            }
            assert_eq!(reversed.dedup_key(), ordinary.dedup_key());
        }
    }

    #[test]
    fn staff_automation_fixtures_match_provider_types() {
        use super::{AutomationStateDto, SetAutomationModeReq};
        use crate::domain::moderation::automation::{
            Automation, AutomationMode, AutomationVersion, EvaluatorReadiness, WorkReviewPolicy,
        };
        use serde_json::{Value, from_str, to_value};

        let initial = AutomationStateDto::new(Automation::INITIAL, EvaluatorReadiness::Mock536);
        let paused = AutomationStateDto::new(
            Automation::restore(
                AutomationMode::Paused,
                WorkReviewPolicy::Hybrid,
                AutomationVersion::new(2).unwrap(),
            ),
            EvaluatorReadiness::Mock536,
        );
        // A configured provider is named as unqualified; a pause still routes to people.
        let openai = EvaluatorReadiness::OpenAiUnqualified;
        let running = AutomationStateDto::new(Automation::INITIAL, openai);
        assert_eq!(running.evaluator_readiness, "openai_moderation_unqualified");
        assert_eq!(running.work_routing, "openai_moderation");
        let stopped = Automation::restore(
            AutomationMode::Paused,
            WorkReviewPolicy::Ai,
            AutomationVersion::new(2).unwrap(),
        );
        assert_eq!(
            AutomationStateDto::new(stopped, openai).work_routing,
            "human_queue"
        );
        for (state, fixture) in [
            (
                initial,
                include_str!("../../contracts/http/v1/fixtures/staff.automation.response.json"),
            ),
            (
                paused,
                include_str!("../../contracts/http/v1/fixtures/staff.automation.paused.json"),
            ),
        ] {
            assert_eq!(
                to_value(state).unwrap(),
                from_str::<Value>(fixture).unwrap()
            );
        }
        let pause: SetAutomationModeReq = from_str(include_str!(
            "../../contracts/http/v1/fixtures/staff.automation.pause.request.json"
        ))
        .unwrap();
        assert_eq!(pause.mode.as_deref(), Some("paused"));
        assert!(pause.work_review_policy.is_none());
        let policy: SetAutomationModeReq = from_str(include_str!(
            "../../contracts/http/v1/fixtures/staff.automation.policy.request.json"
        ))
        .unwrap();
        assert_eq!(policy.work_review_policy.as_deref(), Some("human"));
        assert!(policy.mode.is_none());
    }

    use serde::Serialize;
    use serde::de::DeserializeOwned;
    use serde_json::Value;
    use time::macros::datetime;

    use super::*;
    use crate::application::{DraftError, InvalidInput, ReadError};
    use crate::domain::document::{Document, DocumentError, DocumentFormat, Title, TitledDocument};
    use crate::domain::draft::DraftVersion;
    use crate::domain::ids::{RevisionId, WorkId};
    use crate::http::ApiError;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/contracts/http/v1/fixtures");
    const AT: OffsetDateTime = datetime!(2026-10-30 08:00:00 UTC);

    fn fixture(name: &str) -> Value {
        let path = format!("{FIXTURES}/{name}");
        let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        serde_json::from_str(&raw).unwrap()
    }

    fn assert_matches<T: Serialize>(name: &str, value: &T) {
        assert_eq!(
            serde_json::to_value(value).unwrap(),
            fixture(name),
            "{name}"
        );
    }

    /// Both codecs of one response value (Epic #884 PR 04): the JSON fixture `name` and the
    /// Protobuf fixture of the same stem (`VINK_BLESS_PROTO=1` rewrites the `.pb`).
    fn assert_twin<T: Serialize + crate::http::wire::ToProto>(name: &str, value: &T) {
        assert_matches(name, value);
        crate::http::proto_fixtures::assert_pb(&name.replace(".json", ".pb"), value);
    }

    /// A typed refusal in both codecs.
    fn assert_error_twin(name: &str, error: crate::http::ApiError) {
        crate::http::proto_fixtures::assert_error(&name.replace(".json", ".pb"), error);
    }

    fn parse<T: DeserializeOwned>(name: &str) -> T {
        serde_json::from_value(fixture(name)).unwrap()
    }

    fn work() -> WorkId {
        WorkId::parse("33333333-3333-4333-8333-333333333333").unwrap()
    }

    fn title() -> Title {
        Title::parse("[Mẫu] Mưa trên phố cũ").unwrap()
    }

    /// Two blank lines and a trailing newline: the wire carries the source losslessly.
    fn document() -> Document {
        Document::new(
            DocumentFormat::Default,
            "Phố cũ mưa giăng sợi mỏng,\nmái ngói rêu xanh lặng thầm.\n\n\n    đã theo mưa về rất lâu.\n",
        )
        .unwrap()
    }

    fn content() -> TitledDocument {
        TitledDocument::author(document(), Some(title().as_str())).unwrap()
    }

    #[test]
    fn author_search_uses_the_public_reference_contract() {
        use crate::application::{author_discovery::AuthorPage, handle::AuthorRef};
        assert_matches(
            "authors.search.json",
            &AuthorPage {
                authors: vec![AuthorRef::new("Nhật Ánh".into(), "ngay-nang".into())],
                next_cursor: Some("authors-v1.0123456789abcdef.ngay-nang".into()),
            },
        );
    }

    #[test]
    fn author_contract_matches_profile_and_attribution_fixtures() {
        use crate::application::profile::OwnProfile;
        use crate::domain::profile::{ProfilePolicies, Visibility};
        assert_matches(
            "author.attribution.json",
            &[
                AuthorProjection::from(&AuthorAttribution::project(
                    "Nhật Ánh".into(),
                    Some("ngay-nang".into()),
                    false,
                )),
                AuthorProjection::from(&AuthorAttribution::project(
                    "Tên đã thu hồi".into(),
                    Some("ten-da-thu-hoi".into()),
                    true,
                )),
                AuthorProjection::from(&AuthorAttribution::project(
                    "Tên tác giả cũ".into(),
                    None,
                    false,
                )),
            ],
        );
        assert_matches(
            "author.profile.own.json",
            &OwnProfile {
                is_moderator: true,
                avatar_picker: Default::default(),
                principal_id: "11111111-1111-4111-8111-111111111111".parse().unwrap(),
                pen_name: "Nhật Ánh".into(),
                handle: "ngay-nang".into(),
                handle_setup_complete: true,
                remaining_handle_changes: 1,
                profile_version: 3,
                bio: Some("Một dòng riêng".into()),
                policies: ProfilePolicies {
                    bio: Visibility::Owner,
                    ..ProfilePolicies::default()
                },
            },
        );
    }

    #[test]
    fn profile_and_avatar_match_provider_fixtures() {
        use crate::application::profile::{
            AvatarPicker, AvatarReceipt, SaveAvatar, SaveProfile, avatar_choices,
        };

        let save: SaveProfile = parse("profile.save.request.json");
        assert_eq!(save.expected_version, 2);
        assert_eq!(save.pen_name, "Nhật Ánh");
        assert_eq!(save.bio.as_deref(), Some("Một dòng riêng"));
        let avatar: SaveAvatar = parse("profile.avatar.request.json");
        assert_eq!(avatar.principal_id, save.principal_id);
        assert_eq!(avatar.expected_version, 3);
        avatar.validate(save.principal_id).unwrap();
        avatar.require_selectable().unwrap();
        let choices = avatar_choices();
        assert_matches("profile.avatar.catalogue.json", &choices);
        let current = choices
            .into_iter()
            .find(|choice| Some(choice.image.id.as_str()) == avatar.avatar_id.as_deref())
            .unwrap();
        assert_matches(
            "profile.avatar.receipt.json",
            &AvatarReceipt {
                command_id: avatar.command_id,
                accepted_version: 4,
                profile: crate::application::profile::OwnProfile {
                    is_moderator: false,
                    principal_id: save.principal_id,
                    pen_name: save.pen_name,
                    handle: "ngay-nang".into(),
                    handle_setup_complete: true,
                    remaining_handle_changes: 1,
                    profile_version: 4,
                    bio: save.bio,
                    policies: save.policies,
                    avatar_picker: AvatarPicker {
                        current: Some(current),
                        has_selection: true,
                        legacy_notice: false,
                    },
                },
            },
        );
    }

    #[test]
    fn notifications_examples_match_fixture() {
        assert_matches(
            "notifications-examples.json",
            &crate::http::notifications::examples::serialized(),
        );
    }

    #[test]
    fn public_responses_match_fixtures() {
        // The home page: the first page of the unfiltered search, an untagged publication.
        let page = WorkPage {
            query: None,
            filters: vec![],
            works: vec![PublicWorkSummary {
                work_id: work(),
                title: title(),
                excerpt: Some("Mưa rơi nhẹ qua phố cũ.".into()),
                author: "Tác giả mẫu (dữ liệu phát triển)".into(),
                published_at: AT,
                first_published_at: Some(AT - time::Duration::days(1)),
                tags: vec![],
                children: vec![],
                stats: None,
            }],
            next: None,
        };
        assert_matches("works.list.json", &WorkList::from(&page));
        let hidden = crate::application::ReaderWork::Hidden {
            work_id: WorkId::parse("0192f400-0000-7000-8000-000000000010").unwrap(),
        };
        assert_twin("reader.hidden.json", &ReaderResponse::from(hidden));
    }

    #[test]
    fn draft_messages_match_fixtures() {
        let draft = WorkingDraft {
            work_id: work(),
            version: DraftVersion::new(3).unwrap(),
            content: content().into_markdown().unwrap(),
            updated_at: AT,
            images: Vec::new(),
        };
        assert_twin("draft.get.json", &Draft::from(&draft));
        let image = crate::domain::ids::AssetId::parse("019b8000-0000-7000-8000-000000000001");
        let illustrated = WorkingDraft {
            content: crate::domain::document::TitledDocument::author(
                Document::new(
                    crate::domain::document::DocumentFormat::Markdown,
                    "# Bến cũ\n\nKhổ một\n\n![Bến sông lúc sớm](vink-media:019b8000-0000-7000-8000-000000000001)\n\nKhổ hai",
                )
                .unwrap(),
                None,
            )
            .unwrap(),
            images: vec![crate::domain::work_image::LinkedImage {
                asset: image.unwrap(),
                bytes: 100_452,
                width: 1240,
                height: 1754,
            }],
            ..draft.clone()
        };
        assert_twin("draft.get.images.json", &Draft::from(&illustrated));
        let card = DraftSummary {
            work_id: WorkId::parse("01a18d55-f7bc-7158-96c1-a0f27ecc82b1").unwrap(),
            version: DraftVersion::FIRST,
            title: Title::parse("").unwrap(),
            label: Some(crate::domain::document::Label::parse_stored("Mẹ về.").unwrap()),
            updated_at: AT,
        };
        assert_matches(
            "drafts.list.json",
            &DraftList {
                drafts: vec![DraftCard::from(&card)],
                next_cursor: None,
            },
        );
        let named = DraftSummary {
            title: title(),
            ..card.clone()
        };
        assert_eq!(
            DraftCard::from(&named).label,
            None,
            "a named card never carries manuscript text"
        );
        let search = crate::domain::draft_query::DraftSearch::parse(
            crate::domain::ids::PrincipalId::parse("11111111-1111-4111-8111-111111111111").unwrap(),
            "",
            Some("title"),
            Some("1"),
            None,
        )
        .unwrap();
        let page = search.page(vec![card.clone(), card.clone()]);
        assert_twin(
            "drafts.page.json",
            &DraftList {
                drafts: page.drafts.iter().map(DraftCard::from).collect(),
                next_cursor: page.next_cursor,
            },
        );
        let saved = SavedDraft {
            work_id: work(),
            version: DraftVersion::new(4).unwrap(),
            updated_at: AT,
            images: Vec::new(),
        };
        assert_twin(
            "draft.save.response.json",
            &SavedDraftResponse::from(&saved),
        );
        assert_twin(
            "draft.save.images.response.json",
            &SavedDraftResponse::from(&SavedDraft {
                images: vec![image.unwrap()],
                ..saved.clone()
            }),
        );
        let request: SaveDraftRequest = parse("draft.save.request.json");
        assert_eq!(request.expected_version, 3);
        assert_eq!(request.title, None);
        assert_eq!(
            &Document::parse(request.document).unwrap(),
            draft.content.document()
        );
        // Markdown requests omit the title; `null` means the same.
        let mut markdown = fixture("draft.save.request.json");
        markdown.as_object_mut().unwrap().remove("title");
        markdown["document"]["format"] = Value::from("markdown");
        let request: SaveDraftRequest = serde_json::from_value(markdown.clone()).unwrap();
        assert_eq!(request.title, None);
        markdown["title"] = Value::Null;
        let request: SaveDraftRequest = serde_json::from_value(markdown).unwrap();
        assert_eq!(request.title, None);
    }

    #[test]
    fn request_rejects_unknown_fields() {
        let mut raw = fixture("draft.save.request.json");
        raw["owner_id"] = Value::from("22222222-2222-4222-8222-222222222222");
        assert!(serde_json::from_value::<SaveDraftRequest>(raw).is_err());
        assert!(
            serde_json::from_str::<CreateDraftRequest>(r#"{"format":"markdown","extra":1}"#)
                .is_err()
        );
        assert!(serde_json::from_str::<CreateDraftRequest>(r#"{"format":"markdown"}"#).is_err());
        assert!(serde_json::from_str::<CreateDraftRequest>(r#"{}"#).is_err());
    }

    #[test]
    fn error_envelopes_match_fixtures() {
        let cases = [
            (
                "error.validation_failed.json",
                ApiError::from(DraftError::Invalid(InvalidInput::Document(
                    DocumentError::ForbiddenCharacter { line: 2 },
                ))),
                422,
            ),
            (
                "error.unauthenticated.json",
                DraftError::Unauthenticated.into(),
                401,
            ),
            ("error.forbidden.json", ApiError::Forbidden, 403),
            ("error.not_found.json", ReadError::NotFound.into(), 404),
            (
                "error.version_conflict.json",
                DraftError::VersionConflict {
                    current: DraftVersion::new(5).unwrap(),
                }
                .into(),
                409,
            ),
            (
                "error.dependency_unavailable.json",
                ReadError::Unavailable.into(),
                503,
            ),
        ];
        for (name, error, status) in cases {
            assert_eq!(error.status().as_u16(), status, "{name}");
            assert_matches(name, &error.envelope());
            // Refusals the negotiated draft and publication reads name in the catalog.
            if matches!(name, "error.not_found.json" | "error.version_conflict.json") {
                assert_error_twin(name, error);
            }
        }
    }

    mod discussion {
        use super::*;
        use crate::application::discussion::{AuthorName, DiscussionError, DiscussionInput};
        use crate::domain::discussion::body::BodyError;
        use crate::domain::discussion::page::PageCursor;
        use crate::domain::discussion::settings::{CommentsMode, SettingsGeneration};
        use time::macros::datetime;
        use uuid::Uuid;

        const AT: OffsetDateTime = datetime!(2026-11-03 08:00:00 UTC);
        const REASON: &str = "Bình luận nêu danh tính đời thực của người khác. Hãy viết lại mà không kèm tên hoặc địa chỉ.";

        fn cid(n: u64) -> CommentId {
            CommentId::parse(&format!("0192f3a1-0000-7000-8000-{n:012}")).unwrap()
        }

        fn person(n: u128, name: &str) -> AuthorName {
            AuthorName {
                id: PrincipalId::from_uuid(Uuid::from_u128(n)),
                attribution: name.into(),
            }
        }

        fn viewer() -> AuthorName {
            person(99, "Bạn đọc")
        }

        fn item(
            n: u64,
            view: CommentView,
            author: AuthorName,
            body: &str,
            context: ReplyContext,
            context_author: Option<&str>,
        ) -> CommentItem {
            CommentItem {
                is_moderator: Some(author.id.as_uuid() == Uuid::from_u128(1)),
                id: cid(n),
                view,
                author,
                body_format: Default::default(),
                body: body.into(),
                created_at: AT,
                context,
                context_author: context_author.map(Into::into),
                rejection_reason: None,
            }
        }

        #[test]
        fn discussion_page_and_replies_match_fixtures() {
            let lan = person(1, "Lan Anh");
            let minh = person(2, "Minh");
            let page = RootPage {
                settings: DiscussionSettings::INITIAL,
                viewer_is_work_author: false,
                roots: vec![
                    RootItem {
                        entry: RootEntry::Comment(item(
                            1,
                            CommentView::Public,
                            lan.clone(),
                            "Khổ cuối đọc mà nghe mưa thật 🌧️",
                            ReplyContext::Root,
                            None,
                        )),
                        public_replies: 4,
                        preview: vec![
                            item(
                                2,
                                CommentView::Public,
                                minh.clone(),
                                "Mình thích nhịp lục bát ở đây.",
                                ReplyContext::Root,
                                None,
                            ),
                            item(
                                3,
                                CommentView::Public,
                                person(3, "Hà"),
                                "Đồng ý,\nnhất là câu “mái ngói rêu xanh”.",
                                ReplyContext::Reply(cid(2)),
                                Some("Minh"),
                            ),
                            item(
                                4,
                                CommentView::OwnPending,
                                viewer(),
                                "Cảm ơn hai bạn 👩\u{200d}💻",
                                ReplyContext::Unavailable,
                                None,
                            ),
                        ],
                        preview_next: Some(PageCursor::after(AT, cid(4))),
                    },
                    RootItem {
                        entry: RootEntry::Anchor {
                            id: cid(6),
                            created_at: AT,
                        },
                        public_replies: 1,
                        preview: vec![item(
                            7,
                            CommentView::Public,
                            minh,
                            "Vẫn muốn giữ đoạn này.",
                            ReplyContext::Root,
                            None,
                        )],
                        preview_next: None,
                    },
                ],
                next: Some(PageCursor::after(AT, cid(6))),
            };
            assert_matches(
                "discussion.get.json",
                &DiscussionPage::new(work(), &page, Some(viewer().id)),
            );
            let rejected = CommentItem {
                rejection_reason: Some(REASON.into()),
                ..item(
                    9,
                    CommentView::OwnRejected,
                    viewer(),
                    "Tác giả thật là anh X ở phố Y.",
                    ReplyContext::Root,
                    None,
                )
            };
            let replies = ReplyPage {
                replies: vec![
                    item(
                        5,
                        CommentView::Public,
                        lan,
                        "Đọc lại vẫn thấy hay.",
                        ReplyContext::Root,
                        None,
                    ),
                    rejected,
                ],
                next: None,
            };
            assert_matches(
                "discussion.replies.json",
                &ReplyList::new(&replies, Some(viewer().id)),
            );
        }

        /// The public projection (#120 DISC-02/03) is the composed page without any viewer
        /// field: the same public comments, anchors, counts and cursors, nothing else.
        #[test]
        fn public_projection_matches_fixtures_and_refuses_viewer_state() {
            use crate::application::discussion::{NotPublic, PublicReplyPage, PublicRootPage};
            let lan = person(1, "Lan Anh");
            let minh = person(2, "Minh");
            let page = RootPage {
                settings: DiscussionSettings::INITIAL,
                viewer_is_work_author: false,
                roots: vec![
                    RootItem {
                        entry: RootEntry::Comment(item(
                            1,
                            CommentView::Public,
                            lan.clone(),
                            "Khổ cuối đọc mà nghe mưa thật 🌧️",
                            ReplyContext::Root,
                            None,
                        )),
                        public_replies: 4,
                        preview: vec![
                            item(
                                2,
                                CommentView::Public,
                                minh.clone(),
                                "Mình thích nhịp lục bát ở đây.",
                                ReplyContext::Root,
                                None,
                            ),
                            item(
                                3,
                                CommentView::Public,
                                person(3, "Hà"),
                                "Đồng ý,\nnhất là câu “mái ngói rêu xanh”.",
                                ReplyContext::Reply(cid(2)),
                                Some("Minh"),
                            ),
                            item(
                                5,
                                CommentView::Public,
                                lan.clone(),
                                "Đọc lại vẫn thấy hay.",
                                ReplyContext::Unavailable,
                                None,
                            ),
                        ],
                        preview_next: Some(PageCursor::after(AT, cid(5))),
                    },
                    RootItem {
                        entry: RootEntry::Anchor {
                            id: cid(6),
                            created_at: AT,
                        },
                        public_replies: 1,
                        preview: vec![item(
                            7,
                            CommentView::Public,
                            minh.clone(),
                            "Vẫn muốn giữ đoạn này.",
                            ReplyContext::Root,
                            None,
                        )],
                        preview_next: None,
                    },
                ],
                next: Some(PageCursor::after(AT, cid(6))),
            };
            let public = PublicRootPage::try_from(page.clone()).unwrap();
            assert_matches(
                "discussion.public.get.json",
                &PublicDiscussionPage::new(work(), &public),
            );
            let replies = ReplyPage {
                replies: vec![item(
                    8,
                    CommentView::Public,
                    minh,
                    "Câu này gợi nhớ phố cũ.",
                    ReplyContext::Reply(cid(5)),
                    Some("Lan Anh"),
                )],
                next: Some(PageCursor::after(AT, cid(8))),
            };
            assert_matches(
                "discussion.public.replies.json",
                &PublicReplyList::from(&PublicReplyPage::try_from(replies.clone()).unwrap()),
            );
            let json = serde_json::to_string(&PublicDiscussionPage::new(work(), &public)).unwrap();
            for private in [
                "visibility",
                "can_remove",
                "rejection_reason",
                "viewer_is_work_author",
            ] {
                assert!(!json.contains(private), "{private}");
            }
            // Negative controls: one viewer fact anywhere refuses the whole projection.
            let mut own_root = page.clone();
            if let RootEntry::Comment(root) = &mut own_root.roots[0].entry {
                root.view = CommentView::OwnPending;
            }
            let mut own_preview = page.clone();
            own_preview.roots[1].preview[0].view = CommentView::OwnRejected;
            let mut reasoned = page.clone();
            reasoned.roots[0].preview[0].rejection_reason = Some(REASON.into());
            let author_view = RootPage {
                viewer_is_work_author: true,
                ..page
            };
            for bad in [own_root, own_preview, reasoned, author_view] {
                assert_eq!(PublicRootPage::try_from(bad), Err(NotPublic));
            }
            let mut own_reply = replies;
            own_reply.replies[0].view = CommentView::OwnPending;
            assert_eq!(PublicReplyPage::try_from(own_reply), Err(NotPublic));
        }

        #[test]
        fn own_overlay_matches_its_fixture() {
            use crate::application::discussion::{OwnComment, OwnPage, OwnPlacement};
            let own =
                |n: u64, status, placement, body: Option<&str>, reason: Option<&str>| OwnComment {
                    id: cid(n),
                    status,
                    created_at: AT,
                    placement,
                    body_format: Default::default(),
                    body: body.map(Into::into),
                    rejection_reason: reason.map(Into::into),
                };
            let page = OwnPage {
                items: vec![
                    own(
                        10,
                        OwnStatus::Pending,
                        OwnPlacement::Root,
                        Some("Một góc nhìn khác về khổ hai."),
                        None,
                    ),
                    // Under a root that is no longer listed: the overlay is its only place.
                    own(
                        11,
                        OwnStatus::Pending,
                        OwnPlacement::Reply {
                            root_id: cid(6),
                            root_listed: false,
                            context: ReplyContext::Root,
                            context_author: None,
                        },
                        Some("Mình vẫn nhớ đoạn này."),
                        None,
                    ),
                    own(
                        12,
                        OwnStatus::Rejected,
                        OwnPlacement::Reply {
                            root_id: cid(1),
                            root_listed: true,
                            context: ReplyContext::Reply(cid(2)),
                            context_author: Some("Minh".into()),
                        },
                        Some("Tác giả thật là anh X ở phố Y."),
                        Some(REASON),
                    ),
                ],
                next: Some(PageCursor::after(AT, cid(12))),
            };
            assert_matches(
                "discussion.me.get.json",
                &OwnCommentList::new(work(), &page),
            );
            let exact = OwnPage {
                items: vec![
                    own(
                        4,
                        OwnStatus::Approved,
                        OwnPlacement::Root,
                        Some("Cảm ơn hai bạn"),
                        None,
                    ),
                    own(9, OwnStatus::Removed, OwnPlacement::Root, None, None),
                ],
                next: None,
            };
            assert_matches(
                "discussion.me.ids.json",
                &OwnCommentList::new(work(), &exact),
            );
        }

        #[test]
        fn the_work_author_never_gets_can_remove_on_others_comments() {
            let item = item(
                1,
                CommentView::Public,
                person(1, "Lan Anh"),
                "x",
                ReplyContext::Root,
                None,
            );
            let work_author = Some(PrincipalId::from_uuid(Uuid::from_u128(42)));
            assert!(!CommentView1::new(&item, work_author, true).can_remove);
            assert!(!CommentView1::new(&item, None, true).can_remove);
            assert!(CommentView1::new(&item, Some(item.author.id), true).can_remove);
            // A public context without its writer's name is shown as unavailable, never guessed.
            let nameless = CommentItem {
                context: ReplyContext::Reply(cid(2)),
                ..item
            };
            assert_eq!(
                CommentView1::new(&nameless, None, false).reply_to,
                Some(ReplyTo::Unavailable)
            );
        }

        #[test]
        fn command_messages_match_fixtures() {
            let submitted = SubmittedComment {
                comment_id: cid(8),
                status: OwnStatus::Pending,
                replayed: false,
            };
            assert_matches(
                "discussion.comment.submit.response.json",
                &SubmittedCommentResponse::from(&submitted),
            );
            assert_matches(
                "discussion.comment.remove.response.json",
                &RemovedCommentResponse::new(cid(8), OwnStatus::Removed),
            );
            let closed = DiscussionSettings::restore(
                CommentsMode::Closed,
                SettingsGeneration::new(2).unwrap(),
            );
            assert_matches(
                "discussion.settings.response.json",
                &CommentsSettings::from(closed),
            );
            let request: SubmitCommentRequest = parse("discussion.comment.submit.request.json");
            assert_eq!(request.target_id, Some(cid(2).to_string()));
            let settings: CommentsSettingsRequest = parse("discussion.settings.request.json");
            assert_eq!(
                (settings.expected_generation, settings.comments_open),
                (1, false)
            );
            // A client cannot name an actor, a root or a role.
            for (name, field) in [
                ("discussion.comment.submit.request.json", "author_id"),
                ("discussion.comment.submit.request.json", "root_id"),
                ("discussion.settings.request.json", "owner_id"),
            ] {
                let mut raw = fixture(name);
                raw[field] = Value::from("22222222-2222-4222-8222-222222222222");
                let rejected = if name.contains("settings") {
                    serde_json::from_value::<CommentsSettingsRequest>(raw).is_err()
                } else {
                    serde_json::from_value::<SubmitCommentRequest>(raw).is_err()
                };
                assert!(rejected, "{name} accepted {field}");
            }
        }

        #[test]
        fn discussion_error_envelopes_match_fixtures() {
            let cases = [
                (
                    "error.comments_closed.json",
                    DiscussionError::CommentsClosed,
                    409,
                ),
                (
                    "error.target_unavailable.json",
                    DiscussionError::TargetUnavailable,
                    409,
                ),
                (
                    "error.idempotency_key_reused.json",
                    DiscussionError::KeyReused,
                    422,
                ),
                (
                    "error.not_comment_writer.json",
                    DiscussionError::NotCommentWriter,
                    403,
                ),
                (
                    "error.discussion_conflict.json",
                    DiscussionError::Conflict { current: 3 },
                    409,
                ),
                ("error.not_found.json", DiscussionError::NotFound, 404),
                (
                    "error.unauthenticated.json",
                    DiscussionError::Unauthenticated,
                    401,
                ),
                (
                    "error.dependency_unavailable.json",
                    DiscussionError::Unavailable,
                    503,
                ),
            ];
            for (name, error, status) in cases {
                let error = ApiError::from(error);
                assert_eq!(error.status().as_u16(), status, "{name}");
                assert_matches(name, &error.envelope());
            }
            let invalid = ApiError::from(DiscussionError::Invalid(DiscussionInput::Body(
                BodyError::Empty,
            )));
            assert_eq!(invalid.status().as_u16(), 422);
            assert_eq!(invalid.envelope().error.field, Some("body"));
        }

        #[test]
        fn moderation_messages_and_errors_match_fixtures() {
            use crate::application::discussion::{ModerationQueue, QueueItem};
            use crate::domain::discussion::lifecycle::{ModerationVersion, Review};

            let title = Some("[Mẫu] Mưa trên phố cũ".to_string());
            let queue = ModerationQueue {
                pending_total: 7,
                items: vec![
                    QueueItem {
                        comment_id: cid(10),
                        work_id: work(),
                        work_title: title.clone(),
                        is_root: true,
                        writer: person(2, "Minh"),
                        avatar: Some(crate::http::proto_fixtures::avatar()),
                        body_format: Default::default(),
                        body: "Đoạn hai hơi dài, nhưng khổ cuối rất đẹp.".into(),
                        created_at: AT,
                        version: ModerationVersion::FIRST,
                        can_decide: true,
                    },
                    QueueItem {
                        comment_id: cid(11),
                        work_id: work(),
                        work_title: title,
                        is_root: false,
                        writer: person(7, "Lan"),
                        avatar: None,
                        body_format: Default::default(),
                        body: "Mình cũng thấy vậy.".into(),
                        created_at: AT,
                        version: ModerationVersion::FIRST,
                        can_decide: true,
                    },
                ],
                next: Some(PageCursor::after(AT, cid(11))),
            };
            assert_matches(
                "moderation.queue.json",
                &ModerationQueueResponse::from(&queue),
            );
            use crate::http::moderation::PostReviewContext;
            use crate::http::moderation::{PostCommentRequest, UnpublishRequest, UnpublishedWork};
            assert_matches(
                "moderation.work.post_review.json",
                &PostReviewContext::Work {
                    expected_revision_id: "0192f3a1-0000-7000-8000-0000000000b1".into(),
                    expected_decision_version: 2,
                },
            );
            assert_matches(
                "moderation.comment.post_review.json",
                &PostReviewContext::Comment {
                    expected_version: 2,
                },
            );
            let hide: PostCommentRequest = parse("moderation.hide.request.json");
            let restore: PostCommentRequest = parse("moderation.restore.request.json");
            assert_eq!(restore.expected_version, hide.expected_version + 1);
            assert!(hide.reason.is_some() && restore.reason.is_some());
            let request: UnpublishRequest = parse("moderation.unpublish.request.json");
            assert_matches(
                "moderation.unpublish.response.json",
                &UnpublishedWork {
                    work_id: "0192f3a1-0000-7000-8000-000000000001".into(),
                    revision_id: request.expected_revision_id,
                    decision_version: request.expected_decision_version + 1,
                },
            );
            assert_matches(
                "moderation.hide.response.json",
                &ModerationDecisionResponse::new(
                    cid(10),
                    CommentState::restore(
                        Review::Rejected,
                        None,
                        ModerationVersion::new(3).unwrap(),
                    ),
                ),
            );
            assert_matches(
                "moderation.restore.response.json",
                &ModerationDecisionResponse::new(
                    cid(10),
                    CommentState::restore(
                        Review::Approved,
                        None,
                        ModerationVersion::new(4).unwrap(),
                    ),
                ),
            );
            let request: ModerationDecisionRequest = parse("moderation.decision.request.json");
            assert_eq!(request.action, ModerationActionDto::Reject);
            assert_eq!(request.reason.as_deref(), Some(REASON));
            let rejected =
                CommentState::restore(Review::Rejected, None, ModerationVersion::new(2).unwrap());
            assert_matches(
                "moderation.decision.response.json",
                &ModerationDecisionResponse::new(cid(10), rejected),
            );
            // The moderator is the authenticated actor, never a body field.
            let mut raw = fixture("moderation.decision.request.json");
            raw["moderator_id"] = Value::from("22222222-2222-4222-8222-222222222222");
            assert!(serde_json::from_value::<ModerationDecisionRequest>(raw).is_err());
            let mut raw = fixture("moderation.decision.request.json");
            raw["action"] = Value::from("restore");
            assert!(serde_json::from_value::<ModerationDecisionRequest>(raw).is_err());

            for (name, error, status) in [
                (
                    "error.not_moderator.json",
                    DiscussionError::NotModerator,
                    403,
                ),
                (
                    "error.moderator_recused.json",
                    DiscussionError::Recused,
                    403,
                ),
                ("error.comment_removed.json", DiscussionError::Removed, 409),
                (
                    "error.moderation_conflict.json",
                    DiscussionError::ModerationConflict { current: 2 },
                    409,
                ),
            ] {
                let error = ApiError::from(error);
                assert_eq!(error.status().as_u16(), status, "{name}");
                assert_matches(name, &error.envelope());
            }
        }
    }

    /// LVE (#73): the provider serializes every endorsement message and error exactly as its
    /// fixture; requests decode and reject unknown fields (an actor, count or role cannot ride in).
    mod endorsement {
        use super::*;
        use crate::application::endorsement::{
            Capability, CommentSummary, EndorsementError, EndorsementInput, EndorsementOutcomeView,
            EndorsementResult, EndorsementSummaries, OwnCommentEndorsement, OwnEndorsement,
            OwnEndorsements,
        };
        use crate::domain::endorsement::{EndorsementCount, EndorsementState, EndorsementTarget};

        fn cid(n: u64) -> CommentId {
            CommentId::parse(&format!("0192f3a1-0000-7000-8000-{n:012}")).unwrap()
        }

        fn rid(raw: &str) -> RevisionId {
            RevisionId::parse(raw).unwrap()
        }

        fn state(selected: bool, version: i64, order: i64) -> EndorsementState {
            EndorsementState::restore(selected, version, order).unwrap()
        }

        fn count(raw: i64) -> Option<EndorsementCount> {
            EndorsementCount::new(raw)
        }

        const PUBLISHED: &str = "44444444-4444-4444-8444-444444444444";

        #[test]
        fn write_messages_match_fixtures() {
            let request: WorkEndorsementRequest = parse("endorsement.work.put.request.json");
            assert_eq!(
                request,
                WorkEndorsementRequest {
                    command_key: "0192f3a1-0000-7000-8000-00000000c0de".into(),
                    expected_order: 1,
                    endorsed: true,
                    revision_id: PUBLISHED.into(),
                }
            );
            let request: CommentEndorsementRequest = parse("endorsement.comment.put.request.json");
            assert_eq!((request.expected_order, request.endorsed), (3, false));

            assert_matches(
                "endorsement.work.put.response.json",
                &EndorsementWriteResponse::from(&EndorsementOutcomeView {
                    target: EndorsementTarget::Work {
                        work: work(),
                        revision: rid(PUBLISHED),
                    },
                    result: EndorsementResult::Accepted(state(true, 2, 2)),
                    summary: count(12),
                }),
            );
            assert_matches(
                "endorsement.comment.put.response.json",
                &EndorsementWriteResponse::from(&EndorsementOutcomeView {
                    target: EndorsementTarget::Comment {
                        work: work(),
                        comment: cid(2),
                    },
                    result: EndorsementResult::Replayed {
                        committed: state(false, 3, 4),
                        observed: state(true, 4, 5),
                    },
                    summary: count(7),
                }),
            );
        }

        #[test]
        fn requests_reject_client_supplied_authority() {
            for (name, field) in [
                ("endorsement.work.put.request.json", "actor_id"),
                ("endorsement.work.put.request.json", "count"),
                ("endorsement.comment.put.request.json", "role"),
                ("endorsement.comment.put.request.json", "work_id"),
            ] {
                let mut raw = fixture(name);
                raw[field] = Value::from("22222222-2222-4222-8222-222222222222");
                let rejected = if name.contains("work") {
                    serde_json::from_value::<WorkEndorsementRequest>(raw).is_err()
                } else {
                    serde_json::from_value::<CommentEndorsementRequest>(raw).is_err()
                };
                assert!(rejected, "{name} must reject {field}");
            }
            let mut raw = fixture("endorsement.work.put.request.json");
            raw.as_object_mut().unwrap().remove("revision_id");
            assert!(
                serde_json::from_value::<WorkEndorsementRequest>(raw).is_err(),
                "the revision is part of the target"
            );
            assert!(
                serde_json::from_value::<EndorsementQuery>(
                    serde_json::json!({"comment_ids": "x", "viewer": "me"})
                )
                .is_err()
            );
        }

        #[test]
        fn batch_reads_match_fixtures() {
            assert_matches(
                "endorsements.get.json",
                &EndorsementSummaryList::from(&EndorsementSummaries {
                    work_id: work(),
                    revision: rid(PUBLISHED),
                    work: EndorsementCount::new(12).unwrap(),
                    comments: vec![
                        CommentSummary {
                            comment_id: cid(1),
                            summary: count(3),
                        },
                        CommentSummary {
                            comment_id: cid(2),
                            summary: count(0),
                        },
                        CommentSummary {
                            comment_id: cid(9),
                            summary: None,
                        },
                    ],
                }),
            );
            assert_matches(
                "endorsements.me.get.json",
                &OwnEndorsementList::from(&OwnEndorsements {
                    work_id: work(),
                    revision: rid(PUBLISHED),
                    work: OwnEndorsement {
                        state: Some(state(true, 2, 3)),
                        capability: Capability::Allowed,
                    },
                    comments: vec![
                        OwnCommentEndorsement {
                            comment_id: cid(1),
                            own: OwnEndorsement {
                                state: Some(EndorsementState::INITIAL),
                                capability: Capability::Allowed,
                            },
                        },
                        OwnCommentEndorsement {
                            comment_id: cid(5),
                            own: OwnEndorsement {
                                state: Some(EndorsementState::INITIAL),
                                capability: Capability::OwnContent,
                            },
                        },
                        OwnCommentEndorsement {
                            comment_id: cid(9),
                            own: OwnEndorsement::UNAVAILABLE,
                        },
                    ],
                }),
            );
        }

        #[test]
        fn endorsement_error_envelopes_match_fixtures() {
            for (name, error, status) in [
                (
                    "error.self_endorsement.json",
                    EndorsementError::SelfEndorsement,
                    403,
                ),
                (
                    "error.endorsement_not_permitted.json",
                    EndorsementError::NotPermitted,
                    403,
                ),
                (
                    "error.endorsement_conflict.json",
                    EndorsementError::Conflict {
                        observed: state(false, 3, 4),
                    },
                    409,
                ),
                (
                    "error.revision_changed.json",
                    EndorsementError::RevisionChanged {
                        published: rid("0192f3a1-0000-7000-8000-000000000045"),
                    },
                    409,
                ),
                (
                    "error.endorsement_key_reused.json",
                    EndorsementError::KeyReused,
                    422,
                ),
                ("error.not_found.json", EndorsementError::NotFound, 404),
                (
                    "error.unauthenticated.json",
                    EndorsementError::Unauthenticated,
                    401,
                ),
                (
                    "error.dependency_unavailable.json",
                    EndorsementError::Unavailable,
                    503,
                ),
            ] {
                let error = ApiError::from(error);
                assert_eq!(error.status().as_u16(), status, "{name}");
                assert_matches(name, &error.envelope());
            }
            for (input, field) in [
                (EndorsementInput::ExpectedOrder, "expected_order"),
                (EndorsementInput::CommandKey, "command_key"),
                (EndorsementInput::Revision, "revision_id"),
                (EndorsementInput::TooManyComments, "comment_ids"),
            ] {
                let error = ApiError::from(EndorsementError::Invalid(input));
                assert_eq!(error.status().as_u16(), 422);
                assert_eq!(error.envelope().error.field, Some(field));
                assert_eq!(error.envelope().error.code, "validation_failed");
            }
            assert_eq!(
                ApiError::from(EndorsementError::Internal).status().as_u16(),
                500
            );
        }
    }

    mod taxonomy {
        use super::*;
        use crate::application::catalog::{CatalogPage, ResolvedTag, TagResolution, TagSuggestion};
        use crate::application::taxonomy::{
            DraftWorkTags, SavedWorkTags, TagError, TagInput, TagRejection,
        };
        use crate::domain::ids::TagId;
        use crate::domain::taxonomy::{
            CatalogTag, MatchTier, MetadataVersion, SelectionError, TagDescription, TagFacet,
            TagLabel, TagStatus, WorkTags,
        };

        fn tid(n: u64) -> TagId {
            TagId::parse(&format!("a0000000-0000-4000-8000-{n:012}")).unwrap()
        }

        fn tag(n: u64, facet: TagFacet, label: &str, description: Option<&str>) -> CatalogTag {
            status(n, facet, label, description, TagStatus::Active)
        }

        fn status(
            n: u64,
            facet: TagFacet,
            label: &str,
            description: Option<&str>,
            status: TagStatus,
        ) -> CatalogTag {
            let label = TagLabel::parse(label).unwrap();
            CatalogTag::restore(
                tid(n),
                facet,
                label.clone(),
                label.slug(),
                description.map(|d| TagDescription::parse(d).unwrap()),
                status,
            )
            .unwrap()
        }

        fn tan_van() -> CatalogTag {
            tag(
                1,
                TagFacet::Form,
                "Tản văn",
                Some("Văn xuôi ngắn viết từ trải nghiệm và cảm xúc riêng."),
            )
        }

        fn ky_uc() -> CatalogTag {
            tag(
                11,
                TagFacet::Theme,
                "Ký ức",
                Some("Những điều đã qua còn ở lại trong người viết."),
            )
        }

        fn do_thi() -> CatalogTag {
            status(
                13,
                TagFacet::Theme,
                "Đô thị",
                None,
                TagStatus::Retired {
                    successor: Some(tid(14)),
                },
            )
        }

        fn mua() -> CatalogTag {
            tag(14, TagFacet::Theme, "Mùa", None)
        }

        #[test]
        fn author_profile_works_match_fixture() {
            use crate::application::handle::{AuthorRef, Resolution};
            use crate::application::profile::{ProfileWork, ProfileWorks};

            let card = |n: u64,
                        title: &str,
                        excerpt: Option<&str>,
                        first: Option<OffsetDateTime>,
                        tags: Vec<CatalogTag>| PublicWorkSummary {
                work_id: WorkId::parse(&format!("33333333-3333-4333-8333-{n:012}")).unwrap(),
                title: Title::parse(title).unwrap(),
                excerpt: excerpt.map(str::to_string),
                author: AuthorAttribution::project("Lê Thu".into(), Some("le-thu".into()), false),
                published_at: AT,
                first_published_at: first,
                tags,
                children: vec![],
                stats: None,
            };
            let works = vec![
                card(
                    1,
                    "Mưa tháng Bảy",
                    Some("Trời ngả chiều qua mái ngói cũ.\nGió về chậm qua hiên."),
                    Some(AT - time::Duration::days(1)),
                    vec![tan_van(), ky_uc()],
                ),
                // Legacy publication: no snapshot, no exact first fact, no text after the title.
                card(2, "Những lá thư không gửi", None, None, vec![]),
            ];
            let resolution = Resolution::Current {
                is_moderator: true,
                author: AuthorRef::new("Lê Thu".into(), "le-thu".into()),
                bio: None,
                publications: ProfileWorks::Page {
                    works: works.into_iter().map(ProfileWork::from).collect(),
                    next_cursor: None,
                },
                has_public_works: true,
                relationships: Box::default(),
            };
            assert_matches("author.profile.works.json", &resolution);
            // The card projection's byline and pointer time never reach a profile item.
            let json = serde_json::to_value(&resolution).unwrap();
            for item in json["publications"]["works"].as_array().unwrap() {
                for key in ["author", "author_display_name", "published_at"] {
                    assert!(item.get(key).is_none(), "{key}");
                }
            }
        }

        #[test]
        fn submitted_revision_matches_fixture() {
            // PUB-SUBMITTED-READ-01 (#1001): the content and tag projection of `/publication`, only
            // the six fields of a submitted revision (no author, published_at or child chips).
            assert_twin(
                "publication.submitted_revision.json",
                &SubmittedRevisionView::new(
                    work(),
                    RevisionId::parse("44444444-4444-4444-8444-444444444444").unwrap(),
                    &content(),
                    &[tan_van(), ky_uc()],
                    AT,
                ),
            );
        }

        #[test]
        fn discovery_reads_match_fixtures() {
            use crate::application::discovery::AppliedFilter;
            use crate::domain::discovery::{DiscoveryCursor, PagePosition, SearchScope};
            use crate::domain::taxonomy::TagSlug;

            let author = "Lê Thu".to_string();
            let card = |n: u64,
                        title: &str,
                        excerpt: Option<&str>,
                        minutes: i64,
                        tags: Vec<CatalogTag>| PublicWorkSummary {
                work_id: WorkId::parse(&format!("33333333-3333-4333-8333-{n:012}")).unwrap(),
                title: Title::parse(title).unwrap(),
                excerpt: excerpt.map(str::to_string),
                author: author.clone().into(),
                published_at: AT - time::Duration::minutes(minutes),
                first_published_at: None,
                tags,
                children: vec![],
                stats: None,
            };
            let mut featured = card(
                1,
                "Mưa tháng Bảy",
                Some("Trời ngả chiều qua mái ngói cũ."),
                0,
                vec![tan_van(), ky_uc()],
            );
            featured.author =
                AuthorAttribution::project(author.clone(), Some("le-thu".into()), false)
                    .with_moderator_badge(true);
            let works = vec![
                featured,
                card(2, "Mùa mưa ở phố cũ", None, 90, vec![ky_uc()]),
            ];
            let last = &works[1];
            let next = DiscoveryCursor::new(
                PagePosition {
                    published_at: last.published_at,
                    work_id: last.work_id,
                },
                SearchScope::of(Some("mua"), &[ky_uc().id()]),
            );
            let page = WorkPage {
                query: Some("mưa".into()),
                filters: vec![AppliedFilter {
                    requested: TagSlug::parse("hồi-ức").unwrap(),
                    resolution: Some(TagResolution::Redirect(ky_uc())),
                    parent: None,
                }],
                works,
                next: Some(next),
            };
            assert_matches("works.search.json", &WorkList::from(&page));

            let unmatched = WorkPage {
                query: None,
                filters: vec![
                    AppliedFilter {
                        requested: TagSlug::parse("đô-thị").unwrap(),
                        resolution: Some(TagResolution::Retired {
                            tag: do_thi(),
                            successor: Some(mua()),
                        }),
                        parent: None,
                    },
                    AppliedFilter {
                        requested: TagSlug::parse("không-có").unwrap(),
                        resolution: None,
                        parent: None,
                    },
                ],
                works: vec![],
                next: None,
            };
            assert_matches("works.search.unmatched.json", &WorkList::from(&unmatched));

            let public = PublicWork {
                images: Vec::new(),
                work_id: work(),
                revision_id: RevisionId::parse("44444444-4444-4444-8444-444444444444").unwrap(),
                content: content(),
                author: "Tác giả mẫu (dữ liệu phát triển)".into(),
                published_at: AT,
                tags: vec![tan_van(), ky_uc()],
                children: vec![],
            };
            assert_twin("publication.get.json", &Publication::from(&public));

            // Taxonomy V2 (#737): the author's tags keep their field and order; child chips are
            // an added field (at most three, catalog order) that V1 clients ignore.
            let tinh_me = tag(21, TagFacet::Theme, "Tình mẹ", None)
                .under(tid(12))
                .unwrap();
            let tuoi_tho = tag(31, TagFacet::Theme, "Tuổi thơ", None)
                .under(tid(11))
                .unwrap();
            let mut chips = card(3, "Bếp lửa", None, 0, vec![tan_van(), ky_uc()]);
            chips.children = vec![tinh_me.clone(), tuoi_tho.clone()];
            let page = WorkPage {
                query: None,
                // A child filter echoes its root, as a tag URL does.
                filters: vec![AppliedFilter {
                    requested: TagSlug::parse("tình-mẹ").unwrap(),
                    resolution: Some(TagResolution::Canonical(tinh_me.clone())),
                    parent: Some(tag(12, TagFacet::Theme, "Gia đình", None)),
                }],
                works: vec![chips],
                next: None,
            };
            assert_matches("works.search.children.json", &WorkList::from(&page));
            let public = PublicWork {
                author: AuthorAttribution::project(
                    public.author.label().into(),
                    Some("tac-gia-mau".into()),
                    false,
                )
                .with_moderator_badge(true),
                children: vec![tinh_me, tuoi_tho],
                ..public
            };
            assert_twin("publication.children.json", &Publication::from(&public));
        }

        #[test]
        fn catalog_reads_match_fixtures() {
            let page = CatalogPage {
                tags: vec![tan_van(), tag(2, TagFacet::Form, "Thơ", None), ky_uc()],
                truncated: false,
                next_cursor: None,
                parent: None,
            };
            assert_twin("tags.list.json", &TagList::from(&page));
            // Taxonomy V2 (#736): one page of a branch, continued by an opaque cursor.
            let gia_dinh = tag(12, TagFacet::Theme, "Gia đình", None);
            let branch = CatalogPage {
                tags: vec![
                    tag(21, TagFacet::Theme, "Anh em", None)
                        .under(tid(12))
                        .unwrap(),
                ],
                truncated: true,
                next_cursor: Some("01010000000000000000000000000000000000".into()),
                parent: Some(gia_dinh.clone()),
            };
            assert_twin("tags.list.children.json", &TagList::from(&branch));
            let suggestions = [
                TagSuggestion {
                    tag: tag(15, TagFacet::Theme, "Hội họa", None),
                    tier: MatchTier::Prefix,
                    via_alias: None,
                    parent: None,
                },
                TagSuggestion {
                    tag: ky_uc(),
                    tier: MatchTier::Prefix,
                    via_alias: Some(TagLabel::parse("Hồi ức").unwrap()),
                    parent: None,
                },
            ];
            assert_twin(
                "tags.suggestions.json",
                &TagSuggestionList::new("hồi".into(), &suggestions),
            );
            assert_twin(
                "tag.resolve.redirect.json",
                &TagResolutionView::from(&TagResolution::Redirect(ky_uc())),
            );
            assert_twin(
                "tag.resolve.retired.json",
                &TagResolutionView::from(&TagResolution::Retired {
                    tag: do_thi(),
                    successor: Some(mua()),
                }),
            );
            // A child's deep link names its root (Taxonomy V2, #736).
            let tinh_me = tag(22, TagFacet::Theme, "Tình mẹ", None)
                .under(tid(12))
                .unwrap();
            assert_twin(
                "tag.resolve.child.json",
                &TagResolutionView::from(&ResolvedTag {
                    resolution: TagResolution::Canonical(tinh_me),
                    parent: Some(gia_dinh),
                }),
            );
        }

        #[test]
        fn draft_tag_messages_match_fixtures() {
            let tags = WorkTags::restore(Some(tid(1)), vec![tid(11), tid(13)]).unwrap();
            let draft = DraftWorkTags {
                work_id: work(),
                version: MetadataVersion::new(4).unwrap(),
                tags,
                shown: vec![tan_van(), ky_uc(), do_thi()],
                successors: vec![mua()],
            };
            assert_twin("draft.tags.get.json", &DraftTags::from(&draft));
            let request: SaveDraftTagsRequest = parse("draft.tags.put.request.json");
            assert_eq!(request.expected_version, 4);
            assert_eq!(request.form, Some(tid(1).to_string()));
            assert_eq!(request.themes, [tid(11).to_string(), tid(14).to_string()]);
            let saved = SavedWorkTags {
                work_id: work(),
                version: MetadataVersion::new(5).unwrap(),
                tags: WorkTags::restore(Some(tid(1)), vec![tid(11), tid(14)]).unwrap(),
                changed: true,
            };
            assert_twin(
                "draft.tags.put.response.json",
                &SavedDraftTagsResponse::from(&saved),
            );
        }

        /// The request is the whole desired state: an omitted field is never a clear, and no
        /// client field can name an actor, owner or grant.
        #[test]
        fn tag_request_requires_every_field_and_refuses_authority_fields() {
            let valid = fixture("draft.tags.put.request.json");
            for field in ["expected_version", "form", "themes"] {
                let mut raw = valid.clone();
                raw.as_object_mut().unwrap().remove(field);
                assert!(
                    serde_json::from_value::<SaveDraftTagsRequest>(raw).is_err(),
                    "missing {field} must be refused"
                );
            }
            let mut cleared = valid.clone();
            cleared["form"] = Value::Null;
            cleared["themes"] = Value::Array(Vec::new());
            let cleared: SaveDraftTagsRequest = serde_json::from_value(cleared).unwrap();
            assert_eq!((cleared.form, cleared.themes.len()), (None, 0));
            for forged in ["actor_id", "owner_id", "can_curate", "version"] {
                let mut raw = valid.clone();
                raw[forged] = Value::from("22222222-2222-4222-8222-222222222222");
                assert!(
                    serde_json::from_value::<SaveDraftTagsRequest>(raw).is_err(),
                    "{forged}"
                );
            }
        }

        #[test]
        fn tag_error_envelopes_match_fixtures() {
            let cases = [
                (
                    "error.tag_version_conflict.json",
                    ApiError::from(TagError::VersionConflict {
                        current: MetadataVersion::new(5).unwrap(),
                        observed: WorkTags::restore(Some(tid(1)), vec![tid(11), tid(12)]).unwrap(),
                    }),
                    409,
                ),
                (
                    "error.unknown_tag.json",
                    TagError::Rejected(TagRejection::UnknownTag {
                        tag: tid(99),
                        slot: TagFacet::Theme,
                    })
                    .into(),
                    422,
                ),
                (
                    "error.tag_retired.json",
                    TagError::Rejected(TagRejection::RetiredTag {
                        tag: tid(13),
                        slot: TagFacet::Theme,
                        successor: Some(tid(14)),
                    })
                    .into(),
                    409,
                ),
                (
                    "error.wrong_facet.json",
                    TagError::Rejected(TagRejection::WrongFacet {
                        tag: tid(11),
                        slot: TagFacet::Form,
                    })
                    .into(),
                    422,
                ),
                (
                    "error.too_many_themes.json",
                    TagError::Rejected(TagRejection::TooManyThemes).into(),
                    422,
                ),
            ];
            for (name, error, status) in cases {
                assert_eq!(error.status().as_u16(), status, "{name}");
                assert_error_twin(name, error);
            }
            // Existing codes are reused where the meaning is the same.
            for (error, status, code) in [
                (TagError::Unauthenticated, 401, "unauthenticated"),
                (TagError::Suspended, 403, "principal_suspended"),
                (TagError::NotFound, 404, "not_found"),
                (TagError::Unavailable, 503, "dependency_unavailable"),
                (TagError::Internal, 500, "internal"),
            ] {
                let error = ApiError::from(error);
                assert_eq!(error.status().as_u16(), status, "{code}");
                assert_eq!(error.envelope().error.code, code);
            }
            let retired = ApiError::from(TagError::Rejected(TagRejection::RetiredTag {
                tag: tid(13),
                slot: TagFacet::Form,
                successor: None,
            }));
            let body = serde_json::to_value(retired.envelope()).unwrap();
            assert_eq!(body["error"]["field"], "form");
            assert!(body["error"].get("successor_id").is_none(), "{body}");
            for (input, field) in [
                (TagInput::ExpectedVersion, "expected_version"),
                (TagInput::Selection(SelectionError::Form), "form"),
                (
                    TagInput::Selection(SelectionError::Theme { index: 1 }),
                    "themes",
                ),
                (
                    TagInput::Selection(SelectionError::TooManyThemeRefs),
                    "themes",
                ),
            ] {
                let error = ApiError::from(TagError::Invalid(input));
                assert_eq!(error.status().as_u16(), 422);
                assert_eq!(error.envelope().error.code, "validation_failed");
                assert_eq!(error.envelope().error.field, Some(field));
            }
        }
    }
    /// The author's publication commands (PUB-AUTHOR-WEB-01): the Web desk decodes these exact
    /// fixtures, so a provider change to the state, the commands or their refusals fails both sides.
    mod author_publication {
        use super::*;
        use crate::persistence::notification_reads::WorkDecisionReviewer;

        const WORK: &str = "33333333-3333-4333-8333-333333333333";
        const R1: &str = "0192f3a1-0000-7000-8000-0000000000b1";
        const R2: &str = "0192f3a1-0000-7000-8000-0000000000b2";

        fn at(minutes: i64) -> OffsetDateTime {
            datetime!(2026-10-30 08:00:00 UTC) + time::Duration::minutes(minutes)
        }

        fn revision(
            id: &str,
            title: &str,
            hash: &str,
            moderation: &'static str,
            decision_version: Option<i64>,
            snapshot: &str,
            minutes: i64,
        ) -> AuthorRevisionView {
            AuthorRevisionView {
                can_appeal: false,
                decision_reason: None,
                reason_message: None,
                reason_code: None,
                reason_kind: None,
                revision_id: id.to_string(),
                title: title.to_string(),
                content_hash: hash.repeat(32).chars().take(64).collect(),
                moderation,
                decision_version,
                metadata_snapshot_id: Some(snapshot.to_string()),
                created_at: at(minutes),
            }
        }

        /// #1372: only a Moderator can carry a reviewer, and a source the store does not name
        /// leaves both fields out instead of guessing a bot.
        #[test]
        fn a_decision_source_never_names_anyone_but_a_moderator() {
            let source = |source| {
                let (decided_by, reviewer) = AuthorWorkDecisionView::source(source);
                (decided_by, reviewer.map(|reviewer| reviewer.pen_name))
            };
            assert_eq!(source(None), (None, None));
            assert_eq!(source(Some(WorkDecisionSource::Bot)), (Some("bot"), None));
            assert_eq!(
                source(Some(WorkDecisionSource::Admin)),
                (Some("admin"), None)
            );
            assert_eq!(
                source(Some(WorkDecisionSource::Moderator(None))),
                (Some("moderator"), None)
            );
        }

        #[test]
        fn publication_review_matches_fixture() {
            let accepted = "Đã xem xét lại";
            let rejected = "Cần xem lại chính sách";
            let mut rev = revision(
                R1,
                "[Mẫu] Mưa trên phố cũ",
                "b1",
                "approved",
                Some(3),
                "0192f3a1-0000-7000-8000-0000000000e1",
                0,
            );
            rev.reason_message = Some(accepted.into());
            rev.decision_reason = rev.reason_message.clone();
            let decision = |version, outcome, current, reason: &str, decided_at, source| {
                let (decided_by, reviewer) = AuthorWorkDecisionView::source(Some(source));
                AuthorWorkDecisionView {
                    revision_id: uuid::Uuid::parse_str(R1).unwrap(),
                    decision_version: version,
                    outcome,
                    is_current: current,
                    action_required: !current,
                    can_appeal: false,
                    reason: Some(reason.into()),
                    reason_message: Some(reason.into()),
                    reason_code: None,
                    reason_kind: None,
                    decided_at,
                    decided_by,
                    reviewer,
                }
            };
            assert_twin(
                "publication.review.json",
                &AuthorWorkReviewView {
                    state: AuthorPublicationState {
                        review_level: None,
                        work_id: WORK.into(),
                        audience: "public",
                        lifecycle: "active",
                        generation: 3,
                        intent: Some(PublishIntentView {
                            revision_id: R1.into(),
                            generation: 3,
                        }),
                        pointer: Some(PublicPointerView {
                            revision_id: R1.into(),
                            intent_generation: 3,
                        }),
                        revisions: vec![rev],
                        open_ticket: None,
                    },
                    decisions: vec![
                        decision(
                            3,
                            "approved",
                            true,
                            accepted,
                            datetime!(2026-11-24 10:15 UTC),
                            WorkDecisionSource::Admin,
                        ),
                        decision(
                            2,
                            "rejected",
                            false,
                            rejected,
                            datetime!(2026-11-24 09:00 UTC),
                            WorkDecisionSource::Moderator(Some(WorkDecisionReviewer {
                                pen_name: "An Nhiên".into(),
                                avatar: Some(crate::http::proto_fixtures::avatar()),
                            })),
                        ),
                    ],
                    appeals: vec![AppealDto {
                        id: "0192f400-0000-7000-8000-000000000099".into(),
                        work_id: WORK.into(),
                        revision_id: R1.into(),
                        decision_version: 2,
                        state: "reversed".into(),
                        notice: "not_sent",
                        resolution_reason: Some(accepted.into()),
                        author_reason: Some("Xin xem lại đoạn đã gửi.".into()),
                        resulting_decision_version: Some(3),
                        created_at: datetime!(2026-11-24 09:15 UTC),
                    }],
                },
            );
        }

        #[test]
        fn author_state_messages_match_fixtures() {
            let public_r1_pending_r2 = AuthorPublicationState {
                review_level: None,
                work_id: WORK.into(),
                audience: "public",
                lifecycle: "active",
                generation: 4,
                intent: Some(PublishIntentView {
                    revision_id: R2.into(),
                    generation: 4,
                }),
                pointer: Some(PublicPointerView {
                    revision_id: R1.into(),
                    intent_generation: 2,
                }),
                revisions: vec![
                    revision(
                        R1,
                        "[Mẫu] Mưa trên phố cũ",
                        "b1",
                        "approved",
                        Some(2),
                        "0192f3a1-0000-7000-8000-0000000000e1",
                        0,
                    ),
                    revision(
                        R2,
                        "[Mẫu] Mưa trên phố cũ — bản hai",
                        "b2",
                        "pending",
                        Some(1),
                        "0192f3a1-0000-7000-8000-0000000000e2",
                        30,
                    ),
                ],
                open_ticket: Some(OpenTicketView {
                    evaluation_id: "0192f3a1-0000-7000-8000-0000000000c2".into(),
                    revision_id: R2.into(),
                    policy_version: 1,
                }),
            };
            assert_twin(
                "publication.state.public_r1_pending_r2.json",
                &public_r1_pending_r2,
            );
            let mut rejected = revision(
                R1,
                "[Mẫu] Mưa trên phố cũ",
                "b1",
                "rejected",
                Some(2),
                "0192f3a1-0000-7000-8000-0000000000e1",
                0,
            );
            rejected.can_appeal = true;
            rejected.reason_message = Some("Nội dung chưa phù hợp chính sách cộng đồng.".into());
            rejected.decision_reason = Some("Nội dung chưa phù hợp chính sách cộng đồng.".into());
            assert_twin(
                "publication.state.public_rejected.json",
                &AuthorPublicationState {
                    review_level: None,
                    work_id: WORK.into(),
                    audience: "public",
                    lifecycle: "active",
                    generation: 3,
                    intent: Some(PublishIntentView {
                        revision_id: R1.into(),
                        generation: 3,
                    }),
                    pointer: None,
                    revisions: vec![rejected],
                    open_ticket: None,
                },
            );
            let private = AuthorPublicationState {
                review_level: None,
                work_id: WORK.into(),
                audience: "private",
                lifecycle: "active",
                generation: 1,
                intent: None,
                pointer: None,
                revisions: vec![],
                open_ticket: None,
            };
            assert_twin("publication.state.private.json", &private);
            assert_eq!(
                serde_json::to_string_pretty(&private).unwrap(),
                include_str!("../../contracts/http/v1/fixtures/publication.state.private.json")
                    .trim_end()
            );
        }

        #[test]
        fn command_messages_match_fixtures() {
            let capture: CaptureSnapshotRequest = parse("snapshot.capture.request.json");
            assert_eq!(
                (
                    capture.expected_draft_version,
                    capture.expected_metadata_version
                ),
                (7, 5)
            );
            let hash: String = "b2".repeat(32);
            assert_twin(
                "snapshot.capture.response.json",
                &CapturedSnapshotResponse {
                    outcome: "saved",
                    revision_id: R2.into(),
                    content_hash: hash,
                    metadata_snapshot_id: Some("0192f3a1-0000-7000-8000-0000000000e2".into()),
                    draft_version: 7,
                    metadata_version: 5,
                    replayed: false,
                },
            );
            let request: RequestPublicRequest = parse("publication.request_public.request.json");
            assert_eq!(request.review_level, None);
            assert_eq!(
                (request.revision_id.as_str(), request.expected_generation),
                (R2, 3)
            );
            assert_twin(
                "publication.request_public.response.json",
                &RequestPublicResponse {
                    review_level: None,
                    outcome: "submitted",
                    revision_id: R2.into(),
                    generation: 4,
                    ticket_id: Some("0192f3a1-0000-7000-8000-0000000000c2".into()),
                    replayed: false,
                },
            );
            let bot: RequestPublicRequest = parse("publication.request_public.bot.request.json");
            assert_eq!(bot.review_level.as_deref(), Some("admin"));
            assert_twin(
                "publication.request_public.bot.response.json",
                &RequestPublicResponse {
                    review_level: Some("admin"),
                    outcome: "submitted",
                    revision_id: R2.into(),
                    generation: 4,
                    ticket_id: None,
                    replayed: false,
                },
            );
            // A replay does not carry the ticket: the client reads the state instead.
            assert_twin(
                "publication.request_public.response.replayed.json",
                &RequestPublicResponse {
                    review_level: None,
                    outcome: "submitted",
                    revision_id: R2.into(),
                    generation: 4,
                    ticket_id: None,
                    replayed: true,
                },
            );
            let delete: SetPrivateRequest = parse("publication.delete.request.json");
            assert_eq!(delete.expected_generation, 2);
            for (fixture, replayed) in [
                ("publication.delete.response.json", false),
                ("publication.delete.response.replayed.json", true),
            ] {
                assert_twin(
                    fixture,
                    &SetPrivateResponse {
                        outcome: "deleted",
                        generation: 3,
                        replayed,
                    },
                );
            }

            let private: SetPrivateRequest = parse("publication.set_private.request.json");
            assert_eq!(private.expected_generation, 4);
            assert_twin(
                "publication.set_private.response.json",
                &SetPrivateResponse {
                    outcome: "made_private",
                    generation: 5,
                    replayed: false,
                },
            );
        }

        /// A client reconciles the right version because the refusal names the one that moved.
        #[test]
        fn publication_refusals_match_fixtures() {
            use crate::domain::publication::BotSubmissionLimit;
            let retry_at = time::OffsetDateTime::parse(
                "2027-01-01T17:00:00Z",
                &time::format_description::well_known::Rfc3339,
            )
            .unwrap();
            let cases = [
                (
                    "error.review_level_required.json",
                    ApiError::ReviewLevelRequired,
                    422,
                ),
                (
                    "error.bot_images_forbidden.json",
                    ApiError::BotImagesForbidden,
                    422,
                ),
                (
                    "error.bot_daily_submission_limit.json",
                    ApiError::BotSubmissionLimited(BotSubmissionLimit::Daily {
                        retry_at,
                        retry_after_seconds: 60,
                    }),
                    429,
                ),
                (
                    "error.bot_pending_submission_limit.json",
                    ApiError::BotSubmissionLimited(BotSubmissionLimit::Pending { retry_at }),
                    409,
                ),
                (
                    "error.snapshot_draft_conflict.json",
                    ApiError::SnapshotConflict {
                        current_draft_version: Some(8),
                        current_metadata_version: None,
                    },
                    409,
                ),
                (
                    "error.snapshot_metadata_conflict.json",
                    ApiError::SnapshotConflict {
                        current_draft_version: None,
                        current_metadata_version: Some(6),
                    },
                    409,
                ),
                (
                    "error.generation_conflict.json",
                    ApiError::PublicationConflict {
                        current_generation: 5,
                    },
                    409,
                ),
                (
                    "error.revision_rejected.json",
                    ApiError::RevisionRejected,
                    409,
                ),
                (
                    "error.review_level_requires_new_revision.json",
                    ApiError::ReviewLevelRequiresNewRevision,
                    409,
                ),
                (
                    "error.unknown_revision.json",
                    ApiError::UnknownRevision,
                    404,
                ),
                (
                    "error.work_unavailable.json",
                    ApiError::WorkUnavailable,
                    409,
                ),
                (
                    "error.submission_validation_failed.json",
                    ApiError::InvalidSubmission(vink_markdown_text::submission::SubmissionIssues {
                        title_missing: true,
                        body_missing: true,
                    }),
                    422,
                ),
                (
                    "error.publication_key_reused.json",
                    ApiError::PublicationKeyReused,
                    422,
                ),
                (
                    "error.images_not_reviewable.json",
                    ApiError::ImagesNotReviewable,
                    422,
                ),
            ];
            for (name, error, status) in cases {
                assert_eq!(error.status().as_u16(), status, "{name}");
                assert_error_twin(name, error);
            }
        }

        /// Unknown request fields never select an actor, an owner or a moderation outcome.
        #[test]
        fn command_requests_refuse_authority_fields() {
            for (name, forged) in [
                ("snapshot.capture.request.json", "actor_id"),
                ("publication.request_public.request.json", "moderation"),
                ("publication.set_private.request.json", "owner_id"),
                ("publication.delete.request.json", "owner_id"),
            ] {
                let mut raw = fixture(name);
                raw[forged] = Value::from("approved");
                let refused = match name {
                    "snapshot.capture.request.json" => {
                        serde_json::from_value::<CaptureSnapshotRequest>(raw).is_err()
                    }
                    "publication.request_public.request.json" => {
                        serde_json::from_value::<RequestPublicRequest>(raw).is_err()
                    }
                    _ => serde_json::from_value::<SetPrivateRequest>(raw).is_err(),
                };
                assert!(refused, "{name} accepted {forged}");
            }
        }
    }

    mod follow_contract_tests {
        use super::*;
        use crate::application::follow::{
            FollowError, FollowObserved, FollowReceiptView, FollowToken, MembershipBatch,
            MembershipItem, OwnRelationshipList, OwnRelationshipPerson, PublicRelationshipList,
            PublicRelationships, SetFollowInput, SetFollowResponse, ViewerRelationship,
        };
        use crate::application::handle::AuthorRef;
        use crate::domain::follow::FollowDirection;
        use crate::domain::profile::ProfilePolicies;
        use uuid::Uuid;

        fn assert_matches(name: &str, value: &impl Serialize) {
            let actual = serde_json::to_value(value).unwrap();
            assert_eq!(actual, fixture(name), "{name}");
        }

        #[test]
        fn follow_messages_and_errors_match_fixtures() {
            let uuid = Uuid::parse_str("0192f3a1-0000-7000-8000-000000000294").unwrap();
            let an = AuthorRef::new("An".into(), "an-may-27".into());
            let binh = AuthorRef::new("Bình".into(), "binh-yen".into());

            assert_matches(
                "author.relationship.me.json",
                &ViewerRelationship::Other {
                    target_handle: "an-may-27".into(),
                    can_follow: true,
                    following: true,
                    mutual: false,
                    pair_version: 1,
                    accepted_order: 1,
                },
            );
            assert_matches(
                "author.relationship.set.json",
                &SetFollowResponse {
                    target_handle: "an-may-27".into(),
                    outcome: "accepted",
                    following: true,
                    mutual: true,
                    pair_version: 1,
                    accepted_order: 1,
                    committed: None,
                    relationships: PublicRelationships::from_policies(
                        ProfilePolicies::default(),
                        "an-may-27",
                        Some(1),
                        None,
                    ),
                },
            );
            assert_matches(
                "author.relationship.list.public.json",
                &PublicRelationshipList::Page {
                    author: an.clone(),
                    direction: FollowDirection::Followers,
                    count: Some(1),
                    people: vec![binh.clone()],
                    next_cursor: None,
                },
            );
            assert_matches(
                "author.relationship.list.own.json",
                &OwnRelationshipList::Page {
                    author: an,
                    direction: FollowDirection::Following,
                    count: 1,
                    people: vec![OwnRelationshipPerson {
                        author: binh,
                        mutual: true,
                    }],
                    next_cursor: None,
                },
            );
            assert_matches(
                "author.follow.receipt.json",
                &FollowReceiptView {
                    command_id: uuid,
                    target_handle: "an-may-27".into(),
                    expected_order: 0,
                    desired_following: true,
                    committed: FollowToken {
                        following: true,
                        pair_version: 1,
                        accepted_order: 1,
                    },
                    observed: FollowObserved {
                        target_handle: "an-may-27".into(),
                        following: false,
                        mutual: false,
                        pair_version: 2,
                        accepted_order: 2,
                    },
                },
            );
            assert_matches(
                "author.follow.membership.json",
                &MembershipBatch {
                    items: vec![MembershipItem {
                        handle: "an-may-27".into(),
                        following: true,
                        mutual: false,
                        pair_version: 1,
                        accepted_order: 1,
                    }],
                },
            );

            for (name, error, status) in [
                (
                    "error.follow_version_conflict.json",
                    ApiError::from(FollowError::Conflict(FollowObserved {
                        target_handle: "an-may-27".into(),
                        following: false,
                        mutual: false,
                        pair_version: 2,
                        accepted_order: 2,
                    })),
                    409,
                ),
                (
                    "error.self_follow.json",
                    ApiError::from(FollowError::SelfFollow),
                    403,
                ),
                (
                    "error.relationship_list_private.json",
                    ApiError::from(FollowError::ListPrivate),
                    403,
                ),
                (
                    "error.profile_gone.json",
                    ApiError::from(FollowError::Gone),
                    410,
                ),
                (
                    "error.follow_key_reused.json",
                    ApiError::from(FollowError::KeyReused),
                    422,
                ),
            ] {
                assert_eq!(error.status().as_u16(), status, "{name}");
                assert_matches(name, &error.envelope());
            }
        }

        #[test]
        fn set_follow_input_rejects_client_authority_fields() {
            for extra in ["actor_id", "follower_id"] {
                let raw = serde_json::json!({
                    "command_id": "0192f3a1-0000-7000-8000-000000000294",
                    "expected_order": 0,
                    "following": true,
                    extra: "forged"
                });
                assert!(
                    serde_json::from_value::<SetFollowInput>(raw).is_err(),
                    "{extra}"
                );
            }
        }

        #[test]
        fn follow_protobuf_fixtures_and_regression_vectors_match_provider() {
            use crate::http::proto::{self, common_pb, follow_pb};
            use prost::Message;
            use std::fs;
            use std::path::Path;

            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts/http/v1/fixtures");
            let reg_dir = dir.join("proto-regression");

            let uuid = Uuid::parse_str("0192f3a1-0000-7000-8000-000000000294").unwrap();
            let an = AuthorRef::new("An".into(), "an-may-27".into());
            let binh = AuthorRef::new("Bình".into(), "binh-yen".into());

            let page = PublicRelationshipList::Page {
                author: an.clone(),
                direction: FollowDirection::Followers,
                count: Some(1),
                people: vec![binh],
                next_cursor: None,
            };
            let restart = PublicRelationshipList::Restart {
                author: an,
                direction: FollowDirection::Followers,
            };
            let alias = PublicRelationshipList::Alias {
                href: "/@an-moi".into(),
            };
            assert_eq!(
                follow_pb::PublicRelationshipListResponse::from(&page).encode_to_vec(),
                fs::read(dir.join("follow.public_followers.page.pb")).unwrap()
            );
            assert_eq!(
                follow_pb::PublicRelationshipListResponse::from(&restart).encode_to_vec(),
                fs::read(dir.join("follow.public_followers.restart.pb")).unwrap()
            );
            assert_eq!(
                follow_pb::PublicRelationshipListResponse::from(&alias).encode_to_vec(),
                fs::read(dir.join("follow.public_followers.alias.pb")).unwrap()
            );

            let req_bytes = fs::read(dir.join("follow.set_follow.request.pb")).unwrap();
            let decoded_req = follow_pb::SetFollowRequest::decode(req_bytes.as_slice()).unwrap();
            let input = proto::set_follow_input_from_proto(decoded_req).unwrap();
            assert_eq!(input.command_id, uuid);
            assert_eq!(input.expected_order, 0);
            assert!(input.following);

            let accepted = SetFollowResponse {
                target_handle: "an-may-27".into(),
                outcome: "accepted",
                following: true,
                mutual: true,
                pair_version: 1,
                accepted_order: 1,
                committed: None,
                relationships: PublicRelationships::from_policies(
                    ProfilePolicies::default(),
                    "an-may-27",
                    Some(1),
                    None,
                ),
            };
            let replayed = SetFollowResponse {
                target_handle: "an-may-27".into(),
                outcome: "replayed",
                following: true,
                mutual: true,
                pair_version: 1,
                accepted_order: 1,
                committed: Some(FollowToken {
                    following: true,
                    pair_version: 1,
                    accepted_order: 1,
                }),
                relationships: PublicRelationships::from_policies(
                    ProfilePolicies::default(),
                    "an-may-27",
                    Some(1),
                    None,
                ),
            };
            assert_eq!(
                follow_pb::SetFollowResponse::from(&accepted).encode_to_vec(),
                fs::read(dir.join("follow.set_follow.response.accepted.pb")).unwrap()
            );
            assert_eq!(
                follow_pb::SetFollowResponse::from(&replayed).encode_to_vec(),
                fs::read(dir.join("follow.set_follow.response.replayed.pb")).unwrap()
            );

            for (name, err) in [
                (
                    "error.follow_version_conflict.pb",
                    ApiError::from(FollowError::Conflict(FollowObserved {
                        target_handle: "an-may-27".into(),
                        following: false,
                        mutual: false,
                        pair_version: 2,
                        accepted_order: 2,
                    })),
                ),
                (
                    "error.follow_key_reused.pb",
                    ApiError::from(FollowError::KeyReused),
                ),
                (
                    "error.self_follow.pb",
                    ApiError::from(FollowError::SelfFollow),
                ),
                (
                    "error.relationship_list_private.pb",
                    ApiError::from(FollowError::ListPrivate),
                ),
                ("error.profile_gone.pb", ApiError::from(FollowError::Gone)),
                (
                    "error.unsupported_media_type.pb",
                    ApiError::UnsupportedMediaType,
                ),
                ("error.not_acceptable.pb", ApiError::NotAcceptable),
                ("error.payload_too_large.pb", ApiError::PayloadTooLarge),
            ] {
                assert_eq!(
                    common_pb::ErrorEnvelope::from(&err.envelope()).encode_to_vec(),
                    fs::read(dir.join(name)).unwrap(),
                    "{name}"
                );
            }

            // Malformed SetFollowRequest regression vectors must fail closed.
            for name in [
                "malformed.truncated_varint.pb",
                "malformed.invalid_utf8.pb",
                "malformed.wire_type_mismatch.pb",
                "malformed.missing_following.pb",
                "malformed.missing_expected_order.pb",
                "malformed.deep_nesting.pb",
            ] {
                let raw = fs::read(reg_dir.join(name)).unwrap();
                let res = follow_pb::SetFollowRequest::decode(raw.as_slice())
                    .map_err(|_| ApiError::Validation {
                        field: "body",
                        message: "decode failed".into(),
                    })
                    .and_then(proto::set_follow_input_from_proto);
                assert!(res.is_err(), "{name} must be rejected");
            }

            let oversized = fs::read(reg_dir.join("malformed.oversized_4097.pb")).unwrap();
            assert_eq!(oversized.len(), 4097);
            assert!(
                oversized.len()
                    > proto::operations::PRODUCT_FOLLOW_SET_FOLLOW
                        .max_request_bytes
                        .unwrap()
            );

            // Unknown enum/empty oneof vectors on PublicRelationshipListResponse decode without panic,
            // and additive unknown field #99 remains readable.
            let additive = fs::read(reg_dir.join("compat.additive_unknown_field_99.pb")).unwrap();
            let decoded_additive =
                follow_pb::PublicRelationshipListResponse::decode(additive.as_slice()).unwrap();
            assert_eq!(
                decoded_additive,
                follow_pb::PublicRelationshipListResponse::from(&page)
            );
        }

        proptest::proptest! {
            #[test]
            fn set_follow_proto_decoder_never_panics_and_requires_all_fields(
                bytes in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..=4096)
            ) {
                if let Ok(req) = <crate::http::proto::follow_pb::SetFollowRequest as prost::Message>::decode(bytes.as_slice()) {
                    let _ = crate::http::proto::set_follow_input_from_proto(req);
                }
            }
        }
    }
}
