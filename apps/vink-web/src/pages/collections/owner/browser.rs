use leptos::prelude::*;
use leptos_router::{
    NavigateOptions,
    hooks::{use_navigate, use_query_map},
};
use vink_ui::{
    ActionState, Avatar, AvatarKind, AvatarSize, Button, ButtonKind, ButtonVariant, Clock,
    FieldMode, FieldVariant, IconButton, IconName, Snackbar, SnackbarMessage, TextArea, TextField,
    use_snackbar_timeout,
};

use crate::account::Session;
use crate::api::collections as api;
use crate::api::collections::Change;
use crate::contract::{
    ApiError,
    collections::{Audience, Command, Metadata, OwnerCollection, Review},
};
use crate::navigation::NavigationGuard;

mod members;

use super::super::DESK_PATH;
const DETAIL_HEADING: &str = "edit-collection-heading";
const EDIT_BUTTON: &str = "collection-edit-button";
const OPTIONS_BUTTON: &str = "collection-options-button";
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
    /// A modal owns the confirmation (#988): its rows show what the App confirmed, and a
    /// snackbar would sit behind the scrim, inert to assistive technology.
    quiet: RwSignal<bool>,
    /// A reorder met a newer order (#989): the re-read list is the answer, said beside it.
    order_changed: RwSignal<bool>,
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
                    let sentence = super::receipt_notice(
                        match &intent.change {
                            Change::Create(_) => None,
                            Change::Collection(_, command) => Some(command),
                        },
                        receipt.applied,
                    );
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
                        _ => {}
                    }
                    if !self.quiet.get_untracked() {
                        self.notice.set(sentence.map(SnackbarMessage::new));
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
            "Bộ sưu tập đã thay đổi. Hãy kiểm tra bản mới trước khi lưu tiếp."
        }
        ApiError::NotFound => "Bộ sưu tập hoặc tác phẩm đã không còn khả dụng.",
        ApiError::Unauthenticated | ApiError::Forbidden => {
            "Hãy kiểm tra lại phiên đăng nhập và quyền của bạn."
        }
        ApiError::CollectionLimit => "Đã đạt giới hạn lưu trữ của bộ sưu tập.",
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
    if let Some(guard) = use_context::<NavigationGuard>() {
        let registration = guard.register(move |_| editor.hold_navigation());
        on_cleanup(move || guard.unregister(registration));
    }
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
    let cancel_create = Callback::new(move |()| {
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
                            create_open.set(true);
                            super::super::super::focus_recovery("new-collection-name");
                        }>"Tạo bộ"</Button>
                </Show>
            </header>
            <Show when=move || editor.selection.with(Option::is_none)>{feedback}</Show>
            <section class="vk-collections__workspace" aria-label="Các bộ của bạn">
                <Show when=move || create_open.get()>
                    <MetadataForm prefix="new-collection" name=create_name description=create_description
                        locked=Signal::derive(move || editor.locked()) label="Tạo bộ" cancel=cancel_create
                        cancel_locked=Signal::derive(move || editor.locked())
                        submit=Callback::new(move |metadata| editor.start(Change::Create(metadata))) />
                </Show>
                <Suspense fallback=|| view! { <crate::ui::PendingRead label="Đang tải danh sách…" /> }>
                    {move || match list.get() {
                        Some(Ok(page)) => view! {
                            {(page.items.is_empty() && !create_open.get()).then(|| view! { <crate::ui::empty_state::EmptyState compact=true
                                icon=IconName::BookmarkBorder
                                message=if cursor.get().is_some() { "Trang này không còn bộ sưu tập." } else { "Bạn chưa có bộ sưu tập." } /> })}
                            {(!page.items.is_empty()).then(|| view! {
                                <ul class="vk-collections__items">
                                    {page.items.into_iter().map(|item| {
                                        let id = item.collection_id;
                                        let mark = view! { <Avatar name=item.name.clone() identity_key=id.clone()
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
                                                        <strong>{item.name}</strong>
                                                        {item.description.map(|text| view! { <span class="vk-collections__description">{text}</span> })}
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
                            view! { <ReadProblem label=if restart { "Danh sách đã thay đổi." } else { "Không tải được bộ sưu tập" }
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
                detail.set(Some(value));
                fault.set(None);
            }
            Err(error) => {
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
    let metadata_dirty = Memo::new(move |_| {
        detail.with(|value| {
            value.as_ref().is_some_and(|value| {
                name.get().trim() != value.summary.name
                    || description.get().trim()
                        != value
                            .summary
                            .description
                            .as_deref()
                            .unwrap_or_default()
                            .trim()
            })
        })
    });
    let editing = RwSignal::new(false);
    let options = RwSignal::new(false);
    let confirm_delete = RwSignal::new(false);
    let audience = Memo::new(move |_| {
        detail.with(|value| {
            value
                .as_ref()
                .map(|value| super::audience_line(&value.requested_audience, &value.review))
        })
    });
    let pending_review = move || audience.get().is_some_and(super::AudienceLine::is_pending);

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

    let close_options = Callback::new(move |()| {
        options.set(false);
        confirm_delete.set(false);
        super::super::super::focus_recovery(OPTIONS_BUTTON);
    });
    let keydown = move |event: web_sys::KeyboardEvent| {
        if event.key() != "Escape" || event.is_composing() || editor.locked() {
            return;
        }
        if confirm_delete.get_untracked() {
            confirm_delete.set(false);
            super::super::super::focus_recovery("delete-collection");
        } else if options.get_untracked() {
            close_options.run(());
        } else {
            return;
        }
        event.prevent_default();
        event.stop_propagation();
    };
    view! {
        <section class="vk-collections__detail" aria-labelledby=DETAIL_HEADING>
            <Button id="collection-index-back" variant=ButtonVariant::Text leading=IconName::ArrowBack
                on_press=back>"Về Bộ sưu tập"</Button>
            <header class="vk-collections__detail-heading" on:keydown=keydown>
                <span class="vk-collections__mark">{move || detail.with(|detail| detail.as_ref().map(|value| view! {
                    <Avatar name=value.summary.name.clone() identity_key=id.get_value()
                        size=AvatarSize::Medium kind=AvatarKind::Collection decorative=true />
                }))}</span>
                <h1 id=DETAIL_HEADING tabindex="-1" class="vk-ui-heading vk-ui-type-page-title">{
                    move || detail.with(|detail| detail.as_ref().map_or_else(|| "Bộ sưu tập".into(), |value| value.summary.name.clone()))
                }</h1>
                <Show when=move || detail.with(Option::is_some)>
                    <div class="vk-collections__detail-tools">
                        <IconButton id=EDIT_BUTTON icon=IconName::EditOutline label="Sửa tên và mô tả"
                            controls="collection-metadata" expanded=editing
                            state=move || action_state(locked.get() || editing.get())
                            on_press=move |()| {
                                if let Some(value) = detail.get_untracked() {
                                    editor.notice.set(None);
                                    name.set(value.summary.name);
                                    description.set(value.summary.description.unwrap_or_default());
                                    options.set(false);
                                    confirm_delete.set(false);
                                    editing.set(true);
                                    super::super::super::focus_recovery("edit-collection-name");
                                }
                            } />
                        <IconButton id=OPTIONS_BUTTON icon=IconName::MoreVert label="Tùy chọn bộ sưu tập"
                            controls="collection-settings" expanded=options
                            state=move || action_state(editor.locked() || editing.get())
                            on_press=move |()| {
                                if options.get_untracked() {
                                    close_options.run(());
                                } else {
                                    options.set(true);
                                }
                            } />
                    </div>
                </Show>
            </header>
            <Show when=move || settled.get().is_none()>
                <crate::ui::PendingRead label="Đang tải bộ sưu tập…" />
            </Show>
            {move || fault.get().map(|error| view! {
                <ReadProblem label=if error == ApiError::NotFound { "Bộ sưu tập không còn khả dụng." } else { "Chưa tải được bộ sưu tập." }
                    inline=detail.with_untracked(Option::is_some) retry=Callback::new(move |()| editor.reload()) />
            })}
            <Show when=move || detail.with(Option::is_some)>
                {move || detail.with(|item| item.as_ref().and_then(|item| item.summary.description.clone()))
                    .map(|text| view! { <p class="vk-collections__description vk-collections__detail-description">{text}</p> })}
                // #987: one status node that keeps its live region; a pending request swaps the
                // separator for a chip instead of mounting a new element.
                <p class="vk-collections__detail-status">
                    <span>{move || detail.with(|item| item.as_ref().map(|item| format!("{} tác phẩm", item.members.len())))}</span>
                    <span aria-hidden="true">{move || if pending_review() { "" } else { " · " }}</span>
                    <span role="status" data-testid="collection-audience"
                        class:vk-collections__review-chip=pending_review>{move || audience.get().map(super::AudienceLine::text)}</span>
                </p>
            </Show>
            <WriteFeedback editor />
            <div id="collection-metadata">
                <Show when=move || editing.get()>
                    <MetadataForm prefix="edit-collection" name description locked label="Lưu tên và mô tả" cancel=cancel_edit
                        cancel_locked=Signal::derive(move || editor.locked())
                        submit=Callback::new(move |metadata| {
                            if let Some(expected_metadata_version) = metadata_version() {
                                editor.command(id.get_value(), Command::Edit { expected_metadata_version, metadata });
                            }
                        }) />
                </Show>
            </div>
            <section id="collection-settings" class="vk-collections__settings" aria-label="Tùy chọn bộ sưu tập"
                hidden=move || !options.get() || detail.with(Option::is_none)
                on:keydown=keydown>
                <Show when=move || options.get() && detail.with(Option::is_some)>
                    <div class="vk-collections__actions">
                        <Button variant=ButtonVariant::Text state=move || action_state(
                                locked.get() || detail.with(|value| {
                                    value.as_ref().is_some_and(|value| value.review == Review::Pending)
                                })
                            )
                            on_press=move |()| {
                                if let Some(expected_metadata_version) = metadata_version() {
                                    editor.command(id.get_value(), Command::RequestPublic { expected_metadata_version });
                                }
                            }>{move || detail.with(|value| match value.as_ref().map(|value| &value.review) {
                                Some(Review::Approved) => "Kiểm tra lại yêu cầu công khai",
                                Some(Review::Rejected | Review::Retryable) => "Gửi lại để duyệt",
                                _ => "Gửi duyệt để công khai",
                            })}</Button>
                        <Show when=move || detail.with(|value| value.as_ref().is_some_and(|value| value.requested_audience == Audience::Public))>
                            <Button variant=ButtonVariant::Text state=move || action_state(locked.get())
                                on_press=move |()| editor.command(id.get_value(), Command::MakePrivate)>"Chuyển về Chỉ mình tôi"</Button>
                        </Show>
                        <Show when=move || detail.with(|value| value.as_ref().is_some_and(|value| value.review == Review::Pending))>
                            <Button variant=ButtonVariant::Text state=move || action_state(locked.get())
                                on_press=move |()| editor.reload()>"Tải lại trạng thái"</Button>
                        </Show>
                        <Button id="delete-collection" variant=ButtonVariant::DangerText expanded=confirm_delete
                            state=move || action_state(locked.get()) on_press=move |()| {
                                if confirm_delete.get_untracked() {
                                    confirm_delete.set(false);
                                } else {
                                    confirm_delete.set(true);
                                    super::super::super::focus_recovery("collection-cancel-delete");
                                }
                            }>
                            "Xóa bộ sưu tập"
                        </Button>
                    </div>
                    <Show when=move || confirm_delete.get()>
                        <p id="collection-delete-help">"Xóa bộ và thứ tự của bộ. Tác phẩm của bạn vẫn còn."</p>
                        <div class="vk-collections__actions">
                            <Button id="collection-cancel-delete" variant=ButtonVariant::Text
                                state=move || action_state(editor.locked()) on_press=move |()| {
                                    confirm_delete.set(false);
                                    super::super::super::focus_recovery("delete-collection");
                                }>"Hủy xóa"</Button>
                            <Button variant=ButtonVariant::Danger described_by="collection-delete-help" state=move || action_state(locked.get())
                                on_press=move |()| editor.command(id.get_value(), Command::Delete)>"Xác nhận xóa bộ"</Button>
                        </div>
                    </Show>
                </Show>
            </section>
            <Show when=move || detail.with(Option::is_some)>
                <div hidden=move || editing.get() || confirm_delete.get()>
                    <members::Members detail editor id locked />
                </div>
            </Show>
        </section>
    }.into_any()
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
    let mode = Signal::derive(move || {
        if locked.get() {
            FieldMode::ReadOnly
        } else {
            FieldMode::Editable
        }
    });
    view! {
        <form class="vk-collections__form" on:submit=move |event| {
            event.prevent_default();
            if !locked.get_untracked() && !composing.get_untracked()
                && !name_limit.get_untracked() && !description_limit.get_untracked() {
                let name = name.get_untracked();
                let text = description.get_untracked();
                submit.run(Metadata { name, description: (!text.trim().is_empty()).then_some(text) });
            }
        }>
            <TextField id=format!("{prefix}-name") label="Tên bộ sưu tập" value=name required=true mode
                variant=FieldVariant::Underline
                error=move || name_limit.get().then(|| "Tên vượt giới hạn lưu trữ.".to_string())
                on_input=move |input: vink_ui::TextInput| { name.set(input.value); composing.set(input.composing); } />
            <TextArea id=format!("{prefix}-description") label="Mô tả" value=description mode rows=3
                variant=FieldVariant::Underline
                error=move || description_limit.get().then(|| "Mô tả vượt giới hạn lưu trữ.".to_string())
                on_input=move |input: vink_ui::TextInput| { description.set(input.value); composing.set(input.composing); } />
            <div class="vk-collections__actions">
                <Button kind=ButtonKind::Submit variant=ButtonVariant::Filled
                    state=move || action_state(locked.get() || name_limit.get() || description_limit.get()
                        || name.with(|name| name.trim().is_empty()))>{label}</Button>
                <Button variant=ButtonVariant::Text state=move || action_state(cancel_locked.get())
                    on_press=cancel>"Hủy"</Button>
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
