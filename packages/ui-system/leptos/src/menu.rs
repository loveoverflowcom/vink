//! Anchored action menu (WAI-ARIA menu button). The trigger is an icon button with
//! `aria-haspopup="menu"`; the list is a fixed `role="menu"` that the browser adapter places
//! under the trigger, or above it when the usable space below (above a visible bottom navigation
//! bar) is shorter. Placement goes through the CSSOM and data attributes, never a `style`
//! attribute, so strict style CSP hosts keep it. Items carry the caller's typed intent; the menu
//! owns no effect and grants no authority.

use leptos::prelude::*;

use crate::action::ActionSurface;
use crate::icons::IconName;
use crate::media::{Icon, IconSize};

/// Visual tone of one menu item. Danger marks a destructive or irreversible intent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MenuTone {
    #[default]
    Standard,
    Danger,
}

impl MenuTone {
    pub fn id(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Danger => "danger",
        }
    }
}

/// One action in a [`Menu`]. `key` is stable and unique within the menu (a domain key, not an
/// index). A disabled item stays focusable so assistive technology can discover it, but it never
/// emits its intent.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem<T> {
    pub key: String,
    pub label: String,
    pub icon: Option<IconName>,
    pub tone: MenuTone,
    pub disabled: bool,
    /// Draw a separator before this item.
    pub separated: bool,
    pub intent: T,
}

impl<T> MenuItem<T> {
    pub fn new(key: impl Into<String>, label: impl Into<String>, intent: T) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            icon: None,
            tone: MenuTone::Standard,
            disabled: false,
            separated: false,
            intent,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn danger(mut self) -> Self {
        self.tone = MenuTone::Danger;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn separated(mut self) -> Self {
        self.separated = true;
        self
    }
}

/// Roving-focus movement inside an open menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuMove {
    Next,
    Previous,
    First,
    Last,
}

impl MenuMove {
    /// The movement a key requests inside the open list, if any.
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "ArrowDown" => Some(Self::Next),
            "ArrowUp" => Some(Self::Previous),
            "Home" | "PageUp" => Some(Self::First),
            "End" | "PageDown" => Some(Self::Last),
            _ => None,
        }
    }

    /// The index to focus among `len` items, from the focused index (none when focus is
    /// elsewhere). Next/Previous wrap around.
    pub fn target(self, len: usize, current: Option<usize>) -> Option<usize> {
        let last = len.checked_sub(1)?;
        Some(match (self, current) {
            (Self::First, _) | (Self::Next, None) => 0,
            (Self::Last, _) | (Self::Previous, None) => last,
            (Self::Next, Some(at)) if at >= last => 0,
            (Self::Next, Some(at)) => at + 1,
            (Self::Previous, Some(0)) => last,
            (Self::Previous, Some(at)) => (at - 1).min(last),
        })
    }
}

/// A box in CSS px of the layout viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuRect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// Where the list goes: its fixed `left`/`top` and whether it opened above the trigger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuPlacement {
    pub left: f64,
    pub top: f64,
    pub above: bool,
}

/// Gap between the trigger and the list.
pub const MENU_GAP: f64 = 4.0;
/// Margin the list keeps from every viewport edge.
pub const MENU_EDGE: f64 = 8.0;

/// Place a `width` × `height` list for a trigger, in a viewport `viewport_width` wide whose
/// usable height ends at `usable_bottom` (the top of a visible bottom navigation bar, or the
/// viewport height). The list aligns its end edge with the trigger's end edge, falls back to the
/// trigger's start edge, and never leaves the horizontal viewport. It opens below unless the
/// space below is too short and the space above is larger.
pub fn place_menu(
    anchor: MenuRect,
    width: f64,
    height: f64,
    viewport_width: f64,
    usable_bottom: f64,
) -> MenuPlacement {
    let mut left = anchor.right - width;
    if left < MENU_EDGE {
        left = anchor.left;
    }
    let left = left.min(viewport_width - width - MENU_EDGE).max(MENU_EDGE);
    let below = usable_bottom - anchor.bottom - MENU_GAP - MENU_EDGE;
    let above_space = anchor.top - MENU_GAP - MENU_EDGE;
    let above = height > below && above_space > below;
    let top = if above {
        anchor.top - MENU_GAP - height
    } else {
        anchor.bottom + MENU_GAP
    };
    let top = top.min(usable_bottom - height - MENU_EDGE).max(MENU_EDGE);
    MenuPlacement { left, top, above }
}

/// An icon-button trigger with an anchored action menu. `label` names the trigger and the list
/// (for example “Thao tác · Tháng Chạp”). Enter, Space, click and ArrowDown open it on the first
/// item; ArrowUp opens it on the last. Arrows, Home and End move; Escape closes and returns focus
/// to the trigger; Tab or an outside press closes it. Activating an enabled item closes the menu,
/// returns focus to the trigger, then emits its intent, so a dialog opened by the caller
/// restores focus to the trigger as well.
///
/// With `text`, the trigger becomes a labelled dropdown button showing that text (the optional
/// `icon` leads it) and its name reads “{label}: {text}”. With `selected`, the items are a single
/// choice (`menuitemradio`): the item whose key matches is checked, opening focuses it, and the
/// trigger exposes the key as `data-value`. The caller still owns the value.
#[component]
pub fn Menu<T>(
    /// Id of the `role="menu"` list; the trigger is `{id}-trigger`.
    #[prop(into)]
    id: String,
    #[prop(into)] label: Signal<String>,
    #[prop(into)] items: Signal<Vec<MenuItem<T>>>,
    #[prop(into)] on_select: Callback<T>,
    /// Trigger glyph; defaults to the vertical ellipsis.
    #[prop(optional)]
    icon: Option<IconName>,
    #[prop(optional, into)] surface: Signal<ActionSurface>,
    /// Visible trigger text; turns the icon button into a dropdown button.
    #[prop(optional, into)]
    text: Option<Signal<String>>,
    /// Key of the checked item; turns the items into a single choice.
    #[prop(optional, into)]
    selected: Option<Signal<String>>,
) -> impl IntoView
where
    T: Clone + Send + Sync + 'static,
{
    let leading = icon;
    let icon = icon.unwrap_or(IconName::MoreVert);
    let choice = selected.is_some();
    let open = RwSignal::new(false);
    let root = NodeRef::<leptos::html::Span>::new();
    let trigger = NodeRef::<leptos::html::Button>::new();
    let list = NodeRef::<leptos::html::Div>::new();
    let trigger_id = format!("{id}-trigger");

    let close = move |restore: bool| {
        if !open.get_untracked() {
            return;
        }
        open.set(false);
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(list) = list.get_untracked() {
                let _ = list.remove_attribute("data-placed");
            }
            if restore && let Some(button) = trigger.get_untracked() {
                focus_quietly(&button);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = restore;
    };
    let show = move |start: MenuMove| {
        open.set(true);
        #[cfg(target_arch = "wasm32")]
        request_animation_frame(move || {
            if open.try_get_untracked().unwrap_or(false) {
                place(trigger, list);
                if !(choice && start == MenuMove::First && focus_checked(list)) {
                    move_focus(list, start);
                }
            }
        });
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (start, choice);
    };

    #[cfg(target_arch = "wasm32")]
    {
        use leptos::wasm_bindgen::JsCast;
        let outside = window_event_listener(leptos::ev::pointerdown, move |event| {
            if !open.get_untracked() {
                return;
            }
            let inside = event
                .target()
                .and_then(|target| target.dyn_into::<web_sys::Node>().ok())
                .is_some_and(|target| {
                    root.get_untracked()
                        .is_some_and(|root| root.contains(Some(&target)))
                });
            if !inside {
                close(false);
            }
        });
        let resize = window_event_listener(leptos::ev::resize, move |_| close(false));
        let scroll = window_event_listener(leptos::ev::scroll, move |_| {
            if open.get_untracked() {
                request_animation_frame(move || {
                    if open.try_get_untracked().unwrap_or(false) {
                        place(trigger, list);
                    }
                });
            }
        });
        on_cleanup(move || {
            outside.remove();
            resize.remove();
            scroll.remove();
        });
    }

    let on_trigger_key = move |event: leptos::ev::KeyboardEvent| {
        let start = match event.key().as_str() {
            "ArrowDown" => MenuMove::First,
            "ArrowUp" => MenuMove::Last,
            "Escape" if open.get_untracked() => {
                event.prevent_default();
                event.stop_propagation();
                close(true);
                return;
            }
            _ => return,
        };
        event.prevent_default();
        show(start);
    };
    let on_list_key = move |event: leptos::ev::KeyboardEvent| {
        let key = event.key();
        if key == "Escape" {
            // Keep an enclosing dialog open: this Escape belongs to the menu.
            event.prevent_default();
            event.stop_propagation();
            close(true);
        } else if key == "Tab" {
            close(false);
        } else if let Some(step) = MenuMove::from_key(&key) {
            event.prevent_default();
            #[cfg(target_arch = "wasm32")]
            move_focus(list, step);
            #[cfg(not(target_arch = "wasm32"))]
            let _ = step;
        }
    };
    let on_focus_out = move |event: leptos::ev::FocusEvent| {
        #[cfg(target_arch = "wasm32")]
        {
            use leptos::wasm_bindgen::JsCast;
            // Null relatedTarget means the window lost focus; keep the menu for the return.
            let Some(next) = event
                .related_target()
                .and_then(|target| target.dyn_into::<web_sys::Node>().ok())
            else {
                return;
            };
            let inside = root
                .get_untracked()
                .is_some_and(|root| root.contains(Some(&next)));
            if !inside {
                close(false);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = event;
    };

    let row = move |item: MenuItem<T>| {
        let MenuItem { key, tone, .. } = item;
        // Rows are keyed, so a caller's later list (an edge reached, a write pending, a new
        // label, icon or separator) reaches an existing row through these reads, never a stale copy.
        let key = StoredValue::new(key);
        let disabled = Signal::derive(move || {
            items.with(|list| {
                key.with_value(|key| {
                    list.iter()
                        .find(|item| &item.key == key)
                        .is_none_or(|item| item.disabled)
                })
            })
        });
        let label = Signal::derive(move || {
            items.with(|list| {
                key.with_value(|key| {
                    list.iter()
                        .find(|item| &item.key == key)
                        .map(|item| item.label.clone())
                        .unwrap_or_default()
                })
            })
        });
        let icon = Signal::derive(move || {
            items.with(|list| {
                key.with_value(|key| {
                    list.iter()
                        .find(|item| &item.key == key)
                        .and_then(|item| item.icon)
                })
            })
        });
        let separated = Signal::derive(move || {
            items.with(|list| {
                key.with_value(|key| {
                    list.iter()
                        .find(|item| &item.key == key)
                        .is_some_and(|item| item.separated)
                })
            })
        });
        let checked = selected.map(|selected| {
            Signal::derive(move || key.with_value(|key| selected.with(|value| value == key)))
        });
        let activate = move |event: leptos::ev::MouseEvent| {
            event.prevent_default();
            let intent = items.with_untracked(|list| {
                key.with_value(|key| {
                    list.iter()
                        .find(|item| &item.key == key && !item.disabled)
                        .map(|item| item.intent.clone())
                })
            });
            let Some(intent) = intent else {
                return;
            };
            close(true);
            on_select.run(intent);
        };
        view! {
            <Show when=move || separated.get()>
                <div role="separator" class="vk-ui-menu__separator"></div>
            </Show>
            <button
                type="button"
                role=if checked.is_some() { "menuitemradio" } else { "menuitem" }
                tabindex="-1"
                class="vk-ui-menu__item"
                data-key=key.get_value()
                data-tone=tone.id()
                aria-checked=move || checked.map(|on| if on.get() { "true" } else { "false" })
                aria-disabled=move || disabled.get().then_some("true")
                on:click=activate
            >
                {checked.map(|on| view! {
                    <span class="vk-ui-menu__check" aria-hidden="true">
                        <Show when=move || on.get()><Icon name=IconName::Check size=IconSize::Small /></Show>
                    </span>
                })}
                {move || icon.get().map(|name| view! {
                    <span class="vk-ui-menu__icon"><Icon name /></span>
                })}
                <span class="vk-ui-menu__label">{move || label.get()}</span>
            </button>
        }
    };
    let controls = id.clone();
    let labelled_by = trigger_id.clone();
    let name = Signal::derive(move || match text {
        Some(text) => format!("{}: {}", label.get(), text.get()),
        None => label.get(),
    });
    let face = match text {
        Some(text) => view! {
            {leading.map(|name| view! {
                <span class="vk-ui-menu__leading" aria-hidden="true"><Icon name size=IconSize::Small /></span>
            })}
            <span class="vk-ui-menu__value">{move || text.get()}</span>
            <span class="vk-ui-menu__caret" aria-hidden="true"><Icon name=IconName::ExpandMore size=IconSize::Small /></span>
        }
        .into_any(),
        None => view! { <Icon name=icon /> }.into_any(),
    };
    view! {
        <span class="vk-ui-menu" node_ref=root on:focusout=on_focus_out>
            <button
                type="button"
                id=trigger_id
                node_ref=trigger
                class=if text.is_some() { "vk-ui-menu__trigger vk-ui-menu__trigger--text" } else { "vk-ui-icon-button vk-ui-menu__trigger" }
                data-surface=move || surface.get().id()
                data-value=move || selected.map(|value| value.get())
                aria-label=name
                aria-haspopup="menu"
                aria-expanded=move || if open.get() { "true" } else { "false" }
                aria-controls=controls
                on:click=move |_| {
                    if open.get_untracked() {
                        close(true);
                    } else {
                        show(MenuMove::First);
                    }
                }
                on:keydown=on_trigger_key
            >
                {face}
            </button>
            <div
                id=id
                node_ref=list
                role="menu"
                class="vk-ui-menu__list"
                data-variant=choice.then_some("choice")
                aria-labelledby=labelled_by
                hidden=move || !open.get()
                on:keydown=on_list_key
            >
                <For
                    each=move || items.get()
                    key=|item| item.key.clone()
                    children=row
                />
            </div>
        </span>
    }
}

#[cfg(target_arch = "wasm32")]
fn focus_quietly(element: &web_sys::HtmlElement) {
    if element.is_connected() {
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = element.focus_with_options(&options);
    }
}

#[cfg(target_arch = "wasm32")]
fn move_focus(list: NodeRef<leptos::html::Div>, step: MenuMove) {
    use leptos::wasm_bindgen::JsCast;
    let Some(list) = list.try_get_untracked().flatten() else {
        return;
    };
    let Ok(nodes) = list.query_selector_all("[role^=menuitem]") else {
        return;
    };
    let items: Vec<web_sys::HtmlElement> = (0..nodes.length())
        .filter_map(|at| nodes.item(at))
        .filter_map(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
        .collect();
    let active = document().active_element();
    let current = items
        .iter()
        .position(|item| active.as_ref() == Some(AsRef::<web_sys::Element>::as_ref(item)));
    if let Some(target) = step
        .target(items.len(), current)
        .and_then(|at| items.get(at))
    {
        focus_quietly(target);
    }
}

/// Focus the checked item of a single-choice list; false when none is checked.
#[cfg(target_arch = "wasm32")]
fn focus_checked(list: NodeRef<leptos::html::Div>) -> bool {
    use leptos::wasm_bindgen::JsCast;
    let checked = list
        .try_get_untracked()
        .flatten()
        .and_then(|list| list.query_selector("[aria-checked=true]").ok().flatten())
        .and_then(|item| item.dyn_into::<web_sys::HtmlElement>().ok());
    checked.map(|item| focus_quietly(&item)).is_some()
}

#[cfg(target_arch = "wasm32")]
fn place(trigger: NodeRef<leptos::html::Button>, list: NodeRef<leptos::html::Div>) {
    let (Some(trigger), Some(list)) = (
        trigger.try_get_untracked().flatten(),
        list.try_get_untracked().flatten(),
    ) else {
        return;
    };
    if !trigger.is_connected() {
        return;
    }
    let rect = trigger.get_bounding_client_rect();
    // The layout viewport excludes a classic vertical scrollbar, unlike innerWidth.
    let width = document()
        .document_element()
        .map(|root| f64::from(root.client_width()))
        .filter(|width| *width > 0.0)
        .or_else(|| window().inner_width().ok().and_then(|v| v.as_f64()))
        .unwrap_or(320.0);
    // Large text grows the 13rem minimum past a narrow viewport, and a minimum beats a maximum
    // in CSS: the stylesheet caps both by this room so the list keeps its edge margins.
    let style = web_sys::HtmlElement::style(&list);
    let room = (width - 2.0 * MENU_EDGE).max(0.0);
    let _ = style.set_property("--vk-ui-menu-room", &format!("{room}px"));
    let size = list.get_bounding_client_rect();
    let height = window()
        .inner_height()
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(600.0);
    // A visible bottom navigation bar covers the lower part of the layout viewport.
    let usable_bottom = document()
        .query_selector(".vk-ui-bottom-nav")
        .ok()
        .flatten()
        .map(|nav| nav.get_bounding_client_rect())
        .filter(|bar| {
            bar.width() > 0.0
                && bar.height() > 0.0
                && bar.top() > 0.0
                && bar.bottom() >= height - 1.0
                && bar.left() <= 0.0
                && bar.right() >= width - 1.0
        })
        .map_or(height, |bar| bar.top());
    let placement = place_menu(
        MenuRect {
            left: rect.left(),
            top: rect.top(),
            right: rect.right(),
            bottom: rect.bottom(),
        },
        size.width(),
        size.height(),
        width,
        usable_bottom,
    );
    let _ = style.set_property("left", &format!("{}px", placement.left));
    let _ = style.set_property("top", &format!("{}px", placement.top));
    // A query container, transform or filter on an ancestor becomes the fixed list's containing
    // block, which shifts it by that block's offset. Correct by where the browser put it.
    let placed = list.get_bounding_client_rect();
    let (dx, dy) = (placed.left() - placement.left, placed.top() - placement.top);
    if dx.abs() > 0.5 || dy.abs() > 0.5 {
        let _ = style.set_property("left", &format!("{}px", placement.left - dx));
        let _ = style.set_property("top", &format!("{}px", placement.top - dy));
    }
    let _ = list.set_attribute("data-side", if placement.above { "above" } else { "below" });
    let _ = list.set_attribute("data-placed", "");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::render;

    fn rect(left: f64, top: f64, size: f64) -> MenuRect {
        MenuRect {
            left,
            top,
            right: left + size,
            bottom: top + size,
        }
    }

    #[test]
    fn stylesheet_edge_and_width_bounds_have_one_owner_each() {
        // The fallback corner and the width cap use the placement edge; the adapter writes only
        // the room, so the 13rem/20rem bounds are declared once, in the stylesheet.
        let css = include_str!("../style/vink-ui.css");
        let list = css
            .split(".vk-ui-menu__list {")
            .nth(1)
            .and_then(|rest| rest.split('}').next())
            .expect("menu list rule");
        assert!(
            list.contains(&format!("--vk-ui-menu-edge: {MENU_EDGE}px;")),
            "{list}"
        );
        for line in [
            "left: var(--vk-ui-menu-edge);",
            "top: var(--vk-ui-menu-edge);",
            "min-inline-size: min(13rem, var(--vk-ui-menu-room));",
            "max-inline-size: min(20rem, var(--vk-ui-menu-room));",
        ] {
            assert!(list.contains(line), "{line} in {list}");
        }
        assert!(
            !list.contains("16px") && !list.contains(" 8px;\n  top"),
            "no second copy of the edge: {list}"
        );
        let source = include_str!("menu.rs");
        let adapter = source
            .split("fn place(")
            .nth(1)
            .and_then(|rest| rest.split("mod tests").next())
            .expect("browser adapter");
        assert!(
            adapter.contains("\"--vk-ui-menu-room\"") && !adapter.contains("rem,"),
            "the adapter writes the room, not the bounds"
        );
    }

    #[test]
    fn movement_wraps_and_starts_from_the_requested_edge() {
        assert_eq!(MenuMove::Next.target(3, None), Some(0));
        assert_eq!(MenuMove::Previous.target(3, None), Some(2));
        assert_eq!(MenuMove::Next.target(3, Some(2)), Some(0));
        assert_eq!(MenuMove::Previous.target(3, Some(0)), Some(2));
        assert_eq!(MenuMove::Next.target(3, Some(0)), Some(1));
        assert_eq!(MenuMove::First.target(3, Some(1)), Some(0));
        assert_eq!(MenuMove::Last.target(3, Some(1)), Some(2));
        assert_eq!(MenuMove::Next.target(0, None), None);
        assert_eq!(MenuMove::from_key("ArrowDown"), Some(MenuMove::Next));
        assert_eq!(MenuMove::from_key("Enter"), None);
    }

    #[test]
    fn opens_below_aligned_to_the_trigger_end() {
        let placement = place_menu(rect(330.0, 100.0, 44.0), 208.0, 160.0, 390.0, 764.0);
        assert_eq!(placement.left, 374.0 - 208.0);
        assert_eq!(placement.top, 148.0);
        assert!(!placement.above);
    }

    #[test]
    fn flips_above_when_the_bottom_bar_leaves_too_little_room() {
        // A 390 × 844 phone whose bottom navigation starts at 764.
        let placement = place_menu(rect(330.0, 660.0, 44.0), 208.0, 160.0, 390.0, 764.0);
        assert!(placement.above);
        assert_eq!(placement.top, 660.0 - MENU_GAP - 160.0);
        assert!(placement.top + 160.0 <= 764.0);
    }

    #[test]
    fn never_overflows_a_narrow_viewport() {
        // Near the start edge: falls back to the trigger start.
        let start = place_menu(rect(4.0, 100.0, 44.0), 208.0, 160.0, 320.0, 600.0);
        assert_eq!(start.left, MENU_EDGE);
        // Wider than the room at 200% text: clamps to the edge margin.
        let wide = place_menu(rect(150.0, 100.0, 44.0), 400.0, 160.0, 320.0, 600.0);
        assert_eq!(wide.left, MENU_EDGE);
        // Taller than both sides: stays inside the usable height.
        let tall = place_menu(rect(150.0, 280.0, 44.0), 200.0, 700.0, 320.0, 600.0);
        assert_eq!(tall.top, MENU_EDGE);
    }

    #[test]
    fn renders_a_closed_menu_button_with_typed_items() {
        let html = render(|| {
            let items = vec![
                MenuItem::new("up", "Lên", 1_u8)
                    .icon(IconName::ArrowUpward)
                    .disabled(true),
                MenuItem::new("down", "Xuống", 2_u8),
                MenuItem::new("remove", "Bỏ khỏi bộ", 3_u8)
                    .danger()
                    .separated(),
            ];
            view! {
                <Menu id="row-menu" label="Thao tác · Tháng Chạp" items=items
                    on_select=|_: u8| {} />
            }
            .into_any()
        });
        assert!(html.contains(r#"id="row-menu-trigger""#), "{html}");
        assert!(html.contains(r#"aria-haspopup="menu""#), "{html}");
        assert!(html.contains(r#"aria-expanded="false""#), "{html}");
        assert!(html.contains(r#"aria-controls="row-menu""#), "{html}");
        assert!(
            html.contains(r#"aria-label="Thao tác · Tháng Chạp""#),
            "{html}"
        );
        assert!(
            html.contains(r#"role="menu""#) && html.contains("hidden"),
            "{html}"
        );
        assert!(
            html.contains(r#"aria-labelledby="row-menu-trigger""#),
            "{html}"
        );
        assert_eq!(html.matches(r#"role="menuitem""#).count(), 3, "{html}");
        assert_eq!(html.matches(r#"aria-disabled="true""#).count(), 1, "{html}");
        assert_eq!(html.matches(r#"role="separator""#).count(), 1, "{html}");
        assert!(html.contains(r#"data-tone="danger""#), "{html}");
        assert!(!html.contains("style="), "strict style CSP: {html}");
    }

    #[test]
    fn a_dropdown_choice_names_its_value_and_checks_one_item() {
        let html = render(|| {
            let items = vec![
                MenuItem::new("recent", "Mới nhất", 1_u8),
                MenuItem::new("title", "Tên A–Z", 2_u8),
            ];
            view! {
                <Menu id="sort" label="Sắp xếp" items=items on_select=|_: u8| {}
                    text=Signal::stored("Tên A–Z".to_string()) selected=Signal::stored("title".to_string()) />
            }
            .into_any()
        });
        assert!(html.contains("vk-ui-menu__trigger--text"), "{html}");
        assert!(html.contains(r#"aria-label="Sắp xếp: Tên A–Z""#), "{html}");
        assert!(html.contains(r#"data-value="title""#), "{html}");
        assert!(html.contains(r#"data-variant="choice""#), "{html}");
        assert_eq!(html.matches(r#"role="menuitemradio""#).count(), 2, "{html}");
        assert_eq!(html.matches(r#"aria-checked="true""#).count(), 1, "{html}");
        assert_eq!(html.matches(r#"aria-checked="false""#).count(), 1, "{html}");
        assert!(!html.contains(r#"role="menuitem""#), "{html}");
        assert!(!html.contains("style="), "strict style CSP: {html}");
    }
}
