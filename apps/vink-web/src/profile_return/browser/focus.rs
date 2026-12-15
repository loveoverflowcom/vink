//! Restore only an entry-owned target; new input cancels the pending browser work.
use super::{Locator, address, locator, profile_return_work, settings_heading};
use crate::pages::profile::LEGACY_PRIVACY_HREF;
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Element, Url};
thread_local! {
    static REQUEST: RefCell<Option<FocusRequest>> = const {RefCell::new(None)};
    static FRAME: Cell<Option<Task>> = const {Cell::new(None)};
    static TIMER: Cell<Option<Task>> = const {Cell::new(None)};
    static ACCEPT_FOCUS: Cell<bool> = const {Cell::new(true)};
    pub(super) static SETTING_FOCUS: Cell<bool> = const {Cell::new(false)};
}
pub(super) fn nearest(node: &Element) {
    let opts = web_sys::ScrollIntoViewOptions::new();
    opts.set_block(web_sys::ScrollLogicalPosition::Nearest);
    node.scroll_into_view_with_scroll_into_view_options(&opts);
}
pub(super) fn eligible(ids: &[&str], source: Option<&Element>) -> bool {
    document().active_element().is_none_or(|active| {
        active.tag_name() == "BODY"
            || ids.contains(&active.id().as_str())
            || Some(&active) == source
    })
}
pub(super) fn focus(node: &Element) {
    SETTING_FOCUS.set(true);
    crate::shell::focus_without_scroll(Some(node.clone()));
    SETTING_FOCUS.set(false);
}

pub(crate) fn focus_relationship_return(cursor: &str) {
    let Some(entry) =
        locator().filter(|e| e.cursor("rel-person-", 1024).as_deref() == Some(cursor))
    else {
        return;
    };
    queue_frame(move || {
        if locator().as_ref() != Some(&entry)
            || !eligible(&["noi-dung", "relationship-title"], None)
        {
            return;
        }
        if let Some(node) =
            verified_anchor(&entry).or_else(|| document().get_element_by_id("relationship-title"))
        {
            nearest(&node);
            focus(&node);
        }
    });
}
fn verified_anchor(entry: &Locator) -> Option<Element> {
    document().get_element_by_id(&entry.id).filter(|node| {
        node.matches("a[data-profile-return]").unwrap_or(false)
            && node.get_attribute("href").as_ref() == Some(&entry.href)
    })
}
#[derive(Clone, Copy)]
pub(super) enum FocusScroll {
    Nearest,
    Preserve,
    Anchor,
}

#[derive(Clone)]
pub(super) struct FocusRequest {
    pub(super) expected: String,
    pub(super) id: String,
    pub(super) entry: Option<Locator>,
    pub(super) fallback: String,
    pub(super) source: Option<Element>,
    pub(super) scroll: FocusScroll,
}
// An owned closure can be dropped even when a frame/timeout is cancelled before firing.
struct Task {
    id: i32,
    _callback: Closure<dyn FnMut()>,
}
fn cancel_frame() {
    if let Some(task) = FRAME.take() {
        let _ = window().cancel_animation_frame(task.id);
    }
}
pub(super) fn clear_tasks() {
    cancel_frame();
    if let Some(task) = TIMER.take() {
        window().clear_timeout_with_handle(task.id);
    }
    REQUEST.with_borrow_mut(|r| *r = None);
}
pub(super) fn cancel() {
    clear_tasks();
    ACCEPT_FOCUS.set(false);
}
pub(super) fn cancel_settings_focus() {
    if REQUEST.with_borrow(|request| {
        request.as_ref().is_some_and(|r| {
            r.expected == LEGACY_PRIVACY_HREF
                || settings_heading(&r.expected).is_some()
                || r.expected.starts_with("/me#")
                || r.expected.starts_with("/settings#")
                || r.expected.starts_with("/settings/account#")
        })
    }) {
        cancel();
    }
}
pub(super) fn queue_frame(f: impl FnOnce() + 'static) {
    if !ACCEPT_FOCUS.get() {
        return;
    }
    cancel_frame();
    let cb = Closure::once(move || {
        FRAME.take();
        if ACCEPT_FOCUS.get() {
            f();
        }
    });
    if let Ok(id) = window().request_animation_frame(cb.as_ref().unchecked_ref()) {
        FRAME.set(Some(Task { id, _callback: cb }));
    }
}
fn try_focus(last: bool) {
    let Some(r) = REQUEST.with_borrow(Clone::clone) else {
        return;
    };
    if last {
        clear_tasks();
    }
    if r.expected != address()
        || r.entry
            .as_ref()
            .is_some_and(|e| locator().as_ref() != Some(e))
    {
        return;
    }
    let node = if let Some(e) = r.entry.as_ref() {
        verified_anchor(e)
    } else {
        document().get_element_by_id(&r.id)
    };
    let Some(node) = node.or_else(|| {
        last.then(|| document().get_element_by_id(&r.fallback))
            .flatten()
    }) else {
        return;
    };
    if document().active_element().as_ref() == Some(&node) {
        clear_tasks();
        return;
    }
    if eligible(&["noi-dung"], r.source.as_ref()) {
        clear_tasks();
        match r.scroll {
            FocusScroll::Nearest => nearest(&node),
            // Avoid a second scroll if the router/browser already aligned a loaded anchor.
            FocusScroll::Anchor if node.get_bounding_client_rect().top().abs() > 1.0 => {
                node.scroll_into_view()
            }
            FocusScroll::Anchor | FocusScroll::Preserve => {}
        }
        focus(&node);
    } else {
        cancel();
    }
}
pub(super) fn schedule() {
    if REQUEST.with_borrow(Option::is_some) {
        queue_frame(|| try_focus(false));
    }
}
pub(super) fn start(r: FocusRequest) {
    clear_tasks();
    ACCEPT_FOCUS.set(true);
    let waits_for_legacy_group = r.expected == LEGACY_PRIVACY_HREF && r.id == "quyen-rieng-tu";
    REQUEST.with_borrow_mut(|p| *p = Some(r));
    // The legacy fragment also loads privately when returning through history. Its focus
    // request can wait for the DOM target without overriding the browser's restored scroll.
    if !waits_for_legacy_group {
        let cb = Closure::once(|| try_focus(true));
        if let Ok(id) = window().set_timeout_with_callback_and_timeout_and_arguments_0(
            cb.as_ref().unchecked_ref(),
            4_000,
        ) {
            TIMER.set(Some(Task { id, _callback: cb }));
        }
    }
    schedule();
}
fn fallback(id: &str) -> &'static str {
    if id.starts_with("profile-work-") {
        "author-works-heading"
    } else if id.starts_with("search-author-") {
        "author-search-results-heading"
    } else if id.starts_with("work-") {
        "community-stream"
    } else if id.starts_with("comment-") {
        "feedback-heading"
    } else if id.starts_with("rel-person-")
        || matches!(
            id,
            "rel-back-profile" | "rel-other-direction" | "rel-first-page"
        )
    {
        "relationship-title"
    } else if matches!(
        id,
        "profile-followers-link"
            | "profile-following-link"
            | "own-profile-edit-link"
            | "follow-sign-in"
    ) {
        "author-profile-heading"
    } else if id == "saved-profile-link" {
        "saved-preview-heading"
    } else if matches!(id, "profile-privacy-link" | "account-management-link") {
        "account-settings-title"
    } else if matches!(
        id,
        "settings-link" | "edit-profile-link" | "view-profile-link" | "account-deletion-link"
    ) {
        "me-title"
    } else {
        "noi-dung"
    }
}
pub(super) fn restore(history: bool) {
    clear_tasks();
    ACCEPT_FOCUS.set(true);
    let Some(e) = locator() else {
        let current = address();
        // The list owns focus on return from Reader. A simultaneous heading
        // request would cancel the row's frame when the list resolves quickly.
        if history && !(current == crate::account::SAVED_HREF && super::saved::pending_return()) {
            let heading = settings_heading(&current)
                .or_else(|| (current == LEGACY_PRIVACY_HREF).then_some("quyen-rieng-tu"));
            if let Some(id) = heading {
                start(FocusRequest {
                    id: id.into(),
                    expected: current,
                    entry: None,
                    fallback: String::new(),
                    source: None,
                    scroll: FocusScroll::Preserve,
                });
            }
        }
        return;
    };
    if e.cursor("rel-person-", 1024).is_some() {
        return;
    }
    if let Ok(url) = Url::new(&window().location().href().unwrap_or_default())
        && url.pathname() == "/"
        && url.search_params().get("mode").as_deref() == Some("following")
        && profile_return_work().is_some()
    {
        return;
    }
    start(FocusRequest {
        expected: e.source.clone(),
        id: e.id.clone(),
        fallback: fallback(&e.id).into(),
        entry: Some(e),
        source: None,
        scroll: FocusScroll::Nearest,
    });
}
