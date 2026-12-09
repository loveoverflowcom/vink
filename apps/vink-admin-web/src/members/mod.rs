//! Members directory, Moderator appointment and Admin seat administration (`/thanh-vien`).
//!
//! All data comes from the App's Staff entrance (`/api/v1/staff/*`). The browser decides nothing:
//! `MembersStore` only holds the current session-scoped read projection, routes intents, and fences
//! stale or cross-session responses.

pub mod last_seat_page;
pub mod list_page;
pub mod profile_page;
pub mod state;

use leptos::prelude::*;

pub use last_seat_page::LastSeatPage;
pub use list_page::MembersPage;
pub use profile_page::ProfilePage;

use crate::api;
use crate::session::AdminSession;
use state::{FlowOwner, ListState, ReadTicket};

#[derive(Clone, Copy)]
pub struct MembersStore {
    pub session: AdminSession,
    pub list: RwSignal<ListState>,
    pub seats: RwSignal<Option<Vec<api::AdminSeat>>>,
    pub groups: RwSignal<Vec<api::ModerationGroup>>,
    pub profile_cache: RwSignal<Option<api::Member>>,
    pub flow: RwSignal<FlowOwner>,
    pub return_restore: RwSignal<bool>,
    pub can_history_back: RwSignal<bool>,
}

impl MembersStore {
    pub fn provide() -> Self {
        let store = Self {
            session: AdminSession::get(),
            list: RwSignal::new(ListState::default()),
            seats: RwSignal::new(None),
            groups: RwSignal::new(Vec::new()),
            profile_cache: RwSignal::new(None),
            flow: RwSignal::new(FlowOwner::default()),
            return_restore: RwSignal::new(false),
            can_history_back: RwSignal::new(false),
        };
        provide_context(store);
        store
    }

    pub fn get() -> Self {
        expect_context::<Self>()
    }

    pub fn search(self, query: &str) {
        let mut ticket = None;
        self.list.update(|list| {
            ticket = list.begin_search(query);
        });
        if let Some(ticket) = ticket {
            self.dispatch_list_read(ticket);
        }
    }

    pub fn load_more(self) {
        let mut ticket = None;
        self.list.update(|list| {
            ticket = list.begin_more();
        });
        if let Some(ticket) = ticket {
            self.dispatch_list_read(ticket);
        }
    }

    pub fn retry_list(self) {
        let mut ticket = None;
        self.list.update(|list| {
            ticket = list.retry();
        });
        if let Some(ticket) = ticket {
            self.dispatch_list_read(ticket);
        }
    }

    fn dispatch_list_read(self, ticket: ReadTicket) {
        let Some(scope) = self.session.scope() else {
            return;
        };
        leptos::task::spawn_local(async move {
            let reply = api::list_members(&ticket.scope, ticket.cursor.as_deref(), None).await;
            if self.list.is_disposed() || self.session.scope().as_ref() != Some(&scope) {
                return;
            }
            let ended = reply
                .as_ref()
                .err()
                .filter(|err| err.ends_session())
                .cloned();
            // Commit first: a refusal drops the loaded rows before the session gate changes. A
            // superseded answer commits nothing, but its 401/403 still reaches the session owner.
            self.list.try_update(|list| list.complete(&ticket, reply));
            if let Some(err) = ended {
                self.session.refused(&err);
            }
        });
    }

    pub fn ensure_groups(self) {
        if !self.groups.with_untracked(Vec::is_empty) {
            return;
        }
        let Some(scope) = self.session.scope() else {
            return;
        };
        leptos::task::spawn_local(async move {
            let reply = api::list_moderation_groups().await;
            if self.groups.is_disposed() || self.session.scope().as_ref() != Some(&scope) {
                return;
            }
            match reply {
                Ok(groups) => self.groups.set(groups),
                Err(err) if err.ends_session() => self.session.refused(&err),
                Err(_) => {}
            }
        });
    }

    pub fn group_name(self, group_id: &str) -> String {
        self.groups.with(|groups| {
            groups
                .iter()
                .find(|g| g.group_id == group_id)
                .map(|g| g.name.clone())
                .unwrap_or_else(|| group_id.to_owned())
        })
    }

    pub fn record_open_profile(self, member: &api::Member) {
        let scroll_y = read_window_scroll_y();
        self.list.update(|list| {
            list.scroll_y = scroll_y;
            list.focus = Some(member.principal_id.clone());
        });
        self.profile_cache.set(Some(member.clone()));
        self.return_restore.set(true);
        self.can_history_back.set(true);
    }

    pub fn mark_entered_subpage(self) {
        self.can_history_back.set(false);
    }

    pub fn consume_return_restore(self) -> Option<(f64, Option<String>)> {
        if !self.return_restore.get_untracked() {
            return None;
        }
        self.return_restore.set(false);
        self.can_history_back.set(false);
        let ctx = self
            .list
            .with_untracked(|list| (list.scroll_y, list.focus.clone()));
        Some(ctx)
    }

    pub fn clear_return_restore(self) {
        self.return_restore.set(false);
        self.can_history_back.set(false);
    }

    pub fn close_last_seat_flow(self) {
        self.flow.update(FlowOwner::close);
    }

    pub fn sync_member(self, member: &api::Member) {
        self.list.update(|list| list.patch(member));
        self.profile_cache.set(Some(member.clone()));
    }

    pub fn hint_for(self, principal_id: &str) -> Option<String> {
        let cached = self.profile_cache.with_untracked(|cache| {
            cache
                .as_ref()
                .filter(|m| m.principal_id == principal_id)
                .cloned()
        });
        let found = cached.or_else(|| {
            self.list.with_untracked(|list| {
                list.items()
                    .iter()
                    .find(|m| m.principal_id == principal_id)
                    .cloned()
            })
        })?;
        member_hint(&found)
    }
}

pub fn member_hint(member: &api::Member) -> Option<String> {
    if let Some(handle) = member.handle.as_deref().filter(|h| !h.is_empty()) {
        return Some(format!("@{handle}"));
    }
    let name = member.display_name.trim();
    if !name.is_empty() && !name.contains('@') {
        Some(name.to_owned())
    } else {
        None
    }
}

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

pub fn restore_members_scroll_and_focus(scroll_y: f64, focus_principal_id: Option<String>) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        request_animation_frame(move || {
            if let Some(window) = web_sys::window() {
                window.scroll_to_with_x_and_y(0.0, scroll_y);
            }
            let target_id = focus_principal_id.map(|pid| format!("member-link-{pid}"));
            let target = target_id
                .as_deref()
                .and_then(|id| document().get_element_by_id(id))
                .or_else(|| document().get_element_by_id("members-heading"))
                .or_else(|| document().get_element_by_id("main"));
            if let Some(html) = target.and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok()) {
                let options = web_sys::FocusOptions::new();
                options.set_prevent_scroll(true);
                let _ = html.focus_with_options(&options);
            }
            if let Some(window) = web_sys::window() {
                window.scroll_to_with_x_and_y(0.0, scroll_y);
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (scroll_y, focus_principal_id);
}

pub fn scroll_window_to_top() {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        window.scroll_to_with_x_and_y(0.0, 0.0);
    }
}

pub fn member_initials(display_name: &str) -> String {
    let words: Vec<&str> = display_name
        .split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .collect();
    let first_char = |word: &str| {
        word.chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().collect::<String>())
    };
    match (words.first(), words.last()) {
        (Some(first), Some(last)) if words.len() > 1 => {
            let mut out = first_char(first).unwrap_or_default();
            if let Some(ch) = first_char(last) {
                out.push_str(&ch);
            }
            if out.is_empty() { "?".into() } else { out }
        }
        (Some(only), _) => first_char(only).unwrap_or_else(|| "?".into()),
        _ => "?".into(),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_initials_preserves_vietnamese_unicode_and_fallbacks() {
        assert_eq!(member_initials("Ánh Thư"), "ÁT");
        assert_eq!(member_initials("Đặng Hoàng Minh"), "ĐM");
        assert_eq!(member_initials("tuyết"), "T");
        assert_eq!(member_initials("   "), "?");
    }
}
