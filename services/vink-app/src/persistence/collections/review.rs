//! Metadata review uses the existing Moderation admin seat, with its own target and immutable
//! binding. The Work evaluation worker and its production mock cannot claim this target.
use sqlx::PgConnection;
use uuid::Uuid;

use super::{
    CollectionRow, PgStore, classify, current_policy, owned_row, owner_eligible, require_active,
    save, verify_binding, write_tx,
};
use crate::{
    application::collections::*,
    domain::{
        collections::{Change, Error, MetadataReview, ReviewBinding, ReviewOutcome},
        ids::PrincipalId,
    },
    persistence::{discussion::read_snapshot, moderation::lock_admin_seat},
};

async fn has_admin_seat(
    conn: &mut PgConnection,
    actor: PrincipalId,
) -> Result<bool, CollectionError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM moderation_admin_seats WHERE principal_id = $1)",
    )
    .bind(actor.as_uuid())
    .fetch_one(conn)
    .await
    .map_err(classify)?)
}

pub(super) async fn pending(
    store: &PgStore,
    admin: PrincipalId,
) -> Result<Vec<PendingMetadata>, CollectionError> {
    let mut tx = read_snapshot(store.pool()).await?;
    if !owner_eligible(&mut tx, admin).await? || !has_admin_seat(&mut tx, admin).await? {
        return Err(CollectionError::Forbidden);
    }
    let rows: Vec<CollectionRow> = sqlx::query_as(
        "SELECT c.* FROM personal_collections c
         JOIN collection_metadata_policy p ON p.singleton AND p.version = c.policy_version
         JOIN public_author_attribution a ON a.id = c.owner_id AND NOT a.retired
         WHERE c.review_status = 'pending' AND c.audience = 'public' AND c.owner_id <> $1
           AND NOT EXISTS (SELECT 1 FROM account_deletions d WHERE d.principal_id = c.owner_id)
           AND NOT EXISTS (SELECT 1 FROM principal_suspensions s WHERE s.principal_id = c.owner_id AND s.lifted_at IS NULL)
         ORDER BY c.evaluation_id LIMIT $2",
    )
    .bind(admin.as_uuid()).bind(PAGE_SIZE as i64)
    .fetch_all(&mut *tx).await.map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    rows.into_iter()
        .map(|row| {
            let collection = row.restore(Vec::new())?;
            let facts = collection.facts();
            let MetadataReview::Pending(binding) = facts.review else {
                return Err(super::invalid_row().into());
            };
            Ok(PendingMetadata {
                binding,
                metadata: facts.metadata.clone(),
            })
        })
        .collect()
}

pub(super) async fn decide(
    store: &PgStore,
    authority: &dyn WriteAuthority,
    binding: ReviewBinding,
    verdict: MetadataVerdict,
) -> Result<(), CollectionError> {
    let admin = authority.principal();
    let mut tx = write_tx(store).await?;
    if !lock_admin_seat(&mut tx, admin).await? {
        return Err(CollectionError::Forbidden);
    }
    let owner: Uuid = sqlx::query_scalar("SELECT owner_id FROM personal_collections WHERE id = $1")
        .bind(binding.collection.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?
        .ok_or(Error::StaleReview)?;
    let owner = PrincipalId::from_uuid(owner);
    if admin == owner {
        return Err(CollectionError::Forbidden);
    }
    // Multiple principal locks follow a total order. Neither owner retirement nor admin
    // revocation/suspension can slip between a valid decision and its commit.
    for principal in [admin.min(owner), admin.max(owner)] {
        if principal == admin {
            require_active(&mut tx, admin).await?;
        } else if !matches!(
            super::super::principal::locked_standing(&mut tx, owner).await?,
            crate::domain::principal::Standing::Active
        ) {
            return Err(Error::StaleReview.into());
        }
    }
    if !owner_eligible(&mut tx, admin).await? {
        return Err(CollectionError::Forbidden);
    }
    let row = owned_row(&mut tx, binding.collection, owner, true)
        .await
        .map_err(|error| match error {
            CollectionError::Domain(Error::NotFound) => Error::StaleReview.into(),
            other => other,
        })?;
    let mut collection = row.restore(Vec::new())?;
    let policy = current_policy(&mut tx).await?;
    let outcome = match verdict {
        MetadataVerdict::Approve => ReviewOutcome::Approved,
        MetadataVerdict::Reject => ReviewOutcome::Rejected,
    };
    let owner_live = owner_eligible(&mut tx, owner).await?;
    if apply_metadata_decision(&mut collection, binding, outcome, policy, owner_live)?
        == Change::Applied
    {
        save(&mut tx, &collection).await?;
        sqlx::query(
            "INSERT INTO collection_metadata_decisions
              (evaluation_id, collection_id, moderator_id, metadata_version,
               review_generation, metadata_digest, policy_version, verdict)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(binding.evaluation.as_uuid())
        .bind(binding.collection.as_uuid())
        .bind(admin.as_uuid())
        .bind(binding.metadata_version)
        .bind(binding.generation)
        .bind(binding.metadata_digest.as_slice())
        .bind(policy.get())
        .bind(match verdict {
            MetadataVerdict::Approve => "approved",
            MetadataVerdict::Reject => "rejected",
        })
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    }
    verify_binding(&mut tx, authority).await?;
    tx.commit().await.map_err(classify)?;
    Ok(())
}
