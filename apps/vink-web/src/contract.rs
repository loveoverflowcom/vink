//! The web app's own representations of the Vink HTTP API v1.
//!
//! The canonical contract and fixtures belong to the provider:
//! `services/vink-app/contracts/http/v1/`. Tests in this module decode those fixtures so a
//! provider change that breaks this consumer fails here. Identifiers and timestamps stay
//! strings: the browser displays and echoes them, it does not interpret them.

use serde::{Deserialize, Serialize};
pub mod author_works;
pub mod collections;
pub mod moderation;
pub mod proto;
pub mod publication;
pub mod reports;
pub mod work_cases;

/// The one document shape (`VDR-DOCUMENT-SOURCE-FORMAT@r2`): an explicit format and the
/// author's exact source. An unknown format fails to decode instead of being guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentFormatDto {
    Default,
    Markdown,
}

impl DocumentFormatDto {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Markdown => "markdown",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "default" => Some(Self::Default),
            "markdown" => Some(Self::Markdown),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentDto {
    pub format: DocumentFormatDto,
    pub source: String,
}

/// `GET /api/v1/works` (TAG-PR-04): one page of the public library. Only the default request
/// (the home page) is consumed today; search, filter and paging UI belong to #100.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkList {
    pub works: Vec<WorkCard>,
    pub filters: WorkFilters,
    /// `None` is the end of the list.
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkFilters {
    pub q: Option<String>,
    pub tags: Vec<TagFilter>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagFilter {
    pub requested: String,
    /// `canonical`, `redirect`, `retired` or `not_found`.
    pub resolution: String,
    pub tag: Option<TagDto>,
}

/// A catalog tag with its description and status (filters, tag resolution).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagDto {
    pub tag_id: String,
    pub facet: String,
    pub label: String,
    pub slug: String,
    pub description: Option<String>,
    pub status: String,
    pub successor: Option<TagRefDto>,
    /// The root of a child theme when the answer names it (Taxonomy V2, additive; absent in
    /// older answers).
    #[serde(default)]
    pub parent: Option<TagRefDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagRefDto {
    pub tag_id: String,
    pub label: String,
    pub slug: String,
}

/// A public tag on a card or a publication: active, current label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicTagDto {
    pub tag_id: String,
    pub facet: String,
    pub label: String,
    pub slug: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkCard {
    pub work_id: String,
    pub title: String,
    #[serde(default)]
    pub excerpt: Option<String>,
    pub author_display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<AuthorProjection>,
    pub published_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_published_at: Option<String>,
    pub tags: Vec<PublicTagDto>,
    /// At most three effective child themes of the served revision, in catalog order (Taxonomy
    /// V2 #737, additive; absent when none). `tags` stays the author's own choice.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub child_tags: Vec<PublicTagDto>,
    /// Thấm → Nhận xét → Lượt xem (DISC-CARD-01, additive); absent when the server could not
    /// read them, so the card shows no numbers rather than zeros.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<PublicWorkStatsDto>,
}

/// The public numbers of one card. `views` is absent before counting started (never “0”).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicWorkStatsDto {
    pub tham: i64,
    pub comments: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub views: Option<PublicWorkViewsDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicWorkViewsDto {
    pub count: i64,
    /// `YYYY-MM-DD` in Asia/Ho_Chi_Minh, when the total starts after the first publication.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counted_since: Option<String>,
}

#[cfg(any(test, feature = "browser"))]
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum FeedResponse {
    Page {
        viewer: String,
        has_following: bool,
        works: Vec<WorkCard>,
        retained: Vec<WorkCard>,
        next_cursor: Option<String>,
    },
    Checked {
        viewer: String,
        retained: Vec<WorkCard>,
    },
    Restart,
}

#[cfg(feature = "browser")]
impl FeedResponse {
    pub(crate) fn viewer(&self) -> Option<&str> {
        match self {
            Self::Page { viewer, .. } | Self::Checked { viewer, .. } => Some(viewer),
            Self::Restart => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Publication {
    // Fixed for the lifetime of the snapshot. No spare capacity per cached publication.
    #[serde(default, skip_serializing_if = "<[DraftImage]>::is_empty")]
    pub images: Box<[DraftImage]>,
    pub work_id: String,
    pub revision_id: String,
    pub title: String,
    pub author_display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<AuthorProjection>,
    pub published_at: String,
    pub document: DocumentDto,
    pub tags: Vec<PublicTagDto>,
    /// As on a card: the served revision's child themes, at most three (Taxonomy V2, additive).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub child_tags: Vec<PublicTagDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account_kind: Option<AccountKind>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftList {
    pub drafts: Vec<DraftCard>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftCard {
    pub work_id: String,
    pub title: String,
    /// Label inferred while untitled (#1106). `None` = unknown (older provider or a row saved
    /// before labels); `Some("")` = no visible text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub version: i64,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub work_id: String,
    pub title: String,
    /// Label the provider inferred from this source (#1106); never sent back as a title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub version: i64,
    pub updated_at: String,
    pub document: DocumentDto,
    /// Images linked to exactly this version (WR-08), each `ready`. A reference in the source that
    /// is not listed here keeps its description and is never fetched.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<DraftImage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateDraftRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_author: Option<String>,
    pub work_id: String,
    pub document: DocumentDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveDraftRequest {
    pub expected_version: i64,
    /// Always absent for Markdown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub document: DocumentDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDraft {
    pub work_id: String,
    pub version: i64,
    pub updated_at: String,
    /// Images linked to exactly this version. An ID the source names but this list lacks is not
    /// part of the draft yet, whatever its upload answered.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub image_ids: Vec<String>,
}

/// `POST /api/v1/drafts/{id}/images`: reserves the place of one prepared picture. The same key and
/// facts always name the same image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReserveDraftImageRequest {
    pub command_key: String,
    pub mime: String,
    pub bytes: u64,
    /// SHA-256 of the bytes that follow, in lowercase hexadecimal.
    pub sha256: String,
}

/// Answer of both image commands, and each image linked to a draft. `image` is there once `ready`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftImage {
    pub asset_id: String,
    pub state: DraftImageState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<StoredImage>,
}

/// The verified facts of one stored image. A reader reserves its place by them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredImage {
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftImageState {
    AwaitingBytes,
    Ready,
}

/// `GET /api/v1/tags`: active tags, forms first; `truncated` when more than 200 exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagList {
    pub tags: Vec<TagDto>,
    pub truncated: bool,
    /// Continues the list; `None` at the end of the data (Taxonomy V2, additive).
    #[serde(default)]
    pub next_cursor: Option<String>,
    /// The root whose branch is listed (Taxonomy V2, additive).
    #[serde(default)]
    pub parent: Option<TagRefDto>,
}

/// `GET /api/v1/tags/slugs/{slug}`: `canonical`, `redirect` or `retired`, with the root of a
/// child theme in `tag.parent`, so a deep link can open its branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagResolution {
    pub resolution: String,
    pub tag: TagDto,
}

/// `GET /api/v1/tags/suggestions`: `query` echoes `q`, so an answer to older input is dropped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagSuggestions {
    pub query: String,
    pub suggestions: Vec<TagSuggestion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagSuggestion {
    pub tag: TagDto,
    /// `exact`, `folded` or `prefix`; kept as text so a new value is not a crash.
    #[serde(rename = "match")]
    pub match_kind: String,
    pub via_alias: Option<String>,
}

/// `GET /api/v1/drafts/{id}/tags`: the actor's draft tags with their own `version`. A retired
/// tag already on the draft stays here with `status: "retired"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftTags {
    pub work_id: String,
    pub version: i64,
    pub form: Option<TagDto>,
    pub themes: Vec<TagDto>,
}

/// `PUT /api/v1/drafts/{id}/tags`: the whole desired state; every field is required, so `form:
/// null` and `themes: []` are sent explicitly and clear, never an omission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveDraftTagsRequest {
    pub expected_version: i64,
    pub form: Option<String>,
    pub themes: Vec<String>,
}

/// Answer of an accepted tag save: identities only, as committed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDraftTags {
    pub work_id: String,
    pub version: i64,
    pub changed: bool,
    pub form: Option<String>,
    pub themes: Vec<String>,
}

/// The stored draft tags (IDs) carried by a tag `version_conflict`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredTags {
    pub form: Option<String>,
    pub themes: Vec<String>,
}

/// The badge belongs to the writer of this comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentAuthor {
    #[serde(flatten)]
    pub attribution: AuthorProjection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_moderator: Option<bool>,
}

/// Actor-free wire DTOs. Only these enter the SSR resource/hydration payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicDiscussionPage {
    pub work_id: String,
    pub settings: CommentsSettings,
    pub roots: Vec<PublicRootThread>,
    pub next_cursor: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicRootThread {
    pub root: PublicRootView,
    pub public_replies: i64,
    pub preview: Vec<PublicComment>,
    pub preview_next_cursor: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommentFormat {
    #[default]
    Plain,
    Markdown,
}

// Wire DTO decoded once per page; the author projection makes the comment variant larger,
// and boxing it would only add indirection at every match.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PublicRootView {
    Comment {
        comment: PublicComment,
    },
    Anchor {
        comment_id: String,
        created_at: String,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicComment {
    pub comment_id: String,
    pub author_display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<CommentAuthor>,
    #[serde(default)]
    pub body_format: CommentFormat,
    pub body: String,
    pub created_at: String,
    pub reply_to: Option<ReplyTo>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicReplyList {
    pub replies: Vec<PublicComment>,
    pub next_cursor: Option<String>,
}
impl From<PublicComment> for CommentDto {
    fn from(c: PublicComment) -> Self {
        Self {
            comment_id: c.comment_id,
            visibility: "public".into(),
            author_display_name: c.author_display_name,
            author: c.author,
            body_format: c.body_format,
            body: c.body,
            created_at: c.created_at,
            reply_to: c.reply_to,
            can_remove: false,
            rejection_reason: None,
        }
    }
}
impl From<PublicReplyList> for ReplyList {
    fn from(p: PublicReplyList) -> Self {
        Self {
            replies: p.replies.into_iter().map(Into::into).collect(),
            next_cursor: p.next_cursor,
        }
    }
}
impl From<PublicDiscussionPage> for DiscussionPage {
    fn from(p: PublicDiscussionPage) -> Self {
        Self {
            work_id: p.work_id,
            settings: p.settings,
            viewer_is_work_author: false,
            next_cursor: p.next_cursor,
            roots: p.roots.into_iter().map(RootThread::from).collect(),
        }
    }
}

impl From<PublicRootThread> for RootThread {
    fn from(r: PublicRootThread) -> Self {
        Self {
            root: match r.root {
                PublicRootView::Comment { comment } => RootView::Comment {
                    comment: comment.into(),
                },
                PublicRootView::Anchor {
                    comment_id,
                    created_at,
                } => RootView::Anchor {
                    comment_id,
                    created_at,
                },
            },
            public_replies: r.public_replies,
            preview: r.preview.into_iter().map(Into::into).collect(),
            preview_next_cursor: r.preview_next_cursor,
        }
    }
}

/// A bounded composed read reconciles this viewer's authority and current work settings.
/// Unknown fields (roots) are discarded; they never enter the public discussion projection.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DiscussionCapability {
    pub work_id: String,
    pub viewer_is_work_author: bool,
    pub settings: Option<CommentsSettings>,
}
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OwnCommentList {
    pub work_id: String,
    pub comments: Vec<OwnComment>,
    pub next_cursor: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OwnComment {
    pub comment_id: String,
    pub status: CommentStatus,
    #[serde(default)]
    pub body_format: CommentFormat,
    pub body: Option<String>,
    pub created_at: String,
    pub placement: OwnPlacement,
    pub rejection_reason: Option<String>,
    pub can_remove: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentStatus {
    Pending,
    Approved,
    Rejected,
    Removed,
}
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OwnPlacement {
    Root,
    Reply {
        root_id: String,
        root_listed: bool,
        reply_to: ReplyTo,
    },
}

/// Root page of a work's discussion (two tiers: roots + one flat reply list per root).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscussionPage {
    pub work_id: String,
    pub settings: CommentsSettings,
    pub viewer_is_work_author: bool,
    pub roots: Vec<RootThread>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentsSettings {
    pub comments_open: bool,
    pub generation: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootThread {
    pub root: RootView,
    pub public_replies: i64,
    pub preview: Vec<CommentDto>,
    pub preview_next_cursor: Option<String>,
}

// Wire DTO decoded once per page; the author projection makes the comment variant larger,
// and boxing it would only add indirection at every match.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RootView {
    Comment {
        comment: CommentDto,
    },
    /// Hidden root kept for its public replies: render a neutral placeholder, no author.
    Anchor {
        comment_id: String,
        created_at: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentDto {
    pub comment_id: String,
    /// `public`, `own_pending` or `own_rejected`; kept as text so a new value is not a crash.
    pub visibility: String,
    pub author_display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<CommentAuthor>,
    #[serde(default)]
    pub body_format: CommentFormat,
    pub body: String,
    pub created_at: String,
    pub reply_to: Option<ReplyTo>,
    pub can_remove: bool,
    /// Moderator's reason, only on the viewer's own rejected comment.
    pub rejection_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReplyTo {
    Root,
    Reply {
        comment_id: String,
        author_display_name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        author: Option<AuthorProjection>,
    },
    /// Shown as “a comment that is no longer visible”, never as deleted by its writer.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyList {
    pub replies: Vec<CommentDto>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmitCommentRequest {
    pub target_id: Option<String>,
    #[serde(default)]
    pub body_format: CommentFormat,
    pub body: String,
    /// Generated once per composed comment and reused on every retry of it.
    pub command_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmittedComment {
    pub comment_id: String,
    pub status: String,
    pub replayed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovedComment {
    pub comment_id: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentsSettingsRequest {
    pub expected_generation: i64,
    pub comments_open: bool,
}

/// Pending comments for a moderator, oldest first.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModerationQueue {
    pub pending_total: i64,
    pub items: Vec<QueueEntry>,
    pub next_cursor: Option<String>,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueEntry {
    pub comment_id: String,
    pub work_id: String,
    pub work_title: Option<String>,
    pub kind: String,
    pub author_display_name: String,
    #[serde(default)]
    pub body_format: CommentFormat,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<profile::AvatarRef>,
    pub created_at: String,
    pub version: i64,
    pub can_decide: bool,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModerationDecisionRequest {
    pub expected_version: i64,
    /// `approve`, `reject` or `remove`.
    pub action: String,
    /// Required for `reject` and `remove`; shown to the comment's writer.
    pub reason: Option<String>,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModerationDecision {
    pub comment_id: String,
    pub review: String,
    pub removed: bool,
    pub version: i64,
}

/// One endorsement state of the actor (LVE #73): `order` advances on every accepted command and
/// is what a client sends back as `expected_order`; `version` only when `selected` changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndorsementToken {
    pub selected: bool,
    pub version: i64,
    pub order: i64,
}

/// A public aggregate: `unavailable` carries `count: null` and is never shown as zero.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndorsementSummary {
    /// `available` or `unavailable`; kept as text so a new value is not a crash.
    pub status: String,
    pub count: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkEndorsementSummary {
    pub status: String,
    pub count: Option<i64>,
    /// The current publication's revision: the one `count` is about.
    pub revision_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentEndorsementSummary {
    pub comment_id: String,
    pub status: String,
    pub count: Option<i64>,
}

/// `GET /works/{id}/endorsements`: public summaries, one snapshot, no viewer state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndorsementSummaries {
    pub work_id: String,
    pub work: WorkEndorsementSummary,
    pub comments: Vec<CommentEndorsementSummary>,
}

/// The actor's own state of one target as read back; `version`/`order` are `null` when the
/// target is unavailable. `can_endorse`/`blocked_reason` are advisory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnEndorsement {
    /// `unavailable`, `not_selected` or `selected`.
    pub state: String,
    pub version: Option<i64>,
    pub order: Option<i64>,
    pub can_endorse: bool,
    /// `own_content`, `not_permitted` or `null`.
    pub blocked_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentOwnEndorsement {
    pub comment_id: String,
    #[serde(flatten)]
    pub own: OwnEndorsement,
}

/// `GET /works/{id}/endorsements/me`: the actor's own states, one snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnEndorsements {
    pub work_id: String,
    /// The current publication's revision: the work target `work` describes.
    pub revision_id: String,
    pub work: OwnEndorsement,
    pub comments: Vec<CommentOwnEndorsement>,
}

/// `PUT /works/{id}/endorsement/me`. Resend the same key and body to reconcile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkEndorsementRequest {
    pub command_key: String,
    pub expected_order: i64,
    pub endorsed: bool,
    /// The revision the page rendered; part of the target.
    pub revision_id: String,
}

/// `PUT /works/{id}/discussion/comments/{comment_id}/endorsement/me`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentEndorsementRequest {
    pub command_key: String,
    pub expected_order: i64,
    pub endorsed: bool,
}

/// Result of an endorsement write, sent only after the commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndorsementWrite {
    pub work_id: String,
    pub revision_id: Option<String>,
    pub comment_id: Option<String>,
    /// `accepted` or `replayed`.
    pub outcome: String,
    /// The current state: the one to show.
    pub endorsement: EndorsementToken,
    /// `replayed` only: what the earlier command committed (history, never shown as current).
    pub committed: Option<EndorsementToken>,
    pub summary: EndorsementSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorEnvelope {
    pub error: ErrorBody,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmissionIssueDto {
    pub field: String,
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<SubmissionIssueDto>,
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_version: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// `revision_changed` only: the revision now published.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_revision_id: Option<String>,
    /// Endorsement `version_conflict` only: the actor's current state, to reconcile from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endorsement: Option<EndorsementToken>,
    /// Draft-tag `version_conflict` only: the stored tags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<StoredTags>,
    /// Draft-tag refusals: the refused tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_id: Option<String>,
    /// `tag_retired` only, when the curator named a successor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub successor_id: Option<String>,
    /// Follow `version_conflict` only: the actor's observed state, to reconcile from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow: Option<follow::FollowObserved>,
    /// `image_reference_unusable` only: the refused images among those the request named.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asset_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeratorCapabilities {
    pub works: bool,
    pub comments: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentAccount {
    /// Older providers omit the kind. This projection never determines authority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moderation: Option<ModeratorCapabilities>,
    pub principal_id: String,
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<profile::AvatarRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notification_scope: Option<String>,
    /// The App admits this member to Web Push here. Absent reads as `false`: Cài đặt hides
    /// the device switch rather than offering a registration the App will refuse.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub web_push_available: bool,
}

/// The server's decision about a presented or newly issued session, decoded by the auth
/// package with Product's [`CurrentAccount`] as the projection from the same answer (#733).
pub type SessionState = vink_web_auth::SessionAnswer<CurrentAccount>;
pub use vink_web_auth::{RegistrationRequired, SessionStateKind};

#[derive(Serialize)]
#[cfg_attr(test, derive(Deserialize))]
pub struct StartSignInRequest {
    pub email: String,
}

/// `202` of either code request. The challenge handle stays in an HttpOnly cookie.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChallengeSent {
    /// RFC 3339.
    pub expires_at: String,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(Deserialize))]
pub struct VerifyRegistrationCodeRequest {
    pub code: String,
}

/// `200` of Stage 2 email verification. The 30-minute registration token stays in an HttpOnly cookie.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistrationVerified {
    /// RFC 3339.
    pub expires_at: String,
    pub masked_email: String,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(Deserialize))]
pub struct CompleteSignInRequest {
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoogleSignInStartRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoogleSignInStarted {
    pub authorize_url: String,
}

// Request DTOs deliberately have no Debug representation or browser storage consumer.
// Login input is owned by the auth package.
pub use vink_web_auth::PasswordCredentials;

#[derive(Serialize)]
#[cfg_attr(test, derive(Deserialize))]
pub struct Registration {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub password: String,
}

#[derive(Deserialize)]
pub struct VerifiedEmail {
    pub principal_id: String,
    pub verified_email: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvisionPrincipalRequest {
    pub pen_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvisionedPrincipal {
    pub principal_id: String,
    pub created: bool,
}

#[derive(Serialize)]
#[cfg(feature = "browser")]
pub(crate) struct RecoveryStart {
    pub email: String,
    pub previous_request_id: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct RecoveryProof {
    pub request_id: String,
    pub operation_id: String,
    pub code: String,
    pub password: String,
}

#[derive(Serialize)]
pub(crate) struct DeletionProof {
    pub operation_id: String,
    #[serde(flatten)]
    pub method: DeletionMethod,
}

#[derive(Serialize)]
#[serde(tag = "method", rename_all = "snake_case")]
pub(crate) enum DeletionMethod {
    Password {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        email: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        username: Option<String>,
        password: String,
    },
    EmailCode {
        challenge_id: String,
        code: String,
    },
}

#[cfg(feature = "browser")]
#[derive(Serialize)]
pub(crate) struct DeletionStatus {
    pub operation_id: String,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
pub(crate) struct RecoveryChallenge {
    pub request_id: String,
    pub expires_at: String,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
pub(crate) struct RecoveryReceipt {
    pub completed: bool,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
pub(crate) struct DeletionChallenge {
    pub challenge_id: String,
}

/// Server-confirmed stage of an account deletion receipt (`202 accepted` vs `200 deleted`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DeletionStage {
    Accepted,
    Deleted,
}

#[cfg(any(test, feature = "browser"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) struct DeletionReceipt {
    pub state: DeletionStage,
}

/// A success body. `204 No Content` (and any empty body) decodes as JSON `null`, so `()` is a
/// lawful answer and a type that needs fields is still refused.
pub fn decode_success<T: serde::de::DeserializeOwned>(text: &str) -> Option<T> {
    let text = if text.trim().is_empty() { "null" } else { text };
    serde_json::from_str(text).ok()
}

/// `GET|PUT|DELETE /api/v1/me/saved-works/{work_id}` (#387): the viewer's own membership for
/// one work and its server-issued generation. Private (`no-store`); never part of a public read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWorkState {
    pub saved: bool,
    pub generation: i64,
}

/// The authenticated owner's current projection. Only readable rows carry the text of the work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWorksPage {
    pub items: Vec<SavedWorkRow>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SavedWorkRow {
    Readable {
        work_id: String,
        generation: i64,
        saved_at: String,
        title: String,
        form: Option<String>,
        /// The served publication's time; absent from an App older than this field.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        published_at: Option<String>,
        /// The served publication's public excerpt; absent = no visible text or an older App.
        #[serde(default)]
        excerpt: Option<String>,
        author: AuthorProjection,
    },
    Hidden(UnreadableSavedWork),
    AuthorDeleted(UnreadableSavedWork),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnreadableSavedWork {
    pub work_id: String,
    pub generation: i64,
    /// Absent from older servers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<AuthorProjection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_published_at: Option<String>,
}

impl SavedWorkRow {
    pub fn work_id(&self) -> &str {
        match self {
            Self::Readable { work_id, .. } => work_id,
            Self::Hidden(work) | Self::AuthorDeleted(work) => &work.work_id,
        }
    }

    pub fn generation(&self) -> i64 {
        match self {
            Self::Readable { generation, .. } => *generation,
            Self::Hidden(work) | Self::AuthorDeleted(work) => work.generation,
        }
    }
}

/// Outcome classes of the API, as this client needs to distinguish them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApiError {
    Unauthenticated,
    Forbidden,
    NotFound,
    VersionConflict {
        current_version: i64,
    },
    /// The work's author closed comments.
    CommentsClosed,
    /// The reply target is missing or no longer public.
    TargetUnavailable,
    /// The same command key was sent with another payload: a client defect, not user input.
    KeyReused,
    InvalidSubmission {
        title_missing: bool,
        body_missing: bool,
    },
    /// MOD-17: the bot author cannot have a work approved while suspended.
    AuthorSuspended,
    /// A moderation decision on a removed comment.
    CommentRemoved,
    /// `403 self_endorsement`: the work's author or the comment's writer.
    SelfEndorsement,
    /// `403 endorsement_not_permitted`: no current endorsement capability.
    EndorsementNotPermitted,
    /// `409 version_conflict` of an endorsement: another accepted command moved the order;
    /// `observed` is the actor's current state. Nothing was written.
    EndorsementConflict {
        observed: EndorsementToken,
    },
    /// `409 revision_changed`: the page's revision is no longer the public one.
    RevisionChanged {
        current_revision_id: String,
    },
    /// `409 version_conflict` of `POST …/snapshots`: `field` names the version that moved. Nothing
    /// was written; the author's text stays and the next save decides.
    SnapshotConflict {
        field: SnapshotField,
        current_version: i64,
    },
    /// `409 version_conflict` of `request-public`/`set-private` (`expected_generation`): the
    /// work's audience intent moved elsewhere. Nothing was written.
    GenerationConflict {
        current_generation: i64,
    },
    /// `409 revision_rejected`: that revision was already rejected; only a new one can be sent.
    RevisionRejected,
    /// `404 unknown_revision`: the revision is not one of this work's.
    UnknownRevision,
    /// `409 work_unavailable`: the work is no longer active.
    WorkUnavailable,
    /// `409 version_conflict` of draft tags: `stored` is what the server holds. If it equals the
    /// desired state, that state holds (a lost acknowledgement); otherwise show it, never resend.
    TagConflict {
        current_version: i64,
        stored: StoredTags,
    },
    /// A draft-tag refusal (`unknown_tag`, `tag_retired`, `wrong_facet`, `too_many_themes`).
    /// Nothing was written.
    TagRefused(TagRefusal),
    /// Follow requests (#294).
    SelfFollow,
    RelationshipListPrivate,
    ProfileGone,
    FollowActorUnavailable,
    FollowConflict {
        observed: follow::FollowObserved,
    },
    FollowKeyReused,
    HandleRefused(profile::HandleRefusal),
    /// `409 saved_works_limit_reached`: the Đã lưu list is full (D6). Nothing was written.
    SavedWorksLimit,
    CollectionLimit,
    Invalid {
        field: Option<String>,
    },
    /// `422 image_reference_unusable`: the draft names a picture it cannot hold. Nothing was
    /// written; `asset_ids` is empty when only the spelling is wrong.
    ImagesUnusable {
        asset_ids: Vec<String>,
    },
    Unavailable,
    /// The request may or may not have reached the server.
    Network,
    Unexpected {
        status: u16,
    },
}

/// Which version a refused snapshot found moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SnapshotField {
    /// `expected_draft_version`: the text changed (another tab saved).
    Draft,
    /// `expected_metadata_version`: the tags changed.
    Metadata,
}

/// Why the server refused a draft-tag save; `field` is `form` or `themes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagRefusal {
    pub code: TagRefusalCode,
    pub field: Option<String>,
    pub tag_id: Option<String>,
    pub successor_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TagRefusalCode {
    /// `422 unknown_tag`: not in the curated catalog (no proposal route exists).
    UnknownTag,
    /// `409 tag_retired`: retired after it was chosen and not already on the draft.
    Retired,
    /// `422 wrong_facet`: a theme as `form` or a form among `themes`.
    WrongFacet,
    /// `422 too_many_themes`: more than three distinct themes.
    TooManyThemes,
}

impl TagRefusal {
    fn from_body(code: TagRefusalCode, body: Option<ErrorBody>) -> Self {
        let (field, tag_id, successor_id) =
            body.map_or((None, None, None), |b| (b.field, b.tag_id, b.successor_id));
        Self {
            code,
            field,
            tag_id,
            successor_id,
        }
    }
}

impl ApiError {
    /// Classifies a non-success response from its status and optional error envelope.
    pub fn from_response(status: u16, envelope: Option<ErrorEnvelope>) -> Self {
        let body = envelope.map(|e| e.error);
        match (status, body.as_ref().map(|b| b.code.as_str())) {
            (401, _) => Self::Unauthenticated,
            (403, Some("self_endorsement")) => Self::SelfEndorsement,
            (403, Some("endorsement_not_permitted")) => Self::EndorsementNotPermitted,
            (403, Some("self_follow")) => Self::SelfFollow,
            (403, Some("relationship_list_private")) => Self::RelationshipListPrivate,
            (403, Some("actor_unavailable")) => Self::FollowActorUnavailable,
            (403, _) => Self::Forbidden,
            (404, Some("unknown_revision")) => Self::UnknownRevision,
            (404, _) => Self::NotFound,
            // A publication command names the moved version; the draft and tag saves do not.
            (409, Some("version_conflict"))
                if body.as_ref().is_some_and(|b| {
                    b.current_version.is_some()
                        && matches!(
                            b.field.as_deref(),
                            Some(
                                "expected_generation"
                                    | "expected_draft_version"
                                    | "expected_metadata_version"
                            )
                        )
                }) =>
            {
                let body = body.expect("guarded above");
                let current = body.current_version.unwrap_or_default();
                match body.field.as_deref() {
                    Some("expected_draft_version") => Self::SnapshotConflict {
                        field: SnapshotField::Draft,
                        current_version: current,
                    },
                    Some("expected_metadata_version") => Self::SnapshotConflict {
                        field: SnapshotField::Metadata,
                        current_version: current,
                    },
                    _ => Self::GenerationConflict {
                        current_generation: current,
                    },
                }
            }
            (409, Some("revision_rejected")) => Self::RevisionRejected,
            (409, Some("work_unavailable")) => Self::WorkUnavailable,
            (409, Some("version_conflict")) => match body {
                Some(ErrorBody {
                    endorsement: Some(observed),
                    ..
                }) => Self::EndorsementConflict { observed },
                Some(ErrorBody {
                    follow: Some(observed),
                    ..
                }) => Self::FollowConflict { observed },
                Some(ErrorBody {
                    current_version: Some(current_version),
                    tags: Some(stored),
                    ..
                }) => Self::TagConflict {
                    current_version,
                    stored,
                },
                Some(ErrorBody {
                    current_version: Some(current_version),
                    ..
                }) => Self::VersionConflict { current_version },
                _ => Self::Unexpected { status },
            },
            (409, Some("handle_taken")) => Self::HandleRefused(profile::HandleRefusal::Taken),
            (409, Some("handle_alias_reserved")) => {
                Self::HandleRefused(profile::HandleRefusal::OwnAlias)
            }
            (409, Some("handle_quota_exhausted")) => {
                Self::HandleRefused(profile::HandleRefusal::Exhausted)
            }
            (409, Some("handle_command_reused")) => {
                Self::HandleRefused(profile::HandleRefusal::KeyReused)
            }
            (409, Some("tag_retired")) => {
                Self::TagRefused(TagRefusal::from_body(TagRefusalCode::Retired, body))
            }
            (409, Some("revision_changed")) => match body.and_then(|b| b.current_revision_id) {
                Some(current_revision_id) => Self::RevisionChanged {
                    current_revision_id,
                },
                None => Self::Unexpected { status },
            },
            (409, Some("saved_works_limit_reached")) => Self::SavedWorksLimit,
            (409, Some("collection_limit_reached")) => Self::CollectionLimit,
            (409, Some("comments_closed")) => Self::CommentsClosed,
            (409, Some("target_unavailable")) => Self::TargetUnavailable,
            (409, Some("author_suspended")) => Self::AuthorSuspended,
            (409, Some("comment_removed")) => Self::CommentRemoved,
            (410, Some("profile_gone")) => Self::ProfileGone,
            (422, Some("idempotency_key_reused")) => Self::KeyReused,
            (422, Some("submission_validation_failed")) => {
                let mut issues = vink_markdown_text::submission::SubmissionIssues::default();
                for item in body.into_iter().flat_map(|b| b.issues) {
                    match (item.field.as_str(), item.code.as_str()) {
                        ("title", "missing_title") => issues.title_missing = true,
                        ("body", "missing_body_text") => issues.body_missing = true,
                        _ => return Self::Invalid { field: None },
                    }
                }
                if issues.is_empty() {
                    Self::Invalid { field: None }
                } else {
                    Self::InvalidSubmission {
                        title_missing: issues.title_missing,
                        body_missing: issues.body_missing,
                    }
                }
            }
            (422, Some("follow_key_reused")) => Self::FollowKeyReused,
            (422, Some("unknown_tag")) => {
                Self::TagRefused(TagRefusal::from_body(TagRefusalCode::UnknownTag, body))
            }
            (422, Some("wrong_facet")) => {
                Self::TagRefused(TagRefusal::from_body(TagRefusalCode::WrongFacet, body))
            }
            (422, Some("too_many_themes")) => {
                Self::TagRefused(TagRefusal::from_body(TagRefusalCode::TooManyThemes, body))
            }
            (422, Some("image_reference_unusable")) => Self::ImagesUnusable {
                asset_ids: body.map(|b| b.asset_ids).unwrap_or_default(),
            },
            (422, _) => Self::Invalid {
                field: body.and_then(|b| b.field),
            },
            (503, _) => Self::Unavailable,
            _ => Self::Unexpected { status },
        }
    }
}

/// Maps an optional HTTP error envelope cleanly to a semantic public-read rejection using only
/// `status + error.code + error.field` (never `error.message`).
pub fn classify_public_read_envelope(
    status: u16,
    envelope: Option<&ErrorEnvelope>,
) -> crate::freshness::Rejection {
    let body = envelope.map(|e| &e.error);
    crate::freshness::classify_rejection(
        status,
        body.map(|b| b.code.as_str()),
        body.and_then(|b| b.field.as_deref()),
    )
}

/// Decodes bounded error response bytes cleanly as [`ErrorEnvelope`] (falling back to `None`
/// on malformed, non-JSON, empty, or oversized bodies) and classifies the public-read rejection.
/// [`classify_public_read_bytes`] for a negotiated read: the refusal decodes by its actual
/// `Content-Type` (Protobuf `ErrorEnvelope` or JSON), with the same size bound.
#[cfg_attr(not(any(test, feature = "browser")), allow(dead_code))]
pub fn classify_public_read_wire(
    status: u16,
    content_type: Option<&str>,
    body: Option<&[u8]>,
) -> crate::freshness::Rejection {
    use prost::Message;
    const MAX_ERROR_BYTES: usize = 64 * 1024;
    let protobuf = content_type
        .and_then(crate::api::wire::WireCodec::from_content_type)
        .is_some_and(|codec| codec == crate::api::wire::WireCodec::Protobuf);
    if !protobuf {
        return classify_public_read_bytes(status, body);
    }
    let envelope = body
        .filter(|bytes| bytes.len() <= MAX_ERROR_BYTES)
        .and_then(|bytes| proto::common_pb::ErrorEnvelope::decode(bytes).ok())
        .and_then(|pb| ErrorEnvelope::try_from(pb).ok());
    classify_public_read_envelope(status, envelope.as_ref())
}

pub fn classify_public_read_bytes(status: u16, body: Option<&[u8]>) -> crate::freshness::Rejection {
    const MAX_ERROR_BYTES: usize = 64 * 1024;
    let envelope = body
        .filter(|bytes| bytes.len() <= MAX_ERROR_BYTES)
        .and_then(|bytes| serde_json::from_slice::<ErrorEnvelope>(bytes).ok());
    classify_public_read_envelope(status, envelope.as_ref())
}

/// Declared account kind (`principals.kind`). `None` means absent/undeclared; unknown strings
/// decode as [`Self::Unknown`] and are never treated as a confirmed member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    Member,
    Bot,
    #[serde(other)]
    Unknown,
}

impl AccountKind {
    pub fn from_wire(raw: Option<&str>) -> Option<Self> {
        raw.map(|value| match value {
            "member" => Self::Member,
            "bot" => Self::Bot,
            _ => Self::Unknown,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AuthorProjection {
    Linked(Box<PublicAuthorRef>),
    Deleted {
        label: String,
    },
    Unavailable {
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account_kind: Option<AccountKind>,
    },
    #[serde(other)]
    Unsupported,
}

#[cfg(any(feature = "browser", test))]
impl AuthorProjection {
    pub(crate) fn is_linked(&self) -> bool {
        matches!(self, Self::Linked(_))
    }
}

impl PublicAuthorRef {
    pub(crate) fn avatar_image(&self, large: bool) -> vink_ui::ImageState {
        self.valid_href()
            .and(self.avatar.as_ref())
            .map_or_else(Default::default, |avatar| avatar.image(large))
    }

    /// Only a kind the server confirmed, and only beside a name that is shown.
    pub fn is_bot(&self) -> bool {
        self.account_kind == Some(AccountKind::Bot) && !self.pen_name.trim().is_empty()
    }

    pub fn valid_href(&self) -> Option<&str> {
        let path = self.href.strip_prefix("/@")?;
        (path == self.handle
            && path.len() <= 40
            && path.split('-').all(|group| {
                !group.is_empty()
                    && group
                        .bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            }))
        .then_some(&self.href)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicAuthorRef {
    pub pen_name: String,
    pub handle: String,
    pub href: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<profile::AvatarRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_moderator: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_kind: Option<AccountKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicAuthorPage {
    pub authors: Vec<PublicAuthorRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AuthorResolution {
    Current {
        #[serde(default)]
        is_moderator: bool,
        author: Box<PublicAuthorRef>,
        has_public_works: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bio: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        publications: Option<ProfileWorks>,
        #[serde(default, skip_serializing_if = "follow::PublicRelationships::is_empty")]
        relationships: Box<follow::PublicRelationships>,
    },
    Alias {
        href: String,
    },
    Gone,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ProfileWorks {
    Page {
        works: Vec<ProfileWork>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next_cursor: Option<String>,
    },
    Restart,
}

/// One public work on an author profile (#587). Every field after the title is optional public
/// metadata: a title-only answer from an older App still decodes, absent facts stay absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileWork {
    pub work_id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    /// Exact first-publication instant (RFC 3339); never a legacy pointer time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_published_at: Option<String>,
    /// Form first, then themes, as on a discovery card.
    #[serde(default)]
    pub tags: Vec<PublicTagDto>,
    /// The same public numbers as a discovery card (DISC-CARD-01).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<PublicWorkStatsDto>,
}

pub mod follow;
pub mod profile;
pub(crate) mod reputation;

#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorkPostReview {
    pub expected_revision_id: String,
    pub expected_decision_version: i64,
}

#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CommentPostReview {
    pub expected_version: i64,
}

/// Result of withdrawing the exact public revision at the observed decision version.
#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UnpublishedWork {
    pub work_id: String,
    pub revision_id: String,
    pub decision_version: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;

    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../services/vink-app/contracts/http/v1/fixtures"
    );

    fn fixture(name: &str) -> serde_json::Value {
        let path = format!("{FIXTURES}/{name}");
        let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        serde_json::from_str(&raw).unwrap()
    }

    /// Decodes a provider fixture and checks that this representation keeps every field.
    fn round_trip<T: DeserializeOwned + Serialize>(name: &str) -> T {
        let json = fixture(name);
        let value: T = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(serde_json::to_value(&value).unwrap(), json, "{name}");
        value
    }

    #[test]
    fn saved_work_contract_round_trips_the_state_and_classifies_its_refusals() {
        let state: SavedWorkState = round_trip("saved-work.state.json");
        assert_eq!(
            state,
            SavedWorkState {
                saved: true,
                generation: 2
            }
        );
        let error = |name: &str| {
            let raw = std::fs::read_to_string(format!("{FIXTURES}/{name}")).unwrap();
            ApiError::from_response(409, serde_json::from_str(&raw).ok())
        };
        assert_eq!(
            error("error.saved-work-conflict.json"),
            ApiError::GenerationConflict {
                current_generation: 3
            }
        );
        assert_eq!(
            error("error.saved-works-limit.json"),
            ApiError::SavedWorksLimit
        );
    }

    #[test]
    fn bot_badge_depends_only_on_a_live_attribution_and_confirmed_kind() {
        use crate::ui::adapters::work_bot;
        let mut list: WorkList = round_trip("works.search.json");
        let card = &mut list.works[0];
        for kind in [
            None,
            Some(AccountKind::Member),
            Some(AccountKind::Unknown),
            Some(AccountKind::Bot),
        ] {
            let Some(AuthorProjection::Linked(author)) = &mut card.author else {
                panic!()
            };
            author.account_kind = kind;
            author.pen_name = "Robot văn chương".into();
            assert_eq!(
                work_bot(card.author.as_ref(), false),
                kind == Some(AccountKind::Bot)
            );
            assert!(!work_bot(card.author.as_ref(), true));
        }
        let without_handle = AuthorProjection::Unavailable {
            label: "Gợi Chuyện".into(),
            account_kind: Some(AccountKind::Bot),
        };
        assert!(work_bot(Some(&without_handle), false));
        assert!(!work_bot(Some(&without_handle), true));
        crate::public_reads::clear_card_attribution(card);
        assert!(!work_bot(card.author.as_ref(), false));
        assert!(!work_bot(
            Some(&AuthorProjection::Deleted {
                label: "Bot".into()
            }),
            false
        ));
        assert!(!work_bot(None, false));
    }

    #[test]
    fn moderator_badge_requires_a_live_linked_work_author() {
        use crate::ui::adapters::{card_author, publication_author};
        let list: WorkList = round_trip("works.search.json");
        assert!(card_author(&list.works[0], false).is_moderator);
        assert!(!card_author(&list.works[0], true).is_moderator);
        assert!(!card_author(&list.works[1], false).is_moderator);

        let publication: Publication = round_trip("publication.children.json");
        let mut card = list.works[0].clone();
        let Some(AuthorProjection::Linked(author)) = &mut card.author else {
            panic!("linked fixture expected")
        };
        author.is_moderator = Some(false);
        assert!(!card_author(&card, false).is_moderator);
        let Some(AuthorProjection::Linked(author)) = &mut card.author else {
            panic!("linked fixture expected")
        };
        author.is_moderator = Some(true);
        author.href = "/@someone-else".into();
        assert!(!card_author(&card, false).is_moderator);
        assert!(publication_author(&publication, false).is_moderator);
        assert!(!publication_author(&publication, true).is_moderator);

        let checked: FeedResponse = round_trip("following-feed.checked.json");
        let FeedResponse::Checked { retained, .. } = checked else {
            panic!("retained cards expected")
        };
        assert!(card_author(&retained[0], false).is_moderator);
    }

    #[test]
    fn author_contract_keeps_current_href_distinct_from_deleted_and_legacy() {
        let projections: Vec<AuthorProjection> = round_trip("author.attribution.json");
        let (name, link) = crate::ui::adapters::author_name("legacy", Some(&projections[0]));
        assert_eq!(name, "Nhật Ánh");
        assert_eq!(link.unwrap().href, "/@ngay-nang");
        assert_eq!(
            crate::ui::adapters::author_name("old private name", Some(&projections[1])),
            ("Tài khoản đã xóa".into(), None)
        );
        assert_eq!(
            crate::ui::adapters::author_name("legacy", Some(&projections[2])),
            ("Tên tác giả cũ".into(), None)
        );
        assert_eq!(
            crate::ui::adapters::author_name("legacy", None),
            ("legacy".into(), None)
        );
        let mut card = round_trip::<WorkList>("works.list.json").works.remove(0);
        // An unverified cached link is withheld (label and href) until the re-read.
        card.author = Some(projections[0].clone());
        let cached = crate::ui::adapters::card_author(&card, true);
        assert_eq!(cached.name, "Chưa xác nhận được tác giả");
        assert!(cached.profile.is_none());
        assert!(
            cached.neutral,
            "a placeholder label gets the neutral mark (#352)"
        );
        assert!(!crate::ui::adapters::card_author(&card, false).neutral);
        // Unlinked labels are always-public text and never gain a link.
        for (author, label) in [
            (None, card.author_display_name.clone()),
            (Some(projections[2].clone()), "Tên tác giả cũ".to_string()),
        ] {
            card.author = author;
            let cached = crate::ui::adapters::card_author(&card, true);
            assert_eq!(cached.name, label);
            assert!(cached.profile.is_none());
            assert!(!cached.neutral, "a shown name keeps its initials");
        }
        card.author = Some(projections[1].clone());
        let cached = crate::ui::adapters::card_author(&card, true);
        assert_eq!(cached.name, "Tài khoản đã xóa");
        assert!(cached.profile.is_none());
        assert!(cached.neutral, "a deleted label never rebuilds initials");
        let forged = AuthorProjection::Linked(Box::new(PublicAuthorRef {
            is_moderator: None,
            account_kind: None,
            avatar: None,
            pen_name: name,
            handle: "ngay-nang".into(),
            href: "/@ngay-nang?private=true".into(),
        }));
        assert!(
            crate::ui::adapters::author_name("", Some(&forged))
                .1
                .is_none()
        );
        let own: profile::OwnProfile = round_trip("author.profile.own.json");
        assert_eq!(own.bio.as_deref(), Some("Một dòng riêng"));
        assert_eq!(own.policies.bio, profile::Visibility::Owner);
    }

    #[test]
    fn feed_and_saved_page_decode_provider_fixtures() {
        let page: SavedWorksPage = round_trip("saved-works.page.json");
        assert_eq!(page.items.len(), 3);
        assert!(matches!(&page.items[1], SavedWorkRow::Hidden(work)
            if work.author.is_some() && work.first_published_at.as_deref() == Some("2026-01-02T08:00:00Z")));
        for kind in ["hidden", "author_deleted"] {
            let old = serde_json::json!({"kind":kind, "work_id":"older", "generation":2});
            let row: SavedWorkRow = serde_json::from_value(old.clone()).unwrap();
            assert_eq!(serde_json::to_value(row).unwrap(), old);
        }
        assert!(matches!(&page.items[0],
            SavedWorkRow::Readable { published_at: Some(at), .. } if at == "2026-11-20T07:30:00Z"));
        assert!(matches!(&page.items[0],
            SavedWorkRow::Readable { excerpt: Some(text), .. } if text == "Mưa rơi nhẹ qua phố cũ."));
        let feed: FeedResponse = round_trip("following-feed.page.json");
        assert!(matches!(
            feed,
            FeedResponse::Page {
                has_following: true,
                ..
            }
        ));
        assert!(matches!(
            round_trip::<FeedResponse>("following-feed.checked.json"),
            FeedResponse::Checked { .. }
        ));
        assert!(matches!(
            round_trip::<FeedResponse>("following-feed.restart.json"),
            FeedResponse::Restart
        ));
    }

    #[test]
    fn profile_and_avatar_use_the_provider_fixtures() {
        let own: profile::OwnProfile = round_trip("author.profile.own.json");
        let save = profile::SaveProfile {
            principal_id: own.principal_id.clone(),
            expected_version: 2,
            pen_name: own.pen_name,
            bio: own.bio,
            following_visibility: None,
            confirmed_public_field: None,
            policies: own.policies,
        };
        assert_eq!(
            serde_json::to_value(save).unwrap(),
            fixture("profile.save.request.json")
        );
        let choices: Vec<profile::AvatarChoice> = round_trip("profile.avatar.catalogue.json");
        let sent = profile::SaveAvatar {
            principal_id: own.principal_id,
            expected_version: own.profile_version,
            command_id: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".into(),
            avatar_id: Some(choices[0].image.id.clone()),
        };
        assert_eq!(
            serde_json::to_value(&sent).unwrap(),
            fixture("profile.avatar.request.json")
        );
        let receipt: profile::AvatarReceipt = round_trip("profile.avatar.receipt.json");
        assert!(receipt.confirms(&sent));
        assert_eq!(
            receipt.profile.avatar_picker.unwrap().current.as_ref(),
            choices.first()
        );
    }

    #[test]
    fn author_search_uses_the_public_reference_contract() {
        let page: PublicAuthorPage = round_trip("authors.search.json");
        assert_eq!(page.authors[0].valid_href(), Some("/@ngay-nang"));
    }

    #[test]
    fn handle_resolver_preserves_the_public_projection() {
        assert!(matches!(
            round_trip::<AuthorResolution>("author.profile.current.json"),
            AuthorResolution::Current {
                has_public_works: false,
                ..
            }
        ));
        let AuthorResolution::Current {
            has_public_works: true,
            publications:
                Some(ProfileWorks::Page {
                    works,
                    next_cursor: None,
                }),
            ..
        } = round_trip::<AuthorResolution>("author.profile.works.json")
        else {
            panic!("populated profile fixture");
        };
        let [rich, legacy] = works.as_slice() else {
            panic!("two profile works");
        };
        assert_eq!(
            rich.excerpt.as_deref(),
            Some("Trời ngả chiều qua mái ngói cũ.\nGió về chậm qua hiên.")
        );
        assert_eq!(
            rich.first_published_at.as_deref(),
            Some("2026-10-29T08:00:00Z")
        );
        assert_eq!(
            rich.tags
                .iter()
                .map(|t| t.facet.as_str())
                .collect::<Vec<_>>(),
            ["form", "theme"]
        );
        assert_eq!(
            (
                &legacy.excerpt,
                &legacy.first_published_at,
                legacy.tags.len()
            ),
            (&None, &None, 0)
        );
        // A title-only item from an App before #587 still decodes with every fact absent.
        let old: ProfileWork = serde_json::from_value(serde_json::json!({
            "work_id": "33333333-3333-4333-8333-000000000002",
            "title": "Những lá thư không gửi"
        }))
        .unwrap();
        assert_eq!(old, legacy.clone());
    }

    #[test]
    fn decodes_hidden_reader_and_appeal_without_staff_fields() {
        assert!(matches!(
            round_trip::<ReaderResponse>("reader.hidden.json"),
            ReaderResponse::Hidden { .. }
        ));
        let appeal: moderation::Appeal = round_trip("appeal.open.json");
        assert_eq!(appeal.notice, "not_sent");
    }

    #[test]
    fn decodes_the_current_account_without_credentials() {
        let account: CurrentAccount = round_trip("auth.session.account.json");
        assert_eq!(account.account_kind.as_deref(), Some("member"));
        let mut legacy = fixture("auth.session.account.json");
        legacy.as_object_mut().unwrap().remove("account_kind");
        let legacy: CurrentAccount = serde_json::from_value(legacy).unwrap();
        assert_eq!(legacy.account_kind, None);
        assert_eq!(account.display_name, "An Nhiên");
    }

    #[test]
    fn decodes_auth_fixtures_and_an_empty_success_body() {
        let needs: SessionState = round_trip("auth.session.needs_principal.json");
        assert_eq!(needs.state, SessionStateKind::NeedsPrincipal);
        assert!(needs.principal_id.is_none());
        let active: SessionState = round_trip("auth.session.active.json");
        assert_eq!(active.state, SessionStateKind::Active);
        assert!(active.principal_id.is_some() && active.account.is_none());
        let with_account: SessionState = round_trip("auth.session.active_account.json");
        assert_eq!(
            with_account.account.map(|account| account.principal_id),
            with_account.principal_id
        );
        // The package envelope and Product's projection decode the same service-owned answer;
        // the projection's notification scope is the opaque same-principal fence (#733).
        let scoped: SessionState = round_trip("auth.session.active_account_notifications.json");
        let account = scoped.account.as_ref().unwrap();
        assert_eq!(Some(&account.principal_id), scoped.principal_id.as_ref());
        assert_eq!(
            account.moderation,
            Some(ModeratorCapabilities {
                works: true,
                comments: true
            })
        );
        assert!(account.notification_scope.is_some());
        assert_eq!(
            vink_web_auth::Projection::private_fence(account),
            account.notification_scope.as_deref()
        );
        assert!(matches!(
            vink_web_auth::SessionRead::from_answer(scoped),
            vink_web_auth::SessionRead::Settled(vink_web_auth::Observation::Active(_))
        ));
        let _: StartSignInRequest = round_trip("auth.challenge.request.json");
        let sent: ChallengeSent = round_trip("auth.challenge.response.json");
        assert_eq!(sent.expires_at, "2026-11-07T10:10:00Z");
        let _: CompleteSignInRequest = round_trip("auth.complete.request.json");
        let registration: Registration = round_trip("auth.register.request.password_only.json");
        assert!(
            serde_json::to_value(&registration)
                .unwrap()
                .get("username")
                .is_none()
        );
        let _: PasswordCredentials = round_trip("auth.login.request.email.json");
        let _: PasswordCredentials = round_trip("auth.login.request.json");
        let session_delete = serde_json::to_value(&DeletionProof {
            operation_id: "018f3c2e-0000-7000-8000-00000000d001".into(),
            method: DeletionMethod::Password {
                email: None,
                username: None,
                password: "correct-horse-battery-staple".into(),
            },
        })
        .unwrap();
        assert!(session_delete.get("email").is_none());
        assert!(session_delete.get("username").is_none());
        let _: ProvisionPrincipalRequest = round_trip("auth.principal.request.json");
        let created: ProvisionedPrincipal = round_trip("auth.principal.response.json");
        assert!(created.created);
        // Logout answers `204` without a body: a unit success, never a parse failure.
        assert_eq!(decode_success::<()>(""), Some(()));
        assert_eq!(decode_success::<()>(" \r\n\t"), Some(()));
        assert_eq!(decode_success::<SessionState>(""), None);
        assert_eq!(decode_success::<()>("{\"state\":\"active\"}"), None);
    }

    #[test]
    fn decodes_public_fixtures() {
        let list: WorkList = round_trip("works.list.json");
        assert!(!list.works.is_empty());
        assert!(list.works[0].excerpt.is_some());
        assert!(list.next_cursor.is_none() && list.filters.tags.is_empty());
        let search: WorkList = round_trip("works.search.json");
        assert!(search.next_cursor.is_some());
        assert_eq!(search.filters.tags[0].resolution, "redirect");
        assert!(search.works.iter().all(|w| !w.tags.is_empty()));
        assert!(search.works[0].excerpt.is_some());
        assert!(search.works[1].excerpt.is_none());
        let without_excerpt: WorkCard = serde_json::from_str(
            r#"{"work_id":"33333333-3333-4333-8333-333333333333","title":"Cũ","author_display_name":"Ai","published_at":"2026-10-30T08:00:00Z","tags":[]}"#,
        )
        .unwrap();
        assert_eq!(without_excerpt.excerpt, None);
        let unmatched: WorkList = round_trip("works.search.unmatched.json");
        assert!(unmatched.works.is_empty());
        let resolutions: Vec<&str> = unmatched
            .filters
            .tags
            .iter()
            .map(|t| t.resolution.as_str())
            .collect();
        assert_eq!(resolutions, ["retired", "not_found"]);
        // Taxonomy V2 (#737, consumed by #738): `child_tags` is additive and kept apart from the
        // author's `tags`; an answer without it decodes as no child and re-encodes byte-equal.
        let chips: WorkList = round_trip("works.search.children.json");
        assert_eq!(chips.works[0].tags.len(), 2);
        let labels =
            |tags: &[PublicTagDto]| tags.iter().map(|t| t.label.clone()).collect::<Vec<_>>();
        assert_eq!(labels(&chips.works[0].child_tags), ["Tình mẹ", "Tuổi thơ"]);
        let parent = chips.filters.tags[0]
            .tag
            .as_ref()
            .and_then(|t| t.parent.as_ref());
        assert_eq!(parent.map(|p| p.slug.as_str()), Some("gia-đình"));
        let chips: Publication = round_trip("publication.children.json");
        assert_eq!(chips.tags.len(), 2);
        assert!(!chips.child_tags.is_empty());
        let resolved: TagResolution = round_trip("tag.resolve.child.json");
        assert_eq!(
            resolved.tag.parent.map(|p| p.label),
            Some("Gia đình".into())
        );
        let branch: TagList = round_trip("tags.list.children.json");
        assert!(branch.truncated && branch.next_cursor.is_some() && branch.parent.is_some());
        let publication: Publication = round_trip("publication.get.json");
        // The provider sends the exact source: line breaks, blank lines and indentation.
        assert_eq!(publication.document.format, DocumentFormatDto::Default);
        assert!(publication.document.source.contains("\n\n\n    "));
        let request: SaveDraftRequest = round_trip("draft.save.request.json");
        assert!(request.expected_version >= 1);
        let legacy: DraftList = round_trip("drafts.list.json");
        assert!(legacy.next_cursor.is_none());
        let paged: DraftList = round_trip("drafts.page.json");
        assert!(paged.next_cursor.is_some());
        #[derive(Deserialize)]
        struct OldList {
            drafts: Vec<DraftCard>,
        }
        let old: OldList = serde_json::from_str(include_str!(
            "../../../services/vink-app/contracts/http/v1/fixtures/drafts.page.json"
        ))
        .unwrap();
        assert_eq!(old.drafts, paged.drafts);
        let _: Draft = round_trip("draft.get.json");
        let _: SavedDraft = round_trip("draft.save.response.json");
    }

    #[test]
    fn decodes_discussion_fixtures() {
        let page: DiscussionPage = round_trip("discussion.get.json");
        assert!(
            page.roots
                .iter()
                .any(|r| matches!(r.root, RootView::Anchor { .. }))
        );
        let contexts: Vec<_> = page
            .roots
            .iter()
            .flat_map(|r| r.preview.iter().filter_map(|c| c.reply_to.clone()))
            .collect();
        assert!(contexts.contains(&ReplyTo::Root));
        assert!(contexts.contains(&ReplyTo::Unavailable));
        assert!(contexts.iter().any(|c| matches!(c, ReplyTo::Reply { .. })));
        let _: ReplyList = round_trip("discussion.replies.json");
        let request: SubmitCommentRequest = round_trip("discussion.comment.submit.request.json");
        assert!(request.target_id.is_some());
        let _: SubmittedComment = round_trip("discussion.comment.submit.response.json");
        let _: RemovedComment = round_trip("discussion.comment.remove.response.json");
        let _: CommentsSettingsRequest = round_trip("discussion.settings.request.json");
        let settings: CommentsSettings = round_trip("discussion.settings.response.json");
        assert!(!settings.comments_open);
        let replies: ReplyList = round_trip("discussion.replies.json");
        assert!(
            replies
                .replies
                .iter()
                .any(|reply| reply.rejection_reason.is_some())
        );
        let queue: ModerationQueue = round_trip("moderation.queue.json");
        assert!(queue.items.iter().all(|item| item.can_decide));
        let decision: ModerationDecisionRequest = round_trip("moderation.decision.request.json");
        assert_eq!(decision.action, "reject");
        let _: ModerationDecision = round_trip("moderation.decision.response.json");
        let work: WorkPostReview = round_trip("moderation.work.post_review.json");
        let comment: CommentPostReview = round_trip("moderation.comment.post_review.json");
        assert_eq!(work.expected_decision_version, 2);
        assert_eq!(comment.expected_version, 2);
        let hidden: ModerationDecision = round_trip("moderation.hide.response.json");
        assert!(!hidden.removed);
        assert_eq!(hidden.version, 3);
        let restored: ModerationDecision = round_trip("moderation.restore.response.json");
        assert_eq!(restored.review, "approved");
        assert!(!restored.removed);
        assert_eq!(restored.version, 4);
        let withdrawn: UnpublishedWork = round_trip("moderation.unpublish.response.json");
        assert_eq!(withdrawn.decision_version, 3);
    }

    #[test]
    fn classifies_discussion_error_fixtures() {
        let cases = [
            ("error.comments_closed.json", 409, ApiError::CommentsClosed),
            (
                "error.target_unavailable.json",
                409,
                ApiError::TargetUnavailable,
            ),
            (
                "error.idempotency_key_reused.json",
                422,
                ApiError::KeyReused,
            ),
            ("error.not_comment_writer.json", 403, ApiError::Forbidden),
            ("error.not_moderator.json", 403, ApiError::Forbidden),
            ("error.moderator_recused.json", 403, ApiError::Forbidden),
            (
                "error.author_suspended.json",
                409,
                ApiError::AuthorSuspended,
            ),
            ("error.comment_removed.json", 409, ApiError::CommentRemoved),
            (
                "error.moderation_conflict.json",
                409,
                ApiError::VersionConflict { current_version: 2 },
            ),
            (
                "error.discussion_conflict.json",
                409,
                ApiError::VersionConflict { current_version: 3 },
            ),
        ];
        for (name, status, expected) in cases {
            let envelope = round_trip::<ErrorEnvelope>(name);
            assert_eq!(
                ApiError::from_response(status, Some(envelope)),
                expected,
                "{name}"
            );
        }
    }

    #[test]
    fn decodes_endorsement_fixtures() {
        let summaries: EndorsementSummaries = round_trip("endorsements.get.json");
        assert!(
            summaries
                .comments
                .iter()
                .any(|c| c.status == "unavailable" && c.count.is_none())
        );
        let own: OwnEndorsements = round_trip("endorsements.me.get.json");
        assert_eq!(own.work.order, Some(3));
        assert!(
            own.comments
                .iter()
                .any(|c| c.own.blocked_reason.as_deref() == Some("own_content"))
        );
        assert!(
            own.comments
                .iter()
                .any(|c| c.own.state == "unavailable" && c.own.order.is_none())
        );
        let work: WorkEndorsementRequest = round_trip("endorsement.work.put.request.json");
        assert_eq!(work.expected_order, 1);
        let _: CommentEndorsementRequest = round_trip("endorsement.comment.put.request.json");
        let accepted: EndorsementWrite = round_trip("endorsement.work.put.response.json");
        assert!(accepted.committed.is_none() && accepted.revision_id.is_some());
        let replayed: EndorsementWrite = round_trip("endorsement.comment.put.response.json");
        assert_ne!(replayed.committed, Some(replayed.endorsement));
    }

    #[test]
    fn classifies_endorsement_error_fixtures() {
        let cases = [
            (
                "error.endorsement_conflict.json",
                409,
                ApiError::EndorsementConflict {
                    observed: EndorsementToken {
                        selected: false,
                        version: 3,
                        order: 4,
                    },
                },
            ),
            (
                "error.revision_changed.json",
                409,
                ApiError::RevisionChanged {
                    current_revision_id: "0192f3a1-0000-7000-8000-000000000045".into(),
                },
            ),
            (
                "error.self_endorsement.json",
                403,
                ApiError::SelfEndorsement,
            ),
            (
                "error.endorsement_not_permitted.json",
                403,
                ApiError::EndorsementNotPermitted,
            ),
            (
                "error.endorsement_key_reused.json",
                422,
                ApiError::KeyReused,
            ),
            ("error.unauthenticated.json", 401, ApiError::Unauthenticated),
            ("error.forbidden.json", 403, ApiError::Forbidden),
        ];
        for (name, status, expected) in cases {
            let envelope = round_trip::<ErrorEnvelope>(name);
            assert_eq!(
                ApiError::from_response(status, Some(envelope)),
                expected,
                "{name}"
            );
        }
    }

    #[test]
    fn decodes_tag_fixtures() {
        let list: TagList = round_trip("tags.list.json");
        assert!(!list.truncated && list.tags.iter().any(|t| t.facet == "form"));
        let suggestions: TagSuggestions = round_trip("tags.suggestions.json");
        assert_eq!(suggestions.query, "hồi");
        assert!(
            suggestions
                .suggestions
                .iter()
                .any(|s| s.via_alias.as_deref() == Some("Hồi ức") && s.match_kind == "prefix")
        );
        let draft: DraftTags = round_trip("draft.tags.get.json");
        assert_eq!(draft.version, 4);
        let retired = draft
            .themes
            .iter()
            .find(|t| t.status == "retired")
            .expect("the fixture keeps a retired theme on the draft");
        assert_eq!(
            retired.successor.as_ref().map(|s| s.label.as_str()),
            Some("Mùa")
        );
        let request: SaveDraftTagsRequest = round_trip("draft.tags.put.request.json");
        assert_eq!(request.expected_version, draft.version);
        let saved: SavedDraftTags = round_trip("draft.tags.put.response.json");
        assert_eq!(saved.version, 5);
        assert_eq!(saved.themes, request.themes);
        // `form: null` and `themes: []` are sent, never omitted: omission is a `422`.
        let clear = SaveDraftTagsRequest {
            expected_version: 5,
            form: None,
            themes: Vec::new(),
        };
        assert_eq!(
            serde_json::to_value(&clear).unwrap(),
            serde_json::json!({"expected_version": 5, "form": null, "themes": []})
        );
    }

    #[test]
    fn classifies_tag_error_fixtures() {
        let conflict = ApiError::from_response(
            409,
            Some(round_trip::<ErrorEnvelope>(
                "error.tag_version_conflict.json",
            )),
        );
        assert_eq!(
            conflict,
            ApiError::TagConflict {
                current_version: 5,
                stored: StoredTags {
                    form: Some("a0000000-0000-4000-8000-000000000001".into()),
                    themes: vec![
                        "a0000000-0000-4000-8000-000000000011".into(),
                        "a0000000-0000-4000-8000-000000000012".into(),
                    ],
                },
            }
        );
        let refusal = |name: &str, status: u16| match ApiError::from_response(
            status,
            Some(round_trip::<ErrorEnvelope>(name)),
        ) {
            ApiError::TagRefused(refusal) => refusal,
            other => panic!("{name}: {other:?}"),
        };
        let retired = refusal("error.tag_retired.json", 409);
        assert_eq!(retired.code, TagRefusalCode::Retired);
        assert_eq!(retired.field.as_deref(), Some("themes"));
        assert_eq!(
            retired.successor_id.as_deref(),
            Some("a0000000-0000-4000-8000-000000000014")
        );
        let unknown = refusal("error.unknown_tag.json", 422);
        assert_eq!(unknown.code, TagRefusalCode::UnknownTag);
        assert!(unknown.tag_id.is_some() && unknown.successor_id.is_none());
        let facet = refusal("error.wrong_facet.json", 422);
        assert_eq!(
            (facet.code, facet.field.as_deref()),
            (TagRefusalCode::WrongFacet, Some("form"))
        );
        let many = refusal("error.too_many_themes.json", 422);
        assert_eq!(
            (many.code, many.tag_id.as_deref()),
            (TagRefusalCode::TooManyThemes, None)
        );
        assert_eq!(
            ApiError::from_response(
                403,
                Some(round_trip::<ErrorEnvelope>(
                    "error.principal_suspended.json"
                ))
            ),
            ApiError::Forbidden
        );
        // A text-draft conflict carries no `tags` and stays a plain version conflict.
        assert_eq!(
            ApiError::from_response(
                409,
                Some(round_trip::<ErrorEnvelope>("error.version_conflict.json"))
            ),
            ApiError::VersionConflict { current_version: 5 }
        );
    }

    /// PUB-AUTHOR-WEB-01: the three publication commands tell the moved version apart, and a
    /// plain draft conflict still reads as one.
    #[test]
    fn classifies_every_publication_refusal() {
        let classify = |name: &str, status: u16| {
            ApiError::from_response(status, Some(round_trip::<ErrorEnvelope>(name)))
        };
        assert_eq!(
            classify("error.snapshot_draft_conflict.json", 409),
            ApiError::SnapshotConflict {
                field: SnapshotField::Draft,
                current_version: 8
            }
        );
        assert_eq!(
            classify("error.snapshot_metadata_conflict.json", 409),
            ApiError::SnapshotConflict {
                field: SnapshotField::Metadata,
                current_version: 6
            }
        );
        assert_eq!(
            classify("error.generation_conflict.json", 409),
            ApiError::GenerationConflict {
                current_generation: 5
            }
        );
        assert_eq!(
            classify("error.revision_rejected.json", 409),
            ApiError::RevisionRejected
        );
        assert_eq!(
            classify("error.unknown_revision.json", 404),
            ApiError::UnknownRevision
        );
        assert_eq!(
            classify("error.work_unavailable.json", 409),
            ApiError::WorkUnavailable
        );
        assert_eq!(
            classify("error.publication_key_reused.json", 422),
            ApiError::KeyReused
        );
        assert_eq!(
            classify("error.submission_validation_failed.json", 422),
            ApiError::InvalidSubmission {
                title_missing: true,
                body_missing: true
            }
        );
        // A not-found work stays a plain not found; a draft conflict stays a plain conflict.
        assert_eq!(classify("error.not_found.json", 404), ApiError::NotFound);
        assert_eq!(
            classify("error.version_conflict.json", 409),
            ApiError::VersionConflict { current_version: 5 }
        );
        // A conflict naming a field this build does not know is not guessed at.
        let mut unknown = round_trip::<ErrorEnvelope>("error.generation_conflict.json");
        unknown.error.field = Some("expected_policy".into());
        assert_eq!(
            ApiError::from_response(409, Some(unknown)),
            ApiError::VersionConflict { current_version: 5 }
        );
    }

    #[test]
    fn classifies_every_error_fixture() {
        let cases = [
            ("error.validation_failed.json", 422),
            ("error.unauthenticated.json", 401),
            ("error.forbidden.json", 403),
            ("error.not_found.json", 404),
            ("error.version_conflict.json", 409),
            ("error.dependency_unavailable.json", 503),
        ];
        let classified: Vec<ApiError> = cases
            .iter()
            .map(|(name, status)| {
                ApiError::from_response(*status, Some(round_trip::<ErrorEnvelope>(name)))
            })
            .collect();
        assert_eq!(
            classified,
            vec![
                ApiError::Invalid {
                    field: Some("document".into())
                },
                ApiError::Unauthenticated,
                ApiError::Forbidden,
                ApiError::NotFound,
                ApiError::VersionConflict { current_version: 5 },
                ApiError::Unavailable,
            ]
        );
    }

    #[test]
    fn classifies_public_read_error_matrix_without_parsing_messages() {
        use crate::freshness::{InputField, Rejection};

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
        assert_eq!(classify_public_read_bytes(400, None), Rejection::Fallback);
    }
}

#[cfg(test)]
mod separated_discussion_tests {
    use super::*;
    #[test]
    fn provider_public_fixtures_decode_without_viewer_fields_and_refuse_private_fields() {
        let page: PublicDiscussionPage = serde_json::from_str(include_str!(
            "../../../services/vink-app/contracts/http/v1/fixtures/discussion.public.get.json"
        ))
        .unwrap();
        let replies: PublicReplyList = serde_json::from_str(include_str!(
            "../../../services/vink-app/contracts/http/v1/fixtures/discussion.public.replies.json"
        ))
        .unwrap();
        let PublicRootView::Comment { comment } = &page.roots[0].root else {
            panic!("expected public root")
        };
        assert_eq!(comment.author.as_ref().unwrap().is_moderator, Some(true));
        assert_eq!(
            replies.replies[0].author.as_ref().unwrap().is_moderator,
            Some(false)
        );

        let mut older = serde_json::to_value(comment).unwrap();
        older["author"]
            .as_object_mut()
            .unwrap()
            .remove("is_moderator");
        let old: PublicComment = serde_json::from_value(older).unwrap();
        assert_eq!(old.author.unwrap().is_moderator, None);
        let mut wire = serde_json::to_value(&page).unwrap();
        let text = wire.to_string();
        for private in [
            "visibility",
            "can_remove",
            "rejection_reason",
            "viewer_is_work_author",
            "own_pending",
            "own_rejected",
        ] {
            assert!(!text.contains(private));
        }
        wire["viewer_is_work_author"] = true.into();
        assert!(serde_json::from_value::<PublicDiscussionPage>(wire).is_err());
        let mut wire = serde_json::to_value(page).unwrap();
        wire["roots"][0]["root"]["comment"]["can_remove"] = true.into();
        assert!(serde_json::from_value::<PublicDiscussionPage>(wire).is_err());
    }
    #[test]
    fn the_composed_capability_seam_discards_its_comment_projection() {
        let c: DiscussionCapability = serde_json::from_str(include_str!(
            "../../../services/vink-app/contracts/http/v1/fixtures/discussion.get.json"
        ))
        .unwrap();
        assert!(!c.work_id.is_empty());
    }
}

#[cfg(test)]
mod follow_contract_tests {
    use super::follow::*;
    use super::*;

    fn load_fixture<T: serde::de::DeserializeOwned + Serialize>(name: &str) -> T {
        let raw = match name {
            "authors.search.json" => include_str!(
                "../../../services/vink-app/contracts/http/v1/fixtures/authors.search.json"
            ),
            "author.profile.current.json" => include_str!(
                "../../../services/vink-app/contracts/http/v1/fixtures/author.profile.current.json"
            ),
            "author.relationship.me.json" => include_str!(
                "../../../services/vink-app/contracts/http/v1/fixtures/author.relationship.me.json"
            ),
            "author.relationship.set.json" => include_str!(
                "../../../services/vink-app/contracts/http/v1/fixtures/author.relationship.set.json"
            ),
            "author.relationship.list.public.json" => include_str!(
                "../../../services/vink-app/contracts/http/v1/fixtures/author.relationship.list.public.json"
            ),
            "author.relationship.list.own.json" => include_str!(
                "../../../services/vink-app/contracts/http/v1/fixtures/author.relationship.list.own.json"
            ),
            "author.follow.receipt.json" => include_str!(
                "../../../services/vink-app/contracts/http/v1/fixtures/author.follow.receipt.json"
            ),
            "author.follow.membership.json" => include_str!(
                "../../../services/vink-app/contracts/http/v1/fixtures/author.follow.membership.json"
            ),
            "error.follow_version_conflict.json" => include_str!(
                "../../../services/vink-app/contracts/http/v1/fixtures/error.follow_version_conflict.json"
            ),
            "error.self_follow.json" => include_str!(
                "../../../services/vink-app/contracts/http/v1/fixtures/error.self_follow.json"
            ),
            "error.relationship_list_private.json" => include_str!(
                "../../../services/vink-app/contracts/http/v1/fixtures/error.relationship_list_private.json"
            ),
            "error.profile_gone.json" => include_str!(
                "../../../services/vink-app/contracts/http/v1/fixtures/error.profile_gone.json"
            ),
            "error.follow_key_reused.json" => include_str!(
                "../../../services/vink-app/contracts/http/v1/fixtures/error.follow_key_reused.json"
            ),
            _ => panic!("unknown fixture {name}"),
        };
        let value: serde_json::Value = serde_json::from_str(raw).unwrap();
        let typed: T = serde_json::from_str(raw).unwrap();
        assert_eq!(serde_json::to_value(&typed).unwrap(), value, "{name}");
        typed
    }

    #[test]
    fn follow_fixtures_and_error_envelopes_round_trip() {
        let profile: AuthorResolution = load_fixture("author.profile.current.json");
        match profile {
            AuthorResolution::Current { relationships, .. } => {
                assert_eq!(relationships.followers_count, Some(0));
                assert_eq!(
                    relationships.valid_followers_href(),
                    Some("/@ngay-nang/nguoi-theo-doi")
                );
                assert_eq!(relationships.following_count, None);
                assert_eq!(relationships.valid_following_href(), None);
            }
            other => panic!("unexpected {other:?}"),
        }
        let _: ViewerRelationship = load_fixture("author.relationship.me.json");
        let _: SetFollowResponse = load_fixture("author.relationship.set.json");
        let _: PublicRelationshipList = load_fixture("author.relationship.list.public.json");
        let _: OwnRelationshipList = load_fixture("author.relationship.list.own.json");
        let _: FollowReceipt = load_fixture("author.follow.receipt.json");
        let _: MembershipBatch = load_fixture("author.follow.membership.json");

        for (name, status, expected) in [
            (
                "error.follow_version_conflict.json",
                409,
                ApiError::FollowConflict {
                    observed: FollowObserved {
                        target_handle: "an-may-27".into(),
                        following: false,
                        mutual: false,
                        pair_version: 2,
                        accepted_order: 2,
                    },
                },
            ),
            ("error.self_follow.json", 403, ApiError::SelfFollow),
            (
                "error.relationship_list_private.json",
                403,
                ApiError::RelationshipListPrivate,
            ),
            ("error.profile_gone.json", 410, ApiError::ProfileGone),
            (
                "error.follow_key_reused.json",
                422,
                ApiError::FollowKeyReused,
            ),
        ] {
            let env: ErrorEnvelope = load_fixture(name);
            assert_eq!(
                ApiError::from_response(status, Some(env)),
                expected,
                "{name}"
            );
        }

        for extra in ["actor_id", "follower_id"] {
            let forged = serde_json::json!({
                "command_id": "0192f3a1-0000-7000-8000-000000000294",
                "expected_order": 0,
                "following": true,
                extra: "forged"
            });
            assert!(serde_json::from_value::<SetFollowRequest>(forged).is_err());
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentReads {
    pub items: Vec<RecentRead>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentRead {
    pub work_id: String,
    pub title: String,
    /// The served publication's public excerpt; absent = no visible text or an older App.
    #[serde(default)]
    pub excerpt: Option<String>,
    pub author: AuthorProjection,
    pub opened_at: String,
}

#[derive(Serialize, Deserialize)]
pub struct RecordRead {
    pub work_id: String,
    pub event_id: String,
}
