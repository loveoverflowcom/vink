//! `/moderation/comments/:comment_id`: comment moderation, A-12 deep-link post-review
//! (`GET /post-review` + `GET /history`), OP-03 A restore (`VDR-MODERATION-COMMENT-RESTORE@r1`),
//! author-removal refusal, MOD-12 self-recusal, and append-only comment history.

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use vink_ui::{
    ActionState, Button, ButtonVariant, Heading, HeadingLevel, IconName, InlineNotice, LoadingView,
    Radius, Space, Stack, Surface, SurfaceTone, Tone, TypeRole,
};

use super::shared::{
    AskDialog, CommentHistorySection, LoadErrorView, LoadProblem, StaleBanner, StaleNote,
};
use super::state::{CommentLifecycle, derive_comment_lifecycle};
use super::{ModerationBackLink, ModerationStore, navigate_back_from_moderation};
use crate::api::{self, CommentDecisionAction, Failure};
use crate::ask::Ask;
use crate::drafts::{Drafts, dialog_key};
use crate::notice::{ActionNotice, ActionNoticeView};
use crate::report_return::{ReportReturn, report_return, with_report_return};
use crate::subject::{Landed, SubjectPage, SubjectWrite};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommentDialogOp {
    Reject { expected_version: i64 },
    Remove { expected_version: i64 },
    Hide { expected_version: i64 },
    Restore { expected_version: i64 },
}

fn place(comment_id: &str) -> String {
    format!("/moderation/comments/{comment_id}")
}

#[component]
pub fn CommentPage() -> impl IntoView {
    let store = ModerationStore::get();
    let returning = ReportReturn::get();
    let navigate = StoredValue::new_local(use_navigate());
    let params = use_params_map();
    let comment_id = Memo::new(move |_| params.with(|p| p.get("comment_id").unwrap_or_default()));
    let return_report = report_return();

    let history = RwSignal::new(None::<api::ModerationHistory>);
    let post_review = RwSignal::new(None::<Result<api::CommentPostReview, Failure>>);
    let queue_entry = RwSignal::new(None::<api::CommentQueueEntry>);
    let loading = RwSignal::new(false);
    let load_error = RwSignal::new(None::<LoadProblem>);
    let stale = RwSignal::new(false);
    let action_notice = RwSignal::new(None::<ActionNotice>);
    let page = SubjectPage::new(store.session, comment_id);

    let drafts = Drafts::get();
    let dialog_spec = RwSignal::new(None::<Ask>);
    let dialog_op = StoredValue::new(None::<CommentDialogOp>);

    let load_comment = move |cid: String, clear_notice: bool| {
        let Some(ticket) = page.begin_read(&cid) else {
            return;
        };
        loading.set(true);
        load_error.set(None);
        if clear_notice {
            action_notice.set(None);
        }
        queue_entry.set(store.cached_comment(&cid));
        leptos::task::spawn_local(async move {
            let hist_reply = api::get_comment_history(&cid).await;
            let pr_reply = api::get_comment_post_review(&cid).await;
            if !page.read_current(&ticket) {
                return;
            }
            if let Err(ref err) = hist_reply
                && err.ends_session()
            {
                store.session.refused(err);
                return;
            }
            if let Err(ref err) = pr_reply
                && err.ends_session()
            {
                store.session.refused(err);
                return;
            }
            loading.set(false);
            match hist_reply {
                Ok(h) => {
                    history.set(Some(h));
                    post_review.set(Some(pr_reply));
                    stale.set(false);
                }
                Err(err) => {
                    history.set(None);
                    post_review.set(None);
                    load_error.set(Some(LoadProblem::from(&err)));
                }
            }
        });
    };

    Effect::new(move |_| {
        let cid = comment_id.get();
        history.set(None);
        post_review.set(None);
        queue_entry.set(None);
        stale.set(false);
        action_notice.set(None);
        load_error.set(None);
        dialog_spec.set(None);
        page.open_subject();
        load_comment(cid, true);
    });

    let go_back = move || {
        navigate_back_from_moderation(
            return_report.get_untracked(),
            returning,
            store,
            &move |to| {
                navigate.with_value(|nav| nav(to, Default::default()));
            },
        );
    };

    // Closes the write. Its page shows the outcome; a page left meanwhile only loses the queue row
    // and what was sent.
    let finish_write = move |write: SubjectWrite,
                             result: Result<String, Failure>,
                             sent: Option<(Ask, String)>| {
        let landed = page.land(&write, &result);
        if result.is_ok() && landed != Landed::Dropped {
            store.evict_comment(write.subject());
            if let Some((ask, reason)) = &sent {
                drafts.forget_sent(&dialog_key(&place(write.subject()), ask), reason);
            }
        }
        if landed != Landed::Here {
            return;
        }
        if sent.is_some() {
            dialog_spec.set(None);
        }
        match result {
            Ok(msg) => {
                stale.set(false);
                action_notice.set(Some(ActionNotice {
                    tone: Tone::Success,
                    message: msg,
                    reconcile: false,
                }));
                load_comment(write.subject().to_owned(), false);
            }
            Err(err) if err.ends_session() => {
                store.session.refused(&err);
            }
            Err(err) if err.write_outcome_uncertain() => {
                stale.set(true);
                action_notice.set(Some(ActionNotice {
                    tone: Tone::Warning,
                    message: "Chưa rõ thao tác nhận xét đã lưu hay chưa. Bấm “Đọc lại” để kiểm tra lịch sử và phiên bản.".into(),
                    reconcile: true,
                }));
            }
            Err(err) => {
                let lock = err.is_stale_lock();
                if lock {
                    stale.set(true);
                }
                action_notice.set(Some(ActionNotice {
                    tone: if lock { Tone::Warning } else { Tone::Error },
                    message: err.message(),
                    reconcile: lock,
                }));
            }
        }
    };

    let run_approve = move |expected_version: i64| {
        let cid = comment_id.get_untracked();
        let Some(write) = page.begin_write(&cid) else {
            return;
        };
        action_notice.set(None);
        leptos::task::spawn_local(async move {
            let reply =
                api::decide_comment(&cid, expected_version, CommentDecisionAction::Approve, None)
                    .await;
            let mapped = reply.map(|_| "Đã duyệt nhận xét.".to_owned());
            finish_write(write, mapped, None);
        });
    };

    let on_dialog_submit = Callback::new(move |reason: String| {
        let cid = comment_id.get_untracked();
        let (Some(op), Some(ask)) = (dialog_op.get_value(), dialog_spec.get_untracked()) else {
            return;
        };
        let Some(write) = page.begin_write(&cid) else {
            return;
        };
        leptos::task::spawn_local(async move {
            let sent = (ask, reason.clone());
            let reply = match op {
                CommentDialogOp::Reject { expected_version } => api::decide_comment(
                    &cid,
                    expected_version,
                    CommentDecisionAction::Reject,
                    Some(reason),
                )
                .await
                .map(|_| "Đã từ chối nhận xét.".to_owned()),
                CommentDialogOp::Remove { expected_version } => api::decide_comment(
                    &cid,
                    expected_version,
                    CommentDecisionAction::Remove,
                    Some(reason),
                )
                .await
                .map(|_| "Đã gỡ nhận xét.".to_owned()),
                CommentDialogOp::Hide { expected_version } => {
                    api::hide_comment(&cid, expected_version, reason)
                        .await
                        .map(|_| "Đã ẩn nhận xét.".to_owned())
                }
                CommentDialogOp::Restore { expected_version } => {
                    api::restore_comment(&cid, expected_version, reason)
                        .await
                        .map(|_| "Đã khôi phục nhận xét.".to_owned())
                }
            };
            finish_write(write, reply, Some(sent));
        });
    });

    let busy = page.busy();
    let locked = Signal::derive(move || stale.get() || busy.get());

    let btn_state = Signal::derive(move || {
        if busy.get() {
            ActionState::pending("Đang lưu")
        } else if stale.get() {
            ActionState::Disabled { reason: None }
        } else {
            ActionState::Enabled
        }
    });

    view! {
        <section id="comment-mod-page" class="vk-admin-page" aria-labelledby="comment-heading">
            <div class="vk-admin-backbar">
                <ModerationBackLink id="comment-back" return_report on_back=Callback::new(move |_| go_back()) />
                <Button
                    id="comment-reload"
                    variant=ButtonVariant::Tonal
                    leading=IconName::Refresh
                    state=Signal::derive(move || {
                        if loading.get() {
                            ActionState::pending("Đang đọc")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| load_comment(comment_id.get_untracked(), true)
                >"Đọc lại nhận xét"</Button>
            </div>

            {move || (loading.get() && history.with(Option::is_none)).then(|| view! {
                <div class="vk-admin-loading" role="status">
                    <LoadingView />
                    <span class="vk-ui-visually-hidden">"Đang tải lịch sử và trạng thái hậu kiểm nhận xét…"</span>
                </div>
            })}

            {move || load_error.get().map(|problem| view! {
                <LoadErrorView
                    id="comment-load-error"
                    problem
                    missing="Không tìm thấy nhận xét này"
                    on_retry=Callback::new(move |_| load_comment(comment_id.get_untracked(), true))
                    on_back=Callback::new(move |_| navigate.with_value(|nav| nav("/moderation", Default::default())))
                />
            })}

            {move || {
                let Some(h) = history.get() else {
                    return ().into_any();
                };
                let pr_res = post_review
                    .get()
                    .unwrap_or(Err(Failure::NotFound));
                let entry = queue_entry.get();
                let lifecycle = derive_comment_lifecycle(&h.events, entry.as_ref(), &pr_res);
                let (status_label, pill_kind, version_display) = match &lifecycle {
                    CommentLifecycle::Pending { version, .. } => ("Đang chờ duyệt", "neutral", *version),
                    CommentLifecycle::Approved { post_review_version } => ("Đã duyệt", "ok", *post_review_version),
                    CommentLifecycle::HiddenByModeration { post_review_version } => ("Đã ẩn do hậu kiểm", "warn", *post_review_version),
                    CommentLifecycle::RemovedOrUnavailable { .. } => (
                        "Đã gỡ / Không khả dụng",
                        "muted",
                        h.events.last().and_then(|e| e.moderation_version).unwrap_or(1),
                    ),
                    CommentLifecycle::Recused => (
                        "Tự né",
                        "warn",
                        h.events.last().and_then(|e| e.moderation_version).unwrap_or(1),
                    ),
                    CommentLifecycle::RejectedInQueue => (
                        "Đã từ chối tại hàng chờ",
                        "muted",
                        h.events.last().and_then(|e| e.moderation_version).unwrap_or(1),
                    ),
                };
                let entry_for_facts = entry.as_ref().map(|e| e.author_display_name.clone());
                let entry_for_body = entry;
                let cid = h.comment_id.clone().unwrap_or_else(|| comment_id.get_untracked());

                view! {
                    <Stack gap=Space::S6>
                        <header class="vk-admin-page__header">
                            <div id="comment-heading" class="vk-admin-focus-anchor" tabindex="-1">
                                <h1 id="admin-page-title" class="vk-admin-case-title">
                                    "Kiểm duyệt & hậu kiểm nhận xét"
                                </h1>
                            </div>
                            <div class="vk-admin-row__badges" id="comment-status">
                                <span class="vk-admin-pill" data-kind=pill_kind>{status_label}</span>
                                <span class="vk-admin-pill">{format!("v{version_display}")}</span>
                            </div>
                        </header>

                        <StaleBanner
                            id="comment-stale-notice"
                            visible=stale
                            notice=action_notice
                            on_reload=Callback::new(move |_| load_comment(comment_id.get_untracked(), true))
                        />

                        <div class="vk-admin-detail-grid">
                            <div class="vk-admin-detail-area--evidence">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Nội dung nhận xét">
                                    <section id="comment-body" aria-labelledby="comment-body-title">
                                        <Stack gap=Space::S3>
                                            <Heading level=HeadingLevel::H2 role=TypeRole::Title id="comment-body-title">
                                                "Nội dung nhận xét"
                                            </Heading>
                                            {match entry_for_body {
                                                Some(e) => view! {
                                                    <div id="comment-body-text" class="vk-admin-snapshot">
                                                        <div class="vk-admin-poem">{e.body_text}</div>
                                                    </div>
                                                }.into_any(),
                                                None => view! {
                                                    <InlineNotice
                                                        tone=Tone::Info
                                                        message="Nội dung nhận xét không hiện khi đã rời hàng chờ."
                                                    />
                                                }.into_any(),
                                            }}
                                        </Stack>
                                    </section>
                                </Surface>
                            </div>

                            <div class="vk-admin-detail-area--actions vk-admin-detail-area--pinned">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Hành động nhận xét">
                                    <section id="comment-actions" aria-labelledby="comment-actions-title">
                                        <Stack gap=Space::S4>
                                            <Heading level=HeadingLevel::H2 role=TypeRole::Title id="comment-actions-title">
                                                "Quyết định kiểm duyệt"
                                            </Heading>
                                            <ActionNoticeView
                                                id="comment-notice"
                                                notice=action_notice
                                                quiet=stale
                                                on_reconcile=Callback::new(move |_| load_comment(comment_id.get_untracked(), false))
                                            />
                                            {match lifecycle {
                                                CommentLifecycle::Pending { version, can_decide: true } => view! {
                                                    <Stack gap=Space::S4>
                                                    <div class="vk-admin-action-pair">
                                                        <Button
                                                            id="comment-approve"
                                                            variant=ButtonVariant::Filled
                                                            state=btn_state
                                                            described_by="comment-stale-note"
                                                            describe_when=stale
                                                            on_press=move |_| run_approve(version)
                                                        >"Duyệt"</Button>
                                                        <Button
                                                            id="comment-reject"
                                                            variant=ButtonVariant::Tonal
                                                            has_popup="dialog"
                                                            state=btn_state
                                                            described_by="comment-stale-note"
                                                            describe_when=stale
                                                            on_press=move |_| {
                                                                if locked.get_untracked() {
                                                                    return;
                                                                }
                                                                dialog_op.set_value(Some(CommentDialogOp::Reject { expected_version: version }));
                                                                dialog_spec.set(Some(Ask::RejectComment));
                                                            }
                                                        >"Từ chối"</Button>
                                                    </div>
                                                    <div class="vk-admin-decision__actions vk-admin-divider">
                                                        <Button
                                                            id="comment-remove"
                                                            variant=ButtonVariant::DangerTonal
                                                            has_popup="dialog"
                                                            state=btn_state
                                                            described_by="comment-stale-note"
                                                            describe_when=stale
                                                            on_press=move |_| {
                                                                if locked.get_untracked() {
                                                                    return;
                                                                }
                                                                dialog_op.set_value(Some(CommentDialogOp::Remove { expected_version: version }));
                                                                dialog_spec.set(Some(Ask::RemoveComment));
                                                            }
                                                        >"Gỡ bỏ"</Button>
                                                    </div>
                                                    </Stack>
                                                }.into_any(),
                                                CommentLifecycle::Pending { can_decide: false, .. } | CommentLifecycle::Recused => view! {
                                                    <div id="comment-recused-notice">
                                                        <InlineNotice
                                                            tone=Tone::Warning
                                                            message="Bạn là tác giả nhận xét hoặc tác giả bài viết nên không thể duyệt, ẩn hoặc khôi phục."
                                                        />
                                                    </div>
                                                }.into_any(),
                                                CommentLifecycle::Approved { post_review_version } => view! {
                                                    <div class="vk-admin-decision__actions">
                                                        <Button
                                                            id="comment-hide"
                                                            variant=ButtonVariant::DangerTonal
                                                            has_popup="dialog"
                                                            state=btn_state
                                                            described_by="comment-stale-note"
                                                            describe_when=stale
                                                            on_press=move |_| {
                                                                if locked.get_untracked() {
                                                                    return;
                                                                }
                                                                dialog_op.set_value(Some(CommentDialogOp::Hide { expected_version: post_review_version }));
                                                                dialog_spec.set(Some(Ask::HideComment));
                                                            }
                                                        >"Ẩn nhận xét"</Button>
                                                    </div>
                                                }.into_any(),
                                                CommentLifecycle::HiddenByModeration { post_review_version } => view! {
                                                    <div class="vk-admin-decision__actions">
                                                        <Button
                                                            id="comment-restore"
                                                            variant=ButtonVariant::Filled
                                                            has_popup="dialog"
                                                            state=btn_state
                                                            described_by="comment-stale-note"
                                                            describe_when=stale
                                                            on_press=move |_| {
                                                                if locked.get_untracked() {
                                                                    return;
                                                                }
                                                                dialog_op.set_value(Some(CommentDialogOp::Restore { expected_version: post_review_version }));
                                                                dialog_spec.set(Some(Ask::RestoreComment));
                                                            }
                                                        >"Khôi phục nhận xét"</Button>
                                                    </div>
                                                }.into_any(),
                                                CommentLifecycle::RemovedOrUnavailable { message, .. } => view! {
                                                    <div id="comment-op03-removed-notice">
                                                        <InlineNotice tone=Tone::Info message />
                                                    </div>
                                                }.into_any(),
                                                CommentLifecycle::RejectedInQueue => view! {
                                                    <InlineNotice
                                                        tone=Tone::Info
                                                        message="Nhận xét bị từ chối trước khi đăng. Chỉ khôi phục được nhận xét bị ẩn do hậu kiểm."
                                                    />
                                                }.into_any(),
                                            }}
                                            <StaleNote id="comment-stale-note" visible=stale />
                                        </Stack>
                                    </section>
                                </Surface>
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Thông tin nhận xét">
                                    <Stack gap=Space::S4>
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Thông tin nhận xét"</Heading>
                                        <dl id="comment-facts" class="vk-admin-facts vk-admin-facts--rows">
                                            <div>
                                                <dt>"Thuộc tác phẩm"</dt>
                                                <dd><a href=with_report_return(&format!("/moderation/works/{}", h.work_id), return_report.get().as_deref())>{format!("Tác phẩm {}", crate::identity::short_id(&h.work_id))}</a></dd>
                                            </div>
                                            <div>
                                                <dt>"Phiên bản"</dt>
                                                <dd>{format!("v{version_display}")}</dd>
                                            </div>
                                            {entry_for_facts.map(|author| view! {
                                                <div>
                                                    <dt>"Tác giả"</dt>
                                                    <dd>{author}</dd>
                                                </div>
                                            })}
                                        </dl>
                                        <crate::identity::ReferenceBlock id="comment-reference" list_id="comment-reference-list">
                                            <crate::identity::ReferenceRow
                                                term="Mã nhận xét"
                                                copy_id="comment-copy-id"
                                                value=cid
                                            />
                                            <crate::identity::ReferenceRow
                                                term="Mã tác phẩm"
                                                copy_id="comment-copy-work-id"
                                                value=h.work_id.clone()
                                            />
                                        </crate::identity::ReferenceBlock>
                                    </Stack>
                                </Surface>
                            </div>

                            <div class="vk-admin-detail-area--history">
                                <CommentHistorySection history=history />
                            </div>
                        </div>
                    </Stack>
                }
                .into_any()
            }}

            <AskDialog
                ask=dialog_spec
                place=Signal::derive(move || place(&comment_id.get()))
                busy=busy
                on_submit=on_dialog_submit
            />
        </section>
    }
}
