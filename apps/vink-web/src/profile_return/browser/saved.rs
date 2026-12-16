//! Saved positions are private to this document and a confirmed viewer scope.
use super::{
    address, field,
    focus::{eligible, focus, nearest, queue_frame},
    replace,
};
use leptos::prelude::*;
use std::{cell::RefCell, collections::VecDeque};
const SAVED: &str = "vinkSavedReturnEntry";
#[derive(Clone)]
struct Saved {
    entry: String,
    path: String,
    scope: String,
    work: String,
    pages: usize,
    top: f64,
}
thread_local! {static SAVED_ROWS: RefCell<VecDeque<Saved>> = const {RefCell::new(VecDeque::new())};}
fn on_page(path: &str) -> bool {
    match path {
        "recent" | "preview" => {
            window().location().pathname().as_deref() == Ok(crate::routes::ME_PATH)
        }
        _ => window().location().pathname().as_deref() == Ok(path),
    }
}
fn anchor(path: &str, work: &str) -> String {
    let prefix = match path {
        "recent" | "preview" => path,
        _ => "saved",
    };
    format!("{prefix}-open-{work}")
}
pub(crate) fn remember_return(path: &str, scope: &str, work: &str, pages: usize) {
    if !on_page(path) {
        return;
    }
    let Some(anchor) = document().get_element_by_id(&anchor(path, work)) else {
        return;
    };
    let Ok(crypto) = window().crypto() else {
        return;
    };
    let entry = crypto.random_uuid();
    if replace(SAVED, Some(entry.clone().into())).is_err() {
        return;
    }
    SAVED_ROWS.with_borrow_mut(|rows| {
        if rows.len() >= 16 {
            rows.pop_front();
        }
        rows.push_back(Saved {
            entry,
            path: path.into(),
            scope: scope.into(),
            work: work.into(),
            pages,
            top: anchor.get_bounding_client_rect().top(),
        });
    });
}
pub(crate) fn fence_saved_returns(scope: Option<String>) {
    SAVED_ROWS
        .with_borrow_mut(|rows| rows.retain(|row| Some(row.scope.as_str()) == scope.as_deref()));
}
fn saved(path: &str, scope: &str) -> Option<Saved> {
    if scope.is_empty() || !on_page(path) {
        return None;
    }
    let entry = field(SAVED)?.as_string()?;
    SAVED_ROWS.with_borrow(|rows| {
        rows.iter()
            .find(|r| r.entry == entry && r.path == path && r.scope == scope)
            .cloned()
    })
}
pub(crate) fn return_pages(path: &str, scope: &str) -> usize {
    saved(path, scope).map_or(0, |r| r.pages)
}

pub(super) fn pending_return() -> bool {
    field(SAVED).and_then(|value| value.as_string()).is_some()
}

pub(crate) fn focus_return(path: &str, scope: Option<String>) {
    let Some(entry) = field(SAVED).and_then(|v| v.as_string()) else {
        return;
    };
    // The two previews settle independently. Only the matching section
    // may schedule a frame, otherwise it would cancel the other return.
    if matches!(path, "recent" | "preview")
        && scope
            .as_deref()
            .and_then(|scope| saved(path, scope))
            .is_none()
    {
        return;
    }
    let path = path.to_owned();
    let expected = address();
    queue_frame(move || {
        if address() != expected
            || !on_page(&path)
            || field(SAVED).and_then(|v| v.as_string()).as_ref() != Some(&entry)
        {
            return;
        }
        let row = scope.and_then(|scope| saved(&path, &scope));
        if row.is_none() && matches!(path.as_str(), "recent" | "preview") {
            return;
        }
        let _ = replace(SAVED, None);
        SAVED_ROWS.with_borrow_mut(|rows| rows.retain(|r| r.entry != entry));
        if !eligible(&["noi-dung", "not-found-title", "saved-heading"], None) {
            return;
        }
        if let Some((row, node)) = row.and_then(|r| {
            let node = document().get_element_by_id(&anchor(&path, &r.work))?;
            (node
                .get_attribute("href")
                .is_some_and(|h| h.starts_with(&format!("/w/{}/", r.work))))
            .then_some((r, node))
        }) {
            let opts = web_sys::ScrollToOptions::new();
            opts.set_top(node.get_bounding_client_rect().top() - row.top);
            opts.set_behavior(web_sys::ScrollBehavior::Instant);
            window().scroll_by_with_scroll_to_options(&opts);
            focus(&node);
            nearest(&node);
        } else if let Some(node) = document()
            .get_element_by_id(match path.as_str() {
                "recent" => "recent-heading",
                "preview" => "saved-preview-heading",
                _ => "saved-heading",
            })
            .or_else(|| document().get_element_by_id("not-found-title"))
        {
            focus(&node);
            nearest(&node);
        }
    });
}
