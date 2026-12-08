//! Host state for the Vink Admin draft: owns the fixture backend, route history,
//! re-authentication dialog and held-response queue for remaining drafts (#834–#836).
//! Pages read reactive projections and submit intents here; nothing talks to the network.

use std::sync::Arc;

use leptos::prelude::*;
use vink_ui::Tone;

use super::audit_host::AuditState;
use super::backend::{Backend, Failure, Op, Plan, Reply};
use super::fb_fixture;
use super::fb_model::{FbDetailState, FbInFlight, FbQueueState};
use super::fixture::RECENT_WINDOW;
use super::history::{Group, History, Route};
use super::mod_model::{
    AutomationState, ModInFlight, ModOp, ModReply, ModWriteArea, ModWriteTicket,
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
    pub recent: bool,
    pub hold: bool,
    pub mod_paused: bool,
    pub initial_plan: Plan,
    pub start: StartView,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartView {
    Moderation,
    Feedback,
    FeedbackDetail(&'static str),
    System,
    Audit,
}

impl ScenarioInit {
    pub fn for_scenario(scenario: &str) -> Self {
        match scenario {
            "moderation-paused" => Self {
                recent: false,
                hold: false,
                mod_paused: true,
                initial_plan: Plan::Normal,
                start: StartView::Moderation,
            },
            "feedback" => Self {
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                start: StartView::Feedback,
            },
            "feedback-detail" => Self {
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                start: StartView::FeedbackDetail(fb_fixture::ESCALATED_WORK_ID),
            },
            "feedback-empty" => Self {
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                start: StartView::Feedback,
            },
            "feedback-error" => Self {
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Disconnect,
                start: StartView::Feedback,
            },
            "feedback-session-expired" => Self {
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::SessionExpired,
                start: StartView::Feedback,
            },
            "feedback-permission-lost" => Self {
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::PermissionLost,
                start: StartView::Feedback,
            },
            "audit" => Self {
                start: StartView::Audit,
                ..Self::for_scenario("system")
            },
            "system" => Self {
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                start: StartView::System,
            },
            _ => Self {
                recent: true,
                hold: false,
                mod_paused: false,
                initial_plan: Plan::Normal,
                start: StartView::Moderation,
            },
        }
    }
}

fn initial_route_for(init: &ScenarioInit) -> Route {
    match init.start {
        StartView::Moderation => Route::Moderation,
        StartView::Feedback => Route::Feedback,
        StartView::FeedbackDetail(id) => Route::FeedbackDetail(id.into()),
        StartView::System => Route::System,
        StartView::Audit => Route::Audit,
    }
}

/// The fixture App for a scenario: `feedback-empty` starts with an empty Feedback inbox.
fn build_backend(scenario: &str, init: &ScenarioInit) -> Backend {
    let backend = Backend::new_with_moderation(init.recent, init.mod_paused);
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
    pub automation: RwSignal<Option<AutomationState>>,
    pub automation_loading: RwSignal<bool>,
    pub automation_notice: RwSignal<Option<CardNotice>>,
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
        let start_route = initial_route_for(&init);

        let host = Self {
            scenario,
            backend: StoredValue::new(backend),
            gate: RwSignal::new(Gate::Active),
            history: RwSignal::new(History::new(start_route)),
            automation: RwSignal::new(None),
            automation_loading: RwSignal::new(false),
            automation_notice: RwSignal::new(None),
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
            StartView::Moderation => self.load_moderation_hub(),
            StartView::Feedback => self.load_feedback(),
            StartView::FeedbackDetail(id) => self.reload_feedback(id),
            StartView::Audit => self.ensure_audit_loaded(),
            StartView::System => {}
        }
    }

    pub fn get() -> Self {
        expect_context::<Self>()
    }

    pub fn bump(self) {
        self.tick.update(|n| *n += 1);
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
        self.bump();
    }

    fn clear_sensitive_state(self) {
        self.automation.set(None);
        self.automation_loading.set(false);
        self.automation_notice.set(None);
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

    pub fn navigate_group(self, group: Group) {
        if self.gate.get_untracked() != Gate::Active {
            // Confirming Staff access after losing permission keeps the gate honest.
            if self.gate.get_untracked() == Gate::PermissionLost {
                return;
            }
        }
        let target = group.route();
        self.record_list_scroll();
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
        if target == Route::Moderation {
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

    /// Invoked by the `popstate` listener when the user clicks Back/Forward in the browser.
    #[cfg(feature = "csr")]
    pub fn apply_popstate(self, index: usize) {
        let Some(previous) = self.history.try_with_untracked(|h| h.current().clone()) else {
            return;
        };
        if matches!(previous, Route::Feedback | Route::Audit) {
            self.record_list_scroll();
        }
        let mut landed = None;
        self.history.update(|h| {
            if let Some(route) = h.go(index) {
                landed = Some(route.clone());
            }
        });
        let Some(route) = landed else { return };
        match route {
            Route::Members => {
                schedule_focus(FocusTarget::Element("members-heading"));
            }
            Route::Moderation => {
                self.ensure_moderation_loaded();
                schedule_focus(FocusTarget::Element("moderation-heading"));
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

    pub fn request_reauth(self, retry: Option<Callback<()>>) {
        self.reauth_retry.set_value(retry);
        self.reauth_open.set(true);
    }

    // ---- Moderation & AI automation configuration reads and mutations (PR 05) ----

    pub fn ensure_moderation_loaded(self) {
        if self.automation.with_untracked(Option::is_none)
            && !self.automation_loading.get_untracked()
        {
            self.load_automation();
        }
    }

    pub fn load_moderation_hub(self) {
        self.load_automation();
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

    pub fn apply_mod_reply(self, reply: &ModReply) {
        match reply {
            ModReply::Automation(state)
            | ModReply::SimulatedSubmission {
                automation: state, ..
            } => {
                self.automation.set(Some(*state));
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

    pub fn sign_in_again(self) {
        self.backend.update_value(Backend::sign_in);
        self.gate.set(Gate::Active);
        self.sync_facts();
        let current = self.history.with_untracked(|h| h.current().clone());
        match current {
            Route::Members => {}
            Route::Moderation => self.load_moderation_hub(),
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
        let start_route = initial_route_for(&init);
        self.backend.set_value(fresh);
        self.gate.set(Gate::Active);
        self.history.set(History::new(start_route));
        self.automation.set(None);
        self.automation_loading.set(false);
        self.automation_notice.set(None);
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
