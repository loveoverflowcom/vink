use leptos::prelude::*;
use leptos_router::{
    NavigateOptions,
    hooks::{use_navigate, use_query_map},
};
use vink_ui::{
    ActionState, Avatar, AvatarKind, AvatarSize, Button, ButtonKind, ButtonVariant, Clock, Dialog,
    DialogIconTone, DialogKind, DialogRole, DismissPolicy, FieldMode, FieldVariant, IconButton,
    IconName, Menu, Snackbar, SnackbarMessage, TextArea, TextField, use_snackbar_timeout,
};

use crate::account::Session;
use crate::api::collections as api;
use crate::api::collections::Change;
use crate::contract::{
    ApiError,
    collections::{Audience, Command, Metadata, OwnerCollection},
};
use crate::navigation::NavigationGuard;

mod members;

use super::super::DESK_PATH;
const DETAIL_HEADING: &str = "edit-collection-heading";
const EDIT_BUTTON: &str = "collection-edit-button";
/// The ⋮ Tùy chọn menu; the Menu primitive names its trigger `collection-options-trigger`.
const OPTIONS_MENU: &str = "collection-options";
const DELETE_DIALOG: &str = "collection-delete-dialog";
const INDEX_HEADING: &str = "desk-collections-title";

fn owner_href(id: &str) -> String {
    format!("{DESK_PATH}?bo={}", js_sys::encode_uri_component(id))
}

#[derive(Clone, Copy)]
struct Editor {
    principal: StoredValue<String>,
    scope: StoredValue<String>,
    session: Session,
    selection: Memo<Option<String>>,
    navigate: Callback<(Option<String>, bool)>,
    index_position: RwSignal<Option<IndexPosition>>,
    edit_count: RwSignal<u64>,
    dirty: RwSignal<bool>,
    guarded: RwSignal<bool>,
    refresh: RwSignal<u64>,
    busy: RwSignal<bool>,
    pending: RwSignal<Option<Intent>>,
    error: RwSignal<Option<ApiError>>,
    notice: RwSignal<Option<SnackbarMessage>>,
    audience_notice: RwSignal<Option<PendingAudienceNotice>>,
    /// A modal owns the confirmation (#988): its rows show what the App confirmed, and a
    /// snackbar would sit behind the scrim, inert to assistive technology.
    quiet: RwSignal<bool>,
    /// A reorder met a newer order (#989): the re-read list is the answer, said beside it.
    order_changed: RwSignal<bool>,
}

#[derive(Clone)]
struct PendingAudienceNotice {
    collection_id: String,
    generation: u64,
    target: Audience,
    applied: bool,
}

#[derive(Clone)]
struct Intent {
    key: String,
    change: Change,
}

impl Editor {
    fn new(session: Session, scope: String, principal: String) -> Self {
        let query = use_query_map();
        let navigate = use_navigate();
        Self {
            principal: StoredValue::new(principal),
            scope: StoredValue::new(scope),
            session,
            selection: Memo::new(move |_| query.with(|params| params.get("bo"))),
            navigate: Callback::new(move |(id, replace): (Option<String>, bool)| {
                let destination = id.as_deref().map_or_else(|| DESK_PATH.into(), owner_href);
                navigate(
                    &destination,
                    NavigateOptions {
                        replace,
                        scroll: false,
                        ..Default::default()
                    },
                );
            }),
            index_position: RwSignal::new(None),
            edit_count: RwSignal::new(0),
            dirty: RwSignal::new(false),
            guarded: RwSignal::new(false),
            refresh: RwSignal::new(0),
            busy: RwSignal::new(false),
            pending: RwSignal::new(None),
            error: RwSignal::new(None),
            notice: RwSignal::new(None),
            audience_notice: RwSignal::new(None),
            quiet: RwSignal::new(false),
            order_changed: RwSignal::new(false),
        }
    }

    fn current(self) -> bool {
        self.scope.try_get_value().is_some_and(|scope| {
            self.session
                .profile_scope
                .try_get_untracked()
                .flatten()
                .as_ref()
                == Some(&scope)
        })
    }

    fn locked(self) -> bool {
        self.busy.get() || self.pending.with(Option::is_some)
    }

    fn reload(self) {
        self.refresh.update(|generation| *generation += 1);
    }

    fn hold_navigation(self) -> bool {
        let hold = self.locked() || self.dirty.get_untracked();
        if hold {
            self.guarded.set(true);
        }
        hold
    }

    fn start(self, change: Change) {
        if self.locked() || !self.current() {
            return;
        }
        let Ok(crypto) = window().crypto() else {
            self.error.set(Some(ApiError::Unavailable));
            return;
        };
        self.pending.set(Some(Intent {
            key: crypto.random_uuid(),
            change,
        }));
        self.send();
    }

    fn send(self) {
        if self.busy.get_untracked() || !self.current() {
            return;
        }
        let Some(intent) = self.pending.get_untracked() else {
            return;
        };
        self.busy.set(true);
        self.error.set(None);
        self.notice.set(None);
        self.audience_notice.set(None);
        self.order_changed.set(false);
        self.guarded.set(false);
        let principal = self.principal.get_value();
        leptos::task::spawn_local(async move {
            let result = api::write(&principal, &intent.key, &intent.change).await;
            if !self.current() {
                return;
            }
            match result {
                Ok(receipt) => {
                    self.pending.set(None);
                    let next_generation = self.refresh.get_untracked() + 1;
                    let sentence = super::receipt_notice(
                        match &intent.change {
                            Change::Create(_) => None,
                            Change::Collection(_, command) => Some(command),
                        },
                        receipt.applied,
                    );
                    let mut deferred_audience = None;
                    match intent.change {
                        Change::Create(_) => {
                            self.navigate.run((Some(receipt.collection_id), false))
                        }
                        Change::Collection(_, Command::Delete) => {
                            self.index_position.set(None);
                            self.navigate.run((None, true));
                        }
                        Change::Collection(_, Command::Edit { .. }) => {
                            self.edit_count.update(|count| *count += 1)
                        }
                        Change::Collection(
                            collection_id,
                            Command::SetAudience { audience, .. },
                        ) => {
                            deferred_audience = Some(PendingAudienceNotice {
                                collection_id,
                                generation: next_generation,
                                target: audience,
                                applied: receipt.applied,
                            });
                        }
                        _ => {}
                    }
                    if !self.quiet.get_untracked() {
                        if let Some(pending) = deferred_audience {
                            self.audience_notice.set(Some(pending));
                        } else {
                            self.notice.set(sentence.map(SnackbarMessage::new));
                        }
                    }
                    self.reload();
                }
                Err(error) => {
                    if !uncertain(&error) {
                        self.pending.set(None);
                        if matches!(
                            error,
                            ApiError::VersionConflict { .. }
                                | ApiError::SnapshotConflict { .. }
                                | ApiError::NotFound
                        ) {
                            self.reload();
                        }
                    }
                    let command = match &intent.change {
                        Change::Create(_) => None,
                        Change::Collection(_, command) => Some(command),
                    };
                    if super::order_conflict(command, &error) {
                        self.order_changed.set(true);
                    } else {
                        self.error.set(Some(error));
                    }
                }
            }
            self.busy.set(false);
        });
    }

    fn command(self, id: String, command: Command) {
        self.start(Change::Collection(id, command));
    }
}

fn uncertain(error: &ApiError) -> bool {
    matches!(error, ApiError::Network | ApiError::Unavailable | ApiError::Unexpected { status: 200..=299 | 500..=599 })
}

fn error_text(error: ApiError) -> &'static str {
    match error {
        ApiError::VersionConflict { .. } | ApiError::SnapshotConflict { .. } => {
            "Tuyển tập đã thay đổi. Hãy kiểm tra bản mới trước khi lưu tiếp."
        }
        ApiError::NotFound => "Tuyển tập hoặc tác phẩm đã không còn khả dụng.",
        ApiError::Unauthenticated | ApiError::Forbidden => {
            "Hãy kiểm tra lại phiên đăng nhập và quyền của bạn."
        }
        ApiError::CollectionLimit => "Đã đạt giới hạn lưu trữ của tuyển tập.",
        ApiError::Invalid {
            field: Some(ref field),
        } if field == "name" => {
            "Tên tuyển tập chưa hợp lệ. Không để trống, không chứa ký tự NUL và tối đa 8.192 byte."
        }
        ApiError::Invalid {
            field: Some(ref field),
        } if field == "description" => {
            "Mô tả tuyển tập chưa hợp lệ. Không chứa ký tự NUL và tối đa 8.192 byte."
        }
        ApiError::Invalid {
            field: Some(ref field),
        } if field == "command" || field == "expected_audience" => {
            "Phiên bản trang đã cũ. Hãy tải lại trước khi thao tác."
        }
        ApiError::Invalid { .. } => "Hãy kiểm tra tên, mô tả và danh sách tác phẩm.",
        _ if uncertain(&error) => "Chưa xác nhận được thay đổi. Thử lại để đối soát cùng thao tác.",
        _ => "Chưa lưu được thay đổi.",
    }
}

#[derive(Clone)]
struct IndexPosition {
    collection: String,
    scroll: f64,
}

#[component]
pub(super) fn Workspace(session: Session, scope: String) -> AnyView {
    let editor = Editor::new(
        session,
        scope,
        session.principal.get_untracked().unwrap_or_default(),
    );

    let unload = window_event_listener(leptos::ev::beforeunload, move |event| {
        if editor.locked() || editor.dirty.get_untracked() {
            event.prevent_default();
        }
    });
    on_cleanup(move || unload.remove());

    let position = editor.index_position;
    let restore_index = RwSignal::new(false);
    let cursor = RwSignal::new(None::<String>);
    let list = LocalResource::new(move || {
        let principal = editor.principal.get_value();
        let cursor = cursor.get();
        editor.refresh.track();
        async move { api::list(&principal, cursor.as_deref()).await }
    });
    Effect::watch(
        move || editor.selection.get(),
        move |selected, _, _| {
            editor.guarded.set(false);
            editor.error.set(None);
            editor.audience_notice.set(None);
            editor.order_changed.set(false);
            if selected.is_some() {
                restore_index.set(false);
                window().scroll_to_with_x_and_y(0.0, 0.0);
                super::super::super::focus_recovery(DETAIL_HEADING);
            } else {
                restore_index.set(true);
            }
        },
        false,
    );
    Effect::new(move |_| {
        if !restore_index.get() || list.with(Option::is_none) {
            return;
        }
        restore_index.set(false);
        let position = position.get_untracked();
        request_animation_frame(move || {
            if !editor
                .selection
                .try_get_untracked()
                .is_some_and(|id| id.is_none())
            {
                return;
            }
            let row = position.as_ref().and_then(|position| {
                document().get_element_by_id(&format!("collection-row-{}", position.collection))
            });
            if row.is_some() {
                window()
                    .scroll_to_with_x_and_y(0.0, position.map_or(0.0, |position| position.scroll));
            }
            crate::shell::focus_without_scroll(
                row.or_else(|| document().get_element_by_id(INDEX_HEADING)),
            );
        });
    });

    let back = Callback::new(move |()| {
        if editor.hold_navigation() {
            return;
        }
        let selected = editor.selection.get_untracked();
        let from_index = position.with_untracked(|position| {
            position
                .as_ref()
                .is_some_and(|position| Some(&position.collection) == selected.as_ref())
        });
        if !from_index
            || !window()
                .history()
                .is_ok_and(|history| history.back().is_ok())
        {
            editor.navigate.run((None, true));
        }
    });

    let create_open = RwSignal::new(false);
    let create_name = RwSignal::new(String::new());
    let create_description = RwSignal::new(String::new());
    let discard = RwSignal::new(false);
    let cancel_create = Callback::new(move |()| {
        discard.set(false);
        create_open.set(false);
        create_name.set(String::new());
        create_description.set(String::new());
        editor.guarded.set(false);
        editor.error.set(None);
        super::super::super::focus_recovery("new-collection");
    });
    Effect::watch(
        move || editor.selection.get(),
        move |selected, _, _| {
            if let Some(collection) = selected.as_ref().filter(|_| create_open.get_untracked()) {
                position.set(Some(IndexPosition {
                    collection: collection.clone(),
                    scroll: 0.0,
                }));
                create_open.set(false);
                create_name.set(String::new());
                create_description.set(String::new());
                cursor.set(None);
            }
        },
        false,
    );
    let create_dirty = Signal::derive(move || {
        create_open.get()
            && (!create_name.with(String::is_empty) || !create_description.with(String::is_empty))
    });
    Effect::new(move |_| {
        if editor.selection.with(Option::is_none) {
            editor.dirty.set(create_dirty.get());
        }
    });

    let close_create = Callback::new(move |()| {
        if !editor.locked() && create_open.get_untracked() {
            if create_dirty.get_untracked() {
                discard.set(true);
            } else {
                cancel_create.run(());
            }
        }
    });
    if let Some(guard) = use_context::<NavigationGuard>() {
        let registration = guard.register(move |_| {
            if create_open.get_untracked() {
                if discard.get_untracked() {
                    discard.set(false);
                } else {
                    close_create.run(());
                }
                true
            } else {
                editor.hold_navigation()
            }
        });
        on_cleanup(move || guard.unregister(registration));
    }
    let notice = Signal::derive(move || editor.notice.get());
    let dismiss = Callback::new(move |()| editor.notice.set(None));
    use_snackbar_timeout(notice, Clock::Browser, dismiss);
    // #986: the fixed message never hides the focused control. Once it shows, bring that control
    // into view above it; its scroll margin in vink.css reserves the message's height.
    Effect::watch(
        move || editor.notice.with(Option::is_some),
        move |shown, _, _| {
            if *shown {
                request_animation_frame(|| {
                    let Some(active) = document().active_element() else {
                        return;
                    };
                    if active
                        .closest(".vk-collections--desk")
                        .ok()
                        .flatten()
                        .is_some()
                    {
                        let options = web_sys::ScrollIntoViewOptions::new();
                        options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                        active.scroll_into_view_with_scroll_into_view_options(&options);
                    }
                });
            }
        },
        false,
    );
    let feedback = move || view! { <WriteFeedback editor /> };
    view! {
        <div hidden=move || editor.selection.with(Option::is_some)>
            <super::DeskBack />
            <header class="vk-collections__owner-heading">
                <super::WorkspaceTitle />
                <Show when=move || !create_open.get()>
                    <Button id="new-collection" variant=ButtonVariant::Tonal leading=IconName::Add
                        state=move || action_state(editor.locked()) expanded=create_open
                        on_press=move |()| {
                            editor.notice.set(None);
                            editor.audience_notice.set(None);
                            create_open.set(true);
                            super::super::super::focus_recovery("new-collection-name");
                        }>"Tạo tuyển tập"</Button>
                </Show>
            </header>
            <Show when=move || editor.selection.with(Option::is_none) && !create_open.get()>{feedback}</Show>
            <Dialog id="collection-create" open=create_open title="Tạo tuyển tập" kind=DialogKind::Sheet
                dismiss=DismissPolicy::EscapeAndOutside block_dismiss=move || editor.locked() || discard.get()
                on_dismiss=move |_| close_create.run(())
                header_action=move || view! {
                    <IconButton id="collection-create-close" label="Đóng" icon=IconName::Close
                        state=move || action_state(editor.locked()) on_press=close_create />
                }>
                <Show when=move || create_open.get()>
                    {move || {
                        members::use_sheet_swipe("collection-create", close_create);
                        view! {
                            <MetadataForm prefix="new-collection" name=create_name description=create_description
                                locked=Signal::derive(move || editor.locked()) error=editor.error
                                label="Tạo" cancel=close_create
                                cancel_locked=Signal::derive(move || editor.locked())
                                submit=Callback::new(move |metadata| editor.start(Change::Create(metadata))) />
                            <WriteFeedback editor />
                        }
                    }}
                </Show>
            </Dialog>
            <Dialog id="collection-discard" open=discard title="Bỏ nội dung đang nhập?"
                role=DialogRole::AlertDialog dismiss=DismissPolicy::EscapeAndOutside
                on_dismiss=move |_| discard.set(false)
                actions=move || view! {
                    <Button variant=ButtonVariant::Text autofocus=true
                        on_press=move |()| discard.set(false)>"Tiếp tục nhập"</Button>
                    <Button variant=ButtonVariant::Danger on_press=cancel_create>"Bỏ nội dung"</Button>
                } />
            <section class="vk-collections__workspace" aria-label="Các tuyển tập của bạn">
                <Suspense fallback=|| view! { <crate::ui::PendingList label="Đang tải danh sách…" shape=vink_ui::SkeletonShape::Byline /> }>
                    {move || match list.get() {
                        Some(Ok(page)) => view! {
                            {(page.items.is_empty() && !create_open.get()).then(|| if cursor.get().is_some() {
                                view! { <crate::ui::empty_state::EmptyState compact=true message="Trang này không còn tuyển tập." /> }
                            } else {
                                view! { <crate::ui::empty_state::EmptyState region=true
                                    artwork=crate::ui::empty_state::EmptyArtwork::NoCollections
                                    message="Bạn chưa có tuyển tập." /> }
                            })}
                            {(!page.items.is_empty()).then(|| view! {
                                <ul class="vk-collections__items">
                                    {page.items.into_iter().map(|item| {
                                        let description = super::listing_description(item.summary.description, item.member_count);
                                        let id = item.summary.collection_id;
                                        let mark = view! { <Avatar name=item.summary.name.clone() identity_key=id.clone()
                                            size=AvatarSize::List kind=AvatarKind::Collection decorative=true /> };
                                        view! {
                                            <li>
                                                <a class="vk-collections__choice" id=format!("collection-row-{id}") href=owner_href(&id)
                                                    on:click=move |event: web_sys::MouseEvent| {
                                                        if super::super::super::is_primary_link_click(&event) {
                                                            position.set(Some(IndexPosition {
                                                                collection: id.clone(),
                                                                scroll: window().scroll_y().unwrap_or_default(),
                                                            }));
                                                        }
                                                    }>
                                                    {mark}
                                                    <span class="vk-collections__choice-text">
                                                        <strong>{item.summary.name}</strong>
                                                        {description.map(|text| view! { <span class="vk-collections__description">{text}</span> })}
                                                    </span>
                                                </a>
                                            </li>
                                        }
                                    }).collect_view()}
                                </ul>
                            })}
                            <super::super::Paging next=page.next_cursor continued=cursor.get().is_some()
                                change_page=Callback::new(move |next| cursor.set(next)) />
                        }.into_any(),
                        Some(Err(error)) => {
                            let restart = matches!(error, ApiError::Invalid { ref field } if field.as_deref() == Some("cursor"));
                            view! { <ReadProblem label=if restart { "Danh sách đã thay đổi." } else { "Không tải được tuyển tập" }
                                action=if restart { "Về trang đầu" } else { "Thử lại" }
                                retry=Callback::new(move |()| if restart { cursor.set(None) } else { list.refetch() }) /> }.into_any()
                        }
                        None => ().into_any(),
                    }}
                </Suspense>
            </section>
        </div>
        <For each=move || editor.selection.get() key=Clone::clone
            children=move |id| view! { <Detail id editor back /> } />
        <Snackbar message=notice on_dismiss=dismiss />
    }.into_any()
}

#[component]
fn WriteFeedback(editor: Editor) -> impl IntoView {
    view! {
        <div aria-live="polite" data-testid="collection-write-status">
            <Show when=move || editor.busy.get()><p>"Đang lưu…"</p></Show>
            {move || editor.error.get().map(|error| view! { <p role="alert">{error_text(error)}</p> })}
        </div>
        <Show when=move || editor.pending.with(Option::is_some) && !editor.busy.get()>
            <Button id="collection-retry-write" variant=ButtonVariant::Outlined
                on_press=move |()| editor.send()>"Thử lại thao tác"</Button>
        </Show>
        <Show when=move || editor.guarded.get() && !editor.locked() && editor.dirty.get()>
            <p role="status">"Hãy lưu hoặc hủy nội dung đang sửa trước khi rời trang."</p>
        </Show>
    }
}

#[component]
fn Detail(id: String, editor: Editor, back: Callback<()>) -> AnyView {
    let id = StoredValue::new(id);
    let data = LocalResource::new(move || {
        let generation = editor.refresh.get();
        let principal = editor.principal.get_value();
        let id = id.get_value();
        async move { (generation, api::detail(&principal, &id).await) }
    });
    let detail = RwSignal::new(None::<OwnerCollection>);
    let fault = RwSignal::new(None::<ApiError>);
    let settled = RwSignal::new(None::<u64>);
    let name = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    Effect::new(move |_| {
        let Some((generation, response)) = data.get() else {
            return;
        };
        if generation != editor.refresh.get_untracked() {
            return;
        }
        match response {
            Ok(value) => {
                let old = detail.get_untracked();
                if old
                    .as_ref()
                    .is_none_or(|old| old.summary.name == name.get_untracked())
                {
                    name.set(value.summary.name.clone());
                }
                if old.as_ref().is_none_or(|old| {
                    old.summary.description.as_deref().unwrap_or_default()
                        == description.get_untracked()
                }) {
                    description.set(value.summary.description.clone().unwrap_or_default());
                }
                if let Some(pending) = editor.audience_notice.get_untracked()
                    && pending.collection_id == id.get_value()
                    && generation >= pending.generation
                {
                    editor.audience_notice.set(None);
                    if !editor.quiet.get_untracked() {
                        editor.notice.set(Some(SnackbarMessage::new(
                            super::settled_audience_notice(
                                pending.target,
                                pending.applied,
                                value.audience,
                            ),
                        )));
                    }
                }
                detail.set(Some(value));
                fault.set(None);
            }
            Err(error) => {
                if let Some(pending) = editor.audience_notice.get_untracked()
                    && pending.collection_id == id.get_value()
                    && generation >= pending.generation
                {
                    editor.audience_notice.set(None);
                }
                if matches!(
                    error,
                    ApiError::NotFound | ApiError::Unauthenticated | ApiError::Forbidden
                ) {
                    detail.set(None);
                }
                fault.set(Some(error));
            }
        }
        settled.set(Some(generation));
    });
    let locked = Signal::derive(move || {
        editor.locked()
            || settled.get() != Some(editor.refresh.get())
            || fault.with(Option::is_some)
    });
    let metadata_version =
        move || detail.with_untracked(|detail| detail.as_ref().map(|value| value.metadata_version));
    let metadata_state = move || {
        detail.with_untracked(|detail| {
            detail
                .as_ref()
                .map(|value| (value.metadata_version, value.audience))
        })
    };
    let metadata_dirty = Memo::new(move |_| {
        detail.with(|value| {
            value.as_ref().is_some_and(|value| {
                name.get() != value.summary.name
                    || description.get() != value.summary.description.as_deref().unwrap_or_default()
            })
        })
    });
    let editing = RwSignal::new(false);
    let delete_open = RwSignal::new(false);
    let audience = Memo::new(move |_| {
        detail.with(|value| {
            value
                .as_ref()
                .map(|value| super::audience_label(&value.audience))
        })
    });

    Effect::new(move |_| editor.dirty.set(editing.get() && metadata_dirty.get()));

    let close_edit = Callback::new(move |()| {
        let restore_focus = document().active_element().is_some_and(|element| {
            matches!(
                element.id().as_str(),
                EDIT_BUTTON | "collection-retry-write"
            ) || element
                .closest("#collection-metadata")
                .ok()
                .flatten()
                .is_some()
        });
        editing.set(false);
        editor.dirty.set(false);
        editor.guarded.set(false);
        if restore_focus {
            super::super::super::focus_recovery(EDIT_BUTTON);
        }
    });
    let cancel_edit = Callback::new(move |()| {
        editor.error.set(None);
        close_edit.run(());
    });
    Effect::watch(
        move || editor.edit_count.get(),
        move |_, _, _| {
            if editing.get_untracked() {
                close_edit.run(());
            }
        },
        false,
    );

    // #990 (CHOICE-C, updated #1201): ⋮ Tùy chọn switches directly between Chỉ mình tôi and
    // Công khai, plus delete. The Menu owns Escape, arrows and focus; choosing an item returns
    // focus to ⋮ before its intent runs, so the delete Dialog hands focus back there when it closes.
    let options = Signal::derive(move || {
        let lock = locked.get() || editing.get();
        detail.with(|value| {
            value
                .as_ref()
                .map(|value| super::collection_options(&value.audience, lock))
                .unwrap_or_default()
        })
    });
    let choose = Callback::new(move |option: super::CollectionOption| match option {
        super::CollectionOption::SetPublic => {
            if let Some(expected_metadata_version) = metadata_version() {
                editor.command(
                    id.get_value(),
                    Command::SetAudience {
                        expected_metadata_version,
                        audience: Audience::Public,
                    },
                );
            }
        }
        super::CollectionOption::SetPrivate => {
            if let Some(expected_metadata_version) = metadata_version() {
                editor.command(
                    id.get_value(),
                    Command::SetAudience {
                        expected_metadata_version,
                        audience: Audience::Private,
                    },
                );
            }
        }
        super::CollectionOption::Delete => {
            editor.notice.set(None);
            editor.audience_notice.set(None);
            editor.error.set(None);
            delete_open.set(true);
        }
    });
    // Back closes the open delete Dialog and stays here; while the App answers it stays open.
    if let Some(guard) = use_context::<NavigationGuard>() {
        let registration = guard.set_overlay(move |_| {
            let open = delete_open.try_get_untracked() == Some(true);
            if open && editor.busy.try_get_untracked() == Some(false) {
                let _ = delete_open.try_set(false);
            }
            open
        });
        on_cleanup(move || guard.clear_overlay(registration));
    }
    view! {
        <section class="vk-collections__detail" aria-labelledby=DETAIL_HEADING>
            <Button id="collection-index-back" variant=ButtonVariant::Text leading=IconName::ArrowBack
                on_press=back>"Về Tuyển tập"</Button>
            <header class="vk-collections__detail-heading">
                <span class="vk-collections__mark">{move || detail.with(|detail| detail.as_ref().map(|value| view! {
                    <Avatar name=value.summary.name.clone() identity_key=id.get_value()
                        size=AvatarSize::Medium kind=AvatarKind::Collection decorative=true />
                }))}</span>
                <h1 id=DETAIL_HEADING tabindex="-1" class="vk-ui-heading vk-ui-type-page-title">{
                    move || detail.with(|detail| detail.as_ref().map_or_else(|| "Tuyển tập".into(), |value| value.summary.name.clone()))
                }</h1>
                <Show when=move || detail.with(Option::is_some)>
                    <div class="vk-collections__detail-tools">
                        <IconButton id=EDIT_BUTTON icon=IconName::EditOutline label="Sửa tên và mô tả"
                            controls="collection-metadata" expanded=editing
                            state=move || action_state(locked.get() || editing.get())
                            on_press=move |()| {
                                if let Some(value) = detail.get_untracked() {
                                    editor.notice.set(None);
                                    editor.audience_notice.set(None);
                                    name.set(value.summary.name);
                                    description.set(value.summary.description.unwrap_or_default());
                                    editing.set(true);
                                    super::super::super::focus_recovery("edit-collection-name");
                                }
                            } />
                        <Menu id=OPTIONS_MENU label=Signal::stored("Tùy chọn tuyển tập".to_string())
                            items=options on_select=choose />
                    </div>
                </Show>
            </header>
            <Show when=move || settled.get().is_none()>
                <crate::ui::PendingList label="Đang tải tuyển tập…" shape=vink_ui::SkeletonShape::Byline />
            </Show>
            {move || fault.get().map(|error| view! {
                <ReadProblem label=if error == ApiError::NotFound { "Tuyển tập không còn khả dụng." } else { "Chưa tải được tuyển tập." }
                    inline=detail.with_untracked(Option::is_some) retry=Callback::new(move |()| editor.reload()) />
            })}
            <Show when=move || detail.with(Option::is_some)>
                {move || detail.with(|item| item.as_ref().and_then(|item| item.summary.description.clone()))
                    .map(|text| view! { <p class="vk-collections__description vk-collections__detail-description">{text}</p> })}
                // #987 (updated #1201): plain status line “N tác phẩm · Chỉ mình tôi” or “N tác phẩm · Công khai”.
                <p class="vk-collections__detail-status">
                    <span>{move || detail.with(|item| item.as_ref().map(|item| format!("{} tác phẩm", item.members.len())))}</span>
                    <span aria-hidden="true">" · "</span>
                    <span role="status" data-testid="collection-audience">{move || audience.get()}</span>
                </p>
            </Show>
            <WriteFeedback editor />
            <div id="collection-metadata">
                <Show when=move || editing.get()>
                    <MetadataForm prefix="edit-collection" name description locked error=editor.error
                        label="Lưu tên và mô tả" cancel=cancel_edit
                        cancel_locked=Signal::derive(move || editor.locked())
                        submit=Callback::new(move |metadata| {
                            if let Some((expected_metadata_version, expected_audience)) = metadata_state() {
                                editor.command(
                                    id.get_value(),
                                    Command::Edit {
                                        expected_metadata_version,
                                        expected_audience,
                                        metadata,
                                    },
                                );
                            }
                        }) />
                </Show>
            </div>
            <Show when=move || detail.with(Option::is_some)>
                <div hidden=move || editing.get()>
                    <members::Members detail editor id locked />
                </div>
            </Show>
            <DeleteCollection open=delete_open editor id detail locked />
        </section>
    }.into_any()
}

/// #990 (CHOICE-D): confirm deleting in an alert Dialog that names what goes and what stays.
/// Hủy comes first and takes the focus. While the App answers nothing dismisses it; a lost
/// answer keeps it open with the error and a retry of the same intent. A confirmed delete
/// leaves the detail, so the Dialog goes with it before the snackbar speaks.
#[component]
fn DeleteCollection(
    open: RwSignal<bool>,
    editor: Editor,
    id: StoredValue<String>,
    detail: RwSignal<Option<OwnerCollection>>,
    locked: Signal<bool>,
) -> impl IntoView {
    let close = move || {
        if !editor.busy.get_untracked() {
            open.set(false);
        }
    };
    let title = Signal::derive(move || {
        detail.with(|value| {
            value.as_ref().map_or_else(
                || "Xóa tuyển tập?".into(),
                |value| format!("Xóa “{}”?", value.summary.name),
            )
        })
    });
    // A detail that stopped reading (deleted elsewhere) has no count to state.
    let scope = Signal::derive(move || {
        detail.with(|value| {
            value
                .as_ref()
                .map(|value| super::delete_scope(value.members.len()))
                .unwrap_or_default()
        })
    });
    view! {
        <Dialog id=DELETE_DIALOG open title role=DialogRole::AlertDialog context=scope
            icon=IconName::DeleteOutline icon_tone=DialogIconTone::Danger
            block_dismiss=Signal::derive(move || editor.busy.get())
            on_dismiss=move |_| close()
            actions=move || view! {
                <Button id="collection-cancel-delete" variant=ButtonVariant::Text
                    state=move || action_state(editor.busy.get()) on_press=move |()| close()>"Hủy"</Button>
                <Button id="collection-confirm-delete" variant=ButtonVariant::Danger
                    state=move || action_state(locked.get())
                    on_press=move |()| editor.command(id.get_value(), Command::Delete)>"Xóa tuyển tập"</Button>
            }>
            <div class="vk-collections__dialog-feedback" aria-live="polite" data-testid="collection-delete-status">
                <Show when=move || editor.busy.get()><p>"Đang xóa…"</p></Show>
                {move || editor.error.get().map(|error| view! { <p role="alert">{error_text(error)}</p> })}
            </div>
            <Show when=move || editor.pending.with(Option::is_some) && !editor.busy.get()>
                <Button id="collection-delete-retry" variant=ButtonVariant::Outlined
                    on_press=move |()| editor.send()>"Thử lại thao tác"</Button>
            </Show>
        </Dialog>
    }
}

pub(super) fn action_state(locked: bool) -> ActionState {
    if locked {
        ActionState::Disabled { reason: None }
    } else {
        ActionState::Enabled
    }
}

#[component]
fn MetadataForm(
    prefix: &'static str,
    name: RwSignal<String>,
    description: RwSignal<String>,
    locked: Signal<bool>,
    error: RwSignal<Option<ApiError>>,
    label: &'static str,
    cancel: Callback<()>,
    cancel_locked: Signal<bool>,
    submit: Callback<Metadata>,
) -> impl IntoView {
    const MAX_METADATA_BYTES: usize = 8_192;
    let composing = RwSignal::new(false);
    let name_limit = Memo::new(move |_| name.with(|name| name.len() > MAX_METADATA_BYTES));
    let description_limit =
        Memo::new(move |_| description.with(|description| description.len() > MAX_METADATA_BYTES));
    let name_error = move || {
        if name_limit.get() {
            Some("Tên vượt giới hạn lưu trữ.".to_string())
        } else if matches!(error.get(), Some(ApiError::Invalid { field: Some(ref field) }) if field == "name")
        {
            Some("Hãy kiểm tra lại tên tuyển tập.".to_string())
        } else {
            None
        }
    };
    let description_error = move || {
        if description_limit.get() {
            Some("Mô tả vượt giới hạn lưu trữ.".to_string())
        } else if matches!(error.get(), Some(ApiError::Invalid { field: Some(ref field) }) if field == "description")
        {
            Some("Hãy kiểm tra lại mô tả tuyển tập.".to_string())
        } else {
            None
        }
    };
    let clear_field_error = move |target: &'static str| {
        if matches!(error.get_untracked(), Some(ApiError::Invalid { field: Some(ref field) }) if field == target)
        {
            error.set(None);
        }
    };
    let mode = Signal::derive(move || {
        if locked.get() {
            FieldMode::ReadOnly
        } else {
            FieldMode::Editable
        }
    });
    let creating = prefix == "new-collection";
    let cancel_button = move || {
        view! {
            <Button variant=ButtonVariant::Text state=move || action_state(cancel_locked.get())
                on_press=cancel>"Hủy"</Button>
        }
    };
    view! {
        <form class="vk-collections__form" on:submit=move |event| {
            event.prevent_default();
            if !locked.get_untracked() && !composing.get_untracked()
                && !name_limit.get_untracked() && !description_limit.get_untracked() {
                let name = name.get_untracked();
                let text = description.get_untracked();
                submit.run(Metadata { name, description: (!text.is_empty()).then_some(text) });
            }
        }>
            <TextField id=format!("{prefix}-name") label="Tên tuyển tập" value=name required=true required_symbol=creating mode
                variant=FieldVariant::Underline
                error=name_error
                on_input=move |input: vink_ui::TextInput| {
                    name.set(input.value);
                    composing.set(input.composing);
                    clear_field_error("name");
                } />
            <TextArea id=format!("{prefix}-description") label="Mô tả" value=description mode rows=3
                variant=FieldVariant::Underline
                error=description_error
                on_input=move |input: vink_ui::TextInput| {
                    description.set(input.value);
                    composing.set(input.composing);
                    clear_field_error("description");
                } />
            <div class="vk-collections__actions">
                {creating.then(cancel_button)}
                <Button kind=ButtonKind::Submit variant=ButtonVariant::Filled
                    state=move || action_state(locked.get() || name_limit.get() || description_limit.get()
                        || name.with(|name| name.trim().is_empty()))>{label}</Button>
                {(!creating).then(cancel_button)}
            </div>
        </form>
    }
}

#[component]
fn ReadProblem(
    label: &'static str,
    #[prop(default = "Thử lại")] action: &'static str,
    retry: Callback<()>,
    #[prop(optional)] inline: bool,
) -> AnyView {
    if action == "Về trang đầu" {
        return view! {
            <div class="vk-collections__recovery">
                <p role="status">{label}</p>
                <Button variant=ButtonVariant::Text on_press=retry>{action}</Button>
            </div>
        }
        .into_any();
    }
    let requested = RwSignal::new(false);
    view! { <crate::ui::empty_state::ReadFailure message=label inline compact=true
    state=move || action_state(requested.get())
    retry=Callback::new(move |()| {
        if !requested.get_untracked() {
            requested.set(true);
            retry.run(());
        }
    }) /> }
    .into_any()
}
