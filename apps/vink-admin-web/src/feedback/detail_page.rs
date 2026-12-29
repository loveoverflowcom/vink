//! `/feedback/accounts/:report_id` and `/feedback/escalated/:report_id`: one report read from
//! its own lane, its history, the Moderator's escalation reason and the Admin resolution.
//!
//! R2 08/09/14: evidence cards + history timeline alongside an inline conclusion card.
//! `report_version_stale`/`report_closed` and lost ACKs lock the form (`stale`), preserve any
//! typed draft separately, and require an explicit read-back (`Đọc lại báo cáo`) before acting or
//! copying the unsent draft. `report_decision_mismatch` keeps the form editable to pick another
//! decision, and `404`/session loss drops all private report data.

use leptos::html;
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonVariant, ChoiceOption, FieldMode, FieldVariant, Heading,
    HeadingLevel, IconName, InlineNotice, LoadingView, Radius, Select, SelectVariant, Space, Stack,
    Surface, SurfaceTone, Text, TextArea, TextField, TextInput, TextTone, Tone, TypeRole,
};

use super::FeedbackStore;
use super::state::{
    DecisionCandidate, InboxTab, Reconciled, closing_event, conflict_banner_copy,
    decision_candidates, disposition_label, draft_after_reconcile, escalation, is_open,
    item_dom_id, kind_label, needs_related_decision, parse_related, reason_label, reconcile,
    reported_by_viewer, row_kind_pill, status_kind, status_label,
};
use crate::api::{
    self, Failure, ReportLane, ResolveStaffReport, StaffReportDetail, StaffReportDisposition,
};
use crate::identity::{CopyButton, ReferenceBlock, ReferenceRow, email_display, short_id};
use crate::members::browser_back;
use crate::moderation::shared::{ActionNotice, ActionNoticeView};
use crate::moderation::state::{InFlightGuard, MAX_DECISION_REASON, decision_reason_error};

fn lane_from_segment(segment: &str) -> Option<ReportLane> {
    match segment {
        "accounts" => Some(ReportLane::Feedback),
        "escalated" => Some(ReportLane::Escalated),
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

fn copy_draft_to_clipboard(
    text: String,
    note: NodeRef<html::P>,
    copy_status: RwSignal<Option<&'static str>>,
) {
    #[cfg(target_arch = "wasm32")]
    {
        let promise = web_sys::window()
            .map(|window| window.navigator().clipboard())
            .filter(|clipboard| !clipboard.is_undefined() && !clipboard.is_null())
            .map(|clipboard| clipboard.write_text(&text));
        leptos::task::spawn_local(async move {
            let ok = match promise {
                Some(promise) => wasm_bindgen_futures::JsFuture::from(promise).await.is_ok(),
                None => false,
            };
            let Some(node) = note
                .try_get_untracked()
                .flatten()
                .filter(|node| node.is_connected())
            else {
                return;
            };
            if ok {
                let _ = copy_status.try_set(Some("Đã sao chép ghi chú vào bộ nhớ tạm."));
                return;
            }
            let selected = Some(node)
                .zip(web_sys::window().and_then(|w| w.get_selection().ok().flatten()))
                .is_some_and(|(node, selection)| {
                    let _ = node.focus();
                    selection.select_all_children(&node).is_ok()
                });
            let _ = copy_status.try_set(Some(if selected {
                "Không thể tự động sao chép. Đã chọn sẵn ghi chú để bạn tự sao chép."
            } else {
                "Không thể tự động sao chép. Hãy chọn chữ để sao chép."
            }));
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (text, note, copy_status);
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
    let uncertain_ack = RwSignal::new(false);
    let notice = RwSignal::new(None::<ActionNotice>);
    let in_flight = RwSignal::new(InFlightGuard::default());
    let active_disposition = RwSignal::new(None::<StaffReportDisposition>);
    let candidates = RwSignal::new(Candidates::Idle);
    // A read is applied only if it is still the latest one for this page (ABA-safe).
    let read_seq = StoredValue::new(0_u64);
    let candidate_seq = StoredValue::new(0_u64);
    // The command whose answer was lost, kept only until the next read settles it.
    let unsettled = StoredValue::new(None::<ResolveStaffReport>);

    let reason = RwSignal::new(String::new());
    let reason_err = RwSignal::new(None::<String>);
    let related = RwSignal::new(String::new());
    let related_err = RwSignal::new(None::<String>);
    let resolve_err = RwSignal::new(None::<String>);

    // Draft preserved separately after 409/lost-ACK readback when another conclusion closed the report.
    let unsent_draft = RwSignal::new(None::<String>);
    let copy_status = RwSignal::new(None::<&'static str>);

    let clear_private_inputs = move || {
        reason.set(String::new());
        reason_err.set(None);
        related.set(String::new());
        related_err.set(None);
        resolve_err.set(None);
        unsent_draft.set(None);
        copy_status.set(None);
    };

    let load_candidates = move |report: api::StaffReportSummary| {
        let seq = candidate_seq.get_value() + 1;
        candidate_seq.set_value(seq);
        if lane != ReportLane::Escalated || !is_open(&report.status) {
            candidates.set(Candidates::Idle);
            return;
        }
        let Some(scope) = session.scope() else {
            return;
        };
        let id = report.report_id.clone();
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
                || report_id.with_untracked(|current| current != &id)
            {
                return;
            }
            match reply {
                Ok(history) => {
                    let list = decision_candidates(&report, &history);
                    if related.with_untracked(String::is_empty)
                        && let Some(first) = list.first()
                    {
                        related.set(first.version.to_string());
                    }
                    candidates.set(Candidates::Ready(list));
                }
                Err(err) if err.ends_session() => {
                    clear_private_inputs();
                    session.refused(&err);
                }
                Err(err) => candidates.set(Candidates::Failed(err.message())),
            }
        });
    };

    let forget = move |id: &str| {
        candidate_seq.update_value(|seq| *seq += 1);
        detail.set(None);
        candidates.set(Candidates::Idle);
        unsettled.set_value(None);
        stale.set(false);
        uncertain_ack.set(false);
        notice.set(None);
        clear_private_inputs();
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
        let reading_back = stale.get_untracked();
        if clear_notice
            || reading_back
            || notice.with_untracked(|n| n.as_ref().is_some_and(|n| n.reconcile))
        {
            notice.set(None);
        }
        loading.set(true);
        load_error.set(None);
        leptos::task::spawn_local(async move {
            let reply = api::get_staff_report(lane, &id).await;
            if loading.is_disposed()
                || session.scope().as_ref() != Some(&scope)
                || read_seq.get_value() != seq
                || report_id.with_untracked(|current| current != &id)
            {
                return;
            }
            loading.set(false);
            match reply {
                Ok(d) if d.report.report_id != id => forget(&id),
                Ok(d) => {
                    let report_open = is_open(&d.report.status);
                    let mut reconciled_outcome = None;
                    if let Some(command) = unsettled.get_value() {
                        unsettled.set_value(None);
                        let viewer = session.principal();
                        let outcome = reconcile(&d, &command, viewer.as_deref());
                        let (tone, message) = match outcome {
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
                                "Đối chiếu xong: hồ sơ đã thay đổi bởi một kết luận khác. Xem chi tiết bên dưới.".into(),
                            ),
                            Reconciled::NotWritten => (
                                Tone::Info,
                                "Đối chiếu xong: kết luận trước chưa được ghi. Bạn có thể ghi lại.".into(),
                            ),
                        };
                        reconciled_outcome = Some(outcome);
                        notice.set(Some(ActionNotice {
                            tone,
                            message,
                            reconcile: false,
                        }));
                    }
                    let preserved = unsent_draft.with_untracked(|saved| {
                        let fallback = reason.get_untracked();
                        let candidate = saved.as_deref().or(Some(fallback.as_str()));
                        draft_after_reconcile(candidate, reconciled_outcome.as_ref(), report_open)
                    });
                    if !report_open {
                        reason.set(String::new());
                        reason_err.set(None);
                        related.set(String::new());
                        related_err.set(None);
                        resolve_err.set(None);
                    }
                    if unsent_draft.get_untracked() != preserved {
                        copy_status.set(None);
                    }
                    unsent_draft.set(preserved);
                    store.replace(lane, &d.report);
                    load_candidates(d.report.clone());
                    detail.set(Some(d));
                    stale.set(false);
                    uncertain_ack.set(false);
                    if reading_back {
                        let target = if report_open {
                            "fb-resolve-reason"
                        } else {
                            "fb-resolution"
                        };
                        focus_element(target);
                    }
                }
                Err(err) if err.ends_session() => {
                    clear_private_inputs();
                    session.refused(&err);
                }
                Err(Failure::NotFound | Failure::Forbidden) => forget(&id),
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
        read_seq.update_value(|seq| *seq += 1);
        candidate_seq.update_value(|seq| *seq += 1);
        loading.set(false);
        detail.set(None);
        stale.set(false);
        uncertain_ack.set(false);
        notice.set(None);
        load_error.set(None);
        unsettled.set_value(None);
        candidates.set(Candidates::Idle);
        active_disposition.set(None);
        clear_private_inputs();
        in_flight.update(InFlightGuard::clear);
        load(id, true);
    });

    let reload = move || {
        if !loading.get_untracked() && !in_flight.with_untracked(InFlightGuard::busy) {
            load(report_id.get_untracked(), false);
        }
    };

    let go_back = move || {
        let tab = InboxTab::from_lane(lane);
        let row = item_dom_id(&report_id.get_untracked());
        let opened_from_inbox = store.return_restore.get_untracked()
            && store
                .queue(tab)
                .with_untracked(|queue| queue.focus.as_deref() == Some(row.as_str()));
        if !opened_from_inbox || !browser_back() {
            if !opened_from_inbox {
                store.clear_return_restore();
            }
            store.select_tab(tab);
            navigate.with_value(|nav| nav("/feedback", Default::default()));
        }
    };

    let submit = move |disposition: StaffReportDisposition| {
        if loading.get_untracked()
            || stale.get_untracked()
            || in_flight.with_untracked(InFlightGuard::busy)
        {
            return;
        }
        let Some(current) = detail.get_untracked() else {
            return;
        };
        if !is_open(&current.report.status)
            || report_id.with_untracked(|id| id != &current.report.report_id)
            || reported_by_viewer(&current, session.principal().as_deref())
        {
            return;
        }
        let raw_reason = reason.get_untracked();
        if let Some(msg) = decision_reason_error(&raw_reason) {
            reason_err.set(Some(msg.into()));
            focus_element("fb-resolve-reason");
            return;
        }
        let related_decision_version = if needs_related_decision(lane, disposition) {
            match parse_related(&related.get_untracked()) {
                Ok(version) => Some(version),
                Err(msg) => {
                    related_err.set(Some(msg.into()));
                    focus_element("fb-resolve-related");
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
        active_disposition.set(Some(disposition));
        resolve_err.set(None);
        notice.set(None);
        let command = ResolveStaffReport {
            expected_version: current.report.version,
            disposition,
            reason: raw_reason.trim().to_owned(),
            related_decision_version,
        };
        leptos::task::spawn_local(async move {
            let reply = api::resolve_staff_report(lane, &id, &command).await;
            if in_flight.is_disposed()
                || session.scope().as_ref() != Some(&scope)
                || report_id.with_untracked(|current| current != &id)
                || in_flight.try_update(|guard| guard.finish(&ticket)) != Some(true)
            {
                return;
            }
            active_disposition.set(None);
            match reply {
                Ok(resolution) => {
                    clear_private_inputs();
                    stale.set(false);
                    uncertain_ack.set(false);
                    store.patch(lane, &id, &resolution.status, resolution.version);
                    detail.update(|d| {
                        if let Some(d) = d {
                            d.report.status = resolution.status.clone();
                            d.report.version = resolution.version;
                        }
                    });
                    candidate_seq.update_value(|seq| *seq += 1);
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
                    clear_private_inputs();
                    session.refused(&err);
                }
                Err(err @ (Failure::ReportDecisionMismatch | Failure::Invalid)) => {
                    if err == Failure::ReportDecisionMismatch {
                        related_err.set(Some(err.message()));
                        load_candidates(current.report.clone());
                        focus_element("fb-resolve-related");
                    } else {
                        resolve_err.set(Some(err.message()));
                        focus_element("fb-resolve-error");
                    }
                }
                Err(Failure::NotFound | Failure::Forbidden) => forget(&id),
                Err(err) if err.write_outcome_uncertain() => {
                    uncertain_ack.set(true);
                    stale.set(true);
                    unsettled.set_value(Some(command));
                    focus_element("fb-stale-notice");
                }
                Err(Failure::Conflict | Failure::ReportClosed) => {
                    uncertain_ack.set(false);
                    stale.set(true);
                    focus_element("fb-stale-notice");
                }
                Err(err) => {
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
    let locked = Signal::derive(move || busy.get() || stale.get() || loading.get());
    let field_mode = Signal::derive(move || {
        if locked.get() {
            FieldMode::Disabled
        } else {
            FieldMode::Editable
        }
    });

    let disposition_button_state = move |target: StaffReportDisposition| {
        Signal::derive(move || {
            if busy.get() {
                if active_disposition.get() == Some(target) {
                    ActionState::pending("Đang ghi…")
                } else {
                    ActionState::disabled("Đang ghi kết luận")
                }
            } else if stale.get() {
                ActionState::Disabled { reason: None }
            } else if loading.get() {
                ActionState::disabled("Đang đọc hồ sơ")
            } else {
                ActionState::Enabled
            }
        })
    };

    let back_label = InboxTab::from_lane(lane).label();
    let reload_label = match lane {
        ReportLane::Feedback => "Đọc lại phản hồi",
        ReportLane::Escalated => "Đọc lại báo cáo",
    };

    view! {
        <section id="feedback-detail-page" class="vk-admin-page" aria-labelledby="feedback-detail-heading" data-fb-lane=match lane {
            ReportLane::Feedback => "feedback",
            ReportLane::Escalated => "escalated",
        }>
            <div class="vk-admin-backbar">
                <crate::BackToList id="fb-back" href="/feedback" label=back_label on_back=move |()| go_back() />
                <Show when=move || !stale.get()>
                <Button
                    id="fb-reload-detail"
                    variant=ButtonVariant::Outlined
                    leading=IconName::Refresh
                    state=Signal::derive(move || {
                        if loading.get() {
                            ActionState::pending("Đang đọc")
                        } else if busy.get() {
                            ActionState::disabled("Đang ghi kết luận")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| reload()
                >{reload_label}</Button>
                </Show>
            </div>

            {move || (loading.get() && detail.with(Option::is_none) && load_error.with(Option::is_none)).then(|| view! {
                <div class="vk-admin-loading" role="status">
                    <LoadingView />
                    <span class="vk-ui-visually-hidden">"Đang tải hồ sơ…"</span>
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
                let history_ids = history.iter().map(|event| {
                    (event.version, event.actor_id.clone(), event.moderator_grant_id.clone())
                }).collect::<Vec<_>>();
                let details = d.staff.details.clone();
                let reporter_id = d.staff.reporter_id.clone();
                let reporter_ref = d.staff.reporter.clone();
                let reporter_name = reporter_ref
                    .as_ref()
                    .map(|p| p.display_name.clone())
                    .unwrap_or_else(|| "Thành viên".into());
                let reporter_handle = reporter_ref.as_ref().and_then(|p| p.handle.clone());
                let reporter_standing = reporter_ref
                    .as_ref()
                    .map(|p| p.standing.as_str())
                    .unwrap_or("active")
                    .to_owned();
                let reporter_email_state = email_display(
                    &reporter_standing,
                    d.staff.reporter_email_status,
                    d.staff.reporter_email.as_deref(),
                );
                let reporter_email_attr = reporter_email_state.state_attr();
                let reporter_email_text = reporter_email_state.text().to_owned();
                let reporter_copy_email = reporter_email_state.verified().map(str::to_owned);
                let reporter_href = format!("/members/{reporter_id}");
                let work_id_ref = report.work_id.clone();
                let revision_id_ref = report.revision_id.clone();
                let comment_id_ref = report.comment_id.clone();
                let report_id_ref = report.report_id.clone();
                let work_href = report.work_id.as_ref().map(|w| format!("/moderation/works/{w}"));
                let comment_href = report.comment_id.as_ref().map(|c| format!("/moderation/comments/{c}"));
                let title = format!("{} · {}", kind_label(&report.kind), reason_label(&report.reason));
                let (pill_kind, pill_label) = row_kind_pill(&report);
                view! {
                    <Stack gap=Space::S6>
                        <header class="vk-admin-page__header">
                            <div class="vk-admin-row__badges" id="fb-status" data-fb-status=report.status.clone()>
                                <span class="vk-admin-pill" data-kind=pill_kind>{pill_label}</span>
                                <span class="vk-admin-pill" data-kind=status_kind(&report.status)>{status_label(&report.status)}</span>
                                <span class="vk-admin-pill" data-kind="neutral">{format!("hồ sơ v{}", report.version)}</span>
                            </div>
                            <div id="feedback-detail-heading" class="vk-admin-focus-anchor" tabindex="-1">
                                <Heading level=HeadingLevel::H1 id="admin-page-title">{title}</Heading>
                            </div>
                            <div id="fb-reporter" class="vk-admin-reporter">
                                <div class="vk-admin-reporter__identity">
                                    <a class="vk-admin-reporter__name" href=reporter_href>{reporter_name}</a>
                                    <span class="vk-admin-copy-row">
                                        <span
                                            id="fb-reporter-email"
                                            class="vk-admin-profile-email"
                                            data-email-state=reporter_email_attr
                                        >
                                            {reporter_email_text}
                                        </span>
                                        {reporter_copy_email.map(|addr| {
                                            let label = format!("Sao chép email {addr}");
                                            view! {
                                                <CopyButton
                                                    id="fb-copy-reporter-email"
                                                    value=addr
                                                    label="Sao chép"
                                                    accessible_label=label
                                                />
                                            }
                                        })}
                                    </span>
                                    <p class="vk-admin-person__handle vk-admin-case-meta">
                                        {reporter_handle.map(|h| view! {
                                            <span id="fb-reporter-handle">{format!("@{h}")}</span>
                                            " · "
                                        })}
                                        {format!("Hồ sơ {} · ", short_id(&report.report_id))}
                                        <Timestamp instant=report.created_at.clone() mode=TimeMode::Absolute />
                                    </p>
                                </div>
                            </div>
                        </header>

                        {move || stale.get().then(|| {
                            let has_draft = reason.with(|text| !text.trim().is_empty());
                            let (banner_title, banner_body) = conflict_banner_copy(uncertain_ack.get(), has_draft);
                            view! {
                                <div id="fb-stale-notice" class="vk-admin-conflict-banner vk-admin-focus-anchor" tabindex="-1">
                                    <div class="vk-admin-conflict-banner__body" role="alert">
                                        <b class="vk-admin-conflict-banner__title">{banner_title}</b>
                                        <span class="vk-admin-conflict-banner__desc">{banner_body}</span>
                                        {move || notice.get().map(|notice| view! {
                                            <span class="vk-admin-conflict-banner__desc">{notice.message}</span>
                                        })}
                                    </div>
                                    <Button
                                        id="fb-stale-reload"
                                        variant=ButtonVariant::Tonal
                                        leading=IconName::Refresh
                                        state=Signal::derive(move || {
                                            if loading.get() {
                                                ActionState::pending("Đang đọc lại…")
                                            } else {
                                                ActionState::Enabled
                                            }
                                        })
                                        on_press=move |_| reload()
                                    >"Đọc lại báo cáo"</Button>
                                </div>
                            }
                        })}

                        <div class="vk-admin-detail-grid">
                            <div class="vk-admin-detail-area--evidence">
                                <Stack gap=Space::S3>
                                    {(lane == ReportLane::Escalated).then(|| view! {
                                        <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Lý do chuyển lên Admin">
                                            <section id="fb-escalation" aria-labelledby="fb-escalation-title">
                                                <Stack gap=Space::S2>
                                                    <Heading level=HeadingLevel::H2 role=TypeRole::Title id="fb-escalation-title">"Lý do chuyển lên Admin"</Heading>
                                                    {match escalated {
                                                        Some(event) => view! {
                                                            <Text role=TypeRole::Body>
                                                                {if event.reason.trim().is_empty() { "Người chuyển lên không ghi lý do.".to_string() } else { event.reason.clone() }}
                                                            </Text>
                                                            <p class="vk-admin-summary">
                                                                <span class="vk-admin-code">{format!("actor={}", short_id(&event.actor_id))}</span>
                                                                {event.moderator_grant_id.clone().map(|g| view! { " · " <span class="vk-admin-code">{format!("grant={}", short_id(&g))}</span> })}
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

                                    <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Nội dung báo cáo">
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

                                    <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Dữ kiện hồ sơ">
                                        <Stack gap=Space::S3>
                                            <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Dữ kiện hồ sơ"</Heading>
                                            <dl id="fb-facts" class="vk-admin-facts">
                                                <dt>"Loại"</dt>
                                                <dd>{kind_label(&report.kind)}</dd>
                                                <dt>"Lý do người gửi chọn"</dt>
                                                <dd>{reason_label(&report.reason)}</dd>
                                                {work_href.map(|href| {
                                                    let label = report.work_id.as_deref().map(|w| format!("Tác phẩm {}", short_id(w))).unwrap_or_default();
                                                    view! {
                                                        <dt>"Tác phẩm"</dt>
                                                        <dd><a id="fb-goto-work" class="vk-admin-code" href=href>{label}</a></dd>
                                                    }
                                                })}
                                                {comment_href.map(|href| {
                                                    let label = report.comment_id.as_deref().map(|c| format!("Nhận xét {}", short_id(c))).unwrap_or_default();
                                                    view! {
                                                        <dt>"Nhận xét"</dt>
                                                        <dd><a id="fb-goto-comment" class="vk-admin-code" href=href>{label}</a></dd>
                                                    }
                                                })}
                                                {report.observed_version.map(|v| view! {
                                                    <dt>"Phiên bản đã thấy"</dt>
                                                    <dd>{format!("v{v}")}</dd>
                                                })}
                                            </dl>
                                            <ReferenceBlock id="fb-reference" list_id="fb-reference-list">
                                                <ReferenceRow
                                                    term="Mã hồ sơ"
                                                    value_id="fb-report-id"
                                                    copy_id="fb-copy-report-id"
                                                    value=report_id_ref
                                                />
                                                <ReferenceRow
                                                    term="Mã người gửi"
                                                    value_id="fb-reporter-id"
                                                    copy_id="fb-copy-reporter-id"
                                                    value=reporter_id
                                                />
                                                {work_id_ref.map(|w| view! {
                                                    <ReferenceRow
                                                        term="Mã tác phẩm"
                                                        copy_id="fb-copy-work-id"
                                                        value=w
                                                    />
                                                })}
                                                {revision_id_ref.map(|rev| view! {
                                                    <ReferenceRow
                                                        term="Mã bản gửi"
                                                        copy_id="fb-copy-revision-id"
                                                        value=rev
                                                    />
                                                })}
                                                {comment_id_ref.map(|c| view! {
                                                    <ReferenceRow
                                                        term="Mã nhận xét"
                                                        copy_id="fb-copy-comment-id"
                                                        value=c
                                                    />
                                                })}
                                                {history_ids.into_iter().map(|(version, actor, grant)| view! {
                                                    <ReferenceRow term=format!("Mã người xử lý v{version}") value=actor />
                                                    {grant.map(|id| view! {
                                                        <ReferenceRow term=format!("Mã quyền v{version}") value=id />
                                                    })}
                                                }).collect_view()}
                                            </ReferenceBlock>
                                        </Stack>
                                    </Surface>
                                </Stack>
                            </div>

                            <div class="vk-admin-detail-area--actions">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Kết luận">
                                    <aside id="fb-actions" class="vk-admin-decision" aria-labelledby="fb-actions-title">
                                        <Stack gap=Space::S4>
                                            <Heading level=HeadingLevel::H2 role=TypeRole::Title id="fb-actions-title">"Kết luận"</Heading>
                                            <div id="fb-outcome" class="vk-admin-focus-anchor" tabindex="-1" role="status" aria-live="polite">
                                                <Show when=move || !stale.get()>
                                                    <ActionNoticeView id="fb-notice" notice=notice on_reconcile=Callback::new(move |_| reload()) />
                                                </Show>
                                            </div>
                                            {if recused {
                                                view! {
                                                    <div id="fb-recused">
                                                        <InlineNotice tone=Tone::Info message="Bạn là người gửi hồ sơ này nên không thể tự kết luận (tự né). Một Admin khác cần xử lý." />
                                                    </div>
                                                }.into_any()
                                            } else if open {
                                                view! {
                                                    <div class="vk-admin-decision__form">
                                                        {move || resolve_err.get().map(|message| view! {
                                                            <div id="fb-resolve-error" class="vk-admin-focus-anchor" tabindex="-1">
                                                                <InlineNotice tone=Tone::Error message />
                                                            </div>
                                                        })}
                                                        <TextArea
                                                            id="fb-resolve-reason"
                                                            label="Lý do xử lý"
                                                            variant=FieldVariant::Underline
                                                            value=reason
                                                            required=true
                                                            rows=3
                                                            mode=field_mode
                                                            error=reason_err
                                                            help="Bắt buộc · một dòng, tối đa 240 ký tự. Được ghi vào lịch sử xử lý."
                                                            on_input=move |input: TextInput| {
                                                                reason.set(input.value);
                                                                if reason_err.get_untracked().is_some() {
                                                                    reason_err.set(None);
                                                                }
                                                                resolve_err.set(None);
                                                            }
                                                        />
                                                        <p id="fb-resolve-rule" class="vk-admin-char-count">
                                                            {move || {
                                                                let len = reason.with(|s| s.trim().chars().count());
                                                                format!("{len}/{MAX_DECISION_REASON}")
                                                            }}
                                                        </p>
                                                        {(lane == ReportLane::Escalated).then(|| {
                                                            let on_pick = Callback::new(move |picked: Option<String>| {
                                                                related.set(picked.unwrap_or_default());
                                                                related_err.set(None);
                                                                resolve_err.set(None);
                                                            });
                                                            let picked_candidate = Signal::derive(move || {
                                                                let value = related.get();
                                                                (!value.is_empty()).then_some(value)
                                                            });
                                                            view! {
                                                                <Stack gap=Space::S2>
                                                                    <div id="fb-related-hint">
                                                                        {move || match candidates.get() {
                                                                            Candidates::Loading => view! { <p class="vk-admin-summary" id="fb-candidates">"Đang đọc quyết định trên đối tượng…"</p> }.into_any(),
                                                                            Candidates::Ready(list) if list.is_empty() => view! { <p class="vk-admin-summary" id="fb-candidates" data-count="0">"Chưa thấy quyết định gỡ/ẩn nào phù hợp; hãy hậu kiểm đối tượng trước khi chọn “Ghi đã xử lý”."</p> }.into_any(),
                                                                            Candidates::Ready(list) => {
                                                                                let options = list
                                                                                    .iter()
                                                                                    .map(|c| ChoiceOption::new(c.version.to_string(), c.label.clone()))
                                                                                    .collect::<Vec<_>>();
                                                                                view! {
                                                                                    <Stack gap=Space::S2>
                                                                                        <p class="vk-admin-summary" id="fb-candidates" data-count=list.len().to_string()>
                                                                                            {format!("Quyết định có thể gắn: {}", list.iter().map(|c| format!("v{}", c.version)).collect::<Vec<_>>().join(", "))}
                                                                                        </p>
                                                                                        <Select
                                                                                            id="fb-resolve-candidate"
                                                                                            label="Chọn quyết định đã ghi"
                                                                                            variant=SelectVariant::Underline
                                                                                            options=options
                                                                                            value=picked_candidate
                                                                                            disabled=locked
                                                                                            on_change=on_pick
                                                                                        />
                                                                                    </Stack>
                                                                                }.into_any()
                                                                            },
                                                                            Candidates::Failed(message) => view! { <p class="vk-admin-summary" id="fb-candidates">{format!("Chưa đọc được lịch sử đối tượng: {message} Bạn vẫn có thể nhập phiên bản quyết định.")}</p> }.into_any(),
                                                                            Candidates::Idle => ().into_any(),
                                                                        }}
                                                                    </div>
                                                                    <TextField
                                                                        id="fb-resolve-related"
                                                                        label="Phiên bản quyết định liên quan"
                                                                        variant=FieldVariant::Underline
                                                                        value=related
                                                                        mode=field_mode
                                                                        error=related_err
                                                                        help="Bắt buộc khi chọn “Ghi đã xử lý” (rút bản công khai hoặc ẩn/gỡ nhận xét đã ghi ở Kiểm duyệt & AI)."
                                                                        on_input=move |input: TextInput| {
                                                                            related.set(input.value);
                                                                            if related_err.get_untracked().is_some() {
                                                                                related_err.set(None);
                                                                            }
                                                                            if resolve_err.get_untracked().is_some() {
                                                                                resolve_err.set(None);
                                                                            }
                                                                        }
                                                                    />
                                                                </Stack>
                                                            }
                                                        })}
                                                        <div class="vk-admin-decision__actions">
                                                            <Button
                                                                id="fb-action-actioned"
                                                                variant=ButtonVariant::Filled
                                                                state=disposition_button_state(StaffReportDisposition::Actioned)
                                                                on_press=move |_| submit(StaffReportDisposition::Actioned)
                                                            >"Ghi đã xử lý"</Button>
                                                            <Button
                                                                id="fb-action-dismissed"
                                                                variant=ButtonVariant::Tonal
                                                                state=disposition_button_state(StaffReportDisposition::Dismissed)
                                                                on_press=move |_| submit(StaffReportDisposition::Dismissed)
                                                            >"Bỏ qua báo cáo"</Button>
                                                        </div>
                                                    </div>
                                                }.into_any()
                                            } else {
                                                let result_tone = if report.status == "actioned" { "ok" } else { "neutral" };
                                                view! {
                                                    <Stack gap=Space::S3>
                                                        <div id="fb-resolution" class="vk-admin-result-card vk-admin-focus-anchor" data-tone=result_tone tabindex="-1">
                                                            {match closing {
                                                                Some(event) => view! {
                                                                    <b class="vk-admin-result-card__title">
                                                                        {format!("Kết luận hiện hành: {}", disposition_label(&event.disposition))}
                                                                    </b>
                                                                    <p class="vk-admin-result-card__meta">
                                                                        <span class="vk-admin-code">{short_id(&event.actor_id)}</span>
                                                                        " · "
                                                                        <Timestamp instant=event.created_at.clone() mode=TimeMode::Absolute />
                                                                    </p>
                                                                    <p class="vk-admin-result-card__note">
                                                                        {format!("Lý do: {}", event.reason)}
                                                                    </p>
                                                                    {event.related_decision_version.map(|v| view! {
                                                                        <p class="vk-admin-result-card__meta">
                                                                            {format!("Quyết định liên quan: v{v}")}
                                                                        </p>
                                                                    })}
                                                                }.into_any(),
                                                                None => view! {
                                                                    <b class="vk-admin-result-card__title">
                                                                        {format!("Hồ sơ đã đóng: {}", status_label(&report.status))}
                                                                    </b>
                                                                }.into_any(),
                                                            }}
                                                        </div>

                                                        {move || unsent_draft.get().map(|draft_text| {
                                                            let note = NodeRef::<html::P>::new();
                                                            view! {
                                                            <div id="fb-unsent-draft" class="vk-admin-draft-card">
                                                                <span class="vk-admin-draft-card__label">"Ghi chú nháp của bạn (chưa ghi)"</span>
                                                                <p id="fb-draft-note" class="vk-admin-draft-card__text vk-admin-focus-anchor" tabindex="-1" node_ref=note>{draft_text.clone()}</p>
                                                                <div class="vk-admin-actions">
                                                                    <Button
                                                                        id="fb-copy-draft"
                                                                        variant=ButtonVariant::Tonal
                                                                        on_press=move |_| copy_draft_to_clipboard(draft_text.clone(), note, copy_status)
                                                                    >"Sao chép ghi chú"</Button>
                                                                </div>
                                                                {move || copy_status.get().map(|msg| view! {
                                                                    <p class="vk-admin-summary" role="status">{msg}</p>
                                                                })}
                                                            </div>
                                                            }
                                                        })}
                                                    </Stack>
                                                }.into_any()
                                            }}
                                        </Stack>
                                    </aside>
                                </Surface>
                            </div>

                            <div class="vk-admin-detail-area--history">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Lịch sử xử lý">
                                    <section id="fb-history" aria-labelledby="fb-history-title">
                                        <Stack gap=Space::S3>
                                            <Heading level=HeadingLevel::H2 role=TypeRole::Title id="fb-history-title">"Lịch sử xử lý"</Heading>
                                            {if history.is_empty() {
                                                view! { <p id="fb-history-empty" class="vk-admin-summary">"Chưa có bước xử lý nào được ghi."</p> }.into_any()
                                            } else {
                                                view! {
                                                    <ol id="fb-history-list" class="vk-admin-timeline">
                                                        {history.into_iter().map(|event| {
                                                            let dot_tone = match event.disposition.as_str() {
                                                                "actioned" => "ok",
                                                                "escalated" => "warn",
                                                                _ => "neutral",
                                                            };
                                                            view! {
                                                                <li class="vk-admin-timeline__item" data-fb-event=event.version.to_string() data-fb-disposition=event.disposition.clone()>
                                                                    <span class="vk-admin-timeline__track" aria-hidden="true">
                                                                        <span class="vk-admin-timeline__dot" data-tone=dot_tone></span>
                                                                        <span class="vk-admin-timeline__line"></span>
                                                                    </span>
                                                                    <div class="vk-admin-timeline__body">
                                                                        <div class="vk-admin-event__head">
                                                                            <strong>{format!("v{} · {}", event.version, disposition_label(&event.disposition))}</strong>
                                                                            <span class="vk-admin-event__time">
                                                                                <Timestamp instant=event.created_at.clone() mode=TimeMode::Absolute />
                                                                            </span>
                                                                        </div>
                                                                        <div class="vk-admin-event__prov">
                                                                            <span class="vk-admin-code vk-admin-event__meta">{format!("actor={}", short_id(&event.actor_id))}</span>
                                                                            {event.moderator_grant_id.clone().map(|g| view! {
                                                                                <span class="vk-admin-code vk-admin-event__meta">{format!("grant={}", short_id(&g))}</span>
                                                                            })}
                                                                            {event.related_decision_version.map(|v| view! {
                                                                                <span class="vk-admin-event__meta">{format!("quyết định liên quan v{v}")}</span>
                                                                            })}
                                                                        </div>
                                                                        <p class="vk-admin-event__reason">
                                                                            {if event.reason.trim().is_empty() { "Không ghi lý do.".to_string() } else { event.reason.clone() }}
                                                                        </p>
                                                                    </div>
                                                                </li>
                                                            }
                                                        }).collect_view()}
                                                    </ol>
                                                }.into_any()
                                            }}
                                        </Stack>
                                    </section>
                                </Surface>
                            </div>
                        </div>
                    </Stack>
                }
            })}
        </section>
    }
}
