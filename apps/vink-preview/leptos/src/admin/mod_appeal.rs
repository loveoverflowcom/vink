//! Appeal resolution page (`#appeal-page`, MOD-10 Admin final decision V1):
//! reviews author appeal reason + snapshot within MOD-15 scope, upholds or reverses
//! decision with mandatory reason and 5-minute reauth, and detects stale `decision_version`.

use leptos::prelude::*;
use vink_ui::{
    ActionPhase, ActionState, Button, ButtonVariant, Heading, HeadingLevel, IconName, InlineNotice,
    LoadingIndicator, ProblemKind, Radius, RecoveryAction, RecoveryIntent, Space, Stack,
    StatusBadge, Surface, SurfaceTone, Text, TextTone, Tone, TypeRole,
};

use super::backend::Id;
use super::host::AdminHost;
use super::mod_model::{AppealState, AppealVerdict, ModOp, ModQueueTarget, ModWriteArea};
use super::mod_shared::{
    ModActionDialog, ModCardNoticeView, ModDialogOp, ModDialogRequest, ModStaleNotice, ModWriteCmd,
    ReasonKind, dispatch_mod_write, event_row_view,
};

#[component]
pub fn AppealDetailPage(appeal_id: Id) -> impl IntoView {
    let host = AdminHost::get();
    let aid = StoredValue::new(appeal_id);
    let dialog_req = RwSignal::new(None::<ModDialogRequest>);

    let busy = Signal::derive(move || {
        host.mod_loading.get() || host.mod_in_flight.with(|g| g.busy_in(ModWriteArea::Appeal))
    });
    let stale = Signal::derive(move || host.mod_stale.get());

    view! {
        <section id="appeal-page" class="vkp-adm-page" aria-labelledby="appeal-heading">
            <div class="vkp-adm-backbar">
                <Button
                    id="appeal-back"
                    variant=ButtonVariant::Text
                    leading=IconName::ArrowBack
                    on_press=move |_| host.back_to_moderation()
                >"Hàng chờ Kiểm duyệt & AI"</Button>
                <Button
                    id="appeal-reload"
                    variant=ButtonVariant::Outlined
                    leading=IconName::Refresh
                    state=Signal::derive(move || {
                        if host.mod_loading.get() {
                            ActionState::pending("Đang đọc")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| host.reload_appeal(&aid.get_value())
                >"Đọc lại phản đối"</Button>
            </div>

            <div id="appeal-heading" class="vkp-adm-focus-anchor" tabindex="-1">
                <Heading level=HeadingLevel::H1>
                    {move || host.appeal_detail.with(|d| {
                        d.as_ref()
                            .map(|v| format!("Phản đối · {}", v.title))
                            .unwrap_or_else(|| "Chi tiết phản đối tác phẩm".into())
                    })}
                </Heading>
            </div>

            <ModStaleNotice id="appeal-stale-notice" visible=stale />

            {move || host.mod_error.get().map(|message| view! {
                <InlineNotice
                    tone=Tone::Error
                    message=message
                    action=RecoveryAction {
                        intent: RecoveryIntent::Retry,
                        label: "Thử lại".into(),
                    }
                    on_recover=move |_| host.reload_appeal(&aid.get_value())
                />
            })}

            {move || match host.appeal_detail.get() {
                None => view! {
                    <div class="vkp-adm-loading" role="status">
                        <LoadingIndicator />
                        <Text role=TypeRole::Body>"Đang tải hồ sơ phản đối…"</Text>
                    </div>
                }
                .into_any(),
                Some(view) => {
                    let appeal = view.appeal.clone();
                    let recused = view.viewer_recused;
                    let is_open = appeal.state == AppealState::Open;
                    let dver = appeal.decision_version;
                    let appeal_id_val = appeal.id.clone();
                    let work_id_val = appeal.work_id.clone();
                    let wid_open_work = work_id_val.clone();
                    let aid_uphold = appeal_id_val.clone();
                    let aid_reverse = appeal_id_val.clone();
                    let aid_bump = appeal_id_val.clone();

                    view! {
                        <Stack gap=Space::S6>
                            <div class="vkp-adm-status-row" id="appeal-status">
                                <StatusBadge
                                    phase=Signal::stored(match appeal.state {
                                        AppealState::Open => ActionPhase::Failed(ProblemKind::Conflict),
                                        AppealState::Upheld | AppealState::Reversed => {
                                            ActionPhase::Confirmed
                                        }
                                    })
                                    label=Signal::stored(appeal.state.label().to_string())
                                />
                                {appeal.resulting_decision_version.map(|nv| view! {
                                    <Text role=TypeRole::Caption tone=TextTone::Muted>
                                        {format!("Phiên bản quyết định sau kết luận: v{nv}")}
                                    </Text>
                                })}
                            </div>

                            <dl id="appeal-facts" class="vkp-adm-facts">
                                <dt>"Người gửi phản đối"</dt>
                                <dd>{appeal.appellant_name.clone()}</dd>
                                <dt>"Phiên bản quyết định bị phản đối"</dt>
                                <dd>{format!("decision_version v{dver}")}</dd>
                                <dt>"Lý do của tác giả"</dt>
                                <dd>{appeal.author_reason.clone().unwrap_or_else(|| "Không ghi chú thêm.".into())}</dd>
                                {appeal.resolution_reason.clone().map(|res| view! {
                                    <>
                                        <dt>"Kết luận của Admin"</dt>
                                        <dd>{res}</dd>
                                    </>
                                })}
                                <dt>"Mã phản đối"</dt>
                                <dd><code class="vkp-adm-code">{appeal.id.clone()}</code></dd>
                                <dt>"Mã tác phẩm"</dt>
                                <dd>
                                    <code class="vkp-adm-code">{work_id_val.clone()}</code>
                                </dd>
                            </dl>

                            {recused.then(|| view! {
                                <InlineNotice
                                    tone=Tone::Info
                                    message="Bạn là tác giả tác phẩm này — tự né (MOD-12), không thể kết luận phản đối của chính mình."
                                />
                            })}

                            // Snapshot content (MOD-15)
                            <section id="appeal-snapshot" aria-labelledby="appeal-snapshot-title">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                                    <Stack gap=Space::S3>
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Title id="appeal-snapshot-title">
                                            "Nội dung bản gửi bị phản đối"
                                        </Heading>
                                        {match view.document_source {
                                            Some(body) => view! {
                                                <pre id="appeal-snapshot-body" class="vkp-adm-snapshot__body">{body}</pre>
                                            }.into_any(),
                                            None => view! {
                                                <InlineNotice
                                                    tone=Tone::Info
                                                    message="Thân bài được che theo quy tắc đọc MOD-15 (phản đối đã đóng / riêng tư / tự né)."
                                                />
                                            }.into_any(),
                                        }}
                                        <div class="vkp-adm-actions">
                                            <Button
                                                id="appeal-goto-work"
                                                variant=ButtonVariant::Tonal
                                                on_press=move |_| host.open_mod_target(&ModQueueTarget::Work(wid_open_work.clone()))
                                            >"Xem toàn bộ tác phẩm & các bản trước"</Button>
                                        </div>
                                    </Stack>
                                </Surface>
                            </section>

                            // Admin verdict section (MOD-10: uphold vs reverse, requires 5-min reauth)
                            <section id="appeal-decision" aria-labelledby="appeal-decision-title">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                                    <Stack gap=Space::S4>
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Title id="appeal-decision-title">
                                            "Kết luận phản đối của Admin (cần xác thực 5 phút)"
                                        </Heading>
                                        <Text role=TypeRole::Body tone=TextTone::Muted>
                                            "Trong V1 mỗi revision có tối đa một phản đối; Admin kết luận là quyết định cuối. Đảo quyết định sẽ duyệt bản gửi và khôi phục con trỏ công khai nếu ý định tác giả khớp."
                                        </Text>

                                        {if is_open {
                                            view! {
                                                <div class="vkp-adm-actions">
                                                    <Button
                                                        id="appeal-uphold"
                                                        variant=ButtonVariant::Outlined
                                                        has_popup="dialog"
                                                        state=Signal::derive(move || {
                                                            if recused { ActionState::disabled("Tự né (tác giả)") }
                                                            else if stale.get() { ActionState::disabled("Cần Đọc lại trước") }
                                                            else if busy.get() { ActionState::pending("Đang lưu") }
                                                            else { ActionState::Enabled }
                                                        })
                                                        on_press=move |_| {
                                                            dialog_req.set(Some(ModDialogRequest {
                                                                title: "Kết luận phản đối: Giữ nguyên quyết định (uphold)".into(),
                                                                context: format!(
                                                                    "Giữ nguyên quyết định từ chối ở decision_version kỳ vọng v{dver}. Yêu cầu xác thực lại 5 phút."
                                                                ),
                                                                danger: false,
                                                                reason_kind: ReasonKind::Decision,
                                                                success_message: "Đã kết luận giữ nguyên quyết định (uphold).".into(),
                                                                op_template: ModDialogOp::ConcludeAppeal {
                                                                    appeal_id: aid_uphold.clone(),
                                                                    expected_decision_version: dver,
                                                                    verdict: AppealVerdict::Uphold,
                                                                },
                                                            }));
                                                        }
                                                    >"Giữ nguyên quyết định (uphold)"</Button>
                                                    <Button
                                                        id="appeal-reverse"
                                                        variant=ButtonVariant::Filled
                                                        has_popup="dialog"
                                                        state=Signal::derive(move || {
                                                            if recused { ActionState::disabled("Tự né (tác giả)") }
                                                            else if stale.get() { ActionState::disabled("Cần Đọc lại trước") }
                                                            else if busy.get() { ActionState::pending("Đang lưu") }
                                                            else { ActionState::Enabled }
                                                        })
                                                        on_press=move |_| {
                                                            dialog_req.set(Some(ModDialogRequest {
                                                                title: "Kết luận phản đối: Đảo quyết định (reverse)".into(),
                                                                context: format!(
                                                                    "Đảo quyết định từ chối sang Duyệt (tăng decision_version từ v{dver} và mở lại công khai nếu ý định hiển thị khớp). Yêu cầu xác thực lại 5 phút."
                                                                ),
                                                                danger: false,
                                                                reason_kind: ReasonKind::Decision,
                                                                success_message: "Đã đảo quyết định (reverse) và cập nhật con trỏ công khai.".into(),
                                                                op_template: ModDialogOp::ConcludeAppeal {
                                                                    appeal_id: aid_reverse.clone(),
                                                                    expected_decision_version: dver,
                                                                    verdict: AppealVerdict::Reverse,
                                                                },
                                                            }));
                                                        }
                                                    >"Đảo quyết định (reverse)"</Button>
                                                </div>
                                            }
                                            .into_any()
                                        } else {
                                            view! {
                                                <Text role=TypeRole::Body tone=TextTone::Muted>
                                                    {format!("Phản đối đã đóng: {}.", appeal.state.label())}
                                                </Text>
                                            }
                                            .into_any()
                                        }}

                                        <ModCardNoticeView
                                            id="appeal-notice"
                                            notice=host.mod_action_notice
                                            on_reconcile=Callback::new(move |_| host.reload_appeal(&aid.get_value()))
                                        />

                                        <div class="vkp-adm-sim">
                                            <Button
                                                id="appeal-sim-bump"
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
                                                            area: ModWriteArea::Appeal,
                                                            subject: aid_bump.clone(),
                                                            label: "mẫu · tăng decision_version phản đối".into(),
                                                            op: ModOp::SimBumpTarget(ModQueueTarget::Appeal(aid_bump.clone())),
                                                            notice_target: host.mod_action_notice,
                                                            success_message: "[Mẫu] Đã mô phỏng thay đổi đồng thời.".into(),
                                                            on_settled: None,
                                                        },
                                                    );
                                                }
                                            >"[Mẫu] Giả lập decision_version vừa đổi (409)"</Button>
                                        </div>
                                    </Stack>
                                </Surface>
                            </section>

                            <section id="appeal-history" aria-labelledby="appeal-history-title">
                                <Heading level=HeadingLevel::H2 role=TypeRole::Title id="appeal-history-title">
                                    "Lịch sử quyết định của phiên bản bị phản đối"
                                </Heading>
                                <ul id="appeal-history-list" class="vkp-adm-event-list">
                                    {view.events.iter().map(event_row_view).collect_view()}
                                </ul>
                            </section>
                        </Stack>
                    }
                    .into_any()
                }
            }}

            <ModActionDialog
                request=dialog_req
                area=ModWriteArea::Appeal
                notice_target=host.mod_action_notice
            />
        </section>
    }
}
