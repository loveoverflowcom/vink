use super::*;

pub(in crate::persistence) async fn retire_owned_work(
    conn: &mut PgConnection,
    owner: PrincipalId,
    work: WorkId,
    restored: Option<Lifecycle>,
) -> Result<(), StoreError> {
    if terminal_work(conn, work).await? {
        return Ok(());
    }
    let (publication, moderation, _) = load_paired_state(conn, owner, work).await?;
    let next = publication
        .decide_author(owner, AuthorCommand::Delete { expected: None })
        .map_err(|error| integrity("account deletion publication", error))?
        .next;
    let mut facts = next.facts().clone();
    if let Some(restored) = restored {
        match restored {
            Lifecycle::AuthorDeleted(DeletionProvenance::Hidden) => facts.lifecycle = restored,
            exact if exact == facts.lifecycle => {}
            _ => {
                return Err(integrity(
                    "restored retirement does not match the local publication basis",
                    work,
                ));
            }
        }
    }
    write_work_retirement(conn, &facts, moderation.facts().policy).await
}

/// The caller holds the publication locks and has authorized the terminal transition.
pub(super) async fn write_work_retirement(
    conn: &mut PgConnection,
    next: &PublicationFacts,
    policy: PolicyVersion,
) -> Result<(), StoreError> {
    let work = next.work;

    let (lifecycle, provenance, pointer) = match next.lifecycle {
        Lifecycle::AuthorDeleted(DeletionProvenance::PublicTombstone(pointer)) => {
            ("author_deleted", Some("tombstone"), Some(pointer))
        }
        Lifecycle::AuthorDeleted(DeletionProvenance::Hidden) => {
            ("author_deleted", Some("hidden"), None)
        }
        Lifecycle::Active | Lifecycle::Removed => {
            return Err(integrity("work retirement requires author deletion", work));
        }
    };

    query(
        "INSERT INTO work_publications
             (work_id, audience, lifecycle, deletion_provenance, tombstone_revision_id,
              tombstone_intent_generation, generation, policy_version)
         VALUES ($1, 'private', $2, $3, $4, $5, $6, $7)
         ON CONFLICT (work_id) DO UPDATE SET audience = 'private', lifecycle = EXCLUDED.lifecycle,
             deletion_provenance = EXCLUDED.deletion_provenance,
             tombstone_revision_id = EXCLUDED.tombstone_revision_id,
             tombstone_intent_generation = EXCLUDED.tombstone_intent_generation,
             generation = EXCLUDED.generation, intent_revision_id = NULL, intent_generation = NULL,
             pointer_revision_id = NULL, pointer_intent_generation = NULL,
             hidden_revision_id = NULL, hidden_intent_generation = NULL,
             review_withdrawn_revision_id = NULL, review_withdrawn_intent_generation = NULL,
             updated_at = clock_timestamp()",
    )
    .bind(work.as_uuid())
    .bind(lifecycle)
    .bind(provenance)
    .bind(pointer.map(|p| p.revision.as_uuid()))
    .bind(pointer.map(|p| p.intent_generation.get()))
    .bind(next.generation.get())
    .bind(policy.get())
    .execute(&mut *conn)
    .await
    .map_err(classify)?;

    // The WorkId survives for links/Saved Works. Its FK cascades do not run.
    super::super::work_view::erase_work(conn, work).await?;
    // Taxonomy overrides of its revisions stop existing with it (minimal audit stays).
    super::super::taxonomy::erase_work_overrides(conn, work).await?;
    super::super::moderation_write::apply_pointer_effect(
        conn,
        work,
        crate::domain::publication::PointerEffect::Clear,
    )
    .await?;
    close_withdrawn_moderation(conn, work).await?;
    Ok(())
}

/// The replaced work is terminal and inaccessible. Destructive payload updates cannot roll
/// back its already committed visibility fence.
pub(in crate::persistence) async fn erase_owned_work_content(
    conn: &mut PgConnection,
    work: WorkId,
) -> Result<(), StoreError> {
    for statement in [
        "DELETE FROM working_drafts WHERE work_id = $1",
        "DELETE FROM work_draft_tags WHERE work_id = $1",
        "DELETE FROM work_draft_metadata WHERE work_id = $1",
        "DELETE FROM work_metadata_snapshot_tags WHERE snapshot_id IN
           (SELECT id FROM work_metadata_snapshots WHERE work_id = $1)",
        "UPDATE revisions SET title = NULL, document = NULL WHERE work_id = $1 AND title IS NOT NULL",
        "DELETE FROM revision_images WHERE work_id = $1",
    ] {
        query(statement)
            .bind(work.as_uuid())
            .execute(&mut *conn)
            .await
            .map_err(classify)?;
    }
    Ok(())
}

pub(in crate::persistence) async fn terminal_work(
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
