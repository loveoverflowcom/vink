//! The legacy URL reveals nothing until the canonical owner has been verified.
use leptos::prelude::*;
use leptos_router::hooks::use_params_map;

#[cfg(feature = "browser")]
mod browser;

#[component]
pub(crate) fn SavedProfile() -> impl IntoView {
    let params = use_params_map();
    view! {
        <For each=move || [params.read().get("author").unwrap_or_default()]
            key=Clone::clone
            children=|segment| view! { <SavedRoute segment /> }
        />
    }
}

#[component]
fn SavedRoute(segment: String) -> impl IntoView {
    let status = super::ResponseStatus::capture();
    status.set_private_headers();
    status.set(404);
    #[cfg(feature = "browser")]
    let owner = browser::route_owner(segment);
    #[cfg(not(feature = "browser"))]
    let _ = segment;
    #[cfg(feature = "browser")]
    {
        let navigate = leptos_router::hooks::use_navigate();
        Effect::new(move |_| {
            if owner.get().is_some() {
                navigate(
                    crate::account::SAVED_HREF,
                    leptos_router::NavigateOptions {
                        replace: true,
                        ..Default::default()
                    },
                );
            }
        });
    }
    view! {
        <leptos_meta::Meta name="robots" content=crate::routes::PRIVATE_ROBOTS_CONTENT />
        <crate::ui::empty_state::NotFoundContent />
    }
}

#[component]
pub(crate) fn Library(full: bool) -> impl IntoView {
    #[cfg(feature = "browser")]
    {
        let session = crate::account::Session::current();
        // A live login may outlast access to the library. Fence all private rows
        // immediately, then wait for an explicit retry if login confirms the same actor.
        let refused = RwSignal::new(None);
        let actor = move || {
            session
                .principal
                .get()
                .map(|id| (id, session.cookie_epoch().get()))
        };
        let blocked = Memo::new(move |_| refused.get().is_some_and(|key| Some(key) == actor()));
        let on_denied = Callback::new(move |()| {
            refused.set(untrack(actor));
            session.fence_profile();
        });
        view! {
            <Show when=move || blocked.get() && session.profile_scope.with(Option::is_some)>
                <div>
                    <p role="alert">"Chưa xác nhận được quyền truy cập danh sách của bạn."</p>
                    <vink_ui::Button id="library-retry" variant=vink_ui::ButtonVariant::Tonal
                        leading=vink_ui::IconName::Refresh on_press=move |_| refused.set(None)>"Thử lại"</vink_ui::Button>
                </div>
            </Show>
            <For each=move || session.profile_scope.get().zip(session.principal.get()).filter(|_| !blocked.get())
                key=Clone::clone children=move |(scope,principal)| {
                    let owner = browser::VerifiedOwner {scope,principal};
                    if full {
                        view! { <browser::SavedList owner on_denied /> }.into_any()
                    } else {
                        view! { <browser::Preview owner on_denied /> }.into_any()
                    }
                }
            />
        }
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = full;
    }
}

/// One attempt per mounted, verified publication. A guest visit never becomes
/// a member read after login, and background tabs wait for visibility.
#[cfg(feature = "browser")]
pub(super) fn record_visit(
    shown: RwSignal<crate::contract::Publication>,
    eligible: RwSignal<bool>,
    cached: Signal<bool>,
    failed: Signal<bool>,
) {
    use crate::{account::Session, session::Standing, work_view};
    let Some(session) = use_context::<Session>() else {
        return;
    };
    let epoch = session.cookie_epoch().get_untracked();
    let done = StoredValue::new(false);
    let wake = RwSignal::new(0u64);
    crate::read_events::observe(move || wake.update(|v| *v += 1));
    Effect::new(move |_| {
        wake.track();
        if done.get_value() {
            return;
        }
        if !eligible.get() || failed.get() || session.cookie_epoch().get() != epoch {
            done.set_value(true);
            return;
        }
        match session.standing.get() {
            Standing::Unknown => return,
            Standing::Active(_) => (),
            _ => {
                done.set_value(true);
                return;
            }
        }
        if session.checking()
            || session.profile_scope.get().is_none()
            || cached.get()
            || !work_view::visible_foreground()
        {
            return;
        }
        let Some(principal) = session.principal.get() else {
            return;
        };
        let Some(event_id) = work_view::mint_browser_uuid_v7() else {
            return;
        };
        let work_id = shown.with_untracked(|p| p.work_id.clone());
        done.set_value(true);
        leptos::task::spawn_local(async move {
            let _ = crate::api::record_read(
                &principal,
                crate::contract::RecordRead { work_id, event_id },
            )
            .await;
        });
    });
}
