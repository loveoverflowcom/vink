//! Nét (Sketches) specimen for #1516: the list in three layouts, the tag filter and the reading
//! page, built from the shared components. Served at `/sketches.html`.
//!
//! Regions follow `docs/domains/sketches/layout.md` R2. The address is the only state a visitor
//! can share; `bench` controls sit outside the product frame. Everything here is sample data:
//! it calls no service and proves nothing about the product at runtime.

mod list;
mod model;
mod reader;
mod samples;

use std::collections::HashMap;

#[cfg(feature = "csr")]
use leptos::ev::MouseEvent;
use leptos::prelude::*;
use vink_ui::{
    AdaptiveScaffold, BottomNavigation, EmptyKind, HeadingLevel, IconName, LinkButton, NavContext,
    NavDestination, NavigationRail, PanelContent, Preferences, StatePanel, ThemePreference, UiRoot,
};

use model::{Address, Layout, Load, Page, Pictures};

const MAIN: &str = "sketches-main";

/// Where a list was left: its scroll offset and the link that opened a piece.
#[derive(Clone, Debug, Default)]
struct Left {
    scroll: f64,
    focus: Option<String>,
}

/// The specimen's stand-in for the product router: one address, moved by links and Back.
#[derive(Clone, Copy)]
pub(super) struct Route {
    address: RwSignal<Address>,
    base: StoredValue<String>,
    left: StoredValue<HashMap<String, Left>>,
    /// The address one step back, when a link of this document led here.
    from: StoredValue<Option<String>>,
    /// The list a reading page returns to, its tag included.
    list: StoredValue<Option<String>>,
}

impl Route {
    /// Tracked: what the address names now.
    pub fn page(self) -> Page {
        self.address.get().page
    }

    /// The bench choice a region was built with; a new choice builds the region again.
    pub fn bench(self) -> model::Bench {
        self.address.with_untracked(|address| address.bench)
    }

    /// A same-document link to `page` that keeps the bench choices.
    pub fn href(self, page: Page) -> String {
        let query = self
            .address
            .with_untracked(|address| address.to(page).query());
        self.url(&query)
    }

    /// Where “Nét” above a piece leads: the list it was opened from.
    pub fn list_page(self) -> Page {
        Page::List {
            tag: self.list.get_value(),
        }
    }

    fn url(self, query: &str) -> String {
        self.base.with_value(|base| {
            if query.is_empty() {
                base.clone()
            } else {
                format!("{base}?{}", query.replace(' ', "%20"))
            }
        })
    }

    #[cfg(feature = "csr")]
    fn remember(self, focus: Option<String>) {
        let key = self.address.with_untracked(Address::query);
        let scroll = window().scroll_y().unwrap_or_default();
        self.left.update_value(|left| {
            left.insert(key, Left { scroll, focus });
        });
    }

    #[cfg(feature = "csr")]
    fn go(self, query: &str, push: bool) -> Option<&'static str> {
        let next = Address::parse(query);
        if let Page::List { tag } = &next.page {
            self.list.set_value(tag.clone());
        }
        let filtered = self
            .address
            .with_untracked(|a| matches!(a.page, Page::List { tag: Some(_) }));
        let focus = match &next.page {
            Page::List { tag: Some(_) } => Some(list::RESULTS),
            Page::List { tag: None } if filtered => Some(list::FILTER),
            _ => None,
        };
        if push {
            let url = self.url(&next.query());
            let moved = window().history().and_then(|history| {
                history.push_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(url.as_str()))
            });
            // A host that refuses the entry still shows the page; there is no step back to take.
            if moved.is_err() {
                self.from.set_value(None);
            }
        }
        self.address.set(next);
        focus
    }

    /// After the new page is drawn: a link starts at the top with the focus its page asks for;
    /// Back returns to where the page was left.
    #[cfg(feature = "csr")]
    fn settle(self, wanted: Option<&'static str>, back: bool) {
        use wasm_bindgen::JsCast;
        let left = back
            .then(|| {
                let key = self.address.with_untracked(Address::query);
                self.left.with_value(|left| left.get(&key).cloned())
            })
            .flatten();
        request_animation_frame(move || {
            let (id, scroll) = match left {
                Some(left) => (left.focus.or(wanted.map(str::to_owned)), left.scroll),
                None => (Some(wanted.unwrap_or(MAIN).to_owned()), 0.0),
            };
            if let Some(element) = id
                .and_then(|id| document().get_element_by_id(&id))
                .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let options = web_sys::FocusOptions::new();
                options.set_prevent_scroll(true);
                let _ = element.focus_with_options(&options);
            }
            window().scroll_to_with_x_and_y(0.0, scroll);
        });
    }

    fn show(self, change: impl FnOnce(&mut Address)) {
        self.address.update(change);
        #[cfg(feature = "csr")]
        if let Ok(history) = window().history() {
            let url = self.url(&self.address.with_untracked(Address::query));
            let _ = history.replace_state_with_url(
                &wasm_bindgen::JsValue::NULL,
                "",
                Some(url.as_str()),
            );
        }
    }
}

#[cfg(feature = "csr")]
fn current_query() -> String {
    let raw = window().location().search().unwrap_or_default();
    js_sys::decode_uri_component(&raw).map_or_else(|_| String::new(), |text| text.into())
}

/// Plain clicks on links to this document move the address; everything else stays the browser's.
#[cfg(feature = "csr")]
fn listen(route: Route) {
    use wasm_bindgen::JsCast;
    let _ = window_event_listener(leptos::ev::click, move |event: MouseEvent| {
        if event.default_prevented()
            || event.button() != 0
            || event.meta_key()
            || event.ctrl_key()
            || event.shift_key()
            || event.alt_key()
        {
            return;
        }
        let Some(link) = event
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .and_then(|e| e.closest("a[href]").ok().flatten())
        else {
            return;
        };
        let href = link.get_attribute("href").unwrap_or_default();
        let (path, query) = href.split_once('?').unwrap_or((&href, ""));
        if route.base.with_value(|base| base != path) {
            return;
        }
        event.prevent_default();
        let query =
            js_sys::decode_uri_component(query).map_or_else(|_| String::new(), |text| text.into());
        let mut next = Address::parse(&query);
        next.bench = route.bench();
        let query = next.query();
        // A link to the page one step back is that step: it returns to the same place.
        if route
            .from
            .with_value(|from| from.as_deref() == Some(&query))
            && let Ok(history) = window().history()
        {
            let _ = history.back();
            return;
        }
        route.remember((!link.id().is_empty()).then(|| link.id()));
        route
            .from
            .set_value(Some(route.address.with_untracked(Address::query)));
        let wanted = route.go(&query, true);
        route.settle(wanted, false);
    });
    let _ = window_event_listener(leptos::ev::popstate, move |_| {
        route.from.set_value(None);
        let wanted = route.go(&current_query(), false);
        route.settle(wanted, true);
    });
}

fn provide_route() -> Route {
    #[cfg(feature = "csr")]
    let (base, query) = (
        window()
            .location()
            .pathname()
            .unwrap_or_else(|_| "/sketches.html".into()),
        current_query(),
    );
    #[cfg(not(feature = "csr"))]
    let (base, query) = ("/sketches.html".to_owned(), String::new());
    let address = Address::parse(&query);
    let list = match &address.page {
        Page::List { tag } => tag.clone(),
        _ => None,
    };
    let route = Route {
        address: RwSignal::new(address),
        base: StoredValue::new(base),
        left: StoredValue::new(HashMap::new()),
        from: StoredValue::new(None),
        list: StoredValue::new(list),
    };
    #[cfg(feature = "csr")]
    listen(route);
    provide_context(route);
    route
}

#[component]
pub fn Specimen() -> impl IntoView {
    let theme = RwSignal::new(ThemePreference::System);
    let preferences = Signal::derive(move || Preferences {
        theme: theme.get(),
        ..Preferences::default()
    });
    let visible = vink_ui::document_visibility();
    vink_ui::provide_motion_activity(visible);
    let route = provide_route();
    let reading = Memo::new(move |_| matches!(route.page(), Page::Sketch { .. }));
    let context = Signal::derive(move || NavContext {
        compact_rail: reading.get(),
        hide_bar: reading.get(),
    });
    let places = StoredValue::new(destinations(route));
    // The way of reading belongs to the reading page; it does not rebuild the region.
    let region = Memo::new(move |_| {
        let Address { page, bench } = route.address.get();
        let page = match page {
            Page::Sketch { id, .. } => Page::Sketch { id, linear: false },
            other => other,
        };
        Address { page, bench }
    });
    view! {
        <UiRoot preferences=preferences label="Vink · thử Nét">
            <Bench theme=theme />
            <AdaptiveScaffold
                id="sketches-shell"
                main_id=MAIN
                skip_label="Bỏ qua tới nội dung"
                context=context
                rail=move || view! {
                    <NavigationRail
                        id="sketches-rail"
                        label="Không gian Vink"
                        nav_label="Điều hướng chính"
                        expanded=Signal::derive(move || !reading.get())
                        expand_label="Mở rộng điều hướng"
                        collapse_label="Thu gọn điều hướng"
                        on_toggle=Callback::new(|()| ())
                        destinations=places.get_value()
                        account=|| ()
                    />
                }
                bar=move || view! {
                    <BottomNavigation
                        id="sketches-bar"
                        label="Điều hướng chính"
                        destinations=places.get_value()
                    />
                }
            >
                <main id=MAIN tabindex="-1" class="vkp-sketches">
                    {move || match region.get().page {
                        Page::List { tag } => view! { <list::List tag=tag /> }.into_any(),
                        Page::Sketch { id, .. } => view! { <reader::Reader id=id /> }.into_any(),
                        Page::Outside { name } => view! { <Outside name=name /> }.into_any(),
                    }}
                </main>
            </AdaptiveScaffold>
        </UiRoot>
    }
}

fn destinations(route: Route) -> Vec<(NavDestination, Signal<bool>)> {
    let outside = |name: &str| Page::Outside {
        name: name.to_owned(),
    };
    [
        ("circle", "Văn đàn", IconName::Explore, outside("Văn đàn")),
        (
            "sketches",
            "Nét",
            // The icon of Nét is still open; this one only keeps the bar honest in shape.
            IconName::ShortText,
            Page::List { tag: None },
        ),
        ("desk", "Bàn viết", IconName::Edit, outside("Bàn viết")),
        ("me", "Cá nhân", IconName::Person, outside("Cá nhân")),
    ]
    .into_iter()
    .map(|(key, label, icon, page)| {
        let href = route.href(page);
        let active = Signal::derive(move || match route.page() {
            Page::Outside { name } => name == label,
            _ => key == "sketches",
        });
        (NavDestination::new(key, label, icon, href), active)
    })
    .collect()
}

/// Destinations of the product that this specimen does not draw.
#[component]
fn Outside(name: String) -> impl IntoView {
    let route = expect_context::<Route>();
    let content = PanelContent::empty(
        EmptyKind::FirstUse,
        name,
        "Preview chỉ dựng tab Nét. Trên Vink, đường này mở màn hình đang có.",
        Vec::new(),
    );
    let back = route.href(Page::List { tag: None });
    content.ok().map(|content| {
        view! {
            <StatePanel content=content heading=HeadingLevel::H1 first_use_icon=Some(IconName::ArrowForward)>
                <LinkButton href=back.clone()>"Về Nét"</LinkButton>
            </StatePanel>
        }
    })
}

/// Controls of the trial, outside the product frame.
#[component]
fn Bench(theme: RwSignal<ThemePreference>) -> impl IntoView {
    let route = expect_context::<Route>();
    let bench = route.bench();
    let layout = RwSignal::new(bench.layout);
    let count = RwSignal::new(bench.count);
    let pictures = RwSignal::new(bench.pictures);
    let load = RwSignal::new(bench.load);
    let scale = RwSignal::new(100u16);
    let write = Callback::new(move |_: &'static str| {
        route.show(|address| {
            address.bench = model::Bench {
                layout: layout.get_untracked(),
                count: count.get_untracked(),
                pictures: pictures.get_untracked(),
                load: load.get_untracked(),
            };
        });
    });
    // “Thử lại” on the page puts the load back to ready; the control follows.
    Effect::new(move |_| load.set(route.address.get().bench.load));
    #[cfg(feature = "csr")]
    Effect::new(move |_| {
        let percent = scale.get();
        if let Some(root) = document().document_element() {
            let _ = root.set_attribute("style", &format!("font-size: {percent}%"));
        }
    });
    let quiet = Callback::new(|_: &'static str| ());
    view! {
        <details class="vkp-bench" aria-label="Bảng thử của Preview">
            <summary>"Bảng thử · dữ liệu mẫu"</summary>
            <div class="vkp-bench__body">
                <super::Choice legend="Danh sách" name="layout" value=layout on_pick=write options=vec![
                    (Layout::Index, "A · Mục lục"),
                    (Layout::Grid, "B · Lưới thẻ"),
                    (Layout::Lead, "C · Bài mở đầu"),
                ] />
                <super::Choice legend="Số bài" name="count" value=count on_pick=write options=vec![
                    (1, "1"), (3, "3"), (6, "6"), (18, "18"),
                ] />
                <super::Choice legend="Ảnh" name="pictures" value=pictures on_pick=write options=vec![
                    (Pictures::None, "Không"),
                    (Pictures::First, "Một bài"),
                    (Pictures::All, "Mọi bài có ảnh"),
                    (Pictures::Broken, "Ảnh lỗi"),
                ] />
                <super::Choice legend="Trạng thái" name="load" value=load on_pick=write options=vec![
                    (Load::Ready, "Có bài"),
                    (Load::Loading, "Đang tải"),
                    (Load::Empty, "Chưa có bài"),
                    (Load::Failed, "Lỗi mạng"),
                ] />
                <super::Choice legend="Giao diện" name="theme" value=theme on_pick=quiet options=vec![
                    (ThemePreference::Light, "Sáng"),
                    (ThemePreference::Dark, "Tối"),
                    (ThemePreference::System, "Hệ thống"),
                ] />
                <super::Choice legend="Cỡ chữ" name="scale" value=scale on_pick=quiet options=vec![
                    (100, "100%"), (125, "125%"), (200, "200%"),
                ] />
            </div>
        </details>
    }
}
