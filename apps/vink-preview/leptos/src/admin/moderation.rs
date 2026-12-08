//! Moderation & AI Hub (`#moderation-page`) — Preview draft for PR 05 (#882):
//! Works AI/Human/Hybrid configuration, MOD-14 emergency stop switch and `[Mẫu]` evaluator
//! routing simulation controls. Moderation queues, decisions, post-review, appeals and history
//! have graduated to `apps/vink-admin` (#880).

use leptos::prelude::*;
use vink_ui::{
    ActionPhase, ActionState, Button, ButtonVariant, ChoiceOption, Heading, HeadingLevel, IconName,
    InlineNotice, ProblemKind, RadioGroup, RadioVariant, Radius, Space, Stack, StatusBadge,
    Surface, SurfaceTone, Text, TextTone, Tone, TypeRole,
};

use super::backend::{Failure, Op, Reply};
use super::host::{AdminHost, CardNotice, failure_message};
use super::mod_model::{
    AutomationMode, EvaluatorReadiness, ModOp, ModReply, ModWriteArea, WorkReviewPolicy,
};
use super::mod_shared::{ModActionDialog, ModCardNoticeView, ModDialogOp, ModDialogRequest};

fn policy_options() -> Vec<ChoiceOption> {
    vec![
        ChoiceOption::new(
            WorkReviewPolicy::Ai.as_str(),
            "AI — kiểm tra tự động mọi bài Works (nếu đủ điều kiện)",
        ),
        ChoiceOption::new(
            WorkReviewPolicy::Human.as_str(),
            "Thủ công — mọi bài Works đi qua hàng chờ người duyệt",
        ),
        ChoiceOption::new(
            WorkReviewPolicy::Hybrid.as_str(),
            "Kết hợp (Hybrid) — AI sàng lọc, ca chưa chắc chắn chuyển người",
        ),
    ]
}

#[component]
pub fn ModerationPage() -> impl IntoView {
    let host = AdminHost::get();
    let dialog_req = RwSignal::new(None::<ModDialogRequest>);
    let sim_feedback = RwSignal::new(None::<(Tone, String)>);

    // Local radio selection synchronized whenever server automation policy loads/changes.
    let draft_policy = RwSignal::new(WorkReviewPolicy::Hybrid);
    Effect::new(move |_| {
        if let Some(a) = host.automation.get() {
            draft_policy.set(a.work_review_policy);
        }
    });

    let busy_auto = Signal::derive(move || {
        host.automation_loading.get()
            || host
                .mod_in_flight
                .with(|g| g.busy_in(ModWriteArea::Automation))
    });

    let run_simulation = move |op: ModOp, label: &'static str| {
        let Some(ticket) = host.begin_mod_write(ModWriteArea::Automation, "simulation") else {
            return;
        };
        sim_feedback.set(None);
        host.automation_notice.set(None);
        host.send(label, Op::Mod(op), move |reply| {
            host.finish_mod_write(&ticket);
            match reply {
                Ok(Reply::Mod(boxed)) => match boxed.as_ref() {
                    r @ ModReply::SimulatedSubmission {
                        routed_to_human,
                        summary,
                        ..
                    } => {
                        host.apply_mod_reply(r);
                        sim_feedback.set(Some((
                            if *routed_to_human {
                                Tone::Info
                            } else {
                                Tone::Success
                            },
                            summary.clone(),
                        )));
                    }
                    r @ ModReply::Automation(state) => {
                        host.apply_mod_reply(r);
                        sim_feedback.set(Some((
                            Tone::Info,
                            format!(
                                "[Mẫu] Trạng thái sẵn sàng đánh giá: {}",
                                state.evaluator_readiness.label()
                            ),
                        )));
                    }
                },
                Err(err) if !host.handle_gate_failure(&err) => {
                    let is_uncertain = matches!(err, Failure::Uncertain);
                    host.automation_notice.set(Some(CardNotice {
                        tone: Tone::Warning,
                        message: failure_message(&err),
                        reconcile: is_uncertain,
                    }));
                }
                _ => {}
            }
        });
    };

    view! {
        <section id="moderation-page" class="vkp-adm-page" aria-labelledby="moderation-heading">
            <header class="vkp-adm-page__header vkp-adm-page__header--row">
                <div>
                    <div id="moderation-heading" class="vkp-adm-focus-anchor" tabindex="-1">
                        <Heading level=HeadingLevel::H1>"Kiểm duyệt & AI"</Heading>
                    </div>
                    <Text role=TypeRole::Body tone=TextTone::Muted>
                        "Bản nháp cấu hình dừng khẩn cấp MOD-14 và chế độ duyệt Works (PR 5)."
                    </Text>
                </div>
                <Button
                    id="mod-reload-all"
                    variant=ButtonVariant::Tonal
                    leading=IconName::Refresh
                    state=Signal::derive(move || {
                        if busy_auto.get() {
                            ActionState::pending("Đang đọc")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| host.load_moderation_hub()
                >"Đọc lại"</Button>
            </header>

            // ---- Region 1: MOD-14 & Works Automation Configuration ----
            <section id="mod-automation" aria-labelledby="mod-automation-title">
                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                    <Stack gap=Space::S4>
                        <div class="vkp-adm-auto__head">
                            <Heading level=HeadingLevel::H2 role=TypeRole::Title id="mod-automation-title">
                                "Cấu hình Works & dừng khẩn cấp (MOD-14)"
                            </Heading>
                            {move || host.automation.get().map(|a| {
                                let paused = a.mode == AutomationMode::Paused;
                                let label = if paused {
                                    "Đang dừng khẩn cấp (MOD-14)".to_string()
                                } else {
                                    "Tự động đang bật (enabled)".to_string()
                                };
                                view! {
                                    <StatusBadge
                                        phase=Signal::stored(if paused {
                                            ActionPhase::Failed(ProblemKind::Conflict)
                                        } else {
                                            ActionPhase::Confirmed
                                        })
                                        label=Signal::stored(label)
                                    />
                                }
                            })}
                        </div>

                        {move || host.automation.get().map(|a| {
                            let is_paused = a.mode == AutomationMode::Paused;
                            let routing = a.work_routing();
                            let readiness = a.evaluator_readiness;
                            let version = a.version;
                            let current_policy = a.work_review_policy;

                            view! {
                                <Stack gap=Space::S4>
                                    <dl class="vkp-adm-dl vkp-adm-dl--compact">
                                        <div>
                                            <dt>"Chế độ Works hiện hành"</dt>
                                            <dd>
                                                <strong>{current_policy.label()}</strong>
                                                {format!(" (policy_version v{version})")}
                                            </dd>
                                        </div>
                                        <div>
                                            <dt>"Định tuyến bản gửi Works"</dt>
                                            <dd>{routing.label()}</dd>
                                        </div>
                                        <div>
                                            <dt>"Bộ đánh giá tiếng Việt"</dt>
                                            <dd>{readiness.label()}</dd>
                                        </div>
                                        <div>
                                            <dt>"Nhận xét (V1)"</dt>
                                            <dd>"Giữ thủ công / hậu kiểm; công tắc AI Works không tự duyệt nhận xét."</dd>
                                        </div>
                                    </dl>

                                    // MOD-14 Emergency Stop / Resume row (clearly separated from radio policy)
                                    <div id="mod-mod14-row" class="vkp-adm-mod14">
                                        {if is_paused {
                                            view! {
                                                <Stack gap=Space::S3>
                                                    <InlineNotice
                                                        tone=Tone::Warning
                                                        message="Đang dừng tự động MOD-14 · mọi bài gửi mới đi thẳng vào hàng chờ người duyệt (human_queue)."
                                                    />
                                                    <div class="vkp-adm-actions">
                                                        <Button
                                                            id="mod-automation-resume"
                                                            variant=ButtonVariant::Filled
                                                            has_popup="dialog"
                                                            state=Signal::derive(move || {
                                                                if busy_auto.get() {
                                                                    ActionState::pending("Đang lưu")
                                                                } else {
                                                                    ActionState::Enabled
                                                                }
                                                            })
                                                            on_press=move |_| {
                                                                dialog_req.set(Some(ModDialogRequest {
                                                                    title: "Bật lại tự động kiểm duyệt Works".into(),
                                                                    context: format!(
                                                                        "Khôi phục automation mode → enabled (policy_version kỳ vọng v{version}). Yêu cầu xác thực lại trong 5 phút gần nhất."
                                                                    ),
                                                                    danger: false,
                                                                    success_message: "Đã bật lại tự động kiểm duyệt Works.".into(),
                                                                    op_template: ModDialogOp::SetAutomationMode {
                                                                        expected_version: version,
                                                                        mode: AutomationMode::Enabled,
                                                                    },
                                                                }));
                                                            }
                                                        >"Bật lại tự động"</Button>
                                                        <Text role=TypeRole::Caption tone=TextTone::Muted>
                                                            "Thao tác bật lại cần xác thực lại trong 5 phút gần nhất."
                                                        </Text>
                                                    </div>
                                                </Stack>
                                            }
                                            .into_any()
                                        } else {
                                            view! {
                                                <div class="vkp-adm-actions">
                                                    <Button
                                                        id="mod-emergency-stop"
                                                        variant=ButtonVariant::Danger
                                                        has_popup="dialog"
                                                        state=Signal::derive(move || {
                                                            if busy_auto.get() {
                                                                ActionState::pending("Đang lưu")
                                                            } else {
                                                                ActionState::Enabled
                                                            }
                                                        })
                                                        on_press=move |_| {
                                                            dialog_req.set(Some(ModDialogRequest {
                                                                title: "Dừng tự động khẩn cấp (MOD-14)".into(),
                                                                context: format!(
                                                                    "Chuyển toàn bộ định tuyến Works sang hàng chờ người (paused · policy_version kỳ vọng v{version}). Chạy ngay không cần xác thực lại 5 phút."
                                                                ),
                                                                danger: true,
                                                                success_message: "Đã kích hoạt dừng tự động khẩn cấp (MOD-14). Toàn bộ bài gửi Works mới đi vào hàng chờ người.".into(),
                                                                op_template: ModDialogOp::SetAutomationMode {
                                                                    expected_version: version,
                                                                    mode: AutomationMode::Paused,
                                                                },
                                                            }));
                                                        }
                                                    >"Dừng tự động khẩn cấp (MOD-14)"</Button>
                                                    <Text role=TypeRole::Caption tone=TextTone::Muted>
                                                        "Kích hoạt ngay không cần xác thực lại 5 phút; chuyển Works sang hàng chờ người."
                                                    </Text>
                                                </div>
                                            }
                                            .into_any()
                                        }}
                                    </div>

                                    // Independent Works policy RadioGroup + explicit apply button
                                    <div id="mod-policy-block" class="vkp-adm-policy">
                                        <RadioGroup
                                            id="mod-policy-group"
                                            legend="Chế độ duyệt Works (độc lập với công tắc dừng MOD-14)"
                                            options=policy_options()
                                            variant=RadioVariant::Standard
                                            value=Signal::derive(move || Some(draft_policy.get().as_str().to_string()))
                                            disabled=busy_auto
                                            help="Chọn AI hoặc Hybrid cần xác thực lại 5 phút khi áp dụng; chọn Thủ công áp dụng ngay."
                                            on_change=Callback::new(move |val: String| {
                                                if let Some(p) = WorkReviewPolicy::parse(&val) {
                                                    draft_policy.set(p);
                                                }
                                            })
                                        />
                                        <div class="vkp-adm-actions">
                                            <Button
                                                id="mod-policy-apply"
                                                variant=ButtonVariant::Filled
                                                has_popup="dialog"
                                                state=Signal::derive(move || {
                                                    if busy_auto.get() {
                                                        ActionState::pending("Đang lưu")
                                                    } else if draft_policy.get() == current_policy {
                                                        ActionState::disabled("Chế độ đang chọn trùng cấu hình hiện hành")
                                                    } else {
                                                        ActionState::Enabled
                                                    }
                                                })
                                                on_press=move |_| {
                                                    let chosen = draft_policy.get_untracked();
                                                    let reauth_note = if chosen.requires_reauth() {
                                                        "Yêu cầu xác thực lại trong 5 phút."
                                                    } else {
                                                        "Không yêu cầu xác thực lại 5 phút."
                                                    };
                                                    dialog_req.set(Some(ModDialogRequest {
                                                        title: format!("Áp dụng chế độ Works: {}", chosen.label()),
                                                        context: format!(
                                                            "Cập nhật `work_review_policy` từ {} → {} (policy_version kỳ vọng v{version}). {reauth_note}",
                                                            current_policy.label(),
                                                            chosen.label()
                                                        ),
                                                        danger: false,
                                                        success_message: format!("Đã cập nhật chế độ duyệt Works thành {}.", chosen.label()),
                                                        op_template: ModDialogOp::SetWorkReviewPolicy {
                                                            expected_version: version,
                                                            policy: chosen,
                                                        },
                                                    }));
                                                }
                                            >"Áp dụng chế độ Works"</Button>
                                        </div>
                                    </div>
                                </Stack>
                            }
                        })}

                        <ModCardNoticeView
                            id="mod-automation-notice"
                            notice=host.automation_notice
                            on_reconcile=Callback::new(move |_| host.load_automation())
                        />

                        // Preview-only simulation strip (`[Mẫu]`, never shipped to real apps/vink-admin)
                        <div id="mod-sim-controls" class="vkp-adm-sim">
                            <p class="vkp-adm-sim__title">
                                <strong>"[Mẫu] Mô phỏng định tuyến Works & lỗi AI"</strong>
                                <span class="vkp-adm-help">
                                    " — Chỉ chạy trong Preview offline (không gọi AI thật ngoài mạng)."
                                </span>
                            </p>
                            <div class="vkp-adm-actions">
                                <Button
                                    id="mod-sim-readiness-toggle"
                                    variant=ButtonVariant::Tonal
                                    state=Signal::derive(move || {
                                        if busy_auto.get() {
                                            ActionState::disabled("Đang bận")
                                        } else {
                                            ActionState::Enabled
                                        }
                                    })
                                    on_press=move |_| {
                                        let next = host.automation.with_untracked(|a| match a.map(|s| s.evaluator_readiness) {
                                            Some(EvaluatorReadiness::Mock536) => EvaluatorReadiness::NotConfigured,
                                            _ => EvaluatorReadiness::Mock536,
                                        });
                                        run_simulation(
                                            ModOp::SimSetEvaluatorReadiness(next),
                                            "mẫu · đổi điều kiện sẵn sàng AI",
                                        );
                                    }
                                >
                                    {move || match host.automation.get().map(|s| s.evaluator_readiness) {
                                        Some(EvaluatorReadiness::Mock536) => "Chuyển bộ đánh giá → Chưa đủ điều kiện (#182)",
                                        _ => "Chuyển bộ đánh giá → Mock bootstrap #536",
                                    }}
                                </Button>
                                <Button
                                    id="mod-sim-submit"
                                    variant=ButtonVariant::Tonal
                                    state=Signal::derive(move || {
                                        if busy_auto.get() {
                                            ActionState::disabled("Đang bận")
                                        } else {
                                            ActionState::Enabled
                                        }
                                    })
                                    on_press=move |_| {
                                        run_simulation(
                                            ModOp::SimSubmitWork { simulate_failure: false },
                                            "mẫu · giả lập tác giả gửi bài",
                                        );
                                    }
                                >"[Mẫu] Giả lập gửi bài Works"</Button>
                                <Button
                                    id="mod-sim-ai-error"
                                    variant=ButtonVariant::Tonal
                                    state=Signal::derive(move || {
                                        if busy_auto.get() {
                                            ActionState::disabled("Đang bận")
                                        } else {
                                            ActionState::Enabled
                                        }
                                    })
                                    on_press=move |_| {
                                        run_simulation(
                                            ModOp::SimSubmitWork { simulate_failure: true },
                                            "mẫu · giả lập AI lỗi / hết lượt thử",
                                        );
                                    }
                                >"[Mẫu] Giả lập AI lỗi (chuyển người)"</Button>
                            </div>
                            <div id="mod-sim-feedback" role="status" aria-live="polite">
                                {move || sim_feedback.get().map(|(tone, msg)| view! {
                                    <InlineNotice tone=tone message=msg />
                                })}
                            </div>
                        </div>
                    </Stack>
                </Surface>
            </section>

            // ---- Region 2: Moderation Queues Graduated Notice ----
            <section id="mod-queue-moved" class="vkp-adm-queue" aria-labelledby="mod-queue-moved-title">
                <Heading level=HeadingLevel::H2 role=TypeRole::Title id="mod-queue-moved-title">
                    "Hàng chờ, quyết định, hậu kiểm & phản đối"
                </Heading>
                <div id="mod-queue-moved-notice">
                    <InlineNotice
                        tone=Tone::Info
                        message="Hàng chờ kiểm duyệt, xử lý ca tác phẩm, hậu kiểm rút/ẩn/khôi phục, lịch sử theo phiên bản và kết luận phản đối đã chuyển sang ứng dụng thật `apps/vink-admin` (/kiem-duyet · #880). Bản nháp trong Preview chỉ giữ lại phần cấu hình chế độ Works & MOD-14 cho PR 5 (#882)."
                    />
                </div>
            </section>

            <ModActionDialog
                request=dialog_req
                area=ModWriteArea::Automation
                notice_target=host.automation_notice
            />
        </section>
    }
}
