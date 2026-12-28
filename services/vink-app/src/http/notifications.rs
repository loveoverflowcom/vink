//! Notifications through the App Gateway (#348; K5, N4, N6, P-04B, P-08, P-12A, T-06).
//!
//! - **Private** (`/me/notifications…`): badge count, inbox pages, Seen/Read/MarkAllRead and the
//!   private decision details. The inbox owner is the principal resolved from the session; no
//!   client field names it. Every response is `no-store`.
//! - **Public**: the paginated list of people currently Thấm-ing a public revision, read from
//!   Endorsement, never from the inbox. Guests may read it; success carries a strong `ETag`.
//!
//! T-06 CHOICE-20 **A**: the Gateway scans bounded candidate batches from the service, decides
//! each group on one App snapshot per batch and continues with a finite cursor when a scan
//! budget is spent, never concluding the end of the list from a filtered batch.
//!
//! Snapshot and cursor tokens of the service are wrapped in a MAC keyed by the session's
//! credential digest and bound to the principal and purpose: a token of another session,
//! account or purpose is refused before it can reach the service (A → B → A).

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::rejection::QueryRejection;
use axum::extract::{DefaultBodyLimit, FromRequestParts, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Sha256;
use time::OffsetDateTime;
use tower_http::set_header::SetResponseHeaderLayer;
use uuid::Uuid;

pub(super) mod push_authority;
mod web_push;

use super::conditional::{self, PUBLIC_ERROR_CACHE_CONTROL};
use super::contract::AuthorProjection;
use super::proto::{common_pb, notifications_pb as pb};
use super::wire::{self, FromProto, ToProto, WireBody, WireBodyRejection, Wired, required};
use super::{ApiError, AppState, PrivateSession};
use crate::application::profile::AuthorAttribution;
use crate::domain::ids::{CommentId, PrincipalId, RevisionId, WorkId};
use crate::domain::notification_inbox::{
    Candidate, GroupKind, InboxTarget, ReadFacts, ReplyContext, Shown, decide,
};
use crate::notification_inbox::{
    InboxCommand, InboxFailure, NotificationInbox, WireGroup, WirePage, parse_snapshot,
};
use crate::persistence::notification_reads::{
    CommentDecisionDetail, EndorserRead, MAX_ENDORSER_PAGE, WorkDecisionDetail,
};

/// Service groups per candidate batch (the service's own page maximum).
pub const SCAN_BATCH: u8 = 50;
/// Candidate batches one inbox page may scan before answering with a continuation.
pub const SCAN_BATCHES: usize = 3;
/// Unseen candidates one badge count may authorize; beyond it the count is a lower bound.
pub const COUNT_SCAN_BATCHES: usize = 2;
/// How long a verified count may be served as `stale` (P-04B, the service's published bound).
pub const MAX_STALENESS: Duration = Duration::from_secs(60);
const BADGE_CACHE_CAP: usize = 10_000;
const DEFAULT_PAGE: u8 = 20;
const MAX_COMMAND_KEY: usize = 128;
/// Body limit of the ACK commands, also their `max_request_bytes` in the catalog.
pub(super) const COMMAND_BODY_LIMIT: usize = 4096;

pub(super) fn routes() -> Router<AppState> {
    let private = Router::new()
        .route("/me/notifications", get(list))
        .route("/me/notifications/count", get(count))
        .route("/me/notifications/seen", post(seen))
        .route("/me/notifications/read", post(read))
        .route("/me/notifications/mark-all-read", post(mark_all_read))
        .route(
            "/me/notifications/decisions/works/{work_id}/revisions/{revision_id}/{decision_version}",
            get(work_decision),
        )
        .route(
            "/me/notifications/decisions/comments/{comment_id}/{moderation_version}",
            get(comment_decision),
        )
        .route_layer(axum::middleware::from_fn(wire::negotiate))
        .layer(DefaultBodyLimit::max(COMMAND_BODY_LIMIT))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));
    let public = Router::new()
        .route(
            "/works/{work_id}/revisions/{revision_id}/endorsers",
            get(endorsers),
        )
        .route_layer(axum::middleware::from_fn(wire::negotiate))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static(PUBLIC_ERROR_CACHE_CONTROL),
        ));
    private.merge(public).merge(web_push::routes())
}

// ---------------------------------------------------------------------------------------------
// Session-bound tokens.

fn token_mac(session: &PrivateSession, purpose: &[u8], payload: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(&session.digest)
        .expect("HMAC supports a 32-byte session key");
    mac.update(b"vink:notifications:v1:");
    mac.update(purpose);
    mac.update(session.actor.as_uuid().as_bytes());
    mac.update(payload);
    mac.finalize().into_bytes()[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) fn browser_scope(session: &PrivateSession) -> String {
    token_mac(session, b"browser-scope", b"")
}

/// Older API consumers can omit this header. Web always binds a request to the credential
/// confirmed by SessionOwner, even during a cookie change the tab has not observed yet.
struct NotificationSession(PrivateSession);

impl FromRequestParts<AppState> for NotificationSession {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &AppState,
    ) -> Result<Self, ApiError> {
        let session = PrivateSession::from_request_parts(parts, state).await?;
        if let Some(scope) = parts.headers.get("x-vink-notification-scope")
            && !scope
                .to_str()
                .is_ok_and(|scope| verify(&session, b"browser-scope", b"", scope))
        {
            return Err(ApiError::Unauthenticated);
        }
        Ok(Self(session))
    }
}

fn verify(session: &PrivateSession, purpose: &[u8], payload: &[u8], tag: &str) -> bool {
    // Equal-length hex comparison of two MACs; the expected tag is not secret material.
    let expected = token_mac(session, purpose, payload);
    expected.len() == tag.len()
        && expected
            .bytes()
            .zip(tag.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

fn snapshot_token(session: &PrivateSession, seq: i64) -> String {
    format!(
        "s1.{seq}.{}",
        token_mac(session, b"snapshot", &seq.to_be_bytes())
    )
}

fn open_snapshot(session: &PrivateSession, token: &str) -> Option<i64> {
    let (seq, tag) = token.strip_prefix("s1.")?.split_once('.')?;
    let seq = parse_snapshot(&format!("s{seq}"))?;
    verify(session, b"snapshot", &seq.to_be_bytes(), tag).then_some(seq)
}

fn cursor_payload(seq: i64, group: Uuid) -> Vec<u8> {
    let mut payload = seq.to_be_bytes().to_vec();
    payload.extend_from_slice(group.as_bytes());
    payload
}

fn cursor_token(session: &PrivateSession, seq: i64, group: Uuid) -> String {
    format!(
        "n1.{seq}.{}.{}",
        group.simple(),
        token_mac(session, b"cursor", &cursor_payload(seq, group))
    )
}

/// The service cursor (`c<seq>.<uuid>`) behind a Gateway cursor of this session.
fn open_cursor(session: &PrivateSession, token: &str) -> Option<String> {
    let mut parts = token.strip_prefix("n1.")?.splitn(3, '.');
    let seq = parse_snapshot(&format!("s{}", parts.next()?))?;
    let raw = parts.next()?;
    let group = Uuid::try_parse(raw).ok()?;
    if group.simple().to_string() != raw {
        return None;
    }
    let tag = parts.next()?;
    verify(session, b"cursor", &cursor_payload(seq, group), tag)
        .then(|| format!("c{seq}.{}", group.hyphenated()))
}

// ---------------------------------------------------------------------------------------------
// Errors and helpers.

fn inbox(state: &AppState) -> Result<&dyn NotificationInbox, ApiError> {
    state
        .notifications
        .as_deref()
        .ok_or(ApiError::DependencyUnavailable)
}

fn token_refused(field: &'static str) -> ApiError {
    ApiError::Validation {
        field,
        message: "unknown, expired or foreign token".into(),
    }
}

impl From<InboxFailure> for ApiError {
    fn from(failure: InboxFailure) -> Self {
        match failure {
            InboxFailure::Unavailable => Self::DependencyUnavailable,
            InboxFailure::InvalidSnapshot => token_refused("up_to_snapshot"),
            InboxFailure::InvalidCursor => token_refused("cursor"),
            InboxFailure::InvalidVersion => Self::Validation {
                field: "observed_group_version",
                message: "the group never had that version".into(),
            },
            InboxFailure::KeyReused => Self::KeyReused,
            InboxFailure::NotFound => Self::NotFound,
        }
    }
}

fn rfc3339(at: OffsetDateTime) -> String {
    at.format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

fn principal(raw: Uuid) -> PrincipalId {
    PrincipalId::from_uuid(raw)
}

/// Types a service group; `None` (never shown) for an unknown type or a malformed target.
fn candidate(group: &WireGroup) -> Option<Candidate> {
    let kind = GroupKind::from_code(&group.event_type)?;
    let target = InboxTarget::parse(&group.target)?;
    let (contributions, total) = match &group.contributions {
        Some(found) => (
            found
                .newest
                .iter()
                .map(|c| (CommentId::from_uuid(c.comment_id), principal(c.actor_id)))
                .collect(),
            found.total,
        ),
        None => (Vec::new(), 0),
    };
    Candidate::new(
        kind,
        target,
        group.unseen,
        (group.actor_count, group.item_count),
        group
            .actors_preview
            .iter()
            .copied()
            .map(principal)
            .collect(),
        (contributions, total),
        group.publication_epoch,
        group.action_required,
    )
}

type Identities = HashMap<PrincipalId, AuthorAttribution>;

/// One App snapshot for a batch of candidates: a fixed number of statements (no N+1).
async fn facts_for(
    state: &AppState,
    viewer: PrincipalId,
    candidates: &[Option<Candidate>],
    identities: bool,
) -> Result<(ReadFacts, Identities), ApiError> {
    let mut works = BTreeSet::new();
    let mut comments = BTreeSet::new();
    let mut revisions = BTreeSet::new();
    let mut decisions = BTreeSet::new();
    let mut actors = BTreeSet::new();
    for candidate in candidates.iter().flatten() {
        works.insert(candidate.target.work());
        comments.extend(candidate.comments());
        match candidate.target {
            InboxTarget::CommentReply {
                context: ReplyContext::Reply(parent),
                ..
            } if identities => {
                comments.insert(parent);
            }
            InboxTarget::WorkDecision {
                work,
                revision,
                decision_version,
            } => {
                revisions.insert((work, revision, decision_version));
            }
            InboxTarget::CommentDecision {
                comment,
                moderation_version,
                ..
            } => {
                decisions.insert((comment, moderation_version));
            }
            _ => {}
        }
        if identities {
            actors.extend(candidate.actors_preview.iter().copied());
            actors.extend(candidate.contributions.iter().map(|(_, actor)| *actor));
        }
    }
    fn collect<T>(set: BTreeSet<T>) -> Vec<T> {
        set.into_iter().collect()
    }
    Ok(state
        .vink
        .store()
        .notification_facts(
            viewer,
            &collect(works),
            &collect(comments),
            &collect(revisions),
            &collect(decisions),
            &collect(actors),
        )
        .await?)
}

fn summary_kind(kind: GroupKind, shown: &Shown) -> &'static str {
    match (kind, shown.outcome) {
        (GroupKind::RootApproved, _) => "comment_root_rollup",
        (GroupKind::ReplyApproved, _) => "comment_reply_rollup",
        (GroupKind::Tham, _) => "work_tham_rollup",
        (GroupKind::Ung, _) => "comment_ung_rollup",
        (GroupKind::WorkDecision, Some("rejected")) => "work_moderation_rejected",
        (GroupKind::WorkDecision, _) => "work_moderation_approved",
        (GroupKind::CommentAdverse, Some("removed")) => "comment_moderation_removed",
        (GroupKind::CommentAdverse, _) => "comment_moderation_rejected",
    }
}

/// The JSON form of a view is its contract shape; the Protobuf form carries the same facts.
macro_rules! serialize_as_json {
    ($($view:ty),+) => {$(
        impl serde::Serialize for $view {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                self.json().serialize(serializer)
            }
        }
    )+};
}

fn id(raw: Uuid) -> String {
    raw.hyphenated().to_string()
}

/// One shown group: every fact of its inbox item, before choosing a representation.
struct ItemView {
    group_id: Uuid,
    group_version: i64,
    kind: GroupKind,
    is_read: bool,
    is_unseen: bool,
    actor_count: i32,
    item_count: i32,
    actors: Vec<AuthorProjection>,
    target: InboxTarget,
    work_title: Option<String>,
    revision_created_at: Option<OffsetDateTime>,
    excerpt: Option<crate::domain::notification_inbox::Excerpt>,
    summary_kind: &'static str,
    action_required: bool,
    reply_to_viewer: Option<bool>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
    expires_at: OffsetDateTime,
}

fn item_view(
    group: &WireGroup,
    kind: GroupKind,
    shown: &Shown,
    identities: &Identities,
) -> ItemView {
    let actors = shown
        .actors_preview
        .iter()
        .map(|actor| {
            identities.get(actor).map_or_else(
                || AuthorProjection::Unavailable {
                    label: crate::persistence::notification_reads::UNAVAILABLE_LABEL.into(),
                    account_kind: None,
                },
                AuthorProjection::from,
            )
        })
        .collect();
    ItemView {
        group_id: group.group_id,
        group_version: group.group_version,
        kind,
        is_read: !group.unread,
        is_unseen: group.unseen,
        actor_count: shown.actor_count,
        item_count: shown.item_count,
        actors,
        target: shown.target,
        work_title: shown.work_title.clone(),
        revision_created_at: None,
        excerpt: shown.excerpt.clone(),
        summary_kind: summary_kind(kind, shown),
        action_required: group.action_required,
        reply_to_viewer: None,
        created_at: group.created_at,
        updated_at: group.last_signal_at,
        expires_at: group.expires_at,
    }
}

impl ItemView {
    fn has_excerpt(&self) -> bool {
        matches!(
            self.kind,
            GroupKind::RootApproved | GroupKind::ReplyApproved
        )
    }

    fn json(&self) -> Value {
        let mut target = self.target.json();
        target["work_title"] = json!(self.work_title);
        if let Some(date) = self.revision_created_at {
            target["revision_created_at"] = json!(rfc3339(date));
        }
        let mut summary = json!({
            "kind": self.summary_kind,
            "action_required": self.action_required,
        });
        if let Some(direct) = self.reply_to_viewer {
            summary["reply_to_viewer"] = json!(direct);
        }
        let mut item = json!({
            "group_id": self.group_id,
            "group_version": self.group_version,
            "type": self.kind.code(),
            "is_read": self.is_read,
            "is_unseen": self.is_unseen,
            "actor_count": self.actor_count,
            "item_count": self.item_count,
            "actors_preview": self.actors,
            "target": target,
            "summary": summary,
            "created_at": rfc3339(self.created_at),
            "updated_at": rfc3339(self.updated_at),
            "expires_at": rfc3339(self.expires_at),
        });
        if self.has_excerpt() {
            item["excerpt"] = self.excerpt.as_ref().map_or(
                Value::Null,
                |excerpt| json!({ "text": excerpt.text, "truncated": excerpt.truncated }),
            );
        }
        item
    }

    fn target_proto(&self) -> pb::InboxTarget {
        use pb::inbox_target::Kind;
        let work_title = self.work_title.clone();
        let kind = match self.target {
            InboxTarget::CommentThread {
                work,
                comment,
                moderation_version,
            } => Kind::WorkCommentThread(pb::CommentThreadTarget {
                work_id: id(work.as_uuid()),
                comment_id: id(comment.as_uuid()),
                moderation_version,
                work_title,
            }),
            InboxTarget::CommentReply {
                work,
                root,
                context,
                comment,
                moderation_version,
            } => {
                let (kind, target) = match context {
                    ReplyContext::Root => ("root", Some(id(root.as_uuid()))),
                    ReplyContext::Reply(reply) => ("reply", Some(id(reply.as_uuid()))),
                    ReplyContext::Purged => ("reply", None),
                };
                Kind::WorkCommentReply(pb::CommentReplyTarget {
                    work_id: id(work.as_uuid()),
                    root_id: id(root.as_uuid()),
                    reply_context_kind: kind.to_owned(),
                    reply_target_id: target,
                    comment_id: id(comment.as_uuid()),
                    moderation_version,
                    work_title,
                })
            }
            InboxTarget::Endorsement { work, revision } => {
                Kind::WorkEndorsement(pb::WorkEndorsementTarget {
                    work_id: id(work.as_uuid()),
                    revision_id: id(revision.as_uuid()),
                    work_title,
                })
            }
            InboxTarget::CommentEndorsement { work, comment } => {
                Kind::WorkCommentEndorsement(pb::CommentEndorsementTarget {
                    work_id: id(work.as_uuid()),
                    comment_id: id(comment.as_uuid()),
                    work_title,
                })
            }
            InboxTarget::WorkDecision {
                work,
                revision,
                decision_version,
            } => Kind::WorkModerationDecision(pb::WorkDecisionTarget {
                work_id: id(work.as_uuid()),
                revision_id: id(revision.as_uuid()),
                decision_version,
                work_title,
                revision_created_at_rfc3339: self.revision_created_at.map(rfc3339),
            }),
            InboxTarget::CommentDecision {
                work,
                comment,
                moderation_version,
            } => Kind::CommentModerationDecision(pb::CommentDecisionTarget {
                work_id: id(work.as_uuid()),
                comment_id: id(comment.as_uuid()),
                moderation_version,
                work_title,
            }),
        };
        pb::InboxTarget { kind: Some(kind) }
    }

    fn proto(&self) -> pb::InboxItem {
        pb::InboxItem {
            group_id: id(self.group_id),
            group_version: self.group_version,
            r#type: self.kind.code().to_owned(),
            is_read: self.is_read,
            is_unseen: self.is_unseen,
            actor_count: i64::from(self.actor_count),
            item_count: i64::from(self.item_count),
            actors_preview: self
                .actors
                .iter()
                .map(common_pb::AuthorProjection::from)
                .collect(),
            target: Some(self.target_proto()),
            summary: Some(pb::InboxSummary {
                kind: self.summary_kind.to_owned(),
                action_required: self.action_required,
                reply_to_viewer: self.reply_to_viewer,
            }),
            excerpt: self
                .excerpt
                .as_ref()
                .filter(|_| self.has_excerpt())
                .map(|excerpt| pb::InboxExcerpt {
                    text: excerpt.text.clone(),
                    truncated: excerpt.truncated,
                }),
            created_at_rfc3339: rfc3339(self.created_at),
            updated_at_rfc3339: rfc3339(self.updated_at),
            expires_at_rfc3339: rfc3339(self.expires_at),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Badge count (P-09A, P-04B).

/// Last verified count per principal, kept only to answer `stale` within [`MAX_STALENESS`].
#[derive(Default)]
pub struct BadgeCache {
    entries: Mutex<HashMap<PrincipalId, Known>>,
}

#[derive(Debug, Clone, Copy)]
struct Known {
    count: i64,
    lower_bound: bool,
    snapshot: i64,
    at: Instant,
}

impl BadgeCache {
    fn remember(&self, viewer: PrincipalId, known: Known) {
        let Ok(mut entries) = self.entries.lock() else {
            return;
        };
        if entries.len() >= BADGE_CACHE_CAP {
            entries.retain(|_, known| known.at.elapsed() < MAX_STALENESS);
            if entries.len() >= BADGE_CACHE_CAP {
                return;
            }
        }
        entries.insert(viewer, known);
    }

    fn recall(&self, viewer: PrincipalId) -> Option<Known> {
        let entries = self.entries.lock().ok()?;
        entries
            .get(&viewer)
            .copied()
            .filter(|known| known.at.elapsed() < MAX_STALENESS)
    }
}

/// Counts unseen groups the viewer may see now: the service count first (zero answers without
/// any scan), then at most [`COUNT_SCAN_BATCHES`] batches of the newest groups, which hold every
/// unseen candidate first because the inbox is ordered by newest signal.
async fn verified_count(
    state: &AppState,
    viewer: PrincipalId,
) -> Result<(i64, bool, i64), ApiError> {
    let inbox = inbox(state)?;
    let raw = inbox.count(viewer).await?;
    let raw_snapshot =
        parse_snapshot(&raw.as_of_snapshot).ok_or(ApiError::DependencyUnavailable)?;
    if raw.unseen_group_count == 0 {
        return Ok((0, false, raw_snapshot));
    }
    let mut cursor: Option<String> = None;
    let mut visible = 0i64;
    let mut snapshot = None;
    for batch in 0..COUNT_SCAN_BATCHES {
        let page = inbox.page(viewer, SCAN_BATCH, cursor.as_deref()).await?;
        let seen = parse_snapshot(&page.seen_snapshot).ok_or(ApiError::DependencyUnavailable)?;
        let page_snapshot =
            parse_snapshot(&page.inbox_snapshot).ok_or(ApiError::DependencyUnavailable)?;
        snapshot.get_or_insert(page_snapshot);
        let newer: Vec<&WireGroup> = page
            .groups
            .iter()
            .take_while(|group| group.signal_version > seen)
            .collect();
        let reached_seen = newer.len() < page.groups.len();
        let candidates: Vec<Option<Candidate>> = newer
            .iter()
            .filter(|group| group.unseen)
            .map(|group| candidate(group))
            .collect();
        let (facts, _) = facts_for(state, viewer, &candidates, false).await?;
        visible += candidates
            .iter()
            .flatten()
            .filter(|candidate| decide(viewer, candidate, &facts).is_some())
            .count() as i64;
        match (&page.next_cursor, reached_seen) {
            (Some(next), false) => {
                if batch + 1 == COUNT_SCAN_BATCHES {
                    return Ok((visible, true, snapshot.unwrap_or(page_snapshot)));
                }
                cursor = Some(next.clone());
            }
            _ => break,
        }
    }
    Ok((visible, false, snapshot.unwrap_or(raw_snapshot)))
}

/// `GET /me/notifications/count`: a verified count or, within [`MAX_STALENESS`], the last one.
enum CountView {
    Fresh {
        count: i64,
        lower_bound: bool,
        snapshot: String,
    },
    Stale {
        known: Known,
        snapshot: String,
        age: Duration,
    },
}

impl CountView {
    fn json(&self) -> Value {
        match self {
            Self::Fresh {
                count,
                lower_bound,
                snapshot,
            } => json!({
                "freshness": {
                    "status": "fresh",
                    "unseen_group_count": count,
                    "count_is_lower_bound": lower_bound,
                    "as_of_snapshot": snapshot,
                    "max_staleness_seconds": MAX_STALENESS.as_secs(),
                }
            }),
            Self::Stale {
                known,
                snapshot,
                age,
            } => json!({
                "freshness": {
                    "status": "stale",
                    "last_known_count": known.count,
                    "count_is_lower_bound": known.lower_bound,
                    "as_of_snapshot": snapshot,
                    "max_staleness_seconds": MAX_STALENESS.as_secs(),
                    "age_seconds": age.as_secs(),
                    "reason": "dependency_unavailable",
                }
            }),
        }
    }
}

fn seconds(duration: Duration) -> i64 {
    i64::try_from(duration.as_secs()).unwrap_or(i64::MAX)
}

impl ToProto for CountView {
    type Proto = pb::NotificationCount;
    fn to_proto(&self) -> Self::Proto {
        use pb::notification_count::Freshness;
        let freshness = match self {
            Self::Fresh {
                count,
                lower_bound,
                snapshot,
            } => Freshness::Fresh(pb::FreshCount {
                unseen_group_count: *count,
                count_is_lower_bound: *lower_bound,
                as_of_snapshot: snapshot.clone(),
                max_staleness_seconds: seconds(MAX_STALENESS),
            }),
            Self::Stale {
                known,
                snapshot,
                age,
            } => Freshness::Stale(pb::StaleCount {
                last_known_count: known.count,
                count_is_lower_bound: known.lower_bound,
                as_of_snapshot: snapshot.clone(),
                max_staleness_seconds: seconds(MAX_STALENESS),
                age_seconds: seconds(*age),
                reason: "dependency_unavailable".into(),
            }),
        };
        pb::NotificationCount {
            freshness: Some(freshness),
        }
    }
}

async fn count(
    State(state): State<AppState>,
    NotificationSession(session): NotificationSession,
) -> Result<Response, ApiError> {
    let viewer = session.actor;
    match verified_count(&state, viewer).await {
        Ok((count, lower_bound, snapshot)) => {
            state.badges.remember(
                viewer,
                Known {
                    count,
                    lower_bound,
                    snapshot,
                    at: Instant::now(),
                },
            );
            Ok(Wired(CountView::Fresh {
                count,
                lower_bound,
                snapshot: snapshot_token(&session, snapshot),
            })
            .into_response())
        }
        Err(ApiError::DependencyUnavailable) => match state.badges.recall(viewer) {
            Some(known) => Ok(Wired(CountView::Stale {
                known,
                snapshot: snapshot_token(&session, known.snapshot),
                age: known.at.elapsed(),
            })
            .into_response()),
            None => Err(ApiError::DependencyUnavailable),
        },
        Err(other) => Err(other),
    }
}

// ---------------------------------------------------------------------------------------------
// Inbox pages (T-06 A).

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct InboxQuery {
    limit: Option<u8>,
    cursor: Option<String>,
}

/// Measured shape of one page, for tests and logs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanStats {
    pub service_calls: usize,
    pub candidates: usize,
}

async fn list(
    State(state): State<AppState>,
    NotificationSession(session): NotificationSession,
    query: Result<Query<InboxQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let query = query
        .map(|Query(query)| query)
        .map_err(|rejection| ApiError::Validation {
            field: "query",
            message: rejection.body_text(),
        })?;
    let limit = query.limit.unwrap_or(DEFAULT_PAGE);
    if !(1..=SCAN_BATCH).contains(&limit) {
        return Err(ApiError::Validation {
            field: "limit",
            message: format!("limit must be between 1 and {SCAN_BATCH}"),
        });
    }
    let mut cursor = match query.cursor.as_deref() {
        Some(token) => Some(open_cursor(&session, token).ok_or_else(|| token_refused("cursor"))?),
        None => None,
    };
    let viewer = session.actor;
    let inbox = inbox(&state)?;
    let mut items = Vec::new();
    let mut snapshot: Option<i64> = None;
    let mut next: Option<(i64, Uuid)> = None;
    let mut reason: Option<&'static str> = None;
    let mut stats = ScanStats::default();
    for batch in 0..SCAN_BATCHES {
        let page: WirePage = inbox.page(viewer, SCAN_BATCH, cursor.as_deref()).await?;
        stats.service_calls += 1;
        stats.candidates += page.groups.len();
        snapshot.get_or_insert(
            parse_snapshot(&page.inbox_snapshot).ok_or(ApiError::DependencyUnavailable)?,
        );
        let candidates: Vec<Option<Candidate>> = page.groups.iter().map(candidate).collect();
        let (facts, identities) = facts_for(&state, viewer, &candidates, true).await?;
        let mut consumed: usize = 0;
        for (group, candidate) in page.groups.iter().zip(&candidates) {
            consumed += 1;
            if let Some(candidate) = candidate
                && let Some(shown) = decide(viewer, candidate, &facts)
            {
                let mut item = item_view(group, candidate.kind, &shown, &identities);
                match shown.target {
                    InboxTarget::WorkDecision {
                        revision,
                        decision_version,
                        ..
                    } => {
                        use crate::domain::moderation::appeal::AppealVerdict;
                        if let Some(verdict) =
                            facts.appeal_resolutions.get(&(revision, decision_version))
                        {
                            item.summary_kind = match verdict {
                                AppealVerdict::Uphold => "work_appeal_upheld",
                                AppealVerdict::Reverse => "work_appeal_reversed",
                            };
                            item.action_required = false;
                        }
                        item.revision_created_at = facts.revision_dates.get(&revision).copied();
                    }
                    InboxTarget::CommentReply { context, work, .. } => {
                        let direct = match context {
                            ReplyContext::Root => Some(true),
                            ReplyContext::Reply(parent) => facts
                                .comments
                                .get(&parent)
                                .filter(|comment| comment.work == work)
                                .map(|comment| comment.author == viewer),
                            ReplyContext::Purged => None,
                        };
                        item.reply_to_viewer = direct;
                    }
                    _ => {}
                }
                items.push(item);
                if items.len() == usize::from(limit) {
                    break;
                }
            }
        }
        let last = page
            .groups
            .get(consumed.saturating_sub(1))
            .map(|group| (group.signal_version, group.group_id));
        if items.len() == usize::from(limit) {
            if consumed < page.groups.len() || page.next_cursor.is_some() {
                next = last;
                reason = Some("more_items");
            }
            break;
        }
        match page.next_cursor {
            None => break,
            Some(service_next) => {
                if batch + 1 == SCAN_BATCHES {
                    next = last;
                    reason = Some("filtered_page_scan_bound");
                } else {
                    cursor = Some(service_next);
                }
            }
        }
    }
    tracing::debug!(
        service_calls = stats.service_calls,
        candidates = stats.candidates,
        shown = items.len(),
        "inbox page"
    );
    let snapshot = snapshot.ok_or(ApiError::DependencyUnavailable)?;
    Ok(Wired(inbox_page(&session, snapshot, items, next, reason)).into_response())
}

struct InboxPageView {
    inbox_snapshot: String,
    items: Vec<ItemView>,
    next_cursor: Option<String>,
    continuation_reason: Option<&'static str>,
}

impl InboxPageView {
    fn json(&self) -> Value {
        json!({
            "inbox_snapshot": self.inbox_snapshot,
            "items": self.items.iter().map(ItemView::json).collect::<Vec<_>>(),
            "next_cursor": self.next_cursor,
            "continuation_reason": self.continuation_reason,
        })
    }
}

impl ToProto for InboxPageView {
    type Proto = pb::InboxPage;
    fn to_proto(&self) -> Self::Proto {
        pb::InboxPage {
            inbox_snapshot: self.inbox_snapshot.clone(),
            items: self.items.iter().map(ItemView::proto).collect(),
            next_cursor: self.next_cursor.clone(),
            continuation_reason: self.continuation_reason.map(str::to_owned),
        }
    }
}

fn inbox_page(
    session: &PrivateSession,
    snapshot: i64,
    items: Vec<ItemView>,
    next: Option<(i64, Uuid)>,
    reason: Option<&'static str>,
) -> InboxPageView {
    InboxPageView {
        inbox_snapshot: snapshot_token(session, snapshot),
        items,
        next_cursor: next.map(|(seq, group)| cursor_token(session, seq, group)),
        continuation_reason: reason,
    }
}

// ---------------------------------------------------------------------------------------------
// ACK commands (P-09A, P-10A).

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotRequest {
    command_key: String,
    up_to_snapshot: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadRequest {
    command_key: String,
    group_id: Uuid,
    observed_group_version: i64,
}

impl FromProto for SnapshotRequest {
    type Proto = pb::SnapshotCommandRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            command_key: required(pb.command_key, "command_key")?,
            up_to_snapshot: required(pb.up_to_snapshot, "up_to_snapshot")?,
        })
    }
}

impl FromProto for ReadRequest {
    type Proto = pb::ReadCommandRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            command_key: required(pb.command_key, "command_key")?,
            group_id: wire::required_uuid(pb.group_id, "group_id")?,
            observed_group_version: required(pb.observed_group_version, "observed_group_version")?,
        })
    }
}

#[derive(serde::Serialize)]
struct SeenAnswer {
    seen_snapshot: String,
}

impl ToProto for SeenAnswer {
    type Proto = pb::SeenResponse;
    fn to_proto(&self) -> Self::Proto {
        pb::SeenResponse {
            seen_snapshot: self.seen_snapshot.clone(),
        }
    }
}

#[derive(serde::Serialize)]
struct ReadAnswer {
    group_id: Uuid,
    group_version: i64,
    is_read: bool,
}

impl ToProto for ReadAnswer {
    type Proto = pb::ReadResponse;
    fn to_proto(&self) -> Self::Proto {
        pb::ReadResponse {
            group_id: id(self.group_id),
            group_version: self.group_version,
            is_read: self.is_read,
        }
    }
}

#[derive(serde::Serialize)]
struct MarkAllReadAnswer {
    up_to_snapshot: String,
    groups_marked: i64,
}

impl ToProto for MarkAllReadAnswer {
    type Proto = pb::MarkAllReadResponse;
    fn to_proto(&self) -> Self::Proto {
        pb::MarkAllReadResponse {
            up_to_snapshot: self.up_to_snapshot.clone(),
            groups_marked: self.groups_marked,
        }
    }
}

fn command_key(raw: &str) -> Result<&str, ApiError> {
    if (1..=MAX_COMMAND_KEY).contains(&raw.len()) && raw.bytes().all(|b| b.is_ascii_graphic()) {
        Ok(raw)
    } else {
        Err(ApiError::Validation {
            field: "command_key",
            message: format!("1..{MAX_COMMAND_KEY} printable ASCII characters"),
        })
    }
}

/// Origin is checked by the API middleware; standing is fenced here, at the App boundary, right
/// before the command reaches the Notification Service.
async fn run(
    state: &AppState,
    viewer: PrincipalId,
    key: &str,
    command: InboxCommand,
) -> Result<Value, ApiError> {
    let inbox = inbox(state)?;
    state.vink.store().require_active_viewer(viewer).await?;
    Ok(inbox.command(viewer, key, &command).await?)
}

fn answered_snapshot(
    session: &PrivateSession,
    answer: &Value,
    field: &str,
) -> Result<String, ApiError> {
    let seq = answer[field]
        .as_str()
        .and_then(parse_snapshot)
        .ok_or(ApiError::DependencyUnavailable)?;
    Ok(snapshot_token(session, seq))
}

async fn seen(
    State(state): State<AppState>,
    NotificationSession(session): NotificationSession,
    body: Result<WireBody<SnapshotRequest>, WireBodyRejection>,
) -> Result<Response, ApiError> {
    let WireBody(request) = body.map_err(WireBodyRejection::into_api)?;
    let key = command_key(&request.command_key)?;
    let up_to = open_snapshot(&session, &request.up_to_snapshot)
        .ok_or_else(|| token_refused("up_to_snapshot"))?;
    let answer = run(&state, session.actor, key, InboxCommand::Seen { up_to }).await?;
    Ok(Wired(SeenAnswer {
        seen_snapshot: answered_snapshot(&session, &answer, "seen_snapshot")?,
    })
    .into_response())
}

async fn read(
    State(state): State<AppState>,
    NotificationSession(session): NotificationSession,
    body: Result<WireBody<ReadRequest>, WireBodyRejection>,
) -> Result<Response, ApiError> {
    let WireBody(request) = body.map_err(WireBodyRejection::into_api)?;
    let key = command_key(&request.command_key)?;
    if request.observed_group_version < 1 {
        return Err(InboxFailure::InvalidVersion.into());
    }
    let command = InboxCommand::Read {
        group_id: request.group_id,
        observed_version: request.observed_group_version,
    };
    let answer = run(&state, session.actor, key, command).await?;
    let (Some(group_version), Some(unread)) =
        (answer["group_version"].as_i64(), answer["unread"].as_bool())
    else {
        return Err(ApiError::DependencyUnavailable);
    };
    Ok(Wired(ReadAnswer {
        group_id: request.group_id,
        group_version,
        is_read: !unread,
    })
    .into_response())
}

async fn mark_all_read(
    State(state): State<AppState>,
    NotificationSession(session): NotificationSession,
    body: Result<WireBody<SnapshotRequest>, WireBodyRejection>,
) -> Result<Response, ApiError> {
    let WireBody(request) = body.map_err(WireBodyRejection::into_api)?;
    let key = command_key(&request.command_key)?;
    let up_to = open_snapshot(&session, &request.up_to_snapshot)
        .ok_or_else(|| token_refused("up_to_snapshot"))?;
    let answer = run(
        &state,
        session.actor,
        key,
        InboxCommand::MarkAllRead { up_to },
    )
    .await?;
    Ok(Wired(MarkAllReadAnswer {
        up_to_snapshot: answered_snapshot(&session, &answer, "up_to_snapshot")?,
        groups_marked: answer["groups_marked"]
            .as_i64()
            .ok_or(ApiError::DependencyUnavailable)?,
    })
    .into_response())
}

// ---------------------------------------------------------------------------------------------
// Private decision details (P-12A).

fn version(raw: &str) -> Result<i64, ApiError> {
    raw.parse::<i64>()
        .ok()
        .filter(|v| *v >= 1)
        .ok_or(ApiError::NotFound)
}

async fn work_decision(
    State(state): State<AppState>,
    NotificationSession(session): NotificationSession,
    Path((work, revision, decision_version)): Path<(String, String, String)>,
) -> Result<Response, ApiError> {
    let work = WorkId::parse(&work).ok_or(ApiError::NotFound)?;
    let revision = RevisionId::parse(&revision).ok_or(ApiError::NotFound)?;
    let decision_version = version(&decision_version)?;
    let detail = state
        .vink
        .store()
        .work_decision_detail(session.actor, work, revision, decision_version)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Wired(WorkDecisionView {
        work,
        revision,
        decision_version,
        detail,
    })
    .into_response())
}

struct WorkDecisionView {
    work: WorkId,
    revision: RevisionId,
    decision_version: i64,
    detail: WorkDecisionDetail,
}

impl WorkDecisionView {
    fn json(&self) -> Value {
        work_decision_json(
            self.work,
            self.revision,
            self.decision_version,
            &self.detail,
        )
    }
}

impl ToProto for WorkDecisionView {
    type Proto = pb::WorkDecisionDetail;
    fn to_proto(&self) -> Self::Proto {
        let detail = &self.detail;
        pb::WorkDecisionDetail {
            work_id: id(self.work.as_uuid()),
            work_title: detail.title.clone(),
            revision_id: id(self.revision.as_uuid()),
            decision_version: self.decision_version,
            outcome: detail.outcome.to_owned(),
            action_required: detail.action_required,
            reason: Some(pb::DecisionReason {
                code: detail.reason_code.clone(),
                message: detail.reason_message.clone(),
            }),
            can_appeal: detail.can_appeal,
            is_current: detail.is_current,
            decided_at_rfc3339: rfc3339(detail.decided_at),
            appeal: detail
                .appeal
                .map(|(appeal_id, original)| pb::DecisionAppeal {
                    id: id(appeal_id),
                    original_decision_version: original,
                }),
        }
    }
}

fn work_decision_json(
    work: WorkId,
    revision: RevisionId,
    decision_version: i64,
    detail: &WorkDecisionDetail,
) -> Value {
    let mut body = json!({
        "kind": "work_moderation_decision",
        "work_id": work.as_uuid(),
        "work_title": detail.title,
        "revision_id": revision.as_uuid(),
        "decision_version": decision_version,
        "outcome": detail.outcome,
        "action_required": detail.action_required,
        "reason": { "code": detail.reason_code, "message": detail.reason_message },
        "can_appeal": detail.can_appeal,
        "is_current": detail.is_current,
        "decided_at": rfc3339(detail.decided_at),
    });
    if let Some((appeal_id, original_version)) = detail.appeal {
        body["appeal"] = json!({ "id": appeal_id, "original_decision_version": original_version });
    }
    body
}

async fn comment_decision(
    State(state): State<AppState>,
    NotificationSession(session): NotificationSession,
    Path((comment, moderation_version)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    let comment = CommentId::parse(&comment).ok_or(ApiError::NotFound)?;
    let moderation_version = version(&moderation_version)?;
    let detail = state
        .vink
        .store()
        .comment_decision_detail(session.actor, comment, moderation_version)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Wired(CommentDecisionView {
        comment,
        moderation_version,
        detail,
    })
    .into_response())
}

struct CommentDecisionView {
    comment: CommentId,
    moderation_version: i64,
    detail: CommentDecisionDetail,
}

impl CommentDecisionView {
    fn json(&self) -> Value {
        comment_decision_json(self.comment, self.moderation_version, &self.detail)
    }
}

impl ToProto for CommentDecisionView {
    type Proto = pb::CommentDecisionDetail;
    fn to_proto(&self) -> Self::Proto {
        let detail = &self.detail;
        let body_format = detail.body_format.map(|format| {
            serde_json::to_value(format)
                .ok()
                .and_then(|value| value.as_str().map(str::to_owned))
                .unwrap_or_default()
        });
        pb::CommentDecisionDetail {
            work_id: id(detail.work.as_uuid()),
            work_title: detail.work_title.clone(),
            comment_id: id(self.comment.as_uuid()),
            moderation_version: self.moderation_version,
            outcome: detail.outcome.to_owned(),
            action_required: false,
            comment_body: detail.comment_body.clone(),
            body_format,
            reason: Some(pb::DecisionReason {
                code: None,
                message: detail.reason_message.clone(),
            }),
            is_current: detail.is_current,
            decided_at_rfc3339: rfc3339(detail.decided_at),
        }
    }
}

#[cfg(test)]
fn fresh_count(count: i64, lower_bound: bool, snapshot: String) -> Value {
    CountView::Fresh {
        count,
        lower_bound,
        snapshot,
    }
    .json()
}

#[cfg(test)]
fn stale_count(known: Known, snapshot: String, age: Duration) -> Value {
    CountView::Stale {
        known,
        snapshot,
        age,
    }
    .json()
}

serialize_as_json!(
    InboxPageView,
    CountView,
    WorkDecisionView,
    CommentDecisionView
);

fn comment_decision_json(
    comment: CommentId,
    moderation_version: i64,
    detail: &CommentDecisionDetail,
) -> Value {
    json!({
        "kind": "comment_moderation_decision",
        "work_id": detail.work.as_uuid(),
        "work_title": detail.work_title,
        "comment_id": comment.as_uuid(),
        "moderation_version": moderation_version,
        "outcome": detail.outcome,
        "action_required": false,
        "comment_body": detail.comment_body,
        "body_format": detail.body_format,
        "reason": { "code": Value::Null, "message": detail.reason_message },
        "is_current": detail.is_current,
        "decided_at": rfc3339(detail.decided_at),
    })
}

// ---------------------------------------------------------------------------------------------
// Public Thấm list (P-08 R3).

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct EndorserQuery {
    limit: Option<i64>,
    cursor: Option<String>,
}

#[derive(serde::Serialize)]
struct EndorserItem {
    author: AuthorProjection,
}

#[derive(serde::Serialize)]
struct EndorserList {
    work_id: Uuid,
    revision_id: Uuid,
    total_count: i64,
    items: Vec<EndorserItem>,
    next_cursor: Option<String>,
}

impl ToProto for EndorserList {
    type Proto = pb::EndorserList;
    fn to_proto(&self) -> Self::Proto {
        pb::EndorserList {
            work_id: id(self.work_id),
            revision_id: id(self.revision_id),
            total_count: self.total_count,
            items: self
                .items
                .iter()
                .map(|item| pb::Endorser {
                    author: Some((&item.author).into()),
                })
                .collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

/// `e1.<revision>.<position>`: public and not secret, but bound to its revision so a cursor of
/// an older revision is told apart (`409 revision_changed`) from a malformed one.
fn endorser_cursor(revision: RevisionId, position: Uuid) -> String {
    format!("e1.{}.{}", revision.as_uuid().simple(), position.simple())
}

fn open_endorser_cursor(token: &str) -> Option<(Uuid, Uuid)> {
    let (revision, position) = token.strip_prefix("e1.")?.split_once('.')?;
    let parse = |raw: &str| {
        let id = Uuid::try_parse(raw).ok()?;
        (id.simple().to_string() == raw).then_some(id)
    };
    Some((parse(revision)?, parse(position)?))
}

async fn endorsers(
    State(state): State<AppState>,
    Path((work, revision)): Path<(String, String)>,
    query: Result<Query<EndorserQuery>, QueryRejection>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let work = WorkId::parse(&work).ok_or(ApiError::NotFound)?;
    let revision = RevisionId::parse(&revision).ok_or(ApiError::NotFound)?;
    let query = query
        .map(|Query(query)| query)
        .map_err(|rejection| ApiError::Validation {
            field: "query",
            message: rejection.body_text(),
        })?;
    let limit = query.limit.unwrap_or(i64::from(DEFAULT_PAGE));
    if !(1..=MAX_ENDORSER_PAGE).contains(&limit) {
        return Err(ApiError::Validation {
            field: "limit",
            message: format!("limit must be between 1 and {MAX_ENDORSER_PAGE}"),
        });
    }
    let after = match query.cursor.as_deref() {
        None => None,
        Some(token) => {
            let (cursor_revision, position) =
                open_endorser_cursor(token).ok_or_else(|| token_refused("cursor"))?;
            if cursor_revision != revision.as_uuid() {
                return Err(token_refused("cursor"));
            }
            Some(position)
        }
    };
    match state
        .vink
        .store()
        .public_endorsers(work, revision, after, limit)
        .await?
    {
        EndorserRead::NotFound => Err(ApiError::NotFound),
        EndorserRead::RevisionChanged(published) => Err(ApiError::RevisionChanged { published }),
        EndorserRead::Page(page) => conditional::respond_wired(
            &headers,
            &EndorserList {
                work_id: work.as_uuid(),
                revision_id: revision.as_uuid(),
                total_count: page.total_count,
                items: page
                    .items
                    .iter()
                    .map(|author| EndorserItem {
                        author: AuthorProjection::from(author),
                    })
                    .collect(),
                next_cursor: page
                    .next
                    .map(|position| endorser_cursor(revision, position)),
            },
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(actor: u128, key: u8) -> PrivateSession {
        PrivateSession {
            actor: PrincipalId::from_uuid(Uuid::from_u128(actor)),
            digest: [key; 32],
        }
    }

    fn fixture_item(fixture: &Value) -> ItemView {
        use crate::application::handle::AuthorRef;
        use crate::domain::notification_inbox::Excerpt;
        use time::format_description::well_known::Rfc3339;

        let expected = &fixture["response"]["items"][0];
        let uuid = |key: &str| Uuid::parse_str(expected["target"][key].as_str().unwrap()).unwrap();
        let at =
            |key: &str| OffsetDateTime::parse(expected[key].as_str().unwrap(), &Rfc3339).unwrap();
        let (linked, unavailable) = (
            PrincipalId::from_uuid(Uuid::from_u128(1)),
            PrincipalId::from_uuid(Uuid::from_u128(2)),
        );
        let (work, comment) = (
            WorkId::from_uuid(uuid("work_id")),
            CommentId::from_uuid(uuid("comment_id")),
        );
        let group = WireGroup {
            group_id: Uuid::parse_str(expected["group_id"].as_str().unwrap()).unwrap(),
            event_type: "comment.root.approved".into(),
            target: json!({"kind": "work_comment_thread", "work_id": work.to_string(),
                           "comment_id": comment.to_string(), "moderation_version": 2}),
            group_version: 12,
            signal_version: 12,
            unread: true,
            unseen: true,
            actor_count: 2,
            item_count: 0,
            actors_preview: vec![linked.as_uuid(), unavailable.as_uuid()],
            contributions: None,
            action_required: false,
            publication_epoch: Some(1),
            created_at: at("created_at"),
            last_signal_at: at("updated_at"),
            expires_at: at("expires_at"),
        };
        let shown = Shown {
            target: InboxTarget::CommentThread {
                work,
                comment,
                moderation_version: 2,
            },
            work_title: Some("Chiều qua bến cũ".into()),
            actors_preview: vec![linked, unavailable],
            actor_count: 2,
            item_count: 0,
            excerpt: Excerpt::of("Câu thơ thứ hai làm tôi nhớ bến sông quê"),
            outcome: None,
        };
        let identities = HashMap::from([(
            linked,
            AuthorAttribution::Linked(AuthorRef::new("Minh Khôi".into(), "minh-khoi-08".into())),
        )]);
        item_view(&group, GroupKind::RootApproved, &shown, &identities)
    }

    fn gateway_fixture() -> Value {
        serde_json::from_str(include_str!(
            "../../contracts/http/v1/fixtures/notifications-gateway.json"
        ))
        .unwrap()
    }

    /// Epic #884 PR 03: the Protobuf fixtures carry the same item, page, ACK and decision values.
    #[test]
    fn gateway_protobuf_fixtures_carry_the_json_values() {
        use crate::domain::ids::RevisionId;
        use crate::http::proto_fixtures::{assert_pb, request};
        use time::macros::datetime;

        let fixture = gateway_fixture();
        let response = &fixture["response"];
        let page = InboxPageView {
            inbox_snapshot: response["inbox_snapshot"].as_str().unwrap().into(),
            items: vec![fixture_item(&fixture)],
            next_cursor: response["next_cursor"].as_str().map(str::to_owned),
            continuation_reason: Some("more_items"),
        };
        assert_eq!(page.json(), *response);
        assert_pb("notifications.inbox.page.pb", &page);

        let snapshot = response["inbox_snapshot"].as_str().unwrap().to_owned();
        let fresh = CountView::Fresh {
            count: 3,
            lower_bound: false,
            snapshot: snapshot.clone(),
        };
        assert_eq!(fresh.json()["freshness"]["status"], "fresh");
        assert_pb("notifications.count.fresh.pb", &fresh);
        assert_pb(
            "notifications.count.stale.pb",
            &CountView::Stale {
                known: Known {
                    count: 3,
                    lower_bound: true,
                    snapshot: 45,
                    at: Instant::now(),
                },
                snapshot: snapshot.clone(),
                age: Duration::from_secs(35),
            },
        );

        let requests = &fixture["requests"];
        let seen: SnapshotRequest = request(
            "notifications.seen.request.pb",
            pb::SnapshotCommandRequest {
                command_key: requests["seen"]["command_key"].as_str().map(str::to_owned),
                up_to_snapshot: requests["seen"]["up_to_snapshot"]
                    .as_str()
                    .map(str::to_owned),
            },
        );
        let json: SnapshotRequest = serde_json::from_value(requests["seen"].clone()).unwrap();
        assert_eq!(
            (seen.command_key, seen.up_to_snapshot),
            (json.command_key, json.up_to_snapshot)
        );
        let read: ReadRequest = request(
            "notifications.read.request.pb",
            pb::ReadCommandRequest {
                command_key: requests["read"]["command_key"].as_str().map(str::to_owned),
                group_id: requests["read"]["group_id"].as_str().map(str::to_owned),
                observed_group_version: requests["read"]["observed_group_version"].as_i64(),
            },
        );
        let json: ReadRequest = serde_json::from_value(requests["read"].clone()).unwrap();
        assert_eq!(
            (read.command_key, read.group_id, read.observed_group_version),
            (json.command_key, json.group_id, json.observed_group_version)
        );
        assert!(
            ReadRequest::from_proto(pb::ReadCommandRequest {
                observed_group_version: None,
                ..pb::ReadCommandRequest::default()
            })
            .is_err()
        );

        assert_pb(
            "notifications.seen.response.pb",
            &SeenAnswer {
                seen_snapshot: snapshot.clone(),
            },
        );
        let read_answer = ReadAnswer {
            group_id: read.group_id,
            group_version: 13,
            is_read: true,
        };
        assert_eq!(
            serde_json::to_value(&read_answer).unwrap(),
            json!({ "group_id": read.group_id, "group_version": 13, "is_read": true })
        );
        assert_pb("notifications.read.response.pb", &read_answer);
        assert_pb(
            "notifications.mark_all_read.response.pb",
            &MarkAllReadAnswer {
                up_to_snapshot: snapshot,
                groups_marked: 4,
            },
        );

        let work = WorkId::parse("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa").unwrap();
        let revision = RevisionId::parse("cccccccc-cccc-4ccc-8ccc-cccccccccccc").unwrap();
        let decision = WorkDecisionView {
            work,
            revision,
            decision_version: 3,
            detail: WorkDecisionDetail {
                title: "Mùa gió chướng".into(),
                outcome: "rejected",
                action_required: true,
                reason_code: Some("safety_policy".into()),
                reason_message: Some("Nội dung vi phạm chính sách.".into()),
                can_appeal: true,
                appeal: None,
                is_current: true,
                decided_at: datetime!(2026-11-20 02:05 UTC),
            },
        };
        assert_eq!(decision.json()["kind"], "work_moderation_decision");
        assert_pb("notifications.work_decision.pb", &decision);
        let comment = CommentDecisionView {
            comment: CommentId::parse("bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb").unwrap(),
            moderation_version: 2,
            detail: CommentDecisionDetail {
                work,
                work_title: None,
                outcome: "removed",
                reason_message: Some("Bình luận công kích cá nhân.".into()),
                comment_body: None,
                body_format: None,
                is_current: true,
                decided_at: datetime!(2026-11-20 02:12 UTC),
            },
        };
        assert_eq!(comment.json()["reason"]["code"], Value::Null);
        assert_pb("notifications.comment_decision.pb", &comment);
        assert_pb(
            "notifications.endorsers.pb",
            &EndorserList {
                work_id: work.as_uuid(),
                revision_id: revision.as_uuid(),
                total_count: 2,
                items: vec![EndorserItem {
                    author: AuthorProjection::Linked(crate::application::handle::AuthorRef::new(
                        "Minh Khôi".into(),
                        "minh-khoi-08".into(),
                    )),
                }],
                next_cursor: Some(endorser_cursor(revision, Uuid::from_u128(9))),
            },
        );
    }

    /// #348 AC-06: the Web-independent fixture is exactly what the Gateway serializes and accepts:
    /// an inbox item field by field, the Seen/Read request bodies, and the token shapes.
    #[test]
    fn the_gateway_fixture_is_what_the_runtime_serializes() {
        let fixture = gateway_fixture();
        let expected = &fixture["response"]["items"][0];
        let item = fixture_item(&fixture);
        assert_eq!(item.json(), *expected);
        let group = &item;

        // Request bodies deserialize with the runtime's strict types.
        let seen: SnapshotRequest =
            serde_json::from_value(fixture["requests"]["seen"].clone()).unwrap();
        assert_eq!(seen.up_to_snapshot, fixture["response"]["inbox_snapshot"]);
        let read: ReadRequest =
            serde_json::from_value(fixture["requests"]["read"].clone()).unwrap();
        assert_eq!(
            (read.group_id, read.observed_group_version),
            (group.group_id, 12)
        );

        // Token shapes: `s1.<seq>.<32 hex>` and `n1.<seq>.<group hex>.<32 hex>`, like the fixture.
        let session = session(7, 3);
        let shape = |token: &str| {
            token
                .split('.')
                .map(|part| (part.len(), part.bytes().all(|b| b.is_ascii_hexdigit())))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            shape(&snapshot_token(&session, 45)),
            shape(fixture["response"]["inbox_snapshot"].as_str().unwrap())
        );
        assert_eq!(
            shape(&cursor_token(&session, 40, group.group_id)),
            shape(fixture["response"]["next_cursor"].as_str().unwrap())
        );
        assert_eq!(fixture["response"]["continuation_reason"], "more_items");
    }

    #[test]
    fn snapshot_and_cursor_tokens_belong_to_one_session_and_principal() {
        let a = session(1, 7);
        let token = snapshot_token(&a, 42);
        assert_eq!(open_snapshot(&a, &token), Some(42));
        // Another session of the same principal, another principal, another purpose: refused.
        assert_eq!(open_snapshot(&session(1, 8), &token), None);
        assert_eq!(open_snapshot(&session(2, 7), &token), None);
        assert_eq!(open_snapshot(&a, &token.replace("s1.42", "s1.43")), None);
        let group = Uuid::from_u128(0x019a_9b20_1111_7000_8000_0000_0000_0002);
        let cursor = cursor_token(&a, 41, group);
        assert_eq!(
            open_cursor(&a, &cursor).as_deref(),
            Some("c41.019a9b20-1111-7000-8000-000000000002")
        );
        assert_eq!(open_cursor(&session(2, 7), &cursor), None);
        assert_eq!(open_snapshot(&a, &cursor), None);
        for bad in ["", "s42", "c41.x", "n1.41", "s1.42.zz"] {
            assert_eq!(open_snapshot(&a, bad), None, "{bad}");
            assert_eq!(open_cursor(&a, bad), None, "{bad}");
        }
    }

    #[test]
    fn endorser_cursors_name_their_revision() {
        let revision = RevisionId::from_uuid(Uuid::from_u128(5));
        let position = Uuid::from_u128(9);
        let token = endorser_cursor(revision, position);
        assert_eq!(
            open_endorser_cursor(&token),
            Some((revision.as_uuid(), position))
        );
        assert_eq!(open_endorser_cursor("e1.x.y"), None);
    }

    #[test]
    fn a_stale_count_is_served_only_within_its_bound() {
        let cache = BadgeCache::default();
        let viewer = PrincipalId::from_uuid(Uuid::from_u128(3));
        assert!(cache.recall(viewer).is_none());
        cache.remember(
            viewer,
            Known {
                count: 4,
                lower_bound: false,
                snapshot: 9,
                at: Instant::now(),
            },
        );
        assert_eq!(cache.recall(viewer).map(|k| k.count), Some(4));
        cache.remember(
            viewer,
            Known {
                count: 4,
                lower_bound: false,
                snapshot: 9,
                at: Instant::now()
                    .checked_sub(MAX_STALENESS + Duration::from_secs(1))
                    .unwrap_or_else(Instant::now),
            },
        );
        assert!(
            cache.recall(viewer).is_none(),
            "older than the bound: 503, never a number"
        );
    }
}

#[cfg(test)]
pub(super) mod examples;
