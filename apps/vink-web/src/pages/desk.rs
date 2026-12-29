//! Bàn viết: private drafts, loaded only in the browser through the authenticated API.
//! Server rendering emits the shell and a loading state, never draft content.

use leptos::html;
use leptos::prelude::*;
use leptos::tachys::html::attribute::custom::custom_attribute;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_params_map;

use vink_ui::{
    ActionState, ActionSurface, Announce, Button, ButtonVariant, Dialog, DialogKind, DismissPolicy,
    Heading, HeadingLevel, Icon, IconButton, IconName, IconSize, InlineNotice, LinkButton,
    PanelContent, PanelKind, PlainTooltip, ProblemKind, StatePanel, TabItem, Tabs, Tone, TypeRole,
};

use crate::contract::{ApiError, Draft};
use crate::desk_state::{
    DraftSession, DraftTicket, Failure, LeaveGuard, LeaveNotice, LeaveStage, SaveStatus, SaveTicket,
};
use crate::document::NotEditable;
use crate::draft_list::display_title as untitled;
use crate::editor::{
    BODY_HINT_ID, BODY_LABEL_ID, BODY_TITLE_ERROR_ID, BodyEditor, BodySource, BodyState,
    OutlineItem, OutlineStatus, StoredPicture,
};
use crate::navigation::NavigationGuard;
use crate::pages::desk_review;
use crate::pages::publication::{Action, Host, MISSING_BODY, MISSING_H1, Publication};
use crate::pages::work_deletion::{DeleteWorkDialog, WorkDeletion};
use crate::pages::work_info::TagLoad;
use crate::tag_state::{TagStatus, TagTicket};
use crate::ui::empty_state::{EmptyState, ExploreRecovery};
use vink_markdown_text::submission::{SubmissionBody, SubmissionIssues, check_submission};
use vink_patterns::{SaveSlot, SaveSlotProblem, SaveSlotState};

mod images;
mod outline;
mod prompts;
mod works;

use images::{DraftImages, ImageEntry};
use works::DeskWorks;

const DESK_UNAVAILABLE_SSR: &str = "Bàn viết cần JavaScript để mở bản nháp riêng.";
const DESK_SIGN_IN: &str = "/me?next=%2Fdesk";

#[derive(Clone, Copy)]
struct LastDesk {
    tab: RwSignal<crate::author_works::DeskTab>,
    place: StoredValue<Option<DeskPlace>>,
}

/// How the author left the list (#1153 AC-06): the “Đã đăng” tools and the row they opened.
/// It belongs to one confirmed scope, so another account never sees the name that was typed.
#[derive(Clone, Default)]
struct DeskPlace {
    scope: String,
    name: String,
    status: crate::author_works::StatusFilter,
    sort: crate::draft_list::DraftSort,
    opened: Option<OpenedRow>,
}

/// The row a link was followed from, by its position on screen rather than a scroll offset:
/// the list may have changed by the time the author returns.
#[derive(Clone, Debug, PartialEq)]
struct OpenedRow {
    tab: crate::author_works::DeskTab,
    id: String,
    top: f64,
    pages: usize,
}

/// The Bàn viết tab this page last showed (VDR-DESK-TABS@r1) and the author's place in its list.
/// Leaving the editor, a submission, a deletion or a review return there. Nothing is stored: a
/// reload opens the default tab, unfiltered.
#[derive(Clone, Copy)]
pub(crate) struct DeskReturn(Option<LastDesk>);

impl DeskReturn {
    pub(crate) fn provide() {
        provide_context(LastDesk {
            tab: RwSignal::new(crate::author_works::DeskTab::Published),
            place: StoredValue::new(None),
        });
    }

    /// Read while a component is set up: event handlers run outside the owner of the context.
    pub(crate) fn current() -> Self {
        Self(use_context::<LastDesk>())
    }

    pub(crate) fn remember(self, tab: crate::author_works::DeskTab) {
        if let Some(last) = self.0 {
            last.tab.try_set(tab);
        }
    }

    /// The place `scope` left, once per return: a later visit does not jump to an old row.
    fn take_place(self, scope: &str) -> DeskPlace {
        self.0
            .and_then(|last| last.place.try_update_value(Option::take).flatten())
            .filter(|place| place.scope == scope)
            .unwrap_or_default()
    }

    #[cfg(any(feature = "browser", test))]
    fn keep_place(self, place: DeskPlace) {
        if let Some(last) = self.0 {
            last.place.try_set_value(Some(place));
        }
    }

    #[cfg(any(feature = "browser", test))]
    fn keep_opened(self, row: OpenedRow) {
        if let Some(last) = self.0 {
            last.place.try_update_value(|place| {
                if let Some(place) = place {
                    place.opened = Some(row);
                }
            });
        }
    }

    /// `/desk` or `/desk?tab=drafts`.
    pub(crate) fn href(self) -> String {
        crate::routes::desk_tab_href(
            self.0
                .and_then(|last| last.tab.try_get_untracked())
                .unwrap_or(crate::author_works::DeskTab::Published),
        )
    }
}

#[component]
pub fn DeskIndex() -> impl IntoView {
    super::ResponseStatus::capture().set_private_headers();
    let session = crate::account::Session::current();
    let review_target = desk_review::use_review_target();
    #[cfg(feature = "browser")]
    Effect::new(move |previous: Option<bool>| {
        let exact = review_target.with(|target| desk_review::exact_target(target).is_some());
        if previous == Some(true) && review_target.with(Option::is_none) {
            desk_review::recover_desk_focus(None, review_target);
        }
        exact
    });
    view! {
        <Title text="Bàn viết — Vink" />
        <Meta name="robots" content=crate::routes::PRIVATE_ROBOTS_CONTENT />
        <Show when=move || review_target.with(|target| desk_review::exact_target(target).is_some()) fallback=move || view! {
        <section id="desk" class="vk-desk vk-desk--index" aria-labelledby="desk-title">
            <Show when=move || session.profile_scope.with(Option::is_none)>
                <DeskHeading />
                <noscript><p class="vk-desk-noscript">{DESK_UNAVAILABLE_SSR}</p></noscript>
                <DeskSession session />
            </Show>
            // Each confirmed private scope owns its DOM, requests and input buffer.
            <For each=move || session.profile_scope.get() key=Clone::clone
                children=move |scope| view! { <DeskWorks scope session /> } />
        </section>
        }>
            <desk_review::ExactDeskDecision session />
        </Show>
    }
}

#[component]
fn DeskHeading(
    #[prop(optional)] private: bool,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    view! {
        <header id="heading" class="vk-desk-heading flex flex-wrap items-center justify-between gap-[8px] [min-inline-size:0] [margin-block:16px_24px]">
            <div class="vk-desk-heading__title flex flex-wrap items-center gap-[8px] [min-inline-size:0]">
            <h1 id="desk-title" class="vk-ui-heading vk-ui-type-page-title" tabindex="-1">"Bàn viết"</h1>
            {private.then(|| view! {
                <span class="vk-desk-heading__privacy inline-flex text-vk-on-surface-variant" aria-hidden="true" title="Bản nháp chỉ bạn đọc được">
                    <vink_ui::Icon name=IconName::Lock />
                </span>
            })}
            </div>
            {children.map(|slot| slot())}
        </header>
    }
}

#[component]
pub(super) fn DeskSession(session: crate::account::Session) -> impl IntoView {
    use crate::session::Standing;
    let sign_in_open = crate::api::sign_in_open();
    let target = desk_review::use_review_target();
    let sign_in = move || match target.get() {
        Some(Ok(target)) => crate::routes::me_sign_in_href(Some(&target.href())),
        _ => DESK_SIGN_IN.to_owned(),
    };
    move || {
        match session.standing.get() {
        Standing::Unknown => view! { <DeskLoading /> }.into_any(),
        Standing::Active(_) if session.checking() => view! { <DeskLoading /> }.into_any(),
        Standing::Anonymous => {
            let (title, message) = if sign_in_open {
                ("Đăng nhập để mở Bàn viết", "Không gian riêng để viết và lưu bản thảo.")
            } else {
                ("Vink chưa mở đăng nhập", "Trong lúc này, bạn có thể đọc các tác phẩm công khai.")
            };
            view! {
                <DeskAccess guest=true title message>
                    {sign_in_open.then(|| view! {
                        <LinkButton attr:id="desk-sign-in" leading=IconName::Login href=sign_in>
                            "Đăng nhập"
                        </LinkButton>
                    })}
                    <ExploreRecovery label="Khám phá tác phẩm" />
                </DeskAccess>
            }.into_any()
        },
        Standing::NeedsPrincipal => view! {
            <DeskAccess title="Đặt bút danh để bắt đầu" message="Hoàn tất bút danh trong Tài khoản để viết và mở bản thảo của bạn.">
                <LinkButton attr:id="desk-pen-name" href=sign_in>"Đặt bút danh"</LinkButton>
            </DeskAccess>
        }.into_any(),
        Standing::Suspended => view! {
            <DeskAccess title="Tài khoản đang bị tạm khóa" message="Hãy mở Tài khoản để xem thông tin về phiên của bạn.">
                <LinkButton href=crate::routes::ME_PATH>"Mở Tài khoản"</LinkButton>
            </DeskAccess>
        }.into_any(),
        Standing::Unavailable | Standing::Active(_) => view! {
            <DeskAccess title="Chưa kiểm tra được phiên đăng nhập" message="Hãy kiểm tra kết nối rồi thử lại.">
                <Button id="desk-session-retry" variant=ButtonVariant::Filled on_press=move |_| session.refresh()
                    state=Signal::derive(move || if session.checking() { ActionState::pending("Đang kiểm tra…") } else { ActionState::Enabled })>
                    "Kiểm tra lại phiên"
                </Button>
            </DeskAccess>
        }.into_any(),
    }
    }
}

#[component]
fn DeskAccess(
    title: &'static str,
    message: &'static str,
    #[prop(optional)] guest: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="vk-desk-access" class:vk-desk-access--guest=guest data-testid="desk-access">
            <EmptyState icon=IconName::Lock heading=HeadingLevel::H2 title message>
                {children()}
            </EmptyState>
        </div>
    }
}

/// Bàn viết while its own code loads: the title and the waiting rows stand where [`DeskIndex`]
/// puts them, so its session check and first read continue the same wait. A link to one decision
/// opens a page of its own there, without either.
#[cfg(all(feature = "wasm-split", target_family = "wasm"))]
pub(crate) fn desk_opening() -> AnyView {
    if desk_review::use_review_target()
        .with_untracked(|target| desk_review::exact_target(target).is_some())
    {
        return crate::split_routes::opening_page();
    }
    view! {
        <section class="vk-desk vk-desk--index" aria-labelledby="desk-title">
            <DeskHeading />
            <DeskLoading />
        </section>
    }
    .into_any()
}

#[component]
fn DeskLoading() -> impl IntoView {
    view! {
        <crate::ui::PendingList label="Đang mở Bàn viết…" slow_label="Vẫn đang mở Bàn viết…"
            shape=vink_ui::SkeletonShape::WorkRow attr:data-testid="draft-loading" />
    }
}

#[component]
fn CreateDraftControls(
    can_create: Signal<bool>,
    create: Callback<()>,
    prompt: &'static str,
    session: crate::account::Session,
) -> impl IntoView {
    let account_avatar = Memo::new(move |_| match session.standing.get() {
        crate::session::Standing::Active(account) => Some((
            account.display_name,
            account.principal_id,
            account
                .avatar
                .as_ref()
                .map_or(vink_ui::ImageState::Absent, |avatar| avatar.image(false)),
        )),
        _ => None,
    });
    view! {
        <div class="vk-desk-create [min-inline-size:0] [max-inline-size:100%]">
            <Button
                variant=ButtonVariant::Text
                id="create-draft"
                on_press=move |_| create.run(())
                state=Signal::derive(move || blocked(!can_create.get()))
            >
                <span class="vk-desk-prompt">
                    <span class="vk-desk-prompt__avatar" aria-hidden="true">
                        {move || match account_avatar.get() {
                            Some((name, key, image)) => view! {
                                <vink_ui::Avatar
                                    name=name
                                    identity_key=key
                                    image=Signal::stored(image)
                                    size=vink_ui::AvatarSize::Medium
                                    kind=vink_ui::AvatarKind::Account
                                    decorative=true
                                />
                            }
                            .into_any(),
                            None => view! {
                                <vink_ui::Avatar
                                    size=vink_ui::AvatarSize::Medium
                                    kind=vink_ui::AvatarKind::Account
                                    decorative=true
                                />
                            }
                            .into_any(),
                        }}
                    </span>
                    <span class="vk-desk-prompt__text" data-testid="desk-prompt-text">
                        {prompt}
                    </span>
                    <span class="vk-desk-prompt__cta">
                        <Icon name=IconName::Edit size=IconSize::Small />
                        <span class="vk-desk-prompt__cta-label">
                            "Viết"
                        </span>
                    </span>
                </span>
            </Button>
        </div>
    }
}

#[component]
fn DeskError(error: ApiError) -> impl IntoView {
    let kind = match error {
        ApiError::Unauthenticated => ProblemKind::AuthRequired,
        ApiError::Forbidden => ProblemKind::Forbidden,
        _ => ProblemKind::Unavailable,
    };
    // Only where this deployment accepts sign-in; elsewhere the old wording stays truthful.
    let sign_in = error == ApiError::Unauthenticated && crate::api::sign_in_open();
    let (title, detail) = match error {
        ApiError::Unauthenticated if sign_in => (
            "Bạn chưa đăng nhập.",
            "Đăng nhập ở mục Tôi để mở bản thảo riêng. Trang này tự tải lại khi phiên sẵn sàng.",
        ),
        ApiError::Unauthenticated => (
            "Bạn chưa đăng nhập.",
            "Cần đăng nhập để mở bản thảo riêng. Bạn vẫn có thể đọc các tác phẩm công khai.",
        ),
        ApiError::Unavailable | ApiError::Network => (
            "Chưa tải được bản thảo.",
            "Chưa kết nối được máy chủ. Hãy thử mở lại sau ít phút.",
        ),
        ApiError::Forbidden => (
            "Bạn không có quyền mở bản thảo này.",
            "Hãy mở lại Bàn viết để kiểm tra quyền truy cập.",
        ),
        _ => ("Có lỗi khi mở Bàn viết.", "Hãy thử mở lại."),
    };
    view! {
        <div data-testid="desk-error" role="alert">
            <StatePanel content=PanelContent { kind: PanelKind::Error(kind), title: title.into(), message: detail.into(), actions: vec![], code: None }>
                {sign_in.then(|| view! {
                    <vink_ui::Link href=DESK_SIGN_IN variant=vink_ui::LinkVariant::Standalone leading=IconName::Login attr:id="desk-sign-in">"Đăng nhập ở mục Tôi"</vink_ui::Link>
                })}
                <vink_ui::Link href="/" variant=vink_ui::LinkVariant::Standalone>"Khám phá tác phẩm"</vink_ui::Link>
            </StatePanel>
        </div>
    }
}

/// An explicit stop instead of a silent conversion: the stored source stays untouched.
#[component]
fn FormatNotEditable(reason: NotEditable) -> impl IntoView {
    let (title, message) = match reason {
        NotEditable::LegacyProvider => (
            "Chưa mở được bản nháp cũ.",
            "Máy chủ chưa chuyển được nội dung. Bản gốc vẫn được giữ nguyên. Hãy thử lại sau.",
        ),
        NotEditable::CarriageReturn => (
            "Bàn viết chưa mở được bản nháp này.",
            "Bản nháp có dấu xuống dòng CR hoặc CRLF. Bàn viết chưa giữ nguyên được kiểu này khi lưu; nội dung vẫn được giữ nguyên.",
        ),
    };
    view! {
        <div data-testid="desk-format-unavailable" role="alert">
            <StatePanel content=PanelContent {
                kind: PanelKind::Error(ProblemKind::Unavailable),
                title: title.into(),
                message: message.into(),
                actions: vec![],
                code: None,
            }>
                <vink_ui::Link href=DeskReturn::current().href() variant=vink_ui::LinkVariant::Standalone>"Về Bàn viết"</vink_ui::Link>
            </StatePanel>
        </div>
    }
}

pub(crate) type DraftResource = LocalResource<Result<Draft, ApiError>>;

#[component]
pub fn DraftEditor() -> impl IntoView {
    super::ResponseStatus::capture().set_private_headers();
    let params = use_params_map();
    // Replacing /desk/new after the first ACK must not remount CodeMirror:
    // a newer edit or an active composition can already be in its buffer.
    let local_id = StoredValue::new(None::<String>);
    let work_id = Memo::new(move |_| {
        let id = params.read().get("id").unwrap_or_default();
        if local_id.with_value(|local| local.as_ref() == Some(&id)) {
            "new".into()
        } else {
            id
        }
    });
    let reload = RwSignal::new(0_u32);
    let load_failed = StoredValue::new(false);
    let draft: DraftResource = LocalResource::new(move || {
        let id = work_id.get();
        reload.track();
        async move {
            #[cfg(feature = "browser")]
            {
                if id == "new" && params.with_untracked(|p| p.get("id")).as_deref() == Some("new") {
                    let bytes = super::publication::entropy().ok_or(ApiError::Unavailable)?;
                    let work_id = crate::endorsement_state::uuid_v4(bytes);
                    local_id.set_value(Some(work_id.clone()));
                    return Ok(Draft {
                        work_id,
                        version: 0,
                        title: String::new(),
                        label: None,
                        document: crate::document::markdown_document(""),
                        updated_at: String::new(),
                        images: Vec::new(),
                    });
                }
                let actual = params.with_untracked(|p| p.get("id")).unwrap_or_default();
                let result = crate::api::load_draft(actual).await;
                load_failed.try_set_value(result.is_err());
                result
            }
            #[cfg(not(feature = "browser"))]
            {
                let _ = (id, load_failed);
                Err(ApiError::Unavailable)
            }
        }
    });
    // Typed text belongs to the person who typed it (`text_survives`). It stays on the page when
    // the session ends and when the same account signs in again, so a save can be repeated. When
    // another account takes the tab the editor is rebuilt from that account's own read: the
    // earlier text and every reply still on its way go with the old editor. A draft that could
    // not be opened is read again once the session changes.
    let session = crate::account::Session::current();
    Effect::new(move |previous: Option<(Option<String>, Option<String>)>| {
        let (scope, principal) = (session.scope.get(), session.principal.get());
        let Some((before, typed_as)) = previous else {
            return (scope, principal);
        };
        if before != scope
            && (load_failed.get_value()
                || !crate::session::text_survives(typed_as.as_deref(), principal.as_deref()))
        {
            reload.update(|n| *n += 1);
        }
        (scope, principal.or(typed_as))
    });
    #[cfg(all(feature = "wasm-split", target_family = "wasm"))]
    return crate::split_routes::editor(draft);
    #[cfg(not(all(feature = "wasm-split", target_family = "wasm")))]
    draft_editor_content(draft)
}

pub(crate) fn draft_editor_content(draft: DraftResource) -> impl IntoView {
    view! {
        <Meta name="robots" content=crate::routes::PRIVATE_ROBOTS_CONTENT />
        <Suspense fallback=|| view! {
            <DraftEditorFrame><EditorHeading /><crate::ui::PendingRead label="Đang mở bài viết…" shape=vink_ui::SkeletonShape::Text { lines: 6 } /></DraftEditorFrame>
        }>
            {move || Suspend::new(async move {
                match draft.await {
                    // The editor saves its buffer verbatim as Markdown. A draft it
                    // could not save back unchanged (Markdown until #256/#262, or CR line
                    // endings that CodeMirror normalizes) is not opened.
                    Ok(draft) => match crate::document::desk_editable(&draft.document) {
                        Ok(()) => view! { <DraftEditorFrame><Editor draft /></DraftEditorFrame> }.into_any(),
                        Err(reason) => view! {
                            <DraftEditorFrame><EditorHeading /><FormatNotEditable reason /></DraftEditorFrame>
                        }.into_any(),
                    },
                    Err(ApiError::NotFound) => view! { <crate::ui::empty_state::NotFoundContent /> }.into_any(),
                    Err(error) => view! {
                        <DraftEditorFrame><EditorHeading /><DeskError error /></DraftEditorFrame>
                    }.into_any(),
                }
            })}
        </Suspense>
    }
}

#[component]
fn DraftEditorFrame(children: Children) -> impl IntoView {
    view! {
        <Title text=format!("{EDITOR_HEADING} — Bàn viết — Vink") />
        <section class="vk-desk vk-desk--editor" aria-labelledby="editor-heading">
            <noscript><p class="vk-desk-noscript">{DESK_UNAVAILABLE_SSR}</p></noscript>
            {children()}
        </section>
    }
}

const EDITOR_HEADING: &str = "Chỉnh sửa bài viết";

#[component]
fn EditorHeading() -> impl IntoView {
    view! {
        <div class="vk-editor-heading flex items-center gap-x-vk-3 gap-y-vk-2 m-0">
            <a id="back-to-desk" class="vk-editor-heading__back" href=DeskReturn::current().href()>
                <vink_ui::Icon name=IconName::ArrowBack size=vink_ui::IconSize::Small />
                <span>"Bàn viết"</span>
            </a>
            <Heading level=HeadingLevel::H1 role=TypeRole::Title id="editor-heading" class:vk-ui-visually-hidden=true>{EDITOR_HEADING}</Heading>
        </div>
    }
}

const WORK_ACTIONS_TRIGGER: &str = "editor-work-actions-toggle";
const WORK_ACTIONS_PANEL: &str = "editor-work-actions";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SaveRowTone {
    Ok,
    Pending,
    Unsaved,
    Warning,
    Error,
}

impl SaveRowTone {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Pending => "pending",
            Self::Unsaved => "unsaved",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowRecoveryAction {
    RetryText,
    RetryTags,
    FixTitle,
    TextConflict,
    TagConflict,
    TagRefused,
    TagLoad,
    ShowPicture,
}

impl RowRecoveryAction {
    const fn label(self) -> &'static str {
        match self {
            Self::RetryText => "Thử lưu lại",
            Self::RetryTags => "Thử lưu lại thẻ",
            Self::FixTitle => "Sửa tiêu đề",
            Self::TextConflict => "Xử lý xung đột",
            Self::TagConflict => "Xử lý xung đột thẻ",
            Self::TagRefused => "Kiểm tra thẻ",
            Self::TagLoad => "Kiểm tra tải thẻ",
            Self::ShowPicture => "Đến ảnh cần xử lý",
        }
    }

    const fn id(self) -> &'static str {
        match self {
            Self::RetryText => "editor-draft-recover",
            Self::RetryTags => "editor-tags-recover",
            Self::FixTitle => "editor-title-recover",
            Self::TextConflict => "editor-text-conflict-recover",
            Self::TagConflict => "editor-tag-conflict-recover",
            Self::TagRefused => "editor-tag-refused-recover",
            Self::TagLoad => "editor-tag-load-recover",
            Self::ShowPicture => "editor-picture-recover",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SaveRowView {
    tone: SaveRowTone,
    value: String,
    sr_value: Option<String>,
    note: Option<String>,
    recovery: Option<RowRecoveryAction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WorkSaveDetails {
    draft: SaveRowView,
    tags: SaveRowView,
}

fn project_work_save_details(facts: &SaveSlotFacts) -> WorkSaveDetails {
    let draft = match facts.text {
        SaveStatus::Saved { version: 0 } => SaveRowView {
            tone: SaveRowTone::Unsaved,
            value: "Chưa tạo bản nháp".into(),
            sr_value: None,
            note: None,
            recovery: None,
        },
        SaveStatus::Saved { version } if !facts.text_pending_newer => SaveRowView {
            tone: SaveRowTone::Ok,
            value: format!("v{version} · Đã lưu"),
            sr_value: Some(format!("Đã lưu phiên bản {version} trên máy chủ.")),
            note: None,
            recovery: None,
        },
        SaveStatus::Saved { .. } => SaveRowView {
            tone: SaveRowTone::Unsaved,
            value: "Còn thay đổi mới".into(),
            sr_value: None,
            note: Some("Thay đổi chữ mới trên trang này chưa được lưu lên máy chủ.".into()),
            recovery: None,
        },
        SaveStatus::Saving if facts.text_pending_newer => SaveRowView {
            tone: SaveRowTone::Pending,
            value: "Đang lưu · Còn thay đổi mới".into(),
            sr_value: None,
            note: Some(text_detail(facts.text, facts.text_pending_newer)),
            recovery: None,
        },
        SaveStatus::Saving => SaveRowView {
            tone: SaveRowTone::Pending,
            value: "Đang lưu…".into(),
            sr_value: None,
            note: None,
            recovery: None,
        },
        SaveStatus::Unsaved => SaveRowView {
            tone: SaveRowTone::Unsaved,
            value: "Chưa lưu".into(),
            sr_value: None,
            note: None,
            recovery: None,
        },
        SaveStatus::Conflict { .. } => SaveRowView {
            tone: SaveRowTone::Warning,
            value: "Xung đột".into(),
            sr_value: None,
            note: Some(text_detail(facts.text, facts.text_pending_newer)),
            recovery: Some(RowRecoveryAction::TextConflict),
        },
        SaveStatus::Failed(failure) => {
            let tone = if crate::tag_state::uncertain(failure) {
                SaveRowTone::Warning
            } else {
                SaveRowTone::Error
            };
            let recovery = match failure {
                Failure::InvalidTitle => RowRecoveryAction::FixTitle,
                // The same text would be refused again until the picture is gone.
                Failure::ImageUnusable => RowRecoveryAction::ShowPicture,
                _ => RowRecoveryAction::RetryText,
            };
            SaveRowView {
                tone,
                value: failure_short_label(failure).into(),
                sr_value: None,
                note: Some(failure_detail(failure)),
                recovery: Some(recovery),
            }
        }
    };

    let mut draft = draft;
    if facts.unlinked_picture {
        draft.note = Some(match draft.note.take() {
            Some(note) => format!("{note} {UNLINKED_PICTURE}"),
            None => UNLINKED_PICTURE.into(),
        });
    }

    let pending_tags_note =
        "Đã chọn thẻ khác trong lúc chờ; lựa chọn mới nhất vẫn cần được lưu tiếp.";
    let tags = match (&facts.tags, facts.tags_read, facts.tags_pending_newer) {
        (Some(TagStatus::Saved { .. }), _, false) => SaveRowView {
            tone: SaveRowTone::Ok,
            value: "Đã lưu".into(),
            sr_value: None,
            note: None,
            recovery: None,
        },
        (Some(TagStatus::Saved { .. }), _, true) => SaveRowView {
            tone: SaveRowTone::Unsaved,
            value: "Còn thay đổi mới".into(),
            sr_value: None,
            note: Some(pending_tags_note.into()),
            recovery: None,
        },
        (Some(TagStatus::Unsaved), _, _) => SaveRowView {
            tone: SaveRowTone::Unsaved,
            value: "Chưa lưu".into(),
            sr_value: None,
            note: None,
            recovery: None,
        },
        (Some(TagStatus::Saving), _, true) => SaveRowView {
            tone: SaveRowTone::Pending,
            value: "Đang lưu · Còn thay đổi mới".into(),
            sr_value: None,
            note: Some(pending_tags_note.into()),
            recovery: None,
        },
        (Some(TagStatus::Saving), _, false) => SaveRowView {
            tone: SaveRowTone::Pending,
            value: "Đang lưu…".into(),
            sr_value: None,
            note: None,
            recovery: None,
        },
        (Some(TagStatus::Conflict { .. }), _, _) => SaveRowView {
            tone: SaveRowTone::Warning,
            value: "Xung đột".into(),
            sr_value: None,
            note: Some("Thẻ đã được lưu khác ở nơi khác; chưa ghi đè lựa chọn nào.".into()),
            recovery: Some(RowRecoveryAction::TagConflict),
        },
        (Some(TagStatus::Refused(refusal)), _, _) => SaveRowView {
            tone: SaveRowTone::Error,
            value: "Bị từ chối".into(),
            sr_value: None,
            note: Some(crate::ui::adapters::tag_refusal_text(refusal)),
            recovery: Some(RowRecoveryAction::TagRefused),
        },
        (Some(TagStatus::Failed(failure)), _, pending_newer) => {
            let uncertain = crate::tag_state::uncertain(*failure);
            let tone = if uncertain {
                SaveRowTone::Warning
            } else {
                SaveRowTone::Error
            };
            let value = failure_short_label(*failure);
            let base = format!(
                "{} Lựa chọn còn trên trang này.",
                tag_failure_reason(*failure)
            );
            let note = if pending_newer {
                format!("{base} {pending_tags_note}")
            } else {
                base
            };
            SaveRowView {
                tone,
                value: value.into(),
                sr_value: None,
                note: Some(note),
                recovery: Some(RowRecoveryAction::RetryTags),
            }
        }
        (None, TagLoad::Loading, _) => SaveRowView {
            tone: SaveRowTone::Pending,
            value: "Đang tải…".into(),
            sr_value: None,
            note: None,
            recovery: None,
        },
        (None, TagLoad::Ready, _) => SaveRowView {
            tone: SaveRowTone::Pending,
            value: "Chưa có thông tin".into(),
            sr_value: None,
            note: None,
            recovery: None,
        },
        (None, TagLoad::Failed(reason), _) => {
            let label = match reason {
                Failure::Network | Failure::Unexpected | Failure::InvalidTitle => "Lỗi tải thẻ",
                other => failure_short_label(other),
            };
            SaveRowView {
                tone: SaveRowTone::Error,
                value: label.into(),
                sr_value: None,
                note: Some(
                    "Không tải được thông tin thẻ từ máy chủ; kiểm tra mục Tùy chọn bài viết."
                        .into(),
                ),
                recovery: Some(RowRecoveryAction::TagLoad),
            }
        }
    };

    WorkSaveDetails { draft, tags }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorPanelTab {
    Options,
    Outline,
}

impl EditorPanelTab {
    #[cfg(feature = "browser")]
    const fn as_str(self) -> &'static str {
        match self {
            Self::Options => "options",
            Self::Outline => "outline",
        }
    }

    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    fn parse(value: &str) -> Self {
        match value {
            "outline" => Self::Outline,
            _ => Self::Options,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorViewport {
    Desktop,
    Tablet,
    Mobile,
}

impl EditorViewport {
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    fn from_width(width: f64) -> Self {
        if width >= 1024.0 {
            Self::Desktop
        } else if width >= 768.0 {
            Self::Tablet
        } else {
            Self::Mobile
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Tablet => "tablet",
            Self::Mobile => "mobile",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EditorLayoutState {
    panel_expanded: bool,
    panel_tab: EditorPanelTab,
    writing_focus: bool,
}

impl EditorLayoutState {
    fn desktop_default() -> Self {
        Self {
            panel_expanded: true,
            panel_tab: EditorPanelTab::Options,
            writing_focus: false,
        }
    }

    fn toggle_focus(&mut self) {
        self.writing_focus = !self.writing_focus;
    }

    fn toggle_panel(&mut self) {
        if self.writing_focus {
            self.writing_focus = false;
            self.panel_expanded = true;
        } else {
            self.panel_expanded = !self.panel_expanded;
        }
    }

    fn open_tab(&mut self, tab: EditorPanelTab) {
        self.writing_focus = false;
        self.panel_tab = tab;
        self.panel_expanded = true;
    }

    const fn effective_panel_state(self, viewport: EditorViewport) -> &'static str {
        if self.writing_focus {
            "hidden"
        } else if self.panel_expanded {
            "expanded"
        } else if matches!(viewport, EditorViewport::Mobile) {
            "hidden"
        } else {
            "rail"
        }
    }
}

#[component]
fn WorkActionsRow(
    part: &'static str,
    label: &'static str,
    is_draft: bool,
    row: Signal<SaveRowView>,
    on_recover: Callback<RowRecoveryAction>,
) -> impl IntoView {
    view! {
        <div
            class="vk-editor-work-actions__row"
            data-save-part=part
            data-tone=move || row.with(|r| r.tone.as_str())
        >
            <div class="vk-editor-work-actions__row-head">
                <span class="vk-editor-work-actions__row-label">
                    <span class="vk-editor-work-actions__row-icon" aria-hidden="true">
                        {move || {
                            let icon = if is_draft {
                                match row.with(|r| r.tone) {
                                    SaveRowTone::Ok => EditorIcon::CloudCheck,
                                    SaveRowTone::Warning | SaveRowTone::Error => EditorIcon::CloudAlert,
                                    SaveRowTone::Pending | SaveRowTone::Unsaved => EditorIcon::Cloud,
                                }
                            } else {
                                EditorIcon::Tag
                            };
                            render_editor_icon(icon)
                        }}
                    </span>
                    <span class="vk-editor-work-actions__label-text">{label}</span>
                </span>
                <span
                    id=is_draft.then_some("save-details-status")
                    class="vk-editor-work-actions__value"
                >
                    {move || row.with(|r| match &r.sr_value {
                        Some(sr) => view! {
                            <span aria-hidden="true">{r.value.clone()}</span>
                            <span class="vk-ui-visually-hidden">{sr.clone()}</span>
                        }.into_any(),
                        None => view! { <span>{r.value.clone()}</span> }.into_any(),
                    })}
                </span>
            </div>
            {move || row.with(|r| r.note.clone()).map(|note| view! {
                <p class="vk-editor-work-actions__note">{note}</p>
            })}
            {move || row.with(|r| r.recovery).map(|action| view! {
                <div class="vk-editor-work-actions__recover-wrap">
                    <Button
                        id=action.id().to_owned()
                        variant=ButtonVariant::Tonal
                        on_press=move |_| on_recover.run(action)
                    >
                        {action.label()}
                    </Button>
                </div>
            })}
        </div>
    }
}

#[component]
fn WorkActionsBody(
    details: Signal<WorkSaveDetails>,
    can_delete: Signal<bool>,
    is_mac: Signal<bool>,
    show_shortcuts: bool,
    on_recover: Callback<RowRecoveryAction>,
    on_delete_press: Callback<()>,
) -> impl IntoView {
    let draft_row = Signal::derive(move || details.with(|d| d.draft.clone()));
    let tags_row = Signal::derive(move || details.with(|d| d.tags.clone()));
    let mod_key = move || if is_mac.get() { "⌘" } else { "Ctrl" };
    view! {
        <div id="editor-save-details" class="vk-editor-work-actions__rows">
            <WorkActionsRow part="draft" label="Bản nháp" is_draft=true row=draft_row on_recover />
            <WorkActionsRow part="tags" label="Thẻ" is_draft=false row=tags_row on_recover />
        </div>
        {show_shortcuts.then(|| view! {
            <details id="editor-shortcuts-details" class="vk-editor-work-actions__shortcuts-disclosure">
                <summary class="vk-editor-work-actions__shortcuts-toggle">
                    <span class="vk-editor-work-actions__shortcuts-title">
                        <span class="vk-editor-work-actions__row-icon" aria-hidden="true">
                            {render_editor_icon(EditorIcon::Keyboard)}
                        </span>
                        <span>"Phím tắt"</span>
                    </span>
                    <span class="vk-editor-work-actions__chevron" aria-hidden="true">
                        <Icon name=IconName::ExpandMore size=IconSize::Small />
                    </span>
                </summary>
                <dl class="vk-editor-work-actions__shortcuts-list">
                    <div class="vk-editor-work-actions__shortcut-item">
                        <dt>"Lưu nháp"</dt>
                        <dd><kbd>{move || format!("{} + S", mod_key())}</kbd></dd>
                    </div>
                    <div class="vk-editor-work-actions__shortcut-item">
                        <dt>"Ẩn hoặc hiện bảng bên"</dt>
                        <dd><kbd>{move || format!("{} + \\", mod_key())}</kbd></dd>
                    </div>
                    <div class="vk-editor-work-actions__shortcut-item">
                        <dt>"Thoát chế độ tập trung"</dt>
                        <dd><kbd>"Esc"</kbd></dd>
                    </div>
                </dl>
            </details>
        })}
        <Show when=move || can_delete.get()>
            <div class="vk-editor-work-actions__danger">
                <Button
                    variant=ButtonVariant::DangerText
                    leading=IconName::DeleteOutline
                    id="editor-delete-work"
                    has_popup="dialog"
                    on_press=move |_| on_delete_press.run(())
                >
                    "Xóa bài viết"
                </Button>
            </div>
        </Show>
    }
}

#[component]
fn WorkActions(
    details: Signal<WorkSaveDetails>,
    can_delete: Signal<bool>,
    is_mac: Signal<bool>,
    is_mobile: Signal<bool>,
    #[prop(into)] on_recover: Callback<RowRecoveryAction>,
    #[prop(into)] on_delete: Callback<()>,
) -> impl IntoView {
    let sheet_open = RwSignal::new(false);
    let popover_open = RwSignal::new(false);

    #[cfg(feature = "browser")]
    {
        Effect::new(move |previous: Option<bool>| {
            let mobile = is_mobile.get();
            match (previous, mobile) {
                (Some(false), true) => {
                    let was_open = popover_open.get_untracked();
                    popover_open.set(false);
                    if was_open {
                        sheet_open.set(true);
                    }
                }
                (Some(true), false) => {
                    let was_open = sheet_open.get_untracked();
                    if was_open {
                        close_editor_dialog(WORK_ACTIONS_PANEL);
                        sheet_open.set(false);
                        request_animation_frame(move || {
                            if !is_mobile.get_untracked() && open_editor_popover(WORK_ACTIONS_PANEL)
                            {
                                popover_open.set(true);
                            }
                        });
                    }
                }
                _ => {}
            }
            mobile
        });

        if let Some(navigation) = use_context::<NavigationGuard>() {
            let registration = navigation.set_overlay(move |_| {
                if sheet_open.try_get_untracked() == Some(true) {
                    sheet_open.set(false);
                    true
                } else {
                    popover_open.try_set(false);
                    close_editor_popover(WORK_ACTIONS_PANEL)
                }
            });
            on_cleanup(move || navigation.clear_overlay(registration));
        }
    }

    let close_active = move || {
        if is_mobile.get_untracked() {
            #[cfg(feature = "browser")]
            close_editor_dialog(WORK_ACTIONS_PANEL);
            sheet_open.set(false);
        } else {
            popover_open.set(false);
            #[cfg(feature = "browser")]
            {
                close_editor_popover(WORK_ACTIONS_PANEL);
            }
        }
    };

    let handle_recover = Callback::new(move |action: RowRecoveryAction| {
        close_active();
        on_recover.run(action);
    });

    let handle_delete = Callback::new(move |()| {
        close_active();
        #[cfg(feature = "browser")]
        focus_element_by_id(WORK_ACTIONS_TRIGGER);
        on_delete.run(());
    });

    view! {
        <Show
            when=move || is_mobile.get()
            fallback=move || view! {
                <IconButton
                    id=Signal::stored(WORK_ACTIONS_TRIGGER.to_owned())
                    icon=IconName::MoreVert
                    surface=ActionSurface::Tonal
                    popover_target=WORK_ACTIONS_PANEL
                    label=Signal::stored("Tùy chọn bài viết".to_owned())
                />
                <div
                    id=WORK_ACTIONS_PANEL
                    class="vk-editor-work-actions"
                    {..custom_attribute("popover", "auto")}
                    role="group"
                    aria-label="Thông tin bài viết"
                    on:toggle=move |event| {
                        #[cfg(feature = "browser")]
                        {
                            let open = js_sys::Reflect::get(&event, &"newState".into())
                                .ok()
                                .and_then(|value| value.as_string())
                                .as_deref()
                                == Some("open");
                            popover_open.set(open);
                        }
                        #[cfg(not(feature = "browser"))]
                        let _ = event;
                    }
                >
                    <WorkActionsBody
                        details
                        can_delete
                        is_mac
                        show_shortcuts=true
                        on_recover=handle_recover
                        on_delete_press=handle_delete
                    />
                </div>
            }
        >
            <IconButton
                id=Signal::stored(WORK_ACTIONS_TRIGGER.to_owned())
                icon=IconName::MoreVert
                surface=ActionSurface::Tonal
                dialog_popup=Signal::stored(true)
                expanded=Signal::derive(move || sheet_open.get())
                controls=WORK_ACTIONS_PANEL.to_owned()
                label=Signal::stored("Tùy chọn bài viết".to_owned())
                on_press=move |_| sheet_open.set(true)
            />
            <Dialog
                id=WORK_ACTIONS_PANEL
                open=sheet_open
                title="Thông tin bài viết"
                kind=DialogKind::Sheet
                focus_title=true
                dismiss=DismissPolicy::EscapeAndOutside
                on_dismiss=move |_| sheet_open.set(false)
                header_action=move || view! {
                    <IconButton
                        id="editor-work-actions-close"
                        label="Đóng thông tin bài viết"
                        icon=IconName::Close
                        surface=ActionSurface::Tonal
                        on_press=move |_| sheet_open.set(false)
                    />
                }
            >
                <WorkActionsBody
                    details
                    can_delete
                    is_mac
                    show_shortcuts=false
                    on_recover=handle_recover
                    on_delete_press=handle_delete
                />
            </Dialog>
        </Show>
    }
}

#[cfg(feature = "browser")]
pub(super) fn close_editor_popover(id: &str) -> bool {
    use wasm_bindgen::JsCast;
    document()
        .get_element_by_id(id)
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        .filter(|panel| panel.matches(":popover-open").unwrap_or(false))
        .is_some_and(|panel| panel.hide_popover().is_ok())
}

#[cfg(feature = "browser")]
fn open_editor_popover(id: &str) -> bool {
    use wasm_bindgen::JsCast;
    document()
        .get_element_by_id(id)
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        .filter(|panel| panel.is_connected() && !panel.matches(":popover-open").unwrap_or(false))
        .is_some_and(|panel| panel.show_popover().is_ok())
}

#[cfg(feature = "browser")]
fn close_editor_dialog(id: &str) {
    use wasm_bindgen::JsCast;
    if let Some(dialog) = document()
        .get_element_by_id(id)
        .and_then(|element| element.dyn_into::<web_sys::HtmlDialogElement>().ok())
        && dialog.open()
    {
        dialog.close();
    }
}

/// The field that last held focus, so "Ở lại" returns the author to where they were writing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Body,
    Tags,
}

#[component]
fn Editor(draft: Draft) -> impl IntoView {
    let work_id = StoredValue::new(draft.work_id.clone());
    let confirmed = StoredValue::new(draft.document.source.clone());
    let pictures = StoredPicture::linked(&draft.work_id, &draft.images);
    let body = BodySource::new(draft.document.source, pictures);
    let session = RwSignal::new(DraftSession::loaded(draft.version));
    let persisted = Memo::new(move |_| session.with(|s| s.text.acknowledged_version() > 0));
    let tag_load = RwSignal::new(if draft.version == 0 {
        TagLoad::Ready
    } else {
        TagLoad::Loading
    });
    let empty_edit =
        Memo::new(move |_| session.with(|s| s.text.is_empty() && s.text.has_unsaved_text()));
    let empty_hint = RwSignal::new(false);
    // A press on “Lưu” with nothing left to send answers “Đã lưu” for a moment.
    let saved_hint = RwSignal::new(false);
    #[cfg(feature = "browser")]
    let saved_hint_timer: StoredValue<Option<TimeoutHandle>, LocalStorage> =
        StoredValue::new_local(None);
    let end_saved_hint = move || {
        saved_hint.try_set(false);
        #[cfg(feature = "browser")]
        if let Some(Some(timer)) = saved_hint_timer.try_update_value(Option::take) {
            timer.clear();
        }
    };
    #[cfg(feature = "browser")]
    on_cleanup(end_saved_hint);
    let confirm_saved = move || {
        end_saved_hint();
        saved_hint.set(true);
        #[cfg(feature = "browser")]
        {
            let timer = set_timeout_with_handle(
                move || {
                    saved_hint.try_set(false);
                },
                SAVED_HINT,
            );
            saved_hint_timer.set_value(timer.ok());
        }
    };
    let observe_body = move |s: &mut DraftSession| {
        let source = body.snapshot();
        s.observe_pictures(&source);
        confirmed.with_value(|saved| s.text.observe_source(&source, saved));
    };
    #[cfg(feature = "browser")]
    let unconfirmed = StoredValue::new(None::<crate::contract::DocumentDto>);
    #[cfg(feature = "browser")]
    let canonicalize = {
        let navigate = leptos_router::hooks::use_navigate();
        Callback::new(move |id: String| {
            navigate(
                &crate::routes::desk_draft_href(&id),
                leptos_router::NavigateOptions {
                    replace: true,
                    scroll: false,
                    ..Default::default()
                },
            )
        })
    };
    let leave = RwSignal::new(LeaveGuard::<DraftTicket>::default());
    let labels = RwSignal::new(crate::ui::adapters::TagLabels::default());
    let navigation = use_context::<NavigationGuard>();
    let desk_return = DeskReturn::current();
    let author_session = crate::account::Session::current();
    let deletion = WorkDeletion::new(author_session, WORK_ACTIONS_TRIGGER);
    let on_deleted = Callback::new(move |_: String| {
        // The author already confirmed deletion, including any unsaved editor text.
        if let Some(navigation) = navigation {
            navigation.go(&desk_return.href());
            super::focus_recovery("desk-title");
        }
    });
    let composing = RwSignal::new(false);
    #[cfg(feature = "browser")]
    let tab = crate::account::Session::current();
    #[cfg(feature = "browser")]
    let edit_scope = StoredValue::new((None::<String>, false));
    let leave_open = RwSignal::new(false);
    let mark_edit = move || {
        // An author who resumes editing while a silent departure is waiting
        // keeps the editor. The outstanding acknowledgement still settles.
        if !leave_open.get_untracked() && leave.with_untracked(|g| g.pending().is_some()) {
            leave.update(LeaveGuard::stay);
        }
        empty_hint.set(false);
        end_saved_hint();
        #[cfg(feature = "browser")]
        edit_scope.set_value((
            tab.profile_scope.get_untracked(),
            tab.standing
                .with_untracked(|s| *s == crate::session::Standing::Unknown),
        ));
    };
    let edited = move || {
        mark_edit();
        session.update(|s| {
            s.text.edited();
            if !composing.get_untracked() {
                observe_body(s);
            }
        });
    };
    let last_field = StoredValue::new(Field::Body);
    let page_scroll = StoredValue::new(0.0_f64);
    let conflict_open = RwSignal::new(false);
    // Pictures stay in the browser until the App confirmed version 1 for the signed-in author. They
    // are never an edit by themselves, so pasting one into an empty draft creates nothing.
    let image_gate = Memo::new(move |_| {
        use crate::image_upload::Gate;
        let (empty, saved) = session.with(|s| (s.text.is_empty(), s.text.acknowledged_version()));
        let (author, scope) = (
            author_session.principal.get(),
            author_session.profile_scope.get(),
        );
        match (empty, saved, author.zip(scope)) {
            (true, _, _) => Gate::NeedsText,
            (false, 0, _) => Gate::NeedsDraft,
            (false, _, None) => Gate::NeedsSession,
            (false, _, Some((author, scope))) => Gate::Open { author, scope },
        }
    });
    let images = crate::api::work_images_enabled()
        .then(|| DraftImages::new(body, session, work_id, image_gate));
    // Layout state: keeps the draft and its controls mounted across panel/focus transitions.
    let layout = RwSignal::new(EditorLayoutState::desktop_default());
    let viewport_tier = RwSignal::new(EditorViewport::Desktop);
    let is_compact_overlay = RwSignal::new(false);
    let drawer = NodeRef::<html::Dialog>::new();
    #[cfg(feature = "browser")]
    Effect::new(move |_| {
        let Some(panel) = drawer.get() else { return };
        let visible = layout.with(|l| l.panel_expanded && !l.writing_focus);
        let modal = viewport_tier.get() != EditorViewport::Desktop;
        if panel.open() && (!visible || panel.matches(":modal").unwrap_or(false) != modal) {
            panel.close();
        }
        if visible && !panel.open() {
            if modal {
                let _ = panel.show_modal();
                focus_element_by_id(
                    if layout.with_untracked(|l| l.panel_tab == EditorPanelTab::Outline) {
                        "editor-tab-outline"
                    } else {
                        "editor-tab-options"
                    },
                );
            } else {
                // Docked content must never take focus from a newly mounted editor.
                panel.set_open(true);
            }
        }
    });
    // On a phone the options are a sheet. Keep it, and the field being typed in, above the
    // on-screen keyboard (#1435).
    #[cfg(feature = "browser")]
    keep_sheet_above_keyboard(
        drawer,
        Signal::derive(move || {
            viewport_tier.get() != EditorViewport::Desktop
                && layout.with(|l| l.panel_expanded && !l.writing_focus)
        }),
    );
    let writing_focus = Signal::derive(move || layout.with(|l| l.writing_focus));
    let panel_expanded = Signal::derive(move || layout.with(|l| l.panel_expanded));
    let panel_tab = Signal::derive(move || layout.with(|l| l.panel_tab));
    let issues = RwSignal::new(SubmissionIssues::default());
    let validate = Callback::new(move |()| {
        let source = body.snapshot();
        check_submission(
            &vink_markdown_text::leading_h1_projection(&source),
            SubmissionBody::Markdown(&source),
        )
    });
    let show_issues = Callback::new(move |missing: SubmissionIssues| {
        issues.set(missing);
        #[cfg(feature = "browser")]
        if !missing.is_empty() {
            if viewport_tier.get_untracked() != EditorViewport::Desktop
                && let Some(panel) = drawer.get_untracked()
            {
                panel.close();
                layout.update(|l| l.panel_expanded = false);
            }
            body.focus();
            if let Some(label) = document().get_element_by_id(BODY_LABEL_ID) {
                label.scroll_into_view_with_bool(true);
            }
        }
    });
    // The submit panel only offers the way there; nothing moves until the author asks.
    let on_show_pictures = Callback::new(move |()| {
        #[cfg(feature = "browser")]
        if viewport_tier.get_untracked() != EditorViewport::Desktop
            && let Some(panel) = drawer.get_untracked()
        {
            panel.close();
            layout.update(|l| l.panel_expanded = false);
        }
        body.reveal_image();
    });
    // Only revisit reported fields, after a pause. Ordinary typing never parses a whole
    // manuscript for publication and correcting a field never starts a submission.
    #[cfg(feature = "browser")]
    Effect::new(move |_| {
        let missing = issues.get();
        if missing.is_empty() {
            return;
        }
        let _edit = session.with(|s| s.text.edits());
        let timer = set_timeout_with_handle(
            move || {
                if body.is_composing() {
                    return;
                }
                let current = validate.run(());
                let remaining = SubmissionIssues {
                    title_missing: missing.title_missing && current.title_missing,
                    body_missing: missing.body_missing && current.body_missing,
                };
                if remaining != missing {
                    issues.set(remaining);
                }
            },
            std::time::Duration::from_millis(240),
        );
        if let Ok(timer) = timer {
            on_cleanup(move || timer.clear());
        }
    });
    let remember_panel_choice = move |expanded: bool, tab: EditorPanelTab| {
        #[cfg(feature = "browser")]
        {
            let principal = author_session.appearance_principal.get_untracked();
            if viewport_tier.get_untracked() == EditorViewport::Desktop {
                crate::appearance::editor_options::remember_session_collapsed(
                    principal.as_deref(),
                    !expanded,
                );
                if let Some(ref p) = principal {
                    crate::appearance::editor_options::remember(p, !expanded);
                }
            }
            crate::appearance::editor_options::remember_session_tab(
                principal.as_deref(),
                tab.as_str(),
            );
        }
        #[cfg(not(feature = "browser"))]
        let _ = (expanded, tab);
    };
    #[cfg(feature = "browser")]
    {
        let sync_viewport = move || {
            let width = window()
                .inner_width()
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(1280.0);
            let next = EditorViewport::from_width(width);
            let compact = width < 760.0;
            if is_compact_overlay.get_untracked() != compact {
                is_compact_overlay.set(compact);
            }
            let prev = viewport_tier.get_untracked();
            if next != prev {
                let restore = document().active_element().is_some_and(|element| {
                    element
                        .closest("#work-options, #editor-mobile-panel-toggle")
                        .ok()
                        .flatten()
                        .is_some()
                });
                viewport_tier.set(next);
                let principal = author_session.appearance_principal.get_untracked();
                let restored_expanded = match next {
                    EditorViewport::Desktop => {
                        !crate::appearance::editor_options::session_collapsed(principal.as_deref())
                            .unwrap_or_else(|| {
                                principal
                                    .as_deref()
                                    .is_some_and(crate::appearance::editor_options::collapsed)
                            })
                    }
                    EditorViewport::Tablet | EditorViewport::Mobile => false,
                };
                layout.update(|l| l.panel_expanded = restored_expanded);
                if restore {
                    let target = match next {
                        EditorViewport::Mobile => "editor-mobile-panel-toggle",
                        EditorViewport::Desktop if restored_expanded => "work-options-toggle",
                        _ => "editor-rail-expand",
                    };
                    request_animation_frame(move || focus_element_by_id(target));
                }
            }
        };
        Effect::new(move |_| {
            let principal = author_session.appearance_principal.get();
            let width = window()
                .inner_width()
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(1280.0);
            let tier = EditorViewport::from_width(width);
            viewport_tier.set(tier);
            is_compact_overlay.set(width < 760.0);
            let tab = crate::appearance::editor_options::session_tab(principal.as_deref())
                .map(EditorPanelTab::parse)
                .unwrap_or(EditorPanelTab::Options);
            let expanded = match tier {
                EditorViewport::Desktop => {
                    !crate::appearance::editor_options::session_collapsed(principal.as_deref())
                        .unwrap_or_else(|| {
                            principal
                                .as_deref()
                                .is_some_and(crate::appearance::editor_options::collapsed)
                        })
                }
                EditorViewport::Tablet | EditorViewport::Mobile => false,
            };
            layout.update(|l| {
                l.panel_tab = tab;
                l.panel_expanded = expanded;
            });
        });
        let resize_listener = window_event_listener(leptos::ev::resize, move |_| sync_viewport());
        on_cleanup(move || resize_listener.remove());
    }
    let heading_menu_open = RwSignal::new(false);
    let former_title = RwSignal::new(None::<(u64, String)>);
    // Normal autosave stays quiet (#593 AC-12). An edit the timer will send hides the
    // readout for a grace period; a send the timer started shows progress only once slow.
    let quiet_wait = RwSignal::new(false);
    let quiet_autosave = RwSignal::new(false);
    #[cfg(feature = "browser")]
    let quiet_send_timer: StoredValue<Option<TimeoutHandle>, LocalStorage> =
        StoredValue::new_local(None);
    let end_quiet_autosave = move || {
        quiet_autosave.try_set(false);
        #[cfg(feature = "browser")]
        if let Some(Some(timer)) = quiet_send_timer.try_update_value(Option::take) {
            timer.clear();
        }
    };
    #[cfg(feature = "browser")]
    on_cleanup(end_quiet_autosave);

    // Leaves once every save the pending intent waits for has settled with nothing unconfirmed.
    let settle_leave = move || {
        let destination = leave
            .try_update(|g| session.with_untracked(|s| g.save_settled(s)))
            .flatten();
        if let Some(destination) = destination {
            leave_open.set(false);
            restore_scroll(page_scroll);
            if let Some(navigation) = navigation {
                navigation.go(&destination);
            }
        }
    };
    // A text or tag ACK has settled the session: hand focus on from a vanished Save, and only
    // then let a pending leave go. Success itself is silent (#593 AC-12).
    #[cfg(feature = "browser")]
    let after_ack = move |was_save_focused: bool| {
        sync_save_slot_focus(was_save_focused, session, tag_load);
        settle_leave();
    };
    let send_tags = move |ticket: TagTicket| {
        let Some((request, readback)) = session.with_untracked(|s| {
            let tags = s.tags.as_ref()?;
            let selection = tags.submitted(ticket)?;
            Some((
                crate::contract::SaveDraftTagsRequest {
                    expected_version: ticket.expected_version,
                    form: selection.form.clone(),
                    themes: selection.themes.clone(),
                },
                tags.needs_readback(),
            ))
        }) else {
            return;
        };
        #[cfg(feature = "browser")]
        {
            let id = work_id.get_value();
            let scope = tab.profile_scope.get_untracked();
            leptos::task::spawn_local(async move {
                use crate::tag_state::{Selection, TagRejection};
                let current = || {
                    scope.is_some() && tab.profile_scope.try_get_untracked() == Some(scope.clone())
                };
                let live = || {
                    leave.try_with_untracked(LeaveGuard::released) == Some(false)
                        && session.try_with_untracked(|s| s.in_flight().tags) == Some(Some(ticket))
                };
                if !live() {
                    return;
                }
                if readback && current() {
                    let result = crate::api::load_draft_tags(&id).await;
                    if !live() {
                        return;
                    }
                    let focused = active_element_id_is("save");
                    let write = session.try_update(|s| {
                        let Some(tags) = s.tags.as_mut() else {
                            return false;
                        };
                        let reason = match result {
                            _ if !current() => Failure::Unauthenticated,
                            Ok(stored) if stored.work_id == id => {
                                labels.update(|l| {
                                    l.learn(stored.form.iter().chain(stored.themes.iter()))
                                });
                                return tags.reconcile(
                                    ticket,
                                    stored.version,
                                    crate::ui::adapters::tag_selection(&stored),
                                );
                            }
                            Ok(_) => Failure::Unexpected,
                            Err(error) => failure(&error),
                        };
                        tags.read_failed(ticket, reason);
                        false
                    });
                    if write != Some(true) {
                        after_ack(focused);
                        return;
                    }
                }
                let outcome = if current() {
                    crate::api::save_draft_tags(&id, &request).await
                } else {
                    Err(ApiError::Unauthenticated)
                };
                if !live() {
                    return;
                }
                let outcome = if current() {
                    outcome
                } else {
                    Err(ApiError::Unauthenticated)
                };
                let was_save_focused = active_element_id_is("save");
                let applied = session.try_update(|s| {
                    let Some(tags) = s.tags.as_mut() else {
                        return;
                    };
                    match outcome {
                        Ok(saved)
                            if saved.work_id == id
                                && ticket.expected_version.checked_add(1)
                                    == Some(saved.version)
                                && saved.form == request.form
                                && saved.themes == request.themes =>
                        {
                            tags.save_succeeded(
                                ticket,
                                saved.version,
                                Selection::new(saved.form, saved.themes),
                            )
                        }
                        Ok(_) => {
                            tags.save_rejected(ticket, TagRejection::Failed(Failure::Unexpected))
                        }
                        Err(ApiError::TagConflict {
                            current_version,
                            stored,
                        }) => tags.save_rejected(
                            ticket,
                            TagRejection::Conflict {
                                current_version,
                                stored: Selection::new(stored.form, stored.themes),
                            },
                        ),
                        Err(ApiError::TagRefused(refusal)) => {
                            tags.save_rejected(ticket, TagRejection::Refused(refusal))
                        }
                        Err(error) => {
                            tags.save_rejected(ticket, TagRejection::Failed(failure(&error)))
                        }
                    }
                });
                if applied.is_some() {
                    after_ack(was_save_focused);
                }
            });
        }
        #[cfg(not(feature = "browser"))]
        let _ = (request, readback, settle_leave);
    };
    // Sends the text as it is now. The ticket was taken in the same turn, so it covers exactly
    // this text. The outcome settles the session first; only then may the leave intent go.
    let send_text = move |ticket: SaveTicket, reconcile: bool, auto: bool| {
        let request = save_request(ticket.expected_version, &body.snapshot());
        if !vink_markdown_text::name::has_draft_text(&request.document.source) {
            session.update(|s| {
                s.text.skip_empty(ticket);
                observe_body(s);
            });
            end_quiet_autosave();
            settle_leave();
            return;
        }
        #[cfg(feature = "browser")]
        {
            let sent = request.document.clone();
            let id = work_id.get_value();
            let scope = tab.profile_scope.get_untracked();
            leptos::task::spawn_local(async move {
                use crate::desk_state::SaveRejection;
                let live = || {
                    session.try_with_untracked(|s| s.text.in_flight()) == Some(Some(ticket))
                        && leave.try_with_untracked(LeaveGuard::released) == Some(false)
                };
                let same_scope = || {
                    scope.is_some() && tab.profile_scope.try_get_untracked() == Some(scope.clone())
                };
                if !live() {
                    return;
                }
                // A failed GET must never turn the newer unsent buffer into evidence
                // of a prior write. Remember only documents actually dispatched.
                let mut put_started = false;
                let outcome = async {
                    if !same_scope() {
                        return Err(ApiError::Unauthenticated);
                    }
                    let mut request = request;
                    let creating = ticket.expected_version == 0;
                    let previous = unconfirmed.get_value();
                    let mut recovered = None;
                    if (reconcile && !creating) || previous.is_some() {
                        let result = crate::api::load_draft(id.clone()).await;
                        if !live() || !same_scope() {
                            return Err(ApiError::Unauthenticated);
                        }
                        match result {
                            Ok(stored) if stored.work_id != id => {
                                return Err(ApiError::Unexpected { status: 200 });
                            }
                            Ok(stored)
                                if !creating && stored.version == ticket.expected_version =>
                            {
                                // The original version is still current. The conditional PUT is safe.
                            }
                            Ok(stored)
                                if ticket.expected_version.checked_add(1)
                                    == Some(stored.version)
                                    && previous.as_ref() == Some(&stored.document) =>
                            {
                                recovered = Some(stored)
                            }
                            Ok(stored) => {
                                return Err(ApiError::VersionConflict {
                                    current_version: stored.version,
                                });
                            }
                            Err(ApiError::NotFound) if creating => (),
                            Err(error) => return Err(error),
                        }
                    }
                    if creating && recovered.is_none() {
                        let author = tab
                            .principal
                            .get_untracked()
                            .ok_or(ApiError::Unauthenticated)?;
                        let first = previous.unwrap_or_else(|| request.document.clone());
                        unconfirmed.set_value(Some(first.clone()));
                        let saved =
                            crate::api::create_draft(id.clone(), author, first.clone()).await?;
                        if !live() || !same_scope() {
                            return Err(ApiError::Unauthenticated);
                        }
                        if saved.work_id != id || saved.version != 1 || saved.document != first {
                            return Err(ApiError::Unexpected { status: 201 });
                        }
                        recovered = Some(saved);
                    }
                    if let Some(saved) = recovered {
                        if creating {
                            canonicalize.run(id.clone());
                        }
                        if saved.document == request.document {
                            return Ok(crate::contract::SavedDraft {
                                work_id: id.clone(),
                                version: saved.version,
                                updated_at: saved.updated_at,
                                image_ids: saved
                                    .images
                                    .into_iter()
                                    .map(|image| image.asset_id)
                                    .collect(),
                            });
                        }
                        confirmed.set_value(saved.document.source);
                        session.update(|s| s.text.confirmed_before_retry(ticket, saved.version));
                        request.expected_version = saved.version;
                    }
                    let expected = request.expected_version;
                    put_started = true;
                    let saved = crate::api::save_draft(id.clone(), request).await?;
                    if saved.work_id != id || expected.checked_add(1) != Some(saved.version) {
                        return Err(ApiError::Unexpected { status: 200 });
                    }
                    Ok(saved)
                }
                .await;
                if !live() {
                    return;
                }
                let outcome = if same_scope() {
                    outcome
                } else {
                    Err(ApiError::Unauthenticated)
                };
                if !matches!(&outcome, Err(error) if crate::tag_state::uncertain(failure(error))) {
                    unconfirmed.set_value(None);
                }
                let was_save_focused = active_element_id_is("save");
                let refused = match &outcome {
                    Err(ApiError::ImagesUnusable { asset_ids }) if asset_ids.is_empty() => {
                        confirmed.with_value(|saved| malformed_additions(&sent.source, saved))
                    }
                    Err(ApiError::ImagesUnusable { asset_ids }) => asset_ids.clone(),
                    _ => Vec::new(),
                };
                let created = ticket.expected_version == 0 && outcome.is_ok();
                let applied = session.try_update(|s| match outcome {
                    Ok(saved) if s.text.in_flight() == Some(ticket) => {
                        let newer = s.text.has_pending_newer_edits();
                        s.text.save_succeeded(ticket, saved.version);
                        s.pictures.acknowledged(&saved.image_ids);
                        confirmed.set_value(sent.source);
                        if newer && !composing.get_untracked() {
                            observe_body(s);
                        }
                    }
                    Ok(_) => (),
                    Err(ApiError::VersionConflict { current_version }) => s
                        .text
                        .save_rejected(ticket, SaveRejection::Conflict { current_version }),
                    Err(ApiError::Invalid { field }) if field.as_deref() == Some("title") => s
                        .text
                        .save_rejected(ticket, SaveRejection::Failed(Failure::InvalidTitle)),
                    Err(ApiError::ImagesUnusable { .. }) if refused.is_empty() => s
                        .text
                        .save_rejected(ticket, SaveRejection::Failed(Failure::Invalid)),
                    Err(error) => {
                        let reason = failure(&error);
                        if put_started && crate::tag_state::uncertain(reason) {
                            unconfirmed.set_value(Some(sent));
                        }
                        s.pictures.refused(&refused);
                        s.text.save_rejected(ticket, SaveRejection::Failed(reason));
                        // It may have left the text while the request was in flight.
                        if !refused.is_empty() && !composing.get_untracked() {
                            observe_body(s);
                        }
                    }
                });
                if applied.is_some() {
                    if created
                        && (!auto || leave.with_untracked(|g| g.pending().is_some()))
                        && same_scope()
                        && leave.try_with_untracked(LeaveGuard::released) == Some(false)
                        && let Some(tags) = session.try_update(DraftSession::start_tags).flatten()
                    {
                        send_tags(tags);
                    }
                    if !refused.is_empty() {
                        body.refuse_images(&refused);
                    }
                    after_ack(was_save_focused);
                }
            });
        }
        #[cfg(not(feature = "browser"))]
        let _ = (request, work_id, reconcile, auto, settle_leave);
    };
    // After a manual create, flush the dependent selection immediately. For
    // autosave the shared idle deadline also governs edits made during POST.
    let send = move |ticket: DraftTicket, reconcile: bool, auto: bool| {
        if let Some(text) = ticket.text {
            send_text(text, reconcile, auto);
        }
        if let Some(tags) = ticket.tags {
            send_tags(tags);
        }
    };
    // After a failed attempt the server may hold the write: the next send reads back first.
    let reconcile_after_failure =
        move || session.with_untracked(|s| matches!(s.text.status(), SaveStatus::Failed(_)));
    let save = move || {
        end_quiet_autosave();
        let reconcile = reconcile_after_failure();
        if let Some(ticket) = session.try_update(DraftSession::begin_save) {
            send(ticket, reconcile, false);
        }
    };
    let save_manual = move || {
        if composing.get_untracked() || body.is_composing() {
            return;
        }
        if session.with_untracked(|s| {
            s.text.acknowledged_version() == 0 && s.text.is_empty() && !s.text.has_unsaved_text()
        }) {
            empty_hint.set(true);
            return;
        }
        end_quiet_autosave();
        let reconcile = reconcile_after_failure();
        if let Some(ticket) = session
            .try_update(DraftSession::begin_manual_save)
            .flatten()
        {
            send(ticket, reconcile, false);
        } else if session.with_untracked(|s| {
            matches!(s.text.status(), SaveStatus::Saved { version } if version > 0)
                && matches!(s.tag_status(), Some(TagStatus::Saved { .. }))
        }) {
            confirm_saved();
        }
    };
    #[cfg(feature = "browser")]
    {
        let params = use_params_map();
        // A send the timer started stays quiet until slow. Focus on Save means the author is
        // acting on it, so its pending state stays visible.
        let quiet_send = move || {
            end_quiet_autosave();
            if active_element_id_is("save") {
                return;
            }
            quiet_autosave.set(true);
            let timer = set_timeout_with_handle(
                move || {
                    quiet_autosave.try_set(false);
                },
                QUIET_AUTOSAVE_SLOW,
            );
            quiet_send_timer.set_value(timer.ok());
        };
        let waiting_edit = Memo::new(move |_| session.with(DraftSession::autosave_key));
        let candidate = Memo::new(move |_| {
            let edit = waiting_edit.get()?;
            let scope = tab.profile_scope.get()?;
            let route = params.read().get("id");
            let same_draft = route.as_deref() == Some(&work_id.get_value())
                || (route.as_deref() == Some("new") && draft.version == 0);
            // An edit may precede the first session answer. Re-read under the
            // confirmed account, never under another scope or after disposal.
            let (typed_as, needs_readback) = edit_scope.get_value();
            (same_draft
                && (needs_readback || typed_as.as_ref() == Some(&scope))
                && !composing.get()
                && leave.with(|g| g.pending().is_none() && !g.released())
                && body.state.get() == BodyState::Ready)
                .then_some((edit, scope, needs_readback))
        });
        // Expiry remains valid while an earlier request finishes. A reply
        // unlocks its lane but cannot move the deadline or queue a duplicate.
        let due = RwSignal::new(None);
        Effect::new(move |_| {
            due.set(None);
            let Some(key) = candidate.get() else { return };
            if let Ok(timer) = set_timeout_with_handle(
                move || {
                    due.try_set(Some(key));
                },
                std::time::Duration::from_secs(3),
            ) {
                on_cleanup(move || timer.clear());
            }
        });

        let retry = retry_permit(session);
        Effect::new(move |_| {
            let Some(key) = due.get() else { return };
            if candidate.get().as_ref() != Some(&key) || body.is_composing() {
                return;
            }
            let permit = retry.get();
            if session.with(|s| s.autosave_parts(permit)) == (false, false) {
                return;
            }
            let reconcile = key.2 || reconcile_after_failure();
            if let Some(ticket) = session.try_update(|s| s.begin_autosave(permit)) {
                if permit {
                    retry.set(false);
                }
                quiet_send();
                send(ticket, reconcile, true);
            }
        });
        // Each edit the timer will send restarts the grace. If the timer cannot send (open
        // composition, leave dialog, unconfirmed account), “Chưa lưu” appears once it ends.
        Effect::new(move |_| {
            // The author may edit during a slow request. Its progress clock
            // must not end the grace period for that newer edit.
            let waiting = waiting_edit.get().is_some();
            quiet_wait.set(waiting);
            if !waiting {
                return;
            }
            let timer = set_timeout_with_handle(
                move || {
                    quiet_wait.try_set(false);
                },
                QUIET_AUTOSAVE_GRACE,
            );
            if let Ok(timer) = timer {
                on_cleanup(move || timer.clear());
            }
        });
    }
    // One owner for the whole visit, also before the first save (#1435): the button at the top
    // and the options panel read the same audience choice and the same command.
    let publication = Publication::new(Host {
        work_id: work_id.get_value(),
        session,
        confirmed,
        persisted,
        issues,
        on_save: Callback::new(move |()| save()),
        is_composing: Callback::new(move |()| body.is_composing()),
    });
    // A response refers to the captured revision. New text in the editor may already correct it;
    // mark the fields only where the report still applies.
    Effect::new(move |_| {
        if let Some(reported) = publication.reported_issues() {
            let current = validate.run(());
            publication.missing_pressed();
            show_issues.run(SubmissionIssues {
                title_missing: reported.title_missing && current.title_missing,
                body_missing: reported.body_missing && current.body_missing,
            });
        }
    });
    let panel_shows_options = move || {
        layout.with(|l| {
            l.panel_expanded && !l.writing_focus && l.panel_tab == EditorPanelTab::Options
        })
    };
    // The press was made at the top of the page and its problem is explained in the panel. Bring
    // the panel once, unless the author is already writing on or asked for the paper alone; the
    // readout beside the button then says it. It is not the author's own panel choice.
    #[cfg(feature = "browser")]
    Effect::new(move |_| {
        if !publication.take_recovery()
            || untrack(panel_shows_options)
            || writing_focus.get_untracked()
        {
            return;
        }
        layout.update(|l| l.open_tab(EditorPanelTab::Options));
        // The sheet focuses its tab when it opens; the reason comes right after.
        request_animation_frame(move || {
            request_animation_frame(move || focus_element_by_id("publication-recovery"));
        });
    });
    let focus_last_field = move || match last_field.get_value() {
        Field::Body => body.focus(),
        Field::Tags if writing_focus.get_untracked() => body.focus(),
        Field::Tags => {
            #[cfg(feature = "browser")]
            {
                let target = if !panel_expanded.get_untracked()
                    || panel_tab.get_untracked() != EditorPanelTab::Options
                {
                    if viewport_tier.get_untracked() == EditorViewport::Mobile {
                        "editor-mobile-panel-toggle"
                    } else {
                        "editor-rail-options"
                    }
                } else {
                    crate::pages::work_info::QUERY_ID
                };
                focus_element_by_id(target);
            }
        }
    };
    let stay = move || {
        leave.update(LeaveGuard::stay);
        leave_open.set(false);
        restore_scroll(page_scroll);
        request_animation_frame(move || {
            if leave_open.try_get_untracked() == Some(false) {
                focus_last_field();
                restore_scroll(page_scroll);
            }
        });
    };
    let save_and_leave = move || {
        if composing.get_untracked() || body.is_composing() {
            return;
        }
        let reconcile = reconcile_after_failure();
        let ticket = leave
            .try_update(|g| session.try_update(|s| g.save_and_leave(s)))
            .flatten()
            .flatten();
        if let Some(ticket) = ticket {
            send(ticket, reconcile, false);
        }
        settle_leave();
    };
    // Only the toolbar's Bàn viết link flushes. Back/Forward, the rail and
    // other destinations keep their existing explicit choice.
    let back_to_desk = move |event: leptos::ev::MouseEvent| {
        if event.default_prevented()
            || event.button() != 0
            || event.meta_key()
            || event.ctrl_key()
            || event.shift_key()
            || event.alt_key()
        {
            return;
        }
        let held =
            leave.try_update(|g| session.with_untracked(|s| g.request(s, &desk_return.href())));
        if held == Some(true) {
            event.prevent_default();
            remember_scroll(page_scroll);
            if session.with_untracked(DraftSession::can_flush)
                && !composing.get_untracked()
                && !body.is_composing()
            {
                end_quiet_autosave();
                save_and_leave();
            } else {
                leave_open.set(true);
            }
        }
    };
    // If an older request was already in flight, its ACK may have
    // unblocked the last edit. Drain it through the same leave guard.
    Effect::new(move |_| {
        if leave_open.get() {
            return;
        }
        let Some(LeaveStage::Choosing {
            notice: Some(notice),
        }) = leave.with(|g| g.pending().map(|i| i.stage))
        else {
            return;
        };
        if notice == LeaveNotice::NewerEdits
            && session.with_untracked(DraftSession::can_flush)
            && !composing.get_untracked()
            && !body.is_composing()
        {
            save_and_leave();
        } else {
            leave_open.set(true);
        }
    });
    let discard_and_leave = move || {
        if let Some(destination) = leave.try_update(LeaveGuard::discard).flatten() {
            leave_open.set(false);
            restore_scroll(page_scroll);
            if let Some(navigation) = navigation {
                navigation.go(&destination);
            }
        }
    };
    if let Some(navigation) = navigation {
        let registration = navigation.register(move |destination| {
            let held = leave
                .try_update(|g| {
                    session
                        .try_with_untracked(|s| g.request(s, destination))
                        .unwrap_or(false)
                })
                .unwrap_or(false);
            if held {
                if !leave_open.get_untracked() {
                    remember_scroll(page_scroll);
                }
                leave_open.set(true);
            }
            held
        });
        on_cleanup(move || navigation.unregister(registration));
    }

    #[cfg(feature = "browser")]
    {
        let guard = window_event_listener(leptos::ev::beforeunload, move |event| {
            let unsaved =
                session.with_untracked(<DraftSession as crate::desk_state::Guarded>::has_unsaved);
            if unsaved && !leave.with_untracked(LeaveGuard::released) {
                event.prevent_default();
            }
        });
        on_cleanup(move || guard.remove());
    }

    let on_body_ready = Callback::new(move |()| {
        last_field.set_value(Field::Body);
        focus_last_field();
    });
    let on_body_change = Callback::new(move |()| edited());
    #[cfg(feature = "browser")]
    let on_image = images
        .map(|images| Callback::new(move |(id, event): (u32, String)| images.heard(id, event)));
    #[cfg(not(feature = "browser"))]
    let on_image = None;

    let jump_to_recovery = move |target: RecoveryTarget| {
        #[cfg(feature = "browser")]
        {
            use wasm_bindgen::JsCast;
            let doc = document();
            // The jump must not put a destructive choice under a still-held Enter key.
            let selector = match target {
                RecoveryTarget::Title => {
                    let heading = body.outline.with_untracked(|outline| {
                        outline
                            .items
                            .iter()
                            .find(|item| item.is_title)
                            .map(|item| (item.from, outline.generation))
                    });
                    if !heading
                        .is_some_and(|(from, generation)| body.jump_to_heading(from, generation))
                    {
                        body.focus();
                    }
                    return;
                }
                RecoveryTarget::TextConflict => {
                    conflict_open.set(true);
                    return;
                }
                RecoveryTarget::Picture => {
                    if !body.reveal_image() {
                        body.focus();
                    }
                    return;
                }
                RecoveryTarget::TagConflict => "#editor-tag-conflict",
                RecoveryTarget::TagRefused => "#work-tags",
                RecoveryTarget::TagLoad => "#tags-reload",
            };
            let reveal_tags = matches!(
                target,
                RecoveryTarget::TagConflict | RecoveryTarget::TagRefused | RecoveryTarget::TagLoad
            );
            let focus_target = move || {
                if let Some(el) = doc
                    .query_selector(selector)
                    .ok()
                    .flatten()
                    .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let _ = el.focus();
                }
            };
            if reveal_tags {
                // Wait for the options to rejoin the layout before focusing their controls.
                layout.update(|l| l.open_tab(EditorPanelTab::Options));
                request_animation_frame(focus_target);
            } else {
                focus_target();
            }
        }
        #[cfg(not(feature = "browser"))]
        let _ = (target, layout, remember_panel_choice);
    };
    let on_jump_recovery = Callback::new(jump_to_recovery);

    // Deduplicate status changes: typing another character while already unsaved must not
    // mutate the polite live region. The acknowledged version stays in optional detail.
    let slot_facts = Memo::new(move |_| {
        let tags_read = tag_load.get();
        session.with(|s| {
            let quiet = if s.in_flight().is_empty() {
                quiet_wait.get()
            } else {
                quiet_autosave.get()
            };
            SaveSlotFacts::from_session(s, tags_read, quiet)
        })
    });
    let slot_view = Memo::new(move |_| {
        let mut view = project_save_slot(&slot_facts.get());
        if empty_edit.get() {
            if view.state.problem().is_none() && view.state != SaveSlotState::Saving {
                view.status_text = "Chưa lưu · Hãy nhập tiêu đề hoặc nội dung".into();
            }
            view.action = SaveSlotAction::None;
        } else if empty_hint.get() && view.status_text.is_empty() {
            view.status_text = "Chưa có nội dung để lưu.".into();
        } else if publication.working.get() && view.state == SaveSlotState::Saving {
            // The button started this save and reports it; a failure still shows here.
            view.status_text.clear();
        }
        if view.status_text.is_empty()
            && !panel_shows_options()
            && let Some(stopped) = publication.stopped_text()
        {
            view.status_text = stopped.into();
        }
        view
    });
    let work_save_details = Memo::new(move |_| project_work_save_details(&slot_facts.get()));
    let status = move || slot_facts.with(|f| f.text);
    let title_invalid = move || status() == SaveStatus::Failed(Failure::InvalidTitle);
    let tag_status = Memo::new(move |_| slot_facts.with(|f| f.tags.clone()));
    let status_label = Memo::new(move |_| slot_view.with(|v| v.status_text.clone()));
    let slot_state = Memo::new(move |_| slot_view.with(|v| v.state));
    let slot_action = Memo::new(move |_| slot_view.with(|v| v.action));
    let shortcut = RwSignal::new("Lưu nháp (Ctrl/⌘ + S)".to_string());
    let shortcut_keys = RwSignal::new("Ctrl/⌘ + S");
    let is_mac = RwSignal::new(false);
    #[cfg(feature = "browser")]
    Effect::new(move |_| {
        let apple = crate::editor::uses_command_key();
        is_mac.set(apple);
        let keys = if apple { "⌘ + S" } else { "Ctrl + S" };
        shortcut_keys.set(keys);
        shortcut.set(format!("Lưu nháp ({keys})"));
    });
    let stage = move || leave.with(|g| g.pending().map(|intent| intent.stage));
    // Reads as “Đã lưu” only while the server has confirmed everything on the page.
    let shows_saved =
        Memo::new(move |_| saved_hint.get() && slot_state.get() == SaveSlotState::Saved);
    let top_button = Memo::new(move |_| {
        slot_view.with(|slot| {
            project_top_button(
                slot,
                publication.action.get(),
                publication.progress(),
                shows_saved.get(),
            )
        })
    });
    // Saving the draft never waits for anything about publication. Asking the server to change who
    // reads the work does: half a syllable, missing words and a waiting picture stop it here.
    let press_save = move || {
        if composing.get_untracked() || body.is_composing() {
            return;
        }
        let Some(button) = top_button.get_untracked() else {
            return;
        };
        match button.action {
            Action::Draft => {
                save_manual();
                if session.with_untracked(|s| {
                    s.in_flight().is_empty()
                        && !s.text.has_unsaved_text()
                        && s.pictures.unlinked() > 0
                }) {
                    save();
                }
            }
            Action::Submit => {
                if session.with_untracked(|s| s.text.is_empty()) {
                    // Nothing to keep and nothing to send: the readout says what to do.
                    save_manual();
                    body.focus();
                    return;
                }
                let missing = validate.run(());
                if !missing.is_empty() {
                    save_manual();
                    publication.missing_pressed();
                    show_issues.run(missing);
                    return;
                }
                issues.set(SubmissionIssues::default());
                if session.with_untracked(|s| s.pictures.waiting() > 0) {
                    save_manual();
                    on_show_pictures.run(());
                    return;
                }
                publication.submit();
            }
            Action::Withdraw => {
                // Readers first: the withdrawal does not wait for the draft, nor for its problems.
                publication.withdraw();
                if session.with_untracked(DraftSession::needs_manual_save) {
                    save_manual();
                }
            }
            Action::Waiting | Action::Live => {}
        }
    };
    let action_is_recover = move || matches!(slot_action.get(), SaveSlotAction::Recover { .. });
    let md_tools_disabled = move || body.state.get() != BodyState::Ready;
    let can_delete_work =
        Signal::derive(move || persisted.get() && author_session.profile_scope.get().is_some());
    let close_overlay_panel = move || {
        layout.update(|l| l.panel_expanded = false);
        #[cfg(feature = "browser")]
        {
            let target = if viewport_tier.get_untracked() == EditorViewport::Mobile {
                "editor-mobile-panel-toggle"
            } else {
                "editor-rail-expand"
            };
            request_animation_frame(move || focus_element_by_id(target));
        }
    };
    let select_panel_tab = move |tab: EditorPanelTab, expand: bool| {
        layout.update(|l| {
            if expand {
                l.open_tab(tab);
            } else {
                l.panel_tab = tab;
            }
        });
        let expanded = layout.with_untracked(|l| l.panel_expanded);
        remember_panel_choice(expanded, tab);
    };
    let collapse_panel = move || {
        remember_panel_choice(false, layout.with_untracked(|l| l.panel_tab));
        close_overlay_panel();
    };
    let docked = move || viewport_tier.get() == EditorViewport::Desktop;
    let on_outline_jump = Callback::new(move |()| {
        if viewport_tier.get_untracked() != EditorViewport::Desktop {
            #[cfg(feature = "browser")]
            if let Some(panel) = drawer.get_untracked() {
                panel.close();
            }
            layout.update(|l| l.panel_expanded = false);
        }
        body.focus();
    });

    view! {
        <form
            class="vk-editor flex flex-col"
            aria-labelledby="editor-heading"
            data-format="markdown"
            data-writing-focus=move || writing_focus.get().then_some("true")
            data-panel-state=move || layout.with(|l| l.effective_panel_state(viewport_tier.get()))
            data-viewport=move || viewport_tier.get().as_str()
            on:compositionstart=move |_| composing.set(true)
            on:compositionend=move |_| {
                composing.set(false);
                session.update(observe_body);
            }
            // Enter in a field saves the draft at most; only the button itself can send.
            on:submit=move |event| {
                event.prevent_default();
                save_manual();
            }
            on:keydown=move |event| {
                let save_shortcut = (event.ctrl_key() || event.meta_key())
                    && event.key().eq_ignore_ascii_case("s");
                if save_shortcut {
                    event.prevent_default();
                    // An IME still composing commits first; saving half a syllable helps no one.
                    if !event.is_composing() {
                        save_manual();
                    }
                    return;
                }
                let panel_shortcut = (event.ctrl_key() || event.meta_key())
                    && !event.alt_key()
                    && !event.shift_key()
                    && event.key() == "\\";
                if panel_shortcut {
                    if event.is_composing() || composing.get_untracked() || body.is_composing()
                        {
                        return;
                    }
                    event.prevent_default();
                    heading_menu_open.set(false);
                    #[cfg(feature = "browser")]
                    let in_panel = document().active_element().is_some_and(|active|
                        active.closest("#work-options").ok().flatten().is_some());
                    layout.update(EditorLayoutState::toggle_panel);
                    #[cfg(feature = "browser")]
                    if in_panel {
                        let target = if panel_expanded.get_untracked() { "work-options-toggle" }
                            else if viewport_tier.get_untracked() == EditorViewport::Mobile { "editor-mobile-panel-toggle" }
                            else { "editor-rail-expand" };
                        request_animation_frame(move || focus_element_by_id(target));
                    }
                    let (expanded, tab) = layout.with_untracked(|l| (l.panel_expanded, l.panel_tab));
                    remember_panel_choice(expanded, tab);
                    return;
                }
                if event.key() == "Escape" && !event.is_composing() {
                    #[cfg(feature = "browser")]
                    {
                        let has_open_overlay = document()
                            .query_selector("dialog:modal, :popover-open")
                            .ok()
                            .flatten()
                            .is_some();
                        if has_open_overlay {
                            return;
                        }
                    }
                    if heading_menu_open.get_untracked() {
                        event.prevent_default();
                        heading_menu_open.set(false);
                        focus_element_by_id("md-heading-tool");
                    } else if layout.with_untracked(|l| l.panel_expanded && !l.writing_focus)
                        && viewport_tier.get_untracked() != EditorViewport::Desktop
                    {
                        event.prevent_default();
                        close_overlay_panel();
                    } else if writing_focus.get_untracked() {
                        event.prevent_default();
                        layout.update(EditorLayoutState::toggle_focus);
                        focus_element_by_id("editor-focus-toggle");
                    }
                }
            }
        >
            <h1 id="editor-heading" class="vk-ui-visually-hidden">{EDITOR_HEADING}</h1>
            <header class="vk-editor-topbar" id="editor-toolbar" data-testid="editor-toolbar">
                <div class="vk-editor-topbar__left">
                    <a id="back-to-desk" class="vk-editor-heading__back" href=desk_return.href()
                        data-vink-managed-navigation="" on:click=back_to_desk>
                        <vink_ui::Icon name=IconName::ArrowBack size=vink_ui::IconSize::Small />
                        <span>"Bàn viết"</span>
                    </a>
                    <SaveSlot state=slot_state status=status_label
                        confirms_saved=Signal::derive(move || shows_saved.get() && publication.action.get() == Action::Draft) />
                </div>
                <div class="vk-editor-topbar__right">
                    <div class="vk-save-slot__action">
                        <Show when=move || top_button.with(Option::is_some)>
                            <PlainTooltip id="save-tooltip" text=Signal::derive(move || {
                                match top_button.with(|b| b.map(|b| b.action)) {
                                    Some(action) if action.settled() => "Sửa bài để gửi bản mới".to_owned(),
                                    Some(action) if action.sends() => format!("Chỉ lưu nháp: {}", shortcut_keys.get()),
                                    _ => shortcut.get(),
                                }
                            })>
                                <Button
                                    variant=Signal::derive(move || match top_button.get() {
                                        Some(button) if button.filled && !writing_focus.get() => ButtonVariant::Filled,
                                        _ => ButtonVariant::Tonal,
                                    })
                                    id="save"
                                    described_by="save-tooltip"
                                    state=Signal::derive(move || match top_button.get() {
                                        Some(button) if button.pending => ActionState::pending(""),
                                        Some(button) => blocked(
                                            button.action.settled()
                                                || button.action.sends() && publication.held(),
                                        ),
                                        None => ActionState::Enabled,
                                    })
                                    on_press=move |_| press_save()
                                >
                                    <span
                                        class="vk-draft-action-content"
                                        data-draft-icon=move || top_button.with(|b| b.map(|b| b.icon.id()))
                                        data-action=move || top_button.with(|b| b.map(|b| b.action.token()))
                                    >
                                        {move || top_button.with(|b| b.map(|b| render_draft_action_icon(b.icon)))}
                                        <span>{move || top_button.with(|b| b.map(|b| b.label))}</span>
                                    </span>
                                </Button>
                            </PlainTooltip>
                        </Show>
                        <Show when=action_is_recover>
                            <Button
                                variant=ButtonVariant::Tonal
                                id="save-recovery-jump"
                                on_press=move |_| {
                                    if let SaveSlotAction::Recover { target, .. } = slot_action.get_untracked() {
                                        on_jump_recovery.run(target);
                                    }
                                }
                            >
                                {move || match slot_action.get() {
                                    SaveSlotAction::Recover { label, .. } => label,
                                    _ => "",
                                }}
                            </Button>
                        </Show>
                        <Show when=move || matches!(status(), SaveStatus::Conflict { .. })
                            && !matches!(slot_action.get(), SaveSlotAction::Recover { target: RecoveryTarget::TextConflict, .. })>
                            <Button variant=ButtonVariant::Tonal id="editor-text-conflict-action"
                                on_press=move |_| conflict_open.set(true)>"Xử lý xung đột chữ"</Button>
                        </Show>
                    </div>
                    <span class="vk-editor-mobile-panel-btn">
                        <PlainTooltip id="mobile-panel-tooltip" text=Signal::stored("Xem thông tin bài viết và các tiêu đề trong bài".to_owned())>
                            <Button
                                id="editor-mobile-panel-toggle"
                                variant=ButtonVariant::Tonal
                                expanded=Signal::derive(move || panel_expanded.get())
                                controls="editor-panel-content".to_owned()
                                described_by="mobile-panel-tooltip"
                                accessible_label=Signal::stored("Tùy chọn và mục lục bài viết".to_owned())
                                on_press=move |_| {
                                    heading_menu_open.set(false);
                                    layout.update(EditorLayoutState::toggle_panel);
                                }
                            >
                                {render_editor_icon(EditorIcon::Sliders)}
                            </Button>
                        </PlainTooltip>
                    </span>
                    <PlainTooltip id="focus-tooltip" text=Signal::derive(move || {
                        if writing_focus.get() {
                            "Thoát tập trung (Esc)".to_owned()
                        } else {
                            "Ẩn điều hướng và thanh công cụ".to_owned()
                        }
                    })>
                        <Button
                            id="editor-focus-toggle"
                            variant=ButtonVariant::Tonal
                            pressed=Signal::derive(move || writing_focus.get())
                            described_by="focus-tooltip"
                            accessible_label=Signal::derive(move || {
                                if writing_focus.get() {
                                    "Thoát tập trung".to_owned()
                                } else {
                                    "Tập trung".to_owned()
                                }
                            })
                            on_press=move |_| {
                                if composing.get_untracked() || body.is_composing() {
                                    return;
                                }
                                heading_menu_open.set(false);
                                layout.update(EditorLayoutState::toggle_focus);
                                if writing_focus.get_untracked() {
                                    focus_last_field();
                                }
                            }
                        >
                            {move || {
                                if writing_focus.get() {
                                    render_editor_icon(EditorIcon::FocusCollapse)
                                } else {
                                    render_editor_icon(EditorIcon::FocusExpand)
                                }
                            }}
                        </Button>
                    </PlainTooltip>
                    <WorkActions
                        details=Signal::derive(move || work_save_details.get())
                        can_delete=can_delete_work
                        is_mac=Signal::derive(move || is_mac.get())
                        is_mobile=Signal::derive(move || is_compact_overlay.get())
                        on_recover=move |action: RowRecoveryAction| match action {
                            RowRecoveryAction::RetryText | RowRecoveryAction::RetryTags => {
                                save_manual();
                            }
                            RowRecoveryAction::FixTitle => {
                                jump_to_recovery(RecoveryTarget::Title);
                            }
                            RowRecoveryAction::TextConflict => {
                                jump_to_recovery(RecoveryTarget::TextConflict);
                            }
                            RowRecoveryAction::TagConflict => {
                                jump_to_recovery(RecoveryTarget::TagConflict);
                            }
                            RowRecoveryAction::TagRefused => {
                                jump_to_recovery(RecoveryTarget::TagRefused);
                            }
                            RowRecoveryAction::TagLoad => {
                                jump_to_recovery(RecoveryTarget::TagLoad);
                            }
                            RowRecoveryAction::ShowPicture => {
                                jump_to_recovery(RecoveryTarget::Picture);
                            }
                        }
                        on_delete=move |_| {
                            deletion.show(work_id.get_value(), untitled(&vink_markdown_text::leading_h1_projection(&body.snapshot())), WORK_ACTIONS_TRIGGER.into());
                        }
                    />
                </div>
            </header>
            // Spoken also while the panel, and the visible sentence in it, is closed. Outside the toolbar:
            // the save readout is the one live status there.
            <p id="publication-live" class="vk-ui-visually-hidden" role="status" aria-atomic="true"
                data-testid="publication-live">
                {move || publication.announcement()}
            </p>
            <div class="vk-editor-workspace">
                <article id="editor-paper" class="vk-editor-paper">
                    <div class="vk-editor-paper__column">
                            <div
                                id="editor-markdown-toolbar"
                                class="vk-md-toolbar"
                                aria-hidden=move || writing_focus.get().then_some("true")
                                role="toolbar"
                                aria-label="Công cụ định dạng"
                                on:mousedown=move |ev| ev.prevent_default()
                            >
                                <outline::LineStyle body open=heading_menu_open former_title />
                                <PlainTooltip prefer_above=true id="md-bold-tooltip" text=Signal::derive(move || {
                                    if is_mac.get() { "In đậm (⌘+B)".to_owned() } else { "In đậm (Ctrl+B)".to_owned() }
                                })>
                                    <Button
                                        id="md-bold"
                                        variant=ButtonVariant::Text
                                        pressed=Signal::derive(move || body.is_bold())
                                        described_by="md-bold-tooltip"
                                        accessible_label=Signal::stored("In đậm".to_owned())
                                        state=Signal::derive(move || blocked(md_tools_disabled()))
                                        on_press=move |_| {
                                            heading_menu_open.set(false);
                                            body.apply_inline_format("bold");
                                        }
                                    >
                                        "B"
                                    </Button>
                                </PlainTooltip>
                                <PlainTooltip prefer_above=true id="md-italic-tooltip" text=Signal::derive(move || {
                                    if is_mac.get() { "In nghiêng (⌘+I)".to_owned() } else { "In nghiêng (Ctrl+I)".to_owned() }
                                })>
                                    <Button
                                        id="md-italic"
                                        variant=ButtonVariant::Text
                                        pressed=Signal::derive(move || body.is_italic())
                                        described_by="md-italic-tooltip"
                                        accessible_label=Signal::stored("In nghiêng".to_owned())
                                        state=Signal::derive(move || blocked(md_tools_disabled()))
                                        on_press=move |_| {
                                            heading_menu_open.set(false);
                                            body.apply_inline_format("italic");
                                        }
                                    >
                                        "I"
                                    </Button>
                                </PlainTooltip>
                                <PlainTooltip prefer_above=true id="md-link-tooltip" text=Signal::derive(move || {
                                    if is_mac.get() { "Chèn liên kết (⌘+K)".to_owned() } else { "Chèn liên kết (Ctrl+K)".to_owned() }
                                })>
                                    <Button
                                        id="md-link"
                                        variant=ButtonVariant::Text
                                        pressed=Signal::derive(move || body.is_link())
                                        described_by="md-link-tooltip"
                                        accessible_label=Signal::stored("Chèn liên kết".to_owned())
                                        state=Signal::derive(move || blocked(md_tools_disabled()))
                                        on_press=move |_| {
                                            heading_menu_open.set(false);
                                            body.apply_inline_format("link");
                                        }
                                    >
                                        {render_editor_icon(EditorIcon::Link)}
                                    </Button>
                                </PlainTooltip>
                                <PlainTooltip prefer_above=true id="md-find-tooltip" text=Signal::derive(move || {
                                    if is_mac.get() { "Tìm trong bài (⌘+F)".to_owned() } else { "Tìm trong bài (Ctrl+F)".to_owned() }
                                })>
                                    <Button
                                        id="md-find"
                                        variant=ButtonVariant::Text
                                        described_by="md-find-tooltip"
                                        accessible_label=Signal::stored("Tìm trong bài".to_owned())
                                        state=Signal::derive(move || blocked(md_tools_disabled()))
                                        on_press=move |_| {
                                            heading_menu_open.set(false);
                                            body.open_search();
                                        }
                                    >
                                        <vink_ui::Icon name=IconName::Search size=vink_ui::IconSize::Small />
                                    </Button>
                                </PlainTooltip>
                                {images.map(|images| view! {
                                    <ImageEntry
                                        images
                                        disabled=Signal::derive(md_tools_disabled)
                                        on_press=Callback::new(move |()| heading_menu_open.set(false))
                                    />
                                })}
                            </div>
                        <div class="vk-field" on:focusin=move |_| last_field.set_value(Field::Body)>
                            <span
                                id=BODY_LABEL_ID
                                class="vk-ui-visually-hidden"
                            >
                                "Nội dung bài viết"
                            </span>
                            <span id=BODY_HINT_ID class="vk-ui-visually-hidden">
                                {move || shortcut.get()}
                            </span>
                            <p id=BODY_TITLE_ERROR_ID class="vk-ui-field__error" hidden=move || !title_invalid()>
                                {move || title_invalid().then_some(
                                    "Sửa tiêu đề cấp 1 đầu tiên để có tối đa 200 ký tự trên một dòng. Hãy bỏ ký tự điều khiển."
                                )}
                            </p>
                            <div id="submission-body-errors" class="vk-ui-field__error" hidden=move || {
                                let missing = issues.get();
                                !missing.body_missing && !missing.title_missing
                            }>
                                // The panel says this in words when it is open; otherwise it is said here.
                                <Show when=move || !panel_shows_options()>
                                    <p id="submission-paper-summary">{move || publication.missing()}</p>
                                </Show>
                                <Show when=move || issues.get().title_missing><p>{MISSING_H1}</p></Show>
                                <Show when=move || issues.get().body_missing><p>{MISSING_BODY}</p></Show>
                            </div>
                            <BodyEditor source=body on_change=on_body_change on_ready=on_body_ready on_image=on_image />
                            <Show when=move || body.state.get() == BodyState::Loading>
                                <crate::ui::PendingRead label="Đang mở trình soạn thảo…" shape=vink_ui::SkeletonShape::Text { lines: 6 } class:vk-editor-body__pending=true />
                            </Show>
                            <Show when=move || body.state.get() == BodyState::Failed>
                                <InlineNotice tone=Tone::Error announce=Announce::Assertive
                                    message="Không mở được trình soạn thảo. Nội dung đã lưu trên máy chủ không bị ảnh hưởng; hãy tải lại trang."
                                    attr:data-testid="editor-failed" />
                            </Show>
                        </div>
                    </div>
                </article>
                <aside
                    id="work-options"
                    class="vk-editor-panel"
                    data-panel-state=move || layout.with(|l| l.effective_panel_state(viewport_tier.get()))
                    data-viewport=move || viewport_tier.get().as_str()
                    aria-label="Tùy chọn và mục lục bài viết"
                >
                    <div
                        class="vk-editor-rail"
                        hidden=move || panel_expanded.get() || writing_focus.get() || viewport_tier.get() == EditorViewport::Mobile
                    >
                        <PlainTooltip id="rail-expand-tooltip" text=Signal::derive(move || format!("Hiện bảng bên ({}+\\)", if is_mac.get() { "⌘" } else { "Ctrl" }))>
                            <Button
                                id="editor-rail-expand"
                                variant=ButtonVariant::Tonal
                                expanded=Signal::stored(false)
                                controls="editor-panel-content".to_owned()
                                described_by="rail-expand-tooltip"
                                accessible_label=Signal::stored("Mở rộng bảng".to_owned())
                                on_press=move |_| {
                                    let tab = layout.with_untracked(|l| l.panel_tab);
                                    select_panel_tab(tab, true);
                                    if viewport_tier.get_untracked() == EditorViewport::Desktop {
                                        request_animation_frame(move || {
                                            focus_element_by_id("work-options-toggle");
                                        });
                                    }
                                }
                            >
                                {render_editor_icon(EditorIcon::PanelRight)}
                            </Button>
                        </PlainTooltip>
                        <PlainTooltip id="rail-options-tooltip" text=Signal::stored("Xem thông tin bài viết và tùy chọn xuất bản".to_owned())>
                            <Button
                                id="editor-rail-options"
                                variant=ButtonVariant::Tonal
                                described_by="rail-options-tooltip"
                                accessible_label=Signal::stored("Mở tùy chọn bài viết".to_owned())
                                on_press=move |_| {
                                    select_panel_tab(EditorPanelTab::Options, true);
                                    if viewport_tier.get_untracked() == EditorViewport::Desktop {
                                        request_animation_frame(move || {
                                            focus_element_by_id("editor-tab-options");
                                        });
                                    }
                                }
                            >
                                {render_editor_icon(EditorIcon::Sliders)}
                            </Button>
                        </PlainTooltip>
                        <PlainTooltip id="rail-outline-tooltip" text=Signal::stored("Xem các tiêu đề trong bài".to_owned())>
                            <Button
                                id="editor-rail-outline"
                                variant=ButtonVariant::Tonal
                                described_by="rail-outline-tooltip"
                                accessible_label=Signal::stored("Mở mục lục bài viết".to_owned())
                                on_press=move |_| {
                                    select_panel_tab(EditorPanelTab::Outline, true);
                                    if viewport_tier.get_untracked() == EditorViewport::Desktop {
                                        request_animation_frame(move || {
                                            focus_element_by_id("editor-tab-outline");
                                        });
                                    }
                                }
                            >
                                {render_editor_icon(EditorIcon::OutlineList)}
                            </Button>
                        </PlainTooltip>
                    </div>
                    <dialog
                        node_ref=drawer
                        id="editor-panel-content"
                        class="vk-editor-panel__drawer"
                        aria-label="Tùy chọn và mục lục bài viết"
                        role=move || (viewport_tier.get() == EditorViewport::Desktop).then_some("group")
                        on:cancel=move |ev: leptos::ev::Event| {
                            ev.prevent_default();
                            close_overlay_panel();
                        }
                        on:click=move |ev: leptos::ev::MouseEvent| {
                            #[cfg(feature = "browser")]
                            if let Some(panel) = drawer.get_untracked()
                                && viewport_tier.get_untracked() != EditorViewport::Desktop
                                && ev.target().as_ref() == Some(panel.as_ref())
                            {
                                let r = panel.get_bounding_client_rect();
                                let (x, y) = (f64::from(ev.client_x()), f64::from(ev.client_y()));
                                if x < r.left() || x >= r.right() || y < r.top() || y >= r.bottom() {
                                    close_overlay_panel();
                                }
                            }
                            #[cfg(not(feature = "browser"))]
                            let _ = ev;
                        }
                    >
                        <div class="vk-editor-panel__header">
                            <Tabs
                                class="vk-editor-tabs"
                                label="Mục bảng bài viết"
                                items=vec![
                                    TabItem::new(EditorPanelTab::Options, "editor-tab-options", "editor-panel-options", "Tùy chọn"),
                                    TabItem::new(EditorPanelTab::Outline, "editor-tab-outline", "editor-panel-outline", "Mục lục"),
                                ]
                                selected=panel_tab
                                on_select=move |tab| select_panel_tab(tab, false)
                            />
                            <PlainTooltip id="panel-collapse-tooltip" text=Signal::derive(move || if docked() {
                                format!("Ẩn bảng bên ({}+\\)", if is_mac.get() { "⌘" } else { "Ctrl" })
                            } else {
                                "Đóng bảng".to_owned()
                            })>
                                <Button
                                    id="work-options-toggle"
                                    variant=ButtonVariant::Tonal
                                    expanded=Signal::derive(move || panel_expanded.get())
                                    controls="editor-panel-content".to_owned()
                                    described_by="panel-collapse-tooltip"
                                    accessible_label=Signal::derive(move || if docked() { "Ẩn bảng bên" } else { "Đóng bảng" }.to_owned())
                                    on_press=move |_| collapse_panel()
                                >
                                    // A docked panel folds; a sheet over the page closes.
                                    {move || if docked() {
                                        render_editor_icon(EditorIcon::PanelRight)
                                    } else {
                                        view! { <vink_ui::Icon name=IconName::Close /> }.into_any()
                                    }}
                                </Button>
                            </PlainTooltip>
                        </div>
                        <div class="vk-editor-panel__body">
                            <div
                                id="editor-panel-options"
                                class="vk-work-options__body gap-vk-6 min-w-0"
                                role="tabpanel"
                                aria-labelledby="editor-tab-options"
                                hidden=move || panel_tab.get() != EditorPanelTab::Options
                            >
                                <div on:focusin=move |_| last_field.set_value(Field::Tags)>
                                    {view! {
                                        <crate::pages::work_info::WorkInfo work_id=work_id.get_value() session labels
                                            on_save=Callback::new(move |()| save()) on_edit=Callback::new(move |()| mark_edit()) tag_load=tag_load />
                                    }.into_any()}
                                </div>
                                {view! {
                                    <crate::pages::publication::PublicationPanel publication on_show_pictures />
                                }.into_any()}
                            </div>
                            <div
                                id="editor-panel-outline"
                                class="vk-editor-outline"
                                role="tabpanel"
                                aria-labelledby="editor-tab-outline"
                                hidden=move || panel_tab.get() != EditorPanelTab::Outline
                            >
                                <outline::OutlinePanel body on_jump=on_outline_jump former_title />
                            </div>
                        </div>
                    </dialog>
                </aside>
            </div>
        </form>
        {
            let saving = move || matches!(stage(), Some(LeaveStage::Saving { .. }));
            let conflict = move || {
                matches!(status(), SaveStatus::Conflict { .. })
                    || matches!(tag_status.get(), Some(TagStatus::Conflict { .. }))
            };
            // Saving cannot help when only pictures are unsaved, so it is not offered.
            let only_pictures = Memo::new(move |_| session.with(<DraftSession as crate::desk_state::Guarded>::held_by_pictures));
            let waiting = move || session.with(|s| s.pictures.waiting());
            let tags_only = move || session.with(DraftSession::only_local_tags);
            let stay_to_fix = move || tags_only() || empty_edit.get() || only_pictures.get()
                || status() == SaveStatus::Failed(Failure::ImageUnusable);
            let keeps_saved = move || {
                empty_edit.get()
                    && matches!(status(), SaveStatus::Unsaved)
                    && !session.with(|s| {
                        s.pictures.has_unsaved()
                            || s.tags.as_ref().is_some_and(|t| t.has_unsaved())
                    })
            };
            let leave_context = Signal::derive(move || {
                if tags_only() {
                    return "Bài chưa có chữ nên chưa tạo bản nháp. Rời đi sẽ mất lựa chọn trên trang này.".to_owned();
                }
                if only_pictures.get() {
                    let count = session.with(|s| s.pictures.waiting() + s.pictures.unlinked());
                    let saved = matches!(
                        stage(),
                        Some(LeaveStage::Choosing {
                            notice: Some(LeaveNotice::Pictures)
                        })
                    );
                    let lost = format!("Rời đi sẽ mất {count} ảnh chưa lưu.");
                    return if saved {
                        format!("Đã lưu chữ và thẻ. {lost}")
                    } else {
                        lost
                    };
                }
                let also_pictures = match waiting() {
                    0 => String::new(),
                    count => format!(" Còn {count} ảnh chưa lưu; lưu chữ không giữ được ảnh này."),
                };
                if empty_edit.get() {
                    let mut message = match status() {
                        SaveStatus::Saving => "Bản nháp đang trống. Lần lưu trước vẫn đang diễn ra.".to_owned(),
                        SaveStatus::Failed(reason) => format!("Vink không lưu bản nháp trống. {}", failure_reason(reason)),
                        SaveStatus::Conflict { .. } => "Bản nháp đang trống. Bản mới trên máy chủ sẽ được giữ nguyên.".to_owned(),
                        _ => "Nếu rời đi, Vink sẽ giữ nguyên bản đã lưu.".to_owned(),
                    };
                    if session.with(|s| s.tags.as_ref().is_some_and(|t| t.has_unsaved())) {
                        message.push_str(" Bạn sẽ mất các thay đổi chưa lưu về thẻ.");
                    }
                    message.push_str(&also_pictures);
                    return message;
                }
                let mut message = leave_message(
                    stage(),
                    status(),
                    tag_status.get().as_ref(),
                    session.with(|s| {
                        (
                            s.text.has_unsaved_text(),
                            s.tags.as_ref().is_some_and(|t| t.has_unsaved()),
                        )
                    }),
                );
                message.push_str(&also_pictures);
                message
            });
            // Save or discard; the tonal close button (and Escape) keeps the author writing.
            view! {
                <vink_ui::Dialog id="leave-editor" open=leave_open
                    title=Signal::derive(move || if tags_only() {
                        "Bỏ lựa chọn chưa lưu?".to_string()
                    } else if only_pictures.get() {
                        "Còn ảnh chưa lưu".to_string()
                    } else if empty_edit.get() {
                        "Bản nháp đang trống".to_string()
                    } else {
                        "Lưu trước khi rời đi?".to_string()
                    })
                    context=leave_context
                    dismiss=vink_ui::DismissPolicy::EscapeOnly on_dismiss=move |_| stay()
                    header_action=move || view! {
                        <IconButton
                            id="leave-close"
                            label="Đóng và tiếp tục viết"
                            icon=IconName::Close
                            surface=ActionSurface::Tonal
                            on_press=move |_| stay()
                        />
                    }
                    actions=move || view! {
                        <Button
                            id="leave-discard"
                            variant=Signal::derive(move || if keeps_saved() {
                                ButtonVariant::Text
                            } else {
                                ButtonVariant::DangerText
                            })
                            on_press=move |_| discard_and_leave()
                        >
                            {move || if tags_only() {
                                "Bỏ lựa chọn và rời đi"
                            } else if only_pictures.get() {
                                "Bỏ ảnh và rời đi"
                            } else if keeps_saved() {
                                "Giữ bản cũ và rời đi"
                            } else {
                                "Bỏ thay đổi"
                            }}
                        </Button>
                        <Show when=stay_to_fix>
                            <Button id="leave-stay" variant=ButtonVariant::Filled on_press=move |_| stay()>
                                "Ở lại viết"
                            </Button>
                        </Show>
                        <Show when=move || !stay_to_fix()>
                            <Button
                                variant=ButtonVariant::Filled
                                id="leave-save"
                                described_by="leave-editor-context"
                                state=Signal::derive(move || blocked(saving() || conflict()))
                                on_press=move |_| save_and_leave()
                            >
                                {move || if saving() { "Đang lưu…" } else { "Lưu và rời đi" }}
                            </Button>
                        </Show>
                    }
                    attr:data-testid="leave-editor" />
            }
        }
        <DeleteWorkDialog deletion on_deleted />
        <vink_ui::Dialog id="editor-text-conflict"
            open=Signal::derive(move || conflict_open.get() && matches!(status(), SaveStatus::Conflict { .. }))
            title="Có bản mới trên máy chủ."
            context="Chữ đang viết vẫn còn trên trang. Lưu đè sẽ thay bản trên máy chủ bằng nội dung đang viết."
            focus_title=true
            dismiss=vink_ui::DismissPolicy::EscapeOnly
            on_dismiss=move |_| conflict_open.set(false)
            actions=move || view! {
                <Button variant=ButtonVariant::Tonal id="conflict-stay"
                    on_press=move |_| conflict_open.set(false)>"Ở lại viết"</Button>
                <Button variant=ButtonVariant::Danger id="keep-mine"
                    on_press=move |_| {
                        conflict_open.set(false);
                        session.update(|s| s.text.keep_local_text());
                        save();
                    }>"Lưu đè bản của tôi"</Button>
            }
            attr:data-testid="conflict">
            <p>{move || text_detail(status(), false)}</p>
        </vink_ui::Dialog>
    }
}

fn outline_item_tier(level: u8, is_first_h1: bool) -> (&'static str, u8) {
    if is_first_h1 {
        ("vk-editor-outline__item vk-editor-outline__item--title", 0)
    } else {
        match level {
            1 | 2 => ("vk-editor-outline__item vk-editor-outline__item--h2", 0),
            3 => ("vk-editor-outline__item vk-editor-outline__item--sub", 1),
            4 => ("vk-editor-outline__item vk-editor-outline__item--sub", 2),
            _ => ("vk-editor-outline__item vk-editor-outline__item--sub", 3),
        }
    }
}

fn focus_element_by_id(id: &str) {
    #[cfg(feature = "browser")]
    crate::shell::focus_without_scroll(document().get_element_by_id(id));
    #[cfg(not(feature = "browser"))]
    let _ = id;
}

/// The keyboard shrinks the visual viewport only, so a sheet fixed to the layout viewport would
/// stay behind it. Publishes the visible box as `--vk-sheet-height` and `--vk-sheet-bottom`, and
/// brings the focused field, with room for what opens under it, into that box.
#[cfg(feature = "browser")]
fn keep_sheet_above_keyboard(sheet: NodeRef<html::Dialog>, open: Signal<bool>) {
    use wasm_bindgen::{JsCast, closure::Closure};
    Effect::new(move |_| {
        if !open.get() {
            return;
        }
        let (Some(sheet), Some(viewport)) = (sheet.get(), window().visual_viewport()) else {
            return;
        };
        let sync = {
            let (sheet, viewport) = (sheet.clone(), viewport.clone());
            move || {
                let layout = window()
                    .inner_height()
                    .ok()
                    .and_then(|height| height.as_f64())
                    .unwrap_or_default();
                let covered = (layout - viewport.offset_top() - viewport.height()).max(0.0);
                let style = web_sys::HtmlElement::style(&sheet);
                let _ =
                    style.set_property("--vk-sheet-height", &format!("{}px", viewport.height()));
                let _ = style.set_property("--vk-sheet-bottom", &format!("{covered}px"));
                if covered > 0.0
                    && let Some(field) = document().active_element().and_then(|active| {
                        active
                            .closest(".vk-tag-combobox, .vk-editor-outline__footer")
                            .ok()
                            .flatten()
                    })
                    && sheet.contains(Some(&field))
                {
                    field.scroll_into_view_with_bool(true);
                }
            }
        };
        sync();
        let listener = Closure::<dyn FnMut()>::new(sync);
        for event in ["resize", "scroll"] {
            let _ =
                viewport.add_event_listener_with_callback(event, listener.as_ref().unchecked_ref());
        }
        let held = send_wrapper::SendWrapper::new((viewport, listener));
        on_cleanup(move || {
            let (viewport, listener) = held.take();
            for event in ["resize", "scroll"] {
                let _ = viewport
                    .remove_event_listener_with_callback(event, listener.as_ref().unchecked_ref());
            }
        });
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorIcon {
    FocusExpand,
    FocusCollapse,
    Link,
    Image,
    PanelRight,
    Sliders,
    OutlineList,
    CloudCheck,
    Cloud,
    CloudAlert,
    Tag,
    Keyboard,
}

fn render_editor_icon(icon: EditorIcon) -> AnyView {
    let paths: &[&str] = match icon {
        EditorIcon::FocusExpand => &["M15 3h6v6", "M9 21H3v-6", "m21 3-7 7", "m3 21 7-7"],
        EditorIcon::FocusCollapse => &["M4 14h6v6", "M20 10h-6V4", "m14 10 7-7", "m3 21 7-7"],
        EditorIcon::Link => &[
            "M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71",
            "M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71",
        ],
        EditorIcon::Image => &[
            "M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
            "M11 9a2 2 0 1 1-4 0 2 2 0 0 1 4 0z",
            "m21 15-3.1-3.1a2 2 0 0 0-2.8 0L6 21",
        ],
        EditorIcon::PanelRight => &[
            "M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
            "M15 3v18",
        ],
        EditorIcon::Sliders => &[
            "M21 4h-7",
            "M10 4H3",
            "M21 12h-9",
            "M8 12H3",
            "M21 20h-5",
            "M12 20H3",
            "M14 2v4",
            "M8 10v4",
            "M16 18v4",
        ],
        EditorIcon::OutlineList => &[
            "M8 6h13",
            "M8 12h13",
            "M8 18h13",
            "M3 6h.01",
            "M3 12h.01",
            "M3 18h.01",
        ],
        EditorIcon::CloudCheck => &[
            "M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242",
            "m9 17 2 2 4-4",
        ],
        EditorIcon::Cloud => &["M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"],
        EditorIcon::CloudAlert => &[
            "M12 12v4",
            "M12 20h.01",
            "M17 18h.5a1 1 0 0 0 0-9h-1.79A7 7 0 1 0 7 17.708",
        ],
        EditorIcon::Tag => &[
            "M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z",
            "M7.5 7.5h.01",
        ],
        EditorIcon::Keyboard => &[
            "M10 8h.01",
            "M12 12h.01",
            "M14 8h.01",
            "M16 12h.01",
            "M18 8h.01",
            "M6 8h.01",
            "M7 16h10",
            "M8 12h.01",
            "M2 6h20v12H2z",
        ],
    };
    view! {
        <svg
            class="vk-editor-glyph"
            width="20"
            height="20"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="1.9"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
            focusable="false"
        >
            {paths.iter().map(|d| view! { <path d=*d /> }).collect_view()}
        </svg>
    }
    .into_any()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DraftActionIcon {
    Save,
    Check,
    Clock,
    Spin,
}

impl DraftActionIcon {
    fn id(self) -> &'static str {
        match self {
            Self::Save => "save",
            Self::Check => "check",
            Self::Clock => "clock",
            Self::Spin => "spin",
        }
    }

    /// 24-unit stroke paths of the draft save action.
    fn paths(self) -> &'static [&'static str] {
        match self {
            Self::Save => &[
                "M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
                "M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7",
                "M7 3v4a1 1 0 0 0 1 1h7",
            ],
            Self::Check => &["M5 12l5 5L20 7"],
            Self::Clock => &["M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z", "M12 7v5l3.5 2"],
            Self::Spin => &[],
        }
    }
}

fn render_draft_action_icon(icon: DraftActionIcon) -> AnyView {
    if icon == DraftActionIcon::Spin {
        return view! { <vink_ui::LoadingView size=vink_ui::LoadingSize::Sm tone=vink_ui::LoadingTone::Inherit /> }.into_any();
    }
    view! {
        <svg
            class="vk-draft-action-icon"
            width="18"
            height="18"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
            focusable="false"
        >
            {icon.paths().iter().map(|d| view! { <path d=*d /> }).collect_view()}
        </svg>
    }
    .into_any()
}

fn save_request(expected_version: i64, source: &str) -> crate::contract::SaveDraftRequest {
    crate::contract::SaveDraftRequest {
        expected_version,
        title: None,
        document: crate::document::markdown_document(source),
    }
}

fn remember_scroll(page_scroll: StoredValue<f64>) {
    #[cfg(feature = "browser")]
    page_scroll.set_value(window().scroll_y().unwrap_or_default());
    #[cfg(not(feature = "browser"))]
    let _ = page_scroll;
}

fn restore_scroll(page_scroll: StoredValue<f64>) {
    #[cfg(feature = "browser")]
    if let Some(y) = page_scroll.try_get_value() {
        window().scroll_to_with_x_and_y(window().scroll_x().unwrap_or_default(), y);
    }
    #[cfg(not(feature = "browser"))]
    let _ = page_scroll;
}

/// What the server holds for the text: the save details and the text conflict dialog.
fn text_detail(status: SaveStatus, pending_newer: bool) -> String {
    match status {
        SaveStatus::Saved { version: 0 } => "Chưa tạo bản nháp.".into(),
        SaveStatus::Saved { version } => {
            format!("Đã lưu bản nháp phiên bản {version} trên máy chủ.")
        }
        SaveStatus::Saving if pending_newer => {
            "Đang chờ máy chủ xác nhận bản đã gửi. Đã gõ thêm chữ mới trong lúc lưu; phần mới vẫn cần được lưu tiếp.".into()
        }
        SaveStatus::Saving => {
            "Đang chờ máy chủ xác nhận bản nháp đã gửi. Chữ gõ thêm vẫn cần được lưu.".into()
        }
        SaveStatus::Unsaved => "Thay đổi chữ trên trang này chưa được lưu lên máy chủ.".into(),
        SaveStatus::Conflict { server_version } => format!(
            "Máy chủ đang ở phiên bản {server_version}. Nội dung đang viết chưa được lưu vào bản đó."
        ),
        SaveStatus::Failed(failure) => failure_detail(failure),
    }
}

fn failure_detail(failure: Failure) -> String {
    let uncertainty = if crate::tag_state::uncertain(failure) {
        " Máy chủ chưa xác nhận."
    } else {
        ""
    };
    format!(
        "{}{uncertainty} Nội dung còn trên trang này; chưa có bản khôi phục tự động.",
        failure_reason(failure)
    )
}

fn failure_short_label(failure: Failure) -> &'static str {
    match failure {
        Failure::Offline => "Mất kết nối",
        Failure::Network | Failure::Unexpected => "Chưa rõ đã lưu",
        Failure::Unavailable => "Máy chủ lỗi",
        Failure::Unauthenticated => "Phiên hết hạn",
        Failure::Forbidden | Failure::NotFound | Failure::Invalid => "Bị từ chối",
        Failure::InvalidTitle => "Tiêu đề cần sửa",
        Failure::ImageUnusable => "Ảnh cần bỏ",
    }
}

pub(crate) fn failure_reason(failure: Failure) -> &'static str {
    match failure {
        Failure::Offline => "Trình duyệt báo mất kết nối.",
        Failure::Network => "Mất phản hồi từ máy chủ; chưa rõ bản nháp đã được lưu hay chưa.",
        Failure::Unavailable => "Máy chủ tạm không phục vụ.",
        Failure::Unauthenticated => {
            "Phiên đăng nhập đã hết nên chưa lưu được. Hãy đăng nhập lại ở mục Tôi trong một thẻ khác rồi lưu lại."
        }
        Failure::Forbidden => "Yêu cầu bị từ chối.",
        Failure::NotFound => "Không tìm thấy bản nháp.",
        Failure::Invalid => "Nội dung không hợp lệ.",
        Failure::InvalidTitle => "Tiêu đề chưa hợp lệ.",
        Failure::ImageUnusable => "Có ảnh không dùng được trong bài. Hãy bỏ ảnh được đánh dấu.",
        Failure::Unexpected => "Phản hồi không xác định; chưa rõ bản nháp đã được lưu hay chưa.",
    }
}

fn leave_message(
    stage: Option<LeaveStage<DraftTicket>>,
    status: SaveStatus,
    tags: Option<&TagStatus>,
    (text_unsaved, tags_unsaved): (bool, bool),
) -> String {
    let tags_not_saved = match tags {
        Some(TagStatus::Conflict { .. }) => Some(
            "Thẻ đã đổi ở nơi khác. Không thể lưu đè từ đây. Ở lại để chọn thẻ cần giữ."
                .to_string(),
        ),
        Some(TagStatus::Refused(_)) => Some(
            "Thẻ chưa lưu được: máy chủ từ chối một thẻ. Ở lại để bỏ hoặc thay thẻ đó.".to_string(),
        ),
        Some(TagStatus::Failed(failure)) => Some(format!(
            "Thẻ chưa lưu được. {} Lựa chọn vẫn còn trên trang này.",
            tag_failure_reason(*failure)
        )),
        _ => None,
    };
    let not_saved = match status {
        SaveStatus::Conflict { .. } => {
            "Có bản mới trên máy chủ. Ở lại để lưu đè hoặc xử lý xung đột.".into()
        }
        SaveStatus::Failed(failure) => format!(
            "Chưa lưu được. {} Chữ vẫn còn trên trang này.",
            failure_reason(failure)
        ),
        _ => tags_not_saved
            .clone()
            .unwrap_or_else(|| "Chữ vẫn còn trên trang này.".into()),
    };
    let blocked = matches!(status, SaveStatus::Failed(_) | SaveStatus::Conflict { .. })
        || tags_not_saved.is_some();
    match stage {
        Some(LeaveStage::Saving { .. }) => {
            "Đang lưu… Trang sẽ rời khi máy chủ xác nhận bản mới nhất.".into()
        }
        Some(LeaveStage::Choosing {
            notice: Some(LeaveNotice::NewerEdits),
        }) => "Đã lưu, nhưng còn thay đổi mới hơn chưa lưu. Lưu tiếp rồi rời, hoặc ở lại.".into(),
        Some(LeaveStage::Choosing {
            notice: Some(LeaveNotice::NotSaved),
        }) => not_saved,
        _ if blocked => not_saved,
        _ if tags_unsaved && !text_unsaved => "Thẻ đã chọn chưa lưu.".into(),
        _ if tags_unsaved => "Chữ và thẻ đã chọn chưa lưu.".into(),
        _ => "Bạn có thay đổi chưa lưu.".into(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecoveryTarget {
    Title,
    TextConflict,
    TagConflict,
    TagRefused,
    TagLoad,
    Picture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SaveSlotAction {
    None,
    Save {
        label: &'static str,
        pending: bool,
        icon: DraftActionIcon,
    },
    /// Nothing to send. A press writes nothing and only confirms.
    Idle,
    Retry {
        label: &'static str,
        pending: bool,
        icon: DraftActionIcon,
    },
    Recover {
        label: &'static str,
        target: RecoveryTarget,
    },
}

impl SaveSlotAction {
    const SAVE: Self = Self::Save {
        label: "Lưu",
        pending: false,
        icon: DraftActionIcon::Save,
    };
}

/// The one save and send button of the page (#1435).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TopButton {
    label: &'static str,
    icon: DraftActionIcon,
    /// Something is there to send; a tonal button only confirms or waits.
    filled: bool,
    pending: bool,
    /// What a press does. Recovery of the draft itself is always a draft save.
    action: Action,
}

/// One label from two owners: what the draft still needs (`slot`) and what the author chose for
/// its audience (`action`). A running command speaks first, then taking the work back from
/// readers, then a problem of the draft; only then the ordinary actions. `None`: the slot offers
/// a jump to the problem in the same place.
fn project_top_button(
    slot: &SaveSlotView,
    action: Action,
    progress: Option<&'static str>,
    confirms_saved: bool,
) -> Option<TopButton> {
    let send = |label, icon| TopButton {
        label,
        icon,
        filled: true,
        pending: false,
        action,
    };
    if let Some(label) = progress {
        return Some(TopButton {
            pending: true,
            ..send(label, DraftActionIcon::Spin)
        });
    }
    if action != Action::Withdraw && slot.state.problem().is_some() || action == Action::Draft {
        let draft = |label, icon, filled, pending| TopButton {
            label,
            icon,
            filled,
            pending,
            action: Action::Draft,
        };
        return match slot.action {
            SaveSlotAction::Recover { .. } => None,
            SaveSlotAction::Save {
                label,
                pending,
                icon,
            } => Some(draft(label, icon, true, pending)),
            SaveSlotAction::Retry {
                label,
                pending,
                icon,
            } => Some(draft(label, icon, false, pending)),
            SaveSlotAction::Idle | SaveSlotAction::None if confirms_saved => {
                Some(draft("Đã lưu", DraftActionIcon::Check, false, false))
            }
            SaveSlotAction::Idle | SaveSlotAction::None => Some(draft(
                Action::Draft.label(),
                DraftActionIcon::Save,
                false,
                false,
            )),
        };
    }
    Some(match action {
        Action::Waiting => TopButton {
            filled: false,
            ..send(action.label(), DraftActionIcon::Clock)
        },
        Action::Live => TopButton {
            filled: false,
            ..send(action.label(), DraftActionIcon::Check)
        },
        _ => send(action.label(), DraftActionIcon::Save),
    })
}

/// Two delayed retries per outage. An online event wakes the same scheduler
/// (including its idle, composition, scope and leave guards). Typing does not
/// buy another retry. A confirmed recovery clears the budget.
#[cfg(feature = "browser")]
fn retry_permit(session: RwSignal<DraftSession>) -> RwSignal<bool> {
    let permit = RwSignal::new(false);
    let attempts = StoredValue::new(0_usize);
    let failed = Memo::new(move |_| session.with(DraftSession::needs_retry));
    let idle = Memo::new(move |_| session.with(|s| s.in_flight().is_empty()));
    let online = window_event_listener(leptos::ev::online, move |_| {
        if failed.get_untracked() {
            permit.set(true);
        }
    });
    on_cleanup(move || online.remove());
    Effect::new(move |_| {
        if !failed.get() {
            permit.set(false);
            if idle.get() {
                attempts.set_value(0);
            }
            return;
        }
        if permit.get() || !window().navigator().on_line() {
            return;
        }
        if let Some(seconds) = [4, 12].get(attempts.get_value())
            && let Ok(timer) = set_timeout_with_handle(
                move || {
                    if window().navigator().on_line() && failed.try_get_untracked() == Some(true) {
                        attempts.update_value(|n| *n += 1);
                        permit.try_set(true);
                    }
                },
                std::time::Duration::from_secs(*seconds),
            )
        {
            on_cleanup(move || timer.clear());
        }
    });
    permit
}

/// How long after the last edit the autosave timer owns an unsaved change silently.
#[cfg(feature = "browser")]
const QUIET_AUTOSAVE_GRACE: std::time::Duration = std::time::Duration::from_millis(5000);
/// An autosave send slower than this shows “Đang lưu”; quicker ones finish without a flash.
#[cfg(feature = "browser")]
const QUIET_AUTOSAVE_SLOW: std::time::Duration = std::time::Duration::from_millis(1200);

/// How long “Đã lưu” answers a press that had nothing to send.
#[cfg(feature = "browser")]
const SAVED_HINT: std::time::Duration = std::time::Duration::from_millis(2000);

#[derive(Debug, Clone, PartialEq, Eq)]
struct SaveSlotFacts {
    text: SaveStatus,
    text_pending_newer: bool,
    tags: Option<TagStatus>,
    tags_read: TagLoad,
    tags_pending_newer: bool,
    first_send: bool,
    /// The autosave timer owns the current text change: either an edit it will send soon or a
    /// send it started that is not yet slow. Problems and explicit actions are never quiet.
    quiet_autosave: bool,
    /// An image reference is in the text and no confirmed version links the image yet.
    unlinked_picture: bool,
}

/// A 422 without IDs rejects a newly malformed destination. A legacy reference
/// already present in the confirmed draft must not block edits around it.
#[cfg(any(feature = "browser", test))]
fn malformed_additions(sent: &str, confirmed: &str) -> Vec<String> {
    use vink_markdown_text::media::media_references;
    let old = media_references(confirmed).malformed;
    media_references(sent)
        .malformed
        .into_iter()
        .filter(|target| !old.contains(target))
        .collect()
}

const UNLINKED_PICTURE: &str = "Ảnh chưa được lưu vào bản nháp.";

#[derive(Debug, Clone, PartialEq, Eq)]
struct SaveSlotView {
    /// Empty when nothing needs the author: clean, tags still loading, or quiet autosave.
    /// The live region stays mounted and `state` keeps the truth.
    status_text: String,
    state: SaveSlotState,
    #[cfg_attr(not(test), allow(dead_code))]
    detail_text: String,
    action: SaveSlotAction,
}

impl SaveSlotFacts {
    fn from_session(session: &DraftSession, tags_read: TagLoad, quiet_autosave: bool) -> Self {
        Self {
            text: session.text.status(),
            text_pending_newer: session.text.has_pending_newer_edits(),
            tags: session.tag_status(),
            tags_read,
            tags_pending_newer: session
                .tags
                .as_ref()
                .is_some_and(|t| t.has_pending_newer_selection()),
            first_send: session.text.acknowledged_version() == 0,
            quiet_autosave,
            unlinked_picture: session.pictures.unlinked() > 0,
        }
    }
}

#[cfg(feature = "browser")]
fn active_element_id_is(id: &str) -> bool {
    document().active_element().is_some_and(|el| el.id() == id)
}

#[cfg(feature = "browser")]
fn sync_save_slot_focus(
    was_save_focused: bool,
    session: RwSignal<DraftSession>,
    tag_load: RwSignal<TagLoad>,
) {
    if !was_save_focused {
        return;
    }
    request_animation_frame(move || {
        let doc = document();
        if doc.get_element_by_id("save").is_some()
            || doc
                .active_element()
                .is_some_and(|el| !el.tag_name().eq_ignore_ascii_case("BODY"))
        {
            return;
        }
        // Resolve the active slot after DOM updates. A disposed editor cannot hand off focus
        // to a different draft, and intervening edits may have changed the destination.
        let Some(next_action) = session.try_with_untracked(|s| {
            let tags_read = tag_load.try_get_untracked().unwrap_or(TagLoad::Loading);
            project_save_slot(&SaveSlotFacts::from_session(s, tags_read, false)).action
        }) else {
            return;
        };
        // Only a jump to the problem replaces the button; every other state keeps it.
        let target_selector =
            matches!(next_action, SaveSlotAction::Recover { .. }).then_some("#save-recovery-jump");
        crate::shell::focus_without_scroll(
            target_selector.and_then(|sel| doc.query_selector(sel).ok().flatten()),
        );
    });
}

fn project_save_slot(facts: &SaveSlotFacts) -> SaveSlotView {
    let tag_detail = match (&facts.tags, facts.tags_read, facts.tags_pending_newer) {
        (Some(tags), _, true) => format!(
            "{} Đã chọn thẻ khác trong lúc chờ; lựa chọn mới nhất vẫn cần được lưu tiếp.",
            tag_status_detail(tags)
        ),
        (Some(tags), _, false) => tag_status_detail(tags),
        (None, TagLoad::Loading, _) => "Đang tải thông tin thẻ từ máy chủ.".into(),
        (None, TagLoad::Ready, _) => "Chưa có thông tin thẻ.".into(),
        (None, TagLoad::Failed(_), _) => {
            "Không tải được thông tin thẻ từ máy chủ; kiểm tra mục Tùy chọn bài viết.".into()
        }
    };
    // Every state except "all saved" reports both parts in the details.
    let detail = format!(
        "{} {tag_detail}",
        text_detail(facts.text, facts.text_pending_newer)
    );

    use SaveSlotAction::{Recover, Retry, Save};
    let text_dirty = facts.text == SaveStatus::Unsaved;
    let save = SaveSlotAction::SAVE;
    let retry = Retry {
        label: "Thử lưu lại",
        pending: false,
        icon: DraftActionIcon::Save,
    };
    let tags_only = match facts.tags {
        Some(TagStatus::Unsaved) => Some(Save {
            label: "Lưu thẻ",
            pending: false,
            icon: DraftActionIcon::Save,
        }),
        Some(TagStatus::Failed(_)) => Some(Retry {
            label: "Thử lưu lại thẻ",
            pending: false,
            icon: DraftActionIcon::Save,
        }),
        _ => None,
    };
    let recover = |label, target| Recover { label, target };
    // No progress flash for either part. A failure, conflict or pending
    // tag read is never hidden by a quiet edit in the other part.
    let quiet = facts.quiet_autosave
        && matches!(
            facts.text,
            SaveStatus::Unsaved | SaveStatus::Saving | SaveStatus::Saved { .. }
        )
        && matches!(
            facts.tags,
            Some(TagStatus::Saved { .. } | TagStatus::Unsaved | TagStatus::Saving)
        );
    let (status_text, state, action) = match (&facts.text, &facts.tags) {
        (SaveStatus::Saved { version: 0 }, Some(TagStatus::Unsaved)) => (
            "Chưa có nội dung để lưu.",
            SaveSlotState::Unsaved,
            SaveSlotAction::None,
        ),
        (SaveStatus::Saving, _) | (_, Some(TagStatus::Saving)) if quiet => {
            ("", SaveSlotState::Saving, SaveSlotAction::Idle)
        }
        (SaveStatus::Unsaved, _) | (_, Some(TagStatus::Unsaved)) if quiet => {
            ("", SaveSlotState::Unsaved, save)
        }
        (SaveStatus::Saving, _) | (_, Some(TagStatus::Saving)) => (
            "Đang lưu",
            SaveSlotState::Saving,
            Save {
                label: "Đang lưu…",
                pending: true,
                icon: DraftActionIcon::Spin,
            },
        ),
        (SaveStatus::Conflict { .. }, _) => {
            let action =
                tags_only.unwrap_or(recover("Xử lý xung đột", RecoveryTarget::TextConflict));
            ("Xung đột", SaveSlotState::Conflict, action)
        }
        (_, Some(TagStatus::Conflict { .. })) => {
            let action = if text_dirty {
                Save {
                    label: "Lưu chữ",
                    pending: false,
                    icon: DraftActionIcon::Save,
                }
            } else {
                recover("Xử lý xung đột thẻ", RecoveryTarget::TagConflict)
            };
            ("Xung đột", SaveSlotState::Conflict, action)
        }
        (SaveStatus::Failed(reason), _) | (_, Some(TagStatus::Failed(reason))) => {
            let action = match facts.text {
                SaveStatus::Failed(Failure::InvalidTitle) => {
                    tags_only.unwrap_or(recover("Sửa tiêu đề", RecoveryTarget::Title))
                }
                SaveStatus::Failed(Failure::ImageUnusable) => {
                    tags_only.unwrap_or(recover("Xem ảnh lỗi", RecoveryTarget::Picture))
                }
                SaveStatus::Unsaved => save,
                _ => retry,
            };
            let label = failure_short_label(*reason);
            let problem = if crate::tag_state::uncertain(*reason) {
                SaveSlotProblem::Uncertain
            } else {
                SaveSlotProblem::Rejected
            };
            (label, SaveSlotState::Failed(problem), action)
        }
        (_, Some(TagStatus::Refused(_))) => {
            let action = if text_dirty {
                Save {
                    label: "Lưu chữ",
                    pending: false,
                    icon: DraftActionIcon::Save,
                }
            } else {
                recover("Kiểm tra thẻ", RecoveryTarget::TagRefused)
            };
            (
                "Thẻ bị từ chối",
                SaveSlotState::Failed(SaveSlotProblem::Refused),
                action,
            )
        }
        (_, None) if let TagLoad::Failed(reason) = facts.tags_read => {
            let action = if text_dirty {
                save
            } else {
                recover("Kiểm tra tải thẻ", RecoveryTarget::TagLoad)
            };
            // A failed read never implies an unconfirmed write.
            let label = match reason {
                Failure::Network | Failure::Unexpected | Failure::InvalidTitle => "Lỗi tải thẻ",
                other => failure_short_label(other),
            };
            (
                label,
                SaveSlotState::Failed(SaveSlotProblem::Partial),
                action,
            )
        }
        (SaveStatus::Unsaved, _) | (_, Some(TagStatus::Unsaved)) => {
            ("Chưa lưu", SaveSlotState::Unsaved, save)
        }
        (SaveStatus::Saved { version: 0 }, None | Some(TagStatus::Saved { .. })) => {
            ("", SaveSlotState::New, SaveSlotAction::None)
        }
        // The words are saved and an image in them is not: that is not a success to stay silent on.
        (SaveStatus::Saved { .. }, _) if facts.unlinked_picture => (
            UNLINKED_PICTURE,
            SaveSlotState::Unsaved,
            SaveSlotAction::None,
        ),
        // Success is silent: no readout, icon or announcement; the details keep the version.
        (SaveStatus::Saved { .. }, Some(TagStatus::Saved { .. })) => {
            ("", SaveSlotState::Saved, SaveSlotAction::Idle)
        }
        // Saved text while tags load has nothing unsaved to report; a failed load is above.
        (_, None) => ("", SaveSlotState::Loading, SaveSlotAction::Idle),
    };
    SaveSlotView {
        status_text: status_text.into(),
        state,
        detail_text: detail,
        action,
    }
}

/// The short tag state shown in “Tùy chọn bài viết”; confirmed tags need no label (#593 AC-12).
pub(crate) fn tag_status_label(status: &TagStatus) -> Option<&'static str> {
    Some(match status {
        TagStatus::Saved { .. } => return None,
        TagStatus::Unsaved => "Chưa lưu thẻ",
        TagStatus::Saving => "Đang lưu thẻ…",
        TagStatus::Conflict { .. } => "Thẻ đã đổi ở nơi khác",
        TagStatus::Failed(failure) if crate::tag_state::uncertain(*failure) => {
            "Chưa xác nhận lưu thẻ"
        }
        TagStatus::Failed(_) | TagStatus::Refused(_) => "Thẻ chưa lưu được",
    })
}

pub(crate) fn tag_status_detail(status: &TagStatus) -> String {
    match status {
        TagStatus::Saved { .. } => "Thẻ đã lưu.".into(),
        TagStatus::Unsaved => "Thẻ có thay đổi chưa lưu.".into(),
        TagStatus::Saving => "Đang chờ máy chủ xác nhận thẻ đã gửi.".into(),
        TagStatus::Conflict { .. } => {
            "Thẻ đã được lưu khác ở nơi khác; chưa ghi đè lựa chọn nào.".into()
        }
        TagStatus::Refused(refusal) => crate::ui::adapters::tag_refusal_text(refusal),
        TagStatus::Failed(failure) => format!(
            "{} Lựa chọn còn trên trang này.",
            tag_failure_reason(*failure)
        ),
    }
}

pub(crate) fn tag_failure_reason(failure: Failure) -> &'static str {
    match failure {
        Failure::Network => "Mất phản hồi từ máy chủ; chưa rõ thẻ đã được lưu hay chưa.",
        Failure::Unexpected => "Phản hồi không xác định; chưa rõ thẻ đã được lưu hay chưa.",
        other => failure_reason(other),
    }
}

#[cfg(feature = "browser")]
pub(crate) fn failure(error: &ApiError) -> Failure {
    match error {
        ApiError::Network if !window().navigator().on_line() => Failure::Offline,
        ApiError::Network => Failure::Network,
        ApiError::Unavailable => Failure::Unavailable,
        ApiError::Unauthenticated => Failure::Unauthenticated,
        ApiError::Forbidden => Failure::Forbidden,
        ApiError::NotFound => Failure::NotFound,
        ApiError::Invalid { .. } | ApiError::InvalidSubmission { .. } => Failure::Invalid,
        ApiError::ImagesUnusable { .. } => Failure::ImageUnusable,
        // Draft routes never answer the discussion or endorsement codes; treat them like any
        // unexpected reply.
        ApiError::VersionConflict { .. }
        | ApiError::CommentsClosed
        | ApiError::TargetUnavailable
        | ApiError::KeyReused
        | ApiError::AuthorSuspended
        | ApiError::CommentRemoved
        | ApiError::SelfEndorsement
        | ApiError::EndorsementNotPermitted
        | ApiError::EndorsementConflict { .. }
        | ApiError::RevisionChanged { .. }
        | ApiError::TagConflict { .. }
        | ApiError::TagRefused(_)
        | ApiError::SnapshotConflict { .. }
        | ApiError::GenerationConflict { .. }
        | ApiError::RevisionRejected
        | ApiError::UnknownRevision
        | ApiError::WorkUnavailable
        | ApiError::SelfFollow
        | ApiError::RelationshipListPrivate
        | ApiError::ProfileGone
        | ApiError::FollowActorUnavailable
        | ApiError::FollowConflict { .. }
        | ApiError::FollowKeyReused
        | ApiError::CollectionLimit
        | ApiError::SavedWorksLimit
        | ApiError::HandleRefused(_)
        | ApiError::Unexpected { .. } => Failure::Unexpected,
    }
}

/// The primitive uses aria-disabled and retains focus; the application still guards effects.
fn blocked(disabled: bool) -> ActionState {
    if disabled {
        ActionState::Disabled { reason: None }
    } else {
        ActionState::Enabled
    }
}

#[cfg(test)]
mod editor_presentation_tests {
    use super::*;
    use crate::desk_state::EditorSession;
    use crate::tag_state::TagStatus;

    /// Facts with no newer edits pending, a ready tag read and a draft past its first send.
    fn facts(text: SaveStatus, tags: Option<TagStatus>) -> SaveSlotFacts {
        SaveSlotFacts {
            text,
            text_pending_newer: false,
            tags,
            tags_read: TagLoad::Ready,
            tags_pending_newer: false,
            first_send: false,
            quiet_autosave: false,
            unlinked_picture: false,
        }
    }

    /// The bar as the toolbar shows it; tags are still loading when none are given.
    fn slot_view(text: SaveStatus, tags: Option<&TagStatus>) -> SaveSlotView {
        project_save_slot(&SaveSlotFacts {
            tags_read: if tags.is_some() {
                TagLoad::Ready
            } else {
                TagLoad::Loading
            },
            ..facts(text, tags.cloned())
        })
    }

    #[test]
    fn toolbar_summarizes_both_resources_and_keeps_versions_in_details() {
        let saved_tags = TagStatus::Saved { version: 2 };
        let text = SaveStatus::Saved { version: 7 };
        assert_eq!(slot_view(text, Some(&saved_tags)).status_text, "");
        assert_eq!(
            slot_view(text, Some(&saved_tags)).state,
            SaveSlotState::Saved
        );
        assert_eq!(
            slot_view(text, None).status_text,
            "",
            "saved text while tags load reports nothing unsaved"
        );
        assert_eq!(slot_view(text, None).state, SaveSlotState::Loading);
        assert_eq!(
            slot_view(text, Some(&TagStatus::Unsaved)).status_text,
            "Chưa lưu",
            "a tag-only change names the partial state truthfully"
        );
        assert_eq!(
            slot_view(text, Some(&TagStatus::Saving)).state,
            SaveSlotState::Saving
        );
        assert_eq!(
            slot_view(text, Some(&TagStatus::Failed(Failure::Network))).status_text,
            "Chưa rõ đã lưu"
        );
        assert_eq!(
            slot_view(text, Some(&TagStatus::Failed(Failure::Unauthenticated))).status_text,
            "Phiên hết hạn"
        );
        // Text conflict keeps conflict priority while still naming dirty tags truthfully.
        let conflict = SaveStatus::Conflict { server_version: 9 };
        assert_eq!(
            slot_view(conflict, Some(&TagStatus::Unsaved)).status_text,
            "Xung đột"
        );
        assert_eq!(
            slot_view(conflict, Some(&saved_tags)).status_text,
            "Xung đột"
        );
        let detail = slot_view(text, Some(&TagStatus::Unsaved)).detail_text;
        assert!(detail.contains("phiên bản 7") && detail.contains("Thẻ có thay đổi chưa lưu."));
        assert!(
            !slot_view(text, Some(&saved_tags))
                .detail_text
                .contains("phiên bản 2")
        );
    }

    #[test]
    fn unified_save_slot_projection_covers_clean_partial_pending_refused_and_conflict() {
        use crate::contract::{TagRefusal, TagRefusalCode};
        use crate::tag_state::Selection;

        let saved_tags = TagStatus::Saved { version: 2 };
        let refused = TagStatus::Refused(TagRefusal {
            code: TagRefusalCode::Retired,
            field: Some("themes".into()),
            tag_id: Some("ky-uc".into()),
            successor_id: None,
        });

        // Clean state: a quiet “Lưu” with nothing to send, explicit server explanation, no local/device save claim.
        let clean = project_save_slot(&facts(
            SaveStatus::Saved { version: 5 },
            Some(saved_tags.clone()),
        ));
        assert_eq!(clean.action, SaveSlotAction::Idle);
        assert_eq!(clean.state, SaveSlotState::Saved);
        assert!(clean.detail_text.contains("phiên bản 5"));
        assert!(clean.detail_text.contains("trên máy chủ"));
        assert!(
            !clean.detail_text.contains("Đã lưu trên máy")
                && !clean.detail_text.contains("trên thiết bị")
        );

        // Failed tag catalog/draft load while text saved is disclosed truthfully in detail.
        let tag_load_failed = project_save_slot(&SaveSlotFacts {
            tags_read: TagLoad::Failed(Failure::Unavailable),
            ..facts(SaveStatus::Saved { version: 5 }, None)
        });
        assert_eq!(
            tag_load_failed.action,
            SaveSlotAction::Recover {
                label: "Kiểm tra tải thẻ",
                target: RecoveryTarget::TagLoad,
            }
        );
        assert_eq!(tag_load_failed.status_text, "Máy chủ lỗi");
        let tag_load_network_failed = project_save_slot(&SaveSlotFacts {
            tags_read: TagLoad::Failed(Failure::Network),
            ..facts(SaveStatus::Saved { version: 5 }, None)
        });
        assert_eq!(tag_load_network_failed.status_text, "Lỗi tải thẻ");

        // Text dirty + tags saved vs tags dirty + text saved vs both dirty.
        let text_only = project_save_slot(&facts(SaveStatus::Unsaved, Some(saved_tags.clone())));
        assert_eq!(text_only.status_text, "Chưa lưu");
        assert_eq!(
            text_only.action,
            SaveSlotAction::Save {
                label: "Lưu",
                pending: false,
                icon: DraftActionIcon::Save,
            }
        );

        let both_dirty = project_save_slot(&facts(SaveStatus::Unsaved, Some(TagStatus::Unsaved)));
        assert_eq!(both_dirty.status_text, "Chưa lưu");
        assert_eq!(both_dirty.state, SaveSlotState::Unsaved);

        // Pending with newer local edits while saving keeps newer edit truth visible.
        let pending_newer = project_save_slot(&SaveSlotFacts {
            text_pending_newer: true,
            ..facts(SaveStatus::Saving, Some(saved_tags.clone()))
        });
        assert_eq!(pending_newer.state, SaveSlotState::Saving);
        assert_eq!(pending_newer.status_text, "Đang lưu");
        assert!(pending_newer.detail_text.contains("gõ thêm chữ mới"));

        // Refused tags with clean text routes directly to tag fix, never offering fake Save/retry.
        let refused_clean_text = project_save_slot(&facts(
            SaveStatus::Saved { version: 5 },
            Some(refused.clone()),
        ));
        assert_eq!(
            refused_clean_text.action,
            SaveSlotAction::Recover {
                label: "Kiểm tra thẻ",
                target: RecoveryTarget::TagRefused,
            }
        );
        assert_eq!(refused_clean_text.status_text, "Thẻ bị từ chối");
        assert_eq!(
            refused_clean_text.state,
            SaveSlotState::Failed(SaveSlotProblem::Refused)
        );

        // Refused tags with dirty text offers saving text only.
        let refused_dirty_text = project_save_slot(&facts(SaveStatus::Unsaved, Some(refused)));
        assert_eq!(
            refused_dirty_text.action,
            SaveSlotAction::Save {
                label: "Lưu chữ",
                pending: false,
                icon: DraftActionIcon::Save,
            }
        );

        // Tag conflict with clean text routes to tag conflict recovery; text conflict routes to text recovery.
        let tag_conflict = project_save_slot(&facts(
            SaveStatus::Saved { version: 5 },
            Some(TagStatus::Conflict {
                server_version: 3,
                stored: Selection::default(),
            }),
        ));
        assert_eq!(
            tag_conflict.action,
            SaveSlotAction::Recover {
                label: "Xử lý xung đột thẻ",
                target: RecoveryTarget::TagConflict,
            }
        );

        let text_conflict = project_save_slot(&facts(
            SaveStatus::Conflict { server_version: 9 },
            Some(saved_tags),
        ));
        assert_eq!(
            text_conflict.action,
            SaveSlotAction::Recover {
                label: "Xử lý xung đột",
                target: RecoveryTarget::TextConflict,
            }
        );
    }

    #[test]
    fn first_save_reads_the_same_as_every_later_one() {
        let send_idle = project_save_slot(&SaveSlotFacts {
            first_send: true,
            ..facts(SaveStatus::Unsaved, None)
        });
        assert_eq!(
            send_idle.action,
            SaveSlotAction::Save {
                label: "Lưu",
                pending: false,
                icon: DraftActionIcon::Save,
            }
        );

        let send_pending = project_save_slot(&SaveSlotFacts {
            first_send: true,
            ..facts(SaveStatus::Saving, None)
        });
        assert_eq!(send_pending.status_text, "Đang lưu");
        assert_eq!(
            send_pending.action,
            SaveSlotAction::Save {
                label: "Đang lưu…",
                pending: true,
                icon: DraftActionIcon::Spin,
            }
        );

        let subsequent_save = project_save_slot(&facts(SaveStatus::Unsaved, None));
        assert_eq!(
            subsequent_save.action,
            SaveSlotAction::Save {
                label: "Lưu",
                pending: false,
                icon: DraftActionIcon::Save,
            }
        );
    }

    #[test]
    fn one_button_names_what_a_press_does_in_every_state() {
        let saved = TagStatus::Saved { version: 1 };
        let clean = slot_view(SaveStatus::Saved { version: 4 }, Some(&saved));
        let dirty = slot_view(SaveStatus::Unsaved, Some(&saved));
        let saving = slot_view(SaveStatus::Saving, Some(&saved));
        let blank = project_save_slot(&SaveSlotFacts {
            first_send: true,
            ..facts(SaveStatus::Saved { version: 0 }, Some(saved.clone()))
        });
        let button = |slot: &SaveSlotView, action| {
            project_top_button(slot, action, None, false).expect("the button is always there")
        };
        for (slot, action, label, icon, filled, pending) in [
            (
                &blank,
                Action::Draft,
                "Lưu",
                DraftActionIcon::Save,
                false,
                false,
            ),
            (
                &blank,
                Action::Submit,
                "Lưu và gửi duyệt",
                DraftActionIcon::Save,
                true,
                false,
            ),
            (
                &dirty,
                Action::Draft,
                "Lưu",
                DraftActionIcon::Save,
                true,
                false,
            ),
            (
                &clean,
                Action::Draft,
                "Lưu",
                DraftActionIcon::Save,
                false,
                false,
            ),
            (
                &saving,
                Action::Draft,
                "Đang lưu…",
                DraftActionIcon::Spin,
                true,
                true,
            ),
            // A draft save on its way does not rename the button; the readout reports it.
            (
                &saving,
                Action::Submit,
                "Lưu và gửi duyệt",
                DraftActionIcon::Save,
                true,
                false,
            ),
            (
                &clean,
                Action::Submit,
                "Lưu và gửi duyệt",
                DraftActionIcon::Save,
                true,
                false,
            ),
            (
                &clean,
                Action::Waiting,
                "Đang chờ duyệt",
                DraftActionIcon::Clock,
                false,
                false,
            ),
            (
                &clean,
                Action::Live,
                "Đang công khai",
                DraftActionIcon::Check,
                false,
                false,
            ),
            (
                &dirty,
                Action::Withdraw,
                "Lưu và chuyển riêng tư",
                DraftActionIcon::Save,
                true,
                false,
            ),
        ] {
            let found = button(slot, action);
            assert_eq!(
                (
                    found.label,
                    found.icon,
                    found.filled,
                    found.pending,
                    found.action
                ),
                (label, icon, filled, pending, action),
            );
        }
        // Only the draft's own button answers a press that had nothing to save.
        let confirmed = |action| project_top_button(&clean, action, None, true).map(|b| b.label);
        assert_eq!(confirmed(Action::Draft), Some("Đã lưu"));
        assert_eq!(confirmed(Action::Submit), Some("Lưu và gửi duyệt"));
        // One press, one progress, whatever the draft is doing behind it.
        let running = project_top_button(&saving, Action::Submit, Some("Đang gửi duyệt…"), false)
            .expect("progress keeps the button");
        assert!(running.pending && running.label == "Đang gửi duyệt…");
    }

    #[test]
    fn a_problem_of_the_draft_comes_before_sending_but_never_before_a_withdrawal() {
        let saved = TagStatus::Saved { version: 1 };
        let lost = slot_view(SaveStatus::Failed(Failure::Network), Some(&saved));
        let conflict = slot_view(SaveStatus::Conflict { server_version: 9 }, Some(&saved));
        let retry = project_top_button(&lost, Action::Submit, None, false).unwrap();
        assert_eq!((retry.label, retry.action), ("Thử lưu lại", Action::Draft));
        // The jump to the conflict takes the button's place.
        assert_eq!(
            project_top_button(&conflict, Action::Submit, None, false),
            None
        );
        for slot in [&lost, &conflict] {
            assert_eq!(
                project_top_button(slot, Action::Withdraw, None, false).map(|b| b.label),
                Some("Lưu và chuyển riêng tư")
            );
        }
    }

    #[test]
    fn outline_item_tier_assigns_title_to_first_h1_and_caps_subheadings() {
        assert_eq!(
            outline_item_tier(1, true),
            ("vk-editor-outline__item vk-editor-outline__item--title", 0)
        );
        assert_eq!(
            outline_item_tier(2, false),
            ("vk-editor-outline__item vk-editor-outline__item--h2", 0)
        );
        assert_eq!(
            outline_item_tier(3, false),
            ("vk-editor-outline__item vk-editor-outline__item--sub", 1)
        );
        assert_eq!(
            outline_item_tier(4, false),
            ("vk-editor-outline__item vk-editor-outline__item--sub", 2)
        );
        assert_eq!(
            outline_item_tier(5, false),
            ("vk-editor-outline__item vk-editor-outline__item--sub", 3)
        );
        assert_eq!(
            outline_item_tier(6, false),
            ("vk-editor-outline__item vk-editor-outline__item--sub", 3)
        );
    }

    #[test]
    fn the_leave_dialog_says_which_part_is_unsaved_or_blocked() {
        let text = SaveStatus::Saved { version: 3 };
        let saved = TagStatus::Saved { version: 1 };
        assert!(
            leave_message(None, text, Some(&TagStatus::Unsaved), (false, true))
                .starts_with("Thẻ đã chọn")
        );
        assert!(
            leave_message(
                None,
                SaveStatus::Unsaved,
                Some(&TagStatus::Unsaved),
                (true, true)
            )
            .starts_with("Chữ và thẻ")
        );
        assert!(
            leave_message(None, SaveStatus::Unsaved, Some(&saved), (true, false))
                .starts_with("Bạn có thay đổi chưa lưu")
        );
        let notice = Some(LeaveStage::Choosing {
            notice: Some(LeaveNotice::NotSaved),
        });
        assert!(
            leave_message(
                notice,
                text,
                Some(&TagStatus::Failed(Failure::Unavailable)),
                (false, true)
            )
            .starts_with("Thẻ chưa lưu được.")
        );
        let stored = crate::tag_state::Selection::default();
        assert!(
            leave_message(
                None,
                text,
                Some(&TagStatus::Conflict {
                    server_version: 4,
                    stored
                }),
                (false, true)
            )
            .contains("Không thể lưu đè từ đây.")
        );
    }

    /// #593 AC-12: success is silent, but the state underneath stays truthful.
    #[test]
    fn clean_save_shows_no_readout_but_keeps_state_detail_and_focus_owner() {
        let clean = project_save_slot(&facts(
            SaveStatus::Saved { version: 4 },
            Some(TagStatus::Saved { version: 2 }),
        ));
        assert_eq!(clean.status_text, "");
        assert_eq!(clean.state, SaveSlotState::Saved);
        assert_eq!(clean.action, SaveSlotAction::Idle);
        assert!(clean.detail_text.contains("phiên bản 4 trên máy chủ"));
        assert_eq!(tag_status_label(&TagStatus::Saved { version: 2 }), None);
        assert_eq!(
            tag_status_label(&TagStatus::Unsaved),
            Some("Chưa lưu thẻ"),
            "unsaved tags still name themselves"
        );
    }

    /// Quiet autosave covers text and metadata the timer owns; explicit and abnormal states stay visible.
    #[test]
    fn quiet_autosave_covers_both_parts_but_never_a_problem() {
        let saved_tags = Some(TagStatus::Saved { version: 2 });
        let quiet = |text, tags: Option<TagStatus>, first_send| {
            project_save_slot(&SaveSlotFacts {
                first_send,
                quiet_autosave: true,
                ..facts(text, tags)
            })
        };

        let waiting = quiet(SaveStatus::Unsaved, saved_tags.clone(), false);
        assert_eq!(
            (waiting.status_text.as_str(), waiting.state),
            ("", SaveSlotState::Unsaved)
        );
        assert_eq!(
            waiting.action,
            SaveSlotAction::SAVE,
            "manual Lưu stays available while the timer waits"
        );
        assert!(waiting.detail_text.contains("chưa được lưu"));

        let sending = quiet(SaveStatus::Saving, saved_tags.clone(), false);
        assert_eq!(
            (sending.status_text.as_str(), sending.state),
            ("", SaveSlotState::Saving)
        );
        assert_eq!(
            sending.action,
            SaveSlotAction::Idle,
            "the button stays without a flash of progress"
        );

        // The same states without the quiet window are announced as before.
        let slow = project_save_slot(&facts(SaveStatus::Saving, saved_tags.clone()));
        assert_eq!(slow.status_text, "Đang lưu");
        assert!(matches!(
            slow.action,
            SaveSlotAction::Save { pending: true, .. }
        ));
        let blocked = project_save_slot(&facts(SaveStatus::Unsaved, saved_tags.clone()));
        assert_eq!(blocked.status_text, "Chưa lưu");

        // The first save keeps its private action while waiting.
        let first = quiet(SaveStatus::Unsaved, saved_tags.clone(), true);
        assert_eq!(first.status_text, "");
        assert_eq!(first.action, SaveSlotAction::SAVE);
        let first_pending = quiet(SaveStatus::Saving, saved_tags.clone(), true);
        assert_eq!(first_pending.status_text, "");

        for text in [SaveStatus::Saved { version: 1 }, SaveStatus::Unsaved] {
            assert_eq!(quiet(text, Some(TagStatus::Unsaved), false).status_text, "");
            assert_eq!(quiet(text, Some(TagStatus::Saving), false).status_text, "");
        }
        // Tag loading and every problem ignore the quiet window.
        for (text, tags, label) in [
            (SaveStatus::Unsaved, None, "Chưa lưu"),
            (
                SaveStatus::Failed(Failure::Network),
                saved_tags.clone(),
                "Chưa rõ đã lưu",
            ),
            (
                SaveStatus::Failed(Failure::Offline),
                saved_tags.clone(),
                "Mất kết nối",
            ),
            (
                SaveStatus::Conflict { server_version: 9 },
                saved_tags.clone(),
                "Xung đột",
            ),
            (
                SaveStatus::Unsaved,
                Some(TagStatus::Failed(Failure::Network)),
                "Chưa rõ đã lưu",
            ),
            (
                SaveStatus::Unsaved,
                Some(TagStatus::Conflict {
                    server_version: 3,
                    stored: crate::tag_state::Selection::new(None, Vec::new()),
                }),
                "Xung đột",
            ),
        ] {
            let view = quiet(text, tags.clone(), false);
            assert_eq!(view.status_text, label, "{text:?} / {tags:?}");
            assert_ne!(view.action, SaveSlotAction::None, "{text:?} / {tags:?}");
        }
    }

    #[test]
    fn compact_saved_status_keeps_only_the_acknowledged_version_in_detail() {
        let saved_tags = TagStatus::Saved { version: 1 };
        let mut session = EditorSession::loaded(6);
        session.edited();
        let ticket = session.begin_save().expect("edited snapshot");
        session.edited();
        session.save_succeeded(ticket, 7);
        assert_eq!(
            slot_view(session.status(), Some(&saved_tags)).status_text,
            "Chưa lưu"
        );
        assert!(!text_detail(session.status(), false).contains("Đã lưu"));
        let ticket = session.begin_save().expect("newer text still needs saving");
        session.save_succeeded(ticket, 8);
        assert_eq!(
            slot_view(session.status(), Some(&saved_tags)).status_text,
            ""
        );
        assert_eq!(
            text_detail(session.status(), false),
            "Đã lưu bản nháp phiên bản 8 trên máy chủ."
        );
    }

    #[test]
    fn a_refusal_without_ids_only_marks_new_malformed_references() {
        let old = "Mưa ![cũ](vink-media:cu)";
        let sent = format!("{old} ![mới](vink-media:sai) `![mã](vink-media:ma)`");
        assert_eq!(malformed_additions(&sent, old), ["vink-media:sai"]);
    }

    #[test]
    fn saved_words_with_an_unlinked_picture_are_not_reported_as_saved() {
        let saved_tags = TagStatus::Saved { version: 1 };
        let unlinked = SaveSlotFacts {
            unlinked_picture: true,
            ..facts(SaveStatus::Saved { version: 3 }, Some(saved_tags.clone()))
        };
        let view = project_save_slot(&unlinked);
        assert_eq!(view.status_text, UNLINKED_PICTURE);
        assert_eq!(view.state, SaveSlotState::Unsaved);
        assert_eq!(
            project_work_save_details(&unlinked).draft.note.as_deref(),
            Some(UNLINKED_PICTURE)
        );
        assert_eq!(
            slot_view(SaveStatus::Saved { version: 3 }, Some(&saved_tags)).status_text,
            ""
        );
    }

    #[test]
    fn unknown_rejected_and_conflict_have_distinct_truthful_recovery_copy() {
        let saved_tags = TagStatus::Saved { version: 1 };
        let expected_labels = [
            (Failure::Offline, "Mất kết nối"),
            (Failure::Network, "Chưa rõ đã lưu"),
            (Failure::Unexpected, "Chưa rõ đã lưu"),
            (Failure::Unavailable, "Máy chủ lỗi"),
            (Failure::Unauthenticated, "Phiên hết hạn"),
            (Failure::Forbidden, "Bị từ chối"),
            (Failure::NotFound, "Bị từ chối"),
            (Failure::Invalid, "Bị từ chối"),
            (Failure::InvalidTitle, "Tiêu đề cần sửa"),
            (Failure::ImageUnusable, "Ảnh cần bỏ"),
        ];
        for (failure, expected_label) in expected_labels {
            let view = slot_view(SaveStatus::Failed(failure), Some(&saved_tags));
            assert_eq!(view.status_text, expected_label, "{failure:?}");
            assert_eq!(
                view.state,
                SaveSlotState::Failed(if crate::tag_state::uncertain(failure) {
                    SaveSlotProblem::Uncertain
                } else {
                    SaveSlotProblem::Rejected
                }),
                "{failure:?}"
            );
            let expected_action = match failure {
                Failure::InvalidTitle => SaveSlotAction::Recover {
                    label: "Sửa tiêu đề",
                    target: RecoveryTarget::Title,
                },
                Failure::ImageUnusable => SaveSlotAction::Recover {
                    label: "Xem ảnh lỗi",
                    target: RecoveryTarget::Picture,
                },
                _ => SaveSlotAction::Retry {
                    label: "Thử lưu lại",
                    pending: false,
                    icon: DraftActionIcon::Save,
                },
            };
            assert_eq!(view.action, expected_action, "{failure:?}");
            let message = leave_message(
                None,
                SaveStatus::Failed(failure),
                Some(&saved_tags),
                (true, false),
            );
            assert!(message.starts_with("Chưa lưu được."), "{failure:?}");
        }
        for failure in [Failure::Network, Failure::Unavailable, Failure::Unexpected] {
            assert!(failure_detail(failure).contains("Máy chủ chưa xác nhận."));
        }
        for failure in [
            Failure::Unauthenticated,
            Failure::Forbidden,
            Failure::NotFound,
            Failure::Invalid,
            Failure::InvalidTitle,
            Failure::ImageUnusable,
        ] {
            assert!(failure_detail(failure).starts_with(failure_reason(failure)));
            assert!(!failure_detail(failure).contains("Máy chủ chưa xác nhận."));
        }
        for failure in [Failure::Network, Failure::Unauthenticated] {
            assert!(
                failure_detail(failure)
                    .contains("Nội dung còn trên trang này; chưa có bản khôi phục tự động.")
            );
        }
        let conflict = SaveStatus::Conflict { server_version: 9 };
        assert_eq!(
            slot_view(conflict, Some(&saved_tags)).status_text,
            "Xung đột"
        );
        assert!(text_detail(conflict, false).contains("phiên bản 9"));
        assert!(text_detail(conflict, false).contains("chưa được lưu vào bản đó"));
    }

    #[test]
    fn editor_layout_state_preserves_panel_state_across_focus_mode() {
        let mut state = EditorLayoutState::desktop_default();
        assert_eq!(
            state.effective_panel_state(EditorViewport::Desktop),
            "expanded"
        );

        // Collapse to rail, enter focus, exit focus -> rail is restored.
        state.toggle_panel();
        assert!(!state.panel_expanded);
        assert_eq!(state.effective_panel_state(EditorViewport::Desktop), "rail");

        state.toggle_focus();
        assert!(state.writing_focus);
        assert_eq!(
            state.effective_panel_state(EditorViewport::Desktop),
            "hidden"
        );

        state.toggle_focus();
        assert!(!state.writing_focus);
        assert!(!state.panel_expanded);
        assert_eq!(state.effective_panel_state(EditorViewport::Desktop), "rail");

        // Open Outline tab directly from rail.
        state.open_tab(EditorPanelTab::Outline);
        assert!(state.panel_expanded);
        assert_eq!(state.panel_tab, EditorPanelTab::Outline);
        assert_eq!(
            state.effective_panel_state(EditorViewport::Desktop),
            "expanded"
        );

        // Mobile hides rail when collapsed.
        state.toggle_panel();
        assert_eq!(
            state.effective_panel_state(EditorViewport::Mobile),
            "hidden"
        );
        assert_eq!(state.effective_panel_state(EditorViewport::Tablet), "rail");

        assert_eq!(EditorPanelTab::parse("outline"), EditorPanelTab::Outline);
        assert_eq!(EditorPanelTab::parse("other"), EditorPanelTab::Options);
        assert_eq!(EditorViewport::from_width(1280.0), EditorViewport::Desktop);
        assert_eq!(EditorViewport::from_width(800.0), EditorViewport::Tablet);
        assert_eq!(EditorViewport::from_width(480.0), EditorViewport::Mobile);
    }

    #[test]
    fn work_save_details_keep_draft_and_tags_independent_across_all_states() {
        let saved_tags = TagStatus::Saved { version: 4 };
        let saved_draft = SaveStatus::Saved { version: 2 };

        // Clean: v2 · Đã lưu + Đã lưu, no recovery actions
        let clean = project_work_save_details(&facts(saved_draft, Some(saved_tags.clone())));
        assert_eq!(clean.draft.tone, SaveRowTone::Ok);
        assert_eq!(clean.draft.value, "v2 · Đã lưu");
        assert_eq!(
            clean.draft.sr_value.as_deref(),
            Some("Đã lưu phiên bản 2 trên máy chủ.")
        );
        assert_eq!(clean.draft.recovery, None);
        assert_eq!(clean.tags.tone, SaveRowTone::Ok);
        assert_eq!(clean.tags.value, "Đã lưu");
        assert_eq!(clean.tags.recovery, None);

        // Draft saved + tags failed (uncertain network vs refused)
        let tags_net = project_work_save_details(&facts(
            saved_draft,
            Some(TagStatus::Failed(Failure::Network)),
        ));
        assert_eq!(tags_net.draft.tone, SaveRowTone::Ok);
        assert_eq!(tags_net.draft.value, "v2 · Đã lưu");
        assert_eq!(tags_net.tags.tone, SaveRowTone::Warning);
        assert_eq!(tags_net.tags.value, "Chưa rõ đã lưu");
        assert_eq!(tags_net.tags.recovery, Some(RowRecoveryAction::RetryTags));

        let tags_offline = project_work_save_details(&facts(
            saved_draft,
            Some(TagStatus::Failed(Failure::Offline)),
        ));
        assert_eq!(tags_offline.tags.tone, SaveRowTone::Warning);
        assert_eq!(tags_offline.tags.value, "Mất kết nối");
        assert_eq!(
            tags_offline.tags.recovery,
            Some(RowRecoveryAction::RetryTags)
        );

        let tags_forbidden = project_work_save_details(&facts(
            saved_draft,
            Some(TagStatus::Failed(Failure::Forbidden)),
        ));
        assert_eq!(tags_forbidden.tags.tone, SaveRowTone::Error);
        assert_eq!(tags_forbidden.tags.value, "Bị từ chối");
        assert_eq!(
            tags_forbidden.tags.recovery,
            Some(RowRecoveryAction::RetryTags)
        );

        // Draft failed + tags saved
        let draft_failed = project_work_save_details(&facts(
            SaveStatus::Failed(Failure::InvalidTitle),
            Some(saved_tags.clone()),
        ));
        assert_eq!(draft_failed.draft.tone, SaveRowTone::Error);
        assert_eq!(draft_failed.draft.value, "Tiêu đề cần sửa");
        assert_eq!(
            draft_failed.draft.recovery,
            Some(RowRecoveryAction::FixTitle)
        );
        assert_eq!(draft_failed.tags.tone, SaveRowTone::Ok);
        assert_eq!(draft_failed.tags.value, "Đã lưu");

        // Saving with pending newer edits must never claim "Đã lưu"
        let saving_newer = project_work_save_details(&SaveSlotFacts {
            text: SaveStatus::Saving,
            text_pending_newer: true,
            tags: Some(TagStatus::Saving),
            tags_read: TagLoad::Ready,
            tags_pending_newer: true,
            first_send: false,
            quiet_autosave: false,
            unlinked_picture: false,
        });
        assert_eq!(saving_newer.draft.tone, SaveRowTone::Pending);
        assert!(!saving_newer.draft.value.contains("Đã lưu"));
        assert!(saving_newer.draft.note.is_some());
        assert_eq!(saving_newer.tags.tone, SaveRowTone::Pending);
        assert!(!saving_newer.tags.value.contains("Đã lưu"));
        assert!(saving_newer.tags.note.is_some());

        // Conflicts
        let conflicts = project_work_save_details(&facts(
            SaveStatus::Conflict { server_version: 5 },
            Some(TagStatus::Conflict {
                server_version: 3,
                stored: crate::tag_state::Selection::default(),
            }),
        ));
        assert_eq!(conflicts.draft.tone, SaveRowTone::Warning);
        assert_eq!(
            conflicts.draft.recovery,
            Some(RowRecoveryAction::TextConflict)
        );
        assert!(
            conflicts
                .draft
                .note
                .as_deref()
                .unwrap()
                .contains("phiên bản 5")
        );
        assert_eq!(conflicts.tags.tone, SaveRowTone::Warning);
        assert_eq!(
            conflicts.tags.recovery,
            Some(RowRecoveryAction::TagConflict)
        );
    }

    #[test]
    fn work_actions_body_omits_mobile_shortcuts_and_guards_delete_by_permission() {
        let saved_details = project_work_save_details(&facts(
            SaveStatus::Saved { version: 2 },
            Some(TagStatus::Saved { version: 1 }),
        ));

        // Desktop + can_delete = true -> shortcuts collapsed, delete rendered without autofocus, no repeated "Thông tin bài viết."
        let desktop_html = Owner::new().with(|| {
            let details = Signal::stored(saved_details.clone());
            let noop_recover = Callback::new(|_| {});
            let noop_delete = Callback::new(|_| {});
            view! {
                <WorkActionsBody
                    details
                    can_delete=Signal::stored(true)
                    is_mac=Signal::stored(true)
                    show_shortcuts=true
                    on_recover=noop_recover
                    on_delete_press=noop_delete
                />
            }
            .to_html()
        });
        assert!(
            !desktop_html.contains("Thông tin bài viết."),
            "{desktop_html}"
        );
        assert!(
            desktop_html.contains("id=\"editor-shortcuts-details\""),
            "{desktop_html}"
        );
        assert!(
            !desktop_html.contains("<details id=\"editor-shortcuts-details\" open"),
            "{desktop_html}"
        );
        assert!(desktop_html.contains("⌘ + S"), "{desktop_html}");
        assert!(
            desktop_html.contains("id=\"editor-delete-work\""),
            "{desktop_html}"
        );
        assert!(!desktop_html.contains("autofocus"), "{desktop_html}");

        // Mobile + can_delete = false -> zero shortcuts and zero delete button
        let mobile_html = Owner::new().with(|| {
            let details = Signal::stored(saved_details);
            let noop_recover = Callback::new(|_| {});
            let noop_delete = Callback::new(|_| {});
            view! {
                <WorkActionsBody
                    details
                    can_delete=Signal::stored(false)
                    is_mac=Signal::stored(false)
                    show_shortcuts=false
                    on_recover=noop_recover
                    on_delete_press=noop_delete
                />
            }
            .to_html()
        });
        assert!(
            !mobile_html.contains("editor-shortcuts-details"),
            "{mobile_html}"
        );
        assert!(!mobile_html.contains("Phím tắt"), "{mobile_html}");
        assert!(!mobile_html.contains("editor-delete-work"), "{mobile_html}");
        assert!(mobile_html.contains("v2 · Đã lưu"), "{mobile_html}");
    }

    #[test]
    fn the_way_back_to_the_desk_opens_the_last_tab_and_defaults_to_published() {
        use crate::author_works::DeskTab;
        let owner = Owner::new();
        owner.with(|| {
            assert_eq!(
                DeskReturn::current().href(),
                "/desk",
                "no context: the default tab"
            );
            DeskReturn::provide();
            let back = DeskReturn::current();
            assert_eq!(back.href(), "/desk");
            back.remember(DeskTab::Drafts);
            assert_eq!(DeskReturn::current().href(), "/desk?tab=drafts");
            back.remember(DeskTab::Published);
            assert_eq!(back.href(), "/desk");
        });
    }

    #[test]
    fn a_place_in_the_desk_list_returns_once_and_only_to_the_scope_that_left_it() {
        use crate::{
            author_works::{DeskTab, StatusFilter},
            draft_list::DraftSort,
        };
        let owner = Owner::new();
        owner.with(|| {
            DeskReturn::provide();
            let desk = DeskReturn::current();
            let place = DeskPlace {
                scope: "a".into(),
                name: "mưa".into(),
                status: StatusFilter::OPTIONS[1],
                sort: DraftSort::Title,
                opened: None,
            };
            let row = OpenedRow {
                tab: DeskTab::Published,
                id: "draft-row-1".into(),
                top: 120.0,
                pages: 2,
            };
            desk.keep_place(place.clone());
            desk.keep_opened(row.clone());
            let back = DeskReturn::current().take_place("a");
            assert_eq!(back.name, "mưa");
            assert_eq!(back.status, StatusFilter::OPTIONS[1]);
            assert_eq!(back.sort, DraftSort::Title);
            assert_eq!(back.opened, Some(row));
            assert!(desk.take_place("a").opened.is_none(), "used once");

            desk.keep_place(place);
            let other = desk.take_place("b");
            assert!(other.name.is_empty() && other.status == StatusFilter::ALL);
            assert!(
                desk.take_place("a").name.is_empty(),
                "dropped, not kept for later"
            );
        });
    }
}
