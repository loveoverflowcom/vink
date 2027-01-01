//! Operator lifecycle of explicit whole-Vink Moderator appointments.
use crate::application::ports::StoreError;
use crate::domain::discussion::moderation::GrantNote;
use crate::domain::ids::PrincipalId;
use crate::persistence::error::classify;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

/// Result of the operator's grant command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantOutcome {
    Granted(Uuid),
    /// An unrevoked appointment exists. It can be renewed even after expiry.
    Existing(Uuid),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeratorRecord {
    pub grant_id: Uuid,
    pub principal: PrincipalId,
    pub display_name: String,
    pub note: String,
    pub granted_at: OffsetDateTime,
}

/// Operator appointment for both Works and Comments. The legacy comment grant table is history.
pub async fn appoint_moderator(
    pool: &PgPool,
    principal: PrincipalId,
    note: &GrantNote,
    expires_at: Option<OffsetDateTime>,
) -> Result<GrantOutcome, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    let outcome = appoint_in(&mut tx, principal, note.as_str(), expires_at, None)
        .await?
        .ok_or_else(|| StoreError::Integrity("appointment expiry must be in the future".into()))?;
    tx.commit().await.map_err(classify)?;
    Ok(outcome)
}

/// A term that elapsed while waiting for the principal lock is refused before insertion.
pub(super) async fn appoint_in(
    tx: &mut sqlx::PgConnection,
    principal: PrincipalId,
    note: &str,
    expires_at: Option<OffsetDateTime>,
    admin: Option<PrincipalId>,
) -> Result<Option<GrantOutcome>, StoreError> {
    if admin.is_some() {
        super::require_member_target(tx, principal).await?;
    }
    let known: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM principals WHERE id = $1 FOR UPDATE")
            .bind(principal.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?;
    if known.is_none() {
        return Err(StoreError::UnknownPrincipal);
    }
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM moderation_grants WHERE appointment_principal_id = $1 AND NOT revoked",
    )
    .bind(principal.as_uuid())
    .fetch_optional(&mut *tx)
    .await
    .map_err(classify)?;
    if let Some(existing) = existing {
        return Ok(Some(GrantOutcome::Existing(existing)));
    }
    let now: OffsetDateTime = sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    if expires_at.is_some_and(|expiry| expiry <= now) {
        return Ok(None);
    }
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO moderation_grants(id, grantee_kind, grantee_id, capability, scope_kind,
        expires_at, origin, created_by) VALUES ($1, 'principal', $2, 'moderator', 'global', $3, 'admin',$4)")
        .bind(id)
        .bind(principal.as_uuid())
        .bind(expires_at)
        .bind(admin.map(|p| p.as_uuid()))
        .execute(&mut *tx)
        .await
        .map_err(super::classify_role_insert)?;
    appointment_event(tx, id, "appointed", note, expires_at, None).await?;
    Ok(Some(GrantOutcome::Granted(id)))
}

pub(super) async fn appointment_event(
    conn: &mut sqlx::PgConnection,
    grant: Uuid,
    action: &str,
    note: &str,
    expires_at: Option<OffsetDateTime>,
    admin: Option<PrincipalId>,
) -> Result<(), StoreError> {
    // Operator recovery also runs on the prior appointment schema during a staged upgrade.
    let id = Uuid::now_v7();
    let insert = if let Some(admin) = admin {
        sqlx::query(
            "INSERT INTO moderator_appointment_events(id,grant_id,action,note,expires_at,admin_id)
            VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(grant)
        .bind(action)
        .bind(note)
        .bind(expires_at)
        .bind(admin.as_uuid())
    } else {
        sqlx::query(
            "INSERT INTO moderator_appointment_events(id,grant_id,action,note,expires_at)
            VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(id)
        .bind(grant)
        .bind(action)
        .bind(note)
        .bind(expires_at)
    };
    insert.execute(conn).await.map_err(classify)?;
    Ok(())
}

/// An expired appointment can be renewed. A revoked appointment remains historical.
pub async fn renew_moderator(
    pool: &PgPool,
    principal: PrincipalId,
    note: &GrantNote,
    expires_at: Option<OffsetDateTime>,
) -> Result<Option<Uuid>, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    let result = renew_moderator_in(&mut tx, principal, note.as_str(), expires_at, None).await?;
    tx.commit().await.map_err(classify)?;
    Ok(result)
}

pub(super) async fn renew_moderator_in(
    conn: &mut sqlx::PgConnection,
    principal: PrincipalId,
    note: &str,
    expires_at: Option<OffsetDateTime>,
    admin: Option<PrincipalId>,
) -> Result<Option<Uuid>, StoreError> {
    let renewed: Option<Uuid> = sqlx::query_scalar(
        "UPDATE moderation_grants SET expires_at=$2
        WHERE appointment_principal_id=$1 AND NOT revoked
          AND ($2::timestamptz IS NULL OR $2 > clock_timestamp())
          AND expires_at IS DISTINCT FROM $2
          AND (expires_at < $2 OR $2 IS NULL) RETURNING id",
    )
    .bind(principal.as_uuid())
    .bind(expires_at)
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?;
    if let Some(id) = renewed {
        appointment_event(conn, id, "renewed", note, expires_at, admin).await?;
    }
    Ok(renewed)
}

pub async fn revoke_moderator(
    pool: &PgPool,
    principal: PrincipalId,
) -> Result<Option<Uuid>, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    let result = revoke_moderator_in(&mut tx, principal, "operator", None).await?;
    tx.commit().await.map_err(classify)?;
    Ok(result)
}

pub(super) async fn revoke_moderator_in(
    conn: &mut sqlx::PgConnection,
    principal: PrincipalId,
    note: &str,
    admin: Option<PrincipalId>,
) -> Result<Option<Uuid>, StoreError> {
    let revoked: Option<(Uuid, Option<OffsetDateTime>)> = sqlx::query_as(
        "UPDATE moderation_grants SET revoked = true, revoked_by=$2, revoked_at = clock_timestamp()
          WHERE appointment_principal_id = $1 AND NOT revoked RETURNING id, expires_at",
    )
    .bind(principal.as_uuid())
    .bind(admin.map(|actor| actor.as_uuid()))
    .fetch_optional(&mut *conn)
    .await
    .map_err(classify)?;
    if let Some((id, expiry)) = revoked {
        appointment_event(conn, id, "revoked", note, expiry, None).await?;
        let now = OffsetDateTime::now_utc();
        let directory =
            crate::persistence::moderation_directory::load_moderation_directory(conn, now).await?;
        crate::persistence::moderation_write::revalidate_claims(
            conn,
            &directory,
            Some(principal),
            now,
        )
        .await?;
    }
    Ok(revoked.map(|(id, _)| id))
}

pub async fn active_moderators(pool: &PgPool) -> Result<Vec<ModeratorRecord>, StoreError> {
    let rows: Vec<(Uuid, Uuid, String, String, OffsetDateTime)> = sqlx::query_as(
        "SELECT g.id, p.id, p.display_name, coalesce(e.note, ''), g.created_at
           FROM moderation_grants g JOIN principals p ON p.id = g.appointment_principal_id
           LEFT JOIN moderator_appointment_events e ON e.grant_id=g.id AND e.action='appointed'
          WHERE NOT g.revoked AND public_moderator_badge(p.id)
          ORDER BY g.created_at, g.id",
    )
    .fetch_all(pool)
    .await
    .map_err(classify)?;
    Ok(rows
        .into_iter()
        .map(
            |(grant_id, principal, display_name, note, granted_at)| ModeratorRecord {
                grant_id,
                principal: PrincipalId::from_uuid(principal),
                display_name,
                note,
                granted_at,
            },
        )
        .collect())
}
