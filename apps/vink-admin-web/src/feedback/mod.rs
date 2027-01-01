//! Phản hồi (`/feedback/*`, #881): Staff feedback about accounts, privacy and technical
//! problems (`/api/v1/staff/feedback`) and content reports a Moderator escalated
//! (`/api/v1/staff/moderation/reports`). CHOICE-01: one tab per lane with that lane's own
//! cursor, without merging the two orders (A-16). The App decides every
//! read and resolution; this module shows its record and submits intents.
//!
//! The store lives inside the signed-in shell, so ending the session, losing the seat or a
//! session change drops every report (and the reporter's words) with it.

pub mod detail_page;
pub mod inbox_page;
pub mod state;

use leptos::prelude::*;

pub use detail_page::ReportDetailPage;
pub use inbox_page::FeedbackInboxPage;

use crate::api::{self, ReportLane, StaffReportSummary};
use crate::members::read_window_scroll_y;
use crate::moderation::state::{QueuePageData, QueueReadTicket, QueueTabState, ReadOutcome};
use crate::session::AdminSession;
use state::{InboxTab, StatusFilter, item_dom_id};

pub const PAGE_SIZE: u8 = 25;

#[derive(Clone, Copy)]
pub struct FeedbackStore {
    pub session: AdminSession,
    pub active_tab: RwSignal<InboxTab>,
    pub filter: RwSignal<StatusFilter>,
    // None until the App advertises server filtering on the unfiltered first page.
    server_filter: RwSignal<Option<StatusFilter>>,
    pub feedback: RwSignal<QueueTabState<StaffReportSummary>>,
    pub escalated: RwSignal<QueueTabState<StaffReportSummary>>,
    pub return_restore: RwSignal<bool>,
    pub focus_conclusion_for: RwSignal<Option<String>>,
}

impl FeedbackStore {
    pub fn provide() -> Self {
        let store = Self {
            session: AdminSession::get(),
            active_tab: RwSignal::new(InboxTab::default()),
            filter: RwSignal::new(StatusFilter::default()),
            server_filter: RwSignal::new(None),
            feedback: RwSignal::new(QueueTabState::default()),
            escalated: RwSignal::new(QueueTabState::default()),
            return_restore: RwSignal::new(false),
            focus_conclusion_for: RwSignal::new(None),
        };
        provide_context(store);
        store
    }

    pub fn get() -> Self {
        expect_context::<Self>()
    }

    pub fn queue(self, tab: InboxTab) -> RwSignal<QueueTabState<StaffReportSummary>> {
        match tab {
            InboxTab::Feedback => self.feedback,
            InboxTab::Escalated => self.escalated,
        }
    }

    pub fn select_tab(self, tab: InboxTab) {
        self.active_tab.set(tab);
        if tab == InboxTab::Feedback && self.filter.get_untracked() == StatusFilter::ContentChanged
        {
            self.filter.set(StatusFilter::All);
        }
        self.ensure_loaded(tab);
    }

    pub fn select_filter(self, filter: StatusFilter) {
        if self.filter.get_untracked() != filter {
            self.filter.set(filter);
            self.ensure_loaded(self.active_tab.get_untracked());
        }
    }

    pub fn filters_on_server(self) -> bool {
        self.active_tab.get() == InboxTab::Escalated && self.server_filter.get().is_some()
    }

    pub fn ensure_loaded(self, tab: InboxTab) {
        let changed = tab == InboxTab::Escalated
            && self
                .server_filter
                .get_untracked()
                .is_some_and(|f| f != self.filter.get_untracked());
        if changed
            || self
                .queue(tab)
                .with_untracked(|q| !q.loaded() && !q.reading())
        {
            self.refresh(tab);
        }
    }

    pub fn refresh(self, tab: InboxTab) {
        let mut ticket = None;
        self.queue(tab).update(|q| ticket = Some(q.begin_refresh()));
        if let Some(ticket) = ticket {
            self.dispatch(tab, ticket);
        }
    }

    pub fn refresh_active(self) {
        self.refresh(self.active_tab.get_untracked());
    }

    pub fn load_more_active(self) {
        let tab = self.active_tab.get_untracked();
        let mut ticket = None;
        self.queue(tab).update(|q| ticket = q.begin_more());
        if let Some(ticket) = ticket {
            self.dispatch(tab, ticket);
        }
    }

    /// Retries the failed read at the same cursor: the first page, or the next page after the
    /// rows already loaded (which stay).
    pub fn retry_active(self) {
        let tab = self.active_tab.get_untracked();
        let mut ticket = None;
        self.queue(tab).update(|q| ticket = q.retry());
        if let Some(ticket) = ticket {
            self.dispatch(tab, ticket);
        }
    }

    fn dispatch(self, tab: InboxTab, ticket: QueueReadTicket) {
        let Some(scope) = self.session.scope() else {
            return;
        };
        let queue = self.queue(tab);
        let server = tab == InboxTab::Escalated && self.server_filter.get_untracked().is_some();
        let filter = if server {
            let filter = self.filter.get_untracked();
            self.server_filter.set(Some(filter));
            filter
        } else {
            StatusFilter::All
        };
        leptos::task::spawn_local(async move {
            let status = (filter != StatusFilter::All).then(|| filter.key());
            let reply =
                api::list_staff_reports(tab.lane(), ticket.cursor.as_deref(), PAGE_SIZE, status)
                    .await;
            if queue.is_disposed() || self.session.scope().as_ref() != Some(&scope) {
                return;
            }
            if let Err(ref err) = reply
                && err.ends_session()
            {
                self.session.refused(err);
                return;
            }
            let supports_filter = reply.as_ref().ok().map(|page| page.supports_status_filter);
            let mapped = reply.map(|page| QueuePageData {
                items: page.items,
                next_cursor: page.next_cursor,
                authority_key: None,
                pending_total: None,
            });
            let outcome = queue.try_update(|q| q.complete_page(&ticket, mapped, |r| &r.report_id));
            if tab == InboxTab::Escalated
                && outcome == Some(ReadOutcome::Applied)
                && let Some(supported) = supports_filter
            {
                self.server_filter.set(supported.then_some(filter));
                // A chip can be selected before the capability response arrives.
                if supported
                    && self.active_tab.get_untracked() == tab
                    && self.filter.get_untracked() != filter
                {
                    self.refresh(tab);
                }
            }
        });
    }

    /// Remembers where the Admin was before opening a report so Back returns to the same
    /// tab, page and row.
    pub fn record_open(self, lane: ReportLane, report_id: &str) {
        let tab = InboxTab::from_lane(lane);
        let scroll_y = read_window_scroll_y();
        self.queue(tab).update(|q| {
            q.scroll_y = scroll_y;
            q.focus = Some(item_dom_id(report_id));
        });
        self.return_restore.set(true);
    }

    /// Patches a row in place with the server's new status and version (it keeps its place
    /// even if the status filter no longer matches).
    pub fn patch(self, lane: ReportLane, report_id: &str, status: &str, version: i64) {
        self.queue(InboxTab::from_lane(lane)).update(|q| {
            if let Some(item) = q.items.iter_mut().find(|r| r.report_id == report_id) {
                item.status = status.to_owned();
                item.version = version;
            }
        });
    }

    /// Replaces a row with a fresh server read.
    pub fn replace(self, lane: ReportLane, summary: &StaffReportSummary) {
        self.queue(InboxTab::from_lane(lane)).update(|q| {
            if let Some(item) = q
                .items
                .iter_mut()
                .find(|r| r.report_id == summary.report_id)
            {
                *item = summary.clone();
            }
        });
    }

    /// Drops a report the App no longer lets this session read (404).
    pub fn evict(self, lane: ReportLane, report_id: &str) {
        self.queue(InboxTab::from_lane(lane))
            .update(|q| q.remove_by_key(report_id, |r| &r.report_id));
    }

    pub fn consume_return_restore(self) -> Option<(f64, Option<String>)> {
        if !self.return_restore.get_untracked() {
            return None;
        }
        self.return_restore.set(false);
        Some(
            self.queue(self.active_tab.get_untracked())
                .with_untracked(|q| (q.scroll_y, q.focus.clone())),
        )
    }

    pub fn clear_return_restore(self) {
        self.return_restore.set(false);
    }

    pub fn expect_return_to_conclusion(self, report_id: &str) {
        self.focus_conclusion_for.set(Some(report_id.to_owned()));
    }

    pub fn is_returning_to_conclusion(self) -> bool {
        self.focus_conclusion_for.with_untracked(Option::is_some)
    }

    pub fn take_return_to_conclusion(self, report_id: &str) -> bool {
        let matched = self
            .focus_conclusion_for
            .with_untracked(|target| target.as_deref() == Some(report_id));
        if self.focus_conclusion_for.with_untracked(Option::is_some) {
            self.focus_conclusion_for.set(None);
        }
        matched
    }
}

/// Restores the inbox scroll position and focuses the row that was opened (or the heading).
pub fn restore_inbox_scroll_and_focus(scroll_y: f64, focus_element_id: Option<String>) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        request_animation_frame(move || {
            let target = focus_element_id
                .as_deref()
                .and_then(|id| document().get_element_by_id(id))
                .or_else(|| document().get_element_by_id("feedback-heading"))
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
    let _ = (scroll_y, focus_element_id);
}
