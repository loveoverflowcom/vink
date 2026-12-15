use super::driver::{DraftSlot, Driver};
use crate::{
    account::Session,
    api,
    contract::{ApiError, follow::valid_canonical_handle},
    pages::{me::profile_hub, profile::EDIT_PATH},
    read_events::{self, Hint, WakePolicy},
};
use leptos::{prelude::*, task::spawn_local_scoped_with_cancellation};
use leptos_router::hooks::{use_location, use_query_map};
use vink_ui::{ActionState, Button, ButtonVariant, Icon, IconName, Link, LinkVariant};

const ACCOUNT_RETRY: &str = "own-profile-link-retry";
const EDIT_RETRY: &str = "own-profile-edit-retry";

struct Confirmed {
    driver: Driver,
    href: Option<String>,
    saved_href: Option<String>,
}

struct Visit {
    scope: String,
    confirmed: Option<Confirmed>,
    failed: bool,
    pending: bool,
}

#[derive(Clone, Copy)]
pub(super) struct ProfileRead {
    session: Session,
    visit: RwSignal<Option<Visit>>,
    revision: RwSignal<u64>,
}

pub(crate) fn provide_profile(session: Session) {
    let draft = DraftSlot::provide(session);
    let path = use_location().pathname;
    let query = use_query_map();
    let active = Memo::new(move |_| {
        path.with(|path| {
            let path = path.strip_suffix('/').unwrap_or(path);
            path == EDIT_PATH
                || (path == "/toi" && query.with(|query| profile_hub(query.get_str("quan-ly"))))
        })
    });
    let read = ProfileRead {
        session,
        visit: RwSignal::new(None),
        revision: RwSignal::new(0),
    };
    provide_context(read);
    let wake = StoredValue::new(WakePolicy::default());
    crate::pages::profile::observe_changes(move || read.retry());
    read_events::observe_lifecycle(move |hint| {
        if active.get_untracked()
            && read_events::visible()
            && (hint == Hint::HistoryRestored || wake.with_value(|w| w.due(read_events::now())))
        {
            read.retry();
        }
    });
    Effect::new(move |_| {
        // Account ↔ Edit remains one read owner. Cleanup aborts on exit, a new
        // private scope, or an explicit invalidation that supersedes the read.
        let scope = session.profile_scope.get();
        let Some(scope) = scope.filter(|_| active.get()) else {
            read.visit.set(None);
            wake.set_value(WakePolicy::default());
            return;
        };
        let revision = read.revision.get();
        read.visit.update(|visit| {
            if visit.as_ref().is_none_or(|visit| visit.scope != scope) {
                *visit = Some(Visit {
                    scope: scope.clone(),
                    confirmed: None,
                    failed: false,
                    pending: true,
                });
            } else if let Some(visit) = visit {
                visit.pending = true;
            }
        });
        wake.update_value(WakePolicy::started);
        spawn_local_scoped_with_cancellation(async move {
            let result = api::load_own_profile().await;
            if read.revision.try_get_untracked() != Some(revision)
                || session
                    .profile_scope
                    .try_get_untracked()
                    .flatten()
                    .as_deref()
                    != Some(scope.as_str())
                || active.try_get_untracked() != Some(true)
            {
                return;
            }
            let clear = match &result {
                Ok(profile) => {
                    session.principal.get_untracked().as_ref() != Some(&profile.principal_id)
                }
                Err(ApiError::Unauthenticated | ApiError::Forbidden | ApiError::NotFound) => true,
                Err(_) => false,
            };
            let recheck = matches!(
                &result,
                Err(ApiError::Unauthenticated | ApiError::Forbidden)
            ) || clear && result.is_ok();
            let confirmed = result.ok().filter(|_| !clear).map(|profile| {
                // The auto-assigned handle already supports private saves before public setup.
                let address = valid_canonical_handle(&profile.handle)
                    .then(|| format!("/@{}", profile.handle));
                let saved_href = address.as_ref().map(|base| format!("{base}/da-luu"));
                let href = address.filter(|_| profile.handle_setup_complete);
                Confirmed {
                    driver: draft.mount(session, scope, profile),
                    href,
                    saved_href,
                }
            });
            let retry_focus = confirmed.as_ref().and_then(|_| {
                let id = document().active_element()?.id();
                match id.as_str() {
                    ACCOUNT_RETRY => Some("edit-profile-link"),
                    EDIT_RETRY => Some("profile-pen-name"),
                    _ => None,
                }
            });
            wake.update_value(|w| w.settled(read_events::now(), confirmed.is_some()));
            read.visit.update(|visit| {
                if let Some(visit) = visit {
                    visit.pending = false;
                    visit.failed = confirmed.is_none();
                    if clear || confirmed.is_some() {
                        visit.confirmed = confirmed;
                    }
                }
            });
            if let Some(id) = retry_focus {
                crate::pages::focus_recovery(id);
            }
            if recheck {
                // A refused profile read drops this projection immediately. Resolve the session
                // once; if it is still active, keep the retry local instead of starting a loop.
                session.refresh();
            }
        });
    });
    Effect::new(move |_| {
        path.track();
        // A warm route change also checks freshness when no window wake occurred.
        if active.get_untracked()
            && untrack(|| read.with_visit(|visit| visit.confirmed.is_some())) == Some(true)
            && wake.with_value(|w| w.due(read_events::now()))
        {
            read.retry();
        }
    });
}

impl ProfileRead {
    pub(super) fn current() -> Self {
        expect_context()
    }

    fn with_visit<T>(self, f: impl FnOnce(&Visit) -> T) -> Option<T> {
        let scope = self.session.profile_scope.get()?;
        self.visit
            .with(|visit| visit.as_ref().filter(|v| v.scope == scope).map(f))
    }

    pub(super) fn ready(self, scope: &str) -> bool {
        self.with_visit(|visit| visit.scope == scope && visit.confirmed.is_some()) == Some(true)
    }

    pub(super) fn driver(self) -> Option<Driver> {
        untrack(move || self.with_visit(|visit| visit.confirmed.as_ref().map(|c| c.driver.clone())))
            .flatten()
    }

    pub(super) fn failed(self) -> bool {
        self.with_visit(|visit| visit.failed) == Some(true)
    }

    fn pending(self) -> bool {
        self.with_visit(|visit| visit.pending).unwrap_or(true)
    }

    pub(super) fn retry_state(self) -> ActionState {
        if self.pending() {
            ActionState::Disabled { reason: None }
        } else {
            ActionState::Enabled
        }
    }

    pub(super) fn retry(self) {
        self.revision.update(|revision| *revision += 1);
    }
}

#[component]
pub(in super::super) fn OwnProfileLink() -> impl IntoView {
    let read = ProfileRead::current();
    let href = Memo::new(move |_| {
        read.with_visit(|visit| visit.confirmed.as_ref()?.href.clone())
            .flatten()
    });
    let saved_href = Memo::new(move |_| {
        read.with_visit(|visit| visit.confirmed.as_ref()?.saved_href.clone())
            .flatten()
    });
    view! {
        <div id="account-profile-address" class="contents" aria-busy=move || read.pending().to_string()>
            <Show when=move || saved_href.with(Option::is_some)>
                <Link attr:id="saved-profile-link" attr:data-profile-return="true"
                    attr:class="vk-account-link" variant=LinkVariant::Standalone
                    href=Signal::derive(move || saved_href.get().unwrap_or_default())>
                    <Icon name=IconName::BookmarkBorder />
                    "Đã lưu"
                </Link>
            </Show>
            <Show when=move || href.with(Option::is_some)>
                <Link attr:id="view-profile-link" attr:data-profile-return="true"
                    attr:class="vk-account-link vk-account-link--primary"
                    variant=LinkVariant::Standalone href=Signal::derive(move || href.get().unwrap_or_default())>
                    <Icon name=IconName::PersonOutline />
                    "Xem hồ sơ"
                </Link>
            </Show>
            <Show when=move || read.failed()>
                <div class="vk-account-profile-note flex flex-wrap items-center gap-vk-2">
                    <p role="status" class="m-0">"Chưa tải được địa chỉ tác giả."</p>
                    <RetryProfileRead id=ACCOUNT_RETRY read variant=ButtonVariant::Text />
                </div>
            </Show>
        </div>
    }
}

#[component]
pub(super) fn RetryProfileRead(
    #[prop(default = EDIT_RETRY)] id: &'static str,
    read: ProfileRead,
    #[prop(default = ButtonVariant::Tonal)] variant: ButtonVariant,
) -> impl IntoView {
    view! {
        <Button id leading=IconName::Refresh variant
            state=Signal::derive(move || read.retry_state())
            on_press=move |_| read.retry()>"Thử lại"</Button>
    }
}
