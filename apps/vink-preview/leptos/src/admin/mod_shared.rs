//! Shared UI primitives for remaining Vink Admin Preview drafts (PR 05 automation dialog +
//! notice/tag helpers shared with Feedback #835).

use leptos::prelude::*;
use vink_ui::{
    ActionState, Button, ButtonVariant, Dialog, DialogRole, DismissPolicy, DismissReason,
    InlineNotice, RecoveryAction, RecoveryIntent, Space, Stack, Text, TextArea, TextInput,
    TextTone, Tone, TypeRole,
};

use super::backend::Failure;
use super::host::{AdminHost, CardNotice, failure_message};
use super::mod_model::{
    AutomationMode, MAX_DECISION_REASON, ModOp, ModWriteArea, WorkReviewPolicy,
    decision_reason_error,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModDialogOp {
    SetAutomationMode {
        expected_version: i64,
        mode: AutomationMode,
    },
    SetWorkReviewPolicy {
        expected_version: i64,
        policy: WorkReviewPolicy,
    },
}

impl ModDialogOp {
    pub fn build_op(&self, reason: String) -> ModOp {
        match self {
            Self::SetAutomationMode {
                expected_version,
                mode,
            } => ModOp::SetAutomationMode {
                expected_version: *expected_version,
                mode: *mode,
                reason,
            },
            Self::SetWorkReviewPolicy {
                expected_version,
                policy,
            } => ModOp::SetWorkReviewPolicy {
                expected_version: *expected_version,
                policy: *policy,
                reason,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModDialogRequest {
    pub title: String,
    pub context: String,
    pub danger: bool,
    pub success_message: String,
    pub op_template: ModDialogOp,
}

#[derive(Clone)]
pub struct ModWriteCmd {
    pub area: ModWriteArea,
    pub subject: String,
    pub label: String,
    pub op: ModOp,
    pub notice_target: RwSignal<Option<CardNotice>>,
    pub success_message: String,
}

pub fn dispatch_mod_write(host: AdminHost, cmd: ModWriteCmd) {
    let Some(ticket) = host.begin_mod_write(cmd.area, &cmd.subject) else {
        return;
    };
    cmd.notice_target.set(None);
    let retry_cmd = cmd.clone();

    host.send(cmd.label, super::backend::Op::Mod(cmd.op), move |reply| {
        host.finish_mod_write(&ticket);
        match reply {
            Ok(super::backend::Reply::Mod(mod_reply)) => {
                host.apply_mod_reply(&mod_reply);
                cmd.notice_target.set(Some(CardNotice {
                    tone: Tone::Success,
                    message: cmd.success_message.clone(),
                    reconcile: false,
                }));
            }
            Ok(_) => {}
            Err(Failure::Reauth) => {
                let again = retry_cmd.clone();
                let retry = Callback::new(move |_| {
                    dispatch_mod_write(host, again.clone());
                });
                host.request_reauth(Some(retry));
            }
            Err(Failure::Uncertain) => {
                cmd.notice_target.set(Some(CardNotice {
                    tone: Tone::Warning,
                    message: failure_message(&Failure::Uncertain),
                    reconcile: true,
                }));
            }
            Err(err) => {
                if host.handle_gate_failure(&err) {
                    return;
                }
                let is_conflict = matches!(err, Failure::Conflict(_) | Failure::NotFound);
                cmd.notice_target.set(Some(CardNotice {
                    tone: if is_conflict {
                        Tone::Warning
                    } else {
                        Tone::Error
                    },
                    message: failure_message(&err),
                    reconcile: is_conflict,
                }));
            }
        }
    });
}

#[component]
pub fn ModActionDialog(
    request: RwSignal<Option<ModDialogRequest>>,
    area: ModWriteArea,
    notice_target: RwSignal<Option<CardNotice>>,
) -> impl IntoView {
    let host = AdminHost::get();
    let reason = RwSignal::new(String::new());
    let reason_err = RwSignal::new(None::<String>);

    Effect::new(move |prev_open: Option<bool>| {
        let open = request.with(Option::is_some);
        if open && prev_open != Some(true) {
            reason.set(String::new());
            reason_err.set(None);
        }
        open
    });

    let busy = Signal::derive(move || host.mod_in_flight.with(|g| g.busy()));
    let submit_state = Signal::derive(move || {
        if busy.get() {
            ActionState::pending("Đang lưu")
        } else {
            ActionState::Enabled
        }
    });
    let dialog_title = Signal::derive(move || {
        request
            .with(|r| r.as_ref().map(|d| d.title.clone()))
            .unwrap_or_default()
    });
    let dialog_context = Signal::derive(move || {
        request
            .with(|r| r.as_ref().map(|d| d.context.clone()))
            .unwrap_or_default()
    });
    let confirm_variant = Signal::derive(move || {
        if request.with(|r| r.as_ref().is_some_and(|d| d.danger)) {
            ButtonVariant::Danger
        } else {
            ButtonVariant::Filled
        }
    });
    let reason_rule = Signal::derive(move || {
        let len = reason.with(|s| s.trim().chars().count());
        format!(
            "Bắt buộc · một dòng, tối đa {MAX_DECISION_REASON} ký tự (hiện có {len}/{MAX_DECISION_REASON})."
        )
    });

    let on_confirm = move |_| {
        let Some(req) = request.get_untracked() else {
            return;
        };
        let raw = reason.get_untracked();
        if let Some(msg) = decision_reason_error(&raw) {
            reason_err.set(Some(msg.to_string()));
            return;
        }
        let cleaned = raw.trim().to_string();
        let op = req.op_template.build_op(cleaned);
        let label = req.title.clone();
        let success_message = req.success_message.clone();
        request.set(None);
        dispatch_mod_write(
            host,
            ModWriteCmd {
                area,
                subject: "automation".into(),
                label,
                op,
                notice_target,
                success_message,
            },
        );
    };

    view! {
        <Dialog
            id="mod-action-dialog"
            open=Signal::derive(move || request.with(Option::is_some))
            role=DialogRole::AlertDialog
            title=dialog_title
            context=dialog_context
            dismiss=DismissPolicy::EscapeOnly
            block_dismiss=busy
            on_dismiss=move |_: DismissReason| {
                reason_err.set(None);
                request.set(None);
            }
            actions=move || view! {
                <Button
                    id="mod-action-cancel"
                    variant=ButtonVariant::Text
                    state=Signal::derive(move || {
                        if busy.get() {
                            ActionState::disabled("Đang gửi")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| {
                        reason_err.set(None);
                        request.set(None);
                    }
                >"Hủy"</Button>
                <Button
                    id="mod-action-confirm"
                    variant=confirm_variant
                    state=submit_state
                    on_press=on_confirm
                >"Xác nhận"</Button>
            }
        >
            <Stack gap=Space::S4>
                <p id="mod-action-rule" class="vkp-adm-help">{move || reason_rule.get()}</p>
                <TextArea
                    id="mod-action-reason"
                    label="Lý do"
                    value=reason
                    required=true
                    rows=3
                    help="Lý do sẽ được ghi trực tiếp vào nhật ký quản trị."
                    error=reason_err
                    on_input=move |input: TextInput| {
                        reason.set(input.value);
                        if reason_err.get_untracked().is_some() {
                            reason_err.set(None);
                        }
                    }
                />
                <Show when=move || busy.get() && host.held.with(|q| !q.is_empty())>
                    <div class="vkp-adm-fixture__inline" role="status">
                        <Text role=TypeRole::Caption tone=TextTone::Muted>
                            "Preview đang giữ phản hồi khi đang gửi."
                        </Text>
                        <Button
                            id="mod-dialog-release-held"
                            variant=ButtonVariant::Tonal
                            on_press=move |_| host.release_held(false)
                        >"Phát phản hồi"</Button>
                    </div>
                </Show>
            </Stack>
        </Dialog>
    }
}

#[component]
pub fn ModCardNoticeView(
    id: &'static str,
    #[prop(into)] notice: Signal<Option<CardNotice>>,
    on_reconcile: Callback<()>,
) -> impl IntoView {
    view! {
        <div id=id>
            {move || notice.get().map(|n| {
                if n.reconcile {
                    view! {
                        <InlineNotice
                            tone=n.tone
                            message=n.message
                            action=RecoveryAction {
                                intent: RecoveryIntent::Reconcile,
                                label: "Đọc lại".into(),
                            }
                            on_recover=move |_| on_reconcile.run(())
                        />
                    }
                    .into_any()
                } else {
                    view! { <InlineNotice tone=n.tone message=n.message /> }.into_any()
                }
            })}
        </div>
    }
}

#[component]
pub fn QueueToneTag(label: String, tone: &'static str) -> impl IntoView {
    let class = match tone {
        "ok" => "vkp-adm-tag vkp-adm-tag--ok",
        "warn" => "vkp-adm-tag vkp-adm-tag--warn",
        "info" => "vkp-adm-tag vkp-adm-tag--info",
        "pending" => "vkp-adm-tag vkp-adm-tag--pending",
        "muted" | "neutral" => "vkp-adm-tag vkp-adm-tag--muted",
        _ => "vkp-adm-tag",
    };
    view! { <span class=class>{label}</span> }
}
