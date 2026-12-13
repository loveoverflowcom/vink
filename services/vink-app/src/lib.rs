//! Vink service: the native composition root.
//!
//! Dependency direction: `http` and `persistence` (adapters) → `application` (use cases and
//! ports) → `domain` (pure rules). `http` also hosts `vink-web` SSR and implements its
//! `PublicReads` seam. Both binaries (`vink-app`, `vink-worker`) share `config` and `runtime`.

pub use vink_app_core::{application, domain, persistence};

pub mod config;
pub mod evaluation_settings;
pub mod runtime;

#[cfg(feature = "api")]
pub mod account_deletion;
#[cfg(feature = "api")]
pub mod analytics_search;
#[cfg(feature = "api")]
pub mod dev_seed;
#[cfg(feature = "api")]
pub mod http;
#[cfg(feature = "api")]
pub mod identity;
#[cfg(feature = "api")]
pub mod notification_inbox;

#[cfg(feature = "worker")]
pub mod analytics_worker;
#[cfg(feature = "worker")]
pub mod evaluation_worker;
#[cfg(feature = "worker")]
pub mod notification_relay;
#[cfg(feature = "worker")]
pub mod notification_transport;
#[cfg(feature = "worker")]
pub mod outbox_worker;
#[cfg(feature = "worker")]
pub mod reputation_worker;
#[cfg(feature = "worker")]
pub mod taxonomy_worker;
