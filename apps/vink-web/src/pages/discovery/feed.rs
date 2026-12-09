//! The account-scoped results region of Khám phá.
use leptos::prelude::*;
use leptos_meta::{Link, Meta, Title};
use vink_ui::{Heading, HeadingLevel};

#[cfg(feature = "browser")]
use crate::account::Session;

#[cfg(feature = "browser")]
mod browser;
#[cfg(feature = "browser")]
pub(super) use browser::ReturnScope;

/// Mounted only for a member (#704): guests, missing pen names and suspended sessions get the
/// public Tất cả instead, so this region has no sign-in invitation of its own.
#[component]
pub(super) fn FollowingFeed(context: crate::discovery::ExploreContext) -> impl IntoView {
    let stream = NodeRef::<leptos::html::Section>::new();
    #[cfg(feature = "browser")]
    let session = Session::current();
    #[cfg(feature = "browser")]
    let restore = RwSignal::new(None::<super::super::ExploreRestore>);
    #[cfg(feature = "browser")]
    let return_completed = RwSignal::new(false);
    #[cfg(feature = "browser")]
    {
        use super::super::ExploreRestore;

        let ready = Signal::derive(move || {
            if return_completed.get() {
                return None;
            }
            let scope = session.profile_scope.get()?;
            restore.get().filter(|permit| match permit {
                ExploreRestore::Feed { ticket, .. } => ticket.scope == scope,
                _ => false,
            })
        });
        super::super::restore_explore_position(
            stream,
            ready,
            Some(("following-feed-heading", return_completed)),
        );
    }

    view! {
        <Title text="Đang theo dõi — Vink" />
        <Meta name="robots" content="noindex" />
        <Link rel="canonical" href=crate::canonical_url(crate::discovery::ExploreMode::FOLLOWING_HREF) />
        <section node_ref=stream id="community-stream" aria-labelledby="following-feed-heading" tabindex="-1">
            <Heading id="following-feed-heading" level=HeadingLevel::H2 role=vink_ui::TypeRole::Title attr:tabindex="-1">"Đang theo dõi"</Heading>
            {
                #[cfg(feature = "browser")]
                {
                    // While the member's session is rechecked the region keeps no rows.
                    view! {
                        <Show when=move || session.profile_scope.with(Option::is_none)>
                            <crate::ui::PendingRead label="Đang kiểm tra phiên…" attr:data-feed-state="checking" />
                        </Show>
                        <For each=move || session.profile_scope.get().into_iter()
                            key=Clone::clone
                            children=move |scope| view! {
                                <browser::ActiveFeed scope context=context.clone() restore return_completed />
                            } />
                    }.into_any()
                }
                #[cfg(not(feature = "browser"))]
                {
                    let _ = context;
                }
            }
        </section>
    }
}
