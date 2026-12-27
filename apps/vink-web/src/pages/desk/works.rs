//! Bàn viết list for one confirmed private scope. This adapter owns transport, focus, IME and
//! the name search in the list tools; `author_works` owns paging and read state. Only the editor writes a draft, after the first edit.

use leptos::prelude::*;

use vink_ui::{
    ActionState, Button, ButtonVariant, IconName, LinkButton, Menu, MenuItem, PanelContent,
    PanelKind, ProblemKind, SearchBar, StatePanel, TabItem, Tabs,
};

use super::{CreateDraftControls, DeskAccess, DeskHeading, DeskLoading, blocked};
#[cfg(feature = "browser")]
use crate::author_works::read_state::Settled;
use crate::author_works::{DeskTab, StatusFilter, paging::PAGE_SIZE, read_state::AuthorWorkReads};
use crate::contract::ApiError;
use crate::contract::author_works::AuthorTabCounts;
use crate::draft_list::{DraftSort, search_key};
use crate::pages::desk_review::{self, DeskReview, ReviewTarget, ReviewTrigger};
use crate::read_lifecycle::{Intent, ReadOwner};
use crate::ui::{
    adapters,
    empty_state::{EmptyArtwork, EmptyState},
    patterns::AuthorWorkRow,
};

#[component]
pub(super) fn DeskWorks(scope: String, session: crate::account::Session) -> AnyView {
    let open_review = desk_review::use_open_review();
    let review_pointer = RwSignal::new(None::<bool>);
    // Reading or editing a work leaves this page; coming back finds the same list (#1153 AC-06).
    let desk_return = super::DeskReturn::current();
    let place = desk_return.take_place(&scope);
    // The text being typed (and composed) stays apart from the submitted query.
    let query = RwSignal::new(place.name.clone());
    let applied = RwSignal::new(place.name);
    let status = RwSignal::new(place.status);
    let sort = RwSignal::new(place.sort);
    let returning = StoredValue::new(place.opened);
    // VDR-DESK-TABS@r1: the URL (`?tab=`) owns the tab; a switch replaces it. Name and status
    // stay with “Đã đăng” and come back when the author returns to it.
    let page_query = leptos_router::hooks::use_query_map();
    let tab =
        RwSignal::new(page_query.with_untracked(|q| DeskTab::from_query(q.get("tab").as_deref())));
    desk_return.remember(tab.get_untracked());
    // A review dialog (`?review=`) sits on top of the list and leaves its tab alone; any other
    // change of the URL, such as closing that dialog, Back or a link, says which tab shows.
    #[cfg(feature = "browser")]
    Effect::new(move |_| {
        let wanted = page_query.with(|q| {
            q.get("review")
                .is_none()
                .then(|| DeskTab::from_query(q.get("tab").as_deref()))
        });
        if let Some(wanted) = wanted
            && tab.get_untracked() != wanted
        {
            tab.set(wanted);
            desk_return.remember(wanted);
        }
    });
    let tab_counts = RwSignal::new(None::<AuthorTabCounts>);
    let composing = RwSignal::new(false);
    let recovery_focus = RwSignal::new(false);
    let list = RwSignal::new(AuthorWorkReads::new());
    let prompt = StoredValue::new(super::prompts::select_for_visit());
    let has_title =
        Signal::derive(move || tab.get().filters() && applied.with(|q| !search_key(q).is_empty()));
    let filtered = Signal::derive(move || {
        has_title.get() || (tab.get().filters() && status.get() != StatusFilter::ALL)
    });
    // An unfiltered empty tab is a true empty library only when the other tab is empty too.
    let empty_tab = Signal::derive(move || list.with(|s| s.first_use(filtered.get())));
    let first_use = Signal::derive(move || {
        empty_tab.get() && tab_counts.with(|c| c.is_none_or(|c| c.published + c.drafts == 0))
    });
    let tab_empty = Signal::derive(move || empty_tab.get() && !first_use.get());
    let no_results = Signal::derive(move || list.with(|s| s.no_results(filtered.get())));
    let access_error = Memo::new(move |_| list.with(|s| s.access_error.clone()));
    // Typed or composing text keeps the tools (and the focused input) on an empty library.
    let show_tools = Signal::derive(move || {
        !first_use.get() || composing.get() || query.with(|text| !text.is_empty())
    });
    let focus_search_or_heading = move || {
        #[cfg(feature = "browser")]
        recover_desk_search_focus(show_tools);
    };
    let scope = StoredValue::new(scope);
    let reads = StoredValue::new(ReadOwner::new((
        String::new(),
        DraftSort::Recent,
        StatusFilter::ALL,
        DeskTab::Published,
    )));
    let wake = StoredValue::new(crate::read_events::WakePolicy::default());
    #[cfg(feature = "browser")]
    let in_scope = move || {
        scope.try_with_value(|bound| {
            session
                .profile_scope
                .try_with_untracked(|now| now.as_ref() == Some(bound))
        }) == Some(Some(true))
    };
    #[cfg(feature = "browser")]
    let transport_owner = StoredValue::new(Owner::current().map(|o| o.downgrade()));
    // Asks for the next page while the row the author left is not loaded yet.
    let seek = RwSignal::new(0_usize);
    let read_list = Callback::new(move |intent: Intent| {
        #[cfg(feature = "browser")]
        {
            if !in_scope() {
                return;
            }
            let Some(Some(cursor)) = list.try_with_untracked(|s| s.request(intent)) else {
                return;
            };
            let Some(Some(ticket)) = reads.try_update_value(|r| r.begin(intent, cursor)) else {
                return;
            };
            let Some(owner) = transport_owner.get_value().and_then(|o| o.upgrade()) else {
                return;
            };
            wake.update_value(|w| w.started());
            list.update(|s| s.begin(intent));
            owner.with(|| {
                leptos::task::spawn_local_scoped_with_cancellation(async move {
                    let answer = crate::api::search_author_works(
                        &ticket.scope.0,
                        ticket.scope.1,
                        ticket.scope.2,
                        Some(ticket.scope.3),
                        PAGE_SIZE,
                        ticket.cursor.as_deref(),
                    )
                    .await;
                    let counts = answer.as_ref().ok().and_then(|page| page.tab_counts);
                    if reads.try_with_value(|r| r.accepts(&ticket)) != Some(true) || !in_scope() {
                        return;
                    }
                    if intent == Intent::Refresh && answer.is_ok() {
                        crate::pages::list_position::preserve(".vk-draft-row", "draft-list-title");
                    }
                    // Read focus before the commit, which can hide the tools or the list.
                    let active = document().active_element();
                    let focused_tool = active.clone().filter(|element| {
                        matches!(
                            element.id().as_str(),
                            "draft-search" | "draft-sort-trigger" | "draft-status-trigger"
                        )
                    });
                    let focus_in_desk = active
                        .as_ref()
                        .is_some_and(|el| el.closest("#desk").ok().flatten().is_some());
                    let on_more = active
                        .as_ref()
                        .is_some_and(|element| element.id() == "load-more-drafts");
                    let settled = reads.try_update_value(|r| {
                        list.try_maybe_update(|s| {
                            let settled = s.settle(r, &ticket, answer);
                            (settled.is_some(), settled)
                        })
                        .flatten()
                    });
                    let Some(Some(settled)) = settled else {
                        return;
                    };
                    // Only a committed head page reports totals; an append keeps the last ones.
                    if settled.loaded() && counts.is_some() {
                        tab_counts.try_set(counts);
                    }
                    wake.try_update_value(|w| {
                        w.settled(crate::read_events::now(), settled.loaded())
                    });
                    match settled {
                        // The HTTP adapter already asks the shared session owner to reconcile
                        // a 401 or suspension; the scope is hidden while it checks.
                        Settled::Denied if focus_in_desk => focus_search_or_heading(),
                        _ => {}
                    }
                    let recover = recovery_focus.try_update(std::mem::take).unwrap_or(false);
                    let row = returning
                        .try_update_value(Option::take)
                        .flatten()
                        .filter(|row| row.tab == ticket.scope.3);
                    if let Some(row) = row.clone().filter(|_| settled.loaded()) {
                        let (found, further) = list
                            .try_with_untracked(|s| {
                                (
                                    s.pages.works.iter().any(|w| row_id(&w.work_id) == row.id),
                                    s.pages.chain.pages < row.pages
                                        && s.pages.chain.next_cursor.is_some(),
                                )
                            })
                            .unwrap_or_default();
                        if found {
                            return_to_row(row);
                        } else if further {
                            returning.try_set_value(Some(row));
                            seek.try_update(|n| *n += 1);
                        }
                        return;
                    }
                    // A failed read keeps the place, so “Thử lại” still returns there.
                    returning.try_set_value(row);
                    match settled {
                        Settled::Failed { restart: true } if on_more => {
                            crate::pages::focus_recovery("restart-drafts")
                        }
                        Settled::Loaded { next_part: true } => {
                            crate::pages::focus_recovery("draft-list-title")
                        }
                        Settled::Loaded { .. } if recover => focus_search_or_heading(),
                        Settled::Loaded { .. } => {
                            if let Some(tool) = focused_tool.filter(|_| !show_tools.get_untracked())
                            {
                                recover_hidden_tool_focus(tool, show_tools);
                            }
                        }
                        _ => {}
                    }
                })
            });
        }
        #[cfg(not(feature = "browser"))]
        let _ = intent;
    });
    #[cfg(feature = "browser")]
    {
        Effect::new(move |_| {
            let current = tab.get();
            let requested = if current.filters() {
                (applied.get(), sort.get(), status.get(), current)
            } else {
                // “Bản nháp” keeps only sorting; search and status stay on “Đã đăng”.
                (String::new(), sort.get(), StatusFilter::ALL, current)
            };
            desk_return.keep_place(super::DeskPlace {
                scope: scope.get_value(),
                name: applied.get_untracked(),
                status: status.get_untracked(),
                sort: sort.get_untracked(),
                opened: None,
            });
            reads.update_value(|r| r.change_scope(requested));
            list.update(AuthorWorkReads::change_scope);
            read_list.run(Intent::Initial);
        });
        Effect::new(move |_| {
            if seek.get() > 0 {
                read_list.run(Intent::Append);
            }
        });
        // The tab already fences private scopes on persisted pagehide and
        // checks the session on pageshow. Only a surviving scope needs to
        // supersede an old flight here. Keep its input and selection mounted.
        crate::read_events::observe_lifecycle(move |hint| {
            if hint == crate::read_events::Hint::HistoryRestored && in_scope() {
                reads.update_value(|r| r.invalidate());
                wake.set_value(crate::read_events::WakePolicy::default());
            }
            if crate::read_events::visible()
                && wake.with_value(|w| w.due(crate::read_events::now()))
            {
                read_list.run(Intent::Refresh);
            }
        });
        on_cleanup(move || {
            reads.try_update_value(|r| r.dispose());
        });
    }
    #[cfg(not(feature = "browser"))]
    let _ = (session, scope, reads, wake, recovery_focus, returning, seek);
    let refresh_disabled = Signal::derive(move || list.with(AuthorWorkReads::refreshing));
    let refresh = Callback::new(move |()| {
        if refresh_disabled.get_untracked() {
            return;
        }
        recovery_focus.set(list.with_untracked(|s| {
            s.load_error.is_some() || s.page_error.is_some() || s.pages.part > 1
        }));
        read_list.run(Intent::Refresh);
    });
    let more = Callback::new(move |()| {
        if !list.with_untracked(|s| s.loading) {
            read_list.run(Intent::Append);
        }
    });
    let submit = Callback::new(move |()| {
        if composing.get_untracked() {
            return;
        }
        let text = query.get_untracked();
        if text == applied.get_untracked() {
            read_list.run(Intent::Refresh);
        } else {
            applied.set(text);
        }
    });
    let clear = Callback::new(move |()| {
        if composing.get_untracked() {
            return;
        }
        query.set(String::new());
        if !applied.get_untracked().is_empty() {
            // A miss says nothing about the full library. The tools stay until the
            // unfiltered read commits; an empty library then returns focus to the title.
            applied.set(String::new());
        }
        focus_search_or_heading();
    });
    let clear_all = Callback::new(move |()| {
        if !composing.get_untracked() {
            status.set(StatusFilter::ALL);
            clear.run(());
        }
    });
    let can_create = Signal::derive(move || list.with(AuthorWorkReads::may_create));
    #[cfg(feature = "browser")]
    let navigate = leptos_router::hooks::use_navigate();
    let create = Callback::new(move |()| {
        #[cfg(feature = "browser")]
        {
            if in_scope() && can_create.get_untracked() {
                desk_return.remember(DeskTab::Drafts);
                navigate(crate::routes::DESK_NEW_PATH, Default::default());
            }
        }
    });
    let allowed = move || access_error.with(Option::is_none);
    let loading = Memo::new(move |_| list.with(|s| s.loading));
    // The name search is a list tool beside Trạng thái and Sắp xếp. One node keeps the
    // typed (and composing) text apart from the submitted query across every list state.
    let search = ViewFn::from(move || {
        view! {
            <form id="desk-search-form" role="search" class="vk-draft-search [min-inline-size:0]"
                on:compositionstart=move |_| composing.set(true)
                on:keydown=move |event| {
                    // Native search clearing on Escape would drop unsent text (and, on an empty
                    // library, the focused tools). The clear button and “Bỏ lọc tên” own that.
                    if event.key() == "Escape" && !event.is_composing() && event.key_code() != 229 {
                        event.prevent_default();
                    }
                }
                on:submit=move |event| {
                    event.prevent_default();
                    submit.run(());
                }>
                <SearchBar id="draft-search" label="Tìm tác phẩm" placeholder="Tìm kiếm"
                    value=query
                    help="Theo tên bản thảo; gồm cả tác phẩm đã đăng" on_clear=clear
                    on_input=move |input: vink_ui::TextInput| {
                        // Deleting the last character or cancelling composition can hide
                        // the tools without a read. Capture focus before changing visibility.
                        #[cfg(feature = "browser")]
                        let focused = (!input.composing && input.value.is_empty())
                            .then(|| document().active_element())
                            .flatten()
                            .filter(|el| el.id() == "draft-search");
                        query.set(input.value);
                        composing.set(input.composing);
                        #[cfg(feature = "browser")]
                        if let Some(tool) = focused.filter(|_| !show_tools.get_untracked()) {
                            recover_hidden_tool_focus(tool, show_tools);
                        }
                    } />
            </form>
        }
    });
    #[cfg(feature = "browser")]
    let navigate_tab = leptos_router::hooks::use_navigate();
    let select_tab = Callback::new(move |picked: DeskTab| {
        if tab.get_untracked() == picked {
            return;
        }
        tab.set(picked);
        desk_return.remember(picked);
        // The tab is a view of the same page: replace, so Back leaves Bàn viết.
        #[cfg(feature = "browser")]
        navigate_tab(
            &crate::routes::desk_tab_href(picked),
            leptos_router::NavigateOptions {
                replace: true,
                scroll: false,
                ..Default::default()
            },
        );
    });
    let tabs = ViewFn::from(
        move || view! { <DeskTabs tab=tab.into() counts=tab_counts.into() select=select_tab /> },
    );
    // The applied name reads with the result status, under the tools that changed it.
    let name_filter = ViewFn::from(move || {
        view! {
            <Show when=move || has_title.get()>
                <div id="draft-filter" class="flex flex-wrap items-center gap-x-vk-2">
                    <span class="wrap-anywhere">"Đang lọc theo “"{move || applied.get()}"”"</span>
                    <Button id="clear-draft-filter" variant=ButtonVariant::Text on_press=move |_| clear.run(())>"Bỏ lọc tên"</Button>
                </div>
            </Show>
        }
    });
    view! {
        <DeskHeading private=true>
            <LinkButton attr:id="desk-collections" variant=ButtonVariant::Tonal leading=IconName::LibraryBooks
                href=crate::pages::collections::DESK_PATH>
                "Tuyển tập"
            </LinkButton>
        </DeskHeading>
        {move || access_error.get().map(|error| view! {
            <DeskAccess title=if error == ApiError::Unauthenticated { "Phiên đăng nhập cần được kiểm tra lại" } else { "Bạn không có quyền xem danh sách tác phẩm" }
                message="Mở Tài khoản để kiểm tra phiên hiện tại.">
                <LinkButton href=crate::routes::ME_PATH>"Mở Tài khoản"</LinkButton>
            </DeskAccess>
        })}
        <Show when=allowed>
            <section id="drafts" class="vk-drafts-region [min-inline-size:0]" aria-labelledby="draft-list-title" aria-describedby="draft-privacy-description">
                <h2 id="draft-list-title" class="vk-ui-visually-hidden" tabindex="-1">"Tác phẩm của bạn"</h2>
                <p id="draft-privacy-description" hidden>"Bản nháp và số liệu chỉ mình bạn xem được. Thấm và Nhận xét thuộc bản đang công khai. " {crate::work_view::VIEWS_DESCRIPTION_VI} " Số cộng dồn theo tác phẩm và cập nhật khi tải lại danh sách."</p>
                <div class="vk-desk-works gap-vk-3 [min-inline-size:0]" data-testid="draft-content"
                    on:click=move |event| {
                        #[cfg(feature = "browser")]
                        if let Some((id, top)) = opened_row(&event) {
                            let pages = list.with_untracked(|s| s.pages.chain.pages);
                            desk_return.keep_opened(super::OpenedRow { tab: tab.get_untracked(), id, top, pages });
                        }
                        #[cfg(not(feature = "browser"))]
                        let _ = event;
                    }
                    aria-busy=move || if loading.get() { "true" } else { "false" }>
                    // The tools/input retain one owner through loading, empty, query and error.
                    <AuthorWorkListView list=list.into() show_tools filtered first_use no_results
                        tab=tab.into() tab_empty counts=tab_counts.into() select_tab tabs=tabs.clone()
                        status=status.into() on_status=Callback::new(move |picked: StatusFilter| {
                            if status.get_untracked() != picked {
                                status.set(picked);
                            }
                        })
                        sort=sort.into() on_sort=Callback::new(move |picked: DraftSort| {
                            if sort.get_untracked() != picked {
                                sort.set(picked);
                            }
                        })
                        can_create create prompt=prompt.get_value() session
                        clear=clear_all more refresh refresh_disabled open_review review_pointer search=search.clone() name_filter=name_filter.clone() />
                </div>
            </section>
            <DeskReview session review_pointer />
        </Show>
    }.into_any()
}

#[cfg(feature = "browser")]
fn row_id(work_id: &str) -> String {
    format!("draft-row-{work_id}")
}

/// The row whose link this click follows in the same tab, and where it is on screen. The review
/// note's link (`?review=`) opens a dialog over the list, so nothing was left behind.
#[cfg(feature = "browser")]
fn opened_row(event: &leptos::ev::MouseEvent) -> Option<(String, f64)> {
    use wasm_bindgen::JsCast;

    if event.default_prevented()
        || event.button() != 0
        || event.ctrl_key()
        || event.meta_key()
        || event.shift_key()
        || event.alt_key()
    {
        return None;
    }
    let link = event
        .target()?
        .dyn_into::<web_sys::Element>()
        .ok()?
        .closest("a[href]")
        .ok()??;
    // Chromium also sends a click after dragging to select link text. Keep that selection
    // without navigating or recording a return position. Keyboard activations have detail 0.
    if event.detail() > 0
        && link.matches(".vk-draft-row__link").unwrap_or(false)
        && let Some(selection) = window().get_selection().ok().flatten()
        && !selection.is_collapsed()
        && selection
            .anchor_node()
            .is_some_and(|node| link.contains(Some(&node)))
    {
        event.prevent_default();
        return None;
    }
    if link
        .dyn_ref::<web_sys::HtmlAnchorElement>()
        .is_none_or(|a| a.pathname() == crate::routes::DESK_PATH)
    {
        return None;
    }
    let row = link.closest(".vk-draft-row").ok()??;
    Some((row.id(), row.get_bounding_client_rect().top()))
}

/// Puts the row back where the author left it and focuses its title. A control the author
/// has moved to since then keeps both focus and position.
#[cfg(feature = "browser")]
fn return_to_row(row: super::OpenedRow) {
    request_animation_frame(move || {
        request_animation_frame(move || {
            let doc = document();
            if window().location().pathname().as_deref() != Ok(crate::routes::DESK_PATH)
                || doc.active_element().is_some_and(|el| {
                    !matches!(el.tag_name().as_str(), "BODY" | "HTML") && el.id() != "noi-dung"
                })
            {
                return;
            }
            let Some(target) = doc.get_element_by_id(&row.id) else {
                return;
            };
            window().scroll_by_with_x_and_y(0.0, target.get_bounding_client_rect().top() - row.top);
            crate::shell::focus_without_scroll(
                target.query_selector(".vk-draft-row__link").ok().flatten(),
            );
        });
    });
}

#[cfg(feature = "browser")]
fn recover_desk_search_focus(show_tools: Signal<bool>) {
    use wasm_bindgen::JsCast;

    request_animation_frame(move || {
        if window().location().pathname().as_deref() != Ok(crate::routes::DESK_PATH) {
            return;
        }
        let doc = document();
        let available = |el: &web_sys::Element| {
            el.closest("[hidden], [inert], :disabled")
                .ok()
                .flatten()
                .is_none()
        };
        // A retry control can disappear during render. A live
        // control that already has focus owns it, even on the same route.
        if doc
            .active_element()
            .is_some_and(|el| !matches!(el.tag_name().as_str(), "BODY" | "HTML") && available(&el))
        {
            return;
        }
        let id = if show_tools.try_get_untracked() == Some(true) {
            "draft-search"
        } else {
            "desk-title"
        };
        // “Bản nháp” has no tools: focus falls back to the desk title.
        if let Some(control) = doc
            .get_element_by_id(id)
            .filter(available)
            .or_else(|| {
                (id == "draft-search")
                    .then(|| doc.get_element_by_id("draft-sort-trigger"))
                    .flatten()
                    .filter(available)
            })
            .or_else(|| doc.get_element_by_id("desk-title"))
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = control.focus();
        }
    });
}

#[cfg(feature = "browser")]
fn recover_hidden_tool_focus(tool: web_sys::Element, show_tools: Signal<bool>) {
    use wasm_bindgen::JsCast;

    request_animation_frame(move || {
        let document = document();
        // Hiding a focused control can move focus to body. A different focused element
        // belongs to a newer interaction; a detached tool belongs to a departed scope.
        if tool.is_connected()
            && show_tools.try_get_untracked() == Some(false)
            && document
                .active_element()
                .is_none_or(|active| active == tool || active.tag_name() == "BODY")
            && let Some(title) = document.get_element_by_id("desk-title")
            && let Ok(title) = title.dyn_into::<web_sys::HtmlElement>()
        {
            let _ = title.focus();
        }
    });
}

/// VDR-DESK-TABS@r1: “Đã đăng” then “Bản nháp”, each with its total. A WAI tablist with roving
/// focus: arrows and Home/End select and focus; the panel keeps its own content.
#[component]
fn DeskTabs(
    tab: Signal<DeskTab>,
    counts: Signal<Option<AuthorTabCounts>>,
    select: Callback<DeskTab>,
) -> impl IntoView {
    let items = DeskTab::ALL
        .into_iter()
        .map(|item| {
            let count = Signal::derive(move || {
                let total = counts.get().map(|c| match item {
                    DeskTab::Published => c.published,
                    DeskTab::Drafts => c.drafts,
                })?;
                Some(vink_intl::format_vi_count(
                    i64::try_from(total).unwrap_or(i64::MAX),
                ))
            });
            TabItem::new(item, tab_id(item), "desk-panel", item.label()).count(count)
        })
        .collect::<Vec<_>>();
    view! {
        <Tabs id="desk-tabs" class="vk-desk-tabs" label="Loại tác phẩm" items selected=tab
            on_select=select />
    }
}

fn tab_id(tab: DeskTab) -> String {
    format!("desk-tab-{}", tab.value())
}

/// Renders read-only projections of the list and reports intents through callbacks.
#[component]
fn AuthorWorkListView(
    list: Signal<AuthorWorkReads>,
    first_use: Signal<bool>,
    no_results: Signal<bool>,
    show_tools: Signal<bool>,
    filtered: Signal<bool>,
    tab: Signal<DeskTab>,
    tab_empty: Signal<bool>,
    counts: Signal<Option<AuthorTabCounts>>,
    select_tab: Callback<DeskTab>,
    tabs: ViewFn,
    status: Signal<StatusFilter>,
    on_status: Callback<StatusFilter>,
    sort: Signal<DraftSort>,
    on_sort: Callback<DraftSort>,
    can_create: Signal<bool>,
    create: Callback<()>,
    prompt: &'static str,
    session: crate::account::Session,
    clear: Callback<()>,
    more: Callback<()>,
    refresh: Callback<()>,
    refresh_disabled: Signal<bool>,
    open_review: Callback<ReviewTarget>,
    review_pointer: RwSignal<Option<bool>>,
    search: ViewFn,
    name_filter: ViewFn,
) -> AnyView {
    // Memos keep each region on its own fact: a status change does not rebuild error panels.
    let loading = Memo::new(move |_| list.with(|s| s.loading));
    let appending = Memo::new(move |_| list.with(|s| s.appending));
    let ready = Memo::new(move |_| list.with(|s| s.ready));
    let restarted = Memo::new(move |_| list.with(|s| s.restarted));
    let load_error = Memo::new(move |_| list.with(|s| s.load_error.clone()));
    let page_error = Memo::new(move |_| list.with(|s| s.page_error.clone()));
    let works = Memo::new(move |_| list.with(|s| s.pages.works.clone()));
    let loaded = Memo::new(move |_| list.with(|s| s.pages.loaded));
    let invalid_page = move || list.with(AuthorWorkReads::invalid_page);
    let stale = move || list.with(AuthorWorkReads::stale);
    let opening = move || list.with(AuthorWorkReads::opening);
    let status_items: Vec<MenuItem<StatusFilter>> = StatusFilter::OPTIONS
        .into_iter()
        .map(|item| MenuItem::new(item.value, item.label, item))
        .collect();
    let sort_items = vec![
        MenuItem::new("recent", "Mới nhất", DraftSort::Recent),
        MenuItem::new("title", "Tên A–Z", DraftSort::Title),
    ];
    // Keep the existing status row in flow during a refresh, but never add one for loading.
    let awaiting_rows = move || !opening() && list.with(AuthorWorkReads::awaiting_rows);
    // The result line shows for a filter or a second page, both known before the answer: keep its
    // place so the waiting rows stand where the first row lands.
    let line_expected = move || {
        awaiting_rows()
            && (filtered.get()
                || counts.with(|c| {
                    c.as_ref().is_some_and(|c| {
                        let works = match tab.get() {
                            DeskTab::Published => c.published,
                            DeskTab::Drafts => c.drafts,
                        };
                        usize::try_from(works).is_ok_and(|works| works > PAGE_SIZE)
                    })
                }))
    };
    let scope_has_line = move || {
        line_expected()
            || loaded.get()
                && !first_use.get()
                && (load_error.with(Option::is_some)
                    || page_error.with(Option::is_some)
                    || (filtered.get() && !no_results.get())
                    || list.with(|s| {
                        s.pages.chain.pages > 1
                            || s.pages.chain.next_cursor.is_some()
                            || s.pages.part > 1
                    }))
    };
    let scope_refreshing = move || list.with(AuthorWorkReads::refreshing);
    let refresh_progress =
        Signal::derive(move || list.with(AuthorWorkReads::shows_refresh_progress));
    view! {
        <div class="vk-draft-list relative [min-inline-size:0]" class:gap-vk-3=move || !first_use.get()>
            <Show when=move || ready.get()>
                <CreateDraftControls can_create create prompt session />
            </Show>
            <Show when=move || ready.get() && !first_use.get()
                fallback=move || view! {
                    <crate::ui::RefreshProgress active=refresh_progress />
                }>
                <div class="relative">
                    {tabs.run()}
                    <crate::ui::RefreshProgress active=refresh_progress />
                </div>
            </Show>
            <div id="desk-panel" role="tabpanel" class="vk-desk-panel"
                aria-labelledby=move || tab_id(tab.get())>
            <div class="vk-draft-controls flex flex-wrap items-center justify-between gap-[8px] [min-inline-size:0]">
                <div id="draft-tools" class="vk-draft-tools grow flex-wrap justify-end gap-[8px] ms-auto [min-inline-size:0] [max-inline-size:100%]" hidden=move || !show_tools.get()>
                    // “Đã đăng” keeps search, status and sort; “Bản nháp” keeps only sorting.
                    <Show when=move || tab.get().filters()>
                        {search.run()}
                    </Show>
                    <div class="vk-draft-tools__group" data-joined=move || if tab.get().filters() { "true" } else { "false" }>
                        <Show when=move || tab.get().filters()>
                            <Menu id="draft-status" label="Trạng thái" icon=IconName::FilterList
                                text=Signal::derive(move || status.get().label.to_string())
                                selected=Signal::derive(move || status.get().value.to_string())
                                items=status_items.clone()
                                on_select=on_status />
                        </Show>
                        <Menu id="draft-sort" label="Sắp xếp" icon=IconName::Sort
                            text=Signal::derive(move || if sort.get() == DraftSort::Title { "Tên A–Z" } else { "Mới nhất" }.to_string())
                            selected=Signal::derive(move || if sort.get() == DraftSort::Title { "title" } else { "recent" }.to_string())
                            items=sort_items.clone()
                            on_select=on_sort />
                    </div>
                </div>
                <div class="vk-draft-controls__status basis-full flex flex-wrap items-center gap-y-vk-1 gap-x-vk-2 [min-inline-size:0]">
                    <Show when=move || tab.get().filters()>{name_filter.run()}</Show>
                    <p id="draft-scope" class="vk-muted"
                        class:vk-ui-visually-hidden=move || !scope_has_line()
                        data-refreshing=move || (scope_has_line() && scope_refreshing()).then_some("true")
                        hidden=move || opening() || (load_error.with(Option::is_some) && !loaded.get())
                        role=move || (!opening()).then_some("status") aria-atomic="true" data-testid="draft-result-count">
                        <span data-testid=move || stale().then_some("author-work-stale")>
                            {move || if scope_refreshing() && loaded.get() { "Đang tải lại…".into() }
                            else if scope_refreshing() { "Đang tìm tác phẩm…".into() }
                            else if stale() { "Đang xem kết quả cũ.".into() }
                            else if load_error.with(Option::is_some) { "Chưa tải được kết quả.".into() }
                            else if no_results.get() { "Không có kết quả".into() }
                            else { format!("Hiển thị {} tác phẩm", works.with(Vec::len)) }}
                        </span>
                    </p>
                </div>
            </div>
            <Show when=move || restarted.get()>
                <p class="vk-muted" data-testid="draft-chain-restarted">"Đã tải lại từ đầu. Bạn có thể tải tiếp các tác phẩm phía sau."</p>
            </Show>
            <Show when=move || first_use.get()>
                <div data-testid="draft-empty">
                    <EmptyState artwork=EmptyArtwork::FirstDraft message="Chưa có tác phẩm nào." />
                </div>
            </Show>
            <Show when=move || tab_empty.get()>
                {move || {
                    let (here, other) = match tab.get() {
                        DeskTab::Published => ("Chưa có tác phẩm đã đăng.", DeskTab::Drafts),
                        DeskTab::Drafts => ("Chưa có bản nháp nào.", DeskTab::Published),
                    };
                    let elsewhere = counts.get().map_or(0, |c| match other {
                        DeskTab::Published => c.published,
                        DeskTab::Drafts => c.drafts,
                    });
                    view! {
                        <div data-testid="desk-tab-empty">
                            <EmptyState artwork=EmptyArtwork::NoPublicWorks message=here>
                                {(elsewhere > 0).then(|| view! {
                                    <Button variant=ButtonVariant::Tonal id="desk-tab-elsewhere" on_press=move |_| select_tab.run(other)>
                                        {format!("Xem {} {}", vink_intl::format_vi_count(i64::try_from(elsewhere).unwrap_or(i64::MAX)), other.label().to_lowercase())}
                                    </Button>
                                })}
                            </EmptyState>
                        </div>
                    }
                }}
            </Show>
            <Show when=move || no_results.get()>
                <div data-testid="draft-no-results">
                    <EmptyState artwork=EmptyArtwork::NoResults message="Không tìm thấy tác phẩm phù hợp.">
                        <Button variant=ButtonVariant::Tonal id="clear-draft-search" on_press=move |_| clear.run(())>"Xem tất cả tác phẩm"</Button>
                    </EmptyState>
                </div>
            </Show>
            <Show when=opening>
                <DeskLoading />
            </Show>
            // A new tab, filter or query has no rows of its own yet: wait like any other list.
            // `#draft-scope` already announces this read, so the rows stay decorative here.
            <Show when=awaiting_rows>
                <crate::ui::PendingList label="Đang tìm tác phẩm…" shape=vink_ui::SkeletonShape::WorkRow
                    attr:aria-hidden="true" attr:data-testid="draft-scope-loading" />
            </Show>
            {move || load_error.get().map(|error| {
                let retryable = matches!(error, ApiError::Unavailable | ApiError::Network | ApiError::Unexpected { .. });
                let retained = loaded.get();
                let (title, message) = if retained {
                    ("Chưa tải lại được tác phẩm", "Đang giữ kết quả tải thành công gần nhất và chữ tìm kiếm.")
                } else {
                    ("Chưa tải được tác phẩm", "Hãy kiểm tra kết nối hoặc mở lại Bàn viết sau.")
                };
                view! {
                    <div class="vk-desk-list-error" class:vk-desk-list-error--retained=retained data-testid="desk-error" role="alert">
                        <EmptyState icon=IconName::Error title message>
                            {retryable.then(|| view! {
                                <Button variant=if retained { ButtonVariant::Text } else { ButtonVariant::Tonal } leading=IconName::Refresh id="retry-drafts" on_press=move |_| refresh.run(())
                                    state=Signal::derive(move || blocked(refresh_disabled.get()))>"Thử lại"</Button>
                            })}
                        </EmptyState>
                    </div>
                }
            })}
            <ul id="draft-results" class="vk-draft-rows grid gap-0 p-0 [list-style:none] empty:hidden" aria-label="Tác phẩm đã tải" role="list">
                <For each=move || works.get()
                    key=|work| work.work_id.clone()
                    children=move |work| {
                        let id = work.work_id.clone();
                        let fallback = (adapters::author_work_summary(&work), work.shows_review_action());
                        let row = Memo::new(move |_| works.with(|all| all.iter().find(|w| w.work_id == id)
                            .map(|w| (adapters::author_work_summary(w), w.shows_review_action()))
                            .unwrap_or_else(|| fallback.clone())));
                        let summary = Signal::derive(move || row.with(|(summary, _)| summary.clone()));
                        let review_work_id = work.work_id.clone();
                        let note_work_id = work.work_id.clone();
                        let on_review_note = Callback::new(move |event: leptos::ev::MouseEvent| {
                            #[cfg(feature = "browser")]
                            {
                                if !event.default_prevented()
                                    && event.button() == 0
                                    && !event.ctrl_key()
                                    && !event.meta_key()
                                    && !event.shift_key()
                                    && !event.alt_key()
                                {
                                    event.prevent_default();
                                    review_pointer.set(Some(event.detail() > 0));
                                    open_review.run(ReviewTarget::work(note_work_id.clone()));
                                }
                            }
                            #[cfg(not(feature = "browser"))]
                            let _ = (event, &note_work_id, review_pointer, open_review);
                        });
                        view! {
                            <li id=format!("draft-row-{}", work.work_id) class="vk-draft-row [min-inline-size:0]" data-testid="draft-row">
                                <AuthorWorkRow
                                    work=summary
                                    draft=Signal::derive(move || tab.get() == DeskTab::Drafts)
                                    on_review_note=on_review_note
                                    review_action=Box::new(move || view! {
                                        <Show when=move || row.with(|(summary, show_review)| *show_review && !summary.has_review_link())>
                                            <ReviewTrigger work_id=review_work_id.clone()
                                                title=Signal::derive(move || row.with(|(w, _)| w.title.clone()))
                                                review=Signal::derive(move || row.with(|(w, _)| w.review))
                                                open=open_review review_pointer />
                                        </Show>
                                    }.into_any())
                                />
                            </li>
                        }
                    } />
            </ul>
            <div id="draft-continuation" class="vk-draft-continuation">
                <Show when=move || page_error.with(Option::is_some)>
                    <div id="draft-page-error" role="alert">
                        <StatePanel content=PanelContent { kind: PanelKind::Error(ProblemKind::Unavailable), title: if invalid_page() { "Danh sách đã thay đổi." } else { "Chưa tải được phần tiếp theo." }.into(), message: if invalid_page() { "Các tác phẩm đã tải vẫn ở đây. Hãy tải lại từ đầu để tiếp tục." } else { "Các tác phẩm đã tải vẫn ở đây. Bạn có thể thử tải thêm." }.into(), actions: vec![], code: None }>
                            <Show when=invalid_page>
                                <Button variant=ButtonVariant::Filled id="restart-drafts" on_press=move |_| refresh.run(()) state=Signal::derive(move || blocked(refresh_disabled.get()))>"Tải lại từ đầu"</Button>
                            </Show>
                        </StatePanel>
                    </div>
                </Show>
                <Show when=move || list.with(|s| s.pages.chain.next_cursor.is_some()) && !invalid_page()>
                    <Button variant=ButtonVariant::Outlined id="load-more-drafts" on_press=move |_| more.run(())
                        state=Signal::derive(move || if appending.get() { ActionState::pending("Đang tải…") } else { blocked(refresh_disabled.get()) })>
                        {move || if page_error.with(Option::is_some) { "Thử tải thêm" } else if list.with(|s| s.pages.next_part()) { "Xem phần tiếp theo" } else { "Tải thêm" }}
                    </Button>
                </Show>
                <Show when=move || list.with(|s| s.pages.loaded && s.pages.chain.next_cursor.is_none() && (!s.pages.works.is_empty() || s.pages.part > 1)) && !loading.get() && load_error.with(Option::is_none)>
                    <p id="draft-end" class="vk-ui-visually-hidden">"Đã xem hết kết quả."</p>
                </Show>
                <Show when=move || list.with(|s| s.pages.part > 1)>
                    <p class="vk-muted">{move || format!("Đang xem phần {}.", list.with(|s| s.pages.part))}</p>
                    <Button variant=ButtonVariant::Text id="first-draft-page" on_press=move |_| refresh.run(())
                        state=Signal::derive(move || blocked(refresh_disabled.get()))>"Về phần đầu"</Button>
                </Show>
            </div>
            </div>
        </div>
    }.into_any()
}
