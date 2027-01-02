//! Where the person is on a page and how they get back: scroll position, focus, browser history
//! and the back link. No route and no list is named here; the shell and each feature say which.

use leptos::prelude::*;

/// Where someone without a seat goes back to: the public product, never a Staff page.
pub const PRODUCT_ORIGIN: &str = "https://vink.forum";

pub fn read_window_scroll_y() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.scroll_y().ok())
            .filter(|y| y.is_finite() && *y >= 0.0)
            .unwrap_or(0.0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0.0
    }
}

pub fn scroll_window_to_top() {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        window.scroll_to_with_x_and_y(0.0, 0.0);
    }
}

/// Puts a list back as it was left: the scroll position, and focus on the row that was opened, else
/// on the list's heading, else on the page.
pub fn restore_scroll_and_focus(scroll_y: f64, row: Option<String>, heading: &'static str) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        request_animation_frame(move || {
            let scroll = || {
                if let Some(window) = web_sys::window() {
                    window.scroll_to_with_x_and_y(0.0, scroll_y);
                }
            };
            scroll();
            let target = row
                .as_deref()
                .and_then(|id| document().get_element_by_id(id))
                .or_else(|| document().get_element_by_id(heading))
                .or_else(|| document().get_element_by_id("main"));
            if let Some(html) = target.and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok()) {
                let options = web_sys::FocusOptions::new();
                options.set_prevent_scroll(true);
                let _ = html.focus_with_options(&options);
            }
            scroll();
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (scroll_y, row, heading);
}

pub fn focus_target(id: impl Into<String>) {
    #[cfg(target_arch = "wasm32")]
    {
        let id = id.into();
        request_animation_frame(move || {
            use wasm_bindgen::JsCast;
            if let Some(html) = document()
                .get_element_by_id(&id)
                .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = html.focus();
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id.into();
}

pub fn focus_first_target_or_main(ids: &[&str]) {
    #[cfg(target_arch = "wasm32")]
    {
        let ids: Vec<String> = ids.iter().map(|id| (*id).to_owned()).collect();
        request_animation_frame(move || {
            use wasm_bindgen::JsCast;
            let target = ids
                .iter()
                .find_map(|id| document().get_element_by_id(id))
                // An unknown path may still share the prefix of a known route.
                .or_else(|| {
                    document()
                        .query_selector("#not-found-page h1")
                        .ok()
                        .flatten()
                })
                .or_else(|| document().get_element_by_id("main"));
            if let Some(html) = target.and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok()) {
                let _ = html.focus();
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = ids;
}

pub fn focus_target_or_main(id: &str) {
    focus_first_target_or_main(&[id]);
}

pub fn browser_back() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.history().ok())
            .is_some_and(|history| history.back().is_ok())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

/// The shared back link to a list. A plain click runs `on_back`, which can restore the row and
/// filters the person left; a modified click keeps the browser's own link behaviour.
#[component]
pub fn BackToList(
    id: &'static str,
    #[prop(into)] href: String,
    label: &'static str,
    /// The link stands alone on its row and says “Về …”.
    #[prop(optional)]
    show_destination: bool,
    #[prop(into)] on_back: Callback<()>,
) -> impl IntoView {
    view! {
        <vink_ui::BackLink href label show_destination attr:id=id
            on:click=move |ev: leptos::ev::MouseEvent| {
                if ev.button() == 0 && !(ev.ctrl_key() || ev.meta_key() || ev.shift_key() || ev.alt_key()) {
                    ev.prevent_default();
                    on_back.run(());
                }
            } />
    }
}
