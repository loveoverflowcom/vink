//! Work moderation & post-review detail page (`#work-case-page`):
//! MOD-15 snapshot visibility, open ReviewCase lifecycle (claim, release, escalate, takeover,
//! conclude, internal notes), post-review `unpublish`, proactive Admin `correction`, open appeal
//! jump link, stale version lock (`409` → Đọc lại) and revision-scoped event history.

use leptos::prelude::*;
use vink_ui::{
    ActionPhase, ActionState, Button, ButtonKind, ButtonVariant, Heading, HeadingLevel, IconName,
    InlineNotice, LoadingIndicator, ProblemKind, Radius, RecoveryAction, RecoveryIntent, Space,
    Stack, StatusBadge, Surface, SurfaceTone, Text, TextArea, TextInput, TextTone, Tone, TypeRole,
};

use super::backend::Id;
use super::fixture::VIEWER_ID;
use super::host::AdminHost;
use super::mod_model::{
    CaseCommand, CaseState, CaseVerdict, CorrectionVerdict, MAX_INTERNAL_NOTE, ModOp,
    ModQueueTarget, ModWriteArea, RevisionModeration, WorkAudience, WorkRevisionRecord,
    internal_note_error,
};
use super::mod_shared::{
    ModActionDialog, ModCardNoticeView, ModDialogOp, ModDialogRequest, ModStaleNotice, ModWriteCmd,
    ReasonKind, WorkHistorySection, dispatch_mod_write,
};

#[component]
pub fn WorkDetailPage(work_id: Id) -> impl IntoView {
    let host = AdminHost::get();
    let wid = StoredValue::new(work_id);
    let dialog_req = RwSignal::new(None::<ModDialogRequest>);
    let selected_rev_id = RwSignal::new(None::<Id>);
    let note_text = RwSignal::new(String::new());
    let note_err = RwSignal::new(None::<String>);

    // Pick a sensible initial revision when switching works (open case revision -> public -> last).
    let prev_wid = StoredValue::new(None::<Id>);
    Effect::new(move |_| {
        let Some(view) = host.work_detail.get() else {
            return;
        };
        let cur_wid = view.work.work_id.clone();
        let valid_current = selected_rev_id.with_untracked(|sel| {
            sel.as_ref()
                .is_some_and(|sid| view.work.revisions.iter().any(|r| r.revision_id == *sid))
        });
        let changed = prev_wid.with_value(|prev| prev.as_ref() != Some(&cur_wid));
        if changed || !valid_current {
            let default_rev = view
                .work
                .open_case
                .as_ref()
                .filter(|c| c.state.is_open())
                .map(|c| c.revision_id.clone())
                .or_else(|| view.work.public_revision_id.clone())
                .or_else(|| view.work.revisions.last().map(|r| r.revision_id.clone()));
            selected_rev_id.set(default_rev);
            note_text.set(String::new());
            note_err.set(None);
            prev_wid.set_value(Some(cur_wid));
        }
    });

    let busy = Signal::derive(move || {
        host.mod_loading.get() || host.mod_in_flight.with(|g| g.busy_in(ModWriteArea::Work))
    });
    let stale = Signal::derive(move || host.mod_stale.get());

    let render_revision_section = move |view: super::mod_model::WorkDetailView,
                                        rev: WorkRevisionRecord| {
        let w = &view.work;
        let recused = view.viewer_recused;
        let open_appeal_rev = view
            .open_appeal
            .as_ref()
            .filter(|a| a.state.is_open())
            .map(|a| a.revision_id.as_str());
        let can_read = w.can_read_body(VIEWER_ID, &rev.revision_id, open_appeal_rev);
        let is_public = w.public_revision_id.as_deref() == Some(rev.revision_id.as_str());
        let rev_settled = !matches!(
            rev.moderation,
            RevisionModeration::Pending | RevisionModeration::NeedsAdmin
        );
        let has_open_appeal_on_rev = open_appeal_rev == Some(rev.revision_id.as_str());
        let rev_label_head = rev.label.clone();
        let rev_label_post = rev.label.clone();

        let wid_unpub = w.work_id.clone();
        let rid_unpub = rev.revision_id.clone();
        let rev_label_unpub = rev.label.clone();
        let rev_dver_unpub = rev.decision_version;

        let wid_corr_ok = w.work_id.clone();
        let rid_corr_ok = rev.revision_id.clone();
        let rev_label_corr_ok = rev.label.clone();
        let rev_dver_corr_ok = rev.decision_version;

        let wid_corr_rej = w.work_id.clone();
        let rid_corr_rej = rev.revision_id.clone();
        let rev_label_corr_rej = rev.label.clone();
        let rev_dver_corr_rej = rev.decision_version;

        view! {
            <Stack gap=Space::S4>
                <section id="work-snapshot" aria-labelledby="work-snapshot-title">
                    <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                        <Stack gap=Space::S3>
                            <div class="vkp-adm-auto__head">
                                <Heading level=HeadingLevel::H2 role=TypeRole::Title id="work-snapshot-title">
                                    {format!("Bản chụp nội dung ({rev_label_head} · {})", rev.moderation.label())}
                                </Heading>
                                <StatusBadge
                                    phase=Signal::stored(match rev.moderation {
                                        RevisionModeration::Approved => ActionPhase::Confirmed,
                                        RevisionModeration::Pending => ActionPhase::Pending,
                                        RevisionModeration::Rejected | RevisionModeration::NeedsAdmin => {
                                            ActionPhase::Failed(ProblemKind::Conflict)
                                        }
                                    })
                                    label=Signal::stored(format!("qđ v{}", rev.decision_version))
                                />
                            </div>
                            <dl class="vkp-adm-dl vkp-adm-dl--compact">
                                <div>
                                    <dt>"Tiêu đề bản này"</dt>
                                    <dd>{rev.title.clone()}</dd>
                                </div>
                                <div>
                                    <dt>"Hàm băm nội dung"</dt>
                                    <dd><code class="vkp-adm-code">{rev.content_digest.clone()}</code></dd>
                                </div>
                            </dl>
                            {if can_read {
                                view! {
                                    <pre id="work-snapshot-body" class="vkp-adm-snapshot__body">
                                        {rev.document_source.clone()}
                                    </pre>
                                }
                                .into_any()
                            } else {
                                view! {
                                    <InlineNotice
                                        tone=Tone::Info
                                        message="Nội dung thân bài được che theo quy tắc đọc MOD-15 (tác phẩm riêng tư / bản chưa công khai không có ca hoặc phản đối mở / tự né)."
                                    />
                                }
                                .into_any()
                            }}
                        </Stack>
                    </Surface>
                </section>

                // Post-review Unpublish & Proactive Correction scoped to settled / public revisions
                {(is_public || rev_settled).then(|| view! {
                    <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                        <Stack gap=Space::S3>
                            <Heading level=HeadingLevel::H2 role=TypeRole::Title id="work-postreview-title">
                                {format!("Hậu kiểm & sửa sai chủ động trên bản {rev_label_post}")}
                            </Heading>
                            {has_open_appeal_on_rev.then(|| view! {
                                <InlineNotice
                                    tone=Tone::Info
                                    message="Bản này đang có phản đối mở (`appeal_open`); Admin kết luận ở màn Phản đối thay vì sửa sai chủ động."
                                />
                            })}
                            <div class="vkp-adm-actions">
                                {is_public.then(|| view! {
                                    <Button
                                        id="work-unpublish-btn"
                                        variant=ButtonVariant::Danger
                                        has_popup="dialog"
                                        state=Signal::derive(move || {
                                            if recused {
                                                ActionState::disabled("Tự né (tác giả)")
                                            } else if stale.get() {
                                                ActionState::disabled("Cần Đọc lại trước")
                                            } else if busy.get() {
                                                ActionState::pending("Đang xử lý")
                                            } else {
                                                ActionState::Enabled
                                            }
                                        })
                                        on_press=move |_| {
                                            dialog_req.set(Some(ModDialogRequest {
                                                title: format!("Thu hồi bản công khai ({rev_label_unpub})"),
                                                context: format!(
                                                    "Hậu kiểm gỡ `public_revision_id` cho bản {rev_label_unpub} (qđ kỳ vọng v{rev_dver_unpub}). Ghi nhận `publicly_withdrawn` trong lịch sử và nhắn tác giả."
                                                ),
                                                danger: true,
                                                reason_kind: ReasonKind::Decision,
                                                success_message: format!("Đã thu hồi bản công khai {rev_label_unpub}."),
                                                op_template: ModDialogOp::PostReviewUnpublish {
                                                    work_id: wid_unpub.clone(),
                                                    expected_revision_id: rid_unpub.clone(),
                                                    expected_decision_version: rev_dver_unpub,
                                                },
                                            }));
                                        }
                                    >"Thu hồi bản công khai (hậu kiểm)"</Button>
                                })}
                                {rev_settled.then(|| view! {
                                    <>
                                        <Button
                                            id="work-correct-approve"
                                            variant=ButtonVariant::Tonal
                                            has_popup="dialog"
                                            state=Signal::derive(move || {
                                                if recused {
                                                    ActionState::disabled("Tự né (tác giả)")
                                                } else if has_open_appeal_on_rev {
                                                    ActionState::disabled("Đang có phản đối mở")
                                                } else if stale.get() {
                                                    ActionState::disabled("Cần Đọc lại trước")
                                                } else if busy.get() {
                                                    ActionState::pending("Đang xử lý")
                                                } else {
                                                    ActionState::Enabled
                                                }
                                            })
                                            on_press=move |_| {
                                                dialog_req.set(Some(ModDialogRequest {
                                                    title: format!("Sửa sai chủ động: Duyệt ({rev_label_corr_ok})"),
                                                    context: format!(
                                                        "Đặt trạng thái bản {rev_label_corr_ok} thành Đã duyệt (qđ kỳ vọng v{rev_dver_corr_ok}). Yêu cầu xác thực lại 5 phút."
                                                    ),
                                                    danger: false,
                                                    reason_kind: ReasonKind::Decision,
                                                    success_message: format!("Đã ghi nhận sửa sai chủ động (Duyệt) cho bản {rev_label_corr_ok}."),
                                                    op_template: ModDialogOp::CorrectWork {
                                                        work_id: wid_corr_ok.clone(),
                                                        revision_id: rid_corr_ok.clone(),
                                                        expected_decision_version: rev_dver_corr_ok,
                                                        verdict: CorrectionVerdict::Approved,
                                                    },
                                                }));
                                            }
                                        >"Sửa sai: Duyệt (Admin)"</Button>
                                        <Button
                                            id="work-correct-reject"
                                            variant=ButtonVariant::Danger
                                            has_popup="dialog"
                                            state=Signal::derive(move || {
                                                if recused {
                                                    ActionState::disabled("Tự né (tác giả)")
                                                } else if has_open_appeal_on_rev {
                                                    ActionState::disabled("Đang có phản đối mở")
                                                } else if stale.get() {
                                                    ActionState::disabled("Cần Đọc lại trước")
                                                } else if busy.get() {
                                                    ActionState::pending("Đang xử lý")
                                                } else {
                                                    ActionState::Enabled
                                                }
                                            })
                                            on_press=move |_| {
                                                dialog_req.set(Some(ModDialogRequest {
                                                    title: format!("Sửa sai chủ động: Từ chối ({rev_label_corr_rej})"),
                                                    context: format!(
                                                        "Đặt trạng thái bản {rev_label_corr_rej} thành Từ chối / Thu hồi nếu đang công khai (qđ kỳ vọng v{rev_dver_corr_rej}). Yêu cầu xác thực lại 5 phút."
                                                    ),
                                                    danger: true,
                                                    reason_kind: ReasonKind::Decision,
                                                    success_message: format!("Đã ghi nhận sửa sai chủ động (Từ chối) cho bản {rev_label_corr_rej}."),
                                                    op_template: ModDialogOp::CorrectWork {
                                                        work_id: wid_corr_rej.clone(),
                                                        revision_id: rid_corr_rej.clone(),
                                                        expected_decision_version: rev_dver_corr_rej,
                                                        verdict: CorrectionVerdict::Rejected,
                                                    },
                                                }));
                                            }
                                        >"Sửa sai: Từ chối (Admin)"</Button>
                                    </>
                                })}
                            </div>
                        </Stack>
                    </Surface>
                })}
            </Stack>
        }
    };

    view! {
        <section id="work-case-page" class="vkp-adm-page" aria-labelledby="work-heading">
            <div class="vkp-adm-backbar">
                <Button
                    id="work-back"
                    variant=ButtonVariant::Text
                    leading=IconName::ArrowBack
                    on_press=move |_| host.back_to_moderation()
                >"Hàng chờ Kiểm duyệt & AI"</Button>
                <Button
                    id="work-reload"
                    variant=ButtonVariant::Outlined
                    leading=IconName::Refresh
                    state=Signal::derive(move || {
                        if host.mod_loading.get() {
                            ActionState::pending("Đang đọc")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| host.reload_work(&wid.get_value())
                >"Đọc lại"</Button>
            </div>

            <div id="work-heading" class="vkp-adm-focus-anchor" tabindex="-1">
                <Heading level=HeadingLevel::H1>
                    {move || host.work_detail.with(|d| {
                        d.as_ref()
                            .map(|v| v.work.display_title().to_string())
                            .unwrap_or_else(|| "Chi tiết kiểm duyệt tác phẩm".into())
                    })}
                </Heading>
            </div>

            <ModStaleNotice id="work-stale-notice" visible=stale />

            {move || host.mod_error.get().map(|message| view! {
                <InlineNotice
                    tone=Tone::Error
                    message=message
                    action=RecoveryAction {
                        intent: RecoveryIntent::Retry,
                        label: "Thử lại".into(),
                    }
                    on_recover=move |_| host.reload_work(&wid.get_value())
                />
            })}

            {move || match host.work_detail.get() {
                None => view! {
                    <div class="vkp-adm-loading" role="status">
                        <LoadingIndicator />
                        <Text role=TypeRole::Body>"Đang tải hồ sơ tác phẩm…"</Text>
                    </div>
                }
                .into_any(),
                Some(view) => {
                    let w = view.work.clone();
                    let work_id_val = w.work_id.clone();
                    let recused = view.viewer_recused;
                    let pub_label = w
                        .public_revision_id
                        .as_deref()
                        .and_then(|pid| w.revisions.iter().find(|r| r.revision_id == pid))
                        .map(|r| format!("{} (qđ v{})", r.label, r.decision_version))
                        .unwrap_or_else(|| "Không có bản đang công khai".into());
                    let intent_label = w
                        .intent_revision_id
                        .as_deref()
                        .and_then(|iid| w.revisions.iter().find(|r| r.revision_id == iid))
                        .map(|r| r.label.clone())
                        .unwrap_or_else(|| "Không công khai".into());

                    let cur_rev = selected_rev_id
                        .get()
                        .and_then(|sid| w.revisions.iter().find(|r| r.revision_id == sid).cloned())
                        .or_else(|| w.revisions.last().cloned());

                    let rev_switcher = w.revisions.iter().map(|r| {
                        let rid = r.revision_id.clone();
                        let rid_pressed = rid.clone();
                        let rid_pick = rid.clone();
                        let lbl = format!("{} · {}", r.label, r.moderation.label());
                        view! {
                            <Button
                                id=format!("work-rev-tab-{}", r.label)
                                variant=Signal::derive(move || {
                                    if selected_rev_id.get().as_deref() == Some(rid.as_str()) {
                                        ButtonVariant::Filled
                                    } else {
                                        ButtonVariant::Outlined
                                    }
                                })
                                pressed=Signal::derive(move || {
                                    selected_rev_id.get().as_deref() == Some(rid_pressed.as_str())
                                })
                                on_press=move |_| selected_rev_id.set(Some(rid_pick.clone()))
                            >{lbl}</Button>
                        }
                    }).collect_view();

                    let open_appeal = view.open_appeal.clone();
                    let open_case = w.open_case.clone().filter(|c| c.state.is_open());

                    let wid_bump = work_id_val.clone();

                    view! {
                        <Stack gap=Space::S6>
                            <dl id="work-facts" class="vkp-adm-facts">
                                <dt>"Tác giả"</dt>
                                <dd>{w.author_name.clone()}</dd>
                                <dt>"Hiển thị tác phẩm"</dt>
                                <dd>{match (w.audience, w.deleted_by_author) {
                                    (_, true) => "Tác giả đã xóa",
                                    (WorkAudience::Private, false) => "Riêng tư (MOD-15 che thân bài)",
                                    (WorkAudience::Public, false) => "Công khai",
                                }}</dd>
                                <dt>"Con trỏ công khai"</dt>
                                <dd>{pub_label}</dd>
                                <dt>"Ý định hiển thị"</dt>
                                <dd>{intent_label}</dd>
                                <dt>"Mã tác phẩm"</dt>
                                <dd><code class="vkp-adm-code">{work_id_val.clone()}</code></dd>
                            </dl>

                            {recused.then(|| view! {
                                <InlineNotice
                                    tone=Tone::Info
                                    message="Bạn là tác giả tác phẩm này — quy tắc tự né (MOD-12) khóa mọi quyết định kiểm duyệt và ẩn nội dung nhạy cảm."
                                />
                            })}

                            {open_appeal.map(|appeal| {
                                let aid_open = appeal.id.clone();
                                view! {
                                    <div id="work-open-appeal">
                                        <Surface tone=SurfaceTone::Low padding=Space::S4 radius=Radius::Md>
                                            <Stack gap=Space::S3>
                                                <Heading level=HeadingLevel::H2 role=TypeRole::Title id="work-appeal-banner-title">
                                                    "Đang có phản đối mở của tác giả (MOD-10)"
                                                </Heading>
                                                {appeal.author_reason.map(|r| view! {
                                                    <Text role=TypeRole::Body>{format!("Lý do tác giả: {r}")}</Text>
                                                })}
                                                <div class="vkp-adm-actions">
                                                    <Button
                                                        id="work-goto-appeal"
                                                        variant=ButtonVariant::Tonal
                                                        on_press=move |_| host.open_appeal(&aid_open)
                                                    >"Mở màn Admin kết luận phản đối"</Button>
                                                </div>
                                            </Stack>
                                        </Surface>
                                    </div>
                                }
                            })}

                            // Revision tabs when multiple revisions exist
                            <div id="work-revisions" class="vkp-adm-actions" role="group" aria-label="Chọn phiên bản tác phẩm">
                                {rev_switcher}
                            </div>

                            {cur_rev.map(|rev| render_revision_section(view.clone(), rev))}

                            // Open ReviewCase actions + Internal Notes
                            <section id="work-case-actions" aria-labelledby="work-case-title">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                                    <Stack gap=Space::S4>
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Title id="work-case-title">
                                            "Ca kiểm duyệt & ghi chú nội bộ"
                                        </Heading>
                                        {match open_case {
                                            None => view! {
                                                <Text role=TypeRole::Body tone=TextTone::Muted>
                                                    "Hiện không có ca kiểm duyệt mở. Dùng các hành động hậu kiểm hoặc xem lịch sử theo revision bên dưới."
                                                </Text>
                                            }.into_any(),
                                            Some(case) => {
                                                let cid = case.id.clone();
                                                let cver = case.version;
                                                let wid_c = work_id_val.clone();
                                                let is_queued = case.state == CaseState::Queued;
                                                let is_claimed_by_viewer = case.state == CaseState::Claimed
                                                    && case.claimed_by.as_deref() == Some(VIEWER_ID);
                                                let can_takeover = matches!(case.state, CaseState::Claimed | CaseState::Escalated);
                                                let can_conclude = matches!(case.state, CaseState::Claimed | CaseState::Escalated)
                                                    || case.state == CaseState::Queued;

                                                let send_simple_case = move |label: &'static str, ok_msg: &'static str, cmd: CaseCommand| {
                                                    dispatch_mod_write(
                                                        host,
                                                        ModWriteCmd {
                                                            area: ModWriteArea::Work,
                                                            subject: wid_c.clone(),
                                                            label: label.into(),
                                                            op: ModOp::CaseAction {
                                                                work_id: wid_c.clone(),
                                                                case_id: cid.clone(),
                                                                expected_version: cver,
                                                                command: cmd,
                                                            },
                                                            notice_target: host.mod_action_notice,
                                                            success_message: ok_msg.into(),
                                                            on_settled: None,
                                                        },
                                                    );
                                                };

                                                let wid_take = work_id_val.clone();
                                                let cid_take = case.id.clone();
                                                let wid_rej = work_id_val.clone();
                                                let cid_rej = case.id.clone();
                                                let wid_note = work_id_val.clone();
                                                let cid_note = case.id.clone();

                                                let send_claim = send_simple_case.clone();
                                                let send_rel = send_simple_case.clone();
                                                let send_esc = send_simple_case.clone();
                                                let send_app = send_simple_case;

                                                view! {
                                                    <Stack gap=Space::S4>
                                                        <dl class="vkp-adm-dl vkp-adm-dl--compact">
                                                            <div>
                                                                <dt>"Trạng thái ca"</dt>
                                                                <dd>
                                                                    <strong>{case.state.label()}</strong>
                                                                    {format!(" (ca v{})", case.version)}
                                                                </dd>
                                                            </div>
                                                            <div>
                                                                <dt>"Nguồn tạo ca"</dt>
                                                                <dd>{case.origin.label()}</dd>
                                                            </div>
                                                            <div>
                                                                <dt>"Người đang giữ ca"</dt>
                                                                <dd>{case.claimed_by_name.clone().unwrap_or_else(|| "Chưa có người nhận".into())}</dd>
                                                            </div>
                                                            <div>
                                                                <dt>"Mã ca"</dt>
                                                                <dd><code class="vkp-adm-code">{case.id.clone()}</code></dd>
                                                            </div>
                                                        </dl>

                                                        <div class="vkp-adm-actions">
                                                            {is_queued.then(|| view! {
                                                                <Button
                                                                    id="work-case-claim"
                                                                    variant=ButtonVariant::Filled
                                                                    state=Signal::derive(move || {
                                                                        if recused { ActionState::disabled("Tự né") }
                                                                        else if stale.get() { ActionState::disabled("Cần Đọc lại") }
                                                                        else if busy.get() { ActionState::pending("Đang lưu") }
                                                                        else { ActionState::Enabled }
                                                                    })
                                                                    on_press=move |_| send_claim("nhận ca", "Đã nhận ca kiểm duyệt.", CaseCommand::Claim)
                                                                >"Nhận ca"</Button>
                                                            })}
                                                            {is_claimed_by_viewer.then(|| view! {
                                                                <>
                                                                    <Button
                                                                        id="work-case-release"
                                                                        variant=ButtonVariant::Outlined
                                                                        state=Signal::derive(move || {
                                                                            if stale.get() { ActionState::disabled("Cần Đọc lại") }
                                                                            else if busy.get() { ActionState::pending("Đang lưu") }
                                                                            else { ActionState::Enabled }
                                                                        })
                                                                        on_press=move |_| send_rel("trả ca", "Đã trả ca về hàng chờ.", CaseCommand::Release)
                                                                    >"Trả ca"</Button>
                                                                    <Button
                                                                        id="work-case-escalate"
                                                                        variant=ButtonVariant::Tonal
                                                                        state=Signal::derive(move || {
                                                                            if stale.get() { ActionState::disabled("Cần Đọc lại") }
                                                                            else if busy.get() { ActionState::pending("Đang lưu") }
                                                                            else { ActionState::Enabled }
                                                                        })
                                                                        on_press=move |_| send_esc("chuyển lên Admin", "Đã chuyển ca lên Admin.", CaseCommand::Escalate)
                                                                    >"Chuyển Admin"</Button>
                                                                </>
                                                            })}
                                                            {can_takeover.then(|| view! {
                                                                <Button
                                                                    id="work-case-takeover"
                                                                    variant=ButtonVariant::Tonal
                                                                    has_popup="dialog"
                                                                    state=Signal::derive(move || {
                                                                        if recused { ActionState::disabled("Tự né") }
                                                                        else if stale.get() { ActionState::disabled("Cần Đọc lại") }
                                                                        else if busy.get() { ActionState::pending("Đang lưu") }
                                                                        else { ActionState::Enabled }
                                                                    })
                                                                    on_press=move |_| {
                                                                        dialog_req.set(Some(ModDialogRequest {
                                                                            title: "Tiếp quản ca kiểm duyệt (Admin)".into(),
                                                                            context: format!("Nhận quyền xử lý ca (ca v{cver}) với quyền Admin."),
                                                                            danger: false,
                                                                            reason_kind: ReasonKind::Decision,
                                                                            success_message: "Đã tiếp quản ca kiểm duyệt.".into(),
                                                                            op_template: ModDialogOp::CaseTakeOver {
                                                                                work_id: wid_take.clone(),
                                                                                case_id: cid_take.clone(),
                                                                                expected_version: cver,
                                                                            },
                                                                        }));
                                                                    }
                                                                >"Tiếp quản ca"</Button>
                                                            })}
                                                            {can_conclude.then(|| view! {
                                                                <>
                                                                    <Button
                                                                        id="work-case-approve"
                                                                        variant=ButtonVariant::Filled
                                                                        state=Signal::derive(move || {
                                                                            if recused { ActionState::disabled("Tự né") }
                                                                            else if stale.get() { ActionState::disabled("Cần Đọc lại") }
                                                                            else if busy.get() { ActionState::pending("Đang lưu") }
                                                                            else { ActionState::Enabled }
                                                                        })
                                                                        on_press=move |_| send_app(
                                                                            "kết luận duyệt ca",
                                                                            "Đã kết luận Duyệt tác phẩm và cập nhật con trỏ công khai.",
                                                                            CaseCommand::Conclude {
                                                                                verdict: CaseVerdict::Approve,
                                                                                reason: None,
                                                                            },
                                                                        )
                                                                    >"Kết luận: Duyệt"</Button>
                                                                    <Button
                                                                        id="work-case-reject"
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
                                                                                title: "Kết luận Từ chối tác phẩm".into(),
                                                                                context: format!("Từ chối bản hiện tại của ca (ca v{cver}); lý do sẽ lưu lịch sử và thông báo tác giả."),
                                                                                danger: true,
                                                                                reason_kind: ReasonKind::Decision,
                                                                                success_message: "Đã kết luận Từ chối tác phẩm.".into(),
                                                                                op_template: ModDialogOp::CaseReject {
                                                                                    work_id: wid_rej.clone(),
                                                                                    case_id: cid_rej.clone(),
                                                                                    expected_version: cver,
                                                                                },
                                                                            }));
                                                                        }
                                                                    >"Kết luận: Từ chối"</Button>
                                                                </>
                                                            })}
                                                        </div>

                                                        // Internal staff notes (separate from decision reason dialog)
                                                        <div id="work-case-notes" class="vkp-adm-notes">
                                                            <Heading level=HeadingLevel::H3 role=TypeRole::Title id="work-notes-title">
                                                                "Ghi chú nội bộ ca (chỉ Staff xem)"
                                                            </Heading>
                                                            {if case.notes.is_empty() {
                                                                view! { <p class="vkp-adm-help">"Chưa có ghi chú nội bộ nào."</p> }.into_any()
                                                            } else {
                                                                view! {
                                                                    <ul class="vkp-adm-event-list">
                                                                        {case.notes.into_iter().map(|n| view! {
                                                                            <li class="vkp-adm-event">
                                                                                <strong>{n.author_name}</strong>
                                                                                <p class="vkp-adm-event__line">{n.note}</p>
                                                                            </li>
                                                                        }).collect_view()}
                                                                    </ul>
                                                                }.into_any()
                                                            }}
                                                            <form
                                                                id="work-note-form"
                                                                class="vkp-adm-notes__form"
                                                                on:submit=move |ev| {
                                                                    ev.prevent_default();
                                                                    let raw = note_text.get_untracked();
                                                                    if let Some(err) = internal_note_error(&raw) {
                                                                        note_err.set(Some(err.into()));
                                                                        return;
                                                                    }
                                                                    let cleaned = raw.trim().to_string();
                                                                    let settled = Callback::new(move |ok: bool| {
                                                                        if ok {
                                                                            note_text.set(String::new());
                                                                            note_err.set(None);
                                                                        }
                                                                    });
                                                                    dispatch_mod_write(
                                                                        host,
                                                                        ModWriteCmd {
                                                                            area: ModWriteArea::Work,
                                                                            subject: wid_note.clone(),
                                                                            label: "thêm ghi chú nội bộ".into(),
                                                                            op: ModOp::CaseAction {
                                                                                work_id: wid_note.clone(),
                                                                                case_id: cid_note.clone(),
                                                                                expected_version: cver,
                                                                                command: CaseCommand::Note(cleaned),
                                                                            },
                                                                            notice_target: host.mod_action_notice,
                                                                            success_message: "Đã lưu ghi chú nội bộ.".into(),
                                                                            on_settled: Some(settled),
                                                                        },
                                                                    );
                                                                }
                                                            >
                                                                <TextArea
                                                                    id="work-note-input"
                                                                    label="Thêm ghi chú nội bộ"
                                                                    value=note_text
                                                                    rows=2
                                                                    help=format!("Tối đa {MAX_INTERNAL_NOTE} ký tự; không gửi cho tác giả.")
                                                                    error=note_err
                                                                    on_input=move |input: TextInput| {
                                                                        note_text.set(input.value);
                                                                        if note_err.get_untracked().is_some() {
                                                                            note_err.set(None);
                                                                        }
                                                                    }
                                                                />
                                                                <div>
                                                                    <Button
                                                                        id="work-note-submit"
                                                                        kind=ButtonKind::Submit
                                                                        variant=ButtonVariant::Tonal
                                                                        state=Signal::derive(move || {
                                                                            if recused { ActionState::disabled("Tự né") }
                                                                            else if stale.get() { ActionState::disabled("Cần Đọc lại") }
                                                                            else if busy.get() { ActionState::pending("Đang lưu") }
                                                                            else { ActionState::Enabled }
                                                                        })
                                                                    >"Lưu ghi chú nội bộ"</Button>
                                                                </div>
                                                            </form>
                                                        </div>
                                                    </Stack>
                                                }
                                                .into_any()
                                            }
                                        }}

                                        <ModCardNoticeView
                                            id="work-action-notice"
                                            notice=host.mod_action_notice
                                            on_reconcile=Callback::new(move |_| host.reload_work(&wid.get_value()))
                                        />

                                        // Preview-only concurrency test trigger for AC-01 stale version
                                        <div class="vkp-adm-sim">
                                            <Button
                                                id="work-sim-bump"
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
                                                            area: ModWriteArea::Work,
                                                            subject: wid_bump.clone(),
                                                            label: "mẫu · tăng phiên bản ở hậu trường".into(),
                                                            op: ModOp::SimBumpTarget(ModQueueTarget::Work(wid_bump.clone())),
                                                            notice_target: host.mod_action_notice,
                                                            success_message: "[Mẫu] Đã mô phỏng thay đổi đồng thời.".into(),
                                                            on_settled: None,
                                                        },
                                                    );
                                                }
                                            >"[Mẫu] Giả lập người khác vừa đổi phiên bản (409)"</Button>
                                        </div>
                                    </Stack>
                                </Surface>
                            </section>

                            <WorkHistorySection work=Signal::derive(move || {
                                host.work_detail.with(|d| d.as_ref().map(|v| v.work.clone()))
                            }) />
                        </Stack>
                    }
                    .into_any()
                }
            }}

            <ModActionDialog
                request=dialog_req
                area=ModWriteArea::Work
                notice_target=host.mod_action_notice
            />
        </section>
    }
}
