//! Standing, profile CAS and display-name update commit under the same principal fence.
use sqlx::types::Json;
use sqlx::{PgConnection, Postgres, Transaction};
use uuid::Uuid;

use super::{
    PgStore,
    discovery::{CardRow, project_cards},
    discussion::read_snapshot,
    handle::ready,
    postgres::classify,
    principal::require_active,
};
use crate::application::discovery::summaries;
use crate::application::handle::{AuthorRef, Resolution};
use crate::application::profile::{
    AccountIdentity, AvatarChoice, AvatarPicker, AvatarReceipt, AvatarRef, BotSubmissionCounts,
    ModeratorCapabilities, OwnProfile, ProfileError, ProfileWork, ProfileWorks, SaveAvatar,
    SaveProfile,
};
use crate::domain::discovery::{DiscoveryCursor, PagePosition, PageSize, SearchScope, cut_page};
use crate::domain::handle;
use crate::domain::ids::{PrincipalId, WorkId};
use crate::domain::principal::{PenName, PrincipalKind};
use crate::domain::profile::{Bio, ProfilePolicies, Visibility};
use crate::domain::publication::BotSubmissionQuota;

#[derive(sqlx::FromRow)]
struct OwnRow {
    is_moderator: bool,
    pen_name: String,
    handle: String,
    handle_setup_complete: bool,
    remaining_handle_changes: i16,
    profile_version: i64,
    bio: Option<String>,
    policies: Json<ProfilePolicies>,
    avatar_id: Option<String>,
    avatar_notice_acknowledged: bool,
}

async fn own(conn: &mut PgConnection, principal: Uuid) -> Result<OwnProfile, ProfileError> {
    let row: OwnRow = sqlx::query_as(
        "SELECT public_moderator_badge(p.id) AS is_moderator, p.display_name AS pen_name, s.current_handle AS handle,
                s.setup_complete AS handle_setup_complete, s.remaining_changes AS remaining_handle_changes,
                s.profile_version, s.bio, s.policies, s.avatar_id, s.avatar_notice_acknowledged
           FROM author_profiles s JOIN principals p ON p.id = s.principal_id
          WHERE s.principal_id = $1 AND s.current_handle IS NOT NULL",
    )
    .bind(principal)
    .fetch_optional(conn)
    .await
    .map_err(classify)?
    .ok_or(ProfileError::Missing)?;
    Ok(OwnProfile {
        is_moderator: row.is_moderator,
        principal_id: principal,
        pen_name: row.pen_name,
        handle: row.handle,
        handle_setup_complete: row.handle_setup_complete,
        remaining_handle_changes: row.remaining_handle_changes,
        profile_version: row.profile_version,
        bio: row.bio,
        policies: row.policies.0.normalized_following(),
        avatar_picker: AvatarPicker {
            current: AvatarChoice::resolve(row.avatar_id.as_deref()),
            has_selection: row.avatar_id.is_some(),
            legacy_notice: row.policies.0.avatar == Visibility::Owner
                && !row.avatar_notice_acknowledged,
        },
    })
}

impl PgStore {
    pub async fn own_profile(&self, actor: PrincipalId) -> Result<OwnProfile, ProfileError> {
        ready(self.pool()).await?;
        let mut tx = self.pool().begin().await.map_err(classify)?;
        require_active(&mut tx, actor).await?;
        let profile = own(&mut tx, actor.as_uuid()).await?;
        tx.commit().await.map_err(classify)?;
        Ok(profile)
    }

    pub async fn save_profile(
        &self,
        actor: PrincipalId,
        command: SaveProfile,
    ) -> Result<OwnProfile, ProfileError> {
        let id = actor.as_uuid();
        if id != command.principal_id {
            return Err(ProfileError::WrongOwner);
        }
        let pen = PenName::parse(&command.pen_name).ok_or(ProfileError::Invalid("pen_name"))?;
        let bio = Bio::parse(command.bio.as_deref().unwrap_or_default())
            .ok_or(ProfileError::Invalid("bio"))?;
        if command.expected_version < 0 {
            return Err(ProfileError::Invalid("expected_version"));
        }
        ready(self.pool()).await?;
        let mut tx = self.pool().begin().await.map_err(classify)?;
        require_active(&mut tx, actor).await?;
        let current = own(&mut tx, id).await?;
        if current.profile_version != command.expected_version {
            return Err(ProfileError::Stale(current.profile_version));
        }
        if !current.policies.permits_confirmed_change(
            command.policies,
            command.following_visibility,
            command.confirmed_public_field.as_deref(),
        ) {
            return Err(ProfileError::DisclosurePending);
        }
        sqlx::query(
            "UPDATE author_profiles SET bio = $2, policies = $3, profile_version = profile_version + 1
              WHERE principal_id = $1",
        )
        .bind(id)
        .bind(bio.value())
        .bind(Json(command.policies))
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
        if current.pen_name != pen.as_str() {
            sqlx::query("UPDATE principals SET display_name = $2 WHERE id = $1")
                .bind(id)
                .bind(pen.as_str())
                .execute(&mut *tx)
                .await
                .map_err(classify)?;
        }
        let saved = own(&mut tx, id).await?;
        tx.commit().await.map_err(classify)?;
        Ok(saved)
    }

    pub async fn save_avatar(
        &self,
        actor: PrincipalId,
        command: SaveAvatar,
    ) -> Result<AvatarReceipt, ProfileError> {
        let id = actor.as_uuid();
        let digest = command.validate(id)?;
        let mut tx = self.pool().begin().await.map_err(classify)?;
        require_active(&mut tx, actor).await?;
        let current = own(&mut tx, id).await?;
        if let Some((accepted_version, prior_digest)) =
            avatar_receipt(&mut tx, id, command.command_id).await?
        {
            if prior_digest != digest {
                return Err(ProfileError::KeyReused);
            }
            tx.commit().await.map_err(classify)?;
            return Ok(AvatarReceipt {
                command_id: command.command_id,
                accepted_version,
                profile: current,
            });
        }
        if current.profile_version != command.expected_version {
            return Err(ProfileError::Stale(current.profile_version));
        }
        command.require_selectable()?;
        let accepted_version = sqlx::query_scalar(
            "UPDATE author_profiles
                SET avatar_id = $2,
                    avatar_notice_acknowledged = avatar_notice_acknowledged OR $2 IS NOT NULL,
                    avatar_command_id = $3, avatar_command_digest = $4,
                    avatar_accepted_version = profile_version + 1,
                    profile_version = profile_version + 1
              WHERE principal_id = $1
          RETURNING profile_version",
        )
        .bind(id)
        .bind(command.avatar_id)
        .bind(command.command_id)
        .bind(digest.as_slice())
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
        let profile = own(&mut tx, id).await?;
        tx.commit().await.map_err(classify)?;
        Ok(AvatarReceipt {
            command_id: command.command_id,
            accepted_version,
            profile,
        })
    }

    pub async fn load_avatar_receipt(
        &self,
        actor: PrincipalId,
        command_id: Uuid,
    ) -> Result<AvatarReceipt, ProfileError> {
        let id = actor.as_uuid();
        let mut tx = self.pool().begin().await.map_err(classify)?;
        require_active(&mut tx, actor).await?;
        let (accepted_version, _) = avatar_receipt(&mut tx, id, command_id)
            .await?
            .ok_or(ProfileError::Missing)?;
        let profile = own(&mut tx, id).await?;
        tx.commit().await.map_err(classify)?;
        Ok(AvatarReceipt {
            command_id,
            accepted_version,
            profile,
        })
    }

    pub async fn account_identity(
        &self,
        owner: PrincipalId,
    ) -> Result<AccountIdentity, crate::application::ports::StoreError> {
        let (name, avatar_id, moderator, kind): (String, Option<String>, bool, String) =
            sqlx::query_as(
                "SELECT p.display_name, a.avatar_id, public_moderator_badge(p.id), p.kind
               FROM principals p JOIN public_author_attribution a ON a.id = p.id
              WHERE p.id = $1",
            )
            .bind(owner.as_uuid())
            .fetch_optional(self.pool())
            .await
            .map_err(classify)?
            .ok_or(crate::application::ports::StoreError::UnknownPrincipal)?;
        let bot_submissions = match PrincipalKind::parse(&kind) {
            Some(PrincipalKind::Member) => None,
            Some(PrincipalKind::Bot) => {
                // Bound only this read, without changing the timeout of a pooled connection
                // or the submit transaction that uses the same quota query.
                let mut tx = self.pool().begin().await.map_err(classify)?;
                sqlx::query("SET LOCAL statement_timeout = '2s'")
                    .execute(&mut *tx)
                    .await
                    .map_err(classify)?;
                let quota = super::publication::bot_submission_quota(&mut tx, owner, None).await?;
                tx.commit().await.map_err(classify)?;
                Some(BotSubmissionCounts {
                    new_works_remaining_today: u32::from(!quota.used_today),
                    pending_reviews: u32::try_from(quota.pending).map_err(|_| {
                        super::postgres::integrity("bot pending reviews", quota.pending)
                    })?,
                    max_pending_reviews: BotSubmissionQuota::MAX_PENDING,
                })
            }
            None => return Err(super::postgres::integrity("stored principal kind", kind)),
        };
        Ok(AccountIdentity {
            bot_submissions,
            display_name: name,
            avatar: AvatarRef::resolve(avatar_id.as_deref()),
            moderation: moderator.then_some(ModeratorCapabilities {
                works: true,
                comments: true,
            }),
        })
    }

    pub async fn resolve_handle(
        &self,
        name: &str,
        cursor: Option<&str>,
    ) -> Result<Resolution, ProfileError> {
        if !handle::valid(name) {
            return Ok(Resolution::Missing);
        }
        let mut tx = read_snapshot(self.pool()).await?;
        if !sqlx::query_scalar::<_, bool>("SELECT ready FROM author_handle_rollout WHERE singleton")
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?
        {
            return Err(ProfileError::Store(
                crate::application::ports::StoreError::Unavailable(
                    "author profile backfill pending".into(),
                ),
            ));
        }

        #[derive(sqlx::FromRow)]
        struct PublicRow {
            is_moderator: bool,
            principal_id: Uuid,
            pen_name: String,
            current_handle: Option<String>,
            bio: Option<String>,
            policies: Json<ProfilePolicies>,
            has_public_works: bool,
            avatar_id: Option<String>,
            account_kind: Option<String>,
        }

        // No private value or version is selected. The owner and all page rows share one snapshot.
        let row: Option<PublicRow> = sqlx::query_as(
            "SELECT public_moderator_badge(s.principal_id) AS is_moderator, s.principal_id, a.display_name AS pen_name, a.handle AS current_handle,
                    CASE WHEN s.policies->>'bio' = 'everyone' THEN s.bio END AS bio,
                    s.policies, a.avatar_id, a.account_kind,
                    EXISTS (SELECT FROM works w JOIN readable_work_publications pub ON pub.work_id = w.id
                             WHERE w.owner_id = s.principal_id) AS has_public_works
               FROM author_handle_names n
               JOIN author_profiles s USING (principal_id)
               JOIN public_author_attribution a ON a.id = s.principal_id
              WHERE n.handle = $1",
        )
        .bind(name)
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        let result = match row {
            None => Resolution::Missing,
            Some(PublicRow {
                current_handle: None,
                ..
            }) => Resolution::Gone,
            Some(PublicRow {
                current_handle: Some(current),
                ..
            }) if current != name => Resolution::Alias {
                href: AuthorRef::href_for(&current),
            },
            Some(row) => {
                let account_kind = super::postgres::parse_account_kind(row.account_kind)?;
                let relationships = super::follow::public_relationships_summary(
                    &mut tx,
                    row.principal_id,
                    name,
                    row.policies.0,
                )
                .await?;
                Resolution::Current {
                    is_moderator: row.is_moderator,
                    author: AuthorRef::new(row.pen_name, name.to_owned())
                        .with_avatar(row.avatar_id.as_deref())
                        .with_account_kind(account_kind),
                    bio: row.bio,
                    has_public_works: row.has_public_works,
                    publications: public_works(&mut tx, row.principal_id, name, cursor).await?,
                    relationships: Box::new(relationships),
                }
            }
        };
        tx.commit().await.map_err(classify)?;
        Ok(result)
    }
}

async fn avatar_receipt(
    conn: &mut PgConnection,
    owner: Uuid,
    command: Uuid,
) -> Result<Option<(i64, Vec<u8>)>, ProfileError> {
    Ok(sqlx::query_as(
        "SELECT avatar_accepted_version, avatar_command_digest FROM author_profiles
          WHERE principal_id = $1 AND avatar_command_id = $2 AND current_handle IS NOT NULL",
    )
    .bind(owner)
    .bind(command)
    .fetch_optional(conn)
    .await
    .map_err(classify)?)
}

/// One profile page (#587): the owner's currently public works, newest pointer first. Visibility
/// is the `publications` join itself (set-private, withdrawal and hiding remove the pointer);
/// `working_drafts` is never named, so a draft can neither match nor supply text. Each row reads
/// exactly what a discovery card reads (`CardRow`): the pointed revision, the bound metadata
/// snapshot and an `exact` first-publication fact. Ownership, pointer and keyset are applied
/// before `LIMIT`; only the returned page is projected (excerpts, then two batched tag reads).
/// `$1` owner, `$2`/`$3` the position to start after (or NULL), `$4` the rows to read.
/// The profile header reads the badge once and its work list has no bylines.
/// Public only so that the PostgreSQL test can `EXPLAIN` exactly this statement.
pub const PROFILE_WORKS_SQL: &str = "
    SELECT p.work_id, p.revision_id, r.title, r.document, a.display_name, a.handle, a.retired, a.avatar_id,
           a.account_kind,
           false AS is_moderator,
           p.published_at, p.metadata_snapshot_id, s.digest, f.first_published_at
      FROM works w
      JOIN readable_work_publications p ON p.work_id = w.id
      JOIN revisions r ON r.work_id = p.work_id AND r.id = p.revision_id
      JOIN public_author_attribution a ON a.id = w.owner_id
      LEFT JOIN work_first_publications f ON f.work_id = p.work_id AND f.provenance = 'exact'
      LEFT JOIN work_metadata_snapshots s
             ON s.work_id = p.work_id AND s.id = p.metadata_snapshot_id
     WHERE w.owner_id = $1
       AND ($2::timestamptz IS NULL OR p.published_at < $2
            OR (p.published_at = $2 AND p.work_id > $3::uuid))
     ORDER BY p.published_at DESC, p.work_id
     LIMIT $4";

async fn public_works(
    tx: &mut Transaction<'_, Postgres>,
    owner: Uuid,
    handle: &str,
    cursor: Option<&str>,
) -> Result<ProfileWorks, ProfileError> {
    let scope = SearchScope::of(Some(&format!("author-profile-v1:@{handle}")), &[]);
    let after = match cursor {
        None | Some("") => None,
        Some(raw) => match DiscoveryCursor::decode(raw) {
            Ok(cursor) if cursor.scope() == scope => Some(cursor.after()),
            _ => return Ok(ProfileWorks::Restart),
        },
    };
    let size = PageSize::DEFAULT;
    let rows: Vec<CardRow> = sqlx::query_as(PROFILE_WORKS_SQL)
        .bind(owner)
        .bind(after.map(|pos| pos.published_at))
        .bind(after.map(|pos| pos.work_id.as_uuid()))
        .bind(size.fetch() as i64)
        .fetch_all(&mut **tx)
        .await
        .map_err(classify)?;
    // The extra row only decides the cursor; it is cut before any excerpt or tag is projected.
    let (rows, next) = cut_page(rows, size, scope, |row| PagePosition {
        work_id: WorkId::from_uuid(row.work_id),
        published_at: row.published_at,
    });
    let (cards, catalog) = project_cards(tx, rows).await?;
    let works = summaries(cards, &catalog)?
        .into_iter()
        .map(ProfileWork::from)
        .collect();
    Ok(ProfileWorks::Page {
        works,
        next_cursor: next.map(|cursor| cursor.encode()),
    })
}
