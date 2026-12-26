//! Report intake uses the public pointer/comment fences before locking the submitting principal.
//! Review holds the existing authority and standing fences through its report CAS and audit insert.
use sha2::{Digest, Sha256};
use sqlx::{AssertSqlSafe, PgConnection, Postgres, Transaction, query, query_as, query_scalar};
use time::OffsetDateTime;
use uuid::Uuid;

use super::PgStore;
use super::abuse::count;
use super::moderation::{lock_actor_authority, people};
use super::postgres::classify;
use super::principal::require_active;
use crate::application::{
    moderation::ModerationActionError as Error,
    reports::{ReportDetail, ReportEvent, ReportStore, ReportSummary, StaffReportDetail},
};
use crate::domain::{
    abuse::{Admission, Network, RateLimit, decide},
    ids::{PrincipalId, WorkId},
    moderation::authority::{AuthorityBasis, ModerationDirectory, ReviewCapability, ReviewTarget},
    reports::{ReportReviewer, ReportSubject, Resolution, Submission},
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

    fn summary(self) -> ReportSummary {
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
        }
    }
}

async fn select_reports(
    conn: &mut PgConnection,
    reviewer: ReportReviewer,
    after: Option<Uuid>,
    id: Option<Uuid>,
    limit: i64,
    lock: bool,
) -> Result<Vec<ReportRow>, Error> {
    let lock_clause = if lock { " FOR UPDATE OF r" } else { "" };
    query_as(AssertSqlSafe(format!(
        "{SELECT_REPORTS} ORDER BY r.id DESC LIMIT $5{lock_clause}"
    )))
    .bind(reviewer.lane())
    .bind(reviewer.actor().principal().as_uuid())
    .bind(after)
    .bind(id)
    .bind(limit)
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

async fn recorded_action(
    conn: &mut PgConnection,
    row: &ReportRow,
    version: i64,
) -> Result<bool, Error> {
    if row
        .observed_version
        .is_none_or(|observed| version <= observed)
    {
        return Ok(false);
    }
    let matches = if let Some(comment) = row.comment_id {
        query_scalar(
            "SELECT EXISTS (SELECT FROM comment_moderation_decisions
                WHERE comment_id = $1 AND version = $2 AND action IN ('hide', 'remove'))",
        )
        .bind(comment)
        .bind(version)
        .fetch_one(conn)
        .await
    } else {
        query_scalar(
            "SELECT EXISTS (SELECT FROM work_revision_decision_history
                WHERE work_id = $1 AND revision_id = $2 AND decision_version = $3
                AND publicly_withdrawn AND case_id IS NOT NULL)",
        )
        .bind(row.work_id)
        .bind(row.revision_id)
        .bind(version)
        .fetch_one(conn)
        .await
    };
    Ok(matches.map_err(classify)?)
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
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<ReportSummary>, Error> {
        let mut tx = self.pool().begin().await.map_err(classify)?;
        let directory = review_directory(&mut tx, reviewer).await?;
        let rows = select_reports(&mut tx, reviewer, after, None, limit, false).await?;
        check_lane(&mut tx, &directory, reviewer).await?;
        tx.commit().await.map_err(classify)?;
        Ok(rows.into_iter().map(ReportRow::summary).collect())
    }

    async fn report_detail(
        &self,
        reviewer: ReportReviewer,
        id: Uuid,
    ) -> Result<ReportDetail, Error> {
        let mut tx = self.pool().begin().await.map_err(classify)?;
        let directory = review_directory(&mut tx, reviewer).await?;
        let mut row = select_reports(&mut tx, reviewer, None, Some(id), 1, false)
            .await?
            .pop()
            .ok_or(Error::NotFound)?;
        let staff = if matches!(reviewer, ReportReviewer::Product(_)) {
            None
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
            let named = history.iter().map(|event| event.actor_id);
            let people = people::load(&mut tx, named.chain([row.reporter_id]).map(Some)).await?;
            for event in &mut history {
                event.actor = people.get(Some(event.actor_id));
            }
            Some(StaffReportDetail {
                reporter_id: row.reporter_id,
                reporter: people.get(Some(row.reporter_id)),
                details: row.details.take(),
                history,
            })
        };
        check_lane(&mut tx, &directory, reviewer).await?;
        tx.commit().await.map_err(classify)?;
        Ok(ReportDetail {
            summary: row.summary(),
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
        let directory = review_directory(&mut tx, reviewer).await?;
        let row = select_reports(&mut tx, reviewer, None, Some(id), 1, true)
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
            && !recorded_action(&mut tx, &row, version).await?
        {
            return Err(Error::Conflict("report_decision_mismatch"));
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
