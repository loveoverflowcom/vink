//! Hệ thống (`/system`, `/system/audit-log`, #882; `/system/analytics`, #1030): the Staff
//! session, the operational facts the App lets an Admin see (`GET /staff/system/status`), the
//! cross-case audit (`GET /staff/system/audit`) and the site-wide figures of Thống kê
//! (`GET /staff/analytics/overview`). Plus [`AutomationPanel`], which `/moderation` shows.
//!
//! The audit store lives inside the signed-in shell, so ending the session, losing the seat or
//! a session change drops every loaded row with it. Audit rows hold identifiers, kinds and
//! results only: the App sends no free text, and nothing here is logged.

pub mod analytics;
pub mod analytics_page;
pub mod audit_page;
pub mod automation;
mod people_picker;
pub mod state;
pub mod status_page;

use leptos::prelude::*;

pub use analytics_page::AnalyticsPage;
pub use audit_page::AuditLogPage;
pub use automation::{
    AutomationDesk, AutomationDialog, AutomationNotice, AutomationPanel, PausedBanner,
};
pub use status_page::SystemPage;

use crate::api;
use crate::moderation::state::{QueuePageData, QueueReadTicket, QueueTabState};
use crate::session::AdminSession;
use state::{AuditFilter, AuditQuery, AuditRow, audit_rows};

#[derive(Clone, Copy)]
pub struct AuditStore {
    pub session: AdminSession,
    /// What the Admin is typing.
    pub draft: RwSignal<AuditFilter>,
    /// The filter of the loaded pages. Every page of one list uses it.
    pub applied: RwSignal<AuditQuery>,
    pub applied_filter: RwSignal<AuditFilter>,
    pub list: RwSignal<QueueTabState<AuditRow>>,
}

impl AuditStore {
    pub fn provide() -> Self {
        let store = Self {
            session: AdminSession::get(),
            draft: RwSignal::new(AuditFilter::default()),
            applied: RwSignal::new(AuditQuery::default()),
            applied_filter: RwSignal::new(AuditFilter::default()),
            list: RwSignal::new(QueueTabState::default()),
        };
        provide_context(store);
        store
    }

    pub fn get() -> Self {
        expect_context::<Self>()
    }

    pub fn ensure_loaded(self) {
        if self.list.with_untracked(|l| !l.loaded() && !l.reading()) {
            self.refresh();
        }
    }

    /// Applies a validated filter from the first page; the old cursor is dropped.
    pub fn apply(self, filter: AuditFilter, query: AuditQuery) {
        self.applied_filter.set(filter);
        self.applied.set(query);
        self.refresh();
    }

    pub fn refresh(self) {
        let mut ticket = None;
        self.list.update(|l| ticket = Some(l.begin_refresh()));
        if let Some(ticket) = ticket {
            self.dispatch(ticket);
        }
    }

    pub fn load_more(self) {
        let mut ticket = None;
        self.list.update(|l| ticket = l.begin_more());
        if let Some(ticket) = ticket {
            self.dispatch(ticket);
        }
    }

    pub fn retry(self) {
        let mut ticket = None;
        self.list.update(|l| ticket = l.retry());
        if let Some(ticket) = ticket {
            self.dispatch(ticket);
        }
    }

    fn dispatch(self, ticket: QueueReadTicket) {
        let Some(scope) = self.session.scope() else {
            return;
        };
        let path = self
            .applied
            .with_untracked(|q| q.path_query(ticket.cursor.as_deref()));
        let list = self.list;
        leptos::task::spawn_local(async move {
            let reply = api::list_system_audit(&path).await;
            if list.is_disposed() || self.session.scope().as_ref() != Some(&scope) {
                return;
            }
            if let Err(ref err) = reply
                && err.ends_session()
            {
                self.session.refused(err);
                return;
            }
            list.update(|l| {
                let offset = l.items.len();
                let mapped = reply.map(|page| QueuePageData {
                    items: audit_rows(offset, page.items),
                    next_cursor: page.next_cursor,
                    authority_key: None,
                    pending_total: None,
                });
                l.complete_page(&ticket, mapped, |row| &row.key);
            });
        });
    }
}
