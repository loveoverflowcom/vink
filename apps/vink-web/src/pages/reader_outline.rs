//! In-page navigation for the immutable reading buffer currently on screen.
//! Only the renderer knows which source headings became anchors.
use leptos::prelude::*;
use vink_patterns::markdown::Section;
use vink_ui::{Button, ButtonVariant, IconButton, IconName};

#[derive(Clone, Copy)]
pub(super) struct Contents {
    sections: StoredValue<Vec<Section>>,
    active: RwSignal<usize>,
    floating: RwSignal<bool>,
    folded: RwSignal<bool>,
    sheet: NodeRef<leptos::html::Dialog>,
    #[cfg(feature = "browser")]
    origin: StoredValue<Option<(String, f64)>>,
    #[cfg(feature = "browser")]
    pinned: StoredValue<Option<(usize, f64)>>,
}

fn branches(items: &[Section]) -> Vec<(usize, usize)> {
    let mut parents: Vec<usize> = Vec::new();
    items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            while parents
                .last()
                .is_some_and(|p| items[*p].level >= item.level)
            {
                parents.pop();
            }
            let depth = parents.len();
            let branch = parents.get(1).copied().unwrap_or(i);
            parents.push(i);
            (depth, branch)
        })
        .collect()
}

impl Contents {
    pub fn new(mut sections: Vec<Section>, header: &str) -> Self {
        if sections.len() < 2 {
            sections.clear();
        } else {
            sections.insert(
                0,
                Section {
                    id: header.into(),
                    level: 0,
                    label: "Đầu bài".into(),
                },
            );
        }
        let enabled = !sections.is_empty();
        let contents = Self {
            sections: StoredValue::new(sections),
            active: RwSignal::new(0),
            floating: RwSignal::new(false),
            folded: RwSignal::new(false),
            sheet: NodeRef::new(),
            #[cfg(feature = "browser")]
            origin: StoredValue::new(None),
            #[cfg(feature = "browser")]
            pinned: StoredValue::new(None),
        };
        if enabled {
            #[cfg(feature = "browser")]
            contents.observe();
        }
        contents
    }

    fn count(self) -> usize {
        self.sections.with_value(|s| s.len().saturating_sub(1))
    }

    /// Opens the drawer from the page's top row while the column has no room.
    pub fn toggle(self) -> impl IntoView {
        (self.count() > 0).then(|| {
            view! {
                <div data-nosnippet="" class="vk-read-toggle">
                    <Button id="read-toc-open" variant=ButtonVariant::Text leading=IconName::Menu
                        has_popup="dialog" controls="read-toc-sheet"
                        on_press=move |()| self.open()>"Mục lục"</Button>
                </div>
            }
        })
    }

    pub fn rail(self) -> impl IntoView {
        (self.count() > 0).then(|| {
            view! {
                <aside data-nosnippet="" class="vk-read-rail">
                    <div>
                        <Button variant=ButtonVariant::Text leading=IconName::Menu
                            expanded=Signal::derive(move || !self.folded.get())
                            on_press=move |_|self.folded.update(|v|*v = !*v)>"Mục lục"</Button>
                        <div hidden=move || self.folded.get()>{self.links()}</div>
                    </div>
                </aside>
            }
        })
    }

    pub fn drawer(self) -> impl IntoView {
        (self.count()>0).then(||view!{
            <div data-nosnippet="" class="vk-read-mobile">
                <div class="read-floating" hidden=move || !self.floating.get()>
                    <Button variant=ButtonVariant::Text leading=IconName::Menu has_popup="dialog"
                        on_press=move |()| self.open()>
                    <span class="vk-ui-visually-hidden">"Mục lục, "</span>
                    {move || self.sections.with_value(|s|s[self.active.get()].label.clone())}
                    </Button>
                </div>
                // The panel fills the dialog, so only the scrim targets the dialog itself.
                <dialog node_ref=self.sheet id="read-toc-sheet" aria-label="Mục lục"
                    on:click=move |ev| {
                        #[cfg(feature = "browser")]
                        if let Some(sheet) = self.sheet.get_untracked()
                            && ev.target().as_ref() == Some(sheet.as_ref())
                        {
                            sheet.close();
                        }
                        #[cfg(not(feature = "browser"))]
                        let _ = ev;
                    }>
                    <div class="read-drawer">
                        <div><strong>"Mục lục"</strong>
                            <IconButton icon=IconName::Close label="Đóng mục lục".to_owned()
                                on_press=move |()| self.close() />
                        </div>
                        {self.links()}
                    </div>
                </dialog>
            </div>
        })
    }

    fn open(self) {
        if let Some(sheet) = self.sheet.get_untracked() {
            let _ = sheet.show_modal();
        }
    }

    fn close(self) {
        if let Some(sheet) = self.sheet.get_untracked()
            && sheet.open()
        {
            sheet.close();
        }
    }

    fn links(self) -> impl IntoView {
        let items = self.sections.get_value();
        let tree = StoredValue::new(branches(&items[1..]));
        view! {
            <nav aria-label="Mục lục">
            {items.into_iter().enumerate().map(|(i, item)|{
                let (depth,branch)=tree.with_value(|t| if i==0 {(0,0)} else {t[i-1]});
                let hidden=move || depth>1 && !tree.with_value(|t|self.active.get().checked_sub(1)
                    .is_some_and(|at|t[at].1==branch));
                view! {
                    <a href=format!("#{}",item.id) hidden=hidden
                        style=format!("--depth:{depth}")
                        aria-current=move || (self.active.get()==i).then_some("location")
                        on:click=move |ev| {
                            if ev.button()!=0 || ev.ctrl_key() || ev.meta_key() || ev.shift_key() || ev.alt_key(){return;}
                            ev.prevent_default();
                            ev.stop_propagation();
                            self.close();
                            #[cfg(feature="browser")]
                            self.jump(i);
                        }>{item.label}</a>
                }
            }).collect_view()}
            </nav>
        }
    }

    #[cfg(feature = "browser")]
    fn jump(self, index: usize) {
        let id = self.sections.with_value(|s| s[index].id.clone());
        let Some(node) = document().get_element_by_id(&id) else {
            return;
        };
        let hash = format!("#{id}");
        let win = window();
        if let Ok(history) = win.history() {
            let state = history.state().unwrap_or_default();
            if self.origin.with_value(Option::is_none) {
                let y = win.scroll_y().unwrap_or_default();
                let url = win.location().href().unwrap_or_default();
                if history.push_state_with_url(&state, "", Some(&hash)).is_ok() {
                    self.origin.set_value(Some((url, y)));
                }
            } else {
                let _ = history.replace_state_with_url(&state, "", Some(&hash));
            }
        }
        let _ = node.set_attribute("tabindex", "-1");
        crate::shell::focus_without_scroll(Some(node.clone()));
        self.align(index, &node);
    }

    #[cfg(feature = "browser")]
    fn align(self, index: usize, node: &web_sys::Element) {
        node.scroll_into_view();
        self.pinned
            .set_value(Some((index, window().scroll_y().unwrap_or_default())));
        self.active.set(index);
        self.floating.set(false);
    }

    #[cfg(feature = "browser")]
    fn observe(self) {
        let previous = StoredValue::new(0.0);
        let update = move || {
            let y = window().scroll_y().unwrap_or_default();
            let last = previous.get_value();
            previous.set_value(y);
            // Close to the end there may not be enough text to bring the chosen
            // heading up to the margin. Keep that choice until the reader scrolls.
            if let Some((_, position)) = self.pinned.get_value() {
                if (y - position).abs() < 1.0 {
                    return;
                }
                self.pinned.set_value(None);
            }
            let above = document()
                .get_element_by_id("read-toc-open")
                .is_some_and(|e| e.get_bounding_client_rect().bottom() < 0.0);
            if !above || y != last {
                self.floating.set(above && y < last);
            }
            let index = self.sections.with_value(|items| {
                let mut lo = 0;
                let mut hi = items.len();
                while lo + 1 < hi {
                    let mid = (lo + hi) / 2;
                    if document()
                        .get_element_by_id(&items[mid].id)
                        .is_some_and(|el| el.get_bounding_client_rect().top() <= 25.0)
                    {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                lo
            });
            if self.active.get_untracked() != index {
                self.active.set(index);
            }
        };
        let observer = StoredValue::new_local(None);
        Effect::new(move |_| {
            use wasm_bindgen::{JsCast, closure::Closure};
            update();
            // Fonts, image decoding and text enlargement can move an anchor without
            // window resize. Real manual scrolling always releases the pin.
            if let Some(body) = document()
                .query_selector(".vk-reader-page .vk-markdown")
                .ok()
                .flatten()
            {
                let measure = Closure::<dyn FnMut()>::new(move || {
                    if let Some((index, y)) = self.pinned.get_value()
                        && (window().scroll_y().unwrap_or_default() - y).abs() < 1.0
                        && let Some(target) = self
                            .sections
                            .with_value(|s| document().get_element_by_id(&s[index].id))
                    {
                        self.align(index, &target);
                    } else {
                        update();
                    }
                });
                if let Ok(resize) = web_sys::ResizeObserver::new(measure.as_ref().unchecked_ref()) {
                    resize.observe(&body);
                    observer.set_value(Some((resize, measure)));
                }
            }
            let hash = window().location().hash().unwrap_or_default();
            if let Some(index) = self.sections.with_value(|s| {
                s.iter()
                    .position(|item| item.id == hash.trim_start_matches('#'))
            }) && let Some(target) = document().get_element_by_id(hash.trim_start_matches('#'))
            {
                self.align(index, &target);
            }
        });
        let scroll = window_event_listener(leptos::ev::scroll, move |_| update());
        let resize = window_event_listener(leptos::ev::resize, move |_| {
            update();
            if let Some(sheet) = self.sheet.get_untracked()
                && sheet.open()
                && document()
                    .get_element_by_id("read-toc-open")
                    .is_some_and(|e| e.client_width() == 0)
            {
                sheet.close();
            }
        });
        let pop = window_event_listener(leptos::ev::popstate, move |_| {
            self.pinned.set_value(None);
            let Some((url, y)) = self.origin.try_update_value(Option::take).flatten() else {
                return;
            };
            request_animation_frame(move || {
                if window().location().href().ok().as_ref() == Some(&url) {
                    window().scroll_to_with_x_and_y(0.0, y);
                    if self.active.try_get_untracked().is_some() {
                        update();
                    }
                }
            });
        });
        if let Some(guard) = use_context::<crate::navigation::NavigationGuard>() {
            let overlay = guard.set_overlay(move |_| {
                if let Some(sheet) = self.sheet.get_untracked()
                    && sheet.open()
                {
                    sheet.close();
                    true
                } else {
                    false
                }
            });
            on_cleanup(move || guard.clear_overlay(overlay));
        }
        on_cleanup(move || {
            observer.try_update_value(|v| {
                if let Some((resize, _)) = v.take() {
                    resize.disconnect();
                }
            });
            scroll.remove();
            resize.remove();
            pop.remove();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_heading_offers_no_contents() {
        let section = |n: usize| Section {
            id: format!("muc-{n}"),
            level: 2,
            label: "Bến".into(),
        };
        for (count, shown) in [(0, false), (1, false), (2, true)] {
            let html = Owner::new().with(|| {
                let contents = Contents::new((1..=count).map(section).collect(), "reader-header");
                view! { <div>{contents.toggle()}{contents.rail()}{contents.drawer()}</div> }
                    .to_html()
            });
            assert_eq!(html.contains("Mục lục"), shown, "{count}: {html}");
            assert_eq!(html.contains("muc-1"), shown, "{count}: {html}");
        }
    }

    #[test]
    fn skipped_levels_and_duplicate_labels_follow_their_branch() {
        let items = [2, 4, 6, 3, 4, 2].map(|level| Section {
            id: String::new(),
            level,
            label: "Bến".into(),
        });
        assert_eq!(
            branches(&items),
            [(0, 0), (1, 1), (2, 1), (1, 3), (2, 3), (0, 5)]
        );
    }
}
