//! Capture at commit time, after any user input during the request. Store only
//! DOM locators for one frame, never a copy of the list or an input value.
use leptos::prelude::*;

pub(super) fn preserve(rows: &str, fallback: &str) {
    preserve_with_replacement(rows, fallback, |_| None);
}

/// When controls alternate after a refresh, the caller can name the equivalent control
/// in the same row. A user who has already moved focus always keeps it.
pub(super) fn preserve_with_replacement(
    rows: &str,
    fallback: &str,
    replacement: fn(&str) -> Option<String>,
) {
    use wasm_bindgen::JsCast;
    let Some(active) = document().active_element() else {
        return;
    };
    let Ok(nodes) = document().query_selector_all(rows) else {
        return;
    };
    let height = window()
        .inner_height()
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or_default();
    let mut visible = Vec::new();
    let mut focus = None;
    for i in 0..nodes.length() {
        let Some(row) = nodes
            .item(i)
            .and_then(|n| n.dyn_into::<web_sys::Element>().ok())
        else {
            continue;
        };
        let id = row.id();
        if id.is_empty() {
            continue;
        }
        let rect = row.get_bounding_client_rect();
        let focused = row.contains(Some(&active));
        if focused {
            focus = Some((id.clone(), active.id(), active.class_name()));
        }
        if rect.bottom() > 0.0 && rect.top() < height {
            visible.push((!focused, id, rect.top()));
        }
    }
    if visible.is_empty() && focus.is_none() {
        return;
    }
    visible.sort_by_key(|v| v.0);
    let path = window().location().href().ok();
    let fallback = fallback.to_owned();
    let owner = Owner::current().map(|o| o.downgrade());
    request_animation_frame(move || {
        if window().location().href().ok() != path || owner.is_some_and(|o| o.upgrade().is_none()) {
            return;
        }
        let Some(now) = document().active_element() else {
            return;
        };
        if now != active && now.tag_name() != "BODY" {
            return;
        }
        if now.tag_name() == "BODY"
            && let Some((row_id, id, class)) = focus
        {
            let target = document().get_element_by_id(&row_id).and_then(|row| {
                if !id.is_empty() {
                    return document()
                        .get_element_by_id(&id)
                        .or_else(|| document().get_element_by_id(&replacement(&id)?))
                        .filter(|el| row.contains(Some(el)));
                }
                let links = row.query_selector_all("a").ok()?;
                (0..links.length())
                    .filter_map(|i| links.item(i)?.dyn_into::<web_sys::Element>().ok())
                    .find(|el| el.class_name() == class)
            });
            crate::shell::focus_without_scroll(
                target.or_else(|| document().get_element_by_id(&fallback)),
            );
        }
        for (_, id, top) in visible {
            if let Some(row) = document().get_element_by_id(&id) {
                let shift = row.get_bounding_client_rect().top() - top;
                if shift.abs() > 0.5
                    && let Ok(y) = window().scroll_y()
                {
                    window().scroll_to_with_x_and_y(0.0, y + shift);
                }
                break;
            }
        }
    });
}
