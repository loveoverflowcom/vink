//! The URL selects the list. Only a verified owner can enter the saved view.
use leptos::prelude::*;
use leptos_router::hooks::use_url;

#[cfg(feature = "browser")]
mod browser;

#[derive(Clone, Copy)]
pub(super) struct ProfileMode {
    pub saved: Memo<bool>,
    #[cfg(feature = "browser")]
    owner: Memo<Option<browser::VerifiedOwner>>,
}

impl ProfileMode {
    pub fn new(handle: &str) -> Self {
        let url = use_url();
        let saved = Memo::new(move |_| {
            url.with(|url| url.path().trim_end_matches('/').ends_with("/da-luu"))
        });
        #[cfg(not(feature = "browser"))]
        let _ = handle;
        Self {
            saved,
            #[cfg(feature = "browser")]
            owner: browser::route_owner(handle, saved),
        }
    }

    #[cfg(test)]
    pub fn public() -> Self {
        Self {
            saved: Memo::new(|_| false),
            #[cfg(feature = "browser")]
            owner: Memo::new(|_| None),
        }
    }

    pub fn is_owner(self) -> bool {
        #[cfg(feature = "browser")]
        return self.owner.with(Option::is_some);
        #[cfg(not(feature = "browser"))]
        false
    }
}

#[component]
pub(super) fn ProfileSlot(mode: ProfileMode) -> impl IntoView {
    view! {
        <div id="profile-view-slot" class="vk-profile-view-slot">
            <h2 id="author-works-heading" class="vk-profile-section__heading" tabindex="-1"
                hidden=move || mode.saved.get()
                class:vk-ui-visually-hidden=move || mode.is_owner()>"Tác phẩm"</h2>
            {move || -> Option<AnyView> {
                #[cfg(feature = "browser")]
                {
                    mode.owner.with(|verified| verified.as_ref().map(|owner| view! {
                        <browser::Modes handle=owner.profile.handle.clone() saved=mode.saved />
                    }.into_any()))
                }
                #[cfg(not(feature = "browser"))]
                { None }
            }}
        </div>
    }
}

#[component]
pub(super) fn SavedPanel(mode: ProfileMode) -> impl IntoView {
    move || -> Option<AnyView> {
        if !mode.saved.get() {
            return None;
        }
        #[cfg(feature = "browser")]
        return mode
            .owner
            .get()
            .map(|owner| view! { <browser::SavedList owner /> }.into_any());
        #[cfg(not(feature = "browser"))]
        None
    }
}
