//! Public work results, header metadata, pagination driver, and recovery views for Khám phá.
//! Reuses `public_reads` as the single read/freshness owner and drives pure transitions in `paging`.
use super::filters::{AppliedFilters, FilterRead};
use super::navigation::mode_from;
use super::paging::{
    AppendedWorks, effective_next_cursor, is_restart_error, show_next, visible_rows,
};
use super::work_row::{EXPLORE_WORK_LIST_CLASS, WorkCardRow};
use crate::contract::WorkList;
use crate::discovery::{
    ExploreContext, ExploreMode, ExploreQuery, SEARCH_GROUP_LIMIT, SearchScope, requested_slug,
};
use crate::freshness::{InputField, LoadError, Rejection};
use crate::pages::author_discovery::AuthorSearchRead;
use crate::pages::{PublicHead, ResponseStatus, StructuredData};
use crate::public_reads;
use crate::ui::empty_state::{EmptyArtwork, EmptyState};
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_query_map;
use vink_ui::{
    Button, ButtonVariant, Heading, HeadingLevel, IconName, InlineNotice, LinkButton,
    RecoveryAction, RecoveryIntent, Tone, TypeRole,
};

pub(super) const EXPLORE_HEADING_CLASS: &str = "vk-explore__heading flex-auto [min-inline-size:0]";

pub(super) fn works_for(
    context: &ExploreContext,
) -> Resource<(ExploreQuery, Result<WorkList, LoadError>)> {
    let initial_query = context.query.clone();
    public_reads::works_resource(Memo::new(move |_| initial_query.clone()))
}

pub(super) fn work_header(
    context: ExploreContext,
    works: Resource<(ExploreQuery, Result<WorkList, LoadError>)>,
) -> impl IntoView {
    let status = ResponseStatus::capture();
    move || {
        let context = context.clone();
        let status = status.clone();
        Suspend::new(async move {
            let (_, result) = works.await;
            view! { <DiscoveryHeader context result status /> }
        })
    }
}

fn work_group_heading() -> impl IntoView {
    view! {
        <div data-nosnippet="" class="vk-search-group-heading">
            <Heading id="work-search-results-heading" level=HeadingLevel::H2 role=TypeRole::Title>"Tác phẩm"</Heading>
        </div>
    }
}

#[component]
pub(super) fn WorkResults(
    context: ExploreContext,
    works: Resource<(ExploreQuery, Result<WorkList, LoadError>)>,
    #[prop(optional_no_strip)] combined_author_read: Option<AuthorSearchRead>,
) -> impl IntoView {
    let stream = NodeRef::<leptos::html::Section>::new();
    let combined = context.scope == Some(SearchScope::All);
    #[cfg(feature = "browser")]
    {
        // A Following URL still awaiting authority owns its anchor; the public fallback
        // never restores or focuses a feed row (#704).
        let params = use_query_map();
        super::return_position::restore_public_position(
            stream,
            Memo::new(move |_| {
                works.with(Option::is_some)
                    && params.with(|params| mode_from(params) != ExploreMode::Following)
            }),
        );
    }
    let pending = context.clone();
    let loading_tags = !context.query.tags.is_empty();
    view! {
        <section node_ref=stream id="community-stream"
            aria-label=if combined { "Kết quả tìm kiếm" } else { "Tác phẩm khám phá" } tabindex="-1">
            <Suspense fallback=move || view! {
                <AppliedFilters context=pending.clone() read=FilterRead::Loading />
                {combined.then(work_group_heading)}
                {loading_tags.then(|| view! {
                    <div data-nosnippet="" class="vk-tag-loading-card" aria-hidden="true"><vink_ui::LoadingView variant=vink_ui::LoadingVariant::Shimmer(vink_ui::SkeletonShape::Text { lines: 2 }) /></div>
                })}
                <crate::ui::PendingList label="Đang tải kết quả…" shape=vink_ui::SkeletonShape::WorkRow
                    attr:aria-busy="true" attr:data-testid="discovery-loading" />
            }>
                {move || {
                    let context = context.clone();
                    Suspend::new(async move {
                        let (_, result) = works.await;
                        // The row and the results must describe the same public snapshot.
                        match result {
                            Ok(list) => {
                                let live = public_reads::follow_works(context.query.clone(), list);
                                view! {
                                    <AppliedFilters context=context.clone() read=FilterRead::Ready(live.data) />
                                    <PublicResults context live combined_author_read />
                                }.into_any()
                            }
                            Err(error) => view! {
                                <AppliedFilters context=context.clone() read=FilterRead::Failed />
                                {combined.then(work_group_heading)}
                                <DiscoveryFailure context error on_retry=Callback::new(move |()| works.refetch()) />
                            }.into_any(),
                        }
                    })
                }}
            </Suspense>
        </section>
    }
}

fn discovery_document_title(title: Memo<String>) -> TextProp {
    // ServerMetaContext reads the title after the header's reactive owner may be gone.
    // The browser still needs live updates when a tag changes.
    #[cfg(not(feature = "browser"))]
    {
        format!("{} — Vink", title.get_untracked()).into()
    }
    #[cfg(feature = "browser")]
    {
        TextProp::from(move || format!("{} — Vink", title.get()))
    }
}

#[component]
fn DiscoveryHeader(
    context: ExploreContext,
    result: Result<WorkList, LoadError>,
    status: ResponseStatus,
) -> AnyView {
    let is_tag = context.tag_page.is_some();
    let list = match result {
        Ok(list) => list,
        Err(error) => {
            status.set(match error {
                LoadError::Invalid(_) => 422,
                LoadError::NotFound => 404,
                LoadError::Unavailable => 503,
            });
            return view! {
                <Title text="Chưa tải được kết quả — Vink" />
                <Meta name="robots" content="noindex" />
                {is_tag.then(|| view! {
                    <header id="explore-heading" class=EXPLORE_HEADING_CLASS>
                        <Heading level=HeadingLevel::H1 role=TypeRole::Title>"Khám phá"</Heading>
                    </header>
                })}
            }
            .into_any();
        }
    };
    let canonical = context.canonical(&list);
    if context.scope.is_none() && canonical.href(None) != context.href(None) {
        status.redirect(&canonical.href(None));
        #[cfg(feature = "browser")]
        {
            let href = canonical.href(None);
            let navigate = leptos_router::hooks::use_navigate();
            Effect::new(move |_| {
                navigate(
                    &href,
                    leptos_router::NavigateOptions {
                        replace: true,
                        scroll: false,
                        ..Default::default()
                    },
                )
            });
        }
    }
    let page_slug = context.tag_page.clone();
    let live = public_reads::follow_works(context.query, list);
    let data = live.data;
    let tag = Memo::new(move |_| {
        page_slug.as_ref().and_then(|slug| {
            data.with(|list| {
                list.filters
                    .tags
                    .iter()
                    .find(|f| f.requested == requested_slug(slug))
                    .cloned()
            })
        })
    });
    if is_tag
        && tag
            .get_untracked()
            .is_some_and(|f| f.resolution == "not_found")
    {
        status.set(404);
    }
    let label = move || {
        tag.get()
            .and_then(|f| f.tag)
            .map(|t| t.label)
            .unwrap_or_else(|| {
                if is_tag {
                    "Không tìm thấy thẻ".into()
                } else {
                    "Khám phá".into()
                }
            })
    };
    let title = Memo::new(move |_| label());
    let path = canonical.href(None);
    let params = use_query_map();
    let requested_following =
        Memo::new(move |_| !is_tag && mode_from(&params.read()) == ExploreMode::Following);
    let is_home = path == "/" && !requested_following.get_untracked();
    let url = crate::canonical_url(&path);
    let site = is_home.then(|| {
        serde_json::json!({
            "@context": "https://schema.org", "@type": "WebSite", "name": "Vink", "url": url,
        })
    });
    view! {
        <Title text=discovery_document_title(title) />
        {move || {
            if requested_following.get() {
                return view! { <Meta name="robots" content=crate::routes::PRIVATE_ROBOTS_CONTENT /> }.into_any();
            }
            let tag = tag.get().and_then(|f| f.tag);
            if is_tag && !tag.as_ref().is_some_and(|t| t.status == "active") {
                return view! { <Meta name="robots" content="noindex" /> }.into_any();
            }
            let url = tag.as_ref()
                .map(|t| crate::canonical_url(&crate::routes::Page::Tag.href(&t.tag_id, Some(&t.label))))
                .unwrap_or_else(|| url.clone());
            let description = tag.map(|t| crate::pages::metadata::introduction(t.description.as_deref(),
                || format!("Đọc tác phẩm mang thẻ {} trên Vink.", t.label)))
                .unwrap_or_else(|| "Tìm tác phẩm công khai theo tên, tác giả và thẻ trên Vink.".into());
            view! { <PublicHead title=title.get() description canonical=url.clone() /> }.into_any()
        }}
        {site.map(|value| view! { <StructuredData value /> })}
        {is_tag.then(|| view! {
            <header id="explore-heading" class=EXPLORE_HEADING_CLASS>
                <Heading level=HeadingLevel::H1 role=TypeRole::Title>{move || title.get()}</Heading>
                {move || match tag.get() {
                    Some(filter) if filter.resolution == "not_found" => view! { <p><span data-nosnippet="">"Không tìm thấy thẻ này. Hãy quay về Khám phá để chọn thẻ khác."</span></p> }.into_any(),
                    Some(filter) => {
                        let retired = filter.resolution == "retired";
                        let tag = filter.tag;
                        view! {
                            {tag.as_ref().and_then(|t| t.description.clone()).map(|text| view! { <p>{text}</p> })}
                            {retired.then(|| view! { <p><span data-nosnippet="">"Thẻ đã ngừng dùng; không còn dùng để tìm tác phẩm công khai."</span></p> })}
                            {tag.and_then(|t| t.successor).map(|next| view! { <a class="vk-ui-link" href=crate::routes::Page::Tag.href(&next.tag_id, Some(&next.label))><span data-nosnippet="">{format!("Xem thẻ {}", next.label)}</span></a> })}
                        }.into_any()
                    }
                    None => ().into_any(),
                }}
            </header>
        })}
    }.into_any()
}

#[cfg(feature = "browser")]
fn focus_appended_work_row(work_id: Option<String>) {
    request_animation_frame(move || {
        use wasm_bindgen::JsCast;
        if document()
            .active_element()
            .is_some_and(|el| el.tag_name() != "BODY" && el.id() != "public-next")
        {
            return;
        }
        let focused = work_id
            .as_deref()
            .map(crate::public_list::work_anchor)
            .and_then(|row_id| document().get_element_by_id(&row_id))
            .and_then(|row| row.query_selector(".vk-public-row__link").ok().flatten())
            .and_then(|link| link.dyn_into::<web_sys::HtmlElement>().ok())
            .is_some_and(|link| link.focus().is_ok());
        if !focused {
            crate::pages::focus_recovery("community-stream");
        }
    });
}

#[component]
fn PublicResults(
    context: ExploreContext,
    live: public_reads::Live<WorkList>,
    #[prop(optional_no_strip)] combined_author_read: Option<AuthorSearchRead>,
) -> AnyView {
    let head = live.data;
    let displayed = RwSignal::new(head.get_untracked());
    let data = if context.scope == Some(SearchScope::All) {
        head
    } else {
        Signal::from(displayed)
    };
    let checking = live.refreshing;
    let rebuilding = RwSignal::new(false);
    let refreshing = Signal::derive(move || checking.get() || rebuilding.get());
    let cached_unverified = live.cached_unverified;
    let failed = live.failed;
    let rejected = live.rejected;
    let removed = live.removed;
    let combined = context.scope == Some(SearchScope::All);
    let appended = RwSignal::new(AppendedWorks::default());
    let row_context = context.clone();
    let row_entries = Memo::new(move |_| {
        data.with(|list| appended.with(|tail| visible_rows(list, tail, &row_context, combined)))
    });
    let empty = Memo::new(move |_| row_entries.with(Vec::is_empty));
    let unavailable_tag = Memo::new(move |_| {
        data.with(|list| {
            list.filters
                .tags
                .iter()
                .any(|tag| matches!(tag.resolution.as_str(), "not_found" | "retired"))
        })
    });
    let effective_next = Memo::new(move |_| {
        data.with(|list| appended.with(|tail| effective_next_cursor(list, tail, combined)))
    });
    let continuation = Memo::new(move |_| effective_next.with(Option::is_some));
    let show_inline_scope = context.scope.is_none()
        && context.query.q.is_empty()
        && (context.tag_page.is_some() || !context.query.tags.is_empty());
    let retained = move || cached_unverified.get() || refreshing.get() || failed.get();
    let has_cursor = context.query.cursor.is_some();
    let plain_group_empty = move || {
        combined
            && empty.get()
            && !has_cursor
            && !continuation.get()
            && !unavailable_tag.get()
            && !retained()
    };
    let more_href = StoredValue::new(context.search_in(SearchScope::Works).href(None));

    let restart_error = Memo::new(move |_| appended.with(is_restart_error));
    let show_next_link =
        Memo::new(move |_| data.with(|list| appended.with(|tail| show_next(list, tail, combined))));

    #[cfg(feature = "browser")]
    let append = StoredValue::new({
        use super::paging::{
            AppendFetch, AppendOutcome, AppendStart, LiveStep, PublicPaging, RebuildSession,
            classify_live_update, redact_appended, redact_work_list,
        };
        let component_owner = Owner::current();
        let query = context.query.clone();
        let paging =
            RwSignal::new(data.with_untracked(|list| PublicPaging::start(query.clone(), list)));
        let fence = public_reads::page_fence();
        let replay = crate::read_events::ProjectionFlight::new();
        let mounted = component_owner.clone();
        if !combined {
            // The head may be byte-identical even when a work on page 3 was
            // withdrawn. Watch the completion as well as the head value.
            Effect::watch(
                move || {
                    (
                        checking.get(),
                        head.get(),
                        failed.get(),
                        removed.get(),
                        rejected.get(),
                        fence.get(),
                    )
                },
                move |(pending, list, failure, gone, invalid, epoch), previous, _| {
                    replay.invalidate();
                    let resets_pages = previous.is_some_and(|old| epoch.resets_pages(old.5));
                    let epoch_changed = previous.is_some_and(|old| old.5 != *epoch);
                    let depth = appended.with_untracked(|state| state.pages.len());
                    let fresh = PublicPaging::start(query.clone(), list);
                    let action = classify_live_update(
                        resets_pages,
                        epoch_changed,
                        *pending,
                        *failure,
                        *gone,
                        invalid.is_some(),
                        depth,
                        fresh.has_next_cursor(),
                    );
                    if action.redact_attribution {
                        // A persisted pageshow invalidates author facts, not the
                        // work order. Redact both the displayed head and tail now,
                        // then revalidate every page under the new epoch.
                        crate::pages::list_position::preserve(
                            "#public-results .vk-public-row",
                            "community-stream",
                        );
                        displayed.update(redact_work_list);
                        appended.update(redact_appended);
                    }
                    match action.step {
                        LiveStep::Reset => {
                            // Storage/withdrawal fences also cover rows
                            // outside the observed head, even while the tab is hidden.
                            appended.set(AppendedWorks::default());
                            displayed.set(list.clone());
                            paging.set(fresh);
                            rebuilding.set(false);
                        }
                        LiveStep::PauseForPending => {
                            paging.update(PublicPaging::invalidate);
                            appended.update(|state| state.appending = false);
                            rebuilding.set(false);
                        }
                        LiveStep::KeepOnFailure => (),
                        LiveStep::CommitHead => {
                            crate::pages::list_position::preserve(
                                "#public-results .vk-public-row",
                                "community-stream",
                            );
                            paging.set(fresh);
                            appended.set(AppendedWorks::default());
                            displayed.set(list.clone());
                            rebuilding.set(false);
                        }
                        LiveStep::RebuildTail { depth } => {
                            rebuilding.set(true);
                            let Some(flight) = replay.begin(false) else {
                                return;
                            };
                            let mut session =
                                RebuildSession::start(query.clone(), list.clone(), depth);
                            let epoch = *epoch;
                            let task = async move {
                                while let Some(step) = session.next_step() {
                                    let result = public_reads::continuation(&step.query).await;
                                    if !replay.accepts(&flight)
                                        || checking.try_get_untracked() != Some(false)
                                        || fence.try_get_untracked() != Some(epoch)
                                    {
                                        return;
                                    }
                                    if !session.apply_step(&step.ticket, step.cursor, result) {
                                        break;
                                    }
                                }
                                let (list, tail, fresh) = session.into_parts();
                                crate::pages::list_position::preserve(
                                    "#public-results .vk-public-row",
                                    "community-stream",
                                );
                                replay.finish(flight);
                                paging.set(fresh);
                                appended.set(tail);
                                displayed.set(list);
                                rebuilding.set(false);
                            };
                            if let Some(owner) = mounted.as_ref() {
                                owner.with(|| {
                                    leptos::task::spawn_local_scoped_with_cancellation(task)
                                });
                            }
                        }
                    }
                },
                false,
            );
        }
        move || -> bool {
            let is_refreshing = refreshing.get_untracked();
            if is_refreshing {
                return true;
            }
            let start = data.with_untracked(|head_list| {
                let mut draft_tail = appended.get_untracked();
                let mut decision = AppendStart::NativeLink;
                paging.update_untracked(|state| {
                    decision =
                        state.begin_append(combined, is_refreshing, head_list, &mut draft_tail);
                });
                if matches!(decision, AppendStart::Fetch(_)) {
                    appended.set(draft_tail);
                }
                decision
            });
            let AppendStart::Fetch(fetch) = start else {
                return matches!(start, AppendStart::Swallow);
            };
            let AppendFetch {
                ticket,
                next_query,
                cursor,
            } = *fetch;
            let epoch = fence.get_untracked();
            let run_append = async move {
                let outcome = public_reads::continuation(&next_query).await;
                let head_checking = checking.try_get_untracked() != Some(false);
                let epoch_unchanged = fence.try_get_untracked() == Some(epoch);
                if head_checking
                    || !epoch_unchanged
                    || paging.try_with_untracked(|state| state.accepts(&ticket)) != Some(true)
                {
                    return;
                }
                let focus_on_next = document()
                    .active_element()
                    .is_some_and(|el| el.id() == "public-next");
                let mut settled = AppendOutcome::Discarded;
                paging.update_untracked(|state| {
                    appended.update(|tail| {
                        settled = state.finish_append(
                            &ticket,
                            cursor,
                            outcome,
                            tail,
                            head_checking,
                            epoch_unchanged,
                            focus_on_next,
                        );
                    });
                });
                match settled {
                    AppendOutcome::Applied {
                        focus_row: Some(id),
                    } => focus_appended_work_row(id),
                    AppendOutcome::RejectedCursor {
                        focus_restart: true,
                    }
                    | AppendOutcome::Failed {
                        focus_restart: true,
                    } => {
                        crate::pages::focus_recovery("public-first");
                    }
                    _ => (),
                }
            };
            if let Some(owner) = component_owner.clone() {
                owner.with(|| leptos::task::spawn_local_scoped_with_cancellation(run_append));
            } else {
                leptos::task::spawn_local(run_append);
            }
            true
        }
    });

    let page_context = context.clone();
    let empty_context = context.clone();
    let rejected_context = context.clone();
    let removed_context = context.clone();
    view! {
        {move || if let Some(rejection) = rejected.get() {
            view! {
                {combined.then(work_group_heading)}
                <DiscoveryFailure context=rejected_context.clone() error=LoadError::Invalid(rejection) />
            }.into_any()
        } else if removed.get() {
            view! {
                {combined.then(work_group_heading)}
                <DiscoveryFailure context=removed_context.clone() error=LoadError::NotFound />
            }.into_any()
        } else {
            let page_context = page_context.clone();
            let empty_context = empty_context.clone();
            let live = live.clone();
            view! {
                <div id="public-collection"
                    aria-busy=move || (refreshing.get() || appended.with(|state| state.appending)).to_string()
                    data-refreshing=move || refreshing.get().to_string()>
                    <Show when=move || combined && !plain_group_empty()>{work_group_heading()}</Show>
                    <crate::ui::RefreshProgress active=refreshing />
                    <Show when=move || failed.get()>
                        <div data-nosnippet="" data-testid="public-refresh-failed"><InlineNotice tone=Tone::Warning
                            message="Chưa làm mới được kết quả. Bạn vẫn đang xem bản đã tải cho cùng bộ lọc."
                            action=RecoveryAction { intent: RecoveryIntent::Retry, label: "Thử lại".into() }
                            on_recover={ let live = live.clone(); move |_| live.refresh() } /></div>
                    </Show>
                    <div id="public-results">
                        {move || if empty.get() {
                            let has_tags = !empty_context.query.tags.is_empty();
                            let has_query = !empty_context.query.q.trim().is_empty();
                            let filtered = has_tags || has_query;
                            // A page tail or unresolved tag never establishes an empty public corpus.
                            let continuation = continuation.get();
                            let page_empty = has_cursor || continuation;
                            let mut no_tags = empty_context.clone(); no_tags.query.tags.clear(); no_tags.query.cursor = None; no_tags.tag_page = None;
                            let show_clear_tags = has_tags && (empty_context.tag_page.is_none() || has_query || page_empty);
                            if unavailable_tag.get() {
                                view! { <div class="vk-tag-recovery" data-nosnippet="" data-testid="public-tag-unavailable">
                                    <div role="status" aria-atomic="true">
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Không thể tìm tác phẩm theo thẻ này."</Heading>
                                    </div>
                                    <p>{if has_query {
                                        "Bỏ lọc thẻ để tìm tiếp với từ khóa hiện tại."
                                    } else {
                                        "Bỏ lọc thẻ để xem các tác phẩm khác."
                                    }}</p>
                                    <LinkButton attr:id="clear-public-tags" variant=ButtonVariant::Tonal href=no_tags.href(None)>"Bỏ lọc thẻ"</LinkButton>
                                </div> }.into_any()
                            } else {
                                let clear_tags = show_clear_tags.then(|| view! {
                                    <LinkButton attr:id="clear-public-tags" variant=ButtonVariant::Tonal href=no_tags.href(None)>"Bỏ lọc thẻ"</LinkButton>
                                });
                                if has_query && !page_empty {
                                    if retained() {
                                        view! { <div data-nosnippet="" data-testid="public-retained-empty">
                                            <p role="status">"Bản đã tải chưa có tác phẩm."</p>
                                            {clear_tags}
                                        </div> }.into_any()
                                    } else if let Some(author_read) = combined_author_read {
                                        view! {
                                            <Suspense fallback=|| ()>
                                                {move || author_read.confirmed_empty().then(|| view! {
                                                    <div data-testid="search-all-no-results">
                                                        <EmptyState artwork=EmptyArtwork::NoResults hook="vk-discovery-query-miss"
                                                            heading=HeadingLevel::H2 title="Không tìm thấy kết quả" announce=true
                                                            message="Thử một từ khóa khác." />
                                                    </div>
                                                })}
                                            </Suspense>
                                            {clear_tags}
                                        }.into_any()
                                    } else {
                                        view! { <div data-testid="public-no-results">
                                            <EmptyState artwork=EmptyArtwork::NoResults hook="vk-discovery-query-miss"
                                                heading=HeadingLevel::H2 title="Không tìm thấy tác phẩm" announce=true
                                                message="Thử một từ khóa khác.">
                                                {clear_tags}
                                            </EmptyState>
                                        </div> }.into_any()
                                    }
                                } else {
                                    let message = match (page_empty, continuation, has_tags) {
                                        (true, true, _) => "Trang này chưa có tác phẩm; bạn có thể xem trang tiếp.",
                                        (true, false, _) => "Trang này không còn tác phẩm.",
                                        (false, _, true) => "Chưa có tác phẩm phù hợp.",
                                        _ => "Chưa có tác phẩm công khai.",
                                    };
                                    let message = move || if retained() { format!("Bản đã tải: {message}") } else { message.to_owned() };
                                    view! { <div data-testid=if page_empty { "public-empty-page" } else if filtered { "public-no-results" } else { "public-empty" }>
                                        <EmptyState artwork=if filtered || page_empty { EmptyArtwork::NoResults } else { EmptyArtwork::NoPublicWorks } message announce=true>
                                            {clear_tags}
                                            {(!filtered && !page_empty).then(|| view! { <LinkButton variant=ButtonVariant::Tonal href=crate::routes::DESK_PATH>"Đến Bàn viết"</LinkButton> })}
                                        </EmptyState>
                                    </div> }.into_any()
                                }
                            }
                        } else {
                            view! {
                                <p class="[font-size:var(--vk-type-caption-size)] vk-muted vk-public-scope" class:vk-ui-visually-hidden=!show_inline_scope role="status" aria-atomic="true">
                                    <span data-nosnippet="">{move || format!("{} tác phẩm", row_entries.read().len())}</span>
                                </p>
                                <ul class=EXPLORE_WORK_LIST_CLASS role="list">
                                    <For each=move || row_entries.get() key=|(work_id, context)| (work_id.clone(), context.query.cursor.clone())
                                        children=move |(work_id, row_context)| view! {
                                            <ResultRow work_id data appended cached_unverified context=row_context />
                                        } />
                                </ul>
                            }.into_any()
                        }}
                        // Continuation uses the same page that supplies the visible rows.
                        <Show when=move || combined && !unavailable_tag.get()
                            && data.with(|list| list.works.len() > SEARCH_GROUP_LIMIT || list.next_cursor.is_some())>
                            <a id="search-more-works" class="vk-ui-link vk-search-more" href=more_href.get_value()><span data-nosnippet="">"Xem thêm tác phẩm"</span></a>
                        </Show>
                        <Show when=move || !combined && (
                            effective_next.with(Option::is_some)
                            || (empty.get() && !unavailable_tag.get() && has_cursor)
                            || appended.with(|state| state.append_error.is_some())
                        )>
                            <nav class="vk-public-pagination flex-wrap items-center gap-vk-4 [margin-block:var(--vk-space-6)]" aria-label="Trang kết quả">
                                {
                                    let page_context = page_context.clone();
                                    move || appended.with(|state| state.append_error.as_ref().map(|error| {
                                        let is_restart = *error == LoadError::Invalid(Rejection::RestartCursor);
                                        let message = if is_restart {
                                            "Danh sách đã thay đổi. Hãy tìm lại từ trang đầu."
                                        } else {
                                            "Chưa tải thêm được tác phẩm."
                                        };
                                        let mut first = page_context.clone();
                                        first.query.cursor = None;
                                        view! {
                                            <div data-nosnippet="" class="grid justify-items-start gap-vk-2 [flex-basis:100%]" role="alert">
                                                <p class="m-0">{message}</p>
                                                {is_restart.then(|| view! {
                                                    <a id="public-first" class="vk-ui-link" href=first.href(None)>"Về trang đầu"</a>
                                                })}
                                            </div>
                                        }
                                    }))
                                }
                                {
                                    let next_context = page_context.clone();
                                    view! {
                                        <Show when=move || show_next_link.get()>
                                            <div data-nosnippet="" class="flex flex-wrap items-center gap-vk-3">
                                                <a id="public-next" class="vk-ui-link"
                                                    aria-disabled=move || (refreshing.get() || appended.with(|state| state.appending)).then_some("true")
                                                    href={
                                                        let next_context = next_context.clone();
                                                        move || {
                                                            let mut next = next_context.clone();
                                                            next.query.cursor = effective_next.get();
                                                            next.href(None)
                                                        }
                                                    }
                                                    on:click=move |event: leptos::ev::MouseEvent| {
                                                        #[cfg(feature = "browser")]
                                                        if !event.default_prevented()
                                                            && event.button() == 0
                                                            && !(event.ctrl_key() || event.meta_key() || event.shift_key() || event.alt_key())
                                                            && append.try_with_value(|f| f()).unwrap_or(false)
                                                        {
                                                            event.prevent_default();
                                                        }
                                                        #[cfg(not(feature = "browser"))]
                                                        let _ = event;
                                                    }>
                                                    {move || appended.with(|state| if state.append_error.is_some() {
                                                        "Thử tải thêm"
                                                    } else {
                                                        "Tải thêm tác phẩm"
                                                    })}
                                                </a>
                                                <Show when=move || appended.with(|state| state.appending)>
                                                    <crate::ui::PendingRead label="Đang tải thêm tác phẩm…" />
                                                </Show>
                                            </div>
                                        </Show>
                                    }
                                }
                                {
                                    let page_context = page_context.clone();
                                    move || (empty.get()
                                        && !unavailable_tag.get()
                                        && has_cursor
                                        && !restart_error.get())
                                        .then(|| {
                                            let mut first = page_context.clone();
                                            first.query.cursor = None;
                                            view! { <a id="public-first" class="vk-ui-link" href=first.href(None)><span data-nosnippet="">"Về trang đầu"</span></a> }
                                        })
                                }
                            </nav>
                        </Show>
                    </div>
                </div>
            }.into_any()
        }}
    }.into_any()
}

#[component]
fn ResultRow(
    work_id: String,
    data: Signal<WorkList>,
    appended: RwSignal<AppendedWorks>,
    cached_unverified: Signal<bool>,
    context: ExploreContext,
) -> AnyView {
    let id = work_id.clone();
    let work = Memo::new(move |_| {
        data.with(|list| list.works.iter().find(|work| work.work_id == id).cloned())
            .or_else(|| appended.with(|state| state.find_work(&id)))
    });
    view! { <WorkCardRow work_id work cached_unverified context /> }.into_any()
}

#[component]
fn DiscoveryFailure(
    context: ExploreContext,
    error: LoadError,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> AnyView {
    let mut first = context.clone();
    first.query.cursor = None;
    let has_query = !first.query.q.is_empty();
    let has_tags = !first.query.tags.is_empty() || first.tag_page.is_some();
    let clear_label = match (has_query, has_tags) {
        (true, true) => Some("Xóa tìm kiếm và bộ lọc"),
        (true, false) => Some("Xóa tìm kiếm"),
        (false, true) => Some("Xóa bộ lọc"),
        (false, false) => None,
    };
    if error == LoadError::Unavailable {
        let ready = crate::pages::client_read_action_ready();
        let retrying = RwSignal::new(false);
        return view! {
            <div data-testid="public-unavailable">
                <EmptyState icon=IconName::Error heading=HeadingLevel::H2 title="Chưa tải được tác phẩm" alert=true>
                    <noscript><LinkButton variant=ButtonVariant::Tonal href=context.href(None)>"Thử lại"</LinkButton></noscript>
                    {on_retry.map(|retry| view! {
                        <Show when=move || ready.get()><Button id="retry-public" leading=vink_ui::IconName::Refresh variant=ButtonVariant::Tonal state=Signal::derive(move || {
                            if retrying.get() { vink_ui::ActionState::pending("Đang tải lại…") }
                            else { vink_ui::ActionState::Enabled }
                        }) on_press=move |_| {
                            if !retrying.get_untracked() {
                                retrying.set(true);
                                retry.run(());
                            }
                        }>"Thử lại"</Button></Show>
                    })}
                </EmptyState>
            </div>
        }.into_any();
    }
    let (kind, title, label, href) = match error {
        LoadError::Invalid(Rejection::RestartCursor) => (
            "cursor",
            "Trang kết quả không còn hợp lệ",
            "Về trang đầu",
            first.href(None),
        ),
        LoadError::Invalid(Rejection::InvalidInput(field)) => match field {
            InputField::Query => {
                first.query.q.clear();
                (
                    "q",
                    "Từ khóa tìm kiếm không hợp lệ",
                    "Xóa tìm kiếm",
                    first.href(None),
                )
            }
            InputField::Tag => {
                first.query.tags.clear();
                first.tag_page = None;
                (
                    "tag",
                    "Bộ lọc thẻ không hợp lệ",
                    "Xóa bộ lọc",
                    first.href(None),
                )
            }
            InputField::Limit => (
                "limit",
                "Số lượng kết quả không hợp lệ",
                "Về Khám phá",
                "/".to_owned(),
            ),
            InputField::Parameter => (
                "query",
                "Đường dẫn tìm kiếm không hợp lệ",
                "Về Khám phá",
                "/".to_owned(),
            ),
        },
        LoadError::Invalid(Rejection::Fallback) => (
            "fallback",
            "Yêu cầu tìm kiếm không hợp lệ",
            "Về Khám phá",
            "/".to_owned(),
        ),
        LoadError::NotFound => (
            "missing",
            "Không tìm thấy danh sách tác phẩm",
            "Về Khám phá",
            "/".to_owned(),
        ),
        LoadError::Unavailable => unreachable!(),
    };
    let secondary = (kind == "cursor" && href != "/")
        .then_some(clear_label)
        .flatten();
    let id = if matches!(kind, "cursor" | "missing") {
        "restart-public"
    } else {
        "clear-invalid-filters"
    };
    view! {
        <div data-testid=if kind == "missing" { "public-not-found" } else { "public-invalid" } data-invalid-kind=kind>
            <EmptyState icon=IconName::Error heading=HeadingLevel::H2 title alert=true>
                {if label == "Về Khám phá" {
                    view! { <crate::ui::empty_state::ExploreRecovery attr:id=id href label /> }.into_any()
                } else {
                    view! { <LinkButton attr:id=id variant=ButtonVariant::Tonal href>{label}</LinkButton> }.into_any()
                }}
                {secondary.map(|label| view! { <LinkButton variant=ButtonVariant::Text href="/">{label}</LinkButton> })}
            </EmptyState>
        </div>
    }.into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::contract::{PublicTagDto, TagFilter, WorkFilters};

    fn render(context: ExploreContext, list: WorkList, failed: bool, removed: bool) -> String {
        Owner::new().with(|| {
            let mut live = public_reads::follow_works(context.query.clone(), list);
            live.failed = Signal::stored(failed);
            live.removed = Signal::stored(removed);
            provide_context(leptos_router::location::RequestUrl::new("/"));
            view! { <leptos_router::components::Router><PublicResults context live /></leptos_router::components::Router> }.to_html()
        })
    }

    fn empty() -> WorkList {
        WorkList {
            works: vec![],
            filters: WorkFilters {
                q: None,
                tags: vec![],
            },
            next_cursor: None,
        }
    }

    fn context(q: &str, cursor: Option<&str>) -> ExploreContext {
        ExploreContext {
            mode: ExploreMode::Works,
            scope: None,
            query: ExploreQuery::new(q.into(), vec![], cursor.map(str::to_owned)),
            tag_document: None,
            tag_page: None,
        }
    }

    #[cfg(not(feature = "browser"))]
    #[test]
    fn ssr_discovery_title_survives_header_disposal() {
        let request = Owner::new();
        let render = |label: &'static str| {
            let header = request.child();
            let text =
                header.with(|| discovery_document_title(Memo::new(move |_| label.to_owned())));
            header.cleanup();
            text
        };
        let explore = render("Khám phá");
        let tag = render("Truyện ngắn");

        // The server injects <title> after the first HTML chunk is ready.
        assert_eq!(&*explore.get(), "Khám phá — Vink");
        assert_eq!(&*tag.get(), "Truyện ngắn — Vink");
    }

    #[test]
    fn invalid_recovery_only_drops_the_rejected_conditions() {
        use crate::api::{InvalidInputField as Field, InvalidRead};
        let render = |context, rejection| {
            Owner::new().with(|| {
                view! { <DiscoveryFailure context error=LoadError::Invalid(rejection) /> }.to_html()
            })
        };
        let bare = render(
            context("", Some("khong-hop-le")),
            InvalidRead::RestartCursor,
        );
        assert_eq!(bare.matches("<a ").count(), 1);
        assert_eq!(bare.matches(r#"role="alert""#).count(), 1);
        assert!(bare.contains("Về trang đầu") && bare.contains(r#"href="/""#));
        let mut scoped = context("mua", Some("invalid"));
        scoped.query.tags.push("tho".into());
        scoped.tag_page = Some("tho".into());
        for (reason, target, count) in [
            (InvalidRead::RestartCursor, "/the/tho?q=mua", 2),
            (InvalidRead::InvalidInput(Field::Query), "/the/tho", 1),
            (InvalidRead::InvalidInput(Field::Tag), "/?q=mua", 1),
            (InvalidRead::InvalidInput(Field::Limit), "/", 1),
            (InvalidRead::InvalidInput(Field::Parameter), "/", 1),
            (InvalidRead::Fallback, "/", 1),
        ] {
            let html = render(scoped.clone(), reason);
            assert_eq!(html.matches("<a ").count(), count, "{html}");
            assert!(html.contains(&format!(r#"href="{target}""#)), "{html}");
            assert!(!html.contains("cursor=invalid"));
        }
    }

    #[test]
    fn empty_corpus_and_filtered_miss_keep_one_html_status_and_real_recovery() {
        let corpus = render(context("", None), empty(), false, false);
        assert!(corpus.contains("Chưa có tác phẩm công khai."));
        assert!(corpus.contains("data-illustration=\"works\""));
        assert!(corpus.contains("href=\"/desk\""));
        let filtered = render(context("mưa", None), empty(), false, false);
        assert!(filtered.contains("Không tìm thấy tác phẩm"), "{filtered}");
        assert!(filtered.contains("Thử một từ khóa khác."), "{filtered}");
        assert!(filtered.contains("/pkg/empty/vink-empty-no-results.webp"));
        assert!(!filtered.contains("Xóa tìm kiếm"), "{filtered}");
        assert!(!filtered.contains("<a "), "{filtered}");
        assert!(!filtered.contains("“mưa”"), "{filtered}");
        assert!(!filtered.contains("Chưa có tác phẩm công khai."));
        let mut tag_only = context("", None);
        tag_only.query.tags.push("tho".into());
        let tag_miss = render(tag_only, empty(), false, false);
        assert!(tag_miss.contains("Chưa có tác phẩm phù hợp."), "{tag_miss}");
        assert!(!tag_miss.contains("find-authors-for-query"), "{tag_miss}");
        assert!(corpus.contains("aria-hidden=\"true\""));
        for miss in [&filtered, &tag_miss] {
            assert!(miss.contains("alt=\"\"") && !miss.contains("data-illustration="));
        }
        for html in [corpus, filtered, tag_miss] {
            assert_eq!(html.matches("role=\"status\"").count(), 1);
            assert!(!html.contains("<h3") && !html.contains("0 tác phẩm"));
        }
    }

    #[test]
    fn valid_cursor_page_omits_first_page_link_and_uses_continuation_copy() {
        let card = crate::contract::WorkCard {
            work_id: "33333333-3333-4333-8333-333333333333".into(),
            title: "Mưa trên phố cũ".into(),
            excerpt: None,
            author_display_name: "Lê Thu Mưa".into(),
            author: None,
            published_at: "2026-10-30T08:00:00Z".into(),
            first_published_at: None,
            child_tags: vec![],
            tags: vec![],
            stats: None,
        };
        let tail = WorkList {
            works: vec![card.clone()],
            filters: WorkFilters {
                q: Some("mua".into()),
                tags: vec![],
            },
            next_cursor: None,
        };
        let tail_html = render(context("mua", Some("page-2")), tail, false, false);
        assert!(!tail_html.contains("id=\"public-first\""), "{tail_html}");
        assert!(!tail_html.contains("Về trang đầu"), "{tail_html}");
        assert!(!tail_html.contains("id=\"public-next\""), "{tail_html}");

        let more = WorkList {
            works: vec![card],
            filters: WorkFilters {
                q: Some("mua".into()),
                tags: vec![],
            },
            next_cursor: Some("page-3".into()),
        };
        let more_html = render(context("mua", Some("page-2")), more, false, false);
        assert!(!more_html.contains("id=\"public-first\""), "{more_html}");
        assert!(!more_html.contains("Về trang đầu"), "{more_html}");
        assert!(more_html.contains("id=\"public-next\""), "{more_html}");
        assert!(more_html.contains("Tải thêm tác phẩm"), "{more_html}");
        assert!(more_html.contains("cursor=page-3"), "{more_html}");
    }

    #[test]
    fn empty_cursor_page_and_continuation_never_claim_an_empty_corpus() {
        for cursor in [None, Some("opaque-page")] {
            let mut list = empty();
            list.next_cursor = Some("next-page".into());
            let html = render(context("", cursor), list, false, false);
            assert!(html.contains("public-empty-page") && html.contains("xem trang tiếp"));
            assert!(html.contains("id=\"public-next\"") && html.contains("cursor=next-page"));
            assert_eq!(html.contains("id=\"public-first\""), cursor.is_some());
            assert!(!html.contains("Chưa có tác phẩm công khai."));
        }
        let tail = render(context("", Some("tail")), empty(), false, false);
        assert!(tail.contains("Trang này không còn tác phẩm."));
        assert!(tail.contains("id=\"public-first\""));
    }

    #[test]
    fn unknown_and_retired_tags_have_recovery_without_empty_artwork() {
        for resolution in ["not_found", "retired"] {
            let mut list = empty();
            list.filters.tags.push(TagFilter {
                requested: "tho".into(),
                resolution: resolution.into(),
                tag: None,
            });
            let mut scope = context("", None);
            scope.query.tags.push("tho".into());
            scope.tag_page = Some("tho".into());
            let html = render(scope, list, false, false);
            assert!(html.contains("Không thể tìm tác phẩm theo thẻ này."));
            assert!(html.contains("vk-tag-recovery") && html.contains("vk-ui-button--tonal"));
            assert!(html.contains("id=\"clear-public-tags\""));
            assert!(!html.contains("/pkg/empty/"));
        }
    }

    #[test]
    fn retained_empty_keeps_refresh_failure_facts_and_removed_snapshot_has_no_art() {
        let stale = render(context("mưa", None), empty(), true, false);
        assert!(stale.contains("public-refresh-failed") && stale.contains("bản đã tải"));
        assert!(stale.contains("Bản đã tải chưa có tác phẩm."), "{stale}");
        assert!(!stale.contains("Không tìm thấy tác phẩm"), "{stale}");
        let removed = render(context("", None), empty(), false, true);
        assert!(!removed.contains("/pkg/empty/"));
        assert!(removed.contains("id=\"restart-public\""));
    }

    #[test]
    fn discovery_r1_cards_render_excerpt_highlights_and_unfiltered_scope_visibility() {
        let card = crate::contract::WorkCard {
            work_id: "33333333-3333-4333-8333-333333333333".into(),
            title: "Mưa trên phố cũ".into(),
            excerpt: Some("Mưa rơi nhẹ qua phố cổ.".into()),
            author_display_name: "Lê Thu Mưa".into(),
            author: None,
            published_at: "2026-10-30T08:00:00Z".into(),
            first_published_at: Some("2026-10-28T18:00:00Z".into()),
            child_tags: vec![],
            tags: vec![PublicTagDto {
                tag_id: "11111111-1111-4111-8111-111111111111".into(),
                facet: "form".into(),
                label: "Thơ".into(),
                slug: "tho".into(),
            }],
            stats: None,
        };
        let list = WorkList {
            works: vec![card],
            filters: WorkFilters {
                q: None,
                tags: vec![],
            },
            next_cursor: None,
        };
        let home_html = render(context("", None), list.clone(), false, false);
        assert!(
            home_html.contains("vk-public-scope vk-ui-visually-hidden"),
            "{home_html}"
        );
        assert!(home_html.contains("1 tác phẩm"), "{home_html}");
        assert!(home_html.contains(">LM</span>"), "{home_html}");
        assert!(
            home_html.contains("vk-public-row__tag\">Thơ</span>"),
            "{home_html}"
        );
        assert!(
            home_html.contains("vk-public-row__eyebrow")
                && home_html.contains("datetime=\"2026-10-28T18:00:00Z\"")
                && home_html.contains(">28/10/2026, 18:00 UTC</time>"),
            "DQ-08 first-public date renders on Tất cả SSR: {home_html}"
        );
        assert!(!home_html.contains("<mark"), "{home_html}");
        assert!(
            home_html.contains("vk-public-row__excerpt\">Mưa rơi nhẹ qua phố cổ.</p>"),
            "{home_html}"
        );

        let search_html = render(context("mua", None), list, false, false);
        assert!(
            search_html.contains("vk-public-scope vk-ui-visually-hidden"),
            "{search_html}"
        );
        assert_eq!(
            search_html
                .matches("<mark class=\"vk-search-mark\">Mưa</mark>")
                .count(),
            2,
            "{search_html}"
        );
        assert!(
            search_html.contains("vk-public-row__excerpt\">Mưa rơi nhẹ qua phố cổ.</p>"),
            "{search_html}"
        );
    }

    #[test]
    fn flat_work_row_orders_author_before_quiet_stats_and_omits_absent_or_unverified_parts() {
        use crate::contract::{AuthorProjection, PublicWorkStatsDto, PublicWorkViewsDto};

        let full = crate::contract::WorkCard {
            work_id: "44444444-4444-4444-8444-444444444444".into(),
            title: "Ngõ chiều mưa".into(),
            excerpt: Some(
                "Mưa khẽ chạm vào ô cửa nhỏ\nGió về\n\nMột dòng còn đợi nét mực khô".into(),
            ),
            author_display_name: "Công Tằng Tôn Nữ Hoàng Thị Phương Khanh".into(),
            author: None,
            published_at: "2026-12-22T08:00:00Z".into(),
            first_published_at: Some("2026-12-22T08:00:00Z".into()),
            child_tags: vec![],
            tags: vec![PublicTagDto {
                tag_id: "11111111-1111-4111-8111-111111111111".into(),
                facet: "form".into(),
                label: "Thơ".into(),
                slug: "tho".into(),
            }],
            stats: Some(PublicWorkStatsDto {
                tham: 0,
                comments: 1528,
                views: Some(PublicWorkViewsDto {
                    count: 310,
                    counted_since: None,
                }),
            }),
        };
        let list = WorkList {
            works: vec![full.clone()],
            filters: WorkFilters {
                q: None,
                tags: vec![],
            },
            next_cursor: None,
        };
        let html = render(context("", None), list.clone(), false, false);
        let title_pos = html.find("vk-public-row__title").unwrap();
        let eyebrow_pos = html.find("vk-public-row__eyebrow").unwrap();
        let excerpt_pos = html.find("vk-public-row__excerpt").unwrap();
        let foot_pos = html.find("vk-public-row__foot").unwrap();
        let byline_pos = html.find("vk-public-row__byline").unwrap();
        let stats_pos = html.find("data-testid=\"public-work-stats\"").unwrap();
        assert!(
            title_pos < eyebrow_pos
                && eyebrow_pos < excerpt_pos
                && excerpt_pos < foot_pos
                && foot_pos < byline_pos
                && byline_pos < stats_pos,
            "DOM order must stay title → eyebrow → excerpt → foot(byline → stats): {html}"
        );
        assert!(
            !html.contains("[max-inline-size:58ch]"),
            "excerpt measure comes from --vk-measure, not 58ch: {html}"
        );
        assert!(
            html.contains("vk-work-stats--quiet")
                && html.contains("data-variant=\"quiet\"")
                && html.contains("title=\"Chưa có Thấm\"")
                && html.contains("title=\"1.528 nhận xét\"")
                && html.contains(">1,5 N</span>")
                && html
                    .contains("Mưa khẽ chạm vào ô cửa nhỏ\nGió về\n\nMột dòng còn đợi nét mực khô"),
            "{html}"
        );

        // Cached unverified row must withhold stats (VIEW-07 / AC-03).
        let unverified = Owner::new().with(|| {
            let mut live = public_reads::follow_works(context("", None).query, list);
            live.cached_unverified = Signal::stored(true);
            provide_context(leptos_router::location::RequestUrl::new("/"));
            view! {
                <leptos_router::components::Router>
                    <PublicResults context=context("", None) live />
                </leptos_router::components::Router>
            }
            .to_html()
        });
        assert!(
            !unverified.contains("data-testid=\"public-work-stats\""),
            "cached unverified work must never show stale counts: {unverified}"
        );

        // A theme without a form must not fill the missing form slot.
        let sparse = crate::contract::WorkCard {
            work_id: "55555555-5555-4555-8555-555555555555".into(),
            title: "Bài không trích đoạn".into(),
            excerpt: Some("   \n ".into()),
            author_display_name: String::new(),
            author: Some(AuthorProjection::Deleted {
                label: "Tài khoản đã xóa".into(),
            }),
            published_at: "2026-12-22T08:00:00Z".into(),
            first_published_at: None,
            child_tags: vec![],
            tags: vec![PublicTagDto {
                tag_id: "22222222-2222-4222-8222-222222222222".into(),
                facet: "theme".into(),
                label: "Tuổi thơ".into(),
                slug: "tuoi-tho".into(),
            }],
            stats: None,
        };
        let sparse_html = render(
            context("", None),
            WorkList {
                works: vec![sparse],
                filters: WorkFilters {
                    q: None,
                    tags: vec![],
                },
                next_cursor: None,
            },
            false,
            false,
        );
        assert!(
            !sparse_html.contains("vk-public-row__eyebrow")
                && !sparse_html.contains("vk-public-row__excerpt")
                && !sparse_html.contains("data-testid=\"public-work-stats\"")
                && sparse_html.contains("Tài khoản đã xóa")
                && sparse_html.contains("vk-public-row__foot"),
            "{sparse_html}"
        );
    }
}
