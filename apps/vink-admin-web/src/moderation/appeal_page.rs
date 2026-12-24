//! `/moderation/appeals/:appeal_id`: work appeal detail, submitted snapshot, Admin conclusion
//! (uphold/reverse with mandatory reason and 5-minute step-up reauth), and revision-scoped history.

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonVariant, Heading, HeadingLevel, IconName, InlineNotice,
    LoadingIndicator, Radius, Space, Stack, Surface, SurfaceTone, Text, TextTone, Tone, TypeRole,
};

use super::shared::{
    ActionNotice, ActionNoticeView, LoadErrorView, ReasonDialog, ReasonDialogSpec, ReasonKind,
    StaleBanner, WorkHistorySection,
};
use super::state::{InFlightGuard, appeal_state_label};
use super::{ModerationStore, back_to_queue_or};
use crate::api::{self, AppealVerdict, Failure};
use crate::reauth::Reauth;

#[derive(Clone)]
struct PendingAppealConclude {
    appeal_id: String,
    work_id: String,
    expected_decision_version: i64,
    verdict: AppealVerdict,
    reason: String,
}

#[component]
pub fn AppealPage() -> impl IntoView {
    let store = ModerationStore::get();
    let reauth = Reauth::get();
    let navigate = StoredValue::new_local(use_navigate());
    let params = use_params_map();
    let appeal_id = Memo::new(move |_| params.with(|p| p.get("appeal_id").unwrap_or_default()));

    let detail = RwSignal::new(None::<api::AppealDetail>);
    let settled_appeal = RwSignal::new(None::<api::Appeal>);
    let history = RwSignal::new(None::<api::ModerationHistory>);
    let loading = RwSignal::new(false);
    let load_error = RwSignal::new(None::<String>);
    let stale = RwSignal::new(false);
    let action_notice = RwSignal::new(None::<ActionNotice>);
    let in_flight = RwSignal::new(InFlightGuard::default());
    // A read is applied only if it is still the latest one for this page (ABA-safe).
    let read_seq = StoredValue::new(0_u64);

    let dialog_spec = RwSignal::new(None::<ReasonDialogSpec>);
    let pending_verdict = StoredValue::new(None::<AppealVerdict>);

    let load_appeal = move |aid: String, clear_notice: bool| {
        if aid.is_empty() {
            return;
        }
        let Some(scope) = store.session.scope() else {
            return;
        };
        let seq = read_seq.get_value() + 1;
        read_seq.set_value(seq);
        loading.set(true);
        load_error.set(None);
        if clear_notice {
            action_notice.set(None);
        }
        leptos::task::spawn_local(async move {
            let reply = api::get_appeal_detail(&aid).await;
            if loading.is_disposed()
                || store.session.scope().as_ref() != Some(&scope)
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
            match reply {
                Ok(d) => {
                    let wid = d.appeal.work_id.clone();
                    detail.set(Some(d));
                    settled_appeal.set(None);
                    stale.set(false);
                    loading.set(false);
                    let hist = api::get_work_history(&wid).await;
                    if !history.is_disposed()
                        && store.session.scope().as_ref() == Some(&scope)
                        && read_seq.get_value() == seq
                        && let Ok(h) = hist
                    {
                        history.set(Some(h));
                    }
                }
                Err(err) => {
                    loading.set(false);
                    if let Some(existing_wid) = detail
                        .get_untracked()
                        .map(|d| d.appeal.work_id)
                        .or_else(|| history.get_untracked().map(|h| h.work_id))
                        && err == Failure::NotFound
                    {
                        // Appeal may have just been concluded/closed; refresh work history so admin sees the outcome.
                        if let Ok(h) = api::get_work_history(&existing_wid).await
                            && !history.is_disposed()
                            && store.session.scope().as_ref() == Some(&scope)
                            && read_seq.get_value() == seq
                        {
                            if let Some(ev) = h.events.iter().rev().find(|e| {
                                e.appeal_id.as_deref() == Some(aid.as_str())
                                    && matches!(
                                        e.action.as_str(),
                                        "appeal_upheld" | "appeal_reversed" | "appeal_closed"
                                    )
                            }) {
                                if let Some(mut cur) = detail.get_untracked() {
                                    cur.appeal.state = match ev.action.as_str() {
                                        "appeal_upheld" => "upheld".into(),
                                        "appeal_reversed" => "reversed".into(),
                                        _ => "closed".into(),
                                    };
                                    cur.appeal.resolution_reason = ev.reason.clone();
                                    cur.appeal.resulting_decision_version = ev.decision_version;
                                    settled_appeal.set(Some(cur.appeal.clone()));
                                    detail.set(Some(cur));
                                }
                                action_notice.set(Some(ActionNotice {
                                    tone: Tone::Info,
                                    message:
                                        "Đối chiếu từ lịch sử: phản đối này đã có kết luận/đóng."
                                            .into(),
                                    reconcile: false,
                                }));
                            }
                            history.set(Some(h));
                            return;
                        }
                    }
                    if detail.with_untracked(Option::is_none) {
                        load_error.set(Some(if err == Failure::NotFound {
                            "Không tìm thấy phản đối đang mở (có thể đã kết luận, tự đóng hoặc tác phẩm không còn công khai)."
                                .into()
                        } else {
                            err.message()
                        }));
                    } else {
                        action_notice.set(Some(ActionNotice {
                            tone: Tone::Error,
                            message: err.message(),
                            reconcile: false,
                        }));
                    }
                }
            }
        });
    };

    Effect::new(move |_| {
        let aid = appeal_id.get();
        detail.set(None);
        settled_appeal.set(None);
        history.set(None);
        stale.set(false);
        action_notice.set(None);
        load_error.set(None);
        dialog_spec.set(None);
        in_flight.update(InFlightGuard::clear);
        load_appeal(aid, true);
    });

    let go_back = move || {
        back_to_queue_or("/moderation", &move |to| {
            navigate.with_value(|nav| nav(to, Default::default()));
        });
    };

    let apply_conclude_outcome =
        move |aid: String, wid: String, result: Result<api::Appeal, Failure>| match result {
            Ok(concluded) => {
                stale.set(false);
                store.evict_appeal(&aid);
                if let Some(mut cur) = detail.get_untracked() {
                    cur.appeal = concluded.clone();
                    detail.set(Some(cur));
                }
                settled_appeal.set(Some(concluded.clone()));
                action_notice.set(Some(ActionNotice {
                    tone: Tone::Success,
                    message: format!(
                        "Đã kết luận phản đối: {} (qđ kết quả v{}).",
                        appeal_state_label(&concluded.state),
                        concluded
                            .resulting_decision_version
                            .unwrap_or(concluded.decision_version)
                    ),
                    reconcile: false,
                }));
                let Some(scope) = store.session.scope() else {
                    return;
                };
                leptos::task::spawn_local(async move {
                    if let Ok(h) = api::get_work_history(&wid).await
                        && !history.is_disposed()
                        && store.session.scope().as_ref() == Some(&scope)
                    {
                        history.set(Some(h));
                    }
                });
            }
            Err(err) if err.ends_session() => {
                store.session.refused(&err);
            }
            Err(err) if err.write_outcome_uncertain() => {
                stale.set(true);
                action_notice.set(Some(ActionNotice {
                    tone: Tone::Warning,
                    message: "Chưa rõ kết luận phản đối đã lưu hay chưa. Bấm “Đọc lại” để đối chiếu lịch sử tác phẩm.".into(),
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
        };

    let on_dialog_submit = Callback::new(move |reason: String| {
        let Some(cur) = detail.get_untracked() else {
            return;
        };
        let Some(verdict) = pending_verdict.get_value() else {
            return;
        };
        let Some(scope) = store.session.scope() else {
            return;
        };
        let mut ticket = None;
        in_flight.update(|g| ticket = g.begin(&cur.appeal.id));
        let Some(ticket) = ticket else { return };

        let cmd = PendingAppealConclude {
            appeal_id: cur.appeal.id.clone(),
            work_id: cur.appeal.work_id.clone(),
            expected_decision_version: cur.appeal.decision_version,
            verdict,
            reason,
        };
        leptos::task::spawn_local(async move {
            let reply = api::conclude_appeal(
                &cmd.appeal_id,
                cmd.expected_decision_version,
                cmd.verdict,
                cmd.reason.clone(),
            )
            .await;
            if in_flight.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                return;
            }
            in_flight.update(|g| {
                g.finish(&ticket);
            });
            dialog_spec.set(None);
            if reply.as_ref().err() != Some(&Failure::Reauthenticate) {
                apply_conclude_outcome(cmd.appeal_id, cmd.work_id, reply);
                return;
            }
            reauth.request(Some(Callback::new(move |_| {
                let Some(scope) = store.session.scope() else {
                    return;
                };
                let cmd = cmd.clone();
                let mut replay_ticket = None;
                in_flight.update(|g| replay_ticket = g.begin(&cmd.appeal_id));
                let Some(replay_ticket) = replay_ticket else {
                    return;
                };
                leptos::task::spawn_local(async move {
                    let latest = api::get_appeal_detail(&cmd.appeal_id).await;
                    if in_flight.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                        return;
                    }
                    match latest {
                        Ok(d)
                            if d.appeal.state == "open"
                                && d.appeal.decision_version == cmd.expected_decision_version =>
                        {
                            detail.set(Some(d));
                            let replay = api::conclude_appeal(
                                &cmd.appeal_id,
                                cmd.expected_decision_version,
                                cmd.verdict,
                                cmd.reason,
                            )
                            .await;
                            if in_flight.is_disposed()
                                || store.session.scope().as_ref() != Some(&scope)
                            {
                                return;
                            }
                            in_flight.update(|g| {
                                g.finish(&replay_ticket);
                            });
                            apply_conclude_outcome(cmd.appeal_id, cmd.work_id, replay);
                        }
                        Ok(d) => {
                            detail.set(Some(d));
                            in_flight.update(|g| {
                                g.finish(&replay_ticket);
                            });
                            stale.set(true);
                            action_notice.set(Some(ActionNotice {
                                tone: Tone::Warning,
                                message: Failure::Conflict.message(),
                                reconcile: true,
                            }));
                        }
                        Err(err) => {
                            in_flight.update(|g| {
                                g.finish(&replay_ticket);
                            });
                            apply_conclude_outcome(cmd.appeal_id, cmd.work_id, Err(err));
                        }
                    }
                });
            })));
        });
    });

    let busy = Signal::derive(move || in_flight.with(InFlightGuard::busy));
    let locked = Signal::derive(move || stale.get() || busy.get());

    let btn_state = Signal::derive(move || {
        if busy.get() {
            ActionState::pending("Đang lưu")
        } else if stale.get() {
            ActionState::disabled("Cần đọc lại phản đối sau xung đột 409")
        } else {
            ActionState::Enabled
        }
    });

    view! {
        <section id="appeal-page" class="vk-admin-page" aria-labelledby="appeal-heading">
            <div class="vk-admin-backbar">
                <Button
                    id="appeal-back"
                    variant=ButtonVariant::Text
                    leading=IconName::ArrowBack
                    on_press=move |_| go_back()
                >"← Hàng chờ Kiểm duyệt & AI"</Button>
                <Button
                    id="appeal-reload"
                    variant=ButtonVariant::Outlined
                    leading=IconName::Refresh
                    state=Signal::derive(move || {
                        if loading.get() {
                            ActionState::pending("Đang đọc")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| load_appeal(appeal_id.get_untracked(), true)
                >"Đọc lại phản đối"</Button>
            </div>

            {move || (loading.get() && detail.with(Option::is_none)).then(|| view! {
                <div class="vk-admin-loading" role="status">
                    <LoadingIndicator />
                    <Text role=TypeRole::Body>"Đang tải hồ sơ phản đối…"</Text>
                </div>
            })}

            {move || load_error.get().map(|message| view! {
                <LoadErrorView
                    id="appeal-load-error"
                    message
                    on_retry=Callback::new(move |_| load_appeal(appeal_id.get_untracked(), true))
                    on_back=Callback::new(move |_| go_back())
                />
            })}

            {move || detail.get().map(|d| {
                let appeal = settled_appeal.get().unwrap_or_else(|| d.appeal.clone());
                let is_open = appeal.state == "open";
                let work_href = format!("/moderation/works/{}", appeal.work_id);
                let rev_id = appeal.revision_id.clone();
                let rev_id_for_history = rev_id.clone();
                let dv = appeal.decision_version;
                let illustrated = !d.images.is_empty();
                let review = super::snapshot::Review::new();
                let body = is_open.then(|| review.render(d.document.clone(), &d.title, format!("appeals/{}",appeal.id), &d.images));

                view! {
                    <Stack gap=Space::S6>
                        <header class="vk-admin-page__header">
                            <div id="appeal-heading" class="vk-admin-focus-anchor" tabindex="-1">
                                <h1 id="admin-page-title" class="vk-admin-case-title">
                                    {if d.title.trim().is_empty() {
                                        "Phản đối tác phẩm".to_string()
                                    } else {
                                        format!("Phản đối · {}", d.title)
                                    }}
                                </h1>
                            </div>
                            <div class="vk-admin-row__badges" id="appeal-status">
                                <span class="vk-admin-pill" data-kind="mod">
                                    {appeal_state_label(&appeal.state)}
                                </span>
                                {appeal.resulting_decision_version.map(|v| view! {
                                    <span class="vk-admin-pill" data-kind="ok">{format!("qđ kết quả v{v}")}</span>
                                })}
                            </div>
                        </header>

                        <StaleBanner
                            id="appeal-stale-notice"
                            visible=stale
                            on_reload=Callback::new(move |_| load_appeal(appeal_id.get_untracked(), true))
                        />

                        <div class="vk-admin-detail-grid">
                            <div class="vk-admin-detail-area--evidence">
                                <Stack gap=Space::S4>
                                    <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Bản gửi duyệt">
                                        <section id="appeal-snapshot" aria-labelledby="appeal-snapshot-title">
                                            <Stack gap=Space::S3>
                                                <Heading level=HeadingLevel::H2 role=TypeRole::Title id="appeal-snapshot-title">
                                                    "Bản gửi duyệt bị phản đối"
                                                </Heading>
                                                <div id="appeal-snapshot-body" class="vk-admin-snapshot">
                                                    {body}
                                                    {(illustrated && is_open).then(|| review.readiness(true))}
                                                </div>
                                            </Stack>
                                        </section>
                                    </Surface>

                                    <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Chi tiết phản đối">
                                        <dl class="vk-admin-facts">
                                            <dt>"Mã phản đối"</dt>
                                            <dd class="vk-admin-code">{appeal.id.clone()}</dd>
                                            <dt>"Tác phẩm"</dt>
                                            <dd>
                                                <a id="appeal-goto-work" class="vk-admin-code" href=work_href>{appeal.work_id.clone()}</a>
                                            </dd>
                                            <dt>"Revision bị phản đối"</dt>
                                            <dd class="vk-admin-code">{rev_id.clone()}</dd>
                                            <dt>"Phiên bản quyết định bị phản đối"</dt>
                                            <dd>{format!("v{dv}")}</dd>
                                            <dt>"Lý do tác giả gửi"</dt>
                                            <dd>{appeal.author_reason.clone().unwrap_or_else(|| "Tác giả không ghi thêm lý do.".into())}</dd>
                                            {appeal.resolution_reason.clone().map(|res| view! {
                                                <dt>"Kết luận của Admin"</dt>
                                                <dd>{res}</dd>
                                            })}
                                            <dt>"Gửi lúc"</dt>
                                            <dd><Timestamp instant=appeal.created_at.clone() mode=TimeMode::Absolute /></dd>
                                        </dl>
                                    </Surface>
                                </Stack>
                            </div>

                            <div class="vk-admin-detail-area--actions">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Kết luận phản đối">
                                    <section id="appeal-decision" aria-labelledby="appeal-decision-title">
                                        <Stack gap=Space::S4>
                                            <Heading level=HeadingLevel::H2 role=TypeRole::Title id="appeal-decision-title">
                                                "Kết luận của Admin (MOD-10)"
                                            </Heading>
                                            <ActionNoticeView
                                                id="appeal-notice"
                                                notice=action_notice
                                                on_reconcile=Callback::new(move |_| load_appeal(appeal_id.get_untracked(), false))
                                            />
                                            {if is_open {
                                                view! {
                                                    <Stack gap=Space::S3>
                                                        <Text role=TypeRole::Caption tone=TextTone::Muted>
                                                            "Kết luận phản đối là quyết định cuối ở V1 và yêu cầu xác thực lại trong 5 phút gần nhất cùng lý do bắt buộc."
                                                        </Text>
                                                        <div class="vk-admin-actions">
                                                            <Button
                                                                id="appeal-uphold"
                                                                variant=ButtonVariant::Danger
                                                                has_popup="dialog"
                                                                state=btn_state
                                                                on_press=move |_| {
                                                                    if locked.get_untracked() {
                                                                        return;
                                                                    }
                                                                    pending_verdict.set_value(Some(AppealVerdict::Uphold));
                                                                    dialog_spec.set(Some(ReasonDialogSpec {
                                                                        title: "Giữ nguyên quyết định từ chối?".into(),
                                                                        context: format!(
                                                                            "Xác nhận giữ nguyên quyết định bị phản đối (qđ kỳ vọng v{dv}). Yêu cầu xác thực lại 5 phút."
                                                                        ),
                                                                        danger: true,
                                                                        reason_kind: ReasonKind::Decision,
                                                                    }));
                                                                }
                                                            >"Giữ nguyên quyết định"</Button>
                                                            <Button
                                                                id="appeal-reverse"
                                                                variant=ButtonVariant::Filled
                                                                has_popup="dialog"
                                                                state=Signal::derive(move || if illustrated { ActionState::disabled(super::snapshot::HOLD) } else {btn_state.get()})
                                                                on_press=move |_| {
                                                                    if locked.get_untracked() {
                                                                        return;
                                                                    }
                                                                    pending_verdict.set_value(Some(AppealVerdict::Reverse));
                                                                    dialog_spec.set(Some(ReasonDialogSpec {
                                                                        title: "Đảo quyết định → Duyệt bản gửi?".into(),
                                                                        context: format!(
                                                                            "Đảo quyết định từ chối ở v{dv} sang Duyệt và cập nhật con trỏ công khai nếu hợp lệ. Yêu cầu xác thực lại 5 phút."
                                                                        ),
                                                                        danger: false,
                                                                        reason_kind: ReasonKind::Decision,
                                                                    }));
                                                                }
                                                            >"Đảo quyết định"</Button>
                                                        </div>
                                                    </Stack>
                                                }.into_any()
                                            } else {
                                                view! {
                                                    <InlineNotice
                                                        tone=Tone::Info
                                                        message=format!("Phản đối đã ở trạng thái: {}.", appeal_state_label(&appeal.state))
                                                    />
                                                }.into_any()
                                            }}
                                        </Stack>
                                    </section>
                                </Surface>
                            </div>

                            <div id="appeal-history" class="vk-admin-detail-area--history">
                                <WorkHistorySection
                                    history=history
                                    highlight_revision_id=rev_id_for_history
                                />
                            </div>
                        </div>
                    </Stack>
                }
            })}

            <ReasonDialog
                open_spec=dialog_spec
                busy=busy
                on_submit=on_dialog_submit
            />
        </section>
    }
}
