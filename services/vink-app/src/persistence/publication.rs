//! PostgreSQL persistence adapter for author publication commands and paired moderation facts (PUB-RUNTIME-01, #158).

use std::future::Future;

use sha2::{Digest, Sha256};
use sqlx::types::Json;
use sqlx::{PgConnection, query, query_as, query_scalar};
use time::OffsetDateTime;
use uuid::Uuid;

use super::appeals::{self, AppealRecord};
use super::error::{classify, integrity};
use super::moderation_write::{
    DecisionSource, apply_pointer_effect, open_work_case, write_decision,
};
use super::notification_reads::{VersionedWorkDecision, author_work_decisions};
use super::postgres::PgStore;
use super::principal::{locked_standing, locked_standing_and_kind};
use super::snapshot::read_snapshot;
use super::taxonomy::{SnapshotCapture, capture_metadata_snapshot};
use crate::application::moderation::{
    ModerationPlanError, plan_author_publication, plan_author_publication_with_level,
};
use crate::application::ports::{
    AuthorPublicRequestOutcome, AuthorPublicationStateFacts, AuthorPublicationStore,
    AuthorSnapshotCapture, AuthorWithdrawal, AuthorWithdrawalOutcome, AuthorWithdrawalResult,
    BoundPrincipal, CaptureSnapshotOutcome, RequestPublicOutcome, StoreError,
};
use crate::domain::document::{DocumentData, Title};
use crate::domain::draft::DraftVersion;
use crate::domain::ids::{EvaluationId, GrantId, PrincipalId, RevisionId, WorkId};
use crate::domain::moderation::automation::EvaluatorReadiness;
use crate::domain::moderation::case::CaseOrigin;
use crate::domain::moderation::{
    AdminVerdict, DecisionProvenance, DecisionReason, DecisionVersion, EvaluationJobFacts,
    EvaluationTarget, JobState, ModerationError, NeedsAdminCause, PolicyReasonCode, PolicyVersion,
    ReviewLevel, RevisionDecisionFacts, WorkModeration, WorkModerationFacts,
};
use crate::domain::moderation::{ReviewRequest, WorkRejectionKind};
use crate::domain::principal::{PrincipalKind, Standing};
use crate::domain::publication::{
    Audience, AuthorCommand, AuthorOutcome, BotSubmissionQuota, DeletionProvenance,
    IntentGeneration, Lifecycle, Moderation, PublicEpoch, PublicPointer, Publication,
    PublicationError, PublicationFacts, PublishIntent, RevisionFacts, Snapshot,
};
use crate::domain::revision::{ContentHash, RevisionContent};
use crate::domain::taxonomy::MetadataVersion;
use crate::domain::work_image::ImageReferences;

mod retirement;
pub(super) use retirement::{erase_owned_work_content, retire_owned_work, terminal_work};

/// A stored receipt outcome; anything else is corruption, never a guessed answer.
fn parse_outcome(raw: &str) -> Result<AuthorOutcome, StoreError> {
    [
        AuthorOutcome::Saved,
        AuthorOutcome::Submitted,
        AuthorOutcome::Waiting,
        AuthorOutcome::Published,
        AuthorOutcome::MadePrivate,
        AuthorOutcome::Reaffirmed,
        AuthorOutcome::Deleted,
    ]
    .into_iter()
    .find(|outcome| outcome.as_str() == raw)
    .ok_or_else(|| integrity("unknown receipt outcome", raw))
}

/// The stored generation of an accepted command's receipt (written for every accepted command).
fn receipt_generation(raw: Option<i64>) -> Result<IntentGeneration, StoreError> {
    raw.and_then(IntentGeneration::new)
        .ok_or_else(|| integrity("receipt generation", raw.unwrap_or_default()))
}

type RevisionMetadata = Vec<(RevisionId, String, Option<Uuid>, OffsetDateTime)>;
type PairedFacts<C> = (PublicationFacts<C>, WorkModerationFacts, RevisionMetadata);

#[derive(sqlx::FromRow)]
struct RevRow {
    id: Uuid,
    title: String,
    document: Option<Json<DocumentData>>,
    content_hash: String,
    metadata_snapshot_id: Option<Uuid>,
    created_at: OffsetDateTime,
}

// The read SQL never references revisions.document; NULL is a typed decoder placeholder.
const STATE_REVISIONS_SQL: &str =
    "SELECT id, title, NULL::jsonb AS document, content_hash, metadata_snapshot_id, created_at
    FROM revisions WHERE work_id = $1 ORDER BY created_at ASC, id ASC";
const CONTENT_REVISIONS_SQL: &str =
    "SELECT id, title, document, content_hash, metadata_snapshot_id, created_at
    FROM revisions WHERE work_id = $1 ORDER BY created_at ASC, id ASC";

fn revision_binding(rev: &RevRow) -> Result<ContentHash, StoreError> {
    let title = Title::parse(&rev.title).map_err(|e| integrity("revision title", e))?;
    if title.is_empty() {
        return Err(integrity("revision title missing", rev.id));
    }
    ContentHash::parse(&rev.content_hash)
        .filter(|hash| hash.as_str() == rev.content_hash)
        .ok_or_else(|| integrity("revision content hash invalid", rev.id))
}

fn revision_content(rev: &mut RevRow) -> Result<RevisionContent, StoreError> {
    let raw = rev
        .document
        .take()
        .ok_or_else(|| integrity("revision body missing", rev.id))?;
    let content = RevisionContent::new(super::postgres::content(raw, &rev.title)?)
        .map_err(|e| integrity("revision content", e))?;
    if content.hash().as_str() != rev.content_hash {
        return Err(integrity("revision content hash mismatch", rev.id));
    }
    Ok(content)
}

/// Commands/worker always load and validate full content, under their existing commit locks.
pub(crate) async fn load_paired_state(
    conn: &mut PgConnection,
    actor: PrincipalId,
    work_id: WorkId,
) -> Result<(Publication, WorkModeration, RevisionMetadata), StoreError> {
    let (p, m, metadata) = load_paired_facts(
        conn,
        actor,
        work_id,
        CONTENT_REVISIONS_SQL,
        revision_content,
    )
    .await?;
    let publication =
        Publication::restore(p).map_err(|e| integrity("publication facts restore failed", e))?;
    let moderation = WorkModeration::restore(&publication, m)
        .map_err(|e| integrity("work moderation facts restore failed", e))?;
    Ok((publication, moderation, metadata))
}

async fn load_paired_facts<C>(
    conn: &mut PgConnection,
    actor: PrincipalId,
    work_id: WorkId,
    revision_sql: &'static str,
    restore: fn(&mut RevRow) -> Result<C, StoreError>,
) -> Result<PairedFacts<C>, StoreError> {
    #[derive(sqlx::FromRow)]
    struct PubRow {
        audience: String,
        lifecycle: String,
        deletion_provenance: Option<String>,
        tombstone_revision_id: Option<Uuid>,
        tombstone_intent_generation: Option<i64>,
        generation: i64,
        intent_revision_id: Option<Uuid>,
        intent_generation: Option<i64>,
        pointer_revision_id: Option<Uuid>,
        pointer_intent_generation: Option<i64>,
        hidden_revision_id: Option<Uuid>,
        hidden_intent_generation: Option<i64>,
        review_withdrawn_revision_id: Option<Uuid>,
        review_withdrawn_intent_generation: Option<i64>,
        ever_public: Vec<Uuid>,
        public_epoch: i64,
        policy_version: i64,
        min_review_level: String,
    }

    let pub_row: Option<PubRow> = query_as(
        "SELECT audience, lifecycle, deletion_provenance,
                tombstone_revision_id, tombstone_intent_generation,
                generation, intent_revision_id, intent_generation,
                pointer_revision_id, pointer_intent_generation,
                hidden_revision_id, hidden_intent_generation,
                review_withdrawn_revision_id, review_withdrawn_intent_generation,
                ever_public, public_epoch, policy_version, min_review_level
           FROM work_publications
          WHERE work_id = $1",
    )
    .bind(work_id.as_uuid())
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?;

    let pub_row = pub_row.unwrap_or(PubRow {
        audience: "private".to_string(),
        lifecycle: "active".to_string(),
        deletion_provenance: None,
        tombstone_revision_id: None,
        tombstone_intent_generation: None,
        generation: 1,
        intent_revision_id: None,
        intent_generation: None,
        pointer_revision_id: None,
        pointer_intent_generation: None,
        hidden_revision_id: None,
        hidden_intent_generation: None,
        review_withdrawn_revision_id: None,
        review_withdrawn_intent_generation: None,
        ever_public: vec![],
        public_epoch: 0,
        policy_version: 1,
        min_review_level: "automatic".to_string(),
    });

    let rev_rows: Vec<RevRow> = query_as(revision_sql)
        .bind(work_id.as_uuid())
        .fetch_all(&mut *conn)
        .await
        .map_err(classify)?;

    #[derive(sqlx::FromRow)]
    struct ModRow {
        revision_id: Uuid,
        decision_version: i64,
        moderation: String,
        policy_version: i64,
        review_level: String,
        provenance_kind: Option<String>,
        policy_reason_code: Option<String>,
        needs_admin_cause: Option<String>,
        admin_actor: Option<Uuid>,
        admin_verdict: Option<String>,
        admin_reason: Option<String>,
        reason_kind: Option<String>,
        moderator_grant_id: Option<Uuid>,
    }

    let mod_rows: Vec<ModRow> = query_as(
        "SELECT revision_id, decision_version, moderation, policy_version, review_level,
                provenance_kind, policy_reason_code, needs_admin_cause,
                admin_actor, admin_verdict, admin_reason, reason_kind, moderator_grant_id
           FROM work_revision_moderation
          WHERE work_id = $1",
    )
    .bind(work_id.as_uuid())
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;

    #[derive(sqlx::FromRow)]
    struct JobRow {
        id: Uuid,
        revision_id: Uuid,
        content_digest: String,
        policy_version: i64,
        state: String,
    }

    let job_rows: Vec<JobRow> = query_as(
        "SELECT id, revision_id, content_digest, policy_version, state
           FROM work_evaluation_jobs
          WHERE work_id = $1
          ORDER BY created_at ASC, id ASC",
    )
    .bind(work_id.as_uuid())
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;

    let mod_by_revision: std::collections::HashMap<_, _> =
        mod_rows.iter().map(|row| (row.revision_id, row)).collect();
    let mut pub_revisions = Vec::with_capacity(rev_rows.len());
    let mut mod_revisions = Vec::new();
    let mut metadata_list = Vec::with_capacity(rev_rows.len());

    for mut rev in rev_rows {
        let rev_id = RevisionId::from_uuid(rev.id);
        let digest = revision_binding(&rev)?;
        let content = restore(&mut rev)?;

        let mod_row = mod_by_revision.get(&rev.id);
        let (moderation, decision_facts) = match mod_row {
            None => (Moderation::Unsubmitted, None),
            Some(m) => {
                let mod_status = match m.moderation.as_str() {
                    "pending" => Moderation::Pending,
                    "approved" => Moderation::Approved,
                    "rejected" => Moderation::Rejected,
                    "needs_admin" => Moderation::NeedsAdmin,
                    other => return Err(integrity("unknown moderation status", other)),
                };

                let reason_kind = m
                    .reason_kind
                    .as_deref()
                    .map(|raw| {
                        WorkRejectionKind::parse(raw)
                            .ok_or_else(|| integrity("stored rejection kind", raw))
                    })
                    .transpose()?;
                let provenance = match m.provenance_kind.as_deref() {
                    None => None,
                    Some("ai_approved") => Some(DecisionProvenance::AiApproved),
                    Some("ai_rejected") => {
                        let code_str = m.policy_reason_code.as_deref().unwrap_or_default();
                        let code = PolicyReasonCode::parse(code_str)
                            .ok_or_else(|| integrity("unknown policy reason code", code_str))?;
                        Some(DecisionProvenance::AiRejected(code))
                    }
                    Some("ai_needs_admin") => {
                        let cause = match m.needs_admin_cause.as_deref() {
                            Some("uncertain") => NeedsAdminCause::Uncertain,
                            Some("invalid_output") => NeedsAdminCause::InvalidOutput,
                            other => {
                                return Err(integrity(
                                    "unknown needs admin cause",
                                    other.unwrap_or("none"),
                                ));
                            }
                        };
                        Some(DecisionProvenance::AiNeedsAdmin(cause))
                    }
                    Some("admin") => {
                        let actor = PrincipalId::from_uuid(
                            m.admin_actor
                                .ok_or_else(|| integrity("admin actor missing", rev.id))?,
                        );
                        let verdict = match m.admin_verdict.as_deref() {
                            Some("approve") => AdminVerdict::Approve,
                            Some("reject") => AdminVerdict::Reject,
                            other => {
                                return Err(integrity(
                                    "admin verdict unknown",
                                    other.unwrap_or("none"),
                                ));
                            }
                        };
                        let reason =
                            DecisionReason::parse(m.admin_reason.as_deref().unwrap_or_default())
                                .map(|reason| reason.classified(reason_kind))
                                .map_err(|e| integrity("admin reason invalid", e))?;
                        Some(DecisionProvenance::Admin {
                            actor,
                            verdict,
                            reason,
                        })
                    }
                    Some("moderator") => {
                        let actor = PrincipalId::from_uuid(
                            m.admin_actor
                                .ok_or_else(|| integrity("moderator actor missing", rev.id))?,
                        );
                        let grant = GrantId::from_uuid(
                            m.moderator_grant_id
                                .ok_or_else(|| integrity("moderator grant missing", rev.id))?,
                        );
                        let verdict = match m.admin_verdict.as_deref() {
                            Some("approve") => AdminVerdict::Approve,
                            Some("reject") => AdminVerdict::Reject,
                            other => {
                                return Err(integrity(
                                    "moderator verdict unknown",
                                    other.unwrap_or("none"),
                                ));
                            }
                        };
                        let reason =
                            DecisionReason::parse(m.admin_reason.as_deref().unwrap_or_default())
                                .map(|reason| reason.classified(reason_kind))
                                .map_err(|e| integrity("moderator reason invalid", e))?;
                        Some(DecisionProvenance::Moderator {
                            actor,
                            grant,
                            verdict,
                            reason,
                        })
                    }
                    Some("policy_rereview") => Some(DecisionProvenance::PolicyRereview),
                    Some("legacy_bootstrap") => Some(DecisionProvenance::LegacyBootstrap),
                    Some(other) => return Err(integrity("unknown provenance kind", other)),
                };

                let dec_version = DecisionVersion::new(m.decision_version)
                    .ok_or_else(|| integrity("decision version invalid", m.decision_version))?;
                let review_level = ReviewLevel::parse(&m.review_level)
                    .ok_or_else(|| integrity("revision review level invalid", &m.review_level))?;

                (
                    mod_status,
                    Some(RevisionDecisionFacts {
                        revision: rev_id,
                        digest: digest.clone(),
                        version: dec_version,
                        policy: PolicyVersion::new(m.policy_version).ok_or_else(|| {
                            integrity("moderation policy version invalid", m.policy_version)
                        })?,
                        review_level,
                        provenance,
                    }),
                )
            }
        };

        pub_revisions.push(RevisionFacts {
            snapshot: Snapshot {
                work: work_id,
                revision: rev_id,
                content,
            },
            moderation,
        });

        if let Some(dec) = decision_facts {
            mod_revisions.push(dec);
        }

        metadata_list.push((rev_id, rev.title, rev.metadata_snapshot_id, rev.created_at));
    }

    let mut mod_jobs = Vec::with_capacity(job_rows.len());
    for job in job_rows {
        let job_rev = RevisionId::from_uuid(job.revision_id);
        let digest = ContentHash::parse(&job.content_digest)
            .ok_or_else(|| integrity("job content digest invalid", &job.content_digest))?;
        let pol = PolicyVersion::new(job.policy_version)
            .ok_or_else(|| integrity("job policy version invalid", job.policy_version))?;
        let state = match job.state.as_str() {
            "open" | "leased" => JobState::Open,
            "applied" => JobState::Applied,
            "failed" => JobState::Failed,
            "withdrawn" => JobState::Withdrawn,
            "rerouted" => JobState::Rerouted,
            other => return Err(integrity("unknown job state", other)),
        };

        mod_jobs.push(EvaluationJobFacts {
            id: EvaluationId::from_uuid(job.id),
            target: EvaluationTarget::WorkRevision {
                work: work_id,
                revision: job_rev,
                digest,
            },
            policy: pol,
            state,
        });
    }

    let audience = match pub_row.audience.as_str() {
        "private" => Audience::Private,
        "public" => Audience::Public,
        other => return Err(integrity("unknown audience", other)),
    };

    let lifecycle = match pub_row.lifecycle.as_str() {
        "active" => Lifecycle::Active,
        "author_deleted" => match pub_row.deletion_provenance.as_deref() {
            Some("tombstone") => {
                let rev = pub_row
                    .tombstone_revision_id
                    .map(RevisionId::from_uuid)
                    .ok_or_else(|| integrity("tombstone revision missing", work_id.as_uuid()))?;
                let tombstone_gen = pub_row
                    .tombstone_intent_generation
                    .and_then(IntentGeneration::new)
                    .ok_or_else(|| integrity("tombstone generation missing", work_id.as_uuid()))?;
                Lifecycle::AuthorDeleted(DeletionProvenance::PublicTombstone(PublicPointer {
                    revision: rev,
                    intent_generation: tombstone_gen,
                }))
            }
            Some("hidden") => Lifecycle::AuthorDeleted(DeletionProvenance::Hidden),
            other => {
                return Err(integrity(
                    "unknown deletion provenance",
                    other.unwrap_or("none"),
                ));
            }
        },
        "removed" => Lifecycle::Removed,
        other => return Err(integrity("unknown lifecycle", other)),
    };

    let generation = IntentGeneration::new(pub_row.generation)
        .ok_or_else(|| integrity("generation invalid", pub_row.generation))?;

    let intent = match (pub_row.intent_revision_id, pub_row.intent_generation) {
        (Some(rev), Some(intent_gen)) => Some(PublishIntent {
            revision: RevisionId::from_uuid(rev),
            generation: IntentGeneration::new(intent_gen)
                .ok_or_else(|| integrity("intent generation invalid", intent_gen))?,
        }),
        _ => None,
    };

    let pointer = match (
        pub_row.pointer_revision_id,
        pub_row.pointer_intent_generation,
    ) {
        (Some(rev), Some(pointer_gen)) => Some(PublicPointer {
            revision: RevisionId::from_uuid(rev),
            intent_generation: IntentGeneration::new(pointer_gen)
                .ok_or_else(|| integrity("pointer intent generation invalid", pointer_gen))?,
        }),
        _ => None,
    };

    let hidden = match (pub_row.hidden_revision_id, pub_row.hidden_intent_generation) {
        (Some(rev), Some(g)) => Some(PublicPointer {
            revision: RevisionId::from_uuid(rev),
            intent_generation: IntentGeneration::new(g)
                .ok_or_else(|| integrity("hidden intent generation invalid", g))?,
        }),
        _ => None,
    };

    let review_withdrawn = match (
        pub_row.review_withdrawn_revision_id,
        pub_row.review_withdrawn_intent_generation,
    ) {
        (Some(rev), Some(g)) => Some(PublicPointer {
            revision: RevisionId::from_uuid(rev),
            intent_generation: IntentGeneration::new(g)
                .ok_or_else(|| integrity("review_withdrawn intent generation invalid", g))?,
        }),
        _ => None,
    };

    let ever_public: Vec<RevisionId> = pub_row
        .ever_public
        .into_iter()
        .map(RevisionId::from_uuid)
        .collect();

    let public_epoch = PublicEpoch::new(pub_row.public_epoch)
        .ok_or_else(|| integrity("public epoch invalid", pub_row.public_epoch))?;

    let publication_facts = PublicationFacts {
        work: work_id,
        owner: actor,
        audience,
        lifecycle,
        generation,
        intent,
        pointer,
        hidden,
        review_withdrawn,
        ever_public,
        public_epoch,
        revisions: pub_revisions,
    };

    let mod_policy = PolicyVersion::new(pub_row.policy_version)
        .ok_or_else(|| integrity("moderation policy version invalid", pub_row.policy_version))?;
    let min_review_level = ReviewLevel::parse(&pub_row.min_review_level)
        .ok_or_else(|| integrity("work min_review_level invalid", &pub_row.min_review_level))?;

    let mod_facts = WorkModerationFacts {
        work: work_id,
        policy: mod_policy,
        min_review_level,
        revisions: mod_revisions,
        jobs: mod_jobs,
    };

    Ok((publication_facts, mod_facts, metadata_list))
}

/// Close current moderation work and invalidate any previously leased or claimed writer.
async fn close_withdrawn_moderation(
    conn: &mut PgConnection,
    work: WorkId,
) -> Result<(), StoreError> {
    for statement in [
        "UPDATE work_appeals SET state = 'closed', close_reason = 'withdrawn', updated_at = now()
          WHERE work_id = $1 AND state = 'open'",
        "UPDATE work_evaluation_jobs
            SET state = 'withdrawn', lease_expires_at = NULL, updated_at = now()
          WHERE work_id = $1 AND state IN ('open', 'leased', 'rerouted')",
        "UPDATE moderation_cases
            SET state = 'closed', close_reason = 'withdrawn', version = version + 1,
                claimed_by = NULL, claimed_basis_kind = NULL, claimed_basis_grant_id = NULL,
                updated_at = now()
          WHERE work_id = $1 AND subject_kind = 'work_revision'
            AND state IN ('queued', 'claimed', 'escalated')",
    ] {
        query(statement)
            .bind(work.as_uuid())
            .execute(&mut *conn)
            .await
            .map_err(classify)?;
    }
    Ok(())
}

/// The owner-read fence of the author's private reads (`/publication/state`, `/publication/review`,
/// a submitted revision): the actor owns the work, the owner's account is not deleted and the
/// work's lifecycle is active. A missing work and any other case are the same `None`, so a
/// refusal never tells which. Read inside the caller's snapshot, with the data it guards.
async fn active_owner_kind(
    conn: &mut PgConnection,
    actor: PrincipalId,
    work_id: WorkId,
) -> Result<Option<PrincipalKind>, StoreError> {
    let kind: Option<String> = query_scalar(
        "SELECT pr.kind FROM works JOIN principals pr ON pr.id = works.owner_id
         WHERE works.id = $1 AND works.owner_id = $2
         AND NOT EXISTS (SELECT 1 FROM account_deletions a WHERE a.principal_id = works.owner_id)
         AND NOT EXISTS (SELECT 1 FROM work_publications p
                          WHERE p.work_id = works.id AND p.lifecycle <> 'active')",
    )
    .bind(work_id.as_uuid())
    .bind(actor.as_uuid())
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?;
    kind.map(|raw| {
        PrincipalKind::parse(&raw).ok_or_else(|| integrity("stored principal kind", raw))
    })
    .transpose()
}

async fn read_author_state(
    conn: &mut PgConnection,
    actor: PrincipalId,
    work_id: WorkId,
) -> Result<Option<AuthorPublicationStateFacts>, StoreError> {
    let Some(owner_kind) = active_owner_kind(conn, actor, work_id).await? else {
        return Ok(None);
    };

    let (p, m, revision_metadata) =
        load_paired_facts(conn, actor, work_id, STATE_REVISIONS_SQL, |rev| {
            revision_binding(rev)
        })
        .await?;
    let publication = crate::domain::publication::PublicationState::restore(p)
        .map_err(|e| integrity("publication state restore failed", e))?;
    let moderation = crate::domain::moderation::ModerationState::restore(&publication, m)
        .map_err(|e| integrity("moderation state restore failed", e))?;
    let messages: Vec<(Uuid, i64, String)> = query_as(
        "SELECT h.revision_id, h.decision_version, h.evaluator_message
         FROM work_revision_decision_history h
         JOIN work_revision_moderation m USING (work_id, revision_id, decision_version)
         WHERE h.work_id = $1 AND h.evaluator_message IS NOT NULL",
    )
    .bind(work_id.as_uuid())
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;
    Ok(Some(AuthorPublicationStateFacts {
        owner_kind,
        evaluator_messages: messages
            .into_iter()
            .map(|(id, version, text)| ((id, version), text))
            .collect(),
        publication,
        moderation,
        revision_metadata,
    }))
}

/// One revision the author submitted for review, as stored (PUB-SUBMITTED-READ-01, #1001): the
/// content through the same stored-content reader as `/publication`, and the bound metadata
/// snapshot with the catalog rows that resolve it. No hash, creator, snapshot id, decision or
/// draft comparison leaves the store.
pub struct SubmittedRevision {
    pub images: super::RevisionImages,
    pub work_id: WorkId,
    pub revision_id: RevisionId,
    pub content: crate::domain::document::TitledDocument,
    pub created_at: OffsetDateTime,
    pub snapshot: Option<crate::domain::taxonomy::MetadataSnapshot>,
    pub catalog: Vec<crate::domain::taxonomy::CatalogTag>,
}

pub struct AuthorWorkReview {
    pub state: AuthorPublicationStateFacts,
    pub decisions: Vec<VersionedWorkDecision>,
    pub appeals: Vec<AppealRecord>,
}

impl PgStore {
    pub async fn author_work_review(
        &self,
        actor: PrincipalId,
        work_id: WorkId,
    ) -> Result<Option<AuthorWorkReview>, StoreError> {
        let mut tx = read_snapshot(self.pool()).await?;
        let Some(state) = read_author_state(&mut tx, actor, work_id).await? else {
            tx.commit().await.map_err(classify)?;
            return Ok(None);
        };
        let decisions = author_work_decisions(&mut tx, actor, work_id).await?;
        let appeals = appeals::records(&mut tx, work_id).await?;
        tx.commit().await.map_err(classify)?;
        Ok(Some(AuthorWorkReview {
            state,
            decisions,
            appeals,
        }))
    }
}

impl PgStore {
    /// A submitted revision of the actor's own active work, or `None` for every refusal (not the
    /// owner, deleted account, inactive lifecycle, another work's revision, an unsubmitted
    /// snapshot, no such revision). The fence, the revision and its tags come from one read-only
    /// snapshot; nothing is written and no lock is taken.
    pub async fn author_submitted_revision(
        &self,
        actor: PrincipalId,
        work_id: WorkId,
        revision_id: RevisionId,
    ) -> Result<Option<SubmittedRevision>, StoreError> {
        let mut tx = read_snapshot(self.pool()).await?;
        if active_owner_kind(&mut tx, actor, work_id).await?.is_none() {
            tx.commit().await.map_err(classify)?;
            return Ok(None);
        }
        // Submitted = the revision has its moderation row (the boundary of `/publication/review`).
        #[allow(clippy::type_complexity)]
        let row: Option<(
            String,
            Json<DocumentData>,
            OffsetDateTime,
            Option<Uuid>,
            Option<String>,
        )> = query_as(
            "SELECT r.title, r.document, r.created_at, r.metadata_snapshot_id, s.digest
                   FROM revisions r
                   JOIN work_revision_moderation m
                     ON m.work_id = r.work_id AND m.revision_id = r.id
                   LEFT JOIN work_metadata_snapshots s
                          ON s.work_id = r.work_id AND s.id = r.metadata_snapshot_id
                  WHERE r.work_id = $1 AND r.id = $2",
        )
        .bind(work_id.as_uuid())
        .bind(revision_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        let Some((raw_title, raw_document, created_at, snapshot_id, digest)) = row else {
            tx.commit().await.map_err(classify)?;
            return Ok(None);
        };
        let bound = super::discovery::bound(snapshot_id, digest, work_id.as_uuid())?;
        let mut snapshots = super::discovery::snapshots(&mut tx, bound.as_slice()).await?;
        let catalog = super::discovery::public_catalog(
            &mut tx,
            snapshots.values(),
            std::iter::empty::<&Vec<crate::domain::taxonomy::Override>>(),
        )
        .await?;
        let images =
            super::work_images::revision_images(&mut tx, work_id.as_uuid(), revision_id.as_uuid())
                .await?;
        tx.commit().await.map_err(classify)?;
        Ok(Some(SubmittedRevision {
            images,
            work_id,
            revision_id,
            content: super::postgres::content(raw_document, &raw_title)?,
            created_at,
            snapshot: snapshot_id.and_then(|id| snapshots.remove(&id)),
            catalog,
        }))
    }
}

/// One PostgreSQL snapshot and clock for both the account view (no target)
/// and submission. Writers hold the bot principal lock before this statement.
/// Never lock another work here: another submitter may be waiting on that principal.
pub(super) async fn bot_submission_quota(
    conn: &mut PgConnection,
    actor: PrincipalId,
    target: Option<WorkId>,
) -> Result<BotSubmissionQuota, StoreError> {
    let (observed_at, resets_at, used_today, pending, previously_submitted, replacing_pending):
        (OffsetDateTime, OffsetDateTime, bool, i64, bool, bool) = query_as(
        "WITH clock AS MATERIALIZED (SELECT bot_submission_now() AS at_time),
              local_day AS (
                  SELECT at_time, (at_time AT TIME ZONE 'Asia/Ho_Chi_Minh')::date AS today FROM clock
              ),
              owned AS (
                  SELECT p.work_id, p.bot_first_submitted_at,
                         p.lifecycle = 'active' AND p.audience = 'public'
                         AND m.moderation IN ('pending', 'needs_admin') AS waiting
                    FROM works w JOIN work_publications p ON p.work_id = w.id
                    LEFT JOIN work_revision_moderation m
                      ON m.work_id = w.id AND m.revision_id = p.intent_revision_id
                   WHERE w.owner_id = $1
              )
         SELECT at_time, (today + 1)::timestamp AT TIME ZONE 'Asia/Ho_Chi_Minh',
                EXISTS (SELECT FROM owned WHERE
                    (bot_first_submitted_at AT TIME ZONE 'Asia/Ho_Chi_Minh')::date = today),
                (SELECT count(*) FROM owned WHERE waiting),
                EXISTS (SELECT FROM owned WHERE work_id = $2 AND bot_first_submitted_at IS NOT NULL),
                EXISTS (SELECT FROM owned WHERE work_id = $2 AND waiting)
         FROM local_day",
    )
    .bind(actor.as_uuid())
    .bind(target.map(|w| w.as_uuid()))
    .fetch_one(conn)
    .await
    .map_err(classify)?;
    Ok(BotSubmissionQuota {
        observed_at,
        resets_at,
        used_today,
        pending,
        previously_submitted,
        replacing_pending,
    })
}

impl AuthorPublicationStore for PgStore {
    async fn load_author_publication_state(
        &self,
        actor: PrincipalId,
        work_id: WorkId,
    ) -> Result<Option<AuthorPublicationStateFacts>, StoreError> {
        let mut tx = read_snapshot(self.pool()).await?;
        let state = read_author_state(&mut tx, actor, work_id).await?;
        tx.commit().await.map_err(classify)?;
        Ok(state)
    }

    fn capture_snapshot(
        &self,
        actor: PrincipalId,
        work_id: WorkId,
        command_key: &str,
        expected_draft_version: DraftVersion,
        expected_metadata_version: MetadataVersion,
    ) -> impl Future<Output = Result<CaptureSnapshotOutcome, StoreError>> + Send {
        let command_key = command_key.to_string();
        async move {
            let payload_bytes = format!(
                "capture_snapshot:{}:{}",
                expected_draft_version.get(),
                expected_metadata_version.get()
            );
            let digest = Sha256::digest(payload_bytes.as_bytes());

            let mut tx = self.pool().begin().await.map_err(classify)?;

            // 2. Lock graph: pointer FOR UPDATE -> work_publications FOR UPDATE -> works FOR SHARE -> principals FOR UPDATE
            let _: Option<Uuid> =
                query_scalar("SELECT revision_id FROM publications WHERE work_id = $1 FOR UPDATE")
                    .bind(work_id.as_uuid())
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(classify)?;

            let _: Option<Uuid> =
                query_scalar("SELECT work_id FROM work_publications WHERE work_id = $1 FOR UPDATE")
                    .bind(work_id.as_uuid())
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(classify)?;

            let owner: Option<Uuid> =
                query_scalar("SELECT owner_id FROM works WHERE id = $1 FOR SHARE")
                    .bind(work_id.as_uuid())
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(classify)?;

            let Some(owner) = owner else {
                tx.rollback().await.map_err(classify)?;
                return Ok(CaptureSnapshotOutcome::NotFound);
            };

            if owner != actor.as_uuid() {
                tx.rollback().await.map_err(classify)?;
                return Ok(CaptureSnapshotOutcome::NotFound);
            }

            let (standing, owner_kind) = locked_standing_and_kind(&mut tx, actor).await?;
            if standing != Standing::Active {
                return Err(StoreError::PrincipalSuspended);
            }

            if terminal_work(&mut tx, work_id).await? {
                return Ok(CaptureSnapshotOutcome::NotFound);
            }

            // Receipt after the standing fence: the actor's principal row FOR UPDATE serializes
            // every command of this actor, so a concurrent retry with the same key waits for the
            // first and replays its committed answer instead of racing it (as endorsement does).
            #[derive(sqlx::FromRow)]
            struct ReceiptRow {
                payload_digest: Vec<u8>,
                revision_id: Option<Uuid>,
            }

            let stored: Option<ReceiptRow> = query_as(
                "SELECT payload_digest, revision_id
                   FROM work_publication_command_receipts
                  WHERE actor_id = $1 AND work_id = $2 AND operation = 'capture_snapshot' AND command_key = $3",
            )
            .bind(actor.as_uuid())
            .bind(work_id.as_uuid())
            .bind(&command_key)
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?;

            if let Some(receipt) = stored {
                if receipt.payload_digest == digest.as_slice() {
                    let rev_id = receipt.revision_id.ok_or_else(|| {
                        integrity("missing revision id in capture receipt", work_id.as_uuid())
                    })?;
                    let (content_hash, meta_id): (String, Option<Uuid>) = query_as(
                        "SELECT content_hash, metadata_snapshot_id FROM revisions WHERE id = $1",
                    )
                    .bind(rev_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(classify)?;

                    tx.commit().await.map_err(classify)?;
                    return Ok(CaptureSnapshotOutcome::Saved(AuthorSnapshotCapture {
                        revision_id: RevisionId::from_uuid(rev_id),
                        content_hash: ContentHash::parse(&content_hash)
                            .ok_or_else(|| integrity("content hash invalid", &content_hash))?,
                        metadata_snapshot_id: meta_id,
                        draft_version: expected_draft_version,
                        metadata_version: expected_metadata_version,
                        replayed: true,
                    }));
                } else {
                    tx.rollback().await.map_err(classify)?;
                    return Ok(CaptureSnapshotOutcome::KeyReused);
                }
            }

            // 3. Working draft check
            #[derive(sqlx::FromRow)]
            struct DraftRow {
                version: i64,
                title: String,
                document: Json<DocumentData>,
            }

            let draft: Option<DraftRow> = query_as(
                "SELECT version, title, document FROM working_drafts WHERE work_id = $1 FOR SHARE",
            )
            .bind(work_id.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?;

            let Some(draft) = draft else {
                tx.rollback().await.map_err(classify)?;
                return Ok(CaptureSnapshotOutcome::NotFound);
            };

            if draft.version != expected_draft_version.get() {
                tx.rollback().await.map_err(classify)?;
                return Ok(CaptureSnapshotOutcome::Conflict {
                    current_draft_version: DraftVersion::new(draft.version),
                    current_metadata_version: None,
                });
            }

            let draft_content = super::postgres::editable_content(draft.document, &draft.title)?;
            let named = ImageReferences::of(draft_content.document());
            if owner_kind == PrincipalKind::Bot && !named.is_empty() {
                return Ok(CaptureSnapshotOutcome::BotImagesForbidden);
            }

            // 4. Capture metadata snapshot
            let metadata_capture =
                capture_metadata_snapshot(&mut tx, work_id, expected_metadata_version).await?;
            let metadata_snapshot_id = match metadata_capture {
                SnapshotCapture::Captured { id, .. } => id,
                SnapshotCapture::Conflict { current } => {
                    // Only the metadata moved: the draft matched, so it is not reported as stale.
                    tx.rollback().await.map_err(classify)?;
                    return Ok(CaptureSnapshotOutcome::Conflict {
                        current_draft_version: None,
                        current_metadata_version: Some(current),
                    });
                }
            };

            // 5. Create immutable revision
            let rev_id = Uuid::now_v7();
            // The draft and metadata are fenced. Lock only ready links of this owner,
            // in the same order as save, until both the revision and receipt commit.
            let images: Vec<Uuid> = if named.is_empty() || !self.image_review {
                Vec::new()
            } else {
                query_scalar(
                    "SELECT i.id FROM work_images i JOIN working_draft_images l
                    ON l.work_id = i.work_id AND l.image_id = i.id
                    WHERE i.work_id = $1 AND i.owner_id = $2 AND i.state = 'ready'
                    ORDER BY i.id FOR SHARE OF i, l",
                )
                .bind(work_id.as_uuid())
                .bind(actor.as_uuid())
                .fetch_all(&mut *tx)
                .await
                .map_err(classify)?
            };
            if !named.matches(&images) {
                tx.rollback().await.map_err(classify)?;
                return Ok(CaptureSnapshotOutcome::ImagesNotReviewable);
            }
            // Standalone capture still accepts titled historical shapes. An untitled draft
            // cannot become a revision; return every structural issue for that exact version.
            if draft_content.title().is_empty() {
                let issues = crate::domain::revision::submission_issues(&draft_content);
                tx.rollback().await.map_err(classify)?;
                return Ok(CaptureSnapshotOutcome::InvalidSubmission(issues));
            }
            let content = RevisionContent::new(draft_content)
                .map_err(|error| integrity("captured revision title", error))?;
            let hash = content.hash().clone();

            query(
                "INSERT INTO revisions (id, work_id, title, document, content_hash, created_by, metadata_snapshot_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(rev_id)
            .bind(work_id.as_uuid())
            .bind(content.title().as_str())
            .bind(Json(content.content().document().to_data()))
            .bind(hash.as_str())
            .bind(actor.as_uuid())
            .bind(metadata_snapshot_id)
            .execute(&mut *tx)
            .await
            .map_err(classify)?;

            if !images.is_empty() {
                let written = query(
                    "INSERT INTO revision_images(work_id, revision_id, image_id, sha256)
                    SELECT work_id, $1, id, sha256 FROM work_images
                    WHERE work_id = $2 AND id = ANY($3) AND state = 'ready'",
                )
                .bind(rev_id)
                .bind(work_id.as_uuid())
                .bind(&images)
                .execute(&mut *tx)
                .await
                .map_err(classify)?;
                if written.rows_affected() != images.len() as u64 {
                    return Err(integrity("incomplete revision images", rev_id));
                }
            }

            // 6. Ensure work_publications exists
            query(
                "INSERT INTO work_publications (work_id, audience, lifecycle, generation, policy_version)
                 VALUES ($1, 'private', 'active', 1, 1)
                 ON CONFLICT (work_id) DO NOTHING",
            )
            .bind(work_id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(classify)?;

            // 7. Write receipt
            query(
                "INSERT INTO work_publication_command_receipts (actor_id, work_id, operation, command_key, payload_digest, outcome, revision_id, generation)
                 VALUES ($1, $2, 'capture_snapshot', $3, $4, 'saved', $5, 1)",
            )
            .bind(actor.as_uuid())
            .bind(work_id.as_uuid())
            .bind(&command_key)
            .bind(digest.as_slice())
            .bind(rev_id)
            .execute(&mut *tx)
            .await
            .map_err(classify)?;

            tx.commit().await.map_err(classify)?;

            Ok(CaptureSnapshotOutcome::Saved(AuthorSnapshotCapture {
                revision_id: RevisionId::from_uuid(rev_id),
                content_hash: hash,
                metadata_snapshot_id: Some(metadata_snapshot_id),
                draft_version: expected_draft_version,
                metadata_version: expected_metadata_version,
                replayed: false,
            }))
        }
    }

    fn request_public(
        &self,
        actor: PrincipalId,
        work_id: WorkId,
        command_key: &str,
        revision_id: RevisionId,
        expected_generation: IntentGeneration,
    ) -> impl Future<Output = Result<RequestPublicOutcome, StoreError>> + Send {
        self.request_public_with_level(
            actor,
            work_id,
            command_key,
            revision_id,
            expected_generation,
            None,
        )
    }

    fn request_public_with_level(
        &self,
        actor: PrincipalId,
        work_id: WorkId,
        command_key: &str,
        revision_id: RevisionId,
        expected_generation: IntentGeneration,
        requested_level: Option<ReviewLevel>,
    ) -> impl Future<Output = Result<RequestPublicOutcome, StoreError>> + Send {
        let command_key = command_key.to_string();
        async move {
            let payload_bytes = match requested_level {
                None => format!(
                    "request_public:{}:{}",
                    revision_id.as_uuid(),
                    expected_generation.get()
                ),
                Some(level) => format!(
                    "request_public:{}:{}:{}",
                    revision_id.as_uuid(),
                    expected_generation.get(),
                    level.as_str()
                ),
            };
            let digest = Sha256::digest(payload_bytes.as_bytes());

            let mut tx = self.pool().begin().await.map_err(classify)?;

            // 2. Lock graph: publications FOR UPDATE -> work_publications FOR UPDATE -> works FOR SHARE -> principals FOR UPDATE
            let _: Option<Uuid> =
                query_scalar("SELECT revision_id FROM publications WHERE work_id = $1 FOR UPDATE")
                    .bind(work_id.as_uuid())
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(classify)?;

            let _: Option<Uuid> =
                query_scalar("SELECT work_id FROM work_publications WHERE work_id = $1 FOR UPDATE")
                    .bind(work_id.as_uuid())
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(classify)?;

            let owner: Option<Uuid> =
                query_scalar("SELECT owner_id FROM works WHERE id = $1 FOR SHARE")
                    .bind(work_id.as_uuid())
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(classify)?;

            let Some(owner) = owner else {
                tx.rollback().await.map_err(classify)?;
                return Ok(RequestPublicOutcome::NotFound);
            };

            if owner != actor.as_uuid() {
                tx.rollback().await.map_err(classify)?;
                return Ok(RequestPublicOutcome::NotFound);
            }

            let (standing, owner_kind) = locked_standing_and_kind(&mut tx, actor).await?;
            if standing != Standing::Active {
                return Err(StoreError::PrincipalSuspended);
            }

            if terminal_work(&mut tx, work_id).await? {
                return Ok(RequestPublicOutcome::WorkUnavailable);
            }

            // Receipt after the standing fence: the actor's principal row FOR UPDATE serializes
            // every command of this actor, so a concurrent retry with the same key waits for the
            // first and replays its committed answer instead of racing it (as endorsement does).
            #[derive(sqlx::FromRow)]
            struct ReceiptRow {
                payload_digest: Vec<u8>,
                outcome: String,
                generation: Option<i64>,
                effective_review_level: Option<String>,
            }

            let stored: Option<ReceiptRow> = query_as(
                "SELECT payload_digest, outcome, generation, effective_review_level
                   FROM work_publication_command_receipts
                  WHERE actor_id = $1 AND work_id = $2 AND operation = 'request_public' AND command_key = $3",
            )
            .bind(actor.as_uuid())
            .bind(work_id.as_uuid())
            .bind(&command_key)
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?;

            if let Some(receipt) = stored {
                if receipt.payload_digest == digest.as_slice() {
                    let outcome = parse_outcome(&receipt.outcome)?;
                    let receipt_gen = receipt_generation(receipt.generation)?;
                    let review_level = receipt
                        .effective_review_level
                        .as_deref()
                        .map(|raw| {
                            ReviewLevel::parse(raw)
                                .ok_or_else(|| integrity("receipt review level", raw))
                        })
                        .transpose()?;
                    tx.commit().await.map_err(classify)?;
                    return Ok(RequestPublicOutcome::Accepted(AuthorPublicRequestOutcome {
                        review_level,
                        outcome,
                        generation: receipt_gen,
                        ticket: None,
                        replayed: true,
                    }));
                } else {
                    tx.rollback().await.map_err(classify)?;
                    return Ok(RequestPublicOutcome::KeyReused);
                }
            }

            // Exact pre-Q2 retries may omit the level. No new bot command can.
            if owner_kind == PrincipalKind::Bot && requested_level.is_none() {
                return Ok(RequestPublicOutcome::ReviewLevelRequired);
            }
            // 3. Load paired state
            let (pub_state, mod_state, _) = load_paired_state(&mut tx, actor, work_id).await?;

            if pub_state.facts().generation != expected_generation {
                tx.rollback().await.map_err(classify)?;
                return Ok(RequestPublicOutcome::Stale {
                    current_generation: pub_state.facts().generation,
                });
            }

            let Some(revision) = pub_state
                .facts()
                .revisions
                .iter()
                .find(|r| r.snapshot.revision == revision_id)
            else {
                tx.rollback().await.map_err(classify)?;
                return Ok(RequestPublicOutcome::UnknownRevision);
            };
            let content = revision.snapshot.content.content();
            let named = ImageReferences::of(content.document());
            if owner_kind == PrincipalKind::Bot && !named.is_empty() {
                return Ok(RequestPublicOutcome::BotImagesForbidden);
            }
            let manual = named.needs_human(content.title().as_str(), content.document().source());
            // Never infer permission from a literal reference in a legacy revision.
            if !named.is_empty() {
                let ids: Vec<Uuid> = query_scalar(
                    "SELECT image_id FROM revision_images
                      WHERE work_id = $1 AND revision_id = $2 ORDER BY image_id",
                )
                .bind(work_id.as_uuid())
                .bind(revision_id.as_uuid())
                .fetch_all(&mut *tx)
                .await
                .map_err(classify)?;
                if !self.image_review || !named.matches(&ids) {
                    tx.rollback().await.map_err(classify)?;
                    return Ok(RequestPublicOutcome::ImagesNotReviewable);
                }
            }
            let issues =
                crate::domain::revision::submission_issues(revision.snapshot.content.content());
            if !issues.is_empty() {
                tx.rollback().await.map_err(classify)?;
                return Ok(RequestPublicOutcome::InvalidSubmission(issues));
            }

            // MOD-14: the mode is read under a share lock in this commit, after the actor's
            // standing fence (lock order in `moderation_write`).
            let automation = super::moderation::locked_automation(&mut tx).await?;
            let requires_human_level = owner_kind == PrincipalKind::Bot
                || mod_state.facts().min_review_level.requires_human()
                || requested_level.is_some_and(ReviewLevel::requires_human);
            let human_origin = if requires_human_level {
                Some(CaseOrigin::HumanPolicy)
            } else {
                automation
                    .human_queue_origin(self.evaluator)
                    .or_else(|| manual.then_some(CaseOrigin::HumanPolicy))
            };
            let new_eval_id = EvaluationId::generate();
            let transition = match plan_author_publication_with_level(
                Some(BoundPrincipal {
                    principal: actor,
                    standing,
                }),
                &pub_state,
                &mod_state,
                AuthorCommand::RequestPublic {
                    revision: revision_id,
                    expected: expected_generation,
                },
                Some(new_eval_id),
                human_origin.is_some(),
                owner_kind,
                requested_level,
            ) {
                Ok(t) => t,
                Err(ModerationPlanError::Rejected(ModerationError::Publication(
                    PublicationError::Stale,
                ))) => {
                    tx.rollback().await.map_err(classify)?;
                    return Ok(RequestPublicOutcome::Stale {
                        current_generation: pub_state.facts().generation,
                    });
                }
                Err(ModerationPlanError::Rejected(ModerationError::Publication(
                    PublicationError::RevisionRejected,
                ))) => {
                    tx.rollback().await.map_err(classify)?;
                    return Ok(RequestPublicOutcome::RevisionRejected);
                }
                Err(ModerationPlanError::Rejected(ModerationError::Publication(
                    PublicationError::UnknownRevision,
                ))) => {
                    tx.rollback().await.map_err(classify)?;
                    return Ok(RequestPublicOutcome::UnknownRevision);
                }
                Err(ModerationPlanError::Rejected(ModerationError::Publication(
                    PublicationError::WorkUnavailable,
                ))) => {
                    tx.rollback().await.map_err(classify)?;
                    return Ok(RequestPublicOutcome::WorkUnavailable);
                }
                Err(ModerationPlanError::Rejected(ModerationError::ReviewLevelRequired)) => {
                    tx.rollback().await.map_err(classify)?;
                    return Ok(RequestPublicOutcome::ReviewLevelRequired);
                }
                Err(ModerationPlanError::Rejected(ModerationError::ReviewLevelForbidden)) => {
                    tx.rollback().await.map_err(classify)?;
                    return Ok(RequestPublicOutcome::ReviewLevelForbidden);
                }
                Err(ModerationPlanError::Rejected(
                    ModerationError::ReviewLevelRequiresNewRevision,
                )) => {
                    tx.rollback().await.map_err(classify)?;
                    return Ok(RequestPublicOutcome::ReviewLevelRequiresNewRevision);
                }
                Err(e) => {
                    tx.rollback().await.map_err(classify)?;
                    return Err(integrity(
                        "plan_author_publication failed",
                        format!("{e:?}"),
                    ));
                }
            };

            let next_pub = transition.publication.facts();
            let next_mod = transition.moderation.facts();
            let pointer_rev = next_pub.pointer.map(|p| p.revision.as_uuid());
            let pointer_gen = next_pub.pointer.map(|p| p.intent_generation.get());
            let ever_public_uuids: Vec<Uuid> =
                next_pub.ever_public.iter().map(|r| r.as_uuid()).collect();

            let (submitted_at, review_level) = if owner_kind == PrincipalKind::Bot {
                let quota = bot_submission_quota(&mut tx, actor, Some(work_id)).await?;
                if let Err(limit) = quota.admit(transition.human_review.is_some()) {
                    return Ok(RequestPublicOutcome::BotSubmissionLimited(limit));
                }
                (Some(quota.observed_at), Some(next_mod.min_review_level))
            } else {
                (None, None)
            };

            // 4. Update work_publications
            query(
                "INSERT INTO work_publications (
                     work_id, audience, lifecycle, generation,
                     intent_revision_id, intent_generation,
                     pointer_revision_id, pointer_intent_generation,
                     hidden_revision_id, hidden_intent_generation,
                     review_withdrawn_revision_id, review_withdrawn_intent_generation,
                     ever_public, public_epoch,
                     policy_version, min_review_level, bot_first_submitted_at, updated_at
                 )
                 VALUES ($1, 'public', 'active', $2, $3, $2, $4, $5, $9, $10, $11, $12, $6, $7, $8, $13, $14, now())
                 ON CONFLICT (work_id) DO UPDATE SET
                     audience = 'public',
                     generation = EXCLUDED.generation,
                     intent_revision_id = EXCLUDED.intent_revision_id,
                     intent_generation = EXCLUDED.intent_generation,
                     pointer_revision_id = EXCLUDED.pointer_revision_id,
                     pointer_intent_generation = EXCLUDED.pointer_intent_generation,
                     hidden_revision_id = EXCLUDED.hidden_revision_id,
                     hidden_intent_generation = EXCLUDED.hidden_intent_generation,
                     review_withdrawn_revision_id = EXCLUDED.review_withdrawn_revision_id,
                     review_withdrawn_intent_generation = EXCLUDED.review_withdrawn_intent_generation,
                     ever_public = EXCLUDED.ever_public,
                     public_epoch = EXCLUDED.public_epoch,
                     bot_first_submitted_at = COALESCE(work_publications.bot_first_submitted_at, EXCLUDED.bot_first_submitted_at),
                     min_review_level = CASE
                         WHEN review_level_rank(work_publications.min_review_level) < review_level_rank(EXCLUDED.min_review_level)
                             THEN EXCLUDED.min_review_level
                         ELSE work_publications.min_review_level
                     END,
                     updated_at = now()",
            )
            .bind(work_id.as_uuid())
            .bind(next_pub.generation.get())
            .bind(revision_id.as_uuid())
            .bind(pointer_rev)
            .bind(pointer_gen)
            .bind(&ever_public_uuids)
            .bind(next_pub.public_epoch.get())
            .bind(mod_state.facts().policy.get())
            // O-17: the review-withdrawn page (and a hidden pointer) stays until the core clears
            // it, i.e. until a revision is readable again; a pending resubmission keeps it.
            .bind(next_pub.hidden.map(|p| p.revision.as_uuid()))
            .bind(next_pub.hidden.map(|p| p.intent_generation.get()))
            .bind(next_pub.review_withdrawn.map(|p| p.revision.as_uuid()))
            .bind(next_pub.review_withdrawn.map(|p| p.intent_generation.get()))
            .bind(next_mod.min_review_level.as_str())
            .bind(submitted_at)
            .execute(&mut *tx)
            .await
            .map_err(classify)?;

            // Cancel superseded bindings in the same commit as the new intent. Keep an
            // intervention on the old pointer while that snapshot is still readable (PUB-02).
            apply_pointer_effect(&mut tx, work_id, transition.effects.pointer).await?;
            query(
                "UPDATE work_evaluation_jobs SET state = 'withdrawn', lease_expires_at = NULL, updated_at = now()
                  WHERE work_id = $1 AND revision_id <> $2 AND state IN ('open', 'leased', 'rerouted')",
            )
            .bind(work_id.as_uuid())
            .bind(revision_id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
            if next_mod.min_review_level.requires_human() || owner_kind == PrincipalKind::Bot {
                query(
                    "UPDATE work_evaluation_jobs SET state = 'rerouted', lease_expires_at = NULL, updated_at = now()
                      WHERE work_id = $1 AND revision_id = $2 AND state IN ('open', 'leased')",
                )
                .bind(work_id.as_uuid())
                .bind(revision_id.as_uuid())
                .execute(&mut *tx)
                .await
                .map_err(classify)?;
            }
            super::moderation_write::close_stale_work_cases(&mut tx, work_id).await?;

            // 6. Decision, history, evaluator job and human case exactly as the core routed the
            // review: a resubmission keeps the revision's decision version; a paused mode or a
            // human re-review goes to the queue instead of the evaluator.
            if transition.ticket.is_some()
                || transition.human_review.is_some()
                || transition.review != ReviewRequest::None
            {
                write_decision(
                    &mut tx,
                    next_pub,
                    next_mod,
                    revision_id,
                    DecisionSource {
                        evaluation: transition.ticket.as_ref().map(|t| t.id),
                        ..Default::default()
                    },
                )
                .await?;
            }
            if let Some(ticket) = &transition.ticket {
                let EvaluationTarget::WorkRevision { digest, .. } = &ticket.target else {
                    return Err(integrity(
                        "ticket target must be work revision",
                        work_id.as_uuid(),
                    ));
                };
                // Pin external processing at submission. Legacy and mock jobs must never
                // acquire permission to send text merely because the worker was restarted.
                let provider = (self.evaluator == EvaluatorReadiness::OpenAiUnqualified)
                    .then_some(self.evaluator.routing());
                query(
                    "INSERT INTO work_evaluation_jobs (
                         id, work_id, revision_id, content_digest, policy_version, state,
                         claim_generation, attempts, max_attempts, scenario, created_at, updated_at
                     )
                     VALUES ($1, $2, $3, $4, $5, 'open', 0, 0, 3, $6, now(), now())",
                )
                .bind(ticket.id.as_uuid())
                .bind(work_id.as_uuid())
                .bind(revision_id.as_uuid())
                .bind(digest.as_str())
                .bind(ticket.policy.get())
                .bind(provider)
                .execute(&mut *tx)
                .await
                .map_err(classify)?;
            }
            if let Some(human) = transition.human_review {
                let origin = match transition.review {
                    ReviewRequest::PolicyRereview => CaseOrigin::PolicyRereview,
                    ReviewRequest::LevelRereview => human_origin.unwrap_or(CaseOrigin::HumanPolicy),
                    ReviewRequest::Fresh | ReviewRequest::Resubmitted => {
                        human_origin.unwrap_or(CaseOrigin::EvaluatorUncertain)
                    }
                    _ => CaseOrigin::EvaluatorUncertain,
                };
                open_work_case(
                    &mut tx,
                    next_mod,
                    PrincipalId::from_uuid(owner),
                    human,
                    origin,
                )
                .await?;
            }

            // 7. Write receipt
            query(
                "INSERT INTO work_publication_command_receipts (actor_id, work_id, operation, command_key, payload_digest, outcome, revision_id, generation, effective_review_level)
                 VALUES ($1, $2, 'request_public', $3, $4, $5, $6, $7, $8)",
            )
            .bind(actor.as_uuid())
            .bind(work_id.as_uuid())
            .bind(&command_key)
            .bind(digest.as_slice())
            .bind(transition.outcome.as_str())
            .bind(revision_id.as_uuid())
            .bind(next_pub.generation.get())
            .bind(review_level.map(ReviewLevel::as_str))
            .execute(&mut *tx)
            .await
            .map_err(classify)?;

            tx.commit().await.map_err(classify)?;

            Ok(RequestPublicOutcome::Accepted(AuthorPublicRequestOutcome {
                review_level,
                outcome: transition.outcome,
                generation: next_pub.generation,
                ticket: transition.ticket,
                replayed: false,
            }))
        }
    }

    fn withdraw_author_publication(
        &self,
        actor: PrincipalId,
        work_id: WorkId,
        command_key: &str,
        expected_generation: IntentGeneration,
        operation: AuthorWithdrawal,
    ) -> impl Future<Output = Result<AuthorWithdrawalResult, StoreError>> + Send {
        let command_key = command_key.to_string();
        async move {
            let draft_version = match operation {
                AuthorWithdrawal::DeleteDraft(version) => Some(version),
                _ => None,
            };
            let (operation, command) = match operation {
                AuthorWithdrawal::SetPrivate => (
                    "set_private",
                    AuthorCommand::SetPrivate {
                        expected: expected_generation,
                    },
                ),
                AuthorWithdrawal::Delete | AuthorWithdrawal::DeleteDraft(_) => (
                    "delete",
                    AuthorCommand::Delete {
                        expected: Some(expected_generation),
                    },
                ),
            };
            let payload_bytes = match draft_version {
                Some(version) => format!(
                    "delete_draft:{}:{}",
                    expected_generation.get(),
                    version.get()
                ),
                None => format!("{operation}:{}", expected_generation.get()),
            };
            let digest = Sha256::digest(payload_bytes.as_bytes());

            let mut tx = self.pool().begin().await.map_err(classify)?;

            let owner = super::moderation_write::lock_work(&mut tx, work_id).await?;
            if owner != Some(actor) {
                return Ok(AuthorWithdrawalResult::NotFound);
            }

            let standing = locked_standing(&mut tx, actor).await?;
            if standing != Standing::Active {
                return Err(StoreError::PrincipalSuspended);
            }

            if operation == "set_private" && terminal_work(&mut tx, work_id).await? {
                return Ok(AuthorWithdrawalResult::WorkUnavailable);
            }

            // Receipt after the standing fence: the actor's principal row FOR UPDATE serializes
            // every command of this actor, so a concurrent retry with the same key waits for the
            // first and replays its committed answer instead of racing it (as endorsement does).
            #[derive(sqlx::FromRow)]
            struct ReceiptRow {
                payload_digest: Vec<u8>,
                outcome: String,
                generation: Option<i64>,
            }

            let stored: Option<ReceiptRow> = query_as(
                "SELECT payload_digest, outcome, generation
                   FROM work_publication_command_receipts
                  WHERE actor_id = $1 AND work_id = $2 AND operation = $3 AND command_key = $4",
            )
            .bind(actor.as_uuid())
            .bind(work_id.as_uuid())
            .bind(operation)
            .bind(&command_key)
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?;

            if let Some(receipt) = stored {
                if receipt.payload_digest == digest.as_slice() {
                    let outcome = parse_outcome(&receipt.outcome)?;
                    let receipt_gen = receipt_generation(receipt.generation)?;
                    tx.commit().await.map_err(classify)?;
                    return Ok(AuthorWithdrawalResult::Accepted(AuthorWithdrawalOutcome {
                        outcome,
                        generation: receipt_gen,
                        replayed: true,
                    }));
                } else {
                    tx.rollback().await.map_err(classify)?;
                    return Ok(AuthorWithdrawalResult::KeyReused);
                }
            }

            if terminal_work(&mut tx, work_id).await? {
                return Ok(AuthorWithdrawalResult::WorkUnavailable);
            }

            // 3. Load paired state
            // Work lock serializes publication changes. Lock the version too: a text save
            // racing this command must settle before we decide whether the target still matches.
            if let Some(version) = draft_version {
                let sql = format!(
                    "SELECT d.version FROM working_drafts d JOIN works w ON w.id = d.work_id
                    WHERE w.id = $1 AND NOT {} FOR UPDATE OF d",
                    super::author_works::PUBLIC_LINEAGE
                );
                let current: Option<i64> = query_scalar(sqlx::AssertSqlSafe(sql))
                    .bind(work_id.as_uuid())
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(classify)?;
                if current != Some(version.get()) {
                    return Ok(AuthorWithdrawalResult::WorkUnavailable);
                }
            }
            let (pub_state, mod_state, _) = load_paired_state(&mut tx, actor, work_id).await?;

            if pub_state.facts().generation != expected_generation {
                tx.rollback().await.map_err(classify)?;
                return Ok(AuthorWithdrawalResult::Stale {
                    current_generation: pub_state.facts().generation,
                });
            }

            let transition = match plan_author_publication(
                Some(BoundPrincipal {
                    principal: actor,
                    standing,
                }),
                &pub_state,
                &mod_state,
                command,
                None,
            ) {
                Ok(t) => t,
                Err(ModerationPlanError::Rejected(ModerationError::Publication(
                    PublicationError::Stale,
                ))) => {
                    tx.rollback().await.map_err(classify)?;
                    return Ok(AuthorWithdrawalResult::Stale {
                        current_generation: pub_state.facts().generation,
                    });
                }
                Err(ModerationPlanError::Rejected(ModerationError::Publication(
                    PublicationError::WorkUnavailable,
                ))) => {
                    tx.rollback().await.map_err(classify)?;
                    return Ok(AuthorWithdrawalResult::WorkUnavailable);
                }
                Err(e) => {
                    tx.rollback().await.map_err(classify)?;
                    return Err(integrity(
                        "plan_author_publication failed",
                        format!("{e:?}"),
                    ));
                }
            };

            let next_pub = transition.publication.facts();

            if transition.outcome == AuthorOutcome::Deleted {
                retirement::write_work_retirement(&mut tx, next_pub, mod_state.facts().policy)
                    .await?;
            } else {
                // 4. Update work_publications to private
                let hidden_rev = next_pub.hidden.map(|p| p.revision.as_uuid());
                let hidden_gen = next_pub.hidden.map(|p| p.intent_generation.get());
                let ever_public_uuids: Vec<Uuid> =
                    next_pub.ever_public.iter().map(|r| r.as_uuid()).collect();

                query(
                "INSERT INTO work_publications (
                     work_id, audience, lifecycle, generation,
                     intent_revision_id, intent_generation,
                     pointer_revision_id, pointer_intent_generation,
                     hidden_revision_id, hidden_intent_generation,
                     review_withdrawn_revision_id, review_withdrawn_intent_generation,
                     ever_public, public_epoch,
                     policy_version, updated_at
                 )
                 VALUES ($1, 'private', 'active', $2, NULL, NULL, NULL, NULL, $3, $4, NULL, NULL, $5, $6, $7, now())
                 ON CONFLICT (work_id) DO UPDATE SET
                     audience = 'private',
                     generation = EXCLUDED.generation,
                     intent_revision_id = NULL,
                     intent_generation = NULL,
                     pointer_revision_id = NULL,
                     pointer_intent_generation = NULL,
                     hidden_revision_id = EXCLUDED.hidden_revision_id,
                     hidden_intent_generation = EXCLUDED.hidden_intent_generation,
                     review_withdrawn_revision_id = NULL,
                     review_withdrawn_intent_generation = NULL,
                     ever_public = EXCLUDED.ever_public,
                     public_epoch = EXCLUDED.public_epoch,
                     updated_at = now()",
            )
            .bind(work_id.as_uuid())
            .bind(next_pub.generation.get())
            .bind(hidden_rev)
            .bind(hidden_gen)
            .bind(&ever_public_uuids)
            .bind(next_pub.public_epoch.get())
            .bind(mod_state.facts().policy.get())
            .execute(&mut *tx)
            .await
            .map_err(classify)?;

                // 5. Delete pointer from publications; a readable epoch that ends here owes a work
                // invalidation in this transaction (#346).
                let cleared = query("DELETE FROM publications WHERE work_id = $1")
                    .bind(work_id.as_uuid())
                    .execute(&mut *tx)
                    .await
                    .map_err(classify)?;
                super::notification::work_left_public(&mut tx, work_id, cleared.rows_affected())
                    .await?;

                close_withdrawn_moderation(&mut tx, work_id).await?;
            }

            // 6. Write receipt
            query(
                "INSERT INTO work_publication_command_receipts (actor_id, work_id, operation, command_key, payload_digest, outcome, generation)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(actor.as_uuid())
            .bind(work_id.as_uuid())
            .bind(operation)
            .bind(&command_key)
            .bind(digest.as_slice())
            .bind(transition.outcome.as_str())
            .bind(next_pub.generation.get())
            .execute(&mut *tx)
            .await
            .map_err(classify)?;

            tx.commit().await.map_err(classify)?;

            Ok(AuthorWithdrawalResult::Accepted(AuthorWithdrawalOutcome {
                outcome: transition.outcome,
                generation: next_pub.generation,
                replayed: false,
            }))
        }
    }
}
