//! How persistence turns a failure into a [`StoreError`], and the only place that logs it.
//!
//! This module and [`super::snapshot`] sit below every domain: they name no other module of
//! `persistence`, and the `levels` test keeps it that way. A caller that logs its own decision
//! adds [`StoreError::for_log`], so one fault stays one report.

use std::fmt::Display;
use std::panic::Location;

use crate::application::ports::StoreError;

/// Connection-level failures are retryable unavailability; anything else is an integrity error.
/// sqlx error text carries no bound parameters, so manuscript text never reaches the log.
pub(super) fn classify(error: sqlx::Error) -> StoreError {
    let classified = classify_inner(error);
    match &classified {
        StoreError::Unavailable(detail) => tracing::warn!(%detail, "postgres unavailable"),
        StoreError::Integrity(detail) => tracing::error!(%detail, "postgres integrity error"),
        StoreError::UnknownPrincipal => tracing::info!("principal has no Vink record"),
        StoreError::BotRoleForbidden => tracing::info!("moderation role refused for a bot account"),
        StoreError::PrincipalSuspended => {}
    }
    classified
}

fn classify_inner(error: sqlx::Error) -> StoreError {
    // A resolved principal without a Vink record, caught by the FK of the row it would own.
    if let sqlx::Error::Database(db) = &error
        && matches!(
            db.constraint(),
            Some(
                "works_owner_id_fkey"
                    | "comments_author_id_fkey"
                    | "discussion_command_receipts_actor_id_fkey"
                    | "comment_moderation_decisions_moderator_id_fkey"
                    | "discussion_moderator_grants_principal_id_fkey"
                    | "work_endorsements_actor_id_fkey"
                    | "comment_endorsements_actor_id_fkey"
                    | "endorsement_receipts_actor_id_fkey"
                    | "work_publication_command_receipts_actor_id_fkey"
                    | "principal_suspensions_principal_id_fkey"
            )
        )
    {
        return StoreError::UnknownPrincipal;
    }
    if vink_store_postgres::is_unavailable(&error) {
        StoreError::Unavailable(error.to_string())
    } else {
        StoreError::Integrity(error.to_string())
    }
}

/// A stored value, or the outcome of a write under its lock, breaks an invariant. The log names
/// the module and line that found it, so the caller passes no label that could be another
/// domain's. `detail` is an ID, a count, a stored code or a domain error, never an author's text.
#[track_caller]
pub(super) fn integrity(what: &str, detail: impl Display) -> StoreError {
    let detail = format!("{what}: {detail}");
    tracing::error!(source = %source(Location::caller()), %detail, "stored data integrity error");
    StoreError::Integrity(detail)
}

/// `taxonomy/query.rs:42` for a caller in `src/persistence/taxonomy/query.rs`.
fn source(caller: &Location<'_>) -> String {
    let file = caller.file();
    let module = file
        .rsplit_once("persistence/")
        .map_or(file, |(_, module)| module);
    format!("{module}:{}", caller.line())
}
