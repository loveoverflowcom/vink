use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use vink_ui::BackLink;

use crate::account::Session;

#[cfg(feature = "browser")]
mod browser;

#[component]
pub fn DeskCollections() -> AnyView {
    super::super::ResponseStatus::capture().set_no_store();
    let session = Session::current();
    view! {
        <Title text="Bộ sưu tập · Bàn viết — Vink" />
        <Meta name="robots" content="noindex" />
        <section class="vk-collections vk-collections--desk" aria-label="Bộ sưu tập của bạn">
            <Show when=move || session.profile_scope.with(Option::is_none)>
                <DeskBack />
                <WorkspaceTitle />
                <super::super::desk::DeskSession session />
                <noscript><p>"Bộ sưu tập riêng cần JavaScript."</p></noscript>
            </Show>
            <For each=move || session.profile_scope.get() key=Clone::clone
                children=move |scope| private_workspace(session, scope) />
        </section>
    }
    .into_any()
}

#[component]
fn WorkspaceTitle() -> impl IntoView {
    view! { <h1 id="desk-collections-title" class="vk-ui-heading vk-ui-type-page-title" tabindex="-1">"Bộ sưu tập"</h1> }
}

#[component]
fn DeskBack() -> impl IntoView {
    view! { <BackLink href="/ban-viet" label="Bàn viết" show_destination=true /> }
}

fn private_workspace(_session: Session, _scope: String) -> impl IntoView {
    #[cfg(feature = "browser")]
    return view! { <browser::Workspace session=_session scope=_scope /> };

    #[cfg(not(feature = "browser"))]
    view! { <DeskBack /><WorkspaceTitle /> }
}
