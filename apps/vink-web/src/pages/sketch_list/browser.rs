//! A browser history entry remembers only the selected row and its scroll position.
//! The previous list URL stays in the history stack, including the tag.
use super::{FILTER, RESULTS};
use js_sys::{Object, Reflect};
use leptos::prelude::*;
use leptos_router::{NavigateOptions, hooks::use_navigate, location::State};
use wasm_bindgen::{JsCast, JsValue};

pub(super) fn visit(id: String, href: String) -> impl Fn(web_sys::MouseEvent) {
    let navigate = use_navigate();
    move |ev| {
        if !super::super::is_primary_link_click(&ev) {
            return;
        }
        let Ok(history) = window().history() else {
            return;
        };
        let state = Object::new();
        if let Ok(previous) = history.state().and_then(|v| v.dyn_into::<Object>()) {
            Object::assign(&state, &previous);
        }
        let _ = Reflect::set(&state, &"vinkSketchRow".into(), &JsValue::from_str(&id));
        let _ = Reflect::set(
            &state,
            &"vinkSketchY".into(),
            &window().scroll_y().unwrap_or_default().into(),
        );
        if history.replace_state(&state, "").is_err() {
            return;
        }
        ev.prevent_default();
        navigate(
            &href,
            NavigateOptions {
                state: State::new(Some(JsValue::from_str("vink-sketch-list"))),
                ..Default::default()
            },
        );
    }
}

// Selecting the current choice does not change the URL (or fire the route effect).
pub(super) fn focus_selected(filtered: bool) {
    request_animation_frame(move || {
        if let Some(target) = document()
            .get_element_by_id(if filtered { RESULTS } else { FILTER })
            .and_then(|v| v.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = target.focus();
        }
    });
}

pub(super) fn settle(tag: Memo<Option<String>>, ready: Memo<bool>, open: RwSignal<bool>) {
    Effect::new(move |last: Option<Option<String>>| {
        let value = tag.get();
        if ready.get() {
            let changed = last.map_or(value.is_some(), |prev| prev != value);
            open.set(false);
            let filtered = value.is_some();
            let value = value.clone();
            // Wait for the mobile navigation to reserve its height again after the reader.
            request_animation_frame(move || {
                request_animation_frame(move || {
                    if ready.try_get_untracked() != Some(true)
                        || tag.try_get_untracked() != Some(value)
                    {
                        return;
                    }
                    let state = window()
                        .history()
                        .ok()
                        .and_then(|h| h.state().ok())
                        .unwrap_or_default();
                    let field = |key: &str| Reflect::get(&state, &key.into()).ok();
                    let row = field("vinkSketchRow")
                        .and_then(|v| v.as_string())
                        .filter(|s| {
                            s.strip_prefix("net-")
                                .and_then(vink_public_url::canonical_uuid)
                                .is_some()
                        });
                    let id = if let Some(id) = row.as_deref() {
                        id
                    } else if changed {
                        if filtered { RESULTS } else { FILTER }
                    } else {
                        return;
                    };
                    let Some(el) = document()
                        .get_element_by_id(id)
                        .and_then(|v| v.dyn_into::<web_sys::HtmlElement>().ok())
                    else {
                        return;
                    };
                    if document().active_element().is_some_and(|a| {
                        a.tag_name() != "BODY"
                            && a.id() != "noi-dung"
                            && a.id() != FILTER
                            && a.id() != id
                    }) {
                        return;
                    }
                    let opts = web_sys::FocusOptions::new();
                    opts.set_prevent_scroll(true);
                    let _ = el.focus_with_options(&opts);
                    if row.is_some()
                        && let Some(y) = field("vinkSketchY").and_then(|v| v.as_f64())
                    {
                        window().scroll_to_with_x_and_y(0.0, y);
                    }
                })
            });
        }
        value
    });
}
