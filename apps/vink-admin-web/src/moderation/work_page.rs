//! `/kiem-duyet/tac-pham/:work_id`: work-level post-review unpublish (preserving author work &
//! drafts), revision-scoped proactive correction (with 5m step-up reauth), opening intervention
//! cases, and full revision-grouped moderation history.

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use vink_ui::{
    ActionState, Button, ButtonVariant, Heading, HeadingLevel, IconName, InlineNotice,
    LoadingIndicator, Radius, Space, Stack, Surface, SurfaceTone, Text, TextTone, Tone, TypeRole,
};

use super::shared::{
    ActionNotice, ActionNoticeView, LoadErrorView, ReasonDialog, ReasonDialogSpec, ReasonKind,
    StaleBanner, WorkHistorySection,
};
use super::state::{InFlightGuard, group_work_history, outcome_label};
use super::{ModerationStore, back_to_queue_or};
use crate::api::{self, CorrectionVerdict, Failure};
use crate::reauth::Reauth;

#[derive(Clone)]
enum WorkDialogOp {
    Unpublish {
        expected_revision_id: String,
        expected_decision_version: i64,
    },
    Correct {
        revision_id: String,
        expected_decision_version: i64,
        verdict: CorrectionVerdict,
    },
}

#[derive(Clone)]
struct PendingCorrection {
    work_id: String,
    revision_id: String,
    expected_decision_version: i64,
    verdict: CorrectionVerdict,
    reason: String,
}

#[component]
pub fn WorkPage() -> impl IntoView {
    let store = ModerationStore::get();
    let reauth = Reauth::get();
    let navigate = StoredValue::new_local(use_navigate());
    let params = use_params_map();
    let work_id = Memo::new(move |_| params.with(|p| p.get("work_id").unwrap_or_default()));

    let history = RwSignal::new(None::<api::ModerationHistory>);
    let post_review = RwSignal::new(None::<Result<api::WorkPostReview, Failure>>);
    let loading = RwSignal::new(false);
    let load_error = RwSignal::new(None::<String>);
    let stale = RwSignal::new(false);
    let action_notice = RwSignal::new(None::<ActionNotice>);
    let in_flight = RwSignal::new(InFlightGuard::default());
    // A read is applied only if it is still the latest one for this page (ABA-safe).
    let read_seq = StoredValue::new(0_u64);

    let dialog_spec = RwSignal::new(None::<ReasonDialogSpec>);
    let dialog_op = StoredValue::new(None::<WorkDialogOp>);

    let load_work = move |wid: String, clear_notice: bool| {
        if wid.is_empty() {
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
            let (hist_reply, pr_reply) =
                futures_join(api::get_work_history(&wid), api::get_work_post_review(&wid)).await;
            if loading.is_disposed()
                || store.session.scope().as_ref() != Some(&scope)
                || read_seq.get_value() != seq
            {
                return;
            }
            if let Err(ref err) = hist_reply
                && err.ends_session()
            {
                store.session.refused(err);
                return;
            }
            if let Err(ref err) = pr_reply
                && err.ends_session()
            {
                store.session.refused(err);
                return;
            }
            loading.set(false);
            match hist_reply {
                Ok(h) => {
                    history.set(Some(h));
                    post_review.set(Some(pr_reply));
                    stale.set(false);
                }
                Err(err) => {
                    history.set(None);
                    post_review.set(None);
                    load_error.set(Some(err.message()));
                }
            }
        });
    };

    Effect::new(move |_| {
        let wid = work_id.get();
        history.set(None);
        post_review.set(None);
        stale.set(false);
        action_notice.set(None);
        load_error.set(None);
        dialog_spec.set(None);
        in_flight.update(InFlightGuard::clear);
        load_work(wid, true);
    });

    let go_back = move || {
        back_to_queue_or("/kiem-duyet", &move |to| {
            navigate.with_value(|nav| nav(to, Default::default()));
        });
    };

    let settle_write = move |wid: String, outcome: Result<String, Failure>| match outcome {
        Ok(msg) => {
            stale.set(false);
            action_notice.set(Some(ActionNotice {
                tone: Tone::Success,
                message: msg,
                reconcile: false,
            }));
            load_work(wid, false);
        }
        Err(err) if err.ends_session() => {
            store.session.refused(&err);
        }
        Err(err) if err.write_outcome_uncertain() => {
            stale.set(true);
            action_notice.set(Some(ActionNotice {
                    tone: Tone::Warning,
                    message: "Chưa rõ thao tác trên tác phẩm đã lưu hay chưa. Bấm “Đọc lại” để kiểm tra lịch sử và con trỏ.".into(),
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
        let wid = work_id.get_untracked();
        let Some(op) = dialog_op.get_value() else {
            return;
        };
        let Some(scope) = store.session.scope() else {
            return;
        };
        let mut ticket = None;
        in_flight.update(|g| ticket = g.begin(&wid));
        let Some(ticket) = ticket else { return };

        match op {
            WorkDialogOp::Unpublish {
                expected_revision_id,
                expected_decision_version,
            } => {
                leptos::task::spawn_local(async move {
                    let reply = api::unpublish_work(
                        &wid,
                        expected_revision_id,
                        expected_decision_version,
                        reason,
                    )
                    .await;
                    if in_flight.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                        return;
                    }
                    in_flight.update(|g| {
                        g.finish(&ticket);
                    });
                    dialog_spec.set(None);
                    let mapped = reply.map(|res| {
                        format!(
                            "Đã thu hồi bản công khai (qđ v{}). Tác phẩm và bản nháp của tác giả vẫn được giữ nguyên.",
                            res.decision_version
                        )
                    });
                    settle_write(wid, mapped);
                });
            }
            WorkDialogOp::Correct {
                revision_id,
                expected_decision_version,
                verdict,
            } => {
                let pending = PendingCorrection {
                    work_id: wid.clone(),
                    revision_id: revision_id.clone(),
                    expected_decision_version,
                    verdict,
                    reason: reason.clone(),
                };
                leptos::task::spawn_local(async move {
                    let reply = api::correct_work(
                        &wid,
                        &revision_id,
                        expected_decision_version,
                        verdict,
                        reason,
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
                        let mapped = reply.map(|res| {
                            format!(
                                "Đã ghi sửa sai chủ động ({} · qđ v{}).",
                                outcome_label(&res.outcome),
                                res.decision_version
                            )
                        });
                        settle_write(wid, mapped);
                        return;
                    }
                    reauth.request(Some(Callback::new(move |_| {
                        let Some(scope) = store.session.scope() else {
                            return;
                        };
                        let cmd = pending.clone();
                        let mut replay_ticket = None;
                        in_flight.update(|g| replay_ticket = g.begin(&cmd.work_id));
                        let Some(replay_ticket) = replay_ticket else {
                            return;
                        };
                        leptos::task::spawn_local(async move {
                            let latest = api::get_work_history(&cmd.work_id).await;
                            if in_flight.is_disposed()
                                || store.session.scope().as_ref() != Some(&scope)
                            {
                                return;
                            }
                            let still_matches = match latest {
                                Ok(ref h) => {
                                    let groups = group_work_history(&h.events);
                                    groups.iter().any(|g| {
                                        g.revision_id == cmd.revision_id
                                            && g.latest_decision_version
                                                == cmd.expected_decision_version
                                            && g.open_appeal_id.is_none()
                                    })
                                }
                                Err(err) => {
                                    in_flight.update(|g| {
                                        g.finish(&replay_ticket);
                                    });
                                    settle_write(cmd.work_id, Err(err));
                                    return;
                                }
                            };
                            if !still_matches {
                                in_flight.update(|g| {
                                    g.finish(&replay_ticket);
                                });
                                if let Ok(h) = latest {
                                    history.set(Some(h));
                                }
                                stale.set(true);
                                action_notice.set(Some(ActionNotice {
                                    tone: Tone::Warning,
                                    message: Failure::Conflict.message(),
                                    reconcile: true,
                                }));
                                return;
                            }
                            let replay = api::correct_work(
                                &cmd.work_id,
                                &cmd.revision_id,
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
                            let mapped = replay.map(|res| {
                                format!(
                                    "Đã ghi sửa sai chủ động ({} · qđ v{}).",
                                    outcome_label(&res.outcome),
                                    res.decision_version
                                )
                            });
                            settle_write(cmd.work_id, mapped);
                        });
                    })));
                });
            }
        }
    });

    let open_case_for_revision = move |rev_id: String| {
        let wid = work_id.get_untracked();
        let Some(scope) = store.session.scope() else {
            return;
        };
        let mut ticket = None;
        in_flight.update(|g| ticket = g.begin(&wid));
        let Some(ticket) = ticket else { return };
        action_notice.set(None);
        leptos::task::spawn_local(async move {
            let reply = api::open_work_case(&wid, &rev_id).await;
            if in_flight.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                return;
            }
            in_flight.update(|g| {
                g.finish(&ticket);
            });
            match reply {
                Ok(opened) => {
                    let target = format!("/kiem-duyet/ca/{}", opened.case_id);
                    navigate.with_value(|nav| nav(&target, Default::default()));
                }
                Err(err) => settle_write(wid, Err(err)),
            }
        });
    };

    let busy = Signal::derive(move || in_flight.with(InFlightGuard::busy));
    let locked = Signal::derive(move || stale.get() || busy.get());

    let btn_state = Signal::derive(move || {
        if busy.get() {
            ActionState::pending("Đang lưu")
        } else if stale.get() {
            ActionState::disabled("Cần đọc lại dữ liệu sau xung đột 409")
        } else {
            ActionState::Enabled
        }
    });

    let public_revision_id = Signal::derive(move || {
        post_review.with(|res| match res {
            Some(Ok(pr)) => Some(pr.expected_revision_id.clone()),
            _ => None,
        })
    });

    view! {
        <section id="work-page" class="vk-admin-page" aria-labelledby="work-page-heading">
            <div class="vk-admin-backbar">
                <Button
                    id="work-back"
                    variant=ButtonVariant::Text
                    leading=IconName::ArrowBack
                    on_press=move |_| go_back()
                >"← Hàng chờ Kiểm duyệt & AI"</Button>
                <Button
                    id="work-reload"
                    variant=ButtonVariant::Outlined
                    leading=IconName::Refresh
                    state=Signal::derive(move || {
                        if loading.get() {
                            ActionState::pending("Đang đọc")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| load_work(work_id.get_untracked(), true)
                >"Đọc lại tác phẩm"</Button>
            </div>

            {move || (loading.get() && history.with(Option::is_none)).then(|| view! {
                <div class="vk-admin-loading" role="status">
                    <LoadingIndicator />
                    <Text role=TypeRole::Body>"Đang tải lịch sử và trạng thái hậu kiểm…"</Text>
                </div>
            })}

            {move || load_error.get().map(|message| view! {
                <LoadErrorView
                    id="work-load-error"
                    message
                    on_retry=Callback::new(move |_| load_work(work_id.get_untracked(), true))
                    on_back=Callback::new(move |_| go_back())
                />
            })}

            {move || history.get().map(|h| {
                let groups = group_work_history(&h.events);
                let recused = matches!(post_review.get(), Some(Err(Failure::Recused)));
                let pr_state = post_review.get();

                view! {
                    <Stack gap=Space::S6>
                        <header class="vk-admin-page__header">
                            <div id="work-page-heading" class="vk-admin-focus-anchor" tabindex="-1">
                                <h1 id="admin-page-title" class="vk-admin-case-title">
                                    "Chi tiết kiểm duyệt tác phẩm"
                                </h1>
                            </div>
                            <p class="vk-admin-code" id="work-facts">{h.work_id.clone()}</p>
                        </header>

                        <StaleBanner
                            id="work-stale-notice"
                            visible=stale
                            on_reload=Callback::new(move |_| load_work(work_id.get_untracked(), true))
                        />

                        <ActionNoticeView
                            id="work-action-notice"
                            notice=action_notice
                            on_reconcile=Callback::new(move |_| load_work(work_id.get_untracked(), false))
                        />

                        <div class="vk-admin-detail-grid">
                            <div class="vk-admin-detail-area--evidence">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Sửa sai chủ động theo phiên bản">
                                    <section id="work-revisions-actions" aria-labelledby="work-rev-actions-title">
                                        <Stack gap=Space::S3>
                                            <Heading level=HeadingLevel::H2 role=TypeRole::Title id="work-rev-actions-title">
                                                "Sửa sai chủ động & mở ca theo phiên bản"
                                            </Heading>
                                            <Text role=TypeRole::Caption tone=TextTone::Muted>
                                                "Sửa sai chủ động yêu cầu xác thực lại trong 5 phút gần nhất và lý do bắt buộc. Nếu phiên bản đang có phản đối mở, hãy kết luận trực tiếp ở trang Phản đối."
                                            </Text>
                                            <ul class="vk-admin-event-list">
                                                {groups.into_iter().map(|group| {
                                                    let rev_id = group.revision_id.clone();
                                                    let rev_id_approve = rev_id.clone();
                                                    let rev_id_reject = rev_id.clone();
                                                    let rev_id_case = rev_id.clone();
                                                    let dv = group.latest_decision_version;
                                                    let settled = matches!(group.latest_outcome.as_str(), "approved" | "rejected") && dv > 0;
                                                    let open_appeal = group.open_appeal_id.clone();
                                                    view! {
                                                        <li class="vk-admin-event">
                                                            <div class="vk-admin-event__head">
                                                                <strong>{format!("Bản {} · {} · qđ v{}", group.label, outcome_label(&group.latest_outcome), dv)}</strong>
                                                                <span class="vk-admin-code">{rev_id.clone()}</span>
                                                            </div>
                                                            {if let Some(aid) = open_appeal {
                                                                view! {
                                                                    <p class="vk-admin-event__line">
                                                                        "Đang có phản đối mở — "
                                                                        <a href=format!("/kiem-duyet/phan-doi/{aid}")>"Mở phản đối để kết luận"</a>
                                                                    </p>
                                                                }.into_any()
                                                            } else if recused {
                                                                view! {
                                                                    <p class="vk-admin-summary">"Tự né MOD-12."</p>
                                                                }.into_any()
                                                            } else {
                                                                view! {
                                                                    <div class="vk-admin-actions">
                                                                        {settled.then(|| view! {
                                                                            <Button
                                                                                id=format!("work-correct-approve-{rev_id_approve}")
                                                                                variant=ButtonVariant::Tonal
                                                                                has_popup="dialog"
                                                                                state=btn_state
                                                                                on_press=move |_| {
                                                                                    if locked.get_untracked() {
                                                                                        return;
                                                                                    }
                                                                                    dialog_op.set_value(Some(WorkDialogOp::Correct {
                                                                                        revision_id: rev_id_approve.clone(),
                                                                                        expected_decision_version: dv,
                                                                                        verdict: CorrectionVerdict::Approved,
                                                                                    }));
                                                                                    dialog_spec.set(Some(ReasonDialogSpec {
                                                                                        title: "Sửa sai chủ động → Duyệt?".into(),
                                                                                        context: format!(
                                                                                            "Đổi quyết định bản {} (qđ kỳ vọng v{}) sang Đã duyệt. Cần xác thực lại trong 5 phút.",
                                                                                            rev_id_approve, dv
                                                                                        ),
                                                                                        danger: false,
                                                                                        reason_kind: ReasonKind::Decision,
                                                                                    }));
                                                                                }
                                                                            >"Sửa sai → Duyệt"</Button>
                                                                            <Button
                                                                                id=format!("work-correct-reject-{rev_id_reject}")
                                                                                variant=ButtonVariant::Danger
                                                                                has_popup="dialog"
                                                                                state=btn_state
                                                                                on_press=move |_| {
                                                                                    if locked.get_untracked() {
                                                                                        return;
                                                                                    }
                                                                                    dialog_op.set_value(Some(WorkDialogOp::Correct {
                                                                                        revision_id: rev_id_reject.clone(),
                                                                                        expected_decision_version: dv,
                                                                                        verdict: CorrectionVerdict::Rejected,
                                                                                    }));
                                                                                    dialog_spec.set(Some(ReasonDialogSpec {
                                                                                        title: "Sửa sai chủ động → Từ chối?".into(),
                                                                                        context: format!(
                                                                                            "Đổi quyết định bản {} (qđ kỳ vọng v{}) sang Từ chối (rút công khai nếu đang xuất bản). Cần xác thực lại trong 5 phút.",
                                                                                            rev_id_reject, dv
                                                                                        ),
                                                                                        danger: true,
                                                                                        reason_kind: ReasonKind::Decision,
                                                                                    }));
                                                                                }
                                                                            >"Sửa sai → Từ chối"</Button>
                                                                        })}
                                                                        <Button
                                                                            id=format!("work-open-case-{rev_id_case}")
                                                                            variant=ButtonVariant::Outlined
                                                                            state=btn_state
                                                                            on_press=move |_| open_case_for_revision(rev_id_case.clone())
                                                                        >"Mở ca can thiệp"</Button>
                                                                    </div>
                                                                }.into_any()
                                                            }}
                                                        </li>
                                                    }
                                                }).collect_view()}
                                            </ul>
                                        </Stack>
                                    </section>
                                </Surface>
                            </div>

                            <div class="vk-admin-detail-area--actions">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Hậu kiểm bản công khai">
                                    <section id="work-post-review" aria-labelledby="work-pr-title">
                                        <Stack gap=Space::S3>
                                            <Heading level=HeadingLevel::H2 role=TypeRole::Title id="work-pr-title">
                                                "Bản đang công khai & hậu kiểm"
                                            </Heading>
                                            {match pr_state {
                                                Some(Ok(pr)) => {
                                                    let rev = pr.expected_revision_id.clone();
                                                    let dv = pr.expected_decision_version;
                                                    view! {
                                                        <Stack gap=Space::S3>
                                                            <dl class="vk-admin-facts">
                                                                <dt>"Revision đang công khai"</dt>
                                                                <dd class="vk-admin-code" id="work-public-revision">{rev.clone()}</dd>
                                                                <dt>"Phiên bản quyết định kỳ vọng"</dt>
                                                                <dd>{format!("v{dv}")}</dd>
                                                            </dl>
                                                            <Text role=TypeRole::Body tone=TextTone::Muted>
                                                                "Thu hồi bản công khai chỉ rút hiển thị khỏi công chúng; tác phẩm và bản nháp của tác giả vẫn được giữ nguyên."
                                                            </Text>
                                                            <div class="vk-admin-actions">
                                                                <Button
                                                                    id="work-unpublish-btn"
                                                                    variant=ButtonVariant::Danger
                                                                    has_popup="dialog"
                                                                    state=btn_state
                                                                    on_press=move |_| {
                                                                        if locked.get_untracked() {
                                                                            return;
                                                                        }
                                                                        dialog_op.set_value(Some(WorkDialogOp::Unpublish {
                                                                            expected_revision_id: rev.clone(),
                                                                            expected_decision_version: dv,
                                                                        }));
                                                                        dialog_spec.set(Some(ReasonDialogSpec {
                                                                            title: "Thu hồi bản đang công khai?".into(),
                                                                            context: format!(
                                                                                "Rút hiển thị công khai bản {} (qđ kỳ vọng v{}). Tác giả vẫn giữ tác phẩm và có thể sửa hoặc phản đối.",
                                                                                rev, dv
                                                                            ),
                                                                            danger: true,
                                                                            reason_kind: ReasonKind::Decision,
                                                                        }));
                                                                    }
                                                                >"Thu hồi bản công khai"</Button>
                                                            </div>
                                                        </Stack>
                                                    }.into_any()
                                                }
                                                Some(Err(Failure::Recused)) => view! {
                                                    <InlineNotice
                                                        tone=Tone::Warning
                                                        message="Bạn là tác giả của tác phẩm này (MOD-12 tự né). Không thể hậu kiểm hoặc sửa sai trên tác phẩm của chính mình."
                                                    />
                                                }.into_any(),
                                                _ => view! {
                                                    <InlineNotice
                                                        tone=Tone::Info
                                                        message="Không có bản đang công khai đủ điều kiện thu hồi (hoặc đang có ca mở / tác phẩm không ở trạng thái công khai)."
                                                    />
                                                }.into_any(),
                                            }}
                                        </Stack>
                                    </section>
                                </Surface>
                            </div>

                            <div class="vk-admin-detail-area--history">
                                <WorkHistorySection
                                    history=history
                                    public_revision_id=public_revision_id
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

async fn futures_join<A, B>(
    a: impl std::future::Future<Output = A>,
    b: impl std::future::Future<Output = B>,
) -> (A, B) {
    let ra = a.await;
    let rb = b.await;
    (ra, rb)
}
