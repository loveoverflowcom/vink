//! Host state for the Vink Admin draft: owns the fixture backend, list read model, route history,
//! in-flight write gate, last-seat flow, re-authentication dialog and held-response queue.
//! Pages read reactive projections and submit intents here; nothing talks to the network.

use std::sync::Arc;

use leptos::prelude::*;
use vink_ui::Tone;

use super::audit_host::AuditState;
use super::backend::{Backend, Failure, Id, Member, Op, Plan, Reply};
use super::fb_fixture;
use super::fb_model::{FbDetailState, FbInFlight, FbQueueState};
use super::fixture::{RECENT_WINDOW, VIEWER_ID};
use super::flow::{Action, FlowOwner, InFlight};
use super::history::{Group, History, Route};
use super::list::{ListState, Outcome, ReadTicket};
use super::mod_model::{
    AppealDetailView, AutomationState, CommentDetailView, ModInFlight, ModOp, ModQueueFilter,
    ModQueueItem, ModQueueState, ModQueueTarget, ModReadOutcome, ModReadTicket, ModReply,
    ModWriteArea, ModWriteTicket, WorkDetailView,
};
use crate::components::log;

/// Whether the Staff session still admits the viewer to Vink Admin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Active,
    SessionExpired,
    PermissionLost,
}

/// A feedback banner scoped to one card (Moderator or Admin seat) on a member profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardNotice {
    pub tone: Tone,
    pub message: String,
    /// When a write's outcome is unknown (`Uncertain`), offer "Đọc lại hồ sơ", never replay.
    pub reconcile: bool,
}

/// One queued fixture response when "Giữ phản hồi" is enabled.
#[derive(Clone)]
pub struct HeldReply {
    pub id: u64,
    pub label: String,
    request: Op,
    plan: Plan,
    deliver: Arc<dyn Fn(Result<Reply, Failure>) + Send + Sync>,
}

/// Which element should receive focus after a user-initiated route transition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FocusTarget {
    Element(&'static str),
}

/// Scenario preset opened from `#admin/<scenario>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScenarioInit {
    pub sole_seat: bool,
    pub recent: bool,
    pub hold: bool,
    pub mod_paused: bool,
    pub initial_plan: Plan,
    pub initial_query: &'static str,
    pub start: StartView,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartView {
    Members,
    ViewerProfile,
    Moderation,
    ModWork(&'static str),
    ModAppeal(&'static str),
    ModComment(&'static str),
    Feedback,
    FeedbackDetail(&'static str),
    System,
    Audit,
}

impl ScenarioInit {
    pub fn for_scenario(scenario: &str) -> Self {
        match scenario {
            "loading" => Self {
                sole_seat: false,
                recent: true,
                hold: true,
                mod_paused: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::Members,
            },
            "no-results" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                initial_query: "không có thành viên nào",
                start: StartView::Members,
            },
            "error" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Disconnect,
                initial_query: "",
                start: StartView::Members,
            },
            "reauth" => Self {
                sole_seat: false,
                recent: false,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::Members,
            },
            "last-seat" => Self {
                sole_seat: true,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::ViewerProfile,
            },
            "session-expired" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::SessionExpired,
                initial_query: "",
                start: StartView::Members,
            },
            "permission-lost" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::PermissionLost,
                initial_query: "",
                start: StartView::Members,
            },
            "moderation" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::Moderation,
            },
            "moderation-paused" => Self {
                sole_seat: false,
                recent: false,
                hold: false,
                mod_paused: true,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::Moderation,
            },
            "moderation-work" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::ModWork("0192f400-0000-7000-8000-000000000010"),
            },
            "moderation-appeal" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::ModAppeal("0192f400-0000-7000-8000-000000000099"),
            },
            "moderation-comment" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::ModComment("0192f3a1-0000-7000-8000-000000000011"),
            },
            "feedback" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::Feedback,
            },
            "feedback-detail" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::FeedbackDetail(fb_fixture::ESCALATED_WORK_ID),
            },
            "feedback-empty" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::Feedback,
            },
            "feedback-error" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Disconnect,
                initial_query: "",
                start: StartView::Feedback,
            },
            "feedback-session-expired" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::SessionExpired,
                initial_query: "",
                start: StartView::Feedback,
            },
            "feedback-permission-lost" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::PermissionLost,
                initial_query: "",
                start: StartView::Feedback,
            },
            "audit" => Self {
                start: StartView::Audit,
                ..Self::for_scenario("system")
            },
            "system" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::System,
            },
            _ => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::Members,
            },
        }
    }
}

fn initial_route_for(init: &ScenarioInit) -> Route {
    match init.start {
        StartView::Members => Route::Members,
        StartView::ViewerProfile => Route::Profile(VIEWER_ID.into()),
        StartView::Moderation => Route::Moderation,
        StartView::ModWork(id) => Route::ModerationWork(id.into()),
        StartView::ModAppeal(id) => Route::ModerationAppeal(id.into()),
        StartView::ModComment(id) => Route::ModerationComment(id.into()),
        StartView::Feedback => Route::Feedback,
        StartView::FeedbackDetail(id) => Route::FeedbackDetail(id.into()),
        StartView::System => Route::System,
        StartView::Audit => Route::Audit,
    }
}

/// The fixture App for a scenario: `feedback-empty` starts with an empty Feedback inbox.
fn build_backend(scenario: &str, init: &ScenarioInit) -> Backend {
    let backend = Backend::new_with_moderation(init.sole_seat, init.recent, init.mod_paused);
    if scenario == "feedback-empty" {
        backend.with_empty_feedback()
    } else {
        backend
    }
}

#[derive(Clone, Copy)]
pub struct AdminHost {
    pub scenario: &'static str,
    pub backend: StoredValue<Backend>,
    pub gate: RwSignal<Gate>,
    pub history: RwSignal<History>,
    pub list: RwSignal<ListState>,
    pub profile: RwSignal<Option<Member>>,
    pub profile_loading: RwSignal<bool>,
    pub profile_error: RwSignal<Option<String>>,
    pub seat_count: RwSignal<usize>,
    pub in_flight: RwSignal<InFlight>,
    pub mod_notice: RwSignal<Option<CardNotice>>,
    pub seat_notice: RwSignal<Option<CardNotice>>,
    pub flow: RwSignal<FlowOwner>,
    pub last_seat_notice: RwSignal<Option<(Tone, String)>>,
    pub automation: RwSignal<Option<AutomationState>>,
    pub automation_loading: RwSignal<bool>,
    pub automation_notice: RwSignal<Option<CardNotice>>,
    pub mod_queue: RwSignal<ModQueueState>,
    pub work_detail: RwSignal<Option<WorkDetailView>>,
    pub appeal_detail: RwSignal<Option<AppealDetailView>>,
    pub comment_detail: RwSignal<Option<CommentDetailView>>,
    pub mod_loading: RwSignal<bool>,
    pub mod_error: RwSignal<Option<String>>,
    pub mod_action_notice: RwSignal<Option<CardNotice>>,
    pub mod_stale: RwSignal<bool>,
    pub mod_in_flight: RwSignal<ModInFlight>,
    pub fb_queue: RwSignal<FbQueueState>,
    pub fb_detail: RwSignal<FbDetailState>,
    pub fb_notice: RwSignal<Option<CardNotice>>,
    pub fb_in_flight: RwSignal<FbInFlight>,
    pub plan: RwSignal<Plan>,
    pub hold: RwSignal<bool>,
    pub held: RwSignal<Vec<HeldReply>>,
    next_held: RwSignal<u64>,
    pub reauth_open: RwSignal<bool>,
    pub reauth_retry: StoredValue<Option<Callback<()>>>,
    pub audit: RwSignal<AuditState>,
    pub audit_entry_scroll: RwSignal<i32>,
    pub system_notice: RwSignal<Option<(Tone, String)>>,
    /// Bumped whenever the fixture backend clock, epoch or seats change.
    pub tick: RwSignal<u64>,
}

impl AdminHost {
    pub fn provide(scenario: &'static str) -> Self {
        let init = ScenarioInit::for_scenario(scenario);
        let backend = build_backend(scenario, &init);
        let seats = backend.seats().len();
        let initial_profile = match init.start {
            StartView::ViewerProfile => backend.member(VIEWER_ID).cloned(),
            _ => None,
        };
        let start_route = initial_route_for(&init);

        let host = Self {
            scenario,
            backend: StoredValue::new(backend),
            gate: RwSignal::new(Gate::Active),
            history: RwSignal::new(History::new(start_route)),
            list: RwSignal::new(ListState::new(init.initial_query)),
            profile: RwSignal::new(initial_profile),
            profile_loading: RwSignal::new(false),
            profile_error: RwSignal::new(None),
            seat_count: RwSignal::new(seats),
            in_flight: RwSignal::new(InFlight::default()),
            mod_notice: RwSignal::new(None),
            seat_notice: RwSignal::new(None),
            flow: RwSignal::new(FlowOwner::default()),
            last_seat_notice: RwSignal::new(None),
            automation: RwSignal::new(None),
            automation_loading: RwSignal::new(false),
            automation_notice: RwSignal::new(None),
            mod_queue: RwSignal::new(ModQueueState::default()),
            work_detail: RwSignal::new(None),
            appeal_detail: RwSignal::new(None),
            comment_detail: RwSignal::new(None),
            mod_loading: RwSignal::new(false),
            mod_error: RwSignal::new(None),
            mod_action_notice: RwSignal::new(None),
            mod_stale: RwSignal::new(false),
            mod_in_flight: RwSignal::new(ModInFlight::default()),
            fb_queue: RwSignal::new(FbQueueState::default()),
            fb_detail: RwSignal::new(FbDetailState::default()),
            fb_notice: RwSignal::new(None),
            fb_in_flight: RwSignal::new(FbInFlight::default()),
            plan: RwSignal::new(init.initial_plan),
            hold: RwSignal::new(init.hold),
            held: RwSignal::new(Vec::new()),
            next_held: RwSignal::new(0),
            reauth_open: RwSignal::new(false),
            reauth_retry: StoredValue::new(None),
            audit: RwSignal::new(AuditState::default()),
            audit_entry_scroll: RwSignal::new(0),
            system_notice: RwSignal::new(None),
            tick: RwSignal::new(0),
        };
        provide_context(host);
        replace_browser_history(0);
        host.kick_off_start_reads(&init);
        host
    }

    fn kick_off_start_reads(self, init: &ScenarioInit) {
        match init.start {
            StartView::Members => self.search(init.initial_query),
            StartView::Moderation => self.load_moderation_hub(),
            StartView::ModWork(id) => self.reload_work(id),
            StartView::ModAppeal(id) => self.reload_appeal(id),
            StartView::ModComment(id) => self.reload_comment(id),
            StartView::Feedback => self.load_feedback(),
            StartView::FeedbackDetail(id) => self.reload_feedback(id),
            StartView::Audit => self.ensure_audit_loaded(),
            StartView::ViewerProfile | StartView::System => {}
        }
    }

    pub fn get() -> Self {
        expect_context::<Self>()
    }

    pub fn bump(self) {
        self.tick.update(|n| *n += 1);
    }

    pub fn now(self) -> i64 {
        self.backend.with_value(Backend::now)
    }

    pub fn epoch(self) -> u64 {
        self.backend.with_value(Backend::epoch)
    }

    pub fn recent_until(self) -> i64 {
        self.backend.with_value(Backend::recent_until)
    }

    pub fn is_recent(self) -> bool {
        self.backend.with_value(Backend::is_recent)
    }

    pub fn seat_ids(self) -> Vec<Id> {
        self.backend.with_value(Backend::seat_ids)
    }

    /// Dispatch a fixture request. When `hold` is off, it executes synchronously right now; when
    /// `hold` is on, it enters the held queue so the reviewer can test pending UI, double-clicks,
    /// late replies and concurrent state changes.
    pub fn send(
        self,
        label: impl Into<String>,
        request: Op,
        deliver: impl Fn(Result<Reply, Failure>) + Send + Sync + 'static,
    ) {
        let label = label.into();
        let captured_plan = self.plan.get_untracked();
        if captured_plan != Plan::Normal {
            self.plan.set(Plan::Normal);
        }
        let deliver = Arc::new(deliver);
        if self.hold.get_untracked() {
            let mut id = 0;
            self.next_held.update(|n| {
                *n += 1;
                id = *n;
            });
            log(format!("admin fixture · giữ #{id}: {label}"));
            self.held.update(|queue| {
                queue.push(HeldReply {
                    id,
                    label,
                    request,
                    plan: captured_plan,
                    deliver,
                });
            });
        } else {
            let Some(reply) = self
                .backend
                .try_update_value(|b| b.handle(&request, captured_plan))
            else {
                return;
            };
            self.sync_facts();
            deliver(reply);
        }
    }

    /// Release one held reply (oldest = FIFO, newest = LIFO for testing out-of-order/late replies).
    pub fn release_held(self, newest: bool) {
        let mut item = None;
        self.held.update(|queue| {
            if !queue.is_empty() {
                item = Some(if newest {
                    queue.pop().unwrap()
                } else {
                    queue.remove(0)
                });
            }
        });
        if let Some(held) = item {
            log(format!("admin fixture · phát #{}: {}", held.id, held.label));
            let Some(reply) = self
                .backend
                .try_update_value(|b| b.handle(&held.request, held.plan))
            else {
                return;
            };
            self.sync_facts();
            (held.deliver)(reply);
        }
    }

    pub fn sync_facts(self) {
        let seats = self.backend.with_value(|b| b.seats().len());
        self.seat_count.set(seats);
        self.bump();
    }

    fn clear_sensitive_state(self) {
        self.list.update(ListState::clear);
        self.profile.set(None);
        self.flow.update(FlowOwner::close);
        self.automation.set(None);
        self.automation_loading.set(false);
        self.automation_notice.set(None);
        self.mod_queue.update(ModQueueState::clear);
        self.work_detail.set(None);
        self.appeal_detail.set(None);
        self.comment_detail.set(None);
        self.mod_loading.set(false);
        self.mod_error.set(None);
        self.mod_action_notice.set(None);
        self.mod_stale.set(false);
        self.mod_in_flight.set(ModInFlight::default());
        self.audit.update(AuditState::clear);
        self.audit_entry_scroll.set(0);
        self.held
            .update(|queue| queue.retain(|reply| !matches!(reply.request, Op::Audit { .. })));
        self.fb_queue.update(FbQueueState::clear);
        self.fb_detail.update(FbDetailState::clear);
        self.fb_notice.set(None);
        self.fb_in_flight.set(FbInFlight::default());
        self.reauth_open.set(false);
        self.reauth_retry.set_value(None);
    }

    /// Handle session/permission termination cleanly, clearing any member or moderation data from screen.
    pub fn handle_gate_failure(self, failure: &Failure) -> bool {
        match failure {
            Failure::SessionExpired => {
                self.clear_sensitive_state();
                self.gate.set(Gate::SessionExpired);
                log("admin · phiên Staff hết hạn (401)");
                true
            }
            Failure::StaffIneligible => {
                self.clear_sensitive_state();
                self.gate.set(Gate::PermissionLost);
                log("admin · mất quyền Staff (403 staff_ineligible)");
                true
            }
            _ => false,
        }
    }

    // ---- Navigation & History ----

    pub(super) fn record_list_scroll(self) {
        match self.history.with_untracked(|h| h.current().clone()) {
            Route::Members => {
                let top = read_scroll_top("adm-main");
                self.list.update(|l| l.scroll_top = top);
            }
            Route::Moderation => {
                let top = read_scroll_top("adm-main");
                self.mod_queue.update(|q| q.scroll_top = top);
            }
            Route::Audit => {
                let top = read_scroll_top("adm-main");
                self.audit.update(|state| state.scroll_top = top);
            }
            Route::Feedback => {
                let top = read_scroll_top("adm-main");
                self.fb_queue.update(|q| q.scroll_top = top);
            }
            _ => {}
        }
    }

    pub(super) fn leave_last_seat_if_needed(self, next: &Route) {
        let leaving = match (self.history.with_untracked(|h| h.current().clone()), next) {
            (Route::LastSeat(prev), Route::LastSeat(to)) => prev != *to,
            (Route::LastSeat(_), _) => true,
            _ => false,
        };
        if leaving {
            self.flow.update(FlowOwner::close);
            self.last_seat_notice.set(None);
        }
    }

    pub fn navigate_group(self, group: Group) {
        if self.gate.get_untracked() != Gate::Active {
            // Confirming Staff access after losing permission keeps the gate honest.
            if self.gate.get_untracked() == Gate::PermissionLost {
                return;
            }
        }
        // If viewer already lost Staff after finishing last-seat, clicking a nav destination
        // runs a quick check so the lost Staff gate shows honestly.
        let lost = self.flow.with_untracked(|o| {
            o.get()
                .and_then(|f| f.finished)
                .is_some_and(|fin| fin.viewer_lost)
        });
        if lost {
            self.flow.update(FlowOwner::close);
            self.send("kiểm tra phiên", Op::Seats, move |res| {
                if let Err(err) = res {
                    self.handle_gate_failure(&err);
                }
            });
            return;
        }
        let target = group.route();
        self.record_list_scroll();
        self.leave_last_seat_if_needed(&target);
        let mut pushed = None;
        self.history.update(|h| {
            if h.push(target.clone()) {
                pushed = Some(h.index());
            }
        });
        if let Some(idx) = pushed {
            push_browser_history(idx);
            log(format!("admin · nhóm → {}", group.label()));
        }
        if target == Route::Members && !self.list.with_untracked(|l| l.loaded() || l.reading()) {
            let q = self.list.with_untracked(|l| l.q().to_string());
            self.search(&q);
        }
        if target == Route::Moderation {
            self.mod_error.set(None);
            self.mod_action_notice.set(None);
            self.mod_stale.set(false);
            self.ensure_moderation_loaded();
        }
        if target == Route::Feedback {
            self.fb_notice.set(None);
            self.ensure_feedback_loaded();
        }
        scroll_to_top("adm-main");
        schedule_focus(FocusTarget::Element(match group {
            Group::Members => "members-heading",
            Group::Moderation => "moderation-heading",
            Group::Feedback => "feedback-heading",
            Group::System => "system-heading",
        }));
    }

    pub fn open_profile(self, principal_id: &str) {
        self.record_list_scroll();
        self.list
            .update(|l| l.focus = Some(principal_id.to_string()));
        let target = Route::Profile(principal_id.to_string());
        self.leave_last_seat_if_needed(&target);
        self.mod_notice.set(None);
        self.seat_notice.set(None);
        self.profile_error.set(None);

        // Hydrate profile from loaded list row (assumption A-03) or backend lookup.
        let known = self.list.with_untracked(|l| {
            l.items()
                .iter()
                .find(|m| m.principal_id == principal_id)
                .cloned()
        });
        if let Some(member) = known {
            self.profile.set(Some(member));
        } else {
            self.reload_profile(principal_id);
        }

        let mut pushed = None;
        self.history.update(|h| {
            if h.push(target) {
                pushed = Some(h.index());
            }
        });
        if let Some(idx) = pushed {
            push_browser_history(idx);
        }
        log(format!("admin · mở hồ sơ {principal_id}"));
        scroll_to_top("adm-main");
        schedule_focus(FocusTarget::Element("profile-heading"));
    }

    pub fn open_last_seat(self, principal_id: &str) {
        let epoch = self.epoch();
        let basis = self.seat_ids();
        self.flow.update(|owner| {
            owner.open(principal_id, epoch, basis);
        });
        self.last_seat_notice.set(None);
        let target = Route::LastSeat(principal_id.to_string());
        let mut pushed = None;
        self.history.update(|h| {
            if h.push(target) {
                pushed = Some(h.index());
            }
        });
        if let Some(idx) = pushed {
            push_browser_history(idx);
        }
        log(format!("admin · mở luồng ghế cuối cho {principal_id}"));
        scroll_to_top("adm-main");
        schedule_focus(FocusTarget::Element("last-seat-heading"));
    }

    /// Back from Profile → Members: prefers real browser Back when the previous history entry is
    /// Members so browser history stays aligned; otherwise pushes Members.
    pub fn back_to_members(self) {
        let prev_is_members = self.history.with_untracked(|h| {
            h.previous().is_some_and(|idx| {
                let mut probe = h.clone();
                matches!(probe.go(idx), Some(Route::Members))
            })
        });
        if prev_is_members && browser_back() {
            return;
        }
        self.leave_last_seat_if_needed(&Route::Members);
        let mut pushed = None;
        self.history.update(|h| {
            if h.push(Route::Members) {
                pushed = Some(h.index());
            }
        });
        if let Some(idx) = pushed {
            push_browser_history(idx);
        }
        if !self.list.with_untracked(|l| l.loaded() || l.reading()) {
            let q = self.list.with_untracked(|l| l.q().to_string());
            self.search(&q);
        }
        self.restore_members_context();
    }

    /// Cancel from LastSeat → Profile, dropping the active flow/challenge immediately.
    pub fn cancel_last_seat(self, principal_id: &str) {
        self.flow.update(FlowOwner::close);
        self.last_seat_notice.set(None);
        log("admin · hủy thu hồi ghế cuối (hủy challenge)");
        let prev_is_profile = self.history.with_untracked(|h| {
            h.previous().is_some_and(|idx| {
                let mut probe = h.clone();
                matches!(probe.go(idx), Some(Route::Profile(id)) if id == principal_id)
            })
        });
        if prev_is_profile && browser_back() {
            return;
        }
        let target = Route::Profile(principal_id.to_string());
        let mut pushed = None;
        self.history.update(|h| {
            if h.push(target) {
                pushed = Some(h.index());
            }
        });
        if let Some(idx) = pushed {
            push_browser_history(idx);
        }
        schedule_focus(FocusTarget::Element("action-last-seat"));
    }

    /// Invoked by the `popstate` listener when the user clicks Back/Forward in the browser.
    #[cfg(feature = "csr")]
    pub fn apply_popstate(self, index: usize) {
        let Some(previous) = self.history.try_with_untracked(|h| h.current().clone()) else {
            return;
        };
        if matches!(
            previous,
            Route::Members | Route::Moderation | Route::Feedback | Route::Audit
        ) {
            self.record_list_scroll();
        }
        let mut landed = None;
        self.history.update(|h| {
            if let Some(route) = h.go(index) {
                landed = Some(route.clone());
            }
        });
        let Some(route) = landed else { return };
        if matches!(previous, Route::LastSeat(_)) && !matches!(route, Route::LastSeat(_)) {
            self.flow.update(FlowOwner::close);
            self.last_seat_notice.set(None);
        }
        if matches!(
            route,
            Route::Moderation
                | Route::ModerationWork(_)
                | Route::ModerationAppeal(_)
                | Route::ModerationComment(_)
        ) {
            self.mod_action_notice.set(None);
            self.mod_error.set(None);
            self.mod_stale.set(false);
        }
        match route {
            Route::Members => {
                self.restore_members_context();
            }
            Route::Profile(ref id) => {
                let known = self
                    .list
                    .with_untracked(|l| l.items().iter().find(|m| m.principal_id == *id).cloned());
                if let Some(member) = known {
                    self.profile.set(Some(member));
                }
                if matches!(previous, Route::LastSeat(_)) {
                    schedule_focus(FocusTarget::Element("action-last-seat"));
                } else {
                    schedule_focus(FocusTarget::Element("profile-heading"));
                }
            }
            Route::LastSeat(ref id) => {
                // Returning forward to LastSeat cannot reuse a previously closed challenge:
                // open a fresh flow from Step 1.
                if self
                    .flow
                    .with_untracked(|o| o.get().map(|f| f.target.as_str()) != Some(id.as_str()))
                {
                    let epoch = self.epoch();
                    let basis = self.seat_ids();
                    self.flow.update(|o| {
                        o.open(id, epoch, basis);
                    });
                }
                schedule_focus(FocusTarget::Element("last-seat-heading"));
            }
            Route::Moderation => {
                self.ensure_moderation_loaded();
                self.restore_moderation_context();
            }
            Route::ModerationWork(ref id) => {
                let matches_current = self
                    .work_detail
                    .with_untracked(|w| w.as_ref().is_some_and(|v| v.work.work_id == *id));
                if !matches_current {
                    self.reload_work(id);
                }
                schedule_focus(FocusTarget::Element("work-heading"));
            }
            Route::ModerationAppeal(ref id) => {
                let matches_current = self
                    .appeal_detail
                    .with_untracked(|a| a.as_ref().is_some_and(|v| v.appeal.id == *id));
                if !matches_current {
                    self.reload_appeal(id);
                }
                schedule_focus(FocusTarget::Element("appeal-heading"));
            }
            Route::ModerationComment(ref id) => {
                let matches_current = self
                    .comment_detail
                    .with_untracked(|c| c.as_ref().is_some_and(|v| v.comment.comment_id == *id));
                if !matches_current {
                    self.reload_comment(id);
                }
                schedule_focus(FocusTarget::Element("comment-heading"));
            }
            Route::Feedback => {
                self.fb_notice.set(None);
                self.ensure_feedback_loaded();
                self.restore_feedback_context();
            }
            Route::FeedbackDetail(ref id) => {
                self.fb_notice.set(None);
                let matches_current = self
                    .fb_detail
                    .with_untracked(|d| d.current() == Some(id.as_str()) && d.view().is_some());
                if !matches_current {
                    self.reload_feedback(id);
                }
                schedule_focus(FocusTarget::Element("feedback-detail-heading"));
            }
            Route::System if previous == Route::Audit => self.focus_audit_entry(),
            Route::System => schedule_focus(FocusTarget::Element("system-heading")),
            Route::Audit => self.restore_audit_context(),
            Route::AuditEvent(_) => {
                scroll_to_top("adm-main");
                schedule_focus(FocusTarget::Element("audit-event-heading"));
            }
        }
    }

    fn restore_members_context(self) {
        let (scroll_top, focus_id) = self
            .list
            .with_untracked(|l| (l.scroll_top, l.focus.clone()));
        restore_scroll_and_focus_id(
            "adm-main",
            scroll_top,
            focus_id.map(|pid| format!("member-link-{pid}")),
            "members-heading",
        );
    }

    fn restore_moderation_context(self) {
        let (scroll_top, focus_key) = self
            .mod_queue
            .with_untracked(|q| (q.scroll_top, q.focus.clone()));
        restore_scroll_and_focus_id(
            "adm-main",
            scroll_top,
            focus_key.map(|key| format!("mod-item-{key}")),
            "moderation-heading",
        );
    }

    // ---- List reads ----

    pub fn search(self, query: &str) {
        let mut ticket = None;
        self.list.update(|l| {
            l.input = query.to_string();
            ticket = Some(l.begin_search(query));
        });
        let Some(ticket) = ticket else { return };
        self.dispatch_list_read(ticket);
    }

    pub fn load_more(self) {
        let mut ticket = None;
        self.list.update(|l| {
            ticket = l.begin_more();
        });
        let Some(ticket) = ticket else { return };
        self.dispatch_list_read(ticket);
    }

    pub fn retry_list(self) {
        let mut ticket = None;
        self.list.update(|l| {
            ticket = l.retry();
        });
        let Some(ticket) = ticket else { return };
        self.dispatch_list_read(ticket);
    }

    fn dispatch_list_read(self, ticket: ReadTicket) {
        let label = match (&ticket.q[..], &ticket.cursor) {
            ("", None) => "đọc danh sách thành viên (trang đầu)".into(),
            (q, None) => format!("tìm thành viên q=\"{q}\""),
            (q, Some(_)) => format!("tải trang tiếp theo q=\"{q}\""),
        };
        let req = Op::Search {
            q: ticket.q.clone(),
            cursor: ticket.cursor.clone(),
        };
        self.send(label, req, move |reply| {
            if let Err(ref err) = reply
                && self.handle_gate_failure(err)
            {
                return;
            }
            let page_result = match reply {
                Ok(Reply::Page(page)) => Ok(page),
                Ok(_) => Err(Failure::Network),
                Err(err) => Err(err),
            };
            let mut outcome = Outcome::Stale;
            self.list.update(|l| {
                outcome = l.complete(&ticket, page_result);
            });
            if outcome == Outcome::Stale {
                log(format!(
                    "admin · bỏ qua phản hồi muộn cho q=\"{}\"",
                    ticket.q
                ));
            }
        });
    }

    // ---- Profile read & mutations ----

    pub fn reload_profile(self, principal_id: &str) {
        let id = principal_id.to_string();
        self.profile_loading.set(true);
        self.profile_error.set(None);
        self.send(
            format!("đọc lại hồ sơ {id}"),
            Op::Lookup {
                principal_id: id.clone(),
            },
            move |reply| {
                self.profile_loading.set(false);
                match reply {
                    Ok(Reply::Member(member)) => {
                        self.list.update(|l| l.patch(&member));
                        // Only update the visible profile if still viewing this person.
                        let viewing = self.history.with_untracked(|h| {
                            matches!(h.current(), Route::Profile(cur) | Route::LastSeat(cur) if *cur == id)
                        });
                        if viewing {
                            self.profile.set(Some(member));
                        }
                    }
                    Err(err) if !self.handle_gate_failure(&err) => {
                        self.profile_error.set(Some(failure_message(&err)));
                    }
                    _ => {}
                }
            },
        );
    }

    pub fn request_reauth(self, retry: Option<Callback<()>>) {
        self.reauth_retry.set_value(retry);
        self.reauth_open.set(true);
    }

    // ---- Moderation & AI navigation, reads and mutations ----

    pub fn ensure_moderation_loaded(self) {
        if self.automation.with_untracked(Option::is_none)
            && !self.automation_loading.get_untracked()
        {
            self.load_automation();
        }
        if !self.mod_queue.with_untracked(|q| q.loaded() || q.reading()) {
            let (filter, q_text) = self
                .mod_queue
                .with_untracked(|q| (q.filter, q.q().to_string()));
            self.query_moderation(filter, &q_text);
        }
    }

    pub fn load_moderation_hub(self) {
        self.load_automation();
        let (filter, q_text) = self
            .mod_queue
            .with_untracked(|q| (q.filter, q.q().to_string()));
        self.query_moderation(filter, &q_text);
    }

    pub fn load_automation(self) {
        self.automation_loading.set(true);
        self.automation_notice.set(None);
        self.send(
            "đọc cấu hình Kiểm duyệt & AI",
            Op::Mod(ModOp::GetAutomation),
            move |reply| {
                self.automation_loading.set(false);
                match reply {
                    Ok(Reply::Mod(boxed)) => {
                        if let ModReply::Automation(state) = *boxed {
                            self.automation.set(Some(state));
                        }
                    }
                    Err(err) if !self.handle_gate_failure(&err) => {
                        self.automation_notice.set(Some(CardNotice {
                            tone: Tone::Warning,
                            message: failure_message(&err),
                            reconcile: true,
                        }));
                    }
                    _ => {}
                }
            },
        );
    }

    pub fn query_moderation(self, filter: ModQueueFilter, query: &str) {
        let mut ticket = None;
        self.mod_queue.update(|q| {
            q.input = query.to_string();
            ticket = Some(q.begin_query(filter, query));
        });
        if let Some(ticket) = ticket {
            self.dispatch_mod_queue_read(ticket);
        }
    }

    pub fn search_moderation(self, query: &str) {
        let filter = self.mod_queue.with_untracked(|q| q.filter);
        self.query_moderation(filter, query);
    }

    pub fn set_mod_filter(self, filter: ModQueueFilter) {
        self.mod_queue.update(|q| q.scroll_top = 0);
        let input = self.mod_queue.with_untracked(|q| q.input.clone());
        self.query_moderation(filter, &input);
    }

    pub fn more_moderation(self) {
        let mut ticket = None;
        self.mod_queue.update(|q| {
            ticket = q.begin_more();
        });
        if let Some(ticket) = ticket {
            self.dispatch_mod_queue_read(ticket);
        }
    }

    pub fn retry_moderation(self) {
        let mut ticket = None;
        self.mod_queue.update(|q| {
            ticket = q.retry();
        });
        if let Some(ticket) = ticket {
            self.dispatch_mod_queue_read(ticket);
        }
    }

    fn dispatch_mod_queue_read(self, ticket: ModReadTicket) {
        let label = match (ticket.filter, &ticket.q[..], &ticket.cursor) {
            (f, "", None) => format!("đọc hàng chờ {} (trang đầu)", f.label()),
            (f, q, None) => format!("tìm hàng chờ {} q=\"{q}\"", f.label()),
            (f, q, Some(_)) => format!("tải thêm hàng chờ {} q=\"{q}\"", f.label()),
        };
        let req = Op::Mod(ModOp::SearchQueue {
            filter: ticket.filter,
            q: ticket.q.clone(),
            cursor: ticket.cursor.clone(),
        });
        self.send(label, req, move |reply| {
            if let Err(ref err) = reply
                && self.handle_gate_failure(err)
            {
                return;
            }
            let page_result = match reply {
                Ok(Reply::Mod(boxed)) => match *boxed {
                    ModReply::QueuePage(page) => Ok(page),
                    _ => Err(Failure::Network),
                },
                Ok(_) => Err(Failure::Network),
                Err(err) => Err(err),
            };
            let mut outcome = ModReadOutcome::Stale;
            self.mod_queue.update(|q| {
                outcome = q.complete(&ticket, page_result);
            });
            if outcome == ModReadOutcome::Stale {
                log(format!(
                    "admin · bỏ qua phản hồi hàng chờ muộn cho q=\"{}\"",
                    ticket.q
                ));
            }
        });
    }

    fn push_mod_route(self, route: Route, focus_heading: &'static str, msg: String) {
        self.leave_last_seat_if_needed(&route);
        self.mod_action_notice.set(None);
        self.mod_error.set(None);
        self.mod_stale.set(false);
        let mut pushed = None;
        self.history.update(|h| {
            if h.push(route) {
                pushed = Some(h.index());
            }
        });
        if let Some(idx) = pushed {
            push_browser_history(idx);
        }
        log(msg);
        scroll_to_top("adm-main");
        schedule_focus(FocusTarget::Element(focus_heading));
    }

    pub fn open_mod_target(self, target: &ModQueueTarget) {
        self.record_list_scroll();
        self.mod_queue.update(|q| q.focus = Some(target.item_key()));
        match target {
            ModQueueTarget::Work(id) => {
                self.work_detail.set(None);
                self.push_mod_route(
                    Route::ModerationWork(id.clone()),
                    "work-heading",
                    format!("admin · mở hồ sơ tác phẩm {id}"),
                );
                self.reload_work(id);
            }
            ModQueueTarget::Appeal(id) => {
                self.appeal_detail.set(None);
                self.push_mod_route(
                    Route::ModerationAppeal(id.clone()),
                    "appeal-heading",
                    format!("admin · mở phản đối {id}"),
                );
                self.reload_appeal(id);
            }
            ModQueueTarget::Comment(id) => {
                self.comment_detail.set(None);
                self.push_mod_route(
                    Route::ModerationComment(id.clone()),
                    "comment-heading",
                    format!("admin · mở nhận xét {id}"),
                );
                self.reload_comment(id);
            }
        }
    }

    pub fn open_appeal(self, appeal_id: &str) {
        self.record_list_scroll();
        self.appeal_detail.set(None);
        self.push_mod_route(
            Route::ModerationAppeal(appeal_id.into()),
            "appeal-heading",
            format!("admin · chuyển sang phản đối {appeal_id}"),
        );
        self.reload_appeal(appeal_id);
    }

    pub fn back_to_moderation(self) {
        let prev_is_mod = self.history.with_untracked(|h| {
            h.previous().is_some_and(|idx| {
                let mut probe = h.clone();
                matches!(probe.go(idx), Some(Route::Moderation))
            })
        });
        if prev_is_mod && browser_back() {
            return;
        }
        self.leave_last_seat_if_needed(&Route::Moderation);
        self.mod_action_notice.set(None);
        self.mod_error.set(None);
        self.mod_stale.set(false);
        let mut pushed = None;
        self.history.update(|h| {
            if h.push(Route::Moderation) {
                pushed = Some(h.index());
            }
        });
        if let Some(idx) = pushed {
            push_browser_history(idx);
        }
        self.ensure_moderation_loaded();
        self.restore_moderation_context();
    }

    pub fn reload_work(self, work_id: &str) {
        let id = work_id.to_string();
        self.mod_loading.set(true);
        self.mod_error.set(None);
        self.send(
            format!("đọc lại tác phẩm {id}"),
            Op::Mod(ModOp::GetWorkDetail {
                work_id: id.clone(),
            }),
            move |reply| {
                self.mod_loading.set(false);
                match reply {
                    Ok(Reply::Mod(boxed)) => {
                        if let ModReply::WorkDetail(view) = *boxed {
                            let view = *view;
                            self.mod_queue
                                .update(|q| q.patch(ModQueueItem::from_work(&view.work)));
                            self.mod_stale.set(false);
                            let viewing = self.history.with_untracked(
                                |h| matches!(h.current(), Route::ModerationWork(cur) if *cur == id),
                            );
                            if viewing {
                                self.work_detail.set(Some(view));
                            }
                        }
                    }
                    Err(err) if !self.handle_gate_failure(&err) => {
                        self.mod_error.set(Some(failure_message(&err)));
                    }
                    _ => {}
                }
            },
        );
    }

    pub fn reload_appeal(self, appeal_id: &str) {
        let id = appeal_id.to_string();
        self.mod_loading.set(true);
        self.mod_error.set(None);
        self.send(
            format!("đọc lại phản đối {id}"),
            Op::Mod(ModOp::GetAppealDetail {
                appeal_id: id.clone(),
            }),
            move |reply| {
                self.mod_loading.set(false);
                match reply {
                    Ok(Reply::Mod(boxed)) => {
                        if let ModReply::AppealDetail(view) = *boxed {
                            self.mod_queue
                                .update(|q| q.patch(ModQueueItem::from_appeal(&view.appeal)));
                            self.mod_stale.set(false);
                            let viewing = self.history.with_untracked(|h| {
                                matches!(h.current(), Route::ModerationAppeal(cur) if *cur == id)
                            });
                            if viewing {
                                self.appeal_detail.set(Some(view));
                            }
                        }
                    }
                    Err(err) if !self.handle_gate_failure(&err) => {
                        self.mod_error.set(Some(failure_message(&err)));
                    }
                    _ => {}
                }
            },
        );
    }

    pub fn reload_comment(self, comment_id: &str) {
        let id = comment_id.to_string();
        self.mod_loading.set(true);
        self.mod_error.set(None);
        self.send(
            format!("đọc lại nhận xét {id}"),
            Op::Mod(ModOp::GetCommentDetail {
                comment_id: id.clone(),
            }),
            move |reply| {
                self.mod_loading.set(false);
                match reply {
                    Ok(Reply::Mod(boxed)) => {
                        if let ModReply::CommentDetail(view) = *boxed {
                            self.mod_queue
                                .update(|q| q.patch(ModQueueItem::from_comment(&view.comment)));
                            self.mod_stale.set(false);
                            let viewing = self.history.with_untracked(|h| {
                                matches!(h.current(), Route::ModerationComment(cur) if *cur == id)
                            });
                            if viewing {
                                self.comment_detail.set(Some(view));
                            }
                        }
                    }
                    Err(err) if !self.handle_gate_failure(&err) => {
                        self.mod_error.set(Some(failure_message(&err)));
                    }
                    _ => {}
                }
            },
        );
    }

    pub fn reload_current_mod_target(self) {
        self.mod_action_notice.set(None);
        self.mod_stale.set(false);
        match self.history.with_untracked(|h| h.current().clone()) {
            Route::Moderation => self.load_moderation_hub(),
            Route::ModerationWork(id) => self.reload_work(&id),
            Route::ModerationAppeal(id) => self.reload_appeal(&id),
            Route::ModerationComment(id) => self.reload_comment(&id),
            _ => {}
        }
    }

    pub fn apply_mod_reply(self, reply: &ModReply) {
        match reply {
            ModReply::Automation(state) => self.automation.set(Some(*state)),
            ModReply::SimulatedSubmission { automation, .. } => {
                self.automation.set(Some(*automation));
                let (filter, q_text) = self
                    .mod_queue
                    .with_untracked(|q| (q.filter, q.q().to_string()));
                self.query_moderation(filter, &q_text);
            }
            ModReply::TargetBumped(target) => {
                self.mod_action_notice.set(Some(CardNotice {
                    tone: Tone::Info,
                    message: format!(
                        "[Mẫu] Đối tượng ({}) vừa đổi phiên bản ở hậu trường. Thử gửi quyết định để xem chặn xung đột 409, hoặc bấm “Đọc lại” để đồng bộ.",
                        target.item_key()
                    ),
                    reconcile: true,
                }));
            }
            ModReply::QueuePage(_) => {}
            ModReply::WorkDetail(view) => {
                self.mod_queue
                    .update(|q| q.patch(ModQueueItem::from_work(&view.work)));
                self.mod_stale.set(false);
                self.work_detail.set(Some(view.as_ref().clone()));
            }
            ModReply::AppealDetail(view) => {
                self.mod_queue
                    .update(|q| q.patch(ModQueueItem::from_appeal(&view.appeal)));
                self.mod_stale.set(false);
                self.appeal_detail.set(Some(view.clone()));
            }
            ModReply::CommentDetail(view) => {
                self.mod_queue
                    .update(|q| q.patch(ModQueueItem::from_comment(&view.comment)));
                self.mod_stale.set(false);
                self.comment_detail.set(Some(view.clone()));
            }
        }
    }

    pub fn begin_mod_write(self, area: ModWriteArea, subject: &str) -> Option<ModWriteTicket> {
        let mut ticket = None;
        self.mod_in_flight.update(|g| {
            ticket = g.begin(area, subject);
        });
        ticket
    }

    pub fn finish_mod_write(self, ticket: &ModWriteTicket) {
        self.mod_in_flight.update(|g| {
            g.finish(ticket);
        });
    }

    pub fn close_reauth(self) {
        self.reauth_retry.set_value(None);
        self.reauth_open.set(false);
    }

    /// Fixture controls
    pub fn expire_recent(self) {
        self.backend.update_value(|b| b.advance(RECENT_WINDOW + 1));
        self.bump();
        log("admin fixture · tua quá 5 phút (hết cửa sổ xác thực gần đây và mã)");
    }

    pub fn add_competing_seat(self) {
        let added = self
            .backend
            .try_update_value(Backend::add_competing_seat)
            .unwrap_or(false);
        self.sync_facts();
        if added {
            // Patch the newly seated member in the list if loaded.
            let seats = self.seat_ids();
            for id in seats {
                if let Some(m) = self.backend.with_value(|b| b.member(&id).cloned()) {
                    self.list.update(|l| l.patch(&m));
                }
            }
            log("admin fixture · một Admin khác vừa cấp thêm ghế Admin");
        }
    }

    pub fn sign_in_again(self) {
        self.backend.update_value(Backend::sign_in);
        self.gate.set(Gate::Active);
        self.sync_facts();
        let current = self.history.with_untracked(|h| h.current().clone());
        match current {
            Route::Members => {
                let q = self.list.with_untracked(|l| l.q().to_string());
                self.search(&q);
            }
            Route::Profile(id) => self.reload_profile(&id),
            Route::LastSeat(id) => {
                self.flow.update(FlowOwner::close);
                self.reload_profile(&id);
                self.history.update(|h| {
                    h.push(Route::Profile(id));
                });
            }
            Route::Moderation => self.load_moderation_hub(),
            Route::ModerationWork(id) => self.reload_work(&id),
            Route::ModerationAppeal(id) => self.reload_appeal(&id),
            Route::ModerationComment(id) => self.reload_comment(&id),
            Route::Feedback => self.load_feedback(),
            Route::FeedbackDetail(id) => self.reload_feedback(&id),
            Route::System => {}
            Route::Audit => self.ensure_audit_loaded(),
            Route::AuditEvent(_) => self.back_to_audit(),
        }
        log("admin fixture · đã đăng nhập lại phiên Staff mới");
    }

    pub fn reset_fixture(self) {
        let init = ScenarioInit::for_scenario(self.scenario);
        let fresh = build_backend(self.scenario, &init);
        let seats = fresh.seats().len();
        let initial_profile = match init.start {
            StartView::ViewerProfile => fresh.member(VIEWER_ID).cloned(),
            _ => None,
        };
        let start_route = initial_route_for(&init);
        self.backend.set_value(fresh);
        self.gate.set(Gate::Active);
        self.history.set(History::new(start_route));
        self.list.set(ListState::new(init.initial_query));
        self.profile.set(initial_profile);
        self.profile_loading.set(false);
        self.profile_error.set(None);
        self.seat_count.set(seats);
        self.in_flight.set(InFlight::default());
        self.mod_notice.set(None);
        self.seat_notice.set(None);
        self.flow.set(FlowOwner::default());
        self.last_seat_notice.set(None);
        self.automation.set(None);
        self.automation_loading.set(false);
        self.automation_notice.set(None);
        self.mod_queue.set(ModQueueState::default());
        self.work_detail.set(None);
        self.appeal_detail.set(None);
        self.comment_detail.set(None);
        self.mod_loading.set(false);
        self.mod_error.set(None);
        self.mod_action_notice.set(None);
        self.mod_stale.set(false);
        self.mod_in_flight.set(ModInFlight::default());
        self.fb_queue.set(FbQueueState::default());
        self.fb_detail.set(FbDetailState::default());
        self.fb_notice.set(None);
        self.fb_in_flight.set(FbInFlight::default());
        self.plan.set(init.initial_plan);
        self.hold.set(init.hold);
        self.held.set(Vec::new());
        self.reauth_open.set(false);
        self.reauth_retry.set_value(None);
        self.audit.update(AuditState::clear);
        self.audit_entry_scroll.set(0);
        self.system_notice.set(None);
        self.bump();
        replace_browser_history(0);
        self.kick_off_start_reads(&init);
        log(format!(
            "admin fixture · đặt lại kịch bản {}",
            self.scenario
        ));
    }
}

pub fn is_mod_stale_conflict(failure: &Failure) -> bool {
    matches!(
        failure,
        Failure::Conflict(
            "automation_version_stale"
                | "unchanged"
                | "case_closed"
                | "case_version_stale"
                | "escalated_to_admin"
                | "already_claimed"
                | "not_claimant"
                | "stale_decision"
                | "publication_changed_or_case_open"
                | "decision_not_settled"
                | "appeal_closed"
                | "comment_removed"
                | "version_conflict"
                | "comment_not_approved"
                | "comment_not_hidden"
        )
    )
}

pub fn failure_message(failure: &Failure) -> String {
    match failure {
        Failure::Network => {
            "Chưa kết nối được tới máy chủ. Kiểm tra kết nối rồi thử lại.".into()
        }
        Failure::Uncertain => {
            "Mất kết nối trong lúc ghi — chưa rõ thay đổi đã lưu hay chưa. Đọc lại trước khi quyết định tiếp."
                .into()
        }
        Failure::SessionExpired => "Phiên quản trị đã hết hạn. Đăng nhập lại để tiếp tục.".into(),
        Failure::StaffIneligible => {
            "Tài khoản không còn giữ ghế Admin hoặc đã bị hạn chế.".into()
        }
        Failure::Reauth => {
            "Thao tác nhạy cảm cần xác thực lại trong 5 phút gần nhất.".into()
        }
        Failure::Conflict("duplicate_grant") => {
            "Người khác vừa bổ nhiệm Moderator cho tài khoản này. Hồ sơ đã được đọc lại.".into()
        }
        Failure::Conflict("appointment_not_renewable") => {
            "Bổ nhiệm Moderator không còn hiệu lực để gia hạn. Hồ sơ đã được đọc lại.".into()
        }
        Failure::Conflict("already_seated") => {
            "Tài khoản này đã giữ ghế Admin từ trước. Hồ sơ đã được đọc lại.".into()
        }
        Failure::Conflict("last_seat_confirmation_required") => {
            "Đây là ghế Admin cuối cùng; cần qua quy trình xác nhận hậu quả và hai yếu tố riêng."
                .into()
        }
        Failure::Conflict("not_last_seat") => {
            "Danh sách ghế Admin vừa thay đổi; đây không còn là ghế Admin cuối cùng. Challenge cũ đã mất hiệu lực."
                .into()
        }
        Failure::Conflict("automation_version_stale") => {
            "Phiên bản cấu hình tự động đã đổi ở chỗ khác. Đọc lại cấu hình trước khi thử lại.".into()
        }
        Failure::Conflict("unchanged") => {
            "Cấu hình hiện tại đã ở đúng trạng thái này rồi. Đọc lại để đồng bộ.".into()
        }
        Failure::Conflict("case_version_stale") => {
            "Phiên bản ca kiểm duyệt đã đổi (409). Khóa quyết định cho tới khi đọc lại trạng thái mới."
                .into()
        }
        Failure::Conflict("case_closed") => {
            "Ca kiểm duyệt đã kết luận hoặc đã đóng. Bấm “Đọc lại” để xem lịch sử cập nhật."
                .into()
        }
        Failure::Conflict("escalated_to_admin") => {
            "Ca này đã chuyển lên Admin xử lý. Bấm “Đọc lại” để cập nhật trạng thái mới."
                .into()
        }
        Failure::Conflict("already_claimed") => {
            "Một người duyệt khác đã nhận ca này. Bấm “Đọc lại” để thấy chủ ca mới."
                .into()
        }
        Failure::Conflict("not_claimant") => {
            "Bạn không còn là người đang giữ ca này. Bấm “Đọc lại” để xem thay đổi."
                .into()
        }
        Failure::Conflict("stale_decision") => {
            "Phiên bản quyết định (`decision_version`) đã thay đổi (409). Đọc lại trước khi quyết định tiếp."
                .into()
        }
        Failure::Conflict("publication_changed_or_case_open") => {
            "Con trỏ công khai vừa thay đổi hoặc vừa có ca mở mới (409). Bấm “Đọc lại” để kiểm tra."
                .into()
        }
        Failure::Conflict("decision_not_settled") => {
            "Phiên bản này chưa ở trạng thái kết luận xong để sửa sai chủ động. Bấm “Đọc lại”."
                .into()
        }
        Failure::Conflict("appeal_open") => {
            "Đang có phản đối mở cho phiên bản này (`appeal_open`): dùng màn kết luận phản đối thay vì sửa sai chủ động."
                .into()
        }
        Failure::Conflict("appeal_closed") => {
            "Phản đối này đã được kết luận hoặc tự đóng trước đó. Bấm “Đọc lại” để xem kết quả."
                .into()
        }
        Failure::Conflict("recused" | "moderator_recused") => {
            "Bạn là tác giả bài viết hoặc nhận xét nên không thể kiểm duyệt ca này (tự né)."
                .into()
        }
        Failure::Conflict("comment_removed") => {
            "Tác giả đã tự gỡ nhận xét này; theo OP-03 A không khôi phục hoặc chỉnh sửa thêm. Bấm “Đọc lại”."
                .into()
        }
        Failure::Conflict("version_conflict") => {
            "Phiên bản nhận xét đã đổi (409). Đọc lại trạng thái mới trước khi thao tác tiếp."
                .into()
        }
        Failure::Conflict("comment_not_approved") => {
            "Nhận xét không còn ở trạng thái Đã duyệt để ẩn hậu kiểm. Bấm “Đọc lại”."
                .into()
        }
        Failure::Conflict("comment_not_hidden") => {
            "Nhận xét không ở trạng thái Đã ẩn để khôi phục. Bấm “Đọc lại”."
                .into()
        }
        Failure::Conflict(code) => {
            format!("Dữ liệu vừa thay đổi ({code}). Đọc lại trước khi thử tiếp.")
        }
        Failure::NotFound => {
            "Đối tượng hoặc quyền tương ứng không còn tồn tại (có thể vừa bị thu hồi hoặc xóa). Đọc lại để đồng bộ."
                .into()
        }
        Failure::Validation("reason") => {
            "Lý do không hợp lệ: cần một dòng, tối đa 200 ký tự.".into()
        }
        Failure::Validation("expires_at") => "Thời hạn bổ nhiệm phải ở tương lai.".into(),
        Failure::Validation("code") => "Mã xác nhận cần đúng 6 chữ số.".into(),
        Failure::Validation(field) => format!("Dữ liệu trường {field} không hợp lệ."),
        Failure::CodeRejected => {
            "Mã email không đúng hoặc đã hết hạn. Kiểm tra lại mã (mẫu: 042 917).".into()
        }
        Failure::InvalidCredentials => "Nhập mật khẩu hợp lệ để tiếp tục.".into(),
    }
}

pub fn is_moderator_action(action: Action) -> bool {
    matches!(
        action,
        Action::Appoint | Action::Renew | Action::RevokeModerator
    )
}

// ---- Browser DOM & History helpers (no-op outside `csr`) ----

#[cfg(feature = "csr")]
fn history_state_obj(index: usize) -> wasm_bindgen::JsValue {
    let obj = js_sys::Object::new();
    let _ = js_sys::Reflect::set(
        &obj,
        &wasm_bindgen::JsValue::from_str("vinkAdminIdx"),
        &wasm_bindgen::JsValue::from_f64(index as f64),
    );
    obj.into()
}

pub fn replace_browser_history(index: usize) {
    #[cfg(feature = "csr")]
    if let Ok(history) = window().history() {
        let url = window().location().href().ok();
        let _ = history.replace_state_with_url(&history_state_obj(index), "", url.as_deref());
    }
    #[cfg(not(feature = "csr"))]
    let _ = index;
}

pub fn push_browser_history(index: usize) {
    #[cfg(feature = "csr")]
    if let Ok(history) = window().history() {
        let url = window().location().href().ok();
        let _ = history.push_state_with_url(&history_state_obj(index), "", url.as_deref());
    }
    #[cfg(not(feature = "csr"))]
    let _ = index;
}

pub fn browser_back() -> bool {
    #[cfg(feature = "csr")]
    {
        window().history().and_then(|h| h.back()).is_ok()
    }
    #[cfg(not(feature = "csr"))]
    {
        false
    }
}

#[cfg(feature = "csr")]
pub fn read_popstate_index(ev: &web_sys::PopStateEvent) -> Option<usize> {
    let state = ev.state();
    if state.is_null() || state.is_undefined() {
        return None;
    }
    let val =
        js_sys::Reflect::get(&state, &wasm_bindgen::JsValue::from_str("vinkAdminIdx")).ok()?;
    val.as_f64().and_then(|n| {
        if n >= 0.0 && n.fract() == 0.0 {
            Some(n as usize)
        } else {
            None
        }
    })
}

pub fn read_scroll_top(id: &str) -> i32 {
    #[cfg(feature = "csr")]
    {
        document()
            .get_element_by_id(id)
            .map_or(0, |el| el.scroll_top())
    }
    #[cfg(not(feature = "csr"))]
    {
        let _ = id;
        0
    }
}

pub fn scroll_to_top(id: &str) {
    #[cfg(feature = "csr")]
    if let Some(el) = document().get_element_by_id(id) {
        el.set_scroll_top(0);
    }
    #[cfg(not(feature = "csr"))]
    let _ = id;
}

pub fn schedule_focus(target: FocusTarget) {
    #[cfg(feature = "csr")]
    {
        use wasm_bindgen::JsCast;
        request_animation_frame(move || {
            let FocusTarget::Element(id) = target;
            let el = document()
                .get_element_by_id(id)
                .or_else(|| document().get_element_by_id("adm-main"));
            if let Some(html) = el.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
                let options = web_sys::FocusOptions::new();
                options.set_prevent_scroll(true);
                let _ = html.focus_with_options(&options);
            }
        });
    }
    #[cfg(not(feature = "csr"))]
    let _ = target;
}

pub fn restore_scroll_and_focus_id(
    container_id: &'static str,
    scroll_top: i32,
    element_id: Option<String>,
    fallback_heading_id: &'static str,
) {
    #[cfg(feature = "csr")]
    {
        use wasm_bindgen::JsCast;
        request_animation_frame(move || {
            if let Some(container) = document().get_element_by_id(container_id) {
                container.set_scroll_top(scroll_top);
            }
            let target_el = element_id
                .as_deref()
                .and_then(|id| document().get_element_by_id(id))
                .or_else(|| document().get_element_by_id(fallback_heading_id));
            if let Some(html) = target_el.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
                let options = web_sys::FocusOptions::new();
                options.set_prevent_scroll(true);
                let _ = html.focus_with_options(&options);
            }
            // Re-assert scroll_top in case browser layout shifted on focus.
            if let Some(container) = document().get_element_by_id(container_id) {
                container.set_scroll_top(scroll_top);
            }
        });
    }
    #[cfg(not(feature = "csr"))]
    let _ = (container_id, scroll_top, element_id, fallback_heading_id);
}
