//! Moderation & AI Hub (`#moderation-page`):
//! Works AI/Human/Hybrid configuration, MOD-14 emergency stop switch, `[Mẫu]` evaluator
//! routing simulation controls, unified Work/Appeal/Comment queue with filter chips, search
//! and cursor pagination (`authority_key`).

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionPhase, ActionState, Button, ButtonKind, ButtonVariant, ChoiceOption, ContentRegion,
    EmptyKind, FilterChip, Heading, HeadingLevel, IconName, InlineNotice, ListEnd, PanelContent,
    Problem, ProblemKind, RadioGroup, RadioVariant, Radius, RecoveryAction, RecoveryIntent,
    SearchField, SkeletonShape, Space, Stack, StatusBadge, Surface, SurfaceTone, Text, TextInput,
    TextTone, Tone, TypeRole,
};

use super::backend::{Failure, Op, Reply};
use super::host::{AdminHost, CardNotice, failure_message};
use super::mod_model::{
    AutomationMode, EvaluatorReadiness, ModOp, ModQueueFilter, ModQueueItem, ModQueueState,
    ModReply, ModWriteArea, WorkReviewPolicy,
};
use super::mod_shared::{
    ModActionDialog, ModCardNoticeView, ModDialogOp, ModDialogRequest, QueueToneTag, ReasonKind,
};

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

    let current_filter = Signal::derive(move || host.mod_queue.with(|q| q.filter));
    let input_val = Signal::derive(move || host.mod_queue.with(|q| q.input.clone()));
    let region_state = Signal::derive(move || host.mod_queue.with(ModQueueState::region));
    let summary_text = Signal::derive(move || host.mod_queue.with(ModQueueState::summary));
    let items = Memo::new(move |_| host.mod_queue.with(|q| q.items().to_vec()));
    let has_more = Signal::derive(move || host.mod_queue.with(ModQueueState::has_more));
    let loaded = Signal::derive(move || host.mod_queue.with(ModQueueState::loaded));

    let busy_auto = Signal::derive(move || {
        host.automation_loading.get()
            || host
                .mod_in_flight
                .with(|g| g.busy_in(ModWriteArea::Automation))
    });

    let problem = Signal::derive(move || {
        host.mod_queue.with(|q| {
            let kind = q.failed()?;
            let mut p = match kind {
                ProblemKind::Network => Problem::new(
                    kind,
                    "Chưa tải được hàng chờ Kiểm duyệt & AI",
                    "Không kết nối được tới máy chủ. Các mục đã tải trước đó (nếu có) vẫn được giữ.",
                ),
                other => Problem::fallback(other),
            };
            if kind.allows(RecoveryIntent::Retry)
                && let Ok(with_retry) = p.clone().with_action(RecoveryIntent::Retry, "Thử lại")
            {
                p = with_retry;
            }
            Some(p)
        })
    });

    let empty = Signal::derive(move || {
        let q = host.mod_queue.with(|s| s.q().to_string());
        let filter = current_filter.get();
        if q.is_empty() {
            PanelContent::empty(
                EmptyKind::FirstUse,
                "Hàng chờ đang trống",
                format!("Hiện chưa có mục nào trong phạm vi “{}”.", filter.label()),
                Vec::new(),
            )
            .ok()
        } else {
            PanelContent::empty(
                EmptyKind::NoResults,
                "Không tìm thấy mục kiểm duyệt khớp",
                format!(
                    "Không có mục nào trong “{}” khớp truy vấn “{q}”. Thử xóa từ khóa hoặc đổi bộ lọc.",
                    filter.label()
                ),
                vec![RecoveryAction {
                    intent: RecoveryIntent::ClearFilter,
                    label: "Xóa tìm kiếm".into(),
                }],
            )
            .ok()
        }
    });

    let on_recover = Callback::new(move |intent: RecoveryIntent| match intent {
        RecoveryIntent::Retry => host.retry_moderation(),
        RecoveryIntent::ClearFilter => host.search_moderation(""),
        _ => {}
    });

    let on_input = Callback::new(move |input: TextInput| {
        let cleared = input.value.is_empty()
            && !input.composing
            && host.mod_queue.with_untracked(|q| !q.q().is_empty());
        host.mod_queue.update(|q| q.input = input.value);
        if cleared {
            host.search_moderation("");
        }
    });

    let on_submit = Callback::new(move |value: String| {
        host.search_moderation(&value);
    });

    let load_more_state = Signal::derive(move || {
        host.mod_queue.with(|q| {
            if q.reading() {
                ActionState::pending("Đang tải thêm")
            } else {
                ActionState::Enabled
            }
        })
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
                    _ => {}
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
                        "Điều khiển dừng khẩn cấp MOD-14, chế độ duyệt Works và hàng chờ hợp nhất ca tác phẩm, nhận xét, phản đối."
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
                                                                    reason_kind: ReasonKind::Decision,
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
                                                                reason_kind: ReasonKind::Decision,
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
                                                        reason_kind: ReasonKind::Decision,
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

            // ---- Region 2: Unified Moderation Queue ----
            <section id="mod-queue-section" class="vkp-adm-queue" aria-labelledby="mod-queue-title">
                <Heading level=HeadingLevel::H2 role=TypeRole::Title id="mod-queue-title">
                    "Hàng chờ xử lý & lịch sử"
                </Heading>

                <div id="mod-filters" class="vkp-adm-chips" role="group" aria-label="Lọc loại mục kiểm duyệt">
                    {ModQueueFilter::ALL
                        .into_iter()
                        .map(|filter| {
                            view! {
                                <FilterChip
                                    id=format!("mod-filter-{}", filter.key())
                                    label=filter.label()
                                    selected=Signal::derive(move || current_filter.get() == filter)
                                    on_toggle=Callback::new(move |_| host.set_mod_filter(filter))
                                />
                            }
                        })
                        .collect_view()}
                </div>

                <form
                    id="mod-search"
                    class="vkp-adm-search"
                    role="search"
                    aria-label="Tìm trong hàng chờ kiểm duyệt"
                    on:submit=move |ev| {
                        ev.prevent_default();
                        let q = host.mod_queue.with_untracked(|s| s.input.clone());
                        host.search_moderation(&q);
                    }
                >
                    <div class="vkp-adm-search__field">
                        <SearchField
                            id="mod-q"
                            label="Tìm mục kiểm duyệt"
                            value=input_val
                            on_input=on_input
                            on_submit=on_submit
                            placeholder="Tiêu đề, tác giả, ID hoặc trạng thái…"
                        />
                    </div>
                    <div class="vkp-adm-search__actions">
                        <Button
                            id="mod-search-submit"
                            kind=ButtonKind::Submit
                            variant=ButtonVariant::Tonal
                            leading=IconName::Search
                        >"Tìm"</Button>
                    </div>
                </form>

                <p id="mod-summary" class="vkp-adm-summary" role="status" aria-live="polite">
                    {move || summary_text.get()}
                </p>

                <div id="mod-results">
                    <ContentRegion
                        state=region_state
                        label="Danh sách hàng chờ kiểm duyệt"
                        problem=problem
                        empty=empty
                        skeleton=SkeletonShape::Text { lines: 5 }
                        heading=HeadingLevel::H3
                        on_recover=on_recover
                    >
                        <ul id="mod-list" class="vkp-adm-list">
                            <For
                                each=move || items.get()
                                key=|it| it.target.item_key()
                                children=move |initial: ModQueueItem| {
                                    let key = initial.target.item_key();
                                    let key_row = key.clone();
                                    let target_click = initial.target.clone();
                                    let link_id = format!("mod-item-{key}");
                                    let href = format!("#admin/{key}");
                                    let row = Memo::new(move |_| {
                                        host.mod_queue
                                            .with(|q| {
                                                q.items()
                                                    .iter()
                                                    .find(|it| it.target.item_key() == key_row)
                                                    .cloned()
                                            })
                                            .unwrap_or_else(|| initial.clone())
                                    });
                                    view! {
                                        <li class="vkp-adm-list__item" data-mod-item=key>
                                            <a
                                                id=link_id
                                                class="vkp-adm-row"
                                                href=href
                                                on:click=move |ev: leptos::ev::MouseEvent| {
                                                    if ev.button() == 0
                                                        && !ev.meta_key()
                                                        && !ev.ctrl_key()
                                                        && !ev.shift_key()
                                                        && !ev.alt_key()
                                                    {
                                                        ev.prevent_default();
                                                        host.open_mod_target(&target_click);
                                                    }
                                                }
                                            >
                                                <span class="vkp-adm-row__identity">
                                                    <span class="vkp-adm-row__name">
                                                        <span class="vkp-adm-mod-kind">
                                                            {move || row.with(|it| it.kind_label)}
                                                        </span>
                                                        " · "
                                                        {move || row.with(|it| it.title.clone())}
                                                    </span>
                                                    <span class="vkp-adm-row__handle">
                                                        {move || row.with(|it| {
                                                            format!("{} · {}", it.subtitle, it.version_tag)
                                                        })}
                                                    </span>
                                                </span>
                                                <span class="vkp-adm-row__badges">
                                                    {move || row.with(|it| {
                                                        view! {
                                                            <QueueToneTag
                                                                label=it.status_label.clone()
                                                                tone=it.tone_tag
                                                            />
                                                        }
                                                    })}
                                                    <span class="vkp-adm-event__time">
                                                        <Timestamp
                                                            instant=row.with_untracked(|it| it.created_at.clone())
                                                            mode=TimeMode::Absolute
                                                        />
                                                    </span>
                                                </span>
                                            </a>
                                        </li>
                                    }
                                }
                            />
                        </ul>
                        <div id="mod-more" class="vkp-adm-more">
                            {move || if has_more.get() {
                                view! {
                                    <Button
                                        id="mod-more-btn"
                                        variant=ButtonVariant::Tonal
                                        state=load_more_state
                                        on_press=move |_| host.more_moderation()
                                    >"Tải thêm"</Button>
                                }
                                .into_any()
                            } else if loaded.get() {
                                view! { <ListEnd label="Đã hết danh sách" /> }.into_any()
                            } else {
                                ().into_any()
                            }}
                        </div>
                    </ContentRegion>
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
