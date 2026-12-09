//! `/phan-hoi/tai-khoan/:report_id` and `/phan-hoi/bao-cao/:report_id`: one report read from
//! its own lane, its history, the Moderator's escalation reason and the Admin resolution.
//!
//! The App owns the outcome: `report_version_stale`/`report_closed` refresh the record,
//! `report_decision_mismatch` keeps the dialog open to pick another decision, a lost answer is
//! read back from the record, and a `404` removes what this session may no longer read.

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonVariant, ChoiceOption, Dialog, DialogRole, DismissPolicy,
    DismissReason, FieldVariant, Heading, HeadingLevel, IconName, InlineNotice, LoadingIndicator,
    Radius, RecoveryAction, RecoveryIntent, Select, SelectVariant, Space, Stack, Surface,
    SurfaceTone, Text, TextField, TextInput, TextTone, Tone, TypeRole,
};

use super::FeedbackStore;
use super::state::{
    DecisionCandidate, Reconciled, closing_event, decision_candidates, disposition_label,
    escalation, is_open, kind_label, needs_related_decision, parse_related, reason_label,
    reconcile, reported_by_viewer, status_kind, status_label,
};
use crate::api::{
    self, Failure, ReportLane, ResolveStaffReport, StaffReportDetail, StaffReportDisposition,
};
use crate::members::browser_back;
use crate::moderation::shared::{ActionNotice, ActionNoticeView};
use crate::moderation::state::{InFlightGuard, MAX_DECISION_REASON, decision_reason_error};

fn lane_from_segment(segment: &str) -> Option<ReportLane> {
    match segment {
        "tai-khoan" => Some(ReportLane::Feedback),
        "bao-cao" => Some(ReportLane::Escalated),
        _ => None,
    }
}

fn focus_element(id: &'static str) {
    #[cfg(target_arch = "wasm32")]
    request_animation_frame(move || {
        use wasm_bindgen::JsCast;
        if let Some(el) = document()
            .get_element_by_id(id)
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = el.focus();
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}

/// Candidate decisions for an escalated content report, read from the object's history.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Candidates {
    Idle,
    Loading,
    Ready(Vec<DecisionCandidate>),
    Failed(String),
}

#[component]
pub fn ReportDetailPage() -> impl IntoView {
    let params = use_params_map();
    let lane =
        Memo::new(move |_| params.with(|p| lane_from_segment(&p.get("lane").unwrap_or_default())));
    move || match lane.get() {
        Some(lane) => view! { <ReportDetail lane /> }.into_any(),
        None => view! { <crate::pages::NotFound /> }.into_any(),
    }
}

#[component]
fn ReportDetail(lane: ReportLane) -> impl IntoView {
    let store = FeedbackStore::get();
    let session = store.session;
    let navigate = StoredValue::new_local(use_navigate());
    let params = use_params_map();
    let report_id = Memo::new(move |_| params.with(|p| p.get("report_id").unwrap_or_default()));

    let detail = RwSignal::new(None::<StaffReportDetail>);
    let loading = RwSignal::new(false);
    let load_error = RwSignal::new(None::<String>);
    let stale = RwSignal::new(false);
    let notice = RwSignal::new(None::<ActionNotice>);
    let in_flight = RwSignal::new(InFlightGuard::default());
    let candidates = RwSignal::new(Candidates::Idle);
    // A read is applied only if it is still the latest one for this page (ABA-safe).
    let read_seq = StoredValue::new(0_u64);
    let candidate_seq = StoredValue::new(0_u64);
    // The command whose answer was lost, kept only until the next read settles it.
    let unsettled = StoredValue::new(None::<ResolveStaffReport>);

    let dialog = RwSignal::new(None::<StaffReportDisposition>);
    let reason = RwSignal::new(String::new());
    let reason_err = RwSignal::new(None::<String>);
    let related = RwSignal::new(String::new());
    let related_err = RwSignal::new(None::<String>);
    let dialog_err = RwSignal::new(None::<String>);

    let load_candidates = move |report: api::StaffReportSummary| {
        if lane != ReportLane::Escalated || !is_open(&report.status) {
            candidates.set(Candidates::Idle);
            return;
        }
        let Some(scope) = session.scope() else {
            return;
        };
        let seq = candidate_seq.get_value() + 1;
        candidate_seq.set_value(seq);
        candidates.set(Candidates::Loading);
        leptos::task::spawn_local(async move {
            let reply = match (&report.comment_id, &report.work_id) {
                (Some(comment), _) => api::get_comment_history(comment).await,
                (None, Some(work)) => api::get_work_history(work).await,
                (None, None) => {
                    candidates.set(Candidates::Ready(Vec::new()));
                    return;
                }
            };
            if candidates.is_disposed()
                || session.scope().as_ref() != Some(&scope)
                || candidate_seq.get_value() != seq
            {
                return;
            }
            match reply {
                Ok(history) => {
                    candidates.set(Candidates::Ready(decision_candidates(&report, &history)));
                }
                Err(err) if err.ends_session() => session.refused(&err),
                Err(err) => candidates.set(Candidates::Failed(err.message())),
            }
        });
    };

    let forget = move |id: &str| {
        detail.set(None);
        candidates.set(Candidates::Idle);
        dialog.set(None);
        unsettled.set_value(None);
        stale.set(false);
        notice.set(None);
        store.evict(lane, id);
        load_error.set(Some(
            "Hồ sơ này không còn đọc được trong phiên này: đã bị gỡ, nằm ngoài quyền hiện tại hoặc bạn phải tự né.".into(),
        ));
    };

    let load = move |id: String, clear_notice: bool| {
        if id.is_empty() {
            return;
        }
        let Some(scope) = session.scope() else {
            return;
        };
        let seq = read_seq.get_value() + 1;
        read_seq.set_value(seq);
        loading.set(true);
        load_error.set(None);
        if clear_notice {
            notice.set(None);
        }
        leptos::task::spawn_local(async move {
            let reply = api::get_staff_report(lane, &id).await;
            if loading.is_disposed()
                || session.scope().as_ref() != Some(&scope)
                || read_seq.get_value() != seq
            {
                return;
            }
            loading.set(false);
            match reply {
                Ok(d) => {
                    if let Some(command) = unsettled.get_value() {
                        unsettled.set_value(None);
                        let viewer = session.principal();
                        let (tone, message) = match reconcile(&d, &command, viewer.as_deref()) {
                            Reconciled::Ours => (
                                Tone::Success,
                                format!(
                                    "Đối chiếu xong: kết luận của bạn đã được ghi ({}, hồ sơ v{}).",
                                    status_label(&d.report.status),
                                    d.report.version
                                ),
                            ),
                            Reconciled::Other => (
                                Tone::Info,
                                "Đối chiếu xong: hồ sơ đã thay đổi bởi một kết luận khác. Xem lịch sử bên dưới.".into(),
                            ),
                            Reconciled::NotWritten => (
                                Tone::Info,
                                "Đối chiếu xong: kết luận trước chưa được ghi. Bạn có thể ghi lại.".into(),
                            ),
                        };
                        notice.set(Some(ActionNotice {
                            tone,
                            message,
                            reconcile: false,
                        }));
                    }
                    store.replace(lane, &d.report);
                    load_candidates(d.report.clone());
                    detail.set(Some(d));
                    stale.set(false);
                }
                Err(err) if err.ends_session() => session.refused(&err),
                Err(Failure::NotFound) => forget(&id),
                Err(err) => {
                    if detail.with_untracked(Option::is_none) {
                        load_error.set(Some(err.message()));
                    } else {
                        notice.set(Some(ActionNotice {
                            tone: Tone::Error,
                            message: err.message(),
                            reconcile: true,
                        }));
                    }
                }
            }
        });
    };

    Effect::new(move |_| {
        let id = report_id.get();
        detail.set(None);
        stale.set(false);
        notice.set(None);
        load_error.set(None);
        dialog.set(None);
        unsettled.set_value(None);
        candidates.set(Candidates::Idle);
        in_flight.update(InFlightGuard::clear);
        load(id, true);
    });

    let reload = move || load(report_id.get_untracked(), false);

    let go_back = move || {
        if !browser_back() {
            navigate.with_value(|nav| nav("/phan-hoi", Default::default()));
        }
    };

    let open_dialog = move |disposition: StaffReportDisposition| {
        if stale.get_untracked() || in_flight.with_untracked(InFlightGuard::busy) {
            return;
        }
        reason.set(String::new());
        reason_err.set(None);
        related_err.set(None);
        dialog_err.set(None);
        let first = candidates.with_untracked(|c| match c {
            Candidates::Ready(list) => list.first().map(|c| c.version.to_string()),
            _ => None,
        });
        related.set(first.unwrap_or_default());
        dialog.set(Some(disposition));
    };

    let close_dialog = move || {
        if !in_flight.with_untracked(InFlightGuard::busy) {
            dialog.set(None);
        }
    };

    let submit = move || {
        let Some(disposition) = dialog.get_untracked() else {
            return;
        };
        let Some(current) = detail.get_untracked() else {
            return;
        };
        let raw_reason = reason.get_untracked();
        if let Some(msg) = decision_reason_error(&raw_reason) {
            reason_err.set(Some(msg.into()));
            return;
        }
        let related_decision_version = if needs_related_decision(lane, disposition) {
            match parse_related(&related.get_untracked()) {
                Ok(version) => Some(version),
                Err(msg) => {
                    related_err.set(Some(msg.into()));
                    return;
                }
            }
        } else {
            None
        };
        let Some(scope) = session.scope() else {
            return;
        };
        let id = current.report.report_id.clone();
        let mut ticket = None;
        in_flight.update(|g| ticket = g.begin(&id));
        let Some(ticket) = ticket else { return };
        dialog_err.set(None);
        let command = ResolveStaffReport {
            expected_version: current.report.version,
            disposition,
            reason: raw_reason.trim().to_owned(),
            related_decision_version,
        };
        leptos::task::spawn_local(async move {
            let reply = api::resolve_staff_report(lane, &id, &command).await;
            if in_flight.is_disposed() || session.scope().as_ref() != Some(&scope) {
                return;
            }
            in_flight.update(|g| {
                g.finish(&ticket);
            });
            match reply {
                Ok(resolution) => {
                    dialog.set(None);
                    store.patch(lane, &id, &resolution.status, resolution.version);
                    detail.update(|d| {
                        if let Some(d) = d {
                            d.report.status = resolution.status.clone();
                            d.report.version = resolution.version;
                        }
                    });
                    candidates.set(Candidates::Idle);
                    notice.set(Some(ActionNotice {
                        tone: Tone::Success,
                        message: format!(
                            "Đã ghi kết luận: {} (hồ sơ v{}).",
                            status_label(&resolution.status),
                            resolution.version
                        ),
                        reconcile: false,
                    }));
                    focus_element("fb-outcome");
                    load(id, false);
                }
                Err(err) if err.ends_session() => {
                    dialog.set(None);
                    session.refused(&err);
                }
                Err(err @ (Failure::ReportDecisionMismatch | Failure::Invalid)) => {
                    dialog_err.set(Some(err.message()));
                    if err == Failure::ReportDecisionMismatch {
                        load_candidates(current.report.clone());
                    }
                }
                Err(Failure::NotFound) => forget(&id),
                Err(err) if err.write_outcome_uncertain() => {
                    dialog.set(None);
                    stale.set(true);
                    unsettled.set_value(Some(command));
                    notice.set(Some(ActionNotice {
                        tone: Tone::Warning,
                        message: "Chưa rõ kết luận đã được ghi hay chưa. Bấm “Đọc lại” để đối chiếu với hồ sơ trên máy chủ trước khi làm gì tiếp.".into(),
                        reconcile: true,
                    }));
                    focus_element("fb-outcome");
                }
                Err(err @ (Failure::Conflict | Failure::ReportClosed)) => {
                    dialog.set(None);
                    stale.set(true);
                    notice.set(Some(ActionNotice {
                        tone: Tone::Warning,
                        message: format!(
                            "{} Hồ sơ đang được đọc lại; kết luận của bạn chưa được ghi.",
                            err.message()
                        ),
                        reconcile: false,
                    }));
                    focus_element("fb-outcome");
                    load(id, false);
                }
                Err(err) => {
                    dialog.set(None);
                    notice.set(Some(ActionNotice {
                        tone: Tone::Error,
                        message: err.message(),
                        reconcile: false,
                    }));
                    focus_element("fb-outcome");
                }
            }
        });
    };

    let busy = Signal::derive(move || in_flight.with(InFlightGuard::busy));
    let action_state = Signal::derive(move || {
        if busy.get() {
            ActionState::pending("Đang ghi")
        } else if stale.get() {
            ActionState::disabled("Đang đọc lại hồ sơ sau khi dữ liệu vừa đổi")
        } else {
            ActionState::Enabled
        }
    });

    let back_label = "Hộp phản hồi";
    view! {
        <section id="feedback-detail-page" class="vk-admin-page" aria-labelledby="admin-page-title" data-fb-lane=match lane {
            ReportLane::Feedback => "feedback",
            ReportLane::Escalated => "escalated",
        }>
            <div class="vk-admin-backbar">
                <Button
                    id="fb-back"
                    variant=ButtonVariant::Text
                    leading=IconName::ArrowBack
                    on_press=move |_| go_back()
                >{back_label}</Button>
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
                    on_press=move |_| reload()
                >"Đọc lại phản hồi"</Button>
            </div>

            {move || (loading.get() && detail.with(Option::is_none) && load_error.with(Option::is_none)).then(|| view! {
                <div class="vk-admin-loading" role="status">
                    <LoadingIndicator />
                    <Text role=TypeRole::Body>"Đang tải hồ sơ…"</Text>
                </div>
            })}

            {move || load_error.get().map(|message| view! {
                <div id="fb-read-error">
                    <Stack gap=Space::S3>
                        <div id="feedback-detail-heading" class="vk-admin-focus-anchor" tabindex="-1">
                            <Heading level=HeadingLevel::H1 id="admin-page-title">"Không đọc được hồ sơ"</Heading>
                        </div>
                        <InlineNotice tone=Tone::Error message />
                        <div class="vk-admin-actions">
                            <Button id="fb-read-retry" variant=ButtonVariant::Outlined leading=IconName::Refresh
                                on_press=move |_| reload()>"Thử lại"</Button>
                            <Button variant=ButtonVariant::Text leading=IconName::ArrowBack
                                on_press=move |_| go_back()>"Về hộp phản hồi"</Button>
                        </div>
                    </Stack>
                </div>
            })}

            {move || detail.get().map(|d| {
                let report = d.report.clone();
                let viewer = session.principal();
                let recused = reported_by_viewer(&d, viewer.as_deref());
                let open = is_open(&report.status);
                let escalated = escalation(&d).cloned();
                let closing = closing_event(&d).cloned();
                let history = d.staff.history.clone();
                let details = d.staff.details.clone();
                let reporter = d.staff.reporter_id.clone();
                let work_href = report.work_id.as_ref().map(|w| format!("/kiem-duyet/tac-pham/{w}"));
                let comment_href = report.comment_id.as_ref().map(|c| format!("/kiem-duyet/nhan-xet/{c}"));
                let title = format!("{} · {}", kind_label(&report.kind), reason_label(&report.reason));
                view! {
                    <Stack gap=Space::S6>
                        <header class="vk-admin-page__header">
                            <div id="feedback-detail-heading" class="vk-admin-focus-anchor" tabindex="-1">
                                <Heading level=HeadingLevel::H1 id="admin-page-title">{title}</Heading>
                            </div>
                            <div class="vk-admin-row__badges" id="fb-status" data-fb-status=report.status.clone()>
                                <span class="vk-admin-pill" data-kind=status_kind(&report.status)>{status_label(&report.status)}</span>
                                <span class="vk-admin-pill" data-kind="neutral">{format!("hồ sơ v{}", report.version)}</span>
                            </div>
                        </header>

                        <div id="fb-stale-notice">
                            {move || stale.get().then(|| view! {
                                <InlineNotice
                                    tone=Tone::Warning
                                    message="Hồ sơ vừa thay đổi (409). Nút kết luận tạm khóa cho tới khi đọc lại xong."
                                    action=RecoveryAction { intent: RecoveryIntent::Reconcile, label: "Đọc lại".into() }
                                    on_recover=move |_| reload()
                                />
                            })}
                        </div>

                        <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Dữ kiện hồ sơ">
                            <dl id="fb-facts" class="vk-admin-facts">
                                <dt>"Loại"</dt>
                                <dd>{kind_label(&report.kind)}</dd>
                                <dt>"Lý do người gửi chọn"</dt>
                                <dd>{reason_label(&report.reason)}</dd>
                                <dt>"Gửi lúc"</dt>
                                <dd><Timestamp instant=report.created_at.clone() mode=TimeMode::Absolute /></dd>
                                <dt>"Người gửi"</dt>
                                <dd class="vk-admin-code" id="fb-reporter">{reporter}</dd>
                                {work_href.map(|href| view! {
                                    <dt>"Tác phẩm"</dt>
                                    <dd><a id="fb-goto-work" class="vk-admin-code" href=href>{report.work_id.clone()}</a></dd>
                                })}
                                {report.revision_id.clone().map(|rev| view! {
                                    <dt>"Revision"</dt>
                                    <dd class="vk-admin-code">{rev}</dd>
                                })}
                                {comment_href.map(|href| view! {
                                    <dt>"Nhận xét"</dt>
                                    <dd><a id="fb-goto-comment" class="vk-admin-code" href=href>{report.comment_id.clone()}</a></dd>
                                })}
                                {report.observed_version.map(|v| view! {
                                    <dt>"Phiên bản người gửi đã thấy"</dt>
                                    <dd>{format!("v{v}")}</dd>
                                })}
                                <dt>"Mã hồ sơ"</dt>
                                <dd class="vk-admin-code">{report.report_id.clone()}</dd>
                            </dl>
                        </Surface>

                        {(lane == ReportLane::Escalated).then(|| view! {
                            <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Lý do chuyển lên Admin">
                                <section id="fb-escalation" aria-labelledby="fb-escalation-title">
                                    <Stack gap=Space::S2>
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Title id="fb-escalation-title">"Lý do chuyển lên Admin"</Heading>
                                        {match escalated {
                                            Some(event) => view! {
                                                <Text role=TypeRole::Body>
                                                    {if event.reason.trim().is_empty() { "Người chuyển lên không ghi lý do.".to_string() } else { event.reason.clone() }}
                                                </Text>
                                                <p class="vk-admin-summary">
                                                    <span class="vk-admin-code">{format!("actor={}", event.actor_id)}</span>
                                                    {event.moderator_grant_id.clone().map(|g| view! { " · " <span class="vk-admin-code">{format!("grant={g}")}</span> })}
                                                    " · "
                                                    <Timestamp instant=event.created_at.clone() mode=TimeMode::Absolute />
                                                </p>
                                            }.into_any(),
                                            None => view! {
                                                <Text role=TypeRole::Body tone=TextTone::Muted>"Lịch sử không có bước chuyển lên."</Text>
                                            }.into_any(),
                                        }}
                                    </Stack>
                                </section>
                            </Surface>
                        })}

                        <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Lời người gửi">
                            <section id="fb-details" aria-labelledby="fb-details-title">
                                <Stack gap=Space::S2>
                                    <Heading level=HeadingLevel::H2 role=TypeRole::Title id="fb-details-title">"Lời người gửi"</Heading>
                                    {match details.filter(|t| !t.trim().is_empty()) {
                                        Some(text) => view! { <pre id="fb-details-body" class="vk-admin-pre">{text}</pre> }.into_any(),
                                        None => view! { <Text role=TypeRole::Body tone=TextTone::Muted>"Người gửi không viết thêm chi tiết."</Text> }.into_any(),
                                    }}
                                </Stack>
                            </section>
                        </Surface>

                        <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Cách xử lý">
                            <section id="fb-actions" aria-labelledby="fb-actions-title">
                                <Stack gap=Space::S4>
                                    <Heading level=HeadingLevel::H2 role=TypeRole::Title id="fb-actions-title">"Cách xử lý"</Heading>
                                    <div id="fb-outcome" class="vk-admin-focus-anchor" tabindex="-1" role="status" aria-live="polite">
                                        <ActionNoticeView id="fb-notice" notice=notice on_reconcile=Callback::new(move |_| reload()) />
                                    </div>
                                    {if recused {
                                        view! {
                                            <div id="fb-recused">
                                                <InlineNotice tone=Tone::Info message="Bạn là người gửi hồ sơ này nên không thể tự kết luận (tự né). Một Admin khác cần xử lý." />
                                            </div>
                                        }.into_any()
                                    } else if open {
                                        view! {
                                            <Stack gap=Space::S3>
                                                {(lane == ReportLane::Escalated).then(|| view! {
                                                    <div id="fb-related-hint">
                                                        <Text role=TypeRole::Caption tone=TextTone::Muted>
                                                            "“Ghi đã xử lý” cần gắn một quyết định đã ghi ở Kiểm duyệt & AI trên đúng đối tượng, sau phiên bản người gửi đã thấy: rút bản công khai của revision (tác phẩm) hoặc ẩn/gỡ nhận xét. Chưa có quyết định thì mở đối tượng ở trên để hậu kiểm trước."
                                                        </Text>
                                                        {move || match candidates.get() {
                                                            Candidates::Loading => view! { <p class="vk-admin-summary" id="fb-candidates">"Đang đọc quyết định trên đối tượng…"</p> }.into_any(),
                                                            Candidates::Ready(list) if list.is_empty() => view! { <p class="vk-admin-summary" id="fb-candidates" data-count="0">"Chưa thấy quyết định gỡ/ẩn nào phù hợp trong lịch sử đối tượng."</p> }.into_any(),
                                                            Candidates::Ready(list) => view! {
                                                                <p class="vk-admin-summary" id="fb-candidates" data-count=list.len().to_string()>
                                                                    {format!("Quyết định có thể gắn: {}", list.iter().map(|c| format!("v{}", c.version)).collect::<Vec<_>>().join(", "))}
                                                                </p>
                                                            }.into_any(),
                                                            Candidates::Failed(message) => view! { <p class="vk-admin-summary" id="fb-candidates">{format!("Chưa đọc được lịch sử đối tượng: {message} Bạn vẫn có thể nhập phiên bản quyết định.")}</p> }.into_any(),
                                                            Candidates::Idle => ().into_any(),
                                                        }}
                                                    </div>
                                                })}
                                                <div class="vk-admin-actions">
                                                    <Button
                                                        id="fb-action-actioned"
                                                        variant=ButtonVariant::Filled
                                                        has_popup="dialog"
                                                        state=action_state
                                                        on_press=move |_| open_dialog(StaffReportDisposition::Actioned)
                                                    >"Ghi đã xử lý"</Button>
                                                    <Button
                                                        id="fb-action-dismissed"
                                                        variant=ButtonVariant::Outlined
                                                        has_popup="dialog"
                                                        state=action_state
                                                        on_press=move |_| open_dialog(StaffReportDisposition::Dismissed)
                                                    >"Bỏ qua"</Button>
                                                </div>
                                            </Stack>
                                        }.into_any()
                                    } else {
                                        view! {
                                            <div id="fb-resolution">
                                                <InlineNotice tone=Tone::Info message=format!("Hồ sơ đã đóng: {}.", status_label(&report.status)) />
                                                {closing.map(|event| view! {
                                                    <dl class="vk-admin-facts">
                                                        <dt>"Kết luận"</dt>
                                                        <dd>{disposition_label(&event.disposition)}</dd>
                                                        <dt>"Người xử lý"</dt>
                                                        <dd class="vk-admin-code">{event.actor_id.clone()}</dd>
                                                        <dt>"Lúc"</dt>
                                                        <dd><Timestamp instant=event.created_at.clone() mode=TimeMode::Absolute /></dd>
                                                        <dt>"Lý do"</dt>
                                                        <dd>{event.reason.clone()}</dd>
                                                        {event.related_decision_version.map(|v| view! {
                                                            <dt>"Quyết định liên quan"</dt>
                                                            <dd>{format!("v{v}")}</dd>
                                                        })}
                                                    </dl>
                                                })}
                                            </div>
                                        }.into_any()
                                    }}
                                </Stack>
                            </section>
                        </Surface>

                        <section id="fb-history" aria-labelledby="fb-history-title">
                            <Stack gap=Space::S3>
                                <Heading level=HeadingLevel::H2 role=TypeRole::Title id="fb-history-title">"Lịch sử xử lý"</Heading>
                                {if history.is_empty() {
                                    view! { <p id="fb-history-empty" class="vk-admin-summary">"Chưa có bước xử lý nào được ghi."</p> }.into_any()
                                } else {
                                    view! {
                                        <ol id="fb-history-list" class="vk-admin-list">
                                            {history.into_iter().map(|event| view! {
                                                <li class="vk-admin-event" data-fb-event=event.version.to_string() data-fb-disposition=event.disposition.clone()>
                                                    <div class="vk-admin-event__head">
                                                        <strong>{format!("v{} · {}", event.version, disposition_label(&event.disposition))}</strong>
                                                        <span class="vk-admin-event__time">
                                                            <Timestamp instant=event.created_at.clone() mode=TimeMode::Absolute />
                                                        </span>
                                                    </div>
                                                    <div class="vk-admin-event__prov">
                                                        <span class="vk-admin-code vk-admin-event__meta">{format!("actor={}", event.actor_id)}</span>
                                                        {event.moderator_grant_id.clone().map(|g| view! {
                                                            <span class="vk-admin-code vk-admin-event__meta">{format!("grant={g}")}</span>
                                                        })}
                                                        {event.related_decision_version.map(|v| view! {
                                                            <span class="vk-admin-event__meta">{format!("quyết định liên quan v{v}")}</span>
                                                        })}
                                                    </div>
                                                    <p class="vk-admin-event__reason">
                                                        {if event.reason.trim().is_empty() { "Không ghi lý do.".to_string() } else { event.reason.clone() }}
                                                    </p>
                                                </li>
                                            }).collect_view()}
                                        </ol>
                                    }.into_any()
                                }}
                            </Stack>
                        </section>
                    </Stack>
                }
            })}

            <Dialog
                id="fb-resolve-dialog"
                open=Signal::derive(move || dialog.with(Option::is_some))
                role=DialogRole::AlertDialog
                title=Signal::derive(move || match dialog.get() {
                    Some(StaffReportDisposition::Actioned) => "Ghi đã xử lý".to_string(),
                    _ => "Bỏ qua hồ sơ".to_string(),
                })
                context=Signal::derive(move || {
                    let version = detail.with(|d| d.as_ref().map(|d| d.report.version)).unwrap_or_default();
                    format!("Kết luận gửi kèm phiên bản hồ sơ v{version}. Nếu người khác vừa xử lý, máy chủ từ chối (409) và không ghi gì.")
                })
                dismiss=DismissPolicy::EscapeOnly
                block_dismiss=busy
                on_dismiss=move |_: DismissReason| close_dialog()
                actions=move || view! {
                    <Button
                        id="fb-resolve-cancel"
                        variant=ButtonVariant::Text
                        state=Signal::derive(move || if busy.get() { ActionState::disabled("Đang gửi") } else { ActionState::Enabled })
                        on_press=move |_| close_dialog()
                    >"Hủy"</Button>
                    <Button
                        id="fb-resolve-confirm"
                        variant=ButtonVariant::Filled
                        state=Signal::derive(move || if busy.get() { ActionState::pending("Đang ghi") } else { ActionState::Enabled })
                        on_press=move |_| {
                            if !busy.get_untracked() {
                                submit();
                            }
                        }
                    >"Xác nhận"</Button>
                }
            >
                <Stack gap=Space::S3>
                    <div id="fb-resolve-error">
                        {move || dialog_err.get().map(|message| view! { <InlineNotice tone=Tone::Error message /> })}
                    </div>
                    <p id="fb-resolve-rule" class="vk-admin-summary">
                        {move || {
                            let len = reason.with(|s| s.trim().chars().count());
                            format!("Bắt buộc · một dòng, tối đa {MAX_DECISION_REASON} ký tự (hiện có {len}/{MAX_DECISION_REASON}).")
                        }}
                    </p>
                    <TextField
                        id="fb-resolve-reason"
                        label="Lý do"
                        variant=FieldVariant::Underline
                        value=reason
                        required=true
                        error=reason_err
                        help="Lý do được ghi vào lịch sử xử lý của hồ sơ."
                        on_input=move |input: TextInput| {
                            reason.set(input.value);
                            reason_err.set(None);
                        }
                    />
                    {move || dialog.get().filter(|d| needs_related_decision(lane, *d)).map(|_| {
                        let options = candidates.with(|c| match c {
                            Candidates::Ready(list) => list
                                .iter()
                                .map(|c| ChoiceOption::new(c.version.to_string(), c.label.clone()))
                                .collect::<Vec<_>>(),
                            _ => Vec::new(),
                        });
                        let on_pick = Callback::new(move |picked: Option<String>| {
                            related.set(picked.unwrap_or_default());
                            related_err.set(None);
                        });
                        let picked_candidate = Signal::derive(move || {
                            let value = related.get();
                            (!value.is_empty()).then_some(value)
                        });
                        view! {
                            <Stack gap=Space::S2>
                                {(!options.is_empty()).then(|| view! {
                                    <Select
                                        id="fb-resolve-candidate"
                                        label="Chọn quyết định đã ghi"
                                        variant=SelectVariant::Underline
                                        options=options
                                        value=picked_candidate
                                        on_change=on_pick
                                    />
                                })}
                                <TextField
                                    id="fb-resolve-related"
                                    label="Phiên bản quyết định liên quan"
                                    variant=FieldVariant::Underline
                                    value=related
                                    required=true
                                    error=related_err
                                    help="Phiên bản quyết định rút bản công khai (tác phẩm) hoặc ẩn/gỡ (nhận xét) đã ghi ở Kiểm duyệt & AI."
                                    on_input=move |input: TextInput| {
                                        related.set(input.value);
                                        related_err.set(None);
                                    }
                                />
                            </Stack>
                        }
                    })}
                </Stack>
            </Dialog>
        </section>
    }
}
