use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::{use_location, use_params_map, use_query_map};
use vink_ui::{Avatar, AvatarKind, AvatarSize, IconName, Link, LinkVariant};
#[cfg(feature = "browser")]
use vink_ui::{Button, ButtonVariant};

use crate::api::{LoadError, collections};
use crate::contract::collections::{Listing, PublicProjection, PublicRead, ReadingContext};
use crate::discovery::encode;
use crate::ui::empty_state::{EmptyState, NotFoundContent};

pub(crate) mod owner;

pub(super) const CURSOR: &str = "trang-bo-suu-tap";
const CANONICAL_CURSOR: &str = "collection-cursor";
const CONTEXT: &str = "bo-suu-tap";
const CANONICAL_CONTEXT: &str = "collection";
pub(super) const DESK_PATH: &str = crate::routes::DESK_COLLECTIONS_PATH;

#[component]
pub fn CollectionPage() -> AnyView {
    super::ResponseStatus::capture().set_no_store();
    let params = use_params_map();
    view! {
        <For each=move || vec![params.read().get("id").unwrap_or_default()] key=Clone::clone
            children=|id| view! { <PublicRegion read=PublicRead::Detail(id) /> } />
    }
    .into_any()
}

#[component]
pub(super) fn ProfileCollections(handle: String) -> AnyView {
    view! { <PublicRegion read=PublicRead::Author(handle) /> }.into_any()
}

#[component]
pub(super) fn ReaderCollections(work: String) -> AnyView {
    let query = use_query_map();
    view! {
        <For each=move || vec![query.with(|q| q.get(CANONICAL_CONTEXT).or_else(|| q.get(CONTEXT)))] key=Clone::clone
            children=move |selected| {
                view! { <PublicRegion read=PublicRead::Reader { work: work.clone(), selected } /> }
            } />
    }
    .into_any()
}

#[component]
fn PublicRegion(read: PublicRead) -> AnyView {
    let is_profile = matches!(read, PublicRead::Author(_));
    let is_detail = matches!(read, PublicRead::Detail(_));
    let is_reader = matches!(read, PublicRead::Reader { .. });
    let selected_reader = matches!(
        &read,
        PublicRead::Reader {
            selected: Some(_),
            ..
        }
    );
    let query = use_query_map();
    let generation = RwSignal::new(0_u64);
    let page = Memo::new(move |_| {
        (
            generation.get(),
            query.with(|query| query.get(CANONICAL_CURSOR).or_else(|| query.get(CURSOR))),
        )
    });
    let status = super::ResponseStatus::capture();
    let result = collections::resource(read.clone(), page);

    #[cfg(feature = "browser")]
    let (reader_snapshot, reader_replacement, reader_error, reader_wake) = {
        type ReaderSnapshot = Option<(collections::PageStamp, collections::CollectionResult)>;
        let reader_snapshot = StoredValue::<ReaderSnapshot>::new(None);
        let reader_replacement = RwSignal::<ReaderSnapshot>::new(None);
        let reader_error = RwSignal::<Option<collections::PageStamp>>::new(None);
        let busy = StoredValue::new(false);
        let owner = Owner::current().map(|owner| owner.downgrade());
        let reader_wake = Callback::new(move |()| {
            let requested = page.get_untracked();
            let key = collections::page_stamp(&requested);
            let Some((_, accepted)) = reader_snapshot
                .get_value()
                .filter(|(stamp, _)| *stamp == key)
            else {
                return;
            };
            if busy.get_value() {
                return;
            }
            let Some(owner) = owner.as_ref().and_then(|owner| owner.upgrade()) else {
                return;
            };
            busy.set_value(true);
            let read = read.clone();
            owner.with(|| {
                leptos::task::spawn_local_scoped_with_cancellation(async move {
                    let next = collections::refresh_reader(read, requested.1.as_deref()).await;
                    busy.try_set_value(false);
                    if page
                        .try_get_untracked()
                        .as_ref()
                        .map(collections::page_stamp)
                        != Some(key)
                    {
                        return;
                    }
                    let retain = accepted.is_ok() && matches!(&next, Err(LoadError::Unavailable));
                    if !retain
                        && reader_error.get_untracked() == Some(key)
                        && document().active_element().is_some_and(|element| {
                            element
                                .closest("#reader-collections-refresh-error")
                                .ok()
                                .flatten()
                                .is_some()
                        })
                    {
                        super::focus_recovery("feedback-heading");
                    }
                    reader_error.try_set(retain.then_some(key));
                    if !retain && next != accepted {
                        reader_replacement.try_set(Some((key, next)));
                    }
                });
            });
        });
        (
            reader_snapshot,
            reader_replacement,
            reader_error,
            reader_wake,
        )
    };
    #[cfg(not(feature = "browser"))]
    let _ = read;
    #[cfg(feature = "browser")]
    let settled = StoredValue::new(None);
    #[cfg(feature = "browser")]
    crate::read_events::observe(move || {
        // Resource reads register their loading task with the ambient Suspense, even
        // untracked. Use the stamp published by the Collections boundary so a wake
        // cannot detach the whole Reader while this secondary read refreshes.
        if crate::read_events::visible()
            && settled.get_value() == Some(collections::page_stamp(&page.get_untracked()))
        {
            if is_reader {
                reader_wake.run(());
            } else {
                generation.update(|stamp| *stamp += 1);
            }
        }
    });
    let retry = move |()| generation.update(|stamp| *stamp += 1);
    view! {
        <Suspense fallback=move || if is_reader { ().into_any() } else {
            view! { <crate::ui::PendingRead label="Đang tải bộ sưu tập…" shape=vink_ui::SkeletonShape::Card /> }.into_any()
        }>
        {move || {
            let Some((key, result)) = result.get() else {
                return ().into_any();
            };
            let requested = page.get();
            if key != collections::page_stamp(&requested) {
                return ().into_any();
            }
            #[cfg(feature = "browser")]
            settled.set_value(Some(key));
            #[cfg(feature = "browser")]
            let result = if is_reader {
                let result = reader_replacement.get()
                    .filter(|(stamp, _)| *stamp == key)
                    .map_or(result, |(_, updated)| updated);
                reader_snapshot.set_value(Some((key, result.clone())));
                result
            } else {
                result
            };
            let continued = requested.1.is_some();
            match result {
                Ok(PublicProjection::Detail(collection)) => {
                    status.set(200);
                    let count = collection.listing.readable_count;
                    let summary = collection.listing.summary;
                    let id = summary.collection_id;
                    let name = summary.name;
                    let items = collection.members.items;
                    let canonical = crate::canonical_url(&page_href(&format!("/bo-suu-tap/{id}"), "", requested.1.as_deref()));
                    let description = summary.description.clone().filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| format!("Bộ sưu tập {name} trên Vink."));
                    view! {
                        <Title text=format!("{name} · Vink") />
                        <super::PublicHead title=name.clone() description canonical />
                        <section class="vk-collections vk-collections--page" aria-labelledby="collection-title">
                            <header class="vk-collections__public-heading">
                            <div class="vk-collections__title-row">
                                <Avatar name=name.clone() identity_key=id.clone() size=AvatarSize::Medium
                                    kind=AvatarKind::Collection decorative=true />
                                <h1 id="collection-title" class="vk-ui-heading vk-ui-type-page-title">{name}</h1>
                            </div>
                            {summary.description.map(|text| view! { <p class="vk-collections__description">{text}</p> })}
                            <p class="vk-muted">{count_label(count)}</p>
                            </header>
                            {if items.is_empty() {
                                view! { <p><span data-nosnippet="">"Chưa có tác phẩm có thể đọc trong bộ này."</span></p> }.into_any()
                            } else {
                                view! { <ol class="vk-collections__items">
                                    {items.into_iter().map(|item| {
                                        let href = work_href(&item.work_id, Some(&id));
                                        view! { <li><Link href variant=LinkVariant::Standalone class:vk-collections__work-link=true>{item.title}</Link></li> }
                                    }).collect_view()}
                                </ol> }.into_any()
                            }}
                            <PublicPaging next=collection.members.next_cursor continued />
                        </section>
                    }.into_any()
                }
                Ok(PublicProjection::Context(context)) => view! { <ReaderSequence context /> }.into_any(),
                Ok(PublicProjection::List(page)) => {
                    if is_reader && page.items.is_empty() && !continued {
                        return ().into_any();
                    }
                    let heading = if is_reader { "Bộ sưu tập liên quan" } else { "Bộ sưu tập" };
                    view! {
                        <section class="vk-collections vk-collections--region"
                            class:vk-profile-section=is_profile aria-labelledby="collections-title">
                            <h2 id="collections-title" class="vk-ui-heading" class:vk-profile-section__heading=is_profile>{heading}</h2>
                            {if page.items.is_empty() && is_profile && !continued && page.next_cursor.is_none() {
                                view! {
                                    <EmptyState region=true icon=IconName::BookmarkBorder
                                        hook="vk-profile-empty" message="Chưa có bộ sưu tập công khai." />
                                }.into_any()
                            } else if page.items.is_empty() {
                                let message = if is_profile { "Trang này không còn bộ sưu tập." }
                                    else { "Chưa có bộ sưu tập công khai." };
                                view! { <p class="vk-muted">{message}</p> }.into_any()
                            } else {
                                view! { <ul class="vk-collections__items">
                                    {page.items.into_iter().map(|listing| view! { <ListingItem listing /> }).collect_view()}
                                </ul> }.into_any()
                            }}
                            <PublicPaging next=page.next_cursor continued />
                        </section>
                    }.into_any()
                }
                Err(LoadError::NotFound) if is_detail => {
                    status.set(404);
                    view! {
                        <Meta name="robots" content="noindex" />
                        <NotFoundContent />
                    }.into_any()
                }
                Err(LoadError::NotFound) if is_reader => ().into_any(),
                Err(error) => {
                    let restart = matches!(error, LoadError::Invalid(crate::api::InvalidRead::RestartCursor));
                    if is_detail {
                        status.set(if restart { 422 } else { 503 });
                    }
                    view! {
                        <section class="vk-collections vk-collections--region"
                            class:vk-profile-section=is_profile aria-label="Bộ sưu tập">
                            {if restart {
                                view! { <h2 id="collections-error" class="vk-ui-heading">"Danh sách đã thay đổi"</h2>
                                    <PublicPaging next=None continued=true /> }.into_any()
                            } else {
                                let label = if selected_reader { "Chưa tải được các bộ sưu tập liên quan" }
                                    else { "Không tải được bộ sưu tập" };
                                view! { <crate::ui::empty_state::ReadFailure message=label compact=!is_detail
                                    retry=Callback::new(retry) /> }.into_any()
                            }}
                        </section>
                    }.into_any()
                }
            }
        }}
        </Suspense>
        {move || {
            #[cfg(feature = "browser")]
            if is_reader && reader_error.get() == Some(collections::page_stamp(&page.get())) {
                return view! {
                    <div id="reader-collections-refresh-error">
                        <crate::ui::empty_state::ReadFailure message="Chưa làm mới được bộ sưu tập"
                            inline=true retry=reader_wake />
                    </div>
                }.into_any();
            }
            ().into_any()
        }}
    }.into_any()
}

#[component]
fn PublicPaging(next: Option<String>, continued: bool) -> AnyView {
    if !continued && next.is_none() {
        return ().into_any();
    }
    let location = use_location();
    let path = location.pathname.get_untracked();
    let search = location.search.get_untracked();
    view! {
        <nav class="vk-collections__actions" aria-label="Trang bộ sưu tập">
            {continued.then(|| view! {
                <Link variant=LinkVariant::Standalone href=page_href(&path, &search, None)>
                    "Về trang đầu"
                </Link>
            })}
            {next.map(|next| view! {
                <Link variant=LinkVariant::Standalone href=page_href(&path, &search, Some(&next))>
                    "Trang tiếp"
                </Link>
            })}
        </nav>
    }
    .into_any()
}

fn page_href(path: &str, search: &str, next: Option<&str>) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    // The related list is independent after an invalid collection context. Never put that
    // requested collection ID in a link, even when the public list needs another page.
    query.extend_pairs(
        url::form_urlencoded::parse(search.trim_start_matches('?').as_bytes()).filter(
            |(key, _)| {
                key != CURSOR
                    && key != CANONICAL_CURSOR
                    && key != CONTEXT
                    && key != CANONICAL_CONTEXT
            },
        ),
    );
    if let Some(next) = next {
        query.append_pair(CURSOR, next);
    }
    let query = query.finish();
    if query.is_empty() {
        path.to_string()
    } else {
        format!("{path}?{query}")
    }
}

#[cfg(feature = "browser")]
#[component]
fn Paging(
    next: Option<String>,
    continued: bool,
    change_page: Callback<Option<String>>,
) -> impl IntoView {
    view! {
        <div class="vk-collections__actions">
            {continued.then(|| view! {
                <Button variant=ButtonVariant::Text on_press=move |()| change_page.run(None)>"Về trang đầu"</Button>
            })}
            {next.map(|next| view! {
                <Button variant=ButtonVariant::Outlined
                    on_press=move |()| change_page.run(Some(next.clone()))>"Trang tiếp"</Button>
            })}
        </div>
    }
}

#[component]
fn ListingItem(listing: Listing) -> impl IntoView {
    let summary = listing.summary;
    view! {
        <li class="vk-collections__listing">
            <Avatar name=summary.name.clone() identity_key=summary.collection_id.clone()
                size=AvatarSize::List kind=AvatarKind::Collection decorative=true />
            <div class="vk-collections__listing-body">
                <Link href=collection_href(&summary.collection_id) variant=LinkVariant::Standalone>{summary.name}</Link>
                {summary.description.map(|text| view! { <p class="vk-collections__description">{text}</p> })}
                <p class="vk-muted">{count_label(listing.readable_count)}</p>
            </div>
        </li>
    }
}

#[component]
fn ReaderSequence(context: ReadingContext) -> impl IntoView {
    let id = &context.summary.collection_id;
    let previous = context
        .previous_work_id
        .as_deref()
        .map(|work| work_href(work, Some(id)));
    let next = context
        .next_work_id
        .as_deref()
        .map(|work| work_href(work, Some(id)));
    view! {
        <nav class="vk-collections vk-collections--region vk-collections__context" aria-labelledby="reader-collection-title" data-testid="collection-reader-context">
            <h2 id="reader-collection-title" class="vk-ui-heading">
                <Link href=collection_href(id) variant=LinkVariant::Standalone>{context.summary.name}</Link>
            </h2>
            <p class="vk-muted">{format!("Bài {} / {}", context.position, context.readable_count)}</p>
            <div class="vk-collections__actions">
                {previous.map(|href| view! { <Link href variant=LinkVariant::Standalone attr:rel="prev">"Bài trước"</Link> })}
                {next.map(|href| view! { <Link href variant=LinkVariant::Standalone attr:rel="next">"Bài sau"</Link> })}
            </div>
        </nav>
    }
}

fn count_label(count: usize) -> String {
    format!("{count} tác phẩm")
}

fn collection_href(id: &str) -> String {
    format!("/bo-suu-tap/{}", encode(id))
}

fn work_href(work: &str, collection: Option<&str>) -> String {
    let mut path = format!("/tac-pham/{}", encode(work));
    if let Some(id) = collection {
        path.push_str(&format!("?{CONTEXT}={}", encode(id)));
    }
    path
}

#[cfg(test)]
mod tests {
    use super::page_href;

    #[test]
    fn independent_related_pages_drop_context_and_replace_only_their_own_cursor() {
        let search = "?bo-suu-tap=old-private&trang-bo-suu-tap=expired&q=m%C6%B0a&cursor=works";
        assert_eq!(
            page_href("/tac-pham/work", search, Some("opaque&token")),
            "/tac-pham/work?q=m%C6%B0a&cursor=works&trang-bo-suu-tap=opaque%26token"
        );
        assert_eq!(
            page_href("/tac-pham/work", search, None),
            "/tac-pham/work?q=m%C6%B0a&cursor=works"
        );
    }
}
