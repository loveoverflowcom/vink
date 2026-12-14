//! Headless session mechanics for a Vink Web surface (#733).
//!
//! The package owns what every surface that signs a person in needs and nothing a product
//! decides: one [`SessionOwner`] per document and surface, one [`AuthLane`] for writes that can
//! change the session cookie or its binding, the classification of `/auth` refusals
//! ([`AuthError`]) and, with the `browser` feature, the App auth client and the tab signal.
//!
//! It never renders, never carries copy, and never names a business field: the consumer defines
//! its [`Projection`] of the active session from the same `GET /api/v1/auth/session` answer.
//! The server stays the only authority for identity, capability and permission; nothing here
//! stores a credential in the browser.

mod error;
mod lane;
mod session;

#[cfg(feature = "browser")]
pub mod browser;

pub use error::{
    AuthError, refusal_needs_session_check, retry_after_seconds, session_may_have_changed,
};
pub use lane::{AuthLane, LaneFinish, LaneTicket, Millis};
pub use session::{
    AppScope, CheckTicket, Observation, PasswordCredentials, Projection, RegistrationRequired,
    SessionAnswer, SessionOwner, SessionRead, SessionStateKind, Settlement, Standing,
};

/// What a consumer must name explicitly: there is no shared default, so two surfaces never
/// share an owner or hear each other's tab signal by accident. Neither value isolates cookies
/// or grants authority; the server decides that for every request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthConfig {
    pub app_scope: AppScope,
    /// `BroadcastChannel` name used only to say "re-read the session".
    pub channel: ChannelNamespace,
}

/// Name of the tab-coordination channel. Messages carry no credential, identity or PII.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelNamespace(&'static str);

impl ChannelNamespace {
    pub const fn new(name: &'static str) -> Self {
        assert!(!name.is_empty(), "a channel namespace is required");
        Self(name)
    }

    pub const fn as_str(self) -> &'static str {
        self.0
    }
}
