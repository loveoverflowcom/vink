//! The Staff session of this document: one [`SessionOwner`] (#733), its tab signal and the gate
//! the shell renders. The App's `GET /api/v1/staff/auth/session` answers who acts and whether
//! that account may administer *now*; this module only shows that answer and fences late ones.

use leptos::prelude::*;
use serde::Deserialize;
use vink_web_auth::browser::TabChannel;
use vink_web_auth::{
    AppScope, AuthConfig, ChannelNamespace, Observation, Projection, SessionOwner, Settlement,
};

use crate::api::proto::{self, auth, operations};
use crate::api::{self, Failure};
use prost::Message;

/// Vink Admin's own owner scope and tab channel: never Product's `vink-session`. These are runtime
/// identities, independent of the `vink-admin-web` package name (#931): renaming the build never
/// renames them.
pub const AUTH: AuthConfig = AuthConfig {
    app_scope: AppScope::new("vink-admin"),
    channel: ChannelNamespace::new("vink-admin-session"),
};

/// The minimal Staff projection (display only).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Staff {
    pub principal_id: String,
    pub display_name: String,
}

impl Projection for Staff {
    fn principal_id(&self) -> &str {
        &self.principal_id
    }
}

/// When the session signed in, until when a sensitive operation needs no new sign-in, and its
/// absolute expiry (RFC 3339, UTC). Display only: the App decides at every request.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SessionTimes {
    pub authenticated_at: String,
    pub recent_until: String,
    pub expires_at: String,
}

/// `GET /api/v1/staff/auth/session` and the success answer of the second factor.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Answer {
    Anonymous,
    Ineligible,
    Active { staff: Staff, session: SessionTimes },
}

impl proto::Decode for Answer {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        use auth::session_response::State;
        match auth::SessionResponse::decode(bytes).ok()?.state? {
            State::Anonymous(_) => Some(Self::Anonymous),
            State::Ineligible(_) => Some(Self::Ineligible),
            State::Active(active) => {
                let staff = active.staff?;
                let times = active.session?;
                Some(Self::Active {
                    staff: Staff {
                        principal_id: staff.principal_id,
                        display_name: staff.display_name,
                    },
                    session: SessionTimes {
                        authenticated_at: times.authenticated_at,
                        recent_until: times.recent_until,
                        expires_at: times.expires_at,
                    },
                })
            }
        }
    }
}

/// What the shell may assume now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    /// Not answered yet.
    Checking,
    Anonymous,
    Expired,
    /// A valid Staff session whose account may not administer now.
    Ineligible,
    Active {
        staff: Staff,
        times: SessionTimes,
    },
    /// The first read could not be answered: nothing is known.
    Unavailable,
}

impl Gate {
    pub fn id(&self) -> &'static str {
        match self {
            Self::Checking => "checking",
            Self::Anonymous => "anonymous",
            Self::Expired => "expired",
            Self::Ineligible => "ineligible",
            Self::Active { .. } => "active",
            Self::Unavailable => "unavailable",
        }
    }
}

/// The document's session handle, provided once at the root.
#[derive(Clone, Copy)]
pub struct AdminSession {
    owner: StoredValue<SessionOwner<Staff>>,
    pub gate: RwSignal<Gate>,
    /// Identity of an interrupted two-factor action, never authority. Only this owner may
    /// retain the page while its controls are hidden and its private session scope is gone.
    pub(crate) waiting: RwSignal<Option<String>>,
    pub(crate) checking: RwSignal<bool>,
    /// The latest read failed while an earlier confirmed answer is still shown.
    pub degraded: RwSignal<bool>,
    /// Set only after this tab confirmed a 204 last-seat revocation and `GET /session` returned `ineligible`.
    pub last_seat_revoked: RwSignal<bool>,
    /// Completed reads (a test and diagnostics hook; never a decision input).
    pub reads: RwSignal<u32>,
    channel: StoredValue<Option<TabChannel>, LocalStorage>,
}

impl AdminSession {
    pub fn provide() -> Self {
        let session = Self {
            owner: StoredValue::new(SessionOwner::new(AUTH.app_scope)),
            gate: RwSignal::new(Gate::Checking),
            waiting: RwSignal::new(None),
            checking: RwSignal::new(false),
            degraded: RwSignal::new(false),
            last_seat_revoked: RwSignal::new(false),
            reads: RwSignal::new(0),
            channel: StoredValue::new_local(None),
        };
        session
            .channel
            .set_value(TabChannel::open(AUTH.channel, move || {
                session.owner.write_value().expect_session_change();
                session.gate.set(Gate::Checking);
                session.refresh();
            }));
        provide_context(session);
        session.refresh();
        session
    }

    pub fn get() -> Self {
        expect_context::<Self>()
    }

    /// The latest read's state for `data-state`: the gate, or `unavailable` when degraded.
    pub fn state(self) -> &'static str {
        if self.degraded.get() {
            "unavailable"
        } else {
            self.gate.with(Gate::id)
        }
    }

    pub(crate) fn expired(self) -> bool {
        self.gate.with(|gate| matches!(gate, Gate::Expired))
    }

    pub(crate) fn commands_held(self) -> bool {
        (self.checking.get_untracked() || self.degraded.get_untracked())
            && matches!(self.gate.get_untracked(), Gate::Active { .. })
    }

    pub(crate) fn generation(self) -> u64 {
        self.owner.with_value(SessionOwner::generation)
    }

    pub(crate) fn principal(self) -> Option<String> {
        match self.gate.get_untracked() {
            Gate::Active { staff, .. } => Some(staff.principal_id),
            _ => None,
        }
    }

    pub(crate) fn scope(self) -> Option<String> {
        let Gate::Active { times, .. } = self.gate.get_untracked() else {
            return None;
        };
        self.owner.with_value(|owner| {
            if owner.private_scope_fenced() {
                None
            } else {
                owner
                    .scope()
                    .map(|scope| format!("{scope}/{}", times.authenticated_at))
            }
        })
    }

    /// Reads the session again. Only the newest read settles; an older answer arriving late
    /// (after a logout in another tab, say) changes nothing.
    pub fn refresh(self) {
        let ticket = self.owner.write_value().begin_check();
        self.checking.set(true);
        leptos::task::spawn_local(async move {
            // A visible/expiry check queued in the same turn may already have
            // been superseded by a cookie signal or an explicit refusal.
            if self.owner.try_with_value(|owner| owner.is_latest(ticket)) != Some(true) {
                return;
            }
            let reply =
                api::request_typed::<(), Answer>(&operations::STAFF_AUTH_SESSION, None).await;
            self.reads.update(|count| *count += 1);
            self.settle(ticket, reply);
        });
    }

    fn settle(self, ticket: vink_web_auth::CheckTicket, reply: Result<Answer, Failure>) {
        let reply = match reply {
            Err(Failure::Unauthenticated) => Ok(Answer::Anonymous),
            Err(Failure::Ineligible | Failure::Forbidden) => Ok(Answer::Ineligible),
            other => other,
        };
        let observation = match &reply {
            Ok(Answer::Active { staff, .. }) => Observation::Active(staff.clone()),
            Ok(Answer::Anonymous | Answer::Ineligible) => Observation::Anonymous,
            Err(_) => Observation::Unavailable,
        };
        if self.owner.write_value().settle(ticket, observation) == Settlement::Stale {
            return;
        }
        self.checking.set(false);
        match reply {
            Ok(Answer::Active { staff, session }) => {
                self.degraded.set(false);
                self.last_seat_revoked.set(false);
                self.gate.set(Gate::Active {
                    staff,
                    times: session,
                });
            }
            Ok(Answer::Anonymous) => {
                self.degraded.set(false);
                self.last_seat_revoked.set(false);
                self.gate.set(match self.gate.get_untracked() {
                    Gate::Active { .. } | Gate::Expired => Gate::Expired,
                    _ => Gate::Anonymous,
                });
            }
            Ok(Answer::Ineligible) => {
                self.degraded.set(false);
                self.gate.set(Gate::Ineligible);
            }
            Err(_) => {
                if matches!(
                    self.gate.get_untracked(),
                    Gate::Checking | Gate::Unavailable
                ) {
                    self.gate.set(Gate::Unavailable);
                } else {
                    self.degraded.set(true);
                }
            }
        }
    }

    /// The second factor answered with the new session: apply it as the newest answer, tell
    /// the other tabs, and keep no copy of anything secret.
    pub fn signed_in(self, answer: Answer) {
        self.last_seat_revoked.set(false);
        self.owner.write_value().expect_session_change();
        let ticket = self.owner.write_value().begin_check();
        self.reads.update(|count| *count += 1);
        self.settle(ticket, Ok(answer));
        self.announce();
    }

    /// Reads `GET /api/v1/staff/auth/session` right after a seat revocation (especially self or
    /// last-seat) so the shell gate reflects the server's live authority decision.
    pub async fn confirm_session_after_seat_change(
        self,
        last_seat: bool,
    ) -> Result<Answer, Failure> {
        self.owner.write_value().expect_session_change();
        let ticket = self.owner.write_value().begin_check();
        self.checking.set(true);
        let reply = api::request_typed::<(), Answer>(&operations::STAFF_AUTH_SESSION, None).await;
        self.reads.update(|count| *count += 1);
        if last_seat && matches!(reply, Ok(Answer::Ineligible)) {
            self.last_seat_revoked.set(true);
        }
        let settled_active = matches!(reply, Ok(Answer::Active { .. }));
        self.settle(ticket, reply.clone());
        if !settled_active {
            self.announce();
        }
        reply
    }

    /// Logs out this Staff session only (Product keeps its own). The cookie stays during an
    /// outage so the person can retry; either way the shell reads the session again.
    pub async fn sign_out(self) -> Result<(), Failure> {
        let generation = self.generation();
        let result = api::request_typed::<(), ()>(&operations::STAFF_AUTH_LOGOUT, None).await;
        if result.is_ok() && self.generation() == generation {
            self.last_seat_revoked.set(false);
            self.owner.write_value().expect_session_change();
            let ticket = self.owner.write_value().begin_check();
            self.gate.set(Gate::Anonymous);
            self.settle(ticket, Ok(Answer::Anonymous));
            self.announce();
        } else {
            self.refresh();
        }
        result
    }

    /// A Staff request was refused in a way that may mean the session changed.
    pub fn refused(self, failure: &Failure) {
        let (gate, answer) = match failure {
            Failure::Unauthenticated => (Gate::Expired, Answer::Anonymous),
            Failure::Ineligible => (Gate::Ineligible, Answer::Ineligible),
            _ => return,
        };
        self.owner.write_value().expect_session_change();
        let ticket = self.owner.write_value().begin_check();
        self.gate.set(gate);
        self.settle(ticket, Ok(answer));
    }

    fn announce(self) {
        self.channel.with_value(|channel| {
            if let Some(channel) = channel {
                channel.announce();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/../../services/vink-app/contracts/http/v1/fixtures/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn staff_session_binary_and_rollback_json_have_the_same_projection() {
        use crate::api::proto::Decode;
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../services/vink-app/contracts/http/v1/fixtures");
        for state in ["active", "anonymous", "ineligible"] {
            let json = std::fs::read(path.join(format!("staff.session.{state}.json"))).unwrap();
            let binary =
                std::fs::read(path.join(format!("staff.auth.session.{state}.pb"))).unwrap();
            let expected: Answer = serde_json::from_slice(&json).unwrap();
            assert_eq!(Answer::decode(200, &binary), Some(expected));
        }
        assert!(Answer::decode(200, &[]).is_none());
        assert!(Answer::decode(200, &[0x1a, 0]).is_none());
    }

    /// The App owns the Staff session examples; this app decodes them, and nothing else.
    #[test]
    fn projection_decodes_the_app_owned_session_examples() {
        let Answer::Active { staff, session } =
            serde_json::from_str(&fixture("staff.session.active.json")).unwrap()
        else {
            panic!("expected active Staff")
        };
        assert!(!staff.principal_id().is_empty());
        assert_eq!(session.recent_until, "2026-12-02T09:05:00Z");
        assert_eq!(session.expires_at, "2026-12-02T17:00:00Z");
        assert_eq!(
            serde_json::from_str::<Answer>(&fixture("staff.session.anonymous.json")).unwrap(),
            Answer::Anonymous
        );
        assert_eq!(
            serde_json::from_str::<Answer>(&fixture("staff.session.ineligible.json")).unwrap(),
            Answer::Ineligible
        );
        // A Product account projection is not a Staff answer.
        assert!(serde_json::from_str::<Answer>(r#"{"state":"active","account":{}}"#).is_err());
        assert!(serde_json::from_str::<Answer>(r#"{"state":"needs_principal"}"#).is_err());
    }

    #[test]
    fn the_auth_scope_and_channel_are_admin_only() {
        assert_eq!(AUTH.app_scope.as_str(), "vink-admin");
        assert_eq!(AUTH.channel.as_str(), "vink-admin-session");
        assert_ne!(AUTH.channel.as_str(), "vink-session");
    }
}
