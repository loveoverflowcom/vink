//! What one work's rows say about its publication and its review, read together (#158, #1488).
//!
//! Read only, and below every command that decides on a work: author publication, human review,
//! appeals and the evaluation worker restore the same facts here and name no other command. A
//! caller that decides takes the locks of [`super::moderation_write`] first; this module takes none.

use sqlx::types::Json;
use sqlx::{PgConnection, query_as, query_scalar};
use time::OffsetDateTime;
use uuid::Uuid;

use super::error::{classify, integrity};
use crate::application::ports::StoreError;
use crate::domain::document::{DocumentData, Title};
use crate::domain::ids::{EvaluationId, GrantId, PrincipalId, RevisionId, WorkId};
use crate::domain::moderation::{
    AdminVerdict, DecisionProvenance, DecisionReason, DecisionVersion, EvaluationJobFacts,
    EvaluationTarget, JobState, NeedsAdminCause, PolicyReasonCode, PolicyVersion, ReviewLevel,
    RevisionDecisionFacts, WorkModeration, WorkModerationFacts, WorkRejectionKind,
};
use crate::domain::publication::{
    Audience, DeletionProvenance, IntentGeneration, Lifecycle, Moderation, PublicEpoch,
    PublicPointer, Publication, PublicationFacts, PublishIntent, RevisionFacts, Snapshot,
};
use crate::domain::revision::{ContentHash, RevisionContent};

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
pub(super) async fn load_paired_state(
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

/// The same facts for the author's state read. The body never leaves the database: a revision is
/// its stored binding.
pub(super) async fn load_state_facts(
    conn: &mut PgConnection,
    actor: PrincipalId,
    work_id: WorkId,
) -> Result<PairedFacts<ContentHash>, StoreError> {
    load_paired_facts(conn, actor, work_id, STATE_REVISIONS_SQL, |rev| {
        revision_binding(rev)
    })
    .await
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

/// The work is deleted or removed: nothing can be submitted, decided or discussed on it again.
pub(super) async fn terminal_work(
    conn: &mut PgConnection,
    work: WorkId,
) -> Result<bool, StoreError> {
    query_scalar(
        "SELECT EXISTS (SELECT 1 FROM work_publications WHERE work_id = $1 AND lifecycle <> 'active')",
    )
    .bind(work.as_uuid())
    .fetch_one(&mut *conn)
    .await
    .map_err(classify)
}
