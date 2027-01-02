//! Tag filter sheet, branch selection lifecycle, and applied filter pills for Khám phá.
//! Reuses `api::tag_sheet_resource` (no separate catalog cache) and isolates choice/dismiss/focus
//! plans as host-testable pure functions.
use crate::api::{self, LoadError};
use crate::contract::{TagDto, TagList, TagRefDto, WorkList};
use crate::discovery::branch::{Branch, Limit, RootState, Selection};
use crate::discovery::{ExploreContext, ExploreQuery, requested_slug};
use leptos::prelude::*;
use vink_ui::{
    ActionSurface, Button, ButtonVariant, Dialog, DialogKind, DismissPolicy, Icon, IconButton,
    IconName,
};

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

/// Pure outcome of clicking a tag choice inside the filter sheet.
#[cfg(any(feature = "browser", test))]
#[derive(Clone, Debug, PartialEq, Eq)]
enum ChoicePlan {
    Refuse {
        label: String,
    },
    StayInSheet {
        target: BranchTarget,
        replace_picker_entry: bool,
    },
    DismissSameDestination,
    ReplaceAndClose,
    NativeClose,
}

#[cfg(any(feature = "browser", test))]
fn plan_choice(
    after: &After,
    search_mode: bool,
    has_picker_entry: bool,
    has_search_dismiss: bool,
    same_destination: bool,
) -> ChoicePlan {
    match after {
        After::Refused(label) => ChoicePlan::Refuse {
            label: label.clone(),
        },
        After::Stay(target) => ChoicePlan::StayInSheet {
            target: *target,
            replace_picker_entry: search_mode && has_picker_entry,
        },
        After::Close => {
            if has_search_dismiss && has_picker_entry {
                if same_destination {
                    ChoicePlan::DismissSameDestination
                } else {
                    ChoicePlan::ReplaceAndClose
                }
            } else {
                ChoicePlan::NativeClose
            }
        }
    }
}

#[cfg(any(feature = "browser", test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DismissHistoryPlan {
    IgnoreWhileClosing,
    ConsumeMovedEntry,
    StepBack,
    CloseInPlace,
}

#[cfg(any(feature = "browser", test))]
fn plan_dismiss_history(
    search_mode: bool,
    has_picker_entry: bool,
    closing: bool,
    picker_moved: bool,
) -> DismissHistoryPlan {
    if search_mode && has_picker_entry {
        if closing {
            DismissHistoryPlan::IgnoreWhileClosing
        } else if picker_moved {
            DismissHistoryPlan::ConsumeMovedEntry
        } else {
            DismissHistoryPlan::StepBack
        }
    } else {
        DismissHistoryPlan::CloseInPlace
    }
}

#[cfg(any(feature = "browser", test))]
fn dismiss_focus_target(
    search_mode: bool,
    trigger_id: &'static str,
    trigger_present: bool,
    search_open: bool,
) -> Option<&'static str> {
    if search_mode && trigger_present {
        Some(trigger_id)
    } else if !trigger_present {
        Some(if search_open {
            "public-query"
        } else {
            "open-public-search"
        })
    } else {
        None
    }
}

#[cfg(any(feature = "browser", test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BranchArrivalPlan {
    Wait,
    FocusBranch(&'static str),
    CloseLeaf { consume_moved_entry: bool },
}

#[cfg(any(feature = "browser", test))]
fn plan_branch_arrival(
    intent: &BranchFocus,
    read_tags: &[String],
    current_tags: &[String],
    read: &BranchAnswer,
    search_mode: bool,
    picker_moved: bool,
    has_picker_entry: bool,
) -> BranchArrivalPlan {
    if read_tags != intent.tags.as_slice() || current_tags != intent.tags.as_slice() {
        return BranchArrivalPlan::Wait;
    }
    if branch_row_shown(read, false) {
        let target = match intent.target {
            BranchTarget::Group => "modal-tag-branch",
            BranchTarget::All => "modal-tag-all",
        };
        BranchArrivalPlan::FocusBranch(target)
    } else {
        BranchArrivalPlan::CloseLeaf {
            consume_moved_entry: search_mode && picker_moved && has_picker_entry,
        }
    }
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
pub(super) fn DiscoveryFilters(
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
    let catalog_retry_ready = crate::pages::client_read_action_ready();
    let catalog_retry =
        Signal::derive(move || crate::pages::read_retry_state(catalog_retry_ready.get()));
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
        match plan_dismiss_history(
            search_mode,
            search_tag_picker_entry(),
            closing.get_value(),
            picker_moved.get_value(),
        ) {
            DismissHistoryPlan::IgnoreWhileClosing => return,
            DismissHistoryPlan::ConsumeMovedEntry => {
                // A root choice replaced the picker entry's URL: consume the entry in place,
                // never step Back past the branch the reader just chose.
                finish_moved_picker();
            }
            DismissHistoryPlan::StepBack => {
                if let Ok(history) = window().history() {
                    closing.set_value(true);
                    if history.back().is_ok() {
                        return;
                    }
                    closing.set_value(false);
                }
            }
            DismissHistoryPlan::CloseInPlace => (),
        }
        dismiss();
        #[cfg(feature = "browser")]
        if let Some(target) = dismiss_focus_target(
            search_mode,
            trigger_id,
            document().get_element_by_id(trigger_id).is_some(),
            search_open.get_untracked(),
        ) {
            crate::pages::focus_recovery(target);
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
            let Some(current_tags) = tags.try_get() else {
                return;
            };
            match plan_branch_arrival(
                &intent,
                &read_tags,
                &current_tags,
                &read,
                search_mode,
                picker_moved.get_value(),
                search_tag_picker_entry(),
            ) {
                BranchArrivalPlan::Wait => (),
                BranchArrivalPlan::FocusBranch(target) => {
                    pending_focus.set(None);
                    request_animation_frame(move || focus_no_scroll(target));
                }
                BranchArrivalPlan::CloseLeaf {
                    consume_moved_entry,
                } => {
                    pending_focus.set(None);
                    // The resolved leaf is an applied results URL, including on Back/Forward.
                    if consume_moved_entry {
                        finish_moved_picker();
                    }
                    open.set(false);
                    crate::pages::focus_recovery("community-stream");
                }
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
                        crate::pages::focus_recovery("tag-picker-title");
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

#[derive(Clone, Copy)]
pub(super) enum FilterRead {
    Loading,
    Ready(Signal<WorkList>),
    Failed,
}

fn classify_applied_tag(
    resolution: Option<&str>,
    loading: bool,
    failed: bool,
) -> (&'static str, Option<(IconName, &'static str)>) {
    // TagChip's retired note belongs to drafts. Public filters only explain search.
    match resolution {
        Some("not_found") => (
            "problem",
            Some((IconName::Error, "Không tìm thấy thẻ này.")),
        ),
        Some("retired") => ("retired", Some((IconName::Info, "Thẻ này đã ngừng dùng."))),
        None if loading => ("loading", None),
        None if failed => ("failed", None),
        None => ("unknown", None),
        _ => ("active", None),
    }
}

#[component]
pub(super) fn AppliedFilters(context: ExploreContext, read: FilterRead) -> AnyView {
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
    let failed = matches!(read, FilterRead::Failed);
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
                    let (status, note) = classify_applied_tag(
                        filter.map(|f| f.resolution.as_str()),
                        loading,
                        failed,
                    );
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
    let has_picker_entry = search_tag_picker_entry();
    let same_destination = matches!(after, After::Close)
        && sheet.dismiss_search_picker.is_some()
        && has_picker_entry
        && window()
            .location()
            .href()
            .ok()
            .and_then(|current| url::Url::parse(&current).ok())
            .is_some_and(|current| current.join(href).is_ok_and(|next| next == current));
    match plan_choice(
        after,
        sheet.search_mode,
        has_picker_entry,
        sheet.dismiss_search_picker.is_some(),
        same_destination,
    ) {
        ChoicePlan::Refuse { label } => {
            event.prevent_default();
            sheet.limited.set(Some(label));
        }
        ChoicePlan::StayInSheet {
            target,
            replace_picker_entry,
        } => {
            event.prevent_default();
            sheet.limited.set(None);
            sheet.pending_focus.set(Some(BranchFocus {
                target,
                tags: tags.to_vec(),
            }));
            if replace_picker_entry {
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
        ChoicePlan::DismissSameDestination => {
            event.prevent_default();
            // Consume the overlay entry without leaving an identical Back stop.
            if let Some(dismiss) = sheet.dismiss_search_picker {
                dismiss.run(());
            }
        }
        ChoicePlan::ReplaceAndClose => {
            event.prevent_default();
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
            crate::pages::focus_recovery("community-stream");
        }
        ChoicePlan::NativeClose => {
            sheet.open.set(false);
            sheet.pending_focus.set(None);
            crate::pages::focus_recovery("community-stream");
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
                    let (href, tags, after) = choice(
                        &context,
                        selection.choose_child(&tag_reference(&tag), &root),
                        &tag.label,
                        After::Close,
                    );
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
                        crate::pages::focus_recovery(format!("{id}-tag-branch"));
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

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "ssr")]
    use crate::contract::{TagFilter, WorkFilters};
    #[cfg(feature = "ssr")]
    use crate::discovery::ExploreMode;

    #[cfg(feature = "ssr")]
    fn empty_works() -> WorkList {
        WorkList {
            works: vec![],
            filters: WorkFilters {
                q: None,
                tags: vec![],
            },
            next_cursor: None,
        }
    }

    #[cfg(feature = "ssr")]
    fn context(q: &str, cursor: Option<&str>) -> ExploreContext {
        ExploreContext {
            mode: ExploreMode::Works,
            scope: None,
            query: ExploreQuery::new(q.into(), vec![], cursor.map(str::to_owned)),
            tag_document: None,
            tag_page: None,
        }
    }

    #[test]
    fn choice_dismiss_and_branch_arrival_plans_handle_history_and_stale_reads() {
        assert_eq!(
            plan_choice(&After::Refused("Thơ".into()), true, true, true, false),
            ChoicePlan::Refuse {
                label: "Thơ".into()
            }
        );
        assert_eq!(
            plan_choice(&After::Stay(BranchTarget::Group), true, true, true, false),
            ChoicePlan::StayInSheet {
                target: BranchTarget::Group,
                replace_picker_entry: true,
            }
        );
        assert_eq!(
            plan_choice(&After::Stay(BranchTarget::All), false, false, false, false),
            ChoicePlan::StayInSheet {
                target: BranchTarget::All,
                replace_picker_entry: false,
            }
        );
        assert_eq!(
            plan_choice(&After::Close, true, true, true, true),
            ChoicePlan::DismissSameDestination
        );
        assert_eq!(
            plan_choice(&After::Close, true, true, true, false),
            ChoicePlan::ReplaceAndClose
        );
        assert_eq!(
            plan_choice(&After::Close, false, false, false, false),
            ChoicePlan::NativeClose
        );

        assert_eq!(
            plan_dismiss_history(true, true, true, false),
            DismissHistoryPlan::IgnoreWhileClosing
        );
        assert_eq!(
            plan_dismiss_history(true, true, false, true),
            DismissHistoryPlan::ConsumeMovedEntry
        );
        assert_eq!(
            plan_dismiss_history(true, true, false, false),
            DismissHistoryPlan::StepBack
        );
        assert_eq!(
            plan_dismiss_history(false, false, false, false),
            DismissHistoryPlan::CloseInPlace
        );

        assert_eq!(
            dismiss_focus_target(true, "edit-search-tags", true, true),
            Some("edit-search-tags")
        );
        assert_eq!(
            dismiss_focus_target(false, "open-tag-filters", true, false),
            None
        );
        assert_eq!(
            dismiss_focus_target(false, "open-tag-filters", false, true),
            Some("public-query")
        );
        assert_eq!(
            dismiss_focus_target(false, "open-tag-filters", false, false),
            Some("open-public-search")
        );

        let root = TagRefDto {
            tag_id: "r1".into(),
            label: "Gia đình".into(),
            slug: "gia-dinh".into(),
        };
        let intent = BranchFocus {
            target: BranchTarget::Group,
            tags: vec!["gia-dinh".into()],
        };
        let populated = Some((
            root.clone(),
            Ok(TagList {
                tags: vec![TagDto {
                    tag_id: "c1".into(),
                    facet: "theme".into(),
                    label: "Tình mẹ".into(),
                    slug: "tinh-me".into(),
                    description: None,
                    status: "active".into(),
                    successor: None,
                    parent: Some(root.clone()),
                }],
                truncated: false,
                next_cursor: None,
                parent: Some(root.clone()),
            }),
        ));
        // Negative control: older branch read for another tag set never steals focus.
        assert_eq!(
            plan_branch_arrival(
                &intent,
                &["ky-uc".into()],
                &["gia-dinh".into()],
                &populated,
                true,
                true,
                true
            ),
            BranchArrivalPlan::Wait
        );
        assert_eq!(
            plan_branch_arrival(
                &intent,
                &["gia-dinh".into()],
                &["gia-dinh".into()],
                &populated,
                true,
                true,
                true
            ),
            BranchArrivalPlan::FocusBranch("modal-tag-branch")
        );
        let leaf = Some((
            root,
            Ok(TagList {
                tags: vec![],
                truncated: false,
                next_cursor: None,
                parent: None,
            }),
        ));
        assert_eq!(
            plan_branch_arrival(
                &intent,
                &["gia-dinh".into()],
                &["gia-dinh".into()],
                &leaf,
                true,
                true,
                true
            ),
            BranchArrivalPlan::CloseLeaf {
                consume_moved_entry: true
            }
        );
    }

    #[cfg(all(feature = "ssr", not(feature = "browser")))]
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

    #[cfg(feature = "ssr")]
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
                FilterRead::Ready(Signal::stored(empty_works())),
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

    #[cfg(feature = "ssr")]
    #[test]
    fn public_filter_notes_describe_the_pill_without_draft_instructions() {
        for (resolution, note) in [
            ("not_found", "Không tìm thấy thẻ này."),
            ("retired", "Thẻ này đã ngừng dùng."),
        ] {
            let mut list = empty_works();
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

    #[cfg(all(feature = "ssr", not(feature = "browser")))]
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
}
