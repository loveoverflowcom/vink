//! App business rules, use cases and PostgreSQL adapter shared by API and Worker.
//! Keep the owner's source paths stable for the Kani harness, fixtures and architecture checks.

#[path = "../../src/application/mod.rs"]
pub mod application;
#[path = "../../src/domain/mod.rs"]
pub mod domain;
#[path = "../../src/persistence/mod.rs"]
pub mod persistence;

/// The App owns the migration directory and embeds it exactly once.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../migrations");
