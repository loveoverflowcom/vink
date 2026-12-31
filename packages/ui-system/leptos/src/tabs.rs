//! Tabs (WAI-ARIA APG, automatic activation): one tab stop, arrows, Home and End move and select
//! together, wrapping at both ends. The caller owns the selected key, the reads behind it and the
//! panels; each tab names its panel, and a panel names its tab with `aria-labelledby`.

use leptos::prelude::*;

use crate::action::ButtonVariant;
use crate::icons::IconName;
use crate::media::{Icon, IconSize};
use crate::roving::Step;

/// One tab. `key` is the caller's own type, so a misspelt tab does not compile. Several tabs may
/// share one `panel`; its `aria-labelledby` then follows the selected tab.
#[derive(Clone, Debug)]
pub struct TabItem<K> {
    pub key: K,
    pub id: String,
    pub panel: String,
    pub label: Signal<String>,
    /// Decorative: the label alone names the tab.
    pub icon: Option<IconName>,
    /// Shown after the label. A changing count updates text only, so focus stays on the tab.
    pub count: Signal<Option<String>>,
}

impl<K> TabItem<K> {
    pub fn new(
        key: K,
        id: impl Into<String>,
        panel: impl Into<String>,
        label: impl Into<Signal<String>>,
    ) -> Self {
        Self {
            key,
            id: id.into(),
            panel: panel.into(),
            label: label.into(),
            icon: None,
            count: Signal::default(),
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn count(mut self, count: impl Into<Signal<Option<String>>>) -> Self {
        self.count = count.into();
        self
    }
}

/// The tab a key moves to from the selected one; none for other keys or an empty list.
fn moved<K: Clone + PartialEq>(
    items: &[TabItem<K>],
    selected: &K,
    key: &str,
) -> Option<(K, String)> {
    let current = items.iter().position(|item| &item.key == selected);
    let next = Step::horizontal(key)?.target(items.len(), current)?;
    items
        .get(next)
        .map(|item| (item.key.clone(), item.id.clone()))
}

/// A tablist. `class` is the host's hook for its own row (underline, pill, segments); the tabs
/// keep the Button recipe underneath.
#[component]
pub fn Tabs<K>(
    #[prop(into)] label: String,
    #[prop(into)] items: Signal<Vec<TabItem<K>>>,
    #[prop(into)] selected: Signal<K>,
    #[prop(into)] on_select: Callback<K>,
    #[prop(optional, into)] id: Option<String>,
    #[prop(optional)] class: &'static str,
) -> impl IntoView
where
    K: Clone + PartialEq + Send + Sync + 'static,
{
    let keys = move |event: leptos::ev::KeyboardEvent| {
        // Alt+Left is the browser's Back, not a tab.
        if event.alt_key() || event.ctrl_key() || event.meta_key() {
            return;
        }
        let next = items.with_untracked(|items| {
            selected.with_untracked(|selected| moved(items, selected, &event.key()))
        });
        let Some((key, id)) = next else {
            return;
        };
        event.prevent_default();
        on_select.run(key);
        focus_tab(&id);
    };
    view! {
        <div id=id class=format!("vk-ui-tabs {class}") role="tablist" aria-label=label on:keydown=keys>
            <For each=move || items.get() key=|item| item.id.clone() children=move |item| {
                let TabItem { key, id, panel, label, icon, count } = item;
                let pressed = key.clone();
                let on = Memo::new(move |_| selected.with(|selected| *selected == key));
                view! {
                    <span class="vk-ui-action">
                        <button
                            type="button"
                            role="tab"
                            id=id
                            class=format!("vk-ui-tab {}", ButtonVariant::Text.classes())
                            aria-selected=move || on.get().to_string()
                            aria-controls=panel
                            tabindex=move || if on.get() { "0" } else { "-1" }
                            on:click=move |_| on_select.run(pressed.clone())
                        >
                            {icon.map(|name| view! { <span class="vk-ui-action__leading"><Icon name size=IconSize::Small /></span> })}
                            <span class="vk-ui-button__label">
                                {move || label.get()}
                                {move || count.get().map(|count| view! { " " <span class="vk-ui-tab__count">{count}</span> })}
                            </span>
                        </button>
                    </span>
                }
            } />
        </div>
    }
}

fn focus_tab(id: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::wasm_bindgen::JsCast;
        if let Some(tab) = document()
            .get_element_by_id(id)
            .and_then(|tab| tab.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = tab.focus_with_options(&options);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::render;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Queue {
        Works,
        Comments,
        Appeals,
    }

    fn items() -> Vec<TabItem<Queue>> {
        let label = |text: &str| Signal::stored(text.to_owned());
        vec![
            TabItem::new(Queue::Works, "tab-works", "panel", label("Tác phẩm"))
                .icon(IconName::DescriptionOutline),
            TabItem::new(Queue::Comments, "tab-comments", "panel", label("Nhận xét"))
                .count(Signal::stored(Some("12".to_owned()))),
            TabItem::new(Queue::Appeals, "tab-appeals", "other", label("Phản đối")),
        ]
    }

    #[test]
    fn keys_walk_three_tabs_and_wrap() {
        Owner::new().with(|| {
            let items = items();
            let walk = |from, key| moved(&items, &from, key).map(|(key, _)| key);
            assert_eq!(walk(Queue::Works, "ArrowRight"), Some(Queue::Comments));
            assert_eq!(walk(Queue::Comments, "ArrowRight"), Some(Queue::Appeals));
            assert_eq!(walk(Queue::Appeals, "ArrowRight"), Some(Queue::Works));
            assert_eq!(walk(Queue::Works, "ArrowLeft"), Some(Queue::Appeals));
            assert_eq!(walk(Queue::Appeals, "Home"), Some(Queue::Works));
            assert_eq!(walk(Queue::Works, "End"), Some(Queue::Appeals));
            assert_eq!(walk(Queue::Works, "ArrowDown"), None);
            // The selected tab can leave the list when a Moderator's scope changes.
            assert_eq!(
                moved(&items[..2], &Queue::Appeals, "ArrowRight").map(|(key, _)| key),
                Some(Queue::Works)
            );
            assert_eq!(moved(&items[..0], &Queue::Works, "End"), None);
        });
    }

    #[test]
    fn one_tab_stop_and_every_tab_names_its_panel() {
        let html = render(|| {
            view! {
                <Tabs id="queue" label="Nguồn" class="host" items=items()
                    selected=Signal::stored(Queue::Comments) on_select=|_: Queue| {} />
            }
            .into_any()
        });
        assert!(
            html.contains("role=\"tablist\"") && html.contains("aria-label=\"Nguồn\""),
            "{html}"
        );
        assert!(html.contains("class=\"vk-ui-tabs host\""), "{html}");
        assert_eq!(html.matches("role=\"tab\"").count(), 3, "{html}");
        assert_eq!(html.matches("tabindex=\"0\"").count(), 1, "{html}");
        assert_eq!(html.matches("tabindex=\"-1\"").count(), 2, "{html}");
        assert_eq!(html.matches("aria-selected=\"true\"").count(), 1, "{html}");
        assert_eq!(html.matches("aria-controls=\"panel\"").count(), 2, "{html}");
        assert_eq!(html.matches("aria-controls=\"other\"").count(), 1, "{html}");
        assert!(html.contains("vk-ui-tab__count\">12<"), "{html}");
        // Only the tab that asked for an icon has one, and it stays out of the name.
        assert_eq!(html.matches("<svg").count(), 1, "{html}");
        assert!(html.contains("aria-hidden=\"true\""), "{html}");
        // The space keeps the accessible name “Nhận xét 12”, not “Nhận xét12”.
        assert!(html.contains(" <span class=\"vk-ui-tab__count"), "{html}");
        assert!(
            html.contains("type=\"button\"") && !html.contains("style="),
            "{html}"
        );
    }
}
