//! Khám phá route shell: wires URL/navigation (`navigation`), tag filters (`filters`),
//! public work results (`results`), retained keyword search (`search`), and the private
//! Following feed (`feed`) strictly downwards without reverse edges (#1495).
use super::{ResponseStatus, focus_recovery};
use crate::account::Session;
use crate::api::{self, LoadError};
use crate::discovery::{ExploreContext, ExploreMode, FollowingAccess, SearchScope};
use crate::ui::search_dock::SearchDockBack;
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::{use_params_map, use_query_map};
use vink_ui::{Heading, HeadingLevel, HiddenField, Icon, IconName, SearchBar, TypeRole};

mod feed;
mod filters;
mod navigation;
mod paging;
mod results;
mod return_position;
mod search;
mod work_row;

const EXPLORE_TOP_CLASS: &str = "vk-explore__top flex-wrap items-center gap-x-vk-3 gap-y-vk-2";
const DISCOVERY_TOOLBAR_CLASS: &str =
    "vk-discovery-toolbar ms-auto flex flex-wrap items-center [min-inline-size:0]";

/// A submit owns one focus intent, not subsequent typing or an async read completion.
fn focus_submitted_results(data: &leptos::web_sys::FormData, scope: SearchScope) {
    #[cfg(feature = "browser")]
    {
        use wasm_bindgen::JsCast;
        let (input_id, target_id) = match scope {
            SearchScope::Authors => ("public-query", "author-search-results-heading"),
            SearchScope::All | SearchScope::Works => ("public-query", "community-stream"),
        };
        let path = window().location().pathname().ok();
        let query = data.get("q").as_string().unwrap_or_default();
        let origin = document().active_element();
        let Some(input) = document()
            .get_element_by_id(input_id)
            .and_then(|input| input.dyn_into::<web_sys::HtmlInputElement>().ok())
        else {
            return;
        };
        let caret = (input.selection_start().ok(), input.selection_end().ok());
        request_animation_frame(move || {
            let Some(input) = document()
                .get_element_by_id(input_id)
                .and_then(|input| input.dyn_into::<web_sys::HtmlInputElement>().ok())
            else {
                return;
            };
            let active = document().active_element();
            let moved_focus = active.as_ref().is_some_and(|element| {
                Some(element) != origin.as_ref()
                    && element.tag_name() != "BODY"
                    && element.id() != target_id
            });
            let moved_caret = origin
                .as_ref()
                .is_some_and(|element| element == input.unchecked_ref::<web_sys::Element>())
                && caret != (input.selection_start().ok(), input.selection_end().ok());
            if window().location().pathname().ok() == path
                && input.value().trim() == query.trim()
                && !moved_focus
                && !moved_caret
                && let Some(target) = document().get_element_by_id(target_id)
            {
                if target.closest("[inert]").ok().flatten().is_some() {
                    // Focusing a long list normally scrolls the dock out of view.
                    focus_no_scroll("search-results");
                } else if let Ok(target) = target.dyn_into::<web_sys::HtmlElement>() {
                    let _ = target.focus();
                }
            }
        });
    }
    #[cfg(not(feature = "browser"))]
    let _ = (data, scope);
}

/// The page's one reading of the session for Đang theo dõi (#704).
fn following_access() -> Memo<FollowingAccess> {
    let session = Session::current();
    let enabled = api::following_feed_enabled();
    Memo::new(move |_| {
        session.standing.with(|standing| {
            FollowingAccess::resolve(
                enabled,
                standing,
                session.profile_scope.with(Option::is_some),
                session.checking(),
            )
        })
    })
}

pub(super) fn reader_context() -> Memo<ExploreContext> {
    navigation::reader_context(
        api::following_feed_enabled(),
        api::reputation_reads_enabled(),
    )
}

#[cfg(feature = "browser")]
fn is_narrow_viewport() -> bool {
    window()
        .inner_width()
        .ok()
        .and_then(|width| width.as_f64())
        .is_some_and(|width| {
            vink_ui::WindowClass::from_css_px(width) == vink_ui::WindowClass::Compact
        })
}

#[cfg(feature = "browser")]
fn focus_no_scroll(id: &str) {
    use wasm_bindgen::JsCast;
    if let Some(target) = document().get_element_by_id(id)
        && let Ok(element) = target.dyn_into::<web_sys::HtmlElement>()
    {
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = element.focus_with_options(&options);
    }
}

/// Escape closes the in-place dock only from inside it; the phone dock owns the whole screen.
#[cfg(feature = "browser")]
fn in_dock(event: &leptos::ev::KeyboardEvent) -> bool {
    use wasm_bindgen::JsCast;
    event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|element| element.closest("#discovery-search-dock").ok().flatten())
        .is_some()
}

/// The focused element takes text, so “/” belongs to it.
#[cfg(feature = "browser")]
fn typing_target() -> bool {
    use wasm_bindgen::JsCast;
    document().active_element().is_some_and(|element| {
        matches!(element.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
            || element
                .dyn_into::<web_sys::HtmlElement>()
                .is_ok_and(|element| element.is_content_editable())
    })
}

#[cfg(feature = "browser")]
fn any_modal_dialog_open() -> bool {
    document()
        .query_selector("dialog[open]")
        .ok()
        .flatten()
        .is_some()
}

#[cfg(feature = "browser")]
fn restore_browse(browse_scroll_y: RwSignal<Option<f64>>) {
    // Native traversal restores its scroll after popstate. Focus only the mounted browse view.
    request_animation_frame(move || {
        request_animation_frame(move || {
            let Some(y) = browse_scroll_y.try_get_untracked() else {
                return;
            };
            if document()
                .query_selector("#explore[data-search=closed]")
                .ok()
                .flatten()
                .is_none()
            {
                return;
            }
            if let Some(y) = y {
                browse_scroll_y.set(None);
                window().scroll_to_with_x_and_y(0.0, y);
            }
            focus_no_scroll("open-public-search");
        });
    });
}

#[component]
pub(crate) fn Home() -> impl IntoView {
    view! { <DiscoveryPage /> }
}

#[component]
pub(crate) fn PublicTagDetail() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| params.read().get("tagId").unwrap_or_default());
    let key = api::tag_document_key(id);
    let status = ResponseStatus::capture();
    view! {<Suspense fallback=||view!{<Meta name="robots" content="noindex"/>}>
        {move||{
            let status=status.clone();
            Suspend::new(async move{match key.await{
                Ok(key)=>{let slug=Memo::new(move |_|key.clone()); view!{<DiscoveryPage tag_page=slug/>}.into_any()},
                Err(error)=>{
                    status.set(if matches!(error,LoadError::NotFound){404}else{503});
                    view!{<Meta name="robots" content="noindex"/><h1>"Không mở được thẻ"</h1>}.into_any()
                }
            }})
        }}
    </Suspense>}
}

#[component]
pub(crate) fn TagDetail() -> impl IntoView {
    let params = use_params_map();
    let slug = Memo::new(move |_| params.read().get("slug").unwrap_or_default());
    view! { <DiscoveryPage tag_page=slug /> }
}

#[component]
fn DiscoveryPage(#[prop(optional)] tag_page: Option<Memo<String>>) -> AnyView {
    ResponseStatus::capture().set_no_store();
    let document_params = use_params_map();
    let params = use_query_map();
    let ranking_enabled = api::reputation_reads_enabled();
    let access = following_access();
    let resolved = Memo::new(move |_| {
        let parsed = navigation::ExploreParams::from_map(&params.read());
        let tag_page = tag_page.map(|slug| slug.get());
        let tag_document = document_params
            .read()
            .get("tagId")
            .zip(document_params.read().get("slug"));
        navigation::resolve_context(
            &parsed,
            tag_page,
            tag_document,
            ranking_enabled,
            access.get(),
        )
    });
    let requested = Memo::new(move |_| resolved.with(|(mode, _)| *mode));
    let context = Memo::new(move |_| resolved.with(|(_, context)| context.clone()));
    // A confirmed non-member replaces the Following URL with the public one it already sees.
    // Unconfirmed authority keeps the URL, so a valid member is never redirected away.
    let navigate = leptos_router::hooks::use_navigate();
    Effect::new(move |_| {
        if requested.get() == ExploreMode::Following && access.get() == FollowingAccess::Denied {
            navigate(
                &context.get_untracked().href(None),
                leptos_router::NavigateOptions {
                    replace: true,
                    scroll: false,
                    ..Default::default()
                },
            );
        }
    });
    if tag_page.is_some() {
        return view! {
            <For each=move || vec![context.get()] key=|context| context.href(None)
                children=move |context| view! { <TagDiscovery context /> } />
        }
        .into_any();
    }
    view! { <DiscoverShell context access ranking_enabled /> }.into_any()
}

#[component]
fn DiscoverShell(
    context: Memo<ExploreContext>,
    access: Memo<FollowingAccess>,
    ranking_enabled: bool,
) -> impl IntoView {
    #[cfg(not(feature = "browser"))]
    let _ = ranking_enabled;
    let mode = Memo::new(move |_| context.with(|context| context.mode));
    let authored =
        Memo::new(move |_| context.with(|context| context.scope == Some(SearchScope::Authors)));
    let location = leptos_router::hooks::use_location();
    let search_open = Memo::new(move |_| {
        context.with(|context| navigation::search_is_open(context, &location.hash.get()))
    });
    let enhanced = RwSignal::new(false);
    Effect::new(move |_| enhanced.set(true));
    let composing = StoredValue::new(false);
    let browse_scroll_y = RwSignal::new(None::<f64>);
    let author_refresh = RwSignal::new(0u64);
    let ranking_stuck = RwSignal::new(false);
    let params = use_query_map();
    let ranking_summary = Memo::new(move |_| {
        params.with(|params| {
            let metric = if params.get("board").as_deref() == Some("growth") {
                "growth"
            } else {
                "rating"
            };
            let calendar = if params.get("calendar").as_deref() == Some("month") {
                "month"
            } else {
                "week"
            };
            super::reputation::ranking_summary(metric, calendar)
        })
    });
    Effect::new(move |_| {
        if mode.get() != ExploreMode::Ranking || search_open.get() {
            ranking_stuck.set(false);
        }
    });
    let navigate = leptos_router::hooks::use_navigate();
    let query = Memo::new(move |_| context.with(|context| context.query.q.clone()));
    let buffer = RwSignal::new(query.get_untracked());
    Effect::watch(
        move || query.get(),
        move |q, _, _| buffer.set(q.clone()),
        false,
    );
    Effect::watch(
        move || search_open.get(),
        move |open, _, _| {
            if !open {
                buffer.set(query.get_untracked());
            }
        },
        false,
    );

    #[cfg(feature = "browser")]
    {
        let guard = expect_context::<crate::navigation::NavigationGuard>();
        let registration = guard.set_overlay(move |reason| {
            // Keep the saved browse position through in-page scope links; leaving the
            // route disposes this shell and its signal.
            if reason == vink_ui::CloseReason::Back
                && search_open.get_untracked()
                && let Ok(href) = window().location().href()
                && let Ok(next) = url::Url::parse(&href)
                && navigation::url_is_root_browse_without_search(
                    next.path(),
                    next.query_pairs()
                        .map(|(k, v)| (k.into_owned(), v.into_owned()))
                        .collect::<Vec<_>>()
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.as_str())),
                    next.fragment(),
                    ranking_enabled,
                )
            {
                restore_browse(browse_scroll_y);
            }
            false
        });
        on_cleanup(move || guard.clear_overlay(registration));
    }

    let open_search = Callback::new({
        let navigate = navigate.clone();
        move |()| {
            #[cfg(feature = "browser")]
            {
                let narrow = is_narrow_viewport();
                if let Some(target) = context.with_untracked(|ctx| {
                    navigation::plan_open_search(ctx, search_open.get_untracked(), narrow)
                }) {
                    browse_scroll_y.set(narrow.then(|| window().scroll_y().unwrap_or_default()));
                    navigate(
                        &target.href,
                        leptos_router::NavigateOptions {
                            replace: target.replace,
                            scroll: target.scroll,
                            ..Default::default()
                        },
                    );
                }
                request_animation_frame(move || {
                    if search_open.try_get_untracked() == Some(true) {
                        focus_no_scroll("public-query");
                    }
                });
            }
            #[cfg(not(feature = "browser"))]
            let _ = &navigate;
        }
    });
    let close_search = Callback::new({
        let navigate = navigate.clone();
        move |()| {
            let target = context.with_untracked(navigation::plan_close_search);
            navigate(
                &target.href,
                leptos_router::NavigateOptions {
                    replace: target.replace,
                    scroll: target.scroll,
                    ..Default::default()
                },
            );
            #[cfg(feature = "browser")]
            restore_browse(browse_scroll_y);
        }
    });
    let clear_search = Callback::new({
        let navigate = navigate.clone();
        move |()| {
            buffer.set(String::new());
            match context
                .with_untracked(|ctx| navigation::plan_clear_search(ctx, is_mobile_search()))
            {
                navigation::ClearAction::Navigate(target) => {
                    navigate(
                        &target.href,
                        leptos_router::NavigateOptions {
                            replace: target.replace,
                            scroll: target.scroll,
                            ..Default::default()
                        },
                    );
                }
                navigation::ClearAction::RefreshAuthors => {
                    author_refresh.update(|generation| *generation += 1);
                }
                navigation::ClearAction::Noop => (),
            }
            focus_recovery("public-query");
        }
    });

    #[cfg(feature = "browser")]
    {
        let shortcut = window_event_listener(leptos::ev::keydown, move |event| {
            if event.key() != "/"
                || event.default_prevented()
                || event.is_composing()
                || event.ctrl_key()
                || event.meta_key()
                || event.alt_key()
                || composing.get_value()
                || any_modal_dialog_open()
                || typing_target()
            {
                return;
            }
            event.prevent_default();
            open_search.run(());
        });
        on_cleanup(move || shortcut.remove());
    }
    let content = Memo::new(move |_| navigation::content_context(context.get()));
    let search_dock = SearchDock {
        close: close_search,
        clear: clear_search,
        author_refresh,
        buffer,
        composing,
        browse_scroll_y,
    };
    view! {
        <div id="explore" class="vk-explore vk-discovery"
            class:vk-discovery--following=move || content.with(|page| {
                page.mode == ExploreMode::Following && page.scope.is_none()
            })
            on:compositionstart=move |_| composing.set_value(true)
            on:compositionend=move |_| composing.set_value(false)
            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                #[cfg(feature = "browser")]
                if event.key() == "Escape" && !event.default_prevented() && !event.is_composing()
                    && event.key_code() != 229 && !composing.get_value()
                    && search_open.get_untracked() && !any_modal_dialog_open()
                    && (is_narrow_viewport() || in_dock(&event))
                {
                    event.prevent_default();
                    close_search.run(());
                }
                #[cfg(not(feature = "browser"))]
                let _ = event;
            }
            data-enhanced=move || enhanced.get().to_string()
            data-search=move || if search_open.get() { "open" } else { "closed" }>
            <Show when=move || !search_open.get()>
                <header class=EXPLORE_TOP_CLASS
                    data-ranking-stuck=move || (mode.get() == ExploreMode::Ranking && ranking_stuck.get()).then_some("true")>
                    <ExploreBrand />
                    <div id="explore-heading" class=results::EXPLORE_HEADING_CLASS>
                        <h1 class="vk-ui-heading vk-ui-type-page-title">"Khám phá"</h1>
                    </div>
                    <Show when=move || mode.get() == ExploreMode::Ranking>
                        <nav id="ranking-scroll-context" class="vk-ranking-context" aria-label="Ngữ cảnh xếp hạng">
                            <span data-nosnippet="" class="vk-ranking-context__summary">{move || ranking_summary.get()}</span>
                            <a id="ranking-context-all" class="vk-ranking-context__all" href="/"><span data-nosnippet="">"Tất cả"</span></a>
                        </nav>
                    </Show>
                    <div data-nosnippet="" class=DISCOVERY_TOOLBAR_CLASS>
                        <a id="open-public-search" class="vk-ui-icon-button" data-state="enabled"
                            aria-label="Tìm tác phẩm hoặc tác giả" aria-expanded="false"
                            href=move || context.with(|ctx| ctx.search_in(SearchScope::All).href(None))
                            on:click=move |event: leptos::ev::MouseEvent| {
                                if enhanced.get_untracked() && event.button() == 0 && !event.ctrl_key()
                                    && !event.meta_key() && !event.shift_key() && !event.alt_key()
                                {
                                    event.prevent_default();
                                    open_search.run(());
                                }
                            }><Icon name=IconName::Search /></a>
                    </div>
                </header>
                <div data-nosnippet="" class="vk-discovery-mode-row">
                    <ExploreModes mode access />
                    // One sheet per mode, not per URL: a root choice moves the URL and the sheet stays.
                    <Show when=move || content.with(|ctx| ctx.mode == ExploreMode::Works)>
                        <filters::DiscoveryFilters context=content search_open />
                    </Show>
                </div>
            </Show>
            <Show when=move || search_open.get()>
                <div data-nosnippet="" id="discovery-search-dock">
                    <h1 class="vk-ui-visually-hidden">"Tìm kiếm"</h1>
                    <DiscoverySearch context authors=authored dock=search_dock />
                    <div class="vk-discovery-search-navigation">
                        <SearchScopes context search_open dock=search_dock />
                        <Show when=move || context.with(|ctx| {
                                ctx.mode == ExploreMode::Works && ctx.scope != Some(SearchScope::Authors)
                            })>
                            <filters::DiscoveryFilters context search_open search_mode=true />
                        </Show>
                    </div>
                </div>
            </Show>
            <For each=move || [content.get()] key=search::panel_key
                children=move |context| view! { <DiscoveryContent context content author_refresh ranking_stuck /> } />
            <super::legal::AboutVink />
        </div>
    }
}

#[component]
fn DiscoveryContent(
    context: ExploreContext,
    content: Memo<ExploreContext>,
    author_refresh: RwSignal<u64>,
    ranking_stuck: RwSignal<bool>,
) -> AnyView {
    if context.scope.is_none() {
        match context.mode {
            ExploreMode::Following => return view! { <feed::FollowingFeed context /> }.into_any(),
            ExploreMode::Ranking => {
                return view! { <RankingNavigation ranking_stuck /> }.into_any();
            }
            ExploreMode::Works if context.query.q.trim().is_empty() => {
                let works = results::works_for(&context);
                let heading = results::work_header(context.clone(), works);
                return view! {
                    <Suspense fallback=|| ()>{heading}</Suspense>
                    <results::WorkResults context works />
                }
                .into_any();
            }
            ExploreMode::Works => (),
        }
    }
    if context.scope == Some(SearchScope::All) && context.query.q.trim().is_empty() {
        return view! {
            <Title text="Tìm kiếm · Vink" />
            <super::PublicHead title="Tìm kiếm".to_string() description="Tìm tác phẩm và tác giả trên Vink.".to_string()
                canonical=crate::canonical_url(&context.href(None)) />
        }.into_any();
    }
    view! { <search::SearchResults content author_refresh /> }.into_any()
}

#[component]
fn SearchScopes(
    context: Memo<ExploreContext>,
    search_open: Memo<bool>,
    dock: SearchDock,
) -> impl IntoView {
    let navigate = leptos_router::hooks::use_navigate();
    // The link itself carries the text in the field, so opening it in a new tab agrees too.
    let href = move |scope| {
        context.with(|context| context.search_for(scope, dock.buffer.get()).href(None))
    };
    let links = [
        (SearchScope::All, "Tất cả"),
        (SearchScope::Works, "Tác phẩm"),
        (SearchScope::Authors, "Tác giả"),
    ];
    view! {
        <nav class="vk-search-scopes" aria-label="Phạm vi tìm kiếm">
            {links.into_iter().map(move |(scope, label)| {
                let navigate = navigate.clone();
                view! {
                <a class="vk-discovery-option" id=format!("search-scope-{}", scope.param())
                    href=move || href(scope)
                    on:click=move |event: leptos::ev::MouseEvent| {
                        if event.button() != 0 || event.ctrl_key() || event.meta_key()
                            || event.shift_key() || event.alt_key()
                        {
                            return;
                        }
                        event.prevent_default();
                        let settled = dock.commit_composition();
                        let planned = context.with_untracked(|ctx| {
                            navigation::plan_scope_click(
                                ctx,
                                scope,
                                dock.buffer.get_untracked(),
                                settled,
                                dock.replaces_history(),
                            )
                        });
                        if let Some(target) = planned {
                            navigate(&target.href, leptos_router::NavigateOptions {
                                replace: target.replace, scroll: target.scroll, ..Default::default()
                            });
                        }
                    }
                    aria-current=move || {
                        let active = context.with(|context| context.scope.unwrap_or(
                            if search_open.get() { SearchScope::Works } else { SearchScope::All }
                        ));
                        (active == scope).then_some("page")
                    }>
                    <span>{label}</span>
                </a>
            }}).collect_view()}
        </nav>
    }
}

#[component]
fn RankingNavigation(ranking_stuck: RwSignal<bool>) -> impl IntoView {
    #[cfg(all(feature = "wasm-split", feature = "csr", target_family = "wasm"))]
    return crate::split_routes::ranking(ranking_stuck);
    #[cfg(not(all(feature = "wasm-split", feature = "csr", target_family = "wasm")))]
    ranking_content(ranking_stuck)
}

pub(crate) fn ranking_content(ranking_stuck: RwSignal<bool>) -> impl IntoView {
    let params = use_query_map();
    let growth = Memo::new(move |_| params.read().get("board").as_deref() == Some("growth"));
    let month = Memo::new(move |_| params.read().get("calendar").as_deref() == Some("month"));
    let controls_ref = NodeRef::<leptos::html::Div>::new();
    #[cfg(feature = "browser")]
    {
        use wasm_bindgen::{JsCast, closure::Closure};
        Effect::new(move |_| {
            let Some(node) = controls_ref.get() else {
                return;
            };
            let callback =
                Closure::<dyn FnMut(js_sys::Array)>::new(move |entries: js_sys::Array| {
                    let Some(entry) = entries
                        .get(0)
                        .dyn_into::<web_sys::IntersectionObserverEntry>()
                        .ok()
                    else {
                        return;
                    };
                    let stuck =
                        !entry.is_intersecting() && entry.bounding_client_rect().bottom() <= 72.0;
                    let _ = ranking_stuck.try_set(stuck);
                });
            let options = web_sys::IntersectionObserverInit::new();
            options.set_root_margin("-72px 0px 0px 0px");
            if let Ok(observer) = web_sys::IntersectionObserver::new_with_options(
                callback.as_ref().unchecked_ref(),
                &options,
            ) {
                observer.observe(&node);
                let cleanup = send_wrapper::SendWrapper::new((observer, callback));
                on_cleanup(move || {
                    let (observer, _callback) = cleanup.take();
                    observer.disconnect();
                    let _ = ranking_stuck.try_set(false);
                });
            }
        });
    }
    #[cfg(not(feature = "browser"))]
    let _ = ranking_stuck;
    view! {
        <Title text="Xếp hạng tác giả · Vink" />
        {move || {
            let path = if growth.get() && month.get() { "/?mode=ranking&board=growth&calendar=month" } else if growth.get() {
                "/?mode=ranking&board=growth"
            } else { ExploreMode::RANKING_HREF };
            view! { <super::PublicHead title="Xếp hạng tác giả".to_owned()
                description="Bảng xếp hạng tác giả trên Vink.".to_owned() canonical=crate::canonical_url(path) /> }
        }}
        <div node_ref=controls_ref data-nosnippet="" class="vk-ranking-controls">
            <nav class="vk-ranking-metrics" aria-label="Bảng xếp hạng tác giả">
                <vink_ui::PlainTooltip id="ranking-growth-tooltip" text=Signal::stored("Xếp theo điểm từ Thấm và Ưng trong kỳ".to_owned()) compact=true prefer_above=true>
                    <a id="ranking-metric-growth" class="vk-ranking-choice" href="/?mode=ranking&board=growth" aria-describedby="ranking-growth-tooltip"
                        aria-current=move || growth.get().then_some("page")>
                        <Icon name=IconName::TrendingUp /><span>"Đang lên"</span>
                    </a>
                </vink_ui::PlainTooltip>
                <vink_ui::PlainTooltip id="ranking-rating-tooltip" text=Signal::stored("Xếp theo Ấn hiện tại".to_owned()) compact=true>
                    <a id="ranking-metric-rating" class="vk-ranking-choice" href=ExploreMode::RANKING_HREF aria-describedby="ranking-rating-tooltip"
                        aria-current=move || (!growth.get()).then_some("page")>
                        <Icon name=IconName::MilitaryTech /><span>"Đánh giá cao"</span>
                    </a>
                </vink_ui::PlainTooltip>
            </nav>
            <Show when=move || growth.get()>
                <div class="vk-ranking-period-row">
                    <nav class="vk-ranking-period" aria-label="Kỳ tăng trưởng">
                        <a class="vk-ranking-choice" href="/?mode=ranking&board=growth"
                            aria-current=move || (!month.get()).then_some("page")>"Tuần này"</a>
                        <a class="vk-ranking-choice" href="/?mode=ranking&board=growth&calendar=month"
                            aria-current=move || month.get().then_some("page")>"Tháng này"</a>
                    </nav>
                    <vink_ui::TooltipIconButton id="ranking-growth-help" icon=IconName::InfoOutline
                        label="Giải thích điểm Tăng trưởng"
                        tooltip="Điểm ghi nhận từ Thấm và Ưng trong kỳ đang xem, không phải mức tăng của Ấn hay phần trăm."
                        touch_disclosure=true compact=true prefer_above=true fallback_dialog=true />
                </div>
            </Show>
        </div>
        <For each=move || [if !growth.get() { ("rating","week") } else if month.get() { ("growth","month") } else { ("growth","week") }]
            key=Clone::clone children=|(metric, calendar)| view! {
                <super::reputation::RankingBoard metric calendar />
            } />
    }
}

fn is_mobile_search() -> bool {
    #[cfg(feature = "browser")]
    {
        is_narrow_viewport()
    }
    #[cfg(not(feature = "browser"))]
    {
        false
    }
}

#[component]
fn TagDiscovery(context: ExploreContext) -> impl IntoView {
    let works = results::works_for(&context);
    let heading = results::work_header(context.clone(), works);
    let route = Memo::new({
        let context = context.clone();
        move |_| context.clone()
    });
    view! {
        <div id="explore" class="vk-explore vk-discovery vk-discovery--tag">
            <div class=EXPLORE_TOP_CLASS>
                <vink_ui::BackLink href="/" label="Khám phá" show_destination=true />
                <Suspense fallback=|| view! { <header id="explore-heading" class=results::EXPLORE_HEADING_CLASS>
                    <Heading level=HeadingLevel::H1 role=TypeRole::Title><span data-nosnippet="">"Đang mở thẻ…"</span></Heading>
                </header> }>
                    {heading}
                </Suspense>
                <div data-nosnippet="" class=DISCOVERY_TOOLBAR_CLASS><DiscoverySearch context=route /></div>
            </div>
            <results::WorkResults context works />
            <super::legal::AboutVink />
        </div>
    }
}

#[component]
fn ExploreBrand() -> impl IntoView {
    view! {
        <div id="discovery-tools" class="vk-discovery-tools flex-none items-center"><a class="vk-brand" href="/" aria-label="Vink — trang chủ">
            <span class="vk-brand__lockup" aria-hidden="true"></span></a></div>
    }
}

/// These are URL destinations, with native link and history behavior before and after hydration.
#[component]
fn ExploreModes(mode: Memo<ExploreMode>, access: Memo<FollowingAccess>) -> impl IntoView {
    let ranking_enabled = api::reputation_reads_enabled();
    view! {
        <nav class="vk-explore-modes" aria-label="Chế độ Khám phá">
            <a id="explore-mode-works" href="/"
                aria-current=move || (mode.get() == ExploreMode::Works).then_some("page")>
                "Tất cả"
            </a>
            <Show when=move || access.get().admits()>
                <a id="explore-mode-following" href=ExploreMode::FOLLOWING_HREF
                    aria-current=move || (mode.get() == ExploreMode::Following).then_some("page")>
                    "Đang theo dõi"
                </a>
            </Show>
            {ranking_enabled.then(|| view! {
                <a id="explore-mode-ranking" href=ExploreMode::RANKING_HREF
                    aria-current=move || (mode.get() == ExploreMode::Ranking).then_some("page")>
                    "Xếp hạng"
                </a>
            })}
        </nav>
    }
}

#[derive(Clone, Copy)]
struct SearchDock {
    close: Callback<()>,
    clear: Callback<()>,
    author_refresh: RwSignal<u64>,
    buffer: RwSignal<String>,
    composing: StoredValue<bool>,
    browse_scroll_y: RwSignal<Option<f64>>,
}

impl SearchDock {
    /// A tap may leave the field focused with a word still being composed. Leaving the field
    /// commits that word instead of dropping it. False while the input method still holds it.
    fn commit_composition(self) -> bool {
        #[cfg(feature = "browser")]
        if self.composing.get_value()
            && let Some(field) = document()
                .get_element_by_id("public-query")
                .and_then(|field| {
                    wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(field).ok()
                })
        {
            let _ = field.blur();
        }
        !self.composing.get_value()
    }

    /// On a phone, a search opened from browse stays one history entry: Back returns to browse.
    fn replaces_history(self) -> bool {
        is_mobile_search() && self.browse_scroll_y.with_untracked(Option::is_some)
    }
}

#[component]
fn DiscoverySearch(
    context: Memo<ExploreContext>,
    #[prop(optional)] authors: Option<Memo<bool>>,
    #[prop(optional)] dock: Option<SearchDock>,
) -> impl IntoView {
    let is_tag = context.with_untracked(|context| context.tag_page.is_some());
    let buffer = dock.map(|dock| dock.buffer).unwrap_or_else(|| {
        RwSignal::new(context.with_untracked(|context| context.query.q.clone()))
    });
    let action = context.with_untracked(|context| {
        context
            .tag_page
            .as_deref()
            .map(|slug| context.tag_path(slug))
            .unwrap_or_else(|| "/".into())
    });
    let mode = Memo::new(move |_| {
        context.with(|context| match context.mode {
            ExploreMode::Works => "",
            ExploreMode::Following => "following",
            ExploreMode::Ranking => "ranking",
        })
    });
    let scope = Memo::new(move |_| {
        context.with(|context| {
            context.scope.unwrap_or(if context.query.q.is_empty() {
                SearchScope::All
            } else {
                SearchScope::Works
            })
        })
    });
    let hidden_tags = Memo::new(move |_| {
        context.with(|context| {
            context
                .query
                .tags
                .iter()
                .filter(|tag| Some(*tag) != context.tag_page.as_ref())
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let without_query = Signal::derive(move || {
        let mut next = context.get();
        next.query.q.clear();
        next.query.cursor = None;
        if !is_tag {
            next.scope = Some(scope.get());
        }
        next.href(None)
    });
    let navigate = leptos_router::hooks::use_navigate();
    let clear = {
        let navigate = navigate.clone();
        move |()| {
            if let Some(dock) = dock {
                dock.clear.run(());
            } else {
                navigate(&without_query.get_untracked(), Default::default());
                focus_recovery("public-query");
            }
        }
    };
    let submit = move |event: leptos::ev::SubmitEvent| {
        let Ok(data) = leptos::form::form_data_from_event(&event) else {
            return;
        };
        event.prevent_default();
        let q = data.get("q").as_string().unwrap_or_default();
        let action = context.with_untracked(|ctx| {
            navigation::plan_submit_search(
                ctx,
                is_tag,
                scope.get_untracked(),
                q,
                authors.is_some_and(|authors| authors.get_untracked()),
                dock.is_some_and(|dock| dock.composing.get_value()),
                dock.is_some_and(SearchDock::replaces_history),
            )
        });
        match action {
            navigation::SubmitAction::IgnoreComposing => (),
            navigation::SubmitAction::RefreshAuthors { focus_scope } => {
                focus_submitted_results(&data, focus_scope);
                if let Some(dock) = dock {
                    dock.author_refresh.update(|generation| *generation += 1);
                }
            }
            navigation::SubmitAction::Navigate {
                target,
                focus_scope,
            } => {
                focus_submitted_results(&data, focus_scope);
                navigate(
                    &target.href,
                    leptos_router::NavigateOptions {
                        replace: target.replace,
                        scroll: target.scroll,
                        ..Default::default()
                    },
                );
            }
        }
    };
    view! {
        <form method="get" action=action on:submit=submit role="search"
            id="public-search"
            class="vk-public-search [min-inline-size:0] [max-inline-size:none]">
            {(!is_tag).then(|| view! {
                <HiddenField name="search" value=Signal::derive(move || scope.get().param().to_owned()) />
                <Show when=move || !mode.get().is_empty()>
                    <HiddenField name="mode" value=Signal::derive(move || mode.get().to_owned()) />
                </Show>
            })}
            {move || hidden_tags.get().into_iter().map(|tag| view! {
                <HiddenField name="tag" value=Signal::stored(tag) />
            }).collect_view()}
            <SearchBar id="public-query"
                label=if is_tag { "Tìm trong thẻ" } else { "Tìm tác phẩm hoặc tác giả" }
                placeholder=if is_tag { "Tìm trong thẻ" } else { "Tìm tác phẩm hoặc tác giả" }
                compact_placeholder=if is_tag { "Tìm trong thẻ" } else { "Tìm kiếm" }
                name="q"
                value=buffer
                on_input=move |input: vink_ui::TextInput| {
                    // The field also ends a composition whose end event was lost.
                    if let Some(dock) = dock {
                        dock.composing.set_value(input.composing);
                    }
                    buffer.set(input.value);
                }
                submit_at_end=dock.is_some()
                leading=move || dock.map(|dock| view! {
                    <SearchDockBack id="close-public-search" label="Đóng tìm kiếm" on_press=dock.close />
                })
                clear_href=without_query
                clear_available=Signal::derive(move || context.with(|context| !context.query.q.is_empty()))
                clear_id="clear-public-search"
                on_clear=clear />
        </form>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    #[test]
    fn explore_modes_keep_following_out_of_unconfirmed_ssr() {
        for enabled in [false, true] {
            for entry in [
                ExploreMode::Works,
                ExploreMode::Following,
                ExploreMode::Ranking,
            ] {
                let html = Owner::new().with(|| {
                    provide_context(crate::server::FollowingFeedEnabled(enabled));
                    Session::provide();
                    let mode = Memo::new(move |_| entry);
                    let access = following_access();
                    view! { <ExploreModes mode access /> }.to_html()
                });
                assert!(html.contains(r#"aria-label="Chế độ Khám phá""#));
                assert_eq!(html.matches("<a ").count(), 1, "{html}");
                assert_eq!(
                    html.matches(r#"aria-current="page""#).count(),
                    usize::from(entry == ExploreMode::Works),
                    "{html}"
                );
                assert!(!html.contains("explore-mode-authors"), "{html}");
                assert!(!html.contains("explore-mode-ranking"), "{html}");
                assert!(!html.contains("explore-mode-following"), "{html}");
            }
        }
    }

    #[test]
    fn ranking_navigation_requires_the_reputation_read_flag() {
        let html = Owner::new().with(|| {
            provide_context(crate::server::ReputationReadsEnabled(true));
            Session::provide();
            let mode = Memo::new(|_| ExploreMode::Ranking);
            let access = following_access();
            view! { <ExploreModes mode access /> }.to_html()
        });
        assert!(
            html.contains(r#"href="/?mode=ranking" aria-current="page""#),
            "{html}"
        );
        assert!(!html.contains("explore-mode-authors"), "{html}");
    }

    #[test]
    fn explore_modes_admit_following_only_for_an_enabled_confirmed_member() {
        use crate::session::Standing;
        let member = Standing::Active(crate::contract::CurrentAccount {
            moderation: None,
            avatar: None,
            principal_id: "reader".into(),
            display_name: "Lan".into(),
            notification_scope: None,
            web_push_available: false,
            account_kind: None,
        });
        for enabled in [false, true] {
            for standing in [Standing::Unknown, Standing::Anonymous, member.clone()] {
                for scope in [None, Some("reader/0")] {
                    let active = matches!(standing, Standing::Active(_));
                    let html = Owner::new().with(|| {
                        provide_context(crate::server::FollowingFeedEnabled(enabled));
                        let mut session = Session::provide();
                        // Inject the projections the decision reads, independent of Identity I/O.
                        let standing = standing.clone();
                        session.standing = Memo::new(move |_| standing.clone());
                        session.profile_scope = Memo::new(move |_| scope.map(str::to_owned));
                        provide_context(session);
                        let mode = Memo::new(|_| ExploreMode::Following);
                        let access = following_access();
                        view! { <ExploreModes mode access /> }.to_html()
                    });
                    // A member keeps the link while a fenced scope is rechecked.
                    let visible = enabled && active;
                    assert_eq!(html.contains("explore-mode-following"), visible, "{html}");
                    assert_eq!(html.matches("<a ").count(), 1 + usize::from(visible));
                    assert_eq!(
                        html.matches(r#"aria-current="page""#).count(),
                        usize::from(visible)
                    );
                }
            }
        }
    }
}
