//! TAG-PR-06 page glue. Shared chips/bylines render facts; this module owns GET/URL/focus.
use super::{
    ResponseStatus,
    author_discovery::{AuthorSearch, AuthorSearchRead},
    focus_recovery,
};
use crate::account::Session;
use crate::api::{self, LoadError};
use crate::contract::{PublicTagDto, TagDto, TagList, TagRefDto, WorkCard, WorkList};
use crate::discovery::branch::{Branch, Limit, RootState, Selection};
use crate::discovery::{
    ExploreContext, ExploreMode, ExploreQuery, FollowingAccess, SEARCH_GROUP_LIMIT, SearchScope,
    requested_slug,
};
use crate::public_reads;
use crate::ui::search_dock::SearchDockBack;
use crate::ui::{
    adapters,
    empty_state::{EmptyArtwork, EmptyState},
    patterns::AuthorIdentity,
};
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::{use_params_map, use_query_map};
use vink_ui::{ActionSurface, Button, ButtonVariant, HiddenField, LinkButton, SearchBar};
use vink_ui::{
    Dialog, DialogKind, DismissPolicy, Heading, HeadingLevel, Icon, IconButton, IconName,
    InlineNotice, RecoveryAction, RecoveryIntent, Tone, TypeRole,
};

mod feed;

const EXPLORE_TOP_CLASS: &str = "vk-explore__top flex-wrap items-center gap-x-vk-3 gap-y-vk-2";
const EXPLORE_WORK_LIST_CLASS: &str = "vk-public-list grid p-0 [list-style:none]";
const EXPLORE_HEADING_CLASS: &str = "vk-explore__heading flex-auto [min-inline-size:0]";
const DISCOVERY_TOOLBAR_CLASS: &str =
    "vk-discovery-toolbar ms-auto flex flex-wrap items-center [min-inline-size:0]";

fn query_from(params: &leptos_router::params::ParamsMap) -> ExploreQuery {
    ExploreQuery::new(
        params.get("q").unwrap_or_default(),
        params.get_all("tag").unwrap_or_default(),
        params.get("cursor"),
    )
}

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
                && let Ok(target) = target.dyn_into::<web_sys::HtmlElement>()
            {
                let _ = target.focus();
            }
        });
    }
    #[cfg(not(feature = "browser"))]
    let _ = (data, scope);
}

fn mode_from(params: &leptos_router::params::ParamsMap) -> ExploreMode {
    ExploreMode::from_param(params.get("mode").as_deref())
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
    let params = use_query_map();
    let feed_enabled = api::following_feed_enabled();
    let ranking_enabled = api::reputation_reads_enabled();
    Memo::new(move |_| {
        let params = params.read();
        let scope = SearchScope::from_params(params.get("search").as_deref(), None)
            .filter(|scope| *scope != SearchScope::Authors);
        let mode = match mode_from(&params) {
            ExploreMode::Following if feed_enabled => ExploreMode::Following,
            ExploreMode::Ranking if ranking_enabled && scope.is_some() => ExploreMode::Ranking,
            _ => ExploreMode::Works,
        };
        ExploreContext {
            mode,
            scope,
            query: if scope.is_some() || mode == ExploreMode::Works {
                query_from(&params)
            } else {
                ExploreQuery::default()
            },
            tag_document: None,
            tag_page: params.get("from_tag").filter(|s| !s.is_empty()),
        }
    })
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
pub fn Home() -> impl IntoView {
    view! { <DiscoveryPage /> }
}

#[component]
pub fn PublicTagDetail() -> impl IntoView {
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
pub fn TagDetail() -> impl IntoView {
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
    let requested = Memo::new(
        move |_| match (tag_page.is_none(), mode_from(&params.read())) {
            (true, ExploreMode::Following) => ExploreMode::Following,
            (true, ExploreMode::Ranking) if ranking_enabled => ExploreMode::Ranking,
            _ => ExploreMode::Works,
        },
    );
    let context = Memo::new(move |_| {
        let params = params.read();
        let tag_page = tag_page.map(|slug| slug.get());
        let requested = requested.get();
        let mode = access.get().effective(requested);
        let scope = tag_page
            .is_none()
            .then(|| {
                SearchScope::from_params(
                    params.get("search").as_deref(),
                    params.get("mode").as_deref(),
                )
            })
            .flatten();
        let mut query = if scope.is_some() || mode == ExploreMode::Works {
            query_from(&params)
        } else {
            ExploreQuery::default()
        };
        if let Some(slug) = &tag_page {
            query.tags.push(slug.clone());
            query.tags.sort();
            query.tags.dedup();
        }
        // Summary views never accept a cursor from either provider, and the public fallback
        // of a Following URL keeps its public filters but never a cursor meant for the feed.
        if scope == Some(SearchScope::All) || requested != mode {
            query.cursor = None;
        }
        ExploreContext {
            mode,
            scope,
            query,
            tag_document: document_params
                .read()
                .get("tagId")
                .zip(document_params.read().get("slug")),
            tag_page,
        }
    });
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
    view! { <DiscoverShell context access /> }.into_any()
}

#[component]
fn DiscoverShell(context: Memo<ExploreContext>, access: Memo<FollowingAccess>) -> impl IntoView {
    let mode = Memo::new(move |_| context.with(|context| context.mode));
    let authored =
        Memo::new(move |_| context.with(|context| context.scope == Some(SearchScope::Authors)));
    let location = leptos_router::hooks::use_location();
    let search_open = Memo::new(move |_| {
        context.with(|context| context.scope.is_some() || !context.query.q.is_empty())
            || location.hash.get() == "#tim-kiem"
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
                && next.path() == "/"
            {
                let params = next
                    .query_pairs()
                    .collect::<std::collections::HashMap<_, _>>();
                let value = |key: &str| params.get(key).map(|value| value.as_ref());
                let search = SearchScope::from_params(value("search"), value("mode")).is_some()
                    || next.fragment() == Some("tim-kiem")
                    || (value("mode") != Some("following")
                        && value("q").is_some_and(|q| !q.is_empty()));
                if !search {
                    restore_browse(browse_scroll_y);
                }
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
                if !search_open.get_untracked() {
                    let narrow = is_narrow_viewport();
                    browse_scroll_y.set(narrow.then(|| window().scroll_y().unwrap_or_default()));
                    let href = context
                        .with_untracked(|context| context.search_in(SearchScope::All).href(None));
                    navigate(
                        &href,
                        leptos_router::NavigateOptions {
                            scroll: narrow,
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
            let mut next = context.get_untracked();
            next.scope = None;
            next.query.q.clear();
            next.query.cursor = None;
            navigate(
                &next.href(None),
                leptos_router::NavigateOptions {
                    replace: true,
                    scroll: false,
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
            let mut next = context.get_untracked();
            next.scope = Some(next.scope.unwrap_or(SearchScope::Works));
            let unchanged = next.query.q.is_empty() && next.query.cursor.is_none();
            next.query.q.clear();
            next.query.cursor = None;
            buffer.set(String::new());
            if !unchanged {
                navigate(
                    &next.href(None),
                    leptos_router::NavigateOptions {
                        replace: is_mobile_search(),
                        scroll: false,
                        ..Default::default()
                    },
                );
            } else if next.scope == Some(SearchScope::Authors) {
                author_refresh.update(|generation| *generation += 1);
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
    // Keep the current feed mounted while All has no submitted query.
    let content = Memo::new(move |_| {
        let mut page = context.get();
        if matches!(page.mode, ExploreMode::Works | ExploreMode::Following)
            && page.scope == Some(SearchScope::All)
            && page.query.q.trim().is_empty()
        {
            page.scope = None;
            page.query.q.clear();
        }
        page
    });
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
                    <div id="explore-heading" class=EXPLORE_HEADING_CLASS>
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
                        <DiscoveryFilters context=content search_open />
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
                            <DiscoveryFilters context search_open search_mode=true />
                        </Show>
                    </div>
                </div>
            </Show>
            // Each URL owns its independent reads. A result from a dropped URL
            // has no mounted panel or focus intent to update.
            <For each=move || [content.get()] key=|context| context.href(None)
                children=move |context| view! { <DiscoveryContent context author_refresh ranking_stuck /> } />
            <super::legal::AboutVink />
        </div>
    }
}

#[component]
fn DiscoveryContent(
    context: ExploreContext,
    author_refresh: RwSignal<u64>,
    ranking_stuck: RwSignal<bool>,
) -> AnyView {
    let combined = context.scope == Some(SearchScope::All);
    let query_empty = context.query.q.trim().is_empty();
    if context.scope.is_none() {
        match context.mode {
            ExploreMode::Following => {
                return view! { <feed::FollowingFeed context /> }.into_any();
            }
            ExploreMode::Ranking => {
                return view! { <RankingNavigation ranking_stuck /> }.into_any();
            }
            ExploreMode::Works => (),
        }
    }
    let works =
        matches!(context.scope, None | Some(SearchScope::Works)) || combined && !query_empty;
    let authors = context.scope == Some(SearchScope::Authors) || combined && !query_empty;
    let author_read = authors.then(|| AuthorSearchRead::new(&context));
    let combined_author_read = author_read.filter(|_| combined);
    let author_context = context.clone();
    view! {
        {combined.then(|| view! {
            <Title text="Tìm kiếm · Vink" />
            <super::PublicHead title="Tìm kiếm".to_string() description="Tìm tác phẩm và tác giả trên Vink.".to_string()
                canonical=crate::canonical_url(&context.href(None)) />
        })}
        {works.then(|| {
            let works = works_for(&context);
            let header = (!combined).then(|| work_header(context.clone(), works));
            view! {
                {header.map(|heading| view! { <Suspense fallback=|| ()>{heading}</Suspense> })}
                <WorkResults context works combined_author_read />
            }
        })}
        {author_read.map(|read| view! {
            <AuthorSearch context=author_context read refresh=author_refresh />
        })}
    }
    .into_any()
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
                        if dock.commit_composition() {
                            navigate(&untrack(|| href(scope)), leptos_router::NavigateOptions {
                                replace: dock.replaces_history(), scroll: false, ..Default::default()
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

fn works_for(context: &ExploreContext) -> Resource<(ExploreQuery, Result<WorkList, LoadError>)> {
    let initial_query = context.query.clone();
    api::works_resource(Memo::new(move |_| initial_query.clone()))
}

fn work_header(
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

#[component]
fn TagDiscovery(context: ExploreContext) -> impl IntoView {
    let works = works_for(&context);
    let heading = work_header(context.clone(), works);
    let route = Memo::new({
        let context = context.clone();
        move |_| context.clone()
    });
    view! {
        <div id="explore" class="vk-explore vk-discovery vk-discovery--tag">
            <div class=EXPLORE_TOP_CLASS>
                <vink_ui::BackLink href="/" label="Khám phá" show_destination=true />
                <Suspense fallback=|| view! { <header id="explore-heading" class=EXPLORE_HEADING_CLASS>
                    <Heading level=HeadingLevel::H1 role=TypeRole::Title><span data-nosnippet="">"Đang mở thẻ…"</span></Heading>
                </header> }>
                    {heading}
                </Suspense>
                <div data-nosnippet="" class=DISCOVERY_TOOLBAR_CLASS><DiscoverySearch context=route /></div>
            </div>
            <WorkResults context works />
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
        if dock.is_some_and(|dock| dock.composing.get_value()) {
            return;
        }
        let mut next = context.get_untracked();
        let q = data.get("q").as_string().unwrap_or_default();
        let selected = if is_tag {
            SearchScope::Works
        } else {
            scope.get_untracked()
        };
        focus_submitted_results(&data, selected);
        if authors.is_some_and(|authors| authors.get_untracked())
            && next.query.q == q
            && next.query.cursor.is_none()
        {
            if let Some(dock) = dock {
                dock.author_refresh.update(|generation| *generation += 1);
            }
            return;
        }
        next.query.q = q;
        next.query.cursor = None;
        next.scope = (!is_tag).then_some(selected);
        navigate(
            &next.href(None),
            leptos_router::NavigateOptions {
                replace: dock.is_some_and(SearchDock::replaces_history),
                scroll: false,
                ..Default::default()
            },
        );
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

#[cfg(feature = "browser")]
const SEARCH_TAG_PICKER_ENTRY: &str = "vink-search-tag-picker";

#[cfg(feature = "browser")]
fn search_tag_picker_entry() -> bool {
    window()
        .history()
        .ok()
        .and_then(|history| history.state().ok())
        .and_then(|state| state.as_string())
        .as_deref()
        == Some(SEARCH_TAG_PICKER_ENTRY)
}

/// Where focus lands once a choice that keeps the sheet open (a root, “Tất cả”) has loaded
/// its branch; carries the URL tags it waits for, so an older read never moves focus.
#[derive(Clone, Debug, PartialEq, Eq)]
struct BranchFocus {
    target: BranchTarget,
    tags: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BranchTarget {
    Group,
    All,
}

/// What a sheet choice does after its link: close the sheet, keep it open for the branch, or
/// refuse past the provider's tag limit without changing the URL.
#[derive(Clone, Debug, PartialEq, Eq)]
enum After {
    Close,
    Stay(BranchTarget),
    Refused(String),
}

/// The sheet's own state, shared by the dock and the dialog copies of the form. Server
/// rendering only builds links with it: the fields drive enhanced clicks, focus and retry.
#[derive(Clone, Copy)]
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
struct Sheet {
    open: RwSignal<bool>,
    pending_focus: RwSignal<Option<BranchFocus>>,
    limited: RwSignal<Option<String>>,
    retry_branch: Callback<()>,
    search_mode: bool,
    dismiss_search_picker: Option<Callback<()>>,
    #[cfg(feature = "browser")]
    picker_moved: StoredValue<bool>,
}

type SheetRead = Resource<api::TagSheetRead>;

#[component]
fn DiscoveryFilters(
    context: Memo<ExploreContext>,
    search_open: Memo<bool>,
    #[prop(optional)] search_mode: bool,
) -> impl IntoView {
    let trigger_id = if search_mode {
        "edit-search-tags"
    } else {
        "open-tag-filters"
    };
    // One mount per Khám phá mode: the sheet stays open while a root choice moves the URL.
    let tags = Memo::new(move |_| context.with(|ctx| ctx.query.tags.clone()));
    let previous_read = StoredValue::new(None::<api::TagSheetRead>);
    let sheet_read: SheetRead = api::tag_sheet_resource(tags, previous_read);
    // Hydration also supplies a snapshot the next in-mount navigation can reuse.
    Effect::new(move |_| {
        if let Some(read) = sheet_read.try_get().flatten()
            && read
                .catalog
                .as_ref()
                .is_ok_and(|list| !list.tags.is_empty())
        {
            previous_read.set_value(Some(read));
        }
    });
    let open = RwSignal::new(false);
    let opened_once = StoredValue::new(false);
    let show_picker = move || {
        if open.get_untracked() {
            return;
        }
        // The first open can use SSR/CSR's initial read. A later opening starts a
        // fresh snapshot even when the URL did not change while the sheet was shut.
        if opened_once.get_value() {
            previous_read.set_value(None);
            sheet_read.refetch();
        }
        opened_once.set_value(true);
        open.set(true);
    };
    let pending_focus = RwSignal::new(None::<BranchFocus>);
    let limited = RwSignal::new(None::<String>);
    Effect::watch(move || tags.get(), move |_, _, _| limited.set(None), false);
    #[cfg(feature = "browser")]
    let closing = StoredValue::new(false);
    #[cfg(feature = "browser")]
    let picker_moved = StoredValue::new(false);
    let catalog_retry_ready = super::client_read_action_ready();
    let catalog_retry = Signal::derive(move || super::read_retry_state(catalog_retry_ready.get()));
    let dismiss = move || {
        open.set(false);
        pending_focus.set(None);
    };
    #[cfg(feature = "browser")]
    let finish_moved_picker = move || {
        picker_moved.set_value(false);
        if let Ok(history) = window().history() {
            let _ = history.replace_state(&wasm_bindgen::JsValue::NULL, "");
        }
    };
    let dismiss_picker = move || {
        #[cfg(feature = "browser")]
        if search_mode && search_tag_picker_entry() {
            if closing.get_value() {
                return;
            }
            if picker_moved.get_value() {
                // A root choice replaced the picker entry's URL: consume the entry in place,
                // never step Back past the branch the reader just chose.
                finish_moved_picker();
            } else if let Ok(history) = window().history() {
                closing.set_value(true);
                if history.back().is_ok() {
                    return;
                }
                closing.set_value(false);
            }
        }
        dismiss();
        #[cfg(feature = "browser")]
        if search_mode && document().get_element_by_id(trigger_id).is_some() {
            focus_recovery(trigger_id);
        } else if document().get_element_by_id(trigger_id).is_none() {
            focus_recovery(if search_open.get_untracked() {
                "public-query"
            } else {
                "open-public-search"
            });
        }
    };
    #[cfg(not(feature = "browser"))]
    let _ = search_open;
    #[cfg(feature = "browser")]
    {
        use wasm_bindgen::{JsCast, closure::Closure};
        let guard = expect_context::<crate::navigation::NavigationGuard>();
        let registration = guard.set_overlay(move |reason| {
            if open.get_untracked() {
                if search_mode && reason == vink_ui::CloseReason::Back && !search_tag_picker_entry()
                {
                    closing.set_value(false);
                    dismiss_picker();
                    return false;
                }
                if reason == vink_ui::CloseReason::Navigate {
                    dismiss();
                } else {
                    dismiss_picker();
                }
                true
            } else {
                false
            }
        });
        let on_popstate = Closure::<dyn Fn(web_sys::Event)>::new(move |_| {
            if search_mode && search_tag_picker_entry() {
                closing.set_value(false);
                show_picker();
            }
        });
        let _ = window()
            .add_event_listener_with_callback("popstate", on_popstate.as_ref().unchecked_ref());
        if search_mode && search_tag_picker_entry() {
            show_picker();
        }
        let listener = send_wrapper::SendWrapper::new(on_popstate);
        on_cleanup(move || {
            guard.clear_overlay(registration);
            let listener = listener.take();
            let _ = window()
                .remove_event_listener_with_callback("popstate", listener.as_ref().unchecked_ref());
        });
        // A root or “Tất cả” keeps the sheet open: once its branch has loaded for the URL it
        // chose, focus the branch (or “Tất cả”); a root without children closes like a form.
        Effect::new(move |_| {
            let Some(intent) = pending_focus.try_get().flatten() else {
                return;
            };
            let Some(api::TagSheetRead {
                branch: (read_tags, read),
                ..
            }) = sheet_read.try_get().flatten()
            else {
                return;
            };
            if read_tags != intent.tags || tags.try_get().as_ref() != Some(&intent.tags) {
                return;
            }
            pending_focus.set(None);
            if branch_row_shown(&read, false) {
                let target = match intent.target {
                    BranchTarget::Group => "modal-tag-branch",
                    BranchTarget::All => "modal-tag-all",
                };
                request_animation_frame(move || focus_no_scroll(target));
            } else {
                // The resolved leaf is an applied results URL, including on Back/Forward.
                if search_mode && picker_moved.get_value() && search_tag_picker_entry() {
                    finish_moved_picker();
                }
                open.set(false);
                focus_recovery("community-stream");
            }
        });
    }

    let open_picker = move || {
        #[cfg(feature = "browser")]
        if search_mode
            && !search_tag_picker_entry()
            && let Ok(history) = window().history()
        {
            let _ = history.push_state_with_url(&SEARCH_TAG_PICKER_ENTRY.into(), "", None);
        }
        limited.set(None);
        show_picker();
    };
    let retry_branch = Callback::new(move |()| {
        previous_read.update_value(|cached| {
            if let Some(read) = cached {
                read.branch.1 = None;
            }
        });
        sheet_read.refetch();
    });
    let retry_catalog = move || {
        previous_read.set_value(None);
        sheet_read.refetch();
    };
    let sheet = move |dismiss_search_picker: Option<Callback<()>>| Sheet {
        open,
        pending_focus,
        limited,
        retry_branch,
        search_mode,
        dismiss_search_picker,
        #[cfg(feature = "browser")]
        picker_moved,
    };
    // One render per URL read with every fact it needs, in the same shape SSR produced: the
    // root catalog, what the URL tags name and the selected branch. Until the read for a new URL
    // lands, the sheet keeps describing the tags its facts belong to.
    let form = move |id: &'static str,
                     read: api::TagSheetRead,
                     dismiss_search_picker: Option<Callback<()>>| {
        let sheet = sheet(dismiss_search_picker);
        let Some(mut context) = context.try_get() else {
            return ().into_any();
        };
        context.query.tags = read.branch.0.clone();
        match read.catalog {
            Ok(list) if list.tags.is_empty() => view! {
                <p role="status"><span data-nosnippet="">"Chưa có thẻ để lọc."</span></p>
            }
            .into_any(),
            Ok(list) => view! {
                <FilterForm id context list facts=read.facts branch=read.branch sheet />
            }
            .into_any(),
            Err(_) => view! {
                <div data-nosnippet="" class="vk-discovery-catalog-error grid justify-items-start gap-vk-3">
                    <p role="alert">"Chưa tải được danh mục thẻ. Các thẻ đang áp dụng vẫn được giữ."</p>
                    <Button leading=vink_ui::IconName::Refresh variant=ButtonVariant::Tonal id=if id == "modal" { "retry-tag-catalog".to_owned() } else { format!("{id}-retry-tag-catalog") }
                        state=catalog_retry on_press=move |_| {
                        focus_recovery("tag-picker-title");
                        retry_catalog();
                    }>"Thử lại"</Button>
                </div>
            }
            .into_any(),
        }
    };
    let usable =
        move |read: &api::TagSheetRead| !matches!(&read.catalog, Ok(list) if list.tags.is_empty());
    view! {
        <Transition fallback=|| view! {
            <p class="vk-ui-visually-hidden" role="status" data-testid="tag-catalog-loading"><span data-nosnippet="">"Đang tải danh mục thẻ…"</span></p>
        }>
            <Show when=move || sheet_read.try_with(|read| read.as_ref().is_some_and(usable)).unwrap_or(false)>
                <span class="vk-tag-launcher">
                    <IconButton id=trigger_id icon=IconName::FilterList label=if search_mode { "Lọc thẻ tìm kiếm" } else { "Lọc thẻ" }
                        controls="tag-picker" expanded=Signal::from(open) on_press=move |_| open_picker() />
                </span>
            </Show>
        </Transition>
        <Transition fallback=|| ()>
            // Leaving the Works scope disposes this sheet while a pending render may still run.
            {move || sheet_read.try_get().flatten().filter(usable).map(|read| view! {
                <details id="tag-dock" class="vk-tag-dock">
                    <summary>"Lọc thẻ"</summary>
                    {form("dock", read, None)}
                </details>
            })}
        </Transition>
        <Dialog id="tag-picker" open title="Lọc thẻ" kind=DialogKind::Sheet focus_title=true dismiss=DismissPolicy::EscapeAndOutside
            on_dismiss=move |_| dismiss_picker()
            header_action=move || view! { <IconButton id="close-tag-filters" label="Đóng lọc thẻ" icon=IconName::Close
                surface=ActionSurface::Tonal on_press=move |_| dismiss_picker() /> }>
            <Suspense fallback=|| view! { <crate::ui::PendingRead label="Đang tải danh mục thẻ…" shape=vink_ui::SkeletonShape::Text { lines: 3 } /> }>
                {move || sheet_read.try_get().flatten().map(|read| form("modal", read, search_mode.then_some(Callback::new(move |()| dismiss_picker()))))}
            </Suspense>
        </Dialog>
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
fn WorkResults(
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
        super::restore_public_position(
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
            let url=tag.as_ref().map(|t|crate::canonical_url(&crate::routes::Page::Tag.href(&t.tag_id,Some(&t.label)))).unwrap_or_else(||url.clone());
            let description = tag.map(|t| super::metadata::introduction(t.description.as_deref(),
                || format!("Đọc tác phẩm mang thẻ {} trên Vink.", t.label)))
                .unwrap_or_else(|| "Tìm tác phẩm công khai theo tên, tác giả và thẻ trên Vink.".into());
            view! { <super::PublicHead title=title.get() description canonical=url.clone() /> }.into_any()
        }}
        {site.map(|value| view! { <super::StructuredData value /> })}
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
                            {tag.and_then(|t| t.successor).map(|next| view! { <a class="vk-ui-link" href=crate::routes::Page::Tag.href(&next.tag_id,Some(&next.label))><span data-nosnippet="">{format!("Xem thẻ {}", next.label)}</span></a> })}
                        }.into_any()
                    }
                    None => ().into_any(),
                }}
            </header>
        })}
    }.into_any()
}

#[derive(Clone, Copy)]
enum FilterRead {
    Loading,
    Ready(Signal<WorkList>),
    Failed,
}

#[component]
fn AppliedFilters(context: ExploreContext, read: FilterRead) -> AnyView {
    let tags = context
        .query
        .tags
        .iter()
        .filter(|tag| Some(*tag) != context.tag_page.as_ref())
        .cloned()
        .collect::<Vec<_>>();
    if tags.is_empty() {
        return ().into_any();
    }
    let loading = matches!(read, FilterRead::Loading);
    let mut cleared = context.clone();
    cleared
        .query
        .tags
        .retain(|tag| Some(tag) == context.tag_page.as_ref());
    cleared.query.cursor = None;
    let clear_all = cleared.href(None);
    let several = tags.len() > 1;
    view! {
        <div data-nosnippet="" id="applied-filters" class="vk-applied-filters flex flex-wrap items-start gap-vk-2 [margin-block:0_var(--vk-space-3)]">
            {move || {
                let resolved = match read {
                    FilterRead::Ready(data) => data.with(|list| list.filters.tags.clone()),
                    FilterRead::Loading | FilterRead::Failed => Vec::new(),
                };
                let filter_of = |slug: &str| resolved.iter().find(|filter| filter.requested == requested_slug(slug));
                // A form plus one branch is the V2 shape; anything else is an older AND link
                // and keeps every label with the clear-all recovery.
                let selection = Selection::classify(&tags, |slug| filter_of(slug).and_then(|f| f.tag.as_ref()));
                let legacy = matches!(read, FilterRead::Ready(_)) && several && !selection.structured();
                let chips = tags.iter().map(|slug| {
                    let filter = filter_of(slug);
                    let label = filter.and_then(|filter| filter.tag.as_ref().map(|tag| tag.label.clone())).unwrap_or_else(|| slug.clone());
                    let parent = selection.parent_of(slug).map(|parent| parent.label.clone());
                    let mut without = context.clone();
                    without.query = without.query.without_tag(slug);
                    // TagChip's retired note belongs to drafts. Public filters only explain search.
                    let (status, note) = match filter.map(|f| f.resolution.as_str()) {
                        Some("not_found") => ("problem", Some((IconName::Error, "Không tìm thấy thẻ này."))),
                        Some("retired") => ("retired", Some((IconName::Info, "Thẻ này đã ngừng dùng."))),
                        None if loading => ("loading", None),
                        None if matches!(read, FilterRead::Failed) => ("failed", None),
                        None => ("unknown", None),
                        _ => ("active", None),
                    };
                    // × on a child drops its whole branch: the URL never holds the inferred root.
                    let remove = match &parent {
                        Some(parent) => format!("Bỏ lọc {label}, nhánh {parent}"),
                        None => format!("Bỏ lọc {label}"),
                    };
                    let id = format!("applied-{}", crate::discovery::encode(slug));
                    let note_id = format!("note-{id}");
                    view! {
                        <span class="vk-applied-filter" data-status=status>
                            <a class="vk-applied-tag" id=id href=without.href(None) aria-label=remove
                                aria-describedby=note.map(|_| note_id.clone())>
                                {note.map(|(icon, _)| view! { <Icon name=icon /> })}
                                <span class="vk-applied-tag__label">
                                    {parent.map(|parent| view! { <span class="vk-applied-tag__context">{format!("{parent} ›")}</span>" " })}
                                    {if loading {
                                        view! { <vink_ui::LoadingView variant=vink_ui::LoadingVariant::Shimmer(vink_ui::SkeletonShape::Pill) class:vk-applied-tag__placeholder=true width=96 /> }.into_any()
                                    } else { label.into_any() }}
                                </span>
                                <Icon name=IconName::Close />
                            </a>
                            {note.map(|(_, text)| view! { <span class="vk-applied-tag__note" id=note_id>{text}</span> })}
                        </span>
                    }
                }).collect_view();
                view! {
                    {legacy.then(|| view! { <span>"Bộ lọc cũ · khớp tất cả thẻ"</span> })}
                    {chips}
                }
            }}
            {several.then(|| view! { <a id="clear-applied-tags" class="vk-ui-link vk-applied-filters__clear inline-flex items-center px-vk-2" href=clear_all>"Xóa lọc"</a> })}
        </div>
    }.into_any()
}

fn tag_reference(tag: &TagDto) -> TagRefDto {
    TagRefDto {
        tag_id: tag.tag_id.clone(),
        label: tag.label.clone(),
        slug: tag.slug.clone(),
    }
}

/// The page a sheet choice leads to: same `q` and scope, the chosen tags, first page.
fn choice_destination(context: &ExploreContext, tags: Vec<String>) -> (String, Vec<String>) {
    let mut next = context.clone();
    next.tag_page = None;
    next.query = ExploreQuery::new(context.query.q.clone(), tags, None);
    (next.href(None), next.query.tags.clone())
}

/// A choice's link, URL tags and follow-up; past the limit the link still names the URL the
/// server refuses (no-JS), while the enhanced sheet reports it at the choice.
fn choice(
    context: &ExploreContext,
    result: Result<Vec<String>, Limit>,
    label: &str,
    after: After,
) -> (String, Vec<String>, After) {
    match result {
        Ok(tags) => {
            let (href, tags) = choice_destination(context, tags);
            (href, tags, after)
        }
        Err(Limit(tags)) => {
            let (href, tags) = choice_destination(context, tags);
            (href, tags, After::Refused(label.to_owned()))
        }
    }
}

#[cfg(feature = "browser")]
fn primary_click(event: &leptos::ev::MouseEvent) -> bool {
    event.button() == 0
        && !event.default_prevented()
        && !(event.meta_key() || event.ctrl_key() || event.shift_key() || event.alt_key())
}

/// Run a sheet choice once its link was activated.
#[cfg(feature = "browser")]
fn run_choice(
    event: &leptos::ev::MouseEvent,
    href: &str,
    tags: &[String],
    after: &After,
    sheet: Sheet,
    navigate: &impl Fn(&str, leptos_router::NavigateOptions),
) {
    if !primary_click(event) {
        return;
    }
    match after {
        After::Refused(label) => {
            event.prevent_default();
            sheet.limited.set(Some(label.clone()));
        }
        After::Stay(target) => {
            event.prevent_default();
            sheet.limited.set(None);
            sheet.pending_focus.set(Some(BranchFocus {
                target: *target,
                tags: tags.to_vec(),
            }));
            if sheet.search_mode && search_tag_picker_entry() {
                // Keep the picker's history entry while the reader narrows within the sheet.
                sheet.picker_moved.set_value(true);
                navigate(
                    href,
                    leptos_router::NavigateOptions {
                        replace: true,
                        scroll: false,
                        state: leptos_router::location::State::new(Some(
                            SEARCH_TAG_PICKER_ENTRY.into(),
                        )),
                        ..Default::default()
                    },
                );
            } else {
                navigate(
                    href,
                    leptos_router::NavigateOptions {
                        scroll: false,
                        ..Default::default()
                    },
                );
            }
        }
        After::Close => {
            if let Some(dismiss) = sheet.dismiss_search_picker
                && search_tag_picker_entry()
            {
                event.prevent_default();
                let same_destination = window()
                    .location()
                    .href()
                    .ok()
                    .and_then(|current| url::Url::parse(&current).ok())
                    .is_some_and(|current| current.join(href).is_ok_and(|next| next == current));
                if same_destination {
                    // Consume the overlay entry without leaving an identical Back stop.
                    dismiss.run(());
                    return;
                }
                sheet.picker_moved.set_value(false);
                sheet.open.set(false);
                sheet.pending_focus.set(None);
                navigate(
                    href,
                    leptos_router::NavigateOptions {
                        replace: true,
                        scroll: false,
                        ..Default::default()
                    },
                );
                focus_recovery("community-stream");
                return;
            }
            sheet.open.set(false);
            sheet.pending_focus.set(None);
            focus_recovery("community-stream");
        }
    }
}

/// One GET link of the sheet. Without JavaScript it is the whole interaction; enhanced, a
/// root or “Tất cả” keeps the sheet open (managed navigation leaves the overlay mounted).
#[component]
fn SheetChoice(
    #[prop(into)] id: String,
    #[prop(into)] class: String,
    href: String,
    tags: Vec<String>,
    after: After,
    #[prop(optional)] selected: bool,
    #[prop(optional)] path: bool,
    sheet: Sheet,
    children: Children,
) -> impl IntoView {
    #[cfg(feature = "browser")]
    let navigate = leptos_router::hooks::use_navigate();
    let managed = matches!(after, After::Stay(_) | After::Refused(_));
    #[cfg(not(feature = "browser"))]
    let _ = (&tags, sheet);
    let link = href.clone();
    view! {
        <a class=class id=id href=link aria-current=selected.then_some("true")
            data-path=path.then_some("true")
            data-vink-managed-navigation=managed.then_some("")
            on:click=move |event| {
                #[cfg(feature = "browser")]
                run_choice(&event, &href, &tags, &after, sheet, &navigate);
                #[cfg(not(feature = "browser"))]
                let _ = (event, &href, &after);
            }>
            {children()}
        </a>
    }
}

#[component]
fn FilterForm(
    id: &'static str,
    context: ExploreContext,
    list: TagList,
    facts: Vec<(String, TagDto)>,
    branch: api::BranchPage,
    sheet: Sheet,
) -> impl IntoView {
    let selection = Selection::from_facts(&context.query.tags, &facts);
    // The branch read answers this URL's tags; an older answer never shapes the sheet.
    let (read_tags, read) = branch;
    let read = (read_tags == context.query.tags).then_some(read).flatten();
    let count = context.query.tags.len();
    let legacy = count > 1 && !selection.structured();
    let option = |tag: &TagDto,
                  (href, tags, after): (String, Vec<String>, After),
                  selected: bool,
                  path: bool| {
        let label = tag.label.clone();
        view! {
            <SheetChoice id=format!("{id}-tag-{}", tag.tag_id) class="vk-discovery-option" href tags after selected path sheet>
                <span>{label}</span>
            </SheetChoice>
        }
    };
    let forms = list
        .tags
        .iter()
        .filter(|tag| tag.facet == "form")
        .map(|tag| {
            let chosen = choice(
                &context,
                selection.choose_form(&tag_reference(tag)),
                &tag.label,
                After::Close,
            );
            option(tag, chosen, selection.form_selected(&tag.tag_id), false)
        })
        .collect::<Vec<_>>();
    let roots = list
        .tags
        .iter()
        .filter(|tag| tag.facet == "theme" && tag.parent.is_none())
        .map(|tag| {
            let chosen = choice(
                &context,
                selection.choose_root(&tag_reference(tag)),
                &tag.label,
                After::Stay(BranchTarget::Group),
            );
            let state = selection.root_state(&tag.tag_id);
            option(
                tag,
                chosen,
                state == RootState::Selected,
                state == RootState::Path,
            )
        })
        .collect::<Vec<_>>();
    let (clear_href, clear_tags) = choice_destination(&context, Vec::new());
    let branch = selection.branch();
    let branch_open = branch.is_some();
    let child_selected = branch.as_ref().is_some_and(|branch| branch.child.is_some());
    // “Bỏ lọc <cha>” already clears a lone branch: one control per action.
    let row_shown = branch_open && branch_row_shown(&read, child_selected);
    view! {
        <div data-nosnippet="" class="vk-discovery-filter-form grid min-w-0 gap-vk-4" id=format!("{id}-tag-form")>
            {legacy.then(|| view! { <p class="vk-discovery-legacy">{format!("Bộ lọc cũ · khớp tất cả {count} thẻ đang áp dụng")}</p> })}
            // A pending SSR render can outlive the sheet that owns this warning.
            {move || sheet.limited.try_get().flatten().map(|label| view! {
                <p id=format!("{id}-tag-limit") class="vk-discovery-limit" role="alert">
                    {format!("Đã đủ {} thẻ. Bỏ bớt một thẻ đang áp dụng trước khi chọn {label}.", crate::discovery::branch::MAX_FILTER_TAGS)}
                </p>
            })}
            {(!forms.is_empty()).then(|| view! {
                <fieldset class="m-0 min-w-0 p-0 [border:0]">
                    <legend class="mb-vk-2 font-vk-role-label">"Dạng bài"</legend>
                    <div class="vk-discovery-options flex flex-wrap gap-vk-2">{forms}</div>
                </fieldset>
            })}
            {(!roots.is_empty() || branch_open).then(|| view! {
                <fieldset class="m-0 min-w-0 p-0 [border:0]">
                    <legend class="mb-vk-2 font-vk-role-label">"Chủ đề"</legend>
                    <div class="vk-discovery-options flex flex-wrap gap-vk-2">{roots}</div>
                    {branch.map(|branch| view! { <BranchRow id branch read selection=selection.clone() context=context.clone() sheet /> })}
                </fieldset>
            })}
            {list.truncated.then(|| view! { <p>"Danh mục đang hiển thị 200 thẻ đầu. Thẻ khác vẫn có thể mở từ tác phẩm hoặc đường dẫn riêng."</p> })}
            {
                (count > 1 || (count == 1 && !row_shown)).then(|| view! {
                    <div class="vk-discovery-sheet-footer">
                        <SheetChoice id=format!("{id}-clear-tags") class="vk-ui-link vk-discovery-clear"
                            href=clear_href tags=clear_tags after=After::Close sheet>"Xóa lọc"</SheetChoice>
                    </div>
                })
            }
        </div>
    }
}

type BranchAnswer = Option<(TagRefDto, Result<TagList, LoadError>)>;

/// The branch row renders while it has children, a selected child, more pages or a failure to
/// retry; a root without children (or no longer active) has no row and no empty heading.
fn branch_row_shown(read: &BranchAnswer, child_selected: bool) -> bool {
    match read {
        None | Some((_, Err(LoadError::NotFound))) => false,
        Some((_, Err(_))) => true,
        Some((_, Ok(list))) => child_selected || list.truncated || !list.tags.is_empty(),
    }
}

#[component]
fn BranchRow(
    id: &'static str,
    branch: Branch,
    read: BranchAnswer,
    selection: Selection,
    context: ExploreContext,
    sheet: Sheet,
) -> AnyView {
    if !branch_row_shown(&read, branch.child.is_some()) {
        return ().into_any();
    }
    let root = branch.root.clone();
    let (without_href, without_tags) =
        choice_destination(&context, selection.without_branch(&root));
    let clear = view! {
        <SheetChoice id=format!("{id}-tag-branch-clear") class="vk-ui-link vk-discovery-branch__clear"
            href=without_href tags=without_tags after=After::Close sheet>
            {format!("Bỏ lọc {}", root.label)}
        </SheetChoice>
    }
    .into_any();
    let body = match read {
        Some((_, Ok(list))) => {
            let (all_href, all_tags, all_after) = choice(
                &context,
                selection.choose_root(&root),
                &root.label,
                After::Stay(BranchTarget::All),
            );
            // A deep-linked child past the first page still shows, right after “Tất cả”.
            let pinned = branch
                .child
                .clone()
                .filter(|child| !list.tags.iter().any(|tag| tag.tag_id == child.tag_id));
            let children = pinned
                .into_iter()
                .map(|child| TagDto {
                    tag_id: child.tag_id,
                    facet: "theme".into(),
                    label: child.label,
                    slug: child.slug,
                    description: None,
                    status: "active".into(),
                    successor: None,
                    parent: Some(root.clone()),
                })
                .chain(list.tags)
                .map(|tag| {
                    let (href, tags, after) = choice(&context, selection.choose_child(&tag_reference(&tag), &root), &tag.label, After::Close);
                    let selected = selection.child_selected(&tag.tag_id);
                    let label = tag.label;
                    view! {
                        <SheetChoice id=format!("{id}-tag-{}", tag.tag_id) class="vk-discovery-option" href tags after selected sheet>
                            <span>{label}</span>
                        </SheetChoice>
                    }
                })
                .collect_view();
            view! {
                <div class="vk-discovery-options flex flex-wrap gap-vk-2">
                    <SheetChoice id=format!("{id}-tag-all") class="vk-discovery-option" href=all_href tags=all_tags after=all_after
                        selected=branch.child.is_none() sheet>
                        <span>"Tất cả"</span>
                    </SheetChoice>
                    {children}
                </div>
                {list.truncated.then(|| view! { <p>"Đang hiển thị 200 chủ đề con đầu. Chủ đề khác vẫn mở được từ tác phẩm hoặc đường dẫn riêng."</p> })}
            }
            .into_any()
        }
        _ => {
            let scope = branch.child.as_ref().map_or_else(
                || format!("cả nhánh {}", root.label),
                |child| child.label.clone(),
            );
            view! {
                <div data-nosnippet="" class="vk-discovery-catalog-error grid justify-items-start gap-vk-3">
                    <p role="alert">{format!("Chưa tải được chủ đề con. Kết quả vẫn lọc theo {scope}.")}</p>
                    <Button leading=vink_ui::IconName::Refresh variant=ButtonVariant::Tonal id=format!("{id}-retry-tag-branch") on_press=move |_| {
                        focus_recovery(format!("{id}-tag-branch"));
                        sheet.retry_branch.run(());
                    }>"Thử lại"</Button>
                </div>
            }
            .into_any()
        }
    };
    branch_group(id, &root.label, clear, body)
}

fn branch_group(id: &'static str, root: &str, clear: AnyView, body: AnyView) -> AnyView {
    view! {
        <div id=format!("{id}-tag-branch") class="vk-discovery-branch" role="group"
            aria-labelledby=format!("{id}-tag-branch-label") tabindex="-1">
            <div class="vk-discovery-branch__head">
                <p id=format!("{id}-tag-branch-label") class="vk-discovery-branch__label">{format!("Trong {root}")}</p>
                {clear}
            </div>
            {body}
        </div>
    }
    .into_any()
}

#[derive(Clone)]
struct AppendedWorkPage {
    cursor: String,
    works: Vec<WorkCard>,
}

#[derive(Clone, Default)]
struct AppendedWorks {
    pages: Vec<AppendedWorkPage>,
    next_cursor: Option<Option<String>>,
    appending: bool,
    append_error: Option<LoadError>,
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
            focus_recovery("community-stream");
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
    let head_works = Memo::new(move |_| {
        data.with(|list| {
            if combined {
                list.works
                    .iter()
                    .take(SEARCH_GROUP_LIMIT)
                    .cloned()
                    .collect()
            } else {
                list.works.clone()
            }
        })
    });
    let row_context = context.clone();
    let row_entries = Memo::new(move |_| {
        let mut seen = std::collections::HashSet::new();
        let mut entries = Vec::new();
        head_works.with(|works| {
            for work in works {
                if seen.insert(work.work_id.clone()) {
                    entries.push((work.work_id.clone(), row_context.clone()));
                }
            }
        });
        if !combined {
            appended.with(|state| {
                for page in &state.pages {
                    let mut page_context = row_context.clone();
                    page_context.query.cursor = Some(page.cursor.clone());
                    for work in &page.works {
                        if seen.insert(work.work_id.clone()) {
                            entries.push((work.work_id.clone(), page_context.clone()));
                        }
                    }
                }
            });
        }
        entries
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
    let effective_next_cursor = Memo::new(move |_| {
        if combined {
            None
        } else {
            appended.with(|state| match &state.next_cursor {
                Some(cursor) => cursor.clone(),
                None => data.with(|list| list.next_cursor.clone()),
            })
        }
    });
    let continuation = Memo::new(move |_| effective_next_cursor.with(Option::is_some));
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

    let is_restart_error = Memo::new(move |_| {
        appended.with(|state| {
            state.append_error == Some(LoadError::Invalid(crate::api::InvalidRead::RestartCursor))
        })
    });
    let show_next =
        Memo::new(move |_| !is_restart_error.get() && effective_next_cursor.with(Option::is_some));

    #[cfg(feature = "browser")]
    let append = StoredValue::new({
        use crate::api::InvalidRead;
        use crate::read_lifecycle::{Intent, PageChain, ReadOwner};
        const MAX_HYDRATED_PAGES: usize = 4;
        let component_owner = Owner::current();
        let query = context.query.clone();
        let start_chain = move |list: &WorkList| {
            let mut owner = ReadOwner::new(query.clone());
            let mut chain = PageChain::default();
            if let Some(ticket) = owner.begin(Intent::Initial, None) {
                let ids = list.works.iter().map(|work| work.work_id.clone());
                chain.accept_page(&owner, &ticket, ids, list.next_cursor.clone());
                owner.finish(&ticket);
            }
            (owner, chain)
        };
        let paging = RwSignal::new(data.with_untracked(&start_chain));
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
                    let reset = previous.is_some_and(|old| epoch.resets_pages(old.5));
                    if reset || *gone || invalid.is_some() {
                        // Storage/withdrawal fences also cover rows
                        // outside the observed head, even while the tab is hidden.
                        appended.set(AppendedWorks::default());
                        displayed.set(list.clone());
                        paging.set(start_chain(list));
                        rebuilding.set(false);
                        return;
                    }
                    if previous.is_some_and(|old| old.5 != *epoch) {
                        // A persisted pageshow invalidates author facts, not the
                        // work order. Redact both the displayed head and tail now,
                        // then revalidate every page under the new epoch.
                        crate::pages::list_position::preserve(
                            "#public-results .vk-public-row",
                            "community-stream",
                        );
                        displayed.update(|list| {
                            list.works
                                .iter_mut()
                                .for_each(public_reads::clear_card_attribution);
                        });
                        appended.update(|tail| {
                            for page in &mut tail.pages {
                                page.works
                                    .iter_mut()
                                    .for_each(public_reads::clear_card_attribution);
                            }
                        });
                    }
                    if *pending {
                        paging.update(|(owner, _)| owner.invalidate());
                        appended.update(|state| state.appending = false);
                        rebuilding.set(false);
                        return;
                    }
                    if *failure {
                        return;
                    }
                    let depth = appended.with_untracked(|state| state.pages.len());
                    let mut fresh = start_chain(list);
                    if depth == 0 || fresh.1.next_cursor.is_none() {
                        crate::pages::list_position::preserve(
                            "#public-results .vk-public-row",
                            "community-stream",
                        );
                        paging.set(fresh);
                        appended.set(AppendedWorks::default());
                        displayed.set(list.clone());
                        rebuilding.set(false);
                        return;
                    }
                    rebuilding.set(true);
                    let Some(flight) = replay.begin(false) else {
                        return;
                    };
                    let list = list.clone();
                    let epoch = *epoch;
                    let task = async move {
                        let mut tail = AppendedWorks::default();
                        for _ in 0..depth {
                            let Some(cursor) = fresh.1.next_cursor.clone() else {
                                break;
                            };
                            let Some(ticket) = fresh.0.begin(Intent::Append, Some(cursor.clone()))
                            else {
                                return;
                            };
                            let mut query = ticket.scope.clone();
                            query.cursor = Some(cursor.clone());
                            let result = public_reads::continuation(&query).await;
                            if !replay.accepts(&flight)
                                || checking.try_get_untracked() != Some(false)
                                || fence.try_get_untracked() != Some(epoch)
                            {
                                return;
                            }
                            match result {
                                Ok(page)
                                    if fresh.1.accept_page(
                                        &fresh.0,
                                        &ticket,
                                        page.works.iter().map(|w| w.work_id.clone()),
                                        page.next_cursor.clone(),
                                    ) =>
                                {
                                    tail.next_cursor = Some(page.next_cursor);
                                    tail.pages.push(AppendedWorkPage {
                                        cursor,
                                        works: page.works,
                                    });
                                }
                                other => {
                                    tail.append_error =
                                        Some(other.err().unwrap_or(LoadError::Invalid(
                                            InvalidRead::RestartCursor,
                                        )));
                                }
                            }
                            fresh.0.finish(&ticket);
                            if tail.append_error.is_some() {
                                break;
                            }
                        }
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
                        owner.with(|| leptos::task::spawn_local_scoped_with_cancellation(task));
                    }
                },
                false,
            );
        }
        move || -> bool {
            if refreshing.get_untracked() {
                return true;
            }
            if combined || paging.with_untracked(|(_, chain)| chain.pages >= MAX_HYDRATED_PAGES) {
                return false;
            }
            let Some(cursor) = effective_next_cursor.get_untracked() else {
                return false;
            };
            if appended.with_untracked(|state| state.pages.is_empty())
                && paging.with_untracked(|(_, chain)| {
                    chain.next_cursor.as_deref() != Some(cursor.as_str())
                })
            {
                paging.update(|(owner, chain)| {
                    if let Some(ticket) = owner.begin(Intent::Initial, None) {
                        data.with_untracked(|list| {
                            let ids = list.works.iter().map(|work| work.work_id.clone());
                            chain.accept_page(owner, &ticket, ids, list.next_cursor.clone());
                        });
                        owner.finish(&ticket);
                    }
                });
            }
            let Some(ticket) = paging
                .try_update(|(owner, _)| owner.begin(Intent::Append, Some(cursor.clone())))
                .flatten()
            else {
                return true;
            };
            appended.update(|state| {
                state.appending = true;
                state.append_error = None;
            });
            let mut next_query = ticket.scope.clone();
            next_query.cursor = Some(cursor.clone());
            let epoch = fence.get_untracked();
            let run_append = async move {
                let outcome = public_reads::continuation(&next_query).await;
                if checking.try_get_untracked() != Some(false)
                    || fence.try_get_untracked() != Some(epoch)
                    || paging.try_with_untracked(|(owner, _)| owner.accepts(&ticket)) != Some(true)
                {
                    return;
                }
                let mut focus_row: Option<Option<String>> = None;
                let mut focus_restart = false;
                appended.update(|state| {
                    state.appending = false;
                    match outcome {
                        Ok(page) => {
                            let first_new_id = page.works.first().map(|work| work.work_id.clone());
                            let accepted = paging
                                .try_update(|(owner, chain)| {
                                    chain.accept_page(
                                        owner,
                                        &ticket,
                                        page.works.iter().map(|work| work.work_id.clone()),
                                        page.next_cursor.clone(),
                                    )
                                })
                                .unwrap_or(false);
                            if accepted {
                                let ended = page.next_cursor.is_none();
                                state.next_cursor = Some(page.next_cursor);
                                if !page.works.is_empty() {
                                    state.pages.push(AppendedWorkPage {
                                        cursor: cursor.clone(),
                                        works: page.works,
                                    });
                                }
                                if ended
                                    && document()
                                        .active_element()
                                        .is_some_and(|el| el.id() == "public-next")
                                {
                                    focus_row = Some(first_new_id);
                                }
                            } else {
                                state.append_error =
                                    Some(LoadError::Invalid(InvalidRead::RestartCursor));
                                focus_restart = document()
                                    .active_element()
                                    .is_some_and(|el| el.id() == "public-next");
                            }
                        }
                        Err(error) => {
                            let is_restart =
                                error == LoadError::Invalid(InvalidRead::RestartCursor);
                            state.append_error = Some(error);
                            if is_restart
                                && document()
                                    .active_element()
                                    .is_some_and(|el| el.id() == "public-next")
                            {
                                focus_restart = true;
                            }
                        }
                    }
                });
                paging.update(|(owner, _)| {
                    owner.finish(&ticket);
                });
                if let Some(id) = focus_row {
                    focus_appended_work_row(id);
                } else if focus_restart {
                    focus_recovery("public-first");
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
                            effective_next_cursor.with(Option::is_some)
                            || (empty.get() && !unavailable_tag.get() && has_cursor)
                            || appended.with(|state| state.append_error.is_some())
                        )>
                            <nav class="vk-public-pagination flex-wrap items-center gap-vk-4 [margin-block:var(--vk-space-6)]" aria-label="Trang kết quả">
                                {
                                    let page_context = page_context.clone();
                                    move || appended.with(|state| state.append_error.as_ref().map(|error| {
                                        let is_restart = *error == LoadError::Invalid(crate::api::InvalidRead::RestartCursor);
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
                                        <Show when=move || show_next.get()>
                                            <div data-nosnippet="" class="flex flex-wrap items-center gap-vk-3">
                                                <a id="public-next" class="vk-ui-link"
                                                    aria-disabled=move || (refreshing.get() || appended.with(|state| state.appending)).then_some("true")
                                                    href={
                                                        let next_context = next_context.clone();
                                                        move || {
                                                            let mut next = next_context.clone();
                                                            next.query.cursor = effective_next_cursor.get();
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
                                        && !is_restart_error.get())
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

pub(super) fn highlighted_text(text: &str, query: &str) -> AnyView {
    crate::search::highlight_spans(text, query)
        .into_iter()
        .map(|(part, matched)| {
            if matched {
                view! { <mark class="vk-search-mark">{part}</mark> }.into_any()
            } else {
                part.into_any()
            }
        })
        .collect_view()
        .into_any()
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
            .or_else(|| {
                appended.with(|state| {
                    state
                        .pages
                        .iter()
                        .flat_map(|page| page.works.iter())
                        .find(|work| work.work_id == id)
                        .cloned()
                })
            })
    });
    view! { <WorkCardRow work_id work cached_unverified context /> }.into_any()
}

/// Shared card for both scopes. The feed's date is first-public, supplied by Publication.
#[component]
fn WorkCardRow(
    work_id: String,
    work: Memo<Option<WorkCard>>,
    cached_unverified: Signal<bool>,
    context: ExploreContext,
) -> impl IntoView {
    #[cfg(feature = "browser")]
    let navigate = leptos_router::hooks::use_navigate();
    #[cfg(feature = "browser")]
    let feed_scope = use_context::<feed::ReturnScope>();
    view! {
        <li id=crate::public_list::work_anchor(&work_id) class="vk-public-row wrap-anywhere" data-work-id=work_id>
            {move || work.get().map(|work| {
                let href = context.reader_href(&work.work_id,(!cached_unverified.get()).then_some(&work.title));
                let title_id = format!("work-title-{}", work.work_id);
                let title_label = title_id.clone();
                #[cfg(feature = "browser")]
                let card_context = context.clone();
                #[cfg(feature = "browser")]
                let return_id = work.work_id.clone();
                #[cfg(feature = "browser")]
                let navigate = navigate.clone();
                let query = context.query.q.clone();
                let author = adapters::card_author(&work, cached_unverified.get());
                let form = work.tags.iter()
                    .find(|tag| tag.facet == "form" && !tag.label.trim().is_empty())
                    .map(|tag| tag.label.clone());
                let excerpt = work
                    .excerpt
                    .clone()
                    .filter(|text| !text.trim().is_empty());
                let stats = adapters::card_stats(work.stats.as_ref(), cached_unverified.get())
                    .map(|(tham, comments, views)| match views {
                        Some(views) => view! {
                            <vink_patterns::PublicWorkStats tham comments views variant=vink_patterns::WorkStatsVariant::Quiet />
                        }.into_any(),
                        None => view! {
                            <vink_patterns::PublicWorkStats tham comments variant=vink_patterns::WorkStatsVariant::Quiet />
                        }.into_any(),
                    });
                #[cfg(feature = "browser")]
                let following = context.mode == ExploreMode::Following;
                let date = work.first_published_at.as_ref()
                    .filter(|s| vink_intl::timestamp_millis(s).is_some())
                    .map(|instant| view! { <vink_patterns::Timestamp class="vk-feed-date" context="Công khai lần đầu"
                        instant=instant.clone() mode=vink_patterns::TimeMode::Date /> });
                #[cfg(feature = "browser")]
                let author_return = work.work_id.clone();
                // Placeholder labels are not author names: never mark them as search matches.
                let author_text = (!author.neutral).then(|| highlighted_text(&author.name, &query));
                let byline = view! {
                    <div class="vk-public-row__byline vk-card-author min-w-0" on:click=move |_event| {
                        #[cfg(feature = "browser")]
                        if following && super::is_primary_link_click(&_event)
                            && event_target::<leptos::web_sys::Element>(&_event)
                                .closest("a[data-profile-return]").ok().flatten().is_some()
                            && let Some(scope) = feed_scope
                        {
                            scope.remember(&author_return);
                        }
                    }>
                        <AuthorIdentity author id=Some(format!("work-{}-author", work.work_id)) name_view=author_text />
                    </div>
                };
                view! {
                    <div class="vk-public-row__card block text-start">
                        <div class="vk-public-row__main min-w-0">
                            // Heading first in the DOM (heading navigation, Tab: work → author).
                            <h2 class="vk-public-row__title m-0 [min-inline-size:0] wrap-anywhere" id=title_id>
                                <a class="vk-public-row__link" href=href aria-labelledby=title_label on:click=move |_event| {
                                    #[cfg(feature = "browser")]
                                    {
                                        if super::is_primary_link_click(&_event) && let Some(scope) = feed_scope {
                                            scope.remember(&return_id);
                                        }
                                        super::remember_public_position(&_event, &card_context, &return_id, &navigate);
                                    }
                                }>{highlighted_text(&work.title, &query)}</a>
                            </h2>
                            {(form.is_some() || date.is_some()).then(|| view! {
                                <div data-nosnippet="" class="vk-public-row__eyebrow wrap-anywhere">
                                    {form.map(|tag| view! { <span class="vk-public-row__tag">{tag}</span> })}
                                    {date}
                                </div>
                            })}
                            {excerpt.map(|text| view! { <p class="wrap-anywhere whitespace-pre-wrap vk-public-row__excerpt">{text}</p> })}
                            <div class="vk-public-row__foot">
                                {byline}
                                {stats}
                            </div>
                        </div>
                    </div>
                }
            })}
        </li>
    }
}

/// At most this many child themes follow the author's tags in the Reader footer (#738).
const READER_CHILD_TAGS: usize = 3;

/// The author's tags, then up to three child themes in the server's order: each identity once,
/// no inferred root and no source badge (Q24).
fn reader_tags(tags: Vec<PublicTagDto>, child_tags: Vec<PublicTagDto>) -> Vec<PublicTagDto> {
    let mut shown = tags;
    let mut children = 0;
    for tag in child_tags {
        if children == READER_CHILD_TAGS {
            break;
        }
        if shown.iter().all(|seen| seen.tag_id != tag.tag_id) {
            shown.push(tag);
            children += 1;
        }
    }
    shown
}

#[component]
pub(super) fn PublicTags(
    tags: Vec<PublicTagDto>,
    #[prop(optional)] child_tags: Vec<PublicTagDto>,
) -> impl IntoView {
    let tags = reader_tags(tags, child_tags);
    // A work without tags renders nothing, so the footer keeps no empty gap (#711).
    (!tags.is_empty()).then(|| view! { <ul class="vk-reader-tags flex flex-wrap [list-style:none] m-0 p-0 gap-vk-2" aria-label="Thẻ tác phẩm">
        {tags.into_iter().map(|tag| view! { <li class="flex min-w-0"><a class="vk-reader-tag" href=crate::routes::Page::Tag.href(&tag.tag_id,Some(&tag.label))><span data-nosnippet="">{tag.label.clone()}</span></a></li> }).collect_view()}
    </ul> })
}

#[component]
fn DiscoveryFailure(
    context: ExploreContext,
    error: LoadError,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> AnyView {
    use crate::api::{InvalidInputField, InvalidRead};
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
        let ready = super::client_read_action_ready();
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
        LoadError::Invalid(InvalidRead::RestartCursor) => (
            "cursor",
            "Trang kết quả không còn hợp lệ",
            "Về trang đầu",
            first.href(None),
        ),
        LoadError::Invalid(InvalidRead::InvalidInput(field)) => match field {
            InvalidInputField::Query => {
                first.query.q.clear();
                (
                    "q",
                    "Từ khóa tìm kiếm không hợp lệ",
                    "Xóa tìm kiếm",
                    first.href(None),
                )
            }
            InvalidInputField::Tag => {
                first.query.tags.clear();
                first.tag_page = None;
                (
                    "tag",
                    "Bộ lọc thẻ không hợp lệ",
                    "Xóa bộ lọc",
                    first.href(None),
                )
            }
            InvalidInputField::Limit => (
                "limit",
                "Số lượng kết quả không hợp lệ",
                "Về Khám phá",
                "/".to_owned(),
            ),
            InvalidInputField::Parameter => (
                "query",
                "Đường dẫn tìm kiếm không hợp lệ",
                "Về Khám phá",
                "/".to_owned(),
            ),
        },
        LoadError::Invalid(InvalidRead::Fallback) => (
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
    use crate::contract::{TagFilter, WorkFilters};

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

    #[cfg(not(feature = "browser"))]
    #[test]
    fn ssr_filter_limit_survives_sheet_disposal() {
        let request = Owner::new();
        request.with(|| {
            let owner = request.child();
            let sheet = owner.with(|| Sheet {
                open: RwSignal::new(true),
                pending_focus: RwSignal::new(None),
                limited: RwSignal::new(Some("Thơ".to_owned())),
                retry_branch: Callback::new(|()| ()),
                search_mode: false,
                dismiss_search_picker: None,
            });
            let render = || {
                let list = TagList {
                    tags: vec![],
                    truncated: false,
                    next_cursor: None,
                    parent: None,
                };
                view! {
                    <FilterForm id="dock" context=context("", None) list facts=vec![]
                        branch=(vec![], None) sheet />
                }
            };
            let active = render().to_html();
            assert!(active.contains("dock-tag-limit") && active.contains("chọn Thơ."));
            let pending = render();
            owner.cleanup();
            let html = pending.to_html();
            assert!(html.contains("dock-tag-form") && !html.contains("dock-tag-limit"));
        });
    }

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
    fn pending_filters_keep_removal_links_but_never_present_failure_as_loading() {
        Owner::new().with(|| {
            let mut query = context("mua", Some("page-2"));
            query.query.tags.push("tho".into());
            let filters = |read| view! { <AppliedFilters context=query.clone() read /> }.to_html();
            let pending = filters(FilterRead::Loading);
            assert!(pending.contains("vk-applied-tag__placeholder"));
            assert!(pending.contains("Bỏ lọc tho"));
            assert!(!pending.contains(">tho<") && !pending.contains("cursor="));
            for read in [
                FilterRead::Failed,
                FilterRead::Ready(Signal::stored(empty())),
            ] {
                let settled = filters(read);
                assert!(
                    !settled.contains("vk-applied-tag__placeholder"),
                    "{settled}"
                );
                assert!(!settled.contains("vk-applied-tag__note"));
                assert!(settled.contains("Bỏ lọc tho"));
            }
        });
    }

    #[test]
    fn public_filter_notes_describe_the_pill_without_draft_instructions() {
        for (resolution, note) in [
            ("not_found", "Không tìm thấy thẻ này."),
            ("retired", "Thẻ này đã ngừng dùng."),
        ] {
            let mut list = empty();
            list.filters.tags.push(TagFilter {
                requested: "tho".into(),
                resolution: resolution.into(),
                tag: None,
            });
            let mut query = context("mua", None);
            query.query.tags.push("tho".into());
            let html = Owner::new().with(|| {
                view! { <AppliedFilters context=query read=FilterRead::Ready(Signal::stored(list)) /> }.to_html()
            });
            let (pill, description) = html.split_once("</a>").unwrap();
            assert!(
                pill.contains("vk-applied-tag") && pill.contains("Bỏ lọc tho"),
                "{html}"
            );
            assert!(pill.contains(r#"aria-describedby="note-applied-tho""#));
            assert!(pill.contains(r#"data-icon="close""#) && pill.contains("q=mua"));
            assert!(description.contains(note) && description.contains(r#"id="note-applied-tho""#));
            assert!(!html.contains("bản nháp") && !html.contains("vk-applied-tag__placeholder"));
        }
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
    fn sheet_choices_keep_q_and_the_other_facet_and_narrow_a_branch_with_minimal_urls() {
        let gia_dinh = TagRefDto {
            tag_id: "r1".into(),
            label: "Gia đình".into(),
            slug: "gia-dinh".into(),
        };
        let tag =
            |id: &str, facet: &str, label: &str, slug: &str, parent: Option<&TagRefDto>| TagDto {
                tag_id: id.into(),
                facet: facet.into(),
                label: label.into(),
                slug: slug.into(),
                description: None,
                status: "active".into(),
                successor: None,
                parent: parent.cloned(),
            };
        let catalog = vec![
            tag("f1", "form", "Thơ", "tho", None),
            tag("f2", "form", "Tản văn", "tan-van", None),
            tag("r1", "theme", "Gia đình", "gia-dinh", None),
            tag("r2", "theme", "Ký ức", "ky-uc", None),
        ];
        let child = tag("c1", "theme", "Tình mẹ", "tinh-me", Some(&gia_dinh));
        let sibling = tag("c2", "theme", "Tình cha", "tinh-cha", Some(&gia_dinh));
        let page = |tags: Vec<TagDto>| TagList {
            tags,
            truncated: false,
            next_cursor: None,
            parent: Some(gia_dinh.clone()),
        };
        let render_with = |id: &'static str, selected: &[&str], read: BranchAnswer| {
            Owner::new().with(|| {
                provide_context(leptos_router::location::RequestUrl::new("/"));
                let mut ctx = context("mua", Some("old-page"));
                ctx.query = ExploreQuery::new(
                    ctx.query.q.clone(),
                    selected.iter().map(|s| (*s).to_owned()).collect(),
                    Some("old-page".into()),
                );
                let mut facts: Vec<(String, TagDto)> = catalog
                    .iter()
                    .map(|t| (t.slug.clone(), t.clone()))
                    .collect();
                facts.push(("tinh-me".into(), child.clone()));
                let sheet = Sheet {
                    open: RwSignal::new(true),
                    pending_focus: RwSignal::new(None),
                    limited: RwSignal::new(None),
                    retry_branch: Callback::new(|()| ()),
                    search_mode: false,
                    dismiss_search_picker: None,
                };
                let list = TagList {
                    tags: catalog.clone(),
                    truncated: false,
                    next_cursor: None,
                    parent: None,
                };
                let branch = (ctx.query.tags.clone(), read);
                view! {
                    <leptos_router::components::Router>
                        <FilterForm id context=ctx list facts branch sheet />
                    </leptos_router::components::Router>
                }
                .to_html()
            })
        };
        let render = |id: &'static str, selected: &[&str]| render_with(id, selected, None);
        let loaded = || {
            Some((
                gia_dinh.clone(),
                Ok(page(vec![child.clone(), sibling.clone()])),
            ))
        };
        for id in ["dock", "modal"] {
            let none = render(id, &[]);
            assert!(none.contains(r#"href="/?q=mua&amp;tag=tho""#), "{none}");
            assert!(
                none.contains(r#"href="/?q=mua&amp;tag=gia-dinh""#),
                "{none}"
            );
            assert!(
                !none.contains("aria-current") && !none.contains("data-path"),
                "{none}"
            );
            assert!(
                !none.contains("Trong ") && !none.contains("old-page"),
                "{none}"
            );
            assert!(!none.contains("Xóa lọc"), "{none}");

            // A form keeps the branch and a root keeps the form: two independent conditions.
            let form = render(id, &["tho"]);
            assert!(
                form.contains(r#"href="/?q=mua&amp;tag=gia-dinh&amp;tag=tho""#),
                "{form}"
            );
            assert!(form.contains(r#"href="/?q=mua&amp;tag=tan-van""#), "{form}");
            assert_eq!(form.matches(r#"aria-current="true""#).count(), 1, "{form}");

            // A root with children: “Tất cả” is current, children narrow with minimal URLs, the
            // root and “Tất cả” keep the sheet open (managed), and “Bỏ lọc” keeps the form.
            let root = render_with(id, &["gia-dinh", "tho"], loaded());
            assert!(
                root.contains(&format!(r#"id="{id}-tag-branch""#))
                    && root.contains("Trong Gia đình"),
                "{root}"
            );
            assert!(root.contains(&format!(r#"id="{id}-tag-all""#)), "{root}");
            assert_eq!(root.matches(r#"aria-current="true""#).count(), 3, "{root}");
            assert!(
                root.contains(r#"href="/?q=mua&amp;tag=tho&amp;tag=tinh-me""#),
                "{root}"
            );
            assert!(
                root.contains(r#"href="/?q=mua&amp;tag=tho&amp;tag=tinh-cha""#),
                "{root}"
            );
            assert!(
                root.contains("Bỏ lọc Gia đình") && root.contains(r#"href="/?q=mua&amp;tag=tho""#),
                "{root}"
            );
            assert_eq!(
                root.matches("data-vink-managed-navigation").count(),
                3,
                "{root}"
            );
            // Switching roots replaces the branch and keeps Thơ.
            assert!(
                root.contains(r#"href="/?q=mua&amp;tag=ky-uc&amp;tag=tho""#),
                "{root}"
            );
            // Two conditions: the footer clears both, distinct from “Bỏ lọc Gia đình”.
            assert!(
                root.contains(&format!(r#"id="{id}-clear-tags""#))
                    && root.contains(r#"href="/?q=mua""#),
                "{root}"
            );

            // A lone root with no children: no row or empty heading; the footer clears it.
            let leaf = render_with(
                id,
                &["gia-dinh"],
                Some((gia_dinh.clone(), Ok(page(vec![])))),
            );
            assert!(
                !leaf.contains("Trong ") && leaf.contains(&format!(r#"id="{id}-clear-tags""#)),
                "{leaf}"
            );
            // A lone root with children: “Bỏ lọc Gia đình” is the only clear control.
            let lone = render_with(id, &["gia-dinh"], loaded());
            assert!(
                lone.contains("Bỏ lọc Gia đình")
                    && !lone.contains(&format!(r#"id="{id}-clear-tags""#)),
                "{lone}"
            );
            // A failed branch read keeps the branch filter and offers a retry in place.
            let failed = render_with(
                id,
                &["gia-dinh"],
                Some((gia_dinh.clone(), Err(LoadError::Unavailable))),
            );
            assert!(
                failed
                    .contains("Chưa tải được chủ đề con. Kết quả vẫn lọc theo cả nhánh Gia đình.")
                    && failed.contains(&format!(r#"id="{id}-retry-tag-branch""#)),
                "{failed}"
            );

            // A child: its root shows the path, never as a second selected root.
            let narrowed = render_with(id, &["tinh-me", "tho"], loaded());
            assert!(narrowed.contains(r#"data-path="true""#), "{narrowed}");
            assert_eq!(
                narrowed.matches(r#"aria-current="true""#).count(),
                2,
                "{narrowed}"
            );
            // Reselecting the root (or “Tất cả”) drops only the child.
            assert!(
                narrowed.contains(r#"href="/?q=mua&amp;tag=gia-dinh&amp;tag=tho""#),
                "{narrowed}"
            );
            assert!(
                !narrowed.contains("tag=gia-dinh&amp;tag=tinh-me"),
                "{narrowed}"
            );
            // A deep-linked child missing from the first page still shows after “Tất cả”.
            let pinned = render_with(
                id,
                &["tinh-me"],
                Some((gia_dinh.clone(), Ok(page(vec![sibling.clone()])))),
            );
            let all = pinned.find(&format!(r#"id="{id}-tag-all""#)).unwrap();
            let me = pinned.find(&format!(r#"id="{id}-tag-c1""#)).unwrap();
            let cha = pinned.find(&format!(r#"id="{id}-tag-c2""#)).unwrap();
            assert!(all < me && me < cha, "{pinned}");

            // V1 AND link with two themes keeps everything and says so.
            let legacy = render(id, &["gia-dinh", "ky-uc", "tho"]);
            assert!(
                legacy.contains("Bộ lọc cũ · khớp tất cả 3 thẻ đang áp dụng"),
                "{legacy}"
            );
            assert!(
                legacy.contains(
                    r#"href="/?q=mua&amp;tag=gia-dinh&amp;tag=ky-uc&amp;tag=tan-van&amp;tag=tho""#
                ),
                "{legacy}"
            );
            assert!(
                ["input", "button"]
                    .iter()
                    .all(|tag| !legacy.contains(&format!("<{tag}"))),
                "{legacy}"
            );
        }
    }

    #[test]
    fn reader_footer_adds_at_most_three_distinct_children_after_the_author_tags() {
        let tag = |id: &str| PublicTagDto {
            tag_id: id.into(),
            facet: "theme".into(),
            label: id.into(),
            slug: id.into(),
        };
        let ids = |tags: Vec<PublicTagDto>| tags.into_iter().map(|t| t.tag_id).collect::<Vec<_>>();
        assert_eq!(
            ids(reader_tags(vec![tag("tho"), tag("ky-uc")], vec![])),
            ["tho", "ky-uc"]
        );
        assert_eq!(
            ids(reader_tags(
                vec![tag("tho")],
                vec![tag("a"), tag("b"), tag("c"), tag("d"), tag("e")]
            )),
            ["tho", "a", "b", "c"]
        );
        // A label merged into an author's own tag, or sent twice, appears once.
        assert_eq!(
            ids(reader_tags(
                vec![tag("tho"), tag("a")],
                vec![tag("a"), tag("b"), tag("b")]
            )),
            ["tho", "a", "b"]
        );
        assert!(reader_tags(vec![], vec![]).is_empty());
        let html = Owner::new().with(|| {
            view! { <PublicTags tags=vec![tag("tho")] child_tags=vec![tag("a"), tag("b"), tag("c"), tag("d")] /> }.to_html()
        });
        assert_eq!(html.matches("<li").count(), 4, "{html}");
        assert!(
            html.contains(r#"href="/tags/a/a""#) && !html.contains(r#"href="/tags/d/d""#),
            "{html}"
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
