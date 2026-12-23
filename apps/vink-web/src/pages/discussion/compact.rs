//! The Discussion adapter owns the native field, focus and the explicit upgrade gesture.
use leptos::{html, prelude::*};
use vink_ui::{Button, ButtonVariant, FieldMode, FieldVariant, TextArea, TextInput};

use crate::discussion_state::{ComposerKey, DiscussionController};

#[cfg(feature = "browser")]
pub(super) fn focus_target(doc: &web_sys::Document, id: &str) -> Option<web_sys::Element> {
    doc.get_element_by_id(&format!("{id}-rich"))
        .and_then(|host| host.query_selector(".cm-content").ok().flatten())
        .or_else(|| doc.get_element_by_id(id))
}

#[component]
pub(super) fn CompactField(
    id: String,
    label: &'static str,
    placeholder: &'static str,
    description: Option<String>,
    controller: RwSignal<DiscussionController>,
    composer: StoredValue<ComposerKey>,
    value: Memo<String>,
    on_input: Callback<TextInput>,
    mode: Signal<FieldMode>,
) -> impl IntoView {
    let host = NodeRef::<html::Div>::new();
    let wrapper = NodeRef::<html::Div>::new();
    let textarea_ref = NodeRef::<html::Textarea>::new();
    let pointer_focus = RwSignal::new(false);
    let editor_engaged = RwSignal::new(false);
    let format_open = RwSignal::new(false);
    let format_more = RwSignal::new(false);
    let format_active = RwSignal::new(0_u8);
    let format_epoch = RwSignal::new(0_u64);
    #[cfg(feature = "browser")]
    let native_ready = RwSignal::new(false);
    let active = RwSignal::new(false);
    let loading = RwSignal::new(false);
    let failed = RwSignal::new(false);
    let edited = RwSignal::new(false);
    let field_id = StoredValue::new(id.clone());
    let folded = RwSignal::new(false);
    let cancel_id = format!("{id}-cancel");
    let activate_id = format!("{id}-format");
    // The composer may unmount with a label update queued after a formatting action.
    let format_label = Signal::derive(move || {
        if format_open.try_get().unwrap_or(false) {
            "Ẩn công cụ định dạng"
        } else {
            "Hiện công cụ định dạng"
        }
        .to_owned()
    });
    // Only the upgraded editor installs Mod-B/I/K. Native selection keeps the textarea.
    let format_hint = move |action: &'static str, key: &'static str| {
        Signal::derive(move || {
            #[cfg(feature = "browser")]
            if active.try_get().unwrap_or(false) {
                let modifier = if crate::editor::uses_command_key() {
                    "⌘"
                } else {
                    "Ctrl"
                };
                return format!("{action} ({modifier}+{key})");
            }
            #[cfg(not(feature = "browser"))]
            let _ = key;
            action.to_owned()
        })
    };
    let rich_id = format!("{id}-rich");
    let label_id = format!("{id}-rich-label");
    // Keep the native field's current value during hydration. Publishing it to the
    // controller before the SSR tree attaches would change its conditional children.
    #[cfg(feature = "hydrate")]
    let native_value = {
        let cold = document()
            .document_element()
            .filter(|root| !root.has_attribute("data-hydrated"))
            .and_then(|_| document().get_element_by_id(&id))
            .and_then(|node| {
                wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlTextAreaElement>(node).ok()
            })
            .filter(|field| value.get_untracked().is_empty() && !field.value().is_empty());
        let pending = RwSignal::new(cold.as_ref().map(|field| field.value()));
        if let Some(field) = cold {
            let generation = controller.read_untracked().draft_owner;
            Effect::new(move |_| {
                if pending.get_untracked().is_some() {
                    if field.is_connected() && controller.read_untracked().draft_owner == generation
                    {
                        edited.set(true);
                        on_input.run(TextInput {
                            value: field.value(),
                            composing: false,
                        });
                    }
                    pending.set(None);
                }
            });
        }
        Signal::derive(move || pending.get().unwrap_or_else(|| value.get()))
    };
    #[cfg(not(feature = "hydrate"))]
    let native_value = value;
    let native_input = move |event: TextInput| {
        edited.set(true);
        on_input.run(event);
    };

    #[cfg(feature = "browser")]
    let (activate, command, selected, refresh, reveal) = {
        use crate::editor::{
            EditorPreset,
            bridge::{EditorHandle, MountOptions},
        };
        use wasm_bindgen::JsCast;
        let handle = StoredValue::new_local(None::<EditorHandle>);
        let native = StoredValue::new_local(None::<web_sys::HtmlTextAreaElement>);
        let generation_at_mount = controller.read_untracked().draft_owner;
        // The shared field exposes its native mount; restore only this owner's draft.
        Effect::new(move |_| {
            if native.with_value(Option::is_none)
                && let Some(node) = textarea_ref.get()
            {
                let field: web_sys::HtmlTextAreaElement = node;
                let draft = controller.read_untracked().draft(&composer.get_value());
                if controller.read_untracked().draft_owner == generation_at_mount
                    && field.value() == draft.body
                    && let Some((start, end, direction)) = draft.native_selection
                {
                    let _ = field.set_selection_range_with_direction(start, end, &direction);
                }
                native.set_value(Some(field));
            }
        });
        let owner = Memo::new(move |_| controller.read().draft_owner);
        let native_epoch = StoredValue::new(0_u64);
        let observed = StoredValue::new(None);
        let description = StoredValue::new(description.clone().unwrap_or_default());
        let label_id = StoredValue::new(label_id.clone());
        let dispose = move || {
            handle.try_update_value(|view| *view = None);
            active.try_set(false);
        };
        on_cleanup(move || {
            // Closing can detach the editor before the final IME event. Snapshot the actual
            // buffer while this draft owner still matches; never carry text across sessions.
            let closing = controller
                .try_with_untracked(|c| {
                    !c.settings.comments_open && c.draft_owner == generation_at_mount
                })
                .unwrap_or(false);
            if closing {
                let rich_text = handle
                    .try_with_value(|view| view.as_ref().map(EditorHandle::text))
                    .flatten();
                let native_snapshot = native
                    .try_with_value(|field| {
                        field.as_ref().map(|field| {
                            let selection = field
                                .selection_start()
                                .ok()
                                .flatten()
                                .zip(field.selection_end().ok().flatten())
                                .map(|(start, end)| {
                                    (
                                        start,
                                        end,
                                        field
                                            .selection_direction()
                                            .ok()
                                            .flatten()
                                            .unwrap_or_else(|| "none".into()),
                                    )
                                });
                            (field.value(), selection)
                        })
                    })
                    .flatten();
                let snapshot = match rich_text {
                    Some(text) => Some((text, None)),
                    None => native_snapshot,
                };
                if let Some((text, selection)) = snapshot {
                    controller.try_update(|c| {
                        if !c.settings.comments_open && c.draft_owner == generation_at_mount {
                            let key = composer.get_value();
                            c.edit(&key, text, false);
                            if let Some(draft) = c.drafts.get_mut(&key) {
                                draft.native_selection = selection;
                            }
                        }
                    });
                }
            }
            handle.try_update_value(|view| *view = None);
        });
        // A changed scope, a closed thread, or an acknowledged clear ends this view's history.
        Effect::new(move |_| {
            let scope = owner.get();
            let text = value.get();
            let changed_owner = observed.with_value(|old| old.as_ref() != Some(&scope));
            let editable = mode.get() == FieldMode::Editable;
            if changed_owner
                || !editable
                || handle.with_value(|view| view.as_ref().is_some_and(|v| v.text() != text))
            {
                native_epoch.update_value(|n| *n += 1);
                dispose();
                loading.set(false);
            }
            if changed_owner
                || (text.is_empty()
                    && controller.with(|c| c.draft(&composer.get_value()).acknowledged.is_some()))
            {
                edited.set(!text.is_empty());
            }
            observed.set_value(Some(scope));
        });
        let refresh = move || {
            if !format_open.try_get_untracked().unwrap_or(false) {
                return;
            }
            let composing = controller
                .try_with_untracked(|c| {
                    composer
                        .try_with_value(|key| c.draft(key).composing)
                        .unwrap_or(true)
                })
                .unwrap_or(true);
            if composing {
                return;
            }
            let bits = if active.try_get_untracked().unwrap_or(false) {
                handle
                    .try_with_value(|view| {
                        view.as_ref().map_or(0, EditorHandle::comment_format_state)
                    })
                    .unwrap_or(0)
            } else if native_ready.try_get_untracked().unwrap_or(false) {
                native
                    .try_with_value(|field| {
                        field
                            .as_ref()
                            .map_or(0, EditorHandle::native_comment_format_state)
                    })
                    .unwrap_or(0)
            } else {
                0
            };
            format_active.try_set(bits);
        };
        // Opening the toolbar can move the focused editor behind the mobile navigation.
        // Measure once after layout and scroll only the obscured amount, never on typing.
        let reveal = move || {
            request_animation_frame(move || {
                if !format_open.try_get_untracked().unwrap_or(false) {
                    return;
                }
                let Some(field) = wrapper.get_untracked() else {
                    return;
                };
                let Some(doc) = field.owner_document() else {
                    return;
                };
                let Some(win) = doc.default_view() else {
                    return;
                };
                let Some(height) = win.inner_height().ok().and_then(|h| h.as_f64()) else {
                    return;
                };
                let limit = doc
                    .get_element_by_id("bottom-navigation")
                    .map(|nav| nav.get_bounding_client_rect())
                    .filter(|rect| rect.width() > 0.0 && rect.height() > 0.0 && rect.top() > 0.0)
                    .map_or(height, |rect| height.min(rect.top()));
                let send_bottom = doc
                    .get_element_by_id(&format!("{}-send", field_id.get_value()))
                    .map(|send| send.get_bounding_client_rect().bottom())
                    .unwrap_or(0.0);
                let toolbar_bottom = field
                    .query_selector(".vk-comment-toolbar")
                    .ok()
                    .flatten()
                    .map_or(0.0, |toolbar| toolbar.get_bounding_client_rect().bottom());
                let delta = toolbar_bottom.max(send_bottom) - limit;
                if delta > 0.0 {
                    win.scroll_by_with_x_and_y(0.0, delta);
                }
            });
        };
        let activate = move |from_selection: bool| {
            if mode.get_untracked() != FieldMode::Editable || loading.get_untracked() {
                return;
            }
            if active.get_untracked() || native_ready.get_untracked() {
                format_open.update(|open| *open = !*open);
                refresh();
                if format_open.get_untracked() {
                    reveal();
                }
                return;
            }
            let Some(node) = host.get_untracked() else {
                return;
            };
            let Some(doc) = node.owner_document() else {
                return;
            };
            let Some(button) = doc.get_element_by_id(&format!("{}-format", field_id.get_value()))
            else {
                return;
            };
            let Some(field) = doc
                .get_element_by_id(&field_id.get_value())
                .and_then(|el| el.dyn_into::<web_sys::HtmlTextAreaElement>().ok())
            else {
                return;
            };
            // Never replace a native session after typing or while a selection exists.
            if controller
                .read_untracked()
                .draft(&composer.get_value())
                .composing
            {
                return;
            }
            let native_session = edited.get_untracked() || !field.value().is_empty();
            let generation = owner.get_untracked();
            let scope = controller.read_untracked().scope.clone();
            let epoch = native_epoch.get_value();
            let focused = doc.active_element();
            failed.set(false);
            format_epoch.update(|epoch| *epoch += 1);
            let intent = format_epoch.get_untracked();
            loading.set(true);
            leptos::task::spawn_local(async move {
                let loaded = EditorHandle::load().await;
                if !node.is_connected()
                    || native_epoch.try_get_value() != Some(epoch)
                    || format_epoch.try_get_untracked() != Some(intent)
                {
                    return;
                }
                loading.set(false);
                if native_session {
                    if mode.get_untracked() == FieldMode::Editable
                        && controller.read_untracked().scope == scope
                        && owner.get_untracked() == generation
                        && controller.read_untracked().settings.comments_open
                        && !controller
                            .read_untracked()
                            .draft(&composer.get_value())
                            .composing
                        && doc.active_element() == focused
                        && field.is_connected()
                        && (!from_selection
                            || field
                                .selection_start()
                                .ok()
                                .flatten()
                                .zip(field.selection_end().ok().flatten())
                                .is_some_and(|(start, end)| start != end))
                    {
                        if loaded.is_ok() {
                            native_ready.set(true);
                            format_open.set(true);
                            refresh();
                            reveal();
                        } else {
                            failed.set(true);
                        }
                    }
                    return;
                }
                if mode.get_untracked() != FieldMode::Editable
                    || controller.read_untracked().scope != scope
                    || owner.get_untracked() != generation
                    || !button.is_connected()
                    || button.get_bounding_client_rect().width() == 0.0
                    || doc.active_element() != focused
                    || doc.active_element().as_ref() == Some(field.as_ref())
                    || edited.get_untracked()
                    || !field.value().is_empty()
                    || !value.get_untracked().is_empty()
                    || controller
                        .read_untracked()
                        .draft(&composer.get_value())
                        .composing
                {
                    return;
                }
                let emit = move |composing: bool| {
                    if controller
                        .with_untracked(|c| c.draft_owner == generation && c.settings.comments_open)
                    {
                        handle.with_value(|view| {
                            if let Some(view) = view {
                                on_input.run(TextInput {
                                    value: view.text(),
                                    composing,
                                });
                            }
                        });
                    }
                };
                let composition = std::rc::Rc::new(std::cell::Cell::new(false));
                let mounted = loaded.and_then(|()| {
                    EditorHandle::mount(
                        &node,
                        MountOptions {
                            preset: EditorPreset::Comment,
                            text: "",
                            labelled_by: &label_id.get_value(),
                            described_by: &description.get_value(),
                            read_only: false,
                            markdown_placeholder: None,
                            on_change: Box::new({
                                let emit_change = emit;
                                let composition = composition.clone();
                                move || emit_change(composition.get())
                            }),
                            on_composition: Some(Box::new(move |state| {
                                composition.set(state);
                                emit(state);
                            })),
                            on_outline: None,
                            on_format_state: None,
                            on_image: None,
                            pictures: None,
                        },
                    )
                });
                match mounted {
                    Ok(view) => {
                        handle.set_value(Some(view));
                        active.set(true);
                        format_open.set(true);
                        refresh();
                        // Expose the rich control before restoring focus in this gesture.
                        node.remove_attribute("hidden").ok();
                        handle.with_value(|view| view.as_ref().unwrap().focus());
                        reveal();
                    }
                    Err(_) => failed.set(true),
                }
            });
        };
        let command = move |kind: &'static str| {
            if controller
                .read_untracked()
                .draft(&composer.get_value())
                .composing
            {
                return;
            }
            failed.set(false);
            if active.get_untracked() {
                handle.with_value(|view| {
                    if let Some(view) = view
                        && !view.apply_inline_format(kind)
                    {
                        failed.set(true);
                    }
                });
            } else if native_ready.get_untracked()
                && let Some(field) = native.with_value(Clone::clone)
                && !EditorHandle::apply_native_format(&field, kind)
            {
                failed.set(true);
            }
            refresh();
        };
        let selected = move || {
            if controller
                .read_untracked()
                .draft(&composer.get_value())
                .composing
            {
                return false;
            }
            if active.get_untracked() {
                window()
                    .get_selection()
                    .ok()
                    .flatten()
                    .is_some_and(|selection| {
                        !selection.is_collapsed()
                            && selection.anchor_node().is_some_and(|node| {
                                host.get_untracked()
                                    .is_some_and(|root| root.contains(Some(&node)))
                            })
                    })
            } else {
                native.with_value(|field| {
                    field.as_ref().is_some_and(|field| {
                        field
                            .selection_start()
                            .ok()
                            .flatten()
                            .zip(field.selection_end().ok().flatten())
                            .is_some_and(|(start, end)| start != end)
                    })
                })
            }
        };
        (activate, command, selected, refresh, reveal)
    };
    #[cfg(not(feature = "browser"))]
    let (activate, command, refresh) = {
        let _ = (controller, composer, field_id);
        (|_: bool| {}, |_: &'static str| {}, || {})
    };
    view! {
        <div class="vk-compact-field" node_ref=wrapper
            data-folded=move || folded.try_get().unwrap_or_default().then_some("true")
            data-pointer-focus=move || pointer_focus.try_get().unwrap_or(false).then_some("true")
            data-editor-engaged=move || editor_engaged.try_get().unwrap_or(false).then_some("true")
            on:pointerdown=move |_| { pointer_focus.try_set(true); }
            on:focusin=move |event| {
                #[cfg(feature = "browser")]
                {
                    use wasm_bindgen::JsCast;
                    if event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                        .is_some_and(|element| element.matches("textarea, .cm-content").unwrap_or(false))
                    {
                        folded.try_set(false);
                        editor_engaged.try_set(true);
                    }
                }
                #[cfg(not(feature = "browser"))] let _ = event;
            }
            on:pointercancel=move |_| { pointer_focus.try_set(false); }
            on:mouseup=move |event| {
                #[cfg(feature = "browser")]
                {
                    use wasm_bindgen::JsCast;
                    let editor = event.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                        .is_some_and(|e| e.closest("textarea, .cm-content").ok().flatten().is_some());
                    if editor { if selected() { if !format_open.get_untracked() { activate(true); } else { reveal(); } } else { format_open.set(false); } refresh(); }
                }
                #[cfg(not(feature = "browser"))] let _ = event;
            }
            on:keyup=move |event| {
                #[cfg(feature = "browser")]
                {
                    use wasm_bindgen::JsCast;
                    let editor = event.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                        .is_some_and(|e| e.closest("textarea, .cm-content").ok().flatten().is_some());
                    if editor && event.key() != "Escape" { if selected() { if !format_open.get_untracked() { activate(true); } else { reveal(); } } else { format_open.set(false); } refresh(); }
                }
                #[cfg(not(feature = "browser"))] let _ = event;
            }
            on:input=move |_| { if format_open.get_untracked() { request_animation_frame(refresh); } }
            on:select=move |_| refresh()
            on:touchend=move |_| { if format_open.get_untracked() { request_animation_frame(refresh); } }
            on:compositionend=move |_| { if format_open.get_untracked() { request_animation_frame(refresh); } }
            on:keydown=move |event| {
                if event.key() == "Tab" {
                    pointer_focus.try_set(false);
                }
                if event.key() == "Escape"
                    && !event.default_prevented()
                    && !event.is_composing()
                    && event.key_code() != 229
                    && (format_open.get_untracked() || loading.get_untracked())
                    && !controller.read_untracked().draft(&composer.get_value()).composing
                {
                    format_epoch.update(|epoch| *epoch += 1);
                    loading.set(false);
                    format_open.set(false);
                    event.prevent_default();
                }
            }
            on:focusout=move |event| {
                #[cfg(feature = "browser")]
                {
                    use wasm_bindgen::JsCast;
                    let inside = event.related_target().and_then(|target| target.dyn_into::<web_sys::Node>().ok())
                        .is_some_and(|node| wrapper.get_untracked().is_some_and(|root| root.contains(Some(&node))));
                    if !inside {
                        pointer_focus.try_set(false);
                        editor_engaged.try_set(false);
                        format_epoch.try_update(|epoch| *epoch += 1);
                        loading.try_set(false);
                        format_open.try_set(false);
                    }
                }
                #[cfg(not(feature = "browser"))]
                let _ = event;
            }>
            <div class="vk-comment-native" hidden=move || active.try_get().unwrap_or(false)>
                <TextArea id label placeholder described_by=description value=native_value on_input=native_input
                    mode variant=FieldVariant::Underline rows=1 grow=true textarea_ref=textarea_ref />
            </div>
            <span id=label_id class="vk-ui-visually-hidden">{label}</span>
            <div id=rich_id node_ref=host class="vk-comment-editor" hidden=move || !active.try_get().unwrap_or(false)></div>
            // #976: Aa precedes the toolbar it discloses, in reading and focus order.
            <div class="vk-comment-format" hidden=move || mode.try_get().unwrap_or(FieldMode::Disabled) != FieldMode::Editable>
                <vink_ui::PlainTooltip id=format!("{activate_id}-tooltip") text=format_label prefer_above=true>
                    <span aria-busy=move || loading.try_get().unwrap_or(false).to_string()>
                        <Button id=activate_id variant=ButtonVariant::Text accessible_label=format_label
                            expanded=Signal::derive(move || format_open.try_get().unwrap_or(false)) on_press=move |_| activate(false)>"Aa"</Button>
                    </span>
                </vink_ui::PlainTooltip>
            </div>
            <div class="vk-comment-toolbar" role="group" aria-label="Định dạng nhận xét" hidden=move || !format_open.try_get().unwrap_or(false)
                on:mousedown=|event| event.prevent_default()>
                {[("bold","Đậm","In đậm","B",1_u8),("italic","Nghiêng","In nghiêng","I",2_u8)]
                    .into_iter().map(|(kind,name,action,key,bit)| {
                        let tip = format!("{}-{kind}-tooltip", field_id.get_value());
                        view! {
                            <span data-format-action=kind>
                                <vink_ui::PlainTooltip id=tip.clone() text=format_hint(action, key) prefer_above=true>
                                    <Button variant=ButtonVariant::Text accessible_label=name.to_owned() described_by=tip
                                        pressed=Signal::derive(move || format_active.try_get().unwrap_or(0) & bit != 0)
                                        on_press=move |_| command(kind)>{key}</Button>
                                </vink_ui::PlainTooltip>
                            </span>
                        }
                    }).collect_view()}
                <span data-format-action="link">
                    <vink_ui::PlainTooltip id=format!("{}-link-tooltip", field_id.get_value())
                        text=format_hint("Chèn liên kết", "K") prefer_above=true>
                        <Button variant=ButtonVariant::Text accessible_label="Liên kết".to_string()
                            described_by=format!("{}-link-tooltip", field_id.get_value())
                            on_press=move |_| command("link")>"Liên kết"</Button>
                    </vink_ui::PlainTooltip>
                </span>
                <Button variant=ButtonVariant::Text accessible_label="Thêm định dạng".to_string()
                    expanded=Signal::derive(move || format_more.try_get().unwrap_or(false)) on_press=move |_| format_more.update(|more| *more = !*more)>"⋯"</Button>
                <Show when=move || format_more.try_get().unwrap_or(false)>
                    {[("quote","Trích dẫn","❝"),("list","Danh sách","•")].into_iter().map(|(kind,name,text)| view! {
                        <span data-format-action=kind>
                            <Button variant=ButtonVariant::Text accessible_label=name.to_owned()
                                on_press=move |_| command(kind)>{text}</Button>
                        </span>
                    }).collect_view()}
                </Show>
            </div>
            <div class="vk-comment-cancel" hidden=move || mode.try_get().unwrap_or(FieldMode::Disabled) != FieldMode::Editable>
                <Button id=cancel_id variant=ButtonVariant::Text on_press=move |_| {
                    // Keep the native textarea/CodeMirror, selection and draft owner mounted.
                    if controller.read_untracked().draft(&composer.get_value()).composing { return; }
                    format_epoch.update(|epoch| *epoch += 1);
                    loading.set(false);
                    format_open.set(false);
                    failed.set(false);
                    folded.set(true);
                    #[cfg(feature = "browser")]
                    {
                        use wasm_bindgen::JsCast;
                        if let Some(surface) = wrapper.get_untracked().and_then(|el| el.parent_element())
                            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
                        {
                            let _ = surface.focus();
                        }
                    }
                }>"Hủy"</Button>
            </div>
            <Show when=move || failed.try_get().unwrap_or(false)><p role="status">"Chưa thể định dạng lúc này. Bạn vẫn có thể viết và gửi."</p></Show>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discussion_state::Scope;

    // #976: the native field uses the shared Underline recipe, and Aa precedes the toolbar it
    // discloses so reading, focus and visual order match in the footer row.
    #[test]
    fn compact_field_uses_the_shared_underline_and_discloses_the_toolbar_after_aa() {
        let html = Owner::new().with(|| {
            let controller = RwSignal::new(DiscussionController::new(
                Scope {
                    work_id: "work".into(),
                    session: None,
                },
                crate::contract::CommentsSettings {
                    comments_open: true,
                    generation: 1,
                },
            ));
            let composer = StoredValue::new(ComposerKey::Root);
            let value = Memo::new(|_| String::new());
            view! {
                <CompactField id="root-composer".into() label="Viết nhận xét" placeholder="Chia sẻ cảm nhận của bạn…"
                    description=None controller composer value on_input=Callback::new(|_: TextInput| {})
                    mode=Signal::stored(FieldMode::Editable) />
            }
            .to_html()
        });
        assert_eq!(html.matches("vk-ui-field--underline").count(), 1, "{html}");
        assert!(!html.contains("vk-ui-field--floating"), "{html}");
        let native = html.find("vk-comment-native").unwrap();
        let rich = html.find("id=\"root-composer-rich\"").unwrap();
        let aa = html.find("id=\"root-composer-format\"").unwrap();
        let toolbar = html.find("vk-comment-toolbar").unwrap();
        let cancel = html.find("id=\"root-composer-cancel\"").unwrap();
        assert!(
            native < rich && rich < aa && aa < toolbar && toolbar < cancel,
            "{html}"
        );
        assert!(
            html.contains("placeholder=\"Chia sẻ cảm nhận của bạn…\""),
            "{html}"
        );
        assert!(
            html.contains("aria-expanded=\"false\""),
            "Aa owns the disclosure: {html}"
        );
    }
}
