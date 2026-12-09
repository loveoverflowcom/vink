//! `/kiem-duyet/nhan-xet/:comment_id`: comment moderation, A-12 deep-link post-review
//! (`GET /post-review` + `GET /history`), OP-03 A restore (`VDR-MODERATION-COMMENT-RESTORE@r1`),
//! author-removal refusal, MOD-12 self-recusal, and append-only comment history.

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use vink_ui::{
    ActionState, Button, ButtonVariant, Heading, HeadingLevel, IconName, InlineNotice,
    LoadingIndicator, Radius, Space, Stack, Surface, SurfaceTone, Text, TextTone, Tone, TypeRole,
};

use super::shared::{
    ActionNotice, ActionNoticeView, CommentHistorySection, LoadErrorView, ReasonDialog,
    ReasonDialogSpec, ReasonKind, StaleBanner,
};
use super::state::{CommentLifecycle, InFlightGuard, derive_comment_lifecycle};
use super::{ModerationStore, back_to_queue_or};
use crate::api::{self, CommentDecisionAction, Failure};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommentDialogOp {
    Reject { expected_version: i64 },
    Remove { expected_version: i64 },
    Hide { expected_version: i64 },
    Restore { expected_version: i64 },
}

#[component]
pub fn CommentPage() -> impl IntoView {
    let store = ModerationStore::get();
    let navigate = StoredValue::new_local(use_navigate());
    let params = use_params_map();
    let comment_id = Memo::new(move |_| params.with(|p| p.get("comment_id").unwrap_or_default()));

    let history = RwSignal::new(None::<api::ModerationHistory>);
    let post_review = RwSignal::new(None::<Result<api::CommentPostReview, Failure>>);
    let queue_entry = RwSignal::new(None::<api::CommentQueueEntry>);
    let loading = RwSignal::new(false);
    let load_error = RwSignal::new(None::<String>);
    let stale = RwSignal::new(false);
    let action_notice = RwSignal::new(None::<ActionNotice>);
    let in_flight = RwSignal::new(InFlightGuard::default());
    // A read is applied only if it is still the latest one for this page (ABA-safe).
    let read_seq = StoredValue::new(0_u64);

    let dialog_spec = RwSignal::new(None::<ReasonDialogSpec>);
    let dialog_op = StoredValue::new(None::<CommentDialogOp>);

    let load_comment = move |cid: String, clear_notice: bool| {
        if cid.is_empty() {
            return;
        }
        let Some(scope) = store.session.scope() else {
            return;
        };
        let seq = read_seq.get_value() + 1;
        read_seq.set_value(seq);
        loading.set(true);
        load_error.set(None);
        if clear_notice {
            action_notice.set(None);
        }
        queue_entry.set(store.cached_comment(&cid));
        leptos::task::spawn_local(async move {
            let hist_reply = api::get_comment_history(&cid).await;
            let pr_reply = api::get_comment_post_review(&cid).await;
            if loading.is_disposed()
                || store.session.scope().as_ref() != Some(&scope)
                || read_seq.get_value() != seq
            {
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
                    load_error.set(Some(err.message()));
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
        in_flight.update(InFlightGuard::clear);
        load_comment(cid, true);
    });

    let go_back = move || {
        back_to_queue_or("/kiem-duyet", &move |to| {
            navigate.with_value(|nav| nav(to, Default::default()));
        });
    };

    let finish_write = move |cid: String, result: Result<String, Failure>, close_dialog: bool| {
        if close_dialog {
            dialog_spec.set(None);
        }
        match result {
            Ok(msg) => {
                stale.set(false);
                store.evict_comment(&cid);
                action_notice.set(Some(ActionNotice {
                    tone: Tone::Success,
                    message: msg,
                    reconcile: false,
                }));
                load_comment(cid, false);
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
        let Some(scope) = store.session.scope() else {
            return;
        };
        let mut ticket = None;
        in_flight.update(|g| ticket = g.begin(&cid));
        let Some(ticket) = ticket else { return };
        action_notice.set(None);
        leptos::task::spawn_local(async move {
            let reply =
                api::decide_comment(&cid, expected_version, CommentDecisionAction::Approve, None)
                    .await;
            if in_flight.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                return;
            }
            in_flight.update(|g| {
                g.finish(&ticket);
            });
            let mapped = reply.map(|dec| format!("Đã duyệt nhận xét (v{}).", dec.version));
            finish_write(cid, mapped, false);
        });
    };

    let on_dialog_submit = Callback::new(move |reason: String| {
        let cid = comment_id.get_untracked();
        let Some(op) = dialog_op.get_value() else {
            return;
        };
        let Some(scope) = store.session.scope() else {
            return;
        };
        let mut ticket = None;
        in_flight.update(|g| ticket = g.begin(&cid));
        let Some(ticket) = ticket else { return };
        leptos::task::spawn_local(async move {
            let reply = match op {
                CommentDialogOp::Reject { expected_version } => api::decide_comment(
                    &cid,
                    expected_version,
                    CommentDecisionAction::Reject,
                    Some(reason),
                )
                .await
                .map(|d| format!("Đã từ chối nhận xét (v{}).", d.version)),
                CommentDialogOp::Remove { expected_version } => api::decide_comment(
                    &cid,
                    expected_version,
                    CommentDecisionAction::Remove,
                    Some(reason),
                )
                .await
                .map(|d| format!("Đã gỡ nhận xét (v{}).", d.version)),
                CommentDialogOp::Hide { expected_version } => {
                    api::hide_comment(&cid, expected_version, reason)
                        .await
                        .map(|d| format!("Đã ẩn nhận xét ở hậu kiểm (v{}).", d.version))
                }
                CommentDialogOp::Restore { expected_version } => {
                    api::restore_comment(&cid, expected_version, reason)
                        .await
                        .map(|d| format!("Đã khôi phục nhận xét theo OP-03 A (v{}).", d.version))
                }
            };
            if in_flight.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                return;
            }
            in_flight.update(|g| {
                g.finish(&ticket);
            });
            finish_write(cid, reply, true);
        });
    });

    let busy = Signal::derive(move || in_flight.with(InFlightGuard::busy));
    let locked = Signal::derive(move || stale.get() || busy.get());

    let btn_state = Signal::derive(move || {
        if busy.get() {
            ActionState::pending("Đang lưu")
        } else if stale.get() {
            ActionState::disabled("Cần đọc lại nhận xét sau xung đột 409")
        } else {
            ActionState::Enabled
        }
    });

    view! {
        <section id="comment-mod-page" class="vk-admin-page" aria-labelledby="comment-heading">
            <div class="vk-admin-backbar">
                <Button
                    id="comment-back"
                    variant=ButtonVariant::Text
                    leading=IconName::ArrowBack
                    on_press=move |_| go_back()
                >"← Hàng chờ Kiểm duyệt & AI"</Button>
                <Button
                    id="comment-reload"
                    variant=ButtonVariant::Outlined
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
                    <LoadingIndicator />
                    <Text role=TypeRole::Body>"Đang tải lịch sử và trạng thái hậu kiểm nhận xét…"</Text>
                </div>
            })}

            {move || load_error.get().map(|message| view! {
                <LoadErrorView
                    id="comment-load-error"
                    message
                    on_retry=Callback::new(move |_| load_comment(comment_id.get_untracked(), true))
                    on_back=Callback::new(move |_| go_back())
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
                        "Tự né (MOD-12)",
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
                            on_reload=Callback::new(move |_| load_comment(comment_id.get_untracked(), true))
                        />

                        <div class="vk-admin-detail-grid">
                            <div class="vk-admin-detail-area--evidence">
                                <Stack gap=Space::S4>
                                    <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Nội dung nhận xét">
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
                                                            message="Mở trực tiếp theo mã (A-12): API Staff hậu kiểm/lịch sử chỉ trả phiên bản CAS và chuỗi sự kiện (không trả nội dung văn bản sau khi rời hàng chờ; lý do tự do bị che theo MOD-15 nếu tác giả gỡ hoặc tác phẩm không công khai)."
                                                        />
                                                    }.into_any(),
                                                }}
                                            </Stack>
                                        </section>
                                    </Surface>

                                    <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Thông tin nhận xét">
                                        <dl id="comment-facts" class="vk-admin-facts">
                                            <dt>"Mã nhận xét"</dt>
                                            <dd class="vk-admin-code">{cid}</dd>
                                            <dt>"Thuộc tác phẩm"</dt>
                                            <dd><a class="vk-admin-code" href=format!("/kiem-duyet/tac-pham/{}", h.work_id)>{h.work_id.clone()}</a></dd>
                                            <dt>"Phiên bản kiểm duyệt (CAS)"</dt>
                                            <dd>{format!("v{version_display}")}</dd>
                                            {entry_for_facts.map(|author| view! {
                                                <dt>"Tác giả nhận xét"</dt>
                                                <dd>{author}</dd>
                                            })}
                                        </dl>
                                    </Surface>
                                </Stack>
                            </div>

                            <div class="vk-admin-detail-area--actions">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Hành động nhận xét">
                                    <section id="comment-actions" aria-labelledby="comment-actions-title">
                                        <Stack gap=Space::S4>
                                            <Heading level=HeadingLevel::H2 role=TypeRole::Title id="comment-actions-title">
                                                "Quyết định & hậu kiểm (OP-03 A)"
                                            </Heading>
                                            <ActionNoticeView
                                                id="comment-notice"
                                                notice=action_notice
                                                on_reconcile=Callback::new(move |_| load_comment(comment_id.get_untracked(), false))
                                            />
                                            {match lifecycle {
                                                CommentLifecycle::Pending { version, can_decide: true } => view! {
                                                    <div class="vk-admin-actions">
                                                        <Button
                                                            id="comment-approve"
                                                            variant=ButtonVariant::Filled
                                                            state=btn_state
                                                            on_press=move |_| run_approve(version)
                                                        >"Duyệt"</Button>
                                                        <Button
                                                            id="comment-reject"
                                                            variant=ButtonVariant::Outlined
                                                            has_popup="dialog"
                                                            state=btn_state
                                                            on_press=move |_| {
                                                                if locked.get_untracked() {
                                                                    return;
                                                                }
                                                                dialog_op.set_value(Some(CommentDialogOp::Reject { expected_version: version }));
                                                                dialog_spec.set(Some(ReasonDialogSpec {
                                                                    title: "Từ chối nhận xét?".into(),
                                                                    context: format!("Từ chối nhận xét đang chờ ở phiên bản v{version}. Lý do bắt buộc."),
                                                                    danger: false,
                                                                    reason_kind: ReasonKind::Comment,
                                                                }));
                                                            }
                                                        >"Từ chối"</Button>
                                                        <Button
                                                            id="comment-remove"
                                                            variant=ButtonVariant::Danger
                                                            has_popup="dialog"
                                                            state=btn_state
                                                            on_press=move |_| {
                                                                if locked.get_untracked() {
                                                                    return;
                                                                }
                                                                dialog_op.set_value(Some(CommentDialogOp::Remove { expected_version: version }));
                                                                dialog_spec.set(Some(ReasonDialogSpec {
                                                                    title: "Gỡ bỏ nhận xét?".into(),
                                                                    context: format!("Gỡ bỏ nhận xét ở phiên bản v{version}. Lý do bắt buộc."),
                                                                    danger: true,
                                                                    reason_kind: ReasonKind::Comment,
                                                                }));
                                                            }
                                                        >"Gỡ bỏ"</Button>
                                                    </div>
                                                }.into_any(),
                                                CommentLifecycle::Pending { can_decide: false, .. } | CommentLifecycle::Recused => view! {
                                                    <div id="comment-recused-notice">
                                                        <InlineNotice
                                                            tone=Tone::Warning
                                                            message="Bạn là tác giả nhận xét hoặc tác giả bài viết — theo MOD-12 phải tự né, không thể duyệt, ẩn hoặc khôi phục."
                                                        />
                                                    </div>
                                                }.into_any(),
                                                CommentLifecycle::Approved { post_review_version } => view! {
                                                    <div class="vk-admin-actions">
                                                        <Button
                                                            id="comment-hide"
                                                            variant=ButtonVariant::Danger
                                                            has_popup="dialog"
                                                            state=btn_state
                                                            on_press=move |_| {
                                                                if locked.get_untracked() {
                                                                    return;
                                                                }
                                                                dialog_op.set_value(Some(CommentDialogOp::Hide { expected_version: post_review_version }));
                                                                dialog_spec.set(Some(ReasonDialogSpec {
                                                                    title: "Ẩn nhận xét hậu kiểm?".into(),
                                                                    context: format!(
                                                                        "Ẩn nhận xét đã duyệt (phiên bản kỳ vọng v{post_review_version}). Có thể khôi phục sau theo OP-03 A."
                                                                    ),
                                                                    danger: true,
                                                                    reason_kind: ReasonKind::Comment,
                                                                }));
                                                            }
                                                        >"Ẩn nhận xét"</Button>
                                                    </div>
                                                }.into_any(),
                                                CommentLifecycle::HiddenByModeration { post_review_version } => view! {
                                                    <Stack gap=Space::S3>
                                                        <Text role=TypeRole::Caption tone=TextTone::Muted>
                                                            "Nhận xét đang bị ẩn do hậu kiểm; theo OP-03 A (VDR-MODERATION-COMMENT-RESTORE@r1), Admin có thể khôi phục về trạng thái Đã duyệt bằng sự kiện mới (không ghi đè lịch sử)."
                                                        </Text>
                                                        <div class="vk-admin-actions">
                                                            <Button
                                                                id="comment-restore"
                                                                variant=ButtonVariant::Filled
                                                                has_popup="dialog"
                                                                state=btn_state
                                                                on_press=move |_| {
                                                                    if locked.get_untracked() {
                                                                        return;
                                                                    }
                                                                    dialog_op.set_value(Some(CommentDialogOp::Restore { expected_version: post_review_version }));
                                                                    dialog_spec.set(Some(ReasonDialogSpec {
                                                                        title: "Khôi phục nhận xét (OP-03 A)?".into(),
                                                                        context: format!(
                                                                            "Khôi phục nhận xét đã ẩn do hậu kiểm (phiên bản kỳ vọng v{post_review_version}). Tạo sự kiện khôi phục mới."
                                                                        ),
                                                                        danger: false,
                                                                        reason_kind: ReasonKind::Comment,
                                                                    }));
                                                                }
                                                            >"Khôi phục nhận xét"</Button>
                                                        </div>
                                                    </Stack>
                                                }.into_any(),
                                                CommentLifecycle::RemovedOrUnavailable { message, .. } => view! {
                                                    <div id="comment-op03-removed-notice">
                                                        <InlineNotice tone=Tone::Info message />
                                                    </div>
                                                }.into_any(),
                                                CommentLifecycle::RejectedInQueue => view! {
                                                    <InlineNotice
                                                        tone=Tone::Info
                                                        message="Nhận xét này bị từ chối trước khi xuất bản; OP-03 A chỉ áp dụng khôi phục cho nhận xét bị ẩn do hậu kiểm."
                                                    />
                                                }.into_any(),
                                            }}
                                        </Stack>
                                    </section>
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

            <ReasonDialog
                open_spec=dialog_spec
                busy=busy
                on_submit=on_dialog_submit
            />
        </section>
    }
}
