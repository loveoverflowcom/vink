//! `AutomationPanel` on `/moderation` (#882 AC-01/AC-02): the Works review policy
//! (AI · Thủ công · Kết hợp, USER-05) with what it means now, and the MOD-14 emergency switch.
//! Tổng quan reuses the paused banner and its dialog (#1353), Hệ thống the policy dialog. The App
//! decides every change; a desk sends one intent at a time and reads the record again after each
//! one.

use leptos::prelude::*;
use vink_ui::{
    ActionState, Button, ButtonVariant, ChoiceOption, Dialog, DialogRole, DismissPolicy,
    DismissReason, Icon, IconName, IconSize, InlineNotice, RadioGroup, RadioVariant,
    RecoveryAction, RecoveryIntent, Space, Stack, Tone,
};

use super::state::{
    AutomationCommand, AutomationIntent, parse_policy, policy_help, policy_key, policy_label,
    readiness_key, review_note,
};
use crate::api::{self, Automation, Failure};
use crate::ask::{AUTOMATION_REASON as REASON, Ask};
use crate::drafts::{Drafts, dialog_key};
use crate::moderation::shared::AskField;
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

    /// “Đọc lại” of the page that shows this record.
    pub fn reload(self) {
        self.notice.set(None);
        self.read(None);
    }

    pub fn reading(self) -> Signal<bool> {
        self.reading.into()
    }

    /// “Đổi chế độ”: the dialog starts at the mode the App reports and waits for another one.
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
            tickets,
            ..
        } = self;
        pending.set(false);
        match reply {
            Ok(next) => {
                confirm.set(None);
                drafts.forget_dialogs(PLACE);
                notice.set(Some((Tone::Success, intent.success_message())));
                // A read still in flight began before this write and must not overwrite it.
                tickets.next();
                state.set(Some(next));
                self.read(Some(intent));
            }
            Err(failure) if failure.write_outcome_uncertain() || failure.is_state_conflict() => {
                confirm.set(None);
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
                        <RadioGroup
                            id="automation-policy-option"
                            legend="Chế độ duyệt tác phẩm"
                            legend_hidden=true
                            variant=RadioVariant::Tiles
                            options=DIALOG_POLICIES.into_iter().map(|policy| {
                                ChoiceOption::new(policy_key(policy), policy_label(policy))
                                    .with_detail(policy_help(policy))
                            }).collect()
                            value=Signal::derive(move || confirm.with(|intent| match intent {
                                Some(AutomationIntent::Policy(policy)) => Some(policy_key(*policy).to_owned()),
                                _ => None,
                            }))
                            disabled=pending
                            on_change=move |key: String| {
                                confirm.set(parse_policy(&key).map(AutomationIntent::Policy));
                            }
                        />
                    })}
                    <AskField id="automation-reason" field=REASON text error />
                </Stack>
            </div>
        </Dialog>
    }
}

/// How new works are reviewed and the two ways to change it. Changing the policy is the everyday
/// action; the emergency stop stays in reach without outweighing it, and its dialog carries the
/// warning. While stopped the card only offers the way back; Hệ thống still changes the policy.
#[component]
pub fn AutomationPanel(desk: AutomationDesk) -> impl IntoView {
    let AutomationDesk {
        state, load_error, ..
    } = desk;
    let action_state = desk.action_state();
    let known = Memo::new(move |_| state.with(Option::is_some));
    let mode = Memo::new(move |_| state.with(|s| s.as_ref().map(|s| s.mode.clone())));
    let paused = Memo::new(move |_| mode.with(|mode| mode.as_deref() == Some("paused")));
    let enabled = Memo::new(move |_| mode.with(|mode| mode.as_deref() == Some("enabled")));
    let policy = Memo::new(move |_| state.with(|s| s.as_ref().and_then(|s| s.work_review_policy)));
    let policy_name = move || policy.get().map_or("Máy chủ chưa báo", policy_label);
    let note = Memo::new(move |_| state.with(|s| s.as_ref().and_then(review_note)));

    view! {
        <section id="mod-automation" class="vk-admin-mode" aria-label="Chế độ duyệt tác phẩm">
            <Show when=move || known.get() fallback=move || view! {
                <Show when=move || load_error.with(Option::is_none)>
                    <div class="vk-admin-mode__card">
                        <p class="vk-admin-mode__caption" role="status">"Đang đọc chế độ duyệt…"</p>
                    </div>
                </Show>
            }>
                <div
                    id="automation-status"
                    data-reading=move || if desk.reading.get() { "true" } else { "false" }
                >
                    <div
                        id="automation-mode"
                        class="vk-admin-mode__card"
                        data-mode=move || mode.get()
                        data-version=move || state.with(|s| s.as_ref().map(|s| s.version))
                        data-routing=move || state.with(|s| s.as_ref().and_then(|s| s.work_routing.clone()))
                        data-readiness=move || state.with(|s| s.as_ref().map(|s| readiness_key(s.evaluator_readiness)))
                        data-policy=move || policy.get().map_or("unknown", policy_key)
                    >
                        <Show when=move || paused.get() fallback=move || view! {
                            <div class="vk-admin-mode__text">
                                <p class="vk-admin-mode__caption">"Chế độ duyệt tác phẩm"</p>
                                <p class="vk-admin-mode__title">{policy_name}</p>
                                {move || policy.get().map(|policy| view! { <p>{policy_help(policy)}</p> })}
                                {move || note.get().map(|note| view! {
                                    <p id="automation-note" class="vk-admin-mode__note">
                                        <Icon name=IconName::InfoOutline size=IconSize::Small />
                                        <span>{note}</span>
                                    </p>
                                })}
                            </div>
                            <div class="vk-admin-mode__actions">
                                <Button
                                    id="automation-policy-change"
                                    variant=ButtonVariant::Tonal
                                    leading=IconName::EditOutline
                                    state=action_state
                                    has_popup="dialog"
                                    on_press=move |_| desk.ask_policy()
                                >"Đổi chế độ"</Button>
                                <Show when=move || enabled.get()>
                                    <Button
                                        id="automation-pause"
                                        variant=ButtonVariant::DangerText
                                        leading=IconName::Block
                                        state=action_state
                                        has_popup="dialog"
                                        on_press=move |_| desk.ask(AutomationIntent::Pause)
                                    >"Dừng khẩn"</Button>
                                </Show>
                            </div>
                        }>
                            <Icon name=IconName::Warning />
                            <div class="vk-admin-mode__text" role="alert">
                                <p class="vk-admin-mode__title">"Đang dừng tự động duyệt"</p>
                                <p>
                                    "Mọi bài mới chờ người duyệt."
                                    {move || policy.get().map(|policy| format!(" Khi chạy lại, chế độ là {}.", policy_label(policy)))}
                                </p>
                            </div>
                            <div class="vk-admin-mode__actions">
                                <Button
                                    id="automation-resume"
                                    state=action_state
                                    has_popup="dialog"
                                    on_press=move |_| desk.ask(AutomationIntent::Resume)
                                >"Chạy lại"</Button>
                            </div>
                        </Show>
                    </div>
                </div>
            </Show>
            {move || load_error.get().map(|message| view! {
                <InlineNotice
                    tone=Tone::Error
                    message
                    action=RecoveryAction { intent: RecoveryIntent::Retry, label: "Thử lại".into() }
                    on_recover=move |_: RecoveryIntent| desk.reload()
                />
            })}
            <AutomationNotice desk />
        </section>
        <AutomationDialog desk />
    }
}
