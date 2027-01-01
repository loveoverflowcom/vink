//! `/feedback/accounts/:report_id` and `/feedback/escalated/:report_id`: one report read from
//! its own lane, its history, the Moderator's escalation reason and the Admin conclusion panel.
//!
//! #1459 / R4: removes the manual decision-version input. Escalated reports guide the Admin
//! across five conclusion states: no decision yet (“Mở trang kiểm duyệt” + “Bỏ qua báo cáo”),
//! one eligible decision (action, actor, role, time + reason + “Ghi đã xử lý”), multiple
//! eligible decisions (radio picker without raw “v…” labels), history load failure (“Thử lại”,
//! never “chưa có quyết định”, “Ghi đã xử lý” hidden), and concurrent conflict / lost ACK (auto
//! read-back showing the winning conclusion, keeping unsent draft separately for copy).

use leptos::html;
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Avatar, AvatarKind, AvatarSize, Button, ButtonVariant, ChoiceOption, FieldMode,
    FieldVariant, Heading, HeadingLevel, Icon, IconName, InlineNotice, LinkButton, LoadingView,
    RadioGroup, Radius, Space, Stack, Surface, SurfaceTone, Text, TextArea, TextInput, TextTone,
    Tone, TypeRole,
};

use super::FeedbackStore;
use super::state::{
    DecisionCandidate, InboxTab, MissingPersonKind, PersonDisplay, Reconciled, actor_role_prefix,
    candidate_option_label, closed_disposition_title, closing_event, conflict_banner_copy,
    content_changed_summary_copy, decision_candidates, decision_candidates_from_options,
    disposition_label, draft_after_reconcile, draft_reason_key, escalation, is_open, item_dom_id,
    kind_label, moderation_target_path, needs_related_decision, no_decision_copy, person_display,
    reason_label, reconcile, reconcile_selected_candidate, report_event_role_label,
    reported_by_viewer, role_display_label, row_kind_pill, status_kind, status_label, target_view,
    with_report_return,
};
use crate::api::{
    self, Failure, ReportLane, ResolveStaffReport, StaffReportDetail, StaffReportDisposition,
};
use crate::drafts::Drafts;
use crate::identity::{CopyButton, ReferenceBlock, ReferenceRow, avatar_image, email_display};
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
    Failed,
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

fn author_email(
    id: &'static str,
    email: Option<api::ReportAuthorEmail>,
    deleted: bool,
) -> Option<impl IntoView> {
    let email = email?;
    let (state, text) = if email.is_bot && !deleted {
        ("bot", "Bot · Không dùng email")
    } else {
        let display = email_display(
            if deleted { "deleted" } else { "active" },
            Some(email.status),
            email.address.as_deref(),
        );
        (display.state_attr(), display.text())
    };
    let text = text.to_owned();
    Some(view! { <span id=id class="vk-admin-profile-email" data-email-state=state>{text}</span> })
}

fn render_person_chip(
    person: PersonDisplay,
    role_label: Option<&'static str>,
    is_viewer: bool,
    occurred_at: Option<String>,
) -> AnyView {
    let image = Signal::stored(avatar_image(person.avatar.as_ref()));
    let role_prefix = actor_role_prefix(is_viewer, role_label);
    let has_sub = person.handle.is_some() || role_prefix.is_some() || occurred_at.is_some();
    let sub = has_sub.then(|| {
        let mut parts: Vec<String> = Vec::new();
        if let Some(handle) = person.handle {
            parts.push(handle);
        }
        if let Some(prefix) = role_prefix {
            parts.push(prefix);
        }
        let prefix_text = parts.join(" · ");
        let has_prefix = !prefix_text.is_empty();
        view! {
            <span class="vk-admin-decision-person__sub">
                {has_prefix.then(|| view! { <span>{prefix_text}</span> })}
                {(has_prefix && occurred_at.is_some()).then_some(" · ")}
                {occurred_at.map(|ts| view! { <Timestamp instant=ts mode=TimeMode::Absolute /> })}
            </span>
        }
    });
    let body = view! {
        <Avatar
            name=person.name.clone()
            identity_key=person.identity_key
            image=image
            size=AvatarSize::Small
            kind=AvatarKind::Account
            decorative=true
        />
        <span class="vk-admin-decision-person__text">
            <span class="vk-admin-decision-person__name">{person.name}</span>
            {sub}
        </span>
    };
    match person.member_href {
        Some(href) => view! { <a class="vk-admin-decision-person" href=href>{body}</a> }.into_any(),
        None => view! { <div class="vk-admin-decision-person">{body}</div> }.into_any(),
    }
}

fn actor_row(
    actor: Option<api::PersonRef>,
    actor_id: String,
    is_viewer: bool,
    role: Option<String>,
    occurred_at: String,
) -> AnyView {
    let is_system = actor.is_none() && actor_id.trim().is_empty();
    let person = if is_system {
        PersonDisplay {
            name: "Hệ thống".into(),
            handle: None,
            member_href: None,
            avatar: None,
            identity_key: "system".into(),
            is_deleted: false,
        }
    } else {
        person_display(actor.as_ref(), MissingPersonKind::Handler)
    };
    render_person_chip(
        person,
        role_display_label(role.as_deref()),
        is_viewer,
        Some(occurred_at),
    )
}

#[component]
fn ReportDetail(lane: ReportLane) -> impl IntoView {
    let store = FeedbackStore::get();
    let session = store.session;
    let drafts = Drafts::get();
    let navigate = StoredValue::new_local(use_navigate());
    let params = use_params_map();
    let report_id = Memo::new(move |_| params.with(|p| p.get("report_id").unwrap_or_default()));

    let detail = RwSignal::new(None::<StaffReportDetail>);
    let loading = RwSignal::new(false);
    let load_error = RwSignal::new(None::<String>);
    let stale = RwSignal::new(false);
    let uncertain_ack = RwSignal::new(false);
    let conflict_unwritten = RwSignal::new(false);
    let notice = RwSignal::new(None::<ActionNotice>);
    let in_flight = RwSignal::new(InFlightGuard::default());
    let active_disposition = RwSignal::new(None::<StaffReportDisposition>);
    let candidates = RwSignal::new(Candidates::Idle);
    let selected_candidate = RwSignal::new(None::<i64>);
    let dismiss_open = RwSignal::new(false);
    // A read is applied only if it is still the latest one for this page (ABA-safe).
    let read_seq = StoredValue::new(0_u64);
    let candidate_seq = StoredValue::new(0_u64);
    // The command whose answer was lost, kept only until the next read settles it.
    let unsettled = StoredValue::new(None::<ResolveStaffReport>);
    // Focus `#fb-resolution` after a confirmed conclusion on this page.
    let focus_resolution_next = StoredValue::new(false);
    // After a moderation round trip history.back() would reopen moderation, not the inbox.
    let via_moderation = StoredValue::new(false);

    let reason = RwSignal::new(String::new());
    let reason_err = RwSignal::new(None::<String>);
    let resolve_err = RwSignal::new(None::<String>);

    // Keep unsent reason in memory per signed-in principal (never browser storage or URL).
    let draft_key = Signal::derive(move || {
        let id = report_id.get();
        (!id.is_empty()).then(|| draft_reason_key(lane, &id))
    });
    drafts.keep(draft_key, reason);

    // Draft preserved separately after 409/lost-ACK readback when another conclusion closed the report.
    let unsent_draft = RwSignal::new(None::<String>);
    let copy_status = RwSignal::new(None::<&'static str>);

    let forget_draft = move || {
        if let Some(key) = draft_key.get_untracked() {
            drafts.forget(&key);
        }
        reason.set(String::new());
    };

    let clear_private_inputs = move || {
        forget_draft();
        reason_err.set(None);
        resolve_err.set(None);
        unsent_draft.set(None);
        copy_status.set(None);
        selected_candidate.set(None);
        dismiss_open.set(false);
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
        if report.comment_id.is_none() && report.work_id.is_none() {
            selected_candidate.set(None);
            candidates.set(Candidates::Failed);
            return;
        }
        candidates.set(Candidates::Loading);
        leptos::task::spawn_local(async move {
            let reply = match (&report.comment_id, &report.work_id) {
                (Some(comment), _) => api::get_comment_history(comment).await,
                (None, Some(work)) => api::get_work_history(work).await,
                (None, None) => return,
            };
            if candidates.is_disposed()
                || session.scope().as_ref() != Some(&scope)
                || candidate_seq.get_value() != seq
                || report_id.with_untracked(|current| current != &id)
            {
                return;
            }
            match reply {
                Ok(history)
                    if history.comment_id == report.comment_id
                        && report
                            .work_id
                            .as_ref()
                            .is_none_or(|id| id == &history.work_id) =>
                {
                    let list = decision_candidates(&report, &history);
                    let next_selected =
                        reconcile_selected_candidate(selected_candidate.get_untracked(), &list);
                    selected_candidate.set(next_selected);
                    if !list.is_empty() {
                        dismiss_open.set(false);
                    }
                    candidates.set(Candidates::Ready(list));
                }
                Err(err) if err.ends_session() => {
                    clear_private_inputs();
                    session.refused(&err);
                }
                Ok(_) | Err(_) => {
                    selected_candidate.set(None);
                    candidates.set(Candidates::Failed);
                }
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
        conflict_unwritten.set(false);
        focus_resolution_next.set_value(false);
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
                    let returning_to_conclusion = store.take_return_to_conclusion(&id);
                    if returning_to_conclusion {
                        via_moderation.set_value(true);
                    }
                    let just_submitted = focus_resolution_next.get_value();
                    focus_resolution_next.set_value(false);
                    let mut reconciled_outcome = None;
                    if let Some(command) = unsettled.get_value() {
                        unsettled.set_value(None);
                        let viewer = session.principal();
                        let outcome = reconcile(&d, &command, viewer.as_deref());
                        match outcome {
                            Reconciled::Ours => {
                                conflict_unwritten.set(false);
                                notice.set(Some(ActionNotice {
                                    tone: Tone::Success,
                                    message: "Đã ghi kết luận.".into(),
                                    reconcile: false,
                                }));
                            }
                            Reconciled::Other => {
                                conflict_unwritten.set(true);
                                notice.set(None);
                            }
                            Reconciled::NotWritten => {
                                conflict_unwritten.set(false);
                                notice.set(Some(ActionNotice {
                                    tone: Tone::Warning,
                                    message: "Kết luận trước chưa được ghi. Bạn có thể gửi lại."
                                        .into(),
                                    reconcile: false,
                                }));
                            }
                        }
                        reconciled_outcome = Some(outcome);
                    } else if report_open && conflict_unwritten.get_untracked() {
                        conflict_unwritten.set(false);
                        notice.set(Some(ActionNotice {
                            tone: Tone::Warning,
                            message: "Kết luận của bạn chưa được ghi. Hồ sơ vừa thay đổi, hãy kiểm tra lại."
                                .into(),
                            reconcile: false,
                        }));
                    }
                    // Another Admin may have closed it while we were away in moderation.
                    let draft = unsent_draft
                        .get_untracked()
                        .unwrap_or_else(|| reason.get_untracked());
                    let preserved = draft_after_reconcile(
                        Some(&draft),
                        reconciled_outcome.as_ref(),
                        report_open,
                    );
                    if preserved.is_some() {
                        conflict_unwritten.set(true);
                    }
                    if !report_open {
                        forget_draft();
                        reason_err.set(None);
                        resolve_err.set(None);
                        selected_candidate.set(None);
                        dismiss_open.set(false);
                    }
                    if unsent_draft.get_untracked() != preserved {
                        copy_status.set(None);
                    }
                    unsent_draft.set(preserved);
                    store.replace(lane, &d.report);
                    if lane == ReportLane::Escalated && report_open {
                        if let Some(opts) = d.staff.resolution_options.as_ref() {
                            candidate_seq.update_value(|seq| *seq += 1);
                            let list = decision_candidates_from_options(opts);
                            let next_selected = reconcile_selected_candidate(
                                selected_candidate.get_untracked(),
                                &list,
                            );
                            selected_candidate.set(next_selected);
                            if !list.is_empty() {
                                dismiss_open.set(false);
                            }
                            candidates.set(Candidates::Ready(list));
                        } else {
                            load_candidates(d.report.clone());
                        }
                    } else {
                        candidate_seq.update_value(|seq| *seq += 1);
                        candidates.set(Candidates::Idle);
                    }
                    detail.set(Some(d));
                    stale.set(false);
                    uncertain_ack.set(false);
                    if !report_open && (reading_back || just_submitted) {
                        focus_element("fb-resolution");
                    } else if returning_to_conclusion {
                        focus_element("fb-actions-heading");
                    } else if reading_back && report_open {
                        focus_element(if lane == ReportLane::Feedback {
                            "fb-resolve-reason"
                        } else {
                            "fb-actions-heading"
                        });
                    }
                }
                Err(err) if err.ends_session() => {
                    clear_private_inputs();
                    session.refused(&err);
                }
                Err(Failure::NotFound | Failure::Forbidden) => forget(&id),
                Err(err) => {
                    if focus_resolution_next.get_value() {
                        focus_resolution_next.set_value(false);
                        focus_element("fb-resolution");
                    }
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
        via_moderation.set_value(false);
        read_seq.update_value(|seq| *seq += 1);
        candidate_seq.update_value(|seq| *seq += 1);
        loading.set(false);
        detail.set(None);
        stale.set(false);
        uncertain_ack.set(false);
        conflict_unwritten.set(false);
        focus_resolution_next.set_value(false);
        notice.set(None);
        load_error.set(None);
        unsettled.set_value(None);
        candidates.set(Candidates::Idle);
        selected_candidate.set(None);
        dismiss_open.set(false);
        active_disposition.set(None);
        // Do NOT clear `reason`: `drafts.keep` restores the per-account draft for this report.
        reason_err.set(None);
        resolve_err.set(None);
        unsent_draft.set(None);
        copy_status.set(None);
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
        if !opened_from_inbox || via_moderation.get_value() || !browser_back() {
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
            || current
                .staff
                .resolution_options
                .as_ref()
                .is_some_and(|options| !options.allowed_dispositions.contains(&disposition))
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
            match selected_candidate.get_untracked() {
                Some(version) => Some(version),
                None => return,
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
            if session.scope().as_ref() != Some(&scope) {
                return;
            }
            // The inbox and the saved draft outlive this visit to the report.
            if let Ok(resolution) = &reply {
                store.patch(lane, &id, &resolution.status, resolution.version);
                drafts.forget_sent(&draft_reason_key(lane, &id), &command.reason);
            }
            if report_id.try_with_untracked(|current| current == &id) != Some(true)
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
                    conflict_unwritten.set(false);
                    focus_resolution_next.set_value(true);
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
                        message: "Đã ghi kết luận.".into(),
                        reconcile: false,
                    }));
                    load(id, false);
                }
                Err(err) if err.ends_session() => {
                    clear_private_inputs();
                    session.refused(&err);
                }
                Err(Failure::ReportDecisionMismatch) => {
                    resolve_err.set(Some("Quyết định vừa chọn không còn khớp.".into()));
                    selected_candidate.set(None);
                    stale.set(true);
                    load(id, false);
                }
                Err(Failure::ReportContentChangedIneligible) => {
                    resolve_err.set(Some(
                        "Nội dung hoặc quyết định vừa thay đổi, không thể đóng theo kết luận này."
                            .into(),
                    ));
                    selected_candidate.set(None);
                    stale.set(true);
                    load(id, false);
                }
                Err(Failure::Invalid) => {
                    resolve_err.set(Some(Failure::Invalid.message()));
                    focus_element("fb-resolve-error");
                }
                Err(Failure::NotFound | Failure::Forbidden) => forget(&id),
                Err(err) if err.write_outcome_uncertain() => {
                    uncertain_ack.set(true);
                    stale.set(true);
                    unsettled.set_value(Some(command));
                    focus_element("fb-stale-notice");
                    load(id, false);
                }
                Err(Failure::Conflict | Failure::ReportClosed) => {
                    conflict_unwritten.set(true);
                    uncertain_ack.set(false);
                    stale.set(true);
                    focus_element("fb-stale-notice");
                    load(id, false);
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
                    variant=ButtonVariant::Tonal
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
                            <Button id="fb-read-retry" variant=ButtonVariant::Tonal leading=IconName::Refresh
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
                let viewer_for_escalation = viewer.clone();
                let viewer_for_history = viewer.clone();
                let recused = reported_by_viewer(&d, viewer.as_deref());
                let open = is_open(&report.status);
                let can_content_changed = d
                    .staff
                    .resolution_options
                    .as_ref()
                    .is_some_and(|opts| {
                        opts.allowed_dispositions
                            .contains(&StaffReportDisposition::ContentChanged)
                    });
                let escalated = escalation(&d).cloned();
                let closing = closing_event(&d).cloned();
                let history = d.staff.history.clone();
                let history_ids = history.iter().map(|event| {
                    (event.version, event.actor_id.clone(), event.moderator_grant_id.clone())
                }).collect::<Vec<_>>();
                let details = d.staff.details.clone();
                let reporter_id = d.staff.reporter_id.clone();
                let reporter_ref = d.staff.reporter.clone();
                let reporter_view = person_display(reporter_ref.as_ref(), MissingPersonKind::Reporter);
                let reporter_avatar = Signal::stored(avatar_image(reporter_view.avatar.as_ref()));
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
                let work_id_ref = report.work_id.clone();
                let revision_id_ref = report.revision_id.clone();
                let comment_id_ref = report.comment_id.clone();
                let report_id_ref = report.report_id.clone();
                let current_report_path = (lane == ReportLane::Escalated)
                    .then(|| super::state::detail_href(lane, &report.report_id));
                let work_href = report.work_id.as_ref().map(|w| {
                    with_report_return(
                        &format!("/moderation/works/{w}"),
                        current_report_path.as_deref(),
                    )
                });
                let comment_href = report.comment_id.as_ref().map(|c| {
                    with_report_return(
                        &format!("/moderation/comments/{c}"),
                        current_report_path.as_deref(),
                    )
                });
                let moderation_href = (lane == ReportLane::Escalated)
                    .then(|| {
                        moderation_target_path(&report)
                            .map(|target| with_report_return(&target, current_report_path.as_deref()))
                    })
                    .flatten();
                let report_for_retry = report.clone();
                let report_for_empty = report.clone();
                let tv = target_view(&report);
                let has_target = report.target.is_some();
                let target_state_badge = tv.state_badge;
                let current_title_only = tv.current_title_only;
                let heading_reading = tv.uses_reading_font;
                let heading_title = tv.primary_title;
                let target_work_author = tv.work_author;
                let target_comment_author = tv.comment_author;
                let target_public_url = tv.public_work_url;
                let published_at = d.staff.new_revision_published_at.filter(|_| {
                    lane == ReportLane::Escalated && !tv.is_comment && target_public_url.is_some()
                });
                let facts_work_label = if has_target {
                    "Mở kiểm duyệt tác phẩm".to_owned()
                } else {
                    report.work_id.as_deref().map(crate::identity::short_id).unwrap_or_default()
                };
                let facts_comment_label = if has_target {
                    "Mở kiểm duyệt nhận xét".to_owned()
                } else {
                    report.comment_id.as_deref().map(crate::identity::short_id).unwrap_or_default()
                };
                let (pill_kind, pill_label) = row_kind_pill(&report);
                let reason_text = reason_label(&report.reason);
                view! {
                    <Stack gap=Space::S6>
                        <header class="vk-admin-page__header">
                            <div class="vk-admin-row__badges" id="fb-status" data-fb-status=report.status.clone()>
                                <span class="vk-admin-pill" data-kind=pill_kind>{pill_label}</span>
                                <span class="vk-admin-pill" data-kind=status_kind(&report.status)>{status_label(&report.status)}</span>
                                {target_state_badge.map(|(tone, label)| view! {
                                    <span class="vk-admin-pill" data-kind=tone>{label}</span>
                                })}
                            </div>
                            {published_at.map(|ts| view! {
                                <p id="fb-new-revision-time" class="vk-admin-summary">
                                    "Tác giả đã đăng bản mới · "<Timestamp instant=ts mode=TimeMode::Absolute />
                                </p>
                            })}
                            {current_title_only.then(|| view! {
                                <p id="fb-current-title-note" class="vk-admin-summary">"Tiêu đề hiện tại"</p>
                            })}
                            <div
                                id="feedback-detail-heading"
                                class="vk-admin-focus-anchor"
                                class:vk-admin-detail-title--reading=heading_reading
                                tabindex="-1"
                            >
                                <Heading level=HeadingLevel::H1 id="admin-page-title">{heading_title}</Heading>
                            </div>
                            {(lane == ReportLane::Escalated && (target_work_author.is_some() || target_comment_author.is_some())).then(|| view! {
                                <div id="fb-target-people" class="vk-admin-target-people">
                                    {target_comment_author.map(|commenter| {
                                        let email = author_email("fb-comment-author-email", d.staff.comment_author_email, commenter.is_deleted);
                                        view! {
                                            <div class="vk-admin-target-person">
                                                <span class="vk-admin-summary">"Người viết nhận xét"</span>
                                                {render_person_chip(commenter, None, false, None)}
                                                {email}
                                            </div>
                                        }
                                    })}
                                    {target_work_author.map(|author| {
                                        let email = author_email("fb-work-author-email", d.staff.work_author_email, author.is_deleted);
                                        let label = if tv.is_comment { "Tác giả bài viết" } else { "Tác giả" };
                                        view! {
                                            <div class="vk-admin-target-person">
                                                <span class="vk-admin-summary">{label}</span>
                                                {render_person_chip(author, None, false, None)}
                                                {email}
                                            </div>
                                        }
                                    })}
                                </div>
                            })}
                            {target_public_url.map(|url| view! {
                                <div class="vk-admin-actions">
                                    <LinkButton
                                        attr:id="fb-view-public-work"
                                        href=url
                                        variant=ButtonVariant::Tonal
                                        target=vink_ui::LinkTarget::NewTab
                                    >"Xem tác phẩm"</LinkButton>
                                </div>
                            })}
                            {(lane == ReportLane::Escalated).then(|| view! {
                                <p class="vk-admin-person__handle vk-admin-case-meta">
                                    {has_target.then(|| format!("{reason_text} · "))}
                                    <Timestamp instant=report.created_at.clone() mode=TimeMode::Absolute />
                                </p>
                            })}
                            <div id="fb-reporter" class="vk-admin-reporter">
                                <Avatar
                                    name=reporter_view.name.clone()
                                    identity_key=reporter_view.identity_key.clone()
                                    image=reporter_avatar
                                    size=AvatarSize::Small
                                    kind=AvatarKind::Account
                                    decorative=true
                                />
                                <div class="vk-admin-reporter__identity">
                                    {(lane == ReportLane::Escalated).then(|| view! {
                                        <span class="vk-admin-summary">"Người gửi báo cáo"</span>
                                    })}
                                    {match reporter_view.member_href {
                                        Some(href) => view! {
                                            <a class="vk-admin-reporter__name" href=href>{reporter_view.name}</a>
                                        }.into_any(),
                                        None => view! {
                                            <span class="vk-admin-reporter__name vk-admin-reporter__name--plain">{reporter_view.name}</span>
                                        }.into_any(),
                                    }}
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
                                    {(reporter_view.handle.is_some() || lane == ReportLane::Feedback).then(|| {
                                        let handle = reporter_view.handle.clone();
                                        let show_sep = handle.is_some() && lane == ReportLane::Feedback;
                                        view! {
                                            <p class="vk-admin-person__handle vk-admin-case-meta">
                                                {handle.map(|h| view! {
                                                    <span id="fb-reporter-handle">{h}</span>
                                                })}
                                                {show_sep.then_some(" · ")}
                                                {(lane == ReportLane::Feedback).then(|| view! {
                                                    <Timestamp instant=report.created_at.clone() mode=TimeMode::Absolute />
                                                })}
                                            </p>
                                        }
                                    })}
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
                                                        Some(event) => {
                                                            let is_viewer = viewer_for_escalation.as_deref() == Some(event.actor_id.as_str());
                                                            let actor_view = person_display(event.actor.as_ref(), MissingPersonKind::Handler);
                                                            let role = report_event_role_label(&event);
                                                            view! {
                                                                <Text role=TypeRole::Body>
                                                                    {if event.reason.trim().is_empty() { "Người chuyển lên không ghi lý do.".to_string() } else { event.reason.clone() }}
                                                                </Text>
                                                                {render_person_chip(actor_view, role, is_viewer, Some(event.created_at.clone()))}
                                                            }.into_any()
                                                        }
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
                                                    let link_class = (!has_target).then_some("vk-admin-code");
                                                    view! {
                                                        <dt>"Tác phẩm"</dt>
                                                        <dd><a id="fb-goto-work" class=link_class href=href>{facts_work_label}</a></dd>
                                                    }
                                                })}
                                                {comment_href.map(|href| {
                                                    let link_class = (!has_target).then_some("vk-admin-code");
                                                    view! {
                                                        <dt>"Nhận xét"</dt>
                                                        <dd><a id="fb-goto-comment" class=link_class href=href>{facts_comment_label}</a></dd>
                                                    }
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
                                            <div id="fb-actions-heading" class="vk-admin-focus-anchor" tabindex="-1">
                                                <Heading level=HeadingLevel::H2 role=TypeRole::Title id="fb-actions-title">"Kết luận"</Heading>
                                            </div>
                                            <div id="fb-outcome" class="vk-admin-focus-anchor" tabindex="-1" role="status" aria-live="polite">
                                                <Show when=move || !stale.get()>
                                                    <ActionNoticeView id="fb-notice" notice=notice on_reconcile=Callback::new(move |_| reload()) />
                                                </Show>
                                            </div>
                                            {move || resolve_err.get().map(|message| view! {
                                                <div id="fb-resolve-error" class="vk-admin-focus-anchor" tabindex="-1">
                                                    <InlineNotice tone=Tone::Error message />
                                                </div>
                                            })}
                                            {if recused {
                                                view! {
                                                    <p id="fb-recused" class="vk-admin-summary">
                                                        "Bạn là người gửi. Cần quản trị viên khác kết luận."
                                                    </p>
                                                }.into_any()
                                            } else if open {
                                                let render_reason_field = move |label: &'static str| {
                                                    view! {
                                                        <div class="vk-admin-decision__field">
                                                            <TextArea
                                                                id="fb-resolve-reason"
                                                                label=label
                                                                variant=FieldVariant::Underline
                                                                value=reason
                                                                required=true
                                                                rows=3
                                                                mode=field_mode
                                                                error=reason_err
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
                                                        </div>
                                                    }
                                                };
                                                if lane == ReportLane::Feedback {
                                                    view! {
                                                        <div class="vk-admin-decision__form">
                                                            {render_reason_field("Lý do kết luận")}
                                                            <div class="vk-admin-decision__actions">
                                                                <Button
                                                                    id="fb-action-actioned"
                                                                    variant=ButtonVariant::Filled
                                                                    state=disposition_button_state(StaffReportDisposition::Actioned)
                                                                    on_press=move |_| submit(StaffReportDisposition::Actioned)
                                                                >"Ghi đã xử lý"</Button>
                                                                <Button
                                                                    id="fb-action-dismissed"
                                                                    variant=ButtonVariant::Text
                                                                    state=disposition_button_state(StaffReportDisposition::Dismissed)
                                                                    on_press=move |_| submit(StaffReportDisposition::Dismissed)
                                                                >"Bỏ qua báo cáo"</Button>
                                                            </div>
                                                        </div>
                                                    }.into_any()
                                                } else {
                                                    let retry_btn_state = Signal::derive(move || {
                                                        if busy.get() {
                                                            ActionState::disabled("Đang ghi kết luận")
                                                        } else if stale.get() || loading.get() {
                                                            ActionState::Disabled { reason: None }
                                                        } else {
                                                            ActionState::Enabled
                                                        }
                                                    });
                                                    let open_dismiss_state = Signal::derive(move || {
                                                        if busy.get() || stale.get() || loading.get() {
                                                            ActionState::Disabled { reason: None }
                                                        } else {
                                                            ActionState::Enabled
                                                        }
                                                    });
                                                    let viewer_id = viewer.clone();
                                                    let moderation_href = moderation_href.clone();
                                                    let report_for_retry = report_for_retry.clone();
                                                    let report_for_empty = report_for_empty.clone();
                                                    view! {
                                                        <div class="vk-admin-decision__form">
                                                            {move || match candidates.get() {
                                                                Candidates::Idle | Candidates::Loading => {
                                                                    view! {
                                                                        <p id="fb-candidates" data-state="loading" class="vk-admin-summary" role="status">
                                                                            "Đang tải quyết định…"
                                                                        </p>
                                                                        {move || if dismiss_open.get() {
                                                                            view! {
                                                                                {render_reason_field("Lý do bỏ qua")}
                                                                                <div class="vk-admin-decision__actions">
                                                                                    <Button
                                                                                        id="fb-action-dismissed"
                                                                                        variant=ButtonVariant::Filled
                                                                                        state=disposition_button_state(StaffReportDisposition::Dismissed)
                                                                                        on_press=move |_| submit(StaffReportDisposition::Dismissed)
                                                                                    >"Bỏ qua báo cáo"</Button>
                                                                                    <Button
                                                                                        id="fb-cancel-dismiss"
                                                                                        variant=ButtonVariant::Text
                                                                                        state=open_dismiss_state
                                                                                        on_press=move |_| { dismiss_open.set(false); focus_element("fb-open-dismiss"); }
                                                                                    >"Thôi"</Button>
                                                                                </div>
                                                                            }.into_any()
                                                                        } else {
                                                                            view! {
                                                                                <div class="vk-admin-decision__actions">
                                                                                    <Button
                                                                                        id="fb-open-dismiss"
                                                                                        variant=ButtonVariant::Text
                                                                                        state=open_dismiss_state
                                                                                        on_press=move |_| {
                                                                                            dismiss_open.set(true);
                                                                                            focus_element("fb-resolve-reason");
                                                                                        }
                                                                                    >"Bỏ qua báo cáo"</Button>
                                                                                </div>
                                                                            }.into_any()
                                                                        }}
                                                                    }.into_any()
                                                                }
                                                                Candidates::Failed => {
                                                                    let retry_report = report_for_retry.clone();
                                                                    view! {
                                                                        <div id="fb-candidates" data-state="failed">
                                                                            <InlineNotice tone=Tone::Error message="Chưa tải được quyết định." />
                                                                        </div>
                                                                        {move || if dismiss_open.get() {
                                                                            view! {
                                                                                {render_reason_field("Lý do bỏ qua")}
                                                                                <div class="vk-admin-decision__actions">
                                                                                    <Button
                                                                                        id="fb-action-dismissed"
                                                                                        variant=ButtonVariant::Filled
                                                                                        state=disposition_button_state(StaffReportDisposition::Dismissed)
                                                                                        on_press=move |_| submit(StaffReportDisposition::Dismissed)
                                                                                    >"Bỏ qua báo cáo"</Button>
                                                                                    <Button
                                                                                        id="fb-cancel-dismiss"
                                                                                        variant=ButtonVariant::Text
                                                                                        state=open_dismiss_state
                                                                                        on_press=move |_| { dismiss_open.set(false); focus_element("fb-open-dismiss"); }
                                                                                    >"Thôi"</Button>
                                                                                </div>
                                                                            }.into_any()
                                                                        } else {
                                                                            let retry_report = retry_report.clone();
                                                                            view! {
                                                                                <div class="vk-admin-decision__actions">
                                                                                    <Button
                                                                                        id="fb-candidates-retry"
                                                                                        variant=ButtonVariant::Tonal
                                                                                        state=retry_btn_state
                                                                                        on_press=move |_| load_candidates(retry_report.clone())
                                                                                    >"Thử lại"</Button>
                                                                                    <Button
                                                                                        id="fb-open-dismiss"
                                                                                        variant=ButtonVariant::Text
                                                                                        state=open_dismiss_state
                                                                                        on_press=move |_| {
                                                                                            dismiss_open.set(true);
                                                                                            focus_element("fb-resolve-reason");
                                                                                        }
                                                                                    >"Bỏ qua báo cáo"</Button>
                                                                                </div>
                                                                            }.into_any()
                                                                        }}
                                                                    }.into_any()
                                                                }
                                                                Candidates::Ready(list) if list.is_empty() && can_content_changed => {
                                                                    let changed_msg = content_changed_summary_copy(&report_for_empty);
                                                                    view! {
                                                                        <p id="fb-candidates" data-state="content-changed" data-count="0" class="vk-admin-summary">
                                                                            {changed_msg}
                                                                        </p>
                                                                        {render_reason_field("Lý do kết luận")}
                                                                        <div class="vk-admin-decision__actions">
                                                                            <Button
                                                                                id="fb-action-content-changed"
                                                                                variant=ButtonVariant::Filled
                                                                                state=disposition_button_state(StaffReportDisposition::ContentChanged)
                                                                                on_press=move |_| submit(StaffReportDisposition::ContentChanged)
                                                                            >"Đóng do nội dung đã thay đổi"</Button>
                                                                            <Button
                                                                                id="fb-action-dismissed"
                                                                                variant=ButtonVariant::Text
                                                                                state=disposition_button_state(StaffReportDisposition::Dismissed)
                                                                                on_press=move |_| submit(StaffReportDisposition::Dismissed)
                                                                            >"Bỏ qua báo cáo"</Button>
                                                                        </div>
                                                                    }.into_any()
                                                                }
                                                                Candidates::Ready(list) if list.is_empty() => {
                                                                    let empty_msg = no_decision_copy(&report_for_empty);
                                                                    let mod_href = moderation_href.clone();
                                                                    view! {
                                                                        <p id="fb-candidates" data-state="empty" data-count="0" class="vk-admin-summary">
                                                                            {empty_msg}
                                                                        </p>
                                                                        {move || if dismiss_open.get() {
                                                                            view! {
                                                                                {render_reason_field("Lý do bỏ qua")}
                                                                                <div class="vk-admin-decision__actions">
                                                                                    <Button
                                                                                        id="fb-action-dismissed"
                                                                                        variant=ButtonVariant::Filled
                                                                                        state=disposition_button_state(StaffReportDisposition::Dismissed)
                                                                                        on_press=move |_| submit(StaffReportDisposition::Dismissed)
                                                                                    >"Bỏ qua báo cáo"</Button>
                                                                                    <Button
                                                                                        id="fb-cancel-dismiss"
                                                                                        variant=ButtonVariant::Text
                                                                                        state=open_dismiss_state
                                                                                        on_press=move |_| { dismiss_open.set(false); focus_element("fb-open-dismiss"); }
                                                                                    >"Thôi"</Button>
                                                                                </div>
                                                                            }.into_any()
                                                                        } else {
                                                                            let link_href = mod_href.clone();
                                                                            view! {
                                                                                <div class="vk-admin-decision__actions">
                                                                                    {link_href.map(|href| {
                                                                                        view! {
                                                                                            <div id="fb-open-moderation" class="vk-admin-decision__link">
                                                                                                <LinkButton href variant=ButtonVariant::Filled>
                                                                                                    "Mở trang kiểm duyệt"
                                                                                                </LinkButton>
                                                                                            </div>
                                                                                        }
                                                                                    })}
                                                                                    <Button
                                                                                        id="fb-open-dismiss"
                                                                                        variant=ButtonVariant::Text
                                                                                        state=open_dismiss_state
                                                                                        on_press=move |_| {
                                                                                            dismiss_open.set(true);
                                                                                            focus_element("fb-resolve-reason");
                                                                                        }
                                                                                    >"Bỏ qua báo cáo"</Button>
                                                                                </div>
                                                                            }.into_any()
                                                                        }}
                                                                    }.into_any()
                                                                }
                                                                Candidates::Ready(list) if list.len() == 1 => {
                                                                    let item = list[0].clone();
                                                                    let is_viewer = viewer_id.as_deref().is_some_and(|me| {
                                                                        item.actor_id.as_deref() == Some(me)
                                                                    });
                                                                    let actor_id = item.actor_id.unwrap_or_default();
                                                                    view! {
                                                                        <div id="fb-candidates" class="vk-admin-decision-card" data-state="ready" data-count="1" data-tone="ok">
                                                                            <b class="vk-admin-decision-card__title">
                                                                                <Icon name=IconName::Check />
                                                                                <span>{item.action_label}</span>
                                                                            </b>
                                                                            {actor_row(
                                                                                item.actor,
                                                                                actor_id,
                                                                                is_viewer,
                                                                                item.actor_role,
                                                                                item.occurred_at,
                                                                            )}
                                                                        </div>
                                                                        {render_reason_field("Lý do kết luận")}
                                                                        <div class="vk-admin-decision__actions">
                                                                            <Button
                                                                                id="fb-action-actioned"
                                                                                variant=ButtonVariant::Filled
                                                                                state=disposition_button_state(StaffReportDisposition::Actioned)
                                                                                on_press=move |_| submit(StaffReportDisposition::Actioned)
                                                                            >"Ghi đã xử lý"</Button>
                                                                            <Button
                                                                                id="fb-action-dismissed"
                                                                                variant=ButtonVariant::Text
                                                                                state=disposition_button_state(StaffReportDisposition::Dismissed)
                                                                                on_press=move |_| submit(StaffReportDisposition::Dismissed)
                                                                            >"Bỏ qua báo cáo"</Button>
                                                                        </div>
                                                                    }.into_any()
                                                                }
                                                                Candidates::Ready(list) => {
                                                                    let count = list.len().to_string();
                                                                    let me = viewer_id.clone();
                                                                    let options = list
                                                                        .iter()
                                                                        .map(|item| {
                                                                            let is_viewer = me.as_deref().is_some_and(|v| {
                                                                                item.actor_id.as_deref() == Some(v)
                                                                            });
                                                                            ChoiceOption::new(
                                                                                item.version.to_string(),
                                                                                candidate_option_label(item, is_viewer),
                                                                            )
                                                                        })
                                                                        .collect::<Vec<_>>();
                                                                    let picked = Signal::derive(move || {
                                                                        selected_candidate.get().map(|v| v.to_string())
                                                                    });
                                                                    let on_pick = Callback::new(move |val: String| {
                                                                        if let Ok(version) = val.parse::<i64>() {
                                                                            selected_candidate.set(Some(version));
                                                                            resolve_err.set(None);
                                                                        }
                                                                    });
                                                                    view! {
                                                                        <div class="vk-admin-decision-picker" data-state="ready" data-count=count>
                                                                            <RadioGroup
                                                                                id="fb-candidates"
                                                                                legend="Chọn quyết định làm căn cứ"
                                                                                options=options
                                                                                value=picked
                                                                                disabled=locked
                                                                                on_change=on_pick
                                                                            />
                                                                        </div>
                                                                        {render_reason_field("Lý do kết luận")}
                                                                        <div class="vk-admin-decision__actions">
                                                                            <Button
                                                                                id="fb-action-actioned"
                                                                                variant=ButtonVariant::Filled
                                                                                state=disposition_button_state(StaffReportDisposition::Actioned)
                                                                                on_press=move |_| submit(StaffReportDisposition::Actioned)
                                                                            >"Ghi đã xử lý"</Button>
                                                                            <Button
                                                                                id="fb-action-dismissed"
                                                                                variant=ButtonVariant::Text
                                                                                state=disposition_button_state(StaffReportDisposition::Dismissed)
                                                                                on_press=move |_| submit(StaffReportDisposition::Dismissed)
                                                                            >"Bỏ qua báo cáo"</Button>
                                                                        </div>
                                                                    }.into_any()
                                                                }
                                                            }}
                                                        </div>
                                                    }.into_any()
                                                }
                                            } else {
                                                let result_tone = if report.status == "actioned" { "ok" } else { "neutral" };
                                                let viewer_id = viewer.clone();
                                                view! {
                                                    <Stack gap=Space::S3>
                                                        {move || conflict_unwritten.get().then(|| view! {
                                                            <div id="fb-conflict-unwritten">
                                                                <InlineNotice tone=Tone::Warning message="Kết luận của bạn chưa được ghi." />
                                                            </div>
                                                        })}
                                                        <div id="fb-resolution" class="vk-admin-result-card vk-admin-focus-anchor" data-tone=result_tone tabindex="-1">
                                                            {match closing {
                                                                Some(event) => {
                                                                    let is_actioned = event.disposition == "actioned";
                                                                    let is_viewer = viewer_id.as_deref() == Some(event.actor_id.as_str());
                                                                    let role = report_event_role_label(&event).map(|_| "moderator".to_owned());
                                                                    view! {
                                                                        <b class="vk-admin-result-card__title">
                                                                            {is_actioned.then(|| view! { <Icon name=IconName::Check /> })}
                                                                            <span>{closed_disposition_title(&event.disposition)}</span>
                                                                        </b>
                                                                        {actor_row(
                                                                            event.actor,
                                                                            event.actor_id,
                                                                            is_viewer,
                                                                            role,
                                                                            event.created_at,
                                                                        )}
                                                                        <p class="vk-admin-result-card__note">
                                                                            {event.reason}
                                                                        </p>
                                                                    }.into_any()
                                                                }
                                                                None => view! {
                                                                    <b class="vk-admin-result-card__title">
                                                                        <span>{status_label(&report.status)}</span>
                                                                    </b>
                                                                }.into_any(),
                                                            }}
                                                        </div>

                                                        {move || unsent_draft.get().map(|draft_text| {
                                                            let note = NodeRef::<html::P>::new();
                                                            view! {
                                                            <details id="fb-unsent-draft" class="vk-admin-draft-card" open>
                                                                <summary class="vk-admin-draft-card__summary">
                                                                    <span>"Lý do bạn đang viết"</span>
                                                                    <Icon name=IconName::ExpandMore />
                                                                </summary>
                                                                <div class="vk-admin-draft-card__body">
                                                                    <p id="fb-draft-note" class="vk-admin-draft-card__text vk-admin-focus-anchor" tabindex="-1" node_ref=note>{draft_text.clone()}</p>
                                                                    <div class="vk-admin-actions">
                                                                        <Button
                                                                            id="fb-copy-draft"
                                                                            variant=ButtonVariant::Text
                                                                            leading=IconName::ContentCopy
                                                                            on_press=move |_| copy_draft_to_clipboard(draft_text.clone(), note, copy_status)
                                                                        >"Sao chép"</Button>
                                                                    </div>
                                                                    {move || copy_status.get().map(|msg| view! {
                                                                        <p class="vk-admin-summary" role="status">{msg}</p>
                                                                    })}
                                                                </div>
                                                            </details>
                                                            }
                                                        })}

                                                        <div class="vk-admin-decision__actions">
                                                            <Button
                                                                id="fb-back-list"
                                                                variant=ButtonVariant::Tonal
                                                                leading=IconName::ArrowBack
                                                                on_press=move |_| go_back()
                                                            >"Về danh sách"</Button>
                                                        </div>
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
                                                            let is_viewer = viewer_for_history.as_deref() == Some(event.actor_id.as_str());
                                                            let actor_view = person_display(event.actor.as_ref(), MissingPersonKind::Handler);
                                                            let role = report_event_role_label(&event);
                                                            view! {
                                                                <li class="vk-admin-timeline__item" data-fb-event=event.version.to_string() data-fb-disposition=event.disposition.clone()>
                                                                    <span class="vk-admin-timeline__track" aria-hidden="true">
                                                                        <span class="vk-admin-timeline__dot" data-tone=dot_tone></span>
                                                                        <span class="vk-admin-timeline__line"></span>
                                                                    </span>
                                                                    <div class="vk-admin-timeline__body">
                                                                        <div class="vk-admin-event__head">
                                                                            <strong>{disposition_label(&event.disposition)}</strong>
                                                                            <span class="vk-admin-event__time">
                                                                                <Timestamp instant=event.created_at.clone() mode=TimeMode::Absolute />
                                                                            </span>
                                                                        </div>
                                                                        <div class="vk-admin-event__prov">
                                                                            {render_person_chip(actor_view, role, is_viewer, None)}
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
