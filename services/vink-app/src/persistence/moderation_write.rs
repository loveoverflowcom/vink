//! The locked reads and the writes of work moderation (#159): one lock order, one decision writer
//! and one case writer for the author path, the evaluation worker and human reviewers.
//!
//! Lock order (same as the author commands in `publication.rs`, discussion and endorsement):
//! `publications` FOR UPDATE -> `work_publications` FOR UPDATE -> `works` FOR SHARE -> the
//! reviewer's admin seat or appointment FOR SHARE ([`super::moderation_directory`]) ->
//! `principals` FOR UPDATE (standing fence of the actor, and of a bot author a person decides on,
//! in ascending ID order) -> `moderation_automation_state` FOR SHARE ->
//! `work_evaluation_jobs` FOR UPDATE -> `moderation_cases` FOR UPDATE. Every command on one work
//! takes the prefix it needs in this order. `work_publications` always has a row once a revision
//! was submitted (request-public writes it), so the work lock never degenerates to nothing for a
//! work that has jobs or cases.
//!
//! A change of automation or authority reaches many works, so it holds no work lock:
//! - Changing automation locks its row FOR UPDATE, then jobs, then cases. A submission or an
//!   evaluation holds that row FOR SHARE and finishes first. A verdict writes no open job.
//! - [`revalidate_claims`] locks claimed cases in ID order. Without a claimant it can meet a
//!   verdict that closes a second case of its work in the other order; PostgreSQL then aborts
//!   one of the two, whole (#1486).

use sqlx::{PgConnection, query, query_as, query_scalar};
use time::OffsetDateTime;
use uuid::Uuid;

use super::error::{classify, integrity};
use super::principal::locked_standing;
use crate::application::ports::StoreError;
use crate::domain::ids::{
    AppealId, CaseId, EvaluationId, GrantId, PrincipalId, RevisionId, WorkId,
};
use crate::domain::moderation::authority::{
    AuthorityBasis, ModerationDirectory, ReviewCapability, ReviewTarget,
};
use crate::domain::moderation::automation::{
    Automation, AutomationMode, AutomationVersion, WorkReviewPolicy,
};
use crate::domain::moderation::case::{
    CaseFacts, CaseOrigin, CaseState, CaseVerdict, CaseVersion, CloseReason, InternalNote,
    NoteFacts, ReviewCase, ReviewSubject,
};
use crate::domain::moderation::{
    AdminVerdict, DecisionProvenance, DecisionVersion, JobState, NeedsAdminCause, ReviewLevel,
    RevisionDecisionFacts, WorkModerationFacts,
};
use crate::domain::notification::{Conclusion, WorkDecisionFacts, work_decided};
use crate::domain::principal::{PrincipalKind, Standing};
use crate::domain::publication::{Moderation, PointerEffect, PublicationFacts};

/// Take the work prefix of the lock order. Returns the owner, or `None` for an unknown work.
pub(crate) async fn lock_work(
    conn: &mut PgConnection,
    work: WorkId,
) -> Result<Option<PrincipalId>, StoreError> {
    let _: Option<Uuid> =
        query_scalar("SELECT revision_id FROM publications WHERE work_id = $1 FOR UPDATE")
            .bind(work.as_uuid())
            .fetch_optional(&mut *conn)
            .await
            .map_err(classify)?;
    let _: Option<Uuid> =
        query_scalar("SELECT work_id FROM work_publications WHERE work_id = $1 FOR UPDATE")
            .bind(work.as_uuid())
            .fetch_optional(&mut *conn)
            .await
            .map_err(classify)?;
    let owner: Option<Uuid> = query_scalar(
        "SELECT owner_id FROM works WHERE id = $1
          AND NOT EXISTS (SELECT 1 FROM account_deletions d WHERE d.principal_id = works.owner_id)
          FOR SHARE",
    )
    .bind(work.as_uuid())
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?;
    Ok(owner.map(PrincipalId::from_uuid))
}

/// The mode without a lock, for a read or under a lock the caller already holds.
pub(super) async fn load_automation(conn: &mut PgConnection) -> Result<Automation, StoreError> {
    select_automation(conn, false).await
}

/// A share lock fences author submissions and worker results against concurrent policy changes.
pub(super) async fn locked_automation(conn: &mut PgConnection) -> Result<Automation, StoreError> {
    select_automation(conn, true).await
}

async fn select_automation(conn: &mut PgConnection, lock: bool) -> Result<Automation, StoreError> {
    let sql = if lock {
        "SELECT mode, work_review_policy, version FROM moderation_automation_state WHERE id = 1 FOR SHARE"
    } else {
        "SELECT mode, work_review_policy, version FROM moderation_automation_state WHERE id = 1"
    };
    let (mode, policy, version): (String, String, i64) = query_as(sql)
        .fetch_one(&mut *conn)
        .await
        .map_err(classify)?;
    let mode = match mode.as_str() {
        "enabled" => AutomationMode::Enabled,
        "paused" => AutomationMode::Paused,
        other => return Err(integrity("unknown automation mode", other)),
    };
    let policy = WorkReviewPolicy::parse(&policy)
        .ok_or_else(|| integrity("invalid Work review policy", policy))?;
    let version = AutomationVersion::new(version)
        .ok_or_else(|| integrity("invalid automation version", version))?;
    Ok(Automation::restore(mode, policy, version))
}

/// Persist the publication pointers the core produced (readable, hidden, review-withdrawn page,
/// once-public set and epoch). Audience, lifecycle and intent stay with the author commands.
pub(crate) async fn write_publication_pointers(
    conn: &mut PgConnection,
    facts: &PublicationFacts,
) -> Result<(), StoreError> {
    let ever_public: Vec<Uuid> = facts.ever_public.iter().map(|r| r.as_uuid()).collect();
    query(
        "UPDATE work_publications
            SET pointer_revision_id = $1,
                pointer_intent_generation = $2,
                hidden_revision_id = $3,
                hidden_intent_generation = $4,
                review_withdrawn_revision_id = $5,
                review_withdrawn_intent_generation = $6,
                ever_public = $7,
                public_epoch = $8,
                updated_at = now()
          WHERE work_id = $9",
    )
    .bind(facts.pointer.map(|p| p.revision.as_uuid()))
    .bind(facts.pointer.map(|p| p.intent_generation.get()))
    .bind(facts.hidden.map(|p| p.revision.as_uuid()))
    .bind(facts.hidden.map(|p| p.intent_generation.get()))
    .bind(facts.review_withdrawn.map(|p| p.revision.as_uuid()))
    .bind(facts.review_withdrawn.map(|p| p.intent_generation.get()))
    .bind(&ever_public)
    .bind(facts.public_epoch.get())
    .bind(facts.work.as_uuid())
    .execute(&mut *conn)
    .await
    .map_err(classify)?;
    Ok(())
}

/// Verify in Rust (CHOICE-03 A, paired with the `publications_review_level_check` trigger) that a
/// bot work or non-automatic review-level target is only published with a qualifying human approval.
/// A suspended bot publishes nothing (Q7). Every command refuses earlier with its own answer and
/// already holds this row; the check here stops a later path that forgets to ask.
async fn verify_pointer_review_level(
    conn: &mut PgConnection,
    work: WorkId,
    revision: RevisionId,
) -> Result<(), StoreError> {
    let owner_row: Option<(Uuid, String, String)> = query_as(
        "SELECT w.owner_id, pr.kind, COALESCE(wp.min_review_level, 'automatic')
           FROM works w
           JOIN principals pr ON pr.id = w.owner_id
           LEFT JOIN work_publications wp ON wp.work_id = w.id
          WHERE w.id = $1",
    )
    .bind(work.as_uuid())
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?;
    let Some((owner, raw_kind, raw_work_level)) = owner_row else {
        return Err(integrity("publication pointer for unknown work", work));
    };
    let owner_kind = PrincipalKind::parse(&raw_kind)
        .ok_or_else(|| integrity("stored principal kind", raw_kind))?;
    let work_level = ReviewLevel::parse(&raw_work_level)
        .ok_or_else(|| integrity("stored work review level", raw_work_level))?;
    if owner_kind == PrincipalKind::Bot
        && locked_standing(&mut *conn, PrincipalId::from_uuid(owner)).await? != Standing::Active
    {
        return Err(integrity("publication pointer of a suspended bot", work));
    }

    let rev_row: Option<(String, Option<String>, Option<String>, String)> = query_as(
        "SELECT moderation, provenance_kind, admin_verdict, review_level
           FROM work_revision_moderation
          WHERE work_id = $1 AND revision_id = $2",
    )
    .bind(work.as_uuid())
    .bind(revision.as_uuid())
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?;
    let rev_level = match &rev_row {
        Some((_, _, _, raw)) => {
            ReviewLevel::parse(raw).ok_or_else(|| integrity("stored revision review level", raw))?
        }
        None => ReviewLevel::Automatic,
    };
    let required = work_level.effective(rev_level, owner_kind);
    if !required.requires_human() {
        return Ok(());
    }
    let satisfied = rev_row
        .as_ref()
        .is_some_and(|(moderation, prov, verdict, _)| {
            moderation == "approved"
                && verdict.as_deref() == Some("approve")
                && match required {
                    ReviewLevel::Automatic => true,
                    ReviewLevel::Moderator => {
                        matches!(prov.as_deref(), Some("moderator" | "admin"))
                    }
                    ReviewLevel::Admin => prov.as_deref() == Some("admin"),
                }
        });
    if !satisfied {
        return Err(integrity(
            "publication pointer blocked by review level",
            format!(
                "work={work} revision={revision} required={}",
                required.as_str()
            ),
        ));
    }
    Ok(())
}

/// Apply the pointer effect on the public projection, with the metadata frozen on the revision.
pub(crate) async fn apply_pointer_effect(
    conn: &mut PgConnection,
    work: WorkId,
    effect: PointerEffect,
) -> Result<(), StoreError> {
    match effect {
        PointerEffect::Set(p) => {
            verify_pointer_review_level(conn, work, p.revision).await?;
            let meta_id: Option<Uuid> = query_scalar(
                "SELECT metadata_snapshot_id FROM revisions WHERE id = $1 AND work_id = $2",
            )
            .bind(p.revision.as_uuid())
            .bind(work.as_uuid())
            .fetch_one(&mut *conn)
            .await
            .map_err(classify)?;
            query(
                "INSERT INTO publications (work_id, revision_id, generation, published_at, metadata_snapshot_id)
                 VALUES ($1, $2, $3, now(), $4)
                 ON CONFLICT (work_id) DO UPDATE SET
                     revision_id = EXCLUDED.revision_id,
                     generation = EXCLUDED.generation,
                     published_at = EXCLUDED.published_at,
                     metadata_snapshot_id = EXCLUDED.metadata_snapshot_id",
            )
            .bind(work.as_uuid())
            .bind(p.revision.as_uuid())
            .bind(p.intent_generation.get())
            .bind(meta_id)
            .execute(&mut *conn)
            .await
            .map_err(classify)?;
        }
        PointerEffect::Clear => {
            let cleared = query("DELETE FROM publications WHERE work_id = $1")
                .bind(work.as_uuid())
                .execute(&mut *conn)
                .await
                .map_err(classify)?;
            super::notification::work_left_public(conn, work, cleared.rows_affected()).await?;
        }
        PointerEffect::Unchanged => {}
    }
    Ok(())
}

const fn moderation_str(moderation: Moderation) -> Option<&'static str> {
    match moderation {
        Moderation::Unsubmitted => None,
        Moderation::Pending => Some("pending"),
        Moderation::Approved => Some("approved"),
        Moderation::Rejected => Some("rejected"),
        Moderation::NeedsAdmin => Some("needs_admin"),
    }
}

const fn verdict_str(verdict: AdminVerdict) -> &'static str {
    match verdict {
        AdminVerdict::Approve => "approve",
        AdminVerdict::Reject => "reject",
    }
}

const fn cause_str(cause: NeedsAdminCause) -> &'static str {
    match cause {
        NeedsAdminCause::Uncertain => "uncertain",
        NeedsAdminCause::InvalidOutput => "invalid_output",
    }
}

/// Where a decision came from, for the history row.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DecisionSource<'a> {
    pub evaluator_message: Option<&'a crate::domain::moderation::AuthorMessage>,
    pub appeal: Option<AppealId>,
    pub evaluation: Option<EvaluationId>,
    pub case: Option<CaseId>,
    pub correction: bool,
    pub historical_correction: bool,
    pub publicly_withdrawn: bool,
    pub evaluator_kind: Option<&'static str>,
    pub evaluator_model: Option<&'static str>,
}

/// Write the revision's decision exactly as the core holds it (version, policy, provenance and
/// the publication's moderation state) and append the history row for that version. The row is
/// upserted: a resubmission after a private withdrawal keeps the core's version, never resets it.
pub(crate) async fn write_decision(
    conn: &mut PgConnection,
    publication: &PublicationFacts,
    moderation: &WorkModerationFacts,
    revision: RevisionId,
    source: DecisionSource<'_>,
) -> Result<(), StoreError> {
    let revision_moderation = publication
        .revisions
        .iter()
        .find(|r| r.snapshot.revision == revision)
        .map(|r| r.moderation)
        .ok_or_else(|| integrity("decision for unsubmitted revision", revision))?;
    let state = moderation_str(revision_moderation)
        .ok_or_else(|| integrity("decision for unsubmitted revision", revision))?;
    let decision: &RevisionDecisionFacts = moderation
        .revisions
        .iter()
        .find(|r| r.revision == revision)
        .ok_or_else(|| integrity("decision facts missing", revision))?;
    // P-11b (#346): the latest conclusion recorded for this revision at a version not above this
    // one, read before this write replaces the current row. Legacy approvals may exist only in
    // the current row, so both sources are read.
    let prior: Option<String> = query_scalar(
        "SELECT moderation FROM (
             SELECT moderation, decision_version FROM work_revision_moderation
              WHERE work_id = $1 AND revision_id = $2
             UNION ALL
             SELECT moderation, decision_version FROM work_revision_decision_history
              WHERE work_id = $1 AND revision_id = $2
         ) d
          WHERE moderation IN ('approved', 'rejected') AND decision_version <= $3
          ORDER BY decision_version DESC
          LIMIT 1",
    )
    .bind(publication.work.as_uuid())
    .bind(revision.as_uuid())
    .bind(decision.version.get())
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?;
    let prior = match prior.as_deref() {
        None => None,
        Some("approved") => Some(Conclusion::Approved),
        Some("rejected") => Some(Conclusion::Rejected),
        Some(other) => return Err(integrity("stored decision conclusion", other)),
    };

    let mut kind = None;
    let mut reason_code = None;
    let mut cause = None;
    let mut actor = None;
    let mut verdict = None;
    let mut reason = None;
    let mut grant = None;
    let mut reason_kind = None;
    match &decision.provenance {
        None => {}
        Some(DecisionProvenance::AiApproved) => kind = Some("ai_approved"),
        Some(DecisionProvenance::AiRejected(code)) => {
            kind = Some("ai_rejected");
            reason_code = Some(code.as_str());
        }
        Some(DecisionProvenance::AiNeedsAdmin(c)) => {
            kind = Some("ai_needs_admin");
            cause = Some(cause_str(*c));
        }
        Some(DecisionProvenance::Admin {
            actor: a,
            verdict: v,
            reason: r,
        }) => {
            kind = Some("admin");
            actor = Some(a.as_uuid());
            verdict = Some(verdict_str(*v));
            reason = Some(r.as_str().to_owned());
            reason_kind = r.kind().map(|kind| kind.as_str());
        }
        Some(DecisionProvenance::Moderator {
            actor: a,
            grant: g,
            verdict: v,
            reason: r,
        }) => {
            kind = Some("moderator");
            actor = Some(a.as_uuid());
            verdict = Some(verdict_str(*v));
            reason = Some(r.as_str().to_owned());
            reason_kind = r.kind().map(|kind| kind.as_str());
            grant = Some(g.as_uuid());
        }
        Some(DecisionProvenance::PolicyRereview) => kind = Some("policy_rereview"),
        Some(DecisionProvenance::LegacyBootstrap) => kind = Some("legacy_bootstrap"),
    }

    // Legacy approvals may only have a current row. Preserve the exact recorded predecessor
    // before any writer replaces it. A missing evaluator or case stays missing.
    query(
        "INSERT INTO work_revision_decision_history
            (id, work_id, revision_id, decision_version, moderation, policy_version,
             review_level, provenance_kind, policy_reason_code, needs_admin_cause, actor_id,
             moderator_grant_id, reason, reason_kind, created_at, legacy_evidence)
         SELECT $4, work_id, revision_id, decision_version, moderation, policy_version,
                review_level, provenance_kind, policy_reason_code, needs_admin_cause, admin_actor,
                moderator_grant_id, admin_reason, reason_kind, updated_at, true
           FROM work_revision_moderation
          WHERE work_id = $1 AND revision_id = $2 AND decision_version < $3
         ON CONFLICT (work_id, revision_id, decision_version) DO NOTHING",
    )
    .bind(publication.work.as_uuid())
    .bind(revision.as_uuid())
    .bind(decision.version.get())
    .bind(Uuid::now_v7())
    .execute(&mut *conn)
    .await
    .map_err(classify)?;

    query(
        "INSERT INTO work_revision_moderation (
             work_id, revision_id, decision_version, moderation, policy_version,
             review_level, provenance_kind, policy_reason_code, needs_admin_cause,
             admin_actor, admin_verdict, admin_reason, moderator_grant_id, reason_kind,
             created_at, updated_at
         )
         VALUES ($1, $2, $3, $4, $5, $13, $6, $7, $8, $9, $10, $11, $12, $14, now(), now())
         ON CONFLICT (work_id, revision_id) DO UPDATE SET
             decision_version = EXCLUDED.decision_version,
             moderation = EXCLUDED.moderation,
             policy_version = EXCLUDED.policy_version,
             review_level = CASE
                 WHEN review_level_rank(work_revision_moderation.review_level) < review_level_rank(EXCLUDED.review_level)
                     THEN EXCLUDED.review_level
                 ELSE work_revision_moderation.review_level
             END,
             provenance_kind = EXCLUDED.provenance_kind,
             policy_reason_code = EXCLUDED.policy_reason_code,
             needs_admin_cause = EXCLUDED.needs_admin_cause,
             admin_actor = EXCLUDED.admin_actor,
             admin_verdict = EXCLUDED.admin_verdict,
             admin_reason = EXCLUDED.admin_reason,
             reason_kind = EXCLUDED.reason_kind,
             moderator_grant_id = EXCLUDED.moderator_grant_id,
             updated_at = now()",
    )
    .bind(publication.work.as_uuid())
    .bind(revision.as_uuid())
    .bind(decision.version.get())
    .bind(state)
    .bind(decision.policy.get())
    .bind(kind)
    .bind(reason_code)
    .bind(cause)
    .bind(actor)
    .bind(verdict)
    .bind(reason.as_deref())
    .bind(grant)
    .bind(decision.review_level.as_str())
    .bind(reason_kind)
    .execute(&mut *conn)
    .await
    .map_err(classify)?;

    // A resubmission keeps the version of a still-pending revision: the history already holds it.
    let inserted = query(
        "INSERT INTO work_revision_decision_history (
             id, work_id, revision_id, decision_version, moderation, policy_version,
             review_level, provenance_kind, policy_reason_code, needs_admin_cause, actor_id,
             moderator_grant_id, reason, evaluation_id, case_id, appeal_id, evaluator_message,
             is_correction, publicly_withdrawn, evaluator_kind, evaluator_model, reason_kind, created_at
         )
         VALUES ($1, $2, $3, $4, $5, $6, $21, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                 $17, $18, $19, $20, $22, now())
         ON CONFLICT (work_id, revision_id, decision_version) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(publication.work.as_uuid())
    .bind(revision.as_uuid())
    .bind(decision.version.get())
    .bind(state)
    .bind(decision.policy.get())
    .bind(kind)
    .bind(reason_code)
    .bind(cause)
    .bind(actor)
    .bind(grant)
    .bind(reason.as_deref())
    .bind(source.evaluation.map(|e| e.as_uuid()))
    .bind(source.case.map(|c| c.as_uuid()))
    .bind(source.appeal.map(|a| a.as_uuid()))
    .bind(source.evaluator_message.map(|message| message.as_str()))
    .bind(source.correction)
    .bind(source.publicly_withdrawn)
    .bind(source.evaluator_kind)
    .bind(source.evaluator_model)
    .bind(decision.review_level.as_str())
    .bind(reason_kind)
    .execute(&mut *conn)
    .await
    .map_err(classify)?;
    if inserted.rows_affected() == 0 {
        if source.appeal.is_some() || source.correction {
            return Err(integrity(
                "appeal conclusion or correction must create a new decision",
                revision,
            ));
        }
        return Ok(());
    }
    // A correction to an older revision while another is public stays in the review record.
    if source.historical_correction {
        return Ok(());
    }
    // Every decision path (evaluation, human case, appeal, author resubmission) passes here, so
    // the notice commits with the decision it reports or not at all.
    super::notification::emit(
        conn,
        work_decided(WorkDecisionFacts {
            work: publication.work,
            revision,
            owner: publication.owner,
            decision_version: decision.version.get(),
            moderation: revision_moderation,
            prior,
            appeal_concluded: source.appeal.is_some(),
        }),
    )
    .await?;
    Ok(())
}

/// Persist job states the core moved away from `Open` (applied, failed, withdrawn, rerouted).
/// A job another path already finished keeps its state.
pub(crate) async fn sync_job_states(
    conn: &mut PgConnection,
    moderation: &WorkModerationFacts,
) -> Result<(), StoreError> {
    for job in &moderation.jobs {
        if job.state == JobState::Open {
            continue;
        }
        query(
            "UPDATE work_evaluation_jobs
                SET state = $1, lease_expires_at = NULL, updated_at = now()
              WHERE id = $2 AND state IN ('open', 'leased')",
        )
        .bind(job.state.as_str())
        .bind(job.id.as_uuid())
        .execute(&mut *conn)
        .await
        .map_err(classify)?;
    }
    Ok(())
}

pub(crate) const fn origin_str(origin: CaseOrigin) -> &'static str {
    match origin {
        CaseOrigin::EvaluatorUncertain => "evaluator_uncertain",
        CaseOrigin::InvalidOutput => "invalid_output",
        CaseOrigin::RetriesExhausted => "retries_exhausted",
        CaseOrigin::AutomationPaused => "automation_paused",
        CaseOrigin::HumanPolicy => "human_policy",
        CaseOrigin::PolicyRereview => "policy_rereview",
        CaseOrigin::ReviewerIntervention => "reviewer_intervention",
    }
}

/// Open the human case for a revision at its current decision version, unless one is open.
pub(crate) async fn open_work_case(
    conn: &mut PgConnection,
    moderation: &WorkModerationFacts,
    owner: PrincipalId,
    revision: RevisionId,
    origin: CaseOrigin,
) -> Result<(), StoreError> {
    let decision = moderation
        .revisions
        .iter()
        .find(|r| r.revision == revision)
        .ok_or_else(|| integrity("case for undecided revision facts", revision))?;
    // A resubmission may raise the level without changing the decision version. In
    // the same work transaction, fence the old Product claim on this exact pending
    // revision. Never disturb a Staff claim or an intervention on a different pointer.
    let admin_only = moderation.min_review_level.max(decision.review_level) == ReviewLevel::Admin;
    query(
        "INSERT INTO moderation_cases (
             id, subject_kind, work_id, revision_id, content_digest, decision_version,
             target_content_owner, target_work_owner, origin, version, state,
             created_at, updated_at
         )
         VALUES ($1, 'work_revision', $2, $3, $4, $5, $6, $6, $7, 1, 'queued', now(), now())
         ON CONFLICT (work_id, revision_id) WHERE (state IN ('queued', 'claimed', 'escalated') AND subject_kind = 'work_revision')
         DO UPDATE SET state = 'queued', version = moderation_cases.version + 1,
                       claimed_by = NULL, claimed_basis_kind = NULL, claimed_basis_grant_id = NULL,
                       updated_at = now()
         WHERE $8 AND moderation_cases.state = 'claimed' AND moderation_cases.claimed_basis_kind = 'grant'",
    )
    .bind(Uuid::now_v7())
    .bind(moderation.work.as_uuid())
    .bind(revision.as_uuid())
    .bind(decision.digest.as_str())
    .bind(decision.version.get())
    .bind(owner.as_uuid())
    .bind(origin_str(origin))
    .bind(admin_only)
    .execute(&mut *conn)
    .await
    .map_err(classify)?;
    Ok(())
}

/// Close open cases whose exact revision/decision lost its review authority.
pub(crate) async fn close_stale_work_cases(
    conn: &mut PgConnection,
    work: WorkId,
) -> Result<(), StoreError> {
    query(
        "UPDATE moderation_cases c
            SET state = 'closed', close_reason = 'withdrawn', version = version + 1,
                claimed_by = NULL, claimed_basis_kind = NULL, claimed_basis_grant_id = NULL,
                updated_at = now()
          WHERE c.work_id = $1 AND c.subject_kind = 'work_revision'
            AND c.state IN ('queued', 'claimed', 'escalated')
            AND NOT EXISTS (SELECT 1 FROM work_review_targets t
                             WHERE t.work_id = c.work_id AND t.revision_id = c.revision_id
                               AND t.content_hash = c.content_digest
                               AND t.decision_version = c.decision_version
                               AND (t.readable OR t.submitted))",
    )
    .bind(work.as_uuid())
    .execute(conn)
    .await
    .map_err(classify)?;
    Ok(())
}

/// Lock one case and restore it: the inverse of [`write_case`] over the same columns.
pub(super) async fn load_case_locked(
    conn: &mut PgConnection,
    case_id: CaseId,
) -> Result<Option<ReviewCase>, StoreError> {
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        subject_kind: String,
        work_id: Uuid,
        revision_id: Option<Uuid>,
        content_digest: Option<String>,
        comment_id: Option<Uuid>,
        decision_version: i64,
        target_content_owner: Uuid,
        target_work_owner: Uuid,
        origin: String,
        version: i64,
        state: String,
        claimed_by: Option<Uuid>,
        claimed_basis_kind: Option<String>,
        claimed_basis_grant_id: Option<Uuid>,
        concluded_by: Option<Uuid>,
        concluded_basis_kind: Option<String>,
        concluded_basis_grant_id: Option<Uuid>,
        concluded_verdict: Option<String>,
        close_reason: Option<String>,
    }

    let row: Option<Row> = query_as(
        "SELECT id, subject_kind, work_id, revision_id, content_digest, comment_id,
                decision_version, target_content_owner, target_work_owner, origin,
                version, state, claimed_by, claimed_basis_kind, claimed_basis_grant_id,
                concluded_by, concluded_basis_kind, concluded_basis_grant_id,
                concluded_verdict, close_reason
           FROM moderation_cases
          WHERE id = $1
          FOR UPDATE",
    )
    .bind(case_id.as_uuid())
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?;

    let Some(r) = row else { return Ok(None) };

    #[derive(sqlx::FromRow)]
    struct NoteRow {
        author_id: Uuid,
        note: String,
    }

    let note_rows: Vec<NoteRow> = query_as(
        "SELECT author_id, note FROM moderation_case_notes WHERE case_id = $1 ORDER BY created_at ASC",
    )
    .bind(case_id.as_uuid())
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;

    let mut notes = Vec::with_capacity(note_rows.len());
    for n in note_rows {
        let note = InternalNote::parse(&n.note)
            .map_err(|e| integrity("internal note parse failed", format!("{e:?}")))?;
        notes.push(NoteFacts {
            author: PrincipalId::from_uuid(n.author_id),
            note,
        });
    }

    let subject = match r.subject_kind.as_str() {
        "work_revision" => {
            let rev = r
                .revision_id
                .ok_or_else(|| integrity("work_revision case missing revision_id", r.id))?;
            let digest_str = r
                .content_digest
                .as_deref()
                .ok_or_else(|| integrity("work_revision case missing content_digest", r.id))?;
            let digest = crate::domain::revision::ContentHash::parse(digest_str)
                .ok_or_else(|| integrity("invalid content digest in case", digest_str))?;
            let dec = DecisionVersion::new(r.decision_version)
                .ok_or_else(|| integrity("invalid decision version in case", r.decision_version))?;
            ReviewSubject::WorkRevision {
                work: WorkId::from_uuid(r.work_id),
                revision: RevisionId::from_uuid(rev),
                digest,
                decision: dec,
            }
        }
        "comment" => {
            let comm = r
                .comment_id
                .ok_or_else(|| integrity("comment case missing comment_id", r.id))?;
            let dec =
                crate::domain::discussion::lifecycle::ModerationVersion::new(r.decision_version)
                    .ok_or_else(|| {
                        integrity("invalid moderation version in case", r.decision_version)
                    })?;
            ReviewSubject::Comment {
                work: WorkId::from_uuid(r.work_id),
                comment: crate::domain::ids::CommentId::from_uuid(comm),
                decision: dec,
            }
        }
        other => return Err(integrity("unknown subject kind in case", other)),
    };

    let target = ReviewTarget {
        capability: match r.subject_kind.as_str() {
            "work_revision" => ReviewCapability::Works,
            _ => ReviewCapability::Comments,
        },
        work: WorkId::from_uuid(r.work_id),
        content_owner: PrincipalId::from_uuid(r.target_content_owner),
        work_owner: PrincipalId::from_uuid(r.target_work_owner),
    };

    let origin = match r.origin.as_str() {
        "evaluator_uncertain" => CaseOrigin::EvaluatorUncertain,
        "invalid_output" => CaseOrigin::InvalidOutput,
        "retries_exhausted" => CaseOrigin::RetriesExhausted,
        "automation_paused" => CaseOrigin::AutomationPaused,
        "human_policy" => CaseOrigin::HumanPolicy,
        "policy_rereview" => CaseOrigin::PolicyRereview,
        "reviewer_intervention" => CaseOrigin::ReviewerIntervention,
        other => return Err(integrity("unknown case origin", other)),
    };

    let version =
        CaseVersion::new(r.version).ok_or_else(|| integrity("invalid case version", r.version))?;

    let state = match r.state.as_str() {
        "queued" => CaseState::Queued,
        "claimed" => {
            let by = r
                .claimed_by
                .ok_or_else(|| integrity("claimed case missing claimant", r.id))?;
            let basis = match r.claimed_basis_kind.as_deref() {
                Some("admin") => AuthorityBasis::Admin,
                Some("grant") => {
                    let g = r
                        .claimed_basis_grant_id
                        .ok_or_else(|| integrity("grant basis missing grant id", r.id))?;
                    AuthorityBasis::Grant(GrantId::from_uuid(g))
                }
                other => return Err(integrity("unknown claimed basis kind", other.unwrap_or(""))),
            };
            CaseState::Claimed {
                by: PrincipalId::from_uuid(by),
                basis,
            }
        }
        "escalated" => CaseState::Escalated,
        "concluded" => {
            let by = r
                .concluded_by
                .ok_or_else(|| integrity("concluded case missing concluded_by", r.id))?;
            let basis = match r.concluded_basis_kind.as_deref() {
                Some("admin") => AuthorityBasis::Admin,
                Some("grant") => {
                    let g = r
                        .concluded_basis_grant_id
                        .ok_or_else(|| integrity("grant basis missing grant id", r.id))?;
                    AuthorityBasis::Grant(GrantId::from_uuid(g))
                }
                other => {
                    return Err(integrity(
                        "unknown concluded basis kind",
                        other.unwrap_or(""),
                    ));
                }
            };
            let verdict = match r.concluded_verdict.as_deref() {
                Some("approve") => CaseVerdict::Approve,
                Some("reject") => CaseVerdict::Reject,
                other => return Err(integrity("unknown concluded verdict", other.unwrap_or(""))),
            };
            CaseState::Concluded {
                by: PrincipalId::from_uuid(by),
                basis,
                verdict,
            }
        }
        "closed" => {
            let close_reason = match r.close_reason.as_deref() {
                Some("withdrawn") => CloseReason::Withdrawn,
                Some("target_gone") => CloseReason::TargetGone,
                Some("superseded") => CloseReason::Superseded,
                other => return Err(integrity("unknown close reason", other.unwrap_or(""))),
            };
            CaseState::Closed(close_reason)
        }
        other => return Err(integrity("unknown case state", other)),
    };

    let case = ReviewCase::restore(CaseFacts {
        id: CaseId::from_uuid(r.id),
        subject,
        target,
        origin,
        version,
        state,
        notes,
    })
    .map_err(|e| integrity("review case restore failed", format!("{e:?}")))?;

    Ok(Some(case))
}

/// Persist a case transition under its version fence. Returns `false` when the stored version
/// moved (the caller answers a conflict). Notes are appended by the caller.
pub(crate) async fn write_case(
    conn: &mut PgConnection,
    next: &ReviewCase,
    expected: i64,
) -> Result<bool, StoreError> {
    let facts = next.facts();
    let basis_cols = |basis: AuthorityBasis| match basis {
        AuthorityBasis::Admin => ("admin", None),
        AuthorityBasis::Grant(g) => ("grant", Some(g.as_uuid())),
    };
    let (state, claimed_by, claimed_kind, claimed_grant) = match facts.state {
        CaseState::Queued => ("queued", None, None, None),
        CaseState::Escalated => ("escalated", None, None, None),
        CaseState::Claimed { by, basis } => {
            let (k, g) = basis_cols(basis);
            ("claimed", Some(by.as_uuid()), Some(k), g)
        }
        CaseState::Concluded { .. } => ("concluded", None, None, None),
        CaseState::Closed(_) => ("closed", None, None, None),
    };
    let (concluded_by, concluded_kind, concluded_grant, verdict) = match facts.state {
        CaseState::Concluded { by, basis, verdict } => {
            let (k, g) = basis_cols(basis);
            let v = match verdict {
                CaseVerdict::Approve => "approve",
                CaseVerdict::Reject => "reject",
            };
            (Some(by.as_uuid()), Some(k), g, Some(v))
        }
        _ => (None, None, None, None),
    };
    let close_reason = match facts.state {
        CaseState::Closed(reason) => Some(reason.as_str()),
        _ => None,
    };
    let updated = query(
        "UPDATE moderation_cases
            SET version = $1, state = $2,
                claimed_by = $3, claimed_basis_kind = $4, claimed_basis_grant_id = $5,
                concluded_by = $6, concluded_basis_kind = $7, concluded_basis_grant_id = $8,
                concluded_verdict = $9, close_reason = $10, updated_at = now()
          WHERE id = $11 AND version = $12",
    )
    .bind(facts.version.get())
    .bind(state)
    .bind(claimed_by)
    .bind(claimed_kind)
    .bind(claimed_grant)
    .bind(concluded_by)
    .bind(concluded_kind)
    .bind(concluded_grant)
    .bind(verdict)
    .bind(close_reason)
    .bind(facts.id.as_uuid())
    .bind(expected)
    .execute(&mut *conn)
    .await
    .map_err(classify)?;
    Ok(updated.rows_affected() == 1)
}

/// Re-check every claimed case whose claimant matches `filter` after a directory change
/// (revocation, removed admin seat, group membership): lost every basis -> back to the queue;
/// another live basis -> kept on it (MOD-11). `directory` is the state after the change.
pub(crate) async fn revalidate_claims(
    conn: &mut PgConnection,
    directory: &ModerationDirectory,
    claimant: Option<PrincipalId>,
    now: OffsetDateTime,
) -> Result<(), StoreError> {
    let ids: Vec<Uuid> = query_scalar(
        "SELECT id FROM moderation_cases
          WHERE state = 'claimed' AND ($1::uuid IS NULL OR claimed_by = $1)
          ORDER BY id",
    )
    .bind(claimant.map(|p| p.as_uuid()))
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;
    for id in ids {
        let Some(case) = load_case_locked(conn, CaseId::from_uuid(id)).await? else {
            continue;
        };
        let Ok(transition) = case.revalidate(directory, now) else {
            continue;
        };
        if transition.next.version() != case.version() {
            write_case(conn, &transition.next, case.version().get()).await?;
        }
    }
    Ok(())
}

/// Owner and current decision version of every pending revision whose open job was rerouted.
#[derive(sqlx::FromRow)]
pub(crate) struct ReroutedRevision {
    pub work_id: Uuid,
    pub revision_id: Uuid,
    pub content_digest: String,
    pub decision_version: i64,
    pub owner_id: Uuid,
}

/// Pause reroute (MOD-14) in the pausing commit: every open or leased job leaves the evaluator
/// and each still-undecided revision gets a human case at its current decision version.
pub(crate) async fn reroute_open_jobs(
    conn: &mut PgConnection,
    origin: CaseOrigin,
) -> Result<usize, StoreError> {
    let rows: Vec<ReroutedRevision> = query_as(
        "WITH rerouted AS (
             UPDATE work_evaluation_jobs
                SET state = 'rerouted', lease_expires_at = NULL, updated_at = now()
              WHERE state IN ('open', 'leased')
          RETURNING work_id, revision_id, content_digest
         )
         SELECT DISTINCT r.work_id, r.revision_id, r.content_digest, m.decision_version, w.owner_id
           FROM rerouted r
           JOIN works w ON w.id = r.work_id
           JOIN work_revision_moderation m
             ON m.work_id = r.work_id AND m.revision_id = r.revision_id
          WHERE m.moderation = 'pending' AND m.provenance_kind IS NULL
            AND EXISTS (SELECT 1 FROM work_review_targets t
                         WHERE t.work_id = r.work_id AND t.revision_id = r.revision_id
                           AND t.content_hash = r.content_digest AND t.submitted)",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;
    let count = rows.len();
    for row in rows {
        query(
            "INSERT INTO moderation_cases (
                 id, subject_kind, work_id, revision_id, content_digest, decision_version,
                 target_content_owner, target_work_owner, origin, version, state,
                 created_at, updated_at
             )
             VALUES ($1, 'work_revision', $2, $3, $4, $5, $6, $6, $7, 1, 'queued', now(), now())
             ON CONFLICT (work_id, revision_id) WHERE (state IN ('queued', 'claimed', 'escalated') AND subject_kind = 'work_revision')
             DO NOTHING",
        )
        .bind(Uuid::now_v7())
        .bind(row.work_id)
        .bind(row.revision_id)
        .bind(&row.content_digest)
        .bind(row.decision_version)
        .bind(row.owner_id)
        .bind(origin_str(origin))
        .execute(&mut *conn)
        .await
        .map_err(classify)?;
    }
    Ok(count)
}

/// Close open or leased evaluation jobs belonging to bots or works/revisions whose review level
/// is above `automatic` (AC-02). Still-submitted undecided revisions receive a `human_policy` case.
pub(crate) async fn reroute_non_automatic_jobs(
    conn: &mut PgConnection,
    work: Option<Uuid>,
    job: Option<Uuid>,
) -> Result<i64, StoreError> {
    // Automation changes hold the global fence. Workers hold the work lock and
    // pass a single work id. Count all closed jobs, even if no case is due.
    let closed: i64 = query_scalar(
        "WITH target_jobs AS (
             SELECT j.id,
                    EXISTS (
                        SELECT 1 FROM work_review_targets t
                         WHERE t.work_id = j.work_id AND t.revision_id = j.revision_id
                           AND t.content_hash = j.content_digest AND t.submitted
                    ) AS is_submitted
               FROM work_evaluation_jobs j
               JOIN works w ON w.id = j.work_id
               JOIN principals pr ON pr.id = w.owner_id
               LEFT JOIN work_publications wp ON wp.work_id = j.work_id
               LEFT JOIN work_revision_moderation m
                 ON m.work_id = j.work_id AND m.revision_id = j.revision_id
              WHERE ($1::uuid IS NULL OR j.work_id = $1)
                AND ($2::uuid IS NULL OR j.id = $2)
                AND j.state IN ('open', 'leased')
                AND (pr.kind = 'bot'
                     OR COALESCE(wp.min_review_level, 'automatic') <> 'automatic'
                     OR COALESCE(m.review_level, 'automatic') <> 'automatic')
         ),
         closed AS (
             UPDATE work_evaluation_jobs j
                SET state = CASE WHEN tj.is_submitted THEN 'rerouted' ELSE 'withdrawn' END,
                    lease_expires_at = NULL,
                    updated_at = now()
               FROM target_jobs tj
              WHERE j.id = tj.id AND j.state IN ('open', 'leased')
          RETURNING j.work_id, j.revision_id, j.content_digest, tj.is_submitted
         ), queued AS (
             INSERT INTO moderation_cases (
                 id, subject_kind, work_id, revision_id, content_digest, decision_version,
                 target_content_owner, target_work_owner, origin, version, state,
                 created_at, updated_at
             )
             SELECT gen_random_uuid(), 'work_revision', c.work_id, c.revision_id,
                    c.content_digest, m.decision_version, w.owner_id, w.owner_id,
                    'human_policy', 1, 'queued', now(), now()
               FROM closed c
               JOIN works w ON w.id = c.work_id
               JOIN work_revision_moderation m
                 ON m.work_id = c.work_id AND m.revision_id = c.revision_id
              WHERE c.is_submitted AND m.moderation = 'pending' AND m.provenance_kind IS NULL
             ON CONFLICT (work_id, revision_id) WHERE (state IN ('queued', 'claimed', 'escalated') AND subject_kind = 'work_revision')
             DO NOTHING
         )
         SELECT count(*) FROM closed",
    )
    .bind(work)
    .bind(job)
    .fetch_one(&mut *conn)
    .await
    .map_err(classify)?;
    Ok(closed)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    fn visit(dir: &Path, hits: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                visit(&path, hits);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "dev_seed.rs" || name == "tests.rs" {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let prod = text.split("\n#[cfg(test)]\n").next().unwrap_or(&text);
            let insert_needle = concat!("INSERT ", "INTO publications");
            let update_needle = concat!("UPDATE ", "publications");
            let has_write = prod.contains(insert_needle) || prod.contains(update_needle);
            if has_write {
                hits.push(path.display().to_string());
            }
        }
    }

    #[test]
    fn apply_pointer_effect_is_the_only_runtime_writer_to_publications() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("services/vink-app directory")
            .join("src");
        let mut hits = Vec::new();
        visit(&src, &mut hits);
        assert_eq!(hits.len(), 1, "unexpected publications writers: {hits:?}");
        assert!(
            hits[0].ends_with("persistence/moderation_write.rs"),
            "sole writer must be persistence/moderation_write.rs, got {hits:?}"
        );
    }
}
