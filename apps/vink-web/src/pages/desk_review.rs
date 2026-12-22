//! Private, on-demand review details for one Desk work.
use std::collections::BTreeMap;

use leptos::prelude::*;
use leptos_router::hooks::use_location;
use vink_ui::{
    ActionState, ActionSurface, Button, ButtonVariant, Dialog, DialogKind, FieldVariant,
    IconButton, IconName, IconSize, TextArea, TextInput,
};

use super::publication::decision_label;
use super::submitted_revision::submitted_revision_href;
use crate::account::Session;
use crate::contract::{
    ApiError,
    moderation::{Appeal, AuthorWorkDecision, AuthorWorkReview, FileAppealRequest, Filed},
    publication::{Audience, AuthorPublicationState, AuthorRevision, Decision, Lifecycle},
};
use crate::draft_list;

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
    crate::routes::desk_review_href(work)
}

/// Notifications uses this URL for a private work_moderation_decision target.
pub(crate) fn decision_review_href(work: &str, revision: &str, version: i64) -> String {
    crate::routes::desk_decision_review_href(work, revision, version)
}

pub(super) fn canonical_id(value: &str) -> Option<String> {
    crate::routes::canonical_uuid(value)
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
    /// VDR-DESK-TABS@r1: the icon-only shield says what is waiting in its name and tooltip.
    #[prop(optional, into)]
    review: Signal<crate::ui::patterns::AuthorWorkReview>,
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
            <vink_ui::PlainTooltip id=format!("{}-tooltip", trigger_id(&work_id))
                text=Signal::derive(move || review.get().label().to_owned())>
            <Button
                button_ref=button
                id=trigger_id(&work_id)
                variant=ButtonVariant::Text
                leading=IconName::VerifiedUserOutline
                has_popup="dialog"
                accessible_label=Signal::derive(move || {
                    use crate::ui::patterns::AuthorWorkReview;
                    let state = match review.get() {
                        AuthorWorkReview::Quiet => "",
                        AuthorWorkReview::Waiting => ": có bản đang chờ",
                        AuthorWorkReview::Rejected => ": có bản không được duyệt",
                    };
                    format!("Xem kiểm duyệt của {}{state}", title.get())
                })
                on_press=Callback::new(move |()| open.run(target.get_value()))
            >
                <span class="vk-ui-visually-hidden">"Xem kiểm duyệt"</span>
            </Button>
            </vink_ui::PlainTooltip>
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
            <vink_ui::BackLink attr:id="desk-decision-back" href=crate::pages::DeskReturn::current().href() label="Bàn viết" />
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
    let step_back = StepBack(RwSignal::new(None));
    provide_context(step_back);
    #[cfg(feature = "browser")]
    let closing = StoredValue::new(false);
    let close = Callback::new({
        #[cfg(feature = "browser")]
        let navigate = leptos_router::hooks::use_navigate();
        #[cfg(feature = "browser")]
        let desk_return = crate::pages::DeskReturn::current();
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
                    &desk_return.href(),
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
        <Dialog id="desk-review" open title="Kiểm duyệt" kind=DialogKind::Sheet focus_title=true
            // Only a row press knows its modality. Deep links, reloads and history stay unknown
            // (None) so the primitive's focus-visible heuristic decides, never a keyboard ring.
            open_with_pointer=review_pointer
            on_dismiss=move |_| match step_back.0.get_untracked() {
                // A dialog the browser already closed (a repeated Escape) has no step to return to.
                Some(back) if review_dialog_open() => back.run(()),
                _ => close.run(()),
            }
            header_action=move || view! {
                <IconButton id="desk-review-close" label="Đóng kiểm duyệt" icon=IconName::Close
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

/// Whether the Desk review `<dialog>` is still shown modally.
fn review_dialog_open() -> bool {
    #[cfg(feature = "browser")]
    {
        use wasm_bindgen::JsCast;
        document()
            .get_element_by_id("desk-review")
            .and_then(|element| element.dyn_into::<web_sys::HtmlDialogElement>().ok())
            .is_some_and(|dialog| dialog.open())
    }
    #[cfg(not(feature = "browser"))]
    false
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
            || window().location().pathname().as_deref() != Ok(crate::routes::DESK_PATH)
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

/// The author's review in the negotiated codec (Epic #884 PR 04); browser-only.
async fn load_review(work: &str) -> Result<AuthorWorkReview, ApiError> {
    #[cfg(feature = "browser")]
    {
        crate::api::load_author_work_review(work).await
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = work;
        Err(ApiError::Unavailable)
    }
}

async fn file(work: &str, revision: &str, request: &FileAppealRequest) -> Result<Filed, ApiError> {
    #[cfg(feature = "browser")]
    {
        crate::api::file_appeal(work, revision, request).await
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = (work, revision, request);
        Err(ApiError::Unavailable)
    }
}

pub(super) async fn fetch_review(
    work: &str,
    still_current: impl Fn() -> bool,
) -> Result<AuthorWorkReview, ApiError> {
    if !still_current() {
        return Err(ApiError::Unauthenticated);
    }
    let review: AuthorWorkReview = load_review(work).await?;
    if !still_current() {
        return Err(ApiError::Unauthenticated);
    }
    if review.state.work_id != work {
        return Err(ApiError::NotFound);
    }
    Ok(review)
}

type AppealTarget = (String, i64);

/// Transient UI owned by one opened detail. The reason step opens only for the decision the
/// author chose; a draft reason survives ←, Hủy and Escape until the scope or detail is disposed.
#[derive(Clone, Copy)]
struct AppealActions {
    submit: Callback<AppealTarget>,
    reasons: RwSignal<BTreeMap<AppealTarget, String>>,
    busy: RwSignal<bool>,
    receipts: RwSignal<Vec<Appeal>>,
    composing: RwSignal<Option<AppealTarget>>,
    ime: RwSignal<bool>,
    history_open: RwSignal<bool>,
}

impl AppealActions {
    /// Xem xét lại replaces the result with the reason step and focuses its field (QĐ-08).
    fn begin(self, target: AppealTarget) {
        if self.busy.get_untracked() {
            return;
        }
        let [_, field, _, _] = appeal_ids(&target);
        self.ime.set(false);
        self.composing.set(Some(target));
        focus_after_render(field);
    }

    /// ←, Hủy or Escape returns to the result with the typed reason kept and focus on the same
    /// decision's Xem xét lại. A request in flight holds the step.
    fn back(self) {
        if self.busy.get_untracked() {
            return;
        }
        let Some(target) = self.composing.get_untracked() else {
            return;
        };
        let [start, ..] = appeal_ids(&target);
        self.composing.set(None);
        self.ime.set(false);
        focus_after_render(start);
    }
}

/// The Desk dialog's Escape asks an open reason step first (QĐ-08): Escape there returns to the
/// result, and only an Escape on the result closes the dialog.
#[derive(Clone, Copy)]
struct StepBack(RwSignal<Option<Callback<()>>>);

/// What the reason step names about the decision it asks Vink to review again.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StepInfo {
    target: AppealTarget,
    label: &'static str,
    title: String,
}

#[component]
fn ReviewDetails(target: ReviewTarget, session: Session, scope: String) -> impl IntoView {
    #[cfg(all(feature = "wasm-split", feature = "csr", target_family = "wasm"))]
    return crate::split_routes::review(target, session, scope);
    #[cfg(not(all(feature = "wasm-split", feature = "csr", target_family = "wasm")))]
    review_content_view(target, session, scope)
}

pub(crate) fn review_content_view(
    target: ReviewTarget,
    session: Session,
    scope: String,
) -> impl IntoView {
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
    let composing = RwSignal::new(None::<AppealTarget>);
    let history_open = RwSignal::new(false);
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
        let key = (revision.clone(), version);
        let request = FileAppealRequest {
            expected_decision_version: version,
            author_reason: reasons.with_untracked(|values| values.get(&key).cloned()),
        };
        busy.set(true);
        feedback.set("");
        leptos::task::spawn_local(async move {
            let result = file(&work, &revision, &request).await;
            if session.profile_scope.try_get_untracked().flatten() != Some(expected_scope)
                || generation.try_get_untracked() != Some(generation_at_start)
            {
                return;
            }
            // Each settled outcome below closes the step. Focus on Gửi yêu cầu moves to the
            // status line instead of falling to the page.
            #[cfg(feature = "browser")]
            let held_focus = document()
                .active_element()
                .is_some_and(|element| element.id() == format!("file-appeal-{revision}-{version}"));
            match result {
                Ok(filed)
                    if filed.appeal.work_id == work
                        && filed.appeal.revision_id == revision
                        && filed.appeal.decision_version == version =>
                {
                    receipts.update(|rows| rows.push(filed.appeal));
                    composing.set(None);
                    reasons.update(|values| {
                        values.remove(&key);
                    });
                    feedback.set(if filed.replayed {
                        "Yêu cầu xem xét đã có hồ sơ."
                    } else {
                        "Vink đã ghi nhận yêu cầu xem xét."
                    });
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
                    composing.set(None);
                    feedback.set("Quyết định đã thay đổi.")
                }
                _ => {
                    composing.set(None);
                    unconfirmed.set(Some((revision, version)));
                    feedback.set("Chưa xác nhận được kết quả gửi yêu cầu.");
                }
            }
            generation.update(|n| *n += 1);
            busy.set(false);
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
        });
    });

    let actions = AppealActions {
        submit,
        reasons,
        busy,
        receipts,
        composing,
        ime: RwSignal::new(false),
        history_open,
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
                                <Button id="desk-review-retry" leading=vink_ui::IconName::Refresh variant=ButtonVariant::Tonal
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
    let groups = history_projection(&data, index, main_decision);
    let mut steps = Vec::new();
    let history = (!groups.is_empty()).then(|| {
        let count = groups
            .iter()
            .map(|group| group.entries.len())
            .sum::<usize>();
        let rows = groups
            .into_iter()
            .flat_map(|group| {
                let revision = group.revision;
                group
                    .entries
                    .into_iter()
                    .map(move |entry| (revision, entry))
            })
            .map(|(revision, entry)| {
                let (row, step) = history_entry(
                    &data,
                    revision,
                    entry,
                    actions,
                    main_appeal.map(|a| a.id.as_str()),
                );
                steps.extend(step);
                row
            })
            .collect_view();
        (
            count,
            view! { <ol class="vk-review-history__entries">{rows}</ol> }.into_any(),
        )
    });
    revision_review(
        &data,
        index,
        main_decision,
        actions,
        exact.is_some(),
        history,
        steps,
    )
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

/// One past decision, state or review request: its result, when it happened and a link to the
/// exact revision. The RevisionId is a key (`data-review-revision`), never text on screen.
fn history_entry(
    data: &AuthorWorkReview,
    index: usize,
    entry: HistoryEntry,
    actions: AppealActions,
    main_appeal_id: Option<&str>,
) -> (AnyView, Option<StepInfo>) {
    let revision = &data.state.revisions[index];
    let revision_id = revision.revision_id.clone();
    let revision_href = submitted_revision_href(&data.state.work_id, &revision.revision_id);
    let decision = match entry {
        HistoryEntry::Decision(i) => Some(&data.decisions[i]),
        HistoryEntry::State => None,
        HistoryEntry::Appeal(i) => {
            let appeal = data.appeals[i].clone();
            let date = appeal.created_at.clone();
            return (view! { <li class="vk-review-history__entry" data-review-revision=revision_id>
                <span class="vk-review-history__icon" data-tone="attention" aria-hidden="true"><vink_ui::Icon name=IconName::ChatBubbleOutline /></span>
                <p class="vk-review-history__top"><strong>"Xem xét lại"</strong></p>
                <ReviewInstant label="Gửi lúc" instant=date kind="appeal" class="vk-review-history__time" />
                {appeal_summary(appeal)}
                <p class="vk-review-history__link"><vink_ui::Link href=revision_href>"Xem bản này"</vink_ui::Link></p>
            </li> }.into_any(), None);
        }
    };
    let status = decision.map_or(revision.moderation, |d| d.outcome);
    let version = decision
        .map(|d| d.decision_version)
        .or(revision.decision_version);
    let historical = decision
        .is_some_and(|d| !d.is_current || Some(d.decision_version) != revision.decision_version);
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
    let label = verdict_label(status, appeal, version);
    let reason = reason.filter(|_| {
        !is_appeal_resolution(appeal, version)
            || appeal.is_some_and(|a| Some(a.id.as_str()) == main_appeal_id)
    });
    let appeal = appeal
        .filter(|a| Some(a.id.as_str()) != main_appeal_id)
        .cloned();
    let target = version.map(|v| (revision.revision_id.clone(), v));
    let step = target
        .clone()
        .filter(|_| can_submit)
        .map(|target| StepInfo {
            target,
            label,
            title: draft_list::display_title(&revision.title),
        });
    let target = StoredValue::new(target);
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
    let public = !historical
        && review_publication(&data.state, &revision.revision_id) == ReviewPublication::Current;
    let instant = match decision {
        Some(record) => view! {
            <ReviewInstant label="Quyết định lúc" instant=record.decided_at.clone() kind="decision" class="vk-review-history__time" />
        }
        .into_any(),
        None => view! {
            <ReviewInstant label="Tạo lúc" instant=revision.created_at.clone() kind="capture" class="vk-review-history__time" />
        }
        .into_any(),
    };
    let link = was_submitted(revision, decision.is_some()).then(|| view! {
        <p class="vk-review-history__link"><vink_ui::Link href=revision_href>"Xem bản này"</vink_ui::Link></p>
    });
    let row = view! { <li class="vk-review-history__entry" data-review-revision=revision_id>
        <span class="vk-review-history__icon" data-tone=review_tone(status) aria-hidden="true"><vink_ui::Icon name=status_icon(status) /></span>
        <p class="vk-review-history__top"><strong>{label}</strong>
            {historical.then(|| view! { <span class="vk-review-chip">"Quyết định trước đây"</span> })}
            {public.then(|| view! { <span class="vk-review-tag">"Công khai"</span> })}
        </p>
        {reason.map(|text| view! { <p class="vk-review-history__reason wrap-anywhere whitespace-pre-wrap">{text}</p> })}
        {instant}
        {link}
        {move || current_appeal.get().map(appeal_summary)}
        <Show when=move || can_submit && current_appeal.with(Option::is_none)>
            {target.get_value().map(|target| view! {
                <div class="vk-review-history__appeal">
                    <StartAppeal target actions variant=ButtonVariant::Text />
                </div>
            })}
        </Show>
    </li> }.into_any();
    (row, step)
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

pub(super) fn review_tone(status: crate::contract::publication::Decision) -> &'static str {
    use crate::contract::publication::Decision;
    match status {
        Decision::Approved => "success",
        Decision::Rejected => "error",
        Decision::Pending | Decision::NeedsAdmin => "attention",
        Decision::Unsubmitted | Decision::Unknown => "neutral",
    }
}

const NO_MESSAGE: &str = "Không có lời nhắn.";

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
        .or((status == crate::contract::publication::Decision::Rejected).then_some(NO_MESSAGE))
}

/// Result links resolve through the exact work/revision/resulting-decision binding. The
/// original decision link remains valid, including for records predating the result projection.
pub(super) fn appeal_for_decision<'a>(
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

pub(super) fn status_icon(status: crate::contract::publication::Decision) -> IconName {
    use crate::contract::publication::Decision;
    match status {
        Decision::Approved => IconName::Check,
        Decision::Rejected => IconName::Cancel,
        Decision::Pending | Decision::NeedsAdmin => IconName::Schedule,
        _ => IconName::Info,
    }
}

/// R1 short labels. An upheld appeal names the resulting decision "Giữ nguyên"; a reversed one
/// carries the outcome the admin recorded.
pub(super) fn verdict_label(
    status: crate::contract::publication::Decision,
    appeal: Option<&Appeal>,
    version: Option<i64>,
) -> &'static str {
    use crate::contract::publication::Decision;
    if is_appeal_resolution(appeal, version) && appeal.is_some_and(|a| a.state == "upheld") {
        return "Giữ nguyên";
    }
    match status {
        Decision::Approved => "Đã duyệt",
        Decision::Rejected => "Từ chối",
        Decision::Pending => "Chờ duyệt",
        other => decision_label(other),
    }
}

/// Only a revision sent for review has a Bản đã gửi page. An unsent or unrecognised snapshot
/// without a decision has no link (LayoutSpec R8, Link bản).
fn was_submitted(revision: &AuthorRevision, decided: bool) -> bool {
    decided
        || !matches!(
            revision.moderation,
            Decision::Unsubmitted | Decision::Unknown
        )
}

/// One labelled instant, such as “Quyết định lúc 09:00, 24/11/2026” (QĐ-02). Only the main
/// decision's instant opens its exact form in place; other instants stay plain text.
#[component]
fn ReviewInstant(
    label: &'static str,
    instant: String,
    kind: &'static str,
    #[prop(optional)] id: Option<&'static str>,
    #[prop(optional)] class: &'static str,
    #[prop(optional)] disclosure: bool,
) -> impl IntoView {
    view! {
        <p id=id class=class data-review-time=kind>
            {label}" "
            <vink_patterns::Timestamp instant mode=vink_patterns::TimeMode::Absolute disclosure context=label />
        </p>
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReviewPublication {
    Current,
    Other,
    NoPointer,
    Private,
    Removed,
    Deleted,
    Unknown,
}

pub(super) fn review_publication(
    state: &AuthorPublicationState,
    revision_id: &str,
) -> ReviewPublication {
    match (state.lifecycle, state.audience, state.pointer.as_ref()) {
        (Lifecycle::Removed, _, _) => ReviewPublication::Removed,
        (Lifecycle::AuthorDeleted, _, _) => ReviewPublication::Deleted,
        (Lifecycle::Active, Audience::Public, Some(pointer))
            if pointer.revision_id == revision_id =>
        {
            ReviewPublication::Current
        }
        (Lifecycle::Active, Audience::Public, Some(_)) => ReviewPublication::Other,
        (Lifecycle::Active, Audience::Public, None) => ReviewPublication::NoPointer,
        (Lifecycle::Active, Audience::Private, None) => ReviewPublication::Private,
        _ => ReviewPublication::Unknown,
    }
}

impl ReviewPublication {
    fn id(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Other => "other",
            Self::NoPointer => "no-pointer",
            Self::Private => "private",
            Self::Removed => "removed",
            Self::Deleted => "deleted",
            Self::Unknown => "unknown",
        }
    }

    fn badge_label(self) -> &'static str {
        match self {
            Self::Current => "Đang công khai",
            Self::Other => "Một bản khác đang công khai",
            Self::NoPointer => "Chưa có bản công khai",
            Self::Private => "Chỉ mình tôi",
            Self::Removed => "Đã gỡ tác phẩm",
            Self::Deleted => "Đã xóa tác phẩm",
            Self::Unknown => "Chưa rõ trạng thái công khai",
        }
    }

    fn presentation(self) -> (&'static str, IconName) {
        match self {
            Self::Current => ("Đang công khai bản này", IconName::PublicOutline),
            Self::Other => ("Một bản khác đang công khai", IconName::PublicOutline),
            Self::NoPointer => ("Chưa có bản công khai", IconName::VisibilityOff),
            Self::Private => ("Chỉ mình tôi", IconName::Lock),
            Self::Removed => ("Đã gỡ tác phẩm", IconName::VisibilityOff),
            Self::Deleted => ("Đã xóa tác phẩm", IconName::VisibilityOff),
            Self::Unknown => ("Chưa rõ trạng thái công khai", IconName::Help),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct OverlayLink {
    id: &'static str,
    href: String,
    label: &'static str,
    icon: IconName,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct OverlayActionPlan {
    primary_edit: Option<String>,
    show_appeal: bool,
    appeal_variant: ButtonVariant,
    action_links: Vec<(OverlayLink, ButtonVariant)>,
    secondary_links: Vec<OverlayLink>,
}

fn overlay_action_plan(
    publication: ReviewPublication,
    submitted_href: Option<String>,
    public_href: Option<String>,
    edit_href: Option<String>,
    can_appeal: bool,
) -> OverlayActionPlan {
    let submitted_link = submitted_href.map(|href| OverlayLink {
        id: "review-submitted",
        href,
        label: "Xem bản đã gửi",
        icon: IconName::VisibilityOutline,
    });
    let public_link = public_href.and_then(|href| match publication {
        ReviewPublication::Current => Some(OverlayLink {
            id: "review-public-page",
            href,
            label: "Xem trang công khai",
            icon: IconName::PublicOutline,
        }),
        ReviewPublication::Other => Some(OverlayLink {
            id: "review-public-page",
            href,
            label: "Xem bản khác đang công khai",
            icon: IconName::PublicOutline,
        }),
        _ => None,
    });

    if let Some(edit) = edit_href {
        let mut links = Vec::new();
        if publication == ReviewPublication::Current {
            if let Some(link) = public_link {
                links.push(link);
            }
            if let Some(link) = submitted_link {
                links.push(link);
            }
        } else {
            if let Some(link) = submitted_link {
                links.push(link);
            }
            if let Some(link) = public_link {
                links.push(link);
            }
        }
        return if can_appeal {
            OverlayActionPlan {
                primary_edit: Some(edit),
                show_appeal: true,
                appeal_variant: ButtonVariant::Tonal,
                action_links: Vec::new(),
                secondary_links: links,
            }
        } else {
            OverlayActionPlan {
                primary_edit: Some(edit),
                show_appeal: false,
                appeal_variant: ButtonVariant::Tonal,
                action_links: links
                    .into_iter()
                    .map(|link| (link, ButtonVariant::Tonal))
                    .collect(),
                secondary_links: Vec::new(),
            }
        };
    }

    if can_appeal {
        let mut action_links = Vec::new();
        if publication == ReviewPublication::Current {
            if let Some(link) = public_link {
                action_links.push((link, ButtonVariant::Tonal));
            }
            if let Some(link) = submitted_link {
                action_links.push((link, ButtonVariant::Tonal));
            }
        } else {
            if let Some(link) = submitted_link {
                action_links.push((link, ButtonVariant::Tonal));
            }
            if let Some(link) = public_link {
                action_links.push((link, ButtonVariant::Tonal));
            }
        }
        return OverlayActionPlan {
            primary_edit: None,
            show_appeal: true,
            appeal_variant: ButtonVariant::Filled,
            action_links,
            secondary_links: Vec::new(),
        };
    }

    let ordered: Vec<OverlayLink> = match publication {
        ReviewPublication::Current => public_link.into_iter().chain(submitted_link).collect(),
        ReviewPublication::Other => submitted_link.into_iter().chain(public_link).collect(),
        _ => submitted_link.into_iter().collect(),
    };
    let action_links = ordered
        .into_iter()
        .enumerate()
        .map(|(idx, link)| {
            let variant = if idx == 0 {
                ButtonVariant::Filled
            } else {
                ButtonVariant::Tonal
            };
            (link, variant)
        })
        .collect();
    OverlayActionPlan {
        primary_edit: None,
        show_appeal: false,
        appeal_variant: ButtonVariant::Filled,
        action_links,
        secondary_links: Vec::new(),
    }
}

fn overlay_link_view(link: OverlayLink, variant: ButtonVariant) -> impl IntoView {
    view! {
        <a id=link.id href=link.href class=variant.classes()>
            <vink_ui::Icon name=link.icon size=IconSize::Small />
            <span class="vk-ui-button__label">{link.label}</span>
        </a>
    }
}

/// R8 order (QĐ-01): the result first, one work card with its revision and public state, the
/// moderation message, actions, then a collapsed history. Xem xét lại replaces everything below
/// the dialog title (or below the page heading) with its own step (QĐ-08).
fn revision_review(
    data: &AuthorWorkReview,
    index: usize,
    decision: Option<&AuthorWorkDecision>,
    actions: AppealActions,
    exact: bool,
    history: Option<(usize, AnyView)>,
    mut steps: Vec<StepInfo>,
) -> AnyView {
    let revision: &AuthorRevision = &data.state.revisions[index];
    let work_id = &data.state.work_id;
    let version = decision
        .map(|decision| decision.decision_version)
        .or(revision.decision_version);
    let historical = decision.is_some_and(|decision| !decision.is_current)
        || version != revision.decision_version;
    let status = decision.map_or(revision.moderation, |decision| decision.outcome);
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
    let publication = review_publication(&data.state, &revision.revision_id);
    let (public_note, public_icon) = publication.presentation();
    let appeal = appeal_for_decision(data, &revision.revision_id, version, true);
    let resolution = is_appeal_resolution(appeal, version);
    let label = verdict_label(status, appeal, version);
    // The conclusion of a review replaces the original message; no reason stays a quiet fact.
    let (message_label, message) =
        match (resolution, appeal.and_then(|a| a.resolution_reason.clone())) {
            (true, Some(conclusion)) => ("Lý do kết luận", Some(conclusion)),
            (true, None) => ("Lời nhắn kiểm duyệt", None),
            (false, _) => ("Lời nhắn kiểm duyệt", reason),
        };
    let muted = message.as_deref() == Some(NO_MESSAGE);
    // QĐ-09: an old decision also says where this very revision stands now.
    let current_state = historical.then(|| {
        let current =
            appeal_for_decision(data, &revision.revision_id, revision.decision_version, true);
        verdict_label(revision.moderation, current, revision.decision_version)
    });
    let appeal_target = version.map(|version| (revision.revision_id.clone(), version));
    let can_submit = can_file_appeal(revision, decision, appeal);
    if let Some(target) = appeal_target.clone().filter(|_| can_submit) {
        steps.insert(
            0,
            StepInfo {
                target,
                label,
                title: title.clone(),
            },
        );
    }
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
    let can_start = move || can_submit && display_appeal.with(Option::is_none);
    // QĐ-07: the dialog follows the exact page. Sửa bài needs the current decision, the
    // server's action_required and no review request yet.
    let action_required = !historical && decision.is_some_and(|decision| decision.action_required);
    let steps = StoredValue::new(steps);
    let step = Memo::new(move |_| {
        actions.composing.with(|current| {
            current.as_ref().and_then(|target| {
                steps.with_value(|steps| steps.iter().find(|step| &step.target == target).cloned())
            })
        })
    });
    if let Some(StepBack(slot)) = use_context::<StepBack>() {
        let back = Callback::new(move |()| {
            if !actions.ime.get_untracked() {
                actions.back();
            }
        });
        Effect::new(move |_| slot.set(step.with(Option::is_some).then_some(back)));
        on_cleanup(move || {
            slot.try_set(None);
        });
    }

    let tone = review_tone(status);
    let revision_href = submitted_revision_href(work_id, &revision.revision_id);
    let has_submitted = was_submitted(revision, decision.is_some());
    let public_href = matches!(
        publication,
        ReviewPublication::Current | ReviewPublication::Other
    )
    .then(|| crate::routes::Page::Work.href(work_id, None));
    let edit_href = crate::routes::desk_draft_href(work_id);

    let history = history.map(|(count, rows)| view! {
        <div class="vk-review-history">
            <Button id="desk-review-history-toggle" variant=ButtonVariant::Text leading=IconName::History
                expanded=Signal::derive(move || actions.history_open.get())
                on_press=move |_| actions.history_open.update(|open| *open = !*open)>
                <span>"Lịch sử kiểm duyệt"</span>
                <span class="vk-review-history__count">{format!("{count} mục")}</span>
                <span class="vk-review__chevron" aria-hidden="true"><vink_ui::Icon name=IconName::ExpandMore /></span>
            </Button>
            <section id="desk-review-history" class="vk-review-history__panel" aria-label="Lịch sử kiểm duyệt"
                hidden=move || !actions.history_open.get()>
                {rows}
            </section>
        </div>
    });

    if !exact {
        let time_open = RwSignal::new(false);
        let pub_badge = publication.badge_label();
        let pub_id = publication.id();
        let revision_id_attr = revision.revision_id.clone();
        let created_at = revision.created_at.clone();
        let decided_at = decision.map(|record| record.decided_at.clone());
        let submitted_opt = has_submitted.then_some(revision_href);
        let edit_opt = action_required.then_some(edit_href);
        let plan = Memo::new(move |_| {
            let appealed = display_appeal.with(Option::is_some);
            overlay_action_plan(
                publication,
                submitted_opt.clone(),
                public_href.clone(),
                edit_opt.clone().filter(|_| !appealed),
                can_submit && !appealed,
            )
        });
        let verdict = view! {
            <section id="review-verdict" class="vk-review__verdict" aria-label="Kết quả kiểm duyệt"
                hidden=move || step.with(Option::is_some)>
                <div class="vk-review-badges">
                    <span class="vk-review-status vk-review-badge" data-tone=tone>
                        <vink_ui::Icon name=status_icon(status) size=IconSize::Small />
                        <span class="vk-review-status__label">{label}</span>
                    </span>
                    <span id="review-publication" class="vk-review-badge vk-review-badge--publication" data-publication=pub_id>
                        <vink_ui::Icon name=public_icon size=IconSize::Small />
                        <span>{pub_badge}</span>
                    </span>
                    {historical.then(|| view! {
                        <span id="review-superseded" class="vk-review-chip">"Quyết định trước đây"</span>
                    })}
                </div>
            </section>
        };
        let time_view = match decided_at {
            Some(decided_at) => {
                let decided_summary = decided_at.clone();
                view! {
                    <div
                        class="vk-review-time"
                        on:keydown=move |event| {
                            if event.key() == "Escape" && time_open.get_untracked() {
                                event.prevent_default();
                                event.stop_propagation();
                                time_open.set(false);
                            }
                        }
                    >
                        <Button
                            id="review-time-toggle"
                            variant=ButtonVariant::Text
                            expanded=Signal::derive(move || time_open.get())
                            controls="review-time-details"
                            on_press=move |_| time_open.update(|open| *open = !*open)
                        >
                            <span class="sr-only">"Quyết định lúc "</span>
                            <vink_patterns::Timestamp instant=decided_summary mode=vink_patterns::TimeMode::CompactDot context="Quyết định lúc" />
                            <span class="vk-review__chevron" aria-hidden="true"><vink_ui::Icon name=IconName::ExpandMore size=IconSize::Small /></span>
                            <span class="sr-only">" — Xem đủ mốc thời gian"</span>
                        </Button>
                        <div id="review-time-details" class="vk-review-time__details" hidden=move || !time_open.get()>
                            <p id="review-decided-at" class="vk-review-time__row" data-review-time="decision">
                                <span class="vk-review-time__label">"Quyết định lúc"</span>
                                <vink_patterns::Timestamp instant=decided_at mode=vink_patterns::TimeMode::Absolute context="Quyết định lúc" />
                            </p>
                            <p id="review-revision" class="vk-review-time__row" data-review-time="capture">
                                <span class="vk-review-time__label">"Tạo lúc"</span>
                                <vink_patterns::Timestamp instant=created_at mode=vink_patterns::TimeMode::Absolute context="Tạo lúc" />
                            </p>
                        </div>
                    </div>
                }.into_any()
            }
            None => view! {
                <p id="review-revision" class="vk-review-time__single" data-review-time="capture">
                    <span class="vk-review-time__prefix">"Tạo · "</span>
                    <vink_patterns::Timestamp instant=created_at mode=vink_patterns::TimeMode::CompactDot disclosure=true context="Tạo lúc" />
                </p>
            }.into_any(),
        };
        let card = view! {
            <section id="review-work" class="vk-review-work" aria-labelledby="review-work-title"
                data-review-revision=revision_id_attr>
                <h3 id="review-work-title" class="vk-review-work__title">{title}</h3>
                {time_view}
                {current_state.map(|current| view! {
                    <p id="review-current-state" class="vk-review-work__current">"Kết quả hiện tại của bản này: " {current}</p>
                })}
            </section>
        };
        let message = message.map(|text| {
            view! {
                <section id="review-message" class="vk-review-message" aria-labelledby="review-message-label">
                    <p id="review-message-label" class="vk-review-message__label">{message_label}</p>
                    <p class="vk-review-message__text wrap-anywhere whitespace-pre-wrap" data-muted=muted.then_some("true")>{text}</p>
                </section>
            }
        });
        return view! {
            <article class="vk-review vk-review--overlay">
                {verdict}
                <div class="vk-review__body" hidden=move || step.with(Option::is_some)>
                    {card}
                    {message}
                    {move || display_appeal.get().filter(|_| !resolution).map(|appeal| view! {
                        <div class="vk-review__appeal">{appeal_summary(appeal)}</div>
                    })}
                    {move || {
                        let current = plan.get();
                        let primary_edit = current.primary_edit;
                        let show_appeal = current.show_appeal;
                        let appeal_variant = current.appeal_variant;
                        let action_links = current.action_links;
                        let secondary_links = current.secondary_links;
                        view! {
                            <div id="review-actions" class="vk-review-actions">
                                {primary_edit.map(|href| view! {
                                    // A real link, so the Desk's leave guard sees the navigation (QĐ-07).
                                    <a id="review-edit" href=href class=ButtonVariant::Filled.classes()>
                                        <vink_ui::Icon name=IconName::Edit size=IconSize::Small />
                                        <span class="vk-ui-button__label">"Sửa bài"</span>
                                    </a>
                                })}
                                {show_appeal.then(|| appeal_target.get_value().map(|target| view! {
                                    <StartAppeal target actions variant=appeal_variant />
                                }))}
                                {action_links.into_iter().map(|(link, variant)| overlay_link_view(link, variant)).collect_view()}
                            </div>
                            {(!secondary_links.is_empty()).then(|| view! {
                                <div class="vk-review-links">
                                    {secondary_links.into_iter().map(|link| overlay_link_view(link, ButtonVariant::Tonal)).collect_view()}
                                </div>
                            })}
                        }
                    }}
                    {history}
                </div>
                {move || step.get().map(|step| view! { <AppealStep step actions exact /> })}
            </article>
        }.into_any();
    }

    let status_line = view! {
        <span class="vk-review-status" data-tone=tone>
            <vink_ui::Icon name=status_icon(status) />
            <span class="vk-review-status__label">{label}</span>
        </span>
        {historical.then(|| view! {
            <span class="sr-only">" · "</span>
            <span id="review-superseded" class="vk-review-chip">"Quyết định trước đây"</span>
        })}
    };
    let verdict = view! {
        // The exact page's own section already names this region; the dialog names it here.
        <section id="review-verdict" class="vk-review__verdict">
            <h1 class="vk-review__heading">
                <span class="vk-review__eyebrow">"Kiểm duyệt"<span class="sr-only">": "</span></span>
                {status_line}
            </h1>
            {(decision.is_none() && matches!(status, Decision::Pending | Decision::NeedsAdmin)).then(|| view! {
                <p class="vk-review__decided">"Chưa có quyết định"</p>
            })}
            {decision.map(|record| view! {
                <ReviewInstant id="review-decided-at" label="Quyết định lúc" instant=record.decided_at.clone()
                    kind="decision" class="vk-review__decided" disclosure=true />
            })}
        </section>
    };

    let work_title =
        view! { <h2 id="review-work-title" class="vk-review-work__title">{title}</h2> };
    let card = view! {
        <section id="review-work" class="vk-review-work" aria-labelledby="review-work-title"
            data-review-revision=revision.revision_id.clone()>
            {work_title}
            <p id="review-revision" class="vk-review-work__row">
                {has_submitted.then(|| view! {
                    <vink_ui::Link attr:id="review-submitted" href=revision_href>"Xem bản đã gửi"</vink_ui::Link>
                    <span aria-hidden="true">"·"</span>
                })}
                <span data-review-time="capture">
                    "Tạo lúc "
                    <vink_patterns::Timestamp instant=revision.created_at.clone() mode=vink_patterns::TimeMode::Absolute context="Tạo lúc" />
                </span>
            </p>
            <p id="review-publication" class="vk-review-work__row vk-review__note">
                <vink_ui::Icon name=public_icon /><span>{public_note}</span>
                {public_href.map(|href| view! {
                    <span aria-hidden="true">"·"</span>
                    <vink_ui::Link attr:id="review-public-page" href>"Xem trang công khai"</vink_ui::Link>
                })}
            </p>
            {current_state.map(|current| view! {
                <p id="review-current-state" class="vk-review-work__current">"Kết quả hiện tại của bản này: " {current}</p>
            })}
        </section>
    };
    let message = message.map(|text| {
        view! {
            <section id="review-message" class="vk-review-message" aria-labelledby="review-message-label">
                <p id="review-message-label" class="vk-review-message__label">{message_label}</p>
                <p class="vk-review-message__text wrap-anywhere whitespace-pre-wrap" data-muted=muted.then_some("true")>{text}</p>
            </section>
        }
    });
    let start_variant = if action_required {
        ButtonVariant::Tonal
    } else {
        ButtonVariant::Filled
    };
    view! {
        <article class="vk-review" data-exact="true">
            {verdict}
            <div class="vk-review__body" hidden=move || step.with(Option::is_some)>
                {card}
                {message}
                {move || display_appeal.get().filter(|_| !resolution).map(|appeal| view! {
                    <div class="vk-review__appeal">{appeal_summary(appeal)}</div>
                })}
                <div id="review-actions" class="vk-review-actions">
                    {action_required.then(|| view! {
                        <Show when=move || display_appeal.with(Option::is_none)>
                            // A real link, so the Desk's leave guard sees the navigation (QĐ-07).
                            <a id="review-edit" href=edit_href.clone() class=ButtonVariant::Filled.classes()>
                                <vink_ui::Icon name=IconName::Edit size=vink_ui::IconSize::Small />
                                <span class="vk-ui-button__label">"Sửa bài"</span>
                            </a>
                        </Show>
                    })}
                    <Show when=can_start>
                        {appeal_target.get_value().map(|target| view! { <StartAppeal target actions variant=start_variant /> })}
                    </Show>
                </div>
                {history}
            </div>
            {move || step.get().map(|step| view! { <AppealStep step actions exact /> })}
        </article>
    }.into_any()
}

fn focus_after_render(id: String) {
    #[cfg(feature = "browser")]
    request_animation_frame(move || {
        use wasm_bindgen::JsCast;
        if let Some(element) = document()
            .get_element_by_id(&id)
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    });
    #[cfg(not(feature = "browser"))]
    let _ = id;
}

fn appeal_ids(target: &AppealTarget) -> [String; 4] {
    let (revision, version) = target;
    [
        format!("start-appeal-{revision}-{version}"),
        format!("appeal-reason-{revision}-{version}"),
        format!("cancel-appeal-{revision}-{version}"),
        format!("file-appeal-{revision}-{version}"),
    ]
}

/// The reason field exists only while the author composes this decision's request.
#[component]
fn AppealField(target: AppealTarget, actions: AppealActions) -> impl IntoView {
    let [_, field, _, _] = appeal_ids(&target);
    let field = StoredValue::new(field);
    let target = StoredValue::new(target);
    let open = Memo::new(move |_| {
        actions
            .composing
            .with(|current| target.with_value(|key| current.as_ref() == Some(key)))
    });
    let reason = Signal::derive(move || {
        target.with_value(|key| {
            actions
                .reasons
                .with(|values| values.get(key).cloned().unwrap_or_default())
        })
    });
    view! {
        <Show when=move || open.get()>
            <div class="vk-review-field">
                <TextArea id=field.get_value() label="Lý do (không bắt buộc)" value=reason rows=3
                    variant=FieldVariant::Underline
                    described_by=Some("review-appeal-help review-reason-count".to_owned())
                    on_input=move |input: TextInput| {
                        actions.ime.set(input.composing);
                        if !actions.busy.get_untracked() {
                            actions.reasons.update(|values| { values.insert(target.get_value(), input.value); });
                        }
                    }
                    mode=Signal::derive(move || if actions.busy.get() { vink_ui::FieldMode::ReadOnly } else { vink_ui::FieldMode::Editable }) />
                // Textarea values already use LF. Count trimmed Unicode scalars as AppealReason does.
                <p id="review-reason-count" class="vk-review-field__count">
                    {move || reason.with(|value| vink_intl::format_vi_count(value.trim().chars().count() as i64))}
                    " / 2.000"<span class="sr-only">" ký tự"</span>
                </p>
            </div>
        </Show>
    }
}

/// Opens the reason step for one decision; the server decides whether it is offered at all.
#[component]
fn StartAppeal(
    target: AppealTarget,
    actions: AppealActions,
    variant: ButtonVariant,
) -> impl IntoView {
    let [start_id, ..] = appeal_ids(&target);
    let target = StoredValue::new(target);
    view! {
        <Button id=start_id variant leading=IconName::ChatBubbleOutline
            on_press=move |_| actions.begin(target.get_value())>"Xem xét lại"</Button>
    }
}

/// QĐ-08: the reason step replaces the result. Gửi yêu cầu alone creates the POST, locked while
/// an IME composes or a request is in flight; ←, Hủy and Escape go back with the reason kept.
#[component]
fn AppealStep(step: StepInfo, actions: AppealActions, exact: bool) -> impl IntoView {
    let StepInfo {
        target,
        label,
        title,
    } = step;
    let [_, _, cancel_id, send_id] = appeal_ids(&target);
    let submit_target = StoredValue::new(target.clone());
    let held = Signal::derive(move || {
        if actions.busy.get() {
            ActionState::disabled("Đang gửi yêu cầu.")
        } else {
            ActionState::Enabled
        }
    });
    let heading = if exact {
        view! { <h2 id="review-appeal-title" class="vk-review-step__title">"Yêu cầu xem xét lại"</h2> }
            .into_any()
    } else {
        view! { <h3 id="review-appeal-title" class="vk-review-step__title">"Yêu cầu xem xét lại"</h3> }
            .into_any()
    };
    view! {
        <section id="review-appeal" class="vk-review-step" aria-labelledby="review-appeal-title"
            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                if event.key() == "Escape" && !event.is_composing() && !actions.ime.get_untracked() {
                    // Consumed here, Escape never becomes the dialog's close request.
                    event.prevent_default();
                    event.stop_propagation();
                    actions.back();
                }
            }>
            <div id="appeal-heading" class="vk-review-step__heading">
                <IconButton id="appeal-back" label="Quay lại kết quả kiểm duyệt" icon=IconName::ArrowBack
                    state=held on_press=move |_| actions.back() />
                {heading}
            </div>
            <p class="vk-review-step__context">
                <span>{label}</span><span aria-hidden="true">"·"</span><span>{title}</span>
            </p>
            <p id="review-appeal-help" class="vk-review-step__help">
                "Người duyệt sẽ xem lại đúng quyết định này. Bạn có thể nói thêm vì sao bạn nghĩ tác phẩm phù hợp."
            </p>
            <AppealField target actions />
            <div id="appeal-actions" class="vk-review-actions">
                <Button id=send_id variant=ButtonVariant::Filled leading=IconName::Send
                    state=Signal::derive(move || {
                        if actions.busy.get() { ActionState::pending("Đang gửi…") }
                        else if actions.ime.get() { ActionState::disabled("Hãy hoàn tất ký tự đang nhập.") }
                        else { ActionState::Enabled }
                    })
                    on_press=move |_| {
                        if !actions.ime.get_untracked() { actions.submit.run(submit_target.get_value()); }
                    }>
                    "Gửi yêu cầu"
                </Button>
                <Button id=cancel_id variant=ButtonVariant::Text state=held on_press=move |_| actions.back()>"Hủy"</Button>
            </div>
        </section>
    }
}

/// The author's own reason is not repeated after filing (R1); the conclusion's reason is.
fn appeal_summary(appeal: Appeal) -> impl IntoView {
    let status = match appeal.state.as_str() {
        "open" => "Đang xem xét lại",
        "upheld" => "Đã giữ nguyên sau xem xét lại",
        "reversed" => "Đã chấp nhận xem xét lại",
        "closed" => "Hồ sơ xem xét lại đã đóng",
        _ => "Trạng thái xem xét lại chưa nhận diện được",
    };
    view! {
        <p class="vk-review-appeal"><vink_ui::Icon name=IconName::Schedule />{status}</p>
        {appeal.resolution_reason.map(|reason| view! {
            <p class="vk-review-appeal__reason wrap-anywhere">"Lý do kết luận: " {reason}</p>
        })}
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

    fn actions() -> AppealActions {
        AppealActions {
            composing: RwSignal::new(None),
            reasons: RwSignal::new(BTreeMap::new()),
            busy: RwSignal::new(false),
            receipts: RwSignal::new(Vec::new()),
            ime: RwSignal::new(false),
            history_open: RwSignal::new(false),
            submit: Callback::new(|_| {}),
        }
    }

    fn render(data: AuthorWorkReview, target: ReviewTarget) -> String {
        Owner::new().with(|| review_content(data, &target, actions()).to_html())
    }

    fn exact(data: &AuthorWorkReview, decision: usize) -> ReviewTarget {
        let decision = &data.decisions[decision];
        ReviewTarget {
            work_id: data.state.work_id.clone(),
            decision: Some((decision.revision_id.clone(), decision.decision_version)),
        }
    }

    /// The opening tag that carries `needle`; SSR may order its attributes freely.
    fn opening_tag<'a>(html: &'a str, needle: &str) -> &'a str {
        let at = html
            .find(needle)
            .unwrap_or_else(|| panic!("{needle} in {html}"));
        let start = html[..at].rfind('<').unwrap();
        let end = at + html[at..].find('>').unwrap();
        &html[start..=end]
    }

    /// The text a reader sees: markup, attributes and comments removed.
    fn visible_text(html: &str) -> String {
        let (mut text, mut in_tag) = (String::new(), false);
        for character in html.chars() {
            match character {
                '<' => in_tag = true,
                '>' => in_tag = false,
                other if !in_tag => text.push(other),
                _ => {}
            }
        }
        text
    }

    #[test]
    fn the_result_comes_first_and_no_raw_revision_id_reaches_the_screen() {
        let data = fixture();
        let work = data.state.work_id.clone();
        let revision = data.state.revisions[0].revision_id.clone();
        let html = render(data.clone(), exact(&data, 0));
        let text = visible_text(&html);
        let verdict = html.find("vk-review-status__label").unwrap();
        assert!(verdict < html.find("review-work-title").unwrap(), "{html}");
        assert!(html.find("review-work-title").unwrap() < html.find("review-message").unwrap());
        assert!(
            opening_tag(&html, "vk-review__heading").starts_with("<h1"),
            "{html}"
        );
        assert!(
            text.contains("Kiểm duyệt") && text.contains("Đã duyệt"),
            "{text}"
        );
        assert!(
            text.contains("Quyết định lúc") && text.contains("Tạo lúc"),
            "{text}"
        );
        assert!(html.contains("datetime=\"2026-11-24T10:15:00Z\""));
        assert!(html.contains("datetime=\"2026-10-30T08:00:00Z\""));
        assert!(!text.contains("Thời điểm"), "{text}");
        assert!(!text.contains(&revision) && !text.contains(&work), "{text}");
        assert!(
            html.contains(&format!("href=\"/desk/{work}/revisions/{revision}\"")),
            "{html}"
        );
        assert!(html.contains(&format!("data-review-revision=\"{revision}\"")));
        assert!(text.contains("Xem bản đã gửi") && text.contains("Đang công khai bản này"));
        assert!(
            html.contains(&format!("href=\"/w/{work}\"")) && text.contains("Xem trang công khai")
        );
        // A reversed review names its conclusion in place of the original message.
        assert!(
            text.contains("Lý do kết luận") && text.contains("Đã xem xét lại"),
            "{text}"
        );
        // The current decision has no chip; the older one in history keeps its own.
        assert!(!html.contains("review-superseded"), "{html}");
        assert!(text.contains("Lịch sử") && html.contains("id=\"desk-review-history\""));
    }

    #[test]
    fn an_old_decision_names_itself_and_where_its_revision_stands_now() {
        let mut data = fixture();
        data.decisions[1].can_appeal = true;
        data.state.revisions[0].can_appeal = true;
        let html = render(data.clone(), exact(&data, 1));
        let text = visible_text(&html);
        assert!(
            text.contains("Từ chối") && text.contains("Quyết định trước đây"),
            "{text}"
        );
        assert!(
            text.contains("Kết quả hiện tại của bản này: Đã duyệt"),
            "{text}"
        );
        assert!(
            !html.contains("start-appeal-") && !html.contains("review-edit"),
            "{html}"
        );
    }

    #[test]
    fn edit_in_the_dialog_follows_the_exact_page_rule() {
        let mut data = fixture();
        data.decisions[0].action_required = true;
        data.appeals.clear();
        let work = ReviewTarget::work(data.state.work_id.clone());
        let html = render(data.clone(), work.clone());
        assert!(
            html.contains(&format!("href=\"/desk/{}\"", data.state.work_id))
                && html.contains("id=\"review-edit\""),
            "{html}"
        );
        // A review request already on file withdraws Sửa bài.
        let mut appealed = data.clone();
        appealed.appeals = fixture().appeals;
        appealed.appeals[0].decision_version = 3;
        appealed.appeals[0].resulting_decision_version = None;
        assert!(!render(appealed, work.clone()).contains("review-edit"));
        // So does a decision the server no longer marks for action.
        data.decisions[0].action_required = false;
        assert!(!render(data, work).contains("review-edit"));
    }

    #[test]
    fn history_rows_link_their_own_revision_and_show_no_raw_ids() {
        let data = fixture();
        let revision = data.state.revisions[0].revision_id.clone();
        let html = Owner::new().with(|| {
            history_entry(&data, 0, HistoryEntry::Decision(1), actions(), None)
                .0
                .to_html()
        });
        let text = visible_text(&html);
        assert!(
            text.contains("Từ chối") && text.contains("Quyết định trước đây"),
            "{text}"
        );
        assert!(
            text.contains("Quyết định lúc") && text.contains("Xem bản này"),
            "{text}"
        );
        assert!(html.contains("datetime=\"2026-11-24T09:00:00Z\""));
        assert!(html.contains(&format!(
            "href=\"/desk/{}/revisions/{revision}\"",
            data.state.work_id
        )));
        assert!(!text.contains(&revision), "{text}");
        assert!(!html.contains("vk-time-disclosure"), "{html}");
    }

    #[test]
    fn an_unsent_snapshot_gets_no_submitted_link() {
        let mut revision = fixture().state.revisions[0].clone();
        assert!(was_submitted(&revision, false));
        revision.moderation = Decision::Unsubmitted;
        assert!(!was_submitted(&revision, false));
        revision.moderation = Decision::Unknown;
        assert!(!was_submitted(&revision, false));
        assert!(was_submitted(&revision, true));
    }

    #[test]
    fn the_reason_step_replaces_the_result_and_names_its_decision() {
        let mut data = fixture();
        data.decisions[0].can_appeal = true;
        data.decisions[0].outcome = Decision::Rejected;
        data.state.revisions[0].can_appeal = true;
        data.state.revisions[0].moderation = Decision::Rejected;
        data.appeals.clear();
        let target = exact(&data, 0);
        let html = Owner::new().with(|| {
            let actions = actions();
            let key = (data.state.revisions[0].revision_id.clone(), 3);
            actions.composing.set(Some(key.clone()));
            actions
                .reasons
                .set(BTreeMap::from([(key, "Giữ lại chữ".into())]));
            review_content(data.clone(), &target, actions).to_html()
        });
        let text = visible_text(&html);
        assert!(html.contains("id=\"review-appeal\""), "{html}");
        assert!(
            opening_tag(&html, "\"vk-review__body\"").contains(" hidden"),
            "{html}"
        );
        assert!(
            text.contains("Yêu cầu xem xét lại")
                && text.contains("Người duyệt sẽ xem lại đúng quyết định này.")
                && text.contains("Gửi yêu cầu"),
            "{text}"
        );
        assert!(
            text.contains("Hủy") && html.contains("Giữ lại chữ"),
            "{html}"
        );
        // The exact page keeps its h1 above the step; the step is an h2 there.
        assert!(
            !opening_tag(&html, "id=\"review-verdict\"").contains(" hidden"),
            "{html}"
        );
        assert!(
            opening_tag(&html, "id=\"review-appeal-title\"").starts_with("<h2"),
            "{html}"
        );
    }

    #[test]
    fn review_publication_is_independent_of_the_verdict_and_revision_order() {
        let mut data = fixture();
        let first = data.state.revisions[0].clone();
        let historical = &data.decisions[1];
        assert!(!historical.is_current);
        assert_eq!(
            review_publication(&data.state, &historical.revision_id),
            ReviewPublication::Current
        );
        let mut unsent = first;
        unsent.revision_id = "unsent".into();
        unsent.moderation = Decision::Unsubmitted;
        data.state.revisions.insert(0, unsent);
        assert_eq!(
            review_publication(&data.state, "unsent"),
            ReviewPublication::Other
        );
        data.state.pointer = None;
        assert_eq!(
            review_publication(&data.state, "unsent"),
            ReviewPublication::NoPointer
        );
        data.state.audience = Audience::Private;
        assert_eq!(
            review_publication(&data.state, "unsent"),
            ReviewPublication::Private
        );
        data.state.audience = Audience::Unknown;
        assert_eq!(
            review_publication(&data.state, "unsent"),
            ReviewPublication::Unknown
        );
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
            Some(NO_MESSAGE)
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
    fn verdict_labels_are_short_and_name_only_an_upheld_conclusion() {
        use crate::contract::publication::Decision::{Approved, NeedsAdmin, Pending, Rejected};
        let data = fixture();
        assert_eq!(verdict_label(Rejected, None, Some(1)), "Từ chối");
        assert_eq!(verdict_label(Approved, None, Some(1)), "Đã duyệt");
        assert_eq!(verdict_label(Pending, None, None), "Chờ duyệt");
        assert_eq!(
            verdict_label(NeedsAdmin, None, None),
            "Đã chuyển cho người duyệt"
        );
        let mut appeal = data.appeals[0].clone();
        appeal.resulting_decision_version = Some(3);
        appeal.state = "upheld".into();
        assert_eq!(
            verdict_label(Rejected, Some(&appeal), Some(3)),
            "Giữ nguyên"
        );
        // The original decision of an upheld appeal keeps its own outcome.
        assert_eq!(
            verdict_label(Rejected, Some(&appeal), Some(appeal.decision_version)),
            "Từ chối"
        );
        appeal.state = "reversed".into();
        assert_eq!(verdict_label(Approved, Some(&appeal), Some(3)), "Đã duyệt");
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

    #[test]
    fn appeal_field_uses_underline_variant_and_preserves_read_only_mode() {
        let html = Owner::new().with(|| {
            let target: AppealTarget = (REVISION.into(), 2);
            let actions = AppealActions {
                composing: RwSignal::new(Some(target.clone())),
                reasons: RwSignal::new(BTreeMap::from([(target.clone(), "  ế😀  ".into())])),
                busy: RwSignal::new(true),
                receipts: RwSignal::new(Vec::new()),
                ime: RwSignal::new(false),
                history_open: RwSignal::new(false),
                submit: Callback::new(|_| {}),
            };
            view! { <AppealField target actions /> }.to_html()
        });
        assert!(visible_text(&html).contains("2 / 2.000"), "{html}");
        assert!(html.contains("vk-ui-field--underline"), "{html}");
        assert!(
            html.contains(&format!("id=\"appeal-reason-{REVISION}-2\"")),
            "{html}"
        );
        assert!(html.contains("readonly"), "{html}");
    }

    #[test]
    fn overlay_action_plan_orders_buttons_by_priority_and_valid_links() {
        let sub = Some("/desk/w/revisions/r2".to_owned());
        let pub_url = Some("/w/w".to_owned());
        let edit = Some("/desk/w".to_owned());

        // Current + approved (no edit, no appeal) -> public primary, submitted secondary
        let current = overlay_action_plan(
            ReviewPublication::Current,
            sub.clone(),
            pub_url.clone(),
            None,
            false,
        );
        assert_eq!(current.primary_edit, None);
        assert!(!current.show_appeal);
        assert_eq!(current.action_links.len(), 2);
        assert_eq!(current.action_links[0].0.id, "review-public-page");
        assert_eq!(current.action_links[0].0.label, "Xem trang công khai");
        assert_eq!(current.action_links[0].1, ButtonVariant::Filled);
        assert_eq!(current.action_links[1].0.id, "review-submitted");
        assert_eq!(current.action_links[1].1, ButtonVariant::Tonal);
        assert!(current.secondary_links.is_empty());

        // Other public revision -> submitted primary, other public secondary
        let other = overlay_action_plan(
            ReviewPublication::Other,
            sub.clone(),
            pub_url.clone(),
            None,
            false,
        );
        assert_eq!(other.action_links[0].0.id, "review-submitted");
        assert_eq!(other.action_links[0].1, ButtonVariant::Filled);
        assert_eq!(other.action_links[1].0.id, "review-public-page");
        assert_eq!(other.action_links[1].0.label, "Xem bản khác đang công khai");
        assert_eq!(other.action_links[1].1, ButtonVariant::Tonal);

        // No pointer / private / removed -> only submitted link
        for state in [
            ReviewPublication::NoPointer,
            ReviewPublication::Private,
            ReviewPublication::Removed,
            ReviewPublication::Deleted,
            ReviewPublication::Unknown,
        ] {
            let plan = overlay_action_plan(state, sub.clone(), pub_url.clone(), None, false);
            assert_eq!(plan.action_links.len(), 1);
            assert_eq!(plan.action_links[0].0.id, "review-submitted");
            assert_eq!(plan.action_links[0].1, ButtonVariant::Filled);
        }

        // Appeal eligible without edit -> appeal Filled, links Tonal
        let appeal = overlay_action_plan(
            ReviewPublication::Other,
            sub.clone(),
            pub_url.clone(),
            None,
            true,
        );
        assert!(appeal.show_appeal);
        assert_eq!(appeal.appeal_variant, ButtonVariant::Filled);
        assert_eq!(appeal.action_links.len(), 2);
        assert_eq!(appeal.action_links[0].1, ButtonVariant::Tonal);

        // Action required + appeal -> edit Filled, appeal Tonal, links in secondary_links
        let edit_appeal = overlay_action_plan(ReviewPublication::Other, sub, pub_url, edit, true);
        assert_eq!(edit_appeal.primary_edit.as_deref(), Some("/desk/w"));
        assert!(edit_appeal.show_appeal);
        assert_eq!(edit_appeal.appeal_variant, ButtonVariant::Tonal);
        assert!(edit_appeal.action_links.is_empty());
        assert_eq!(edit_appeal.secondary_links.len(), 2);
    }

    #[test]
    fn desk_overlay_separates_badges_promotes_work_title_and_keeps_both_instants() {
        let mut data = fixture();
        data.decisions[0].reason_message = None;
        data.decisions[0].reason_code = None;
        data.decisions[0].reason = None;
        data.appeals[0].resolution_reason = None;
        let work = data.state.work_id.clone();
        let revision = data.state.revisions[0].revision_id.clone();

        let html = render(data.clone(), ReviewTarget::work(work.clone()));
        let text = visible_text(&html);
        assert!(html.contains("vk-review--overlay"), "{html}");
        assert!(html.contains("vk-review-badges"), "{html}");
        assert!(
            text.contains("Đã duyệt") && text.contains("Đang công khai"),
            "{text}"
        );
        assert!(!text.contains("Đang công khai bản này"), "{text}");
        assert!(
            opening_tag(&html, "id=\"review-work-title\"").starts_with("<h3"),
            "{html}"
        );
        assert!(
            html.find("vk-review-badges").unwrap() < html.find("review-work-title").unwrap(),
            "{html}"
        );
        assert!(html.contains("id=\"review-time-toggle\""), "{html}");
        assert!(html.contains("id=\"review-time-details\""), "{html}");
        assert!(html.contains("datetime=\"2026-11-24T10:15:00Z\""), "{html}");
        assert!(html.contains("datetime=\"2026-10-30T08:00:00Z\""), "{html}");
        // Empty message omits #review-message completely.
        assert!(!html.contains("id=\"review-message\""), "{html}");
        // Public primary before submitted secondary without stray dot separators.
        let public_pos = html.find("id=\"review-public-page\"").unwrap();
        let sub_pos = html.find("id=\"review-submitted\"").unwrap();
        assert!(public_pos < sub_pos, "{html}");
        assert!(!text.contains("·\n") && !html.contains(">·<"), "{html}");
        assert!(!text.contains(&work) && !text.contains(&revision), "{text}");
    }

    #[test]
    fn desk_overlay_never_infers_public_from_approved_and_handles_all_publication_states() {
        let mut data = fixture();
        data.state.pointer = None;
        let work = data.state.work_id.clone();
        let html = render(data.clone(), ReviewTarget::work(work.clone()));
        let text = visible_text(&html);
        assert!(
            text.contains("Đã duyệt") && text.contains("Chưa có bản công khai"),
            "{text}"
        );
        assert!(!html.contains("id=\"review-public-page\""), "{html}");

        // Pending with another revision public -> "Tạo · " and "Một bản khác đang công khai"
        let mut pending_data = fixture();
        let mut r2 = pending_data.state.revisions[0].clone();
        r2.revision_id = "0192f3a1-0000-7000-8000-0000000000b9".into();
        r2.moderation = Decision::Pending;
        r2.decision_version = None;
        pending_data.state.revisions.push(r2.clone());
        pending_data.state.intent = Some(crate::contract::publication::PublishIntent {
            revision_id: r2.revision_id.clone(),
            generation: 2,
        });
        let html_other = render(pending_data, ReviewTarget::work(work.clone()));
        let text_other = visible_text(&html_other);
        assert!(
            text_other.contains("Chờ duyệt") && text_other.contains("Một bản khác đang công khai"),
            "{text_other}"
        );
        assert!(text_other.contains("Tạo · "), "{text_other}");
        assert!(
            text_other.contains("Xem bản khác đang công khai"),
            "{text_other}"
        );
        assert!(
            html_other.find("id=\"review-submitted\"").unwrap()
                < html_other.find("id=\"review-public-page\"").unwrap(),
            "{html_other}"
        );

        // Rejected with empty reason keeps NO_MESSAGE inside #review-message; unsubmitted omits #review-submitted
        let mut rejected_data = fixture();
        rejected_data.decisions[0].outcome = Decision::Rejected;
        rejected_data.decisions[0].reason_message = None;
        rejected_data.decisions[0].reason = None;
        rejected_data.decisions[0].reason_code = Some("safety".into());
        rejected_data.state.revisions[0].moderation = Decision::Rejected;
        rejected_data.state.pointer = None;
        rejected_data.state.audience = Audience::Private;
        rejected_data.appeals.clear();
        let html_rej = render(rejected_data, ReviewTarget::work(work));
        let text_rej = visible_text(&html_rej);
        assert!(
            text_rej.contains("Từ chối") && text_rej.contains("Chỉ mình tôi"),
            "{text_rej}"
        );
        assert!(html_rej.contains("id=\"review-message\""), "{html_rej}");
        assert!(text_rej.contains(NO_MESSAGE), "{text_rej}");
    }
}
