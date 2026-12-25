use std::collections::HashSet;

use leptos::prelude::*;
use vink_ui::{
    ActionState, ActionSurface, Button, ButtonVariant, Dialog, DialogKind, DismissPolicy, Icon,
    IconButton, IconName, IconSize, Menu, MenuItem, SearchField, SearchVariant, TextInput,
};

use super::super::{PickState, member_status_line, pick_empty, pick_heading};
use super::{Editor, ReadProblem, action_state};
use crate::api::collections as api;
use crate::author_works::read_state::AuthorWorkReads;
use crate::contract::{
    ApiError,
    collections::{Command, OwnerCollection},
};
use crate::draft_list::display_title;
use crate::read_lifecycle::{Intent, ReadOwner};

const VISIBLE_MEMBERS: usize = 12;

#[component]
pub(super) fn Members(
    detail: RwSignal<Option<OwnerCollection>>,
    editor: Editor,
    id: StoredValue<String>,
    locked: Signal<bool>,
) -> AnyView {
    let offset = RwSignal::new(0_usize);
    let dragging = RwSignal::new(None::<String>);
    let follow_move = RwSignal::new(None::<(String, i64)>);
    // A removed row takes its menu trigger with it: focus the row now in its place.
    let follow_remove = RwSignal::new(None::<(String, usize)>);
    let size = Memo::new(move |_| {
        detail.with(|value| value.as_ref().map_or(0, |value| value.members.len()))
    });
    Effect::new(move |_| {
        let last = size.get().saturating_sub(1) / VISIBLE_MEMBERS * VISIBLE_MEMBERS;
        if offset.get_untracked() > last {
            offset.set(last);
        }
    });

    // Follow the actual member when a confirmed move crosses the page boundary.
    Effect::new(move |_| {
        let Some((work, version)) = follow_move.get() else {
            return;
        };
        if locked.get() {
            return;
        }
        let Some((next_version, index)) = detail.with(|value| {
            value.as_ref().and_then(|value| {
                value
                    .members
                    .iter()
                    .position(|item| item.work_id == work)
                    .map(|index| (value.order_version, index))
            })
        }) else {
            follow_move.set(None);
            return;
        };
        follow_move.set(None);
        if next_version == version {
            return;
        }
        let trigger = member_trigger(&work);
        if document()
            .active_element()
            .is_some_and(|el| el.tag_name() != "BODY" && el.id() != trigger)
        {
            return;
        }
        offset.set(index / VISIBLE_MEMBERS * VISIBLE_MEMBERS);
        request_animation_frame(move || {
            if id.try_get_value().is_some()
                && document()
                    .active_element()
                    .is_none_or(|el| el.tag_name() == "BODY" || el.id() == trigger)
            {
                crate::shell::focus_without_scroll(document().get_element_by_id(&trigger));
            }
        });
    });
    let reorder = Callback::new(move |(source, target): (String, usize)| {
        if locked.get_untracked() {
            return;
        }
        let Some(value) = detail.get_untracked() else {
            return;
        };
        let Some(work_ids) = move_to(&value, &source, target) else {
            return;
        };
        follow_move.set(Some((source.clone(), value.order_version)));
        crate::shell::focus_without_scroll(document().get_element_by_id(&member_trigger(&source)));
        editor.command(
            id.get_value(),
            Command::Reorder {
                expected_order_version: value.order_version,
                work_ids,
            },
        );
    });
    Effect::new(move |_| {
        let Some((work, index)) = follow_remove.get() else {
            return;
        };
        if locked.get() {
            return;
        }
        let next = detail.with(|value| {
            value.as_ref().and_then(|value| {
                if value.members.iter().any(|member| member.work_id == work) {
                    return None;
                }
                Some(
                    value
                        .members
                        .get(index)
                        .or_else(|| index.checked_sub(1).and_then(|at| value.members.get(at)))
                        .map(|member| member_trigger(&member.work_id)),
                )
            })
        });
        // Still a member: the removal failed or is not confirmed yet.
        let Some(next) = next else {
            return;
        };
        follow_remove.set(None);
        request_animation_frame(move || {
            let lost = document()
                .active_element()
                .is_none_or(|el| matches!(el.tag_name().as_str(), "BODY" | "HTML"));
            if lost {
                let target = next
                    .and_then(|id| document().get_element_by_id(&id))
                    .or_else(|| document().get_element_by_id("collection-members-title"));
                crate::shell::focus_without_scroll(target);
            }
        });
    });
    let remove = Callback::new(move |work: String| {
        if locked.get_untracked() {
            return;
        }
        let index = detail.with_untracked(|value| {
            value.as_ref().and_then(|value| {
                value
                    .members
                    .iter()
                    .position(|member| member.work_id == work)
            })
        });
        if let Some(index) = index {
            follow_remove.set(Some((work.clone(), index)));
            editor.command(id.get_value(), Command::Remove { work_id: work });
        }
    });
    let add_open = RwSignal::new(false);

    view! {
        <section class="vk-collections__section" aria-labelledby="collection-members-title">
            // #987: a section title with its one action on the same row; the list follows it.
            <div class="vk-collections__members-heading">
                <h2 id="collection-members-title" tabindex="-1" class="vk-ui-heading">"Tác phẩm"</h2>
                <Button id=ADD_TRIGGER variant=ButtonVariant::Tonal leading=IconName::Add has_popup="dialog"
                    state=move || action_state(locked.get())
                    on_press=move |()| {
                        editor.notice.set(None);
                        add_open.set(true);
                    }>"Thêm tác phẩm"</Button>
            </div>
            // #989: a reorder that met a newer order says so beside the list it re-read. A
            // failed re-read shows the read failure instead, so the notice waits for success.
            <div class="vk-collections__order-notice-host" role="status">
                <Show when=move || editor.order_changed.get() && !locked.get()>
                    <div class="vk-collections__order-notice" data-testid="collection-order-notice">
                        <Icon name=IconName::Refresh size=IconSize::Small />
                        <span>"Thứ tự đã đổi ở nơi khác. Danh sách đã cập nhật."</span>
                        <IconButton id="collection-order-notice-close" label="Đóng thông báo" icon=IconName::Close
                            on_press=move |()| {
                                editor.order_changed.set(false);
                                crate::pages::focus_recovery("collection-members-title");
                            } />
                    </div>
                </Show>
            </div>
            <Show when=move || size.get() == 0>
                <crate::ui::empty_state::EmptyState compact=true icon=IconName::BookmarkBorder
                    message="Tuyển tập chưa có tác phẩm." />
            </Show>
            <ol class="vk-collections__items" start=move || offset.get() + 1>
                <For each=move || detail.with(|value| value.as_ref().map(|value| {
                        value.members.iter().skip(offset.get()).take(VISIBLE_MEMBERS)
                            .map(|member| member.work_id.clone()).collect::<Vec<_>>()
                    }).unwrap_or_default())
                    key=Clone::clone
                    children=move |work| view! { <MemberRow work detail locked dragging reorder remove /> } />
            </ol>
            <div class="vk-collections__actions">
                <Show when=move || { size.get() > VISIBLE_MEMBERS }>
                    <Button variant=ButtonVariant::Text state=move || action_state(offset.get() == 0 || locked.get())
                        on_press=move |()| offset.update(|offset| *offset = offset.saturating_sub(VISIBLE_MEMBERS))>
                        "Trang tác phẩm trước"
                    </Button>
                    <Button variant=ButtonVariant::Text
                        state=move || action_state(offset.get() + VISIBLE_MEMBERS >= size.get() || locked.get())
                        on_press=move |()| offset.update(|offset| *offset += VISIBLE_MEMBERS)>
                        "Trang tác phẩm sau"
                    </Button>
                </Show>
            </div>
            <AddWorks open=add_open editor id detail locked />
        </section>
    }.into_any()
}

fn move_to(collection: &OwnerCollection, source: &str, target: usize) -> Option<Vec<String>> {
    let mut order: Vec<_> = collection
        .members
        .iter()
        .map(|member| member.work_id.clone())
        .collect();
    let start = order.iter().position(|id| id == source)?;
    if start == target || target >= order.len() {
        return None;
    }
    let moved = order.remove(start);
    order.insert(target, moved);
    Some(order)
}

/// The menu trigger of a member row; reorder and removal return focus here.
fn member_trigger(work: &str) -> String {
    format!("collection-menu-{work}-trigger")
}

/// What a member row's menu asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MemberAction {
    Up,
    Down,
    Remove,
}

#[component]
fn MemberRow(
    work: String,
    detail: RwSignal<Option<OwnerCollection>>,
    locked: Signal<bool>,
    dragging: RwSignal<Option<String>>,
    reorder: Callback<(String, usize)>,
    remove: Callback<String>,
) -> AnyView {
    let work = StoredValue::new(work);
    let position = Memo::new(move |_| {
        detail.with(|value| {
            value.as_ref().and_then(|value| {
                value
                    .members
                    .iter()
                    .position(|member| member.work_id == work.get_value())
            })
        })
    });
    let size = Memo::new(move |_| {
        detail.with(|value| value.as_ref().map_or(0, |value| value.members.len()))
    });
    let title = Signal::derive(move || {
        let Some(index) = position.get() else {
            return "Tác phẩm không khả dụng".into();
        };
        detail.with(|value| {
            value
                .as_ref()
                .and_then(|value| value.members.get(index))
                .filter(|member| member.available)
                .map_or_else(
                    || "Tác phẩm không khả dụng".into(),
                    |member| {
                        member.title.as_deref().map_or_else(
                            || format!("Tác phẩm ở vị trí {}", index + 1),
                            display_title,
                        )
                    },
                )
        })
    });
    let status = Memo::new(move |_| {
        let index = position.get()?;
        detail.with(|value| member_status_line(value.as_ref()?.members.get(index)?.status))
    });
    // #989 (CHOICE-C): Lên, Xuống, then Bỏ khỏi tuyển tập after a separator. An item a write or the
    // list edge forbids stays in the menu, disabled.
    let items = Signal::derive(move || {
        let lock = locked.get();
        let index = position.get();
        let first = index.is_none_or(|index| index == 0);
        let last = index.is_none_or(|index| index + 1 >= size.get());
        vec![
            MenuItem::new("up", "Lên", MemberAction::Up)
                .icon(IconName::ArrowUpward)
                .disabled(lock || first),
            MenuItem::new("down", "Xuống", MemberAction::Down)
                .icon(IconName::ArrowDownward)
                .disabled(lock || last),
            MenuItem::new("remove", "Bỏ khỏi tuyển tập", MemberAction::Remove)
                .icon(IconName::Close)
                .danger()
                .separated()
                .disabled(lock),
        ]
    });
    let select = Callback::new(move |action: MemberAction| {
        let delta = match action {
            MemberAction::Up => -1,
            MemberAction::Down => 1,
            MemberAction::Remove => return remove.run(work.get_value()),
        };
        if let Some(target) = position
            .get_untracked()
            .and_then(|index| index.checked_add_signed(delta))
        {
            reorder.run((work.get_value(), target));
        }
    });
    let is_dragging = move || dragging.with(|drag| drag.as_ref() == Some(&work.get_value()));
    view! {
        <li class="vk-collections__member"
            class:vk-collections__member--dragging=is_dragging
            on:dragover=move |event: web_sys::DragEvent| {
                if !locked.get_untracked() && dragging.with_untracked(Option::is_some) {
                    event.prevent_default();
                    if let Some(transfer) = event.data_transfer() {
                        transfer.set_drop_effect("move");
                    }
                }
            }
            on:drop=move |event: web_sys::DragEvent| {
                if let Some(source) = dragging.get_untracked() {
                    event.prevent_default();
                    dragging.set(None);
                    if let Some(target) = position.get_untracked() {
                        reorder.run((source, target));
                    }
                }
            }>
            <span class="vk-collections__grip" aria-hidden="true"
                draggable=move || if locked.get() { "false" } else { "true" }
                on:dragstart=move |event: web_sys::DragEvent| {
                    if locked.get_untracked() {
                        event.prevent_default();
                    } else if let Some(transfer) = event.data_transfer() {
                        transfer.set_effect_allowed("move");
                        let _ = transfer.set_data("text/plain", "");
                        dragging.set(Some(work.get_value()));
                    }
                }
                on:dragend=move |_| dragging.set(None)><Icon name=IconName::DragIndicator /></span>
            <span class="vk-collections__member-main">
                <span class="vk-collections__member-title">{move || title.get()}<Show when=is_dragging>
                    <span class="vk-collections__drag-note">" · đang kéo"</span>
                </Show></span>
                {move || status.get().map(|(icon, text, attention)| view! {
                    <span class="vk-collections__member-status"
                        class:vk-collections__member-status--attention=attention>
                        <Icon name=icon size=IconSize::Small /><span>{text}</span>
                    </span>
                })}
            </span>
            <Menu id=format!("collection-menu-{}", work.get_value())
                label=Signal::derive(move || format!("Thao tác · {}", title.get()))
                items on_select=select />
        </li>
    }
    .into_any()
}

const ADD_TRIGGER: &str = "collection-open-picker";
const ADD_DIALOG: &str = "collection-add-works";
const ADD_MORE: &str = "collection-add-more";
/// One short page keeps the dialog light; “Xem thêm” continues from the same cursor.
const PICK_PAGE: usize = 12;
/// Typing pauses this long before the owner's works are searched; an IME composition waits for
/// its own end.
const SEARCH_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(300);
/// A downward swipe this long (CSS px) on the bottom sheet closes it, as the X does.
const SWIPE_CLOSE: f64 = 72.0;

/// #988 (CHOICE-E): add works from a Dialog, a bottom sheet below 760 px. Its content mounts on
/// open, so each opening starts at “Gần đây” with no query and no earlier presses.
#[component]
fn AddWorks(
    open: RwSignal<bool>,
    editor: Editor,
    id: StoredValue<String>,
    detail: RwSignal<Option<OwnerCollection>>,
    locked: Signal<bool>,
) -> impl IntoView {
    let close = Callback::new(move |()| open.set(false));
    Effect::new(move |_| editor.quiet.set(open.get()));
    on_cleanup(move || {
        let _ = editor.quiet.try_set(false);
    });
    view! {
        <Dialog id=ADD_DIALOG open title="Thêm vào tuyển tập" kind=DialogKind::Sheet focus_title=true
            dismiss=DismissPolicy::EscapeAndOutside on_dismiss=move |_| close.run(())
            header_action=move || view! { <IconButton id="collection-add-close" label="Đóng"
                icon=IconName::Close on_press=close /> }>
            <Show when=move || open.get()>
                <AddWorksBody editor id detail locked close />
            </Show>
        </Dialog>
    }
}

#[component]
fn AddWorksBody(
    editor: Editor,
    id: StoredValue<String>,
    detail: RwSignal<Option<OwnerCollection>>,
    locked: Signal<bool>,
    close: Callback<()>,
) -> impl IntoView {
    // The text being typed (and composed) stays apart from the searched query.
    let query = RwSignal::new(String::new());
    let applied = RwSignal::new(String::new());
    let composing = RwSignal::new(false);
    let timer: StoredValue<Option<TimeoutHandle>, LocalStorage> = StoredValue::new_local(None);
    let list = RwSignal::new(AuthorWorkReads::new());
    let reads = StoredValue::new(ReadOwner::new(String::new()));
    // Works the owner pressed + for in this opening; a row checks only once the App confirms.
    let requested = RwSignal::new(HashSet::<String>::new());
    let focus_added = RwSignal::new(None::<String>);

    let read = move |intent: Intent| {
        let Some(Some(cursor)) = list.try_with_untracked(|s| s.request(intent)) else {
            return;
        };
        let Some(Some(ticket)) = reads.try_update_value(|r| r.begin(intent, cursor)) else {
            return;
        };
        list.update(|s| s.begin(intent));
        let principal = editor.principal.get_value();
        leptos::task::spawn_local(async move {
            let answer = api::works(
                &principal,
                &ticket.scope,
                PICK_PAGE,
                ticket.cursor.as_deref(),
            )
            .await;
            let on_more = document()
                .active_element()
                .is_some_and(|element| element.id() == ADD_MORE);
            let before = list
                .try_with_untracked(|s| s.pages.works.len())
                .unwrap_or(0);
            let settled = reads.try_update_value(|r| {
                list.try_maybe_update(|s| {
                    let settled = s.settle(r, &ticket, answer);
                    (settled.is_some(), settled)
                })
                .flatten()
            });
            // “Xem thêm” may disappear with the last page: continue at the first new row.
            if let Some(Some(settled)) = settled
                && settled.loaded()
                && on_more
                && intent == Intent::Append
            {
                request_animation_frame(move || {
                    use wasm_bindgen::JsCast;
                    let row = document()
                        .query_selector_all(&format!("#{ADD_DIALOG} .vk-collections__pick"))
                        .ok()
                        .and_then(|rows| rows.item(before as u32));
                    if let Some(target) = row
                        .and_then(|row| row.dyn_into::<web_sys::Element>().ok())
                        .and_then(|row| {
                            row.query_selector("button, [tabindex='-1']").ok().flatten()
                        })
                        .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
                    {
                        let _ = target.focus();
                    }
                });
            }
        });
    };
    Effect::new(move |_| {
        let scope = applied.get();
        reads.update_value(|r| r.change_scope(scope));
        list.update(AuthorWorkReads::change_scope);
        read(Intent::Initial);
    });

    let cancel_timer = move || {
        if let Some(Some(handle)) = timer.try_update_value(Option::take) {
            handle.clear();
        }
    };
    let apply = move |text: String| {
        cancel_timer();
        // A blank search (spaces or a lone diacritic) is the recent list, not a query.
        let text = if crate::search::search_key(&text).is_empty() {
            String::new()
        } else {
            text.trim().to_string()
        };
        if applied.try_get_untracked().is_some_and(|now| now != text) {
            applied.set(text);
        }
    };
    let on_input = Callback::new(move |input: TextInput| {
        composing.set(input.composing);
        query.set(input.value.clone());
        cancel_timer();
        if input.composing {
            return;
        }
        let value = input.value;
        if let Ok(handle) = set_timeout_with_handle(
            move || {
                if composing.try_get_untracked() == Some(false) {
                    apply(value);
                }
            },
            SEARCH_DEBOUNCE,
        ) {
            timer.set_value(Some(handle));
        }
    });

    use_sheet_swipe(ADD_DIALOG, close);
    on_cleanup(move || {
        if let Some(Some(handle)) = timer.try_update_value(Option::take) {
            handle.clear();
        }
        reads.try_update_value(|r| r.dispose());
    });

    let more_state = move || {
        if list.with(|s| s.appending) {
            ActionState::Disabled { reason: None }
        } else {
            ActionState::Enabled
        }
    };
    let rows = move || {
        list.with(|s| {
            s.pages
                .works
                .iter()
                .map(|work| (work.work_id.clone(), display_title(&work.title)))
                .collect::<Vec<_>>()
        })
    };
    view! {
        <SearchField id="collection-add-search" label="Tìm tác phẩm của bạn" placeholder="Tìm tác phẩm của bạn"
            value=query variant=SearchVariant::Bar on_input
            on_submit=Callback::new(move |text: String| if !composing.get_untracked() { apply(text) })
            on_clear=Callback::new(move |()| { query.set(String::new()); apply(String::new()); }) />
        <div class="vk-collections__pick-feedback" aria-live="polite" data-testid="collection-add-status">
            <Show when=move || editor.busy.get()><p>"Đang thêm…"</p></Show>
            {move || editor.error.get().map(|error| view! { <p role="alert">{super::error_text(error)}</p> })}
        </div>
        <Show when=move || editor.pending.with(Option::is_some) && !editor.busy.get()>
            <Button id="collection-add-retry" variant=ButtonVariant::Outlined
                on_press=move |()| editor.send()>"Thử lại thao tác"</Button>
        </Show>
        <h3 id="collection-add-list-label" class="vk-collections__pick-label">{move || pick_heading(&applied.get())}</h3>
        {move || {
            let s = list.get();
            if s.access_error.is_some() {
                return view! { <p role="status">"Hãy kiểm tra lại phiên đăng nhập và quyền của bạn."</p> }.into_any();
            }
            if s.load_error.is_some() {
                return view! { <ReadProblem label="Chưa tải được tác phẩm của bạn."
                    retry=Callback::new(move |()| read(Intent::Refresh)) inline=true /> }.into_any();
            }
            if s.opening() || (s.refreshing() && s.pages.works.is_empty()) {
                return view! { <crate::ui::PendingList label="Đang tải tác phẩm…" shape=vink_ui::SkeletonShape::Byline rows=4 /> }.into_any();
            }
            let query = applied.get_untracked();
            s.empty_head()
                .then(|| view! { <p class="vk-collections__pick-empty" role="status">{pick_empty(&query)}</p> })
                .into_any()
        }}
        <ul class="vk-collections__pick-list" aria-labelledby="collection-add-list-label">
            <For each=rows key=Clone::clone
                children=move |(work, title)| view! { <PickRow work title editor id detail locked requested focus_added /> } />
        </ul>
        {move || list.with(|s| s.page_error.clone()).map(|error| {
            let restart = matches!(error, ApiError::Invalid { .. });
            view! { <ReadProblem label=if restart { "Danh sách đã thay đổi." } else { "Chưa tải thêm được tác phẩm." }
                action=if restart { "Về trang đầu" } else { "Thử lại" }
                retry=Callback::new(move |()| read(if restart { Intent::Refresh } else { Intent::Append })) inline=true /> }
        })}
        <Show when=move || list.with(|s| s.pages.loaded && s.page_error.is_none() && s.pages.chain.next_cursor.is_some())>
            <div class="vk-collections__pick-more">
                <Button id=ADD_MORE variant=ButtonVariant::Text state=more_state
                    on_press=move |()| read(Intent::Append)>"Xem thêm"</Button>
            </div>
        </Show>
    }
}

/// `touches[0]` or `changedTouches[0]` of a touch event as client coordinates.
fn touch_point(event: &web_sys::TouchEvent, list: &str) -> Option<(f64, f64)> {
    let touches = js_sys::Reflect::get(event.as_ref(), &list.into()).ok()?;
    let first = js_sys::Reflect::get(&touches, &0.into()).ok()?;
    let x = js_sys::Reflect::get(&first, &"clientX".into())
        .ok()?
        .as_f64()?;
    let y = js_sys::Reflect::get(&first, &"clientY".into())
        .ok()?
        .as_f64()?;
    Some((x, y))
}

#[component]
fn PickRow(
    work: String,
    title: String,
    editor: Editor,
    id: StoredValue<String>,
    detail: RwSignal<Option<OwnerCollection>>,
    locked: Signal<bool>,
    requested: RwSignal<HashSet<String>>,
    focus_added: RwSignal<Option<String>>,
) -> impl IntoView {
    let work = StoredValue::new(work);
    let state_id = StoredValue::new(format!("collection-add-state-{}", work.get_value()));
    let state = Memo::new(move |_| {
        let member = detail.with(|value| {
            value.as_ref().is_some_and(|value| {
                value
                    .members
                    .iter()
                    .any(|member| member.work_id == work.get_value())
            })
        });
        PickState::of(
            member,
            requested.with(|works| works.contains(&work.get_value())),
        )
    });
    // The pressed button leaves with the confirmation; its row's check keeps the focus.
    Effect::new(move |_| {
        if state.get() != PickState::Added
            || focus_added.with_untracked(|focus| focus.as_ref() != Some(&work.get_value()))
        {
            return;
        }
        focus_added.set(None);
        request_animation_frame(move || {
            let lost = document()
                .active_element()
                .is_none_or(|el| matches!(el.tag_name().as_str(), "BODY" | "HTML" | "DIALOG"));
            if lost && let Some(id) = state_id.try_get_value() {
                crate::shell::focus_without_scroll(document().get_element_by_id(&id));
            }
        });
    });
    let label = format!("Thêm · {title}");
    view! {
        <li class="vk-collections__pick">
            <span class="vk-collections__pick-title">{title}</span>
            {move || match state.get().label() {
                None => view! {
                    <IconButton icon=IconName::Add surface=ActionSurface::Tonal label=Signal::stored(label.clone())
                        id=Signal::stored(format!("collection-add-{}", work.get_value()))
                        state=move || action_state(locked.get())
                        on_press=move |()| {
                            requested.update(|works| { works.insert(work.get_value()); });
                            focus_added.set(Some(work.get_value()));
                            editor.command(id.get_value(), Command::Add { work_id: work.get_value() });
                        } />
                }.into_any(),
                Some(text) => view! {
                    <span class="vk-collections__pick-state" id=state_id.get_value() tabindex="-1">
                        <Icon name=IconName::Check size=IconSize::Small />{text}
                    </span>
                }.into_any(),
            }}
        </li>
    }
}

pub(super) fn use_sheet_swipe(dialog_id: &'static str, close: Callback<()>) {
    // Swipe down on the bottom sheet closes it. Touch events still end after the browser takes
    // a pan; coordinates come from the event object, so no extra web-sys feature is needed.
    let swipe = StoredValue::new(None::<(f64, f64)>);
    let sheet = move || {
        window()
            .match_media("(max-width: 759.98px)")
            .ok()
            .flatten()
            .is_some_and(|query| query.matches())
    };
    let dialog_at_top = move || {
        document()
            .get_element_by_id(dialog_id)
            .is_some_and(|dialog| dialog.scroll_top() <= 0)
    };
    let touch_start = window_event_listener(leptos::ev::touchstart, move |event| {
        use wasm_bindgen::JsCast;
        let inside = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|el| {
                el.closest(&format!("#{dialog_id}"))
                    .ok()
                    .flatten()
                    .is_some()
            });
        let point = touch_point(&event, "touches");
        swipe.set_value(
            (inside && sheet() && dialog_at_top())
                .then_some(point)
                .flatten(),
        );
    });
    let touch_end = window_event_listener(leptos::ev::touchend, move |event| {
        let Some(Some((x, y))) = swipe.try_update_value(Option::take) else {
            return;
        };
        if let Some((end_x, end_y)) = touch_point(&event, "changedTouches") {
            let (dx, dy) = (end_x - x, end_y - y);
            if dy >= SWIPE_CLOSE && dy > 2.0 * dx.abs() && dialog_at_top() {
                close.run(());
            }
        }
    });
    on_cleanup(move || {
        touch_start.remove();
        touch_end.remove();
    });
}
