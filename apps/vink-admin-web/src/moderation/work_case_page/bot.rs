//! D5. Bot-only presentation of the same Staff case, read tickets, drafts and writes.
use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Avatar, AvatarKind, AvatarSize, Button, ButtonKind, ButtonVariant, ChoiceOption,
    FieldMode, Icon, IconName, InlineNotice, RadioGroup, RadioVariant, TextArea, TextInput, Tone,
};

use crate::api::{self, WorkRejectionKind};
use crate::ask::MAX_DECISION_REASON;
use crate::identity::{BotLabel, avatar_image};
use crate::moderation::shared::history_event_row;
use crate::moderation::snapshot::Review;
use crate::moderation::state::{bot_blocker, bot_level};
use crate::notice::ActionNotice;
use crate::report_return::with_report_return;

#[derive(Clone, Copy)]
pub(super) struct Controls {
    pub public: bool,
    pub choice: RwSignal<Option<String>>,
    pub reason_kind: RwSignal<Option<String>>,
    pub kind_error: RwSignal<Option<String>>,
    pub reason_input: RwSignal<String>,
    pub reason_error: RwSignal<Option<String>>,
    pub note_input: RwSignal<String>,
    pub note_error: RwSignal<Option<String>>,
    pub note_count: Signal<String>,
    pub stale: RwSignal<bool>,
    pub locked: Signal<bool>,
    pub btn_state: Signal<ActionState>,
    pub action_notice: RwSignal<Option<ActionNotice>>,
    pub history: RwSignal<Option<api::ModerationHistory>>,
    pub history_failed: RwSignal<bool>,
    pub raised: RwSignal<bool>,
    pub return_report: Memo<Option<String>>,
    pub claim: Callback<()>,
    pub release: Callback<()>,
    pub takeover: Callback<()>,
    pub conclude: Callback<()>,
    pub note: Callback<leptos::ev::SubmitEvent>,
    pub reload: Callback<()>,
    pub back: Callback<()>,
}

fn notice(ui: Controls) -> impl IntoView {
    move || {
        let notice = ui.action_notice.get().filter(|n| n.tone != Tone::Success)?;
        Some(view! {
            <div id="work-action-notice" role="alert" tabindex="-1" class="vk-admin-focus-anchor">
                <InlineNotice tone=notice.tone message=notice.message />
                {ui.stale.get().then(|| view! {
                    <Button id="work-reconcile" variant=ButtonVariant::Tonal on_press=ui.reload>
                        {if notice.reconcile { "Kiểm tra lại" } else { "Đọc lại" }}
                    </Button>
                })}
            </div>
        })
    }
}

fn reason_options(ui: Controls) -> AnyView {
    if ui.public {
        return view! { <p>"Chỉ thu hồi bản đang công khai vì vi phạm quy tắc."</p> }.into_any();
    }
    view! {
        <RadioGroup id="work-reason-kind" legend="Loại lý do" variant=RadioVariant::Segmented
            options=vec![ChoiceOption::new("policy", "Vi phạm quy tắc"), ChoiceOption::new("editorial", "Lý do biên tập")]
            value=ui.reason_kind disabled=ui.locked required=true error=ui.kind_error
            on_change=Callback::new(move |value| {
                ui.reason_kind.set(Some(value));
                ui.kind_error.set(None);
            }) />
    }.into_any()
}

fn form(ui: Controls, case: &api::CaseDetail, review: Review) -> impl IntoView + use<> {
    let approve_block = bot_blocker(
        case.review_level.as_deref(),
        case.author_standing.as_deref(),
        true,
    );
    let reject_block = bot_blocker(
        case.review_level.as_deref(),
        case.author_standing.as_deref(),
        false,
    );
    let illustrated = !case.images.is_empty();
    let rejecting = move || ui.choice.with(|c| c.as_deref() == Some("reject"));
    view! {
        <RadioGroup id="work-verdict" legend="Quyết định" variant=RadioVariant::Segmented
            options=vec![ChoiceOption::new("approve", "Duyệt"), ChoiceOption::new("reject", "Từ chối")]
            value=ui.choice disabled=ui.locked required=true
            on_change=Callback::new(move |value| ui.choice.set(Some(value))) />
        <Show when=rejecting>
            {reason_options(ui)}
            <TextArea id="work-author-message" label="Lời nhắn gửi tác giả" rows=3 required=true
                value=ui.reason_input error=ui.reason_error
                mode=Signal::derive(move || if ui.locked.get() { FieldMode::ReadOnly } else { FieldMode::Editable })
                on_input=move |input: TextInput| {
                    ui.reason_input.set(input.value);
                    ui.reason_error.set(None);
                } />
            <p class="vk-admin-char-count">{move || format!("{}/{}", ui.reason_input.with(|v| v.chars().count()), MAX_DECISION_REASON)}</p>
        </Show>
        {notice(ui)}
        {move || ui.choice.get().map(|choice| {
            let approve = choice == "approve";
            let state = Signal::derive(move || {
                if ui.stale.get() {
                    return ActionState::disabled("Cần đọc lại ca trước khi gửi.");
                }
                if ui.locked.get() {
                    return ActionState::pending("Đang xử lý");
                }
                let block = if approve {
                    approve_block.or_else(|| (illustrated && !review.ready()).then_some("Chưa duyệt được: ảnh chưa tải."))
                } else { reject_block };
                block.map_or(ActionState::Enabled, ActionState::disabled)
            });
            view! {
                <div id="work-approval-block" tabindex="-1" class="vk-admin-decision__submit">
                    <Button id="work-case-conclude" state=state on_press=ui.conclude
                        variant=if approve { ButtonVariant::Filled } else { ButtonVariant::Danger }>
                        {if approve { "Duyệt và công khai" } else { "Từ chối" }}
                    </Button>
                </div>
            }
        })}
    }
}

fn reviewer(event: api::ModerationEvent) -> impl IntoView {
    let role = match event.actor_role.as_deref() {
        Some("admin") => "Admin",
        Some("moderator") => "Moderator",
        _ => "Người duyệt",
    };
    let kind = match event.reason_kind {
        Some(WorkRejectionKind::Editorial) => Some("Lý do biên tập"),
        Some(WorkRejectionKind::Policy) => Some("Vi phạm quy tắc"),
        _ => None,
    };
    view! {
        <div class="vk-admin-person">
            {event.actor.as_ref().map(|person| view! {
                <Avatar name=person.display_name.clone() identity_key=person.principal_id.clone()
                    image=avatar_image(person.avatar.as_ref()) size=AvatarSize::Small kind=AvatarKind::Account decorative=true />
            })}
            <div class="vk-admin-person__text">
                {event.actor.map(|person| view! { <strong>{person.display_name}</strong> })}
                <p>{role}" · "<Timestamp instant=event.occurred_at mode=TimeMode::Social /></p>
            </div>
        </div>
        {kind.map(|label| view! { <p>{label}</p> })}
    }
}

fn notes(case: &api::CaseDetail, ui: Controls, editable: bool) -> impl IntoView + use<> {
    let rows = case
        .notes
        .iter()
        .map(|n| {
            view! {
                <li class="vk-admin-event">
                    <Timestamp instant=n.created_at.clone() mode=TimeMode::Absolute />
                    <p class="vk-admin-event__line">{n.note.clone()}</p>
                </li>
            }
        })
        .collect_view();
    view! {
        <details id="work-case-notes">
            <summary>"Ghi chú nội bộ"<Icon name=IconName::ExpandMore /></summary>
            <div class="vk-admin-bot-stack">
                <p>"Không gửi cho tác giả."</p>
                <ul class="vk-admin-event-list">{rows}</ul>
                {editable.then(|| view! {
                    <form id="work-note-form" class="vk-admin-bot-stack" on:submit=move |ev| ui.note.run(ev)>
                        <TextArea id="work-note-input" label="Thêm ghi chú nội bộ" rows=3
                            value=ui.note_input error=ui.note_error
                            on_input=move |input: TextInput| {
                                ui.note_input.set(input.value);
                                ui.note_error.set(None);
                            } />
                        <p class="vk-admin-char-count">{move || ui.note_count.get()}</p>
                        <Button id="work-note-submit" kind=ButtonKind::Submit
                            variant=ButtonVariant::Tonal state=ui.btn_state>"Lưu ghi chú"</Button>
                    </form>
                })}
            </div>
        </details>
    }
}

pub(super) fn page(
    case: api::CaseDetail,
    title: String,
    doc: Option<AnyView>,
    review: Review,
    claimant: bool,
    recused: bool,
    ui: Controls,
) -> impl IntoView {
    let closed = matches!(case.state.as_str(), "concluded" | "closed");
    let queued = case.state == "queued";
    let mine = case.state == "claimed" && claimant && !recused;
    let escalated = case.state == "escalated";
    let level = bot_level(case.review_level.as_deref());
    let revision = case.revision_id.clone();
    let cid = case.id.clone();
    let rid = revision.clone();
    let result = Memo::new(move |_| {
        ui.history.with(|h| {
            h.as_ref()?
                .events
                .iter()
                .find(|e| {
                    e.case_id.as_ref() == Some(&cid)
                        && e.revision_id == rid
                        && matches!(e.action.as_str(), "approve" | "reject")
                })
                .cloned()
        })
    });
    let claimed = case.state == "claimed";
    let heading = move || {
        if closed {
            result.with(|ev| match ev.as_ref().map(|e| e.action.as_str()) {
                Some("approve") => "Đã duyệt và công khai",
                Some("reject") => "Đã từ chối",
                _ if ui.history_failed.get() => "Chưa đọc được kết quả",
                _ if ui.history.with(Option::is_none) => "Đang đọc kết quả…",
                _ => "Bài này không còn chờ duyệt",
            })
        } else if mine {
            "Bạn đang duyệt"
        } else if escalated {
            "Đã chuyển lên Admin"
        } else if claimed {
            "Người khác đang duyệt"
        } else {
            "Chờ người duyệt"
        }
    };
    let controls = if mine {
        form(ui, &case, review).into_any()
    } else {
        view! {
            {notice(ui)}
            {closed.then(|| view! {
                {move || result.get().map(reviewer)}
                <Button id="work-return" variant=ButtonVariant::Tonal on_press=ui.back>
                    {move || if ui.return_report.get().is_some() { "Về báo cáo" } else { "Về hàng chờ" }}
                </Button>
            })}
            {(!recused && queued && case.claimed_by.is_none()).then(|| view! {
                <Button id="work-case-claim" state=ui.btn_state on_press=ui.claim>"Nhận duyệt"</Button>
            })}
            {(!recused && (escalated || (claimed && case.claimed_by.is_some()))).then(|| view! {
                <Button id="work-case-takeover" state=ui.btn_state has_popup="dialog" on_press=ui.takeover>"Tiếp quản"</Button>
            })}
            <Show when=move || ui.reason_input.with(|s| !s.is_empty())>
                <TextArea id="work-author-message" label="Lời nhắn bạn đã viết" rows=3
                    mode=FieldMode::ReadOnly value=ui.reason_input on_input=|_: TextInput| {} />
            </Show>
        }.into_any()
    };
    let notes = notes(&case, ui, (claimed || queued || escalated) && !recused);
    let illustrated = !case.images.is_empty();
    view! {
        <div class="vk-admin-bot-case">
            <article id="work-snapshot" class="vk-admin-bot-stack" aria-labelledby="admin-page-title">
                <p class="vk-admin-case-meta">"Gửi "<Timestamp instant=case.created_at mode=TimeMode::Social /></p>
                <div id="work-heading" tabindex="-1" class="vk-admin-focus-anchor">
                    <h1 id="admin-page-title" class="vk-admin-case-title">{title}</h1>
                </div>
                <div class="vk-admin-person">
                    <Avatar name=case.author_name.clone() identity_key=case.author_id
                        image=avatar_image(case.avatar.as_ref()) size=AvatarSize::Small kind=AvatarKind::Account decorative=true />
                    <strong>{case.author_name}" "<BotLabel /></strong>
                </div>
                <div id="work-snapshot-body" class="vk-admin-snapshot">
                    {doc.unwrap_or_else(|| view! { <p>"Bản gửi không còn trong phạm vi đọc."</p> }.into_any())}
                </div>
            </article>
            <aside class="vk-admin-bot-stack" aria-labelledby="work-actions-title">
                <section id="work-decision" class="vk-admin-bot-stack">
                    <div class="vk-admin-bot-owner">
                        <h2 id="work-actions-title" class="vk-admin-focus-anchor" tabindex="-1">{heading}</h2>
                        {mine.then(|| view! {
                            <Button id="work-case-release" variant=ButtonVariant::Text state=ui.btn_state on_press=ui.release>"Thôi duyệt"</Button>
                        })}
                    </div>
                    {recused.then(|| view! { <InlineNotice tone=Tone::Warning message="Bạn không thể duyệt bài của mình." /> })}
                    {(!escalated && !closed).then(|| {
                        let (label, help) = level.unwrap_or(("Chưa rõ mức duyệt", "Hãy đọc lại ca."));
                        view! {
                            <div>
                                <span id="work-level" class="vk-admin-pill" data-kind=if label == "Cần Admin duyệt" { "warn" } else { "info" }>
                                    <Icon name=IconName::VerifiedUser />{label}
                                </span>
                                <p class="vk-admin-summary">{help}</p>
                            </div>
                        }
                    })}
                    {move || ui.raised.get().then(|| view! { <InlineNotice tone=Tone::Info message="Bot vừa xin Admin duyệt." /> })}
                    {(illustrated && !closed).then(|| review.readiness(false))}
                    {controls}
                </section>
                {notes}
                <details>
                    <summary>"Lịch sử bản này"<Icon name=IconName::ExpandMore /></summary>
                    {move || {
                        if ui.history_failed.get() {
                            return view! { <p>"Chưa đọc được lịch sử. Hãy đọc lại ca."</p> }.into_any();
                        }
                        let rows = ui.history.with(|h| h.as_ref().map(|h| h.events.iter()
                            .filter(|e| e.revision_id == revision).map(history_event_row).collect_view()));
                        view! { <ul id="work-history-list" class="vk-admin-event-list">{rows}</ul> }.into_any()
                    }}
                </details>
                <a id="work-case-to-work" href=with_report_return(
                    &format!("/moderation/works/{}", case.work_id),
                    ui.return_report.get().as_deref(),
                )>"Mở trang Tác phẩm"</a>
                <crate::identity::ReferenceBlock id="work-reference" list_id="work-facts">
                    <crate::identity::ReferenceRow term="Mã ca" value_id="work-case-id" copy_id="work-copy-case-id" value=case.id />
                    <dt>"Phiên bản ca"</dt><dd id="work-case-version">{format!("v{}",case.version)}</dd>
                    <crate::identity::ReferenceRow
                        term="Tác phẩm"
                        value_id="work-case-work-id"
                        copy_id="work-copy-work-id"
                        value=case.work_id
                    />
                    {case.revision_id.map(|rev| view! {
                        <crate::identity::ReferenceRow term="Bản gửi" copy_id="work-copy-revision-id" value=rev />
                    })}
                    <dt>"Phiên bản quyết định"</dt><dd>{format!("v{}",case.decision_version)}</dd>
                    {case.document.map(|doc| view! { <dt>"Định dạng"</dt><dd>{doc.format}</dd> })}
                    {case.content_digest.map(|digest| view! {
                        <crate::identity::ReferenceRow term="Mã kiểm tra bản gửi" copy_id="work-copy-digest" value=digest />
                    })}
                </crate::identity::ReferenceBlock>
            </aside>
        </div>
    }
}
