//! Moderation & AI queues, work cases, post-review unpublish/hide/restore, proactive
//! corrections, revision-scoped history and work appeals (`/moderation/*`).
//!
//! All reads and writes go through the App's Staff entrance (`/api/v1/staff/moderation/*`).

pub mod appeal_page;
pub mod comment_page;
pub mod hub_page;
pub mod shared;
mod snapshot;
pub mod state;
pub mod work_case_page;
pub mod work_page;

use leptos::prelude::*;

pub use appeal_page::AppealPage;
pub use comment_page::CommentPage;
pub use hub_page::ModerationHubPage;
pub use work_case_page::WorkCasePage;
pub use work_page::WorkPage;

use crate::api;
use crate::members::{browser_back, read_window_scroll_y};
use crate::session::AdminSession;
use state::{QueuePageData, QueueReadTicket, QueueTab, QueueTabState, ReadOutcome};

#[derive(Clone, Copy)]
pub struct ModerationStore {
    pub session: AdminSession,
    pub active_tab: RwSignal<QueueTab>,
    pub filter_text: RwSignal<String>,
    pub work_filter: RwSignal<api::WorkQueueFilter>,
    pub works: RwSignal<QueueTabState<api::CaseSummary>>,
    pub comments: RwSignal<QueueTabState<api::CommentQueueEntry>>,
    pub appeals: RwSignal<QueueTabState<api::Appeal>>,
    pub comment_cache: RwSignal<Option<api::CommentQueueEntry>>,
    pub return_restore: RwSignal<bool>,
}

impl ModerationStore {
    pub fn provide() -> Self {
        let store = Self {
            session: AdminSession::get(),
            active_tab: RwSignal::new(QueueTab::Works),
            filter_text: RwSignal::new(String::new()),
            work_filter: RwSignal::new(api::WorkQueueFilter::default()),
            works: RwSignal::new(QueueTabState::default()),
            comments: RwSignal::new(QueueTabState::default()),
            appeals: RwSignal::new(QueueTabState::default()),
            comment_cache: RwSignal::new(None),
            return_restore: RwSignal::new(false),
        };
        provide_context(store);
        store
    }

    pub fn get() -> Self {
        expect_context::<Self>()
    }

    pub fn toggle_work_level(self, level: api::WorkLevelFilter) {
        self.work_filter.update(|f| f.toggle_level(level));
        self.refresh_tab(QueueTab::Works);
    }

    pub fn toggle_work_bot(self) {
        self.work_filter.update(|f| f.toggle_bot());
        self.refresh_tab(QueueTab::Works);
    }

    pub fn clear_work_filters(self) {
        self.work_filter.set(api::WorkQueueFilter::default());
        self.refresh_tab(QueueTab::Works);
    }

    pub fn select_tab(self, tab: QueueTab) {
        self.active_tab.set(tab);
        self.ensure_tab_loaded(tab);
    }

    pub fn ensure_tab_loaded(self, tab: QueueTab) {
        let should_load = match tab {
            QueueTab::Works => self.works.with_untracked(|q| !q.loaded() && !q.reading()),
            QueueTab::Comments => self
                .comments
                .with_untracked(|q| !q.loaded() && !q.reading()),
            QueueTab::Appeals => self.appeals.with_untracked(|q| !q.loaded() && !q.reading()),
        };
        if should_load {
            self.refresh_tab(tab);
        }
    }

    pub fn refresh_tab(self, tab: QueueTab) {
        match tab {
            QueueTab::Works => {
                let mut ticket = None;
                self.works.update(|q| ticket = Some(q.begin_refresh()));
                if let Some(t) = ticket {
                    self.dispatch_works(t);
                }
            }
            QueueTab::Comments => {
                let mut ticket = None;
                self.comments.update(|q| ticket = Some(q.begin_refresh()));
                if let Some(t) = ticket {
                    self.dispatch_comments(t);
                }
            }
            QueueTab::Appeals => {
                let mut ticket = None;
                self.appeals.update(|q| ticket = Some(q.begin_refresh()));
                if let Some(t) = ticket {
                    self.dispatch_appeals(t);
                }
            }
        }
    }

    pub fn refresh_active(self) {
        self.refresh_tab(self.active_tab.get_untracked());
    }

    pub fn load_more_active(self) {
        match self.active_tab.get_untracked() {
            QueueTab::Works => {
                let mut ticket = None;
                self.works.update(|q| ticket = q.begin_more());
                if let Some(t) = ticket {
                    self.dispatch_works(t);
                }
            }
            QueueTab::Comments => {
                let mut ticket = None;
                self.comments.update(|q| ticket = q.begin_more());
                if let Some(t) = ticket {
                    self.dispatch_comments(t);
                }
            }
            QueueTab::Appeals => {
                let mut ticket = None;
                self.appeals.update(|q| ticket = q.begin_more());
                if let Some(t) = ticket {
                    self.dispatch_appeals(t);
                }
            }
        }
    }

    pub fn retry_active(self) {
        match self.active_tab.get_untracked() {
            QueueTab::Works => {
                let mut ticket = None;
                self.works.update(|q| ticket = q.retry());
                if let Some(t) = ticket {
                    self.dispatch_works(t);
                }
            }
            QueueTab::Comments => {
                let mut ticket = None;
                self.comments.update(|q| ticket = q.retry());
                if let Some(t) = ticket {
                    self.dispatch_comments(t);
                }
            }
            QueueTab::Appeals => {
                let mut ticket = None;
                self.appeals.update(|q| ticket = q.retry());
                if let Some(t) = ticket {
                    self.dispatch_appeals(t);
                }
            }
        }
    }

    fn dispatch_works(self, ticket: QueueReadTicket) {
        let Some(scope) = self.session.scope() else {
            return;
        };
        let work_filter = self.work_filter.get_untracked();
        leptos::task::spawn_local(async move {
            let reply =
                api::list_work_cases_page(ticket.cursor.as_deref(), Some(25), work_filter).await;
            if self.works.is_disposed() || self.session.scope().as_ref() != Some(&scope) {
                return;
            }
            if let Err(ref err) = reply
                && err.ends_session()
            {
                self.session.refused(err);
                return;
            }
            let mapped = reply.map(|page| QueuePageData {
                items: page.items,
                next_cursor: page.next_cursor,
                authority_key: Some(page.authority_key),
                pending_total: None,
            });
            let mut outcome = ReadOutcome::Stale;
            self.works.update(|q| {
                outcome = q.complete_page(&ticket, mapped, |c| &c.id);
            });
            let _ = outcome;
        });
    }

    fn dispatch_comments(self, ticket: QueueReadTicket) {
        let Some(scope) = self.session.scope() else {
            return;
        };
        leptos::task::spawn_local(async move {
            let reply = api::list_comment_queue(ticket.cursor.as_deref(), Some(25)).await;
            if self.comments.is_disposed() || self.session.scope().as_ref() != Some(&scope) {
                return;
            }
            if let Err(ref err) = reply
                && err.ends_session()
            {
                self.session.refused(err);
                return;
            }
            let mapped = reply.map(|page| QueuePageData {
                items: page.items,
                next_cursor: page.next_cursor,
                authority_key: None,
                pending_total: Some(page.pending_total),
            });
            let mut outcome = ReadOutcome::Stale;
            self.comments.update(|q| {
                outcome = q.complete_page(&ticket, mapped, |c| &c.comment_id);
            });
            let _ = outcome;
        });
    }

    fn dispatch_appeals(self, ticket: QueueReadTicket) {
        let Some(scope) = self.session.scope() else {
            return;
        };
        leptos::task::spawn_local(async move {
            let reply = api::list_appeals_page(ticket.cursor.as_deref(), Some(25)).await;
            if self.appeals.is_disposed() || self.session.scope().as_ref() != Some(&scope) {
                return;
            }
            if let Err(ref err) = reply
                && err.ends_session()
            {
                self.session.refused(err);
                return;
            }
            let mapped = reply.map(|page| QueuePageData {
                items: page.items,
                next_cursor: page.next_cursor,
                authority_key: Some(page.authority_key),
                pending_total: None,
            });
            let mut outcome = ReadOutcome::Stale;
            self.appeals.update(|q| {
                outcome = q.complete_page(&ticket, mapped, |a| &a.id);
            });
            let _ = outcome;
        });
    }

    pub fn record_open_case(self, case_id: &str) {
        let scroll_y = read_window_scroll_y();
        self.works.update(|q| {
            q.scroll_y = scroll_y;
            q.focus = Some(format!("mod-item-case-{case_id}"));
        });
        self.return_restore.set(true);
    }

    pub fn record_open_comment(self, entry: &api::CommentQueueEntry) {
        let scroll_y = read_window_scroll_y();
        self.comments.update(|q| {
            q.scroll_y = scroll_y;
            q.focus = Some(format!("mod-item-comment-{}", entry.comment_id));
        });
        self.comment_cache.set(Some(entry.clone()));
        self.return_restore.set(true);
    }

    pub fn record_open_appeal(self, appeal_id: &str) {
        let scroll_y = read_window_scroll_y();
        self.appeals.update(|q| {
            q.scroll_y = scroll_y;
            q.focus = Some(format!("mod-item-appeal-{appeal_id}"));
        });
        self.return_restore.set(true);
    }

    pub fn cached_comment(self, comment_id: &str) -> Option<api::CommentQueueEntry> {
        self.comment_cache.with_untracked(|cache| {
            cache
                .as_ref()
                .filter(|c| c.comment_id == comment_id)
                .cloned()
        })
    }

    pub fn evict_comment(self, comment_id: &str) {
        self.comments
            .update(|q| q.remove_by_key(comment_id, |c| &c.comment_id));
        self.comment_cache.update(|cache| {
            if cache.as_ref().is_some_and(|c| c.comment_id == comment_id) {
                *cache = None;
            }
        });
    }

    pub fn evict_case(self, case_id: &str) {
        self.works.update(|q| q.remove_by_key(case_id, |c| &c.id));
    }

    pub fn evict_appeal(self, appeal_id: &str) {
        self.appeals
            .update(|q| q.remove_by_key(appeal_id, |a| &a.id));
    }

    pub fn consume_return_restore(self) -> Option<(f64, Option<String>)> {
        if !self.return_restore.get_untracked() {
            return None;
        }
        self.return_restore.set(false);
        let ctx = match self.active_tab.get_untracked() {
            QueueTab::Works => self.works.with_untracked(|q| (q.scroll_y, q.focus.clone())),
            QueueTab::Comments => self
                .comments
                .with_untracked(|q| (q.scroll_y, q.focus.clone())),
            QueueTab::Appeals => self
                .appeals
                .with_untracked(|q| (q.scroll_y, q.focus.clone())),
        };
        Some(ctx)
    }

    pub fn clear_return_restore(self) {
        self.return_restore.set(false);
    }
}

pub fn back_to_queue_or(fallback: &str, navigate: &impl Fn(&str)) {
    if !browser_back() {
        navigate(fallback);
    }
}

/// Back link for moderation detail pages: returns to the originating escalated report when
/// `?from=` carries a valid internal report path (CHOICE-01); otherwise keeps “Kiểm duyệt & AI”.
#[component]
pub fn ModerationBackLink(
    id: &'static str,
    #[prop(into)] return_report: Signal<Option<String>>,
    #[prop(into)] on_queue_back: Callback<()>,
) -> impl IntoView {
    let fb_store = crate::feedback::FeedbackStore::get();
    let navigate = StoredValue::new_local(leptos_router::hooks::use_navigate());
    move || match return_report.get() {
        Some(report_path) => {
            let click_path = report_path.clone();
            view! {
                <vink_ui::BackLink
                    href=report_path
                    label="báo cáo"
                    show_destination=true
                    attr:id=id
                    on:click=move |ev: leptos::ev::MouseEvent| {
                        if ev.button() == 0
                            && !(ev.ctrl_key() || ev.meta_key() || ev.shift_key() || ev.alt_key())
                        {
                            ev.prevent_default();
                            if let Some(report_id) =
                                crate::feedback::state::report_id_from_return_path(&click_path)
                            {
                                fb_store.expect_return_to_conclusion(report_id);
                            }
                            navigate.with_value(|nav| nav(&click_path, Default::default()));
                        }
                    }
                />
            }
            .into_any()
        }
        None => view! {
            <crate::BackToList
                id=id
                href="/moderation"
                label="Kiểm duyệt & AI"
                on_back=on_queue_back
            />
        }
        .into_any(),
    }
}

/// Navigates back to the originating escalated report when `?from=` is valid, otherwise falls
/// back to the moderation queue.
pub fn navigate_back_from_moderation(
    return_report: Option<String>,
    fb_store: crate::feedback::FeedbackStore,
    navigate: &impl Fn(&str),
) {
    if let Some(report_path) = return_report {
        if let Some(report_id) = crate::feedback::state::report_id_from_return_path(&report_path) {
            fb_store.expect_return_to_conclusion(report_id);
        }
        navigate(&report_path);
    } else {
        back_to_queue_or("/moderation", navigate);
    }
}

pub fn restore_hub_scroll_and_focus(scroll_y: f64, focus_element_id: Option<String>) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        request_animation_frame(move || {
            if let Some(window) = web_sys::window() {
                window.scroll_to_with_x_and_y(0.0, scroll_y);
            }
            let target = focus_element_id
                .as_deref()
                .and_then(|id| document().get_element_by_id(id))
                .or_else(|| document().get_element_by_id("mod-heading"))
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
