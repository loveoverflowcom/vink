//! Operator commands on bot accounts (#1278). No HTTP route calls this module.
//!
//! A bot is a principal of kind `bot` bound to one `vink-automation` subject. The App takes the
//! subject UUID from the operator and never reads Identity's database. Profile edits go through
//! the member's own profile commands, so the same parsers, versions and standing fence apply.
use sqlx::PgPool;
use uuid::Uuid;

use super::PgStore;
use super::postgres::{classify, integrity};
use super::principal::insert_bound;
use crate::application::ports::{BoundPrincipal, PrincipalStore, Provisioned, StoreError};
use crate::application::profile::{OwnProfile, ProfileError, SaveAvatar, SaveProfile};
use crate::domain::ids::PrincipalId;
use crate::domain::principal::{PenName, PrincipalKind, Standing, SubjectKey};

/// Creates the bot of `subject`, or returns the existing one unchanged: a retry or a concurrent
/// command never makes a second bot and never renames the first.
pub async fn create(
    store: &PgStore,
    subject: Uuid,
    pen_name: &PenName,
) -> Result<Provisioned, StoreError> {
    let subject = SubjectKey::automation(subject);
    let candidate = PrincipalId::from_uuid(Uuid::now_v7());
    let mut tx = store.pool().begin().await.map_err(classify)?;
    if insert_bound(&mut tx, &subject, candidate, pen_name, PrincipalKind::Bot).await? {
        tx.commit().await.map_err(classify)?;
        return Ok(Provisioned {
            bound: BoundPrincipal {
                principal: candidate,
                standing: Standing::Active,
            },
            created: true,
        });
    }
    tx.rollback().await.map_err(classify)?;
    let bound = store
        .principal_for_subject(&subject)
        .await?
        .ok_or_else(|| StoreError::Integrity("binding vanished after conflict".into()))?;
    Ok(Provisioned {
        bound,
        created: false,
    })
}

/// The kind of an existing principal. It never changes, so the answer stays valid after the read.
/// Unknown stored text is an integrity error, never a member.
pub async fn principal_kind(
    pool: &PgPool,
    principal: PrincipalId,
) -> Result<PrincipalKind, StoreError> {
    let raw: String = sqlx::query_scalar("SELECT kind FROM principals WHERE id = $1")
        .bind(principal.as_uuid())
        .fetch_optional(pool)
        .await
        .map_err(classify)?
        .ok_or(StoreError::UnknownPrincipal)?;
    PrincipalKind::parse(&raw).ok_or_else(|| integrity("stored principal kind", raw))
}

/// One field of a bot's profile. The other fields keep their stored values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BotEdit {
    PenName(String),
    /// `None` clears the bio.
    Bio(Option<String>),
    /// `None` returns to the initial of the pen name.
    Avatar(Option<String>),
}

#[derive(Debug)]
pub enum BotError {
    /// The principal is a member; its profile belongs to that person.
    NotBot,
    Profile(ProfileError),
}

impl From<ProfileError> for BotError {
    fn from(error: ProfileError) -> Self {
        Self::Profile(error)
    }
}

impl From<StoreError> for BotError {
    fn from(error: StoreError) -> Self {
        Self::Profile(error.into())
    }
}

/// Applies one edit to the version just read. A concurrent edit is reported as
/// [`ProfileError::Stale`] and nothing is written.
pub async fn edit(
    store: &PgStore,
    bot: PrincipalId,
    edit: BotEdit,
) -> Result<OwnProfile, BotError> {
    match principal_kind(store.pool(), bot).await? {
        PrincipalKind::Bot => {}
        PrincipalKind::Member => return Err(BotError::NotBot),
    }
    let current = store.own_profile(bot).await?;
    let (pen_name, bio) = match edit {
        BotEdit::PenName(pen_name) => (pen_name, current.bio),
        BotEdit::Bio(bio) => (current.pen_name, bio),
        BotEdit::Avatar(avatar_id) => {
            let command = SaveAvatar {
                principal_id: bot.as_uuid(),
                expected_version: current.profile_version,
                command_id: Uuid::now_v7(),
                avatar_id,
            };
            return Ok(store.save_avatar(bot, command).await?.profile);
        }
    };
    let command = SaveProfile {
        principal_id: bot.as_uuid(),
        expected_version: current.profile_version,
        pen_name,
        bio,
        following_visibility: None,
        confirmed_public_field: None,
        policies: current.policies,
    };
    Ok(store.save_profile(bot, command).await?)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotRecord {
    pub principal: PrincipalId,
    pub subject: String,
    pub display_name: String,
    pub handle: Option<String>,
    pub avatar_id: Option<String>,
    pub standing: Standing,
}

/// Principal, subject, pen name, handle, avatar and whether a suspension is open.
type BotRow = (Uuid, String, String, Option<String>, Option<String>, bool);

/// Every bot, oldest first.
pub async fn list(pool: &PgPool) -> Result<Vec<BotRecord>, StoreError> {
    let rows: Vec<BotRow> = sqlx::query_as(
        "SELECT p.id, b.subject_id, p.display_name, a.current_handle, a.avatar_id,
                EXISTS (SELECT FROM principal_suspensions s
                         WHERE s.principal_id = p.id AND s.lifted_at IS NULL)
           FROM principals p
           JOIN principal_bindings b ON b.principal_id = p.id
           LEFT JOIN author_profiles a ON a.principal_id = p.id
          WHERE p.kind = $1
          ORDER BY p.created_at, p.id",
    )
    .bind(PrincipalKind::Bot.as_str())
    .fetch_all(pool)
    .await
    .map_err(classify)?;
    Ok(rows
        .into_iter()
        .map(
            |(id, subject, display_name, handle, avatar_id, suspended)| BotRecord {
                principal: PrincipalId::from_uuid(id),
                subject,
                display_name,
                handle,
                avatar_id,
                standing: if suspended {
                    Standing::Suspended
                } else {
                    Standing::Active
                },
            },
        )
        .collect())
}
