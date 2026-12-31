//! `/moderation/cases/:case_id`: work moderation case detail, snapshot, claim/release/escalate/
//! takeover/conclude (version-fenced CAS), internal notes, and revision-scoped work history.

mod bot;

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonKind, ButtonVariant, ChoiceOption, FieldVariant, Heading,
    HeadingLevel, Icon, IconName, InlineNotice, LoadingView, RadioGroup, Radius, Space, Stack,
    Surface, SurfaceTone, TextArea, TextField, TextInput, Tone, TypeRole,
};

use super::shared::{
    ActionNotice, ActionNoticeView, AskDialog, LoadErrorView, LoadProblem, StaleBanner, StaleNote,
    WorkHistorySection,
};
use super::state::{
    CaseConclusionError, InFlightGuard, MAX_DECISION_REASON, MAX_INTERNAL_NOTE, case_origin_label,
    case_state_label, decision_request, group_work_history, internal_note_error,
};
use super::{ModerationBackLink, ModerationStore, navigate_back_from_moderation};
use crate::api::{self, CaseVerdict, Failure};
use crate::ask::Ask;
use crate::drafts::Drafts;
use crate::feedback::FeedbackStore;
use crate::feedback::state::with_report_return;
use crate::session::Gate;

fn decision_options(illustrated: bool) -> Vec<ChoiceOption> {
    let mut approval = ChoiceOption::new("approve", "Công khai bản gửi này");
    approval.disabled = illustrated;
    vec![
        approval,
        ChoiceOption::new("reject", "Không công khai bản gửi này"),
    ]
}

fn place(case_id: &str) -> String {
    format!("/moderation/cases/{case_id}")
}

// An intervention can also target an already public revision. Only that exact
// revision and decision version are policy-only (N13). Ordinary submissions need no
// extra read. Keep both reads behind the page's single ticket and session check.
async fn case_with_public_target(cid: &str) -> Result<(api::CaseDetail, bool), Failure> {
    let case = api::get_work_case(cid).await?;
    let public = if case.id == cid
        && case.viewer_is_admin
        && case.author_kind.as_deref() == Some("bot")
        && case.origin == "reviewer_intervention"
        && case.state == "claimed"
    {
        match api::get_work_post_review(&case.work_id).await {
            Ok(pin) => {
                case.revision_id.as_ref() == Some(&pin.expected_revision_id)
                    && case.decision_version == pin.expected_decision_version
            }
            Err(Failure::NotFound) => false,
            Err(error) => return Err(error),
        }
    } else {
        false
    };
    Ok((case, public))
}

#[component]
pub fn WorkCasePage() -> impl IntoView {
    let store = ModerationStore::get();
    let fb_store = FeedbackStore::get();
    let navigate = StoredValue::new_local(use_navigate());
    let params = use_params_map();
    let case_id = Memo::new(move |_| params.with(|p| p.get("case_id").unwrap_or_default()));
    let return_report = super::report_return();

    let detail = RwSignal::new(None::<api::CaseDetail>);
    let public_target = StoredValue::new(false);
    let history = RwSignal::new(None::<api::ModerationHistory>);
    let loading = RwSignal::new(false);
    let load_error = RwSignal::new(None::<LoadProblem>);
    let stale = RwSignal::new(false);
    let action_notice = RwSignal::new(None::<ActionNotice>);
    let in_flight = RwSignal::new(InFlightGuard::default());
    // A read is applied only if it is still the latest one for this page (ABA-safe).
    let read_seq = StoredValue::new(0_u64);

    let note_input = RwSignal::new(String::new());
    let note_error = RwSignal::new(None::<String>);

    // R2 06/13 decision card: pick an outcome, give a policy reason only when rejecting.
    let choice = RwSignal::new(None::<String>);
    let choice_error = RwSignal::new(None::<String>);
    let reason_input = RwSignal::new(String::new());
    let reason_error = RwSignal::new(None::<String>);

    let reason_kind = RwSignal::new(None::<String>);
    let kind_error = RwSignal::new(None::<String>);
    let raised = RwSignal::new(false);
    let history_failed = RwSignal::new(false);
    let busy = Signal::derive(move || in_flight.with(InFlightGuard::busy));
    let locked = Signal::derive(move || stale.get() || busy.get() || loading.get());

    let drafts = Drafts::get();
    let dialog_spec = RwSignal::new(None::<Ask>);
    // Unsent text of this case returns after signing in again; the effect below must not clear it.
    let kept = move |field: &'static str| {
        Signal::derive(move || Some(format!("{}#{field}", place(&case_id.get()))))
    };
    drafts.keep(kept("note"), note_input);
    drafts.keep(kept("message"), reason_input);

    let load_case = move |cid: String, focus: Option<&'static str>| {
        if cid.is_empty() || busy.get_untracked() {
            return;
        }
        let Some(scope) = store.session.scope() else {
            return;
        };
        let seq = read_seq.get_value() + 1;
        read_seq.set_value(seq);
        loading.set(true);
        load_error.set(None);
        if focus.is_some()
            && !action_notice
                .with_untracked(|n| n.as_ref().is_some_and(|n| n.tone == Tone::Success))
        {
            action_notice.set(None);
        }
        leptos::task::spawn_local(async move {
            let reply = case_with_public_target(&cid).await;
            if loading.is_disposed()
                || store.session.scope().as_ref() != Some(&scope)
                || case_id.get_untracked() != cid
                || read_seq.get_value() != seq
            {
                return;
            }
            if let Err(ref err) = reply
                && err.ends_session()
            {
                store.session.refused(err);
                return;
            }
            let (case, public) = match reply {
                Ok((case, public)) if case.id == cid && case.viewer_is_admin => (case, public),
                Ok(_) => {
                    loading.set(false);
                    detail.set(None);
                    history.set(None);
                    load_error.set(Some(LoadProblem::from(&Failure::Forbidden)));
                    return;
                }
                Err(err) => {
                    // A rejected or withdrawn snapshot can leave read scope. Only its exact
                    // Staff history event can distinguish a verdict from a withdrawal.
                    if let Some(mut old) = detail.get_untracked()
                        && err == Failure::NotFound
                        && old.id == cid
                    {
                        old.state = "concluded".into();
                        old.document = None;
                        old.images.clear();
                        old.notes.clear();
                        (old, false)
                    } else {
                        loading.set(false);
                        detail.set(None);
                        history.set(None);
                        load_error.set(Some(LoadProblem::from(&err)));
                        return;
                    }
                }
            };
            let bot = case.author_kind.as_deref() == Some("bot");
            raised.set(
                bot && case.state == "queued"
                    && case.review_level.as_deref() == Some("admin")
                    && detail.with_untracked(|d| {
                        d.as_ref()
                            .is_some_and(|prev| prev.review_level.as_deref() == Some("moderator"))
                    }),
            );
            if bot && matches!(case.state.as_str(), "concluded" | "closed") {
                store.evict_case(&cid);
            }
            let work_id = case.work_id.clone();
            history.set(None);
            history_failed.set(false);
            public_target.set_value(public);
            detail.set(Some(case));
            stale.set(false);
            loading.set(false);
            if bot && let Some(id) = focus {
                crate::focus_target(id);
            }
            let reply = api::get_work_history(&work_id).await;
            if history.is_disposed()
                || store.session.scope().as_ref() != Some(&scope)
                || case_id.get_untracked() != cid
                || read_seq.get_value() != seq
            {
                return;
            }
            match reply {
                Ok(h) if h.work_id == work_id => history.set(Some(h)),
                Err(err) if err.ends_session() => store.session.refused(&err),
                _ => history_failed.set(true),
            }
        });
    };

    Effect::new(move |_| {
        let cid = case_id.get();
        detail.set(None);
        history.set(None);
        stale.set(false);
        action_notice.set(None);
        load_error.set(None);
        note_error.set(None);
        choice.set(None);
        reason_kind.set(None);
        kind_error.set(None);
        choice_error.set(None);
        reason_error.set(None);
        dialog_spec.set(None);
        in_flight.update(InFlightGuard::clear);
        load_case(cid, None);
    });

    let go_back = move || {
        navigate_back_from_moderation(return_report.get_untracked(), fb_store, store, &move |to| {
            navigate.with_value(|nav| nav(to, Default::default()));
        });
    };

    let finish_write = move |cid: String, result: Result<String, Failure>, close_dialog: bool| {
        if close_dialog {
            dialog_spec.set(None);
        }
        let bot = detail.with_untracked(|d| {
            d.as_ref()
                .is_some_and(|c| c.author_kind.as_deref() == Some("bot"))
        });
        match result {
            Ok(msg) => {
                stale.set(false);
                drafts.forget_dialogs(&place(&cid));
                action_notice.set(Some(ActionNotice {
                    tone: Tone::Success,
                    message: msg,
                    reconcile: false,
                }));
                load_case(cid, Some("work-actions-title"));
            }
            Err(err) if err.ends_session() => {
                store.session.refused(&err);
            }
            Err(Failure::AuthorSuspended) if bot => {
                // Re-read the authoritative standing; never replay the approval.
                stale.set(true);
                load_case(cid, Some("work-approval-block"));
            }
            Err(err) if bot => {
                let uncertain = err.write_outcome_uncertain();
                let conflict = err.is_stale_lock()
                    || matches!(
                        err,
                        Failure::NotClaimant
                            | Failure::EscalatedToAdmin
                            | Failure::Forbidden
                            | Failure::Recused
                            | Failure::AccountDisabled
                    );
                stale.set(uncertain || conflict);
                action_notice.set(Some(ActionNotice {
                    tone: Tone::Warning,
                    message: if uncertain {
                        "Chưa rõ đã gửi được chưa. Chữ bạn viết vẫn còn.".into()
                    } else if conflict {
                        "Người khác vừa xử lý bài này. Chữ bạn viết vẫn còn.".into()
                    } else {
                        err.message()
                    },
                    reconcile: uncertain,
                }));
                crate::focus_target("work-action-notice");
            }
            Err(err) if err.write_outcome_uncertain() => {
                stale.set(true);
                action_notice.set(Some(ActionNotice {
                    tone: Tone::Warning,
                    message: "Chưa rõ lệnh trên ca đã lưu hay chưa. Bấm “Đọc lại” để đối chiếu trạng thái máy chủ.".into(),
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

    // Even an Enter on a form or a dialog that was already open must obey the fence.
    let writable = move || {
        if locked.get_untracked() {
            return None;
        }
        let case = detail.get_untracked()?;
        (case.id == case_id.get_untracked()
            && case.viewer_is_admin
            && matches!(case.state.as_str(), "claimed" | "queued" | "escalated"))
        .then_some(case)
    };
    let finish = move |ticket: &super::state::WriteTicket, cid: &str| {
        case_id.get_untracked() == cid && in_flight.try_update(|g| g.finish(ticket)) == Some(true)
    };

    let run_claim = move |_| {
        let Some(case) = writable() else {
            return;
        };
        let Some(scope) = store.session.scope() else {
            return;
        };
        let mut ticket = None;
        in_flight.update(|g| ticket = g.begin(&case.id));
        let Some(ticket) = ticket else { return };
        action_notice.set(None);
        let cid = case.id.clone();
        let ver = case.version;
        leptos::task::spawn_local(async move {
            let reply = api::claim_work_case(&cid, ver).await;
            if in_flight.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                return;
            }
            if !finish(&ticket, &cid) {
                return;
            }
            let mapped = reply.map(|_| "Đã nhận duyệt bài này.".to_owned());
            finish_write(cid, mapped, false);
        });
    };

    let run_release = move || {
        let Some(case) = writable() else {
            return;
        };
        let Some(scope) = store.session.scope() else {
            return;
        };
        let mut ticket = None;
        in_flight.update(|g| ticket = g.begin(&case.id));
        let Some(ticket) = ticket else { return };
        action_notice.set(None);
        let cid = case.id.clone();
        let ver = case.version;
        leptos::task::spawn_local(async move {
            let reply = api::release_work_case(&cid, ver).await;
            if in_flight.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                return;
            }
            if !finish(&ticket, &cid) {
                return;
            }
            if reply.is_ok() {
                reason_input.set(String::new());
            }
            let mapped = reply.map(|_| "Đã trả bài về hàng chờ.".to_owned());
            finish_write(cid, mapped, true);
        });
    };
    // Only a typed message is worth a question; without one the case goes back at once.
    let ask_release = move |_| {
        if locked.get_untracked() {
            return;
        }
        if reason_input.with_untracked(|text| text.trim().is_empty()) {
            run_release();
        } else {
            dialog_spec.set(Some(Ask::Release));
        }
    };

    let run_escalate = move |_| {
        let Some(case) = writable() else {
            return;
        };
        let Some(scope) = store.session.scope() else {
            return;
        };
        let mut ticket = None;
        in_flight.update(|g| ticket = g.begin(&case.id));
        let Some(ticket) = ticket else { return };
        action_notice.set(None);
        let cid = case.id.clone();
        let ver = case.version;
        leptos::task::spawn_local(async move {
            let reply = api::escalate_work_case(&cid, ver).await;
            if in_flight.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                return;
            }
            if !finish(&ticket, &cid) {
                return;
            }
            let mapped = reply.map(|_| "Đã chuyển cho Admin.".to_owned());
            finish_write(cid, mapped, false);
        });
    };

    let run_conclude = move |_| {
        let Some(case) = writable() else {
            return;
        };
        if case.claimed_by.as_ref() != store.session.principal().as_ref() {
            return;
        }
        let raw_reason = reason_input.get_untracked();
        let selected_kind = reason_kind.get_untracked();
        let kind = if public_target.get_value() {
            Some("policy")
        } else {
            selected_kind.as_deref()
        };
        let request =
            match decision_request(&case, choice.get_untracked().as_deref(), kind, &raw_reason) {
                Ok(request) => request,
                Err(CaseConclusionError::NoChoice) => {
                    choice_error.set(Some("Chọn kết quả cho bản gửi.".into()));
                    return;
                }
                Err(CaseConclusionError::NoKind) => {
                    kind_error.set(Some("Chọn loại lý do.".into()));
                    crate::focus_target("work-reason-kind-policy");
                    return;
                }
                Err(CaseConclusionError::Reason(message)) => {
                    reason_error.set(Some(message.into()));
                    if case.author_kind.as_deref() == Some("bot") {
                        crate::focus_target("work-author-message");
                    }
                    return;
                }
                Err(CaseConclusionError::Blocked) => return,
            };
        let Some(scope) = store.session.scope() else {
            return;
        };
        let mut ticket = None;
        in_flight.update(|g| ticket = g.begin(&case.id));
        let Some(ticket) = ticket else { return };
        action_notice.set(None);
        let cid = case.id.clone();
        let verdict = request.verdict;
        leptos::task::spawn_local(async move {
            let reply = api::conclude_work_case(&cid, request).await;
            if in_flight.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                return;
            }
            if !finish(&ticket, &cid) {
                return;
            }
            if reply.is_ok() {
                store.evict_case(&cid);
                if reason_input.get_untracked() == raw_reason {
                    reason_input.set(String::new());
                }
                if let Some(mut cur) = detail.get_untracked() {
                    cur.state = "concluded".into();
                    detail.set(Some(cur));
                }
            }
            let mapped = reply.map(|_| match verdict {
                CaseVerdict::Approved => "Đã duyệt bài.".to_string(),
                CaseVerdict::Rejected => "Đã từ chối bài.".to_string(),
            });
            finish_write(cid, mapped, false);
        });
    };

    // Takeover names who loses the case. The App sends an id, so the name is read when asked.
    let ask_takeover = move |_| {
        if locked.get_untracked() {
            return;
        }
        let Some((cid, holder)) =
            detail.with_untracked(|d| d.as_ref().map(|c| (c.id.clone(), c.claimed_by.clone())))
        else {
            return;
        };
        let (Some(holder), Some(scope)) = (holder, store.session.scope()) else {
            dialog_spec.set(Some(Ask::TakeOver(None)));
            return;
        };
        let mut ticket = None;
        in_flight.update(|g| ticket = g.begin(&cid));
        let Some(ticket) = ticket else { return };
        leptos::task::spawn_local(async move {
            let reply = api::find_member_by_id(&holder).await;
            if in_flight.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                return;
            }
            let mut current = false;
            in_flight.update(|g| current = g.finish(&ticket));
            if !current || case_id.get_untracked() != cid {
                return;
            }
            match reply {
                Err(err) if err.ends_session() => store.session.refused(&err),
                reply => {
                    let name = reply
                        .ok()
                        .flatten()
                        .map_or_else(|| "Người đang duyệt".to_owned(), |m| m.display_name);
                    dialog_spec.set(Some(Ask::TakeOver(Some(name))));
                }
            }
        });
    };

    let on_dialog_submit = Callback::new(move |reason: String| {
        if dialog_spec.with_untracked(|ask| matches!(ask, Some(Ask::Release))) {
            run_release();
            return;
        }
        let Some(case) = writable() else {
            return;
        };
        let Some(scope) = store.session.scope() else {
            return;
        };
        let mut ticket = None;
        in_flight.update(|g| ticket = g.begin(&case.id));
        let Some(ticket) = ticket else { return };
        let cid = case.id.clone();
        let ver = case.version;
        leptos::task::spawn_local(async move {
            let mapped = api::takeover_work_case(&cid, ver, reason)
                .await
                .map(|_| "Đã tiếp quản bài này.".to_owned());
            if in_flight.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                return;
            }
            if !finish(&ticket, &cid) {
                return;
            }
            finish_write(cid, mapped, true);
        });
    });

    let on_note_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(case) = writable() else {
            return;
        };
        let raw = note_input.get_untracked();
        if let Some(msg) = internal_note_error(&raw) {
            note_error.set(Some(msg.into()));
            return;
        }
        let Some(scope) = store.session.scope() else {
            return;
        };
        let mut ticket = None;
        in_flight.update(|g| ticket = g.begin(&case.id));
        let Some(ticket) = ticket else { return };
        note_error.set(None);
        let cid = case.id.clone();
        let ver = case.version;
        let cleaned = raw.trim().to_string();
        leptos::task::spawn_local(async move {
            let reply = api::add_work_case_note(&cid, ver, cleaned).await;
            if in_flight.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                return;
            }
            if !finish(&ticket, &cid) {
                return;
            }
            if reply.is_ok() && note_input.get_untracked() == raw {
                note_input.set(String::new());
            }
            let mapped = reply.map(|_| "Đã thêm ghi chú nội bộ.".to_owned());
            finish_write(cid, mapped, false);
        });
    };

    // The same `rN` label the history card shows for this revision (R2 06: "bản gửi r3").
    let rev_label = Memo::new(move |_| {
        let rid = detail.with(|d| d.as_ref().and_then(|c| c.revision_id.clone()))?;
        history.with(|h| {
            h.as_ref().and_then(|h| {
                group_work_history(&h.events)
                    .into_iter()
                    .find(|g| g.revision_id == rid)
                    .map(|g| g.label)
            })
        })
    });

    let btn_state = Signal::derive(move || {
        if busy.get() {
            ActionState::pending("Đang lưu")
        } else if loading.get() {
            ActionState::pending("Đang đọc")
        } else if stale.get() {
            ActionState::disabled("Cần đọc lại ca trước khi gửi.")
        } else {
            ActionState::Enabled
        }
    });

    // The bot page prints the reason under its button. Here one note under the card says it.
    let card_state = Signal::derive(move || match btn_state.get() {
        ActionState::Disabled { .. } => ActionState::Disabled { reason: None },
        state => state,
    });

    let viewer_pid = move || match store.session.gate.get() {
        Gate::Active { staff, .. } => Some(staff.principal_id),
        _ => None,
    };

    let note_count = Signal::derive(move || {
        format!(
            "{}/{}",
            note_input.with(|s| s.trim().chars().count()),
            MAX_INTERNAL_NOTE
        )
    });

    view! {
        <section id="work-case-page" class="vk-admin-page" aria-labelledby="work-heading">
            <div class="vk-admin-backbar">
                <ModerationBackLink id="work-case-back" return_report on_back=Callback::new(move |_| go_back()) />
                <Button
                    id="work-case-reload"
                    variant=ButtonVariant::Tonal
                    leading=IconName::Refresh
                    state=Signal::derive(move || {
                        if loading.get() || busy.get() {
                            ActionState::pending("Đang đọc")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| load_case(case_id.get_untracked(), Some("work-actions-title"))
                >"Đọc lại ca"</Button>
            </div>

            {move || (loading.get() && detail.with(Option::is_none)).then(|| view! {
                <div class="vk-admin-loading" role="status">
                    <LoadingView />
                    <span class="vk-ui-visually-hidden">"Đang tải chi tiết ca kiểm duyệt…"</span>
                </div>
            })}

            {move || load_error.get().map(|problem| view! {
                <LoadErrorView
                    id="work-case-load-error"
                    problem
                    missing="Không tìm thấy bài đang duyệt này"
                    on_retry=Callback::new(move |_| load_case(case_id.get_untracked(), Some("work-actions-title")))
                    on_back=Callback::new(move |_| navigate.with_value(|nav| nav("/moderation", Default::default())))
                />
            })}

            {move || detail.get().map(|case| {
                let title = case
                    .title
                    .clone()
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or_else(|| "Ca kiểm duyệt tác phẩm".into());
                let is_self_author = viewer_pid().as_deref() == Some(case.author_id.as_str());
                let is_claimant = viewer_pid().as_deref() == case.claimed_by.as_deref();
                let is_open = case.state != "concluded";
                let work_href = with_report_return(
                    &format!("/moderation/works/{}", case.work_id),
                    return_report.get().as_deref(),
                );
                let illustrated = !case.images.is_empty();
                let review = super::snapshot::Review::new();
                let bot = case.author_kind.as_deref() == Some("bot");
                let doc = case.document.clone().map(|doc| {
                    if bot && !illustrated && doc.format == "markdown" {
                        let mut body = vink_patterns::markdown::Markdown::parse(&doc.source);
                        let _ = body.take_leading_title();
                        body.render(&title)
                    } else if bot && !illustrated {
                        view! { <div class="vk-admin-poem">{doc.source}</div> }.into_any()
                    } else {
                        review.render(doc, &title, format!("works/cases/{}", case.id), &case.images)
                    }
                });
                if bot {
                    return bot::page(case, title, doc, review, is_claimant, is_self_author, bot::Controls {
                        public: public_target.get_value(),
                        choice, reason_kind, kind_error, reason_input, reason_error, note_input, note_error,
                        note_count, stale, locked, btn_state, action_notice, history, history_failed, raised, return_report,
                        claim: Callback::new(run_claim),
                        release: Callback::new(ask_release),
                        takeover: Callback::new(ask_takeover),
                        conclude: Callback::new(run_conclude),
                        note: Callback::new(on_note_submit),
                        reload: Callback::new(move |()| load_case(case_id.get_untracked(), Some("work-actions-title"))),
                        back: Callback::new(move |()| go_back()),
                    }).into_any();
                }
                let notes = case.notes.clone();
                let rev_for_facts = case.revision_id.clone().unwrap_or_else(|| "—".into());
                let rev_short = crate::identity::short_id(&rev_for_facts);
                let case_short = crate::identity::short_id(&case.id);
                let rev_for_history = case.revision_id.clone().unwrap_or_default();
                let origin_pill_kind = match case.origin.as_str() {
                    "retries_exhausted" | "evaluator_uncertain" | "invalid_output" => "warn",
                    _ => "neutral",
                };

                view! {
                    <Stack gap=Space::S6>
                        <header class="vk-admin-page__header">
                            <div id="work-heading" class="vk-admin-focus-anchor" tabindex="-1">
                                <h1 id="admin-page-title" class="vk-admin-case-title">{title}</h1>
                            </div>
                            <p class="vk-admin-case-meta">
                                {format!("{} · bản gửi ", case.author_name)}
                                <strong>{move || rev_label.get().unwrap_or_else(|| rev_short.clone())}</strong>
                                {format!(" · ca {} · v{} · ", case_short, case.version)}
                                <Timestamp instant=case.created_at.clone() mode=TimeMode::Absolute />
                            </p>
                            <div class="vk-admin-row__badges">
                                <span id="work-case-state" class="vk-admin-pill" data-kind="mod">
                                    {case_state_label(&case.state)}
                                </span>
                                <span class="vk-admin-pill" data-kind=origin_pill_kind>
                                    {case_origin_label(&case.origin)}
                                </span>
                            </div>
                        </header>

                        <StaleBanner
                            id="work-stale-notice"
                            visible=stale
                            notice=action_notice
                            on_reload=Callback::new(move |_| load_case(case_id.get_untracked(), Some("work-actions-title")))
                        />

                        {is_self_author.then(|| view! {
                            <InlineNotice
                                tone=Tone::Warning
                                message="Bạn là tác giả của tác phẩm này nên không thể quyết định trên ca."
                            />
                        })}

                        <div class="vk-admin-case-grid">
                            <div class="vk-admin-case-area--text">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Bản gửi duyệt">
                                    <section id="work-snapshot" aria-labelledby="work-snapshot-title">
                                        <Stack gap=Space::S3>
                                            <Heading level=HeadingLevel::H2 role=TypeRole::Title id="work-snapshot-title">
                                                "Nội dung bản gửi duyệt"
                                            </Heading>
                                            {match doc {
                                                Some(d) => view! {
                                                    <div id="work-snapshot-body" class="vk-admin-snapshot">
                                                        {d}
                                                    </div>
                                                }.into_any(),
                                                None => view! {
                                                    <InlineNotice
                                                        tone=Tone::Info
                                                        message="Bản gửi duyệt không còn trong phạm vi đọc hoặc đã bị ẩn."
                                                    />
                                                }.into_any(),
                                            }}
                                        </Stack>
                                    </section>
                                </Surface>
                            </div>

                            <div class="vk-admin-case-area--ai">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Bộ đánh giá và thông tin ca">
                                    <Stack gap=Space::S3>
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Label>
                                            "Bộ đánh giá · chỉ để tham khảo"
                                        </Heading>
                                        {illustrated.then(|| view! { <p>"Bản có ảnh được chuyển thẳng đến người duyệt."</p> })}
                                        <p id="work-evaluator-note" class="vk-admin-summary">
                                            {case_origin_label(&case.origin)}
                                        </p>
                                    </Stack>
                                </Surface>
                            </div>

                            <div class="vk-admin-case-area--side">
                                <div class="vk-admin-case-area--dec">
                                    <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Quyết định cho bản gửi">
                                        <section id="work-case-actions" class="vk-admin-decision" aria-labelledby="work-actions-title">
                                            <Stack gap=Space::S4>
                                                {illustrated.then(|| review.readiness(false))}
                                                <Heading level=HeadingLevel::H2 role=TypeRole::Title id="work-actions-title">
                                                    {move || rev_label.get().map_or_else(
                                                        || "Quyết định cho bản gửi".to_owned(),
                                                        |rev| format!("Quyết định cho {rev}"),
                                                    )}
                                                </Heading>

                                                <ActionNoticeView
                                                    id="work-action-notice"
                                                    notice=action_notice
                                                    quiet=stale
                                                    on_reconcile=Callback::new(move |_| load_case(case_id.get_untracked(), Some("work-actions-title")))
                                                />

                                                {if !is_open {
                                                    view! {
                                                        <InlineNotice
                                                            tone=Tone::Info
                                                            message="Ca này đã được kết luận."
                                                        />
                                                    }.into_any()
                                                } else if is_self_author {
                                                    ().into_any()
                                                } else {
                                                    view! {
                                                        <div class="vk-admin-decision__actions">
                                                            {(case.state == "queued").then(|| view! {
                                                                <Button
                                                                    id="work-case-claim"
                                                                    variant=ButtonVariant::Filled
                                                                    state=card_state
                                                                    described_by="work-case-stale-note"
                                                                    describe_when=stale
                                                                    on_press=run_claim
                                                                >"Nhận ca"</Button>
                                                            })}

                                                            {(case.state == "claimed" && is_claimant).then(|| view! {
                                                                <div class="vk-admin-decision__form">
                                                                    {move || view! { <RadioGroup
                                                                        id="work-case-decision"
                                                                        legend="Kết quả cho bản gửi đang xét"
                                                                        options=decision_options(illustrated && !review.ready())
                                                                        value=choice
                                                                        required=true
                                                                        error=choice_error
                                                                        disabled=locked
                                                                        on_change=Callback::new(move |picked: String| {
                                                                            choice.set(Some(picked));
                                                                            choice_error.set(None);
                                                                        })
                                                                    /> }}
                                                                    <Show when=move || choice.with(|c| c.as_deref() == Some("reject"))>
                                                                        <TextField
                                                                            id="work-case-reason"
                                                                            label="Lý do theo chính sách"
                                                                            variant=FieldVariant::Underline
                                                                            value=reason_input
                                                                            required=true
                                                                            max_length=MAX_DECISION_REASON as u32
                                                                            help="Tác giả sẽ thấy lý do này."
                                                                            error=reason_error
                                                                            on_input=move |input: TextInput| {
                                                                                reason_input.set(input.value);
                                                                                if reason_error.get_untracked().is_some() {
                                                                                    reason_error.set(None);
                                                                                }
                                                                            }
                                                                        />
                                                                    </Show>
                                                                    <div class="vk-admin-decision__submit">
                                                                        <Button
                                                                            id="work-case-conclude"
                                                                            variant=ButtonVariant::Filled
                                                                            state=Signal::derive(move || if illustrated && !review.ready() && choice.with(|c| c.as_deref() == Some("approve")) {
                                                                                ActionState::disabled("Cần tải đủ ảnh trước khi công khai.")
                                                                            } else { card_state.get() })
                                                                            described_by="work-case-stale-note"
                                                                            describe_when=stale
                                                                            on_press=run_conclude
                                                                        >"Ghi quyết định"</Button>
                                                                    </div>
                                                                </div>
                                                                <div class="vk-admin-action-pair">
                                                                <Button
                                                                    id="work-case-release"
                                                                    variant=ButtonVariant::Text
                                                                    state=card_state
                                                                    described_by="work-case-stale-note"
                                                                    describe_when=stale
                                                                    on_press=ask_release
                                                                >"Trả ca"</Button>
                                                                <Button
                                                                    id="work-case-escalate"
                                                                    variant=ButtonVariant::Text
                                                                    state=card_state
                                                                    described_by="work-case-stale-note"
                                                                    describe_when=stale
                                                                    on_press=run_escalate
                                                                >"Chuyển cấp Admin"</Button>
                                                                </div>
                                                            })}

                                                            {(case.state == "escalated" || (case.state == "claimed" && !is_claimant)).then(|| view! {
                                                                <Button
                                                                    id="work-case-takeover"
                                                                    variant=ButtonVariant::Tonal
                                                                    has_popup="dialog"
                                                                    state=card_state
                                                                    described_by="work-case-stale-note"
                                                                    describe_when=stale
                                                                    on_press=ask_takeover
                                                                >"Tiếp quản ca"</Button>
                                                            })}
                                                            <StaleNote id="work-case-stale-note" visible=stale />
                                                        </div>
                                                    }.into_any()
                                                }}

                                                <div id="work-case-notes" class="vk-admin-divider">
                                                    <Stack gap=Space::S3>
                                                        <Heading level=HeadingLevel::H3 role=TypeRole::Label>
                                                            "Ghi chú nội bộ"
                                                        </Heading>
                                                        {if notes.is_empty() && is_open && !is_self_author {
                                                            // The empty form below already says there is no note yet.
                                                            ().into_any()
                                                        } else if notes.is_empty() {
                                                            view! { <p class="vk-admin-summary">"Chưa có ghi chú nội bộ."</p> }.into_any()
                                                        } else {
                                                            view! {
                                                                <ul class="vk-admin-event-list">
                                                                    {notes.into_iter().map(|n| view! {
                                                                        <li class="vk-admin-event">
                                                                            <div class="vk-admin-event__head">
                                                                                <span class="vk-admin-code">{crate::identity::short_id(&n.author_id)}</span>
                                                                                <span class="vk-admin-event__time">
                                                                                    <Timestamp instant=n.created_at mode=TimeMode::Absolute />
                                                                                </span>
                                                                            </div>
                                                                            <p class="vk-admin-event__line">{n.note}</p>
                                                                        </li>
                                                                    }).collect_view()}
                                                                </ul>
                                                            }.into_any()
                                                        }}
                                                        {(is_open && !is_self_author).then(|| view! {
                                                            <form id="work-note-form" class="vk-admin-note-form" on:submit=on_note_submit>
                                                                <Stack gap=Space::S2>
                                                                    <TextArea
                                                                        id="work-note-input"
                                                                        label="Thêm ghi chú"
                                                                        help="Không gửi cho tác giả."
                                                                        variant=FieldVariant::Underline
                                                                        value=note_input
                                                                        rows=2
                                                                        error=note_error
                                                                        on_input=move |input: TextInput| {
                                                                            note_input.set(input.value);
                                                                            if note_error.get_untracked().is_some() {
                                                                                note_error.set(None);
                                                                            }
                                                                        }
                                                                    />
                                                                    <div class="vk-admin-note-form__foot">
                                                                        <p class="vk-admin-char-count">{move || note_count.get()}</p>
                                                                        <Button
                                                                            id="work-note-submit"
                                                                            kind=ButtonKind::Submit
                                                                            variant=ButtonVariant::Tonal
                                                                            state=card_state
                                                                            described_by="work-case-stale-note"
                                                                            describe_when=stale
                                                                        >"Lưu ghi chú"</Button>
                                                                    </div>
                                                                </Stack>
                                                            </form>
                                                        })}
                                                    </Stack>
                                                </div>
                                            </Stack>
                                        </section>
                                    </Surface>
                                </div>

                                <div class="vk-admin-case-area--pub">
                                    <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Tác phẩm và hậu kiểm">
                                        <Stack gap=Space::S3>
                                            <Heading level=HeadingLevel::H2 role=TypeRole::Label>
                                                "Bản công khai hiện tại"
                                            </Heading>
                                            <a id="work-case-to-work" class="vk-admin-row" href=work_href>
                                                <span class="vk-admin-row__identity">
                                                    <span class="vk-admin-row__name">"Mở trang Tác phẩm"</span>
                                                    <span class="vk-admin-row__handle">"Xem bản đang công khai & sửa sai"</span>
                                                </span>
                                                <span class="vk-admin-row__chevron" aria-hidden="true">
                                                    <Icon name=IconName::ExpandMore />
                                                </span>
                                            </a>
                                        </Stack>
                                    </Surface>
                                </div>

                                <div class="vk-admin-case-area--facts">
                                    <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Thông tin ca">
                                        <Stack gap=Space::S3>
                                            <Heading level=HeadingLevel::H2 role=TypeRole::Label>"Thông tin ca"</Heading>
                                            <dl class="vk-admin-facts vk-admin-facts--rows">
                                                <div>
                                                    <dt>"Phiên bản ca"</dt>
                                                    <dd id="work-case-version">{format!("v{}", case.version)}</dd>
                                                </div>
                                                <div>
                                                    <dt>"Người giữ ca"</dt>
                                                    <dd id="work-case-claimed-by">{
                                                        match case.claimed_by.as_deref() {
                                                            Some(_) if is_claimant => "Bạn".to_owned(),
                                                            Some(id) => crate::identity::short_id(id),
                                                            None => "Chưa có ai nhận".to_owned(),
                                                        }
                                                    }</dd>
                                                </div>
                                                <div>
                                                    <dt>"Phiên bản quyết định"</dt>
                                                    <dd>{format!("v{}", case.decision_version)}</dd>
                                                </div>
                                            </dl>
                                            <crate::identity::ReferenceBlock id="work-reference" list_id="work-facts">
                                                <crate::identity::ReferenceRow
                                                    term="Mã ca"
                                                    value_id="work-case-id"
                                                    copy_id="work-copy-case-id"
                                                    value=case.id.clone()
                                                />
                                                <crate::identity::ReferenceRow
                                                    term="Tác phẩm"
                                                    value_id="work-case-work-id"
                                                    copy_id="work-copy-work-id"
                                                    value=case.work_id.clone()
                                                />
                                                {case.claimed_by.clone().map(|id| view! {
                                                    <crate::identity::ReferenceRow term="Mã người giữ ca" value=id />
                                                })}
                                                {case.notes.iter().enumerate().map(|(i, note)| view! {
                                                    <crate::identity::ReferenceRow term=format!("Mã người ghi chú {}", i + 1) value=note.author_id.clone() />
                                                }).collect_view()}
                                                {case.revision_id.clone().map(|rev| view! {
                                                    <crate::identity::ReferenceRow
                                                        term="Revision đang xét"
                                                        copy_id="work-copy-revision-id"
                                                        value=rev
                                                    />
                                                })}
                                                {case.content_digest.clone().map(|digest| view! {
                                                    <crate::identity::ReferenceRow
                                                        term="Digest bản gửi"
                                                        copy_id="work-copy-digest"
                                                        value=digest
                                                    />
                                                })}
                                            </crate::identity::ReferenceBlock>
                                        </Stack>
                                    </Surface>
                                </div>

                            </div>

                            <div class="vk-admin-case-area--hist">
                                <WorkHistorySection
                                    history=history
                                    highlight_revision_id=rev_for_history
                                />
                            </div>
                        </div>
                    </Stack>
                }.into_any()
            })}

            <AskDialog
                ask=dialog_spec
                place=Signal::derive(move || place(&case_id.get()))
                busy=busy
                on_submit=on_dialog_submit
            />
        </section>
    }
}
