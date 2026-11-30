//! Collections write locks follow Publication's work prefix, then ordered principals and the
//! collection. Receipts and metadata decisions are written in the same transaction as state.
mod reads;
mod review;

use sqlx::{PgConnection, Postgres, Transaction};
use uuid::Uuid;

use super::{PgStore, moderation_write::lock_work, postgres::classify, principal::require_active};
use crate::{
    application::{collections::*, ports::StoreError},
    domain::{
        collections::{
            Change, Collection, CollectionFacts, Error, MetadataReview, ReviewBinding,
            ReviewOutcome, WorkMembership,
        },
        ids::{CollectionId, EvaluationId, PrincipalId, WorkId},
        moderation::PolicyVersion,
        publication::Audience,
    },
};

#[derive(sqlx::FromRow)]
struct CollectionRow {
    id: Uuid,
    owner_id: Uuid,
    name: String,
    description: Option<String>,
    metadata_version: i64,
    order_version: i64,
    audience: String,
    review_generation: i64,
    evaluation_id: Option<Uuid>,
    metadata_digest: Option<Vec<u8>>,
    policy_version: Option<i64>,
    review_status: String,
}

fn invalid_row() -> StoreError {
    StoreError::Integrity("invalid collection state".into())
}

impl CollectionRow {
    fn restore(self, members: Vec<WorkId>) -> Result<Collection, CollectionError> {
        let id = CollectionId::from_uuid(self.id);
        let review = if self.review_status == "idle" {
            MetadataReview::Idle
        } else {
            let binding = ReviewBinding {
                collection: id,
                metadata_version: self.metadata_version,
                generation: self.review_generation,
                evaluation: EvaluationId::from_uuid(self.evaluation_id.ok_or_else(invalid_row)?),
                metadata_digest: self
                    .metadata_digest
                    .and_then(|digest| digest.try_into().ok())
                    .ok_or_else(invalid_row)?,
                policy: self
                    .policy_version
                    .and_then(PolicyVersion::new)
                    .ok_or_else(invalid_row)?,
            };
            match self.review_status.as_str() {
                "pending" => MetadataReview::Pending(binding),
                "approved" => MetadataReview::Resolved(binding, ReviewOutcome::Approved),
                "rejected" => MetadataReview::Resolved(binding, ReviewOutcome::Rejected),
                "retryable" => MetadataReview::Resolved(binding, ReviewOutcome::Retryable),
                _ => return Err(invalid_row().into()),
            }
        };
        let audience = match self.audience.as_str() {
            "private" => Audience::Private,
            "public" => Audience::Public,
            _ => return Err(invalid_row().into()),
        };
        let metadata = metadata(self.name, self.description).map_err(|_| invalid_row())?;
        Ok(Collection::restore(CollectionFacts {
            id,
            owner: PrincipalId::from_uuid(self.owner_id),
            deleted: false,
            members,
            order_version: self.order_version,
            metadata,
            metadata_version: self.metadata_version,
            audience,
            review,
            review_generation: self.review_generation,
        })?)
    }
}

async fn members(conn: &mut PgConnection, id: CollectionId) -> Result<Vec<WorkId>, StoreError> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT work_id FROM personal_collection_members WHERE collection_id = $1 ORDER BY position",
    )
    .bind(id.as_uuid())
    .fetch_all(conn)
    .await
    .map_err(classify)?;
    Ok(ids.into_iter().map(WorkId::from_uuid).collect())
}

async fn write_tx(store: &PgStore) -> Result<Transaction<'_, Postgres>, StoreError> {
    let mut tx = store.pool().begin().await.map_err(classify)?;
    sqlx::query("SELECT set_config('lock_timeout', '2s', true), set_config('statement_timeout', '5s', true)")
        .execute(&mut *tx).await.map_err(classify)?;
    Ok(tx)
}

async fn owner_eligible(conn: &mut PgConnection, actor: PrincipalId) -> Result<bool, StoreError> {
    sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM public_author_attribution a WHERE a.id = $1 AND NOT a.retired
                AND NOT EXISTS (SELECT 1 FROM account_deletions d WHERE d.principal_id = a.id)
                AND NOT EXISTS (SELECT 1 FROM principal_suspensions s WHERE s.principal_id = a.id AND s.lifted_at IS NULL))",
    )
    .bind(actor.as_uuid()).fetch_one(conn).await.map_err(classify)
}

async fn verify_binding(
    conn: &mut PgConnection,
    authority: &dyn WriteAuthority,
) -> Result<(), CollectionError> {
    let principal = match authority.verify().await? {
        CommitIdentity::Native(subject) => {
            let principal: Option<Uuid> = sqlx::query_scalar(
                "SELECT principal_id FROM principal_bindings WHERE authority = $1 AND subject_id = $2 FOR SHARE",
            )
            .bind(subject.authority()).bind(subject.id()).fetch_optional(conn).await.map_err(classify)?;
            PrincipalId::from_uuid(principal.ok_or(CollectionError::Unauthenticated)?)
        }
        CommitIdentity::Resolved(principal) => principal,
    };
    if principal != authority.principal() {
        return Err(CollectionError::Forbidden);
    }
    Ok(())
}

async fn current_policy(conn: &mut PgConnection) -> Result<PolicyVersion, StoreError> {
    let version: i64 = sqlx::query_scalar(
        "SELECT version FROM collection_metadata_policy WHERE singleton FOR SHARE",
    )
    .fetch_one(conn)
    .await
    .map_err(classify)?;
    PolicyVersion::new(version).ok_or_else(invalid_row)
}

async fn owned_row(
    conn: &mut PgConnection,
    id: CollectionId,
    owner: PrincipalId,
    lock: bool,
) -> Result<CollectionRow, CollectionError> {
    // Owner check happens in the lookup. Other principals and absent IDs have the same result.
    let sql = if lock {
        "SELECT * FROM personal_collections WHERE id = $1 AND owner_id = $2 FOR UPDATE"
    } else {
        "SELECT * FROM personal_collections WHERE id = $1 AND owner_id = $2"
    };
    sqlx::query_as(sql)
        .bind(id.as_uuid())
        .bind(owner.as_uuid())
        .fetch_optional(conn)
        .await
        .map_err(classify)?
        .ok_or_else(|| Error::NotFound.into())
}

async fn save(conn: &mut PgConnection, collection: &Collection) -> Result<(), StoreError> {
    let facts = collection.facts();
    let audience = match facts.audience {
        Audience::Private => "private",
        Audience::Public => "public",
    };
    let (binding, status) = match facts.review {
        MetadataReview::Idle => (None, "idle"),
        MetadataReview::Pending(binding) => (Some(binding), "pending"),
        MetadataReview::Resolved(binding, outcome) => (
            Some(binding),
            match outcome {
                ReviewOutcome::Approved => "approved",
                ReviewOutcome::Rejected => "rejected",
                ReviewOutcome::Retryable => "retryable",
            },
        ),
    };
    sqlx::query(
        "INSERT INTO personal_collections
          (id, owner_id, name, description, metadata_version, order_version, audience,
           review_generation, evaluation_id, metadata_digest, policy_version, review_status)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)
        ON CONFLICT (id) DO UPDATE SET
           name = EXCLUDED.name, description = EXCLUDED.description,
           metadata_version = EXCLUDED.metadata_version, order_version = EXCLUDED.order_version,
           audience = EXCLUDED.audience, review_generation = EXCLUDED.review_generation,
           evaluation_id = EXCLUDED.evaluation_id, metadata_digest = EXCLUDED.metadata_digest,
           policy_version = EXCLUDED.policy_version, review_status = EXCLUDED.review_status
        WHERE personal_collections.owner_id = EXCLUDED.owner_id",
    )
    .bind(facts.id.as_uuid())
    .bind(facts.owner.as_uuid())
    .bind(facts.metadata.name())
    .bind(facts.metadata.description())
    .bind(facts.metadata_version)
    .bind(facts.order_version)
    .bind(audience)
    .bind(facts.review_generation)
    .bind(binding.map(|b| b.evaluation.as_uuid()))
    .bind(binding.as_ref().map(|b| b.metadata_digest.as_slice()))
    .bind(binding.map(|b| b.policy.get()))
    .bind(status)
    .execute(conn)
    .await
    .map_err(classify)?;
    Ok(())
}

async fn update_order(
    conn: &mut PgConnection,
    id: CollectionId,
    members: &[WorkId],
) -> Result<(), StoreError> {
    let ids: Vec<Uuid> = members.iter().map(WorkId::as_uuid).collect();
    sqlx::query(
        "DELETE FROM personal_collection_members WHERE collection_id = $1 AND NOT (work_id = ANY($2))",
    )
    .bind(id.as_uuid()).bind(&ids).execute(&mut *conn).await.map_err(classify)?;
    sqlx::query(
        "INSERT INTO personal_collection_members (collection_id, work_id, position)
         SELECT $1, item.work, item.ordinal - 1 FROM unnest($2::uuid[]) WITH ORDINALITY item(work, ordinal)
         ON CONFLICT (collection_id, work_id) DO UPDATE SET position = EXCLUDED.position
         WHERE personal_collection_members.position <> EXCLUDED.position",
    )
    .bind(id.as_uuid()).bind(&ids).execute(conn).await.map_err(classify)?;
    Ok(())
}

async fn apply_command(
    tx: &mut Transaction<'_, Postgres>,
    owner: PrincipalId,
    command: Command,
    locked_work_owner: Option<PrincipalId>,
) -> Result<Receipt, CollectionError> {
    let Some(id) = command.target() else {
        let Command::Create(metadata) = command else {
            unreachable!()
        };
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM personal_collections WHERE owner_id = $1")
                .bind(owner.as_uuid())
                .fetch_one(&mut **tx)
                .await
                .map_err(classify)?;
        if count >= MAX_COLLECTIONS {
            return Err(CollectionError::LimitReached);
        }
        let id = CollectionId::from_uuid(Uuid::now_v7());
        save(tx, &Collection::new(id, owner, metadata)).await?;
        return Ok(Receipt {
            collection: id,
            applied: true,
        });
    };
    let row = owned_row(tx, id, owner, true).await?;
    let edits_order = matches!(
        command,
        Command::Add(..) | Command::Remove(..) | Command::Reorder(..)
    );
    let contents = if edits_order {
        members(tx, id).await?
    } else {
        Vec::new()
    };
    let mut collection = row.restore(contents)?;
    let change = match command {
        Command::Create(_) => unreachable!(),
        Command::Edit(_, version, metadata) => {
            collection.edit_metadata(owner, version, metadata)?
        }
        Command::Delete(_) => {
            collection.delete(owner)?;
            sqlx::query("DELETE FROM personal_collections WHERE id = $1 AND owner_id = $2")
                .bind(id.as_uuid())
                .bind(owner.as_uuid())
                .execute(&mut **tx)
                .await
                .map_err(classify)?;
            return Ok(Receipt {
                collection: id,
                applied: true,
            });
        }
        Command::Add(_, work) => {
            if locked_work_owner != Some(owner) {
                return Err(Error::WorkUnavailable.into());
            }
            // Fresh after the principal fence. The Work prefix prevents concurrent withdrawal
            // or removal; if the paired row did not exist, its writer must acquire this principal.
            let live: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM works w LEFT JOIN work_publications p ON p.work_id = w.id
                  WHERE w.id = $1 AND w.owner_id = $2 AND (p.work_id IS NULL OR p.lifecycle = 'active'))",
            ).bind(work.as_uuid()).bind(owner.as_uuid()).fetch_one(&mut **tx).await.map_err(classify)?;
            let change = collection.add(
                owner,
                WorkMembership {
                    id: work,
                    owner,
                    live,
                },
            )?;
            if collection.facts().members.len() > MAX_MEMBERS {
                return Err(CollectionError::LimitReached);
            }
            change
        }
        Command::Remove(_, work) => collection.remove(owner, work)?,
        Command::Reorder(_, version, order) => collection.reorder(owner, version, order)?,
        Command::RequestPublic(_, version) => {
            let policy = current_policy(tx).await?;
            match collection.request_public(
                owner,
                version,
                EvaluationId::from_uuid(Uuid::now_v7()),
                policy,
            )? {
                Some(_) => Change::Applied,
                None => Change::Unchanged,
            }
        }
        Command::MakePrivate(_) => collection.make_private(owner)?,
    };
    if change == Change::Applied {
        save(tx, &collection).await?;
        if edits_order {
            update_order(tx, id, &collection.facts().members).await?;
        }
    }
    Ok(Receipt {
        collection: id,
        applied: change == Change::Applied,
    })
}

impl CollectionRepository for PgStore {
    async fn collection_command(
        &self,
        authority: &dyn WriteAuthority,
        key: Uuid,
        command: Command,
    ) -> Result<Receipt, CollectionError> {
        let actor = authority.principal();
        let mut tx = write_tx(self).await?;
        let mut locked_work_owner = None;
        if let Command::Add(id, work) = &command {
            let owns_targets: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM personal_collections c
                  JOIN works w ON w.owner_id = c.owner_id
                 WHERE c.id = $1 AND c.owner_id = $2 AND w.id = $3)",
            )
            .bind(id.as_uuid())
            .bind(actor.as_uuid())
            .bind(work.as_uuid())
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
            if owns_targets {
                locked_work_owner = lock_work(&mut tx, *work).await?;
            }
        }
        require_active(&mut tx, actor).await?;
        if !owner_eligible(&mut tx, actor).await? {
            return Err(CollectionError::Unauthenticated);
        }
        let digest = command.digest();
        let stored: Option<(Vec<u8>, Uuid, bool)> = sqlx::query_as(
            "SELECT digest, collection_id, applied FROM personal_collection_receipts
               WHERE actor_id = $1 AND command_key = $2",
        )
        .bind(actor.as_uuid())
        .bind(key)
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify)?;
        let receipt = if let Some((original, id, applied)) = stored {
            if original.as_slice() != digest {
                return Err(CollectionError::KeyReused);
            }
            Receipt {
                collection: CollectionId::from_uuid(id),
                applied,
            }
        } else {
            let receipt = apply_command(&mut tx, actor, command, locked_work_owner).await?;
            sqlx::query(
                "INSERT INTO personal_collection_receipts (actor_id, command_key, digest, collection_id, applied)
                  VALUES ($1,$2,$3,$4,$5)",
            ).bind(actor.as_uuid()).bind(key).bind(digest.as_slice())
                .bind(receipt.collection.as_uuid()).bind(receipt.applied)
                .execute(&mut *tx).await.map_err(classify)?;
            receipt
        };
        verify_binding(&mut tx, authority).await?;
        tx.commit().await.map_err(classify)?;
        Ok(receipt)
    }

    async fn owner_collection(
        &self,
        owner: PrincipalId,
        id: CollectionId,
    ) -> Result<OwnerCollection, CollectionError> {
        reads::owner_collection(self, owner, id).await
    }

    async fn owner_collections(
        &self,
        owner: PrincipalId,
        session: [u8; 32],
        cursor: Option<&str>,
    ) -> Result<Page<CollectionSummary>, CollectionError> {
        reads::owner_collections(self, owner, session, cursor).await
    }

    async fn public_collection(
        &self,
        id: CollectionId,
        cursor: Option<&str>,
    ) -> Result<PublicCollection, CollectionError> {
        reads::public_collection(self, id, cursor).await
    }

    async fn collection_context(
        &self,
        id: CollectionId,
        work: WorkId,
    ) -> Result<Option<PublicContext>, CollectionError> {
        reads::context(self, id, work).await
    }

    async fn public_collections(
        &self,
        scope: PublicScope<'_>,
        cursor: Option<&str>,
    ) -> Result<Page<PublicListing>, CollectionError> {
        reads::public_collections(self, scope, cursor).await
    }

    async fn pending_collection_metadata(
        &self,
        actor: PrincipalId,
    ) -> Result<Vec<PendingMetadata>, CollectionError> {
        review::pending(self, actor).await
    }

    async fn decide_collection_metadata(
        &self,
        authority: &dyn WriteAuthority,
        binding: ReviewBinding,
        verdict: MetadataVerdict,
    ) -> Result<(), CollectionError> {
        review::decide(self, authority, binding, verdict).await
    }
}
