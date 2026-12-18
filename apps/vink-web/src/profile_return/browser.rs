use super::{Locator, settings_heading};
use crate::pages::profile::{EDIT_PATH, LEGACY_PRIVACY_HREF, PRIVACY_PATH};
use js_sys::{Object, Reflect};
use leptos::prelude::*;
use serde::{Serialize, de::DeserializeOwned};
use std::cell::{Cell, RefCell};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Element, Event, EventTarget, HtmlAnchorElement, MutationObserver, Url};

const PROFILE: &str = "vinkProfileReturn";
const FEED: &str = "vinkFeedReturn";
mod focus;
mod saved;
pub(crate) use focus::focus_relationship_return;
use focus::{
    FocusRequest, FocusScroll, SETTING_FOCUS, cancel, cancel_settings_focus, clear_tasks, restore,
    schedule, start,
};
pub(crate) use saved::{fence_saved_returns, focus_return, remember_return, return_pages};
const ALIAS: &str = "vinkProfileAliasFocus";
const RECHECK: &str = "vinkProfileRecheck";

fn address() -> String {
    let loc = window().location();
    format!(
        "{}{}{}",
        loc.pathname().unwrap_or_default(),
        loc.search().unwrap_or_default(),
        loc.hash().unwrap_or_default()
    )
}

fn field(key: &str) -> Option<JsValue> {
    let state = window().history().ok()?.state().ok()?;
    Reflect::get(&state, &key.into()).ok()
}

fn read<T: DeserializeOwned>(key: &str) -> Option<T> {
    let json = js_sys::JSON::stringify(&field(key)?).ok()?.as_string()?;
    serde_json::from_str(&json).ok()
}

// Copy sibling fields by reference. Unrelated structured-clone data need not be JSON.
fn replace(key: &str, value: Option<JsValue>) -> Result<(), JsValue> {
    let history = window().history()?;
    let state = Object::new();
    if let Ok(previous) = history.state()?.dyn_into::<Object>() {
        Object::assign(&state, &previous);
    }
    if let Some(value) = value {
        Reflect::set(&state, &key.into(), &value)?;
    } else {
        Reflect::delete_property(&state, &key.into())?;
    }
    history.replace_state(&state, "")
}

fn put(key: &str, value: &impl Serialize) -> Result<(), JsValue> {
    let json = serde_json::to_string(value).map_err(|_| JsValue::NULL)?;
    replace(key, Some(js_sys::JSON::parse(&json)?))
}

fn locator() -> Option<Locator> {
    read::<Locator>(PROFILE).filter(|entry| entry.at(&address()))
}

pub(crate) fn has_profile_return() -> bool {
    locator().is_some()
}
pub(crate) fn clear_profile_return() {
    if has_profile_return() {
        let _ = replace(PROFILE, None);
    }
}
pub(crate) fn profile_return_href() -> Option<String> {
    Some(locator()?.href)
}
pub(crate) fn profile_return_work() -> Option<String> {
    let id = locator()?.id;
    let work = id.strip_prefix("work-")?.strip_suffix("-author")?;
    (work.len() == 36
        && work
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c) || c == b'-'))
    .then(|| work.to_owned())
}
pub(crate) fn relationship_return_cursor(path: &str) -> Option<String> {
    if path != window().location().pathname().ok()? {
        return None;
    }
    locator()?.cursor("rel-person-", 1024)
}
pub(crate) fn author_search_return_cursor() -> Option<String> {
    locator()?.cursor("search-author-", 80)
}
pub(crate) fn remember_feed_return(work: &str, scope: &str) -> Result<(), JsValue> {
    put(FEED, &serde_json::json!({"work":work,"scope":scope}))
}
pub(crate) fn feed_return_scope(work: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Feed {
        work: String,
        scope: String,
    }
    let hint: Feed = read(FEED)?;
    (hint.work == work
        && hint.scope.len() == 64
        && hint
            .scope
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    .then_some(hint.scope)
}

thread_local! {static DESTINATION: RefCell<Option<Locator>> = const {RefCell::new(None)};}

const ORIGIN: &str = "vinkPushOrigin";
#[derive(serde::Serialize, serde::Deserialize)]
struct Origin {
    path: String,
    href: String,
}
/// The in-app page whose link pushed the current entry, kept on this entry so a later
/// visit by Back or Forward still pops to it. `None` for a direct load, a traversal into a
/// fresh entry and any source `keep` rejects; only then may a caller fall back to a push.
pub(crate) fn push_origin(keep: impl Fn(&str) -> bool) -> Option<String> {
    let path = window().location().pathname().ok()?;
    let usable = |href: &str| {
        href.strip_prefix('/')
            .is_some_and(|rest| !rest.starts_with(['/', '\\']) && keep(href))
    };
    if let Some(origin) = read::<Origin>(ORIGIN).filter(|o| o.path == path) {
        return usable(&origin.href).then_some(origin.href);
    }
    let href = DESTINATION.with_borrow(|d| {
        d.as_ref()
            .filter(|d| d.href.split('#').next() == Some(path.as_str()))
            .map(|d| d.source.clone())
    })?;
    if !usable(&href) {
        return None;
    }
    put(
        ORIGIN,
        &Origin {
            path,
            href: href.clone(),
        },
    )
    .ok()?;
    Some(href)
}
fn hide_main() {
    if let Some(node) = document()
        .get_element_by_id("noi-dung")
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = node.style().set_property("visibility", "hidden");
        node.set_inert(true);
    }
}
fn reload() {
    let _ = replace(RECHECK, Some(address().into()));
    let _ = window().location().reload();
}
#[cfg(feature = "hydrate")]
pub(crate) fn can_hydrate_current_entry(fingerprint: &str) -> bool {
    if document()
        .document_element()
        .and_then(|e| e.get_attribute("data-rendered-route"))
        .is_some_and(|route| !route.is_empty() && route != fingerprint)
    {
        hide_main();
        reload();
        false
    } else {
        true
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct AliasFocus {
    address: String,
    heading: String,
    expires: f64,
}
pub(crate) fn replace_profile_alias(source_path: &str, href: &str) {
    let loc = window().location();
    let Ok(origin) = loc.origin() else {
        return;
    };
    let Ok(target) = Url::new_with_base(href, &origin) else {
        return;
    };
    if target.origin() != origin {
        return;
    }
    let expected = DESTINATION.with_borrow(Clone::clone);
    let current = address();
    let link = expected.as_ref().and_then(|e| {
        let url = Url::new_with_base(&e.href, &origin).ok()?;
        (url.pathname() == source_path && (e.source == current || e.href == current))
            .then_some((e, url))
    });
    if let Some((e, url)) = link {
        target.set_hash(&url.hash());
        if !e.id.is_empty()
            && let Ok(Some(storage)) = window().session_storage()
        {
            let handoff = AliasFocus {
                address: format!("{}{}{}", target.pathname(), target.search(), target.hash()),
                heading: e.id.clone(),
                expires: js_sys::Date::now() + 10000.0,
            };
            if let Ok(json) = serde_json::to_string(&handoff) {
                let _ = storage.set_item(ALIAS, &json);
            }
        }
    } else {
        if loc.pathname().as_deref() != Ok(source_path)
            || expected.is_some_and(|e| e.source == current && e.href != current)
        {
            return;
        }
        target.set_hash(&loc.hash().unwrap_or_default());
    }
    if loc.pathname().ok() == Some(target.pathname()) && loc.search().ok() == Some(target.search())
    {
        if let Ok(history) = window().history()
            && let Ok(state) = history.state()
            && history
                .replace_state_with_url(&state, "", Some(&target.href()))
                .is_ok()
        {
            let _ = loc.reload();
        }
    } else {
        let _ = loc.replace(&target.href());
    }
}

fn click(event: Event) {
    let Some(ev) = event.dyn_ref::<web_sys::MouseEvent>() else {
        return;
    };
    if ev.default_prevented()
        || ev.button() != 0
        || ev.meta_key()
        || ev.ctrl_key()
        || ev.shift_key()
        || ev.alt_key()
    {
        return;
    }
    let Some(link) = ev
        .target()
        .and_then(|t| t.dyn_into::<Element>().ok())
        .and_then(|t| t.closest("a[href]").ok().flatten())
        .and_then(|a| a.dyn_into::<HtmlAnchorElement>().ok())
    else {
        return;
    };
    if !link.target().is_empty()
        || link.has_attribute("download")
        || link.rel().split_ascii_whitespace().any(|v| v == "external")
        || window().location().origin().ok() != Some(link.origin())
    {
        return;
    }
    clear_tasks();
    let href = format!("{}{}{}", link.pathname(), link.search(), link.hash());
    // Handle this on the document before the router's window listener pushes a second
    // Reader entry. Modified clicks and links without a matching history entry stay native.
    if link.has_attribute("data-pop-origin")
        && read::<Origin>(ORIGIN).is_some_and(|o| o.path == address() && o.href == href)
        && window()
            .history()
            .is_ok_and(|history| history.back().is_ok())
    {
        ev.prevent_default();
        return;
    }
    let preserve = link.has_attribute("data-profile-return") && !link.id().is_empty();
    let (heading, scroll) = if href == LEGACY_PRIVACY_HREF {
        ("quyen-rieng-tu", FocusScroll::Anchor)
    } else if !preserve {
        ("", FocusScroll::Nearest)
    } else if let Some(heading) = settings_heading(&href) {
        // The router has already reset the document scroll when an anchorless push commits.
        (heading, FocusScroll::Preserve)
    } else if link.pathname().starts_with("/@") {
        let heading = if matches!(
            link.pathname().split('/').nth(2),
            Some("followers" | "following" | "nguoi-theo-doi" | "dang-theo-doi")
        ) {
            "relationship-title"
        } else {
            "author-profile-heading"
        };
        (heading, FocusScroll::Nearest)
    } else {
        let heading = match href.as_str() {
            "/me#edit-profile-link" => "edit-profile-link",
            "/me#settings-link" => "settings-link",
            "/me#saved-profile-link" => "saved-profile-link",
            "/settings#profile-privacy-link" => "profile-privacy-link",
            "/settings#account-management-link" => "account-management-link",
            "/settings/account#account-deletion-link" => "account-deletion-link",
            _ => "",
        };
        (heading, FocusScroll::Nearest)
    };
    let source = address();
    DESTINATION.with_borrow_mut(|p| {
        *p = Some(Locator {
            id: heading.into(),
            source: source.clone(),
            href: href.clone(),
            cursor: None,
        })
    });
    if preserve {
        let id = link.id();
        let cursor = link.closest("li").ok().flatten().and_then(|li| {
            if id.starts_with("rel-person-") {
                li.get_attribute("data-rel-cursor")
            } else if id.starts_with("search-author-") {
                li.get_attribute("data-author-cursor")
            } else {
                None
            }
        });
        let _ = put(
            PROFILE,
            &Locator {
                id,
                source,
                href: href.clone(),
                cursor,
            },
        );
    }
    if !heading.is_empty() {
        start(FocusRequest {
            expected: href,
            id: heading.into(),
            entry: None,
            fallback: if heading == "saved-profile-link" {
                "saved-preview-heading".into()
            } else {
                String::new()
            },
            source: Some(link.into()),
            scroll,
        });
    }
}

struct Listener {
    target: EventTarget,
    name: &'static str,
    capture: bool,
    callback: Closure<dyn Fn(Event)>,
}
impl Listener {
    fn new(
        target: &EventTarget,
        name: &'static str,
        capture: bool,
        handle: impl Fn(Event) + 'static,
    ) -> Self {
        let callback = Closure::new(handle);
        let _ = target.add_event_listener_with_callback_and_bool(
            name,
            callback.as_ref().unchecked_ref(),
            capture,
        );
        Self {
            target: target.clone(),
            name,
            capture,
            callback,
        }
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback_and_bool(
            self.name,
            self.callback.as_ref().unchecked_ref(),
            self.capture,
        );
    }
}

pub(crate) fn mount_profile_navigation() {
    use std::rc::Rc;
    let parked = Rc::new(Cell::new(false));
    let reloading = Rc::new(Cell::new(false));
    let alias = window()
        .session_storage()
        .ok()
        .flatten()
        .and_then(|s| {
            let item = s.get_item(ALIAS).ok().flatten();
            let _ = s.remove_item(ALIAS);
            serde_json::from_str::<AliasFocus>(&item?).ok()
        })
        .filter(|a| a.address == address() && a.expires >= js_sys::Date::now());
    let alias_entry = alias.is_some();
    let legacy_entry = address() == LEGACY_PRIVACY_HREF;
    let history_entry = window().performance().is_some_and(|p| {
        Reflect::get(&p.get_entries_by_type("navigation").get(0), &"type".into())
            .ok()
            .and_then(|t| t.as_string())
            .as_deref()
            == Some("back_forward")
    });
    let resume = {
        let parked = parked.clone();
        move |ev: Event| {
            if ev.type_() == "popstate" {
                DESTINATION.with_borrow_mut(|p| *p = None);
            }
            if ev.type_() == "pageshow"
                && !ev
                    .dyn_ref::<web_sys::PageTransitionEvent>()
                    .is_some_and(|e| e.persisted())
                && (alias_entry || legacy_entry)
            {
                return;
            }
            if parked.get() {
                if !reloading.replace(true) {
                    reload();
                }
            } else {
                restore(ev.type_() == "popstate" || history_entry);
            }
        }
    };
    let doc: EventTarget = document().into();
    let win: EventTarget = window().into();
    let listeners = vec![
        Listener::new(&doc, "click", false, click),
        Listener::new(&doc, "pointerdown", true, |_| cancel()),
        Listener::new(&doc, "keydown", true, |_| cancel()),
        Listener::new(&doc, "wheel", true, |_| cancel_settings_focus()),
        Listener::new(&doc, "touchmove", true, |_| cancel_settings_focus()),
        Listener::new(&doc, "focusin", true, |ev| {
            if !SETTING_FOCUS.get()
                && ev
                    .target()
                    .and_then(|t| t.dyn_into::<Element>().ok())
                    .is_some_and(|node| node.id() != "noi-dung" && node.tag_name() != "BODY")
            {
                cancel();
            }
        }),
        Listener::new(&win, "pagehide", false, move |ev| {
            let path = window().location().pathname().unwrap_or_default();
            if ev
                .dyn_ref::<web_sys::PageTransitionEvent>()
                .is_some_and(|e| e.persisted())
                && (matches!(
                    path.strip_suffix('/').unwrap_or(&path),
                    "" | crate::routes::ME_PATH
                        | crate::routes::ME_SAVED_PATH
                        | EDIT_PATH
                        | crate::routes::SETTINGS_PATH
                        | crate::routes::SETTINGS_ACCOUNT_PATH
                        | crate::routes::SETTINGS_ACCOUNT_DELETE_PATH
                        | PRIVACY_PATH
                ) || [
                    "/tags/",
                    "/collections/",
                    "/w/",
                    "/the/",
                    "/tac-pham/",
                    "/@",
                ]
                .iter()
                .any(|p| path.starts_with(p)))
            {
                cancel();
                parked.set(true);
                hide_main();
            }
        }),
        Listener::new(&win, "popstate", false, resume.clone()),
        Listener::new(&win, "pageshow", false, resume),
    ];
    let callback = Closure::<dyn Fn()>::new(schedule);
    let observer = MutationObserver::new(callback.as_ref().unchecked_ref()).ok();
    if let Some(obs) = observer.as_ref()
        && let Some(main) = document().get_element_by_id("noi-dung")
    {
        let opts = web_sys::MutationObserverInit::new();
        opts.set_child_list(true);
        opts.set_subtree(true);
        opts.set_attributes(true);
        opts.set_attribute_filter(&js_sys::Array::of1(&"href".into()));
        let _ = obs.observe_with_options(&main, &opts);
    }
    let lifetime = send_wrapper::SendWrapper::new((listeners, observer, callback));
    on_cleanup(move || {
        let (_listeners, observer, _callback) = lifetime.take();
        if let Some(o) = observer {
            o.disconnect();
        }
        cancel();
        DESTINATION.with_borrow_mut(|p| *p = None);
    });
    if let Some(a) = alias {
        start(FocusRequest {
            expected: a.address,
            id: a.heading,
            entry: None,
            fallback: String::new(),
            source: None,
            scroll: FocusScroll::Nearest,
        });
    }
    if field(RECHECK).and_then(|v| v.as_string()).as_deref() == Some(&address()) {
        let _ = replace(RECHECK, None);
        restore(true);
    } else if history_entry {
        restore(true);
    } else if legacy_entry {
        start(FocusRequest {
            expected: LEGACY_PRIVACY_HREF.into(),
            id: "quyen-rieng-tu".into(),
            entry: None,
            fallback: String::new(),
            source: None,
            scroll: FocusScroll::Anchor,
        });
    }
}
