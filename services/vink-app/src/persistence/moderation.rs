//! Moderation persistence: directory, grants, groups, cases and automation (#159, MOD-09..15).
//!
//! Every command runs in one transaction that takes the shared lock order of
//! [`super::moderation_write`], places the standing fence (`principal::require_active`) on the
//! acting principal before it reads the directory, and writes its audit in the same commit. A
//! command that decides on or opens a case for a bot's work fences the bot too
//! (`principal::require_active_reviewer`).

pub mod appointments;
pub mod comment;
pub mod history;
pub mod people;
pub mod staff;
pub mod system;

use sqlx::{
    Connection, PgConnection, PgPool, Postgres, Transaction, query, query_as, query_scalar,
};
use time::OffsetDateTime;
use uuid::Uuid;

use super::moderation_write::{
    DecisionSource, apply_pointer_effect, lock_work, reroute_open_jobs, revalidate_claims,
    sync_job_states, write_case, write_decision, write_publication_pointers,
};
use super::postgres::{classify, integrity};
use super::principal::{require_active, require_active_reviewer, stored_kind};
use crate::application::moderation::{ModerationActionError, case_refusal_to_action_error};
use crate::application::ports::StoreError;
use crate::application::profile::AvatarRef;
use crate::domain::document::DocumentData;
use crate::domain::ids::{CaseId, GrantId, GroupId, PrincipalId, RevisionId, WorkId};
use crate::domain::moderation::authority::{
    AdminSeat, AuthorityBasis, AuthorityRefusal, DirectoryAudit, DirectoryChange, DirectoryError,
    DirectoryFacts, GrantFacts, GrantOrigin, GrantScope, GrantSpec, Grantee, GroupFacts,
    ModerationDirectory, ReviewActor, ReviewCapability, ReviewTarget,
};
use crate::domain::moderation::automation::{
    Automation, AutomationChange, AutomationError, AutomationMode, AutomationVersion,
    EvaluatorReadiness, WorkReviewPolicy,
};
use crate::domain::moderation::case::{
    CaseEvent, CaseFacts, CaseOrigin, CaseRefusal, CaseState, CaseTransition, CaseVerdict,
    CaseVersion, CloseReason, InternalNote, NoteFacts, ReviewCase, ReviewSubject,
};
use crate::domain::moderation::{
    AdminTransition, DecisionReason, DecisionVersion, ModerationError, ReviewLevel,
};
use crate::domain::principal::{PrincipalKind, Standing};

// ---------------------------------------------------------------------------
// 1. Directory and admin seats
// ---------------------------------------------------------------------------

pub async fn load_moderation_directory(
    conn: &mut PgConnection,
    _now: OffsetDateTime,
) -> Result<ModerationDirectory, StoreError> {
    ModerationDirectory::restore(load_directory_facts(conn).await?)
        .map_err(|e| integrity("moderation directory restore failed", e))
}

pub(super) async fn load_directory_facts(
    conn: &mut PgConnection,
) -> Result<DirectoryFacts, StoreError> {
    load_directory_facts_scoped(conn, None).await
}

/// #744 Staff admission: whether `actor` holds a live admin seat and is not suspended or deleted,
/// read now from the actor's own rows (the same policy as every admin-only command, which checks
/// it again at its own commit). Nothing here is cached.
pub async fn admin_seat_now(
    conn: &mut PgConnection,
    actor: PrincipalId,
    now: OffsetDateTime,
) -> Result<Result<AdminSeat, AuthorityRefusal>, StoreError> {
    Ok(load_queue_directory(conn, actor)
        .await?
        .require_admin(actor, now))
}

pub(super) async fn load_queue_directory(
    conn: &mut PgConnection,
    actor: PrincipalId,
) -> Result<ModerationDirectory, StoreError> {
    ModerationDirectory::restore(load_directory_facts_scoped(conn, Some(actor.as_uuid())).await?)
        .map_err(|e| integrity("queue directory restore", e))
}

/// Load the admitted actor's current rows in the caller's read snapshot, using only
/// the source of authority available on that surface.
pub(super) async fn review_directory(
    conn: &mut PgConnection,
    reviewer: ReviewActor,
) -> Result<ModerationDirectory, StoreError> {
    let mut facts = load_directory_facts_scoped(conn, Some(reviewer.principal().as_uuid())).await?;
    match reviewer {
        ReviewActor::Moderator(_) => facts.admins.clear(),
        ReviewActor::Admin(_) => facts.grants.clear(),
    }
    ModerationDirectory::restore(facts).map_err(|e| integrity("review directory restore", e))
}

async fn admin_read_snapshot(
    pool: &PgPool,
    actor: PrincipalId,
) -> Result<Transaction<'_, Postgres>, ModerationActionError> {
    let mut tx = super::discussion::read_snapshot(pool).await?;
    admin_seat_now(&mut tx, actor, OffsetDateTime::now_utc())
        .await?
        .map_err(|refusal| ModerationActionError::Forbidden(refusal.as_str()))?;
    Ok(tx)
}

pub async fn read_automation_for_admin(
    pool: &PgPool,
    actor: PrincipalId,
) -> Result<Automation, ModerationActionError> {
    let mut tx = admin_read_snapshot(pool, actor).await?;
    let state = load_automation(&mut tx).await?;
    tx.commit().await.map_err(classify)?;
    Ok(state)
}

/// Authorization selectivity varies by actor. Generic prepared plans can scan/sort the
/// entire queue even when LIMIT is small; plan against this request's scope and cursor.
/// SET LOCAL is restored when the read transaction ends, including on refusal/error.
pub(super) async fn queue_snapshot(pool: &PgPool) -> Result<Transaction<'_, Postgres>, StoreError> {
    let mut tx = super::discussion::read_snapshot(pool).await?;
    query("SET LOCAL plan_cache_mode = force_custom_plan")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    Ok(tx)
}

async fn load_directory_facts_scoped(
    conn: &mut PgConnection,
    actor: Option<Uuid>,
) -> Result<DirectoryFacts, StoreError> {
    // 1. Admins
    let admin_rows: Vec<Uuid> = query_scalar("SELECT principal_id FROM moderation_admin_seats WHERE ($1::uuid IS NULL OR principal_id = $1)").bind(actor)
        .fetch_all(&mut *conn)
        .await
        .map_err(classify)?;
    let admins: Vec<PrincipalId> = admin_rows.into_iter().map(PrincipalId::from_uuid).collect();

    // 2. Suspended principals
    let suspended_rows: Vec<Uuid> = query_scalar(
        "SELECT principal_id FROM principal_suspensions
          WHERE lifted_at IS NULL AND ($1::uuid IS NULL OR principal_id = $1)
         UNION
         SELECT principal_id FROM account_deletions
          WHERE principal_id IS NOT NULL AND ($1::uuid IS NULL OR principal_id = $1)",
    )
    .bind(actor)
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;
    let suspended: Vec<PrincipalId> = suspended_rows
        .into_iter()
        .map(PrincipalId::from_uuid)
        .collect();

    // Only purpose-issued V1 appointments participate in current authority.
    let rows: Vec<(Uuid, Uuid, Option<OffsetDateTime>, bool)> = query_as(
        "SELECT id, appointment_principal_id, expires_at, revoked FROM moderation_grants
          WHERE capability = 'moderator' AND ($1::uuid IS NULL OR (appointment_principal_id = $1 AND NOT revoked))
          ORDER BY id",
    )
    .bind(actor)
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;
    let grants = rows
        .into_iter()
        .map(|(id, principal, expires_at, revoked)| GrantFacts {
            id: GrantId::from_uuid(id),
            grantee: Grantee::Principal(PrincipalId::from_uuid(principal)),
            capability: ReviewCapability::Moderator,
            scope: GrantScope::Global,
            expires_at,
            revoked,
            origin: GrantOrigin::Admin,
        })
        .collect();

    // Group membership is Staff directory data and never grants review authority in V1.
    if actor.is_some() {
        return Ok(DirectoryFacts {
            admins,
            suspended,
            grants,
            groups: Vec::new(),
        });
    }
    // 5. Groups and members
    #[derive(sqlx::FromRow)]
    struct GroupRow {
        id: Uuid,
        members: Vec<Uuid>,
    }

    let group_rows: Vec<GroupRow> = query_as(
        "SELECT g.id, coalesce(array_agg(m.principal_id) FILTER (WHERE m.principal_id IS NOT NULL), '{}') AS members
           FROM moderation_groups g
           LEFT JOIN moderation_group_members m ON m.group_id = g.id
          GROUP BY g.id",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;

    let groups = group_rows
        .into_iter()
        .map(|r| GroupFacts {
            id: GroupId::from_uuid(r.id),
            members: r.members.into_iter().map(PrincipalId::from_uuid).collect(),
        })
        .collect();

    Ok(DirectoryFacts {
        admins,
        suspended,
        grants,
        groups,
    })
}

/// The admin prefix of an admin-only command: standing fence, then directory and seat.
async fn admin_seat(
    tx: &mut Transaction<'_, Postgres>,
    admin: PrincipalId,
    now: OffsetDateTime,
) -> Result<(ModerationDirectory, AdminSeat), ModerationActionError> {
    if !lock_admin_seat(tx, admin).await? {
        return Err(ModerationActionError::Forbidden("not_admin"));
    }
    require_active(tx, admin).await?;
    let directory = load_moderation_directory(tx, now).await?;
    let seat = directory
        .require_admin(admin, now)
        .map_err(|e| ModerationActionError::Forbidden(e.as_str()))?;
    Ok((directory, seat))
}

/// Lock the seat ahead of principal locks on paths that must serialize against its deletion.
pub(super) async fn lock_admin_seat(
    conn: &mut PgConnection,
    actor: PrincipalId,
) -> Result<bool, StoreError> {
    let seat: Option<Uuid> = query_scalar(
        "SELECT principal_id FROM moderation_admin_seats WHERE principal_id = $1 FOR SHARE",
    )
    .bind(actor.as_uuid())
    .fetch_optional(conn)
    .await
    .map_err(classify)?;
    Ok(seat.is_some())
}

/// Restrict the directory to rows this transaction actually locked. A concurrent grant, seat or
/// membership insertion can otherwise appear in a later READ COMMITTED statement without a fence.
pub(super) async fn lock_actor_authority(
    conn: &mut sqlx::PgConnection,
    reviewer: ReviewActor,
) -> Result<ModerationDirectory, StoreError> {
    let actor = reviewer.principal();
    if matches!(reviewer, ReviewActor::Admin(_)) {
        let seat_locked = lock_admin_seat(conn, actor).await?;
        let mut facts = load_directory_facts_scoped(conn, Some(actor.as_uuid())).await?;
        facts.admins.retain(|_| seat_locked);
        facts.grants.clear();
        return ModerationDirectory::restore(facts)
            .map_err(|e| integrity("locked admin review directory", e));
    }
    let actor_id = actor.as_uuid();
    let locked: Vec<Uuid> = query_scalar(
        "SELECT id FROM moderation_grants
          WHERE appointment_principal_id = $1 AND capability = 'moderator' AND NOT revoked
          ORDER BY id FOR SHARE",
    )
    .bind(actor_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;
    let mut facts = load_directory_facts_scoped(conn, Some(actor_id)).await?;
    facts.admins.clear();
    facts
        .grants
        .retain(|grant| locked.contains(&grant.id.as_uuid()));
    ModerationDirectory::restore(facts).map_err(|e| integrity("locked moderation directory", e))
}

async fn write_directory_audit(
    conn: &mut PgConnection,
    audit: DirectoryAudit,
) -> Result<(), StoreError> {
    let (change, grant, group, member) = match audit.change {
        DirectoryChange::Granted(g) => ("granted", Some(g.as_uuid()), None, None),
        DirectoryChange::Revoked(g) => ("revoked", Some(g.as_uuid()), None, None),
        DirectoryChange::Joined { group, member } => (
            "joined",
            None,
            Some(group.as_uuid()),
            Some(member.as_uuid()),
        ),
        DirectoryChange::Left { group, member } => {
            ("left", None, Some(group.as_uuid()), Some(member.as_uuid()))
        }
    };
    query(
        "INSERT INTO moderation_directory_audit (id, admin_id, change, grant_id, group_id, member_id, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(Uuid::now_v7())
    .bind(audit.admin.as_uuid())
    .bind(change)
    .bind(grant)
    .bind(group)
    .bind(member)
    .bind(audit.at)
    .execute(&mut *conn)
    .await
    .map_err(classify)?;
    Ok(())
}

/// Staff already holds the acting Admin. A concurrent approval can hold the bot first,
/// then wait for that same Admin. Reject an ineligible target without locking it.
/// Keep the normal member lock and composite FK for a concurrent removal or replacement.
async fn require_member_target(
    conn: &mut PgConnection,
    target: PrincipalId,
) -> Result<(), StoreError> {
    match stored_kind(conn, target).await? {
        PrincipalKind::Member => Ok(()),
        PrincipalKind::Bot => Err(StoreError::BotRoleForbidden),
    }
}

/// Only for an INSERT whose target principal is already locked in this transaction.
/// Without the lock the same composite FK can also mean that the principal is missing.
fn classify_role_insert(error: sqlx::Error) -> StoreError {
    if let sqlx::Error::Database(db) = &error
        && db.is_foreign_key_violation()
        && matches!(
            db.constraint(),
            Some(
                "moderation_admin_seats_member_fkey"
                    | "moderation_grants_member_fkey"
                    | "moderation_group_members_member_fkey"
            )
        )
    {
        return StoreError::BotRoleForbidden;
    }
    classify(error)
}

/// A grant must synchronously invalidate the subject's outstanding request
/// and mailbox proofs. Persistence owns the lock, the API adapter owns RPC.
pub type InvalidateFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), StoreError>> + Send + 'a>>;
pub trait RecoveryInvalidator: Sync {
    fn invalidate(&self, subject: Uuid) -> InvalidateFuture<'_>;
}

async fn invalidate_recovery(
    conn: &mut PgConnection,
    target: PrincipalId,
    client: Option<&dyn RecoveryInvalidator>,
) -> Result<(), StoreError> {
    let subjects: Vec<String> = query_scalar(
        "SELECT subject_id FROM principal_bindings
        WHERE principal_id=$1 AND authority='vink-identity' FOR SHARE",
    )
    .bind(target.as_uuid())
    .fetch_all(conn)
    .await
    .map_err(classify)?;
    for raw in subjects {
        let subject = Uuid::try_parse(&raw)
            .map_err(|_| StoreError::Unavailable("invalid native subject".into()))?;
        client
            .ok_or_else(|| StoreError::Unavailable("identity required for seat grant".into()))?
            .invalidate(subject)
            .await?;
    }
    Ok(())
}

/// A missing seat has no row to lock. SHARE is compatible with other recoveries,
/// and conflicts with the existing directory writers and ordinary seat inserts.
/// READ COMMITTED gives a new snapshot *after* any earlier grant commits.
pub async fn recovery_admission(
    pool: &PgPool,
    subject: Uuid,
) -> Result<(Transaction<'static, Postgres>, bool), StoreError> {
    let mut tx = pool
        .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
        .await
        .map_err(classify)?;
    query("SET LOCAL lock_timeout='1s'")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    query("LOCK TABLE moderation_admin_seats IN SHARE MODE")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    let held:bool=query_scalar("SELECT EXISTS(SELECT FROM principal_bindings b JOIN moderation_admin_seats s USING(principal_id)
        WHERE b.authority='vink-identity' AND b.subject_id=$1)")
        .bind(subject.to_string()).fetch_one(&mut *tx).await.map_err(classify)?;
    Ok((tx, held))
}

/// Local principals without a native account need no invalidation.
pub async fn add_admin_seat(
    conn: &mut PgConnection,
    operator: &str,
    principal: PrincipalId,
    reason: Option<&str>,
) -> Result<bool, StoreError> {
    grant_admin_seat(conn, operator, principal, reason, None).await
}

/// Operator CLI. Abort the grant if the bound account cannot be fenced.
pub async fn grant_admin_seat(
    conn: &mut PgConnection,
    operator: &str,
    principal: PrincipalId,
    reason: Option<&str>,
    client: Option<&dyn RecoveryInvalidator>,
) -> Result<bool, StoreError> {
    let mut tx = conn.begin().await.map_err(classify)?;
    staff::lock_seats(&mut tx).await?;
    let changed = add_admin_seat_in(&mut tx, operator, None, principal, reason).await?;
    if changed && let Err(error) = invalidate_recovery(&mut tx, principal, client).await {
        // The caller owns this connection. SQLx's deferred rollback on drop
        // would retain the directory lock until its next command.
        tx.rollback().await.map_err(classify)?;
        return Err(error);
    }
    tx.commit().await.map_err(classify)?;
    Ok(changed)
}

async fn add_admin_seat_in(
    conn: &mut PgConnection,
    operator: &str,
    admin: Option<PrincipalId>,
    principal: PrincipalId,
    reason: Option<&str>,
) -> Result<bool, StoreError> {
    if admin.is_some() {
        require_member_target(conn, principal).await?;
    }
    let known: Option<i32> = query_scalar("SELECT 1 FROM principals WHERE id = $1 FOR SHARE")
        .bind(principal.as_uuid())
        .fetch_optional(&mut *conn)
        .await
        .map_err(classify)?;
    if known.is_none() {
        return Err(StoreError::UnknownPrincipal);
    }
    let added: Option<Uuid> = query_scalar(
        "INSERT INTO moderation_admin_seats (principal_id, created_at)
         VALUES ($1, now())
         ON CONFLICT (principal_id) DO NOTHING
         RETURNING principal_id",
    )
    .bind(principal.as_uuid())
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify_role_insert)?;
    if added.is_some() {
        insert_admin_audit(conn, operator, admin, "add", principal, reason).await?;
    }
    Ok(added.is_some())
}

/// Operator CLI: remove an admin seat. A case the former admin held only as admin goes back to
/// the queue in the same commit. Returns whether a seat was removed.
pub async fn remove_admin_seat(
    conn: &mut PgConnection,
    operator: &str,
    principal: PrincipalId,
    reason: Option<&str>,
) -> Result<bool, StoreError> {
    let mut tx = conn.begin().await.map_err(classify)?;
    staff::lock_seats(&mut tx).await?;
    let changed = remove_admin_seat_in(&mut tx, operator, None, principal, reason).await?;
    tx.commit().await.map_err(classify)?;
    Ok(changed)
}

async fn remove_admin_seat_in(
    conn: &mut PgConnection,
    operator: &str,
    admin: Option<PrincipalId>,
    principal: PrincipalId,
    reason: Option<&str>,
) -> Result<bool, StoreError> {
    let removed: Option<Uuid> = query_scalar(
        "DELETE FROM moderation_admin_seats WHERE principal_id = $1 RETURNING principal_id",
    )
    .bind(principal.as_uuid())
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?;
    if removed.is_some() {
        insert_admin_audit(conn, operator, admin, "remove", principal, reason).await?;
        let now = OffsetDateTime::now_utc();
        let directory = load_moderation_directory(conn, now).await?;
        revalidate_claims(conn, &directory, Some(principal), now).await?;
    }
    Ok(removed.is_some())
}

async fn insert_admin_audit(
    conn: &mut PgConnection,
    operator: &str,
    admin: Option<PrincipalId>,
    action: &str,
    principal: PrincipalId,
    reason: Option<&str>,
) -> Result<(), StoreError> {
    // Recovery CLI keeps working against the schema that predates structured Staff actors.
    let sql = if admin.is_some() {
        "INSERT INTO moderation_admin_audit (id, operator, action, principal_id, reason, created_at, admin_id)
         VALUES ($1, $2, $3, $4, $5, now(), $6)"
    } else {
        "INSERT INTO moderation_admin_audit (id, operator, action, principal_id, reason, created_at)
         VALUES ($1, $2, $3, $4, $5, now())"
    };
    let insert = query(sql)
        .bind(Uuid::now_v7())
        .bind(operator)
        .bind(action)
        .bind(principal.as_uuid())
        .bind(reason);
    let insert = match admin {
        Some(actor) => insert.bind(actor.as_uuid()),
        None => insert,
    };
    insert.execute(&mut *conn).await.map_err(classify)?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct AdminSeatRecord {
    pub principal_id: PrincipalId,
    pub display_name: String,
    pub created_at: OffsetDateTime,
}

pub async fn list_admin_seats(conn: &mut PgConnection) -> Result<Vec<AdminSeatRecord>, StoreError> {
    #[derive(sqlx::FromRow)]
    struct Row {
        principal_id: Uuid,
        display_name: String,
        created_at: OffsetDateTime,
    }

    let rows: Vec<Row> = query_as(
        "SELECT s.principal_id, p.display_name, s.created_at
           FROM moderation_admin_seats s
           JOIN principals p ON p.id = s.principal_id
          ORDER BY s.created_at, s.principal_id",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;

    Ok(rows
        .into_iter()
        .map(|r| AdminSeatRecord {
            principal_id: PrincipalId::from_uuid(r.principal_id),
            display_name: r.display_name,
            created_at: r.created_at,
        })
        .collect())
}

// ---------------------------------------------------------------------------
// 2. Automation mode (MOD-14)
// ---------------------------------------------------------------------------

pub async fn load_automation(conn: &mut PgConnection) -> Result<Automation, StoreError> {
    select_automation(conn, false).await
}

/// A share lock fences author submissions and worker results against concurrent policy changes.
pub(crate) async fn locked_automation(conn: &mut PgConnection) -> Result<Automation, StoreError> {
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

/// Apply one policy or switch change. Routing to humans drains open or leased jobs in the same
/// commit. Resuming or selecting another policy applies to new submissions only.
pub async fn change_automation(
    pool: &PgPool,
    admin: PrincipalId,
    expected: AutomationVersion,
    change: AutomationChange,
    reason: Option<DecisionReason>,
    recent_until: Option<OffsetDateTime>,
    evaluator: EvaluatorReadiness,
) -> Result<Automation, ModerationActionError> {
    if change.requires_reauthentication() && recent_until.is_none() {
        return Err(ModerationActionError::Forbidden(
            "reauthentication_required",
        ));
    }
    let mut tx = pool.begin().await.map_err(classify)?;
    let (directory, _) = admin_seat(&mut tx, admin, OffsetDateTime::now_utc()).await?;
    let _: i32 = query_scalar("SELECT id FROM moderation_automation_state WHERE id = 1 FOR UPDATE")
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    let current = load_automation(&mut tx).await?;
    let now: OffsetDateTime = query_scalar("SELECT clock_timestamp()")
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    if recent_until.is_some_and(|until| now > until) {
        return Err(ModerationActionError::Forbidden(
            "reauthentication_required",
        ));
    }
    let (next, audit) = current
        .change(&directory, admin, expected, change, reason, now)
        .map_err(|e| match e {
            AutomationError::Authority(a) => ModerationActionError::Forbidden(a.as_str()),
            AutomationError::Stale => ModerationActionError::Conflict("automation_version_stale"),
            AutomationError::Unchanged => ModerationActionError::ValidationFailed("mode_unchanged"),
            AutomationError::ReasonRequired => {
                ModerationActionError::ValidationFailed("reason_required")
            }
            AutomationError::VersionExhausted => ModerationActionError::Internal,
        })?;

    query(
        "UPDATE moderation_automation_state
            SET mode = $1, work_review_policy = $2, version = $3, updated_at = $4
          WHERE id = 1",
    )
    .bind(next.mode().as_str())
    .bind(next.work_review_policy().as_str())
    .bind(next.version().get())
    .bind(audit.at)
    .execute(&mut *tx)
    .await
    .map_err(classify)?;

    let change_kind = match audit.change {
        AutomationChange::Mode(_) => "mode",
        AutomationChange::WorkReviewPolicy(_) => "policy",
    };
    query(
        "INSERT INTO moderation_automation_audit
             (id, admin_id, mode, work_review_policy, change_kind, version, reason, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::now_v7())
    .bind(audit.admin.as_uuid())
    .bind(next.mode().as_str())
    .bind(next.work_review_policy().as_str())
    .bind(change_kind)
    .bind(audit.version.get())
    .bind(audit.reason.as_str())
    .bind(audit.at)
    .execute(&mut *tx)
    .await
    .map_err(classify)?;

    if let Some(origin) = next.human_queue_origin(evaluator) {
        reroute_open_jobs(&mut tx, origin).await?;
    } else {
        super::moderation_write::reroute_non_automatic_jobs(&mut tx, None, None).await?;
    }
    if let Some(until) = recent_until {
        staff::commit_recent(tx, until).await?;
    } else {
        tx.commit().await.map_err(classify)?;
    }
    Ok(next)
}

// ---------------------------------------------------------------------------
// 3. Review case reads
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct CaseSummary {
    pub title: Option<String>,
    pub id: CaseId,
    pub subject_kind: String,
    pub work_id: WorkId,
    pub revision_id: Option<RevisionId>,
    pub decision_version: i64,
    pub origin: String,
    pub version: i64,
    pub state: String,
    pub claimed_by: Option<PrincipalId>,
    pub content_owner: PrincipalId,
    pub work_owner: PrincipalId,
    pub created_at: OffsetDateTime,
    pub author_name: String,
    pub avatar: Option<AvatarRef>,
    pub excerpt: Option<String>,
    /// The level this case shows its reader ([`case_level`]).
    pub review_level: ReviewLevel,
    pub author_kind: PrincipalKind,
    /// Staff only: `None` for a Product reviewer, who is not told about the author's standing.
    pub author_standing: Option<Standing>,
}

impl CaseSummary {
    pub fn target(&self) -> ReviewTarget {
        ReviewTarget {
            capability: ReviewCapability::Works,
            work: self.work_id,
            content_owner: self.content_owner,
            work_owner: self.work_owner,
        }
    }
}

pub async fn list_open_work_cases(
    pool: &PgPool,
    reviewer: ReviewActor,
    page: &crate::domain::moderation_queue::QueueQuery,
) -> Result<(Vec<CaseSummary>, String), ModerationActionError> {
    let actor = reviewer.principal();
    let mut tx = queue_snapshot(pool).await?;
    let now: OffsetDateTime = query_scalar("SELECT transaction_timestamp()")
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    let directory = review_directory(&mut tx, reviewer).await?;
    let (global, works) = directory
        .capability_scope(actor, ReviewCapability::Works, now)
        .ok_or(ModerationActionError::Forbidden("not_authorized"))?;
    let works: Vec<Uuid> = works.into_iter().map(|w| w.as_uuid()).collect();
    let (after_at, after_id) = page.bounds();
    #[derive(sqlx::FromRow)]
    struct Row {
        title: Option<String>,
        id: Uuid,
        subject_kind: String,
        work_id: Uuid,
        revision_id: Option<Uuid>,
        decision_version: i64,
        origin: String,
        version: i64,
        state: String,
        claimed_by: Option<Uuid>,
        target_content_owner: Uuid,
        target_work_owner: Uuid,
        created_at: OffsetDateTime,
        document: sqlx::types::Json<DocumentData>,
        author_name: String,
        author_kind: String,
        author_suspended: Option<bool>,
        avatar_id: Option<String>,
        readable: bool,
        min_review_level: String,
        review_level: String,
    }

    // The level filter runs inside the query, before the keyset bound and LIMIT, so a page
    // holds as many cases as the actor may see and a hidden case leaves no gap or count.
    let is_staff = matches!(reviewer, ReviewActor::Admin(_));
    let filter_level = is_staff
        .then(|| page.filters().review_level.map(|level| level.as_str()))
        .flatten();
    let filter_author = is_staff
        .then(|| page.filters().author_kind.map(|kind| kind.as_str()))
        .flatten();
    let rows: Vec<Row> = query_as(WORK_QUEUE_SQL)
        .bind(actor.as_uuid())
        .bind(global)
        .bind(&works)
        .bind(after_at)
        .bind(after_id)
        .bind(page.fetch())
        .bind(is_staff)
        .bind(filter_level)
        .bind(filter_author)
        .fetch_all(&mut *tx)
        .await
        .map_err(classify)?;

    rows.into_iter()
        .map(|r| {
            Ok(CaseSummary {
                excerpt: super::postgres::decorative_excerpt(
                    r.document,
                    r.title.as_deref().unwrap_or_default(),
                ),
                review_level: case_level(
                    reviewer,
                    r.readable,
                    &r.min_review_level,
                    &r.review_level,
                )?,
                author_kind: PrincipalKind::parse(&r.author_kind)
                    .ok_or_else(|| integrity("author kind invalid", &r.author_kind))?,
                author_standing: r.author_suspended.map(standing),
                author_name: r.author_name,
                avatar: AvatarRef::resolve(r.avatar_id.as_deref()),
                title: r.title,
                id: CaseId::from_uuid(r.id),
                subject_kind: r.subject_kind,
                work_id: WorkId::from_uuid(r.work_id),
                revision_id: r.revision_id.map(RevisionId::from_uuid),
                decision_version: r.decision_version,
                origin: r.origin,
                version: r.version,
                state: r.state,
                claimed_by: r.claimed_by.map(PrincipalId::from_uuid),
                content_owner: PrincipalId::from_uuid(r.target_content_owner),
                work_owner: PrincipalId::from_uuid(r.target_work_owner),
                created_at: r.created_at,
            })
        })
        .collect::<Result<Vec<_>, StoreError>>()
        .map(|cases| (cases, page.authority_key(global, &works)))
        .map_err(Into::into)
}

/// The level of a case (MOD-17): the larger of the work's and the revision's level. Product
/// sees the public revision at its own level: the work's level may have been raised by a later
/// submission that Product must not learn about (#1283 AC-06).
fn case_level(
    reviewer: ReviewActor,
    readable: bool,
    work: &str,
    revision: &str,
) -> Result<ReviewLevel, StoreError> {
    let parse = |raw: &str| {
        ReviewLevel::parse(raw).ok_or_else(|| integrity("case review level invalid", raw))
    };
    let (work, revision) = (parse(work)?, parse(revision)?);
    Ok(match reviewer {
        ReviewActor::Moderator(_) if readable => revision,
        _ => work.max(revision),
    })
}

const fn standing(suspended: bool) -> Standing {
    if suspended {
        Standing::Suspended
    } else {
        Standing::Active
    }
}

// Mirror case_level and ReviewActor::can_access_work_case before LIMIT, including the Q5
// exception only for an open intervention bound to the exact readable decision. $7 is Staff
// admission; only Staff learns the author's standing, and never its reason. The unique
// active suspension makes this a scalar lookup per page item, avoiding a hash of every
// suspended principal when PostgreSQL plans the Staff query.
pub const WORK_QUEUE_SQL: &str = "SELECT c.id, c.subject_kind, c.work_id, c.revision_id, c.decision_version, c.origin, c.version, c.state,
                c.claimed_by, c.target_content_owner, c.target_work_owner, c.created_at, r.title, r.document,
                p.display_name AS author_name, p.kind AS author_kind, a.avatar_id, r.readable, r.min_review_level, r.review_level,
                CASE WHEN $7::boolean THEN (SELECT s.principal_id FROM principal_suspensions s
                      WHERE s.principal_id = p.id AND s.lifted_at IS NULL) IS NOT NULL END AS author_suspended
           FROM moderation_cases c
           JOIN principals p ON p.id = c.target_content_owner
           LEFT JOIN public_author_attribution a ON a.id = c.target_content_owner
           JOIN LATERAL (
               SELECT snapshot.title, snapshot.document, t.readable, wp.min_review_level, m.review_level
               FROM work_review_targets t
               JOIN revisions snapshot ON snapshot.work_id = t.work_id AND snapshot.id = t.revision_id
               JOIN work_publications wp ON wp.work_id = t.work_id
               JOIN work_revision_moderation m ON m.work_id = t.work_id AND m.revision_id = t.revision_id
               WHERE t.work_id = c.work_id AND t.revision_id = c.revision_id
                 AND t.owner_id = c.target_work_owner AND t.owner_id = c.target_content_owner
                 AND t.decision_version = c.decision_version AND t.content_hash = c.content_digest
                 AND (t.readable OR t.submitted)
                 AND ($7::boolean OR (m.review_level <> 'admin' AND (t.readable OR wp.min_review_level <> 'admin'))
                      OR (c.origin = 'reviewer_intervention' AND t.readable))
               LIMIT 1
           ) r ON true
          WHERE c.state IN ('queued', 'claimed', 'escalated') AND c.subject_kind = 'work_revision'
            AND c.target_content_owner <> $1 AND c.target_work_owner <> $1
            AND ($2::boolean OR c.work_id = ANY($3::uuid[]))
            AND ($4::timestamptz IS NULL OR (c.created_at,c.id) > ($4,$5))
            AND ($8::text IS NULL OR (
                ($8 = 'admin' AND (c.state = 'escalated' OR r.min_review_level = 'admin' OR r.review_level = 'admin'))
                OR ($8 = 'moderator' AND c.state <> 'escalated' AND r.min_review_level <> 'admin' AND r.review_level <> 'admin')
            ))
            AND ($9::text IS NULL OR p.kind = $9)
          ORDER BY c.created_at ASC, c.id ASC LIMIT $6";

/// Resolve only admission facts, before loading private text, images or notes. Never
/// expose a concluded Admin case just because the revision is now public.
async fn visible_case(
    conn: &mut PgConnection,
    reviewer: ReviewActor,
    case_id: CaseId,
) -> Result<(WorkId, ReviewLevel), ModerationActionError> {
    type Facts = (Uuid, String, String, bool, bool);
    let (work, minimum, revision, readable, public_intervention): Facts = query_as(
        "SELECT c.work_id, wp.min_review_level, m.review_level,
                EXISTS (SELECT FROM work_review_targets t
                         WHERE t.work_id=c.work_id AND t.revision_id=c.revision_id AND t.readable),
                c.origin = 'reviewer_intervention' AND c.state IN ('queued','claimed','escalated')
                AND EXISTS (SELECT FROM work_review_targets t
                             WHERE t.work_id=c.work_id AND t.revision_id=c.revision_id
                               AND t.owner_id=c.target_work_owner AND t.owner_id=c.target_content_owner
                               AND t.decision_version=c.decision_version AND t.content_hash=c.content_digest
                               AND t.readable)
           FROM moderation_cases c
           JOIN work_publications wp ON wp.work_id = c.work_id
           JOIN work_revision_moderation m ON m.work_id = c.work_id AND m.revision_id = c.revision_id
          WHERE c.id = $1 AND c.subject_kind = 'work_revision'",
    )
    .bind(case_id.as_uuid())
    .fetch_optional(conn)
    .await
    .map_err(classify)?
    .ok_or(ModerationActionError::NotFound)?;
    let level = case_level(reviewer, readable, &minimum, &revision)?;
    if !reviewer.can_access_work_case(level, public_intervention) {
        return Err(ModerationActionError::NotFound);
    }
    Ok((WorkId::from_uuid(work), level))
}

/// Hidden and unknown IDs both stop before waiting for a writer. A previously visible
/// case may have changed level or lost its public pointer while we waited for the lock.
async fn lock_visible_case_work(
    conn: &mut PgConnection,
    reviewer: ReviewActor,
    case_id: CaseId,
) -> Result<(WorkId, PrincipalId), ModerationActionError> {
    let (work, _) = visible_case(conn, reviewer, case_id).await?;
    let owner = lock_work(conn, work)
        .await?
        .ok_or(ModerationActionError::NotFound)?;
    if matches!(reviewer, ReviewActor::Moderator(_))
        && visible_case(conn, reviewer, case_id).await?.0 != work
    {
        return Err(ModerationActionError::NotFound);
    }
    Ok((work, owner))
}

#[derive(Debug, Clone)]
pub struct NoteRecord {
    pub id: Uuid,
    pub author_id: PrincipalId,
    pub note: String,
    pub created_at: OffsetDateTime,
}

/// A case with the exact submitted snapshot the reviewer decides on.
#[derive(Debug, Clone)]
pub struct CaseDetail {
    pub images: super::RevisionImages,
    pub id: CaseId,
    pub subject_kind: String,
    pub work_id: WorkId,
    pub revision_id: Option<RevisionId>,
    pub content_digest: Option<String>,
    pub title: Option<String>,
    pub document: Option<DocumentData>,
    pub author_id: PrincipalId,
    pub author_name: String,
    pub avatar: Option<AvatarRef>,
    pub work_owner: PrincipalId,
    pub decision_version: i64,
    pub origin: String,
    pub version: i64,
    pub state: String,
    pub claimed_by: Option<PrincipalId>,
    pub notes: Vec<NoteRecord>,
    pub created_at: OffsetDateTime,
    pub review_level: ReviewLevel,
    pub author_kind: PrincipalKind,
    /// Staff only, as in [`CaseSummary::author_standing`].
    pub author_standing: Option<Standing>,
}

pub async fn get_case_detail(
    pool: &PgPool,
    reviewer: ReviewActor,
    case_id: CaseId,
) -> Result<(CaseDetail, bool), ModerationActionError> {
    let actor = reviewer.principal();
    let mut tx = super::discussion::read_snapshot(pool).await?;
    let now: OffsetDateTime = query_scalar("SELECT transaction_timestamp()")
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    let directory = review_directory(&mut tx, reviewer).await?;
    if !directory.has_any_capability(actor, ReviewCapability::Works, now) {
        return Err(ModerationActionError::Forbidden("not_authorized"));
    }
    let (_, review_level) = visible_case(&mut tx, reviewer, case_id).await?;
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        subject_kind: String,
        work_id: Uuid,
        revision_id: Option<Uuid>,
        content_digest: Option<String>,
        author_kind: String,
        author_suspended: Option<bool>,
        decision_version: i64,
        origin: String,
        version: i64,
        state: String,
        claimed_by: Option<Uuid>,
        created_at: OffsetDateTime,
        target_content_owner: Uuid,
        target_work_owner: Uuid,
        author_name: String,
        avatar_id: Option<String>,
        title: Option<String>,
        document: Option<sqlx::types::Json<DocumentData>>,
        revision_hash: Option<String>,
    }

    let row: Option<Row> = query_as(
        "SELECT c.id, c.subject_kind, c.work_id, c.revision_id, c.content_digest,
                c.decision_version, c.origin, c.version, c.state, c.claimed_by, c.created_at,
                c.target_content_owner, c.target_work_owner, p.display_name AS author_name,
                p.kind AS author_kind, a.avatar_id, r.title, r.document, r.content_hash AS revision_hash,
                CASE WHEN $2::boolean THEN EXISTS (SELECT FROM principal_suspensions s
                      WHERE s.principal_id = p.id AND s.lifted_at IS NULL) END AS author_suspended
           FROM moderation_cases c
           JOIN principals p ON p.id = c.target_content_owner
           LEFT JOIN public_author_attribution a ON a.id = c.target_content_owner
           JOIN work_review_targets t ON t.work_id = c.work_id AND t.revision_id = c.revision_id
                AND t.owner_id = c.target_work_owner AND t.owner_id = c.target_content_owner
                AND t.content_hash = c.content_digest
                AND (t.readable OR (t.submitted AND t.decision_version = c.decision_version
                     AND c.state IN ('queued', 'claimed', 'escalated')))
           JOIN revisions r ON r.work_id = t.work_id AND r.id = t.revision_id
          WHERE c.id = $1 AND c.subject_kind = 'work_revision'",
    )
    .bind(case_id.as_uuid())
    .bind(matches!(reviewer, ReviewActor::Admin(_)))
    .fetch_optional(&mut *tx)
    .await
    .map_err(classify)?;

    let r = row.ok_or(ModerationActionError::NotFound)?;
    directory
        .resolve(
            actor,
            &ReviewTarget {
                capability: ReviewCapability::Works,
                work: WorkId::from_uuid(r.work_id),
                content_owner: PrincipalId::from_uuid(r.target_content_owner),
                work_owner: PrincipalId::from_uuid(r.target_work_owner),
            },
            now,
        )
        .map_err(|refusal| ModerationActionError::Forbidden(refusal.as_str()))?;
    let viewer_is_admin = directory.require_admin(actor, now).is_ok();

    // The revision is immutable; a digest that differs from the case binding is corruption.
    if r.content_digest.is_some() && r.revision_hash != r.content_digest {
        return Err(integrity("case digest does not match its revision", r.id).into());
    }

    #[derive(sqlx::FromRow)]
    struct NoteRow {
        id: Uuid,
        author_id: Uuid,
        note: String,
        created_at: OffsetDateTime,
    }

    let note_rows: Vec<NoteRow> = query_as(
        "SELECT id, author_id, note, created_at
           FROM moderation_case_notes
          WHERE case_id = $1
          ORDER BY created_at ASC, id ASC",
    )
    .bind(case_id.as_uuid())
    .fetch_all(&mut *tx)
    .await
    .map_err(classify)?;

    let notes = note_rows
        .into_iter()
        .map(|n| NoteRecord {
            id: n.id,
            author_id: PrincipalId::from_uuid(n.author_id),
            note: n.note,
            created_at: n.created_at,
        })
        .collect();

    let images = match r.revision_id {
        Some(id) => super::work_images::revision_images(&mut tx, r.work_id, id).await?,
        None => super::RevisionImages::default(),
    };
    tx.commit().await.map_err(classify)?;
    Ok((
        CaseDetail {
            images,
            id: CaseId::from_uuid(r.id),
            subject_kind: r.subject_kind,
            work_id: WorkId::from_uuid(r.work_id),
            revision_id: r.revision_id.map(RevisionId::from_uuid),
            content_digest: r.content_digest,
            title: r.title,
            document: r.document.map(|d| d.0),
            author_id: PrincipalId::from_uuid(r.target_content_owner),
            author_name: r.author_name,
            avatar: AvatarRef::resolve(r.avatar_id.as_deref()),
            work_owner: PrincipalId::from_uuid(r.target_work_owner),
            decision_version: r.decision_version,
            origin: r.origin,
            version: r.version,
            state: r.state,
            claimed_by: r.claimed_by.map(PrincipalId::from_uuid),
            notes,
            created_at: r.created_at,
            review_level,
            author_kind: PrincipalKind::parse(&r.author_kind)
                .ok_or_else(|| integrity("author kind invalid", &r.author_kind))?,
            author_standing: r.author_suspended.map(standing),
        },
        viewer_is_admin,
    ))
}

// ---------------------------------------------------------------------------
// 4. Case commands
// ---------------------------------------------------------------------------

pub async fn load_case_locked(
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

/// A case command the core decides on the locked case (claim, release, note, escalate,
/// takeover).
pub enum CaseCommand {
    Claim,
    Release,
    Note(InternalNote),
    Escalate,
    TakeOver(DecisionReason),
}

/// Run one case command in one commit: standing fence, directory, locked case, core decision,
/// fenced write (and the note row only after the fenced write). When the core refuses because
/// the claimant lost every basis, the case goes back to the queue in its own commit and the
/// command still answers forbidden (MOD-11).
pub async fn case_command(
    pool: &PgPool,
    reviewer: ReviewActor,
    case_id: CaseId,
    expected: CaseVersion,
    command: CaseCommand,
    now: OffsetDateTime,
) -> Result<ReviewCase, ModerationActionError> {
    let actor = reviewer.principal();
    let mut tx = pool.begin().await.map_err(classify)?;
    lock_visible_case_work(&mut tx, reviewer, case_id).await?;
    let directory = lock_actor_authority(&mut tx, reviewer).await?;
    require_active(&mut tx, actor).await?;
    if matches!(reviewer, ReviewActor::Admin(_)) && directory.facts().admins.is_empty() {
        return Err(ModerationActionError::Forbidden("not_admin"));
    }
    let case = load_case_locked(&mut tx, case_id)
        .await?
        .ok_or(ModerationActionError::NotFound)?;
    if matches!(reviewer, ReviewActor::Moderator(_))
        && matches!(case.state(), CaseState::Claimed { by, basis: AuthorityBasis::Admin } if by == actor)
    {
        return Err(ModerationActionError::Forbidden("not_authorized"));
    }
    let now = now.max(OffsetDateTime::now_utc());
    if let Err(refusal) = directory.resolve(actor, &case.facts().target, now) {
        requeue_if_authority_lost(tx, &case, actor, CaseRefusal::Authority(refusal), now).await?;
        return Err(ModerationActionError::Forbidden(refusal.as_str()));
    }
    if matches!(
        case.state(),
        CaseState::Queued | CaseState::Claimed { .. } | CaseState::Escalated
    ) {
        let reviewable: bool = query_scalar(
            "SELECT EXISTS (SELECT 1 FROM moderation_cases c JOIN work_review_targets t
                ON (t.work_id, t.revision_id, t.decision_version, t.content_hash) =
                   (c.work_id, c.revision_id, c.decision_version, c.content_digest)
                AND t.owner_id = c.target_work_owner AND t.owner_id = c.target_content_owner
                WHERE c.id = $1 AND (t.readable OR t.submitted))",
        )
        .bind(case_id.as_uuid())
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
        if !reviewable {
            return Err(ModerationActionError::Conflict("publication_changed"));
        }
    }
    // An expired claimant need not return to release the case. The next eligible claimant
    // observes the completed requeue and retries against its new version.
    if matches!(command, CaseCommand::Claim)
        && expected == case.version()
        && let CaseState::Claimed {
            by,
            basis: AuthorityBasis::Grant(_),
        } = case.state()
        && by != actor
    {
        let current = review_directory(&mut tx, ReviewActor::Moderator(by)).await?;
        let checked = case
            .revalidate(&current, now)
            .map_err(case_refusal_to_action_error)?;
        if checked.event == CaseEvent::AuthorityLost {
            write_case(&mut tx, &checked.next, case.version().get()).await?;
            tx.commit().await.map_err(classify)?;
            return Err(ModerationActionError::Conflict("case_version_stale"));
        }
    }
    let note = match &command {
        CaseCommand::Note(note) => Some(note.clone()),
        _ => None,
    };
    let decided: Result<CaseTransition, CaseRefusal> = match command {
        CaseCommand::Claim => case.claim(&directory, actor, expected, now),
        CaseCommand::Release => case.release(actor, expected),
        CaseCommand::Note(note) => case.note(&directory, actor, expected, note, now),
        CaseCommand::Escalate => case.escalate(actor, expected),
        CaseCommand::TakeOver(reason) => {
            case.take_over(&directory, actor, expected, Some(&reason), now)
        }
    };
    let transition = match decided {
        Ok(transition) => transition,
        Err(refusal) => {
            requeue_if_authority_lost(tx, &case, actor, refusal, now).await?;
            return Err(case_refusal_to_action_error(refusal));
        }
    };
    if !write_case(&mut tx, &transition.next, expected.get()).await? {
        return Err(ModerationActionError::Conflict("case_version_stale"));
    }
    if let Some(note) = note {
        query(
            "INSERT INTO moderation_case_notes (id, case_id, author_id, note, created_at)
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(Uuid::now_v7())
        .bind(case_id.as_uuid())
        .bind(actor.as_uuid())
        .bind(note.as_str())
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    }
    tx.commit().await.map_err(classify)?;
    Ok(transition.next)
}

/// On an authority refusal against the actor's own claim, persist the core's revalidation:
/// lost every basis -> queued. Any other refusal leaves the case unchanged (rolled back).
async fn requeue_if_authority_lost(
    mut tx: Transaction<'_, Postgres>,
    case: &ReviewCase,
    actor: PrincipalId,
    refusal: CaseRefusal,
    now: OffsetDateTime,
) -> Result<(), StoreError> {
    let claimed_by_actor = matches!(case.state(), CaseState::Claimed { by, .. } if by == actor);
    if matches!(refusal, CaseRefusal::Authority(_))
        && claimed_by_actor
        && let Ok(revalidated) = case.revalidate(&load_queue_directory(&mut tx, actor).await?, now)
        && revalidated.event == CaseEvent::AuthorityLost
        && write_case(&mut tx, &revalidated.next, case.version().get()).await?
    {
        tx.commit().await.map_err(classify)?;
        tracing::info!(case = %case.facts().id, "claim returned to the queue: authority lost");
        return Ok(());
    }
    tx.rollback().await.map_err(classify)?;
    Ok(())
}

async fn intervention_target(
    conn: &mut PgConnection,
    reviewer: ReviewActor,
    work: WorkId,
    revision: RevisionId,
) -> Result<(String, i64), ModerationActionError> {
    let (digest, version, readable, minimum, level): (String, i64, bool, String, String) = query_as(
        "SELECT t.content_hash, t.decision_version, t.readable, wp.min_review_level, m.review_level
           FROM work_review_targets t
           JOIN work_publications wp ON wp.work_id = t.work_id
           JOIN work_revision_moderation m ON m.work_id = t.work_id AND m.revision_id = t.revision_id
          WHERE t.work_id = $1 AND t.revision_id = $2 AND (t.readable OR t.submitted)",
    )
    .bind(work.as_uuid())
    .bind(revision.as_uuid())
    .fetch_optional(conn)
    .await
    .map_err(classify)?
    .ok_or(ModerationActionError::NotFound)?;
    let level = case_level(reviewer, readable, &minimum, &level)?;
    if !reviewer.can_access_work_case(level, readable) {
        return Err(ModerationActionError::NotFound);
    }
    Ok((digest, version))
}

/// MOD-13: a reviewer with authority on the work opens a case on one submitted revision (for
/// example the currently public one) at its current decision version. One open case per
/// revision; recusal and standing are checked in this commit.
pub async fn open_intervention_case(
    pool: &PgPool,
    reviewer: ReviewActor,
    work: WorkId,
    revision: RevisionId,
    now: OffsetDateTime,
) -> Result<CaseId, ModerationActionError> {
    let actor = reviewer.principal();
    let mut tx = pool.begin().await.map_err(classify)?;
    if matches!(reviewer, ReviewActor::Moderator(_)) {
        // Preserve the same refusal for callers without an appointment, even if
        // they guess a real submitted revision. Authority is locked again below.
        if !review_directory(&mut tx, reviewer)
            .await?
            .has_any_capability(actor, ReviewCapability::Works, now)
        {
            return Err(ModerationActionError::Forbidden("not_authorized"));
        }
        intervention_target(&mut tx, reviewer, work, revision).await?;
    }
    let owner = lock_work(&mut tx, work)
        .await?
        .ok_or(ModerationActionError::NotFound)?;
    let directory = lock_actor_authority(&mut tx, reviewer).await?;
    require_active_reviewer(&mut tx, actor, Some(owner)).await?;
    let now = now.max(OffsetDateTime::now_utc());
    directory
        .resolve(actor, &ReviewTarget::work(work, owner), now)
        .map_err(|refusal| ModerationActionError::Forbidden(refusal.as_str()))?;
    let (digest, decision_version) = intervention_target(&mut tx, reviewer, work, revision).await?;
    let id = CaseId::from_uuid(Uuid::now_v7());
    let opened: Option<Uuid> = query_scalar(
        "INSERT INTO moderation_cases (
             id, subject_kind, work_id, revision_id, content_digest, decision_version,
             target_content_owner, target_work_owner, origin, version, state,
             created_at, updated_at
         )
         VALUES ($1, 'work_revision', $2, $3, $4, $5, $6, $6, 'reviewer_intervention', 1, 'queued', now(), now())
         ON CONFLICT (work_id, revision_id) WHERE (state IN ('queued', 'claimed', 'escalated') AND subject_kind = 'work_revision')
         DO NOTHING
         RETURNING id",
    )
    .bind(id.as_uuid())
    .bind(work.as_uuid())
    .bind(revision.as_uuid())
    .bind(digest)
    .bind(decision_version)
    .bind(owner.as_uuid())
    .fetch_optional(&mut *tx)
    .await
    .map_err(classify)?;
    if opened.is_none() {
        return Err(ModerationActionError::Conflict("case_already_open"));
    }
    tx.commit().await.map_err(classify)?;
    Ok(id)
}

/// Conclude a work-revision case in one commit (MOD-11..13): the work prefix of the lock order,
/// the standing fence, the locked case, the core's conclusion against the decision read in this
/// commit, then decision, history, pointers, job states and the case.
pub async fn conclude_case(
    pool: &PgPool,
    reviewer: ReviewActor,
    case_id: CaseId,
    expected_case_version: CaseVersion,
    verdict: CaseVerdict,
    reason: Option<DecisionReason>,
    now: OffsetDateTime,
) -> Result<AdminTransition, ModerationActionError> {
    let tx = pool.begin().await.map_err(classify)?;
    conclude_in(
        tx,
        reviewer,
        case_id,
        expected_case_version,
        (verdict, None),
        reason,
        now,
    )
    .await
}

/// The caller has loaded every object through the authorized case read. The
/// transaction must still match those exact digests, the case and its authority.
pub async fn approve_checked_case(
    pool: &PgPool,
    reviewer: ReviewActor,
    case_id: CaseId,
    expected: CaseVersion,
    images: &super::RevisionImages,
    reason: Option<DecisionReason>,
    now: OffsetDateTime,
) -> Result<AdminTransition, ModerationActionError> {
    let tx = pool.begin().await.map_err(classify)?;
    conclude_in(
        tx,
        reviewer,
        case_id,
        expected,
        (CaseVerdict::Approve, Some(images)),
        reason,
        now,
    )
    .await
}

async fn conclude_in(
    mut tx: Transaction<'_, Postgres>,
    reviewer: ReviewActor,
    case_id: CaseId,
    expected_case_version: CaseVersion,
    (verdict, checked): (CaseVerdict, Option<&super::RevisionImages>),
    reason: Option<DecisionReason>,
    now: OffsetDateTime,
) -> Result<AdminTransition, ModerationActionError> {
    let actor = reviewer.principal();

    let (work_id, owner) = lock_visible_case_work(&mut tx, reviewer, case_id).await?;
    let directory = lock_actor_authority(&mut tx, reviewer).await?;
    let hold = require_active_reviewer(&mut tx, actor, Some(owner)).await?;
    if matches!(reviewer, ReviewActor::Admin(_)) && directory.facts().admins.is_empty() {
        return Err(ModerationActionError::Forbidden("not_admin"));
    }

    let case = load_case_locked(&mut tx, case_id)
        .await?
        .ok_or(ModerationActionError::NotFound)?;
    if matches!(reviewer, ReviewActor::Moderator(_))
        && matches!(case.state(), CaseState::Claimed { by, basis: AuthorityBasis::Admin } if by == actor)
    {
        return Err(ModerationActionError::Forbidden("not_authorized"));
    }
    let now = now.max(OffsetDateTime::now_utc());
    if let Err(refusal) = directory.resolve(actor, &case.facts().target, now) {
        requeue_if_authority_lost(tx, &case, actor, CaseRefusal::Authority(refusal), now).await?;
        return Err(ModerationActionError::Forbidden(refusal.as_str()));
    }
    let rev_id = match &case.facts().subject {
        ReviewSubject::WorkRevision { work, revision, .. } if *work == work_id => *revision,
        ReviewSubject::WorkRevision { .. } => {
            return Err(integrity("case work changed", case_id).into());
        }
        ReviewSubject::Comment { .. } => {
            return Err(ModerationActionError::ValidationFailed(
                "only_work_revision_cases_supported",
            ));
        }
    };

    if !matches!(
        case.state(),
        CaseState::Queued | CaseState::Claimed { .. } | CaseState::Escalated
    ) {
        return Err(ModerationActionError::Conflict("case_closed"));
    }
    let reviewable: bool = query_scalar(
        "SELECT EXISTS (SELECT 1 FROM work_review_targets
                         WHERE work_id = $1 AND revision_id = $2 AND (readable OR submitted))",
    )
    .bind(work_id.as_uuid())
    .bind(rev_id.as_uuid())
    .fetch_one(&mut *tx)
    .await
    .map_err(classify)?;
    if !reviewable {
        return Err(ModerationActionError::Conflict("publication_changed"));
    }
    let (pub_state, mod_state, _) =
        super::publication::load_paired_state(&mut tx, owner, work_id).await?;
    let rev_facts = pub_state
        .facts()
        .revisions
        .iter()
        .find(|r| r.snapshot.revision == rev_id)
        .ok_or(ModerationActionError::NotFound)?;
    let dec_facts = mod_state
        .facts()
        .revisions
        .iter()
        .find(|r| r.revision == rev_id)
        .ok_or(ModerationActionError::NotFound)?;
    let current = ReviewSubject::WorkRevision {
        work: work_id,
        revision: rev_id,
        digest: rev_facts.snapshot.content.hash().clone(),
        decision: dec_facts.version,
    };

    if let Some(kind) = reason.as_ref().and_then(DecisionReason::kind)
        && !kind.permits(
            stored_kind(&mut tx, owner).await?,
            rev_facts.moderation,
            verdict,
        )
    {
        return Err(ModerationActionError::ValidationFailed("reason_kind"));
    }

    if super::appeals::has_open(&mut tx, work_id, rev_id, dec_facts.version).await? {
        return Err(ModerationActionError::Conflict("appeal_open"));
    }
    let now = now.max(OffsetDateTime::now_utc());
    let (transition, conclusion) = match case.conclude(
        &directory,
        actor,
        expected_case_version,
        &current,
        verdict,
        reason,
        false,
        now,
    ) {
        Ok(concluded) => concluded,
        Err(refusal) => {
            requeue_if_authority_lost(tx, &case, actor, refusal, now).await?;
            return Err(case_refusal_to_action_error(refusal));
        }
    };

    if verdict == CaseVerdict::Approve {
        let named = crate::domain::work_image::ImageReferences::of(
            rev_facts.snapshot.content.content().document(),
        );
        if !named.is_empty() {
            let current =
                super::work_images::revision_images(&mut tx, work_id.as_uuid(), rev_id.as_uuid())
                    .await?;
            let ids = current
                .links()
                .map(|link| link.asset.as_uuid())
                .collect::<Vec<_>>();
            if checked != Some(&current) || !named.matches(&ids) {
                return Err(ModerationActionError::Conflict("images_not_reviewable"));
            }
        }
    }
    let admin_trans = mod_state
        .apply_case_conclusion(&pub_state, &conclusion)
        .and_then(|next| hold.admit(next))
        .map_err(|e| match e {
            ModerationError::AuthorSuspended => ModerationActionError::Conflict("author_suspended"),
            ModerationError::StaleDecision => ModerationActionError::Conflict("stale_decision"),
            ModerationError::WrongAuthority => ModerationActionError::Forbidden("wrong_authority"),
            ModerationError::NotAdmin => ModerationActionError::Forbidden("not_admin"),
            ModerationError::InsufficientReviewLevel => {
                ModerationActionError::Forbidden("insufficient_review_level")
            }
            ModerationError::Publication(
                crate::domain::publication::PublicationError::ImagesNotReviewable,
            ) => ModerationActionError::Conflict("images_not_reviewable"),
            ModerationError::Publication(_) => {
                ModerationActionError::Conflict("publication_changed")
            }
            _ => ModerationActionError::Internal,
        })?;

    if admin_trans.effects.pointer == crate::domain::publication::PointerEffect::Clear
        && let crate::domain::abuse::Admission::Refused {
            retry_after_seconds,
        } = super::abuse::post_review_limit(&mut tx, actor).await?
    {
        return Err(ModerationActionError::RateLimited(retry_after_seconds));
    }

    if !write_case(&mut tx, &transition.next, expected_case_version.get()).await? {
        return Err(ModerationActionError::Conflict("case_version_stale"));
    }
    let next_pub = admin_trans.publication.facts();
    let next_mod = admin_trans.moderation.facts();
    write_decision(
        &mut tx,
        next_pub,
        next_mod,
        rev_id,
        DecisionSource {
            case: Some(case_id),
            publicly_withdrawn: admin_trans.effects.pointer
                == crate::domain::publication::PointerEffect::Clear,
            ..Default::default()
        },
    )
    .await?;
    write_publication_pointers(&mut tx, next_pub).await?;
    apply_pointer_effect(&mut tx, work_id, admin_trans.effects.pointer).await?;
    super::moderation_write::close_stale_work_cases(&mut tx, work_id).await?;
    sync_job_states(&mut tx, next_mod).await?;

    let commit_at = query_scalar("SELECT clock_timestamp()")
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    directory
        .resolve(actor, &case.facts().target, commit_at)
        .map_err(|refusal| ModerationActionError::Forbidden(refusal.as_str()))?;
    tx.commit().await.map_err(classify)?;
    Ok(admin_trans)
}

fn post_review_denied(reason: AuthorityRefusal) -> ModerationActionError {
    ModerationActionError::Forbidden(if reason == AuthorityRefusal::Recused {
        "moderator_recused"
    } else {
        reason.as_str()
    })
}

impl crate::application::moderation::PostPublicationStore for super::PgStore {
    async fn post_review_version(
        &self,
        reviewer: ReviewActor,
        requested: crate::application::moderation::PostReviewTarget,
    ) -> Result<crate::application::moderation::PostReviewVersion, ModerationActionError> {
        use crate::application::moderation::{PostReviewTarget, PostReviewVersion};
        let mut tx = super::discussion::read_snapshot(self.pool()).await?;
        let actor = reviewer.principal();
        let directory = review_directory(&mut tx, reviewer).await?;
        let now = query_scalar("SELECT clock_timestamp()")
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
        let capability = match requested {
            PostReviewTarget::Work(_) => ReviewCapability::Works,
            PostReviewTarget::Comment(_) => ReviewCapability::Comments,
        };
        if !directory.has_any_capability(actor, capability, now) {
            return Err(ModerationActionError::Forbidden("not_authorized"));
        }
        let (target, version) = match requested {
            PostReviewTarget::Work(work) => {
                let (owner, revision, version): (Uuid, Uuid, i64) = query_as(
                    // The public pointer names the target; a newer submitted revision may be
                    // waiting beside it (PUB-02). At most one revision of a work is `readable`.
                    "SELECT owner_id,revision_id,decision_version FROM work_review_targets
                     WHERE work_id=$1 AND readable",
                )
                .bind(work.as_uuid())
                .fetch_optional(&mut *tx)
                .await
                .map_err(classify)?
                .ok_or(ModerationActionError::NotFound)?;
                (
                    ReviewTarget::work(work, PrincipalId::from_uuid(owner)),
                    PostReviewVersion::Work(RevisionId::from_uuid(revision), version),
                )
            }
            PostReviewTarget::Comment(comment) => {
                let (work, owner, writer, version): (Uuid, Uuid, Uuid, i64) =
                    query_as(comment::post_reviewable_comment_sql!(
                        "t.work_id,w.owner_id,c.author_id,c.moderation_version"
                    ))
                    .bind(comment.as_uuid())
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(classify)?
                    .ok_or(ModerationActionError::NotFound)?;
                (
                    ReviewTarget::comment(
                        WorkId::from_uuid(work),
                        PrincipalId::from_uuid(writer),
                        PrincipalId::from_uuid(owner),
                    ),
                    PostReviewVersion::Comment(version),
                )
            }
        };
        directory
            .resolve(actor, &target, now)
            .map_err(post_review_denied)?;
        tx.commit().await.map_err(classify)?;
        Ok(version)
    }

    async fn unpublish_work(
        &self,
        reviewer: ReviewActor,
        command: crate::application::moderation::UnpublishWork,
    ) -> Result<i64, ModerationActionError> {
        let actor = reviewer.principal();
        let mut tx = self.pool().begin().await.map_err(classify)?;
        let owner = lock_work(&mut tx, command.work).await?;
        let directory = lock_actor_authority(&mut tx, reviewer).await?;
        // A withdrawal publishes nothing, so a suspended author does not hold it back.
        require_active_reviewer(&mut tx, actor, owner).await?;
        let now = OffsetDateTime::now_utc();
        if !directory.holds_live_capability(actor, ReviewCapability::Works, now) {
            return Err(ModerationActionError::Forbidden("not_authorized"));
        }
        let owner = owner.ok_or(ModerationActionError::NotFound)?;
        let target = ReviewTarget::work(command.work, owner);
        directory
            .resolve(actor, &target, now)
            .map_err(post_review_denied)?;
        let case_id = CaseId::from_uuid(Uuid::now_v7());
        // `lock_work` holds the pointer, so the revision, decision version and `readable` seen
        // here are the ones this commit withdraws. The author's intent is not part of the pin:
        // a newer revision keeps its own case, intent and job (PUB-02, MOD-13).
        let opened: Option<Uuid> = query_scalar(
            "INSERT INTO moderation_cases
             (id, subject_kind, work_id, revision_id, content_digest, decision_version,
              target_content_owner, target_work_owner, origin, version, state, created_at, updated_at)
             SELECT $1, 'work_revision', t.work_id, t.revision_id, t.content_hash, t.decision_version,
                    t.owner_id, t.owner_id, 'reviewer_intervention', 1, 'queued', now(), now()
             FROM work_review_targets t
             WHERE t.work_id=$2 AND t.revision_id=$3 AND t.decision_version=$4 AND t.readable
             ON CONFLICT DO NOTHING RETURNING id",
        )
        .bind(case_id.as_uuid()).bind(command.work.as_uuid()).bind(command.revision.as_uuid())
        .bind(command.decision.get()).fetch_optional(&mut *tx).await.map_err(classify)?;
        if opened.is_none() {
            return Err(ModerationActionError::Conflict(
                "publication_changed_or_case_open",
            ));
        }
        let case = load_case_locked(&mut tx, case_id)
            .await?
            .ok_or(ModerationActionError::Internal)?;
        let claimed = case
            .claim(&directory, actor, CaseVersion::FIRST, now)
            .map_err(case_refusal_to_action_error)?
            .next;
        if !write_case(&mut tx, &claimed, CaseVersion::FIRST.get()).await? {
            return Err(ModerationActionError::Conflict("case_version_stale"));
        }
        let next = conclude_in(
            tx,
            reviewer,
            case_id,
            claimed.version(),
            (CaseVerdict::Reject, None),
            Some(command.reason),
            now,
        )
        .await?;
        next.moderation
            .facts()
            .revisions
            .iter()
            .find(|r| r.revision == command.revision)
            .map(|r| r.version.get())
            .ok_or(ModerationActionError::Internal)
    }
}

// ---------------------------------------------------------------------------
// 5. Grants and groups (MOD-11)
// ---------------------------------------------------------------------------

pub async fn create_moderation_grant(
    pool: &PgPool,
    admin: PrincipalId,
    spec: GrantSpec,
    now: OffsetDateTime,
) -> Result<GrantId, ModerationActionError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    let (directory, seat) = admin_seat(&mut tx, admin, now).await?;
    let (Grantee::Principal(principal), ReviewCapability::Moderator, GrantScope::Global) =
        (spec.grantee, spec.capability, spec.scope)
    else {
        return Err(ModerationActionError::ValidationFailed(
            "moderator_appointment_required",
        ));
    };
    if spec.expires_at.is_some_and(|expiry| expiry <= now) {
        return Err(ModerationActionError::ValidationFailed("expires_in_past"));
    }
    let outcome =
        appointments::appoint_in(&mut tx, principal, "admin", spec.expires_at, Some(admin))
            .await
            .map_err(|error| match error {
                StoreError::UnknownPrincipal => {
                    ModerationActionError::ValidationFailed("unknown_principal")
                }
                other => other.into(),
            })?
            .ok_or(ModerationActionError::ValidationFailed("expires_in_past"))?;
    let appointments::GrantOutcome::Granted(raw) = outcome else {
        return Err(ModerationActionError::Conflict("duplicate_grant"));
    };
    let id = GrantId::from_uuid(raw);
    let (_, audit) = directory
        .grant(seat, id, spec)
        .map_err(|e| integrity("new appointment", e))?;
    write_directory_audit(&mut tx, audit).await?;
    tx.commit().await.map_err(classify)?;
    Ok(id)
}

/// Revoke a V1 appointment and return claims tied to that appointment to the queue.
pub async fn revoke_moderation_grant(
    pool: &PgPool,
    admin: PrincipalId,
    grant_id: GrantId,
    now: OffsetDateTime,
) -> Result<(), ModerationActionError> {
    revoke_moderation_grant_with_deadline(pool, admin, grant_id, now, None).await
}

pub async fn revoke_moderation_grant_with_deadline(
    pool: &PgPool,
    admin: PrincipalId,
    grant_id: GrantId,
    now: OffsetDateTime,
    deadline: Option<OffsetDateTime>,
) -> Result<(), ModerationActionError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    // A comment decision can hold this grant while waiting for the same admin's principal row.
    // Use NO KEY UPDATE so case writes holding a principal/case row can still check their grant FK.
    let row: Option<(String,Option<OffsetDateTime>)> =
        query_as("SELECT origin,expires_at FROM moderation_grants WHERE id = $1 AND capability='moderator' FOR NO KEY UPDATE")
            .bind(grant_id.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?;
    let (_, seat) = admin_seat(&mut tx, admin, now).await?;
    // Only an explicit V1 appointment can be revoked through this command.
    if !row.as_ref().is_some_and(|(origin, _)| origin == "admin") {
        return Err(ModerationActionError::NotFound);
    }
    let directory = load_moderation_directory(&mut tx, now).await?;
    let (after, audit) = directory.revoke(seat, grant_id).map_err(|e| match e {
        DirectoryError::UnknownGrant => ModerationActionError::NotFound,
        DirectoryError::Unchanged => ModerationActionError::Conflict("already_revoked"),
        DirectoryError::Refused(a) => ModerationActionError::Forbidden(a.as_str()),
        _ => ModerationActionError::Internal,
    })?;
    query(
        "UPDATE moderation_grants
            SET revoked = true, revoked_at = now(), revoked_by = $1
          WHERE id = $2 AND revoked = false",
    )
    .bind(admin.as_uuid())
    .bind(grant_id.as_uuid())
    .execute(&mut *tx)
    .await
    .map_err(classify)?;
    appointments::appointment_event(
        &mut tx,
        grant_id.as_uuid(),
        "revoked",
        "admin",
        row.and_then(|(_, expiry)| expiry),
        None,
    )
    .await?;
    write_directory_audit(&mut tx, audit).await?;
    revalidate_claims(&mut tx, &after, None, now).await?;
    if let Some(until) = deadline {
        return staff::commit_recent(tx, until).await;
    }
    tx.commit().await.map_err(classify)?;
    Ok(())
}

pub async fn create_moderation_group(
    pool: &PgPool,
    admin: PrincipalId,
    name: &str,
    now: OffsetDateTime,
) -> Result<GroupId, ModerationActionError> {
    let name = name.trim();
    let length = name.chars().count();
    if !(1..=80).contains(&length) || name.chars().any(char::is_control) {
        return Err(ModerationActionError::ValidationFailed("group_name"));
    }
    let mut tx = pool.begin().await.map_err(classify)?;
    let (_, seat) = admin_seat(&mut tx, admin, now).await?;
    let id = GroupId::from_uuid(Uuid::now_v7());
    let created: Option<Uuid> = query_scalar(
        "INSERT INTO moderation_groups (id, name, created_by, created_at)
         VALUES ($1, $2, $3, now())
         ON CONFLICT (name) DO NOTHING
         RETURNING id",
    )
    .bind(id.as_uuid())
    .bind(name)
    .bind(admin.as_uuid())
    .fetch_optional(&mut *tx)
    .await
    .map_err(classify)?;
    if created.is_none() {
        return Err(ModerationActionError::Conflict("duplicate_group"));
    }
    query(
        "INSERT INTO moderation_directory_audit (id, admin_id, change, group_id, created_at)
         VALUES ($1, $2, 'group_created', $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(admin.as_uuid())
    .bind(id.as_uuid())
    .bind(seat.checked_at())
    .execute(&mut *tx)
    .await
    .map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    Ok(id)
}

/// Add or remove a group member. A removed member's claims are revalidated in the same commit.
pub async fn set_group_membership(
    pool: &PgPool,
    admin: PrincipalId,
    group: GroupId,
    member: PrincipalId,
    present: bool,
    now: OffsetDateTime,
) -> Result<(), ModerationActionError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    // Serialize membership changes before acquiring the admin's principal row. This lock
    // conflicts with comment moderation's FOR SHARE and permits group FK checks.
    let locked: Option<Uuid> =
        query_scalar("SELECT id FROM moderation_groups WHERE id = $1 FOR NO KEY UPDATE")
            .bind(group.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?;
    let (_, seat) = admin_seat(&mut tx, admin, now).await?;
    if locked.is_none() {
        return Err(ModerationActionError::NotFound);
    }
    require_member_target(&mut tx, member)
        .await
        .map_err(|error| match error {
            StoreError::UnknownPrincipal => {
                ModerationActionError::ValidationFailed("unknown_principal")
            }
            StoreError::BotRoleForbidden if !present => {
                ModerationActionError::Conflict("membership_unchanged")
            }
            other => other.into(),
        })?;
    let known: Option<i32> = query_scalar("SELECT 1 FROM principals WHERE id = $1 FOR KEY SHARE")
        .bind(member.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
    if known.is_none() {
        return Err(ModerationActionError::ValidationFailed("unknown_principal"));
    }
    let directory = load_moderation_directory(&mut tx, now).await?;
    let (after, audit) = directory
        .set_membership(seat, group, member, present)
        .map_err(|e| match e {
            DirectoryError::UnknownGroup => ModerationActionError::NotFound,
            DirectoryError::Unchanged => ModerationActionError::Conflict("membership_unchanged"),
            DirectoryError::Refused(a) => ModerationActionError::Forbidden(a.as_str()),
            _ => ModerationActionError::Internal,
        })?;
    if present {
        query(
            "INSERT INTO moderation_group_members (group_id, principal_id, added_by, created_at)
             VALUES ($1, $2, $3, now())",
        )
        .bind(group.as_uuid())
        .bind(member.as_uuid())
        .bind(admin.as_uuid())
        .execute(&mut *tx)
        .await
        .map_err(classify_role_insert)?;
    } else {
        query("DELETE FROM moderation_group_members WHERE group_id = $1 AND principal_id = $2")
            .bind(group.as_uuid())
            .bind(member.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
    }
    write_directory_audit(&mut tx, audit).await?;
    if !present {
        revalidate_claims(&mut tx, &after, Some(member), now).await?;
    }
    tx.commit().await.map_err(classify)?;
    Ok(())
}

pub async fn list_moderation_grants(
    pool: &PgPool,
    actor: PrincipalId,
) -> Result<Vec<GrantFacts>, ModerationActionError> {
    let mut tx = admin_read_snapshot(pool, actor).await?;
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        grantee_kind: String,
        grantee_id: Uuid,
        capability: String,
        scope_kind: String,
        scope_work_id: Option<Uuid>,
        expires_at: Option<OffsetDateTime>,
        revoked: bool,
        origin: String,
    }

    let rows: Vec<Row> = query_as(
        "SELECT id, grantee_kind, grantee_id, capability, scope_kind,
                scope_work_id, expires_at, revoked, origin
           FROM moderation_grants
          ORDER BY created_at ASC",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(classify)?;

    tx.commit().await.map_err(classify)?;

    let mut grants = Vec::with_capacity(rows.len());
    for r in rows {
        let grantee = match r.grantee_kind.as_str() {
            "principal" => Grantee::Principal(PrincipalId::from_uuid(r.grantee_id)),
            "group" => Grantee::Group(GroupId::from_uuid(r.grantee_id)),
            other => return Err(integrity("unknown grantee kind", other).into()),
        };
        let capability = match r.capability.as_str() {
            "moderator" => ReviewCapability::Moderator,
            "works" => ReviewCapability::Works,
            "comments" => ReviewCapability::Comments,
            other => return Err(integrity("unknown capability", other).into()),
        };
        let scope = match r.scope_kind.as_str() {
            "global" => GrantScope::Global,
            "work" => {
                let w = r
                    .scope_work_id
                    .ok_or_else(|| integrity("work scope missing work_id", r.id))?;
                GrantScope::Work(WorkId::from_uuid(w))
            }
            other => return Err(integrity("unknown scope kind", other).into()),
        };
        let origin = match r.origin.as_str() {
            "admin" => GrantOrigin::Admin,
            "inherited_comment" => GrantOrigin::InheritedComment,
            other => return Err(integrity("unknown grant origin", other).into()),
        };
        grants.push(GrantFacts {
            id: GrantId::from_uuid(r.id),
            grantee,
            capability,
            scope,
            expires_at: r.expires_at,
            revoked: r.revoked,
            origin,
        });
    }

    Ok(grants)
}
