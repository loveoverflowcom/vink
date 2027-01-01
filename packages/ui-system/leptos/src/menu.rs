//! Anchored action menu (WAI-ARIA menu button). The trigger is an icon button with
//! `aria-haspopup="menu"`; the list is a fixed `role="menu"` that the browser adapter places
//! under the trigger, or above it when the usable space below (above a visible bottom navigation
//! bar) is shorter. Placement goes through the CSSOM and data attributes, never a `style`
//! attribute, so strict style CSP hosts keep it. Items carry the caller's typed intent; the menu
//! owns no effect and grants no authority.

use leptos::prelude::*;

use crate::action::{ActionSurface, dropdown_face, dropdown_name};
use crate::icons::IconName;
use crate::media::{Icon, IconSize};
#[cfg(target_arch = "wasm32")]
use crate::overlay::{self, Listener, Rule, hits, holds};
use crate::roving::Step;
#[cfg(target_arch = "wasm32")]
use crate::roving::by_letter;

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

fn find<'a, T>(items: &'a [MenuItem<T>], key: &str) -> Option<&'a MenuItem<T>> {
    items.iter().find(|item| item.key == key)
}

/// How a mounted row looks now. A row whose item has just left the list is inert.
#[derive(Clone, Debug, PartialEq)]
struct RowLook {
    label: String,
    icon: Option<IconName>,
    tone: MenuTone,
    disabled: bool,
    separated: bool,
}

impl RowLook {
    fn find<T>(items: &[MenuItem<T>], key: &str) -> Self {
        find(items, key).map_or(
            Self {
                label: String::new(),
                icon: None,
                tone: MenuTone::Standard,
                disabled: true,
                separated: false,
            },
            |item| Self {
                label: item.label.clone(),
                icon: item.icon,
                tone: item.tone,
                disabled: item.disabled,
                separated: item.separated,
            },
        )
    }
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
///
/// With `chip` as well, the trigger is a filter chip: it shows `label` while `selected` is the
/// empty key, which is the choice that filters nothing, and `text` with a check mark otherwise.
///
/// A letter moves to the next item that starts with it, whatever its tone mark.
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
    /// Draw the trigger as a filter chip; needs `text` and `selected`.
    #[prop(optional)]
    chip: bool,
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
    let show = move |start: Step| {
        open.set(true);
        #[cfg(target_arch = "wasm32")]
        request_animation_frame(move || {
            if open.try_get_untracked().unwrap_or(false) {
                place(trigger, list);
                if !(choice && start == Step::First && focus_checked(list)) {
                    move_focus(list, start);
                }
            }
        });
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (start, choice);
    };

    #[cfg(target_arch = "wasm32")]
    overlay::while_open(open.into(), move || {
        [
            Listener::window("pointerdown", move |event| {
                if !root.get_untracked().is_some_and(|root| hits(&event, &root)) {
                    close(false);
                }
            }),
            Listener::window("resize", move |_| close(false)),
            Listener::window("scroll", move |event| {
                if trigger
                    .get_untracked()
                    .is_some_and(|button| holds(&event, &button))
                {
                    request_animation_frame(move || {
                        if open.try_get_untracked().unwrap_or(false) {
                            place(trigger, list);
                        }
                    });
                }
            }),
        ]
    });

    let on_trigger_key = move |event: leptos::ev::KeyboardEvent| {
        let start = match event.key().as_str() {
            "ArrowDown" => Step::First,
            "ArrowUp" => Step::Last,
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
        } else if let Some(step) = Step::vertical(&key) {
            event.prevent_default();
            #[cfg(target_arch = "wasm32")]
            move_focus(list, step);
            #[cfg(not(target_arch = "wasm32"))]
            let _ = step;
        } else if !(event.ctrl_key() || event.meta_key() || event.alt_key()) {
            #[cfg(target_arch = "wasm32")]
            focus_letter(list, &key);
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
        // Rows are keyed, so a caller's later list (an edge reached, a write pending, a new
        // label, icon, tone or separator) reaches an existing row through this one read, never a
        // stale copy.
        let key = StoredValue::new(item.key);
        let look =
            Memo::new(move |_| items.with(|list| key.with_value(|key| RowLook::find(list, key))));
        let checked = selected.map(|selected| {
            Signal::derive(move || key.with_value(|key| selected.with(|value| value == key)))
        });
        let activate = move |event: leptos::ev::MouseEvent| {
            event.prevent_default();
            let intent = items.with_untracked(|list| {
                key.with_value(|key| find(list, key))
                    .filter(|item| !item.disabled)
                    .map(|item| item.intent.clone())
            });
            let Some(intent) = intent else {
                return;
            };
            close(true);
            on_select.run(intent);
        };
        view! {
            <Show when=move || look.with(|look| look.separated)>
                <div role="separator" class="vk-ui-menu__separator"></div>
            </Show>
            <button
                type="button"
                role=if checked.is_some() { "menuitemradio" } else { "menuitem" }
                tabindex="-1"
                class="vk-ui-menu__item"
                data-key=key.get_value()
                data-tone=move || look.with(|look| look.tone.id())
                aria-checked=move || checked.map(|on| if on.get() { "true" } else { "false" })
                aria-disabled=move || look.with(|look| look.disabled).then_some("true")
                on:click=activate
            >
                {checked.map(|on| view! {
                    <span class="vk-ui-menu__check" aria-hidden="true">
                        <Show when=move || on.get()><Icon name=IconName::Check size=IconSize::Small /></Show>
                    </span>
                })}
                {move || look.with(|look| look.icon).map(|name| view! {
                    <span class="vk-ui-menu__icon"><Icon name /></span>
                })}
                <span class="vk-ui-menu__label">{move || look.with(|look| look.label.clone())}</span>
            </button>
        }
    };
    let controls = id.clone();
    let labelled_by = trigger_id.clone();
    let filtering = Signal::derive(move || {
        text.filter(|_| selected.is_some_and(|key| key.with(|key| !key.is_empty())))
            .map(|text| text.get())
    });
    let name = Signal::derive(move || match text {
        Some(_) if chip => dropdown_name(&label.get(), filtering.get().as_deref()),
        Some(text) => dropdown_name(&label.get(), Some(&text.get())),
        None => label.get(),
    });
    let face = match text {
        Some(_) if chip => dropdown_face(label, filtering, leading).into_any(),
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
                class=match text {
                    Some(_) if chip => "vk-ui-chip vk-ui-menu__trigger",
                    Some(_) => "vk-ui-menu__trigger vk-ui-menu__trigger--text",
                    None => "vk-ui-icon-button vk-ui-menu__trigger",
                }
                data-selected=move || (chip && filtering.with(Option::is_some)).then_some("true")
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
                        show(Step::First);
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

/// Keep the focused row visible without scrolling the page or an enclosing dialog.
#[cfg(target_arch = "wasm32")]
fn focus_item(list: &web_sys::HtmlElement, item: &web_sys::HtmlElement) {
    focus_quietly(item);
    if list.scroll_height() <= list.client_height() {
        return;
    }
    let viewport = list.get_bounding_client_rect();
    let row = item.get_bounding_client_rect();
    let above = row.top() - viewport.top();
    let below = row.bottom() - viewport.bottom();
    if above < 0.0 || below > 0.0 {
        // Prefer the start of a row that is taller than the list itself.
        let delta = if above < 0.0 { above } else { below.min(above) };
        list.scroll_by_with_x_and_y(0.0, delta);
    }
}

#[cfg(target_arch = "wasm32")]
fn focus_letter(list: NodeRef<leptos::html::Div>, key: &str) {
    focus_where(list, |items, current| {
        by_letter(
            items
                .iter()
                .map(|item| item.text_content().unwrap_or_default()),
            key,
            current,
        )
    });
}

#[cfg(target_arch = "wasm32")]
fn move_focus(list: NodeRef<leptos::html::Div>, step: Step) {
    focus_where(list, |items, current| step.target(items.len(), current));
}

#[cfg(target_arch = "wasm32")]
fn focus_where(
    list: NodeRef<leptos::html::Div>,
    choose: impl FnOnce(&[web_sys::HtmlElement], Option<usize>) -> Option<usize>,
) {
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
    if let Some(target) = choose(&items, current).and_then(|at| items.get(at)) {
        focus_item(&list, target);
    }
}

/// Focus the checked item of a single-choice list; false when none is checked.
#[cfg(target_arch = "wasm32")]
fn focus_checked(list: NodeRef<leptos::html::Div>) -> bool {
    use leptos::wasm_bindgen::JsCast;
    let Some(list) = list.try_get_untracked().flatten() else {
        return false;
    };
    let checked = list
        .query_selector("[aria-checked=true]")
        .ok()
        .flatten()
        .and_then(|item| item.dyn_into::<web_sys::HtmlElement>().ok());
    checked.map(|item| focus_item(&list, &item)).is_some()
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
    // Large text grows the 13rem minimum past a narrow viewport, and a minimum beats a maximum
    // in CSS: the stylesheet caps both by this room so the list keeps its edge margins.
    let room = (overlay::screen().width - 2.0 * overlay::EDGE).max(0.0);
    let _ =
        web_sys::HtmlElement::style(&list).set_property("--vk-ui-menu-room", &format!("{room}px"));
    let _ = overlay::anchor_to(&list, overlay::edges(&trigger), Rule::Dropdown);
    let _ = list.set_attribute("data-placed", "");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::render;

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
            list.contains(&format!("--vk-ui-menu-edge: {}px;", crate::overlay::EDGE)),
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
    fn a_mounted_row_follows_every_part_of_its_item() {
        let mut items = vec![MenuItem::new("hide", "Ẩn", 1_u8).icon(IconName::Lock)];
        let before = RowLook::find(&items, "hide");
        assert_eq!((before.tone, before.disabled), (MenuTone::Standard, false));
        items[0] = MenuItem::new("hide", "Gỡ hẳn", 1).danger().separated();
        let after = RowLook::find(&items, "hide");
        assert_eq!(after.tone, MenuTone::Danger);
        assert_eq!((after.label.as_str(), after.icon), ("Gỡ hẳn", None));
        assert!(after.separated);
        assert!(
            RowLook::find(&items, "gone").disabled,
            "a leaving row is inert"
        );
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
    fn a_filter_chip_names_its_choice_only_while_it_filters() {
        let html = |key: &'static str, text: &'static str| {
            render(move || {
                let items = vec![
                    MenuItem::new("", "Mọi loại", None),
                    MenuItem::new("tho", "Thơ", Some(1_u8)),
                ];
                view! {
                    <Menu id="kind" label="Loại" icon=IconName::FilterList items=items on_select=|_| {}
                        text=Signal::stored(text.to_string()) selected=Signal::stored(key.to_string())
                        chip=true />
                }
                .into_any()
            })
        };
        let idle = html("", "Mọi loại");
        assert!(
            idle.contains(r#"class="vk-ui-chip vk-ui-menu__trigger""#)
                && idle.contains(r#"aria-label="Loại""#)
                && !idle.contains("data-selected"),
            "{idle}"
        );
        assert_eq!(idle.matches(r#"aria-checked="true""#).count(), 1, "{idle}");
        let chosen = html("tho", "Thơ");
        assert!(
            chosen.contains(r#"aria-label="Loại: Thơ""#)
                && chosen.contains(r#"data-selected="true""#),
            "{chosen}"
        );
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
