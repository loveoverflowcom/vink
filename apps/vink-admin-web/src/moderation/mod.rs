//! Moderation & AI queues, work cases, post-review unpublish/hide/restore, proactive
//! corrections, revision-scoped history and work appeals (`/moderation/*`).
//!
//! All reads and writes go through the App's Staff entrance (`/api/v1/staff/moderation/*`).

pub mod appeal_page;
pub mod comment_page;
pub mod hub_page;
mod queue_row;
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
use crate::page_nav::{BackToList, browser_back, read_window_scroll_y};
use crate::queue::{PageRead, QueuePageData, QueueTabState, ReadIntent};
use crate::report_return::ReportReturn;
use crate::session::AdminSession;
use state::QueueTab;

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
        self.read(tab, ReadIntent::Refresh);
    }

    pub fn refresh_active(self) {
        self.refresh_tab(self.active_tab.get_untracked());
    }

    pub fn load_more_active(self) {
        self.read(self.active_tab.get_untracked(), ReadIntent::More);
    }

    pub fn retry_active(self) {
        self.read(self.active_tab.get_untracked(), ReadIntent::Retry);
    }

    fn read(self, tab: QueueTab, intent: ReadIntent) {
        match tab {
            QueueTab::Works => self.read_works(intent),
            QueueTab::Comments => self.read_comments(intent),
            QueueTab::Appeals => self.read_appeals(intent),
        }
    }

    fn read_works(self, intent: ReadIntent) {
        let Some(read) = PageRead::start(self.session, self.works, intent) else {
            return;
        };
        let work_filter = self.work_filter.get_untracked();
        leptos::task::spawn_local(async move {
            let reply = api::list_work_cases_page(read.cursor(), Some(25), work_filter).await;
            let mapped = reply.map(|page| QueuePageData {
                items: page.items,
                next_cursor: page.next_cursor,
                authority_key: Some(page.authority_key),
                pending_total: None,
            });
            read.commit(mapped, |c| &c.id);
        });
    }

    fn read_comments(self, intent: ReadIntent) {
        let Some(read) = PageRead::start(self.session, self.comments, intent) else {
            return;
        };
        leptos::task::spawn_local(async move {
            let reply = api::list_comment_queue(read.cursor(), Some(25)).await;
            let mapped = reply.map(|page| QueuePageData {
                items: page.items,
                next_cursor: page.next_cursor,
                authority_key: None,
                pending_total: Some(page.pending_total),
            });
            read.commit(mapped, |c| &c.comment_id);
        });
    }

    fn read_appeals(self, intent: ReadIntent) {
        let Some(read) = PageRead::start(self.session, self.appeals, intent) else {
            return;
        };
        leptos::task::spawn_local(async move {
            let reply = api::list_appeals_page(read.cursor(), Some(25)).await;
            let mapped = reply.map(|page| QueuePageData {
                items: page.items,
                next_cursor: page.next_cursor,
                authority_key: Some(page.authority_key),
                pending_total: None,
            });
            read.commit(mapped, |a| &a.id);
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

/// Back to the report this page was opened from, else to the queue.
#[component]
fn ModerationBackLink(
    id: &'static str,
    return_report: Memo<Option<String>>,
    #[prop(into)] on_back: Callback<()>,
) -> impl IntoView {
    move || {
        let report = return_report.get();
        let from_report = report.is_some();
        view! {
            <BackToList
                id
                href=report.unwrap_or_else(|| "/moderation".into())
                label=if from_report { "báo cáo" } else { "Kiểm duyệt & AI" }
                show_destination=from_report
                on_back
            />
        }
    }
}

/// Navigates back to the originating escalated report when `?from=` is valid, otherwise falls
/// back to the moderation queue.
fn navigate_back_from_moderation(
    return_report: Option<String>,
    returning: ReportReturn,
    queue: ModerationStore,
    navigate: &impl Fn(&str),
) {
    if let Some(report) = return_report {
        returning.expect(&report);
        navigate(&report);
    } else if queue.return_restore.get_untracked() {
        back_to_queue_or("/moderation", navigate);
    } else {
        navigate("/moderation");
    }
}
