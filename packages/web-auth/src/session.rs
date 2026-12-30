//! The surface's one record of what the server last confirmed about the presented session.
//!
//! Rules:
//! - Only the server decides. A standing is replaced by an answer of the newest check; an older
//!   check that answers late is dropped, so a slow "anonymous" can never undo a sign-in.
//! - `generation` advances each time the confirmed principal changes (A → nobody, nobody → B,
//!   A → B) after the first confirmation, on a confirmed read after a session-change signal even
//!   if the principal is the same, and when the consumer's opaque [`Projection::private_fence`]
//!   changes for the same principal. Private views key their replies on it.
//! - A temporary failure keeps the last confirmed standing: the server authorizes every request
//!   on its own, and a blip must not sign the page out.
//! - Auth facts and the consumer's projection come from one answer and settle under one ticket.

use serde::{Deserialize, Serialize};

/// The consumer's view of an active session, decoded from the same answer as the auth facts.
/// The package reads only the principal it belongs to and an opaque fence key.
pub trait Projection: Clone + PartialEq {
    fn principal_id(&self) -> &str;

    /// An opaque key whose change for the same principal starts a new private generation
    /// (Product: its notification scope). `None` when the consumer has no such key.
    fn private_fence(&self) -> Option<&str> {
        None
    }
}

/// Which surface an owner belongs to. Tickets and fences of another scope never apply here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppScope(&'static str);

impl AppScope {
    pub const fn new(name: &'static str) -> Self {
        assert!(!name.is_empty(), "an app scope is required");
        Self(name)
    }

    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

/// `state` of a session answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStateKind {
    Anonymous,
    NeedsPrincipal,
    Suspended,
    Active,
}

/// Returned by `POST /auth/sign-in/complete` when a brand-new mailbox verified in native mode
/// must finish Stage 3 account setup with its 30-minute registration session cookie.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistrationRequired {
    pub expires_at: String,
    pub masked_email: String,
}

/// The server's decision about a presented or newly issued session, with the consumer's
/// projection of the active account when the answer carries one. Never a credential.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionAnswer<P> {
    pub state: SessionStateKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal_id: Option<String>,
    /// `GET /auth/session`: the active account from the same answer (#492), when readable.
    #[serde(
        default = "Option::default",
        skip_serializing_if = "Option::is_none",
        bound(deserialize = "P: Deserialize<'de>", serialize = "P: Serialize")
    )]
    pub account: Option<P>,
    /// `POST /auth/sign-in/complete`: present when a new mailbox must complete Stage 3 setup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registration_required: Option<RegistrationRequired>,
    /// Guest `GET /auth/session` only: `Some(true)` enables the Google sign-in button hint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub google_available: Option<bool>,
}

impl<P> SessionAnswer<P> {
    pub fn is_google_available(&self) -> bool {
        self.google_available == Some(true)
    }
}

/// `POST /auth/login` input. It exists only in the form and the request that
/// consumes it, so it has no `Debug` or `Clone`. `Deserialize` serves contract tests of
/// request bodies that embed it. Exactly one of `email` or legacy `username` is sent.
#[derive(Serialize, Deserialize)]
pub struct PasswordCredentials {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    pub password: String,
}

impl PasswordCredentials {
    pub fn email(email: String, password: String) -> Self {
        Self {
            email: Some(email),
            username: None,
            password,
        }
    }

    pub fn legacy_username(username: String, password: String) -> Self {
        Self {
            email: None,
            username: Some(username),
            password,
        }
    }
}

/// What the surface may assume about the session.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Standing<P> {
    /// Not asked yet (server render and the first moments after hydration).
    #[default]
    Unknown,
    Anonymous,
    /// Authenticated, no principal yet.
    NeedsPrincipal,
    Suspended,
    Active(P),
    /// The first check could not be answered; nothing is known.
    Unavailable,
}

/// One answer of the server about the presented session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Observation<P> {
    Anonymous,
    NeedsPrincipal,
    Suspended,
    Active(P),
    Unavailable,
}

/// What one `GET /auth/session` answer establishes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionRead<P> {
    Settled(Observation<P>),
    /// Active without a projection (an older API, or the account was unreadable): the bounded
    /// fallback reads the projection separately and accepts it only for this principal.
    ReadProjection(String),
}

impl<P: Projection> SessionRead<P> {
    pub fn from_answer(answer: SessionAnswer<P>) -> Self {
        use SessionStateKind as Kind;
        match (answer.state, answer.principal_id, answer.account) {
            (Kind::Anonymous, ..) => Self::Settled(Observation::Anonymous),
            (Kind::NeedsPrincipal, ..) => Self::Settled(Observation::NeedsPrincipal),
            (Kind::Suspended, ..) => Self::Settled(Observation::Suspended),
            // Both come from one server resolution; another principal's projection is a broken
            // answer, never a standing.
            (Kind::Active, Some(id), Some(account)) if account.principal_id() == id => {
                Self::Settled(Observation::Active(account))
            }
            (Kind::Active, Some(id), None) => Self::ReadProjection(id),
            (Kind::Active, ..) => Self::Settled(Observation::Unavailable),
        }
    }
}

/// Identifies one check of one owner. Only the newest may settle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckTicket {
    scope: AppScope,
    serial: u64,
}

/// What a settle did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settlement {
    /// Not the newest check of this owner: nothing applied.
    Stale,
    /// The newest check could not be answered: the confirmed standing stays.
    Kept,
    /// The server confirmed a standing. `changed`: the private generation advanced.
    Confirmed { changed: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionOwner<P> {
    scope: AppScope,
    standing: Standing<P>,
    generation: u64,
    confirmed: bool,
    checks: u64,
    session_may_have_changed: bool,
}

impl<P: Projection> SessionOwner<P> {
    pub fn new(scope: AppScope) -> Self {
        Self {
            scope,
            standing: Standing::Unknown,
            generation: 0,
            confirmed: false,
            checks: 0,
            session_may_have_changed: false,
        }
    }

    pub fn app_scope(&self) -> AppScope {
        self.scope
    }

    pub fn standing(&self) -> &Standing<P> {
        &self.standing
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The principal private requests currently act as, if the server confirmed one.
    pub fn principal(&self) -> Option<&str> {
        match &self.standing {
            Standing::Active(account) => Some(account.principal_id()),
            _ => None,
        }
    }

    /// The confirmed active projection, if any.
    pub fn projection(&self) -> Option<&P> {
        match &self.standing {
            Standing::Active(account) => Some(account),
            _ => None,
        }
    }

    /// Scope key of viewer-private state: `principal/generation`. Business callers capture it
    /// before a private request and apply the reply only if it is unchanged afterwards.
    pub fn scope(&self) -> Option<String> {
        self.principal()
            .map(|principal| format!("{principal}/{}", self.generation))
    }

    /// Whether a cookie change was signalled and the server has not answered for it yet.
    pub fn private_scope_fenced(&self) -> bool {
        self.session_may_have_changed
    }

    /// A signal about the browser session is stronger than a focus refresh. A new cookie can
    /// represent the same principal; fence that principal's earlier private operations once
    /// the server has confirmed who is now acting.
    pub fn expect_session_change(&mut self) {
        self.session_may_have_changed = true;
    }

    pub fn begin_check(&mut self) -> CheckTicket {
        self.checks += 1;
        CheckTicket {
            scope: self.scope,
            serial: self.checks,
        }
    }

    pub fn is_latest(&self, ticket: CheckTicket) -> bool {
        ticket.scope == self.scope && ticket.serial == self.checks
    }

    /// Applies the newest check's answer: auth facts and projection together, or nothing.
    pub fn settle(&mut self, ticket: CheckTicket, observation: Observation<P>) -> Settlement {
        if !self.is_latest(ticket) {
            return Settlement::Stale;
        }
        let next = match observation {
            Observation::Unavailable => {
                if !self.confirmed {
                    self.standing = Standing::Unavailable;
                }
                return Settlement::Kept;
            }
            Observation::Anonymous => Standing::Anonymous,
            Observation::NeedsPrincipal => Standing::NeedsPrincipal,
            Observation::Suspended => Standing::Suspended,
            Observation::Active(account) => Standing::Active(account),
        };
        let before = self.principal().map(str::to_owned);
        let before_fence = self
            .projection()
            .and_then(Projection::private_fence)
            .map(str::to_owned);
        self.standing = next;
        let signalled = std::mem::take(&mut self.session_may_have_changed);
        let after_fence = self.projection().and_then(Projection::private_fence);
        let changed = self.confirmed
            && (before.as_deref() != self.principal()
                || signalled && before.is_some()
                || before_fence.as_deref() != after_fence);
        if changed {
            self.generation += 1;
        }
        self.confirmed = true;
        Settlement::Confirmed { changed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCOPE: AppScope = AppScope::new("test-surface");

    /// A consumer-defined projection; the package never sees its other fields.
    #[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
    struct Account {
        principal_id: String,
        display_name: String,
        #[serde(default)]
        notification_scope: Option<String>,
    }

    impl Projection for Account {
        fn principal_id(&self) -> &str {
            &self.principal_id
        }
        fn private_fence(&self) -> Option<&str> {
            self.notification_scope.as_deref()
        }
    }

    fn account(id: &str) -> Account {
        Account {
            principal_id: id.into(),
            display_name: format!("Bút danh {id}"),
            notification_scope: None,
        }
    }

    fn owner() -> SessionOwner<Account> {
        SessionOwner::new(SCOPE)
    }

    fn settle(owner: &mut SessionOwner<Account>, observation: Observation<Account>) -> bool {
        let ticket = owner.begin_check();
        matches!(
            owner.settle(ticket, observation),
            Settlement::Confirmed { changed: true }
        )
    }

    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../services/vink-app/contracts/http/v1/fixtures"
    );

    fn golden(name: &str) -> serde_json::Value {
        let raw = std::fs::read_to_string(format!("{FIXTURES}/{name}")).unwrap();
        serde_json::from_str(&raw).unwrap()
    }

    fn read(value: serde_json::Value) -> SessionRead<Account> {
        SessionRead::from_answer(serde_json::from_value(value).unwrap())
    }

    #[test]
    fn the_service_owned_session_answers_settle_in_one_read() {
        let active = golden("auth.session.active_account.json");
        let SessionRead::Settled(Observation::Active(account)) = read(active.clone()) else {
            panic!("an active answer with its account settles in one read");
        };
        assert_eq!(account.display_name, "An Nhiên");
        // Same-principal scope change: the consumer's fence key rides in the same answer.
        let scoped = golden("auth.session.active_account_notifications.json");
        let SessionRead::Settled(Observation::Active(scoped)) = read(scoped) else {
            panic!("the notification-scoped answer settles in one read");
        };
        assert_eq!(scoped.principal_id, account.principal_id);
        assert!(scoped.private_fence().is_some());
        assert_eq!(
            read(golden("auth.session.active.json")),
            SessionRead::ReadProjection("018f3c2e-0000-7000-8000-00000000c001".into())
        );
        assert_eq!(
            read(golden("auth.session.needs_principal.json")),
            SessionRead::Settled(Observation::NeedsPrincipal)
        );
        // Derived from the golden answer, not a second fixture: another principal's account.
        let mut mismatch = active.clone();
        mismatch["account"]["principal_id"] = "22222222-2222-4222-8222-222222222222".into();
        assert_eq!(
            read(mismatch),
            SessionRead::Settled(Observation::Unavailable)
        );
        let mut headless = active;
        headless.as_object_mut().unwrap().remove("principal_id");
        assert_eq!(
            read(headless),
            SessionRead::Settled(Observation::Unavailable)
        );
    }

    #[test]
    fn an_incompatible_wire_change_is_refused_by_the_decoder() {
        let mut renamed = golden("auth.session.active_account.json");
        renamed["state"] = "signed_in".into();
        assert!(serde_json::from_value::<SessionAnswer<Account>>(renamed).is_err());
        let mut no_state = golden("auth.session.needs_principal.json");
        no_state.as_object_mut().unwrap().remove("state");
        assert!(serde_json::from_value::<SessionAnswer<Account>>(no_state).is_err());
        let email_login: PasswordCredentials =
            serde_json::from_value(golden("auth.login.request.email.json")).unwrap();
        assert_eq!(email_login.email.as_deref(), Some("trieu.nguyen@vi-du.vn"));
        assert_eq!(email_login.username, None);
        let email_json = serde_json::to_value(&email_login).unwrap();
        assert!(email_json.get("email").is_some());
        assert!(email_json.get("username").is_none());

        let legacy_login: PasswordCredentials =
            serde_json::from_value(golden("auth.login.request.json")).unwrap();
        assert_eq!(legacy_login.email, None);
        assert_eq!(legacy_login.username.as_deref(), Some("trieu_nguyen"));
        let legacy_json = serde_json::to_value(&legacy_login).unwrap();
        assert!(legacy_json.get("username").is_some());
        assert!(legacy_json.get("email").is_none());

        let built = PasswordCredentials::email("a@b.vn".into(), "secret".into());
        assert!(
            serde_json::to_value(&built)
                .unwrap()
                .get("username")
                .is_none()
        );
        let built_legacy = PasswordCredentials::legacy_username("old_user".into(), "secret".into());
        assert!(
            serde_json::to_value(&built_legacy)
                .unwrap()
                .get("email")
                .is_none()
        );
    }

    #[test]
    fn a_standing_without_a_principal_never_takes_a_projection() {
        for (state, observation) in [
            (SessionStateKind::Anonymous, Observation::Anonymous),
            (
                SessionStateKind::NeedsPrincipal,
                Observation::NeedsPrincipal,
            ),
            (SessionStateKind::Suspended, Observation::Suspended),
        ] {
            let answer = SessionAnswer {
                state,
                principal_id: Some("a".into()),
                account: Some(account("a")),
                registration_required: None,
                google_available: None,
            };
            assert_eq!(
                SessionRead::from_answer(answer),
                SessionRead::Settled(observation)
            );
        }
    }

    #[test]
    fn first_confirmation_sets_the_standing_without_a_new_generation() {
        let mut owner = owner();
        assert_eq!(owner.standing(), &Standing::Unknown);
        assert!(!settle(&mut owner, Observation::Active(account("a"))));
        assert_eq!(owner.generation(), 0);
        assert_eq!(owner.scope().as_deref(), Some("a/0"));
        assert!(!settle(&mut owner, Observation::Active(account("a"))));
        assert_eq!(owner.generation(), 0);
    }

    #[test]
    fn account_switch_and_return_are_new_generations() {
        let mut owner = owner();
        settle(&mut owner, Observation::Active(account("a")));
        assert!(settle(&mut owner, Observation::Active(account("b"))));
        assert_eq!((owner.generation(), owner.principal()), (1, Some("b")));
        assert!(settle(&mut owner, Observation::Anonymous));
        assert_eq!((owner.generation(), owner.scope()), (2, None));
        assert!(settle(&mut owner, Observation::Active(account("a"))));
        assert_eq!(owner.scope().as_deref(), Some("a/3"));
        let mut guest = SessionOwner::<Account>::new(SCOPE);
        settle(&mut guest, Observation::Anonymous);
        assert!(!settle(&mut guest, Observation::NeedsPrincipal));
        assert!(!settle(&mut guest, Observation::Suspended));
        assert_eq!(guest.generation(), 0);
    }

    #[test]
    fn same_principal_with_a_new_private_fence_advances_the_generation() {
        let mut owner = owner();
        let mut first = account("author");
        first.notification_scope = Some("credential-a".into());
        settle(&mut owner, Observation::Active(first));
        let mut next = account("author");
        next.notification_scope = Some("credential-b".into());
        assert!(settle(&mut owner, Observation::Active(next)));
        assert_eq!(owner.generation(), 1);
    }

    #[test]
    fn a_new_session_for_the_same_principal_fences_only_after_confirmation() {
        let mut owner = owner();
        settle(&mut owner, Observation::Active(account("a")));
        let sent = owner.scope();
        owner.expect_session_change();
        assert!(owner.private_scope_fenced());
        settle(&mut owner, Observation::Unavailable);
        assert!(
            owner.private_scope_fenced(),
            "an outage does not lift the signal"
        );
        assert_eq!(owner.scope().as_deref(), Some("a/0"));
        assert!(settle(&mut owner, Observation::Active(account("a"))));
        assert!(!owner.private_scope_fenced());
        assert_ne!(
            owner.scope(),
            sent,
            "logout/relogin of the same principal is a new scope"
        );
        assert!(!settle(&mut owner, Observation::Active(account("a"))));
        assert_eq!(owner.scope().as_deref(), Some("a/1"));
    }

    #[test]
    fn a_late_answer_of_an_older_check_never_replaces_a_newer_one() {
        let mut owner = owner();
        let slow = owner.begin_check();
        let fast = owner.begin_check();
        assert_eq!(
            owner.settle(fast, Observation::Active(account("b"))),
            Settlement::Confirmed { changed: false }
        );
        assert_eq!(
            owner.settle(slow, Observation::Active(account("a"))),
            Settlement::Stale
        );
        assert_eq!(
            owner.settle(slow, Observation::Anonymous),
            Settlement::Stale
        );
        assert_eq!(owner.principal(), Some("b"));
    }

    #[test]
    fn tickets_and_fences_of_another_surface_never_apply() {
        let mut product = owner();
        let mut studio = SessionOwner::<Account>::new(AppScope::new("other-surface"));
        let foreign = studio.begin_check();
        let own = product.begin_check();
        assert_eq!(foreign.serial, own.serial, "same serial, another surface");
        assert_eq!(
            product.settle(foreign, Observation::Anonymous),
            Settlement::Stale
        );
        assert_eq!(product.standing(), &Standing::Unknown);
        assert_eq!(product.app_scope().as_str(), "test-surface");
    }

    #[test]
    fn a_temporary_failure_keeps_the_confirmed_standing() {
        let mut owner = owner();
        let ticket = owner.begin_check();
        assert_eq!(
            owner.settle(ticket, Observation::Unavailable),
            Settlement::Kept
        );
        assert_eq!(owner.standing(), &Standing::Unavailable);
        assert!(!settle(&mut owner, Observation::Active(account("a"))));
        let ticket = owner.begin_check();
        assert_eq!(
            owner.settle(ticket, Observation::Unavailable),
            Settlement::Kept
        );
        assert_eq!(owner.principal(), Some("a"));
        assert_eq!(owner.generation(), 0);
    }
}
