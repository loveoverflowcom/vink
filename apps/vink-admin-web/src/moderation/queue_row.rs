//! One flat row of a moderation queue, shared by the three sources. The whole row is a link:
//! time and who holds the item, title, excerpt, then the person and the review facts.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{Avatar, AvatarKind, AvatarSize, ImageState};

#[component]
pub fn QueueRow(
    /// `case:…`, `comment:…` or `appeal:…`.
    item: String,
    link_id: String,
    href: String,
    created_at: String,
    title: String,
    #[prop(optional_no_strip)] excerpt: Option<String>,
    #[prop(into)] on_open: Callback<()>,
    /// End of the first line: who holds the item. Empty when nobody does.
    #[prop(optional, into)]
    hold: ViewFn,
    children: Children,
) -> impl IntoView {
    view! {
        <li class="vk-admin-queue__item" data-mod-item=item>
            <a id=link_id class="vk-admin-work-card" href=href on:click=move |_| on_open.run(())>
                <span class="vk-admin-work-card__top">
                    <Timestamp instant=created_at mode=TimeMode::Absolute />
                    {hold.run()}
                </span>
                <span class="vk-admin-work-card__title">{title}</span>
                {excerpt.map(|text| view! {
                    <span class="vk-admin-work-card__excerpt">{text}</span>
                })}
                <span class="vk-admin-work-card__foot">{children()}</span>
            </a>
        </li>
    }
}

/// Picture and pen name at the start of the last line. `children` is the Bot label.
#[component]
pub fn QueueAuthor(
    name: String,
    #[prop(optional_no_strip)] identity_key: Option<String>,
    #[prop(optional)] image: ImageState,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    let picture = name.clone();
    view! {
        <span class="vk-admin-work-card__author">
            {match identity_key {
                Some(key) => view! {
                    <Avatar name=picture identity_key=key image size=AvatarSize::Small
                        kind=AvatarKind::Account decorative=true />
                }.into_any(),
                None => view! {
                    <Avatar name=picture image size=AvatarSize::Small
                        kind=AvatarKind::Account decorative=true />
                }.into_any(),
            }}
            <span class="vk-admin-work-card__name">{name}</span>
            {children.map(|children| children())}
        </span>
    }
}
