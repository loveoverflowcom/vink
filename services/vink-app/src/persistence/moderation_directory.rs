//! Who may review now: admin seats, moderator appointments and suspensions as stored (MOD-09..11).
//!
//! Read and lock only. Work review, appeals, comments and reports admit their reviewer here, so
//! none of them names another for it. Granting and revoking stay in [`super::moderation`].

use sqlx::{PgConnection, query_as, query_scalar};
use time::OffsetDateTime;
use uuid::Uuid;

use super::error::{classify, integrity};
use crate::application::ports::StoreError;
use crate::domain::ids::{GrantId, GroupId, PrincipalId};
use crate::domain::moderation::authority::{
    AdminSeat, AuthorityRefusal, DirectoryFacts, GrantFacts, GrantOrigin, GrantScope, Grantee,
    GroupFacts, ModerationDirectory, ReviewActor, ReviewCapability,
};

pub async fn load_moderation_directory(
    conn: &mut PgConnection,
    _now: OffsetDateTime,
) -> Result<ModerationDirectory, StoreError> {
    ModerationDirectory::restore(load_directory_facts_scoped(conn, None).await?)
        .map_err(|e| integrity("moderation directory restore failed", e))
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
    conn: &mut PgConnection,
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
