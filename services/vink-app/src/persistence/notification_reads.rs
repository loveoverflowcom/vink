//! App-side reads of the Notifications Gateway (#348): the batch facts that decide what a viewer
//! may see of inbox groups (T-06 CHOICE-20 A), the private decision details of P-12A and the
//! public Thấm list of P-08 R3. Every read is one REPEATABLE READ snapshot with a fixed number of
//! statements, whatever the number of groups (no N+1).

use std::collections::HashMap;

use sqlx::{PgConnection, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use super::PgStore;
use super::discussion::read_snapshot;
use super::postgres::classify;
use crate::application::ports::StoreError;
use crate::application::profile::{AuthorAttribution, AvatarRef};
use crate::domain::ids::{CommentId, PrincipalId, RevisionId, WorkId};
use crate::domain::moderation::appeal::AppealVerdict;
use crate::domain::notification_inbox::{CommentFacts, ReadFacts, Readable, WorkFacts};

/// Largest page of the public Thấm list.
pub const MAX_ENDORSER_PAGE: i64 = 50;

/// A page of the people currently Thấm-ing a public revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndorserPage {
    pub total_count: i64,
    pub items: Vec<AuthorAttribution>,
    /// The opaque position after the last item, when more members follow.
    pub next: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndorserRead {
    Page(EndorserPage),
    /// No public revision, or a first page asked for a revision that is not the public one.
    NotFound,
    /// A continued cursor whose revision is no longer the public one.
    RevisionChanged(RevisionId),
}

/// The private detail of a work decision for its owner (P-12A, P-11a/b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkDecisionDetail {
    pub title: String,
    pub outcome: &'static str,
    pub action_required: bool,
    pub reason_code: Option<String>,
    pub reason_message: Option<String>,
    pub can_appeal: bool,
    pub appeal: Option<(Uuid, i64)>,
    /// Whether this decision is still the revision's current one (a later one reversed it).
    pub is_current: bool,
    pub decided_at: OffsetDateTime,
}

/// Who made a work decision, as its author may know them (MOD-04). Only a Moderator is named, by
/// their current public profile; a bot or an Admin is a source without an identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkDecisionSource {
    Bot,
    /// `None` once the Moderator has no public profile left.
    Moderator(Option<WorkDecisionReviewer>),
    Admin,
}

/// The public face of the deciding Moderator: no principal ID, handle or profile link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkDecisionReviewer {
    pub pen_name: String,
    pub avatar: Option<AvatarRef>,
}

/// The revision/version identity of one item in the author's decision history.
pub struct VersionedWorkDecision {
    pub reason_kind: Option<crate::domain::moderation::WorkRejectionKind>,
    pub revision_id: Uuid,
    pub decision_version: i64,
    /// `None` when the stored provenance names no known source (`legacy_bootstrap`).
    pub source: Option<WorkDecisionSource>,
    pub detail: WorkDecisionDetail,
}

fn work_decision_query(
    viewer: PrincipalId,
    work: WorkId,
    revision: Option<RevisionId>,
    decision_version: Option<i64>,
) -> sqlx::query::Query<'static, sqlx::Postgres, sqlx::postgres::PgArguments> {
    sqlx::query(
            "SELECT h.revision_id, h.decision_version, h.moderation, h.provenance_kind, h.policy_reason_code, h.evaluator_message, h.reason, h.reason_kind, h.created_at,
                    r.title, a.id AS resolved_appeal, a.decision_version AS original_decision_version,
                    reviewer.display_name, reviewer.handle, reviewer.retired, reviewer.avatar_id,
                    (m.decision_version = h.decision_version) AS is_current,
                    (author.kind = 'member' AND m.decision_version = h.decision_version AND m.moderation = 'rejected'
                     AND m.provenance_kind IN ('ai_rejected', 'moderator')
                     AND wp.audience = 'public' AND wp.lifecycle = 'active'
                     AND NOT EXISTS (
                         SELECT 1 FROM work_appeals filed WHERE filed.work_id = h.work_id
                           AND filed.revision_id = h.revision_id AND filed.decision_version = h.decision_version
                     )) AS can_appeal
             FROM work_revision_decision_history h
             JOIN works w ON w.id = h.work_id AND w.owner_id = $4
             JOIN principals author ON author.id = w.owner_id
             JOIN revisions r ON r.work_id = h.work_id AND r.id = h.revision_id
             JOIN work_revision_moderation m
               ON m.work_id = h.work_id AND m.revision_id = h.revision_id
             LEFT JOIN work_publications wp ON wp.work_id = h.work_id
             LEFT JOIN work_appeals a ON a.id = h.appeal_id AND a.work_id = h.work_id
               AND a.revision_id = h.revision_id AND a.resulting_decision_version = h.decision_version
             LEFT JOIN public_author_attribution reviewer
               ON author.kind = 'member' AND h.provenance_kind = 'moderator' AND reviewer.id = h.actor_id
             WHERE h.work_id = $1 AND ($2::uuid IS NULL OR h.revision_id = $2)
               AND ($3::bigint IS NULL OR h.decision_version = $3)
               AND wp.lifecycle = 'active'
               AND NOT EXISTS (SELECT 1 FROM account_deletions a WHERE a.principal_id = w.owner_id)
               AND h.moderation IN ('approved', 'rejected')
             ORDER BY h.revision_id, h.decision_version DESC",
    )
    .bind(work.as_uuid())
    .bind(revision.map(|id| id.as_uuid()))
    .bind(decision_version)
    .bind(viewer.as_uuid())
}

fn work_decision_from_row(row: &sqlx::postgres::PgRow) -> Result<WorkDecisionDetail, StoreError> {
    let moderation: String = row.try_get("moderation").map_err(classify)?;
    let provenance: String = row.try_get("provenance_kind").map_err(classify)?;
    let rejected = moderation == "rejected";
    // Only the private explanation of this exact historical conclusion, without the reviewer.
    let (reason_code, reason_message) = match provenance.as_str() {
        "ai_approved" => (None, row.try_get("evaluator_message").map_err(classify)?),
        "ai_rejected" => (
            row.try_get("policy_reason_code").map_err(classify)?,
            row.try_get("evaluator_message").map_err(classify)?,
        ),
        "admin" | "moderator" => (None, row.try_get("reason").map_err(classify)?),
        _ => (None, None),
    };
    let appeal_id: Option<Uuid> = row.try_get("resolved_appeal").map_err(classify)?;
    let original_version: Option<i64> =
        row.try_get("original_decision_version").map_err(classify)?;
    Ok(WorkDecisionDetail {
        title: row.try_get("title").map_err(classify)?,
        outcome: if rejected { "rejected" } else { "approved" },
        action_required: rejected && appeal_id.is_none(),
        appeal: appeal_id.zip(original_version),
        reason_code,
        reason_message,
        can_appeal: row
            .try_get::<Option<bool>, _>("can_appeal")
            .map_err(classify)?
            .unwrap_or(false),
        is_current: row.try_get("is_current").map_err(classify)?,
        decided_at: row.try_get("created_at").map_err(classify)?,
    })
}

/// The decision's source from its stored provenance. The reviewer comes from the current public
/// attribution, so a renamed Moderator shows the new name and a deleted one shows none.
fn work_decision_source(
    row: &sqlx::postgres::PgRow,
) -> Result<Option<WorkDecisionSource>, StoreError> {
    let provenance: String = row.try_get("provenance_kind").map_err(classify)?;
    Ok(match provenance.as_str() {
        "ai_approved" | "ai_rejected" => Some(WorkDecisionSource::Bot),
        "admin" => Some(WorkDecisionSource::Admin),
        "moderator" => Some(WorkDecisionSource::Moderator(
            match attribution(row).map_err(classify)? {
                AuthorAttribution::Linked(author) => Some(WorkDecisionReviewer {
                    pen_name: author.pen_name,
                    avatar: author.avatar.map(|avatar| *avatar),
                }),
                AuthorAttribution::Deleted | AuthorAttribution::Unavailable { .. } => None,
            },
        )),
        _ => None,
    })
}

/// The same author-visible projection as the notification detail, using the caller's snapshot,
/// plus who decided. The notification detail never carries that source.
pub(super) async fn author_work_decisions(
    conn: &mut PgConnection,
    viewer: PrincipalId,
    work: WorkId,
) -> Result<Vec<VersionedWorkDecision>, StoreError> {
    work_decision_query(viewer, work, None, None)
        .fetch_all(conn)
        .await
        .map_err(classify)?
        .iter()
        .map(|row| {
            Ok(VersionedWorkDecision {
                reason_kind: row
                    .try_get::<Option<String>, _>("reason_kind")
                    .map_err(classify)?
                    .as_deref()
                    .map(|raw| {
                        crate::domain::moderation::WorkRejectionKind::parse(raw)
                            .ok_or_else(|| super::postgres::integrity("stored rejection kind", raw))
                    })
                    .transpose()?,
                revision_id: row.try_get("revision_id").map_err(classify)?,
                decision_version: row.try_get("decision_version").map_err(classify)?,
                source: work_decision_source(row)?,
                detail: work_decision_from_row(row)?,
            })
        })
        .collect()
}

/// The private detail of an adverse comment decision for its writer (P-12A).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentDecisionDetail {
    pub work: WorkId,
    pub work_title: Option<String>,
    pub outcome: &'static str,
    pub reason_message: Option<String>,
    /// The writer's own text while it is still present; `None` once removed (never restored).
    pub comment_body: Option<String>,
    pub body_format: Option<crate::domain::discussion::body::CommentFormat>,
    pub is_current: bool,
    pub decided_at: OffsetDateTime,
}

fn attribution(row: &sqlx::postgres::PgRow) -> Result<AuthorAttribution, sqlx::Error> {
    let name: Option<String> = row.try_get("display_name")?;
    let handle: Option<String> = row.try_get("handle")?;
    let retired: Option<bool> = row.try_get("retired")?;
    let avatar_id: Option<String> = row.try_get("avatar_id")?;
    Ok(match name {
        Some(name) => AuthorAttribution::project_with_avatar(
            name,
            handle,
            retired.unwrap_or(false),
            avatar_id.as_deref(),
        ),
        // No public profile row at all: a neutral label, never an identifier.
        None => AuthorAttribution::Unavailable {
            label: UNAVAILABLE_LABEL.into(),
            account_kind: None,
        },
    })
}

/// Label of a reader whose public identity cannot be shown (contract example 5).
pub const UNAVAILABLE_LABEL: &str = "Người đọc Vink";

impl PgStore {
    /// Active standing revision used to fence grants even after a suspension is lifted.
    pub async fn notification_push_standing(
        &self,
        principal: PrincipalId,
    ) -> Result<Option<i64>, StoreError> {
        sqlx::query_scalar(
            "SELECT (SELECT count(*) + count(lifted_at)
                     FROM principal_suspensions WHERE principal_id = $1)
             FROM principals WHERE id = $1
               AND NOT EXISTS (SELECT FROM principal_suspensions
                               WHERE principal_id = $1 AND lifted_at IS NULL)
               AND NOT EXISTS (SELECT FROM account_deletions WHERE principal_id = $1)",
        )
        .bind(principal.as_uuid())
        .fetch_optional(self.pool())
        .await
        .map_err(classify)
    }

    /// Everything the candidates of one inbox batch need, in one snapshot: works (owner, readable
    /// revision, epoch, title), comments (visibility and, only when public on a readable work,
    /// body), owner-only revision titles of decisions, and public identities of actors.
    pub async fn notification_facts(
        &self,
        viewer: PrincipalId,
        works: &[WorkId],
        comments: &[CommentId],
        work_decisions: &[(WorkId, RevisionId, i64)],
        comment_decisions: &[(CommentId, i64)],
        actors: &[PrincipalId],
    ) -> Result<(ReadFacts, HashMap<PrincipalId, AuthorAttribution>), StoreError> {
        let mut facts = ReadFacts::default();
        let mut identities = HashMap::new();
        let mut tx = read_snapshot(self.pool()).await?;
        if !works.is_empty() {
            let ids: Vec<Uuid> = works.iter().map(|w| w.as_uuid()).collect();
            let rows = sqlx::query(
                "SELECT w.id, w.owner_id, p.revision_id, r.title,
                        COALESCE(wp.public_epoch, 0) AS public_epoch
                 FROM works w
                 LEFT JOIN readable_work_publications p ON p.work_id = w.id
                 LEFT JOIN revisions r ON r.work_id = p.work_id AND r.id = p.revision_id
                 LEFT JOIN work_publications wp ON wp.work_id = w.id
                 WHERE w.id = ANY($1)",
            )
            .bind(&ids)
            .fetch_all(&mut *tx)
            .await
            .map_err(classify)?;
            for row in rows {
                let revision: Option<Uuid> = row.try_get("revision_id").map_err(classify)?;
                let title: Option<String> = row.try_get("title").map_err(classify)?;
                let readable = match (revision, title) {
                    (Some(revision), Some(title)) => Some(Readable {
                        revision: RevisionId::from_uuid(revision),
                        epoch: row.try_get("public_epoch").map_err(classify)?,
                        title,
                    }),
                    _ => None,
                };
                facts.works.insert(
                    WorkId::from_uuid(row.try_get("id").map_err(classify)?),
                    WorkFacts {
                        owner: PrincipalId::from_uuid(row.try_get("owner_id").map_err(classify)?),
                        readable,
                    },
                );
            }
        }
        if !comments.is_empty() {
            let ids: Vec<Uuid> = comments.iter().map(|c| c.as_uuid()).collect();
            let rows = sqlx::query(
                "SELECT c.id, t.work_id, c.author_id, c.moderation_version, c.body_format,
                        (c.review = 'approved' AND c.removal IS NULL) AS public,
                        CASE WHEN c.review = 'approved' AND c.removal IS NULL
                                  AND EXISTS (SELECT 1 FROM readable_work_publications p
                                              WHERE p.work_id = t.work_id)
                             THEN c.body END AS body
                 FROM comments c JOIN discussion_threads t ON t.id = c.thread_id
                 WHERE c.id = ANY($1)",
            )
            .bind(&ids)
            .fetch_all(&mut *tx)
            .await
            .map_err(classify)?;
            for row in rows {
                let format = super::discussion::stored_format(
                    row.try_get("body_format").map_err(classify)?,
                )?;
                let source: Option<String> = row.try_get("body").map_err(classify)?;
                facts.comments.insert(
                    CommentId::from_uuid(row.try_get("id").map_err(classify)?),
                    CommentFacts {
                        work: WorkId::from_uuid(row.try_get("work_id").map_err(classify)?),
                        author: PrincipalId::from_uuid(row.try_get("author_id").map_err(classify)?),
                        public: row.try_get("public").map_err(classify)?,
                        moderation_version: row.try_get("moderation_version").map_err(classify)?,
                        body: source.map(|text| format.visible_text(&text)),
                    },
                );
            }
        }
        if !work_decisions.is_empty() {
            let work_ids: Vec<_> = work_decisions.iter().map(|(w, _, _)| w.as_uuid()).collect();
            let revision_ids: Vec<_> = work_decisions.iter().map(|(_, r, _)| r.as_uuid()).collect();
            let versions: Vec<_> = work_decisions
                .iter()
                .map(|(_, _, version)| *version)
                .collect();
            let rows = sqlx::query(
                "SELECT r.id, r.title, r.created_at, wanted.decision_version, a.state AS appeal_state
                 FROM unnest($1::uuid[], $2::uuid[], $3::bigint[]) AS wanted(work_id, revision_id, decision_version)
                 JOIN revisions r ON r.work_id = wanted.work_id AND r.id = wanted.revision_id
                 JOIN works w ON w.id = r.work_id AND w.owner_id = $4
                 LEFT JOIN work_revision_decision_history h ON h.work_id = wanted.work_id
                   AND h.revision_id = wanted.revision_id AND h.decision_version = wanted.decision_version
                 LEFT JOIN work_appeals a ON a.id = h.appeal_id AND a.work_id = h.work_id
                   AND a.revision_id = h.revision_id AND a.resulting_decision_version = h.decision_version
                 WHERE NOT EXISTS (SELECT 1 FROM work_publications p
                                    WHERE p.work_id = w.id AND p.lifecycle <> 'active')
                   AND NOT EXISTS (SELECT 1 FROM account_deletions a WHERE a.principal_id = w.owner_id)",
            )
            .bind(&work_ids)
            .bind(&revision_ids)
            .bind(&versions)
            .bind(viewer.as_uuid())
            .fetch_all(&mut *tx)
            .await
            .map_err(classify)?;
            for row in rows {
                let revision = RevisionId::from_uuid(row.try_get("id").map_err(classify)?);
                facts
                    .revision_titles
                    .insert(revision, row.try_get("title").map_err(classify)?);
                facts
                    .revision_dates
                    .insert(revision, row.try_get("created_at").map_err(classify)?);
                let resolution = match row
                    .try_get::<Option<&str>, _>("appeal_state")
                    .map_err(classify)?
                {
                    Some("upheld") => Some(AppealVerdict::Uphold),
                    Some("reversed") => Some(AppealVerdict::Reverse),
                    _ => None,
                };
                if let Some(resolution) = resolution {
                    let version = row.try_get("decision_version").map_err(classify)?;
                    facts
                        .appeal_resolutions
                        .insert((revision, version), resolution);
                }
            }
        }
        if !comment_decisions.is_empty() {
            let (comment_ids, versions): (Vec<Uuid>, Vec<i64>) = comment_decisions
                .iter()
                .map(|(c, v)| (c.as_uuid(), *v))
                .unzip();
            let rows = sqlx::query(
                "SELECT d.comment_id, d.version, d.action
                 FROM unnest($1::uuid[], $2::bigint[]) AS wanted(comment_id, version)
                 JOIN comment_moderation_decisions d
                   ON d.comment_id = wanted.comment_id AND d.version = wanted.version
                 JOIN comments c ON c.id = d.comment_id AND c.author_id = $3
                 WHERE d.action IN ('reject', 'remove', 'hide')",
            )
            .bind(&comment_ids)
            .bind(&versions)
            .bind(viewer.as_uuid())
            .fetch_all(&mut *tx)
            .await
            .map_err(classify)?;
            for row in rows {
                let action: String = row.try_get("action").map_err(classify)?;
                facts.comment_decisions.insert(
                    (
                        CommentId::from_uuid(row.try_get("comment_id").map_err(classify)?),
                        row.try_get("version").map_err(classify)?,
                    ),
                    action == "remove",
                );
            }
        }
        if !actors.is_empty() {
            let ids: Vec<Uuid> = actors.iter().map(|a| a.as_uuid()).collect();
            let rows = sqlx::query(
                "SELECT wanted.id, a.display_name, a.handle, a.retired, a.avatar_id
                 FROM unnest($1::uuid[]) AS wanted(id)
                 LEFT JOIN public_author_attribution a ON a.id = wanted.id",
            )
            .bind(&ids)
            .fetch_all(&mut *tx)
            .await
            .map_err(classify)?;
            for row in rows {
                identities.insert(
                    PrincipalId::from_uuid(row.try_get("id").map_err(classify)?),
                    attribution(&row).map_err(classify)?,
                );
            }
        }
        tx.commit().await.map_err(classify)?;
        Ok((facts, identities))
    }

    /// The standing fence of the Gateway's inbox commands, read at the App boundary just before
    /// the command goes to the Notification Service (whose database the App cannot lock).
    pub async fn require_active_viewer(&self, viewer: PrincipalId) -> Result<(), StoreError> {
        let mut tx = self.pool().begin().await.map_err(classify)?;
        super::principal::require_active(&mut tx, viewer).await?;
        tx.commit().await.map_err(classify)
    }

    /// The owner's private detail of one concluded decision version (notification P-12A).
    pub async fn work_decision_detail(
        &self,
        viewer: PrincipalId,
        work: WorkId,
        revision: RevisionId,
        decision_version: i64,
    ) -> Result<Option<WorkDecisionDetail>, StoreError> {
        let mut tx = read_snapshot(self.pool()).await?;
        let row = work_decision_query(viewer, work, Some(revision), Some(decision_version))
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?;
        tx.commit().await.map_err(classify)?;
        row.as_ref().map(work_decision_from_row).transpose()
    }

    /// The writer's private detail of one adverse decision on their comment; `None` for anyone
    /// else (the work's owner included) or a version that was not a rejection or removal.
    pub async fn comment_decision_detail(
        &self,
        viewer: PrincipalId,
        comment: CommentId,
        moderation_version: i64,
    ) -> Result<Option<CommentDecisionDetail>, StoreError> {
        let mut tx = read_snapshot(self.pool()).await?;
        let row = sqlx::query(
            "SELECT d.action, d.reason, d.decided_at, t.work_id,
                    (c.moderation_version = d.version) AS is_current,
                    CASE WHEN c.removal IS NULL THEN c.body END AS body, c.body_format,
                    (SELECT r.title FROM readable_work_publications p
                     JOIN revisions r ON r.work_id = p.work_id AND r.id = p.revision_id
                     WHERE p.work_id = t.work_id) AS work_title
             FROM comment_moderation_decisions d
             JOIN comments c ON c.id = d.comment_id AND c.author_id = $3
             JOIN discussion_threads t ON t.id = c.thread_id
             WHERE d.comment_id = $1 AND d.version = $2 AND d.action IN ('reject', 'remove', 'hide')",
        )
        .bind(comment.as_uuid())
        .bind(moderation_version)
        .bind(viewer.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        tx.commit().await.map_err(classify)?;
        let Some(row) = row else { return Ok(None) };
        let action: String = row.try_get("action").map_err(classify)?;
        let removed = action == "remove";
        let body: Option<String> = if removed {
            None
        } else {
            row.try_get("body").map_err(classify)?
        };
        Ok(Some(CommentDecisionDetail {
            work: WorkId::from_uuid(row.try_get("work_id").map_err(classify)?),
            work_title: row.try_get("work_title").map_err(classify)?,
            outcome: if removed { "removed" } else { "rejected" },
            reason_message: row.try_get("reason").map_err(classify)?,
            body_format: if body.is_some() {
                Some(super::discussion::stored_format(
                    row.try_get("body_format").map_err(classify)?,
                )?)
            } else {
                None
            },
            comment_body: body,
            is_current: row.try_get("is_current").map_err(classify)?,
            decided_at: row.try_get("decided_at").map_err(classify)?,
        }))
    }

    /// One page of the people currently Thấm-ing `revision`, in stable position order. The
    /// public revision is rechecked on every page; membership is Endorsement's current state,
    /// never the inbox (P-08, independent of the 180-day inbox purge).
    pub async fn public_endorsers(
        &self,
        work: WorkId,
        revision: RevisionId,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<EndorserRead, StoreError> {
        let limit = limit.clamp(1, MAX_ENDORSER_PAGE);
        let mut tx = read_snapshot(self.pool()).await?;
        let published: Option<Uuid> = sqlx::query_scalar(
            "SELECT revision_id FROM readable_work_publications WHERE work_id = $1",
        )
        .bind(work.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        let read = match published {
            None => EndorserRead::NotFound,
            Some(current) if current != revision.as_uuid() => match after {
                Some(_) => EndorserRead::RevisionChanged(RevisionId::from_uuid(current)),
                None => EndorserRead::NotFound,
            },
            Some(_) => {
                let total_count: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM work_endorsements
                     WHERE work_id = $1 AND revision_id = $2 AND selected",
                )
                .bind(work.as_uuid())
                .bind(revision.as_uuid())
                .fetch_one(&mut *tx)
                .await
                .map_err(classify)?;
                let rows = sqlx::query(
                    "SELECT e.cursor_key, a.display_name, a.handle, a.retired, a.avatar_id
                     FROM work_endorsements e
                     LEFT JOIN public_author_attribution a ON a.id = e.actor_id
                     WHERE e.work_id = $1 AND e.revision_id = $2 AND e.selected
                       AND e.cursor_key > $3
                     ORDER BY e.cursor_key
                     LIMIT $4",
                )
                .bind(work.as_uuid())
                .bind(revision.as_uuid())
                .bind(after.unwrap_or(Uuid::nil()))
                .bind(limit + 1)
                .fetch_all(&mut *tx)
                .await
                .map_err(classify)?;
                let more = rows.len() > usize::try_from(limit).unwrap_or(0);
                let rows = &rows[..rows.len().min(usize::try_from(limit).unwrap_or(0))];
                let next = if more {
                    rows.last()
                        .map(|row| row.try_get("cursor_key"))
                        .transpose()
                        .map_err(classify)?
                } else {
                    None
                };
                let items = rows
                    .iter()
                    .map(attribution)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(classify)?;
                EndorserRead::Page(EndorserPage {
                    total_count,
                    items,
                    next,
                })
            }
        };
        tx.commit().await.map_err(classify)?;
        Ok(read)
    }
}
