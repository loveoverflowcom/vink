use leptos::prelude::*;
use vink_ui::{
    ActionState, Button, ButtonKind, ButtonVariant, FieldMode, IconName, TextArea, TextField,
};

use crate::account::Session;
use crate::api::collections as api;
use crate::api::collections::Change;
use crate::contract::{
    ApiError,
    collections::{Audience, Command, Metadata, OwnerCollection, Review},
};

mod members;

#[derive(Clone, Copy)]
struct Editor {
    principal: StoredValue<String>,
    scope: StoredValue<String>,
    session: Session,
    selection: RwSignal<Option<String>>,
    refresh: RwSignal<u64>,
    busy: RwSignal<bool>,
    pending: RwSignal<Option<Intent>>,
    error: RwSignal<Option<ApiError>>,
    notice: RwSignal<&'static str>,
}

#[derive(Clone)]
struct Intent {
    key: String,
    change: Change,
}

impl Editor {
    fn new(session: Session, scope: String, principal: String) -> Self {
        Self {
            principal: StoredValue::new(principal),
            scope: StoredValue::new(scope),
            session,
            selection: RwSignal::new(None),
            refresh: RwSignal::new(0),
            busy: RwSignal::new(false),
            pending: RwSignal::new(None),
            error: RwSignal::new(None),
            notice: RwSignal::new(""),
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

    fn select(self, id: String) {
        if !self.locked() && self.current() {
            self.error.set(None);
            self.notice.set("");
            self.selection.set(Some(id));
        }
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
        self.notice.set("");
        let principal = self.principal.get_value();
        leptos::task::spawn_local(async move {
            let result = api::write(&principal, &intent.key, &intent.change).await;
            if !self.current() {
                return;
            }
            match result {
                Ok(receipt) => {
                    match intent.change {
                        Change::Create(_) => self.selection.set(Some(receipt.collection_id)),
                        Change::Collection(_, Command::Delete) => {
                            self.selection.set(None);
                            super::super::super::focus_recovery("desk-collections-title");
                        }
                        _ => {}
                    }
                    self.pending.set(None);
                    self.notice.set(if receipt.applied {
                        "Đã lưu thay đổi."
                    } else {
                        "Bộ sưu tập đã ở trạng thái yêu cầu."
                    });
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
                    self.error.set(Some(error));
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

#[component]
pub(super) fn Workspace(session: Session, scope: String) -> AnyView {
    let editor = Editor::new(
        session,
        scope,
        session.principal.get_untracked().unwrap_or_default(),
    );
    let cursor = RwSignal::new(None::<String>);
    let list = LocalResource::new(move || {
        let principal = editor.principal.get_value();
        let cursor = cursor.get();
        editor.refresh.track();
        async move { api::list(&principal, cursor.as_deref()).await }
    });

    let create_open = RwSignal::new(false);
    let create_name = RwSignal::new(String::new());
    let create_description = RwSignal::new(String::new());
    let was_creating = RwSignal::new(false);
    Effect::new(move |_| {
        if was_creating.get()
            && editor.error.with(Option::is_some)
            && editor.pending.with(Option::is_none)
        {
            was_creating.set(false);
        }
        if was_creating.get() && editor.notice.get() == "Đã lưu thay đổi." {
            create_open.set(false);
            was_creating.set(false);
            create_name.set(String::new());
            create_description.set(String::new());
        }
    });
    view! {
        <header class="vk-collections__owner-heading">
            <super::WorkspaceTitle />
            <Button id="new-collection" variant=ButtonVariant::Outlined leading=IconName::Add
                state=move || action_state(editor.locked())
                expanded=create_open
                on_press=move |()| create_open.update(|open| *open = !*open)>"Tạo bộ sưu tập"</Button>
        </header>
        <section class="vk-collections__workspace" aria-label="Các bộ của bạn">
            <Show when=move || create_open.get()>
                <MetadataForm prefix="new-collection" name=create_name description=create_description
                    locked=Signal::derive(move || editor.locked()) label="Tạo bộ"
                    submit=Callback::new(move |metadata| {
                        was_creating.set(true);
                        cursor.set(None);
                        editor.start(Change::Create(metadata));
                    }) />
            </Show>
            <Suspense fallback=|| view! { <crate::ui::PendingRead label="Đang tải danh sách…" /> }>
                {move || match list.get() {
                    Some(Ok(page)) => view! {
                        {page.items.is_empty().then(|| view! { <crate::ui::empty_state::EmptyState compact=true
                            message=if cursor.get().is_some() { "Trang này không còn bộ sưu tập." } else { "Bạn chưa có bộ sưu tập." } /> })}
                        <ul class="vk-collections__items">
                        {page.items.into_iter().map(|item| {
                            let id = StoredValue::new(item.collection_id);
                            view! {
                                <li class="vk-collections__choice"><Button variant=ButtonVariant::Text state=move || action_state(editor.locked())
                                    pressed=Signal::derive(move || editor.selection.with(|value| value.as_ref() == Some(&id.get_value())))
                                    on_press=move |()| editor.select(id.get_value())>{item.name}</Button>
                                    {item.description.map(|text| view! { <p class="vk-collections__description">{text}</p> })}
                                </li>
                            }
                        }).collect_view()}
                        </ul>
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
        <div aria-live="polite" data-testid="collection-write-status">
            <Show when=move || editor.busy.get()><p>"Đang lưu…"</p></Show>
            <Show when=move || !editor.notice.get().is_empty()><p>{move || editor.notice.get()}</p></Show>
            {move || editor.error.get().map(|error| view! { <p role="alert">{error_text(error)}</p> })}
        </div>
        <Show when=move || editor.pending.with(Option::is_some) && !editor.busy.get()>
            <Button variant=ButtonVariant::Outlined on_press=move |()| editor.send()>"Thử lại thao tác"</Button>
        </Show>
        <For each=move || editor.selection.get() key=Clone::clone
            children=move |id| view! { <Detail id editor /> } />
    }.into_any()
}

#[component]
fn Detail(id: String, editor: Editor) -> AnyView {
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
    let confirm_delete = RwSignal::new(false);
    view! {
        <section class="vk-collections__section vk-collections__detail" aria-labelledby="edit-collection-heading">
            <h2 id="edit-collection-heading" class="vk-ui-heading">{
                move || detail.with(|detail| detail.as_ref().map_or_else(|| "Chỉnh bộ sưu tập".into(), |value| value.summary.name.clone()))
            }</h2>
            <Show when=move || settled.get().is_none()>
                <crate::ui::PendingRead label="Đang tải bộ sưu tập…" />
            </Show>
            {move || fault.get().map(|error| view! {
                <ReadProblem label=if error == ApiError::NotFound { "Bộ sưu tập không còn khả dụng." } else { "Chưa tải được bộ sưu tập." }
                    inline=detail.with_untracked(Option::is_some) retry=Callback::new(move |()| editor.reload()) />
            })}
            <Show when=move || detail.with(Option::is_some)>
                <p class="vk-muted">{move || detail.with(|item| item.as_ref().map(|item| format!("{} tác phẩm · {}", item.members.len(), audience_label(item))))}</p>
                <members::Members detail editor id locked />
                <h3 class="vk-ui-heading">"Thông tin bộ sưu tập"</h3>
                <MetadataForm prefix="edit-collection" name description locked label="Lưu tên và mô tả"
                    submit=Callback::new(move |metadata| {
                        if let Some(expected_metadata_version) = metadata_version() {
                            editor.command(id.get_value(), Command::Edit { expected_metadata_version, metadata });
                        }
                    }) />
                <section class="vk-collections__section" aria-labelledby="collection-audience-heading">
                    <h3 id="collection-audience-heading" class="vk-ui-heading">"Quyền đọc"</h3>
                    <p role="status" data-testid="collection-audience">{move || detail.with(|value| value.as_ref().map(audience_label))}</p>
                    <div class="vk-collections__actions">
                        <Button variant=ButtonVariant::Outlined state=move || action_state(
                                locked.get() || metadata_dirty.get() || detail.with(|value| {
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
                    </div>
                    <Show when=move || metadata_dirty.get()>
                        <p class="vk-muted">"Lưu tên và mô tả trước khi gửi duyệt."</p>
                    </Show>
                    <Show when=move || detail.with(|value| value.as_ref().is_some_and(|value| value.review == Review::Pending))>
                        <Button variant=ButtonVariant::Text state=move || action_state(locked.get())
                            on_press=move |()| editor.reload()>"Tải lại trạng thái"</Button>
                    </Show>
                </section>

                <div class="vk-collections__section">
                    <Button id="delete-collection" variant=ButtonVariant::DangerText expanded=confirm_delete
                        state=move || action_state(locked.get()) on_press=move |()| confirm_delete.update(|open| *open = !*open)>
                        {move || if confirm_delete.get() { "Hủy xóa" } else { "Xóa bộ sưu tập" }}
                    </Button>
                    <Show when=move || confirm_delete.get()>
                        <p id="collection-delete-help">"Xóa bộ và thứ tự của bộ. Tác phẩm của bạn vẫn còn."</p>
                        <Button variant=ButtonVariant::Danger described_by="collection-delete-help" state=move || action_state(locked.get())
                            on_press=move |()| editor.command(id.get_value(), Command::Delete)>"Xác nhận xóa bộ"</Button>
                    </Show>
                </div>
            </Show>
        </section>
    }.into_any()
}

fn audience_label(collection: &OwnerCollection) -> &'static str {
    match (&collection.requested_audience, &collection.review) {
        (Audience::Private, _) => "Chỉ mình tôi",
        (Audience::Public, Review::Idle) => "Đang ẩn. Hãy gửi tên và mô tả mới để duyệt.",
        (Audience::Public, Review::Pending) => "Chờ kiểm duyệt tên và mô tả",
        (Audience::Public, Review::Approved) => "Đã duyệt theo chính sách tại thời điểm xét",
        (Audience::Public, Review::Rejected) => "Tên hoặc mô tả chưa được duyệt",
        (Audience::Public, Review::Retryable) => "Chưa kiểm duyệt được. Có thể gửi lại.",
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
    label: &'static str,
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
                error=move || name_limit.get().then(|| "Tên vượt giới hạn lưu trữ.".to_string())
                on_input=move |input: vink_ui::TextInput| { name.set(input.value); composing.set(input.composing); } />
            <TextArea id=format!("{prefix}-description") label="Mô tả" value=description mode rows=3
                error=move || description_limit.get().then(|| "Mô tả vượt giới hạn lưu trữ.".to_string())
                on_input=move |input: vink_ui::TextInput| { description.set(input.value); composing.set(input.composing); } />
            <Button kind=ButtonKind::Submit variant=ButtonVariant::Filled
                state=move || action_state(locked.get() || name_limit.get() || description_limit.get()
                    || name.with(|name| name.trim().is_empty()))>{label}</Button>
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
