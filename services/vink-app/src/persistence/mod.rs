//! PostgreSQL adapter: the only module that issues SQL.
//!
//! Pools and the migration lifecycle come from `vink-store-postgres`; the App's schema, SQL,
//! row mapping and constraint classification stay here. These wrappers bind that lifecycle to
//! the App's own migrations, so no other registry reaches the App database.

mod abuse;
mod account_deletion;
pub mod analytics;
mod author_discovery;
pub use author_discovery::AUTHOR_SEARCH_SQL;
mod author_works;
pub use author_works::{AUTHOR_METRICS_SQL, AUTHOR_VIEWS_SQL, author_page_sql};
pub mod appeals;
pub mod bot;
mod collections;
mod discovery;
mod discussion;
mod drafts;
mod endorsement;
mod error;
pub mod evaluation;
pub mod feed;
pub mod follow;
pub mod handle;
pub mod image_reclaim;
#[cfg(test)]
mod levels;
pub mod moderation;
pub mod moderation_directory;
pub(crate) mod moderation_write;
pub mod notification;
pub mod notification_reads;
pub mod outbox;
mod people;
pub mod post_review;
pub(crate) mod postgres;
mod principal;
mod profile;
mod provisioning;
pub(crate) mod publication;
mod recent_reads;
pub mod recovery;
mod reports;
pub mod reputation;
pub mod reputation_projection;
pub mod reputation_read;
pub mod reputation_statistics;
mod saved_works;
pub mod sitemap;
mod snapshot;
mod social_retirement;
mod taxonomy;
mod work_images;
pub use work_images::RevisionImages;
mod work_state;
pub mod work_view;

pub use crate::MIGRATOR;
use sqlx::postgres::PgPool;
use vink_store_postgres::PoolSettings;

pub use discovery::{DISCOVERY_SEARCH_SQL, FilterSlot, filter_slots};
pub use drafts::{DRAFT_RECENT_SQL, DRAFT_TITLE_SQL};
pub use moderation::appointments::{
    GrantOutcome, ModeratorRecord, active_moderators, appoint_moderator, renew_moderator,
    revoke_moderator,
};
pub use postgres::PgStore;
pub use principal::{
    SuspensionOutcome, SuspensionRecord, active_suspensions, reinstate_principal, suspend_principal,
};
pub use profile::PROFILE_WORKS_SQL;
pub use taxonomy::jobs as taxonomy_jobs;
pub use taxonomy::{SnapshotCapture, capture_metadata_snapshot, change_catalog};
pub use vink_store_postgres::{MigrationError, MigrationReport, SchemaState, role_is_privileged};

/// A pool that connects on first use, so the process starts (and reports not-ready) while the
/// database is down instead of failing to boot.
pub fn lazy_pool(database_url: &str) -> Result<PgPool, sqlx::Error> {
    vink_store_postgres::lazy_pool(database_url, PoolSettings::serving("vink-app"))
}

/// Connects now, for one-shot commands (`migrate`, `dev-seed`).
pub async fn connect(database_url: &str, command: &'static str) -> Result<PgPool, sqlx::Error> {
    vink_store_postgres::connect(database_url, PoolSettings::command(command)).await
}

/// Compares the applied history with [`MIGRATOR`]; read-only, safe for the runtime role.
pub async fn schema_state(pool: &PgPool) -> Result<SchemaState, sqlx::Error> {
    vink_store_postgres::schema_state(pool, &MIGRATOR).await
}

/// Applies [`MIGRATOR`] with the migration credential behind `pool`.
pub async fn migrate(pool: &PgPool) -> Result<MigrationReport, MigrationError> {
    vink_store_postgres::migrate(pool, &MIGRATOR).await
}
