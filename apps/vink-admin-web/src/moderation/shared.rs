//! Shared UI widgets for `/moderation/*`: the confirmation dialog,
//! `409` stale lock banner, action notices with reconcile trigger, provenance tags and
//! revision-scoped / comment histories.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonVariant, Dialog, DialogRole, DismissPolicy, DismissReason, Heading,
    HeadingLevel, IconName, InlineNotice, RecoveryAction, RecoveryIntent, Space, Stack, Surface,
    SurfaceTone, TextArea, TextInput, Tone, TypeRole,
};

use super::state::{ProvenanceKind, group_work_history, outcome_label};
use crate::api::{self, Failure};
use crate::ask::{Ask, Field};
use crate::drafts::{Drafts, dialog_key};
use crate::pages::PageState;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionNotice {
    pub tone: Tone,
    pub message: String,
    pub reconcile: bool,
}

/// The confirmation dialog of `/moderation/*`: what [`Ask`] says, one field at most. The typed
/// text is kept under `place` until it is sent or the person cancels.
#[component]
pub fn AskDialog(
    ask: RwSignal<Option<Ask>>,
    #[prop(into)] place: Signal<String>,
    busy: Signal<bool>,
    on_submit: Callback<String>,
) -> impl IntoView {
    let drafts = Drafts::get();
    let text = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let field = Memo::new(move |_| ask.with(|ask| ask.as_ref().and_then(Ask::field)));
    let draft = Signal::derive(move || {
        ask.with(|ask| {
            ask.as_ref()
                .filter(|ask| ask.field().is_some())
                .map(|ask| dialog_key(&place.get(), ask))
        })
    });
    drafts.keep(draft, text);

    let close = move || {
        if let Some(key) = draft.get_untracked() {
            drafts.forget(&key);
        }
        error.set(None);
        ask.set(None);
    };
    let confirm = move || {
        if busy.get_untracked() || ask.with_untracked(Option::is_none) {
            return;
        }
        let Some(field) = field.get_untracked() else {
            on_submit.run(String::new());
            return;
        };
        let raw = text.get_untracked();
        if let Some(message) = field.error(&raw) {
            error.set(Some(message));
            return;
        }
        error.set(None);
        on_submit.run(raw.trim().to_owned());
    };

    view! {
        <Dialog
            id="mod-action-dialog"
            open=Signal::derive(move || ask.with(Option::is_some))
            role=DialogRole::AlertDialog
            title=Signal::derive(move || ask.with(|ask| ask.as_ref().map(Ask::title)).unwrap_or_default())
            context=Signal::derive(move || ask.with(|ask| ask.as_ref().map(Ask::consequence)).unwrap_or_default())
            dismiss=DismissPolicy::EscapeOnly
            block_dismiss=busy
            on_dismiss=move |_: DismissReason| close()
            actions=move || view! {
                <Button
                    id="mod-action-cancel"
                    variant=ButtonVariant::Tonal
                    state=Signal::derive(move || if busy.get() {
                        ActionState::disabled("Đang gửi")
                    } else {
                        ActionState::Enabled
                    })
                    on_press=move |_| if !busy.get_untracked() { close() }
                >"Hủy"</Button>
                <Button
                    id="mod-action-confirm"
                    variant=Signal::derive(move || if ask.with(|ask| ask.as_ref().is_some_and(Ask::danger)) {
                        ButtonVariant::Danger
                    } else {
                        ButtonVariant::Filled
                    })
                    state=Signal::derive(move || if busy.get() {
                        ActionState::pending("Đang gửi…")
                    } else {
                        ActionState::Enabled
                    })
                    on_press=move |_| confirm()
                >{move || ask.with(|ask| ask.as_ref().map(Ask::confirm))}</Button>
            }
        >
            {move || field.get().map(|field| view! {
                <AskField id="mod-action-reason" field text error />
            })}
        </Dialog>
    }
}

/// The one text field of a dialog or of a decision card: its label names who reads it.
#[component]
pub fn AskField(
    id: &'static str,
    field: Field,
    text: RwSignal<String>,
    error: RwSignal<Option<String>>,
) -> impl IntoView {
    view! {
        <Stack gap=Space::S1>
            <TextArea
                id
                label=field.label()
                value=text
                required=true
                rows=3
                error=error
                on_input=move |input: TextInput| {
                    text.set(input.value);
                    if error.get_untracked().is_some() {
                        error.set(None);
                    }
                }
            />
            <p class="vk-admin-char-count">{move || text.with(|text| field.count(text))}</p>
        </Stack>
    }
}

/// One choice of [`OptionCards`]: its key, its name and, when needed, what it means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionCard {
    pub key: &'static str,
    pub label: &'static str,
    pub detail: &'static str,
}

/// Native radios inside a dialog: filled cards one below the other, or with `inline` one row of
/// short names. Each radio has the id `{id}-{key}`.
#[component]
pub fn OptionCards(
    id: &'static str,
    legend: &'static str,
    /// The dialog title already names the choice.
    #[prop(optional)]
    legend_hidden: bool,
    /// Short names without a detail share one row and wrap together.
    #[prop(optional)]
    inline: bool,
    options: Vec<OptionCard>,
    #[prop(into)] value: Signal<Option<String>>,
    #[prop(into)] disabled: Signal<bool>,
    on_change: Callback<&'static str>,
) -> impl IntoView {
    view! {
        <fieldset id=id class="vk-admin-options" data-inline=inline.then_some("true")>
            <legend class=if legend_hidden { "vk-ui-visually-hidden" } else { "vk-ui-field__label" }>{legend}</legend>
            {options.into_iter().map(|OptionCard { key, label, detail }| {
                let input = format!("{id}-{key}");
                let detail_id = (!detail.is_empty()).then(|| format!("{input}-detail"));
                view! {
                    <label class="vk-admin-option" for=input.clone()>
                        <input type="radio" id=input.clone() name=id value=key aria-describedby=detail_id.clone()
                            prop:checked=move || value.with(|v| v.as_deref() == Some(key))
                            disabled=disabled
                            on:change=move |_| on_change.run(key) />
                        <span class="vk-admin-option__label">{label}</span>
                        {detail_id.map(|id| view! { <span class="vk-admin-option__detail" id=id aria-hidden="true">{detail}</span> })}
                    </label>
                }
            }).collect_view()}
        </fieldset>
    }
}

#[component]
pub fn StaleBanner(
    id: &'static str,
    #[prop(into)] visible: Signal<bool>,
    /// What the refused or unanswered write reported. The banner says it once for the page; the
    /// action card passes `quiet` to its [`ActionNoticeView`].
    #[prop(optional, into)]
    notice: Signal<Option<ActionNotice>>,
    on_reload: Callback<()>,
) -> impl IntoView {
    let message = move || {
        notice.get().filter(|notice| notice.reconcile).map_or_else(
            || "Dữ liệu vừa thay đổi. Đọc lại trước khi quyết định tiếp.".to_owned(),
            |notice| notice.message,
        )
    };
    view! {
        <div id=id>
            {move || visible.get().then(|| view! {
                <InlineNotice
                    tone=Tone::Warning
                    message=message()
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

/// Why the buttons of one card are locked, said once under them. Each button points here with
/// `described_by`, so the reason is not repeated under every button.
#[component]
pub fn StaleNote(id: &'static str, #[prop(into)] visible: Signal<bool>) -> impl IntoView {
    move || {
        visible.get().then(|| {
            view! { <p id=id class="vk-admin-summary">"Đọc lại để quyết định tiếp."</p> }
        })
    }
}

#[component]
pub fn ActionNoticeView(
    id: &'static str,
    #[prop(into)] notice: Signal<Option<ActionNotice>>,
    /// The page's [`StaleBanner`] already says what needs reading again.
    #[prop(optional, into)]
    quiet: Signal<bool>,
    on_reconcile: Callback<()>,
) -> impl IntoView {
    view! {
        <div id=id role="status" aria-live="polite">
            {move || notice.get().filter(|n| !(n.reconcile && quiet.get())).map(|n| {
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
                <span class="vk-admin-code vk-admin-event__meta">{format!("eval={}", crate::identity::short_id(&eid))}</span>
            })}
            {actor_id.map(|aid| view! {
                <span class="vk-admin-code vk-admin-event__meta">{format!("actor={}", crate::identity::short_id(&aid))}</span>
            })}
            {grant_id.map(|gid| view! {
                <span class="vk-admin-code vk-admin-event__meta">{format!("grant={}", crate::identity::short_id(&gid))}</span>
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
    let references = [
        ("Mã ca", ev.case_id.clone()),
        ("Mã phản đối", ev.appeal_id.clone()),
        ("Mã người xử lý", ev.actor_id.clone()),
        ("Mã quyền", ev.grant_id.clone()),
        ("Mã đánh giá", ev.evaluation_id.clone()),
    ];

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
                    let href = format!("/moderation/appeals/{aid}");
                    view! {
                        <p class="vk-admin-event__line">
                            <span>"Phản đối liên quan: "</span>
                            <a class="vk-admin-code" href=href>{crate::identity::short_id(&aid)}</a>
                        </p>
                    }
                })}
                {withdrawn.then(|| view! {
                    <span class="vk-admin-pill" data-kind="warn">"Đã rút khỏi hiển thị công khai"</span>
                })}
                {legacy.then(|| view! {
                    <p class="vk-admin-event__legacy">
                        "Bản ghi cũ thiếu bằng chứng nguồn. Không suy diễn thành AI hay người."
                    </p>
                })}
                {references.iter().any(|(_, id)| id.is_some()).then(|| view! {
                    <crate::identity::ReferenceBlock>
                        {references.into_iter().filter_map(|(term, id)| id.map(|value| view! {
                            <crate::identity::ReferenceRow term=term value=value />
                        })).collect_view()}
                    </crate::identity::ReferenceBlock>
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
        <Surface tone=SurfaceTone::Low padding=Space::S6 radius=vink_ui::Radius::Lg label="Lịch sử kiểm duyệt tác phẩm">
            <section id="work-history" aria-labelledby="work-history-title">
                <Stack gap=Space::S3>
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title id="work-history-title">
                        "Lịch sử kiểm duyệt theo từng phiên bản"
                    </Heading>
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
                                                <span class="vk-admin-code">{crate::identity::short_id(&rev_id_text)}</span>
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
        <Surface tone=SurfaceTone::Low padding=Space::S6 radius=vink_ui::Radius::Lg label="Lịch sử nhận xét">
            <section id="comment-history" aria-labelledby="comment-history-title">
                <Stack gap=Space::S3>
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title id="comment-history-title">
                        "Lịch sử kiểm duyệt & hậu kiểm nhận xét"
                    </Heading>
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

/// Why a detail page has nothing to show. An item that is gone is final (#1353): one way back
/// and no “Thử lại”. Any other failure can be read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadProblem {
    Missing,
    Failed(String),
}

impl From<&Failure> for LoadProblem {
    fn from(failure: &Failure) -> Self {
        match failure {
            Failure::NotFound => Self::Missing,
            other => Self::Failed(other.message()),
        }
    }
}

#[component]
pub fn LoadErrorView(
    id: &'static str,
    problem: LoadProblem,
    /// “Không tìm thấy nhận xét này” and the like.
    missing: &'static str,
    on_retry: Callback<()>,
    on_back: Callback<()>,
) -> impl IntoView {
    match problem {
        LoadProblem::Missing => view! {
            <div id=id data-missing="true">
                <PageState icon=IconName::Search title=missing title_id="admin-page-title">
                    <Button variant=ButtonVariant::Tonal
                        on_press=move |_| on_back.run(())>"Về hàng chờ"</Button>
                </PageState>
            </div>
        }
        .into_any(),
        LoadProblem::Failed(message) => view! {
            <div id=id>
                <Stack gap=Space::S3>
                    <InlineNotice tone=Tone::Error message />
                    <div class="vk-admin-actions">
                        <Button variant=ButtonVariant::Tonal leading=IconName::Refresh
                            on_press=move |_| on_retry.run(())>"Thử lại"</Button>
                        <Button variant=ButtonVariant::Text leading=IconName::ArrowBack
                            on_press=move |_| on_back.run(())>"Về hàng chờ"</Button>
                    </div>
                </Stack>
            </div>
        }
        .into_any(),
    }
}
