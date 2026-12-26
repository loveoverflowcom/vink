//! Evaluation job execution against PostgreSQL (#159, MOD-01..08, MOD-14).
//!
//! A job is claimed in a short transaction (lease, `claim_generation`, attempt count). The
//! evaluator runs outside any transaction. The result is then applied in one commit that takes
//! the shared lock order (see [`super::moderation_write`]), reads the automation mode under a
//! share lock and re-checks that the job is still `leased` by this exact claim. A reclaim after
//! the lease expired bumps `claim_generation`, so a late finisher of the old claim changes
//! nothing. A pause, a private withdrawal or a human decision committed first is seen here and
//! the stale result has no effect.

use sqlx::types::Json;
use sqlx::{PgPool, query, query_as};
use uuid::Uuid;

use super::moderation_write::{
    DecisionSource, apply_pointer_effect, lock_work, open_work_case, sync_job_states,
    write_decision, write_publication_pointers,
};
use super::postgres::{classify, integrity};
use crate::application::ports::StoreError;
use crate::domain::document::DocumentData;
use crate::domain::ids::{EvaluationId, RevisionId, WorkId};
use crate::domain::moderation::automation::EvaluatorReadiness;
use crate::domain::moderation::case::CaseOrigin;
use crate::domain::moderation::{
    AppliedEvaluation, EvaluationRefusal, EvaluationTarget, EvaluatorCapability, EvaluatorOutcome,
    EvaluatorResult, ModerationError, PolicyVersion, WorkEvaluatorAnswer,
};
use crate::domain::revision::ContentHash;

/// A claimed job: the exact binding the finisher must still hold at commit.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ClaimedJob {
    pub id: Uuid,
    pub work_id: Uuid,
    pub revision_id: Uuid,
    pub policy_version: i64,
    pub content_digest: String,
    pub claim_generation: i64,
    pub attempts: i32,
    pub max_attempts: i32,
    pub scenario: Option<String>,
}

impl ClaimedJob {
    /// A reclaim can take a lease to route an exhausted job, but spends no more evaluator calls.
    pub fn exceeded_attempt_budget(&self) -> bool {
        self.attempts > self.max_attempts
    }
}

/// Who answered for a claim, recorded with the decision (#798).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnsweredBy {
    /// The scripted mock: provenance follows the scenario bound to the job.
    Script,
    /// A provider read the submitted text; `model` is the pinned model name.
    Provider { model: &'static str },
}

/// The submitted text an external evaluator may read. No `Debug`: it is the author's manuscript.
pub struct SubmittedText {
    pub title: String,
    pub source: String,
}

/// The text of a live claim, read right before it leaves Vink. `None` when the claim no longer
/// holds, automation is paused, people review every Work, or the revision is no longer the one
/// the author submitted: then nothing is sent (MOD-05, MOD-14).
pub async fn submitted_text(
    pool: &PgPool,
    worker_id: &str,
    claim: &ClaimedJob,
) -> Result<Option<SubmittedText>, StoreError> {
    let row: Option<(String, Json<DocumentData>)> = query_as(
        "SELECT r.title, r.document
           FROM work_evaluation_jobs j
           JOIN work_review_targets t ON t.work_id = j.work_id AND t.revision_id = j.revision_id
                AND t.content_hash = j.content_digest AND t.policy_version = j.policy_version
                AND t.submitted
           JOIN revisions r ON r.id = j.revision_id AND r.work_id = j.work_id
          WHERE j.id = $1 AND j.state = 'leased' AND j.claim_generation = $2
            AND j.claimed_by = $3 AND j.lease_expires_at > clock_timestamp()
            AND j.scenario = $4 AND j.claim_generation = 1 AND j.attempts <= j.max_attempts
            AND EXISTS (SELECT FROM work_revision_moderation m
                         WHERE m.work_id = j.work_id AND m.revision_id = j.revision_id
                           AND m.moderation = 'pending'
                           AND m.review_level = 'automatic')
            AND EXISTS (SELECT FROM works w
                          JOIN principals pr ON pr.id = w.owner_id
                          LEFT JOIN work_publications wp ON wp.work_id = w.id
                         WHERE w.id = j.work_id AND pr.kind = 'member'
                           AND COALESCE(wp.min_review_level, 'automatic') = 'automatic')
            AND EXISTS (SELECT 1 FROM moderation_automation_state a
                         WHERE a.id = 1 AND a.mode = 'enabled' AND a.work_review_policy <> 'human')",
    )
    .bind(claim.id)
    .bind(claim.claim_generation)
    .bind(worker_id)
    .bind(EvaluatorReadiness::OpenAiUnqualified.routing())
    .fetch_optional(pool)
    .await
    .map_err(classify)?;
    // A job created by an older writer must not disclose private image references either.
    Ok(row
        .filter(|(title, Json(document))| {
            crate::domain::document::Document::parse(document.clone()).is_ok_and(|doc| {
                !crate::domain::work_image::ImageReferences::of(&doc)
                    .needs_human(title, &document.source)
            })
        })
        .map(|(title, Json(document))| SubmittedText {
            title,
            source: document.source,
        }))
}

/// What finishing a claim did (for logs and tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobOutcome {
    /// The claim no longer holds (reclaimed, rerouted, withdrawn or decided elsewhere).
    Stale,
    Applied(AppliedEvaluation),
    /// A retryable failure: a fresh evaluation id was opened for the same submission.
    Retried,
    /// The attempts of this submission are spent: the revision stays pending in the human queue.
    Exhausted,
    /// No evaluator verdict (no provider, automation paused): the human queue decides.
    Rerouted,
    /// The core refused the result; the job is closed with the refusal code.
    Refused(EvaluationRefusal),
}

/// Scripted verdicts of the local profile and the test lanes.
pub const MOCK_SCENARIOS: [&str; 6] = [
    "approve",
    "reject",
    "needs_admin",
    "invalid_output",
    "timeout",
    "provider_error",
];

/// The only scripted verdict of the production profile: the owner's bootstrap of 25/11/2026
/// (#536) approves valid submissions. Any other verdict bound to a job goes to people.
pub const PRODUCTION_MOCK_SCENARIOS: [&str; 1] = ["approve"];

/// Close any stale/legacy open or expired-lease job belonging to a bot or non-automatic review
/// level before claiming work (AC-02), taking the canonical work lock per work.
async fn drain_non_automatic_jobs(pool: &PgPool) -> Result<(), StoreError> {
    let works: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT j.work_id
           FROM work_evaluation_jobs j
           JOIN works w ON w.id = j.work_id
           JOIN principals pr ON pr.id = w.owner_id
           LEFT JOIN work_publications wp ON wp.work_id = j.work_id
           LEFT JOIN work_revision_moderation m
             ON m.work_id = j.work_id AND m.revision_id = j.revision_id
          WHERE (j.state = 'open' OR (j.state = 'leased' AND j.lease_expires_at <= now()))
            AND (pr.kind = 'bot'
                 OR COALESCE(wp.min_review_level, 'automatic') <> 'automatic'
                 OR COALESCE(m.review_level, 'automatic') <> 'automatic')",
    )
    .fetch_all(pool)
    .await
    .map_err(classify)?;
    for work_id in works {
        let mut tx = pool.begin().await.map_err(classify)?;
        let Some(owner) = lock_work(&mut tx, WorkId::from_uuid(work_id)).await? else {
            tx.rollback().await.map_err(classify)?;
            continue;
        };
        #[derive(sqlx::FromRow)]
        struct Candidate {
            id: Uuid,
            revision_id: Uuid,
            content_digest: String,
            is_submitted: bool,
            undecided: bool,
            decision_version: Option<i64>,
        }
        let rows: Vec<Candidate> = query_as(
            "SELECT j.id, j.revision_id, j.content_digest,
                    EXISTS (
                        SELECT 1 FROM work_review_targets t
                         WHERE t.work_id = j.work_id AND t.revision_id = j.revision_id
                           AND t.content_hash = j.content_digest AND t.submitted
                    ) AS is_submitted,
                    COALESCE(m.moderation = 'pending' AND m.provenance_kind IS NULL, false) AS undecided,
                    m.decision_version
               FROM work_evaluation_jobs j
               JOIN works w ON w.id = j.work_id
               JOIN principals pr ON pr.id = w.owner_id
               LEFT JOIN work_publications wp ON wp.work_id = j.work_id
               LEFT JOIN work_revision_moderation m
                 ON m.work_id = j.work_id AND m.revision_id = j.revision_id
              WHERE j.work_id = $1
                AND (j.state = 'open' OR (j.state = 'leased' AND j.lease_expires_at <= now()))
                AND (pr.kind = 'bot'
                     OR COALESCE(wp.min_review_level, 'automatic') <> 'automatic'
                     OR COALESCE(m.review_level, 'automatic') <> 'automatic')
              FOR UPDATE OF j",
        )
        .bind(work_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(classify)?;
        for row in rows {
            query(
                "UPDATE work_evaluation_jobs
                    SET state = $1, lease_expires_at = NULL, updated_at = now()
                  WHERE id = $2",
            )
            .bind(if row.is_submitted {
                "rerouted"
            } else {
                "withdrawn"
            })
            .bind(row.id)
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
            if row.is_submitted
                && row.undecided
                && let Some(decision_version) = row.decision_version
            {
                query(
                    "INSERT INTO moderation_cases (
                         id, subject_kind, work_id, revision_id, content_digest, decision_version,
                         target_content_owner, target_work_owner, origin, version, state,
                         created_at, updated_at
                     )
                     VALUES ($1, 'work_revision', $2, $3, $4, $5, $6, $6, 'human_policy', 1, 'queued', now(), now())
                     ON CONFLICT (work_id, revision_id) WHERE (state IN ('queued', 'claimed', 'escalated') AND subject_kind = 'work_revision')
                     DO NOTHING",
                )
                .bind(Uuid::now_v7())
                .bind(work_id)
                .bind(row.revision_id)
                .bind(&row.content_digest)
                .bind(decision_version)
                .bind(owner.as_uuid())
                .execute(&mut *tx)
                .await
                .map_err(classify)?;
            }
        }
        tx.commit().await.map_err(classify)?;
    }
    Ok(())
}

/// Claim the oldest eligible job while automation is enabled. A job whose lease expired is
/// reclaimed with the same evaluation id and the next `claim_generation`; every claim counts as
/// one attempt. `default_scenario` binds a mock verdict to the job durably on its first claim.
pub async fn claim_job(
    pool: &PgPool,
    worker_id: &str,
    lease_seconds: i64,
    default_scenario: Option<&str>,
) -> Result<Option<ClaimedJob>, StoreError> {
    drain_non_automatic_jobs(pool).await?;
    let mut tx = pool.begin().await.map_err(classify)?;
    let job: Option<ClaimedJob> = query_as(
        "WITH next AS (
             SELECT j.id
               FROM work_evaluation_jobs j
              WHERE j.available_at <= now()
                AND (j.state = 'open' OR (j.state = 'leased' AND j.lease_expires_at <= now()))
                AND EXISTS (SELECT 1 FROM moderation_automation_state a
                             WHERE a.id = 1 AND a.mode = 'enabled' AND a.work_review_policy <> 'human')
                AND EXISTS (SELECT 1 FROM work_review_targets t
                             WHERE t.work_id = j.work_id AND t.revision_id = j.revision_id
                               AND t.content_hash = j.content_digest AND t.policy_version = j.policy_version AND t.submitted)
                AND EXISTS (SELECT 1 FROM works w
                              JOIN principals pr ON pr.id = w.owner_id
                              LEFT JOIN work_publications wp ON wp.work_id = w.id
                              LEFT JOIN work_revision_moderation m
                                ON m.work_id = j.work_id AND m.revision_id = j.revision_id
                             WHERE w.id = j.work_id AND pr.kind = 'member'
                               AND COALESCE(wp.min_review_level, 'automatic') = 'automatic'
                               AND COALESCE(m.review_level, 'automatic') = 'automatic')
              ORDER BY j.available_at, j.id
              LIMIT 1
              FOR UPDATE SKIP LOCKED
         )
         UPDATE work_evaluation_jobs j
            SET state = 'leased',
                claim_generation = j.claim_generation + 1,
                attempts = j.attempts + 1,
                claimed_by = $1,
                lease_expires_at = now() + make_interval(secs => $2),
                scenario = COALESCE(j.scenario, $3),
                updated_at = now()
           FROM next
          WHERE j.id = next.id
      RETURNING j.id, j.work_id, j.revision_id, j.policy_version, j.content_digest,
                j.claim_generation, j.attempts, j.max_attempts, j.scenario",
    )
    .bind(worker_id)
    .bind(lease_seconds as f64)
    .bind(default_scenario)
    .fetch_optional(&mut *tx)
    .await
    .map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    Ok(job)
}

/// The scripted verdict for a claim: the job-bound scenario when `honoured` lists it. The mock
/// reads no content and calls nothing. An empty `honoured` (manual mode) is no evaluator: `None`,
/// so a scenario bound while the mock ran is never reused after a switch.
pub fn scripted_outcome(claim: &ClaimedJob, honoured: &[&str]) -> Option<WorkEvaluatorAnswer> {
    let scenario = claim.scenario.as_deref().map(str::trim)?;
    if !honoured.contains(&scenario) {
        return None;
    }
    match scenario {
        "approve" => Some(WorkEvaluatorAnswer::from_json(
            r#"{"verdict":"approve","message":"Tác phẩm được duyệt tự động trong chế độ thử nghiệm."}"#,
        )),
        "reject" => Some(WorkEvaluatorAnswer::from_json(
            r#"{"verdict":"reject","reason_code":"safety_policy","message":"Yêu cầu công khai đã bị từ chối theo kịch bản thử nghiệm. Kết quả này không đánh giá nội dung tác phẩm."}"#,
        )),
        "needs_admin" => Some(WorkEvaluatorAnswer::Uncertain),
        "invalid_output" => Some(WorkEvaluatorAnswer::InvalidOutput),
        "timeout" => Some(WorkEvaluatorAnswer::Timeout),
        "provider_error" => Some(WorkEvaluatorAnswer::ProviderError),
        _ => None,
    }
}

/// [`finish_answered_job`] for the scripted mock and for jobs without an evaluator.
pub async fn finish_job(
    pool: &PgPool,
    worker_id: &str,
    claim: &ClaimedJob,
    outcome: Option<WorkEvaluatorAnswer>,
    retry_backoff_seconds: i64,
) -> Result<JobOutcome, StoreError> {
    let by = AnsweredBy::Script;
    finish_answered_job(pool, worker_id, claim, outcome, by, retry_backoff_seconds).await
}

/// Apply the evaluator's answer for `claim` (`None`: no verdict, route to people) in one commit.
pub async fn finish_answered_job(
    pool: &PgPool,
    worker_id: &str,
    claim: &ClaimedJob,
    outcome: Option<WorkEvaluatorAnswer>,
    answered_by: AnsweredBy,
    retry_backoff_seconds: i64,
) -> Result<JobOutcome, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    let work = WorkId::from_uuid(claim.work_id);
    let revision = RevisionId::from_uuid(claim.revision_id);
    let evaluation = EvaluationId::from_uuid(claim.id);

    let Some(owner) = lock_work(&mut tx, work).await? else {
        // The work is gone (its jobs cascade); nothing to apply.
        tx.rollback().await.map_err(classify)?;
        return Ok(JobOutcome::Stale);
    };
    if super::publication::terminal_work(&mut tx, work).await? {
        return Ok(JobOutcome::Refused(EvaluationRefusal::TargetGone));
    }
    let automation = super::moderation::locked_automation(&mut tx).await?;
    let readiness = match answered_by {
        AnsweredBy::Script => EvaluatorReadiness::Mock536,
        AnsweredBy::Provider { .. } => EvaluatorReadiness::OpenAiUnqualified,
    };
    let human_origin = automation.human_queue_origin(readiness).or_else(|| {
        claim
            .exceeded_attempt_budget()
            .then_some(CaseOrigin::RetriesExhausted)
    });

    // The claim fence: still leased by this exact claim.
    let held: Option<(String, i64, Option<String>)> = query_as(
        "SELECT state, claim_generation, claimed_by
           FROM work_evaluation_jobs
          WHERE id = $1 AND work_id = $2 AND revision_id = $3 AND content_digest = $4
            AND policy_version = $5 AND lease_expires_at > clock_timestamp()
          FOR UPDATE",
    )
    .bind(claim.id)
    .bind(claim.work_id)
    .bind(claim.revision_id)
    .bind(&claim.content_digest)
    .bind(claim.policy_version)
    .fetch_optional(&mut *tx)
    .await
    .map_err(classify)?;
    let holds = held.as_ref().is_some_and(|(state, generation, by)| {
        state == "leased"
            && *generation == claim.claim_generation
            && by.as_deref() == Some(worker_id)
    });
    if !holds {
        tx.rollback().await.map_err(classify)?;
        return Ok(JobOutcome::Stale);
    }

    let (publication, moderation, _) =
        super::publication::load_paired_state(&mut tx, owner, work).await?;

    let raw_owner_kind: String =
        sqlx::query_scalar("SELECT kind FROM principals WHERE id = $1")
            .bind(owner.as_uuid())
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
    let owner_kind = crate::domain::principal::PrincipalKind::parse(&raw_owner_kind)
        .ok_or_else(|| integrity("stored principal kind", raw_owner_kind))?;
    let requires_human_level = owner_kind == crate::domain::principal::PrincipalKind::Bot
        || moderation.facts().min_review_level.requires_human()
        || moderation
            .revision_decision(revision)
            .is_some_and(|d| d.review_level.requires_human());

    let human_origin = human_origin
        .or_else(|| requires_human_level.then_some(CaseOrigin::HumanPolicy))
        .or_else(|| {
            publication
                .facts()
                .revisions
                .iter()
                .find(|r| r.snapshot.revision == revision)
                .filter(|r| {
                    let content = r.snapshot.content.content();
                    crate::domain::work_image::ImageReferences::of(content.document())
                        .needs_human(content.title().as_str(), content.document().source())
                })
                .map(|_| CaseOrigin::HumanPolicy)
        });

    // Human routing or no verdict leaves the revision pending for a human decision.
    let outcome = if human_origin.is_some() {
        None
    } else {
        outcome
    };
    let Some(answer) = outcome else {
        let public = publication.facts().has_public_intent(revision)
            && moderation.facts().policy.get() == claim.policy_version;
        let (rerouted, undecided) = moderation.reroute_to_humans();
        query(
            "UPDATE work_evaluation_jobs
                SET state = $1, lease_expires_at = NULL, updated_at = now()
              WHERE id = $2",
        )
        .bind(if public { "rerouted" } else { "withdrawn" })
        .bind(claim.id)
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
        let origin = human_origin.unwrap_or(CaseOrigin::EvaluatorUncertain);
        if public && undecided.contains(&revision) {
            open_work_case(&mut tx, rerouted.facts(), owner, revision, origin).await?;
        }
        tx.commit().await.map_err(classify)?;
        return Ok(if origin == CaseOrigin::RetriesExhausted {
            JobOutcome::Exhausted
        } else {
            JobOutcome::Rerouted
        });
    };

    let digest = ContentHash::parse(&claim.content_digest)
        .ok_or_else(|| integrity("invalid digest in job", &claim.content_digest))?;
    let policy = PolicyVersion::new(claim.policy_version)
        .ok_or_else(|| integrity("invalid policy version in job", claim.policy_version))?;
    let outcome = answer.outcome();
    let result = EvaluatorResult {
        evaluation_id: evaluation,
        target: EvaluationTarget::WorkRevision {
            work,
            revision,
            digest,
        },
        policy,
        outcome,
    };

    let transition = match moderation.apply_evaluator_result(
        &publication,
        Some(EvaluatorCapability::under(automation.mode())),
        &result,
    ) {
        Ok(t) => t,
        Err(ModerationError::Refused(refusal)) => {
            // The result has no effect on decisions or pointers; the job closes with the reason.
            let state = match refusal {
                EvaluationRefusal::Withdrawn => "withdrawn",
                EvaluationRefusal::AutomationPaused | EvaluationRefusal::HumanReviewRequired => {
                    "rerouted"
                }
                EvaluationRefusal::TargetGone
                | EvaluationRefusal::Overridden
                | EvaluationRefusal::StalePolicy
                | EvaluationRefusal::Superseded => "withdrawn",
                _ => "quarantined",
            };
            query(
                "UPDATE work_evaluation_jobs
                    SET state = $1, last_error = $2, lease_expires_at = NULL, updated_at = now()
                  WHERE id = $3",
            )
            .bind(state)
            .bind(refusal.as_str())
            .bind(claim.id)
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
            tx.commit().await.map_err(classify)?;
            return Ok(JobOutcome::Refused(refusal));
        }
        Err(other) => {
            tx.rollback().await.map_err(classify)?;
            return Err(integrity("evaluator result rejected", format!("{other:?}")));
        }
    };

    if transition.outcome == AppliedEvaluation::Retryable {
        let error = match outcome {
            EvaluatorOutcome::Timeout => "timeout",
            _ => "provider_error",
        };
        query(
            "UPDATE work_evaluation_jobs
                SET state = 'failed', last_error = $1, lease_expires_at = NULL, updated_at = now()
              WHERE id = $2",
        )
        .bind(error)
        .bind(claim.id)
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
        if claim.attempts < claim.max_attempts {
            // A business retry opens a fresh evaluation id for the same submission and policy;
            // the attempt count carries over (3 per submission and policy by default).
            let (_, ticket) = transition
                .moderation
                .reevaluate(&transition.publication, revision, EvaluationId::generate())
                .map_err(|e| integrity("reevaluate after retryable failure", format!("{e:?}")))?;
            query(
                "INSERT INTO work_evaluation_jobs (
                     id, work_id, revision_id, content_digest, policy_version, state,
                     claim_generation, attempts, max_attempts, scenario, available_at,
                     created_at, updated_at
                 )
                 VALUES ($1, $2, $3, $4, $5, 'open', 0, $6, $7, $8,
                         now() + make_interval(secs => $9), now(), now())",
            )
            .bind(ticket.id.as_uuid())
            .bind(claim.work_id)
            .bind(claim.revision_id)
            .bind(&claim.content_digest)
            .bind(ticket.policy.get())
            .bind(claim.attempts)
            .bind(claim.max_attempts)
            .bind(claim.scenario.as_deref())
            .bind((retry_backoff_seconds * i64::from(claim.attempts)) as f64)
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
            tx.commit().await.map_err(classify)?;
            return Ok(JobOutcome::Retried);
        }
        open_work_case(
            &mut tx,
            transition.moderation.facts(),
            owner,
            revision,
            CaseOrigin::RetriesExhausted,
        )
        .await?;
        tx.commit().await.map_err(classify)?;
        return Ok(JobOutcome::Exhausted);
    }

    // A decided outcome: decision, history, pointers and job state in this commit.
    let next_pub = transition.publication.facts();
    let next_mod = transition.moderation.facts();
    let (evaluator_kind, evaluator_model) = match answered_by {
        AnsweredBy::Script => {
            let mock = claim
                .scenario
                .as_deref()
                .is_some_and(|scenario| MOCK_SCENARIOS.contains(&scenario));
            (mock.then_some("ai_mock"), None)
        }
        AnsweredBy::Provider { model } => (Some("ai_real"), Some(model)),
    };
    write_decision(
        &mut tx,
        next_pub,
        next_mod,
        revision,
        DecisionSource {
            evaluation: Some(evaluation),
            evaluator_message: answer.message(),
            evaluator_kind,
            evaluator_model,
            ..Default::default()
        },
    )
    .await?;
    write_publication_pointers(&mut tx, next_pub).await?;
    apply_pointer_effect(&mut tx, work, transition.effects.pointer).await?;
    super::moderation_write::close_stale_work_cases(&mut tx, work).await?;
    sync_job_states(&mut tx, next_mod).await?;
    if let AppliedEvaluation::NeedsAdmin { cause } = transition.outcome {
        let origin = match cause {
            crate::domain::moderation::NeedsAdminCause::Uncertain => CaseOrigin::EvaluatorUncertain,
            crate::domain::moderation::NeedsAdminCause::InvalidOutput => CaseOrigin::InvalidOutput,
        };
        open_work_case(&mut tx, next_mod, owner, revision, origin).await?;
    }
    tx.commit().await.map_err(classify)?;
    Ok(JobOutcome::Applied(transition.outcome))
}
