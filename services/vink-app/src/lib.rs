//! Vink service: the native composition root.
//!
//! Dependency direction: `http` and `persistence` (adapters) → `application` (use cases and
//! ports) → `domain` (pure rules). `http` also hosts `vink-web` SSR and implements its
//! `PublicReads` seam. Both binaries (`vink-app`, `vink-worker`) share `config` and `runtime`.

pub use vink_app_core::{application, domain, persistence};

pub use vink_app_runtime::{config, evaluation_settings, runtime};

#[cfg(feature = "api")]
pub mod account_deletion;
#[cfg(feature = "api")]
pub mod analytics_accounts;
#[cfg(feature = "api")]
pub mod analytics_search;
#[cfg(feature = "api")]
pub mod dev_seed;
#[cfg(feature = "api")]
pub mod http;
#[cfg(feature = "api")]
pub mod identity;
#[cfg(feature = "api")]
pub mod media;
#[cfg(feature = "api")]
pub mod notification_inbox;
