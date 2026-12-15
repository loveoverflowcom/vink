use leptos::prelude::*;
use leptos_meta::{Meta, Title};

use crate::account::{
    AccountDeletionPage, AccountHub, AccountManagementPage, account_deletion_available,
};
#[cfg(feature = "browser")]
use crate::session::Standing;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Hub,
    Saved,
    Settings,
    Management,
    Deletion,
}

#[cfg(feature = "browser")]
pub(super) fn profile_hub(value: Option<&str>) -> bool {
    Mode::parse(value, account_deletion_available()) == Mode::Hub
}

impl Mode {
    fn parse(value: Option<&str>, real_account: bool) -> Self {
        match value {
            Some("da-luu") => Self::Saved,
            Some("cai-dat") => Self::Settings,
            _ if !real_account => Self::Hub,
            Some("xoa") => Self::Deletion,
            Some("tai-khoan") => Self::Management,
            _ => Self::Hub,
        }
    }
}

#[component]
pub fn Me() -> impl IntoView {
    let query = leptos_router::hooks::use_query_map();
    let session = crate::account::Session::current();
    // `quan-ly` selects one real-account mode of Tôi; any other value is the ordinary hub.
    let mode = Memo::new(move |_| {
        query.with(|query| Mode::parse(query.get_str("quan-ly"), account_deletion_available()))
    });
    let managing = Memo::new(move |_| mode.get() != Mode::Hub);
    let feed_enabled = crate::api::following_feed_enabled();
    #[cfg(feature = "browser")]
    {
        let navigation = crate::navigation::use_navigation_guard();
        let return_after_auth = StoredValue::new(false);
        Effect::new(move |_| {
            if managing.get() {
                return_after_auth.set_value(false);
                return;
            }
            let next = query.with(|query| {
                query.get_str("next").and_then(|next| {
                    super::desk_review::desk_return_href(next)
                        .or_else(|| super::submitted_revision::submitted_return_href(next))
                        .or_else(|| crate::follow_state::safe_profile_return(next))
                })
            });
            let Some(next) = next else {
                return_after_auth.set_value(false);
                return;
            };
            if matches!(
                session.standing.get(),
                Standing::Anonymous | Standing::NeedsPrincipal
            ) {
                return_after_auth.set_value(true);
            }
            if session.profile_scope.with(Option::is_some)
                && !session.checking()
                && return_after_auth.get_value()
            {
                // An already-active visit (including Back) can stay on Tôi.
                return_after_auth.set_value(false);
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
        <Title text=move || match mode.get() {
            Mode::Deletion => "Quản lý xóa tài khoản — Vink",
            Mode::Management => "Quản lý tài khoản — Vink",
            Mode::Hub => "Tài khoản — Vink",
            Mode::Saved => "Đã lưu — Vink",
            Mode::Settings => "Cài đặt — Vink",
        } />
        <Meta name="robots" content="noindex" />
        <section id="me" class="vk-me grid gap-vk-6" aria-labelledby=move || match mode.get() {
            Mode::Hub => "me-title",
            Mode::Saved => "saved-heading",
            Mode::Settings => "account-settings-title",
            Mode::Management => "account-management-title",
            Mode::Deletion => "account-deletion-title",
        }>
            <Show when=move || managing.get() fallback=move || view! {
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
            }>
                {move || match mode.get() {
                    Mode::Saved => view! { <crate::account::LibraryPage saved=true /> }.into_any(),
                    Mode::Settings => view! { <crate::account::LibraryPage saved=false /> }.into_any(),
                    Mode::Management => view! { <AccountManagementPage /> }.into_any(),
                    _ => view! { <AccountDeletionPage /> }.into_any(),
                }}
            </Show>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::Mode;

    #[test]
    fn account_modes_keep_the_legacy_deletion_link_and_ignore_unknown_values() {
        assert_eq!(Mode::parse(Some("xoa"), true), Mode::Deletion);
        assert_eq!(Mode::parse(Some("tai-khoan"), true), Mode::Management);
        for real in [true, false] {
            assert_eq!(Mode::parse(Some("cai-dat"), real), Mode::Settings);
            assert_eq!(Mode::parse(Some("da-luu"), real), Mode::Saved);
        }
        for value in [
            None,
            Some(""),
            Some("XOA"),
            Some("tai khoan"),
            Some("bao-mat"),
        ] {
            assert_eq!(Mode::parse(value, true), Mode::Hub);
        }
        // The local identity fixture is not a real account: no management or deletion mode.
        assert_eq!(Mode::parse(Some("xoa"), false), Mode::Hub);
        assert_eq!(Mode::parse(Some("tai-khoan"), false), Mode::Hub);
    }
}
