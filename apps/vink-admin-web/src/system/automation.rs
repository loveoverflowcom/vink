//! `AutomationPanel` on `/moderation` (#882 AC-01/AC-02): the Works review policy
//! (AI · Thủ công · Kết hợp, USER-05), the evaluator readiness the App reports and the MOD-14
//! emergency switch, shown apart. The App decides every change; the panel sends one intent at
//! a time and reads the record again after each one.

use leptos::prelude::*;
use vink_ui::{
    ActionState, Button, ButtonVariant, ChoiceOption, Dialog, DialogRole, DismissPolicy,
    DismissReason, FieldVariant, Icon, IconName, InlineNotice, RadioGroup, RadioVariant, Radius,
    Space, Stack, Surface, SurfaceTone, Text, TextField, TextInput, TextTone, Tone, TypeRole,
};

use super::state::{
    AutomationCommand, AutomationIntent, POLICIES, mode_label, parse_policy, policy_help,
    policy_key, policy_label, readiness_key, readiness_label, reason_error, routing_label,
    routing_reason,
};
use crate::api::{self, Automation, Failure};
use crate::reauth::Reauth;
use crate::session::AdminSession;

/// Read tickets: a read or write answer applies only if no newer read or write began after it.
#[derive(Clone, Copy)]
struct Tickets(StoredValue<u64>);

impl Tickets {
    fn next(self) -> u64 {
        let mut issued = 0;
        self.0.update_value(|seq| {
            *seq += 1;
            issued = *seq;
        });
        issued
    }

    fn current(self, ticket: u64) -> bool {
        self.0.get_value() == ticket
    }
}

#[component]
pub fn AutomationPanel() -> impl IntoView {
    let session = AdminSession::get();
    let reauth = Reauth::get();
    let state = RwSignal::new(None::<Automation>);
    let load_error = RwSignal::new(None::<String>);
    let reading = RwSignal::new(false);
    let notice = RwSignal::new(None::<(Tone, String)>);
    let confirm = RwSignal::new(None::<AutomationIntent>);
    let reason = RwSignal::new(String::new());
    let reason_error_text = RwSignal::new(None::<String>);
    let pending = RwSignal::new(false);
    // None follows the App's policy; Some is the Admin's unapplied choice.
    let policy_choice = RwSignal::new(None::<api::WorkReviewPolicy>);
    let tickets = Tickets(StoredValue::new(0));

    // Reads the record. `after_write` keeps the written state visible if the read fails.
    let read = move |after_write: Option<AutomationIntent>| {
        let Some(scope) = session.scope() else { return };
        let ticket = tickets.next();
        load_error.set(None);
        reading.set(true);
        leptos::task::spawn_local(async move {
            let reply = api::read_automation().await;
            if state.is_disposed()
                || session.scope().as_ref() != Some(&scope)
                || !tickets.current(ticket)
            {
                return;
            }
            reading.set(false);
            match reply {
                Ok(automation) => {
                    if let Some(intent) = after_write
                        && intent.changes(&automation)
                    {
                        // Someone else changed it right after this write: say so, show theirs.
                        notice.set(Some((Tone::Warning, Failure::Conflict.message())));
                    }
                    state.set(Some(automation));
                }
                Err(failure) => {
                    if failure.ends_session() {
                        session.refused(&failure);
                        return;
                    }
                    if after_write.is_some() && state.with_untracked(Option::is_some) {
                        notice.set(Some((
                            Tone::Warning,
                            format!(
                                "Đã lưu thay đổi nhưng chưa đọc lại được trạng thái. {}",
                                failure.message()
                            ),
                        )));
                        load_error.set(Some(
                            "Trạng thái hiển thị là phản hồi của lần lưu; hãy đọc lại để xác nhận."
                                .into(),
                        ));
                    } else {
                        state.set(None);
                        load_error.set(Some(failure.message()));
                    }
                }
            }
        });
    };
    read(None);

    let finish = move |intent: AutomationIntent, reply: Result<Automation, Failure>| {
        pending.set(false);
        match reply {
            Ok(next) => {
                confirm.set(None);
                reason.set(String::new());
                policy_choice.set(None);
                notice.set(Some((Tone::Success, intent.success_message())));
                // A read still in flight began before this write and must not overwrite it.
                tickets.next();
                state.set(Some(next));
                read(Some(intent));
            }
            Err(failure) if failure.write_outcome_uncertain() || failure.is_state_conflict() => {
                confirm.set(None);
                policy_choice.set(None);
                state.set(None);
                let message = if failure.write_outcome_uncertain() {
                    "Chưa rõ thao tác đã được lưu hay chưa. Hệ thống đang đọc lại trạng thái."
                        .into()
                } else {
                    failure.message()
                };
                notice.set(Some((Tone::Warning, message)));
                read(None);
            }
            Err(failure) => {
                if failure.ends_session() {
                    session.refused(&failure);
                    return;
                }
                notice.set(Some((Tone::Error, failure.message())));
            }
        }
    };

    let retry_after_step_up = move |command: AutomationCommand| {
        let Some(scope) = session.scope() else { return };
        let ticket = tickets.next();
        pending.set(true);
        leptos::task::spawn_local(async move {
            let latest = api::read_automation().await;
            if state.is_disposed() || session.scope().as_ref() != Some(&scope) {
                return;
            }
            match latest {
                Ok(latest)
                    if command
                        .intent
                        .still_applies(command.expected_version, &latest) =>
                {
                    let reply = command.send().await;
                    if !state.is_disposed() && session.scope().as_ref() == Some(&scope) {
                        finish(command.intent, reply);
                    }
                }
                Ok(latest) => {
                    pending.set(false);
                    if tickets.current(ticket) {
                        state.set(Some(latest));
                    }
                    policy_choice.set(None);
                    notice.set(Some((Tone::Warning, Failure::Conflict.message())));
                }
                Err(failure) => {
                    pending.set(false);
                    if failure.ends_session() {
                        session.refused(&failure);
                        return;
                    }
                    state.set(None);
                    load_error.set(Some(failure.message()));
                }
            }
        });
    };

    let submit = move |intent: AutomationIntent| {
        if pending.get_untracked() || reading.get_untracked() {
            return;
        }
        let (Some(current), Some(scope)) = (state.get_untracked(), session.scope()) else {
            return;
        };
        let note = reason.get_untracked().trim().to_owned();
        if let Some(error) = reason_error(&note) {
            reason_error_text.set(Some(error.into()));
            return;
        }
        let command = AutomationCommand::new(intent, current.version, note);
        reason_error_text.set(None);
        pending.set(true);
        notice.set(None);
        leptos::task::spawn_local(async move {
            let reply = command.send().await;
            if state.is_disposed() || session.scope().as_ref() != Some(&scope) {
                return;
            }
            if reply.as_ref().err() != Some(&Failure::Reauthenticate) {
                finish(intent, reply);
                return;
            }
            pending.set(false);
            confirm.set(None);
            reauth.request(Some(Callback::new(move |_| {
                retry_after_step_up(command.clone())
            })));
        });
    };

    let busy = Signal::derive(move || pending.get() || reading.get());
    let action_state = Signal::derive(move || {
        if pending.get() {
            ActionState::pending("Đang lưu")
        } else if reading.get() {
            ActionState::pending("Đang đọc lại")
        } else {
            ActionState::Enabled
        }
    });
    let enabled = move || state.with(|s| s.as_ref().is_some_and(|s| s.mode == "enabled"));
    let server_policy = move || state.with(|s| s.as_ref().and_then(|s| s.work_review_policy));
    let shown_policy = Signal::derive(move || {
        policy_choice
            .get()
            .or_else(server_policy)
            .map(|p| policy_key(p).to_owned())
    });
    let policy_changed = Signal::derive(move || {
        policy_choice
            .get()
            .is_some_and(|choice| Some(choice) != server_policy())
    });
    let policy_options = StoredValue::new(
        POLICIES
            .into_iter()
            .map(|policy| ChoiceOption::new(policy_key(policy), policy_label(policy)))
            .collect::<Vec<_>>(),
    );

    let confirm_title = Signal::derive(move || {
        confirm
            .get()
            .map(AutomationIntent::confirm_title)
            .unwrap_or_default()
    });
    let confirm_context = Signal::derive(move || {
        confirm
            .get()
            .map(AutomationIntent::confirm_context)
            .unwrap_or_default()
    });

    let paused = move || state.with(|s| s.as_ref().is_some_and(|s| s.mode == "paused"));
    // R2 04/05 keep the mode card compact; the policy switch opens on request.
    let policy_open = RwSignal::new(false);
    let reason_count = Signal::derive(move || {
        format!(
            "{}/{}",
            reason.with(|s| s.trim().chars().count()),
            crate::moderation::state::MAX_DECISION_REASON
        )
    });

    view! {
        <div id="mod-automation" class="vk-admin-auto-strip">
            <Show when=paused>
                <div class="vk-admin-emergency-banner" role="alert">
                    <span class="vk-admin-emergency-banner__icon" aria-hidden="true">
                        <Icon name=IconName::Error />
                    </span>
                    <div class="vk-admin-emergency-banner__body">
                        <p class="vk-admin-emergency-banner__title">"Đang dừng khẩn tự động (MOD-14)"</p>
                        <p class="vk-admin-emergency-banner__desc">
                            "Mọi lượt gửi tác phẩm mới được chuyển sang hàng chờ người duyệt cho tới khi bật lại."
                        </p>
                    </div>
                    <div id="mod-emergency-controls" class="vk-admin-auto-strip__actions">
                        <Button
                            id="automation-resume"
                            variant=ButtonVariant::Tonal
                            state=action_state
                            has_popup="dialog"
                            on_press=move |_| {
                                if !busy.get_untracked() {
                                    confirm.set(Some(AutomationIntent::Resume));
                                }
                            }
                        >"Tiếp tục tự động"</Button>
                    </div>
                </div>
            </Show>

            <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Cấu hình tự động duyệt">
                <Stack gap=Space::S4>
                    <div class="vk-admin-auto-strip__head">
                        <div class="vk-admin-auto-strip__summary">
                            <Text role=TypeRole::Caption tone=TextTone::Muted>"Chế độ duyệt tác phẩm"</Text>
                            {move || match state.get() {
                                None if load_error.with(Option::is_none) => view! {
                                    <p role="status" class="vk-ui-visually-hidden">"Đang đọc trạng thái tự động duyệt…"</p>
                                }.into_any(),
                                None => ().into_any(),
                                Some(automation) => {
                                    let policy = automation.work_review_policy;
                                    view! {
                                        <dl
                                            id="automation-status"
                                            class="vk-admin-auto-strip__meta"
                                            data-reading=move || if reading.get() { "true" } else { "false" }
                                        >
                                            <dt>"Chế độ duyệt Works"</dt>
                                            <dd id="automation-policy" data-policy=policy.map_or("unknown", policy_key)>
                                                <strong>{policy.map_or_else(|| "Máy chủ chưa báo".to_owned(), |p| policy_label(p).to_owned())}</strong>
                                            </dd>
                                            <dt>"Evaluator"</dt>
                                            <dd
                                                id="automation-readiness"
                                                class="vk-admin-summary"
                                                data-readiness=readiness_key(automation.evaluator_readiness)
                                            >
                                                {format!("· {}", readiness_label(automation.evaluator_readiness))}
                                            </dd>
                                            <dt>"Lượt gửi Works mới đi tới"</dt>
                                            <dd
                                                id="automation-routing"
                                                class="vk-admin-pill"
                                                data-routing=automation.work_routing.clone().unwrap_or_default()
                                            >
                                                {routing_label(automation.work_routing.as_deref())}
                                            </dd>
                                            <dt>"Công tắc MOD-14"</dt>
                                            <dd
                                                id="automation-mode"
                                                class="vk-admin-pill"
                                                data-kind=if automation.mode == "paused" { "warn" } else { "neutral" }
                                                data-mode=automation.mode.clone()
                                                data-version=automation.version
                                            >
                                                {format!("{} · v{}", mode_label(&automation.mode), automation.version)}
                                            </dd>
                                        </dl>
                                    }.into_any()
                                }
                            }}
                        </div>

                        <div class="vk-admin-auto-strip__actions">
                            <Show when=enabled>
                                <span class="vk-admin-summary">"Chưa bật dừng khẩn"</span>
                                <div id="mod-emergency-controls" class="vk-admin-actions">
                                    <Button
                                        id="automation-pause"
                                        variant=ButtonVariant::Danger
                                        leading=IconName::Error
                                        state=action_state
                                        has_popup="dialog"
                                        on_press=move |_| {
                                            if !busy.get_untracked() {
                                                confirm.set(Some(AutomationIntent::Pause));
                                            }
                                        }
                                    >"Dừng khẩn"</Button>
                                </div>
                            </Show>
                            <Button
                                id="automation-read"
                                variant=ButtonVariant::Text
                                leading=IconName::Refresh
                                state=Signal::derive(move || if reading.get() {
                                    ActionState::pending("Đang đọc")
                                } else {
                                    ActionState::Enabled
                                })
                                on_press=move |_| {
                                    notice.set(None);
                                    read(None);
                                }
                            >"Đọc lại"</Button>
                            <Show when=move || state.with(Option::is_some)>
                                <Button
                                    id="automation-policy-toggle"
                                    variant=ButtonVariant::Text
                                    expanded=Signal::derive(move || policy_open.get())
                                    on_press=move |_| policy_open.update(|open| *open = !*open)
                                >"Đổi chế độ"</Button>
                            </Show>
                        </div>
                    </div>

                    {move || load_error.get().map(|message| view! {
                        <InlineNotice tone=Tone::Error message />
                    })}

                    <div id="mod-automation-notice" role="status" aria-live="polite">
                        {move || notice.get().map(|(tone, message)| view! {
                            <InlineNotice tone message />
                        })}
                    </div>

                    {move || state.get().and_then(|automation| routing_reason(&automation)).map(|message| view! {
                        <p id="automation-routing-reason" class="vk-admin-summary">{message}</p>
                    })}

                    <Show when=move || policy_open.get() && state.with(Option::is_some)>
                        <div id="mod-policy-controls" class="vk-admin-auto-strip__policy">
                            <RadioGroup
                                id="automation-policy-choice"
                                legend="Đổi chế độ duyệt Works"
                                options=policy_options.get_value()
                                value=shown_policy
                                variant=RadioVariant::Segmented
                                disabled=busy
                                help="Thủ công dùng phiên hiện tại; AI hoặc Kết hợp cần xác thực trong 5 phút. Nhận xét luôn duyệt thủ công/hậu kiểm."
                                on_change=Callback::new(move |raw: String| {
                                    policy_choice.set(parse_policy(&raw));
                                })
                            />
                            {move || policy_choice.get().map(|policy| view! {
                                <Text role=TypeRole::Caption tone=TextTone::Muted>{policy_help(policy)}</Text>
                            })}
                            <Show when=move || policy_changed.get()>
                                <div class="vk-admin-actions">
                                    <Button
                                        id="automation-policy-apply"
                                        variant=ButtonVariant::Tonal
                                        state=action_state
                                        has_popup="dialog"
                                        on_press=move |_| {
                                            if let Some(policy) = policy_choice.get_untracked()
                                                && !busy.get_untracked()
                                            {
                                                confirm.set(Some(AutomationIntent::Policy(policy)));
                                            }
                                        }
                                    >"Áp dụng chế độ"</Button>
                                    <Button
                                        id="automation-policy-reset"
                                        variant=ButtonVariant::Text
                                        on_press=move |_| policy_choice.set(None)
                                    >"Bỏ chọn"</Button>
                                </div>
                            </Show>
                        </div>
                    </Show>
                </Stack>
            </Surface>
        </div>
        <Dialog
            id="automation-confirm"
            open=Signal::derive(move || confirm.get().is_some())
            role=DialogRole::AlertDialog
            title=confirm_title
            context=confirm_context
            dismiss=DismissPolicy::EscapeOnly
            block_dismiss=Signal::derive(move || pending.get())
            on_dismiss=move |_: DismissReason| {
                reason_error_text.set(None);
                confirm.set(None);
            }
            actions=move || view! {
                <Button id="automation-cancel" variant=ButtonVariant::Text
                    on_press=move |_| {
                        if !pending.get_untracked() {
                            reason_error_text.set(None);
                            confirm.set(None);
                        }
                    }>"Hủy"</Button>
                <Button id="automation-confirm-action" state=action_state
                    variant=Signal::derive(move || if confirm.get().is_some_and(AutomationIntent::danger) {
                        ButtonVariant::Danger
                    } else {
                        ButtonVariant::Filled
                    })
                    on_press=move |_| {
                        if let Some(intent) = confirm.get_untracked() {
                            submit(intent);
                        }
                    }>"Xác nhận"</Button>
            }
        >
            <div id="automation-confirm-body"
                data-intent=move || confirm.get().map(AutomationIntent::key)
                data-step-up=move || confirm.get().map(|i| if i.requires_step_up() { "true" } else { "false" })>
                <Stack gap=Space::S1>
                    <TextField id="automation-reason" label="Lý do" variant=FieldVariant::Underline value=reason required=true
                        max_length=240 help="Một dòng, tối đa 240 ký tự; được lưu vào nhật ký quản trị."
                        error=reason_error_text
                        on_input=move |input: TextInput| reason.set(input.value) />
                    <p class="vk-admin-char-count">{move || reason_count.get()}</p>
                </Stack>
            </div>
        </Dialog>
    }
}
