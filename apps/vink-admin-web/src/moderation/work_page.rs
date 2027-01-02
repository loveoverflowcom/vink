//! `/moderation/works/:work_id`: work-level post-review unpublish (preserving author work &
//! drafts), revision-scoped proactive correction (with 5m step-up reauth), opening intervention
//! cases, and full revision-grouped moderation history.

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use vink_ui::{
    ActionState, Button, ButtonVariant, Heading, HeadingLevel, IconName, InlineNotice, LoadingView,
    Radius, Space, Stack, Surface, SurfaceTone, Text, TextTone, Tone, TypeRole,
};

use super::shared::{
    AskDialog, LoadErrorView, LoadProblem, StaleBanner, StaleNote, WorkHistorySection,
};
use super::state::{group_work_history, outcome_label};
use super::{ModerationBackLink, ModerationStore, navigate_back_from_moderation};
use crate::api::{self, CorrectionVerdict, Failure};
use crate::ask::Ask;
use crate::drafts::{Drafts, dialog_key};
use crate::notice::{ActionNotice, ActionNoticeView};
use crate::reauth::Reauth;
use crate::report_return::{ReportReturn, report_return, with_report_return};
use crate::subject::{Landed, SubjectPage, SubjectWrite};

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

fn place(work_id: &str) -> String {
    format!("/moderation/works/{work_id}")
}

fn corrected(result: api::WorkCorrection) -> String {
    if result.outcome == "approved" {
        "Đã đổi quyết định thành duyệt.".into()
    } else {
        "Đã đổi quyết định thành từ chối.".into()
    }
}

#[component]
pub fn WorkPage() -> impl IntoView {
    let store = ModerationStore::get();
    let returning = ReportReturn::get();
    let reauth = Reauth::get();
    let navigate = StoredValue::new_local(use_navigate());
    let params = use_params_map();
    let work_id = Memo::new(move |_| params.with(|p| p.get("work_id").unwrap_or_default()));
    let return_report = report_return();

    let history = RwSignal::new(None::<api::ModerationHistory>);
    let post_review = RwSignal::new(None::<Result<api::WorkPostReview, Failure>>);
    let loading = RwSignal::new(false);
    let load_error = RwSignal::new(None::<LoadProblem>);
    let stale = RwSignal::new(false);
    let action_notice = RwSignal::new(None::<ActionNotice>);
    let page = SubjectPage::new(store.session, work_id);

    let drafts = Drafts::get();
    let dialog_spec = RwSignal::new(None::<Ask>);
    let dialog_op = StoredValue::new(None::<WorkDialogOp>);

    let load_work = move |wid: String, clear_notice: bool| {
        let Some(ticket) = page.begin_read(&wid) else {
            return;
        };
        loading.set(true);
        load_error.set(None);
        if clear_notice {
            action_notice.set(None);
        }
        leptos::task::spawn_local(async move {
            let (hist_reply, pr_reply) =
                futures_join(api::get_work_history(&wid), api::get_work_post_review(&wid)).await;
            if !page.read_current(&ticket) {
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
                    load_error.set(Some(LoadProblem::from(&err)));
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
        page.open_subject();
        load_work(wid, true);
    });

    let go_back = move || {
        navigate_back_from_moderation(
            return_report.get_untracked(),
            returning,
            store,
            &move |to| {
                navigate.with_value(|nav| nav(to, Default::default()));
            },
        );
    };

    // Closes the write. Its page shows the outcome; a page left meanwhile only loses what was sent.
    let settle_write = move |write: SubjectWrite,
                             outcome: Result<String, Failure>,
                             sent: Option<(Ask, String)>| {
        let landed = page.land(&write, &outcome);
        if outcome.is_ok()
            && landed != Landed::Dropped
            && let Some((ask, reason)) = sent
        {
            drafts.forget_sent(&dialog_key(&place(write.subject()), &ask), &reason);
        }
        if landed != Landed::Here {
            return;
        }
        dialog_spec.set(None);
        match outcome {
            Ok(msg) => {
                stale.set(false);
                action_notice.set(Some(ActionNotice {
                    tone: Tone::Success,
                    message: msg,
                    reconcile: false,
                }));
                load_work(write.subject().to_owned(), false);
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
        }
    };

    let on_dialog_submit = Callback::new(move |reason: String| {
        let wid = work_id.get_untracked();
        let Some(op) = dialog_op.get_value() else {
            return;
        };
        let Some(write) = page.begin_write(&wid) else {
            return;
        };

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
                        reason.clone(),
                    )
                    .await;
                    settle_write(
                        write,
                        reply.map(|_| "Đã thu hồi bản công khai.".to_owned()),
                        Some((Ask::Unpublish, reason)),
                    );
                });
            }
            WorkDialogOp::Correct {
                revision_id,
                expected_decision_version,
                verdict,
            } => {
                let ask = match verdict {
                    CorrectionVerdict::Approved => Ask::CorrectToApproved,
                    CorrectionVerdict::Rejected => Ask::CorrectToRejected,
                };
                let (task, act) = (ask.task(), ask.act());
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
                    if reply.as_ref().err() != Some(&Failure::Reauthenticate) {
                        settle_write(write, reply.map(corrected), Some((ask, pending.reason)));
                        return;
                    }
                    if page.finish(&write) != Landed::Here {
                        return;
                    }
                    dialog_spec.set(None);
                    reauth.request(
                        &task,
                        act,
                        Callback::new(move |_| {
                            let cmd = pending.clone();
                            let ask = ask.clone();
                            let Some(check) = page.begin_write(&cmd.work_id) else {
                                return;
                            };
                            leptos::task::spawn_local(async move {
                                let latest = match api::get_work_history(&cmd.work_id).await {
                                    Ok(latest) => latest,
                                    Err(err) => return settle_write(check, Err(err), None),
                                };
                                // Nothing was sent yet: a page left meanwhile sends nothing.
                                if page.finish(&check) != Landed::Here {
                                    return;
                                }
                                let still_matches =
                                    group_work_history(&latest.events).iter().any(|g| {
                                        g.revision_id == cmd.revision_id
                                            && g.latest_decision_version
                                                == cmd.expected_decision_version
                                            && g.open_appeal_id.is_none()
                                    });
                                if !still_matches {
                                    history.set(Some(latest));
                                    stale.set(true);
                                    action_notice.set(Some(ActionNotice {
                                        tone: Tone::Warning,
                                        message: Failure::Conflict.message(),
                                        reconcile: true,
                                    }));
                                    return;
                                }
                                let Some(write) = page.begin_write(&cmd.work_id) else {
                                    return;
                                };
                                let replay = api::correct_work(
                                    &cmd.work_id,
                                    &cmd.revision_id,
                                    cmd.expected_decision_version,
                                    cmd.verdict,
                                    cmd.reason.clone(),
                                )
                                .await;
                                settle_write(write, replay.map(corrected), Some((ask, cmd.reason)));
                            });
                        }),
                    );
                });
            }
        }
    });

    let open_case_for_revision = move |rev_id: String| {
        let wid = work_id.get_untracked();
        let Some(write) = page.begin_write(&wid) else {
            return;
        };
        action_notice.set(None);
        leptos::task::spawn_local(async move {
            let opened = match api::open_work_case(&wid, &rev_id).await {
                Ok(opened) => opened,
                Err(err) => return settle_write(write, Err(err), None),
            };
            if page.finish(&write) != Landed::Here {
                return;
            }
            let target = with_report_return(
                &format!("/moderation/cases/{}", opened.case_id),
                return_report.get_untracked().as_deref(),
            );
            navigate.with_value(|nav| nav(&target, Default::default()));
        });
    };

    let busy = page.busy();
    let locked = Signal::derive(move || stale.get() || busy.get());

    let btn_state = Signal::derive(move || {
        if busy.get() {
            ActionState::pending("Đang lưu")
        } else if stale.get() {
            ActionState::Disabled { reason: None }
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
                <ModerationBackLink id="work-back" return_report on_back=Callback::new(move |_| go_back()) />
                <Button
                    id="work-reload"
                    variant=ButtonVariant::Tonal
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
                    <LoadingView />
                    <span class="vk-ui-visually-hidden">"Đang tải lịch sử và trạng thái hậu kiểm…"</span>
                </div>
            })}

            {move || load_error.get().map(|problem| view! {
                <LoadErrorView
                    id="work-load-error"
                    problem
                    missing="Không tìm thấy tác phẩm này"
                    on_retry=Callback::new(move |_| load_work(work_id.get_untracked(), true))
                    on_back=Callback::new(move |_| navigate.with_value(|nav| nav("/moderation", Default::default())))
                />
            })}

            {move || history.get().map(|h| {
                let groups = group_work_history(&h.events);
                let revision_rows = groups.iter().map(|group| view! {
                    <crate::identity::ReferenceRow
                        term=format!("Mã bản {}", group.label)
                        value=group.revision_id.clone()
                    />
                }).collect_view();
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
                            <crate::identity::ReferenceBlock id="work-reference" list_id="work-facts">
                                <crate::identity::ReferenceRow
                                    term="Mã tác phẩm"
                                    copy_id="work-copy-id"
                                    value=h.work_id.clone()
                                />
                                {revision_rows}
                            </crate::identity::ReferenceBlock>
                        </header>

                        <StaleBanner
                            id="work-stale-notice"
                            visible=stale
                            notice=action_notice
                            on_reload=Callback::new(move |_| load_work(work_id.get_untracked(), true))
                        />

                        <ActionNoticeView
                            id="work-action-notice"
                            notice=action_notice
                            quiet=stale
                            on_reconcile=Callback::new(move |_| load_work(work_id.get_untracked(), false))
                        />

                        <div class="vk-admin-detail-grid">
                            <div class="vk-admin-detail-area--evidence">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Sửa sai chủ động theo phiên bản">
                                    <section id="work-revisions-actions" aria-labelledby="work-rev-actions-title">
                                        <Stack gap=Space::S3>
                                            <Heading level=HeadingLevel::H2 role=TypeRole::Title id="work-rev-actions-title">
                                                "Sửa sai chủ động & mở ca theo phiên bản"
                                            </Heading>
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
                                                                <span class="vk-admin-code">{crate::identity::short_id(&rev_id)}</span>
                                                            </div>
                                                            {if let Some(aid) = open_appeal {
                                                                view! {
                                                                    <p class="vk-admin-event__line">
                                                                        "Đang có phản đối mở — "
                                                                        <a href=format!("/moderation/appeals/{aid}")>"Mở phản đối để kết luận"</a>
                                                                    </p>
                                                                }.into_any()
                                                            } else if recused {
                                                                view! {
                                                                    <p class="vk-admin-summary">"Bạn không thể quyết định trên tác phẩm của chính mình."</p>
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
                                                                                described_by="work-revisions-stale-note"
                                                                                describe_when=stale
                                                                                on_press=move |_| {
                                                                                    if locked.get_untracked() {
                                                                                        return;
                                                                                    }
                                                                                    dialog_op.set_value(Some(WorkDialogOp::Correct {
                                                                                        revision_id: rev_id_approve.clone(),
                                                                                        expected_decision_version: dv,
                                                                                        verdict: CorrectionVerdict::Approved,
                                                                                    }));
                                                                                    dialog_spec.set(Some(Ask::CorrectToApproved));
                                                                                }
                                                                            >"Sửa sai → Duyệt"</Button>
                                                                            <Button
                                                                                id=format!("work-correct-reject-{rev_id_reject}")
                                                                                variant=ButtonVariant::DangerTonal
                                                                                has_popup="dialog"
                                                                                state=btn_state
                                                                                described_by="work-revisions-stale-note"
                                                                                describe_when=stale
                                                                                on_press=move |_| {
                                                                                    if locked.get_untracked() {
                                                                                        return;
                                                                                    }
                                                                                    dialog_op.set_value(Some(WorkDialogOp::Correct {
                                                                                        revision_id: rev_id_reject.clone(),
                                                                                        expected_decision_version: dv,
                                                                                        verdict: CorrectionVerdict::Rejected,
                                                                                    }));
                                                                                    dialog_spec.set(Some(Ask::CorrectToRejected));
                                                                                }
                                                                            >"Sửa sai → Từ chối"</Button>
                                                                        })}
                                                                        <Button
                                                                            id=format!("work-open-case-{rev_id_case}")
                                                                            variant=ButtonVariant::Text
                                                                            state=btn_state
                                                                            described_by="work-revisions-stale-note"
                                                                            describe_when=stale
                                                                            on_press=move |_| open_case_for_revision(rev_id_case.clone())
                                                                        >"Mở ca can thiệp"</Button>
                                                                    </div>
                                                                }.into_any()
                                                            }}
                                                        </li>
                                                    }
                                                }).collect_view()}
                                            </ul>
                                            <StaleNote id="work-revisions-stale-note" visible=stale />
                                        </Stack>
                                    </section>
                                </Surface>
                            </div>

                            <div class="vk-admin-detail-area--actions vk-admin-detail-area--pinned">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg label="Hậu kiểm bản công khai">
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
                                                            <dl class="vk-admin-facts vk-admin-facts--rows">
                                                                <div>
                                                                    <dt>"Bản công khai"</dt>
                                                                    <dd>
                                                                        <crate::identity::CopyableId
                                                                            id="work-public-revision"
                                                                            value=rev.clone()
                                                                            what="mã bản công khai"
                                                                        />
                                                                    </dd>
                                                                </div>
                                                                <div>
                                                                    <dt>"Phiên bản quyết định"</dt>
                                                                    <dd>{format!("v{dv}")}</dd>
                                                                </div>
                                                            </dl>
                                                            <div class="vk-admin-decision__actions vk-admin-divider">
                                                                <Text role=TypeRole::Caption tone=TextTone::Muted>
                                                                    "Chỉ rút khỏi công chúng. Tác phẩm và bản nháp của tác giả vẫn được giữ nguyên."
                                                                </Text>
                                                                <Button
                                                                    id="work-unpublish-btn"
                                                                    variant=ButtonVariant::DangerTonal
                                                                    has_popup="dialog"
                                                                    state=btn_state
                                                                    described_by="work-post-review-stale-note"
                                                                    describe_when=stale
                                                                    on_press=move |_| {
                                                                        if locked.get_untracked() {
                                                                            return;
                                                                        }
                                                                        dialog_op.set_value(Some(WorkDialogOp::Unpublish {
                                                                            expected_revision_id: rev.clone(),
                                                                            expected_decision_version: dv,
                                                                        }));
                                                                        dialog_spec.set(Some(Ask::Unpublish));
                                                                    }
                                                                >"Thu hồi bản công khai"</Button>
                                                                <StaleNote id="work-post-review-stale-note" visible=stale />
                                                            </div>
                                                        </Stack>
                                                    }.into_any()
                                                }
                                                Some(Err(Failure::Recused)) => view! {
                                                    <InlineNotice
                                                        tone=Tone::Warning
                                                        message="Bạn không thể hậu kiểm hoặc sửa sai trên tác phẩm của chính mình."
                                                    />
                                                }.into_any(),
                                                _ => view! {
                                                    <InlineNotice
                                                        tone=Tone::Info
                                                        message="Không có bản công khai nào thu hồi được. Có thể tác phẩm không công khai hoặc đang có ca mở."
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

            <AskDialog
                ask=dialog_spec
                place=Signal::derive(move || place(&work_id.get()))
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
