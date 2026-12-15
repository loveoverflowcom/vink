//! Bàn viết list for one confirmed private scope. This adapter owns transport, focus, IME and
//! the search dock; `author_works` owns paging and read state. Draft creation keeps
//! `CreateState` and its controls with the page; the editor and publication keep theirs.

use leptos::prelude::*;

use vink_ui::{
    ActionState, Button, ButtonVariant, ChoiceOption, IconName, PanelContent, PanelKind,
    ProblemKind, SearchField, SearchVariant, Select, SelectVariant, StatePanel,
};

use super::{CreateDraftControls, CreateNotice, DeskAccess, DeskHeading, DeskLoading, blocked};
use crate::author_works::{StatusFilter, read_state::AuthorWorkReads};
#[cfg(feature = "browser")]
use crate::author_works::{paging::PAGE_SIZE, read_state::Settled};
use crate::contract::{ApiError, DocumentFormatDto};
use crate::draft_list::{CreateState, DraftSort, search_key};
#[cfg(feature = "browser")]
use crate::navigation::NavigationGuard;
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
    // The text being typed (and composed) stays apart from the submitted query.
    let query = RwSignal::new(String::new());
    let applied = RwSignal::new(String::new());
    let status = RwSignal::new(StatusFilter::ALL);
    let sort = RwSignal::new(DraftSort::Recent);
    let composing = RwSignal::new(false);
    let dock_open = RwSignal::new(false);
    let close_if_empty = StoredValue::new(false);
    let creation = RwSignal::new(CreateState::Ready);
    let create_format = RwSignal::new(DocumentFormatDto::Default);
    let recovery_focus = RwSignal::new(false);
    let list = RwSignal::new(AuthorWorkReads::new());
    let has_title = Signal::derive(move || applied.with(|q| !search_key(q).is_empty()));
    let filtered = Signal::derive(move || has_title.get() || status.get() != StatusFilter::ALL);
    let first_use = Signal::derive(move || list.with(|s| s.first_use(filtered.get())));
    let no_results = Signal::derive(move || list.with(|s| s.no_results(filtered.get())));
    let access_error = Memo::new(move |_| list.with(|s| s.access_error.clone()));
    let show_tools =
        Signal::derive(move || !first_use.get() || query.with(|text| !text.trim().is_empty()));
    let focus_search_or_heading = move || {
        #[cfg(feature = "browser")]
        recover_desk_search_focus(dock_open, show_tools);
    };
    let open_dock = move || {
        dock_open.set(true);
        #[cfg(feature = "browser")]
        {
            use wasm_bindgen::JsCast;
            let trigger = document().active_element();
            request_animation_frame(move || {
                // A just-closed dock may restore focus to this same toggle before the frame.
                let active = document().active_element();
                let on_toggle = active
                    .as_ref()
                    .is_some_and(|el| el.id() == "close-draft-search");
                if dock_open.try_get_untracked() == Some(true)
                    && (active == trigger || on_toggle)
                    && let Some(input) = document()
                        .get_element_by_id("draft-search")
                        .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let _ = input.focus();
                }
            });
        }
    };
    let close_dock = Callback::new(move |()| {
        close_if_empty.set_value(false);
        dock_open.set(false);
        focus_search_or_heading();
    });
    #[cfg(feature = "browser")]
    {
        let guard = expect_context::<NavigationGuard>();
        let registration = guard.set_overlay(move |reason| {
            if reason == vink_ui::CloseReason::Back {
                // Review consumes its own history entry; shell dialogs own their Back.
                if dock_open.get_untracked()
                    && matches!(document().query_selector("dialog:modal"), Ok(None))
                {
                    close_dock.run(());
                    return true;
                }
            }
            false
        });
        on_cleanup(move || guard.clear_overlay(registration));
    }
    let scope = StoredValue::new(scope);
    let reads = StoredValue::new(ReadOwner::new((
        String::new(),
        DraftSort::Recent,
        StatusFilter::ALL,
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
    let read_list = Callback::new(move |intent: Intent| {
        #[cfg(feature = "browser")]
        {
            if (intent == Intent::Refresh && creation.get_untracked() == CreateState::Pending)
                || !in_scope()
            {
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
            let creation_at_read_start = creation.get_untracked();
            wake.update_value(|w| w.started());
            list.update(|s| s.begin(intent));
            owner.with(|| {
                leptos::task::spawn_local_scoped_with_cancellation(async move {
                    let answer = crate::api::search_author_works(
                        &ticket.scope.0,
                        ticket.scope.1,
                        ticket.scope.2,
                        PAGE_SIZE,
                        ticket.cursor.as_deref(),
                    )
                    .await;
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
                            "open-draft-search" | "draft-sort" | "draft-status"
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
                    wake.try_update_value(|w| {
                        w.settled(crate::read_events::now(), settled.loaded())
                    });
                    match settled {
                        Settled::Loaded { .. } if intent != Intent::Append => {
                            // A GET started before a failed POST cannot reconcile its outcome.
                            creation.try_update(|state| {
                                if *state == creation_at_read_start {
                                    state.reconciled();
                                }
                            });
                        }
                        // The HTTP adapter already asks the shared session owner to reconcile
                        // a 401 or suspension; the scope is hidden while it checks.
                        Settled::Denied if focus_in_desk => focus_search_or_heading(),
                        _ => {}
                    }
                    let recover = recovery_focus.try_update(std::mem::take).unwrap_or(false);
                    let cleared = close_if_empty
                        .try_update_value(std::mem::take)
                        .unwrap_or(false);
                    match settled {
                        Settled::Loaded { .. } if cleared && first_use.get_untracked() => {
                            close_dock.run(());
                        }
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
            let requested = (applied.get(), sort.get(), status.get());
            reads.update_value(|r| r.change_scope(requested));
            list.update(AuthorWorkReads::change_scope);
            read_list.run(Intent::Initial);
        });
        let restoring = RwSignal::new(false);
        let mask = move || {
            reads.update_value(|r| r.invalidate());
            wake.update_value(|w| w.started());
            if let Some(region) = document().get_element_by_id("desk") {
                let _ = region.set_attribute("hidden", "");
            }
        };
        let hide = window_event_listener(leptos::ev::pagehide, move |_| mask());
        on_cleanup(move || {
            hide.remove();
            if let Some(region) = document().get_element_by_id("desk") {
                let _ = region.remove_attribute("hidden");
            }
        });
        Effect::new(move |_| {
            if restoring.get() && !session.checking() && in_scope() && crate::read_events::visible()
            {
                restoring.set(false);
                if let Some(region) = document().get_element_by_id("desk") {
                    let _ = region.remove_attribute("hidden");
                }
                read_list.run(Intent::Refresh);
            }
        });
        crate::read_events::observe_lifecycle(move |hint| {
            if hint == crate::read_events::Hint::HistoryRestored {
                // Never accept a response issued by the pre-freeze document.
                mask();
                restoring.set(true);
                if !session.checking() {
                    session.refresh();
                }
                return;
            }
            if restoring.get_untracked() {
                if crate::read_events::visible() {
                    restoring.set(true);
                }
                return;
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
    let _ = (session, scope, reads, wake, recovery_focus);
    let refresh_disabled = Signal::derive(move || {
        list.with(AuthorWorkReads::refreshing) || creation.get() == CreateState::Pending
    });
    let refresh = Callback::new(move |()| {
        if refresh_disabled.get_untracked() {
            return;
        }
        recovery_focus.set(
            list.with_untracked(|s| {
                s.load_error.is_some() || s.page_error.is_some() || s.pages.part > 1
            }) || creation.get_untracked() == CreateState::Uncertain,
        );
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
            // A miss says nothing about the full library. Keep the input available
            // until the unfiltered read commits, unless the writer starts typing again.
            close_if_empty.set_value(dock_open.get_untracked());
            applied.set(String::new());
        }
        focus_search_or_heading();
    });
    let clear_all = Callback::new(move |()| {
        if !composing.get_untracked() {
            close_if_empty.set_value(dock_open.get_untracked());
            status.set(StatusFilter::ALL);
            clear.run(());
        }
    });
    let can_create = Signal::derive(move || {
        list.with(AuthorWorkReads::may_create) && creation.with(CreateState::can_begin)
    });
    #[cfg(feature = "browser")]
    let navigate = leptos_router::hooks::use_navigate();
    let create = Callback::new(move |()| {
        #[cfg(feature = "browser")]
        {
            if !in_scope()
                || !can_create.get_untracked()
                || !creation.try_update(CreateState::begin).unwrap_or(false)
            {
                return;
            }
            let navigate = navigate.clone();
            let picked_format = create_format.get_untracked();
            leptos::task::spawn_local(async move {
                let outcome = crate::api::create_draft_with_format(picked_format).await;
                // The route owner disposes this signal. A late reply must not navigate from a
                // different page (and an uncertain POST is never automatically repeated). A
                // reply for an earlier session is dropped as well: its draft is not this desk's.
                if creation.try_get_untracked().is_none()
                    || !in_scope()
                    || list.with_untracked(|s| s.access_error.is_some())
                {
                    return;
                }
                match outcome {
                    Ok(draft) => navigate(
                        &crate::routes::desk_draft_href(&draft.work_id),
                        Default::default(),
                    ),
                    Err(ApiError::Unauthenticated) => {
                        list.update(|s| s.deny(ApiError::Unauthenticated));
                    }
                    Err(error) => {
                        creation.update(|state| state.failed(error));
                    }
                }
            });
        }
    });
    let allowed = move || access_error.with(Option::is_none);
    let loading = Memo::new(move |_| list.with(|s| s.loading));
    view! {
        <DeskHeading private=true>
            <vink_ui::Link variant=vink_ui::LinkVariant::Standalone href=crate::pages::collections::DESK_PATH>
                "Bộ sưu tập"
            </vink_ui::Link>
            <Show when=allowed>
                <div class="vk-desk-heading__actions flex-wrap items-center gap-[8px] [min-inline-size:0] [max-inline-size:100%]" hidden=move || !show_tools.get() && !dock_open.get()>
                    <span class="vk-search-launcher">
                        // One node keeps focus while it turns from “open” into “close” (#540).
                        <vink_ui::IconButton
                            id=Signal::derive(move || if dock_open.get() { "close-draft-search" } else { "open-draft-search" }.to_string())
                            label=Signal::derive(move || if dock_open.get() { "Đóng ô tìm tác phẩm" } else { "Tìm tác phẩm" }.to_string())
                            icon=Signal::derive(move || if dock_open.get() { IconName::ArrowBack } else { IconName::Search })
                            expanded=dock_open controls="desk-search-form"
                            on_press=Callback::new(move |()| if dock_open.get_untracked() { close_dock.run(()) } else { open_dock() }) />
                    </span>
                </div>
                <form id="desk-search-form" role="search" class="vk-draft-search basis-full [min-inline-size:0]"
                    inert=move || !dock_open.get()
                    on:compositionstart=move |_| {
                        composing.set(true);
                        close_if_empty.set_value(false);
                    }
                    on:keydown=move |event| {
                        if event.key() == "Escape" && !event.is_composing() && event.key_code() != 229 && !composing.get_untracked() {
                            event.prevent_default();
                            close_dock.run(());
                        }
                    } on:submit=move |event| {
                    event.prevent_default(); submit.run(());
                }>
                    <div class="vk-draft-search__clip">
                        <SearchField id="draft-search" label="Tìm tác phẩm" placeholder="Tìm theo tên"
                            value=query variant=SearchVariant::Bar
                            help="Theo tên bản thảo; gồm cả tác phẩm đã đăng" on_clear=clear
                            on_input=move |input: vink_ui::TextInput| {
                                close_if_empty.set_value(false);
                                composing.set(input.composing); query.set(input.value);
                            } />
                    </div>
                </form>
            </Show>
        </DeskHeading>
        {move || access_error.get().map(|error| view! {
            <DeskAccess title=if error == ApiError::Unauthenticated { "Phiên đăng nhập cần được kiểm tra lại" } else { "Bạn không có quyền xem danh sách tác phẩm" }
                message="Mở Tài khoản để kiểm tra phiên hiện tại.">
                <a class=ButtonVariant::Filled.classes() href=crate::routes::ME_PATH>"Mở Tài khoản"</a>
            </DeskAccess>
        })}
        <Show when=allowed>
            <section id="drafts" class="vk-drafts-region [min-inline-size:0]" aria-labelledby="draft-list-title" aria-describedby="draft-privacy-description">
                <h2 id="draft-list-title" class="vk-ui-visually-hidden" tabindex="-1">"Tác phẩm của bạn"</h2>
                <p id="draft-privacy-description" hidden>"Bản nháp và số liệu chỉ mình bạn xem được. Thấm và Nhận xét thuộc bản đang công khai. " {crate::work_view::VIEWS_DESCRIPTION_VI} " Số cộng dồn theo tác phẩm và cập nhật khi tải lại danh sách."</p>
                <div class="vk-desk-works gap-vk-3 [min-inline-size:0]" data-testid="draft-content"
                    aria-busy=move || if loading.get() { "true" } else { "false" }>
                    <Show when=move || has_title.get()>
                        <div id="draft-filter" class="flex flex-wrap items-center gap-x-vk-2">
                            <span class="wrap-anywhere">"Đang lọc theo “"{move || applied.get()}"”"</span>
                            <Button id="clear-draft-filter" variant=ButtonVariant::Text on_press=move |_| clear.run(())>"Bỏ lọc tên"</Button>
                        </div>
                    </Show>
                    <CreateNotice creation=creation.into() loading=loading.into() refresh />
                    // The tools/input retain one owner through loading, empty, query and error.
                    <AuthorWorkListView list=list.into() show_tools filtered first_use no_results
                        status=status.into() on_status=Callback::new(move |picked: StatusFilter| status.set(picked))
                        sort=sort.into() on_sort=Callback::new(move |picked: DraftSort| sort.set(picked))
                        creation=creation.into() can_create create
                        create_format=create_format.into() on_format=Callback::new(move |picked: DocumentFormatDto| create_format.set(picked))
                        clear=clear_all more refresh refresh_disabled open_review review_pointer />
                </div>
            </section>
            <DeskReview session review_pointer />
        </Show>
    }.into_any()
}

#[cfg(feature = "browser")]
fn recover_desk_search_focus(dock_open: RwSignal<bool>, show_tools: Signal<bool>) {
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
        // The closing dock or retry control can disappear during render. A live
        // control that already has focus owns it, even on the same route.
        if doc
            .active_element()
            .is_some_and(|el| !matches!(el.tag_name().as_str(), "BODY" | "HTML") && available(&el))
        {
            return;
        }
        let id = match dock_open.try_get_untracked() {
            Some(true) => "draft-search",
            Some(false) if show_tools.try_get_untracked() == Some(true) => "open-draft-search",
            _ => "desk-title",
        };
        if let Some(control) = doc
            .get_element_by_id(id)
            .filter(available)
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

/// Renders read-only projections of the list and reports intents through callbacks.
#[component]
fn AuthorWorkListView(
    list: Signal<AuthorWorkReads>,
    first_use: Signal<bool>,
    no_results: Signal<bool>,
    show_tools: Signal<bool>,
    filtered: Signal<bool>,
    status: Signal<StatusFilter>,
    on_status: Callback<StatusFilter>,
    sort: Signal<DraftSort>,
    on_sort: Callback<DraftSort>,
    creation: Signal<CreateState>,
    can_create: Signal<bool>,
    create: Callback<()>,
    create_format: Signal<DocumentFormatDto>,
    on_format: Callback<DocumentFormatDto>,
    clear: Callback<()>,
    more: Callback<()>,
    refresh: Callback<()>,
    refresh_disabled: Signal<bool>,
    open_review: Callback<ReviewTarget>,
    review_pointer: RwSignal<Option<bool>>,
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
    view! {
        <div class="vk-draft-list relative gap-vk-3 [min-inline-size:0]">
            <crate::ui::RefreshProgress active=Signal::derive(move || list.with(|s| s.refreshing() && s.pages.loaded)) />
            <div class="vk-draft-controls flex flex-wrap items-center justify-between gap-[8px] [min-inline-size:0]">
                <Show when=move || ready.get() && !first_use.get()>
                    <CreateDraftControls creation can_create create create_format on_format />
                </Show>
                <div class="vk-draft-controls__status flex flex-wrap items-center gap-y-vk-1 gap-x-vk-2 [min-inline-size:0]">
                    <p id="draft-scope" class="vk-muted" class:vk-ui-visually-hidden=move || first_use.get() || (!stale() && !loading.get() && !no_results.get() && !filtered.get() && list.with(|s| s.pages.chain.pages <= 1 && s.pages.chain.next_cursor.is_none() && s.pages.part <= 1))
                        hidden=move || opening() || (load_error.with(Option::is_some) && !loaded.get())
                        role=move || (!opening()).then_some("status") aria-atomic="true" data-testid="draft-result-count">
                        <span data-testid=move || stale().then_some("author-work-stale")>
                            {move || if loading.get() && !appending.get() && loaded.get() { "Đang tải lại…".into() }
                            else if loading.get() && !appending.get() { "Đang tìm tác phẩm…".into() }
                            else if stale() { "Đang xem kết quả cũ.".into() }
                            else if load_error.with(Option::is_some) { "Chưa tải được kết quả.".into() }
                            else if no_results.get() { "Không có kết quả".into() }
                            else { format!("Hiển thị {} tác phẩm", works.with(Vec::len)) }}
                        </span>
                    </p>
                </div>
                <div id="draft-tools" class="vk-draft-tools flex-wrap justify-end gap-vk-2 ms-auto [min-inline-size:0] [max-inline-size:100%]" hidden=move || !show_tools.get()>
                    <Select id="draft-status" label="Trạng thái" required=true variant=SelectVariant::Inset16
                        options=StatusFilter::OPTIONS.into_iter().map(|item| ChoiceOption::new(item.value, item.label)).collect()
                        value=Signal::derive(move || Some(status.get().value.to_string()))
                        on_change={move |value: Option<String>| {
                            if let Some(picked) = StatusFilter::OPTIONS.into_iter().find(|item| Some(item.value) == value.as_deref()) {
                                on_status.run(picked);
                            }
                        }} />
                    <Select id="draft-sort" label="Sắp xếp" required=true variant=SelectVariant::Inset16
                        options=vec![ChoiceOption::new("recent", "Mới nhất"), ChoiceOption::new("title", "Tên A–Z")]
                        value=Signal::derive(move || Some(if sort.get() == DraftSort::Title { "title" } else { "recent" }.to_string()))
                        on_change={move |value: Option<String>| on_sort.run(if value.as_deref() == Some("title") { DraftSort::Title } else { DraftSort::Recent })} />
                </div>
                <Show when=move || show_tools.get() && sort.get() == DraftSort::Title>
                    <p class="vk-draft-sort-help vk-muted basis-full text-end">"Bỏ qua dấu khi sắp xếp."</p>
                </Show>
            </div>
            <Show when=move || restarted.get()>
                <p class="vk-muted" data-testid="draft-chain-restarted">"Đã tải lại từ đầu. Bạn có thể tải tiếp các tác phẩm phía sau."</p>
            </Show>
            <Show when=move || first_use.get()>
                <div data-testid="draft-empty">
                    <EmptyState artwork=EmptyArtwork::FirstDraft title="Chưa có tác phẩm nào" message="Một trang dành riêng cho những điều bạn muốn viết.">
                        <CreateDraftControls creation can_create create create_format on_format />
                    </EmptyState>
                </div>
            </Show>
            <Show when=move || no_results.get()>
                <div data-testid="draft-no-results">
                    <EmptyState artwork=EmptyArtwork::NoResults message="Thử đổi tên tìm kiếm hoặc trạng thái.">
                        <Button variant=ButtonVariant::Tonal id="clear-draft-search" on_press=move |_| clear.run(())>"Xem tất cả tác phẩm"</Button>
                    </EmptyState>
                </div>
            </Show>
            <Show when=opening>
                <DeskLoading />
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
            <ul id="draft-results" class="vk-draft-rows grid gap-vk-card-gap p-0 [list-style:none] empty:hidden" aria-label="Tác phẩm đã tải" role="list">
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
                        view! {
                            <li id=format!("draft-row-{}", work.work_id) class="vk-draft-row [min-inline-size:0]" data-testid="draft-row">
                                <AuthorWorkRow work=summary review_action=Box::new(move || view! {
                                    <Show when=move || row.with(|(_, show_review)| *show_review)>
                                        <ReviewTrigger work_id=review_work_id.clone()
                                            title=Signal::derive(move || row.with(|(w, _)| w.title.clone())) open=open_review review_pointer />
                                    </Show>
                                }.into_any()) />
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
    }.into_any()
}
