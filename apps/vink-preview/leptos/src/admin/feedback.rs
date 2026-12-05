//! The Admin "Phản hồi" group (#835): one inbox for the two Staff lanes (account / privacy /
//! technical feedback, and content reports a Moderator escalated), then a detail page of its
//! own where the Admin reads the reporter's words and the escalation reason and records the
//! outcome. Filters and loaded pages survive Back (`fb_queue`); a `409` locks the decision until
//! "Đọc lại". LayoutSpec: `docs/domains/moderation/admin-layout-spec.md#layoutspec--phản-hồi-pr-34--835`.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionPhase, ActionState, Button, ButtonVariant, ContentRegion, Dialog, DialogRole,
    DismissPolicy, DismissReason, EmptyKind, FilterChip, Heading, HeadingLevel, IconName,
    InlineNotice, ListEnd, LoadingIndicator, PanelContent, Problem, ProblemKind, Radius,
    RecoveryAction, RecoveryIntent, SkeletonShape, Space, Stack, StatusBadge, Surface, SurfaceTone,
    Text, TextField, TextInput, TextTone, Tone, TypeRole,
};

use super::backend::Id;
use super::fb_host::{FbOutcome, FbResolve};
use super::fb_model::{
    FbDisposition, FbHistoryEntry, FbItem, FbKind, FbKindFilter, FbQueueState, FbStatus,
    FbStatusFilter, MAX_REASON, reason_error, reason_label, related_version, short_id,
};
use super::host::{AdminHost, FocusTarget, failure_message, schedule_focus};
use super::mod_shared::{ModCardNoticeView, QueueToneTag};

// ---------------------------------------------------------------------------------------------
// Inbox
// ---------------------------------------------------------------------------------------------

#[component]
pub fn FeedbackGroupPage() -> impl IntoView {
    let host = AdminHost::get();

    let kind_now = Signal::derive(move || host.fb_queue.with(|q| q.kind));
    let status_now = Signal::derive(move || host.fb_queue.with(|q| q.status));
    let region_state = Signal::derive(move || host.fb_queue.with(FbQueueState::region));
    let summary_text = Signal::derive(move || host.fb_queue.with(FbQueueState::summary));
    let items = Memo::new(move |_| host.fb_queue.with(|q| q.items().to_vec()));
    let has_more = Signal::derive(move || host.fb_queue.with(FbQueueState::has_more));
    let loaded = Signal::derive(move || host.fb_queue.with(FbQueueState::loaded));

    let problem = Signal::derive(move || {
        host.fb_queue.with(|q| {
            let kind = q.failed()?;
            let mut p = match kind {
                ProblemKind::Network => Problem::new(
                    kind,
                    "Chưa tải được hộp phản hồi",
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
        let filtered =
            kind_now.get() != FbKindFilter::All || status_now.get() != FbStatusFilter::All;
        if filtered {
            PanelContent::empty(
                EmptyKind::NoResults,
                "Không có phản hồi khớp bộ lọc",
                format!(
                    "Không có mục nào ở “{}” với “{}”. Thử đổi bộ lọc.",
                    kind_now.get().label(),
                    status_now.get().label()
                ),
                vec![RecoveryAction {
                    intent: RecoveryIntent::ClearFilter,
                    label: "Xóa bộ lọc".into(),
                }],
            )
            .ok()
        } else {
            PanelContent::empty(
                EmptyKind::FirstUse,
                "Hộp phản hồi đang trống",
                "Chưa có phản hồi tài khoản hay báo cáo nội dung nào được chuyển tới Admin.",
                Vec::new(),
            )
            .ok()
        }
    });

    let on_recover = Callback::new(move |intent: RecoveryIntent| match intent {
        RecoveryIntent::Retry => host.retry_feedback(),
        RecoveryIntent::ClearFilter => {
            host.query_feedback(FbKindFilter::All, FbStatusFilter::All);
        }
        _ => {}
    });

    let load_more_state = Signal::derive(move || {
        if host.fb_queue.with(FbQueueState::reading) {
            ActionState::pending("Đang tải thêm")
        } else {
            ActionState::Enabled
        }
    });

    view! {
        <section id="feedback-page" class="vkp-adm-page" aria-labelledby="feedback-heading">
            <header class="vkp-adm-page__header vkp-adm-page__header--row">
                <div>
                    <div id="feedback-heading" class="vkp-adm-focus-anchor" tabindex="-1">
                        <Heading level=HeadingLevel::H1>"Phản hồi"</Heading>
                    </div>
                    <Text role=TypeRole::Body tone=TextTone::Muted>
                        "Hộp tiếp nhận Staff: phản hồi tài khoản, quyền riêng tư, kỹ thuật và báo cáo nội dung do Moderator chuyển lên Admin."
                    </Text>
                </div>
                <Button
                    id="fb-reload"
                    variant=ButtonVariant::Tonal
                    leading=IconName::Refresh
                    state=Signal::derive(move || {
                        if host.fb_queue.with(FbQueueState::reading) {
                            ActionState::pending("Đang đọc")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| host.load_feedback()
                >"Đọc lại hộp"</Button>
            </header>

            <section id="fb-queue-section" class="vkp-adm-queue" aria-labelledby="fb-queue-title">
                <Heading level=HeadingLevel::H2 role=TypeRole::Title id="fb-queue-title">
                    "Hộp tiếp nhận"
                </Heading>

                <div class="vkp-adm-filter-group">
                    <p id="fb-kind-label" class="vkp-adm-filter-group__label">"Loại"</p>
                    <div
                        id="fb-kind-filters"
                        class="vkp-adm-chips"
                        role="group"
                        aria-labelledby="fb-kind-label"
                    >
                        {FbKindFilter::ALL
                            .into_iter()
                            .map(|filter| {
                                view! {
                                    <FilterChip
                                        id=format!("fb-kind-{}", filter.key())
                                        label=filter.label()
                                        selected=Signal::derive(move || kind_now.get() == filter)
                                        on_toggle=Callback::new(move |_| host.set_fb_kind(filter))
                                    />
                                }
                            })
                            .collect_view()}
                    </div>
                </div>

                <div class="vkp-adm-filter-group">
                    <p id="fb-status-label" class="vkp-adm-filter-group__label">"Trạng thái"</p>
                    <div
                        id="fb-status-filters"
                        class="vkp-adm-chips"
                        role="group"
                        aria-labelledby="fb-status-label"
                    >
                        {FbStatusFilter::ALL
                            .into_iter()
                            .map(|filter| {
                                view! {
                                    <FilterChip
                                        id=format!("fb-status-{}", filter.key())
                                        label=filter.label()
                                        selected=Signal::derive(move || status_now.get() == filter)
                                        on_toggle=Callback::new(move |_| host.set_fb_status(filter))
                                    />
                                }
                            })
                            .collect_view()}
                    </div>
                </div>

                <p id="fb-summary" class="vkp-adm-summary" role="status" aria-live="polite">
                    {move || summary_text.get()}
                </p>

                <div id="fb-results">
                    <ContentRegion
                        state=region_state
                        label="Danh sách phản hồi"
                        problem=problem
                        empty=empty
                        skeleton=SkeletonShape::Text { lines: 5 }
                        heading=HeadingLevel::H3
                        on_recover=on_recover
                    >
                        <ul id="fb-list" class="vkp-adm-list">
                            <For
                                each=move || items.get()
                                key=|it| it.report_id.clone()
                                children=move |initial: FbItem| {
                                    let report_id = initial.report_id.clone();
                                    let row_id = report_id.clone();
                                    let open_id = report_id.clone();
                                    let link_id = format!("fb-item-{report_id}");
                                    let kind_attr = initial.kind.contract();
                                    let row = Memo::new(move |_| {
                                        host.fb_queue
                                            .with(|q| {
                                                q.items()
                                                    .iter()
                                                    .find(|it| it.report_id == row_id)
                                                    .cloned()
                                            })
                                            .unwrap_or_else(|| initial.clone())
                                    });
                                    view! {
                                        <li
                                            class="vkp-adm-list__item"
                                            data-fb-item=report_id
                                            data-fb-kind=kind_attr
                                            data-fb-status=move || row.with(|it| it.status.contract())
                                        >
                                            <a
                                                id=link_id
                                                class="vkp-adm-row"
                                                href="#admin/feedback"
                                                on:click=move |ev: leptos::ev::MouseEvent| {
                                                    if ev.button() == 0
                                                        && !ev.meta_key()
                                                        && !ev.ctrl_key()
                                                        && !ev.shift_key()
                                                        && !ev.alt_key()
                                                    {
                                                        ev.prevent_default();
                                                        host.open_feedback(&open_id);
                                                    }
                                                }
                                            >
                                                <span class="vkp-adm-row__identity">
                                                    <span class="vkp-adm-row__name">
                                                        <span class="vkp-adm-mod-kind">
                                                            {move || row.with(|it| it.kind.short())}
                                                        </span>
                                                        " · "
                                                        {move || row.with(|it| reason_label(it.reason))}
                                                    </span>
                                                    <span class="vkp-adm-row__handle">
                                                        {move || row.with(FbItem::subtitle)}
                                                    </span>
                                                </span>
                                                <span class="vkp-adm-row__badges">
                                                    {move || row.with(|it| view! {
                                                        <QueueToneTag
                                                            label=it.status.label().to_string()
                                                            tone=it.status.tone_tag()
                                                        />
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
                        <div id="fb-more" class="vkp-adm-more">
                            {move || if has_more.get() {
                                view! {
                                    <Button
                                        id="fb-more-btn"
                                        variant=ButtonVariant::Tonal
                                        state=load_more_state
                                        on_press=move |_| host.more_feedback()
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
        </section>
    }
}

// ---------------------------------------------------------------------------------------------
// Detail
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
struct FbDialogRequest {
    report_id: Id,
    expected_version: i64,
    disposition: FbDisposition,
    kind: FbKind,
}

fn status_phase(status: FbStatus) -> ActionPhase {
    match status {
        FbStatus::Open | FbStatus::Escalated => ActionPhase::Pending,
        FbStatus::Actioned => ActionPhase::Confirmed,
        FbStatus::Dismissed => ActionPhase::Idle,
    }
}

fn history_row(entry: &FbHistoryEntry) -> AnyView {
    let title = format!(
        "{} · v{}",
        match entry.disposition {
            FbStatus::Open => "Mở",
            FbStatus::Escalated => "Moderator chuyển lên Admin",
            FbStatus::Actioned => "Admin ghi đã xử lý",
            FbStatus::Dismissed => "Admin bỏ qua",
        },
        entry.version
    );
    let tone = entry.disposition.tone_tag();
    let tag_label = entry.disposition.label().to_string();
    let actor = format!("Người thực hiện: {}", entry.actor_label);
    let reason = match &entry.reason {
        Some(reason) => format!("Lý do: {reason}"),
        None => "Lý do: người thực hiện không ghi lý do.".into(),
    };
    let related = entry
        .related_decision_version
        .map(|v| format!("Phiên bản quyết định liên quan: v{v}"));
    let created = entry.created_at.clone();
    view! {
        <li class="vkp-adm-event">
            <div class="vkp-adm-event__head">
                <strong>{title}</strong>
                <span class="vkp-adm-event__time">
                    <Timestamp instant=created mode=TimeMode::Absolute />
                </span>
            </div>
            <div class="vkp-adm-event__prov">
                <QueueToneTag label=tag_label tone=tone />
                <span class="vkp-adm-event__meta">{actor}</span>
            </div>
            <p class="vkp-adm-event__line">{reason}</p>
            {related.map(|line| view! { <p class="vkp-adm-event__line">{line}</p> })}
        </li>
    }
    .into_any()
}

#[component]
pub fn FeedbackDetailPage(report_id: Id) -> impl IntoView {
    let host = AdminHost::get();
    let rid = StoredValue::new(report_id);
    let dialog_req = RwSignal::new(None::<FbDialogRequest>);

    let view_memo = Memo::new(move |_| host.fb_detail.with(|d| d.view().cloned()));
    let stale = Signal::derive(move || host.fb_detail.with(|d| d.stale()));
    let loading = Signal::derive(move || host.fb_detail.with(|d| d.loading()));
    let busy = Signal::derive(move || host.fb_in_flight.with(|g| g.busy()));

    let heading = Signal::derive(move || {
        view_memo.with(|v| {
            v.as_ref()
                .map(|r| format!("{} · {}", r.kind.short(), reason_label(r.reason)))
                .unwrap_or_else(|| "Chi tiết phản hồi".into())
        })
    });

    let action_state = move |disabled_note: Option<&'static str>| {
        Signal::derive(move || {
            if let Some(note) = disabled_note {
                ActionState::disabled(note)
            } else if stale.get() {
                ActionState::disabled("Cần Đọc lại")
            } else if busy.get() {
                ActionState::pending("Đang lưu")
            } else {
                ActionState::Enabled
            }
        })
    };

    view! {
        <section id="feedback-detail-page" class="vkp-adm-page" aria-labelledby="feedback-detail-heading">
            <div class="vkp-adm-backbar">
                <Button
                    id="fb-back"
                    variant=ButtonVariant::Text
                    leading=IconName::ArrowBack
                    on_press=move |_| host.back_to_feedback()
                >"Hộp phản hồi"</Button>
                <Button
                    id="fb-reload-detail"
                    variant=ButtonVariant::Outlined
                    leading=IconName::Refresh
                    state=Signal::derive(move || {
                        if loading.get() {
                            ActionState::pending("Đang đọc")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| host.reload_feedback(&rid.get_value())
                >"Đọc lại phản hồi"</Button>
            </div>

            <div id="feedback-detail-heading" class="vkp-adm-focus-anchor" tabindex="-1">
                <Heading level=HeadingLevel::H1>{move || heading.get()}</Heading>
            </div>

            <div id="fb-stale-notice">
                {move || stale.get().then(|| view! {
                    <InlineNotice
                        tone=Tone::Warning
                        message="Phản hồi này vừa thay đổi ở nơi khác (409). Các nút quyết định tạm khóa để tránh ghi đè mù — bấm “Đọc lại” trước khi quyết định tiếp.".to_string()
                        action=RecoveryAction {
                            intent: RecoveryIntent::Reconcile,
                            label: "Đọc lại".into(),
                        }
                        on_recover=move |_| host.reload_feedback(&rid.get_value())
                    />
                })}
            </div>

            {move || host.fb_detail.with(|d| d.error().cloned()).map(|failure| {
                view! {
                    <div id="fb-read-error">
                        <InlineNotice
                            tone=Tone::Error
                            message=failure_message(&failure)
                            action=RecoveryAction {
                                intent: RecoveryIntent::Retry,
                                label: "Thử lại".into(),
                            }
                            on_recover=move |_| host.reload_feedback(&rid.get_value())
                        />
                    </div>
                }
            })}

            {move || match view_memo.get() {
                None => {
                    if host.fb_detail.with(|d| d.error().is_some()) {
                        ().into_any()
                    } else {
                        view! {
                            <div class="vkp-adm-loading" role="status">
                                <LoadingIndicator />
                                <Text role=TypeRole::Body>"Đang tải chi tiết phản hồi…"</Text>
                            </div>
                        }
                        .into_any()
                    }
                }
                Some(report) => {
                    let report_id = report.report_id.clone();
                    let version = report.version;
                    let kind = report.kind;
                    let status = report.status;
                    let pending = status.is_pending();
                    let escalation = report.escalation().cloned();
                    let resolution = report.resolution().cloned();
                    let id_actioned = report_id.clone();
                    let id_dismissed = report_id.clone();
                    let id_sim = report_id.clone();
                    let details = report.details.clone();
                    let target = report.target_id().map(str::to_owned);
                    let revision = report.revision_id.clone();
                    let observed = report.observed_version;
                    let history = report.history.clone();
                    let created = report.created_at.clone();
                    let lane_note = if kind.is_feedback() {
                        "Phản hồi đi thẳng tới Admin (`GET /staff/feedback`); Moderator Product không đọc được."
                    } else {
                        "Báo cáo nội dung Moderator đã chuyển lên (`GET /staff/moderation/reports`)."
                    };
                    view! {
                        <Stack gap=Space::S6>
                            <div class="vkp-adm-status-row" id="fb-status">
                                <StatusBadge
                                    phase=Signal::stored(status_phase(status))
                                    label=Signal::stored(status.label().to_string())
                                />
                                <Text role=TypeRole::Caption tone=TextTone::Muted>
                                    {format!("Phiên bản đồng bộ (CAS): v{version}")}
                                </Text>
                            </div>

                            <dl id="fb-facts" class="vkp-adm-facts">
                                <dt>"Loại"</dt>
                                <dd>{kind.label()}</dd>
                                <dt>"Lý do người gửi chọn"</dt>
                                <dd>{reason_label(report.reason)}</dd>
                                <dt>"Gửi lúc"</dt>
                                <dd><Timestamp instant=created mode=TimeMode::Absolute /></dd>
                                <dt>"Người gửi"</dt>
                                <dd>
                                    <code class="vkp-adm-code">{short_id(&report.reporter_id)}</code>
                                    " (mã rút gọn; không phải tên hiển thị)"
                                </dd>
                                {target.map(|id| view! {
                                    <dt>"Đối tượng bị báo cáo"</dt>
                                    <dd><code class="vkp-adm-code">{id}</code></dd>
                                })}
                                {revision.map(|id| view! {
                                    <dt>"Phiên bản tác phẩm"</dt>
                                    <dd><code class="vkp-adm-code">{id}</code></dd>
                                })}
                                {observed.map(|v| view! {
                                    <dt>"Phiên bản đã thấy khi báo cáo"</dt>
                                    <dd>{format!("v{v}")}</dd>
                                })}
                                <dt>"Mã báo cáo"</dt>
                                <dd><code class="vkp-adm-code">{report_id.clone()}</code></dd>
                            </dl>
                            <p class="vkp-adm-help">{lane_note}</p>

                            {(!kind.is_feedback()).then(|| {
                                let reason_view = match &escalation {
                                    Some(entry) => match &entry.reason {
                                        Some(reason) => view! {
                                            <p id="fb-escalation-reason" class="vkp-adm-event__line">
                                                {reason.clone()}
                                            </p>
                                        }
                                        .into_any(),
                                        None => view! {
                                            <p id="fb-escalation-reason" class="vkp-adm-event__line">
                                                "Người chuyển lên không ghi lý do."
                                            </p>
                                        }
                                        .into_any(),
                                    },
                                    None => view! {
                                        <p id="fb-escalation-reason" class="vkp-adm-event__line">
                                            "Chưa có bản ghi chuyển lên trong lịch sử."
                                        </p>
                                    }
                                    .into_any(),
                                };
                                let who = escalation.as_ref().map(|entry| {
                                    let at = entry.created_at.clone();
                                    view! {
                                        <p class="vkp-adm-event__meta">
                                            {format!("{} · ", entry.actor_label)}
                                            <Timestamp instant=at mode=TimeMode::Absolute />
                                        </p>
                                    }
                                });
                                view! {
                                    <section id="fb-escalation" aria-labelledby="fb-escalation-title">
                                        <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                                            <Stack gap=Space::S3>
                                                <Heading level=HeadingLevel::H2 role=TypeRole::Title id="fb-escalation-title">
                                                    "Lý do chuyển lên Admin"
                                                </Heading>
                                                {reason_view}
                                                {who}
                                            </Stack>
                                        </Surface>
                                    </section>
                                }
                            })}

                            <section id="fb-details" aria-labelledby="fb-details-title">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                                    <Stack gap=Space::S3>
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Title id="fb-details-title">
                                            "Lời người gửi"
                                        </Heading>
                                        <p class="vkp-adm-help">
                                            "Chỉ Staff Admin đọc được. Danh sách không chứa nội dung này."
                                        </p>
                                        {match details {
                                            Some(text) => view! {
                                                <pre id="fb-details-text" class="vkp-adm-snapshot__body">{text}</pre>
                                            }
                                            .into_any(),
                                            None => view! {
                                                <p id="fb-details-text" class="vkp-adm-event__line">
                                                    "Người gửi không viết thêm chi tiết."
                                                </p>
                                            }
                                            .into_any(),
                                        }}
                                    </Stack>
                                </Surface>
                            </section>

                            <section id="fb-actions" aria-labelledby="fb-actions-title">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                                    <Stack gap=Space::S4>
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Title id="fb-actions-title">
                                            "Cách xử lý"
                                        </Heading>
                                        <div id="fb-outcome" class="vkp-adm-focus-anchor" tabindex="-1">
                                            <ModCardNoticeView
                                                id="fb-notice"
                                                notice=host.fb_notice
                                                on_reconcile=Callback::new(move |_| {
                                                    host.fb_notice.set(None);
                                                    host.reload_feedback(&rid.get_value());
                                                })
                                            />
                                        </div>
                                        {if pending {
                                            let id_a = id_actioned.clone();
                                            let id_d = id_dismissed.clone();
                                            let id_s = id_sim.clone();
                                            view! {
                                                <Text role=TypeRole::Body tone=TextTone::Muted>
                                                    {if kind.is_feedback() {
                                                        "Ghi đã xử lý khi bạn đã phản hồi hoặc sửa xong; bỏ qua khi không cần làm gì. Cả hai đều cần lý do ngắn, được lưu vào lịch sử."
                                                    } else {
                                                        "Ghi đã xử lý cần phiên bản quyết định bạn đã ghi ở Kiểm duyệt & AI cho đối tượng này; bỏ qua chỉ cần lý do. Lý do được lưu vào lịch sử."
                                                    }}
                                                </Text>
                                                <div class="vkp-adm-actions">
                                                    <Button
                                                        id="fb-action-actioned"
                                                        variant=ButtonVariant::Filled
                                                        has_popup="dialog"
                                                        state=action_state(None)
                                                        on_press=move |_| {
                                                            dialog_req.set(Some(FbDialogRequest {
                                                                report_id: id_a.clone(),
                                                                expected_version: version,
                                                                disposition: FbDisposition::Actioned,
                                                                kind,
                                                            }));
                                                        }
                                                    >"Ghi đã xử lý"</Button>
                                                    <Button
                                                        id="fb-action-dismissed"
                                                        variant=ButtonVariant::Outlined
                                                        has_popup="dialog"
                                                        state=action_state(None)
                                                        on_press=move |_| {
                                                            dialog_req.set(Some(FbDialogRequest {
                                                                report_id: id_d.clone(),
                                                                expected_version: version,
                                                                disposition: FbDisposition::Dismissed,
                                                                kind,
                                                            }));
                                                        }
                                                    >"Bỏ qua"</Button>
                                                </div>
                                                <div class="vkp-adm-sim">
                                                    <p class="vkp-adm-sim__title">"Công cụ thử của Preview"</p>
                                                    <Button
                                                        id="fb-sim-other"
                                                        variant=ButtonVariant::Outlined
                                                        state=Signal::derive(move || {
                                                            if busy.get() {
                                                                ActionState::disabled("Đang bận")
                                                            } else {
                                                                ActionState::Enabled
                                                            }
                                                        })
                                                        on_press=move |_| host.simulate_other_admin(&id_s)
                                                    >"[Mẫu] Giả lập Admin khác vừa xử lý (409)"</Button>
                                                </div>
                                            }
                                            .into_any()
                                        } else {
                                            let (outcome, actor, when, reason, related) = match &resolution {
                                                Some(entry) => (
                                                    entry.disposition.label().to_string(),
                                                    entry.actor_label.clone(),
                                                    Some(entry.created_at.clone()),
                                                    entry
                                                        .reason
                                                        .clone()
                                                        .unwrap_or_else(|| "Không ghi lý do.".into()),
                                                    entry.related_decision_version,
                                                ),
                                                None => (
                                                    status.label().to_string(),
                                                    "—".into(),
                                                    None,
                                                    "—".into(),
                                                    None,
                                                ),
                                            };
                                            view! {
                                                <InlineNotice
                                                    tone=Tone::Info
                                                    message="Phản hồi này đã đóng. Không còn thao tác quyết định; dùng “Đọc lại” nếu nghi trạng thái đã đổi."
                                                />
                                                <dl id="fb-resolution" class="vkp-adm-facts">
                                                    <dt>"Kết quả"</dt>
                                                    <dd>{outcome}</dd>
                                                    <dt>"Người xử lý"</dt>
                                                    <dd>{actor}</dd>
                                                    {when.map(|at| view! {
                                                        <dt>"Lúc"</dt>
                                                        <dd><Timestamp instant=at mode=TimeMode::Absolute /></dd>
                                                    })}
                                                    <dt>"Lý do"</dt>
                                                    <dd>{reason}</dd>
                                                    {related.map(|v| view! {
                                                        <dt>"Phiên bản quyết định liên quan"</dt>
                                                        <dd>{format!("v{v}")}</dd>
                                                    })}
                                                </dl>
                                            }
                                            .into_any()
                                        }}
                                    </Stack>
                                </Surface>
                            </section>

                            <section id="fb-history" aria-labelledby="fb-history-title">
                                <Heading level=HeadingLevel::H2 role=TypeRole::Title id="fb-history-title">
                                    "Lịch sử xử lý"
                                </Heading>
                                {if history.is_empty() {
                                    view! {
                                        <p id="fb-history-empty" class="vkp-adm-help">
                                            "Chưa có bước xử lý nào. Phản hồi tài khoản mới gửi chưa qua tay ai."
                                        </p>
                                    }
                                    .into_any()
                                } else {
                                    view! {
                                        <ul id="fb-history-list" class="vkp-adm-event-list">
                                            {history.iter().map(history_row).collect_view()}
                                        </ul>
                                    }
                                    .into_any()
                                }}
                            </section>
                        </Stack>
                    }
                    .into_any()
                }
            }}

            <FbResolveDialog request=dialog_req />
        </section>
    }
}

#[component]
fn FbResolveDialog(request: RwSignal<Option<FbDialogRequest>>) -> impl IntoView {
    let host = AdminHost::get();
    let reason = RwSignal::new(String::new());
    let related = RwSignal::new(String::new());
    let reason_err = RwSignal::new(None::<String>);
    let related_err = RwSignal::new(None::<String>);
    let form_err = RwSignal::new(None::<String>);

    // Reset inputs cleanly whenever a new dialog opens.
    Effect::new(move |prev_open: Option<bool>| {
        let open = request.with(Option::is_some);
        if open && prev_open != Some(true) {
            reason.set(String::new());
            related.set(String::new());
            reason_err.set(None);
            related_err.set(None);
            form_err.set(None);
        }
        open
    });

    let busy = Signal::derive(move || host.fb_in_flight.with(|g| g.busy()));
    let needs_related = Signal::derive(move || {
        request.with(|r| {
            r.as_ref()
                .is_some_and(|d| d.disposition == FbDisposition::Actioned && !d.kind.is_feedback())
        })
    });
    let dismissing = Signal::derive(move || {
        request.with(|r| {
            r.as_ref()
                .is_some_and(|d| d.disposition == FbDisposition::Dismissed)
        })
    });
    let title = Signal::derive(move || {
        if dismissing.get() {
            "Bỏ qua phản hồi".to_string()
        } else {
            "Ghi đã xử lý".to_string()
        }
    });
    let context = Signal::derive(move || {
        request
            .with(|r| {
                r.as_ref().map(|d| {
                    format!(
                        "Gửi quyết định cho phản hồi {} ở phiên bản kỳ vọng v{}. Nếu người khác đã xử lý trước, máy chủ trả 409 và không ghi gì.",
                        short_id(&d.report_id),
                        d.expected_version
                    )
                })
            })
            .unwrap_or_default()
    });
    let rule = Signal::derive(move || {
        let len = reason.with(|s| s.trim().chars().count());
        format!("Bắt buộc · một dòng, tối đa {MAX_REASON} ký tự (hiện có {len}/{MAX_REASON}).")
    });
    let submit_state = Signal::derive(move || {
        if busy.get() {
            ActionState::pending("Đang lưu")
        } else {
            ActionState::Enabled
        }
    });

    let close = move || {
        let _ = reason_err.try_set(None);
        let _ = related_err.try_set(None);
        let _ = form_err.try_set(None);
        let _ = request.try_set(None);
    };

    let on_confirm = move |_| {
        let Some(req) = request.get_untracked() else {
            return;
        };
        let mut invalid = false;
        if let Some(message) = reason_error(&reason.get_untracked()) {
            reason_err.set(Some(message.into()));
            invalid = true;
        }
        let mut related_version_value = None;
        if needs_related.get_untracked() {
            match related_version(&related.get_untracked()) {
                Ok(v) => related_version_value = Some(v),
                Err(message) => {
                    related_err.set(Some(message.into()));
                    invalid = true;
                }
            }
        }
        if invalid {
            return;
        }
        form_err.set(None);
        let settled = Callback::new(move |outcome: FbOutcome| match outcome {
            FbOutcome::Inline(message) => {
                let _ = form_err.try_set(Some(message));
            }
            FbOutcome::Resolved | FbOutcome::Closed => {
                close();
                schedule_focus(FocusTarget::Element("fb-outcome"));
            }
        });
        host.resolve_feedback(FbResolve {
            report_id: req.report_id,
            expected_version: req.expected_version,
            disposition: req.disposition,
            reason: reason.get_untracked().trim().to_owned(),
            related_decision_version: related_version_value,
            on_settled: settled,
        });
    };

    view! {
        <Dialog
            id="fb-resolve-dialog"
            open=Signal::derive(move || request.with(Option::is_some))
            role=DialogRole::AlertDialog
            title=title
            context=context
            dismiss=DismissPolicy::EscapeOnly
            block_dismiss=busy
            on_dismiss=move |_: DismissReason| close()
            actions=move || view! {
                <Button
                    id="fb-resolve-cancel"
                    variant=ButtonVariant::Text
                    state=Signal::derive(move || {
                        if busy.get() {
                            ActionState::disabled("Đang gửi")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| close()
                >"Hủy"</Button>
                <Button
                    id="fb-resolve-confirm"
                    variant=ButtonVariant::Filled
                    state=submit_state
                    on_press=on_confirm
                >"Xác nhận"</Button>
            }
        >
            <Stack gap=Space::S4>
                {move || form_err.get().map(|message| view! {
                    <div id="fb-resolve-error">
                        <InlineNotice tone=Tone::Error message=message />
                    </div>
                })}
                <p id="fb-resolve-rule" class="vkp-adm-help">{move || rule.get()}</p>
                <TextField
                    id="fb-resolve-reason"
                    label="Lý do"
                    value=reason
                    required=true
                    help="Lý do được lưu vào lịch sử xử lý của phản hồi này."
                    error=reason_err
                    on_input=move |input: TextInput| {
                        reason.set(input.value);
                        if reason_err.get_untracked().is_some() {
                            reason_err.set(None);
                        }
                    }
                />
                <Show when=move || needs_related.get()>
                    <TextField
                        id="fb-resolve-related"
                        label="Phiên bản quyết định liên quan"
                        value=related
                        required=true
                        max_length=9
                        help="Số `decision_version` bạn đã ghi ở Kiểm duyệt & AI cho đối tượng này. [Mẫu] Fixture đối chiếu với các phiên bản đã ghi; sai phiên bản trả 409 `report_decision_mismatch`."
                        error=related_err
                        on_input=move |input: TextInput| {
                            related.set(input.value);
                            if related_err.get_untracked().is_some() {
                                related_err.set(None);
                            }
                        }
                    />
                </Show>
                <Show when=move || busy.get() && host.held.with(|q| !q.is_empty())>
                    <div class="vkp-adm-fixture__inline" role="status">
                        <Text role=TypeRole::Caption tone=TextTone::Muted>
                            "Preview đang giữ phản hồi khi đang gửi."
                        </Text>
                        <Button
                            id="fb-dialog-release-held"
                            variant=ButtonVariant::Tonal
                            on_press=move |_| host.release_held(false)
                        >"Phát phản hồi"</Button>
                    </div>
                </Show>
            </Stack>
        </Dialog>
    }
}
