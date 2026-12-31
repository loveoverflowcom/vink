//! `AutomationPanel` on `/moderation` (#882 AC-01/AC-02): the Works review policy
//! (AI · Thủ công · Kết hợp, USER-05), the evaluator readiness the App reports and the MOD-14
//! emergency switch, shown apart. Tổng quan reuses the paused banner and its dialog (#1353). The
//! App decides every change; a desk sends one intent at a time and reads the record again after
//! each one.

use leptos::prelude::*;
use vink_ui::{
    ActionState, Button, ButtonVariant, ChoiceOption, Dialog, DialogRole, DismissPolicy,
    DismissReason, Icon, IconName, InlineNotice, RadioGroup, RadioVariant, Radius, Space, Stack,
    Surface, SurfaceTone, Text, TextTone, Tone, TypeRole,
};

use super::state::{
    AutomationCommand, AutomationIntent, POLICIES, mode_label, parse_policy, policy_help,
    policy_key, policy_label, readiness_key, readiness_label, routing_label, routing_reason,
};
use crate::api::{self, Automation, Failure};
use crate::ask::{AUTOMATION_REASON as REASON, Ask};
use crate::drafts::{Drafts, dialog_key};
use crate::moderation::shared::{AskField, OptionCard, OptionCards};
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

/// Unsent reasons of these dialogs are kept together, whichever page opened them.
const PLACE: &str = "automation";

/// The automation record and the one change that may be under way. `/moderation` and Tổng quan
/// each hold one: both can start the resume dialog, and both show what the App answered.
#[derive(Clone, Copy)]
pub struct AutomationDesk {
    session: AdminSession,
    reauth: Reauth,
    drafts: Drafts,
    state: RwSignal<Option<Automation>>,
    load_error: RwSignal<Option<String>>,
    reading: RwSignal<bool>,
    notice: RwSignal<Option<(Tone, String)>>,
    confirm: RwSignal<Option<AutomationIntent>>,
    pending: RwSignal<bool>,
    /// None follows the App's policy; Some is the Admin's unapplied choice.
    policy_choice: RwSignal<Option<api::WorkReviewPolicy>>,
    tickets: Tickets,
}

impl AutomationDesk {
    /// Starts the first read.
    pub fn open() -> Self {
        let desk = Self {
            session: AdminSession::get(),
            reauth: Reauth::get(),
            drafts: Drafts::get(),
            state: RwSignal::new(None),
            load_error: RwSignal::new(None),
            reading: RwSignal::new(false),
            notice: RwSignal::new(None),
            confirm: RwSignal::new(None),
            pending: RwSignal::new(false),
            policy_choice: RwSignal::new(None),
            tickets: Tickets(StoredValue::new(0)),
        };
        desk.read(None);
        desk
    }

    fn paused(self) -> bool {
        self.state
            .with(|s| s.as_ref().is_some_and(|s| s.mode == "paused"))
    }

    fn busy(self) -> Signal<bool> {
        Signal::derive(move || self.pending.get() || self.reading.get())
    }

    pub fn action_state(self) -> Signal<ActionState> {
        Signal::derive(move || {
            if self.pending.get() {
                ActionState::pending("Đang lưu")
            } else if self.reading.get() {
                ActionState::pending("Đang đọc lại")
            } else {
                ActionState::Enabled
            }
        })
    }

    /// “Đổi chế độ duyệt” from a page without its own switch: the dialog starts at the mode the
    /// App reports and waits for another one.
    pub fn ask_policy(self) {
        if let Some(current) = self.state.with_untracked(|s| s.clone()) {
            let policy = current
                .work_review_policy
                .unwrap_or(api::WorkReviewPolicy::Human);
            self.ask(AutomationIntent::Policy(policy));
        }
    }

    /// Changes whenever the App answered with another version of the record.
    pub fn version(self) -> Memo<Option<i64>> {
        Memo::new(move |_| self.state.with(|s| s.as_ref().map(|s| s.version)))
    }

    /// Whether the open dialog asks for something the App would not refuse as unchanged.
    fn would_change(self) -> bool {
        match (self.confirm.get(), self.state.get()) {
            (Some(intent), Some(current)) => intent.changes(&current),
            _ => true,
        }
    }

    fn ask(self, intent: AutomationIntent) {
        if !self.busy().get_untracked() {
            self.confirm.set(Some(intent));
        }
    }

    /// Reads the record. `after_write` keeps the written state visible if the read fails.
    fn read(self, after_write: Option<AutomationIntent>) {
        let Self {
            session,
            state,
            load_error,
            reading,
            notice,
            tickets,
            ..
        } = self;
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
    }

    fn finish(self, intent: AutomationIntent, reply: Result<Automation, Failure>) {
        let Self {
            session,
            drafts,
            state,
            notice,
            confirm,
            pending,
            policy_choice,
            tickets,
            ..
        } = self;
        pending.set(false);
        match reply {
            Ok(next) => {
                confirm.set(None);
                drafts.forget_dialogs(PLACE);
                policy_choice.set(None);
                notice.set(Some((Tone::Success, intent.success_message())));
                // A read still in flight began before this write and must not overwrite it.
                tickets.next();
                state.set(Some(next));
                self.read(Some(intent));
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
                self.read(None);
            }
            Err(failure) => {
                if failure.ends_session() {
                    session.refused(&failure);
                    return;
                }
                notice.set(Some((Tone::Error, failure.message())));
            }
        }
    }

    /// After the second sign-in: read the record again and send the confirmed command once,
    /// only while it is still the version the Admin confirmed against.
    fn replay(self, command: AutomationCommand) {
        let Self {
            session,
            state,
            load_error,
            notice,
            pending,
            policy_choice,
            tickets,
            ..
        } = self;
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
                        self.finish(command.intent, reply);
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
    }

    fn submit(self, intent: AutomationIntent, note: String) {
        let Self {
            session,
            reauth,
            state,
            reading,
            notice,
            confirm,
            pending,
            ..
        } = self;
        if pending.get_untracked() || reading.get_untracked() {
            return;
        }
        let (Some(current), Some(scope)) = (state.get_untracked(), session.scope()) else {
            return;
        };
        let command = AutomationCommand::new(intent, current.version, note);
        pending.set(true);
        notice.set(None);
        leptos::task::spawn_local(async move {
            let reply = command.send().await;
            if state.is_disposed() || session.scope().as_ref() != Some(&scope) {
                return;
            }
            if reply.as_ref().err() != Some(&Failure::Reauthenticate) {
                self.finish(intent, reply);
                return;
            }
            pending.set(false);
            confirm.set(None);
            reauth.request(
                &intent.task(),
                intent.ask().act(),
                Callback::new(move |_| self.replay(command.clone())),
            );
        });
    }
}

/// “Đang dừng tự động duyệt” with the way to resume it, at the top of the page. Renders nothing
/// while automation runs or its state is unknown.
#[component]
pub fn PausedBanner(desk: AutomationDesk) -> impl IntoView {
    view! {
        <Show when=move || desk.paused()>
            <div class="vk-admin-emergency-banner" role="alert">
                <p class="vk-admin-emergency-banner__title">
                    <Icon name=IconName::Warning />
                    <span>"Đang dừng tự động duyệt"</span>
                </p>
                <div class="vk-admin-auto-strip__actions">
                    <Button
                        id="automation-resume"
                        variant=ButtonVariant::Tonal
                        state=desk.action_state()
                        has_popup="dialog"
                        on_press=move |_| desk.ask(AutomationIntent::Resume)
                    >"Chạy lại"</Button>
                </div>
            </div>
        </Show>
    }
}

/// What the last change led to. The region stays mounted, so the result is read out.
#[component]
pub fn AutomationNotice(desk: AutomationDesk) -> impl IntoView {
    view! {
        <div id="mod-automation-notice" role="status" aria-live="polite">
            {move || desk.notice.get().map(|(tone, message)| view! {
                <InlineNotice tone message />
            })}
        </div>
    }
}

/// From the least to the most human work, as the dialog lists them.
const DIALOG_POLICIES: [api::WorkReviewPolicy; 3] = [
    api::WorkReviewPolicy::Ai,
    api::WorkReviewPolicy::Hybrid,
    api::WorkReviewPolicy::Human,
];

/// The one confirmation of an automation change.
#[component]
pub fn AutomationDialog(desk: AutomationDesk) -> impl IntoView {
    let confirm = desk.confirm;
    let pending = desk.pending;
    let ask = Memo::new(move |_| confirm.get().map(AutomationIntent::ask));
    let text = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let draft =
        Signal::derive(move || ask.with(|ask| ask.as_ref().map(|ask| dialog_key(PLACE, ask))));
    desk.drafts.keep(draft, text);
    let close = move || {
        if let Some(key) = draft.get_untracked() {
            desk.drafts.forget(&key);
        }
        error.set(None);
        confirm.set(None);
    };
    let submit = move || {
        let Some(intent) = confirm.get_untracked() else {
            return;
        };
        let raw = text.get_untracked();
        if let Some(message) = REASON.error(&raw) {
            error.set(Some(message));
            return;
        }
        error.set(None);
        desk.submit(intent, raw.trim().to_owned());
    };
    view! {
        <Dialog
            id="automation-confirm"
            open=Signal::derive(move || confirm.with(Option::is_some))
            role=DialogRole::AlertDialog
            icon=IconName::Warning
            icon_tone=vink_ui::DialogIconTone::Danger
            title=Signal::derive(move || ask.with(|ask| ask.as_ref().map(Ask::title)).unwrap_or_default())
            context=Signal::derive(move || ask.with(|ask| ask.as_ref().map(Ask::consequence)).unwrap_or_default())
            dismiss=DismissPolicy::EscapeOnly
            block_dismiss=pending
            on_dismiss=move |_: DismissReason| close()
            actions=move || view! {
                <Button id="automation-cancel" variant=ButtonVariant::Tonal
                    state=Signal::derive(move || if pending.get() {
                        ActionState::disabled("Đang gửi")
                    } else {
                        ActionState::Enabled
                    })
                    on_press=move |_| if !pending.get_untracked() { close() }>"Hủy"</Button>
                <Button id="automation-confirm-action"
                    state=Signal::derive(move || {
                        let state = desk.action_state().get();
                        if matches!(state, ActionState::Enabled) && !desk.would_change() {
                            ActionState::Disabled { reason: None }
                        } else {
                            state
                        }
                    })
                    variant=Signal::derive(move || if ask.with(|ask| ask.as_ref().is_some_and(Ask::danger)) {
                        ButtonVariant::Danger
                    } else {
                        ButtonVariant::Filled
                    })
                    on_press=move |_| submit()>{move || ask.with(|ask| ask.as_ref().map(Ask::confirm))}</Button>
            }
        >
            <div id="automation-confirm-body"
                data-intent=move || confirm.get().map(AutomationIntent::key)
                data-step-up=move || confirm.get().map(|i| if i.requires_step_up() { "true" } else { "false" })>
                <Stack gap=Space::S3>
                    {move || (ask.get() == Some(Ask::ReviewPolicy)).then(|| view! {
                        <OptionCards
                            id="automation-policy-option"
                            legend="Chế độ duyệt tác phẩm"
                            legend_hidden=true
                            options=DIALOG_POLICIES.into_iter().map(|policy| OptionCard {
                                key: policy_key(policy),
                                label: policy_label(policy),
                                detail: policy_help(policy),
                            }).collect()
                            value=Signal::derive(move || confirm.with(|intent| match intent {
                                Some(AutomationIntent::Policy(policy)) => Some(policy_key(*policy).to_owned()),
                                _ => None,
                            }))
                            disabled=pending
                            on_change=Callback::new(move |key: &'static str| {
                                confirm.set(parse_policy(key).map(AutomationIntent::Policy));
                            })
                        />
                    })}
                    <AskField id="automation-reason" field=REASON text error />
                </Stack>
            </div>
        </Dialog>
    }
}

#[component]
pub fn AutomationPanel() -> impl IntoView {
    let desk = AutomationDesk::open();
    let AutomationDesk {
        state,
        load_error,
        reading,
        notice,
        policy_choice,
        ..
    } = desk;
    let busy = desk.busy();
    let action_state = desk.action_state();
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

    // R2 04/05 keep the mode card compact; the policy switch opens on request.
    let policy_open = RwSignal::new(false);

    view! {
        <div id="mod-automation" class="vk-admin-auto-strip">
            <PausedBanner desk />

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
                                        on_press=move |_| desk.ask(AutomationIntent::Pause)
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
                                    desk.read(None);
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

                    <AutomationNotice desk />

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
                                            if let Some(policy) = policy_choice.get_untracked() {
                                                desk.ask(AutomationIntent::Policy(policy));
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
        <AutomationDialog desk />
    }
}
