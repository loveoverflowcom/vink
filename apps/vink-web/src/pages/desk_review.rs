//! Private, on-demand review details for one Desk work.
use std::collections::BTreeMap;

use leptos::prelude::*;
use leptos_router::hooks::use_location;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Avatar, AvatarSize, Button, ButtonVariant, Dialog, DialogKind, FieldVariant,
    IconButton, IconName, IconSize, LinkButton, ModeratorBadge, TextArea, TextInput,
};

use super::publication::decision_label;
use super::submitted_revision::submitted_revision_href;
use crate::account::Session;
use crate::contract::{
    ApiError,
    moderation::{
        Appeal, AuthorWorkDecision, AuthorWorkReview, DecidedBy, DecisionReviewer,
        FileAppealRequest, Filed,
    },
    profile::vink_bot_avatar,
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

    /// One decision's own page, not the desk dialog.
    pub(crate) fn is_exact(&self) -> bool {
        self.decision.is_some()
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

const SHIELD_PREFIX: &str = "desk-review-trigger-";
const NOTE_PREFIX: &str = "desk-review-note-";

fn trigger_id(work_id: &str) -> String {
    format!("{SHIELD_PREFIX}{work_id}")
}

pub(crate) fn note_trigger_id(work_id: &str) -> String {
    format!("{NOTE_PREFIX}{work_id}")
}

#[cfg(feature = "browser")]
pub(super) fn alternate_trigger_id(id: &str) -> Option<String> {
    id.strip_prefix(SHIELD_PREFIX)
        .map(note_trigger_id)
        .or_else(|| id.strip_prefix(NOTE_PREFIX).map(trigger_id))
}

/// The linked moderation strip opens the dialog like the shield does: same history entry, so
/// closing steps back and focus returns to it. A modified click stays an ordinary link.
#[cfg(feature = "browser")]
pub(super) fn open_from_note(
    event: &leptos::ev::MouseEvent,
    work_id: &str,
    open: Callback<ReviewTarget>,
    review_pointer: RwSignal<Option<bool>>,
) {
    use wasm_bindgen::JsCast;

    if event.default_prevented()
        || event.button() != 0
        || event.ctrl_key()
        || event.meta_key()
        || event.shift_key()
        || event.alt_key()
    {
        return;
    }
    let on_note = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|element| element.closest("a.vk-author-work__note").ok().flatten())
        .is_some();
    if on_note {
        event.prevent_default();
        review_pointer.set(Some(event.detail() > 0));
        open.run(ReviewTarget::work(work_id.to_owned()));
    }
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
        .filter(|target| target.is_exact())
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
            && let Some((true, work_id)) = previous
        {
            review_pointer.set(None);
            recover_desk_focus(work_id, target);
        }
        let work_id = match &current {
            Some(Ok(target)) if row_history_entry() => Some(target.work_id.clone()),
            _ => None,
        };
        (current.is_some(), work_id)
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
                    on_press=move |_| close.run(()) />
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
    work_id: Option<String>,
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
        // A row control that left while the dialog was open cannot take focus back, and until the
        // next paint the closed dialog's own title still counts as focused.
        if document.active_element().is_some_and(|element| {
            !matches!(element.tag_name().as_str(), "BODY" | "HTML")
                && element.id() != "noi-dung"
                && !matches!(element.closest("#desk-review:not([open])"), Ok(Some(_)))
        }) {
            return;
        }
        let control = work_id
            .as_deref()
            .and_then(|id| {
                document
                    .get_element_by_id(&note_trigger_id(id))
                    .or_else(|| document.get_element_by_id(&trigger_id(id)))
            })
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
    /// Whether Xem thêm is open; a re-read after filing keeps it as the author left it.
    more_open: RwSignal<bool>,
}

fn covers(appeal: &Appeal, (revision, version): &AppealTarget) -> bool {
    appeal.revision_id == *revision && appeal.decision_version == *version
}

impl AppealActions {
    /// The request on file for one decision: the server's, else the receipt from this detail.
    fn filed(self, known: Option<&Appeal>, target: Option<AppealTarget>) -> Memo<Option<Appeal>> {
        let known = StoredValue::new(known.cloned());
        let target = StoredValue::new(target);
        Memo::new(move |_| {
            known.get_value().or_else(|| {
                target.with_value(|target| {
                    let target = target.as_ref()?;
                    self.receipts
                        .with(|rows| rows.iter().find(|row| covers(row, target)).cloned())
                })
            })
        })
    }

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
    #[cfg(all(feature = "wasm-split", target_family = "wasm"))]
    return crate::split_routes::review(target, session, scope);
    #[cfg(not(all(feature = "wasm-split", target_family = "wasm")))]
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
                let target = (revision, version);
                let recorded = review.appeals.iter().any(|appeal| covers(appeal, &target));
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
    let submit = Callback::new(move |(revision, version): AppealTarget| {
        if busy.get_untracked()
            || denied.with_untracked(Option::is_some)
            || !data.with_untracked(|read| matches!(read, Some((attempt, Ok(_))) if *attempt == generation.get_untracked()))
            || session.profile_scope.get_untracked().as_ref() != Some(&scope.get_value())
        {
            return;
        }
        let key = (revision.clone(), version);
        if receipts.with_untracked(|rows| rows.iter().any(|appeal| covers(appeal, &key))) {
            return;
        }
        let work = target.with_value(|target| target.work_id.clone());
        let expected_scope = scope.get_value();
        let generation_at_start = generation.get_untracked();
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
        more_open: RwSignal::new(false),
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
                    index,
                    entry,
                    actions,
                    main_appeal.map(|a| a.id.as_str()),
                );
                steps.extend(step);
                row
            })
            .collect_view();
        view! { <ol class="vk-review-history__entries">{rows}</ol> }.into_any()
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

/// One past decision, state or review request: its result and when it happened, as one link to the
/// exact revision. The RevisionId is a key (`data-review-revision`), never text on screen.
fn history_entry(
    data: &AuthorWorkReview,
    index: usize,
    selected: usize,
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
            let row = history_row(
                Some(revision_href),
                ("attention", IconName::ChatBubbleOutline),
                "Xem xét lại",
                ("Gửi lúc", appeal.created_at.clone()),
            );
            return (
                view! { <li class="vk-review-history__entry" data-review-revision=revision_id>
                    {row}
                    {appeal_summary(appeal)}
                </li> }
                .into_any(),
                None,
            );
        }
    };
    let judged = judged(revision, decision);
    let (status, version) = (judged.status, judged.version);
    let appeal = appeal_for_decision(data, &revision.revision_id, version, false);
    // QĐ-09: when reading an older decision, the current one for this same revision
    // can appear in history. Only another revision may offer an appeal from there.
    let can_submit = index != selected && can_file_appeal(revision, decision, appeal);
    let label = verdict_label(status, appeal, version);
    let appeal = appeal.filter(|a| Some(a.id.as_str()) != main_appeal_id);
    let target = version.map(|v| (revision.revision_id.clone(), v));
    let step = target
        .clone()
        .filter(|_| can_submit)
        .map(|target| StepInfo {
            target,
            label,
            title: draft_list::display_title(&revision.title),
        });
    let current_appeal = actions.filed(appeal, target.clone());
    let target = StoredValue::new(target);
    let time = match decision {
        Some(record) => ("Phản hồi lúc", record.decided_at.clone()),
        None => ("Tạo lúc", revision.created_at.clone()),
    };
    let row = history_row(
        was_submitted(revision, decision.is_some()).then_some(revision_href),
        (review_tone(status), status_icon(status)),
        label,
        time,
    );
    let row = view! { <li class="vk-review-history__entry" data-review-revision=revision_id>
        {row}
        {move || current_appeal.get().map(appeal_summary)}
        <Show when=move || can_submit && current_appeal.with(Option::is_none)>
            {target.get_value().map(|target| view! {
                <StartAppeal target actions variant=ButtonVariant::Text />
            })}
        </Show>
    </li> }
    .into_any();
    (row, step)
}

/// The whole row opens the revision. A snapshot nobody sent has no page, so its row is only text.
fn history_row(
    href: Option<String>,
    (tone, icon): (&'static str, IconName),
    label: &'static str,
    (time_label, instant): (&'static str, String),
) -> AnyView {
    let linked = href.is_some();
    let content = view! {
        <span class="vk-review-history__icon" data-tone=tone aria-hidden="true"><vink_ui::Icon name=icon /></span>
        <strong class="vk-review-history__label">{label}</strong>
        <span class="vk-review-history__time">
            <span class="sr-only">{time_label}" "</span>
            <Timestamp instant mode=TimeMode::CompactDot context=time_label />
        </span>
        {linked.then(|| view! {
            <span class="vk-review-history__go" aria-hidden="true"><vink_ui::Icon name=IconName::ExpandMore size=IconSize::Small /></span>
        })}
    };
    match href {
        Some(href) => {
            view! { <a class="vk-review-history__row" href=href>{content}</a> }.into_any()
        }
        None => view! { <div class="vk-review-history__row">{content}</div> }.into_any(),
    }
}

/// What one row judges: a recorded decision, or else the revision's own current state.
struct Judged<'a> {
    status: Decision,
    version: Option<i64>,
    /// A later decision on the same revision replaced this one (QĐ-09).
    historical: bool,
    message: Option<&'a str>,
}

fn judged<'a>(
    revision: &'a AuthorRevision,
    decision: Option<&'a AuthorWorkDecision>,
) -> Judged<'a> {
    let status = decision.map_or(revision.moderation, |d| d.outcome);
    let version = decision
        .map(|d| d.decision_version)
        .or(revision.decision_version);
    let (message, code, alias) = decision.map_or(
        (
            &revision.reason_message,
            &revision.reason_code,
            &revision.decision_reason,
        ),
        |d| (&d.reason_message, &d.reason_code, &d.reason),
    );
    Judged {
        status,
        version,
        historical: decision.is_some_and(|d| !d.is_current) || version != revision.decision_version,
        message: author_message(
            status,
            message.as_deref(),
            code.as_deref(),
            alias.as_deref(),
        ),
    }
}

fn can_file_appeal(
    revision: &AuthorRevision,
    decision: Option<&AuthorWorkDecision>,
    appeal: Option<&Appeal>,
) -> bool {
    let judged = judged(revision, decision);
    revision.can_appeal
        && decision.is_none_or(|d| d.can_appeal)
        && !judged.historical
        && appeal.is_none()
        && judged.version.is_some()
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

fn status_icon(status: crate::contract::publication::Decision) -> IconName {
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
fn verdict_label(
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

/// QĐ-09: where the very revision of an older decision stands now.
fn standing_now(status: Decision) -> &'static str {
    match status {
        Decision::Approved => "Bản này hiện đã được duyệt.",
        Decision::Rejected => "Bản này hiện bị từ chối.",
        Decision::Pending => "Bản này hiện đang chờ duyệt.",
        Decision::NeedsAdmin => "Bản này hiện đã được chuyển cho người duyệt.",
        Decision::Unsubmitted | Decision::Unknown => "Chưa rõ kết quả hiện tại của bản này.",
    }
}

/// One revision's result: the same label, tone and icon wherever it is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Verdict {
    pub(super) label: &'static str,
    pub(super) tone: &'static str,
    icon: IconName,
}

impl Verdict {
    fn new(status: Decision, appeal: Option<&Appeal>, version: Option<i64>) -> Self {
        Self {
            label: verdict_label(status, appeal, version),
            tone: review_tone(status),
            icon: status_icon(status),
        }
    }

    /// The revision's current result, including a concluded review of it.
    pub(super) fn current(review: &AuthorWorkReview, revision: &AuthorRevision) -> Self {
        let version = revision.decision_version;
        let appeal = appeal_for_decision(review, &revision.revision_id, version, true);
        Self::new(revision.moderation, appeal, version)
    }
}

#[component]
pub(super) fn VerdictBadge(
    verdict: Verdict,
    #[prop(optional)] id: Option<&'static str>,
) -> impl IntoView {
    view! {
        <span id=id class="vk-review-status vk-review-badge" data-tone=verdict.tone>
            <vink_ui::Icon name=verdict.icon size=IconSize::Small />
            <span class="vk-review-status__label">{verdict.label}</span>
        </span>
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

/// The bot's name on a work decision. A proposal of LayoutSpec R8 “Bản gọn”, still open there.
const BOT_NAME: &str = "Vink Bot";

/// Who answered, as the author may see them (MOD-04). An absent or unknown source shows no one.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Responder {
    Bot,
    Moderator(DecisionReviewer),
    /// A Moderator without a public profile any more: the role alone, never an old name.
    FormerModerator,
    Admin,
}

impl Responder {
    fn of(decision: &AuthorWorkDecision) -> Option<Self> {
        match decision.decided_by? {
            DecidedBy::Bot => Some(Self::Bot),
            DecidedBy::Admin => Some(Self::Admin),
            DecidedBy::Moderator => Some(
                decision
                    .reviewer
                    .clone()
                    .filter(|reviewer| !reviewer.pen_name.trim().is_empty())
                    .map_or(Self::FormerModerator, Self::Moderator),
            ),
            DecidedBy::Unknown => None,
        }
    }

    fn id(&self) -> &'static str {
        match self {
            Self::Bot => "bot",
            Self::Moderator(_) | Self::FormerModerator => "moderator",
            Self::Admin => "admin",
        }
    }
}

/// The answer's author and its one time (`decided_at`). The picture is decorative and the name is
/// plain text: a Moderator's profile is not reachable from here.
#[component]
fn ReviewResponder(responder: Option<Responder>, decided_at: String) -> impl IntoView {
    let shield = |icon| {
        view! { <span class="vk-review-responder__shield" aria-hidden="true"><vink_ui::Icon name=icon /></span> }
            .into_any()
    };
    let source = responder.as_ref().map(Responder::id);
    let identity = responder.map(|responder| {
        let (picture, name, badge) = match responder {
            Responder::Bot => (
                view! { <Avatar name=BOT_NAME image=Signal::stored(vink_bot_avatar().image(false)) size=AvatarSize::Reader decorative=true /> }.into_any(),
                BOT_NAME.to_owned(),
                false,
            ),
            Responder::Moderator(reviewer) => {
                let image = reviewer
                    .avatar
                    .as_ref()
                    .map_or_else(Default::default, |avatar| avatar.image(false));
                (
                    view! { <Avatar name=reviewer.pen_name.clone() image=Signal::stored(image) size=AvatarSize::Reader decorative=true /> }.into_any(),
                    reviewer.pen_name,
                    true,
                )
            }
            Responder::FormerModerator => {
                (shield(IconName::VerifiedUserOutline), "Moderator".to_owned(), false)
            }
            Responder::Admin => (shield(IconName::LocalPolice), "Admin".to_owned(), false),
        };
        (picture, view! {
            <p id="review-responder" class="vk-review-responder__name">
                <span>{name}</span>
                {badge.then(|| view! { <ModeratorBadge /> })}
            </p>
        })
    });
    let (picture, name) = identity.unzip();
    view! {
        <div class="vk-review-responder" data-source=source>
            {picture}
            <div class="vk-review-responder__text">
                {name}
                <p id="review-decided-at" class="vk-review-responder__time" data-review-time="decision">
                    "Phản hồi lúc "
                    <Timestamp instant=decided_at mode=TimeMode::CompactDot context="Phản hồi lúc" />
                </p>
            </div>
        </div>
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

    fn label(self) -> &'static str {
        match self {
            Self::Current => "Đang công khai",
            Self::Other => "Bản khác đang công khai",
            Self::NoPointer => "Chưa có bản công khai",
            Self::Private => "Chỉ mình tôi",
            Self::Removed => "Đã gỡ tác phẩm",
            Self::Deleted => "Đã xóa tác phẩm",
            Self::Unknown => "Chưa rõ trạng thái công khai",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ActionLink {
    id: &'static str,
    href: String,
    label: &'static str,
    icon: IconName,
}

/// Where each action stands. The row holds one filled action and at most one tonal beside it; a
/// link that found no place there opens with Xem thêm, never in both.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct ActionPlan {
    edit: Option<ActionLink>,
    /// Xem xét lại and its emphasis, when it is offered.
    appeal: Option<ButtonVariant>,
    links: Vec<(ActionLink, ButtonVariant)>,
    more: Vec<ActionLink>,
}

/// The filled action is Sửa bài, else Xem xét lại, else the public page of this very revision,
/// else the submitted revision. The tonal one is Xem xét lại beside Sửa bài, or the submitted
/// revision when this revision is the public one (LayoutSpec R8, Bản gọn).
fn action_plan(
    publication: ReviewPublication,
    submitted_href: Option<String>,
    public_href: String,
    edit_href: Option<String>,
    can_appeal: bool,
) -> ActionPlan {
    let current = publication == ReviewPublication::Current;
    let submitted = submitted_href.map(|href| ActionLink {
        id: "review-submitted",
        href,
        label: "Xem bản đã gửi",
        icon: IconName::VisibilityOutline,
    });
    let public = match publication {
        ReviewPublication::Current => Some("Xem trang công khai"),
        ReviewPublication::Other => Some("Xem bản khác đang công khai"),
        _ => None,
    }
    .map(|label| ActionLink {
        id: "review-public-page",
        href: public_href,
        label,
        icon: IconName::PublicOutline,
    });
    let edit = edit_href.map(|href| ActionLink {
        id: "review-edit",
        href,
        label: "Sửa bài",
        icon: IconName::Edit,
    });
    let mut plan = ActionPlan {
        appeal: can_appeal.then_some(if edit.is_some() {
            ButtonVariant::Tonal
        } else {
            ButtonVariant::Filled
        }),
        edit,
        ..ActionPlan::default()
    };
    // The public page leads only when it shows this very revision.
    let ordered = if current {
        [public, submitted]
    } else {
        [submitted, public]
    };
    let mut filled = plan.edit.is_some() || can_appeal;
    let mut tonal = plan.edit.is_some() && can_appeal;
    for link in ordered.into_iter().flatten() {
        if !filled {
            filled = true;
            plan.links.push((link, ButtonVariant::Filled));
        } else if current && !tonal && link.id == "review-submitted" {
            tonal = true;
            plan.links.push((link, ButtonVariant::Tonal));
        } else {
            plan.more.push(link);
        }
    }
    // Xem thêm always lists the submitted revision first.
    plan.more.sort_by_key(|link| link.id != "review-submitted");
    plan
}

fn action_link(link: ActionLink, variant: ButtonVariant) -> impl IntoView {
    view! {
        <LinkButton attr:id=link.id variant href=link.href>{link.label}</LinkButton>
    }
}

/// Xem thêm / Thu gọn, inside the response: the links without a place in the action row, then the
/// earlier results. Nothing to open means no button.
#[component]
fn ReviewMore(
    links: Signal<Vec<ActionLink>>,
    history: Option<AnyView>,
    actions: AppealActions,
) -> impl IntoView {
    let open = actions.more_open;
    let has_history = history.is_some();
    let some = Signal::derive(move || has_history || links.with(|links| !links.is_empty()));
    view! {
        <div class="vk-review-more" hidden=move || !some.get()>
            <Button id="review-more-toggle" variant=ButtonVariant::Text
                expanded=Signal::derive(move || open.get()) controls="review-more"
                on_press=move |_| open.update(|open| *open = !*open)>
                <span>{move || if open.get() { "Thu gọn" } else { "Xem thêm" }}</span>
                <span class="vk-review__chevron" aria-hidden="true"><vink_ui::Icon name=IconName::ExpandMore size=IconSize::Small /></span>
            </Button>
            <div id="review-more" class="vk-review-more__panel" hidden=move || !open.get()>
                {move || {
                    let links = links.get();
                    (!links.is_empty()).then(|| view! {
                        <div class="vk-review-more__links">
                            {links.into_iter().map(|link| view! {
                                <LinkButton attr:id=link.id variant=ButtonVariant::Text leading=link.icon href=link.href>{link.label}</LinkButton>
                            }).collect_view()}
                        </div>
                    })
                }}
                {history.map(|rows| view! {
                    <section id="desk-review-history" class="vk-review-history" aria-labelledby="desk-review-history-title">
                        <p id="desk-review-history-title" class="vk-review-history__title">"Các lần trước"</p>
                        {rows}
                    </section>
                })}
            </div>
        </div>
    }
}

/// The exact page's sections are h2 under its h1; the dialog's are h3 under its h2 title.
fn section_heading(
    exact: bool,
    id: &'static str,
    class: &'static str,
    content: impl IntoView + 'static,
) -> AnyView {
    if exact {
        view! { <h2 id=id class=class>{content}</h2> }.into_any()
    } else {
        view! { <h3 id=id class=class>{content}</h3> }.into_any()
    }
}

/// One layout for the Desk dialog and the exact page (LayoutSpec R8, Bản gọn): the result as a
/// chip beside the public state, the work title as the only large text, then the response (who, when
/// and why, with Xem thêm inside) and the actions. Xem xét lại replaces everything below the dialog
/// title (or below the page heading) with its own step (QĐ-08).
fn revision_review(
    data: &AuthorWorkReview,
    index: usize,
    decision: Option<&AuthorWorkDecision>,
    actions: AppealActions,
    exact: bool,
    history: Option<AnyView>,
    mut steps: Vec<StepInfo>,
) -> AnyView {
    let revision: &AuthorRevision = &data.state.revisions[index];
    let work_id = &data.state.work_id;
    let Judged {
        status,
        version,
        historical,
        message,
    } = judged(revision, decision);
    let title = draft_list::display_title(&revision.title);
    let publication = review_publication(&data.state, &revision.revision_id);
    let appeal = appeal_for_decision(data, &revision.revision_id, version, true);
    let resolution = is_appeal_resolution(appeal, version);
    let verdict = Verdict::new(status, appeal, version);
    // The conclusion of a review replaces the original message; no reason stays a quiet fact.
    let message = appeal
        .filter(|_| resolution)
        .and_then(|appeal| appeal.resolution_reason.clone())
        .or(message.filter(|_| !resolution).map(str::to_owned));
    let muted = message.as_deref() == Some(NO_MESSAGE);
    let appeal_target = version.map(|version| (revision.revision_id.clone(), version));
    let can_submit = can_file_appeal(revision, decision, appeal);
    if let Some(target) = appeal_target.clone().filter(|_| can_submit) {
        steps.insert(
            0,
            StepInfo {
                target,
                label: verdict.label,
                title: title.clone(),
            },
        );
    }
    let display_appeal = actions.filed(appeal, appeal_target.clone());
    let appeal_target = StoredValue::new(appeal_target);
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

    let submitted_href = was_submitted(revision, decision.is_some())
        .then(|| submitted_revision_href(work_id, &revision.revision_id));
    let public_href = crate::routes::Page::Work.href(work_id, None);
    let edit_href = action_required.then(|| crate::routes::desk_draft_href(work_id));
    let plan = Memo::new(move |_| {
        let appealed = display_appeal.with(Option::is_some);
        action_plan(
            publication,
            submitted_href.clone(),
            public_href.clone(),
            edit_href.clone().filter(|_| !appealed),
            can_submit && !appealed,
        )
    });
    let more = Signal::derive(move || plan.with(|plan| plan.more.clone()));

    let result = view! { <VerdictBadge verdict /> };
    // The exact page has no dialog title, so its h1 names Kiểm duyệt and the result.
    let result = if exact {
        view! {
            <h1 class="vk-review__heading"><span class="sr-only">"Kiểm duyệt: "</span>{result}</h1>
        }
        .into_any()
    } else {
        result.into_any()
    };
    // An older decision says so where the public state would stand (QĐ-09).
    let aside = if historical {
        view! { <span id="review-superseded" class="vk-review-aside">"Quyết định trước đây"</span> }
            .into_any()
    } else {
        view! {
            <span id="review-publication" class="vk-review-aside" data-publication=publication.id()>{publication.label()}</span>
        }
        .into_any()
    };
    // The exact page's own section already names the verdict region; the dialog names it here.
    let head = view! {
        <div class="vk-review-head" hidden=move || !exact && step.with(Option::is_some)>
            <section id="review-verdict" class="vk-review-verdict" aria-label=(!exact).then_some("Kết quả kiểm duyệt")>
                {result}
                {aside}
            </section>
            <section id="review-work" class="vk-review-work" aria-labelledby="review-work-title"
                data-review-revision=revision.revision_id.clone() hidden=move || step.with(Option::is_some)>
                {section_heading(exact, "review-work-title", "vk-review-work__title", title)}
                {historical.then(|| view! {
                    <p id="review-current-state" class="vk-review-work__current">{standing_now(revision.moderation)}</p>
                })}
            </section>
        </div>
    };
    // Every decided revision has its response. One still waiting has the region only for what
    // Xem thêm can open: another public revision or earlier results.
    let answered = decision.is_some() || message.is_some();
    let has_history = history.is_some();
    let responder = decision.map(|decision| {
        view! { <ReviewResponder responder=Responder::of(decision) decided_at=decision.decided_at.clone() /> }
    });
    let message = message.map(|text| {
        view! { <p class="vk-review-message__text wrap-anywhere whitespace-pre-wrap" data-muted=muted.then_some("true")>{text}</p> }
    });
    let response = view! {
        <section id="review-message" class="vk-review-message"
            aria-label=if answered { "Phản hồi kiểm duyệt" } else { "Thông tin thêm" }
            hidden=move || !answered && !has_history && more.with(Vec::is_empty)>
            {responder}
            {message}
            {move || display_appeal.get().filter(|_| !resolution).map(|appeal| view! {
                <div class="vk-review__appeal">{appeal_summary(appeal)}</div>
            })}
            <ReviewMore links=more history actions />
        </section>
    };
    view! {
        <article class="vk-review" class:vk-review--overlay=!exact>
            {head}
            <div class="vk-review__body" hidden=move || step.with(Option::is_some)>
                {response}
                {move || {
                    let ActionPlan { edit, appeal, links, .. } = plan.get();
                    view! {
                        <div id="review-actions" class="vk-review-actions">
                            // A real link, so the Desk's leave guard sees the navigation (QĐ-07).
                            {edit.map(|link| action_link(link, ButtonVariant::Filled))}
                            {appeal.zip(appeal_target.get_value()).map(|(variant, target)| view! {
                                <StartAppeal target actions variant />
                            })}
                            {links.into_iter().map(|(link, variant)| action_link(link, variant)).collect_view()}
                        </div>
                    }
                }}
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
        <Button id=start_id variant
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
                {section_heading(exact, "review-appeal-title", "vk-review-step__title", "Yêu cầu xem xét lại")}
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
            more_open: RwSignal::new(false),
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
        assert!(
            html.find("review-work-title").unwrap() < html.find("id=\"review-message\"").unwrap()
        );
        assert!(
            opening_tag(&html, "vk-review__heading").starts_with("<h1"),
            "{html}"
        );
        assert!(
            text.contains("Kiểm duyệt") && text.contains("Đã duyệt"),
            "{text}"
        );
        // Same hierarchy as the dialog: the result, then the work title, one time of the answer.
        assert!(
            opening_tag(&html, "id=\"review-work-title\"").starts_with("<h2"),
            "{html}"
        );
        assert!(
            text.contains("Phản hồi lúc 24/11/2026, 10:15 UTC"),
            "{text}"
        );
        assert!(!text.contains("Tạo lúc"), "{text}");
        assert!(!html.contains("vk-review--overlay"), "{html}");
        assert!(html.contains("datetime=\"2026-11-24T10:15:00Z\""));
        assert!(!html.contains("datetime=\"2026-10-30T08:00:00Z\""));
        assert!(!text.contains("Thời điểm"), "{text}");
        assert!(!text.contains(&revision) && !text.contains(&work), "{text}");
        assert!(
            html.contains(&format!("href=\"/desk/{work}/revisions/{revision}\"")),
            "{html}"
        );
        assert!(html.contains(&format!("data-review-revision=\"{revision}\"")));
        assert!(text.contains("Xem bản đã gửi") && text.contains("Đang công khai"));
        assert!(
            html.contains(&format!("href=\"/w/{work}\"")) && text.contains("Xem trang công khai")
        );
        // A reversed review shows its conclusion, answered by an Admin without a name (MOD-10).
        assert!(
            text.contains("Admin") && text.contains("Đã xem xét lại"),
            "{text}"
        );
        assert!(html.contains("data-source=\"admin\""), "{html}");
        assert!(!html.contains("review-superseded"), "{html}");
        assert!(text.contains("Các lần trước") && html.contains("id=\"desk-review-history\""));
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
        assert!(text.contains("Bản này hiện đã được duyệt."), "{text}");
        // The older decision takes the place of the public state and keeps its own answer.
        assert!(!html.contains("review-publication"), "{html}");
        assert!(
            text.contains("An Nhiên")
                && text.contains("Moderator")
                && text.contains("Phản hồi lúc 24/11/2026, 09:00 UTC")
                && text.contains("Cần xem lại chính sách"),
            "{text}"
        );
        assert!(
            !html.contains("start-appeal-") && !html.contains("review-edit"),
            "{html}"
        );
    }

    #[test]
    fn old_decision_cannot_start_an_appeal_for_a_newer_decision_on_the_same_revision() {
        let mut data = fixture();
        data.appeals.clear();
        data.state.pointer = None;
        data.state.revisions[0].moderation = Decision::Rejected;
        data.state.revisions[0].can_appeal = true;
        data.decisions[0].outcome = Decision::Rejected;
        data.decisions[0].can_appeal = true;
        data.decisions[0].action_required = true;
        let current = render(data.clone(), exact(&data, 0));
        assert!(current.contains("start-appeal-") && current.contains("review-edit"));

        let mut other = data.state.revisions[0].clone();
        other.revision_id = "0192f3a1-0000-7000-8000-0000000000b2".into();
        let mut decision = data.decisions[0].clone();
        decision.revision_id = other.revision_id.clone();
        data.state.revisions.push(other);
        data.decisions.push(decision);
        let old = render(data.clone(), exact(&data, 1));
        assert!(!old.contains("review-edit"));
        assert!(!old.contains(&format!("start-appeal-{REVISION}-3")));
        assert!(old.contains(&format!("start-appeal-{}-3", data.decisions[2].revision_id)));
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
            history_entry(&data, 0, 0, HistoryEntry::Decision(1), actions(), None)
                .0
                .to_html()
        });
        let text = visible_text(&html);
        assert!(
            text.contains("Từ chối") && text.contains("24/11/2026, 09:00 UTC"),
            "{text}"
        );
        // The whole row is the link; the reason belongs to the decision, not to this list.
        let row = opening_tag(&html, "vk-review-history__row");
        assert!(
            row.starts_with("<a")
                && row.contains(&format!(
                    "href=\"/desk/{}/revisions/{revision}\"",
                    data.state.work_id
                )),
            "{row}"
        );
        assert!(!text.contains("Cần xem lại chính sách"), "{text}");
        assert!(!text.contains(&revision), "{text}");
        assert!(!html.contains("vk-time-disclosure"), "{html}");

        // A state nobody sent for review has no page to open.
        let mut unsent = fixture();
        unsent.state.revisions[0].moderation = Decision::Unknown;
        unsent.decisions.clear();
        unsent.appeals.clear();
        let html = Owner::new().with(|| {
            history_entry(&unsent, 0, 1, HistoryEntry::State, actions(), None)
                .0
                .to_html()
        });
        assert!(!html.contains("<a "), "{html}");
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
        // The exact page keeps its h1 above the step, without the work; the step is an h2 there.
        assert!(
            !opening_tag(&html, "class=\"vk-review-head\"").contains(" hidden"),
            "{html}"
        );
        assert!(
            opening_tag(&html, "id=\"review-work\"").contains(" hidden"),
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
    fn filed_uses_the_servers_result_or_the_receipt_for_this_exact_target() {
        Owner::new().with(|| {
            let actions = actions();
            let mut receipt = fixture().appeals.remove(0);
            let target = (receipt.revision_id.clone(), receipt.decision_version);
            let known = actions.filed(Some(&receipt), Some(target.clone()));
            let local = actions.filed(None, Some(target.clone()));
            let newer = actions.filed(None, Some((target.0, target.1 + 1)));
            let other = actions.filed(None, Some(("other".into(), target.1)));
            assert_eq!(local.get_untracked(), None);
            receipt.state = "open".into();
            receipt.resulting_decision_version = None;
            receipt.resolution_reason = None;
            actions.receipts.set(vec![receipt.clone()]);
            assert_eq!(local.get_untracked(), Some(receipt));
            assert_eq!(known.get_untracked().unwrap().state, "reversed");
            assert_eq!(newer.get_untracked(), None);
            assert_eq!(other.get_untracked(), None);
        });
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
                more_open: RwSignal::new(false),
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
    fn one_action_is_filled_and_no_link_stands_in_two_places() {
        use ButtonVariant::{Filled, Tonal};
        let plan = |publication, submitted: bool, edit: bool, appeal: bool| {
            action_plan(
                publication,
                submitted.then(|| "/desk/w/revisions/r2".into()),
                "/w/w".into(),
                edit.then(|| "/desk/w".into()),
                appeal,
            )
        };
        let row = |plan: &ActionPlan| {
            plan.links
                .iter()
                .map(|(link, variant)| (link.label, *variant))
                .collect::<Vec<_>>()
        };
        let more = |plan: &ActionPlan| plan.more.iter().map(|l| l.label).collect::<Vec<_>>();
        const SUBMITTED: &str = "Xem bản đã gửi";
        const OTHER: &str = "Xem bản khác đang công khai";
        const PUBLIC: &str = "Xem trang công khai";
        use ReviewPublication::{Current, Deleted, NoPointer, Other, Private, Removed, Unknown};

        let current = plan(Current, true, false, false);
        assert_eq!(row(&current), [(PUBLIC, Filled), (SUBMITTED, Tonal)]);
        assert!(current.edit.is_none() && current.appeal.is_none() && current.more.is_empty());
        let other = plan(Other, true, false, false);
        assert_eq!(row(&other), [(SUBMITTED, Filled)]);
        assert_eq!(more(&other), [OTHER]);
        // Without a public revision of this work there is no public link to offer.
        for state in [NoPointer, Private, Removed, Deleted, Unknown] {
            let plan = plan(state, true, false, false);
            assert_eq!(row(&plan), [(SUBMITTED, Filled)]);
            assert!(plan.more.is_empty());
        }
        // A snapshot nobody sent has no submitted page, so the other public one is not hidden.
        assert_eq!(row(&plan(Other, false, false, false)), [(OTHER, Filled)]);

        let edit = plan(Other, true, true, false);
        assert_eq!(edit.edit.as_ref().unwrap().href, "/desk/w");
        assert!(edit.links.is_empty() && edit.appeal.is_none());
        assert_eq!(more(&edit), [SUBMITTED, OTHER]);
        let appeal = plan(Other, true, false, true);
        assert_eq!(appeal.appeal, Some(Filled));
        assert!(appeal.links.is_empty());
        let both = plan(NoPointer, true, true, true);
        assert_eq!(both.appeal, Some(Tonal));
        assert!(both.links.is_empty());
        assert_eq!(more(&both), [SUBMITTED]);

        // Whatever the server offers: one filled action, at most one tonal, no link twice.
        for state in [
            Current, Other, NoPointer, Private, Removed, Deleted, Unknown,
        ] {
            for bits in 0..8 {
                let (submitted, edit, appeal) = (bits & 1 > 0, bits & 2 > 0, bits & 4 > 0);
                let plan = plan(state, submitted, edit, appeal);
                let variants = plan
                    .links
                    .iter()
                    .map(|(_, variant)| *variant)
                    .chain(plan.appeal)
                    .chain(plan.edit.iter().map(|_| Filled));
                let filled = variants.clone().filter(|v| *v == Filled).count();
                let any = submitted || edit || appeal || matches!(state, Current | Other);
                assert_eq!(filled, usize::from(any), "{state:?} {bits}");
                assert!(variants.filter(|v| *v == Tonal).count() <= 1);
                let mut ids: Vec<_> = plan
                    .links
                    .iter()
                    .map(|(link, _)| link.id)
                    .chain(plan.more.iter().map(|link| link.id))
                    .collect();
                ids.sort_unstable();
                let count = ids.len();
                ids.dedup();
                assert_eq!(ids.len(), count, "{state:?} {bits}");
            }
        }
    }

    /// The response of `decision` alone, as the author's page renders it.
    fn response(decided_by: Option<DecidedBy>, reviewer: Option<DecisionReviewer>) -> String {
        let mut data = fixture();
        data.appeals.clear();
        data.decisions.remove(0);
        data.decisions[0].is_current = true;
        data.decisions[0].decision_version = 3;
        data.decisions[0].decided_by = decided_by;
        data.decisions[0].reviewer = reviewer;
        data.state.revisions[0].moderation = Decision::Rejected;
        data.state.pointer = None;
        render(data.clone(), ReviewTarget::work(data.state.work_id.clone()))
    }

    #[test]
    fn the_response_names_only_a_public_moderator_and_never_guesses_a_source() {
        let time = "Phản hồi lúc 24/11/2026, 09:00 UTC";
        let reason = "Cần xem lại chính sách";
        let person = fixture().decisions[1].reviewer.clone();
        for (decided_by, reviewer, name, source) in [
            (Some(DecidedBy::Bot), None, "Vink Bot", Some("bot")),
            (Some(DecidedBy::Admin), None, "Admin", Some("admin")),
            (
                Some(DecidedBy::Moderator),
                person.clone(),
                "An Nhiên",
                Some("moderator"),
            ),
            (
                Some(DecidedBy::Moderator),
                None,
                "Moderator",
                Some("moderator"),
            ),
            // The API never sends these two; a name still appears only beside its Moderator.
            (
                Some(DecidedBy::Admin),
                person.clone(),
                "Admin",
                Some("admin"),
            ),
            (Some(DecidedBy::Unknown), person.clone(), "", None),
            (None, None, "", None),
        ] {
            let html = response(decided_by, reviewer.clone());
            let text = visible_text(&html);
            assert!(text.contains(time) && text.contains(reason), "{text}");
            assert_eq!(
                html.contains("id=\"review-responder\""),
                source.is_some(),
                "{html}"
            );
            match source {
                Some(source) => {
                    assert!(
                        html.contains(&format!("data-source=\"{source}\"")),
                        "{html}"
                    );
                    assert!(text.contains(name), "{text}");
                }
                None => assert!(
                    !html.contains("vk-ui-avatar") && !html.contains("vk-review-responder__shield"),
                    "{html}"
                ),
            }
            let named = decided_by == Some(DecidedBy::Moderator) && reviewer.is_some();
            assert_eq!(text.contains("An Nhiên"), named, "{text}");
            // The role label stands beside a name, and once alone when there is no name.
            let roles = text.matches("Moderator").count();
            assert_eq!(
                roles,
                usize::from(decided_by == Some(DecidedBy::Moderator)),
                "{text}"
            );
            // Nobody's name is a link.
            let name_at = html.find("id=\"review-responder\"").unwrap_or(0);
            assert!(!html[..name_at].contains("<a "), "{html}");
        }
        let bot = response(Some(DecidedBy::Bot), None);
        assert!(bot.contains("/avatars/robot-mat-kinh-128.webp"), "{bot}");
    }

    #[test]
    fn more_opens_inside_the_response_and_is_absent_with_nothing_to_open() {
        let mut data = fixture();
        let work = ReviewTarget::work(data.state.work_id.clone());
        let html = render(data.clone(), work.clone());
        let toggle = opening_tag(&html, "id=\"review-more-toggle\"");
        assert!(
            toggle.contains("aria-expanded=\"false\"")
                && toggle.contains("aria-controls=\"review-more\""),
            "{toggle}"
        );
        assert!(
            opening_tag(&html, "id=\"review-more\"").contains(" hidden"),
            "{html}"
        );
        assert!(visible_text(&html).contains("Xem thêm"));
        let opened = Owner::new().with(|| {
            let actions = actions();
            actions.more_open.set(true);
            review_content(data.clone(), &work, actions).to_html()
        });
        assert!(
            opening_tag(&opened, "id=\"review-more-toggle\"").contains("aria-expanded=\"true\"")
                && !opening_tag(&opened, "id=\"review-more\"").contains(" hidden")
                && visible_text(&opened).contains("Thu gọn"),
            "{opened}"
        );

        // One decision on the public revision: both links have their place in the row.
        data.appeals.clear();
        data.decisions.truncate(1);
        let html = render(data.clone(), work.clone());
        assert!(
            opening_tag(&html, "\"vk-review-more\"").contains(" hidden"),
            "{html}"
        );

        // Waiting with nothing to open: no answer, no time, no region.
        data.decisions.clear();
        data.state.pointer = None;
        let revision = &mut data.state.revisions[0];
        revision.moderation = Decision::Pending;
        revision.decision_version = None;
        revision.reason_message = None;
        revision.decision_reason = None;
        let html = render(data, work);
        assert!(
            opening_tag(&html, "id=\"review-message\"").contains(" hidden"),
            "{html}"
        );
        assert!(!visible_text(&html).contains("lúc"), "{html}");
    }

    #[test]
    fn desk_overlay_orders_result_public_state_title_and_response() {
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
        assert!(
            text.contains("Đã duyệt") && text.contains("Đang công khai"),
            "{text}"
        );
        assert!(
            opening_tag(&html, "id=\"review-work-title\"").starts_with("<h3"),
            "{html}"
        );
        let order = [
            "id=\"review-verdict\"",
            "id=\"review-publication\"",
            "id=\"review-work-title\"",
            "id=\"review-message\"",
            "id=\"review-responder\"",
            "id=\"review-decided-at\"",
            "id=\"review-more-toggle\"",
            "id=\"review-actions\"",
        ]
        .map(|part| html.find(part).unwrap());
        assert!(order.is_sorted(), "{order:?} {html}");
        assert!(html.contains("datetime=\"2026-11-24T10:15:00Z\""), "{html}");
        // An approval without a message keeps who answered and when, and no empty line.
        assert!(!html.contains("vk-review-message__text"), "{html}");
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

        // Pending with another revision public: no time, and that revision opens with Xem thêm.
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
            text_other.contains("Chờ duyệt") && text_other.contains("Bản khác đang công khai"),
            "{text_other}"
        );
        assert!(
            !html_other.contains("id=\"review-decided-at\""),
            "{html_other}"
        );
        assert!(
            text_other.contains("Xem bản khác đang công khai"),
            "{text_other}"
        );
        assert!(
            html_other.find("id=\"review-public-page\"").unwrap()
                < html_other.find("id=\"review-submitted\"").unwrap(),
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
