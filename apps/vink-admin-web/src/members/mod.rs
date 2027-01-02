//! Members directory, Moderator appointment and Admin seat administration (`/members`).
//!
//! All data comes from the App's Staff entrance (`/api/v1/staff/*`). The browser decides nothing:
//! `MembersStore` only holds the current session-scoped read projection, routes intents, and fences
//! stale or cross-session responses.

pub mod last_seat_page;
pub mod list_page;
mod option_row;
pub mod profile_page;
pub mod state;

use leptos::prelude::*;

pub use last_seat_page::LastSeatPage;
pub use list_page::MembersPage;
pub use profile_page::ProfilePage;

use crate::api;
use crate::page_nav::read_window_scroll_y;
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
            self.list.update(|list| list.abandon(&ticket));
            return;
        };
        leptos::task::spawn_local(async move {
            let reply = api::list_members(&ticket.scope, ticket.cursor.as_deref(), None).await;
            if self.list.is_disposed() {
                return;
            }
            if self.session.scope().as_ref() != Some(&scope) {
                self.list.update(|list| list.abandon(&ticket));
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
            .with_untracked(|list| (list.scroll_y, list.focus.as_deref().map(list_page::row_id)));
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
}
