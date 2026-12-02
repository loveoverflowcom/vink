//! Private, on-demand review details for one Desk work.
use std::collections::BTreeMap;

use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::{use_location, use_params_map};
use vink_ui::{
    ActionState, ActionSurface, Button, ButtonVariant, Dialog, DialogKind, IconButton, IconName,
    TextArea, TextInput,
};

use super::publication::decision_label;
use crate::account::Session;
use crate::contract::{
    ApiError,
    moderation::{Appeal, AuthorWorkDecision, AuthorWorkReview, Filed},
    publication::AuthorRevision,
};
use crate::{api, draft_list};

const CONTENT_CLASS: &str = "grid gap-vk-3 [min-inline-size:0] wrap-anywhere";
#[cfg(feature = "browser")]
const ROW_ENTRY: &str = "vink-desk-review";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ReviewTarget {
    work_id: String,
    decision: Option<(String, i64)>,
}

impl ReviewTarget {
    fn work(work_id: String) -> Self {
        Self {
            work_id,
            decision: None,
        }
    }

    pub(super) fn href(&self) -> String {
        match &self.decision {
            Some((revision, version)) => decision_review_href(&self.work_id, revision, *version),
            None => work_review_href(&self.work_id),
        }
    }
}

pub(super) fn work_review_href(work: &str) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.append_pair("review", work);
    format!("/ban-viet?{}", query.finish())
}

/// Notifications uses this URL for a private work_moderation_decision target.
pub(crate) fn decision_review_href(work: &str, revision: &str, version: i64) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query
        .append_pair("review", work)
        .append_pair("revision", revision)
        .append_pair("decision", &version.to_string());
    format!("/ban-viet?{}", query.finish())
}

fn canonical_id(value: &str) -> Option<String> {
    (value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        }))
    .then(|| value.to_ascii_lowercase())
}

fn parse_target(query: &str) -> Option<Result<ReviewTarget, ()>> {
    let (mut work, mut revision, mut decision) = (None, None, None);
    for (key, value) in url::form_urlencoded::parse(query.trim_start_matches('?').as_bytes()) {
        let field = match key.as_ref() {
            "review" => &mut work,
            "revision" => &mut revision,
            "decision" => &mut decision,
            _ => continue,
        };
        if field.replace(value).is_some() {
            return Some(Err(()));
        }
    }
    if work.is_none() && revision.is_none() && decision.is_none() {
        return None;
    }
    Some((|| {
        let work_id = work.as_deref().and_then(canonical_id).ok_or(())?;
        let decision = match (revision, decision) {
            (None, None) => None,
            (Some(revision), Some(version)) => {
                let revision = canonical_id(&revision).ok_or(())?;
                let version = version.parse::<i64>().ok().filter(|v| *v > 0).ok_or(())?;
                Some((revision, version))
            }
            _ => return Err(()),
        };
        Ok(ReviewTarget { work_id, decision })
    })())
}

pub(super) fn use_review_target() -> Memo<Option<Result<ReviewTarget, ()>>> {
    let search = use_location().search;
    Memo::new(move |_| search.with(|query| parse_target(query)))
}

#[cfg(feature = "browser")]
pub(super) fn desk_return_href(next: &str) -> Option<String> {
    if next == "/ban-viet" {
        return Some(next.into());
    }
    parse_target(next.strip_prefix("/ban-viet?")?)?
        .ok()
        .map(|target| target.href())
}

#[component]
pub fn LegacyDeskReview() -> impl IntoView {
    super::ResponseStatus::capture().set_no_store();
    let params = use_params_map();
    let href = Memo::new(move |_| work_review_href(&params.read().get("id").unwrap_or_default()));
    super::ResponseStatus::capture().redirect(&href.get_untracked());
    #[cfg(feature = "browser")]
    {
        let navigate = leptos_router::hooks::use_navigate();
        Effect::new(move |_| {
            navigate(
                &href.get(),
                leptos_router::NavigateOptions {
                    replace: true,
                    ..Default::default()
                },
            )
        });
    }
    view! {
        <Title text="Bàn viết — Vink" /><Meta name="robots" content="noindex" />
        <vink_ui::Link href=Signal::derive(move || href.get())>"Mở kiểm duyệt trong Bàn viết"</vink_ui::Link>
    }
}

pub(super) fn use_open_review() -> Callback<ReviewTarget> {
    #[cfg(feature = "browser")]
    let navigate = leptos_router::hooks::use_navigate();
    Callback::new(move |target: ReviewTarget| {
        #[cfg(feature = "browser")]
        navigate(
            &target.href(),
            leptos_router::NavigateOptions {
                scroll: false,
                state: ROW_ENTRY.into(),
                ..Default::default()
            },
        );
        #[cfg(not(feature = "browser"))]
        let _ = target;
    })
}

fn trigger_id(work_id: &str) -> String {
    format!("desk-review-trigger-{work_id}")
}

#[component]
pub(super) fn ReviewTrigger(
    work_id: String,
    title: Signal<String>,
    open: Callback<ReviewTarget>,
    review_pointer: RwSignal<Option<bool>>,
) -> impl IntoView {
    let target = StoredValue::new(ReviewTarget::work(work_id.clone()));
    let button = NodeRef::<leptos::html::Button>::new();
    view! {
        <div class="vk-desk-review-action" on:click:capture=move |event: leptos::ev::MouseEvent| {
            #[cfg(feature = "browser")]
            {
                use wasm_bindgen::JsCast;
                let target = event.target().and_then(|target| target.dyn_into::<web_sys::Node>().ok());
                if !event.default_prevented()
                    && let (Some(button), Some(target)) = (button.get_untracked(), target)
                    && button.contains(Some(&target))
                {
                    // Keyboard and DOM activation click with zero detail, even after a cancelled pointer gesture.
                    review_pointer.set(Some(event.detail() > 0));
                }
            }
            #[cfg(not(feature = "browser"))]
            let _ = (event, review_pointer);
        }>
            <Button
                button_ref=button
                id=trigger_id(&work_id)
                variant=ButtonVariant::Text
                leading=IconName::VerifiedUser
                has_popup="dialog"
                accessible_label=Signal::derive(move || format!("Xem kiểm duyệt của {}", title.get()))
                on_press=Callback::new(move |()| open.run(target.get_value()))
            >
                "Xem kiểm duyệt"
            </Button>
        </div>
    }
}

pub(super) fn exact_target(target: &Option<Result<ReviewTarget, ()>>) -> Option<ReviewTarget> {
    target
        .as_ref()?
        .as_ref()
        .ok()
        .filter(|target| target.decision.is_some())
        .cloned()
}

#[component]
pub(super) fn ExactDeskDecision(session: Session) -> impl IntoView {
    let target = use_review_target();
    #[cfg(feature = "browser")]
    Effect::new(move |_| {
        if target.with(|target| exact_target(target).is_some()) {
            super::focus_recovery("desk-decision-back");
        }
    });
    view! {
        <section class="vk-notif-page vk-notif-decision" aria-label="Kết quả kiểm duyệt">
            <vink_ui::BackLink attr:id="desk-decision-back" href="/ban-viet" label="Kết quả kiểm duyệt" />
            <For each=move || session.profile_scope.get().zip(target.with(exact_target)) key=Clone::clone
                children=move |(scope, target)| view! { <ReviewDetails target session scope /> } />
            <Show when=move || session.profile_scope.with(Option::is_none)>
                {move || match session.standing.get() {
                    crate::session::Standing::Unknown | crate::session::Standing::Active(_) => view! {
                        <crate::ui::PendingRead label="Đang kiểm tra phiên đăng nhập…" />
                    }.into_any(),
                    crate::session::Standing::Unavailable => view! {
                        <Button variant=ButtonVariant::Tonal on_press=move |_| session.refresh()>"Kiểm tra lại phiên"</Button>
                    }.into_any(),
                    _ => view! { <p role="status">"Đăng nhập để mở quyết định kiểm duyệt của bạn."</p> }.into_any(),
                }}
            </Show>
        </section>
    }
}

#[component]
pub(super) fn DeskReview(
    session: Session,
    review_pointer: RwSignal<Option<bool>>,
) -> impl IntoView {
    let target = use_review_target();
    let open = Signal::derive(move || target.with(Option::is_some));
    #[cfg(feature = "browser")]
    let closing = StoredValue::new(false);
    let close = Callback::new({
        #[cfg(feature = "browser")]
        let navigate = leptos_router::hooks::use_navigate();
        move |()| {
            #[cfg(feature = "browser")]
            {
                if closing.get_value() {
                    return;
                }
                // History traversal is asynchronous. Repeated dismissals must consume one entry.
                if row_history_entry()
                    && let Ok(history) = window().history()
                {
                    closing.set_value(true);
                    if history.back().is_ok() {
                        return;
                    }
                    closing.set_value(false);
                }
                navigate(
                    "/ban-viet",
                    leptos_router::NavigateOptions {
                        replace: true,
                        scroll: false,
                        ..Default::default()
                    },
                );
            }
        }
    });

    #[cfg(feature = "browser")]
    Effect::new(move |previous: Option<(bool, Option<String>)>| {
        let current = target.get();
        closing.set_value(false);
        if current.is_none()
            && let Some((true, trigger)) = previous
        {
            review_pointer.set(None);
            recover_desk_focus(trigger, target);
        }
        let trigger = match &current {
            Some(Ok(target)) if row_history_entry() => Some(trigger_id(&target.work_id)),
            _ => None,
        };
        (current.is_some(), trigger)
    });

    view! {
        <Dialog id="desk-review" open title="Kết quả kiểm duyệt" kind=DialogKind::Sheet focus_title=true
            open_with_pointer=Signal::derive(move || Some(review_pointer.get().unwrap_or(false)))
            on_dismiss=move |_| close.run(())
            header_action=move || view! {
                <IconButton id="desk-review-close" label="Đóng chi tiết kiểm duyệt" icon=IconName::Close
                    surface=ActionSurface::Tonal on_press=move |_| close.run(()) />
            }>
            <Show when=move || target.with(|target| matches!(target, Some(Err(()))))>
                <p role="alert">"Đường dẫn kiểm duyệt chưa hợp lệ."</p>
            </Show>
            <For each=move || session.profile_scope.get().zip(target.get().and_then(Result::ok)) key=Clone::clone
                children=move |(scope, target)| view! { <ReviewDetails target session scope /> } />
        </Dialog>
    }
}

#[cfg(feature = "browser")]
fn row_history_entry() -> bool {
    window()
        .history()
        .ok()
        .and_then(|history| history.state().ok())
        .and_then(|state| state.as_string())
        .as_deref()
        == Some(ROW_ENTRY)
}

#[cfg(feature = "browser")]
pub(super) fn recover_desk_focus(
    trigger: Option<String>,
    target: Memo<Option<Result<ReviewTarget, ()>>>,
) {
    use wasm_bindgen::JsCast;
    request_animation_frame(move || {
        if target.try_get_untracked() != Some(None)
            || window().location().pathname().as_deref() != Ok("/ban-viet")
        {
            return;
        }
        let document = document();
        if document.active_element().is_some_and(|element| {
            !matches!(element.tag_name().as_str(), "BODY" | "HTML") && element.id() != "noi-dung"
        }) {
            return;
        }
        let control = trigger
            .as_deref()
            .and_then(|id| document.get_element_by_id(id))
            .or_else(|| document.get_element_by_id("desk-title"));
        if let Some(control) = control.and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok()) {
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = control.focus_with_options(&options);
        }
    });
}

async fn fetch_review(
    work: &str,
    still_current: impl Fn() -> bool,
) -> Result<AuthorWorkReview, ApiError> {
    if !still_current() {
        return Err(ApiError::Unauthenticated);
    }
    let review: AuthorWorkReview = api::moderation_get(&api::author_work_review_path(work)).await?;
    if !still_current() {
        return Err(ApiError::Unauthenticated);
    }
    if review.state.work_id != work {
        return Err(ApiError::NotFound);
    }
    Ok(review)
}

type AppealTarget = (String, i64);

#[derive(Clone, Copy)]
struct AppealActions {
    submit: Callback<AppealTarget>,
    reasons: RwSignal<BTreeMap<AppealTarget, String>>,
    busy: RwSignal<bool>,
    receipts: RwSignal<Vec<Appeal>>,
}

#[component]
fn ReviewDetails(target: ReviewTarget, session: Session, scope: String) -> impl IntoView {
    let target = StoredValue::new(target);
    let scope = StoredValue::new(scope);
    let feedback = RwSignal::new("");
    let unconfirmed = RwSignal::new(None::<(String, i64)>);
    let generation = RwSignal::new(0u64);
    let data = LocalResource::new(move || {
        let work = target.with_value(|target| target.work_id.clone());
        let attempt = generation.get();
        let expected_scope = scope.get_value();
        async move {
            let still_current = || {
                generation.try_get_untracked() == Some(attempt)
                    && session.profile_scope.try_get_untracked().flatten().as_ref()
                        == Some(&expected_scope)
            };
            let result = fetch_review(&work, still_current).await;
            if still_current()
                && let Ok(review) = &result
                && let Some((revision, version)) = unconfirmed.get_untracked()
            {
                let recorded = review.appeals.iter().any(|appeal| {
                    appeal.revision_id == revision && appeal.decision_version == version
                });
                feedback.set(if recorded {
                    "Vink đã ghi nhận yêu cầu xem xét."
                } else {
                    "Chưa thấy hồ sơ phản đối cho quyết định này."
                });
                unconfirmed.set(None);
            }
            (attempt, result)
        }
    });
    let busy = RwSignal::new(false);
    let denied = RwSignal::new(None::<ApiError>);
    let receipts = RwSignal::new(Vec::<Appeal>::new());
    let reasons = RwSignal::new(BTreeMap::<AppealTarget, String>::new());
    let submit = Callback::new(move |(revision, version): AppealTarget| {
        if busy.get_untracked()
            || denied.with_untracked(Option::is_some)
            || !data.with_untracked(|read| matches!(read, Some((attempt, Ok(_))) if *attempt == generation.get_untracked()))
            || session.profile_scope.get_untracked().as_ref() != Some(&scope.get_value())
        {
            return;
        }
        if receipts.with_untracked(|rows| {
            rows.iter()
                .any(|a| a.revision_id == revision && a.decision_version == version)
        }) {
            return;
        }
        let work = target.with_value(|target| target.work_id.clone());
        let expected_scope = scope.get_value();
        let generation_at_start = generation.get_untracked();
        let path = api::file_appeal_path(&work, &revision);
        let key = (revision.clone(), version);
        let mut request = serde_json::json!({"expected_decision_version": version});
        if let Some(reason) = reasons.with_untracked(|values| values.get(&key).cloned()) {
            request["author_reason"] = reason.into();
        }
        busy.set(true);
        feedback.set("");
        leptos::task::spawn_local(async move {
            let result = api::moderation_post(&path, &request)
                .await
                .and_then(|body| {
                    serde_json::from_value::<Filed>(body)
                        .map_err(|_| ApiError::Unexpected { status: 200 })
                });
            if session.profile_scope.try_get_untracked().flatten() != Some(expected_scope)
                || generation.try_get_untracked() != Some(generation_at_start)
            {
                return;
            }
            match result {
                Ok(filed)
                    if filed.appeal.work_id == work
                        && filed.appeal.revision_id == revision
                        && filed.appeal.decision_version == version =>
                {
                    #[cfg(feature = "browser")]
                    let held_focus = document().active_element().is_some_and(|element| {
                        element.id() == format!("file-appeal-{revision}-{version}")
                    });
                    receipts.update(|rows| rows.push(filed.appeal));
                    reasons.update(|values| {
                        values.remove(&key);
                    });
                    feedback.set(if filed.replayed {
                        "Yêu cầu xem xét đã có hồ sơ."
                    } else {
                        "Vink đã ghi nhận yêu cầu xem xét."
                    });
                    #[cfg(feature = "browser")]
                    if held_focus {
                        let feedback = document().get_element_by_id("desk-review-feedback");
                        request_animation_frame(move || {
                            use wasm_bindgen::JsCast;
                            if generation.try_get_untracked() == Some(generation_at_start + 1)
                                && document()
                                    .active_element()
                                    .is_some_and(|el| el.tag_name() == "BODY")
                                && let Some(feedback) = feedback
                                    .filter(|el| el.is_connected())
                                    .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
                            {
                                let options = web_sys::FocusOptions::new();
                                options.set_prevent_scroll(true);
                                let _ = feedback.focus_with_options(&options);
                            }
                        });
                    }
                }
                Err(error) if access_error(&error) => {
                    denied.set(Some(error));
                    busy.set(false);
                    return;
                }
                Err(ApiError::Invalid { .. }) => {
                    feedback.set("Lý do chưa hợp lệ. Hãy dùng tối đa 2.000 ký tự văn bản.");
                    busy.set(false);
                    return;
                }
                Err(ApiError::VersionConflict { .. } | ApiError::Unexpected { status: 409 }) => {
                    feedback.set("Quyết định đã thay đổi.")
                }
                _ => {
                    unconfirmed.set(Some((revision, version)));
                    feedback.set("Chưa xác nhận được kết quả gửi yêu cầu.");
                }
            }
            generation.update(|n| *n += 1);
            busy.set(false);
        });
    });

    let actions = AppealActions {
        submit,
        reasons,
        busy,
        receipts,
    };
    view! {
        <div id="desk-review-content" class=CONTENT_CLASS>
            <p id="desk-review-feedback" tabindex="-1" role="status">{move || feedback.get()}</p>
            <Suspense fallback=|| view! { <crate::ui::PendingRead label="Đang tải chi tiết kiểm duyệt…" /> }>
                {move || {
                    if let Some(error) = denied.get() {
                        return view! { <p role="alert">{read_error(&error)}</p> }.into_any();
                    }
                    let current = generation.get();
                    match data.get() {
                        Some((attempt, Ok(data))) if current == attempt =>
                            review_content(data, &target.get_value(), actions),
                        Some((attempt, Err(error))) if current == attempt => view! {
                            <p role="alert">{read_error(&error)}</p>
                            {(!access_error(&error)).then(move || view! {
                                <Button id="desk-review-retry" variant=ButtonVariant::Tonal
                                    on_press=move |_| {
                                        if generation.get_untracked() == attempt {
                                            generation.update(|n| *n += 1);
                                        }
                                    }>"Thử lại"</Button>
                            })}
                        }.into_any(),
                        _ => ().into_any(),
                    }
                }}
            </Suspense>
        </div>
    }
}

fn access_error(error: &ApiError) -> bool {
    matches!(
        error,
        ApiError::Unauthenticated | ApiError::Forbidden | ApiError::NotFound
    )
}

fn read_error(error: &ApiError) -> &'static str {
    match error {
        ApiError::Unauthenticated => {
            "Phiên đăng nhập đã thay đổi. Hãy mở Tài khoản để kiểm tra lại."
        }
        ApiError::Forbidden | ApiError::NotFound => "Không mở được tác phẩm hoặc quyết định này.",
        _ => "Chưa tải được chi tiết kiểm duyệt.",
    }
}

fn review_content(
    data: AuthorWorkReview,
    target: &ReviewTarget,
    actions: AppealActions,
) -> AnyView {
    let revisions = &data.state.revisions;
    let selected = if let Some((revision_id, version)) = &target.decision {
        let index = revisions
            .iter()
            .position(|revision| &revision.revision_id == revision_id);
        let decision = data.decisions.iter().find(|decision| {
            &decision.revision_id == revision_id && decision.decision_version == *version
        });
        match (index, decision) {
            (Some(index), Some(decision)) => Some((index, Some(decision))),
            _ => return view! { <p role="alert">"Không tìm thấy đúng phiên bản quyết định trong liên kết này."</p> }.into_any(),
        }
    } else {
        let intent = data.state.intent.as_ref().map(|item| &item.revision_id);
        let public = data.state.pointer.as_ref().map(|item| &item.revision_id);
        intent
            .and_then(|id| {
                revisions
                    .iter()
                    .position(|revision| &revision.revision_id == id)
            })
            .or_else(|| {
                public.and_then(|id| {
                    revisions
                        .iter()
                        .position(|revision| &revision.revision_id == id)
                })
            })
            .or_else(|| revisions.len().checked_sub(1))
            .map(|index| (index, None))
    };
    let Some((index, exact)) = selected else {
        return view! { <p>"Tác phẩm này chưa có bản gửi để xem."</p> }.into_any();
    };
    let selected_revision = &revisions[index];
    let main_decision = exact.or_else(|| {
        data.decisions.iter().find(|decision| {
            decision.revision_id == selected_revision.revision_id
                && Some(decision.decision_version) == selected_revision.decision_version
        })
    });

    let main_version = main_decision
        .map(|d| d.decision_version)
        .or(selected_revision.decision_version);
    let main_appeal =
        appeal_for_decision(&data, &selected_revision.revision_id, main_version, true);
    let main = revision_review(&data, index, main_decision, actions, exact.is_some());
    let groups = history_projection(&data, index, main_decision);
    let history = groups.into_iter().map(|group| {
        let submitted = data.state.revisions[group.revision].created_at.clone();
        let rows = group.entries.into_iter().map(|entry| {
            history_entry(&data, group.revision, entry, actions, main_appeal.map(|a| a.id.as_str()))
        }).collect_view();
        view! { <li class="vk-review-history__group">
            <p class="vk-review-history__caption">"Bản chụp lúc "
                <vink_patterns::Timestamp instant=submitted mode=vink_patterns::TimeMode::Absolute disclosure=true />
            </p>
            <ol class="vk-review-history__entries">{rows}</ol>
        </li> }
    }).collect_view();
    view! {
        {main}
        {(!history.is_empty()).then(|| view! {
            <details class="vk-review-history">
                <summary class="vk-review-history__trigger">
                    <vink_ui::Icon name=IconName::History />
                    <span class="vk-review-history__label"><strong>"Lịch sử kiểm duyệt"</strong>
                        <span>"Các lần gửi và kết quả trước đây"</span></span>
                    <span class="vk-review-history__chevron"><vink_ui::Icon name=IconName::ExpandMore /></span>
                </summary>
                <ol class="vk-review-history__groups">{history}</ol>
            </details>
        })}
    }.into_any()
}

/// Pure projection: selection is a revision and optional exact decision version. A captured
/// but unsubmitted snapshot is not history unless the server supplied an actual decision.
#[derive(Debug, PartialEq, Eq)]
struct HistoryGroup {
    revision: usize,
    entries: Vec<HistoryEntry>,
}

#[derive(Debug, PartialEq, Eq)]
enum HistoryEntry {
    Decision(usize),
    State,
    Appeal(usize),
}

fn history_projection(
    data: &AuthorWorkReview,
    selected: usize,
    main: Option<&AuthorWorkDecision>,
) -> Vec<HistoryGroup> {
    use crate::contract::publication::Decision;
    let mut groups = Vec::new();
    let mut order: Vec<usize> = (0..data.state.revisions.len()).collect();
    order.sort_by(|a, b| {
        let left = &data.state.revisions[*a];
        let right = &data.state.revisions[*b];
        vink_intl::utc_instant(&right.created_at)
            .cmp(&vink_intl::utc_instant(&left.created_at))
            .then_with(|| right.revision_id.cmp(&left.revision_id))
    });
    for index in order {
        let revision = &data.state.revisions[index];
        let mut decisions: Vec<usize> = data
            .decisions
            .iter()
            .enumerate()
            .filter(|(_, d)| d.revision_id == revision.revision_id)
            .map(|(i, _)| i)
            .collect();
        decisions.sort_by(|a, b| {
            data.decisions[*b]
                .decision_version
                .cmp(&data.decisions[*a].decision_version)
                .then(a.cmp(b))
        });
        decisions.dedup_by_key(|i| data.decisions[*i].decision_version);
        let has_current = decisions
            .iter()
            .any(|i| Some(data.decisions[*i].decision_version) == revision.decision_version);
        let mut entries: Vec<HistoryEntry> = decisions
            .into_iter()
            .filter(|i| {
                let d = &data.decisions[*i];
                !(index == selected
                    && main.is_some_and(|m| m.decision_version == d.decision_version))
            })
            .map(HistoryEntry::Decision)
            .collect();
        // An unresolved current state (pending/needs-admin/unknown) is itself meaningful.
        if !has_current
            && revision.moderation != Decision::Unsubmitted
            && (index != selected || main.is_some())
        {
            entries.insert(0, HistoryEntry::State);
        }
        // Preserve an appeal even if a legacy response lacks its decision record.
        for (appeal_index, appeal) in data
            .appeals
            .iter()
            .enumerate()
            .filter(|(_, a)| a.revision_id == revision.revision_id)
        {
            let version = appeal
                .resulting_decision_version
                .unwrap_or(appeal.decision_version);
            let has_decision = data
                .decisions
                .iter()
                .any(|d| d.revision_id == appeal.revision_id && d.decision_version == version);
            let is_main = index == selected
                && main
                    .map(|d| d.decision_version)
                    .or(revision.decision_version)
                    .is_some_and(|selected| {
                        selected == version || selected == appeal.decision_version
                    });
            if !has_decision && !is_main {
                entries.push(HistoryEntry::Appeal(appeal_index));
            }
        }
        entries.sort_by(|a, b| {
            let version = |entry: &HistoryEntry| match entry {
                HistoryEntry::Decision(i) => data.decisions[*i].decision_version,
                HistoryEntry::State => revision.decision_version.unwrap_or(i64::MAX),
                HistoryEntry::Appeal(i) => data.appeals[*i].decision_version,
            };
            version(b).cmp(&version(a))
        });
        if !entries.is_empty() {
            groups.push(HistoryGroup {
                revision: index,
                entries,
            });
        }
    }
    groups
}

fn history_entry(
    data: &AuthorWorkReview,
    index: usize,
    entry: HistoryEntry,
    actions: AppealActions,
    main_appeal_id: Option<&str>,
) -> AnyView {
    let revision = &data.state.revisions[index];
    let decision = match entry {
        HistoryEntry::Decision(i) => Some(&data.decisions[i]),
        HistoryEntry::State => None,
        HistoryEntry::Appeal(i) => {
            let appeal = data.appeals[i].clone();
            return view! { <li class="vk-review-history__entry"><strong>"Hồ sơ phản đối"</strong>{appeal_summary(appeal)}</li> }.into_any();
        }
    };
    let status = decision.map_or(revision.moderation, |d| d.outcome);
    let version = decision
        .map(|d| d.decision_version)
        .or(revision.decision_version);
    let historical = decision
        .is_some_and(|d| !d.is_current || Some(d.decision_version) != revision.decision_version);
    let date = decision
        .map_or(&revision.created_at, |d| &d.decided_at)
        .clone();
    let (message, code, alias) = decision.map_or(
        (
            &revision.reason_message,
            &revision.reason_code,
            &revision.decision_reason,
        ),
        |d| (&d.reason_message, &d.reason_code, &d.reason),
    );
    let reason = author_message(
        status,
        message.as_deref(),
        code.as_deref(),
        alias.as_deref(),
    )
    .map(str::to_owned);
    let appeal = appeal_for_decision(data, &revision.revision_id, version, false);
    let can_submit = can_file_appeal(revision, decision, appeal);
    let reason = reason.filter(|_| {
        !is_appeal_resolution(appeal, version)
            || appeal.is_some_and(|a| Some(a.id.as_str()) == main_appeal_id)
    });
    let appeal = appeal
        .filter(|a| Some(a.id.as_str()) != main_appeal_id)
        .cloned();
    let target = StoredValue::new(version.map(|v| (revision.revision_id.clone(), v)));
    let initial_appeal = StoredValue::new(appeal);
    let current_appeal = Memo::new(move |_| {
        initial_appeal.get_value().or_else(|| {
            target.get_value().and_then(|(revision, version)| {
                actions.receipts.with(|rows| {
                    rows.iter()
                        .find(|a| a.revision_id == revision && a.decision_version == version)
                        .cloned()
                })
            })
        })
    });
    let public = data
        .state
        .pointer
        .as_ref()
        .is_some_and(|p| p.revision_id == revision.revision_id);
    let icon = match status {
        crate::contract::publication::Decision::Approved => IconName::Check,
        crate::contract::publication::Decision::Rejected => IconName::Cancel,
        crate::contract::publication::Decision::Pending => IconName::Schedule,
        _ => IconName::Info,
    };
    view! { <li class="vk-review-history__entry">
        <div class="vk-review-history__status"><vink_ui::Icon name=icon /> <strong>{decision_label(status)}</strong>
            {historical.then_some(" · Quyết định trước đây")}</div>
        <p class="vk-review-history__caption"><vink_patterns::Timestamp instant=date mode=vink_patterns::TimeMode::Absolute disclosure=true /></p>
        {public.then(|| view! { <p>{if historical { "Bản này đang công khai theo quyết định hiện hành." } else { "Đang công khai." }}</p> })}
        {reason.map(|text| view! { <p class="wrap-anywhere">{text}</p> })}
        {move || current_appeal.get().map(appeal_summary)}
        <Show when=move || can_submit && current_appeal.with(Option::is_none)>
            {target.get_value().map(|target| view! { <AppealForm target actions /> })}
        </Show>
    </li> }.into_any()
}

fn can_file_appeal(
    revision: &AuthorRevision,
    decision: Option<&AuthorWorkDecision>,
    appeal: Option<&Appeal>,
) -> bool {
    let version = decision
        .map(|d| d.decision_version)
        .or(revision.decision_version);
    let historical =
        decision.is_some_and(|d| !d.is_current) || version != revision.decision_version;
    revision.can_appeal
        && decision.is_none_or(|d| d.can_appeal)
        && !historical
        && appeal.is_none()
        && version.is_some()
}

fn review_tone(status: crate::contract::publication::Decision) -> &'static str {
    use crate::contract::publication::Decision;
    match status {
        Decision::Approved => "success",
        Decision::Rejected => "error",
        Decision::Pending | Decision::NeedsAdmin => "attention",
        Decision::Unsubmitted | Decision::Unknown => "neutral",
    }
}

/// Older Web contracts exposed one alias for either a message or a policy code.
fn author_message<'a>(
    status: crate::contract::publication::Decision,
    message: Option<&'a str>,
    code: Option<&str>,
    alias: Option<&'a str>,
) -> Option<&'a str> {
    message
        .or(alias.filter(|text| Some(*text) != code))
        .filter(|text| !text.trim().is_empty())
        .or((status == crate::contract::publication::Decision::Rejected)
            .then_some("Quyết định này không có lý do được lưu."))
}

/// Result links resolve through the exact work/revision/resulting-decision binding. The
/// original decision link remains valid, including for records predating the result projection.
fn appeal_for_decision<'a>(
    review: &'a AuthorWorkReview,
    revision: &str,
    version: Option<i64>,
    include_original: bool,
) -> Option<&'a Appeal> {
    let version = version?;
    let mut appeals = review
        .appeals
        .iter()
        .filter(|appeal| appeal.work_id == review.state.work_id && appeal.revision_id == revision);
    appeals
        .clone()
        .find(|appeal| appeal.resulting_decision_version == Some(version))
        .or_else(|| {
            appeals.find(|appeal| {
                appeal.decision_version == version
                    && (include_original || appeal.resulting_decision_version.is_none())
            })
        })
}

fn is_appeal_resolution(appeal: Option<&Appeal>, version: Option<i64>) -> bool {
    version.is_some() && appeal.is_some_and(|appeal| appeal.resulting_decision_version == version)
}

fn revision_review(
    data: &AuthorWorkReview,
    index: usize,
    decision: Option<&AuthorWorkDecision>,
    actions: AppealActions,
    exact: bool,
) -> AnyView {
    let revision: &AuthorRevision = &data.state.revisions[index];
    let version = decision
        .map(|decision| decision.decision_version)
        .or(revision.decision_version);
    let historical = decision.is_some_and(|decision| !decision.is_current)
        || version != revision.decision_version;
    let status = decision.map_or(revision.moderation, |decision| decision.outcome);
    let date = decision
        .map_or(&revision.created_at, |decision| &decision.decided_at)
        .clone();
    let (message, code, alias) = match decision {
        Some(d) => (&d.reason_message, &d.reason_code, &d.reason),
        None => (
            &revision.reason_message,
            &revision.reason_code,
            &revision.decision_reason,
        ),
    };
    let reason = author_message(
        status,
        message.as_deref(),
        code.as_deref(),
        alias.as_deref(),
    )
    .map(str::to_owned);
    let title = draft_list::display_title(&revision.title);
    let public = data
        .state
        .pointer
        .as_ref()
        .is_some_and(|pointer| pointer.revision_id == revision.revision_id);
    let public_is_other = data
        .state
        .pointer
        .as_ref()
        .is_some_and(|pointer| pointer.revision_id != revision.revision_id);
    let appeal = appeal_for_decision(data, &revision.revision_id, version, true);
    let reason = reason.filter(|_| !is_appeal_resolution(appeal, version));
    let appeal_target = version.map(|version| (revision.revision_id.clone(), version));
    let can_submit = can_file_appeal(revision, decision, appeal);
    let appeal = StoredValue::new(appeal.cloned());
    let appeal_target = StoredValue::new(appeal_target);
    let display_appeal = Memo::new(move |_| {
        if let Some((revision, version)) = appeal_target.get_value() {
            appeal.get_value().or_else(|| {
                actions.receipts.with(|rows| {
                    rows.iter()
                        .find(|item| {
                            item.revision_id == revision && item.decision_version == version
                        })
                        .cloned()
                })
            })
        } else {
            None
        }
    });

    let action_required = !historical
        && decision.is_some_and(|decision| decision.action_required)
        && appeal.with_value(Option::is_none);
    let submitted = revision.created_at.clone();
    let edit_href = format!("/ban-viet/{}", data.state.work_id);
    view! {
        <article class=if exact { "vk-notif-decision__panel" } else { CONTENT_CLASS }>
            <div class="vk-review-status" data-tone=review_tone(status)>
                <vink_ui::Icon name=match status {
                    crate::contract::publication::Decision::Approved => IconName::Check,
                    crate::contract::publication::Decision::Rejected => IconName::Cancel,
                    crate::contract::publication::Decision::Pending => IconName::Schedule,
                    _ => IconName::Info,
                } />
                <strong>{decision_label(status)}</strong>
                {action_required.then_some(" · Cần xử lý")}
                {historical.then_some(" · Đã có quyết định mới hơn")}
            </div>
            {if exact {
                view! { <h1 class="vk-ui-heading vk-notif-title">{title}</h1> }.into_any()
            } else {
                view! { <h3 class="vk-ui-heading">{title}</h3> }.into_any()
            }}
            <p>
                {if exact {
                    view! { "Bản chụp lúc " <vink_patterns::Timestamp instant=submitted mode=vink_patterns::TimeMode::Absolute disclosure=true /> " · Quyết định lúc " }.into_any()
                } else {
                    let source = if decision.is_some() { "Quyết định lúc " } else { "Bản chụp lúc " };
                    format!("Bản {} · {}{source}", index + 1, version.map(|v| format!("Quyết định {v} · ")).unwrap_or_default()).into_any()
                }}
                <vink_patterns::Timestamp instant=date mode=vink_patterns::TimeMode::Absolute disclosure=true />
            </p>
            {if public {
                view! { <p>{if historical { "Bản này đang công khai theo quyết định hiện hành." } else { "Đang công khai." }}</p> }
            } else if public_is_other {
                view! { <p>"Một phiên bản khác của tác phẩm vẫn đang công khai."</p> }
            } else {
                view! { <p>"Bản này hiện chưa công khai."</p> }
            }}
            {reason.map(|text| view! { <div class="vk-notif-decision__reason vk-review-message">
                {if exact {
                    view! { <h2 class="vk-ui-heading">"Lời nhắn kiểm duyệt"</h2> }.into_any()
                } else {
                    view! { <h4 class="vk-ui-heading">"Lời nhắn kiểm duyệt"</h4> }.into_any()
                }}
                <p class="wrap-anywhere">{text}</p>
            </div> })}
            {move || display_appeal.get().map(appeal_summary)}
            <div class="vk-notif-decision__actions">
            {(exact && action_required).then(|| view! { <a href=edit_href class=ButtonVariant::Filled.classes()>"Sửa trong Bàn viết"</a> })}
            <Show when=move || can_submit && display_appeal.with(Option::is_none)>
                {appeal_target.get_value().map(|target| view! { <AppealForm target actions /> })}
            </Show>
            </div>
            {(exact && historical).then(|| view! { <p>"Quyết định trước đây được lưu để đối chiếu."</p> })}
        </article>
    }.into_any()
}

#[component]
fn AppealForm(target: AppealTarget, actions: AppealActions) -> impl IntoView {
    let button = format!("file-appeal-{}-{}", target.0, target.1);
    let field = format!("appeal-reason-{}-{}", target.0, target.1);
    let target = StoredValue::new(target);
    let composing = RwSignal::new(false);
    let reason = Signal::derive(move || {
        target.with_value(|key| {
            actions
                .reasons
                .with(|values| values.get(key).cloned().unwrap_or_default())
        })
    });
    view! {
        <div class=CONTENT_CLASS>
            <TextArea id=field label="Lý do (không bắt buộc)" value=reason rows=3
                on_input=move |input: TextInput| {
                    composing.set(input.composing);
                    if !actions.busy.get_untracked() {
                        actions.reasons.update(|values| { values.insert(target.get_value(), input.value); });
                    }
                }
                mode=Signal::derive(move || if actions.busy.get() { vink_ui::FieldMode::ReadOnly } else { vink_ui::FieldMode::Editable }) />
            <Button id=button variant=ButtonVariant::Filled
                state=Signal::derive(move || {
                    if actions.busy.get() { ActionState::pending("Đang ghi nhận…") }
                    else if composing.get() { ActionState::disabled("Hãy hoàn tất ký tự đang nhập.") }
                    else { ActionState::Enabled }
                })
                on_press=move |_| {
                    if !composing.get_untracked() { actions.submit.run(target.get_value()); }
                }>
                "Yêu cầu xem xét lại"
            </Button>
        </div>
    }
}

fn appeal_summary(appeal: Appeal) -> impl IntoView {
    let status = match appeal.state.as_str() {
        "open" => "Đã ghi nhận · Đang xem xét",
        "upheld" => "Giữ nguyên quyết định",
        "reversed" => "Chấp nhận yêu cầu xem xét lại",
        "closed" => "Hồ sơ đã đóng",
        _ => "Trạng thái hồ sơ chưa nhận diện được",
    };
    view! {
        <div class=CONTENT_CLASS>
            <p>{status}</p>
            {appeal.author_reason.map(|reason| view! {
                <p class="wrap-anywhere whitespace-pre-wrap">"Lý do của bạn: " {reason}</p>
            })}
            {appeal.resolution_reason.map(|reason| view! { <p>"Lý do kết luận: " {reason}</p> })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: &str = "0192f3a1-0000-7000-8000-0000000000a1";
    const REVISION: &str = "0192f3a1-0000-7000-8000-0000000000b1";

    fn from_href(href: &str) -> Option<Result<ReviewTarget, ()>> {
        let (_, query) = href.split_once('?').unwrap();
        parse_target(query)
    }

    fn fixture() -> AuthorWorkReview {
        serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/publication.review.json"
        ))
        .unwrap()
    }

    #[test]
    fn history_projection_keeps_exact_decision_and_excludes_only_selected_pair() {
        let data = fixture();
        assert_eq!(
            history_projection(&data, 0, Some(&data.decisions[0])),
            vec![HistoryGroup {
                revision: 0,
                entries: vec![HistoryEntry::Decision(1)]
            }]
        );
        assert_eq!(
            history_projection(&data, 0, Some(&data.decisions[1])),
            vec![HistoryGroup {
                revision: 0,
                entries: vec![HistoryEntry::Decision(0)]
            }]
        );
        assert_eq!(
            data.decisions[1].reason_message.as_deref(),
            Some("Cần xem lại chính sách")
        );
        assert_eq!(
            data.appeals[0].decision_version,
            data.decisions[1].decision_version
        );
    }

    #[test]
    fn history_projection_handles_empty_unsubmitted_pending_and_multiple_revisions() {
        use crate::contract::publication::Decision;
        let mut data = fixture();
        data.appeals[0].resulting_decision_version = None;
        data.decisions.truncate(1);
        assert_eq!(
            history_projection(&data, 0, Some(&data.decisions[0])),
            vec![HistoryGroup {
                revision: 0,
                entries: vec![HistoryEntry::Appeal(0)]
            }]
        );
        data.appeals.clear();
        assert!(history_projection(&data, 0, Some(&data.decisions[0])).is_empty());
        let mut draft = data.state.revisions[0].clone();
        draft.revision_id = "draft".into();
        draft.moderation = Decision::Unsubmitted;
        draft.decision_version = None;
        data.state.revisions.push(draft);
        assert!(history_projection(&data, 0, Some(&data.decisions[0])).is_empty());
        data.state.revisions[1].moderation = Decision::Pending;
        assert_eq!(
            history_projection(&data, 0, Some(&data.decisions[0])),
            vec![HistoryGroup {
                revision: 1,
                entries: vec![HistoryEntry::State]
            }]
        );
        // Unknown must not be collapsed into an unsubmitted or empty state.
        data.state.revisions[1].moderation = Decision::Unknown;
        assert_eq!(
            history_projection(&data, 0, Some(&data.decisions[0])).len(),
            1
        );
        // Exact old links retain newer decisions and do not duplicate repeated records.
        data.decisions.push(data.decisions[0].clone());
        assert_eq!(
            history_projection(&data, 0, Some(&data.decisions[0]))[0].revision,
            1
        );
    }

    #[test]
    fn history_groups_sort_by_instant_then_revision_not_input_order() {
        use crate::contract::publication::Decision;
        let mut data = fixture();
        let mut first = data.state.revisions[0].clone();
        first.revision_id = "earlier".into();
        first.created_at = "2026-11-30T08:00:00+07:00".into();
        first.moderation = Decision::Pending;
        first.decision_version = None;
        let mut second = first.clone();
        second.revision_id = "later".into();
        second.created_at = "2026-11-30T02:00:00Z".into();
        data.state.revisions = vec![second, data.state.revisions[0].clone(), first];
        let groups = history_projection(&data, 1, Some(&data.decisions[0]));
        assert_eq!(
            groups.iter().map(|g| g.revision).collect::<Vec<_>>(),
            vec![0, 2, 1]
        );
    }

    #[test]
    fn history_sorts_and_deduplicates_decisions_within_revision() {
        let mut data = fixture();
        data.appeals.clear();
        let mut newest = data.decisions[0].clone();
        newest.decision_version = 4;
        let mut selected = newest.clone();
        selected.decision_version = 2;
        let mut middle = newest.clone();
        middle.decision_version = 3;
        data.state.revisions[0].decision_version = Some(4);
        data.decisions = vec![selected, newest.clone(), middle, newest];
        let groups = history_projection(&data, 0, Some(&data.decisions[0]));
        assert_eq!(
            groups,
            vec![HistoryGroup {
                revision: 0,
                entries: vec![HistoryEntry::Decision(1), HistoryEntry::Decision(2)]
            }]
        );
    }

    #[test]
    fn appeal_actions_require_current_server_authority_and_no_existing_appeal() {
        let mut data = fixture();
        let revision = &mut data.state.revisions[0];
        revision.can_appeal = true;
        data.decisions[0].can_appeal = true;
        assert!(can_file_appeal(revision, Some(&data.decisions[0]), None));
        assert!(!can_file_appeal(revision, Some(&data.decisions[1]), None));
        assert!(!can_file_appeal(
            revision,
            Some(&data.decisions[0]),
            Some(&data.appeals[0])
        ));
        data.decisions[0].can_appeal = false;
        assert!(!can_file_appeal(revision, Some(&data.decisions[0]), None));
        revision.can_appeal = false;
        assert!(!can_file_appeal(revision, None, None));
    }

    #[test]
    fn author_message_preserves_legacy_absence_and_human_text() {
        use crate::contract::publication::Decision::{Approved, Pending, Rejected};
        assert_eq!(author_message(Approved, None, None, None), None);
        assert_eq!(author_message(Pending, None, None, None), None);
        assert_eq!(
            author_message(Rejected, None, Some("safety_policy"), Some("safety_policy")),
            Some("Quyết định này không có lý do được lưu.")
        );
        assert_eq!(
            author_message(Approved, None, None, Some("Lý do đã lưu")),
            Some("Lý do đã lưu")
        );
        assert_eq!(
            author_message(
                Rejected,
                Some("Lời nhắn"),
                Some("safety_policy"),
                Some("safety_policy")
            ),
            Some("Lời nhắn")
        );
    }

    #[test]
    fn exact_notification_targets_round_trip_without_rounding() {
        let href = decision_review_href(WORK, REVISION, i64::MAX);
        let target = from_href(&href).unwrap().unwrap();
        assert_eq!(target.work_id, WORK);
        assert_eq!(
            target
                .decision
                .as_ref()
                .map(|(id, version)| (id.as_str(), *version)),
            Some((REVISION, i64::MAX))
        );
        assert_eq!(target.href(), href);
    }

    #[test]
    fn invalid_exact_selector_never_falls_back_to_the_works_current_decision() {
        let work = work_review_href(WORK);
        assert_eq!(from_href(&work), Some(Ok(ReviewTarget::work(WORK.into()))));
        for suffix in [
            "&decision=2".to_owned(),
            format!("&revision={REVISION}&decision=0"),
            format!("&revision={REVISION}&decision=1&decision=2"),
            format!("&review={REVISION}"),
        ] {
            assert_eq!(from_href(&format!("{work}{suffix}")), Some(Err(())));
        }
    }
}
