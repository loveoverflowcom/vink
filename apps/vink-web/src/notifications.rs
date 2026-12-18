//! Web entry points for Notifications. Private data starts only in the browser.
use leptos::prelude::*;
use vink_ui::{BadgeState, IconName, NavUtility, NotificationBadge};

use crate::account::Session;
use crate::session::Standing;

#[cfg(feature = "browser")]
mod browser;
#[cfg_attr(not(any(feature = "browser", test)), allow(dead_code))]
mod contract;
mod destinations;
// Only `device_browser` produces some problems and reads the worker URL/scope, so a test build
// without `browser` (workspace clippy --all-targets) keeps them; the browser lanes still check.
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
mod device;
#[cfg(feature = "browser")]
mod device_browser;

#[cfg(test)]
mod web_push_contract {
    use crate::contract::proto::{common_pb as common, notifications_pb as pb};
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../services/vink-app/contracts/http/v1/tests/web_push.rs"
    ));
}

mod inbox;
#[cfg_attr(not(any(feature = "browser", test)), allow(dead_code))]
mod state;

pub(crate) use destinations::{
    CommentDecisionPage, EndorsersDialog, EndorsersPage, EndorsersTrigger, endorsers_href,
};
pub(crate) use device::NotificationSettings;
pub(crate) use inbox::{InboxPage, InboxPopover};

pub(crate) const INBOX_PATH: &str = crate::routes::NOTIFICATIONS_PATH;
pub(crate) const BELL: &str = "notification-bell";
pub(crate) const POPOVER: &str = "notification-popover";

#[derive(Clone, Copy, PartialEq, Eq)]
enum PageAccess {
    Pending,
    SessionUnavailable,
    Anonymous,
    UnavailableToAccount,
    Available,
}

impl PageAccess {
    fn from_session(session: Session) -> Self {
        if session.notification_scope.with(Option::is_some) {
            return Self::Available;
        }
        // A failed recheck retains the previous standing. The fence owns whether it
        // can still be used, and checking tells us whether another answer is pending.
        let standing = session.standing.get();
        if session.private_scope_fenced() || standing == Standing::Unavailable {
            return if session.checking() {
                Self::Pending
            } else {
                Self::SessionUnavailable
            };
        }
        match standing {
            Standing::Unknown => Self::Pending,
            Standing::Anonymous => Self::Anonymous,
            _ => Self::UnavailableToAccount,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Notifications {
    session: Session,
    page_access: Memo<PageAccess>,
    count: RwSignal<BadgeState>,
    count_failed: RwSignal<bool>,
    offline: RwSignal<bool>,
    #[cfg(feature = "browser")]
    arrived_from_app: RwSignal<bool>,
    inbox: RwSignal<state::Inbox>,
    #[cfg(feature = "browser")]
    view_generation: RwSignal<u64>,
    #[cfg(feature = "browser")]
    poll: StoredValue<browser::Poll>,
}

impl Notifications {
    pub(crate) fn provide(session: Session, open: Signal<bool>) -> Self {
        let this = Self {
            session,
            page_access: Memo::new(move |_| PageAccess::from_session(session)),
            count: RwSignal::new(BadgeState::Hidden),
            count_failed: RwSignal::new(false),
            offline: RwSignal::new(false),
            #[cfg(feature = "browser")]
            arrived_from_app: RwSignal::new(false),
            inbox: RwSignal::new(state::Inbox::default()),
            #[cfg(feature = "browser")]
            view_generation: RwSignal::new(0),
            #[cfg(feature = "browser")]
            poll: StoredValue::new(browser::Poll::default()),
        };
        provide_context(this);
        #[cfg(feature = "browser")]
        {
            this.connect(open);
            let path = leptos_router::hooks::use_location().pathname;
            Effect::new(move |previous: Option<String>| {
                let current = path.get();
                if previous.as_deref().is_some_and(|path| path != current) {
                    this.arrived_from_app.set(true);
                }
                current
            });
        }
        #[cfg(not(feature = "browser"))]
        let _ = open;
        this
    }

    pub(crate) fn available(self) -> bool {
        self.session.notification_scope.with(Option::is_some)
    }

    /// The App admits this member to Web Push here. Without it Cài đặt shows no device
    /// switch: the App would refuse the registration after the browser prompt.
    pub(crate) fn push_offered(self) -> bool {
        self.session.standing.with(|standing| {
            matches!(standing, crate::session::Standing::Active(account) if account.web_push_available)
        })
    }

    pub(crate) fn badge_state(self) -> Signal<BadgeState> {
        self.count.into()
    }

    pub(crate) fn current() -> Self {
        expect_context()
    }
}

#[component]
pub(crate) fn RailBell(
    current: Signal<bool>,
    open: Signal<bool>,
    page_only: Signal<bool>,
    on_open: Callback<()>,
) -> impl IntoView {
    let notifications = Notifications::current();
    let name = Signal::derive(move || notifications.count.get().trigger_name("Thông báo"));
    let badge = move || view! { <NotificationBadge state=notifications.count /> };
    move || {
        if !notifications.available() {
            return ().into_any();
        }
        if page_only.get() {
            view! { <NavUtility id=BELL label="Thông báo" icon=IconName::NotificationsNone
            active_icon=IconName::Notifications expanded=open current on_open
            controls=POPOVER href=INBOX_PATH badge accessible_label=name /> }
            .into_any()
        } else {
            view! { <NavUtility id=BELL label="Thông báo" icon=IconName::NotificationsNone
            active_icon=IconName::Notifications expanded=open current on_open
            controls=POPOVER badge accessible_label=name /> }
            .into_any()
        }
    }
}

#[cfg(feature = "browser")]
pub(super) fn back_or_explore(navigation: crate::navigation::NavigationGuard, from_app: bool) {
    let can_go_back = from_app
        || document().referrer().starts_with(&format!(
            "{}/",
            window().location().origin().unwrap_or_default()
        ));
    if can_go_back
        && window()
            .history()
            .is_ok_and(|history| history.back().is_ok())
    {
        return;
    }
    navigation.navigate("/");
}
