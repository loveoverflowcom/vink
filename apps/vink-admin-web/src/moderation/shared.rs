//! Shared UI widgets for `/kiem-duyet/*`: mandatory-reason confirmation dialog,
//! `409` stale lock banner, action notices with reconcile trigger, provenance tags and
//! revision-scoped / comment histories.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonVariant, Dialog, DialogRole, DismissPolicy, DismissReason,
    FieldVariant, Heading, HeadingLevel, IconName, InlineNotice, RecoveryAction, RecoveryIntent,
    Space, Stack, Surface, SurfaceTone, TextArea, TextInput, Tone, TypeRole,
};

use super::state::{
    MAX_COMMENT_REASON, MAX_DECISION_REASON, ProvenanceKind, comment_reason_error,
    decision_reason_error, group_work_history, outcome_label,
};
use crate::api;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReasonKind {
    Decision,
    Comment,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionNotice {
    pub tone: Tone,
    pub message: String,
    pub reconcile: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReasonDialogSpec {
    pub title: String,
    pub context: String,
    pub danger: bool,
    pub reason_kind: ReasonKind,
}

#[component]
pub fn ReasonDialog(
    open_spec: RwSignal<Option<ReasonDialogSpec>>,
    busy: Signal<bool>,
    on_submit: Callback<String>,
) -> impl IntoView {
    let reason = RwSignal::new(String::new());
    let reason_err = RwSignal::new(None::<String>);

    Effect::new(move |prev_open: Option<bool>| {
        let open = open_spec.with(Option::is_some);
        if open && prev_open != Some(true) {
            reason.set(String::new());
            reason_err.set(None);
        }
        open
    });

    let submit_state = Signal::derive(move || {
        if busy.get() {
            ActionState::pending("Đang lưu")
        } else {
            ActionState::Enabled
        }
    });
    let cancel_state = Signal::derive(move || {
        if busy.get() {
            ActionState::disabled("Đang gửi")
        } else {
            ActionState::Enabled
        }
    });
    let title = Signal::derive(move || {
        open_spec
            .with(|s| s.as_ref().map(|d| d.title.clone()))
            .unwrap_or_default()
    });
    let context = Signal::derive(move || {
        open_spec
            .with(|s| s.as_ref().map(|d| d.context.clone()))
            .unwrap_or_default()
    });
    let confirm_variant = Signal::derive(move || {
        if open_spec.with(|s| s.as_ref().is_some_and(|d| d.danger)) {
            ButtonVariant::Danger
        } else {
            ButtonVariant::Filled
        }
    });
    let char_count = Signal::derive(move || {
        let kind = open_spec
            .with(|s| s.as_ref().map(|d| d.reason_kind))
            .unwrap_or(ReasonKind::Decision);
        let len = reason.with(|s| s.trim().chars().count());
        let max = match kind {
            ReasonKind::Decision => MAX_DECISION_REASON,
            ReasonKind::Comment => MAX_COMMENT_REASON,
        };
        format!("{len}/{max}")
    });

    let on_confirm = move |_| {
        if busy.get_untracked() {
            return;
        }
        let Some(spec) = open_spec.get_untracked() else {
            return;
        };
        let raw = reason.get_untracked();
        let err = match spec.reason_kind {
            ReasonKind::Decision => decision_reason_error(&raw),
            ReasonKind::Comment => comment_reason_error(&raw),
        };
        if let Some(msg) = err {
            reason_err.set(Some(msg.to_string()));
            return;
        }
        let cleaned = raw.trim().to_string();
        on_submit.run(cleaned);
    };

    let reason_rule = Signal::derive(move || {
        let kind = open_spec
            .with(|s| s.as_ref().map(|d| d.reason_kind))
            .unwrap_or(ReasonKind::Decision);
        match kind {
            ReasonKind::Decision => {
                format!("Bắt buộc · một dòng, tối đa {MAX_DECISION_REASON} ký tự.")
            }
            ReasonKind::Comment => {
                format!("Bắt buộc · cho phép xuống dòng, tối đa {MAX_COMMENT_REASON} ký tự.")
            }
        }
    });

    view! {
        <Dialog
            id="mod-action-dialog"
            open=Signal::derive(move || open_spec.with(Option::is_some))
            role=DialogRole::AlertDialog
            title=title
            context=context
            dismiss=DismissPolicy::EscapeOnly
            block_dismiss=busy
            on_dismiss=move |_: DismissReason| {
                reason_err.set(None);
                open_spec.set(None);
            }
            actions=move || view! {
                <Button
                    id="mod-action-cancel"
                    variant=ButtonVariant::Text
                    state=cancel_state
                    on_press=move |_| {
                        if !busy.get_untracked() {
                            reason_err.set(None);
                            open_spec.set(None);
                        }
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
            <Stack gap=Space::S2>
                <p id="mod-action-rule" class="vk-admin-summary">{move || reason_rule.get()}</p>
                <TextArea
                    id="mod-action-reason"
                    label="Lý do"
                    variant=FieldVariant::Underline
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
                <p class="vk-admin-char-count">{move || char_count.get()}</p>
            </Stack>
        </Dialog>
    }
}

#[component]
pub fn StaleBanner(
    id: &'static str,
    #[prop(into)] visible: Signal<bool>,
    on_reload: Callback<()>,
) -> impl IntoView {
    view! {
        <div id=id>
            {move || visible.get().then(|| view! {
                <InlineNotice
                    tone=Tone::Warning
                    message="Phiên bản dữ liệu vừa thay đổi (409). Các nút quyết định tạm khóa để tránh ghi đè mù — bấm “Đọc lại” trước khi quyết định tiếp."
                    action=RecoveryAction {
                        intent: RecoveryIntent::Reconcile,
                        label: "Đọc lại".into(),
                    }
                    on_recover=move |_| on_reload.run(())
                />
            })}
        </div>
    }
}

#[component]
pub fn ActionNoticeView(
    id: &'static str,
    #[prop(into)] notice: Signal<Option<ActionNotice>>,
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

pub fn provenance_view(ev: &api::ModerationEvent) -> AnyView {
    let kind = ProvenanceKind::from_event(ev);
    let badge_class = format!("vk-admin-prov vk-admin-prov--{}", kind.css_mod());
    let badge_text = kind.badge_label();
    let model = ev.evaluator_model.clone();
    let eval_id = ev.evaluation_id.clone();
    let actor_id = ev.actor_id.clone();
    let grant_id = ev.grant_id.clone();
    let policy = ev.policy.clone();

    view! {
        <div class="vk-admin-event__prov">
            <span class=badge_class>{badge_text}</span>
            {model.map(|m| view! {
                <span class="vk-admin-code vk-admin-event__meta">{format!("model={m}")}</span>
            })}
            {eval_id.map(|eid| view! {
                <span class="vk-admin-code vk-admin-event__meta">{format!("eval={eid}")}</span>
            })}
            {actor_id.map(|aid| view! {
                <span class="vk-admin-code vk-admin-event__meta">{format!("actor={aid}")}</span>
            })}
            {grant_id.map(|gid| view! {
                <span class="vk-admin-code vk-admin-event__meta">{format!("grant={gid}")}</span>
            })}
            {policy.map(|p| view! {
                <span class="vk-admin-event__meta">{format!("chính sách {p}")}</span>
            })}
        </div>
    }
    .into_any()
}

fn event_dot_tone(ev: &api::ModerationEvent) -> &'static str {
    if ev.publicly_withdrawn {
        return "warn";
    }
    match ev.outcome.as_str() {
        "approved" => "ok",
        "rejected" | "removed" => "danger",
        "needs_admin" => "warn",
        _ => match ev.source_kind {
            Some(crate::api::ModerationSource::Human) => "mod",
            _ => "neutral",
        },
    }
}

pub fn history_event_row(ev: &api::ModerationEvent) -> AnyView {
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
    let dot_tone = event_dot_tone(ev);
    let occurred = ev.occurred_at.clone();
    let reason_code = ev.reason_code.clone();
    let reason = ev.reason.clone();
    let author_msg = ev.author_message.clone();
    let appeal_id = ev.appeal_id.clone();
    let withdrawn = ev.publicly_withdrawn;
    let legacy = ev.missing_legacy_evidence;
    let prov = provenance_view(ev);

    view! {
        <li class="vk-admin-timeline__item">
            <span class="vk-admin-timeline__track" aria-hidden="true">
                <span class="vk-admin-timeline__dot" data-tone=dot_tone></span>
                <span class="vk-admin-timeline__line"></span>
            </span>
            <div class="vk-admin-timeline__body">
                <div class="vk-admin-event__head">
                    <strong>{title}</strong>
                    <span class="vk-admin-event__time">
                        <Timestamp instant=occurred mode=TimeMode::Absolute />
                    </span>
                </div>
                {prov}
                {reason_code.map(|rc| view! {
                    <p class="vk-admin-event__line">
                        <span>"Mã lý do: "</span>
                        <span class="vk-admin-code">{rc}</span>
                    </p>
                })}
                {reason.map(|r| view! {
                    <p class="vk-admin-event__line">{format!("Lý do: {r}")}</p>
                })}
                {author_msg.map(|m| view! {
                    <p class="vk-admin-event__line">{format!("Lời nhắn tác giả: {m}")}</p>
                })}
                {appeal_id.map(|aid| {
                    let href = format!("/kiem-duyet/phan-doi/{aid}");
                    view! {
                        <p class="vk-admin-event__line">
                            <span>"Phản đối liên quan: "</span>
                            <a class="vk-admin-code" href=href>{aid}</a>
                        </p>
                    }
                })}
                {withdrawn.then(|| view! {
                    <span class="vk-admin-pill" data-kind="warn">"Đã rút khỏi hiển thị công khai"</span>
                })}
                {legacy.then(|| view! {
                    <p class="vk-admin-event__legacy">
                        "Bản ghi thiếu bằng chứng nguồn cũ (`missing_legacy_evidence = true`); không suy diễn thành AI hay người."
                    </p>
                })}
            </div>
        </li>
    }
    .into_any()
}

#[component]
pub fn WorkHistorySection(
    #[prop(into)] history: Signal<Option<api::ModerationHistory>>,
    #[prop(optional)] public_revision_id: Signal<Option<String>>,
    #[prop(optional)] highlight_revision_id: Option<String>,
) -> impl IntoView {
    view! {
        <Surface tone=SurfaceTone::Low padding=Space::S6 radius=vink_ui::Radius::Md label="Lịch sử kiểm duyệt tác phẩm">
            <section id="work-history" aria-labelledby="work-history-title">
                <Stack gap=Space::S3>
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title id="work-history-title">
                        "Lịch sử kiểm duyệt theo từng phiên bản (revision)"
                    </Heading>
                    <p class="vk-admin-summary">
                        "Phân biệt rõ Người duyệt, AI thật, Mock bootstrap #536, Hệ thống và bản ghi thiếu bằng chứng cũ."
                    </p>
                    {move || {
                        let Some(h) = history.get() else {
                            return view! { <div id="work-history-list"></div> }.into_any();
                        };
                        let groups = group_work_history(&h.events);
                        if groups.is_empty() {
                            return view! {
                                <p class="vk-admin-summary" id="work-history-list">"Chưa có bản ghi kiểm duyệt nào."</p>
                            }
                            .into_any();
                        }
                        let pub_rev = public_revision_id.get();
                        view! {
                            <ul id="work-history-list" class="vk-admin-rev-list">
                                {groups.into_iter().map(|group| {
                                    let is_public = pub_rev.as_deref() == Some(group.revision_id.as_str());
                                    let is_highlight = highlight_revision_id.as_deref() == Some(group.revision_id.as_str());
                                    let rev_heading = format!(
                                        "Bản {} · {} · qđ v{}",
                                        group.label,
                                        outcome_label(&group.latest_outcome),
                                        group.latest_decision_version
                                    );
                                    let rev_id_attr = group.revision_id.clone();
                                    let rev_id_text = group.revision_id.clone();
                                    view! {
                                        <li
                                            class="vk-admin-rev-group"
                                            data-revision=group.label
                                            data-revision-id=rev_id_attr
                                        >
                                            <div class="vk-admin-rev-group__head">
                                                <div class="vk-admin-row__badges">
                                                    <strong>{rev_heading}</strong>
                                                    {is_public.then(|| view! {
                                                        <span class="vk-admin-pill" data-kind="ok">"Đang công khai"</span>
                                                    })}
                                                    {is_highlight.then(|| view! {
                                                        <span class="vk-admin-pill" data-kind="mod">"Phiên bản đang xem"</span>
                                                    })}
                                                    {group.publicly_withdrawn.then(|| view! {
                                                        <span class="vk-admin-pill" data-kind="warn">"Đã thu hồi công khai"</span>
                                                    })}
                                                </div>
                                                <span class="vk-admin-code">{rev_id_text}</span>
                                            </div>
                                            <ol class="vk-admin-timeline">
                                                {group.events.iter().map(history_event_row).collect_view()}
                                            </ol>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }
                        .into_any()
                    }}
                </Stack>
            </section>
        </Surface>
    }
}

#[component]
pub fn CommentHistorySection(
    #[prop(into)] history: Signal<Option<api::ModerationHistory>>,
) -> impl IntoView {
    view! {
        <Surface tone=SurfaceTone::Low padding=Space::S6 radius=vink_ui::Radius::Md label="Lịch sử nhận xét">
            <section id="comment-history" aria-labelledby="comment-history-title">
                <Stack gap=Space::S3>
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title id="comment-history-title">
                        "Lịch sử kiểm duyệt & hậu kiểm nhận xét"
                    </Heading>
                    <p class="vk-admin-summary">
                        "Ghi nối tiếp theo từng `moderation_version` (lý do tự do bị che theo MOD-15 nếu tác giả gỡ hoặc tác phẩm không công khai)."
                    </p>
                    {move || {
                        let Some(h) = history.get() else {
                            return view! { <div id="comment-history-list"></div> }.into_any();
                        };
                        if h.events.is_empty() {
                            return view! {
                                <p class="vk-admin-summary" id="comment-history-list">"Chưa có sự kiện nào."</p>
                            }
                            .into_any();
                        }
                        view! {
                            <ol id="comment-history-list" class="vk-admin-timeline">
                                {h.events.iter().map(history_event_row).collect_view()}
                            </ol>
                        }
                        .into_any()
                    }}
                </Stack>
            </section>
        </Surface>
    }
}

#[component]
pub fn LoadErrorView(
    id: &'static str,
    message: String,
    on_retry: Callback<()>,
    on_back: Callback<()>,
) -> impl IntoView {
    view! {
        <div id=id>
            <Stack gap=Space::S3>
                <InlineNotice tone=Tone::Error message />
                <div class="vk-admin-actions">
                    <Button variant=ButtonVariant::Outlined leading=IconName::Refresh
                        on_press=move |_| on_retry.run(())>"Thử lại"</Button>
                    <Button variant=ButtonVariant::Text leading=IconName::ArrowBack
                        on_press=move |_| on_back.run(())>"Về hàng chờ"</Button>
                </div>
            </Stack>
        </div>
    }
}
