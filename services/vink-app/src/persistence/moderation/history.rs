//! Staff read projection over the existing histories, and correction under the work writer lock.
use sqlx::{PgConnection, PgPool, query_as, query_scalar};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{admin_read_snapshot, staff};
use crate::application::moderation::{ModerationActionError as Error, StaffPerson, WorkCorrection};
use crate::application::ports::StoreError;
use crate::domain::ids::{CommentId, PrincipalId, WorkId};
use crate::domain::moderation::{
    AdminAuthority, AdminDecision, AdminOutcome, DecisionVersion, ModerationError,
};
use crate::domain::publication::PointerEffect;
use crate::persistence::error::{classify, integrity};
use crate::persistence::moderation_write::{
    DecisionSource, apply_pointer_effect, close_stale_work_cases, lock_work, sync_job_states,
    write_decision, write_publication_pointers,
};
use crate::persistence::people::{self, People};
use crate::persistence::{abuse, appeals, work_state};

#[derive(sqlx::FromRow)]
pub struct HistoryEvent {
    pub revision_id: Option<Uuid>,
    pub decision_version: Option<i64>,
    pub case_id: Option<Uuid>,
    pub case_version: Option<i64>,
    pub moderation_version: Option<i64>,
    pub action: String,
    pub outcome: String,
    pub source_kind: Option<String>,
    pub provenance_kind: Option<String>,
    pub actor_id: Option<Uuid>,
    pub grant_id: Option<Uuid>,
    pub policy: Option<String>,
    pub evaluation_id: Option<Uuid>,
    pub evaluator_model: Option<String>,
    pub appeal_id: Option<Uuid>,
    pub reason_code: Option<String>,
    pub reason_kind: Option<String>,
    pub reason: Option<String>,
    pub author_message: Option<String>,
    pub publicly_withdrawn: bool,
    pub missing_legacy_evidence: bool,
    pub occurred_at: OffsetDateTime,
    disclose_text: bool,
}

/// The events of one work or comment with the people they name, read in one snapshot.
pub struct History {
    pub work: Uuid,
    pub events: Vec<HistoryEvent>,
    pub people: People,
    /// Both `None` once the text of the work or comment may no longer be disclosed.
    pub work_title: Option<String>,
    pub work_author: Option<StaffPerson>,
}

/// Name the work from its public revision, else from the latest one submitted for review.
/// A working draft has no moderation row, so its title never appears here.
async fn named(
    conn: &mut PgConnection,
    work: Uuid,
    events: Vec<HistoryEvent>,
) -> Result<History, StoreError> {
    // The rule for disclosing text belongs to the event queries; every event carries its answer.
    let subject: Option<(Uuid, Option<String>)> = if events.iter().any(|e| e.disclose_text) {
        query_as(
            "SELECT w.owner_id, COALESCE(
                 (SELECT r.title FROM readable_work_publications p
                    JOIN revisions r ON r.id = p.revision_id WHERE p.work_id = w.id),
                 (SELECT r.title FROM work_revision_moderation m
                    JOIN revisions r ON r.id = m.revision_id AND r.work_id = m.work_id
                   WHERE m.work_id = w.id AND r.title IS NOT NULL
                   ORDER BY r.created_at DESC, r.id DESC LIMIT 1))
               FROM works w WHERE w.id = $1",
        )
        .bind(work)
        .fetch_optional(&mut *conn)
        .await
        .map_err(classify)?
    } else {
        None
    };
    let (author, work_title) = subject.map_or((None, None), |(id, title)| (Some(id), title));
    let people = people::load(conn, events.iter().map(|e| e.actor_id).chain([author])).await?;
    Ok(History {
        work,
        events,
        work_title,
        work_author: people.get(author),
        people,
    })
}

pub async fn work(pool: &PgPool, actor: PrincipalId, work: WorkId) -> Result<History, Error> {
    let mut tx = admin_read_snapshot(pool, actor).await?;
    let events: Vec<HistoryEvent> = query_as(include_str!("work_history.sql"))
        .bind(work.as_uuid())
        .fetch_all(&mut *tx)
        .await
        .map_err(classify)?;
    if events.is_empty() {
        // A missing work and a private draft with no moderation record are indistinguishable.
        return Err(Error::NotFound);
    }
    let history = named(&mut tx, work.as_uuid(), events).await?;
    tx.commit().await.map_err(classify)?;
    Ok(history)
}

pub async fn comment(
    pool: &PgPool,
    actor: PrincipalId,
    comment: CommentId,
) -> Result<History, Error> {
    let mut tx = admin_read_snapshot(pool, actor).await?;
    let work = query_scalar(
        "SELECT t.work_id FROM comments c JOIN discussion_threads t ON t.id = c.thread_id
         WHERE c.id = $1",
    )
    .bind(comment.as_uuid())
    .fetch_optional(&mut *tx)
    .await
    .map_err(classify)?
    .ok_or(Error::NotFound)?;
    let events = query_as(include_str!("comment_history.sql"))
        .bind(comment.as_uuid())
        .fetch_all(&mut *tx)
        .await
        .map_err(classify)?;
    let history = named(&mut tx, work, events).await?;
    tx.commit().await.map_err(classify)?;
    Ok(history)
}

pub async fn correct_work(
    pool: &PgPool,
    actor: PrincipalId,
    correction: WorkCorrection,
    reauth_until: OffsetDateTime,
) -> Result<(DecisionVersion, AdminOutcome), Error> {
    let mut tx = pool.begin().await.map_err(classify)?;
    let owner = lock_work(&mut tx, correction.work).await?;
    let hold = staff::locked_admin_over(&mut tx, actor, owner).await?;
    let owner = owner.ok_or(Error::NotFound)?;
    if owner == actor {
        return Err(Error::Forbidden("moderator_recused"));
    }

    // Check eligibility and the exact CAS version before loading any revision content. The
    // work lock serializes this read with author, case, appeal and evaluator writes.
    let target: Option<(String, i64)> = query_as(
        "SELECT m.moderation, m.decision_version FROM work_revision_moderation m
         JOIN work_publications p USING (work_id)
         WHERE m.work_id = $1 AND m.revision_id = $2 AND p.lifecycle = 'active'
           AND p.audience = 'public'",
    )
    .bind(correction.work.as_uuid())
    .bind(correction.revision.as_uuid())
    .fetch_optional(&mut *tx)
    .await
    .map_err(classify)?;
    let (state, version) = target.ok_or(Error::NotFound)?;
    if version != correction.expected.get() {
        return Err(Error::Conflict("stale_decision"));
    }
    if !matches!(state.as_str(), "approved" | "rejected") {
        return Err(Error::Conflict("decision_not_settled"));
    }
    if appeals::has_open(
        &mut tx,
        correction.work,
        correction.revision,
        correction.expected,
    )
    .await?
    {
        return Err(Error::Conflict("appeal_open"));
    }

    let (publication, moderation, _) =
        work_state::load_paired_state(&mut tx, owner, correction.work).await?;
    let digest = moderation
        .revision_decision(correction.revision)
        .ok_or_else(|| integrity("correction revision missing", correction.revision))?
        .digest
        .clone();
    let next = moderation
        .correct_decision(
            &publication,
            AdminAuthority::scoped(actor, correction.work),
            AdminDecision {
                revision: correction.revision,
                digest,
                expected: correction.expected,
                verdict: correction.verdict,
                reason: correction.reason,
            },
        )
        .and_then(|next| hold.admit(next))
        .map_err(|error| match error {
            ModerationError::AuthorSuspended => Error::Conflict("author_suspended"),
            ModerationError::StaleDecision => Error::Conflict("stale_decision"),
            ModerationError::CaseClosed | ModerationError::TargetGone => Error::NotFound,
            ModerationError::NotAdmin => Error::Forbidden("moderator_recused"),
            ModerationError::InsufficientReviewLevel => {
                Error::Forbidden("insufficient_review_level")
            }
            ModerationError::Publication(
                crate::domain::publication::PublicationError::ImagesNotReviewable,
            ) => Error::Conflict("images_not_reviewable"),
            other => integrity("work correction transition", other).into(),
        })?;
    let version = next
        .moderation
        .revision_decision(correction.revision)
        .ok_or_else(|| integrity("corrected decision missing", correction.revision))?
        .version;
    let withdrawn = next.effects.pointer == PointerEffect::Clear;
    let historical_correction = publication
        .facts()
        .pointer
        .is_some_and(|pointer| pointer.revision != correction.revision);
    if withdrawn
        && let crate::domain::abuse::Admission::Refused {
            retry_after_seconds,
        } = abuse::post_review_limit(&mut tx, actor).await?
    {
        return Err(Error::RateLimited(retry_after_seconds));
    }
    write_decision(
        &mut tx,
        next.publication.facts(),
        next.moderation.facts(),
        correction.revision,
        DecisionSource {
            correction: true,
            historical_correction,
            publicly_withdrawn: withdrawn,
            ..Default::default()
        },
    )
    .await?;
    if next.effects.pointer != PointerEffect::Unchanged {
        write_publication_pointers(&mut tx, next.publication.facts()).await?;
        apply_pointer_effect(&mut tx, correction.work, next.effects.pointer).await?;
    }
    close_stale_work_cases(&mut tx, correction.work).await?;
    sync_job_states(&mut tx, next.moderation.facts()).await?;
    staff::commit_recent(tx, reauth_until).await?;
    Ok((version, next.outcome))
}
