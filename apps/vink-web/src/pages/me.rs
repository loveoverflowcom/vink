use leptos::prelude::*;
use leptos_meta::{Meta, Title};

use crate::account::{
    AccountDeletionPage, AccountHub, AccountManagementPage, LibraryPage, account_deletion_available,
};
use crate::routes::PRIVATE_ROBOTS_CONTENT;
#[cfg(feature = "browser")]
use crate::routes::safe_internal_next;
#[cfg(feature = "browser")]
use crate::session::Standing;

#[component]
pub fn Me() -> impl IntoView {
    super::ResponseStatus::capture().set_private_headers();
    let query = leptos_router::hooks::use_query_map();
    let session = crate::account::Session::current();
    let feed_enabled = crate::api::following_feed_enabled();
    #[cfg(feature = "browser")]
    {
        let navigation = crate::navigation::use_navigation_guard();
        let return_after_auth = StoredValue::new(false);
        let google_ok_consumed = StoredValue::new(false);
        Effect::new(move |_| {
            let (next, google_ok) = query.with(|query| {
                let next = query.get_str("next").and_then(|next| {
                    safe_internal_next(next).filter(|target| {
                        feed_enabled || target != crate::discovery::ExploreMode::FOLLOWING_HREF
                    })
                });
                let google_ok = query.get_str("google") == Some("ok");
                (next, google_ok)
            });
            let Some(next) = next else {
                return_after_auth.set_value(false);
                if google_ok
                    && !google_ok_consumed.get_value()
                    && session.profile_scope.with(Option::is_some)
                    && !session.checking()
                {
                    google_ok_consumed.set_value(true);
                    crate::account::strip_google_query();
                }
                return;
            };
            if matches!(
                session.standing.get(),
                Standing::Anonymous | Standing::NeedsPrincipal
            ) {
                return_after_auth.set_value(true);
            }
            // Never trust `?google=ok`: redirect only after the server confirms an active session
            // with profile scope. Returning Google users land straight on Active without seeing
            // Anonymous first.
            let should_return = return_after_auth.get_value()
                || (google_ok && !google_ok_consumed.get_value());
            if session.profile_scope.with(Option::is_some) && !session.checking() && should_return
            {
                return_after_auth.set_value(false);
                if google_ok {
                    google_ok_consumed.set_value(true);
                    crate::account::strip_google_query();
                }
                navigation.navigate(&next);
            }
        });
    }
    let return_href = Memo::new(move |_| {
        query.read().get("next").and_then(|raw| {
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
