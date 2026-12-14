mod avatar;
mod driver;
mod handle;
mod read;

use super::{
    ProfilePage,
    inline::{Field, Policy, Status},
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
    Button, ButtonVariant, Dialog, DismissPolicy, FieldVariant, Heading, HeadingLevel, Icon,
    IconName, IconSize, TextArea, TextField, TextInput, TypeRole,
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
            (!read.failed()).then(|| view! { <crate::ui::PendingRead label="Đang tải hồ sơ của bạn…" shape=vink_ui::SkeletonShape::ListItem /> })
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
    let navigating = StoredValue::new(false);
    let down = window_event_listener(leptos::ev::mousedown, move |ev| {
        navigating.set_value(
            ev.target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .and_then(|el| el.closest("a[href]").ok().flatten())
                .is_some(),
        );
    });
    let up = window_event_listener(leptos::ev::mouseup, move |_| navigating.set_value(false));
    let unload = window_event_listener(leptos::ev::beforeunload, move |ev| {
        if unsaved() {
            ev.prevent_default();
        }
    });
    on_cleanup(move || {
        down.remove();
        up.remove();
        unload.remove();
    });
    let guard = crate::navigation::use_navigation_guard();
    let destination = RwSignal::new(None::<String>);
    let skip_blur =
        Signal::derive(move || navigating.get_value() || destination.with(Option::is_some));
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
        navigating.set_value(true);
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
            navigating.try_set_value(false);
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
                    (!msg.is_empty()).then(|| format!("{}. {}", field.label(), msg))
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
                    <InlineText form field=Field::Name skip_blur />
                    <InlineText form field=Field::Bio skip_blur />
                    <handle::HandleRow controller=handle />
                </div>
                <handle::HandleDialog controller=handle />
            })}
            <ProfilePrivacyFields form editing />
            <p id="profile-message" role="status" aria-atomic="true" class="sr-only">{announcement}</p>
        </div>
        <Dialog id="profile-leave" open=Signal::derive(move ||destination.with(Option::is_some))
            title=String::from(leave_title) dismiss=DismissPolicy::EscapeOnly
            on_dismiss=move |_|destination.set(None)
            actions=move ||view!{
                <Button id="profile-stay" variant=ButtonVariant::Text on_press=move |_|destination.set(None)>"Ở lại"</Button>
                <Button id="profile-leave-keep" on_press=leave>"Giữ bản nháp và rời trang"</Button>
            }>
            <p>"Bạn có thay đổi chưa được xác nhận. Bản nháp được giữ trong phiên này."</p>
        </Dialog>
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

#[component]
fn InlineText(form: Form, field: Field, skip_blur: Signal<bool>) -> impl IntoView {
    let composing = StoredValue::new(false);
    let pending_blur = StoredValue::new(false);
    let value = Memo::new(move |_| form.read(|e| e.text(field)));
    let error = Memo::new(move |_| {
        form.read(|e| {
            e.invalid(field)
                .then(|| feedback(Status::Invalid, field).to_owned())
        })
    });
    let typed = Callback::new(move |input: TextInput| {
        composing.set_value(input.composing);
        form.change(|e| e.input(field, input.value));
        if !input.composing && pending_blur.get_value() {
            // Some IMEs deliver the final input after compositionend in this frame.
            request_animation_frame(move || {
                if form.live()
                    && pending_blur.try_get_value() == Some(true)
                    && !composing.get_value()
                {
                    pending_blur.set_value(false);
                    if !skip_blur.get_untracked() {
                        form.commit(field);
                    }
                }
            });
        }
    });
    let is_field = move |target: Option<web_sys::EventTarget>| {
        target
            .and_then(|node| node.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|node| node.id() == field.id())
    };
    let blur = move |event: web_sys::FocusEvent| {
        // Removing a focused private field can dispatch focusout during scope teardown.
        if !form.live() || !is_field(event.target()) || skip_blur.get_untracked() {
            return;
        }
        if composing.get_value() {
            pending_blur.set_value(true);
        } else {
            form.commit(field);
        }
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
                form.commit(field);
            }
            _ => {}
        }
    };
    let note_id = format!("{}-note", field.id());
    let note = if field == Field::Name {
        "Luôn công khai, có thể trùng tên."
    } else {
        "Lưu khi rời ô hoặc nhấn Ctrl + Enter."
    };
    view! {
        <div class="grid min-w-0 gap-vk-1"
            on:compositionstart=move |_| composing.set_value(true)
            on:focusin=move |_| pending_blur.set_value(false) on:focusout=blur on:keydown=keydown>
            // Scope and commit hints are descriptions, not visible help; errors and save status stay visible.
            {if field==Field::Name {
                view!{<TextField id=field.id() label=field.label() value on_input=typed error required=true native_required=true
                    variant=FieldVariant::Underline described_by=Some(note_id.clone()) />}.into_any()
            } else {
                view!{<TextArea id=field.id() label=field.label() value on_input=typed error rows=3 grow=true
                    placeholder="Viết đôi lời về bạn…"
                    variant=FieldVariant::Underline described_by=Some(note_id.clone()) />}.into_any()
            }}
            <p id=note_id hidden>{note}</p>
            <Feedback form field />
        </div>
    }
}

fn feedback(status: Status, field: Field) -> &'static str {
    match status {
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
    }
}

#[component]
fn Feedback(form: Form, field: Field) -> impl IntoView {
    let status = Memo::new(move |_| form.read(|e| e.status(field)));
    let refocus = move || match field {
        Field::Policy(_) => super::super::focus_recovery(format!("{}-row", field.id())),
        _ => super::super::focus_recovery(field.id()),
    };
    let icon = move || match status.get() {
        Status::Saved => Some(IconName::Check),
        Status::Retry | Status::Unconfirmed | Status::CheckFailed | Status::RefreshFailed => {
            Some(IconName::Error)
        }
        _ => None,
    };
    view! {
        <Show when=move ||!matches!(status.get(),Status::Idle|Status::Invalid)>
            <div id=format!("{}-feedback",field.id()) class="flex min-w-0 flex-wrap items-center gap-x-vk-2 gap-y-vk-1 text-vk-caption text-vk-on-surface-variant wrap-anywhere">
                <span class="inline-flex min-w-0 items-center gap-vk-1">
                    {move || icon().map(|name| view! { <Icon name size=IconSize::Small /> })}
                    <span>{move ||feedback(status.get(),field)}</span>
                </span>
                <Show when=move ||matches!(status.get(),Status::Retry|Status::Unconfirmed|Status::CheckFailed|Status::RefreshFailed)>
                    <Button variant=ButtonVariant::Text accessible_label=format!("Thử lại: {}",field.label())
                        on_press=move |_|{form.retry(field);refocus();}>"Thử lại"</Button>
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
            "Người bạn đang theo dõi. Đổi chiều nào cũng cần xác nhận.",
        ),
    }
}

/// The confirmation names the concrete result of narrowing (or, for Following, of either way).
fn confirmation(policy: Policy, visibility: Visibility) -> (&'static str, String, &'static str) {
    if policy == Policy::Following {
        return if visibility == Visibility::Everyone {
            (
                "Công khai người bạn đang theo dõi?",
                "Mọi người sẽ thấy số lượng và danh sách người bạn đang theo dõi.".to_owned(),
                "Công khai",
            )
        } else {
            (
                "Ẩn người bạn đang theo dõi?",
                "Chỉ bạn sẽ thấy số lượng và danh sách người bạn đang theo dõi.".to_owned(),
                "Chuyển sang Chỉ mình tôi",
            )
        };
    }
    let (title, action) = match policy {
        Policy::Bio => ("Ẩn giới thiệu?", "Ẩn giới thiệu"),
        Policy::FollowersList => ("Ẩn danh sách người theo dõi?", "Ẩn danh sách"),
        Policy::FollowersCount => ("Ẩn số người theo dõi?", "Ẩn số lượng"),
        Policy::Following => unreachable!("handled above"),
    };
    (
        title,
        format!(
            "Chuyển {} sang Chỉ mình tôi? Sau khi lưu, bạn chưa thể công khai lại trường này.",
            Field::Policy(policy).label()
        ),
        action,
    )
}

#[component]
fn PolicyField(form: Form, policy: Policy) -> impl IntoView {
    let field = Field::Policy(policy);
    let following = policy == Policy::Following;
    let proposed = RwSignal::new(None::<(Visibility, i64)>);
    let committed = Memo::new(move |_| form.read(|e| policy.visibility(e.acked.policies)));
    let locked = Signal::derive(move || !following && committed.get() == Visibility::Owner);
    let outstanding = Memo::new(move |_| {
        form.read(|e| {
            !matches!(
                e.status(field),
                Status::Idle | Status::Saved | Status::ReviewPrivacy
            )
        })
    });
    let value = Signal::derive(move || {
        if !following && (proposed.with(Option::is_some) || outstanding.get()) {
            Visibility::Owner
        } else {
            committed.get()
        }
    });
    let cancel = move || {
        proposed.set(None);
        super::super::focus_recovery(choice_id(field.id(), committed.get_untracked()));
    };
    let cancel_id = format!("{}-cancel", field.id());
    let focus_id = cancel_id.clone();
    let consequence_id = format!("{}-consequence", field.id());
    let row_id = format!("{}-row", field.id());
    let focus_row_id = row_id.clone();
    let (label, help) = row_copy(policy);
    Effect::new(move |_| {
        if proposed
            .get()
            .is_some_and(|(visibility, _)| visibility == committed.get())
        {
            cancel();
        }
    });
    view! {
        <div class="vk-profile-setting-row focus-visible:outline-2 focus-visible:[outline-color:var(--vk-focus-ring)]"
            id=row_id.clone() tabindex="-1"
            role="group" aria-label=format!("Quyền riêng tư: {}",field.label())
            on:keydown=move |ev|{
                if ev.key()=="Escape" && proposed.with_untracked(Option::is_some) {
                    ev.prevent_default();
                    cancel();
                }
            }>
            <PrivacySelect id=field.id() label help value locked
                disabled=Signal::derive(move ||outstanding.get()||proposed.with(Option::is_some))
                on_change=move |visibility|{
                    if visibility != committed.get_untracked() && !locked.get_untracked() {
                        proposed.set(Some((visibility, form.read(|e| e.acked.profile_version))));
                        super::super::focus_recovery(focus_id.clone());
                    }
                } following />
            {move || proposed.get().map(|(visibility, version)| {
                let (title, consequence, confirm_label) = confirmation(policy, visibility);
                let refocus = focus_row_id.clone();
                view! {
                    <div class="grid min-w-0 gap-vk-2 rounded-vk-lg bg-vk-surface-container-high p-vk-4 text-vk-on-surface">
                        <p id=consequence_id.clone() class="m-0 wrap-anywhere">
                            <strong class="font-vk-role-label">{title}</strong>" "{consequence}
                        </p>
                        <div class="flex flex-wrap justify-end gap-vk-2">
                            <Button id=cancel_id.clone() described_by=consequence_id.clone()
                                variant=ButtonVariant::Text on_press=move |_|cancel()>"Hủy"</Button>
                            <Button id=format!("{}-confirm",field.id()) described_by=consequence_id.clone()
                                variant=ButtonVariant::Filled on_press=move |_|{
                                    proposed.set(None);
                                    form.change(|e| e.set_policy(policy, visibility, version));
                                    form.pump();
                                    super::super::focus_recovery(refocus.clone());
                                }>{confirm_label}</Button>
                        </div>
                    </div>
                }
            })}
            <Feedback form field />
        </div>
    }
}
