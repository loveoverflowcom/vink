//! Host state for the Vink Admin draft: owns the fixture backend, list read model, route history,
//! in-flight write gate, last-seat flow, re-authentication dialog and held-response queue.
//! Pages read reactive projections and submit intents here; nothing talks to the network.

use std::sync::Arc;

use leptos::prelude::*;
use vink_ui::Tone;

use super::backend::{Backend, Failure, Id, Member, Op, Plan, Reply};
use super::fixture::{RECENT_WINDOW, VIEWER_ID};
use super::flow::{Action, FlowOwner, InFlight};
use super::history::{Group, History, Route};
use super::list::{ListState, Outcome, ReadTicket};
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
    pub initial_plan: Plan,
    pub initial_query: &'static str,
    pub start: StartView,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartView {
    Members,
    ViewerProfile,
    Moderation,
    Feedback,
    System,
}

impl ScenarioInit {
    pub fn for_scenario(scenario: &str) -> Self {
        match scenario {
            "loading" => Self {
                sole_seat: false,
                recent: true,
                hold: true,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::Members,
            },
            "no-results" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                initial_plan: Plan::Normal,
                initial_query: "không có thành viên nào",
                start: StartView::Members,
            },
            "error" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                initial_plan: Plan::Disconnect,
                initial_query: "",
                start: StartView::Members,
            },
            "reauth" => Self {
                sole_seat: false,
                recent: false,
                hold: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::Members,
            },
            "last-seat" => Self {
                sole_seat: true,
                recent: true,
                hold: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::ViewerProfile,
            },
            "session-expired" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                initial_plan: Plan::SessionExpired,
                initial_query: "",
                start: StartView::Members,
            },
            "permission-lost" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                initial_plan: Plan::PermissionLost,
                initial_query: "",
                start: StartView::Members,
            },
            "moderation" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::Moderation,
            },
            "feedback" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::Feedback,
            },
            "system" => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::System,
            },
            _ => Self {
                sole_seat: false,
                recent: true,
                hold: false,
                initial_plan: Plan::Normal,
                initial_query: "",
                start: StartView::Members,
            },
        }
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
    pub plan: RwSignal<Plan>,
    pub hold: RwSignal<bool>,
    pub held: RwSignal<Vec<HeldReply>>,
    next_held: RwSignal<u64>,
    pub reauth_open: RwSignal<bool>,
    pub reauth_retry: StoredValue<Option<Callback<()>>>,
    pub system_notice: RwSignal<Option<(Tone, String)>>,
    /// Bumped whenever the fixture backend clock, epoch or seats change.
    pub tick: RwSignal<u64>,
}

impl AdminHost {
    pub fn provide(scenario: &'static str) -> Self {
        let init = ScenarioInit::for_scenario(scenario);
        let backend = Backend::new(init.sole_seat, init.recent);
        let seats = backend.seats().len();
        let initial_profile = match init.start {
            StartView::ViewerProfile => backend.member(VIEWER_ID).cloned(),
            _ => None,
        };
        let start_route = match init.start {
            StartView::Members => Route::Members,
            StartView::ViewerProfile => Route::Profile(VIEWER_ID.into()),
            StartView::Moderation => Route::Moderation,
            StartView::Feedback => Route::Feedback,
            StartView::System => Route::System,
        };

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
            plan: RwSignal::new(init.initial_plan),
            hold: RwSignal::new(init.hold),
            held: RwSignal::new(Vec::new()),
            next_held: RwSignal::new(0),
            reauth_open: RwSignal::new(false),
            reauth_retry: StoredValue::new(None),
            system_notice: RwSignal::new(None),
            tick: RwSignal::new(0),
        };
        provide_context(host);
        replace_browser_history(0);
        // Kick off initial list read when starting on Members.
        if init.start == StartView::Members {
            host.search(init.initial_query);
        }
        host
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

    /// Handle session/permission termination cleanly, clearing any member data from screen.
    pub fn handle_gate_failure(self, failure: &Failure) -> bool {
        match failure {
            Failure::SessionExpired => {
                self.list.update(ListState::clear);
                self.profile.set(None);
                self.flow.update(FlowOwner::close);
                self.reauth_open.set(false);
                self.reauth_retry.set_value(None);
                self.gate.set(Gate::SessionExpired);
                log("admin · phiên Staff hết hạn (401)");
                true
            }
            Failure::StaffIneligible => {
                self.list.update(ListState::clear);
                self.profile.set(None);
                self.flow.update(FlowOwner::close);
                self.reauth_open.set(false);
                self.reauth_retry.set_value(None);
                self.gate.set(Gate::PermissionLost);
                log("admin · mất quyền Staff (403 staff_ineligible)");
                true
            }
            _ => false,
        }
    }

    // ---- Navigation & History ----

    fn record_list_scroll(self) {
        if matches!(
            self.history.with_untracked(|h| h.current().clone()),
            Route::Members
        ) {
            let top = read_scroll_top("adm-main");
            self.list.update(|l| l.scroll_top = top);
        }
    }

    fn leave_last_seat_if_needed(self, next: &Route) {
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
        if matches!(previous, Route::Members) {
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
            Route::Moderation => schedule_focus(FocusTarget::Element("moderation-heading")),
            Route::Feedback => schedule_focus(FocusTarget::Element("feedback-heading")),
            Route::System => schedule_focus(FocusTarget::Element("system-heading")),
        }
    }

    fn restore_members_context(self) {
        let (scroll_top, focus_id) = self
            .list
            .with_untracked(|l| (l.scroll_top, l.focus.clone()));
        restore_scroll_and_focus("adm-main", scroll_top, focus_id);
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
            _ => {}
        }
        log("admin fixture · đã đăng nhập lại phiên Staff mới");
    }

    pub fn reset_fixture(self) {
        let init = ScenarioInit::for_scenario(self.scenario);
        let fresh = Backend::new(init.sole_seat, init.recent);
        let seats = fresh.seats().len();
        let initial_profile = match init.start {
            StartView::ViewerProfile => fresh.member(VIEWER_ID).cloned(),
            _ => None,
        };
        let start_route = match init.start {
            StartView::Members => Route::Members,
            StartView::ViewerProfile => Route::Profile(VIEWER_ID.into()),
            StartView::Moderation => Route::Moderation,
            StartView::Feedback => Route::Feedback,
            StartView::System => Route::System,
        };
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
        self.plan.set(init.initial_plan);
        self.hold.set(init.hold);
        self.held.set(Vec::new());
        self.reauth_open.set(false);
        self.reauth_retry.set_value(None);
        self.system_notice.set(None);
        self.bump();
        replace_browser_history(0);
        if init.start == StartView::Members {
            self.search(init.initial_query);
        }
        log(format!(
            "admin fixture · đặt lại kịch bản {}",
            self.scenario
        ));
    }
}

pub fn failure_message(failure: &Failure) -> String {
    match failure {
        Failure::Network => {
            "Chưa kết nối được tới máy chủ. Kiểm tra kết nối rồi thử lại.".into()
        }
        Failure::Uncertain => {
            "Mất kết nối trong lúc ghi — chưa rõ thay đổi đã lưu hay chưa. Đọc lại hồ sơ trước khi quyết định tiếp."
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
        Failure::Conflict(code) => {
            format!("Dữ liệu vừa thay đổi ({code}). Đọc lại hồ sơ trước khi thử tiếp.")
        }
        Failure::NotFound => {
            "Đối tượng hoặc quyền tương ứng không còn tồn tại (có thể vừa bị thu hồi hoặc xóa). Hồ sơ đã được đọc lại."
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
                .or_else(|| document().get_element_by_id("members-heading"));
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

pub fn restore_scroll_and_focus(container_id: &'static str, scroll_top: i32, focus_id: Option<Id>) {
    #[cfg(feature = "csr")]
    {
        use wasm_bindgen::JsCast;
        request_animation_frame(move || {
            if let Some(container) = document().get_element_by_id(container_id) {
                container.set_scroll_top(scroll_top);
            }
            let target_el = focus_id
                .as_deref()
                .and_then(|pid| document().get_element_by_id(&format!("member-link-{pid}")))
                .or_else(|| document().get_element_by_id("members-heading"));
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
    let _ = (container_id, scroll_top, focus_id);
}
