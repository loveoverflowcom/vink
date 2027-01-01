//! Actions: Button, IconButton, Link, FilterChip. One native target each, one dispatch per
//! activation, none while disabled or pending. Fetching, retrying and permission stay with the
//! caller; a pending Button shows the UIS-03 `LoadingView` in its leading slot, or after its label.

use leptos::prelude::*;
use leptos::tachys::html::attribute::custom::custom_attribute;

use crate::href::{internal_path, safe_href};
use crate::icons::IconName;
use crate::loading::{LoadingSize, LoadingTone, LoadingView};
use crate::media::{Icon, IconSize};

/// Whether an action can run. Disabled and pending stay focusable (`aria-disabled`) so the
/// reason or status remains readable; activation is ignored and default actions are prevented.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum ActionState {
    #[default]
    Enabled,
    Disabled {
        reason: Option<String>,
    },
    Pending {
        status: String,
    },
}

impl ActionState {
    pub fn disabled(reason: impl Into<String>) -> Self {
        Self::Disabled {
            reason: Some(reason.into()),
        }
    }

    pub fn pending(status: impl Into<String>) -> Self {
        Self::Pending {
            status: status.into(),
        }
    }

    pub const fn is_enabled(&self) -> bool {
        matches!(self, Self::Enabled)
    }

    pub const fn is_pending(&self) -> bool {
        matches!(self, Self::Pending { .. })
    }

    pub const fn id(&self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::Disabled { .. } => "disabled",
            Self::Pending { .. } => "pending",
        }
    }

    /// The text explaining a disabled or pending action.
    pub fn note(&self) -> Option<String> {
        match self {
            Self::Enabled => None,
            Self::Disabled { reason } => reason.clone().filter(|r| !r.trim().is_empty()),
            Self::Pending { status } => Some(status.clone()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ButtonVariant {
    #[default]
    Filled,
    Tonal,
    Outlined,
    Text,
    Danger,
    /// The first step of a destructive action that opens a confirmation, when it needs a button's
    /// full shape. `Danger` stays for the last confirming button.
    DangerTonal,
    DangerText,
}

impl ButtonVariant {
    pub const ALL: [ButtonVariant; 7] = [
        Self::Filled,
        Self::Tonal,
        Self::Outlined,
        Self::Text,
        Self::Danger,
        Self::DangerTonal,
        Self::DangerText,
    ];

    /// Shared geometry and variant hook of [`Button`], [`LinkButton`] and tabs. The element still
    /// owns its behavior and accessible name.
    pub(crate) const fn classes(self) -> &'static str {
        match self {
            Self::Filled => {
                "vk-ui-button vk-ui-button--filled relative box-border inline-flex items-center gap-vk-2"
            }
            Self::Tonal => {
                "vk-ui-button vk-ui-button--tonal relative box-border inline-flex items-center gap-vk-2"
            }
            Self::Outlined => {
                "vk-ui-button vk-ui-button--outlined relative box-border inline-flex items-center gap-vk-2"
            }
            Self::Text => {
                "vk-ui-button vk-ui-button--text relative box-border inline-flex items-center gap-vk-2"
            }
            Self::Danger => {
                "vk-ui-button vk-ui-button--danger relative box-border inline-flex items-center gap-vk-2"
            }
            Self::DangerTonal => {
                "vk-ui-button vk-ui-button--danger-tonal relative box-border inline-flex items-center gap-vk-2"
            }
            Self::DangerText => {
                "vk-ui-button vk-ui-button--danger-text relative box-border inline-flex items-center gap-vk-2"
            }
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Filled => "filled",
            Self::Tonal => "tonal",
            Self::Outlined => "outlined",
            Self::Text => "text",
            Self::Danger => "danger",
            Self::DangerTonal => "danger-tonal",
            Self::DangerText => "danger-text",
        }
    }
}

/// Opt-in container for icon and confirmed-toggle actions. Presentation never implies selected.
/// Standard preserves the existing transparent idle surface; Tonal uses a neutral container.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ActionSurface {
    #[default]
    Standard,
    Tonal,
}

impl ActionSurface {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Tonal => "tonal",
        }
    }
}

/// Submitting is explicit: the default never submits an enclosing form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ButtonKind {
    #[default]
    Button,
    Submit,
}

/// The note under an action, linked by `aria-describedby` when the caller gave an `id`. A
/// disabled reason is visible. A pending status only describes the target to assistive
/// technology when the action already `spins`.
fn note_view(state: Signal<ActionState>, note_id: Option<String>, spins: bool) -> impl IntoView {
    move || {
        let quiet = spins && state.with(ActionState::is_pending);
        state.get().note().map(|text| {
            view! {
                <span class="vk-ui-action__note" class:vk-ui-visually-hidden=quiet id=note_id.clone()>{text}</span>
            }
        })
    }
}

fn press_handler(
    state: Signal<ActionState>,
    on_press: Option<Callback<()>>,
) -> impl Fn(leptos::ev::MouseEvent) + 'static {
    move |ev| {
        if !state.with_untracked(ActionState::is_enabled) {
            // Also cancels an implicit form submission through a Submit button.
            ev.prevent_default();
            return;
        }
        if let Some(on_press) = on_press {
            on_press.run(());
        }
    }
}

#[component]
pub fn Button(
    #[prop(optional, into)] variant: Signal<ButtonVariant>,
    #[prop(optional, into)] state: Signal<ActionState>,
    #[prop(optional)] kind: ButtonKind,
    #[prop(optional)] leading: Option<IconName>,
    /// A decorative brand mark the caller owns, instead of a registry icon in the leading slot.
    #[prop(optional, into)]
    leading_mark: Option<ViewFn>,
    /// Needed to link a disabled reason or pending status (`{id}-note`).
    #[prop(optional, into)]
    id: Option<String>,
    /// Supporting text belongs to the native target; pending/disabled notes are appended.
    #[prop(optional, into)]
    described_by: Option<String>,
    #[prop(optional, into)] on_press: Option<Callback<()>>,
    /// Disclosure state belongs on the focusable button, not its action-note wrapper.
    #[prop(optional, into)]
    expanded: Option<Signal<bool>>,
    /// Opens a native popover by ID, preserving its browser focus and dismissal behavior.
    #[prop(optional, into)]
    popover_target: Option<String>,
    /// Confirmed state for a toggle action.
    #[prop(optional, into)]
    pressed: Option<Signal<bool>>,
    /// The surrounding menu owns roving focus. A pressed choice is a radio item,
    /// while a disclosure is an ordinary menu item.
    #[prop(optional)]
    menu_item: bool,
    /// Initial focus when this is the caller's preferred dialog action.
    #[prop(optional)]
    autofocus: bool,
    /// Overrides the visible label when the target needs context (it must start with it).
    #[prop(optional, into)]
    accessible_label: Option<Signal<String>>,
    /// `aria-haspopup` for a button that opens an overlay, e.g. `"dialog"`.
    #[prop(optional)]
    has_popup: Option<&'static str>,
    /// Gate `described_by` when its presentation is not available (as on [`IconButton`]).
    #[prop(optional, into)]
    describe_when: Option<Signal<bool>>,
    /// Whether this control currently opens a dialog, when that depends on layout.
    #[prop(optional, into)]
    dialog_popup: Option<Signal<bool>>,
    #[prop(optional)] button_ref: NodeRef<leptos::html::Button>,
    #[prop(optional, into)] controls: Option<String>,
    children: Children,
) -> impl IntoView {
    let note_id = id.as_ref().map(|id| format!("{id}-note"));
    let described = note_id.clone();
    let has_leading = leading.is_some() || leading_mark.is_some();
    let loading_tone = move || match variant.get() {
        ButtonVariant::Filled => LoadingTone::OnPrimary,
        ButtonVariant::Danger | ButtonVariant::DangerTonal => LoadingTone::Inherit,
        _ => LoadingTone::Lavender,
    };
    let pending = move || state.with(ActionState::is_pending);
    // Progress takes the place of the leading glyph, so the label and the width stay put.
    let leading_progress = move || {
        view! {
            <span class="vk-ui-action__leading" data-slot="leading" aria-hidden="true">
                <LoadingView tone=loading_tone() />
            </span>
        }
        .into_any()
    };
    view! {
        <span class="vk-ui-action">
            <button
                node_ref=button_ref
                type=match kind {
                    ButtonKind::Button => "button",
                    ButtonKind::Submit => "submit",
                }
                id=id
                class=move || variant.get().classes()
                data-state=move || state.with(ActionState::id)
                aria-disabled=move || (!state.with(ActionState::is_enabled)).then_some("true")
                aria-busy=move || state.with(ActionState::is_pending).then_some("true")
                aria-expanded=move || expanded.and_then(|value| value.try_get()).map(|value| value.to_string())
                {..custom_attribute("popovertarget", popover_target.clone())}
                aria-controls=controls.or(popover_target)
                role=menu_item.then_some(if pressed.is_some() { "menuitemradio" } else { "menuitem" })
                tabindex=menu_item.then_some("-1")
                aria-checked=move || pressed.filter(|_|menu_item).and_then(|v|v.try_get()).map(|v|v.to_string())
                aria-pressed=move || pressed.filter(|_|!menu_item).and_then(|value| value.try_get()).map(|value| value.to_string())
                autofocus=autofocus
                aria-haspopup=move || has_popup.or_else(|| dialog_popup.filter(|show| show.get()).map(|_| "dialog"))
                aria-label=move || accessible_label.and_then(|label| label.try_get())
                aria-describedby=move || {
                    let mut ids = described_by.clone().filter(|_| describe_when.is_none_or(|show| show.get())).into_iter().collect::<Vec<_>>();
                    if let Some(note) = state.with(ActionState::note).and(described.clone()) { ids.push(note); }
                    (!ids.is_empty()).then(|| ids.join(" "))
                }
                on:click=press_handler(state, on_press)
            >
                {leading.map(|name| move || if pending() {
                    leading_progress()
                } else {
                    view! { <Icon name size=IconSize::Small /> }.into_any()
                })}
                {leading_mark.map(|mark| move || if pending() {
                    leading_progress()
                } else {
                    view! {
                        <span class="vk-ui-action__leading" data-slot="leading" aria-hidden="true">{mark.run()}</span>
                    }.into_any()
                })}
                {(!has_leading).then(|| view! {
                    <span class="vk-ui-button__balance" aria-hidden="true"></span>
                })}
                <span class="vk-ui-button__label">{children()}</span>
                {(!has_leading).then(|| view! {
                    <span class="vk-ui-button__status" data-slot="status" aria-hidden="true">
                        {move || pending().then(|| view! { <LoadingView tone=loading_tone() /> })}
                    </span>
                })}
            </button>
            {note_view(state, note_id, true)}
        </span>
    }
}

/// An icon-only action. `label` is its accessible name; `pressed` makes it a toggle.
/// `id`, `label` and `icon` may follow a signal, so one disclosure toggle can keep its DOM node
/// (and focus) while it changes from “open” to “close”.
#[component]
pub fn IconButton(
    #[prop(into)] icon: Signal<IconName>,
    #[prop(into)] label: Signal<String>,
    #[prop(optional, into)] surface: Signal<ActionSurface>,
    #[prop(optional, into)] state: Signal<ActionState>,
    #[prop(optional, into)] pressed: Option<Signal<bool>>,
    /// Optional alternate icon for the pressed state of a toggle.
    #[prop(optional)]
    pressed_icon: Option<IconName>,
    #[prop(optional, into)] id: Option<Signal<String>>,
    /// Optional supporting information; the accessible name remains `label`.
    #[prop(optional, into)]
    described_by: Option<String>,
    /// Gate an optional description when its presentation is not available.
    #[prop(optional, into)]
    describe_when: Option<Signal<bool>>,
    /// Whether this control currently opens a dialog.
    #[prop(optional, into)]
    dialog_popup: Option<Signal<bool>>,
    /// Disclosure state (`aria-expanded`) when the button opens a region or dialog.
    #[prop(optional, into)]
    expanded: Option<Signal<bool>>,
    /// The id of the region this disclosure opens (`aria-controls`).
    #[prop(optional, into)]
    controls: Option<String>,
    /// Opens a native popover by ID, preserving its browser focus and dismissal behavior.
    #[prop(optional, into)]
    popover_target: Option<String>,
    #[prop(optional, into)] on_press: Option<Callback<()>>,
) -> impl IntoView {
    let note_id = id.map(|id| Signal::derive(move || format!("{}-note", id.get())));
    view! {
        <span class="vk-ui-action">
            <button
                type="button"
                id=move || id.map(|id| id.get())
                class="vk-ui-icon-button"
                data-surface=move || surface.get().id()
                aria-label=label
                aria-expanded=move || expanded.map(|value| value.get().to_string())
                {..custom_attribute("popovertarget", popover_target.clone())}
                aria-controls=controls.or(popover_target)
                aria-haspopup=move || dialog_popup.filter(|show| show.get()).map(|_| "dialog")
                aria-pressed=move || pressed.map(|p| if p.get() { "true" } else { "false" })
                data-state=move || state.with(ActionState::id)
                aria-disabled=move || (!state.with(ActionState::is_enabled)).then_some("true")
                aria-busy=move || state.with(ActionState::is_pending).then_some("true")
                aria-describedby=move || {
                    let mut ids = described_by.clone().filter(|_| describe_when.is_none_or(|show| show.get())).into_iter().collect::<Vec<_>>();
                    if let Some(note) = state.with(ActionState::note).and(note_id.map(|id| id.get())) { ids.push(note); }
                    (!ids.is_empty()).then(|| ids.join(" "))
                }
                on:click=press_handler(state, on_press)
            >
                {move || {
                    if state.with(ActionState::is_pending) {
                        return view! { <LoadingView size=LoadingSize::Sm /> }.into_any();
                    }
                    let name = match pressed_icon {
                        Some(alternate) if pressed.is_some_and(|p| p.get()) => alternate,
                        _ => icon.get(),
                    };
                    view! { <Icon name /> }.into_any()
                }}
            </button>
            {move || note_view(state, note_id.map(|id| id.get()), true)}
        </span>
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LinkTarget {
    #[default]
    SameTab,
    /// Opens a new tab with `noopener noreferrer` and says so in text and icon.
    NewTab,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LinkVariant {
    /// Underlined inside running text.
    #[default]
    Inline,
    /// A standalone navigation link with the control height.
    Standalone,
}

/// `href` when the shared rule accepts it. A refused address leaves the anchor without a target.
fn accepted(href: Signal<String>) -> Signal<Option<String>> {
    Signal::derive(move || href.with(|href| safe_href(href).map(str::to_string)))
}

/// Says in text and icon that a link leaves for a new tab.
fn new_tab_mark() -> impl IntoView {
    view! {
        <Icon name=IconName::OpenInNew size=IconSize::Small />
        <span class="vk-ui-visually-hidden">" (mở tab mới)"</span>
    }
}

/// A real `<a href>`: the browser keeps middle/modifier clicks, context menus and history. A
/// refused `href` renders an anchor without href (`data-invalid-href`), so it cannot navigate.
#[component]
pub fn Link(
    #[prop(into)] href: Signal<String>,
    #[prop(optional)] target: LinkTarget,
    #[prop(optional)] variant: LinkVariant,
    /// Decorative leading icon for a standalone link.
    #[prop(optional)]
    leading: Option<IconName>,
    children: Children,
) -> impl IntoView {
    let class = match variant {
        LinkVariant::Inline => "vk-ui-link",
        LinkVariant::Standalone => "vk-ui-link vk-ui-link--standalone",
    };
    let target_href = accepted(href);
    let new_tab = target == LinkTarget::NewTab;
    let leading = (variant == LinkVariant::Standalone)
        .then_some(leading)
        .flatten();
    view! {
        <a
            class=class
            href=move || target_href.get()
            data-invalid-href=move || target_href.with(|h| h.is_none()).then_some("true")
            target=new_tab.then_some("_blank")
            rel=new_tab.then_some("noopener noreferrer")
        >
            {leading.map(|name| view! {
                <span class="vk-ui-action__leading" data-slot="leading"><Icon name size=IconSize::Small /></span>
            })}
            {children()}
            {new_tab.then(new_tab_mark)}
        </a>
    }
    .into_any()
}

/// A real link that looks like a [`Button`], for an action that is a navigation. Opening it in a
/// new tab, copying its address and the address rule work as on [`Link`]. It has no disabled or
/// pending state: an address that cannot be followed is not offered.
#[component]
pub fn LinkButton(
    #[prop(into)] href: Signal<String>,
    #[prop(optional, into)] variant: Signal<ButtonVariant>,
    #[prop(optional)] target: LinkTarget,
    #[prop(optional)] leading: Option<IconName>,
    /// The 24px glyph is for a mark that stands for the destination, such as Khám phá.
    #[prop(default = IconSize::Small)]
    leading_size: IconSize,
    #[prop(optional)] trailing: Option<IconName>,
    children: Children,
) -> impl IntoView {
    let href = accepted(href);
    let new_tab = target == LinkTarget::NewTab;
    view! {
        <a
            class=move || variant.get().classes()
            href=move || href.get()
            data-invalid-href=move || href.with(Option::is_none).then_some("true")
            target=new_tab.then_some("_blank")
            rel=new_tab.then_some("noopener noreferrer")
        >
            {leading.map(|name| view! { <Icon name size=leading_size /> })}
            <span class="vk-ui-button__label">{children()}</span>
            {trailing.map(|name| view! { <Icon name size=IconSize::Small /> })}
            {new_tab.then(new_tab_mark)}
        </a>
    }
    .into_any()
}

/// A single native link to a host-provided parent route, including on direct entry.
#[component]
pub fn BackLink(
    #[prop(into)] href: Signal<String>,
    #[prop(into)] label: String,
    /// Keep the full destination phrase visible when this is the only control on its row.
    #[prop(optional)]
    show_destination: bool,
) -> impl IntoView {
    let href = Signal::derive(move || {
        href.with(|value| internal_path(value.trim()).unwrap_or_default().to_owned())
    });
    let name = format!("Về {label}");
    let text = if show_destination {
        name.clone()
    } else {
        label
    };
    view! {
        <Link href variant=LinkVariant::Standalone attr:aria-label=name
            class:vk-ui-back-link=true attr:data-full-label=show_destination.then_some("true")>
            <Icon name=IconName::ArrowBack />
            <span data-nosnippet="">{text}</span>
        </Link>
    }
}

/// A toggle chip: `aria-pressed`, a check mark when selected, never colour alone. An optional
/// `icon` holds the leading slot until the check mark replaces it. A disabled reason is shown
/// under it and linked when the caller gives an `id`.
#[component]
pub fn FilterChip(
    #[prop(into)] label: String,
    #[prop(into)] selected: Signal<bool>,
    #[prop(optional)] icon: Option<IconName>,
    #[prop(optional, into)] state: Signal<ActionState>,
    #[prop(optional, into)] id: Option<String>,
    #[prop(into)] on_toggle: Callback<bool>,
) -> impl IntoView {
    let note_id = id.as_ref().map(|id| format!("{id}-note"));
    let described = note_id.clone();
    view! {
        <span class="vk-ui-action">
            <button
                type="button"
                id=id
                class="vk-ui-chip"
                aria-pressed=move || if selected.get() { "true" } else { "false" }
                data-state=move || state.with(ActionState::id)
                aria-disabled=move || (!state.with(ActionState::is_enabled)).then_some("true")
                aria-describedby=move || state.with(ActionState::note).and(described.clone())
                on:click=move |ev| {
                    if !state.with_untracked(ActionState::is_enabled) {
                        ev.prevent_default();
                        return;
                    }
                    on_toggle.run(!selected.get_untracked());
                }
            >
                <span class="vk-ui-chip__check">
                    {move || {
                        let shown = if selected.get() { Some(IconName::Check) } else { icon };
                        shown.map(|name| view! { <Icon name size=IconSize::Small /> })
                    }}
                </span>
                <span>{label}</span>
            </button>
            {note_view(state, note_id, false)}
        </span>
    }
}

/// A filter chip that opens its choices. It shows `label` until `value` names the choice in force,
/// then a check mark and that value; its name keeps both. The caller owns the panel `controls`
/// names. For a plain list of choices use [`crate::Menu`] with `chip`.
#[component]
pub fn DropdownChip(
    #[prop(into)] id: String,
    #[prop(into)] label: Signal<String>,
    #[prop(into)] value: Signal<Option<String>>,
    icon: IconName,
    #[prop(into)] controls: String,
    #[prop(into)] expanded: Signal<bool>,
    #[prop(into)] on_press: Callback<()>,
) -> impl IntoView {
    view! {
        <span class="vk-ui-action">
            <button
                type="button"
                id=id
                class="vk-ui-chip"
                aria-label=move || dropdown_name(&label.get(), value.get().as_deref())
                aria-controls=controls
                aria-expanded=move || if expanded.get() { "true" } else { "false" }
                data-selected=move || value.with(Option::is_some).then_some("true")
                on:click=move |_| on_press.run(())
            >
                {dropdown_face(label, value, Some(icon))}
            </button>
        </span>
    }
}

pub(crate) fn dropdown_name(label: &str, value: Option<&str>) -> String {
    value.map_or_else(|| label.to_owned(), |value| format!("{label}: {value}"))
}

pub(crate) fn dropdown_face(
    label: Signal<String>,
    value: Signal<Option<String>>,
    icon: Option<IconName>,
) -> impl IntoView {
    view! {
        <span class="vk-ui-chip__check" aria-hidden="true">
            {move || {
                let shown = if value.with(Option::is_some) { Some(IconName::Check) } else { icon };
                shown.map(|name| view! { <Icon name size=IconSize::Small /> })
            }}
        </span>
        <span>{move || value.get().unwrap_or_else(|| label.get())}</span>
        <span class="vk-ui-chip__caret" aria-hidden="true">
            <Icon name=IconName::ExpandMore size=IconSize::Small />
        </span>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::render;

    #[test]
    fn a_dropdown_chip_shows_its_label_until_a_value_is_in_force() {
        let html = |value: Option<&'static str>| {
            render(move || {
                view! {
                    <DropdownChip id="days" label="Ngày" icon=IconName::Schedule controls="days-panel"
                        value=Signal::stored(value.map(str::to_owned)) expanded=false on_press=|()| {} />
                }
                .into_any()
            })
        };
        let idle = html(None);
        assert!(
            idle.contains(r#"aria-label="Ngày""#) && idle.contains(r#"data-icon="schedule""#),
            "{idle}"
        );
        assert!(
            idle.contains(r#"aria-expanded="false""#) && !idle.contains("data-selected"),
            "{idle}"
        );
        let chosen = html(Some("Hôm nay"));
        assert!(
            chosen.contains(r#"aria-label="Ngày: Hôm nay""#)
                && chosen.contains(r#"data-selected="true""#)
                && chosen.contains(r#"data-icon="check""#),
            "{chosen}"
        );
        assert!(!chosen.contains("aria-pressed"), "{chosen}");
    }

    #[test]
    fn links_render_refused_addresses_without_a_target() {
        for bad in include!("../../shared/fixtures/refused-addresses.rs") {
            for html in [
                render(move || view! { <Link href=bad>"x"</Link> }.into_any()),
                render(move || view! { <LinkButton href=bad>"x"</LinkButton> }.into_any()),
                render(move || view! { <BackLink href=bad label="Hồ sơ" /> }.into_any()),
            ] {
                assert!(
                    !html.contains(" href=") && html.contains("data-invalid-href"),
                    "{bad:?}: {html}"
                );
            }
        }
        for outside in ["https://vink.vn/a", "#muc-1", "?tag=tho", "tac-pham/1"] {
            let html = render(move || view! { <BackLink href=outside label="Hồ sơ" /> }.into_any());
            assert!(!html.contains(" href="), "{outside}: {html}");
        }
        let html = render(|| view! { <Link href="javascript:alert(1)">"x"</Link> }.into_any());
        assert!(
            !html.contains(" href=") && html.contains("data-invalid-href"),
            "{html}"
        );
        let html = render(|| {
            view! { <Link href="https://a.vn" target=LinkTarget::NewTab>"Nguồn"</Link> }.into_any()
        });
        let button = render(|| {
            view! { <LinkButton href="https://a.vn" target=LinkTarget::NewTab>"Nguồn"</LinkButton> }
                .into_any()
        });
        for needle in [
            "target=\"_blank\"",
            "rel=\"noopener noreferrer\"",
            "(mở tab mới)",
        ] {
            assert!(html.contains(needle), "{needle} in {html}");
            assert!(button.contains(needle), "{needle} in {button}");
        }
    }

    #[test]
    fn menu_roles_apply_only_to_the_interactive_control() {
        let choice = render(|| {
            view! {
                <Button menu_item=true pressed=Signal::stored(false)>"Mục"</Button>
            }
            .into_any()
        });
        let target = choice
            .split("<button")
            .nth(1)
            .unwrap_or_default()
            .split('>')
            .next()
            .unwrap_or_default();
        for part in [
            "role=\"menuitemradio\"",
            "tabindex=\"-1\"",
            "aria-checked=\"false\"",
        ] {
            assert!(target.contains(part), "{choice}");
        }
        assert!(!choice.contains("aria-pressed"));
        let item = render(|| view! {<Button menu_item=true>"Thêm"</Button>}.into_any());
        assert!(item.contains("role=\"menuitem\"") && !item.contains("aria-checked"));
        let ordinary =
            render(|| view! {<Button pressed=Signal::stored(true)>"B"</Button>}.into_any());
        assert!(ordinary.contains("aria-pressed=\"true\"") && !ordinary.contains("menuitem"));
    }

    #[test]
    fn button_recipe_preserves_native_targets_and_all_variant_hooks() {
        for variant in ButtonVariant::ALL {
            let button = render(move || view! { <Button variant>"Mở"</Button> }.into_any());
            let anchor = render(move || {
                view! { <LinkButton href="/toi" variant>"Mở"</LinkButton> }.into_any()
            });
            let hook = format!("vk-ui-button--{}", variant.id());
            assert!(
                button.contains("<button") && button.contains("type=\"button\""),
                "{button}"
            );
            assert!(
                anchor.starts_with("<a ") && anchor.contains("href=\"/toi\""),
                "{anchor}"
            );
            for token in [
                hook.as_str(),
                "relative",
                "box-border",
                "inline-flex",
                "items-center",
                "gap-vk-2",
            ] {
                assert!(button.contains(token), "{token}: {button}");
                assert!(anchor.contains(token), "{token}: {anchor}");
            }
        }
    }

    #[test]
    fn button_supporting_description_and_state_note_belong_to_the_native_target() {
        let html = render(|| {
            view! {
                <Button id="save" described_by="save-tooltip"
                    state=ActionState::pending("Đang lưu…")>"Lưu"</Button>
            }
            .into_any()
        });
        let button = html
            .split("<button")
            .nth(1)
            .expect("native target")
            .split('>')
            .next()
            .unwrap();
        assert!(
            button.contains("aria-describedby=\"save-tooltip save-note\""),
            "{html}"
        );
        assert!(html.contains("id=\"save-note\""), "{html}");
    }

    #[test]
    fn a_spinner_speaks_for_a_pending_action_and_a_disabled_reason_stays_visible() {
        let note = |state: ActionState| {
            let html = render(move || {
                let icon_state = state.clone();
                view! {
                    <Button state=state.clone()>"Lưu"</Button>
                    <IconButton icon=IconName::Refresh label="Tải lại" state=icon_state />
                }
                .into_any()
            });
            assert_eq!(html.matches("vk-ui-action__note").count(), 2, "{html}");
            html.matches("vk-ui-visually-hidden").count()
        };
        assert_eq!(note(ActionState::pending("Đang lưu…")), 2);
        assert_eq!(note(ActionState::disabled("Chưa có thay đổi")), 0);
    }

    #[test]
    fn buttons_never_submit_by_default_and_link_their_reason() {
        let html = render(|| view! { <Button>"Lưu"</Button> }.into_any());
        assert!(html.contains("type=\"button\""), "{html}");
        assert!(!html.contains("aria-disabled"), "{html}");
        assert!(!html.contains("aria-expanded"), "{html}");
        let html = render(|| view! { <Button expanded=false>"Xem tiêu đề"</Button> }.into_any());
        let button = html
            .split("<button")
            .nth(1)
            .unwrap()
            .split('>')
            .next()
            .unwrap();
        assert!(button.contains("aria-expanded=\"false\""), "{html}");
        let html = render(|| {
            view! {
                <Button id="save" state=ActionState::disabled("Chưa có thay đổi")>"Lưu"</Button>
            }
            .into_any()
        });
        for needle in [
            "aria-disabled=\"true\"",
            "aria-describedby=\"save-note\"",
            "id=\"save-note\"",
            "Chưa có thay đổi",
            "data-state=\"disabled\"",
        ] {
            assert!(html.contains(needle), "{needle} in {html}");
        }
        let html = render(|| {
            view! {
                <Button id="send" kind=ButtonKind::Submit state=ActionState::pending("Đang lưu…")>
                    "Lưu"
                </Button>
            }
            .into_any()
        });
        for needle in [
            "type=\"submit\"",
            "aria-busy=\"true\"",
            ">Lưu<",
            "data-slot=\"status\"",
            "vk-ui-arc",
        ] {
            assert!(html.contains(needle), "{needle} in {html}");
        }
        let with_icon = render(|| {
            view! {
                <Button id="send" leading=IconName::Check state=ActionState::pending("Đang lưu…")>"Lưu"</Button>
            }
            .into_any()
        });
        // Progress replaces the glyph in the leading slot; no second slot is left at the end.
        assert!(with_icon.contains("data-slot=\"leading\""), "{with_icon}");
        assert!(with_icon.contains("vk-ui-arc"), "{with_icon}");
        for gone in ["data-slot=\"status\"", "vk-ui-icon"] {
            assert!(!with_icon.contains(gone), "{gone} in {with_icon}");
        }
        let blank = ActionState::Disabled {
            reason: Some("  ".into()),
        };
        assert_eq!(blank.note(), None);
    }

    #[test]
    fn icon_buttons_and_chips_expose_their_state() {
        let html = render(|| {
            view! {
                <IconButton icon=IconName::Edit label="Sửa tiêu đề" pressed=Signal::stored(true) />
            }
            .into_any()
        });
        assert!(html.contains("aria-label=\"Sửa tiêu đề\""), "{html}");
        assert!(html.contains("aria-pressed=\"true\""), "{html}");
        assert!(
            html.contains("aria-hidden=\"true\""),
            "icon is decorative: {html}"
        );
        assert!(
            !html.contains("aria-expanded"),
            "no disclosure unless asked: {html}"
        );
        let html = render(|| {
            view! {
                <IconButton icon=IconName::Search label="Tìm tác phẩm" expanded=Signal::stored(false) />
            }
            .into_any()
        });
        assert!(html.contains("aria-expanded=\"false\""), "{html}");
        assert!(!html.contains("aria-controls"), "{html}");
        let html = render(|| {
            view! { <FilterChip label="Thơ" selected=Signal::stored(true) on_toggle=|_| {} /> }
                .into_any()
        });
        assert!(
            html.contains("aria-pressed=\"true\"") && html.contains("<svg"),
            "{html}"
        );
        let chip = |selected: bool, icon: Option<IconName>| {
            render(move || {
                match icon {
                Some(icon) => view! {
                    <FilterChip label="Bot" icon selected=Signal::stored(selected) on_toggle=|_| {} />
                }
                .into_any(),
                None => view! {
                    <FilterChip label="Bot" selected=Signal::stored(selected) on_toggle=|_| {} />
                }
                .into_any(),
            }
            })
        };
        assert!(!chip(false, None).contains("<svg"));
        assert!(chip(false, Some(IconName::SmartToy)).contains("data-icon=\"smart-toy\""));
        let on = chip(true, Some(IconName::SmartToy));
        assert!(
            on.contains("data-icon=\"check\"") && !on.contains("smart-toy"),
            "{on}"
        );
    }
    #[test]
    fn a_disclosure_icon_button_follows_its_signals_and_names_its_region() {
        let (html_closed, html_open) = Owner::new().with(|| {
            let open = RwSignal::new(false);
            let view = move || {
                view! {
                    <IconButton
                        id=Signal::derive(move || if open.get() { "close-x" } else { "open-x" }.to_string())
                        label=Signal::derive(move || if open.get() { "Đóng ô tìm" } else { "Tìm" }.to_string())
                        icon=Signal::derive(move || if open.get() { IconName::ArrowBack } else { IconName::Search })
                        expanded=open controls="x-form"
                        state=ActionState::disabled("Mẫu")
                    />
                }
                .to_html()
            };
            let closed = view();
            open.set(true);
            (closed, view())
        });
        for (html, id, label, icon, expanded) in [
            (&html_closed, "open-x", "Tìm", IconName::Search, "false"),
            (
                &html_open,
                "close-x",
                "Đóng ô tìm",
                IconName::ArrowBack,
                "true",
            ),
        ] {
            assert!(html.contains(&format!("id=\"{id}\"")), "{html}");
            assert!(html.contains(&format!("aria-label=\"{label}\"")), "{html}");
            assert!(
                html.contains(&format!("aria-expanded=\"{expanded}\"")),
                "{html}"
            );
            assert!(html.contains("aria-controls=\"x-form\""), "{html}");
            assert!(
                html.contains(&format!("data-icon=\"{}\"", icon.id())),
                "{html}"
            );
            assert!(
                html.contains(&format!("aria-describedby=\"{id}-note\""))
                    && html.contains(&format!("id=\"{id}-note\"")),
                "the note follows the current id: {html}"
            );
        }
    }

    #[test]
    fn surfaces_are_independent_of_selection_and_state() {
        assert_eq!(ActionSurface::default(), ActionSurface::Standard);
        for surface in [ActionSurface::Standard, ActionSurface::Tonal] {
            for pressed in [None, Some(false), Some(true)] {
                let html = render(move || {
                    let mut props = IconButtonProps::builder()
                        .icon(IconName::Edit)
                        .label("Sửa tiêu đề".to_string())
                        .surface(surface)
                        .state(ActionState::pending("Đang lưu…"))
                        .id("surface".to_string())
                        .build();
                    props.pressed = pressed.map(Signal::stored);
                    IconButton(props).into_any()
                });
                let target = html
                    .split("<button")
                    .nth(1)
                    .unwrap()
                    .split('>')
                    .next()
                    .unwrap();
                assert!(
                    target.contains(&format!("data-surface=\"{}\"", surface.id())),
                    "{html}"
                );
                assert!(
                    target.contains("type=\"button\"")
                        && target.contains("aria-disabled=\"true\"")
                        && target.contains("aria-busy=\"true\""),
                    "{html}"
                );
                assert_eq!(
                    target.contains("aria-pressed="),
                    pressed.is_some(),
                    "{html}"
                );
                if let Some(pressed) = pressed {
                    assert!(
                        target.contains(&format!("aria-pressed=\"{pressed}\"")),
                        "{html}"
                    );
                }
                assert_eq!(html.matches("<button").count(), 1, "{html}");
            }
        }
    }
}
