//! Staff adapters for the existing directory, appointments and operator seat writers.
use super::appointments::{self, GrantOutcome};
use super::people::{self, standing_sql};
use super::*;
use crate::application::moderation::StaffPerson;
use crate::domain::discussion::moderation::GrantNote;
use crate::domain::moderation::ApprovalHold;
use serde::Serialize;

pub(super) async fn lock_seats(conn: &mut PgConnection) -> Result<(), StoreError> {
    query("LOCK TABLE moderation_admin_seats IN SHARE ROW EXCLUSIVE MODE")
        .execute(conn)
        .await
        .map_err(classify)?;
    Ok(())
}

pub(super) async fn locked_admin(
    tx: &mut Transaction<'_, Postgres>,
    actor: PrincipalId,
) -> Result<(), ModerationActionError> {
    locked_admin_over(tx, actor, None).await.map(|_| ())
}

/// [`locked_admin`] for a decision on `author`'s work: a bot author is fenced in the same order.
pub(super) async fn locked_admin_over(
    tx: &mut Transaction<'_, Postgres>,
    actor: PrincipalId,
    author: Option<PrincipalId>,
) -> Result<ApprovalHold, ModerationActionError> {
    if !lock_admin_seat(tx, actor).await? {
        return Err(ModerationActionError::Forbidden("staff_ineligible"));
    }
    let hold = require_active_reviewer(tx, actor, author)
        .await
        .map_err(|error| match error {
            StoreError::UnknownPrincipal | StoreError::PrincipalSuspended => {
                ModerationActionError::Forbidden("staff_ineligible")
            }
            other => other.into(),
        })?;
    admin_seat_now(tx, actor, OffsetDateTime::now_utc())
        .await?
        .map_err(|_| ModerationActionError::Forbidden("staff_ineligible"))?;
    Ok(hold)
}

pub(super) async fn commit_recent(
    mut tx: Transaction<'_, Postgres>,
    until: OffsetDateTime,
) -> Result<(), ModerationActionError> {
    let fresh: bool = query_scalar("SELECT clock_timestamp() <= $1")
        .bind(until)
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    if !fresh {
        return Err(ModerationActionError::Forbidden(
            "reauthentication_required",
        ));
    }
    tx.commit().await.map_err(classify)?;
    Ok(())
}

fn target_error(error: StoreError) -> ModerationActionError {
    match error {
        StoreError::UnknownPrincipal => ModerationActionError::NotFound,
        other => other.into(),
    }
}

pub enum Appointment {
    Appoint(Option<OffsetDateTime>),
    Renew(Option<OffsetDateTime>),
    Revoke,
}

pub async fn change_appointment(
    pool: &PgPool,
    actor: PrincipalId,
    until: OffsetDateTime,
    target: PrincipalId,
    reason: GrantNote,
    change: Appointment,
) -> Result<Uuid, ModerationActionError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    // Serialise Staff directory writers with seat changes before taking any principal locks.
    lock_seats(&mut tx).await?;
    // Product review locks a grant before the reviewer's standing row.
    query("SELECT id FROM moderation_grants WHERE appointment_principal_id=$1 AND NOT revoked FOR NO KEY UPDATE")
        .bind(target.as_uuid()).fetch_all(&mut *tx).await.map_err(classify)?;
    locked_admin(&mut tx, actor).await?;
    let id = match change {
        Appointment::Appoint(expiry) => {
            match appointments::appoint_in(&mut tx, target, reason.as_str(), expiry, Some(actor))
                .await
                .map_err(target_error)?
                .ok_or(ModerationActionError::ValidationFailed("expires_at"))?
            {
                GrantOutcome::Granted(id) => id,
                GrantOutcome::Existing(_) => {
                    return Err(ModerationActionError::Conflict("duplicate_grant"));
                }
            }
        }
        Appointment::Renew(expiry) => {
            appointments::renew_moderator_in(&mut tx, target, reason.as_str(), expiry, Some(actor))
                .await?
                .ok_or(ModerationActionError::Conflict("appointment_not_renewable"))?
        }
        Appointment::Revoke => {
            appointments::revoke_moderator_in(&mut tx, target, reason.as_str(), Some(actor))
                .await?
                .ok_or(ModerationActionError::NotFound)?
        }
    };
    commit_recent(tx, until).await?;
    Ok(id)
}

pub async fn seats(
    pool: &PgPool,
    actor: PrincipalId,
) -> Result<Vec<(StaffPerson, OffsetDateTime)>, ModerationActionError> {
    let mut tx = admin_read_snapshot(pool, actor).await?;
    let seats = list_admin_seats(&mut tx).await?;
    let holders = seats.iter().map(|seat| Some(seat.principal_id.as_uuid()));
    let people = people::load(&mut tx, holders).await?;
    tx.commit().await.map_err(classify)?;
    Ok(seats
        .into_iter()
        .filter_map(|seat| {
            Some((
                people.get(Some(seat.principal_id.as_uuid()))?,
                seat.created_at,
            ))
        })
        .collect())
}

pub enum SeatChange {
    Add,
    Remove {
        confirmed: bool,
        proof: Option<Uuid>,
        session_digest: [u8; 32],
    },
}

pub async fn change_seat(
    pool: &PgPool,
    actor: PrincipalId,
    until: OffsetDateTime,
    target: PrincipalId,
    reason: GrantNote,
    change: SeatChange,
) -> Result<(), ModerationActionError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    lock_seats(&mut tx).await?;
    let operator = format!("staff:{actor}");
    let reason = Some(reason.as_str());
    match change {
        SeatChange::Add => {
            locked_admin(&mut tx, actor).await?;
            if !add_admin_seat_in(&mut tx, &operator, Some(actor), target, reason)
                .await
                .map_err(target_error)?
            {
                return Err(ModerationActionError::Conflict("already_seated"));
            }
        }
        SeatChange::Remove {
            confirmed,
            proof,
            session_digest,
        } => {
            // Existing Staff commands lock their seat before their principal. Drain those
            // readers before taking the actor's standing fence, including a self-removal.
            let seated: Option<Uuid> = query_scalar(
                "SELECT principal_id FROM moderation_admin_seats WHERE principal_id=$1 FOR UPDATE",
            )
            .bind(target.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?;
            locked_admin(&mut tx, actor).await?;
            if seated.is_none() {
                return Err(ModerationActionError::NotFound);
            }
            let n: i64 = query_scalar("SELECT count(*) FROM moderation_admin_seats")
                .fetch_one(&mut *tx)
                .await
                .map_err(classify)?;
            if n == 1 {
                if !confirmed {
                    return Err(ModerationActionError::Conflict(
                        "last_seat_confirmation_required",
                    ));
                }
                let proof = query(
                    "DELETE FROM staff_last_seat_intents WHERE actor=$1 AND target=$2
                    AND session_digest=$3 AND intent_id=$4 AND expires_at >= clock_timestamp()",
                )
                .bind(actor.as_uuid())
                .bind(target.as_uuid())
                .bind(session_digest.as_slice())
                .bind(proof)
                .execute(&mut *tx)
                .await
                .map_err(classify)?;
                if proof.rows_affected() != 1 {
                    return Err(ModerationActionError::Forbidden(
                        "reauthentication_required",
                    ));
                }
            }
            remove_admin_seat_in(&mut tx, &operator, Some(actor), target, reason).await?;
        }
    }
    commit_recent(tx, until).await
}

pub async fn is_only_seat(
    pool: &PgPool,
    actor: PrincipalId,
) -> Result<bool, ModerationActionError> {
    let mut tx = admin_read_snapshot(pool, actor).await?;
    let only: bool = query_scalar("SELECT count(*)=1 FROM moderation_admin_seats")
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    Ok(only)
}

pub async fn begin_last_seat_intent(
    pool: &PgPool,
    actor: PrincipalId,
    target: PrincipalId,
    session: &[u8],
    handle: &str,
    expires_at: OffsetDateTime,
) -> Result<(), ModerationActionError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    lock_seats(&mut tx).await?;
    locked_admin(&mut tx, actor).await?;
    let seats: i64 = query_scalar("SELECT count(*) FROM moderation_admin_seats")
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    if actor != target || seats != 1 {
        return Err(ModerationActionError::Conflict("not_last_seat"));
    }
    query("INSERT INTO staff_last_seat_intents(actor,target,intent_id,session_digest,challenge_handle,expires_at)
        VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT(actor,target) DO UPDATE SET
        intent_id=EXCLUDED.intent_id,session_digest=EXCLUDED.session_digest,challenge_handle=EXCLUDED.challenge_handle,expires_at=EXCLUDED.expires_at")
        .bind(actor.as_uuid()).bind(target.as_uuid()).bind(Uuid::new_v4()).bind(session).bind(handle).bind(expires_at)
        .execute(&mut *tx).await.map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    Ok(())
}

pub async fn pending_last_seat(
    pool: &PgPool,
    actor: PrincipalId,
    target: PrincipalId,
    session: &[u8],
) -> Result<Option<(Uuid, String)>, ModerationActionError> {
    Ok(query_as(
        "SELECT intent_id,challenge_handle FROM staff_last_seat_intents
        WHERE actor=$1 AND target=$2 AND session_digest=$3 AND expires_at>=clock_timestamp()",
    )
    .bind(actor.as_uuid())
    .bind(target.as_uuid())
    .bind(session)
    .fetch_optional(pool)
    .await
    .map_err(classify)?)
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Group {
    pub group_id: Uuid,
    pub name: String,
    pub members: Vec<Uuid>,
}

pub async fn groups(
    pool: &PgPool,
    actor: PrincipalId,
    id: Option<Uuid>,
) -> Result<Vec<Group>, ModerationActionError> {
    let mut tx = admin_read_snapshot(pool, actor).await?;
    let rows = query_as("SELECT g.id AS group_id, g.name, ARRAY(SELECT m.principal_id FROM moderation_group_members m
        WHERE m.group_id=g.id ORDER BY m.principal_id) AS members FROM moderation_groups g
        WHERE $1::uuid IS NULL OR g.id=$1 ORDER BY g.name,g.id").bind(id).fetch_all(&mut *tx).await.map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    Ok(rows)
}

#[derive(Serialize)]
pub struct Member {
    pub principal_id: Uuid,
    pub account_kind: PrincipalKind,
    pub display_name: String,
    pub handle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<AvatarRef>,
    pub standing: String,
    pub admin_seat: bool,
    pub is_moderator: bool,
    pub appointment_id: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub appointment_expires_at: Option<OffsetDateTime>,
    pub grant_ids: Vec<Uuid>,
    pub group_ids: Vec<Uuid>,
}

#[derive(sqlx::FromRow)]
struct MemberRow {
    principal_id: Uuid,
    account_kind: String,
    display_name: String,
    handle: Option<String>,
    avatar_id: Option<String>,
    standing: String,
    admin_seat: bool,
    is_moderator: bool,
    appointment_id: Option<Uuid>,
    appointment_expires_at: Option<OffsetDateTime>,
    grant_ids: Vec<Uuid>,
    group_ids: Vec<Uuid>,
}

impl TryFrom<MemberRow> for Member {
    type Error = StoreError;

    fn try_from(row: MemberRow) -> Result<Self, Self::Error> {
        let account_kind = PrincipalKind::parse(&row.account_kind)
            .ok_or_else(|| integrity("principal kind", row.account_kind))?;
        let person = StaffPerson::new(
            row.principal_id,
            row.display_name,
            row.handle,
            AvatarRef::resolve(row.avatar_id.as_deref()),
            row.standing,
        );
        Ok(Self {
            principal_id: person.principal_id,
            account_kind,
            display_name: person.display_name,
            handle: person.handle,
            avatar: person.avatar,
            standing: person.standing,
            admin_seat: row.admin_seat,
            is_moderator: row.is_moderator,
            appointment_id: row.appointment_id,
            appointment_expires_at: row.appointment_expires_at,
            grant_ids: row.grant_ids,
            group_ids: row.group_ids,
        })
    }
}

macro_rules! member_sql {
    ($rest:literal) => {
        concat!(
            "SELECT p.id AS principal_id,p.kind AS account_kind,p.display_name,h.current_handle AS handle,h.avatar_id,",
            standing_sql!(),
            " AS standing,
        EXISTS(SELECT FROM moderation_admin_seats a WHERE a.principal_id=p.id) AS admin_seat,
        public_moderator_badge(p.id) AS is_moderator, appointment.id AS appointment_id, appointment.expires_at AS appointment_expires_at,
        ARRAY(SELECT g.id FROM moderation_grants g WHERE NOT g.revoked AND (g.expires_at IS NULL OR g.expires_at > CURRENT_TIMESTAMP)
            AND ((g.grantee_kind='principal' AND g.grantee_id=p.id) OR (g.grantee_kind='group' AND EXISTS
                 (SELECT FROM moderation_group_members m WHERE m.group_id=g.grantee_id AND m.principal_id=p.id))) ORDER BY g.id) AS grant_ids,
        ARRAY(SELECT m.group_id FROM moderation_group_members m WHERE m.principal_id=p.id ORDER BY m.group_id) AS group_ids
        FROM principals p LEFT JOIN author_profiles h ON h.principal_id=p.id
        LEFT JOIN moderation_grants appointment ON appointment.capability='moderator' AND appointment.appointment_principal_id=p.id AND NOT appointment.revoked
        WHERE ",
            $rest
        )
    };
}

/// One directory row by ID, deleted accounts included.
pub async fn member(
    pool: &PgPool,
    actor: PrincipalId,
    target: PrincipalId,
) -> Result<Option<Member>, ModerationActionError> {
    let mut tx = admin_read_snapshot(pool, actor).await?;
    let row: Option<MemberRow> = query_as(member_sql!("p.id=$1"))
        .bind(target.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    Ok(row.map(Member::try_from).transpose()?)
}

pub async fn members(
    pool: &PgPool,
    actor: PrincipalId,
    q: Option<&str>,
    subject: Option<&crate::domain::principal::SubjectKey>,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<Member>, ModerationActionError> {
    let mut tx = admin_read_snapshot(pool, actor).await?;
    let rows: Vec<MemberRow> = query_as(member_sql!(
        "($2::uuid IS NULL OR p.id>$2)
        AND (($1::text IS NOT NULL AND ($1='' OR strpos(p.display_name_search_key,vink_search_key($1))>0
            OR strpos(h.current_handle,lower($1))>0)) OR EXISTS(SELECT FROM principal_bindings b
                WHERE b.principal_id=p.id AND b.authority=$3 AND b.subject_id=$4))
        ORDER BY p.id LIMIT $5"
    ))
    .bind(q)
    .bind(after)
    .bind(subject.map(|s| s.authority()))
    .bind(subject.map(|s| s.id()))
    .bind(limit)
    .fetch_all(&mut *tx)
    .await
    .map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    Ok(rows
        .into_iter()
        .map(Member::try_from)
        .collect::<Result<Vec<_>, _>>()?)
}

/// Resolve native Identity subjects for a batch of principals in one query (no email stored in App DB).
pub async fn identity_subjects(
    pool: &PgPool,
    principal_ids: &[Uuid],
) -> Result<std::collections::HashMap<Uuid, String>, ModerationActionError> {
    if principal_ids.is_empty() {
        return Ok(std::collections::HashMap::new());
    }
    let rows: Vec<(Uuid, String)> = query_as(
        "SELECT principal_id, subject_id
         FROM principal_bindings
         WHERE authority = 'vink-identity' AND principal_id = ANY($1::uuid[])",
    )
    .bind(principal_ids)
    .fetch_all(pool)
    .await
    .map_err(classify)?;
    Ok(rows.into_iter().collect())
}

/// Load `(kind, standing, subject_id)` for a batch of principals in one query for Staff email resolution.
pub async fn principal_email_basis(
    pool: &PgPool,
    principal_ids: &[Uuid],
) -> Result<std::collections::HashMap<Uuid, (PrincipalKind, String, Option<String>)>, ModerationActionError>
{
    if principal_ids.is_empty() {
        return Ok(std::collections::HashMap::new());
    }
    let rows: Vec<(Uuid, String, String, Option<String>)> = query_as(concat!(
        "SELECT p.id, p.kind, ",
        standing_sql!(),
        " AS standing, b.subject_id
         FROM principals p
         LEFT JOIN principal_bindings b
           ON b.principal_id = p.id AND b.authority = 'vink-identity'
         WHERE p.id = ANY($1::uuid[])"
    ))
    .bind(principal_ids)
    .fetch_all(pool)
    .await
    .map_err(classify)?;
    let mut out = std::collections::HashMap::with_capacity(rows.len());
    for (id, kind_raw, standing, subject_id) in rows {
        let kind = PrincipalKind::parse(&kind_raw)
            .ok_or_else(|| integrity("principal kind", kind_raw))?;
        out.insert(id, (kind, standing, subject_id));
    }
    Ok(out)
}
