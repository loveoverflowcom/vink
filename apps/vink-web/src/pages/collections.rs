use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::{use_location, use_params_map, use_query_map};
use vink_ui::{Avatar, AvatarKind, AvatarSize, Link, LinkVariant};
#[cfg(feature = "browser")]
use vink_ui::{Button, ButtonVariant};

use crate::api::{LoadError, collections};
use crate::contract::collections::{Listing, PublicProjection, PublicRead, ReadingContext};
use crate::discovery::encode;
use crate::ui::empty_state::{EmptyArtwork, EmptyState, NotFoundContent};

pub(crate) mod owner;

pub(super) const CURSOR: &str = "trang-bo-suu-tap";
pub(super) const CANONICAL_CURSOR: &str = "collection-cursor";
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
pub(super) fn ProfileCollections(handle: String, set_count: WriteSignal<String>) -> AnyView {
    view! { <PublicRegion read=PublicRead::Author(handle) set_count /> }.into_any()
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
fn PublicRegion(
    read: PublicRead,
    #[prop(optional)] set_count: Option<WriteSignal<String>>,
) -> AnyView {
    // Give each visit a new owner, even when navigating A → B → A with the same cursor.
    let query = use_query_map();
    view! {
        <For each=move || vec![query.with(|q| q.get(CANONICAL_CURSOR).or_else(|| q.get(CURSOR)))] key=Clone::clone
            children=move |cursor| view! { <PublicPage read=read.clone() cursor set_count /> } />
    }
    .into_any()
}

#[component]
fn PublicPage(
    read: PublicRead,
    cursor: Option<String>,
    set_count: Option<WriteSignal<String>>,
) -> AnyView {
    let is_profile = matches!(read, PublicRead::Author(_));
    if let Some(count) = set_count {
        count.set(String::new());
    }
    let is_detail = matches!(read, PublicRead::Detail(_));
    let is_reader = matches!(read, PublicRead::Reader { .. });
    let selected_reader = matches!(
        &read,
        PublicRead::Reader {
            selected: Some(_),
            ..
        }
    );
    let generation = RwSignal::new(0_u64);
    let page = Memo::new(move |_| (generation.get(), cursor.clone()));
    let status = super::ResponseStatus::capture();
    let result = collections::resource(read.clone(), page);

    #[cfg(feature = "browser")]
    let (snapshot, replacement, refresh_error, refresh) = {
        type Snapshot = Option<(collections::PageStamp, collections::CollectionResult)>;
        let snapshot = StoredValue::<Snapshot>::new(None);
        let replacement = RwSignal::<Snapshot>::new(None);
        let refresh_error = RwSignal::<Option<collections::PageStamp>>::new(None);
        let flight = crate::read_events::ProjectionFlight::new();
        let owner = Owner::current().map(|owner| owner.downgrade());
        let refresh = Callback::new(move |force: bool| {
            let requested = page.get_untracked();
            let key = collections::page_stamp(&requested);
            let Some((_, accepted)) = snapshot.get_value().filter(|(stamp, _)| *stamp == key)
            else {
                return;
            };
            let Some(ticket) = flight.begin(force) else {
                return;
            };
            let Some(owner) = owner.as_ref().and_then(|owner| owner.upgrade()) else {
                return;
            };

            let read = read.clone();
            owner.with(|| {
                leptos::task::spawn_local_scoped_with_cancellation(async move {
                    let mut next =
                        collections::refresh_public(read.clone(), requested.1.as_deref()).await;
                    if next == Err(LoadError::NotFound)
                        && let PublicRead::Reader {
                            work,
                            selected: Some(_),
                        } = read
                        && flight.accepts(&ticket)
                        && page
                            .try_get_untracked()
                            .as_ref()
                            .map(collections::page_stamp)
                            == Some(key)
                    {
                        replacement.set(Some((key, next)));
                        next = collections::refresh_public(
                            PublicRead::Reader {
                                work,
                                selected: None,
                            },
                            requested.1.as_deref(),
                        )
                        .await;
                        if !flight.finish(ticket)
                            || page
                                .try_get_untracked()
                                .as_ref()
                                .map(collections::page_stamp)
                                != Some(key)
                        {
                            return;
                        }
                        refresh_error.set(None);
                        replacement.set(Some((key, next)));
                        return;
                    }
                    if !flight.finish(ticket) {
                        return;
                    }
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
                        && refresh_error.get_untracked() == Some(key)
                        && document().active_element().is_some_and(|element| {
                            element
                                .closest(".vk-collections-refresh-error")
                                .ok()
                                .flatten()
                                .is_some()
                        })
                    {
                        let heading = if is_reader {
                            "feedback-heading"
                        } else if is_detail {
                            "collection-title"
                        } else {
                            "author-collections-tab"
                        };
                        crate::shell::focus_without_scroll(document().get_element_by_id(heading));
                    }
                    if refresh_error.get_untracked() != retain.then_some(key) {
                        refresh_error.set(retain.then_some(key));
                    }
                    if !retain && next != accepted {
                        replacement.try_set(Some((key, next)));
                    }
                });
            });
        });
        (snapshot, replacement, refresh_error, refresh)
    };
    #[cfg(not(feature = "browser"))]
    let _ = read;
    #[cfg(feature = "browser")]
    crate::read_events::observe_projection(move |force| refresh.run(force));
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
            let result = {
                let result = replacement.get()
                    .filter(|(stamp, _)| *stamp == key)
                    .map_or(result, |(_, updated)| updated);
                snapshot.set_value(Some((key, result.clone())));
                result
            };
            let continued = requested.1.is_some();
            if let Some(count) = set_count {
                count.set(match &result {
                    Ok(PublicProjection::List(page)) => super::handle::count_suffix(
                        page.items.len(), page.next_cursor.is_some(), continued,
                    ),
                    _ => String::new(),
                });
            }
            match result {
                Ok(PublicProjection::Detail(collection)) => {
                    status.set(200);
                    let count = collection.listing.readable_count;
                    let summary = collection.listing.summary;
                    let id = summary.collection_id;
                    let name = summary.name;
                    let items = collection.members.items;
                    let canonical = crate::canonical_url(&crate::routes::Page::Collection.href(&id,Some(&name)));
                    let description = super::metadata::introduction(summary.description.as_deref(),
                        || format!("Bộ sưu tập {name} trên Vink."));
                    view! {
                        <Title text=format!("{name} · Vink") />
                        <super::PublicHead title=name.clone() description canonical />
                        <section class="vk-collections vk-collections--page" aria-labelledby="collection-title">
                            <header class="vk-collections__public-heading">
                            <div class="vk-collections__title-row">
                                <Avatar name=name.clone() identity_key=id.clone() size=AvatarSize::Medium
                                    kind=AvatarKind::Collection decorative=true />
                                <h1 id="collection-title" tabindex="-1" class="vk-ui-heading vk-ui-type-page-title">{name}</h1>
                            </div>
                            {summary.description.map(|text| view! { <p class="vk-collections__description">{text}</p> })}
                            <p class="vk-muted"><span data-nosnippet="">{count_label(count)}</span></p>
                            </header>
                            {if items.is_empty() && !continued && collection.members.next_cursor.is_none() && count == 0 {
                                view! { <EmptyState region=true artwork=EmptyArtwork::NoCollections
                                    message="Chưa có tác phẩm có thể đọc trong bộ này." /> }.into_any()
                            } else if items.is_empty() {
                                view! { <p><span data-nosnippet="">"Trang này không có tác phẩm để đọc."</span></p> }.into_any()
                            } else {
                                view! { <ol class="vk-collections__items">
                                    {items.into_iter().map(|item| {
                                        let href = work_href(&item.work_id,Some(&item.title), Some(&id));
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
                            <h2 id="collections-title" tabindex="-1" class="vk-ui-heading" class:vk-ui-visually-hidden=is_profile><span data-nosnippet="">{heading}</span></h2>
                            {if page.items.is_empty() && is_profile && !continued && page.next_cursor.is_none() {
                                view! {
                                    <EmptyState region=true artwork=EmptyArtwork::NoCollections
                                        hook="vk-profile-empty" title="Chưa có bộ sưu tập công khai"
                                        message="Các tuyển tập và chuỗi bài tác giả chia sẻ sẽ xuất hiện ở đây." />
                                }.into_any()
                            } else if page.items.is_empty() {
                                let message = if is_profile { "Trang này không còn bộ sưu tập." }
                                    else { "Chưa có bộ sưu tập công khai." };
                                view! { <p class="vk-muted"><span data-nosnippet="">{message}</span></p> }.into_any()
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
                        <section data-nosnippet="" class="vk-collections vk-collections--region"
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
            if refresh_error.get() == Some(collections::page_stamp(&page.get())) {
                return view! {
                    <div class="vk-collections-refresh-error" id=if is_reader {"reader-collections-refresh-error"} else {"collections-refresh-error"}>
                        <crate::ui::empty_state::ReadFailure message="Chưa làm mới được bộ sưu tập"
                            inline=true retry=Callback::new(move |()| refresh.run(false)) />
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
                    <span data-nosnippet="">"Về trang đầu"</span>
                </Link>
            })}
            {next.map(|next| view! {
                <Link variant=LinkVariant::Standalone href=page_href(&path, &search, Some(&next))>
                    <span data-nosnippet="">"Trang tiếp"</span>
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
        query.append_pair(CANONICAL_CURSOR, next);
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
                <Link href=crate::routes::Page::Collection.href(&summary.collection_id,Some(&summary.name)) variant=LinkVariant::Standalone>{summary.name}</Link>
                {summary.description.map(|text| view! { <p class="vk-collections__description">{text}</p> })}
                <p class="vk-muted"><span data-nosnippet="">{count_label(listing.readable_count)}</span></p>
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
        .map(|work| work_href(work, None, Some(id)));
    let next = context
        .next_work_id
        .as_deref()
        .map(|work| work_href(work, None, Some(id)));
    view! {
        <nav class="vk-collections vk-collections--region vk-collections__context" aria-labelledby="reader-collection-title" data-testid="collection-reader-context">
            <h2 id="reader-collection-title" class="vk-ui-heading">
                <Link href=crate::routes::Page::Collection.href(id,Some(&context.summary.name)) variant=LinkVariant::Standalone>{context.summary.name}</Link>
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

fn work_href(work: &str, title: Option<&str>, collection: Option<&str>) -> String {
    let mut path = crate::routes::Page::Work.href(work, title);
    if let Some(id) = collection {
        path.push_str(&format!("?{CANONICAL_CONTEXT}={}", encode(id)));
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
            "/tac-pham/work?q=m%C6%B0a&cursor=works&collection-cursor=opaque%26token"
        );
        assert_eq!(
            page_href("/tac-pham/work", search, None),
            "/tac-pham/work?q=m%C6%B0a&cursor=works"
        );
    }
}
