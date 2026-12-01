//! Shared PostgreSQL infrastructure for Vink services.
//!
//! A consumer supplies its connection URL, an application name and its own embedded
//! [`Migrator`](sqlx::migrate::Migrator). This crate knows no database, role, schema or business
//! rule: SQL, row mapping, ports and migrations stay with the owning service, and dependencies
//! point from `services/*` to this package, never back.

mod error;
mod migration;
mod pool;
mod role;

pub use error::is_unavailable;
pub use migration::{
    Divergence, HISTORY_TABLE, MigrationError, MigrationReport, SchemaState, migrate, schema_state,
    schema_state_on,
};
pub use pool::{PoolSettings, connect, lazy_pool};
pub use role::{role_is_privileged, role_is_privileged_on};
