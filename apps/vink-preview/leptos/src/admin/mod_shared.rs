//! Shared moderation UI primitives for the Vink Admin Preview draft (#834):
//! provenance tags (`ai_real` vs `ai_mock #536` vs `human` vs `system` vs `missing_legacy_evidence`),
//! revision-scoped and flat history lists, `409` stale version banner and the shared `#mod-action-dialog`.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonVariant, Dialog, DialogRole, DismissPolicy, DismissReason, Heading,
    HeadingLevel, InlineNotice, RecoveryAction, RecoveryIntent, Space, Stack, Text, TextArea,
    TextInput, TextTone, Tone, TypeRole,
};

use super::backend::{Failure, Id};
use super::host::{AdminHost, CardNotice, failure_message, is_mod_stale_conflict};
use super::mod_model::{
    AppealVerdict, AutomationMode, CaseCommand, CaseVerdict, CommentDecideAction,
    CorrectionVerdict, MAX_COMMENT_REASON, MAX_DECISION_REASON, ModOp, ModWriteArea,
    ModerationEvent, ModerationSource, WorkRecord, WorkReviewPolicy, comment_reason_error,
    decision_reason_error,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReasonKind {
    Decision,
    Comment,
}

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
    CaseReject {
        work_id: Id,
        case_id: Id,
        expected_version: i64,
    },
    CaseTakeOver {
        work_id: Id,
        case_id: Id,
        expected_version: i64,
    },
    PostReviewUnpublish {
        work_id: Id,
        expected_revision_id: Id,
        expected_decision_version: i64,
    },
    CorrectWork {
        work_id: Id,
        revision_id: Id,
        expected_decision_version: i64,
        verdict: CorrectionVerdict,
    },
    ConcludeAppeal {
        appeal_id: Id,
        expected_decision_version: i64,
        verdict: AppealVerdict,
    },
    CommentDecide {
        comment_id: Id,
        expected_version: i64,
        action: CommentDecideAction,
    },
    CommentHide {
        comment_id: Id,
        expected_version: i64,
    },
    CommentRestore {
        comment_id: Id,
        expected_version: i64,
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
            Self::CaseReject {
                work_id,
                case_id,
                expected_version,
            } => ModOp::CaseAction {
                work_id: work_id.clone(),
                case_id: case_id.clone(),
                expected_version: *expected_version,
                command: CaseCommand::Conclude {
                    verdict: CaseVerdict::Reject,
                    reason: Some(reason),
                },
            },
            Self::CaseTakeOver {
                work_id,
                case_id,
                expected_version,
            } => ModOp::CaseAction {
                work_id: work_id.clone(),
                case_id: case_id.clone(),
                expected_version: *expected_version,
                command: CaseCommand::TakeOver(reason),
            },
            Self::PostReviewUnpublish {
                work_id,
                expected_revision_id,
                expected_decision_version,
            } => ModOp::PostReviewUnpublish {
                work_id: work_id.clone(),
                expected_revision_id: expected_revision_id.clone(),
                expected_decision_version: *expected_decision_version,
                reason,
            },
            Self::CorrectWork {
                work_id,
                revision_id,
                expected_decision_version,
                verdict,
            } => ModOp::CorrectWork {
                work_id: work_id.clone(),
                revision_id: revision_id.clone(),
                expected_decision_version: *expected_decision_version,
                verdict: *verdict,
                reason,
            },
            Self::ConcludeAppeal {
                appeal_id,
                expected_decision_version,
                verdict,
            } => ModOp::ConcludeAppeal {
                appeal_id: appeal_id.clone(),
                expected_decision_version: *expected_decision_version,
                verdict: *verdict,
                reason,
            },
            Self::CommentDecide {
                comment_id,
                expected_version,
                action,
            } => ModOp::CommentDecide {
                comment_id: comment_id.clone(),
                expected_version: *expected_version,
                action: *action,
                reason: Some(reason),
            },
            Self::CommentHide {
                comment_id,
                expected_version,
            } => ModOp::CommentHide {
                comment_id: comment_id.clone(),
                expected_version: *expected_version,
                reason,
            },
            Self::CommentRestore {
                comment_id,
                expected_version,
            } => ModOp::CommentRestore {
                comment_id: comment_id.clone(),
                expected_version: *expected_version,
                reason,
            },
        }
    }

    pub fn subject(&self) -> String {
        match self {
            Self::SetAutomationMode { .. } | Self::SetWorkReviewPolicy { .. } => {
                "automation".into()
            }
            Self::CaseReject { work_id, .. }
            | Self::CaseTakeOver { work_id, .. }
            | Self::PostReviewUnpublish { work_id, .. }
            | Self::CorrectWork { work_id, .. } => work_id.clone(),
            Self::ConcludeAppeal { appeal_id, .. } => appeal_id.clone(),
            Self::CommentDecide { comment_id, .. }
            | Self::CommentHide { comment_id, .. }
            | Self::CommentRestore { comment_id, .. } => comment_id.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModDialogRequest {
    pub title: String,
    pub context: String,
    pub danger: bool,
    pub reason_kind: ReasonKind,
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
    pub on_settled: Option<Callback<bool>>,
}

/// Dispatch a Moderation write operation with single in-flight gating, `Reauth` retry and
/// `409` stale locking.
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
                if let Some(cb) = cmd.on_settled {
                    cb.run(true);
                }
            }
            Ok(_) => {
                if let Some(cb) = cmd.on_settled {
                    cb.run(false);
                }
            }
            Err(Failure::Reauth) => {
                let again = retry_cmd.clone();
                let retry = Callback::new(move |_| {
                    dispatch_mod_write(host, again.clone());
                });
                host.request_reauth(Some(retry));
            }
            Err(Failure::Uncertain) => {
                if let Some(cb) = cmd.on_settled {
                    cb.run(false);
                }
                cmd.notice_target.set(Some(CardNotice {
                    tone: Tone::Warning,
                    message: failure_message(&Failure::Uncertain),
                    reconcile: true,
                }));
            }
            Err(err) => {
                if host.handle_gate_failure(&err) {
                    if let Some(cb) = cmd.on_settled {
                        cb.run(false);
                    }
                    return;
                }
                if let Some(cb) = cmd.on_settled {
                    cb.run(false);
                }
                let is_conflict_or_gone = matches!(err, Failure::Conflict(_) | Failure::NotFound);
                if cmd.area != ModWriteArea::Automation && is_mod_stale_conflict(&err) {
                    host.mod_stale.set(true);
                }
                cmd.notice_target.set(Some(CardNotice {
                    tone: if is_conflict_or_gone {
                        Tone::Warning
                    } else {
                        Tone::Error
                    },
                    message: failure_message(&err),
                    reconcile: is_conflict_or_gone,
                }));
            }
        }
    });
}

/// Shared confirmation + mandatory reason dialog for Moderation & AI actions.
#[component]
pub fn ModActionDialog(
    request: RwSignal<Option<ModDialogRequest>>,
    area: ModWriteArea,
    notice_target: RwSignal<Option<CardNotice>>,
) -> impl IntoView {
    let host = AdminHost::get();
    let reason = RwSignal::new(String::new());
    let reason_err = RwSignal::new(None::<String>);

    // Reset inputs cleanly whenever a new dialog opens.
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
        let kind = request
            .with(|r| r.as_ref().map(|d| d.reason_kind))
            .unwrap_or(ReasonKind::Decision);
        let len = reason.with(|s| s.trim().chars().count());
        match kind {
            ReasonKind::Decision => format!(
                "Bắt buộc · một dòng, tối đa {MAX_DECISION_REASON} ký tự (hiện có {len}/{MAX_DECISION_REASON})."
            ),
            ReasonKind::Comment => format!(
                "Bắt buộc · cho phép xuống dòng, tối đa {MAX_COMMENT_REASON} ký tự (hiện có {len}/{MAX_COMMENT_REASON})."
            ),
        }
    });

    let on_confirm = move |_| {
        let Some(req) = request.get_untracked() else {
            return;
        };
        let raw = reason.get_untracked();
        let err = match req.reason_kind {
            ReasonKind::Decision => decision_reason_error(&raw),
            ReasonKind::Comment => comment_reason_error(&raw),
        };
        if let Some(msg) = err {
            reason_err.set(Some(msg.to_string()));
            return;
        }
        let cleaned = raw.trim().to_string();
        let op = req.op_template.build_op(cleaned);
        let subject = req.op_template.subject();
        let label = req.title.clone();
        let success_message = req.success_message.clone();
        let settled = Callback::new(move |_ok: bool| {
            request.set(None);
        });
        dispatch_mod_write(
            host,
            ModWriteCmd {
                area,
                subject,
                label,
                op,
                notice_target,
                success_message,
                on_settled: Some(settled),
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
                    help="Lý do sẽ được ghi trực tiếp vào lịch sử kiểm duyệt của mục này."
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
pub fn ModStaleNotice(id: &'static str, #[prop(into)] visible: Signal<bool>) -> impl IntoView {
    let host = AdminHost::get();
    view! {
        <div id=id>
            {move || visible.get().then(|| view! {
                <InlineNotice
                    tone=Tone::Warning
                    message="Phiên bản dữ liệu vừa thay đổi (409). Các nút quyết định tạm khóa để tránh ghi đè mù — bấm “Đọc lại” trước khi quyết định tiếp.".to_string()
                    action=RecoveryAction {
                        intent: RecoveryIntent::Reconcile,
                        label: "Đọc lại".into(),
                    }
                    on_recover=move |_| host.reload_current_mod_target()
                />
            })}
        </div>
    }
}

pub fn provenance_view(ev: &ModerationEvent) -> AnyView {
    let (badge_class, badge_text) = if ev.missing_legacy_evidence {
        ("vkp-adm-prov vkp-adm-prov--legacy", "Thiếu bằng chứng cũ")
    } else {
        match ev.source_kind {
            Some(ModerationSource::AiReal) => ("vkp-adm-prov vkp-adm-prov--ai-real", "AI đánh giá"),
            Some(ModerationSource::AiMock) => (
                "vkp-adm-prov vkp-adm-prov--ai-mock",
                "Mock bootstrap #536 (không phải AI thật)",
            ),
            Some(ModerationSource::Human) => ("vkp-adm-prov vkp-adm-prov--human", "Người duyệt"),
            Some(ModerationSource::System) | None => {
                ("vkp-adm-prov vkp-adm-prov--system", "Hệ thống")
            }
        }
    };

    let model = ev.evaluator_model.clone();
    let eval_id = ev.evaluation_id.clone();
    let actor_id = ev.actor_id.clone();
    let grant_id = ev.grant_id.clone();
    let policy = ev.policy.clone();

    view! {
        <div class="vkp-adm-event__prov">
            <span class=badge_class>{badge_text}</span>
            {model.map(|m| view! {
                <span class="vkp-adm-code vkp-adm-event__meta">{format!("model={m}")}</span>
            })}
            {eval_id.map(|eid| view! {
                <span class="vkp-adm-code vkp-adm-event__meta">{format!("eval={eid}")}</span>
            })}
            {actor_id.map(|aid| view! {
                <span class="vkp-adm-code vkp-adm-event__meta">{format!("actor={aid}")}</span>
            })}
            {grant_id.map(|gid| view! {
                <span class="vkp-adm-code vkp-adm-event__meta">{format!("grant={gid}")}</span>
            })}
            {policy.map(|p| view! {
                <span class="vkp-adm-event__meta">{format!("chính sách {p}")}</span>
            })}
        </div>
    }
    .into_any()
}

pub fn event_row_view(ev: &ModerationEvent) -> AnyView {
    let title = match (
        &ev.decision_version,
        &ev.moderation_version,
        &ev.case_version,
    ) {
        (Some(dv), _, Some(cv)) => format!("{} → {} · qđ v{dv} · ca v{cv}", ev.action, ev.outcome),
        (Some(dv), _, None) => format!("{} → {} · quyết định v{dv}", ev.action, ev.outcome),
        (_, Some(mv), _) => format!("{} → {} · phiên bản v{mv}", ev.action, ev.outcome),
        _ => format!("{} → {}", ev.action, ev.outcome),
    };
    let occurred = ev.occurred_at.clone();
    let reason_code = ev.reason_code.clone();
    let reason = ev.reason.clone();
    let author_msg = ev.author_message.clone();
    let appeal_id = ev.appeal_id.clone();
    let withdrawn = ev.publicly_withdrawn;
    let legacy = ev.missing_legacy_evidence;
    let prov = provenance_view(ev);

    view! {
        <li class="vkp-adm-event">
            <div class="vkp-adm-event__head">
                <strong>{title}</strong>
                <span class="vkp-adm-event__time">
                    <Timestamp instant=occurred mode=TimeMode::Absolute />
                </span>
            </div>
            {prov}
            {reason_code.map(|rc| view! {
                <p class="vkp-adm-event__line">
                    <span>"Mã lý do: "</span>
                    <span class="vkp-adm-code">{rc}</span>
                </p>
            })}
            {reason.map(|r| view! {
                <p class="vkp-adm-event__line">{format!("Lý do: {r}")}</p>
            })}
            {author_msg.map(|m| view! {
                <p class="vkp-adm-event__line">{format!("Lời nhắn tác giả: {m}")}</p>
            })}
            {appeal_id.map(|aid| view! {
                <p class="vkp-adm-event__line">
                    <span>"Phản đối liên quan: "</span>
                    <span class="vkp-adm-code">{aid}</span>
                </p>
            })}
            {withdrawn.then(|| view! {
                <span class="vkp-adm-tag vkp-adm-tag--warn">"Đã rút khỏi hiển thị công khai"</span>
            })}
            {legacy.then(|| view! {
                <p class="vkp-adm-event__legacy">
                    "Bản ghi thiếu trường provenance nguồn cũ (`missing_legacy_evidence = true`); không tự suy diễn thành AI hay người."
                </p>
            })}
        </li>
    }
    .into_any()
}

/// Group events of a Work by revision (`r3`, `r2`, `r1`, plus work-level events if any),
/// preserving revision boundaries explicitly (`#work-history-list`).
#[component]
pub fn WorkHistorySection(#[prop(into)] work: Signal<Option<WorkRecord>>) -> impl IntoView {
    view! {
        <section id="work-history" aria-labelledby="work-history-title">
            <Heading level=HeadingLevel::H2 role=TypeRole::Title id="work-history-title">
                "Lịch sử kiểm duyệt theo từng phiên bản (revision)"
            </Heading>
            <p class="vkp-adm-help">
                "Mỗi bản r1, r2, r3 giữ chuỗi `decision_version` và chứng cứ nguồn độc lập (không trộn với Nhật ký Hệ thống)."
            </p>
            {move || {
                let Some(w) = work.get() else {
                    return view! { <div id="work-history-list"></div> }.into_any();
                };
                if w.revisions.is_empty() {
                    return view! {
                        <p class="vkp-adm-help" id="work-history-list">"Chưa có bản ghi kiểm duyệt nào."</p>
                    }
                    .into_any();
                }
                // Show newest revision first so reviewers inspect active/pending edits before older revisions.
                let rev_cards = w
                    .revisions
                    .iter()
                    .rev()
                    .map(|rev| {
                        let rev_id = rev.revision_id.clone();
                        let heading = format!(
                            "Bản {} · {} · qđ v{}",
                            rev.label,
                            rev.moderation.label(),
                            rev.decision_version
                        );
                        let is_public = w.public_revision_id.as_deref() == Some(rev.revision_id.as_str());
                        let digest = rev.content_digest.clone();
                        let rev_events: Vec<ModerationEvent> = w
                            .events
                            .iter()
                            .filter(|e| e.revision_id.as_deref() == Some(rev_id.as_str()))
                            .cloned()
                            .collect();
                        view! {
                            <li class="vkp-adm-rev-group" data-revision=rev.label.clone()>
                                <div class="vkp-adm-rev-group__head">
                                    <div class="vkp-adm-rev-group__title">
                                        <strong>{heading}</strong>
                                        {is_public.then(|| view! {
                                            <span class="vkp-adm-tag vkp-adm-tag--ok">"Đang công khai"</span>
                                        })}
                                    </div>
                                    <span class="vkp-adm-code">{digest}</span>
                                </div>
                                {if rev_events.is_empty() {
                                    view! {
                                        <p class="vkp-adm-help">"Chưa có sự kiện nào ghi nhận cho phiên bản này."</p>
                                    }
                                    .into_any()
                                } else {
                                    view! {
                                        <ul class="vkp-adm-event-list">
                                            {rev_events.iter().map(event_row_view).collect_view()}
                                        </ul>
                                    }
                                    .into_any()
                                }}
                            </li>
                        }
                    })
                    .collect_view();
                view! {
                    <ul id="work-history-list" class="vkp-adm-rev-list">
                        {rev_cards}
                    </ul>
                }
                .into_any()
            }}
        </section>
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
