//! Comment moderation & post-review detail page (`#comment-mod-page`):
//! queue decisions (approve, reject, remove), post-review `hide`, OP-03 A Admin `restore`
//! (`VDR-MODERATION-COMMENT-RESTORE@r1`), refusal when `removed_by_author = true`,
//! CAS `version` stale lock (`409` → Đọc lại) and append-only `moderation_version` history.

use leptos::prelude::*;
use vink_ui::{
    ActionPhase, ActionState, Button, ButtonVariant, Heading, HeadingLevel, IconName, InlineNotice,
    LoadingIndicator, ProblemKind, Radius, RecoveryAction, RecoveryIntent, Space, Stack,
    StatusBadge, Surface, SurfaceTone, Text, TextTone, Tone, TypeRole,
};

use super::backend::Id;
use super::host::AdminHost;
use super::mod_model::{
    CommentDecideAction, CommentReviewState, ModOp, ModQueueTarget, ModWriteArea,
};
use super::mod_shared::{
    ModActionDialog, ModCardNoticeView, ModDialogOp, ModDialogRequest, ModStaleNotice, ModWriteCmd,
    ReasonKind, dispatch_mod_write, event_row_view,
};

#[component]
pub fn CommentDetailPage(comment_id: Id) -> impl IntoView {
    let host = AdminHost::get();
    let cid = StoredValue::new(comment_id);
    let dialog_req = RwSignal::new(None::<ModDialogRequest>);

    let busy = Signal::derive(move || {
        host.mod_loading.get()
            || host
                .mod_in_flight
                .with(|g| g.busy_in(ModWriteArea::Comment))
    });
    let stale = Signal::derive(move || host.mod_stale.get());

    view! {
        <section id="comment-mod-page" class="vkp-adm-page" aria-labelledby="comment-heading">
            <div class="vkp-adm-backbar">
                <Button
                    id="comment-back"
                    variant=ButtonVariant::Text
                    leading=IconName::ArrowBack
                    on_press=move |_| host.back_to_moderation()
                >"Hàng chờ Kiểm duyệt & AI"</Button>
                <Button
                    id="comment-reload"
                    variant=ButtonVariant::Outlined
                    leading=IconName::Refresh
                    state=Signal::derive(move || {
                        if host.mod_loading.get() {
                            ActionState::pending("Đang đọc")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| host.reload_comment(&cid.get_value())
                >"Đọc lại nhận xét"</Button>
            </div>

            <div id="comment-heading" class="vkp-adm-focus-anchor" tabindex="-1">
                <Heading level=HeadingLevel::H1>
                    {move || host.comment_detail.with(|d| {
                        d.as_ref()
                            .map(|v| format!("Nhận xét của {} — {}", v.comment.author_name, v.comment.work_title))
                            .unwrap_or_else(|| "Chi tiết kiểm duyệt nhận xét".into())
                    })}
                </Heading>
            </div>

            <ModStaleNotice id="comment-stale-notice" visible=stale />

            {move || host.mod_error.get().map(|message| view! {
                <InlineNotice
                    tone=Tone::Error
                    message=message
                    action=RecoveryAction {
                        intent: RecoveryIntent::Retry,
                        label: "Thử lại".into(),
                    }
                    on_recover=move |_| host.reload_comment(&cid.get_value())
                />
            })}

            {move || match host.comment_detail.get() {
                None => view! {
                    <div class="vkp-adm-loading" role="status">
                        <LoadingIndicator />
                        <Text role=TypeRole::Body>"Đang tải chi tiết nhận xét…"</Text>
                    </div>
                }
                .into_any(),
                Some(view) => {
                    let c = view.comment.clone();
                    let recused = view.viewer_recused;
                    let comment_id_val = c.comment_id.clone();
                    let wid_open_work = c.work_id.clone();
                    let ver = c.version;

                    let status_label = if c.removed_by_author {
                        "Tác giả đã tự gỡ · không khôi phục (OP-03 A)".to_string()
                    } else {
                        c.review.label().to_string()
                    };
                    let status_phase = if c.removed_by_author {
                        ActionPhase::Idle
                    } else {
                        match c.review {
                            CommentReviewState::Pending => ActionPhase::Pending,
                            CommentReviewState::Approved => ActionPhase::Confirmed,
                            CommentReviewState::Rejected => ActionPhase::Failed(ProblemKind::Conflict),
                        }
                    };

                    let cid_app = comment_id_val.clone();
                    let cid_rej = comment_id_val.clone();
                    let cid_rem = comment_id_val.clone();
                    let cid_hide = comment_id_val.clone();
                    let cid_res = comment_id_val.clone();
                    let cid_bump = comment_id_val.clone();

                    view! {
                        <Stack gap=Space::S6>
                            <div class="vkp-adm-status-row" id="comment-status">
                                <StatusBadge
                                    phase=Signal::stored(status_phase)
                                    label=Signal::stored(status_label)
                                />
                                <Text role=TypeRole::Caption tone=TextTone::Muted>
                                    {format!("Phiên bản đồng bộ (CAS): v{ver}")}
                                </Text>
                            </div>

                            <dl id="comment-facts" class="vkp-adm-facts">
                                <dt>"Người viết nhận xét"</dt>
                                <dd>{c.author_name.clone()}</dd>
                                <dt>"Thuộc tác phẩm"</dt>
                                <dd>{c.work_title.clone()}</dd>
                                <dt>"Loại nhận xét"</dt>
                                <dd>{match c.reply_to_label.clone() {
                                    Some(target) => format!("Phản hồi ({target})"),
                                    None => format!("Nhận xét gốc ({})", c.kind),
                                }}</dd>
                                <dt>"Phiên bản đồng bộ"</dt>
                                <dd>{format!("v{ver}")}</dd>
                                <dt>"Mã nhận xét"</dt>
                                <dd><code class="vkp-adm-code">{c.comment_id.clone()}</code></dd>
                            </dl>

                            {recused.then(|| view! {
                                <InlineNotice
                                    tone=Tone::Info
                                    message="Bạn là tác giả bài viết hoặc người viết nhận xét — quy tắc tự né khóa các thao tác kiểm duyệt trên nhận xét này."
                                />
                            })}

                            <section id="comment-body" aria-labelledby="comment-body-title">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                                    <Stack gap=Space::S3>
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Title id="comment-body-title">
                                            "Nội dung nhận xét"
                                        </Heading>
                                        {if c.removed_by_author {
                                            view! {
                                                <InlineNotice
                                                    tone=Tone::Info
                                                    message="[Người viết đã gỡ nhận xét — nội dung không còn hiển thị công khai]."
                                                />
                                            }
                                            .into_any()
                                        } else {
                                            view! {
                                                <pre id="comment-body-text" class="vkp-adm-snapshot__body">{c.body.clone()}</pre>
                                            }
                                            .into_any()
                                        }}
                                        <div class="vkp-adm-actions">
                                            <Button
                                                id="comment-goto-work"
                                                variant=ButtonVariant::Tonal
                                                on_press=move |_| host.open_mod_target(&ModQueueTarget::Work(wid_open_work.clone()))
                                            >"Mở tác phẩm gốc"</Button>
                                        </div>
                                    </Stack>
                                </Surface>
                            </section>

                            <section id="comment-actions" aria-labelledby="comment-actions-title">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                                    <Stack gap=Space::S4>
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Title id="comment-actions-title">
                                            "Quyết định & hậu kiểm nhận xét"
                                        </Heading>
                                        <Text role=TypeRole::Body tone=TextTone::Muted>
                                            "Nhận xét ở V1 luôn qua thủ công / hậu kiểm (không bật AI tự duyệt). OP-03 A (`VDR-MODERATION-COMMENT-RESTORE@r1`): nhận xét bị ẩn do hậu kiểm có thể được Admin khôi phục bằng event `restore` giữ nguyên lịch sử; nhận xét tác giả tự gỡ bị từ chối khôi phục."
                                        </Text>

                                        {if c.removed_by_author {
                                            view! {
                                                <div id="comment-op03-removed-notice">
                                                    <InlineNotice
                                                        tone=Tone::Warning
                                                        message="Tác giả đã tự gỡ nhận xét này (`removed_by_author = true`). Theo OP-03 A / `VDR-MODERATION-COMMENT-RESTORE@r1`, hệ thống từ chối khôi phục hoặc chỉnh sửa thêm."
                                                    />
                                                </div>
                                            }
                                            .into_any()
                                        } else {
                                            match c.review {
                                                CommentReviewState::Pending => view! {
                                                    <div class="vkp-adm-actions">
                                                        <Button
                                                            id="comment-approve"
                                                            variant=ButtonVariant::Filled
                                                            state=Signal::derive(move || {
                                                                if recused { ActionState::disabled("Tự né") }
                                                                else if stale.get() { ActionState::disabled("Cần Đọc lại") }
                                                                else if busy.get() { ActionState::pending("Đang lưu") }
                                                                else { ActionState::Enabled }
                                                            })
                                                            on_press=move |_| {
                                                                dispatch_mod_write(
                                                                    host,
                                                                    ModWriteCmd {
                                                                        area: ModWriteArea::Comment,
                                                                        subject: cid_app.clone(),
                                                                        label: "duyệt nhận xét".into(),
                                                                        op: ModOp::CommentDecide {
                                                                            comment_id: cid_app.clone(),
                                                                            expected_version: ver,
                                                                            action: CommentDecideAction::Approve,
                                                                            reason: None,
                                                                        },
                                                                        notice_target: host.mod_action_notice,
                                                                        success_message: "Đã duyệt hiển thị nhận xét.".into(),
                                                                        on_settled: None,
                                                                    },
                                                                );
                                                            }
                                                        >"Duyệt nhận xét"</Button>
                                                        <Button
                                                            id="comment-reject"
                                                            variant=ButtonVariant::Danger
                                                            has_popup="dialog"
                                                            state=Signal::derive(move || {
                                                                if recused { ActionState::disabled("Tự né") }
                                                                else if stale.get() { ActionState::disabled("Cần Đọc lại") }
                                                                else if busy.get() { ActionState::pending("Đang lưu") }
                                                                else { ActionState::Enabled }
                                                            })
                                                            on_press=move |_| {
                                                                dialog_req.set(Some(ModDialogRequest {
                                                                    title: "Từ chối nhận xét".into(),
                                                                    context: format!("Từ chối hiển thị nhận xét ở phiên bản kỳ vọng v{ver} (ModerationReason ≤ 500 ký tự)."),
                                                                    danger: true,
                                                                    reason_kind: ReasonKind::Comment,
                                                                    success_message: "Đã từ chối nhận xét.".into(),
                                                                    op_template: ModDialogOp::CommentDecide {
                                                                        comment_id: cid_rej.clone(),
                                                                        expected_version: ver,
                                                                        action: CommentDecideAction::Reject,
                                                                    },
                                                                }));
                                                            }
                                                        >"Từ chối"</Button>
                                                        <Button
                                                            id="comment-remove"
                                                            variant=ButtonVariant::Danger
                                                            has_popup="dialog"
                                                            state=Signal::derive(move || {
                                                                if recused { ActionState::disabled("Tự né") }
                                                                else if stale.get() { ActionState::disabled("Cần Đọc lại") }
                                                                else if busy.get() { ActionState::pending("Đang lưu") }
                                                                else { ActionState::Enabled }
                                                            })
                                                            on_press=move |_| {
                                                                dialog_req.set(Some(ModDialogRequest {
                                                                    title: "Gỡ bỏ nhận xét".into(),
                                                                    context: format!("Gỡ nhận xét ở phiên bản kỳ vọng v{ver} (ModerationReason ≤ 500 ký tự)."),
                                                                    danger: true,
                                                                    reason_kind: ReasonKind::Comment,
                                                                    success_message: "Đã gỡ bỏ nhận xét.".into(),
                                                                    op_template: ModDialogOp::CommentDecide {
                                                                        comment_id: cid_rem.clone(),
                                                                        expected_version: ver,
                                                                        action: CommentDecideAction::Remove,
                                                                    },
                                                                }));
                                                            }
                                                        >"Gỡ bỏ"</Button>
                                                    </div>
                                                }.into_any(),
                                                CommentReviewState::Approved => view! {
                                                    <div class="vkp-adm-actions">
                                                        <Button
                                                            id="comment-hide"
                                                            variant=ButtonVariant::Danger
                                                            has_popup="dialog"
                                                            state=Signal::derive(move || {
                                                                if recused { ActionState::disabled("Tự né") }
                                                                else if stale.get() { ActionState::disabled("Cần Đọc lại") }
                                                                else if busy.get() { ActionState::pending("Đang lưu") }
                                                                else { ActionState::Enabled }
                                                            })
                                                            on_press=move |_| {
                                                                dialog_req.set(Some(ModDialogRequest {
                                                                    title: "Ẩn nhận xét (hậu kiểm)".into(),
                                                                    context: format!("Ẩn nhận xét đang hiển thị ở phiên bản kỳ vọng v{ver}; tạo sự kiện `hide` trong lịch sử."),
                                                                    danger: true,
                                                                    reason_kind: ReasonKind::Comment,
                                                                    success_message: "Đã ẩn nhận xét do hậu kiểm.".into(),
                                                                    op_template: ModDialogOp::CommentHide {
                                                                        comment_id: cid_hide.clone(),
                                                                        expected_version: ver,
                                                                    },
                                                                }));
                                                            }
                                                        >"Ẩn nhận xét (hậu kiểm)"</Button>
                                                    </div>
                                                }.into_any(),
                                                CommentReviewState::Rejected => view! {
                                                    <div class="vkp-adm-actions">
                                                        <Button
                                                            id="comment-restore"
                                                            variant=ButtonVariant::Filled
                                                            has_popup="dialog"
                                                            state=Signal::derive(move || {
                                                                if recused { ActionState::disabled("Tự né") }
                                                                else if stale.get() { ActionState::disabled("Cần Đọc lại") }
                                                                else if busy.get() { ActionState::pending("Đang lưu") }
                                                                else { ActionState::Enabled }
                                                            })
                                                            on_press=move |_| {
                                                                dialog_req.set(Some(ModDialogRequest {
                                                                    title: "Khôi phục nhận xét (OP-03 A)".into(),
                                                                    context: format!(
                                                                        "Khôi phục nhận xét đang ẩn do hậu kiểm ở phiên bản kỳ vọng v{ver} (`VDR-MODERATION-COMMENT-RESTORE@r1`). Ghi thêm sự kiện `restore`, giữ nguyên sự kiện `hide` trước đó."
                                                                    ),
                                                                    danger: false,
                                                                    reason_kind: ReasonKind::Comment,
                                                                    success_message: "Đã khôi phục nhận xét (tạo event `restore`, giữ nguyên event `hide`).".into(),
                                                                    op_template: ModDialogOp::CommentRestore {
                                                                        comment_id: cid_res.clone(),
                                                                        expected_version: ver,
                                                                    },
                                                                }));
                                                            }
                                                        >"Khôi phục nhận xét (OP-03 A)"</Button>
                                                    </div>
                                                }.into_any(),
                                            }
                                        }}

                                        <ModCardNoticeView
                                            id="comment-notice"
                                            notice=host.mod_action_notice
                                            on_reconcile=Callback::new(move |_| host.reload_comment(&cid.get_value()))
                                        />

                                        <div class="vkp-adm-sim">
                                            <Button
                                                id="comment-sim-bump"
                                                variant=ButtonVariant::Outlined
                                                state=Signal::derive(move || {
                                                    if busy.get() {
                                                        ActionState::disabled("Đang bận")
                                                    } else {
                                                        ActionState::Enabled
                                                    }
                                                })
                                                on_press=move |_| {
                                                    dispatch_mod_write(
                                                        host,
                                                        ModWriteCmd {
                                                            area: ModWriteArea::Comment,
                                                            subject: cid_bump.clone(),
                                                            label: "mẫu · tăng version nhận xét".into(),
                                                            op: ModOp::SimBumpTarget(ModQueueTarget::Comment(cid_bump.clone())),
                                                            notice_target: host.mod_action_notice,
                                                            success_message: "[Mẫu] Đã mô phỏng thay đổi đồng thời.".into(),
                                                            on_settled: None,
                                                        },
                                                    );
                                                }
                                            >"[Mẫu] Giả lập version nhận xét vừa đổi (409)"</Button>
                                        </div>
                                    </Stack>
                                </Surface>
                            </section>

                            <section id="comment-history" aria-labelledby="comment-history-title">
                                <Heading level=HeadingLevel::H2 role=TypeRole::Title id="comment-history-title">
                                    "Lịch sử kiểm duyệt nhận xét (append-only)"
                                </Heading>
                                <p class="vkp-adm-help">
                                    "Theo thứ tự `moderation_version`: sự kiện `hide` cũ luôn được giữ lại khi Admin thực hiện `restore`."
                                </p>
                                <ul id="comment-history-list" class="vkp-adm-event-list">
                                    {c.events.iter().map(event_row_view).collect_view()}
                                </ul>
                            </section>
                        </Stack>
                    }
                    .into_any()
                }
            }}

            <ModActionDialog
                request=dialog_req
                area=ModWriteArea::Comment
                notice_target=host.mod_action_notice
            />
        </section>
    }
}
