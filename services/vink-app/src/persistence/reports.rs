//! Report intake uses the public pointer/comment fences before locking the submitting principal.
//! Review holds the existing authority and standing fences through its report CAS and audit insert.
use sha2::{Digest, Sha256};
use sqlx::{AssertSqlSafe, PgConnection, Postgres, Transaction, query, query_as, query_scalar};
use time::OffsetDateTime;
use uuid::Uuid;

use std::collections::HashMap;

use super::PgStore;
use super::abuse::count;
use super::error::classify;
use super::moderation_directory::lock_actor_authority;
use super::people;
use super::principal::require_active;
use crate::application::{
    moderation::ModerationActionError as Error,
    reports::{
        EligibleDecision, EscalatedStatus, ReportDetail, ReportEvent, ReportResolutionOptions,
        ReportStore, ReportSummary, ReportTarget, StaffReportDetail,
    },
};
use crate::domain::{
    abuse::{Admission, Network, RateLimit, decide},
    ids::{PrincipalId, WorkId},
    moderation::authority::{AuthorityBasis, ModerationDirectory, ReviewCapability, ReviewTarget},
    reports::{
        Disposition, ReportReviewer, ReportSubject, Resolution, Submission,
        allowed_staff_dispositions, classify_comment_target_state, classify_work_target_state,
        comment_content_changed_eligible, disclosed_title, work_content_changed_eligible,
    },
};

const USER_LIMIT: RateLimit = RateLimit {
    bucket: "reports.submit.user",
    limit: 5,
    window_seconds: 600,
};
const NETWORK_LIMIT: RateLimit = RateLimit {
    bucket: "reports.submit.network",
    limit: 30,
    window_seconds: 600,
};

#[derive(Default)]
struct Binding {
    work: Option<Uuid>,
    revision: Option<Uuid>,
    comment: Option<Uuid>,
    observed: Option<i64>,
}

async fn reportable_target(
    conn: &mut PgConnection,
    subject: ReportSubject,
) -> Result<Option<Binding>, Error> {
    let work = match subject {
        ReportSubject::Feedback => return Ok(Some(Binding::default())),
        ReportSubject::Work(work) => Some(work.as_uuid()),
        ReportSubject::Comment(comment) => query_scalar(
            "SELECT t.work_id FROM comments c JOIN discussion_threads t ON t.id = c.thread_id
             WHERE c.id = $1",
        )
        .bind(comment.as_uuid())
        .fetch_optional(&mut *conn)
        .await
        .map_err(classify)?,
    };
    let Some(work) = work else { return Ok(None) };

    if let ReportSubject::Comment(comment) = subject {
        // Match the existing discussion reader, including public thread anchors after withdrawal
        // or a public tombstone. Fence both publication rows before reading the shared policy.
        query("SELECT 1 FROM publications WHERE work_id = $1 FOR SHARE")
            .bind(work)
            .execute(&mut *conn)
            .await
            .map_err(classify)?;
        query("SELECT 1 FROM work_publications WHERE work_id = $1 FOR SHARE")
            .bind(work)
            .execute(&mut *conn)
            .await
            .map_err(classify)?;
        if super::discussion::readable_thread_owner(conn, WorkId::from_uuid(work))
            .await?
            .is_none()
        {
            return Ok(None);
        }
        // An approved, present reply is publicly visible even when its root is shown as an anchor.
        let observed: Option<i64> = query_scalar(
            "SELECT c.moderation_version FROM comments c
             WHERE c.id = $1 AND c.review = 'approved' AND c.removal IS NULL
             FOR SHARE OF c",
        )
        .bind(comment.as_uuid())
        .fetch_optional(conn)
        .await
        .map_err(classify)?;
        return Ok(observed.map(|version| Binding {
            work: Some(work),
            comment: Some(comment.as_uuid()),
            observed: Some(version),
            ..Binding::default()
        }));
    }

    // Keep the exact public pointer stable across withdrawal, deletion or republishing.
    let revision: Option<Uuid> = query_scalar(
        "SELECT p.revision_id FROM readable_work_publications p WHERE p.work_id = $1 FOR SHARE OF p",
    )
    .bind(work)
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?;
    let Some(revision) = revision else {
        return Ok(None);
    };

    let version: i64 = query_scalar(
        "SELECT coalesce((SELECT decision_version FROM work_revision_moderation
                          WHERE work_id = $1 AND revision_id = $2), 0)",
    )
    .bind(work)
    .bind(revision)
    .fetch_one(conn)
    .await
    .map_err(classify)?;
    Ok(Some(Binding {
        work: Some(work),
        revision: Some(revision),
        observed: Some(version),
        ..Binding::default()
    }))
}

async fn reserve(
    conn: &mut PgConnection,
    limit: &RateLimit,
    key: &[u8; 32],
) -> Result<Option<u32>, Error> {
    let counted = count(conn, limit.bucket, key, limit.window_seconds).await?;
    Ok(match decide(limit, counted.hits, counted.seconds_left) {
        Admission::Admitted => None,
        Admission::Refused {
            retry_after_seconds,
        } => Some(retry_after_seconds),
    })
}

const SELECT_REPORTS: &str = "
    SELECT r.id, r.kind, r.work_id, r.revision_id, r.comment_id, r.observed_version,
           r.reason, r.status, r.version, r.created_at, r.reporter_id,
           CASE WHEN $1 <> 'product' AND $4::uuid IS NOT NULL THEN r.details END AS details,
           w.owner_id AS work_owner, c.author_id AS comment_author
    FROM user_reports r
    LEFT JOIN works w ON w.id = r.work_id
    LEFT JOIN comments c ON c.id = r.comment_id
    WHERE (
        ($1 = 'product' AND r.kind <> 'account_privacy_tech' AND r.status = 'open')
        OR ($1 = 'escalated' AND r.escalated_at IS NOT NULL)
        OR ($1 = 'feedback' AND r.kind = 'account_privacy_tech')
    )
    AND ($1 = 'feedback' OR (r.reporter_id <> $2 AND w.owner_id <> $2
         AND c.author_id IS DISTINCT FROM $2))
    AND ($3::uuid IS NULL OR r.id < $3)
    AND ($4::uuid IS NULL OR r.id = $4)";

#[derive(sqlx::FromRow)]
struct ReportRow {
    id: Uuid,
    kind: String,
    work_id: Option<Uuid>,
    revision_id: Option<Uuid>,
    comment_id: Option<Uuid>,
    observed_version: Option<i64>,
    reason: String,
    status: String,
    version: i64,
    created_at: OffsetDateTime,
    reporter_id: Uuid,
    details: Option<String>,
    work_owner: Option<Uuid>,
    comment_author: Option<Uuid>,
}

impl ReportRow {
    fn target(&self) -> Option<ReviewTarget> {
        let work = WorkId::from_uuid(self.work_id?);
        let owner = PrincipalId::from_uuid(self.work_owner?);
        if let Some(writer) = self.comment_author {
            Some(ReviewTarget::comment(
                work,
                PrincipalId::from_uuid(writer),
                owner,
            ))
        } else {
            Some(ReviewTarget::work(work, owner))
        }
    }

    fn summary(self, target: Option<ReportTarget>) -> ReportSummary {
        ReportSummary {
            id: self.id,
            kind: self.kind,
            work_id: self.work_id,
            revision_id: self.revision_id,
            comment_id: self.comment_id,
            observed_version: self.observed_version,
            reason: self.reason,
            status: self.status,
            version: self.version,
            created_at: self.created_at,
            target,
        }
    }
}

#[derive(sqlx::FromRow)]
struct ReportTargetRow {
    report_id: Uuid,
    kind: String,
    revision_id: Option<Uuid>,
    disclose_work: bool,
    work_title: Option<String>,
    title_revision_id: Option<Uuid>,
    public_title: Option<String>,
    public_revision_id: Option<Uuid>,
    new_revision_published_at: Option<OffsetDateTime>,
    work_owner_id: Option<Uuid>,
    comment_author_id: Option<Uuid>,
    reported_revision_withdrawn: bool,
    reported_revision_moderation: Option<String>,
    comment_removal: Option<String>,
    comment_review: Option<String>,
    latest_comment_action: Option<String>,
}

const SELECT_REPORT_TARGETS: &str = "
    SELECT r.id AS report_id,
           r.kind,
           r.revision_id,
           visible_work.id IS NOT NULL AS disclose_work,
           title_rev.title AS work_title,
           title_rev.id AS title_revision_id,
           CASE WHEN pub.revision_id IS NOT NULL THEN title_rev.title END AS public_title,
           pub.revision_id AS public_revision_id,
           CASE WHEN visible_work.id IS NOT NULL AND r.kind = 'content_work'
                     AND pub.revision_id <> r.revision_id
                THEN pub.published_at END AS new_revision_published_at,
           visible_work.owner_id AS work_owner_id,
           CASE WHEN visible_work.id IS NOT NULL AND r.kind = 'content_comment'
                THEN c.author_id END AS comment_author_id,
           COALESCE(
               r.kind = 'content_work' AND EXISTS (
                   SELECT 1 FROM work_revision_decision_history h
                   WHERE h.work_id = r.work_id
                     AND h.revision_id = r.revision_id
                     AND (r.observed_version IS NULL OR h.decision_version > r.observed_version)
                     -- Re-approval cancels this withdrawal. A later correction to a
                     -- historical revision does not withdraw the current public one.
                     AND NOT EXISTS (
                         SELECT FROM work_revision_decision_history later
                         WHERE later.work_id = h.work_id AND later.revision_id = h.revision_id
                           AND later.decision_version > h.decision_version
                           AND later.moderation = 'approved'
                     )
                     AND h.provenance_kind IN ('admin', 'moderator')
                     AND (
                         h.publicly_withdrawn
                         OR (
                             h.moderation = 'rejected'
                             AND h.case_id IS NOT NULL
                             AND EXISTS (
                                 SELECT 1 FROM work_revision_decision_history prior
                                 WHERE prior.work_id = h.work_id
                                   AND prior.revision_id = h.revision_id
                                   AND prior.decision_version = h.decision_version - 1
                                   AND prior.moderation = 'approved'
                             )
                         )
                     )
               ),
               false
           ) AS reported_revision_withdrawn,
           rep_mod.moderation AS reported_revision_moderation,
           c.removal AS comment_removal,
           c.review AS comment_review,
           latest_cd.action AS latest_comment_action
    FROM user_reports r
    LEFT JOIN work_publications wp ON wp.work_id = r.work_id
    -- A legacy public projection may have no paired row. Once present, the author's
    -- current audience and pointer take precedence over any stale projection.
    LEFT JOIN readable_work_publications pub ON pub.work_id = r.work_id
           AND (wp.work_id IS NULL OR (wp.audience = 'public' AND wp.lifecycle = 'active'
                                       AND wp.pointer_revision_id = pub.revision_id))
    LEFT JOIN works visible_work ON visible_work.id = r.work_id
           AND (pub.work_id IS NOT NULL OR (wp.audience = 'public' AND wp.lifecycle = 'active'))
           AND NOT EXISTS (SELECT FROM account_deletions a WHERE a.principal_id = visible_work.owner_id)
    -- With no public pointer, only the current submission may supply a title.
    -- Never search older revisions for a nonempty title.
    LEFT JOIN work_revision_moderation latest_mod ON pub.revision_id IS NULL
           AND latest_mod.work_id = visible_work.id AND latest_mod.revision_id = wp.intent_revision_id
    LEFT JOIN revisions title_rev ON title_rev.work_id = visible_work.id
           AND title_rev.id = COALESCE(pub.revision_id, latest_mod.revision_id)
    LEFT JOIN work_revision_moderation rep_mod ON rep_mod.work_id = r.work_id AND rep_mod.revision_id = r.revision_id
    LEFT JOIN comments c ON c.id = r.comment_id
    LEFT JOIN comment_moderation_decisions latest_cd
           ON latest_cd.comment_id = c.id AND latest_cd.version = c.moderation_version
    WHERE r.id = ANY($1)";

async fn fetch_report_target_rows(
    conn: &mut PgConnection,
    rows: &[ReportRow],
) -> Result<Vec<ReportTargetRow>, Error> {
    let ids: Vec<Uuid> = rows
        .iter()
        .filter(|row| row.kind != "account_privacy_tech")
        .map(|row| row.id)
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(query_as(SELECT_REPORT_TARGETS)
        .bind(&ids)
        .fetch_all(conn)
        .await
        .map_err(classify)?)
}

fn disclosed_people_ids(rows: &[ReportTargetRow]) -> impl Iterator<Item = Option<Uuid>> + '_ {
    rows.iter().filter(|row| row.disclose_work).flat_map(|row| {
        [
            row.work_owner_id,
            (row.kind == "content_comment")
                .then_some(row.comment_author_id)
                .flatten(),
        ]
    })
}

fn build_report_targets(
    rows: Vec<ReportTargetRow>,
    people: &people::People,
) -> HashMap<Uuid, ReportTarget> {
    rows.into_iter()
        .map(|row| {
            let is_work = row.kind == "content_work";
            let is_comment = row.kind == "content_comment";
            let (
                work_title,
                work_title_matches_reported_revision,
                work_author,
                comment_author,
                public_work_is_readable,
                public_work_title,
            ) = if row.disclose_work {
                let title = disclosed_title(row.work_title);
                let matches_reported = (is_work && title.is_some()).then(|| {
                    row.title_revision_id.is_some() && row.title_revision_id == row.revision_id
                });
                let public_work_is_readable = row.public_revision_id.is_some();
                let public_work_title = public_work_is_readable
                    .then(|| disclosed_title(row.public_title))
                    .flatten();
                (
                    title,
                    matches_reported,
                    people.get(row.work_owner_id),
                    is_comment
                        .then(|| people.get(row.comment_author_id))
                        .flatten(),
                    public_work_is_readable,
                    public_work_title,
                )
            } else {
                (None, None, None, None, false, None)
            };
            let work_state = is_work.then(|| {
                classify_work_target_state(
                    row.revision_id,
                    row.public_revision_id,
                    row.reported_revision_withdrawn,
                    row.reported_revision_moderation.as_deref(),
                )
            });
            let comment_state = is_comment.then(|| {
                classify_comment_target_state(
                    row.comment_removal.as_deref(),
                    row.comment_review.as_deref(),
                    row.latest_comment_action.as_deref(),
                )
            });
            (
                row.report_id,
                ReportTarget {
                    work_title,
                    work_title_matches_reported_revision,
                    work_author,
                    comment_author,
                    work_state,
                    comment_state,
                    public_work_is_readable,
                    public_work_title,
                },
            )
        })
        .collect()
}

async fn select_reports(
    conn: &mut PgConnection,
    reviewer: ReportReviewer,
    status: Option<EscalatedStatus>,
    after: Option<Uuid>,
    id: Option<Uuid>,
    limit: i64,
    lock: bool,
) -> Result<Vec<ReportRow>, Error> {
    let lock_clause = if lock { " FOR UPDATE OF r" } else { "" };
    // Keep the partial-index predicate explicit even for a generic prepared plan.
    let filter = if status.is_some() {
        " AND r.escalated_at IS NOT NULL AND r.status = $6"
    } else {
        ""
    };
    let seek = if after.is_some() {
        " AND r.id < $3"
    } else {
        ""
    };
    let mut statement = query_as(AssertSqlSafe(format!(
        "{SELECT_REPORTS}{filter}{seek} ORDER BY r.id DESC LIMIT $5{lock_clause}"
    )))
    .bind(reviewer.lane())
    .bind(reviewer.actor().principal().as_uuid())
    .bind(after)
    .bind(id)
    .bind(limit);
    if let Some(status) = status {
        statement = statement.bind(match status {
            EscalatedStatus::Escalated => "escalated",
            EscalatedStatus::Actioned => "actioned",
            EscalatedStatus::Dismissed => "dismissed",
            EscalatedStatus::ContentChanged => "content_changed",
        });
    }
    statement
        .fetch_all(conn)
        .await
        .map_err(|error| classify(error).into())
}

async fn check_lane(
    conn: &mut PgConnection,
    directory: &ModerationDirectory,
    reviewer: ReportReviewer,
) -> Result<OffsetDateTime, Error> {
    let now = query_scalar("SELECT clock_timestamp()")
        .fetch_one(conn)
        .await
        .map_err(classify)?;
    let actor = reviewer.actor().principal();
    match reviewer {
        ReportReviewer::Product(_) => {
            if !directory.holds_live_capability(actor, ReviewCapability::Works, now) {
                return Err(Error::Forbidden("not_authorized"));
            }
        }
        _ => {
            directory
                .require_admin(actor, now)
                .map_err(|error| Error::Forbidden(error.as_str()))?;
        }
    }
    Ok(now)
}

async fn review_directory(
    tx: &mut Transaction<'_, Postgres>,
    reviewer: ReportReviewer,
) -> Result<ModerationDirectory, Error> {
    let directory = lock_actor_authority(tx, reviewer.actor()).await?;
    require_active(tx, reviewer.actor().principal()).await?;
    check_lane(tx, &directory, reviewer).await?;
    Ok(directory)
}

/// Both Staff detail and the write path use these exact predicates. Writes only
/// need the requested version (actioned), or the first match (content_changed).
async fn eligible_action_decisions(
    conn: &mut PgConnection,
    row: &ReportRow,
    requested: Option<i64>,
    limit: Option<i64>,
) -> Result<Vec<EligibleDecision>, Error> {
    let Some(observed) = row.observed_version else {
        return Ok(Vec::new());
    };
    type EligibleDecisionRow = (i64, String, Option<Uuid>, Option<String>, OffsetDateTime);
    let rows: Vec<EligibleDecisionRow> = if let Some(comment) = row.comment_id {
        query_as(
            "SELECT d.version,
                        d.action,
                        d.moderator_id,
                        CASE d.authority_kind WHEN 'admin' THEN 'admin' ELSE 'moderator' END,
                        d.decided_at
                 FROM comment_moderation_decisions d
                 WHERE d.comment_id = $1
                   AND d.version > $2
                   AND d.action IN ('hide', 'remove')
                   AND ($3::bigint IS NULL OR d.version = $3)
                 ORDER BY d.version DESC LIMIT $4",
        )
        .bind(comment)
        .bind(observed)
        .bind(requested)
        .bind(limit)
        .fetch_all(conn)
        .await
        .map_err(classify)?
    } else if row.kind == "content_work" {
        query_as(
            "SELECT h.decision_version,
                        CASE WHEN h.is_correction THEN 'correction' ELSE 'unpublish' END,
                        h.actor_id,
                        h.provenance_kind,
                        h.created_at
                 FROM work_revision_decision_history h
                 WHERE h.work_id = $1
                   AND h.revision_id = $2
                   AND h.decision_version > $3
                   AND h.publicly_withdrawn
                   AND h.provenance_kind IN ('admin', 'moderator')
                   AND ($4::bigint IS NULL OR h.decision_version = $4)
                 ORDER BY h.decision_version DESC LIMIT $5",
        )
        .bind(row.work_id)
        .bind(row.revision_id)
        .bind(observed)
        .bind(requested)
        .bind(limit)
        .fetch_all(conn)
        .await
        .map_err(classify)?
    } else {
        return Ok(Vec::new());
    };
    Ok(rows
        .into_iter()
        .map(
            |(decision_version, action, actor_id, actor_role, occurred_at)| EligibleDecision {
                decision_version,
                action,
                actor_id,
                actor: None,
                actor_role,
                occurred_at,
            },
        )
        .collect())
}

async fn is_content_changed_eligible(
    conn: &mut PgConnection,
    row: &ReportRow,
    has_action: bool,
) -> Result<bool, Error> {
    match row.kind.as_str() {
        "content_work" => {
            let current_public: Option<Uuid> = query_scalar(
                "SELECT p.revision_id
                 FROM readable_work_publications p
                 LEFT JOIN work_publications wp ON wp.work_id = p.work_id
                 WHERE p.work_id = $1
                   AND (wp.work_id IS NULL OR (wp.audience = 'public' AND wp.lifecycle = 'active'
                                               AND wp.pointer_revision_id = p.revision_id))",
            )
            .bind(row.work_id)
            .fetch_optional(conn)
            .await
            .map_err(classify)?;
            Ok(work_content_changed_eligible(
                row.revision_id,
                current_public,
                has_action,
            ))
        }
        "content_comment" => {
            let removal: Option<Option<String>> =
                query_scalar("SELECT c.removal FROM comments c WHERE c.id = $1")
                    .bind(row.comment_id)
                    .fetch_optional(conn)
                    .await
                    .map_err(classify)?;
            Ok(comment_content_changed_eligible(
                removal.flatten().as_deref(),
                has_action,
            ))
        }
        _ => Ok(false),
    }
}

/// Acquires the target fence in the global lock order before locking actor authority/standing
/// so concurrent author or moderation writes serialize cleanly without deadlocks (AC-06).
async fn lock_resolve_context(
    tx: &mut Transaction<'_, Postgres>,
    reviewer: ReportReviewer,
    report_id: Uuid,
    lock_target: bool,
) -> Result<ModerationDirectory, Error> {
    if lock_target {
        // Use the lane and recusal predicates before acquiring any target locks.
        // Target IDs are immutable. Re-read the version/status after taking the fences.
        let target: Option<(Option<Uuid>, Option<Uuid>)> = query_as(AssertSqlSafe(format!(
            "SELECT work_id, comment_id FROM ({SELECT_REPORTS}) visible"
        )))
        .bind(reviewer.lane())
        .bind(reviewer.actor().principal().as_uuid())
        .bind(None::<Uuid>)
        .bind(report_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(classify)?;
        match target {
            None => {
                // Preserve the authority refusal even for an unknown report.
                review_directory(tx, reviewer).await?;
                return Err(Error::NotFound);
            }
            Some((Some(work_id), None)) => {
                // Global work prefix: publications -> work_publications -> works -> authority -> standing.
                let _: Option<Uuid> = query_scalar(
                    "SELECT revision_id FROM publications WHERE work_id = $1 FOR SHARE",
                )
                .bind(work_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(classify)?;
                let _: Option<Uuid> = query_scalar(
                    "SELECT work_id FROM work_publications WHERE work_id = $1 FOR SHARE",
                )
                .bind(work_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(classify)?;
                let _: Option<Uuid> =
                    query_scalar("SELECT owner_id FROM works WHERE id = $1 FOR SHARE")
                        .bind(work_id)
                        .fetch_optional(&mut **tx)
                        .await
                        .map_err(classify)?;
                return review_directory(tx, reviewer).await;
            }
            Some((_, Some(comment_id))) => {
                // Global comment prefix: authority -> comments -> standing.
                let directory = lock_actor_authority(tx, reviewer.actor()).await?;
                let _: Option<Uuid> =
                    query_scalar("SELECT id FROM comments WHERE id = $1 FOR SHARE")
                        .bind(comment_id)
                        .fetch_optional(&mut **tx)
                        .await
                        .map_err(classify)?;
                require_active(tx, reviewer.actor().principal()).await?;
                check_lane(tx, &directory, reviewer).await?;
                return Ok(directory);
            }
            _ => {}
        }
    }
    review_directory(tx, reviewer).await
}

impl ReportStore for PgStore {
    async fn submit_report(
        &self,
        principal: PrincipalId,
        network: Network,
        submission: Submission,
    ) -> Result<Uuid, Error> {
        let mut tx = self.pool().begin().await.map_err(classify)?;
        let binding = reportable_target(&mut tx, submission.subject).await?;
        require_active(&mut tx, principal).await?;
        let reporter = principal.as_uuid();
        let key = submission.key.as_str();
        let digest = submission.digest();

        // The principal row serializes same-actor requests with every command on this surface.
        let replay: Option<(Vec<u8>, Uuid)> = query_as(
            "SELECT payload_digest, report_id FROM user_report_receipts
             WHERE reporter_id = $1 AND command_key = $2",
        )
        .bind(reporter)
        .bind(key)
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        if let Some((recorded, id)) = replay {
            if recorded != digest {
                return Err(Error::Conflict("idempotency_key_reused"));
            }
            tx.commit().await.map_err(classify)?;
            return Ok(id);
        }

        let user_key = Sha256::digest(reporter.as_bytes()).into();
        let mut limited = reserve(&mut tx, &USER_LIMIT, &user_key).await?;
        if limited.is_none() {
            limited = reserve(&mut tx, &NETWORK_LIMIT, &network.key(NETWORK_LIMIT.bucket)).await?;
        }
        if let Some(seconds) = limited {
            tx.commit().await.map_err(classify)?;
            return Err(Error::RateLimited(seconds));
        }
        let Some(binding) = binding else {
            tx.commit().await.map_err(classify)?;
            return Err(Error::NotFound);
        };
        let kind = submission.subject.kind();
        // Collapse separate keys against an unresolved report on the same exact target.
        let duplicate: Option<Uuid> = if let Some(target) = binding.revision.or(binding.comment) {
            query_scalar(
                "SELECT id FROM user_reports WHERE reporter_id = $1 AND kind = $2
                 AND coalesce(revision_id, comment_id) = $3 AND observed_version = $4
                 AND status IN ('open', 'escalated')",
            )
            .bind(reporter)
            .bind(kind)
            .bind(target)
            .bind(binding.observed)
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?
        } else {
            None
        };
        let id = if let Some(id) = duplicate {
            id
        } else {
            let id = Uuid::now_v7();
            query(
                "INSERT INTO user_reports
                    (id, reporter_id, kind, work_id, revision_id, comment_id, observed_version,
                     reason, details)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
            )
            .bind(id)
            .bind(reporter)
            .bind(kind)
            .bind(binding.work)
            .bind(binding.revision)
            .bind(binding.comment)
            .bind(binding.observed)
            .bind(submission.reason)
            .bind(submission.details)
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
            id
        };
        query(
            "INSERT INTO user_report_receipts (reporter_id, command_key, payload_digest, report_id)
             VALUES ($1,$2,$3,$4)",
        )
        .bind(reporter)
        .bind(key)
        .bind(digest.as_slice())
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
        tx.commit().await.map_err(classify)?;
        Ok(id)
    }

    async fn report_queue(
        &self,
        reviewer: ReportReviewer,
        status: Option<EscalatedStatus>,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<ReportSummary>, Error> {
        let mut tx = self.pool().begin().await.map_err(classify)?;
        let directory = review_directory(&mut tx, reviewer).await?;
        let rows = select_reports(&mut tx, reviewer, status, after, None, limit, false).await?;
        let mut targets = if matches!(reviewer, ReportReviewer::Product(_)) {
            HashMap::new()
        } else {
            let target_rows = fetch_report_target_rows(&mut tx, &rows).await?;
            let people = people::load(&mut tx, disclosed_people_ids(&target_rows)).await?;
            build_report_targets(target_rows, &people)
        };
        check_lane(&mut tx, &directory, reviewer).await?;
        tx.commit().await.map_err(classify)?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let target = targets.remove(&row.id);
                row.summary(target)
            })
            .collect())
    }

    async fn report_detail(
        &self,
        reviewer: ReportReviewer,
        id: Uuid,
    ) -> Result<ReportDetail, Error> {
        let mut tx = self.pool().begin().await.map_err(classify)?;
        // At READ COMMITTED each query gets a fresh snapshot. Fence the target
        // before reading the report, so withdrawal and decision cannot straddle
        // the Staff projection. Keep the existing live authority/standing checks.
        let directory = lock_resolve_context(
            &mut tx,
            reviewer,
            id,
            matches!(reviewer, ReportReviewer::Escalated(_)),
        )
        .await?;
        let mut row = select_reports(&mut tx, reviewer, None, None, Some(id), 1, false)
            .await?
            .pop()
            .ok_or(Error::NotFound)?;
        let (target, staff) = if matches!(reviewer, ReportReviewer::Product(_)) {
            (None, None)
        } else {
            let mut history: Vec<ReportEvent> = query_as::<
                _,
                (
                    i64,
                    String,
                    Uuid,
                    Option<Uuid>,
                    String,
                    Option<i64>,
                    OffsetDateTime,
                ),
            >(
                "SELECT version, disposition, actor_id, moderator_grant_id, reason,
                        related_decision_version, created_at
                 FROM user_report_events WHERE report_id = $1 AND version <= $2 ORDER BY version",
            )
            .bind(id)
            .bind(row.version)
            .fetch_all(&mut *tx)
            .await
            .map_err(classify)?
            .into_iter()
            .map(
                |(
                    version,
                    disposition,
                    actor_id,
                    moderator_grant_id,
                    reason,
                    related_decision_version,
                    created_at,
                )| ReportEvent {
                    version,
                    disposition,
                    actor_id,
                    actor: None,
                    moderator_grant_id,
                    reason,
                    related_decision_version,
                    created_at,
                },
            )
            .collect();
            let target_rows = fetch_report_target_rows(&mut tx, std::slice::from_ref(&row)).await?;
            let is_open = matches!(row.status.as_str(), "open" | "escalated");
            let self_reported = row.reporter_id == reviewer.actor().principal().as_uuid();
            let is_feedback = matches!(reviewer, ReportReviewer::Feedback(_));
            let (mut eligible_decisions, content_changed) =
                if is_open && !self_reported && !is_feedback {
                    let decisions = eligible_action_decisions(&mut tx, &row, None, None).await?;
                    let changed =
                        is_content_changed_eligible(&mut tx, &row, !decisions.is_empty()).await?;
                    (decisions, changed)
                } else {
                    (Vec::new(), false)
                };
            let allowed_dispositions = allowed_staff_dispositions(
                is_open,
                self_reported,
                is_feedback,
                !eligible_decisions.is_empty(),
                content_changed,
            );
            let people = people::load(
                &mut tx,
                history
                    .iter()
                    .map(|event| Some(event.actor_id))
                    .chain(eligible_decisions.iter().map(|decision| decision.actor_id))
                    .chain([Some(row.reporter_id)])
                    .chain(disclosed_people_ids(&target_rows)),
            )
            .await?;
            let new_revision_published_at = target_rows
                .first()
                .and_then(|r| r.new_revision_published_at);
            let target = build_report_targets(target_rows, &people).remove(&row.id);
            for event in &mut history {
                event.actor = people.get(Some(event.actor_id));
            }
            for decision in &mut eligible_decisions {
                decision.actor = people.get(decision.actor_id);
            }
            (
                target,
                Some(StaffReportDetail {
                    new_revision_published_at,
                    reporter_id: row.reporter_id,
                    reporter: people.get(Some(row.reporter_id)),
                    details: row.details.take(),
                    history,
                    resolution_options: ReportResolutionOptions {
                        allowed_dispositions,
                        eligible_decisions,
                    },
                }),
            )
        };
        check_lane(&mut tx, &directory, reviewer).await?;
        tx.commit().await.map_err(classify)?;
        Ok(ReportDetail {
            summary: row.summary(target),
            staff,
        })
    }

    async fn resolve_report(
        &self,
        reviewer: ReportReviewer,
        id: Uuid,
        resolution: Resolution,
    ) -> Result<i64, Error> {
        let mut tx = self.pool().begin().await.map_err(classify)?;
        let directory = lock_resolve_context(
            &mut tx,
            reviewer,
            id,
            matches!(
                resolution.disposition,
                Disposition::ContentChanged | Disposition::Actioned(Some(_))
            ),
        )
        .await?;
        let row = select_reports(&mut tx, reviewer, None, None, Some(id), 1, true)
            .await?
            .pop()
            .ok_or(Error::NotFound)?;
        let actor = reviewer.actor().principal();
        if row.reporter_id == actor.as_uuid() {
            return Err(Error::NotFound);
        }
        if row.version != resolution.expected_version {
            return Err(Error::Conflict("report_version_stale"));
        }
        if !matches!(row.status.as_str(), "open" | "escalated") {
            return Err(Error::Conflict("report_closed"));
        }
        let related = resolution
            .disposition
            .validate(reviewer)
            .map_err(Error::ValidationFailed)?;
        if let Some(version) = related
            && eligible_action_decisions(&mut tx, &row, Some(version), Some(1))
                .await?
                .is_empty()
        {
            return Err(Error::Conflict("report_decision_mismatch"));
        }
        if matches!(resolution.disposition, Disposition::ContentChanged) {
            let has_action = !eligible_action_decisions(&mut tx, &row, None, Some(1))
                .await?
                .is_empty();
            if !is_content_changed_eligible(&mut tx, &row, has_action).await? {
                return Err(Error::Conflict("report_content_changed_ineligible"));
            }
        }

        let now = check_lane(&mut tx, &directory, reviewer).await?;
        let grant = match row.target() {
            Some(target) => match directory
                .resolve(actor, &target, now)
                .map_err(|error| Error::Forbidden(error.as_str()))?
                .basis()
            {
                AuthorityBasis::Grant(id) => Some(id.as_uuid()),
                AuthorityBasis::Admin => None,
            },
            None if matches!(reviewer, ReportReviewer::Feedback(_)) => None,
            None => return Err(Error::Internal),
        };
        let status = resolution.disposition.status();
        let version = row.version + 1;
        let result = query(
            "UPDATE user_reports SET status = $2, version = $3,
                escalated_at = CASE WHEN $2 = 'escalated' THEN clock_timestamp() ELSE escalated_at END
             WHERE id = $1 AND version = $4",
        )
        .bind(id).bind(status).bind(version).bind(row.version)
        .execute(&mut *tx).await.map_err(classify)?;
        if result.rows_affected() != 1 {
            return Err(Error::Conflict("report_version_stale"));
        }
        query(
            "INSERT INTO user_report_events
                (report_id, version, disposition, actor_id, moderator_grant_id, reason, related_decision_version)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id).bind(version).bind(status).bind(actor.as_uuid()).bind(grant)
        .bind(resolution.reason.as_str()).bind(related)
        .execute(&mut *tx).await.map_err(classify)?;
        check_lane(&mut tx, &directory, reviewer).await?;
        tx.commit().await.map_err(classify)?;
        Ok(version)
    }
}
