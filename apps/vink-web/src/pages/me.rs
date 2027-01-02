use leptos::prelude::*;
use leptos_meta::{Meta, Title};

use crate::account::{
    AccountDeletionPage, AccountHub, AccountManagementPage, LibraryPage, account_deletion_available,
};
use crate::routes::{PRIVATE_ROBOTS_CONTENT, me_next};
#[cfg(feature = "browser")]
use crate::session::Standing;

#[component]
pub fn Me() -> impl IntoView {
    super::ResponseStatus::capture().set_private_headers();
    // ParamsMap unescapes values already decoded by URLSearchParams. Read raw search instead.
    let search = leptos_router::hooks::use_location().search;
    let next = Memo::new(move |_| search.with(|raw| me_next(raw)));
    let session = crate::account::Session::current();
    let feed_enabled = crate::api::following_feed_enabled();
    #[cfg(feature = "browser")]
    {
        let navigation = crate::navigation::use_navigation_guard();
        // Direct Google callbacks arrive signed in. For a callback requiring email proof,
        // only a successful Google confirmation can request the same automatic return.
        // Both paths still wait for the current session and a confirmed profile.
        let return_after_auth = StoredValue::new(search.with_untracked(|raw| {
            crate::routes::single_query_param(raw, "google").as_deref() == Some("ok")
        }));
        provide_context(crate::account::ReturnAfterAuth(return_after_auth));
        Effect::new(move |_| {
            if matches!(
                session.standing.get(),
                Standing::Active(_) | Standing::NeedsPrincipal | Standing::Suspended
            ) {
                // Before any navigation: Back must not find a finished attempt in the address.
                crate::account::strip_google_query();
            }
            let next = next.get().filter(|target| {
                feed_enabled || target != crate::discovery::ExploreMode::FOLLOWING_HREF
            });
            let Some(next) = next else {
                return_after_auth.set_value(false);
                return;
            };
            // Native sign-in offers Following as an explicit link (#704). Completing
            // a pen name must preserve the choice made by the sign-in flow.
            let following = next == crate::discovery::ExploreMode::FOLLOWING_HREF;
            match session.standing.get() {
                Standing::Anonymous => return_after_auth.set_value(!following),
                Standing::NeedsPrincipal if !following => return_after_auth.set_value(true),
                _ => {}
            }
            if session.profile_scope.with(Option::is_some)
                && !session.checking()
                && return_after_auth.get_value()
            {
                // An already-active visit (including Back) can stay on Tài khoản.
                return_after_auth.set_value(false);
                // The writing gate and its sign-in form occupy one transient
                // history entry. Back from the empty editor returns to the reader.
                let writing = next.split('?').next() == Some(crate::routes::DESK_NEW_PATH);
                navigation.navigate_with(
                    &next,
                    leptos_router::NavigateOptions {
                        replace: writing,
                        ..Default::default()
                    },
                );
            }
        });
    }
    let return_href = Memo::new(move |_| {
        next.get().and_then(|raw| {
            if feed_enabled && raw == crate::discovery::ExploreMode::FOLLOWING_HREF {
                Some((raw, "Quay lại Đang theo dõi"))
            } else {
                crate::follow_state::safe_profile_return(&raw)
                    .map(|href| (href, "Quay lại trang tác giả"))
            }
        })
    });
    view! {
        <Title text="Tài khoản — Vink" />
        <Meta name="robots" content=PRIVATE_ROBOTS_CONTENT />
        <section id="me" class="vk-me grid gap-vk-6" aria-labelledby="me-title">
            <AccountHub>
                {move || return_href.with(|target| {
                    target.as_ref().filter(|(_, label)| *label == "Quay lại trang tác giả").map(|_| {
                        let message = if crate::api::sign_in_open() {
                            "Bật JavaScript để đăng nhập."
                        } else {
                            crate::account::SIGN_IN_CLOSED_MESSAGE
                        };
                        view! { <noscript>{message}</noscript> }
                    })
                })}
                {move || (session.profile_scope.get().is_some())
                    .then(|| return_href.get())
                    .flatten()
                    .map(|(href, label)| view! {
                        <vink_ui::Link
                            variant=vink_ui::LinkVariant::Standalone
                            attr:id="me-return-link"
                            href=href>
                            {label}
                        </vink_ui::Link>
                    })}
            </AccountHub>
        </section>
    }
}

#[component]
pub fn SavedPage() -> impl IntoView {
    super::ResponseStatus::capture().set_private_headers();
    view! {
        <Title text="Đã lưu — Vink" />
        <Meta name="robots" content=PRIVATE_ROBOTS_CONTENT />
        <section id="me" class="vk-me grid gap-vk-6" aria-labelledby="saved-heading">
            <LibraryPage saved=true />
        </section>
    }
}

#[component]
pub fn SettingsPage() -> impl IntoView {
    super::ResponseStatus::capture().set_private_headers();
    view! {
        <Title text="Cài đặt — Vink" />
        <Meta name="robots" content=PRIVATE_ROBOTS_CONTENT />
        <section id="me" class="vk-me grid gap-vk-6" aria-labelledby="account-settings-title">
            <LibraryPage saved=false />
        </section>
    }
}

#[component]
pub fn AccountManagementRoute() -> impl IntoView {
    super::ResponseStatus::capture().set_private_headers();
    if !account_deletion_available() {
        return view! { <Me /> }.into_any();
    }
    view! {
        <Title text="Quản lý tài khoản — Vink" />
        <Meta name="robots" content=PRIVATE_ROBOTS_CONTENT />
        <section id="me" class="vk-me grid gap-vk-6" aria-labelledby="account-management-title">
            <AccountManagementPage />
        </section>
    }
    .into_any()
}

#[component]
pub fn AccountDeletionRoute() -> impl IntoView {
    super::ResponseStatus::capture().set_private_headers();
    if !account_deletion_available() {
        return view! { <Me /> }.into_any();
    }
    view! {
        <Title text="Quản lý xóa tài khoản — Vink" />
        <Meta name="robots" content=PRIVATE_ROBOTS_CONTENT />
        <section id="me" class="vk-me grid gap-vk-6" aria-labelledby="account-deletion-title">
            <AccountDeletionPage />
        </section>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use crate::routes::resolve_static_redirect;

    #[test]
    fn legacy_account_modes_redirect_directly_to_canonical_routes() {
        assert_eq!(
            resolve_static_redirect("/toi", "quan-ly=xoa").as_deref(),
            Some("/settings/account/delete")
        );
        assert_eq!(
            resolve_static_redirect("/toi", "quan-ly=tai-khoan").as_deref(),
            Some("/settings/account")
        );
        assert_eq!(
            resolve_static_redirect("/toi", "quan-ly=cai-dat").as_deref(),
            Some("/settings")
        );
        assert_eq!(
            resolve_static_redirect("/toi", "quan-ly=da-luu").as_deref(),
            Some("/me/saved")
        );
        for query in [
            "",
            "quan-ly=",
            "quan-ly=XOA",
            "quan-ly=tai+khoan",
            "quan-ly=bao-mat",
        ] {
            assert_eq!(
                resolve_static_redirect("/toi", query).as_deref(),
                Some("/me"),
                "{query}"
            );
        }
    }
}
