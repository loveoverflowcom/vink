mod avatar;
mod driver;
mod handle;
mod read;

use super::{
    ProfilePage,
    inline::{Confirm, Field, Policy, Status},
    privacy::{PrivacySelect, choice_id},
};
use crate::{
    account::Session,
    api,
    contract::profile::{OwnProfile, Visibility},
};
use driver::{DraftSlot, Driver, Form};
use leptos::{prelude::*, task::spawn_local_scoped_with_cancellation};
pub(super) use read::OwnProfileLink;
use read::RetryProfileRead;
pub(crate) use read::provide_profile;
use vink_ui::{
    ActionState, ActionSurface, Button, ButtonVariant, ConfirmDialog, DismissPolicy, FieldVariant,
    Heading, HeadingLevel, Icon, IconButton, IconName, IconSize, TextArea, TextField, TextInput,
    TypeRole,
};
use wasm_bindgen::JsCast;

#[component]
pub(super) fn OwnProfileHost(scope: String, page: ProfilePage) -> impl IntoView {
    match page {
        ProfilePage::Edit => view! { <EditProfileHost scope /> }.into_any(),
        ProfilePage::Privacy => view! { <PrivacyProfileHost scope /> }.into_any(),
    }
}

#[component]
fn EditProfileHost(scope: String) -> impl IntoView {
    let read = read::ProfileRead::current();
    let scope = StoredValue::new(scope);
    let ready = move || scope.with_value(|scope| read.ready(scope));
    view! {
        <Show when=ready fallback=move || {
            (!read.failed()).then(|| view! { <crate::ui::PendingRead label="Đang tải hồ sơ của bạn…" shape=vink_ui::SkeletonShape::Byline /> })
        }>
            {read.driver().map(|driver| view! { <ProfileForm scope driver page=ProfilePage::Edit /> })}
        </Show>
        <Show when=move || read.failed()>
            <div class="grid justify-items-start gap-vk-2">
                <p role="status">{move || if ready() {
                    "Chưa cập nhật được hồ sơ của bạn."
                } else {
                    "Chưa tải được hồ sơ của bạn."
                }}</p>
                <RetryProfileRead read />
            </div>
        </Show>
    }
}

#[component]
fn ProfileReadError(retry: impl Fn() + Send + Sync + 'static) -> impl IntoView {
    view! {
        <div class="grid justify-items-start gap-vk-2">
            <p role="alert">"Chưa tải được hồ sơ của bạn."</p>
            <Button leading=IconName::Refresh variant=ButtonVariant::Tonal
                on_press=move |_| retry()>"Thử lại"</Button>
        </div>
    }
}

#[component]
fn PrivacyProfileHost(scope: String) -> impl IntoView {
    let session = Session::current();
    let attempt = RwSignal::new(0u64);
    let key = StoredValue::new(scope);
    let loaded = RwSignal::new(None);
    let draft = DraftSlot::current();
    Effect::new(move |_| {
        attempt.track();
        loaded.set(None);
        spawn_local_scoped_with_cancellation(async move {
            loaded.set(Some(api::load_own_profile().await));
        });
    });
    move || match loaded.get() {
        None => view! { <crate::ui::PendingRead label="Đang tải quyền riêng tư…" /> }.into_any(),
        Some(Ok(profile)) if same_owner(session, key, &profile) => {
            let driver = draft.mount(session, key.get_value(), profile);
            view! { <ProfileForm scope=key driver page=ProfilePage::Privacy /> }.into_any()
        }
        Some(_) => view! {
            <ProfileReadError retry=move || attempt.update(|value| *value += 1) />
        }
        .into_any(),
    }
}

fn same_owner(session: Session, scope: StoredValue<String>, profile: &OwnProfile) -> bool {
    scope.try_get_value().is_some_and(|scope| {
        session.profile_scope.get_untracked().as_deref() == Some(scope.as_str())
            && session.principal.get_untracked().as_deref() == Some(profile.principal_id.as_str())
    })
}

fn announce_change() {
    crate::public_reads::invalidate_author_attribution();
    if let Ok(channel) = web_sys::BroadcastChannel::new(super::CHANNEL) {
        let _ = channel.post_message(&wasm_bindgen::JsValue::NULL);
        channel.close();
    }
}

#[component]
fn ProfileForm(scope: StoredValue<String>, driver: Driver, page: ProfilePage) -> impl IntoView {
    let session = Session::current();
    let editing = page == ProfilePage::Edit;
    let handle = editing.then(|| {
        let principal = driver
            .state
            .with_untracked(|editor| editor.acked.principal_id.clone());
        handle::Controller::new(session, scope, principal)
    });
    let form = Form(StoredValue::new(driver.clone()));
    if let Some(handle) = handle {
        handle.refresh();
    }
    super::observe_changes(move || {
        if let Some(handle) = handle {
            handle.refresh();
        } else {
            driver.refresh();
        }
    });
    let unsaved = move || {
        form.read(|e| {
            if editing {
                e.unsaved()
            } else {
                e.privacy_unsaved()
            }
        })
    };
    let unload = window_event_listener(leptos::ev::beforeunload, move |ev| {
        if unsaved() {
            ev.prevent_default();
        }
    });
    on_cleanup(move || unload.remove());
    let guard = crate::navigation::use_navigation_guard();
    let destination = RwSignal::new(None::<String>);
    let source_link = StoredValue::new_local(None::<web_sys::HtmlAnchorElement>);
    let released = StoredValue::new(false);
    let registration = guard.register(move |to| {
        if released.get_value() || !unsaved() {
            return false;
        }
        let link = document()
            .active_element()
            .and_then(|el| el.closest("a[href]").ok().flatten())
            .and_then(|el| el.dyn_into::<web_sys::HtmlAnchorElement>().ok())
            .filter(|a| link_destination(a) == to);
        source_link.set_value(link);
        destination.set(Some(to.to_string()));
        true
    });
    let leave = move |_| {
        let Some(to) = destination.get_untracked() else {
            return;
        };
        let link = source_link.get_value();
        destination.set(None);
        // Let Dialog restore focus before the link's own return/focus handler runs.
        request_animation_frame(move || {
            if released.try_set_value(true).is_some() {
                return;
            }
            if let Some(a) = link.filter(|a| a.is_connected() && link_destination(a) == to) {
                a.click();
            } else {
                guard.go(&to);
            }
            released.try_set_value(false);
        });
    };
    on_cleanup(move || guard.unregister(registration));
    let announcement = Memo::new(move |_| {
        form.read(|e| {
            [Field::Name, Field::Bio]
                .into_iter()
                .filter(|_| editing)
                .chain(Policy::ALL.map(Field::Policy))
                .filter_map(|field| {
                    let msg = feedback(e.status(field), field);
                    (!msg.is_empty()).then(|| format!("{}. {msg}", field.label()))
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
    });
    let leave_title = if editing {
        "Rời Chỉnh hồ sơ?"
    } else {
        "Rời Quyền riêng tư?"
    };
    view! {
        <div class="vk-profile-form grid min-w-0 gap-vk-6" class:vk-account-settings-enter=!editing>
            {handle.map(|handle| view! {
                <avatar::ProfileAvatar form />
                <div id="profile-fields" class="vk-profile-identity grid min-w-0 gap-vk-4">
                    <InlineText form field=Field::Name />
                    <InlineText form field=Field::Bio />
                    <handle::HandleRow controller=handle />
                </div>
                <handle::HandleDialog controller=handle />
            })}
            <ProfilePrivacyFields form editing />
            <p id="profile-message" role="status" aria-atomic="true" class="sr-only">{announcement}</p>
        </div>
        <ConfirmDialog id="profile-leave" open=Signal::derive(move || destination.with(Option::is_some))
            title=leave_title
            consequence="Bạn có thay đổi chưa được xác nhận. Bản nháp được giữ trong phiên này."
            confirm_label="Giữ bản nháp và rời trang" cancel_label="Ở lại" dismiss=DismissPolicy::EscapeOnly
            cancel_id="profile-stay" confirm_id="profile-leave-keep"
            on_cancel=move |()| destination.set(None) on_confirm=leave />
    }
}

/// Grouped settings list: each group is a short label over tonal rows. Rows show the stored
/// value; a fixed fact (the avatar) is a static row without a control.
#[component]
fn ProfilePrivacyFields(form: Form, editing: bool) -> impl IntoView {
    view! {
        <div id="quyen-rieng-tu" tabindex="-1" role="group"
            aria-labelledby=if editing { "profile-privacy-heading" } else { "privacy-heading" }
            class="vk-profile-privacy grid min-w-0 gap-vk-6 focus-visible:outline-2 focus-visible:[outline-color:var(--vk-focus-ring)]"
            class:pt-vk-4=editing>
            {editing.then(|| view! {
                <Heading id="profile-privacy-heading" level=HeadingLevel::H2 role=TypeRole::Title>"Quyền riêng tư"</Heading>
            })}
            <PolicyList id="profile-privacy-profile" label="Hồ sơ">
                <Show when=move || form.read(|e| e.acked.avatar_picker.is_some())>
                    <AvatarVisibilityRow />
                </Show>
                <PolicyField form policy=Policy::Bio />
            </PolicyList>
            <PolicyList id="profile-privacy-followers" label="Người theo dõi bạn">
                <PolicyField form policy=Policy::FollowersList />
                <PolicyField form policy=Policy::FollowersCount />
            </PolicyList>
            <PolicyList id="profile-privacy-following" label="Bạn đang theo dõi">
                <PolicyField form policy=Policy::Following />
            </PolicyList>
        </div>
    }
}

/// The avatar has no visibility choice: a static row states the fact, without focus or chevron.
#[component]
fn AvatarVisibilityRow() -> impl IntoView {
    view! {
        <div id="profile-avatar-visibility" class="vk-profile-setting-row vk-profile-setting-row--static">
            <span class="text-vk-label font-vk-role-label text-vk-on-surface wrap-anywhere">"Ảnh đại diện"</span>
            <span class="vk-profile-setting-row__value">
                <Icon name=IconName::Public size=IconSize::Small />
                <span>"Luôn công khai"</span>
            </span>
        </div>
    }
}

fn link_destination(link: &web_sys::HtmlAnchorElement) -> String {
    format!("{}{}{}", link.pathname(), link.search(), link.hash())
}

/// One text field with its own ✓ / ✕. Only ✓ or the keyboard sends; leaving the field keeps the
/// text on screen and says it is not saved.
#[component]
fn InlineText(form: Form, field: Field) -> impl IntoView {
    let composing = StoredValue::new(false);
    let focused = RwSignal::new(false);
    let value = Memo::new(move |_| form.read(|e| e.text(field)));
    let confirm = Memo::new(move |_| form.read(|e| e.confirm(field)));
    let error = Memo::new(move |_| {
        form.read(|e| e.invalid(field).then(|| feedback(Status::Invalid, field)))
    });
    let draft = Signal::derive(move || {
        !focused.get() && matches!(confirm.get(), Confirm::Ready { retry: false, .. })
    });
    let typed = Callback::new(move |input: TextInput| {
        composing.set_value(input.composing);
        form.change(|e| e.input(field, input.value));
    });
    let is_field = move |target: Option<web_sys::EventTarget>| {
        target
            .and_then(|node| node.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|node| node.id() == field.id())
    };
    let keydown = move |event: web_sys::KeyboardEvent| {
        if !is_field(event.target())
            || composing.get_value()
            || event.is_composing()
            || event.key_code() == 229
            || event.default_prevented()
        {
            return;
        }
        match event.key().as_str() {
            "Escape" => {
                event.prevent_default();
                form.change(|e| e.escape(field));
            }
            "Enter" if field == Field::Name || event.ctrl_key() || event.meta_key() => {
                event.prevent_default();
                // A held shortcut must not retry a write after a lost response.
                if !event.repeat() {
                    form.save(field);
                }
            }
            _ => {}
        }
    };
    let note_id = format!("{}-note", field.id());
    let note = if field == Field::Name {
        "Luôn công khai, có thể trùng tên. Nhấn Enter để lưu, Esc để hủy."
    } else {
        "Nhấn Ctrl + Enter để lưu, Esc để hủy."
    };
    let actions = move || view! { <ConfirmActions form field confirm composing /> };
    view! {
        <div class="grid min-w-0 gap-vk-1"
            on:compositionstart=move |_| composing.set_value(true)
            on:focusin=move |event| focused.set(is_field(event.target()))
            on:focusout=move |_| { focused.try_set(false); }
            on:keydown=keydown>
            // Scope and commit hints are descriptions, not visible help; errors and save status stay visible.
            {if field==Field::Name {
                view!{<TextField id=field.id() label=field.label() value on_input=typed error required=true native_required=true
                    variant=FieldVariant::Underline described_by=Some(note_id.clone()) actions />}.into_any()
            } else {
                view!{<TextArea id=field.id() label=field.label() value on_input=typed error rows=3 grow=true grow_unbounded=true
                    placeholder="Viết đôi lời về bạn…"
                    variant=FieldVariant::Underline described_by=Some(note_id.clone()) actions />}.into_any()
            }}
            <p id=note_id hidden>{note}</p>
            // Validation takes the reserved line unless an earlier save also needs recovery.
            <div class="min-h-[1lh] min-w-0 text-vk-caption"
                class:hidden=move || form.read(|e| e.status(field) == Status::Invalid)>
                <Feedback form field draft />
            </div>
        </div>
    }
}

/// ✓ saves the text on screen and ✕ returns to the saved one, in the field's reserved space.
#[component]
fn ConfirmActions(
    form: Form,
    field: Field,
    confirm: Memo<Confirm>,
    composing: StoredValue<bool>,
) -> impl IntoView {
    let name = field.label().to_lowercase();
    let cancel_label = format!("Hủy thay đổi {name}");
    let save_label = Signal::derive(move || match confirm.get() {
        Confirm::Ready { retry: true, .. }
            if form.read(|e| e.status(field)) == Status::CheckFailed =>
        {
            format!("Kiểm tra lần lưu: {}", field.label())
        }
        Confirm::Ready { retry: true, .. } => format!("Thử lại: {}", field.label()),
        _ => format!("Lưu {name}"),
    });
    let state = Signal::derive(move || match confirm.get() {
        Confirm::Saving => ActionState::Pending {
            status: feedback(Status::Saving, field),
        },
        _ => ActionState::Enabled,
    });
    let on_button = move || {
        document().active_element().is_some_and(|el| {
            el.id()
                .strip_prefix(field.id())
                .is_some_and(|suffix| matches!(suffix, "-save" | "-cancel"))
        })
    };
    let focus_text = move || {
        if let Some(el) = document().get_element_by_id(field.id())
            && let Some(input) = el.dyn_ref::<web_sys::HtmlElement>()
        {
            let _ = input.focus();
        }
    };
    // Check focus before Show removes the button. By the next effect the browser
    // may already have moved focus to body, losing which field owned it.
    let show_save = move || {
        let visible = confirm.get() != Confirm::Hidden;
        if !visible && on_button() {
            focus_text();
        }
        visible
    };
    let act = move |run: &dyn Fn()| {
        // Blur is not proof that the IME committed its last syllable. Do not replay a
        // click later: a following input may already belong to a different draft.
        if composing.get_value() {
            focus_text();
            return;
        }
        let return_focus = on_button();
        run();
        if return_focus || form.read(|e| e.invalid(field)) {
            focus_text();
        }
    };
    let cancellable =
        Memo::new(move |_| matches!(confirm.get(), Confirm::Ready { cancel: true, .. }));
    view! {
        <Show when=show_save>
            <span class="vk-profile-confirm">
                <IconButton id=format!("{}-save", field.id()) icon=IconName::Check label=save_label state
                    on_press=move |_| act(&|| form.save(field)) />
            </span>
        </Show>
        <Show when=move || cancellable.get()>
            <span class="vk-profile-confirm">
                <IconButton id=format!("{}-cancel", field.id()) icon=IconName::Close label=cancel_label.clone()
                    surface=ActionSurface::Tonal
                    on_press=move |_| act(&|| form.change(|e| e.escape(field))) />
            </span>
        </Show>
    }
}

fn feedback(status: Status, field: Field) -> String {
    let message = match status {
        Status::Idle => "",
        Status::Queued => "Chờ lưu…",
        Status::Saving => "Đang lưu…",
        Status::CheckFailed | Status::Unconfirmed => "Chưa xác nhận được lần lưu.",
        Status::RefreshFailed => "Chưa tải được hồ sơ mới nhất.",
        Status::Retry => "Chưa lưu được.",
        Status::Saved => "Đã lưu.",
        Status::ReviewPrivacy => "Hãy kiểm tra quyền hiện tại trước khi chọn lại.",
        Status::Invalid if field == Field::Name => "Nhập bút danh hợp lệ, tối đa 80 ký tự.",
        Status::Invalid => "Nhập Giới thiệu hợp lệ, tối đa 500 ký tự.",
    };
    if status == Status::CheckFailed && !matches!(field, Field::Policy(_)) {
        format!("{message} Bấm dấu tích để kiểm tra.")
    } else if retryable(status) && !matches!(field, Field::Policy(_)) {
        format!("{message} Bấm dấu tích để thử lại.")
    } else {
        message.into()
    }
}

fn retryable(status: Status) -> bool {
    matches!(
        status,
        Status::Retry | Status::Unconfirmed | Status::CheckFailed | Status::RefreshFailed
    )
}

/// `draft`: an edited text field without focus. A text field retries with its ✓; a privacy row
/// has no such pair, so it keeps a button here.
#[component]
fn Feedback(
    form: Form,
    field: Field,
    #[prop(optional, into)] draft: Signal<bool>,
) -> impl IntoView {
    let status = Memo::new(move |_| form.read(|e| e.status(field)));
    let message = Memo::new(move |_| match status.get() {
        Status::Invalid => String::new(),
        Status::Idle if draft.get() => "Chưa lưu.".into(),
        status => feedback(status, field),
    });
    let icon = move || match status.get() {
        Status::Saved => Some(IconName::Check),
        status if retryable(status) => Some(IconName::Error),
        _ => None,
    };
    view! {
        <Show when=move || message.with(|text| !text.is_empty())>
            <div id=format!("{}-feedback",field.id()) class="flex min-w-0 flex-wrap items-center gap-x-vk-2 gap-y-vk-1 text-vk-caption text-vk-on-surface-variant wrap-anywhere">
                <span class="inline-flex min-w-0 items-center gap-vk-1">
                    {move || icon().map(|name| view! { <Icon name size=IconSize::Small /> })}
                    <span>{message}</span>
                </span>
                <Show when=move || matches!(field, Field::Policy(_)) && retryable(status.get())>
                    <Button variant=ButtonVariant::Text accessible_label=format!("Thử lại: {}",field.label())
                        on_press=move |_| {
                            form.save(field);
                            super::super::focus_recovery(format!("{}-row", field.id()));
                        }>"Thử lại"</Button>
                </Show>
            </div>
        </Show>
    }
}

/// One settings group: a short label over tonal rows that read as one block.
#[component]
fn PolicyList(id: &'static str, label: &'static str, children: Children) -> impl IntoView {
    let label_id = format!("{id}-label");
    let labelled_by = label_id.clone();
    view! {
        <div id=id role="group" aria-labelledby=labelled_by class="grid min-w-0 gap-vk-2">
            <p id=label_id class="m-0 text-vk-label font-vk-role-label text-vk-on-surface-variant">{label}</p>
            <div class="vk-profile-settings-list">{children()}</div>
        </div>
    }
}

/// Row name and its description. The description is announced with the choice, not shown;
/// Field::label stays the full name for save announcements.
fn row_copy(policy: Policy) -> (&'static str, &'static str) {
    match policy {
        Policy::Bio => (
            "Giới thiệu",
            "Ai xem được phần giới thiệu trên trang tác giả của bạn.",
        ),
        Policy::FollowersList => (
            "Danh sách",
            "Ai xem được danh sách những người đang theo dõi bạn.",
        ),
        Policy::FollowersCount => ("Số lượng", "Số người theo dõi hiện trên trang tác giả."),
        Policy::Following => (
            "Số lượng và danh sách",
            "Ai xem được số lượng và danh sách người bạn đang theo dõi.",
        ),
    }
}

fn disclosure(policy: Policy) -> (&'static str, &'static str) {
    match policy {
        Policy::Bio => (
            "Công khai phần giới thiệu?",
            "Mọi người sẽ thấy phần giới thiệu trên hồ sơ của bạn.",
        ),
        Policy::FollowersList => (
            "Công khai danh sách người theo dõi?",
            "Mọi người sẽ thấy danh sách những người theo dõi bạn. Quyền xem số lượng vẫn giữ nguyên.",
        ),
        Policy::FollowersCount => (
            "Công khai số người theo dõi?",
            "Mọi người sẽ thấy số người theo dõi bạn. Quyền xem danh sách vẫn giữ nguyên.",
        ),
        Policy::Following => (
            "Công khai người bạn đang theo dõi?",
            "Mọi người sẽ thấy cả số lượng và danh sách những người bạn đang theo dõi.",
        ),
    }
}

#[component]
fn PolicyField(form: Form, policy: Policy) -> impl IntoView {
    let field = Field::Policy(policy);
    #[derive(Clone, Copy)]
    enum Disclosure {
        Ask(i64),
        Sending,
    }
    let proposed = RwSignal::new(None::<Disclosure>);
    let sending = move || matches!(proposed.get(), Some(Disclosure::Sending));
    Effect::new(move |_| {
        if sending() && form.read(|e| e.status(field) != Status::Saving) {
            // A stale version or a failed read-back must leave recovery controls reachable.
            proposed.set(None);
            super::super::focus_recovery(format!("{}-row", field.id()));
        }
    });
    let committed = Memo::new(move |_| form.read(|e| policy.visibility(e.acked.policies)));
    let outstanding = Memo::new(move |_| {
        form.read(|e| {
            !matches!(
                e.status(field),
                Status::Idle | Status::Saved | Status::ReviewPrivacy
            )
        })
    });
    let cancel = move || {
        proposed.set(None);
        super::super::focus_recovery(choice_id(field.id(), committed.get_untracked()));
    };
    let submit = move |visibility, version| {
        form.change(|e| e.set_policy(policy, visibility, version));
        form.pump();
        if visibility == Visibility::Owner {
            super::super::focus_recovery(format!("{}-row", field.id()));
        }
    };
    let (label, help) = row_copy(policy);
    let (title, context) = disclosure(policy);
    view! {
        <div class="vk-profile-setting-row focus-visible:outline-2 focus-visible:[outline-color:var(--vk-focus-ring)]"
            id=format!("{}-row",field.id()) tabindex="-1"
            role="group" aria-label=format!("Quyền riêng tư: {}",policy.subject())>
            <PrivacySelect id=field.id() label help value=committed disabled=outstanding
                on_change=move |visibility|{
                    if visibility != committed.get_untracked() && proposed.get_untracked().is_none() {
                        let version = form.read(|e| e.acked.profile_version);
                        match visibility {
                            Visibility::Owner => submit(visibility, version),
                            Visibility::Everyone => proposed.set(Some(Disclosure::Ask(version))),
                        }
                    }
                } />
            <ConfirmDialog id=format!("{}-dialog", field.id())
                open=Signal::derive(move || proposed.get().is_some())
                state=Signal::derive(move || if sending() {
                    ActionState::pending(feedback(Status::Saving, field))
                } else {
                    ActionState::Enabled
                })
                title consequence=context confirm_label="Công khai" cancel_label="Hủy"
                cancel_variant=ButtonVariant::Tonal
                dismiss=DismissPolicy::EscapeAndOutside
                cancel_id=format!("{}-cancel", field.id()) confirm_id=format!("{}-confirm", field.id())
                on_cancel=move |()| cancel()
                on_confirm=move |()| {
                    if let Some(Disclosure::Ask(version)) = proposed.get_untracked() {
                        proposed.set(Some(Disclosure::Sending));
                        submit(Visibility::Everyone, version);
                    }
                } />
            <Feedback form field />
        </div>
    }
}
