use leptos::prelude::*;
use vink_ui::{Button, ButtonVariant, Icon, IconButton, IconName};

use super::{Editor, ReadProblem, action_state};
use crate::api::collections as api;
use crate::contract::{
    ApiError,
    collections::{Command, OwnerCollection},
};
use crate::draft_list::display_title;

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
    let open_actions = RwSignal::new(None::<String>);
    let follow_move = RwSignal::new(None::<(String, i64)>);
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
        let trigger = format!("collection-actions-{work}");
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
        open_actions.set(None);
        crate::shell::focus_without_scroll(
            document().get_element_by_id(&format!("collection-actions-{source}")),
        );
        editor.command(
            id.get_value(),
            Command::Reorder {
                expected_order_version: value.order_version,
                work_ids,
            },
        );
    });
    let picker_open = RwSignal::new(false);

    view! {
        <section class="vk-collections__section" aria-labelledby="collection-members-title">
            // #987: a section title with its one action on the same row; the list follows it
            // directly, so the interim picker (Dialog in #988) opens after the list.
            <div class="vk-collections__members-heading">
                <h2 id="collection-members-title" tabindex="-1" class="vk-ui-heading">"Tác phẩm"</h2>
                {move || {
                    // The open picker turns the action into a quieter Close: an Add glyph would
                    // still read as "add" while it closes the list.
                    let open = picker_open.get();
                    view! {
                        <Button id="collection-open-picker"
                            variant=if open { ButtonVariant::Outlined } else { ButtonVariant::Tonal }
                            leading=if open { IconName::Close } else { IconName::Add }
                            expanded=picker_open state=move || action_state(locked.get())
                            on_press=move |()| {
                                let open = !picker_open.get_untracked();
                                picker_open.set(open);
                                super::super::super::super::focus_recovery(
                                    if open { "collection-picker-title" } else { "collection-open-picker" },
                                );
                            }>{if open { "Đóng danh sách tác phẩm" } else { "Thêm tác phẩm" }}</Button>
                    }
                }}
            </div>
            <Show when=move || size.get() == 0>
                <crate::ui::empty_state::EmptyState compact=true icon=IconName::BookmarkBorder
                    message="Bộ sưu tập chưa có tác phẩm." />
            </Show>
            <ol class="vk-collections__items" start=move || offset.get() + 1>
                <For each=move || detail.with(|value| value.as_ref().map(|value| {
                        value.members.iter().skip(offset.get()).take(VISIBLE_MEMBERS)
                            .map(|member| member.work_id.clone()).collect::<Vec<_>>()
                    }).unwrap_or_default())
                    key=Clone::clone
                    children=move |work| view! { <MemberRow work detail editor id locked dragging reorder open_actions /> } />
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
            <Show when=move || picker_open.get()>
                <WorkPicker editor id detail locked />
            </Show>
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

#[component]
fn MemberRow(
    work: String,
    detail: RwSignal<Option<OwnerCollection>>,
    editor: Editor,
    id: StoredValue<String>,
    locked: Signal<bool>,
    dragging: RwSignal<Option<String>>,
    reorder: Callback<(String, usize)>,
    open_actions: RwSignal<Option<String>>,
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
    let trigger_id = StoredValue::new(format!("collection-actions-{}", work.get_value()));
    let panel_id = format!("collection-options-{}", work.get_value());
    let expanded =
        Signal::derive(move || open_actions.with(|id| id.as_ref() == Some(&work.get_value())));
    let move_by = move |delta| {
        if let Some(target) = position
            .get_untracked()
            .and_then(|index| index.checked_add_signed(delta))
        {
            reorder.run((work.get_value(), target));
        }
    };
    view! {
        <li class="vk-collections__member"
            on:keydown=move |event: web_sys::KeyboardEvent| {
                if event.key() == "Escape" && expanded.get_untracked() {
                    event.prevent_default();
                    open_actions.set(None);
                    crate::shell::focus_without_scroll(document().get_element_by_id(&trigger_id.get_value()));
                }
            }
            class:vk-collections__member--dragging=move || dragging.with(|drag| drag.as_ref() == Some(&work.get_value()))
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
            <span class="vk-collections__member-title">{move || title.get()}</span>
            <IconButton icon=IconName::MoreVert label=Signal::derive(move || format!("Tùy chọn · {}", title.get()))
                id=Signal::stored(trigger_id.get_value()) controls=panel_id.clone() expanded state=move || action_state(locked.get())
                on_press=move |()| open_actions.set((!expanded.get_untracked()).then(|| work.get_value())) />
            <div id=panel_id class="vk-collections__options" hidden=move || !expanded.get()>
                <Button variant=ButtonVariant::Text leading=IconName::ArrowUpward
                    id=format!("collection-move-up-{}", work.get_value())
                    accessible_label=Signal::derive(move || format!("Lên · {}", title.get()))
                    state=move || action_state(locked.get() || position.get().is_none_or(|index| index == 0))
                    on_press=move |()| move_by(-1)>"Lên"</Button>
                <Button variant=ButtonVariant::Text leading=IconName::ArrowDownward
                    id=format!("collection-move-down-{}", work.get_value())
                    accessible_label=Signal::derive(move || format!("Xuống · {}", title.get()))
                    state=move || action_state(locked.get() || position.get().is_none_or(|index| index + 1 >= size.get()))
                    on_press=move |()| move_by(1)>"Xuống"</Button>
                <Button variant=ButtonVariant::DangerText accessible_label=Signal::derive(move || format!("Bỏ khỏi bộ · {}", title.get()))
                    state=move || action_state(locked.get())
                    on_press=move |()| editor.command(id.get_value(), Command::Remove { work_id: work.get_value() })>"Bỏ khỏi bộ"</Button>
            </div>
        </li>
    }.into_any()
}

#[component]
fn WorkPicker(
    editor: Editor,
    id: StoredValue<String>,
    detail: RwSignal<Option<OwnerCollection>>,
    locked: Signal<bool>,
) -> AnyView {
    let cursor = RwSignal::new(None::<String>);
    let data = LocalResource::new(move || {
        let principal = editor.principal.get_value();
        let cursor = cursor.get();
        async move { api::works(&principal, cursor.as_deref()).await }
    });
    view! {
        <section class="vk-collections__section" aria-labelledby="collection-picker-title">
            <h3 id="collection-picker-title" tabindex="-1" class="vk-ui-heading">"Tác phẩm của tôi"</h3>
            <Suspense fallback=|| view! { <crate::ui::PendingRead label="Đang tải tác phẩm…" /> }>
                {move || match data.get() {
                    Some(Ok(page)) => {
                        let available: Vec<_> = page.works.into_iter().filter(|work| {
                            !detail.with(|value| value.as_ref().is_some_and(|value| {
                                value.members.iter().any(|member| member.work_id == work.work_id)
                            }))
                        }).collect();
                        view! {
                            {available.is_empty().then(|| view! { <p>"Trang này không còn tác phẩm để thêm."</p> })}
                            <ul class="vk-collections__items">
                                {available.into_iter().map(|work| {
                                    let title = display_title(&work.title).to_string();
                                    let label = format!("Thêm · {title}");
                                    view! { <li class="vk-collections__picker-row">
                                        <span>{title}</span>
                                        <Button variant=ButtonVariant::Text leading=IconName::Add
                                            accessible_label=Signal::stored(label)
                                            state=move || action_state(locked.get())
                                            on_press=move |()| editor.command(id.get_value(), Command::Add { work_id: work.work_id.clone() })>
                                            "Thêm"
                                        </Button>
                                    </li> }
                                }).collect_view()}
                            </ul>
                            <super::super::super::Paging next=page.next_cursor continued=cursor.get().is_some()
                                change_page=Callback::new(move |next| cursor.set(next)) />
                        }.into_any()
                    }
                    Some(Err(error)) => {
                        let restart = matches!(error, ApiError::Invalid { ref field } if field.as_deref() == Some("cursor"));
                        view! { <ReadProblem label=if restart { "Danh sách đã thay đổi." } else { "Chưa tải được tác phẩm của bạn." }
                            action=if restart { "Về trang đầu" } else { "Thử lại" }
                            retry=Callback::new(move |()| if restart { cursor.set(None) } else { data.refetch() }) /> }.into_any()
                    }
                    None => ().into_any(),
                }}
            </Suspense>
        </section>
    }.into_any()
}
