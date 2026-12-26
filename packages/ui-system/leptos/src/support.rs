//! Optional supporting information. Plain tooltips never contain controls; native details
//! remains in flow and works without JavaScript. Neither component owns an overlay layer.

use leptos::prelude::*;

use crate::action::{
    ActionState, ActionSurface, Button, ButtonVariant, IconButton, IconButtonProps,
};
use crate::feedback::Dialog;
use crate::icons::IconName;
use crate::media::Icon;
use crate::state::DismissPolicy;

/// A hoverable, persistent plain tooltip. The trigger keeps its own accessible name and
/// references `id` only for additional description. Empty text suppresses a state-dependent
/// tooltip without replacing its trigger. Escape dismisses only this tooltip, without moving
/// focus or closing an enclosing panel. Use [`SupportingDetails`] for interactive content.
#[component]
pub fn PlainTooltip(
    #[prop(into)] id: String,
    #[prop(into)] text: Signal<String>,
    children: Children,
    #[prop(optional)] touch_disclosure: bool,
    #[prop(optional)] click_disclosure: bool,
    #[prop(optional)] compact: bool,
    #[prop(optional)] prefer_above: bool,
    #[prop(optional)] fallback_enabled: bool,
    #[prop(optional)] fallback_state: Option<RwSignal<bool>>,
    #[prop(optional, into)] fallback_action: Option<Callback<()>>,
) -> impl IntoView {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = prefer_above;
    let hovered = RwSignal::new(false);
    let focused = RwSignal::new(false);
    let touched = RwSignal::new(false);
    let dismissed = RwSignal::new(false);
    let positioned = RwSignal::new(false);
    let visible = Memo::new(move |_| {
        (hovered.get() || focused.get() || touched.get())
            && !dismissed.get()
            && text.try_with(|value| !value.is_empty()).unwrap_or(false)
    });
    let anchor = NodeRef::<leptos::html::Span>::new();
    let tip = NodeRef::<leptos::html::Span>::new();
    let show = move || {
        // A newly unhidden fixed element has its static position until placement. Keep it
        // out of pointer hit-testing in that frame so focus on pointerdown cannot steal the
        // following pointerup (and the action's click).
        positioned.set(false);
        dismissed.set(false);
        #[cfg(target_arch = "wasm32")]
        request_animation_frame(move || {
            if visible.try_get_untracked().unwrap_or(false) {
                let fits = place_tooltip(
                    anchor,
                    tip,
                    prefer_above,
                    fallback_enabled && fallback_state.is_some(),
                );
                if let Some(state) = fallback_state {
                    state.try_set(!fits);
                }
                positioned.try_set(fits);
            }
        });
    };
    #[cfg(target_arch = "wasm32")]
    {
        // Keyboard focus may scroll its target into view. Keep that tooltip anchored rather
        // than dismissing it immediately after focus; never revive one dismissed by Escape.
        // Pointer-only tooltips still close when the viewport moves.
        use web_sys::wasm_bindgen::JsCast;
        let outside = window_event_listener(leptos::ev::pointerdown, move |event| {
            if (touch_disclosure || click_disclosure) && touched.get_untracked() {
                let inside = event
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::Node>().ok())
                    .is_some_and(|target| {
                        anchor
                            .get_untracked()
                            .is_some_and(|anchor| anchor.contains(Some(&target)))
                    });
                if !inside {
                    touched.set(false);
                    dismissed.set(true);
                }
            }
        });
        // Pointer-only disclosure also needs Escape when focus is elsewhere.
        Effect::new(move |_| {
            if !visible.get() {
                return;
            }
            let escape = window_event_listener(leptos::ev::keydown, move |event| {
                if event.key() == "Escape" && !event.is_composing() {
                    touched.set(false);
                    dismissed.set(true);
                }
            });
            on_cleanup(move || escape.remove());
        });
        let resize = window_event_listener(leptos::ev::resize, move |_| dismissed.set(true));
        let scroll = window_event_listener(leptos::ev::scroll, move |_| {
            if focused.get_untracked() && !dismissed.get_untracked() {
                request_animation_frame(move || {
                    if visible.try_get_untracked().unwrap_or(false) {
                        let fits = place_tooltip(
                            anchor,
                            tip,
                            prefer_above,
                            fallback_enabled && fallback_state.is_some(),
                        );
                        if let Some(state) = fallback_state {
                            state.try_set(!fits);
                        }
                        positioned.try_set(fits);
                    }
                });
            } else {
                dismissed.set(true);
            }
        });
        on_cleanup(move || {
            outside.remove();
            resize.remove();
            scroll.remove();
        });
    }
    view! {
        <span class="vk-ui-plain-tooltip" node_ref=anchor
            on:pointerdown=move |event| {
                if touch_disclosure && event.pointer_type() == "touch" {
                    touched.set(true);
                    show();
                }
            }
            on:click=move |event: leptos::ev::MouseEvent| {
                // IconButton cancels disabled/pending activations before they bubble here.
                if event.default_prevented() {
                    return;
                }
                if click_disclosure {
                    if touched.get_untracked() && !dismissed.get_untracked() {
                        touched.set(false);
                        dismissed.set(true);
                    } else {
                        touched.set(true);
                        show();
                    }
                }
                if fallback_enabled
                    && let (Some(state), Some(action)) = (fallback_state, fallback_action)
                {
                    #[cfg(target_arch = "wasm32")]
                    {
                        use leptos::wasm_bindgen::JsCast;
                        let button = anchor.try_get_untracked().flatten()
                            .filter(|node| node.is_connected())
                            .and_then(|node| node.query_selector("button").ok().flatten())
                            .and_then(|node| node.dyn_into::<leptos::web_sys::HtmlElement>().ok());
                        let Some(button) = button else { return };
                        let options = leptos::web_sys::FocusOptions::new();
                        options.set_prevent_scroll(true);
                        let _ = button.focus_with_options(&options);
                        show();
                        request_animation_frame(move || {
                            let connected = anchor.try_get_untracked().flatten()
                                .is_some_and(|node| node.is_connected());
                            if connected && state.try_get_untracked().unwrap_or(false) {
                                touched.try_set(false);
                                dismissed.try_set(true);
                                action.run(());
                            }
                        });
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    let _ = (state, action);
                }
            }
            on:mouseenter=move |_| { hovered.set(true); show(); }
            on:mouseleave=move |_| hovered.set(false)
            on:focusin=move |_| { focused.set(true); show(); }
            on:focusout=move |_| focused.set(false)
            on:keydown=move |event| {
                if event.key() == "Escape" && !event.is_composing() && visible.get_untracked() {
                    touched.set(false);
                    dismissed.set(true);
                    event.prevent_default();
                    event.stop_propagation();
                }
            }>
            {children()}
            <span id=id role="tooltip" class="vk-ui-plain-tooltip__text"
                class:vk-ui-plain-tooltip__text--compact=compact node_ref=tip
                style:visibility=move || if positioned.get() { "visible" } else { "hidden" }
                hidden=move || !visible.get()>{move || text.try_get().unwrap_or_default()}</span>
        </span>
    }
}

#[cfg(target_arch = "wasm32")]
fn place_tooltip(
    anchor: NodeRef<leptos::html::Span>,
    tip: NodeRef<leptos::html::Span>,
    prefer_above: bool,
    strict_fit: bool,
) -> bool {
    if let (Some(anchor), Some(tip)) = (
        anchor.try_get_untracked().flatten(),
        tip.try_get_untracked().flatten(),
    ) {
        let rect = anchor.get_bounding_client_rect();
        let size = tip.get_bounding_client_rect();
        // The layout viewport excludes a classic vertical scrollbar, unlike innerWidth.
        let width = document()
            .document_element()
            .map(|root| f64::from(root.client_width()))
            .filter(|width| *width > 0.0)
            .or_else(|| window().inner_width().ok().and_then(|v| v.as_f64()))
            .unwrap_or(320.0);
        let height = window()
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(600.0);
        // A visible bottom navigation bar covers the lower part of the layout viewport.
        // Keep the tooltip in the usable region so it does not intercept navigation.
        let height = document()
            .query_selector(".vk-ui-bottom-nav")
            .ok()
            .flatten()
            .map(|nav| nav.get_bounding_client_rect())
            .filter(|bar| {
                bar.width() > 0.0
                    && bar.height() > 0.0
                    && bar.top() > 0.0
                    && bar.top() < height
                    && bar.bottom() >= height - 1.0
                    && bar.left() <= 0.0
                    && bar.right() >= width - 1.0
            })
            .map_or(height, |bar| bar.top());
        let x = (rect.left() + (rect.width() - size.width()) / 2.0)
            .max(8.0)
            .min((width - size.width() - 8.0).max(8.0));
        // Keep a grouped disclosure clear of adjacent controls even when the
        // group wraps. Stay horizontally aligned with the actual invoker.
        let bounds = anchor
            .closest("[data-tooltip-group]")
            .ok()
            .flatten()
            .map_or(rect, |group| group.get_bounding_client_rect());
        let fits_above = bounds.top() >= size.height() + 8.0;
        let fits_below = bounds.bottom() + size.height() <= height - 8.0;
        if strict_fit && !fits_above && !fits_below {
            return false;
        }
        let above = fits_above
            && (prefer_above
                || (strict_fit && !fits_below)
                || bounds.bottom() + size.height() > height);
        let y = if above {
            bounds.top() - size.height()
        } else {
            bounds.bottom()
        };
        let style = web_sys::HtmlElement::style(&tip);
        let _ = style.set_property("left", &format!("{x}px"));
        let y = y.max(8.0).min((height - size.height() - 8.0).max(8.0));
        let _ = style.set_property("top", &format!("{y}px"));
        let _ = tip.set_attribute("data-side", if above { "above" } else { "below" });
        return true;
    }
    false
}

/// Named IconButton with the shared tooltip. A required stable ID makes the SSR relationship
/// deterministic; the text defaults to its independent accessible name.
#[component]
pub fn TooltipIconButton(
    #[prop(into)] id: String,
    icon: IconName,
    #[prop(into)] label: String,
    #[prop(optional, into)] tooltip: Option<String>,
    #[prop(optional, into)] surface: Signal<ActionSurface>,
    #[prop(optional, into)] state: Signal<ActionState>,
    #[prop(optional, into)] pressed: Option<Signal<bool>>,
    #[prop(optional, into)] on_press: Option<Callback<()>>,
    #[prop(optional)] touch_disclosure: bool,
    #[prop(optional)] click_disclosure: bool,
    #[prop(optional)] compact: bool,
    #[prop(optional)] prefer_above: bool,
    #[prop(optional)] fallback_dialog: bool,
) -> impl IntoView {
    let dialog_open = RwSignal::new(false);
    let no_room = RwSignal::new(fallback_dialog);
    let tip_id = format!("{id}-tooltip");
    let text = tooltip.unwrap_or_else(|| label.clone());
    let describe = text != label;
    let dialog_title = label.clone();
    let dialog_text = text.clone();
    let dialog_id = format!("{id}-dialog");
    let mut button = IconButtonProps::builder()
        .id(id)
        .icon(icon)
        .label(label)
        .surface(surface)
        .state(state)
        .build();
    button.described_by = describe.then(|| tip_id.clone());
    button.pressed = pressed;
    button.on_press = on_press;
    button.describe_when = fallback_dialog.then_some(Signal::derive(move || !no_room.get()));
    button.dialog_popup = fallback_dialog.then_some(Signal::derive(move || no_room.get()));
    button.controls = fallback_dialog.then_some(dialog_id.clone());
    view! {
        <PlainTooltip id=tip_id.clone() text=Signal::stored(text) touch_disclosure=touch_disclosure click_disclosure=click_disclosure compact=compact prefer_above=prefer_above
            fallback_enabled=fallback_dialog fallback_state=no_room fallback_action=move |()| {
                if state.try_get_untracked().is_some_and(|current| current.is_enabled()) {
                    dialog_open.try_set(true);
                }
            }>
            {IconButton(button)}
        </PlainTooltip>
        {fallback_dialog.then(|| view! {
            <TooltipFallbackDialog id=dialog_id title=dialog_title text=dialog_text open=dialog_open />
        }.into_any())}
    }.into_any()
}

/// A text action that is also its own explanation, such as a metric's term: the visible word
/// is the accessible name, and the tooltip (or its fallback dialog) carries the explanation.
#[component]
pub fn TooltipTextButton(
    #[prop(into)] id: String,
    #[prop(into)] label: String,
    #[prop(into)] tooltip: String,
    /// The fallback dialog's title, when it differs from the visible term.
    #[prop(optional, into)]
    dialog_title: Option<String>,
    #[prop(optional)] touch_disclosure: bool,
    #[prop(optional)] compact: bool,
    #[prop(optional)] prefer_above: bool,
    #[prop(optional)] fallback_dialog: bool,
) -> impl IntoView {
    let dialog_open = RwSignal::new(false);
    let no_room = RwSignal::new(fallback_dialog);
    let tip_id = format!("{id}-tooltip");
    let dialog_id = format!("{id}-dialog");
    let controls = dialog_id.clone();
    let dialog_title = dialog_title.unwrap_or_else(|| label.clone());
    let dialog_text = tooltip.clone();
    view! {
        <PlainTooltip id=tip_id.clone() text=Signal::stored(tooltip) touch_disclosure=touch_disclosure compact=compact prefer_above=prefer_above
            fallback_enabled=fallback_dialog fallback_state=no_room fallback_action=move |()| { dialog_open.try_set(true); }>
            {if fallback_dialog {
                view! {
                    <Button id=id variant=ButtonVariant::Text described_by=tip_id
                        describe_when=Signal::derive(move || !no_room.get())
                        dialog_popup=Signal::derive(move || no_room.get())
                        controls=controls>
                        {label}
                    </Button>
                }.into_any()
            } else {
                view! {
                    <Button id=id variant=ButtonVariant::Text described_by=tip_id>{label}</Button>
                }.into_any()
            }}
        </PlainTooltip>
        {fallback_dialog.then(|| view! {
            <TooltipFallbackDialog id=dialog_id title=dialog_title text=dialog_text open=dialog_open />
        }.into_any())}
    }.into_any()
}

#[component]
fn TooltipFallbackDialog(
    id: String,
    title: String,
    text: String,
    open: RwSignal<bool>,
) -> impl IntoView {
    view! {
        <Dialog id=id open=open title=title context=text
            dismiss=DismissPolicy::EscapeAndOutside on_dismiss=move |_| open.set(false)
            actions=move || view! { <Button on_press=move |_| open.set(false)>"Đóng"</Button> } />
    }
    .into_any()
}

/// In-flow supporting detail with native toggle/focus and no-JS behavior. Escape is deliberately
/// not a close command: it belongs to tooltips/overlays, not native details. Keep essential
/// errors, blockers and unsaved state visible outside this optional disclosure.
#[component]
pub fn SupportingDetails(
    #[prop(into)] id: String,
    #[prop(into)] summary: String,
    #[prop(default = false)] compact: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <details id=id class="vk-ui-supporting-details">
            <summary>
                <Icon name=IconName::Info />
                <span class:vk-ui-visually-hidden=compact>{summary}</span>
            </summary>
            <div class="vk-ui-supporting-details__content">{children()}</div>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::render;

    #[test]
    fn tooltip_action_keeps_its_name_and_native_details_needs_no_script() {
        let html = render(|| {
            view! {
                <TooltipIconButton id="refresh" icon=IconName::Refresh label="Tải lại" />
                <SupportingDetails id="details" summary="Thông tin thêm" compact=true>
                    <p>"Nội dung hỗ trợ"</p>
                </SupportingDetails>
            }
            .into_any()
        });
        assert!(
            !html.contains("aria-describedby=\"refresh-tooltip\""),
            "{html}"
        );
        for expected in [
            "type=\"button\"",
            "aria-label=\"Tải lại\"",
            "id=\"refresh-tooltip\"",
            "role=\"tooltip\"",
            "<details",
            "<summary",
            "Thông tin thêm",
            "Nội dung hỗ trợ",
        ] {
            assert!(html.contains(expected), "{expected} in {html}");
        }
        assert!(
            !html.contains("tabindex"),
            "tooltip creates no extra focus target: {html}"
        );
    }
    #[test]
    fn text_tooltip_names_the_term_and_gates_description_by_fallback() {
        let html = render(|| {
            view! {
                <TooltipTextButton id="term" label="Ấn" tooltip="Giải thích" dialog_title="Giới thiệu về Ấn"
                    touch_disclosure=true fallback_dialog=true />
            }
            .into_any()
        });
        let target = html
            .split("<button")
            .nth(1)
            .unwrap()
            .split('>')
            .next()
            .unwrap();
        for attr in [
            "id=\"term\"",
            "aria-controls=\"term-dialog\"",
            "aria-haspopup=\"dialog\"",
        ] {
            assert!(target.contains(attr), "{attr} in {html}");
        }
        assert!(
            !target.contains("aria-label"),
            "the visible term is the name: {html}"
        );
        assert!(
            !target.contains("aria-describedby"),
            "no room yet: the dialog carries the text: {html}"
        );
        assert!(
            html.contains("id=\"term-tooltip\"") && html.contains(">Ấn<"),
            "{html}"
        );
    }
    #[test]
    fn tooltip_passes_surface_and_state_to_its_only_native_target() {
        let html = render(|| {
            view! {
            <TooltipIconButton id="tonal-tip" icon=IconName::Edit label="Sửa tiêu đề" tooltip="Đổi tên bản nháp"
                surface=ActionSurface::Tonal pressed=false state=ActionState::pending("Đang lưu…") />
        }.into_any()
        });
        let target = html
            .split("<button")
            .nth(1)
            .unwrap()
            .split('>')
            .next()
            .unwrap();
        for attr in [
            "data-surface=\"tonal\"",
            "aria-pressed=\"false\"",
            "aria-busy=\"true\"",
            "aria-describedby=\"tonal-tip-tooltip tonal-tip-note\"",
        ] {
            assert!(target.contains(attr), "{html}");
        }
        assert_eq!(html.matches("<button").count(), 1, "{html}");
    }
}
