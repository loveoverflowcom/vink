//! Own fields are hydrated into a single session generation; the public route is actor-free.
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use vink_ui::{BackLink, Heading, HeadingLevel, Link, TypeRole};

use crate::account::Session;

pub(crate) const EDIT_PATH: &str = "/toi/chinh-ho-so";
pub(crate) const PRIVACY_PATH: &str = "/toi/quyen-rieng-tu";
#[cfg(any(feature = "browser", test))]
pub(crate) const LEGACY_PRIVACY_HREF: &str = "/toi/chinh-ho-so#quyen-rieng-tu";
const HANDLE_PATH: &str = "/toi/chinh-ho-so#dia-chi-tac-gia";

/// The old private address only redirects. No profile or Handle request is made here.
#[component]
pub(crate) fn LegacyHandle() -> impl IntoView {
    let status = super::ResponseStatus::capture();
    status.set_no_store();
    status.redirect(HANDLE_PATH);
    #[cfg(feature = "browser")]
    {
        let navigate = leptos_router::hooks::use_navigate();
        Effect::new(move |_| {
            navigate(
                HANDLE_PATH,
                leptos_router::NavigateOptions {
                    replace: true,
                    ..Default::default()
                },
            );
        });
    }
    view! { <Link href=HANDLE_PATH>"Chỉnh địa chỉ tác giả trong hồ sơ"</Link> }
}

#[component]
pub(crate) fn ProfileActions() -> impl IntoView {
    view! {
        <div class="flex flex-wrap items-center gap-vk-2 min-w-0">
            <Link attr:id="edit-profile-link" attr:data-profile-return="true"
                attr:class="vk-account-link" variant=vink_ui::LinkVariant::Standalone href=EDIT_PATH>
                <vink_ui::Icon name=vink_ui::IconName::EditOutline />
                "Chỉnh hồ sơ"
            </Link>
            <OwnProfileLink />
            <Link attr:id="settings-link" attr:data-profile-return="true"
                attr:class="vk-account-link" variant=vink_ui::LinkVariant::Standalone href=crate::account::SETTINGS_HREF>
                <span aria-hidden="true">"⚙︎"</span>"Cài đặt"
            </Link>
        </div>
    }
}

#[component]
fn OwnProfileLink() -> impl IntoView {
    #[cfg(feature = "browser")]
    return view! { <browser::OwnProfileLink /> };
    #[cfg(not(feature = "browser"))]
    ()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProfilePage {
    Edit,
    Privacy,
}

#[component]
pub(crate) fn EditProfile() -> impl IntoView {
    view! { <PrivateProfilePage page=ProfilePage::Edit /> }
}

#[component]
pub(crate) fn ProfilePrivacy() -> impl IntoView {
    view! { <PrivateProfilePage page=ProfilePage::Privacy /> }
}

#[component]
fn PrivateProfilePage(page: ProfilePage) -> impl IntoView {
    let session = Session::current();
    super::ResponseStatus::capture().set_no_store();
    let (title, document_title, heading, back, back_id) = match page {
        ProfilePage::Edit => (
            "Chỉnh hồ sơ",
            "Chỉnh hồ sơ · Vink",
            "edit-profile-heading",
            "/toi#edit-profile-link",
            "profile-back",
        ),
        ProfilePage::Privacy => (
            "Quyền riêng tư",
            "Quyền riêng tư · Vink",
            "privacy-heading",
            "/toi?quan-ly=cai-dat#profile-privacy-link",
            "privacy-back",
        ),
    };

    view! {
        <Title text=document_title />
        <Meta name="robots" content="noindex" />
        <section class="vk-me vk-profile-edit grid w-full [max-inline-size:var(--vk-measure)] min-w-0 gap-vk-6" aria-labelledby=heading>
            <header class="grid min-w-0 justify-items-start gap-vk-3">
                <BackLink href=back label=if page == ProfilePage::Privacy { "Cài đặt" } else { "Tài khoản" } attr:id=back_id attr:data-profile-return="true" />
                <Heading id=heading level=HeadingLevel::H1 role=TypeRole::Title
                    class:wrap-anywhere=true attr:tabindex="-1">
                    {title}
                </Heading>
            </header>
            <div class="grid min-w-0 gap-vk-3">
                <For each={move || session.profile_scope.get()}
                    key=Clone::clone
                    children=move |scope| view! { <OwnProfileHost scope page /> }
                />
                <Show when=move || session.profile_scope.get().is_none()>
                    {move || if session.checking() || matches!(session.standing.get(), crate::session::Standing::Unknown) {
                        view! { <crate::ui::PendingRead label="Đang kiểm tra phiên…" /> }.into_any()
                    } else if session.standing.get() == crate::session::Standing::Unavailable {
                        view! {
                            <p role="status">"Chưa kiểm tra được phiên."</p>
                            <vink_ui::Button variant=vink_ui::ButtonVariant::Tonal on_press=move |_| session.refresh()>
                                "Kiểm tra lại"
                            </vink_ui::Button>
                        }.into_any()
                    } else {
                        view! { <p><Link href="/toi">"Mở Tài khoản"</Link></p> }.into_any()
                    }}
                </Show>
            </div>
        </section>
    }
}

#[component]
fn OwnProfileHost(scope: String, page: ProfilePage) -> impl IntoView {
    #[cfg(feature = "browser")]
    return view! { <browser::OwnProfileHost scope page /> };
    // SSR renders nothing here: the own overlay is fetched no-store after hydration.
    #[cfg(not(feature = "browser"))]
    let _ = (scope, page);
}

#[cfg(feature = "browser")]
const CHANNEL: &str = "vink-profile-changes";

#[cfg(feature = "browser")]
pub(crate) fn observe_changes(on_change: impl Fn() + 'static) {
    use send_wrapper::SendWrapper;
    use wasm_bindgen::{JsCast, closure::Closure};

    if let Ok(channel) = web_sys::BroadcastChannel::new(CHANNEL) {
        let owner = Owner::current().map(|owner| owner.downgrade());
        let listener = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |_| {
            if let Some(owner) = owner.as_ref().and_then(|owner| owner.upgrade()) {
                owner.with(&on_change);
            }
        });
        channel.set_onmessage(Some(listener.as_ref().unchecked_ref()));
        let connection = SendWrapper::new((channel, listener));
        on_cleanup(move || {
            connection.0.set_onmessage(None);
            connection.0.close();
        });
    }
}

#[cfg(feature = "browser")]
pub(crate) mod browser;
#[cfg(feature = "browser")]
pub(crate) mod privacy;

#[cfg(any(feature = "browser", test))]
mod inline;
