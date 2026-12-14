//! The avatar draft is scoped to the mounted profile. Only an explicit save enters Profile's
//! write lane. A receipt settles a lost response; a read of current state alone cannot do so.
use leptos::{prelude::*, task::spawn_local};
use vink_ui::{
    ActionState, ActionSurface, Announce, Avatar, AvatarKind, Button, ButtonVariant, Clock, Dialog,
    DialogKind, DismissPolicy, FilterChip, Icon, IconButton, IconName, IconSize, InlineNotice,
    RadioTile, Tone, TooltipIconButton, use_loading_gate,
};
use wasm_bindgen::JsCast;

use super::{announce_change, driver::Form};
use crate::{
    api,
    contract::{
        ApiError,
        profile::{AvatarChoice, AvatarPicker, AvatarReceipt, OwnProfile, SaveAvatar},
    },
    navigation::NavigationGuard,
};

const HISTORY_ENTRY: &str = "vink-avatar-picker";

fn history_entry() -> bool {
    window()
        .history()
        .ok()
        .and_then(|history| history.state().ok())
        .and_then(|state| state.as_string())
        .as_deref()
        == Some(HISTORY_ENTRY)
}

fn push_history_entry() {
    if !history_entry()
        && let Ok(history) = window().history()
    {
        let _ = history.push_state_with_url(&HISTORY_ENTRY.into(), "", None);
    }
}

const COLLECTIONS: [(&str, &str); 8] = [
    ("literary", "Văn chương"),
    ("heritage", "Bản sắc Việt"),
    ("fauna", "Linh vật"),
    ("solitude", "Tâm cảnh"),
    ("archetype", "Chân dung"),
    ("werewolf", "Ma Sói"),
    ("art", "Nghệ thuật"),
    ("time-machine", "Thời gian & máy"),
];

fn theme(collection: &str) -> &str {
    COLLECTIONS
        .iter()
        .find_map(|(key, title)| (*key == collection).then_some(*title))
        .unwrap_or(collection)
}

#[derive(Clone, Default)]
enum Catalogue {
    #[default]
    Loading,
    Ready(Vec<AvatarChoice>),
    Failed,
}

#[derive(Clone, Default)]
enum Preview {
    #[default]
    Current,
    Set(AvatarChoice),
    Clear,
}

impl Preview {
    fn shown<'a>(&'a self, base: &'a AvatarPicker) -> Option<&'a AvatarChoice> {
        match self {
            Self::Current => base.current.as_ref(),
            Self::Set(choice) => Some(choice),
            Self::Clear => None,
        }
    }

    fn edited_id(&self, base: &AvatarPicker) -> Option<Option<String>> {
        match self {
            Self::Set(choice)
                if base.current.as_ref().map(|a| &a.image.id) != Some(&choice.image.id) =>
            {
                Some(Some(choice.image.id.clone()))
            }
            Self::Clear if base.has_selection => Some(None),
            _ => None,
        }
    }
}

#[derive(Clone)]
struct Draft {
    profile: OwnProfile,
    base: AvatarPicker,
    preview: Preview,
}

#[derive(Clone, Default)]
enum SaveState {
    #[default]
    Idle,
    Saving,
    Checking,
    CheckFailed(SaveAvatar),
    Error(&'static str),
    Conflict(OwnProfile),
}

impl SaveState {
    fn busy(&self) -> bool {
        matches!(self, Self::Saving | Self::Checking)
    }
}

#[derive(Clone, Copy)]
struct Picker {
    form: Form,
    draft: RwSignal<Option<Draft>>,
    opened: RwSignal<bool>,
    catalogue: RwSignal<Catalogue>,
    request: RwSignal<u64>,
    filter: RwSignal<&'static str>,
    roving: RwSignal<Option<String>>,
    saving: RwSignal<SaveState>,
    notice: RwSignal<&'static str>,
}

impl Picker {
    fn new(form: Form) -> Self {
        Self {
            form,
            draft: RwSignal::new(None),
            opened: RwSignal::new(false),
            catalogue: RwSignal::new(Catalogue::Loading),
            request: RwSignal::new(0),
            filter: RwSignal::new(""),
            roving: RwSignal::new(None),
            saving: RwSignal::new(SaveState::Idle),
            notice: RwSignal::new(""),
        }
    }

    fn open(self) {
        if self.opened.get_untracked() || !self.form.live() {
            return;
        }
        let profile = self.form.read(|editor| editor.acked.clone());
        let Some(base) = profile.avatar_picker.clone() else {
            return;
        };
        self.draft.set(Some(Draft {
            profile,
            base,
            preview: Preview::Current,
        }));
        self.filter.set("");
        self.roving.set(None);
        self.saving.set(SaveState::Idle);
        self.notice.set("");
        push_history_entry();
        self.opened.set(true);
        self.load();
    }

    fn live(self) -> bool {
        self.opened.try_get_untracked() == Some(true) && self.form.live()
    }

    fn close(self) {
        if self.saving.try_with_untracked(SaveState::busy) != Some(false) {
            return;
        }
        self.discard_preview();
        if history_entry()
            && let Ok(history) = window().history()
        {
            let _ = history.back();
        }
    }

    fn discard_preview(self) {
        self.opened.set(false);
        self.draft.set(None);
        self.catalogue.set(Catalogue::Loading);
        self.saving.set(SaveState::Idle);
        self.request.update(|request| *request += 1);
    }

    fn load(self) {
        self.request.update(|request| *request += 1);
        let request = self.request.get_untracked();
        self.catalogue.set(Catalogue::Loading);
        spawn_local(async move {
            let result = api::load_avatar_catalogue().await;
            if !self.live() || self.request.try_get_untracked() != Some(request) {
                return;
            }
            self.catalogue.set(match result {
                Ok(choices) => Catalogue::Ready(choices),
                Err(_) => Catalogue::Failed,
            });
        });
    }

    fn choice(self, preview: Preview) {
        if self.interaction_locked() {
            return;
        }
        self.draft.update(|draft| {
            if let Some(draft) = draft {
                draft.preview = preview;
            }
        });
        self.saving.set(SaveState::Idle);
    }

    fn interaction_locked(self) -> bool {
        self.saving.with(|state| {
            matches!(
                state,
                SaveState::Saving
                    | SaveState::Checking
                    | SaveState::Conflict(_)
                    | SaveState::CheckFailed(_)
            )
        })
    }

    fn save(self) {
        if !self.live() || self.interaction_locked() {
            return;
        }
        let Some(draft) = self.draft.get_untracked() else {
            return;
        };
        let Some(avatar_id) = draft.preview.edited_id(&draft.base) else {
            return;
        };
        let Some(command_id) = super::handle::command_id() else {
            self.saving
                .set(SaveState::Error("Chưa tạo được yêu cầu lưu. Hãy thử lại."));
            return;
        };
        self.run(
            SaveAvatar {
                principal_id: draft.profile.principal_id,
                expected_version: draft.profile.profile_version,
                command_id,
                avatar_id,
            },
            false,
        );
    }

    fn resolve(self, keep_choice: bool) {
        let SaveState::Conflict(profile) = self.saving.get_untracked() else {
            return;
        };
        let Some(base) = profile.avatar_picker.clone() else {
            return;
        };
        self.draft.update(|draft| {
            if let Some(draft) = draft {
                draft.profile = profile;
                draft.base = base;
                if !keep_choice {
                    draft.preview = Preview::Current;
                }
            }
        });
        self.saving.set(SaveState::Idle);
        if keep_choice {
            self.save();
        }
    }

    fn run(self, command: SaveAvatar, check_only: bool) {
        let Some(driver) = self.form.begin_avatar() else {
            self.saving.set(if check_only {
                SaveState::CheckFailed(command)
            } else {
                SaveState::Error("Hồ sơ đang lưu thay đổi. Hãy thử lại sau.")
            });
            return;
        };
        self.saving.set(if check_only {
            SaveState::Checking
        } else {
            SaveState::Saving
        });
        spawn_local(async move {
            let outcome = if check_only {
                check_receipt(&command).await
            } else {
                match api::save_avatar(&command).await {
                    Ok(receipt) if receipt.confirms(&command) => Outcome::Saved(receipt),
                    Err(ApiError::VersionConflict { .. }) => current_profile(&command).await,
                    Err(ApiError::Unauthenticated | ApiError::Forbidden | ApiError::NotFound) => {
                        Outcome::SessionEnded
                    }
                    Err(ApiError::Invalid { .. } | ApiError::KeyReused) => Outcome::Error(
                        "Chưa lưu được ảnh này. Hãy chọn mẫu còn phát hành hoặc thử lại.",
                    ),
                    _ => {
                        announce_change();
                        self.saving.try_set(SaveState::Checking);
                        check_receipt(&command).await
                    }
                }
            };
            let profile = match &outcome {
                Outcome::Saved(receipt) => {
                    announce_change();
                    driver.session.refresh();
                    Some(receipt.profile.clone())
                }
                Outcome::Conflict(profile) => Some(profile.clone()),
                _ => None,
            };
            driver.finish_avatar(profile);
            if !self.live() {
                return;
            }
            match outcome {
                Outcome::Saved(_) => {
                    self.saving.set(SaveState::Idle);
                    self.close();
                    self.notice.set(if command.avatar_id.is_some() {
                        "Đã lưu ảnh đại diện."
                    } else {
                        "Đã bỏ ảnh, hồ sơ dùng chữ cái theo bút danh."
                    });
                }
                Outcome::Conflict(profile) => self.saving.set(SaveState::Conflict(profile)),
                Outcome::SessionEnded => driver.session.fence_profile(),
                Outcome::Error(message) => self.saving.set(SaveState::Error(message)),
                Outcome::CheckFailed => self.saving.set(SaveState::CheckFailed(command)),
            }
        });
    }
}

enum Outcome {
    Saved(AvatarReceipt),
    Conflict(OwnProfile),
    SessionEnded,
    Error(&'static str),
    CheckFailed,
}

async fn check_receipt(command: &SaveAvatar) -> Outcome {
    match api::load_avatar_receipt(&command.command_id).await {
        Ok(receipt) if receipt.confirms(command) => Outcome::Saved(receipt),
        Err(ApiError::NotFound) => current_profile(command).await,
        Err(ApiError::Unauthenticated | ApiError::Forbidden) => Outcome::SessionEnded,
        _ => Outcome::CheckFailed,
    }
}

async fn current_profile(command: &SaveAvatar) -> Outcome {
    match api::load_own_profile().await {
        Ok(profile) if profile.principal_id != command.principal_id => Outcome::SessionEnded,
        Ok(profile)
            if profile.profile_version > command.expected_version
                && profile.avatar_picker.is_some() =>
        {
            Outcome::Conflict(profile)
        }
        Ok(profile) if profile.profile_version == command.expected_version => {
            Outcome::Error("Chưa xác nhận được lần lưu. Bạn có thể thử lưu lại.")
        }
        Err(ApiError::Unauthenticated | ApiError::Forbidden | ApiError::NotFound) => {
            Outcome::SessionEnded
        }
        _ => Outcome::CheckFailed,
    }
}

impl Draft {
    fn shown(&self) -> Option<&AvatarChoice> {
        self.preview.shown(&self.base)
    }
}

fn label(choice: Option<&AvatarChoice>) -> &str {
    choice.map_or("Chưa chọn ảnh", |choice| choice.name.as_str())
}

#[component]
pub(super) fn ProfileAvatar(form: Form) -> impl IntoView {
    let picker = Picker::new(form);
    let guard = expect_context::<NavigationGuard>();
    let registration = guard.set_overlay(move |reason| {
        if picker.opened.try_get_untracked() != Some(true) {
            return false;
        }
        if reason == vink_ui::CloseReason::Back {
            if picker.saving.with_untracked(SaveState::busy) {
                push_history_entry();
            } else {
                picker.discard_preview();
            }
            // The same-URL overlay entry already consumed the Back traversal.
            return false;
        }
        false
    });
    on_cleanup(move || {
        guard.clear_overlay(registration);
        if history_entry()
            && let Ok(history) = window().history()
        {
            let _ = history.replace_state(&wasm_bindgen::JsValue::NULL, "");
        }
    });
    let current = Memo::new(move |_| form.read(|e| e.acked.avatar_picker.clone()));
    let active = move || current.with(Option::is_some);
    let selected = move || current.with(|p| p.as_ref().is_some_and(|p| p.has_selection));
    let name = Memo::new(move |_| form.read(|e| e.acked.pen_name.clone()));
    let handle = Memo::new(move |_| form.read(|e| format!("@{}", e.acked.handle)));
    view! {
        <section id="avatar-hero" class="vk-profile-surface vk-profile-avatar-hero" aria-label="Ảnh đại diện">
            <div class="vk-profile-avatar-hero__entry">
                <div class="vk-profile-avatar-hero__image" on:click=move |_| {
                    if active() {
                        if let Some(el) = document().get_element_by_id("avatar-entry")
                            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok()) {
                            let _ = el.focus();
                        }
                        picker.open();
                    }
                }>
                    {move || view! {
                        <Avatar name=name.get() kind=AvatarKind::Account decorative=true
                            image=Signal::stored(current.with(|p| p.as_ref().and_then(|p| p.current.as_ref())
                                .map_or_else(Default::default, |a| a.image.image(true)))) />
                    }}
                </div>
                <Show when=active>
                    <IconButton id="avatar-entry" icon=IconName::EditOutline
                        label=Signal::derive(move || if selected() { "Đổi ảnh đại diện" } else { "Chọn ảnh đại diện" }.to_owned())
                        surface=ActionSurface::Tonal dialog_popup=true expanded=picker.opened controls="avatar-picker"
                        on_press=move |_| picker.open() />
                </Show>
            </div>
            <div class="vk-profile-avatar-hero__meta">
                <p class="vk-ui-identity-name">{name}</p>
                <p class="vk-ui-identity-handle">{handle}</p>
                {move || current.with(|p| p.as_ref().and_then(|p| p.current.as_ref()).map(|p| {
                    let name = p.name.clone();
                    view! { <p class="vk-profile-avatar-current">{name}
                        {p.retired.then_some(" · Đã ngừng phát hành")}</p> }
                }))}
                <p id="avatar-saved" role="status" aria-atomic="true">{move || picker.notice.get()}</p>
            </div>
        </section>
        <Dialog id="avatar-picker" title=String::from("Ảnh đại diện") open=picker.opened
            kind=DialogKind::Sheet focus_title=true dismiss=DismissPolicy::EscapeAndOutside
            block_dismiss=Signal::derive(move || picker.saving.with(SaveState::busy))
            on_dismiss=move |_| picker.close()
            header_action=move || view! {
                <Show when=move || picker.opened.get()>
                    <TooltipIconButton id="avatar-public-info" icon=IconName::InfoOutline
                        label="Thông tin về ảnh đại diện công khai"
                        tooltip="Ảnh đại diện sẽ hiển thị công khai sau khi lưu. Bạn có thể bỏ ảnh bất cứ lúc nào."
                        click_disclosure=true />
                </Show>
            }
            actions=move || view! { <PickerActions picker /> }>
            <Show when=move || picker.opened.get()>
                <PickerContent picker />
            </Show>
        </Dialog>
    }
}

#[component]
fn PickerContent(picker: Picker) -> impl IntoView {
    let loading = Signal::derive(move || {
        picker
            .catalogue
            .with(|catalogue| matches!(catalogue, Catalogue::Loading))
    });
    let gate = use_loading_gate(loading, Clock::Browser);
    let visible = Memo::new(move |_| {
        picker.catalogue.with(|catalogue| match catalogue {
            Catalogue::Ready(choices) => {
                let collection = picker.filter.get();
                choices
                    .iter()
                    .filter(|choice| collection.is_empty() || choice.collection == collection)
                    .cloned()
                    .collect()
            }
            _ => Vec::new(),
        })
    });
    let chosen = Memo::new(move |_| {
        picker.draft.with(|draft| {
            draft
                .as_ref()
                .and_then(Draft::shown)
                .map(|choice| choice.image.id.clone())
        })
    });
    let roving = Memo::new(move |_| {
        visible.with(|choices| {
            picker
                .roving
                .get()
                .or_else(|| chosen.get())
                .filter(|id| choices.iter().any(|c| &c.image.id == id))
                .or_else(|| choices.first().map(|choice| choice.image.id.clone()))
        })
    });
    view! {
        <div id="avatar-picker-scroll">
            <ConflictNotice picker />
            <section id="avatar-preview" aria-label="Xem trước ảnh đại diện">
                {move || picker.draft.get().map(|draft| {
                    let choice = draft.shown().cloned();
                    view! { <PickerAvatar choice fallback=draft.profile.pen_name /> }
                })}
                <div class="vk-avatar-preview__meta" aria-live="polite" aria-atomic="true">
                    {move || picker.draft.with(|draft| draft.as_ref().map(|draft| {
                        let choice = draft.shown();
                        let edited = draft.preview.edited_id(&draft.base).is_some();
                        let name = if edited && matches!(draft.preview, Preview::Clear) {
                            "Ảnh chữ cái"
                        } else {
                            label(choice)
                        }.to_owned();
                        let status = if edited { "Chưa lưu" } else { "Đang dùng" };
                        let detail = choice.map(|choice| {
                            let tag = if choice.retired { "Đã ngừng phát hành" } else { theme(&choice.collection) };
                            format!("{tag} · {status}")
                        }).or_else(|| edited.then(|| status.to_owned()));
                        let current = edited.then(|| {
                            let applied = draft.base.current.as_ref().map_or("chữ cái", |choice| choice.name.as_str());
                            format!("Đang dùng: {applied}")
                        });
                        view! {
                            <p class="vk-avatar-preview__name">{name}</p>
                            {detail.map(|detail| view! { <p>{detail}</p> })}
                            {current.map(|current| view! { <p>{current}</p> })}
                        }
                    }))}
                </div>
                <Show when=move || picker.draft.with(|draft| draft.as_ref().is_some_and(|d| {
                    d.shown().is_some() || d.base.has_selection || matches!(d.preview, Preview::Clear)
                }))>
                    <Button id="avatar-remove" variant=ButtonVariant::Text leading=IconName::Close
                        state=Signal::derive(move || button_state(picker.interaction_locked()
                            || picker.draft.with(|draft| draft.as_ref().is_some_and(|d| matches!(d.preview, Preview::Clear)))))
                        on_press=move |_| picker.choice(Preview::Clear)>"Bỏ ảnh"</Button>
                </Show>
            </section>
            <Show when=move || picker.catalogue.with(|c| matches!(c, Catalogue::Ready(_)))>
                <FilterStrip picker />
                <div id="avatar-grid" role="radiogroup" aria-label="Mẫu ảnh đại diện"
                    on:keydown=move |event| move_grid_focus(event, picker)>
                    <For each=move || visible.get() key=|choice| choice.image.clone()
                        children=move |choice| view! { <AvatarTile picker choice chosen roving /> } />
                </div>
                <Show when=move || visible.with(Vec::is_empty)>
                    <p class="vk-profile-avatar-current">"Chưa có mẫu trong chủ đề này."</p>
                </Show>
            </Show>
            <Show when=move || loading.get()>
                <div class="vk-avatar-picker-loading" role="status">
                    <span class:vk-ui-visually-hidden=move || !gate.slow.get()>
                        {move || if gate.slow.get() { "Vẫn đang tải bộ ảnh…" } else { "Đang tải bộ ảnh…" }}
                    </span>
                    <div class="vk-avatar-skeleton" aria-hidden="true" data-visible=move || gate.visible.get().to_string()>
                        {(0..8).map(|_| view! { <vink_ui::LoadingView variant=vink_ui::LoadingVariant::Shimmer(vink_ui::SkeletonShape::Circle) width=62 height=62 /> }).collect_view()}
                    </div>
                </div>
            </Show>
            <Show when=move || picker.catalogue.with(|c| matches!(c, Catalogue::Failed))>
                <div class="vk-avatar-picker-unavailable">
                    <InlineNotice tone=Tone::Warning announce=Announce::Assertive message="Chưa tải được bộ ảnh." />
                    <Button id="avatar-catalogue-retry" leading=vink_ui::IconName::Refresh variant=ButtonVariant::Tonal on_press=move |_| picker.load()>"Thử lại"</Button>
                </div>
            </Show>
        </div>
    }
}

/// Which ends of the chip strip hide more chips. Pointer users get a faded edge and a nudge
/// button; keyboard and screen-reader users reach every chip in order, so the nudges stay
/// out of the tab order and the accessibility tree.
#[derive(Clone, Copy, Default, PartialEq)]
struct Overflow {
    before: bool,
    after: bool,
}

impl Overflow {
    fn of(strip: &web_sys::HtmlElement) -> Self {
        let max = f64::from(strip.scroll_width() - strip.client_width());
        let left = f64::from(strip.scroll_left());
        // Sub-pixel layout can leave a fraction of a pixel at either end.
        Self {
            before: left > 1.0,
            after: max - left > 1.0,
        }
    }
}

/// A mouse wheel only scrolls vertically. Over the chip row it moves the row while chips remain
/// hidden that way; at either end, and for horizontal or touchpad gestures, the browser keeps
/// the event so the dialog still scrolls.
fn wheel_to_strip(event: &web_sys::WheelEvent, overflow: Overflow) {
    let (dx, dy) = (event.delta_x(), event.delta_y());
    if dy.abs() <= dx.abs() || (dy < 0.0 && !overflow.before) || (dy > 0.0 && !overflow.after) {
        return;
    }
    let Some(strip) = event
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return;
    };
    // DOM_DELTA_LINE and DOM_DELTA_PAGE come from some mice and settings.
    let step = match event.delta_mode() {
        1 => 40.0,
        2 => f64::from(strip.client_width()),
        _ => 1.0,
    };
    event.prevent_default();
    // Wheel ticks arrive in bursts; instant steps keep them from queueing behind a smooth scroll.
    let options = web_sys::ScrollToOptions::new();
    options.set_left(dy * step);
    options.set_behavior(web_sys::ScrollBehavior::Instant);
    strip.scroll_by_with_scroll_to_options(&options);
}

#[component]
fn FilterStrip(picker: Picker) -> impl IntoView {
    let strip = NodeRef::<leptos::html::Div>::new();
    let overflow = RwSignal::new(Overflow::default());
    let measure = move || {
        if let Some(node) = strip.get_untracked() {
            let next = Overflow::of(&node);
            // Scroll fires per frame; only an edge change re-renders.
            if overflow.get_untracked() != next {
                overflow.set(next);
            }
        }
    };
    let observer = StoredValue::new_local(None);
    Effect::new(move |_| {
        let Some(node) = strip.get() else { return };
        measure();
        let callback = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(measure);
        if let Ok(resize) = web_sys::ResizeObserver::new(callback.as_ref().unchecked_ref()) {
            // The strip keeps its width while web fonts or text scale widen the chips.
            resize.observe(&node);
            let chips = node.children();
            for index in 0..chips.length() {
                if let Some(chip) = chips.item(index) {
                    resize.observe(&chip);
                }
            }
            observer.update_value(|value| {
                if let Some((previous, _)) = value.replace((resize, callback)) {
                    previous.disconnect();
                }
            });
        }
    });
    on_cleanup(move || {
        observer.try_update_value(|value| {
            if let Some((resize, _)) = value.take() {
                resize.disconnect();
            }
        });
    });
    let nudge = move |direction: f64| {
        if let Some(node) = strip.get_untracked() {
            let options = web_sys::ScrollToOptions::new();
            // Keep one chip of context; CSS chooses smooth or instant by motion preference.
            options.set_left(direction * f64::from(node.client_width()) * 0.75);
            options.set_behavior(web_sys::ScrollBehavior::Auto);
            node.scroll_by_with_scroll_to_options(&options);
        }
    };
    view! {
        <div class="vk-avatar-filters"
            data-before=move || overflow.with(|o| o.before).to_string()
            data-after=move || overflow.with(|o| o.after).to_string()>
            <div id="avatar-filters" node_ref=strip role="group" aria-label="Lọc theo chủ đề"
                on:scroll=move |_| measure() on:wheel=move |event| wheel_to_strip(&event, overflow.get_untracked())>
                {std::iter::once(("", "Tất cả")).chain(COLLECTIONS).map(|(key, text)| view! {
                    <FilterChip label=text selected=Signal::derive(move || picker.filter.get() == key)
                        state=Signal::derive(move || button_state(picker.interaction_locked()))
                        on_toggle=move |_| { picker.filter.set(key); picker.roving.set(None); } />
                }).collect_view()}
            </div>
            // Pressing a nudge keeps focus where it was, e.g. on the selected chip.
            <span class="vk-avatar-filters__nudge" data-side="before" aria-hidden="true"
                on:mousedown=|event| event.prevent_default() on:click=move |_| nudge(-1.0)>
                <Icon name=IconName::ExpandMore size=IconSize::Small />
            </span>
            <span class="vk-avatar-filters__nudge" data-side="after" aria-hidden="true"
                on:mousedown=|event| event.prevent_default() on:click=move |_| nudge(1.0)>
                <Icon name=IconName::ExpandMore size=IconSize::Small />
            </span>
        </div>
    }
}

#[component]
fn PickerAvatar(choice: Option<AvatarChoice>, fallback: String) -> impl IntoView {
    let image = choice
        .as_ref()
        .map_or_else(Default::default, |choice| choice.image.image(false));
    view! { <Avatar name=fallback image=Signal::stored(image) decorative=true /> }
}

#[component]
fn AvatarTile(
    picker: Picker,
    choice: AvatarChoice,
    chosen: Memo<Option<String>>,
    roving: Memo<Option<String>>,
) -> impl IntoView {
    let tile_id = choice.image.id.clone();
    let id = StoredValue::new(tile_id.clone());
    let name = choice.accessible_name.clone();
    let selected = move || chosen.with(|a| a.as_ref() == Some(&id.get_value()));
    let focusable = move || roving.with(|a| a.as_ref() == Some(&id.get_value()));
    let selection = StoredValue::new(choice.clone());
    view! {
        <RadioTile value=tile_id label=name selected=Signal::derive(selected) focusable=Signal::derive(focusable)
            disabled=Signal::derive(move || picker.interaction_locked())
            on_focus=move |_| picker.roving.set(Some(id.get_value()))
            on_select=move |_| picker.choice(Preview::Set(selection.get_value()))>
            <PickerAvatar fallback=choice.name.clone() choice=Some(choice) />
            <Show when=selected><span class="vk-avatar-tile__check"><Icon name=IconName::Check size=IconSize::Small /></span></Show>
        </RadioTile>
    }
}

fn move_grid_focus(event: web_sys::KeyboardEvent, picker: Picker) {
    if !matches!(
        event.key().as_str(),
        "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown" | "Home" | "End"
    ) || picker.interaction_locked()
    {
        return;
    }
    let Some(target) = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return;
    };
    let Some(grid) = target.parent_element() else {
        return;
    };
    let Ok(list) = grid.query_selector_all("button[role=radio]") else {
        return;
    };
    let buttons: Vec<web_sys::HtmlElement> = (0..list.length())
        .filter_map(|i| list.item(i)?.dyn_into().ok())
        .collect();
    let Some(index) = buttons.iter().position(|button| button == &target) else {
        return;
    };
    let len = buttons.len();
    let first_top = buttons[0].get_bounding_client_rect().top();
    let columns = buttons
        .iter()
        .take_while(|button| (button.get_bounding_client_rect().top() - first_top).abs() < 1.0)
        .count();
    let next = match event.key().as_str() {
        "Home" => 0,
        "End" => len - 1,
        "ArrowLeft" => (index + len - 1) % len,
        "ArrowRight" => (index + 1) % len,
        "ArrowUp" => index.checked_sub(columns).unwrap_or(index),
        "ArrowDown" => (index + columns).min(len - 1),
        _ => return,
    };
    event.prevent_default();
    let _ = buttons[next].focus();
}

#[component]
fn ConflictNotice(picker: Picker) -> impl IntoView {
    move || match picker.saving.get() {
        SaveState::Conflict(profile) => {
            let current = profile.avatar_picker.and_then(|picker| picker.current);
            let preview = picker
                .draft
                .with(|draft| draft.as_ref().and_then(Draft::shown).cloned());
            let updated = label(current.as_ref()).to_owned();
            let use_current = current.as_ref().map_or_else(
                || "Dùng ảnh mặc định".to_owned(),
                |choice| format!("Dùng {}", choice.name),
            );
            let picked = label(preview.as_ref()).to_owned();
            let name = profile.pen_name;
            view! {
                <div id="avatar-conflict">
                    <InlineNotice tone=Tone::Warning announce=Announce::Assertive message="Hồ sơ vừa thay đổi ở nơi khác." />
                    <div class="vk-avatar-conflict__comparison">
                        <span><PickerAvatar choice=current fallback=name.clone() />{format!("Hiện hành · {updated}")}</span>
                        <span><PickerAvatar choice=preview fallback=name />{format!("Bạn đang chọn · {picked}")}</span>
                    </div>
                    <div class="vk-avatar-conflict__actions">
                        <Button id="avatar-conflict-current" variant=ButtonVariant::Text on_press=move |_| picker.resolve(false)>
                            {use_current}
                        </Button>
                        <Button id="avatar-conflict-keep" variant=ButtonVariant::Tonal on_press=move |_| picker.resolve(true)>
                            "Lưu ảnh tôi chọn"
                        </Button>
                    </div>
                </div>
            }.into_any()
        }
        _ => ().into_any(),
    }
}

fn button_state(disabled: bool) -> ActionState {
    if disabled {
        ActionState::Disabled { reason: None }
    } else {
        ActionState::Enabled
    }
}

#[component]
fn PickerActions(picker: Picker) -> impl IntoView {
    let can_save = move || {
        !picker.interaction_locked()
            && picker.form.read(|e| e.flight.is_none())
            && picker.draft.with(|draft| {
                draft
                    .as_ref()
                    .is_some_and(|d| d.preview.edited_id(&d.base).is_some())
            })
    };
    view! {
        <div id="avatar-picker-actions">
            {move || match picker.saving.get() {
                SaveState::CheckFailed(command) => view! {
                    <div class="vk-avatar-save-feedback">
                        <p role="alert">"Chưa kiểm tra được kết quả lưu."</p>
                        <Button id="avatar-check-retry" variant=ButtonVariant::Text on_press=move |_| picker.run(command.clone(), true)>
                            "Kiểm tra lại"
                        </Button>
                    </div>
                }.into_any(),
                SaveState::Error(message) => view! { <p class="vk-avatar-save-feedback" role="alert">{message}</p> }.into_any(),
                _ => ().into_any(),
            }}
            <Button id="avatar-cancel" variant=ButtonVariant::Text
                state=Signal::derive(move || button_state(picker.saving.with(SaveState::busy))) on_press=move |_| picker.close()>"Hủy"</Button>
            <Button id="avatar-save" leading=IconName::Check pending_in_leading=true
                state=Signal::derive(move || {
                    let progress = picker.saving.with(|state| match state {
                        SaveState::Saving => Some("Đang lưu…"),
                        SaveState::Checking => Some("Đang kiểm tra kết quả lưu…"),
                        _ => None,
                    });
                    progress.map_or_else(|| button_state(!can_save()), ActionState::pending)
                })
                on_press=move |_| picker.save()>"Lưu"</Button>
        </div>
    }
}
