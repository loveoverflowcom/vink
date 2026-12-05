//! Read state and navigation shared by the Audit list and event detail.

use leptos::prelude::*;

use super::audit_fixture::{AuditEvent, AuditFilters, Cursor};
use super::backend::{Op, Reply};
use super::history::Route;
use super::host::{
    AdminHost, FocusTarget, Gate, browser_back, push_browser_history, restore_scroll_and_focus_id,
    schedule_focus, scroll_to_top,
};

#[derive(Default)]
pub struct AuditState {
    pub draft: AuditFilters,
    applied: AuditFilters,
    pub events: Vec<AuditEvent>,
    pub next: Option<Cursor>,
    pub loaded: bool,
    pub failed: bool,
    pub reading: bool,
    pub scroll_top: i32,
    focus: Option<&'static str>,
    request_id: u64,
}

impl AuditState {
    pub fn clear(&mut self) {
        *self = Self {
            request_id: self.request_id + 1,
            ..Self::default()
        };
    }

    pub fn filtered(&self) -> bool {
        self.applied != AuditFilters::default()
    }
}

impl AdminHost {
    pub(super) fn ensure_audit_loaded(self) {
        if self
            .audit
            .with_untracked(|state| !state.loaded && !state.reading && !state.failed)
        {
            self.read_audit(None);
        }
    }

    pub fn apply_audit_filters(self) {
        if !self
            .audit
            .with_untracked(|state| state.draft.dates_ordered())
        {
            return;
        }
        self.audit.update(|state| {
            state.applied = state.draft.clone();
            state.events.clear();
            state.next = None;
            state.loaded = false;
            state.scroll_top = 0;
            state.focus = None;
        });
        self.read_audit(None);
    }

    pub fn clear_audit_filters(self) {
        self.audit
            .update(|state| state.draft = AuditFilters::default());
        self.apply_audit_filters();
    }

    pub fn more_audit(self) {
        if let Some(cursor) = self
            .audit
            .with_untracked(|state| state.next.filter(|_| !state.reading))
        {
            self.read_audit(Some(cursor));
        }
    }

    pub fn retry_audit(self) {
        let cursor = self.audit.with_untracked(|state| state.next);
        self.read_audit(cursor);
    }

    fn read_audit(self, cursor: Option<Cursor>) {
        if self.gate.get_untracked() != Gate::Active {
            return;
        }
        let mut request = None;
        self.audit.update(|state| {
            state.request_id += 1;
            state.failed = false;
            state.reading = true;
            request = Some((state.request_id, state.applied.clone()));
        });
        let Some((request_id, filters)) = request else {
            return;
        };
        let label = if cursor.is_some() {
            "tải thêm Nhật ký"
        } else {
            "đọc Nhật ký"
        };
        self.send(label, Op::Audit { filters, cursor }, move |reply| {
            if self.gate.get_untracked() != Gate::Active {
                return;
            }
            // A Staff refusal invalidates the shared session even if the filter has changed.
            if let Err(ref failure) = reply
                && self.handle_gate_failure(failure)
            {
                return;
            }
            self.audit.update(|state| {
                if request_id != state.request_id {
                    return;
                }
                state.reading = false;
                match reply.as_ref() {
                    Ok(Reply::Audit(page)) => {
                        state.events.extend(page.events.iter().copied());
                        state.next = page.next;
                        state.loaded = true;
                    }
                    _ => state.failed = true,
                }
            });
        });
    }

    pub fn open_audit(self) {
        self.push_audit_route(Route::Audit);
        self.ensure_audit_loaded();
        scroll_to_top("adm-main");
        schedule_focus(FocusTarget::Element("audit-heading"));
    }

    pub fn open_audit_event(self, id: &'static str) {
        self.record_list_scroll();
        self.audit.update(|state| state.focus = Some(id));
        self.push_audit_route(Route::AuditEvent(id));
        scroll_to_top("adm-main");
        schedule_focus(FocusTarget::Element("audit-event-heading"));
    }

    pub fn back_to_audit(self) {
        if self.audit_browser_back(&Route::Audit) {
            return;
        }
        self.push_audit_route(Route::Audit);
        self.restore_audit_context();
    }

    pub fn back_to_system(self) {
        if self.audit_browser_back(&Route::System) {
            return;
        }
        self.push_audit_route(Route::System);
        self.focus_audit_entry();
    }

    pub(super) fn restore_audit_context(self) {
        self.ensure_audit_loaded();
        let (top, focus) = self
            .audit
            .with_untracked(|state| (state.scroll_top, state.focus));
        restore_scroll_and_focus_id(
            "adm-main",
            top,
            focus.map(|id| format!("audit-item-{id}")),
            "audit-heading",
        );
    }

    pub(super) fn focus_audit_entry(self) {
        // Focus the entry after the System page mounts and place it in view on narrow frames.
        restore_scroll_and_focus_id(
            "adm-main",
            self.audit_entry_scroll.get_untracked(),
            Some("system-audit-open".into()),
            "system-heading",
        );
    }

    fn audit_browser_back(self, route: &Route) -> bool {
        self.history
            .with_untracked(|h| h.previous_route() == Some(route))
            && browser_back()
    }

    fn push_audit_route(self, route: Route) {
        let mut index = None;
        self.history.update(|h| {
            if h.push(route) {
                index = Some(h.index());
            }
        });
        if let Some(index) = index {
            push_browser_history(index);
        }
    }
}
