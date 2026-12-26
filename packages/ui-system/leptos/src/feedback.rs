//! UIS-03 feedback components (`shared/states.md`): loading primitives, state panels, notices,
//! status, snackbar and dialog, plus the clock/visibility adapters that drive them. Components
//! render the caller's state and report intents; they never fetch, retry, navigate or decide.
//! Loops are CSS animations gated by `data-active` and the motion scope, so no child runs its own
//! timer; the only timers are the adapters' single scheduled wake-ups.

use leptos::prelude::*;

use crate::action::{Button, ButtonVariant, IconButton};
use crate::icons::IconName;
use crate::media::{Icon, IconSize};
use crate::state::{
    ActionPhase, Announce, Body, DialogKind, DialogRole, DismissPolicy, DismissReason,
    IndicatorSize, LoadingGate, LoadingPolicy, PanelContent, PanelKind, Problem, Progress,
    RecoveryAction, RecoveryIntent, RegionCopy, RegionNotice, RegionState, SkeletonShape,
    SnackbarMessage, Tone,
};
use crate::text::{Heading, HeadingLevel};

// Activity and clocks ---------------------------------------------------------------------------

/// Whether loops may run here (tab visible, app in the foreground, region on screen). Additive
/// like reduced motion: an inactive ancestor wins over an active descendant.
#[derive(Clone, Copy)]
pub struct MotionActivity(pub Signal<bool>);

/// Provides activity on the current owner, combined with any enclosing provider. Call it at a
/// host root (the app or preview component); inside a view use [`MotionActivityScope`].
pub fn provide_motion_activity(active: Signal<bool>) {
    let parent = use_context::<MotionActivity>();
    provide_context(MotionActivity(Signal::derive(move || {
        active.get() && parent.is_none_or(|p| p.0.get())
    })));
}

/// Activity for its children only. It renders them in a child owner, so the provider ends with
/// them instead of staying on an enclosing reactive scope that renders something else later.
#[component]
pub fn MotionActivityScope(
    #[prop(into)] active: Signal<bool>,
    children: Children,
) -> impl IntoView {
    let parent = motion_active();
    let combined = MotionActivity(Signal::derive(move || active.get() && parent.get()));
    view! { <leptos::context::Provider value=combined>{children()}</leptos::context::Provider> }
}

/// The current activity; active when no host provided one.
pub fn motion_active() -> Signal<bool> {
    use_context::<MotionActivity>().map_or(Signal::stored(true), |a| a.0)
}

fn active_attr() -> impl Fn() -> &'static str + Send + Sync + 'static {
    let active = motion_active();
    move || if active.get() { "true" } else { "false" }
}

/// Page Visibility adapter: `false` while the document is hidden (background tab, minimized
/// window). Always `true` outside the browser.
pub fn document_visibility() -> Signal<bool> {
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::wasm_bindgen::JsCast;
        use leptos::wasm_bindgen::closure::Closure;

        let hidden = || document().visibility_state() == web_sys::VisibilityState::Hidden;
        let visible = RwSignal::new(!hidden());
        let changed = Closure::<dyn Fn()>::new(move || visible.set(!hidden()));
        let _ = document()
            .add_event_listener_with_callback("visibilitychange", changed.as_ref().unchecked_ref());
        let listener = StoredValue::new_local(Some(changed));
        on_cleanup(move || {
            if let Some(changed) = listener.try_update_value(Option::take).flatten() {
                let _ = document().remove_event_listener_with_callback(
                    "visibilitychange",
                    changed.as_ref().unchecked_ref(),
                );
            }
        });
        visible.into()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Signal::stored(true)
    }
}

/// Time for the adapters, in milliseconds. `Manual` is a caller-driven clock (previews, tests);
/// `Browser` reads `performance.now()` and schedules one timeout per change.
#[derive(Clone, Copy)]
pub enum Clock {
    Browser,
    Manual(Signal<u64>),
}

impl Clock {
    /// Reads the time; a manual clock is tracked so its changes re-evaluate the caller.
    pub fn now(self) -> u64 {
        match self {
            Self::Manual(now) => now.get(),
            Self::Browser => browser_now(),
        }
    }
}

fn browser_now() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        window()
            .performance()
            .map_or(0, |p| p.now().max(0.0) as u64)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0
    }
}

/// One pending wake-up for a browser clock; replacing or dropping it cancels the old one.
#[derive(Clone, Copy)]
struct Wake {
    tick: RwSignal<u32>,
    #[cfg(target_arch = "wasm32")]
    handle: StoredValue<Option<leptos::prelude::TimeoutHandle>, LocalStorage>,
}

impl Wake {
    fn new() -> Self {
        let wake = Self {
            tick: RwSignal::new(0),
            #[cfg(target_arch = "wasm32")]
            handle: StoredValue::new_local(None),
        };
        on_cleanup(move || wake.cancel());
        wake
    }

    fn cancel(self) {
        #[cfg(target_arch = "wasm32")]
        if let Some(handle) = self.handle.try_update_value(Option::take).flatten() {
            handle.clear();
        }
    }

    fn at(self, clock: Clock, now: u64, at: Option<u64>) {
        self.cancel();
        let (Clock::Browser, Some(at)) = (clock, at) else {
            return;
        };
        #[cfg(target_arch = "wasm32")]
        {
            let tick = self.tick;
            let delay = std::time::Duration::from_millis(at.saturating_sub(now));
            if let Ok(handle) = set_timeout_with_handle(move || tick.update(|n| *n += 1), delay) {
                self.handle.set_value(Some(handle));
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (now, at);
    }
}

/// Visible/slow signals of a [`LoadingGate`] following `loading`.
#[derive(Clone, Copy)]
pub struct GateView {
    pub visible: Signal<bool>,
    pub slow: Signal<bool>,
}

/// Runs a [`LoadingGate`] for `loading`: the indicator shows only after the delay, then stays
/// for the minimum, and `slow` turns on after the slow threshold. One wake-up is scheduled per
/// change (browser clock); a manual clock re-evaluates when it is advanced.
pub fn use_loading_gate(loading: Signal<bool>, clock: Clock) -> GateView {
    let gate = StoredValue::new(LoadingGate::new(LoadingPolicy::default()));
    let visible = RwSignal::new(false);
    let slow = RwSignal::new(false);
    let wake = Wake::new();
    Effect::new(move |previous: Option<bool>| {
        let loading = loading.get();
        wake.tick.track();
        let now = clock.now();
        gate.update_value(|g| match (previous, loading) {
            (Some(false) | None, true) => g.start(now),
            (Some(true), false) => g.finish(now),
            _ => {}
        });
        let g = gate.get_value();
        visible.set(g.visible(now));
        slow.set(g.slow(now));
        wake.at(clock, now, g.next_change(now));
        loading
    });
    GateView {
        visible: visible.into(),
        slow: slow.into(),
    }
}

/// Dismisses a snackbar without an action after `duration.snackbar`; one with an action waits
/// for the person.
pub fn use_snackbar_timeout(
    message: Signal<Option<SnackbarMessage>>,
    clock: Clock,
    on_dismiss: Callback<()>,
) {
    let wake = Wake::new();
    let due = StoredValue::new(None::<u64>);
    let ms = u64::from(crate::tokens::motion::DURATION_SNACKBAR.ms);
    Effect::new(move |previous: Option<Option<SnackbarMessage>>| {
        let current = message.get();
        wake.tick.track();
        let now = clock.now();
        if previous.as_ref() != Some(&current) {
            due.set_value(
                current
                    .as_ref()
                    .filter(|m| m.action.is_none())
                    .map(|_| now + ms),
            );
        }
        match due.get_value() {
            Some(at) if now >= at => {
                due.set_value(None);
                wake.cancel();
                on_dismiss.run(());
            }
            at => wake.at(clock, now, at),
        }
        current
    });
}

// Loading primitives ----------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadingSize {
    Xs,
    Sm,
    #[default]
    Md,
    Lg,
    Xl,
    Xxl,
}

impl LoadingSize {
    fn dimension(self) -> &'static str {
        match self {
            Self::Xs => "var(--vk-size-loading-xs)",
            Self::Sm => "var(--vk-size-loading-sm)",
            Self::Md => "var(--vk-size-loading-md)",
            Self::Lg => "var(--vk-size-loading-lg)",
            Self::Xl => "var(--vk-size-loading-xl)",
            Self::Xxl => "var(--vk-size-loading-xxl)",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadingTone {
    #[default]
    Lavender,
    OnPrimary,
    Inherit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadingVariant {
    #[default]
    Arc,
    Shimmer(SkeletonShape),
    Edge,
}

/// Presentation only. The owning region gates visibility and announces decorative placeholders.
/// Width and height are CSS pixels. A circle defaults to the selected Arc size.
/// `rows` repeats a Shimmer shape as a list that fades out towards its end.
#[component]
pub fn LoadingView(
    #[prop(optional)] variant: LoadingVariant,
    #[prop(optional)] size: LoadingSize,
    #[prop(optional)] tone: LoadingTone,
    #[prop(optional, into)] label: Option<String>,
    #[prop(optional, into)] progress: Signal<Progress>,
    #[prop(optional)] width: Option<u16>,
    #[prop(optional)] height: Option<u16>,
    #[prop(optional)] radius: Option<crate::Radius>,
    #[prop(optional)] stationary: bool,
    #[prop(optional_no_strip, into)] rows: Option<u8>,
) -> impl IntoView {
    match variant {
        LoadingVariant::Arc => arc(size, tone, label).into_any(),
        LoadingVariant::Edge => view! {
            <EdgeProgress progress label=label.unwrap_or_else(|| "Đang làm mới…".into()) />
        }
        .into_any(),
        LoadingVariant::Shimmer(shape) => {
            let row = move || shimmer(shape, size, width, height, radius, stationary);
            match rows {
                None => row().into_any(),
                Some(rows) => view! {
                    <span
                        class=match shape {
                            SkeletonShape::Card => "vk-ui-skeleton-list grid [gap:var(--vk-space-card-gap)] [mask-image:linear-gradient(var(--vk-on-surface)_35%,transparent)]",
                            SkeletonShape::WorkRow => "vk-ui-skeleton-list grid gap-0 [mask-image:linear-gradient(var(--vk-on-surface)_35%,transparent)]",
                            _ => "vk-ui-skeleton-list grid gap-vk-1 [mask-image:linear-gradient(var(--vk-on-surface)_35%,transparent)]",
                        }
                        aria-hidden="true"
                    >
                        {(0..rows.max(1)).map(|_| row()).collect_view()}
                    </span>
                }
                .into_any(),
            }
        }
    }
}

/// Compatibility for the original 20/24 px API.
#[component]
pub fn LoadingIndicator(
    #[prop(optional, into)] label: Option<String>,
    #[prop(optional)] size: IndicatorSize,
) -> impl IntoView {
    arc(
        match size {
            IndicatorSize::Small => LoadingSize::Md,
            IndicatorSize::Medium => LoadingSize::Lg,
        },
        LoadingTone::Lavender,
        label,
    )
}

fn arc(size: LoadingSize, tone: LoadingTone, label: Option<String>) -> impl IntoView {
    let decorative = label.is_none();
    view! {
        <span
            class="vk-ui-arc"
            style:--vk-arc-size=size.dimension()
            data-tone=match tone {
                LoadingTone::Lavender => "lavender",
                LoadingTone::OnPrimary => "on-primary",
                LoadingTone::Inherit => "inherit",
            }
            role=(!decorative).then_some("progressbar")
            aria-label=label
            aria-hidden=decorative.then_some("true")
            data-active=active_attr()
        >
            <svg viewBox="0 0 24 24" focusable="false" aria-hidden="true">
                <circle class="vk-ui-arc__track" cx="12" cy="12" r="9"></circle>
                <circle class="vk-ui-arc__arc" cx="12" cy="12" r="9"></circle>
            </svg>
        </span>
    }
}

/// EdgeProgress: a region refreshes or a search is in flight. `Determinate` only with real
/// progress from the caller; the label is the accessible name and shows as text when the loop
/// cannot run.
#[component]
pub fn EdgeProgress(
    #[prop(optional, into)] progress: Signal<Progress>,
    #[prop(into)] label: String,
) -> impl IntoView {
    let value = move || progress.get().value();
    let name = label.clone();
    view! {
        <div
            class="vk-ui-edge"
            role="progressbar"
            aria-label=name
            aria-valuemin="0"
            aria-valuemax="100"
            aria-valuenow=move || value().map(|v| format!("{:.0}", v * 100.0))
            data-mode=move || if value().is_some() { "determinate" } else { "indeterminate" }
            data-active=active_attr()
        >
            <span class="vk-ui-edge__track" aria-hidden="true">
                <span
                    class="vk-ui-edge__bar"
                    style=move || value().map(|v| format!("inline-size: {:.1}%", v * 100.0))
                ></span>
            </span>
            <span class="vk-ui-edge__label" aria-hidden="true">{label}</span>
        </div>
    }
}

/// Shimmer: placeholder geometry in the reading order of the real content. Decorative;
/// the region around it names the loading state.
#[component]
pub fn Skeleton(#[prop(optional)] shape: Option<SkeletonShape>) -> impl IntoView {
    shimmer(
        shape.unwrap_or(SkeletonShape::Card),
        LoadingSize::Md,
        None,
        None,
        None,
        false,
    )
}

fn shimmer(
    shape: SkeletonShape,
    size: LoadingSize,
    width: Option<u16>,
    height: Option<u16>,
    radius: Option<crate::Radius>,
    stationary: bool,
) -> impl IntoView {
    const LINE: &str = "vk-ui-skeleton__line block [block-size:1em] rounded-vk-sm";
    const SHORT_LINE: &str = "vk-ui-skeleton__line vk-ui-skeleton__line--short block [block-size:1em] [inline-size:60%] rounded-vk-sm";
    const META_LINE: &str = "vk-ui-skeleton__line vk-ui-skeleton__line--meta block [block-size:.8em] [inline-size:20%] rounded-vk-sm";
    const AVATAR: &str = "vk-ui-skeleton__avatar block flex-none rounded-vk-full";

    let line = |class: &'static str| view! { <span class=class></span> };
    let person = || {
        view! {
            <span class=format!("{AVATAR} [inline-size:var(--vk-size-avatar-md)] [block-size:var(--vk-size-avatar-md)]")></span>
            <span class="vk-ui-skeleton__stack grid flex-1 gap-vk-2">
                <span class="vk-ui-skeleton__line block [block-size:1em] [inline-size:45%] rounded-vk-sm"></span>
                <span class="vk-ui-skeleton__line block [block-size:.8em] [inline-size:28%] rounded-vk-sm"></span>
            </span>
        }
    };
    let body = match shape {
        SkeletonShape::Text { lines } => (0..lines.max(1))
            .map(|i| {
                line(if i + 1 == lines.max(1) {
                    SHORT_LINE
                } else {
                    LINE
                })
            })
            .collect_view()
            .into_any(),
        SkeletonShape::Card => view! {
            <span class=META_LINE></span>
            <span class="vk-ui-skeleton__line vk-ui-skeleton__line--title block [inline-size:55%] [block-size:1.5em] rounded-vk-sm"></span>
            <span class="vk-ui-skeleton__line block [block-size:1em] [inline-size:80%] rounded-vk-sm"></span>
            <span class=SHORT_LINE></span>
            <span class="vk-ui-skeleton__byline flex items-center gap-vk-2">
                <span class="vk-ui-skeleton__line me-auto block [block-size:1em] [inline-size:24%] rounded-vk-sm"></span>
                <span class=format!("{AVATAR} [inline-size:var(--vk-size-avatar-sm)] [block-size:var(--vk-size-avatar-sm)]")></span>
                <span class="vk-ui-skeleton__line block [block-size:1em] [inline-size:24%] rounded-vk-sm"></span>
            </span>
        }
        .into_any(),
        SkeletonShape::WorkRow => view! {
            <span class=META_LINE></span>
            <span class="vk-ui-skeleton__line vk-ui-skeleton__line--title block [inline-size:62%] [block-size:1.35em] rounded-vk-sm"></span>
            <span class="vk-ui-skeleton__line block [block-size:1em] [inline-size:92%] rounded-vk-sm"></span>
            <span class="vk-ui-skeleton__line block [block-size:1em] [inline-size:78%] rounded-vk-sm"></span>
            <span class="vk-ui-skeleton__byline flex items-center gap-vk-2">
                <span class=format!("{AVATAR} [inline-size:1.75rem] [block-size:1.75rem]")></span>
                <span class="vk-ui-skeleton__line me-auto block [block-size:.9em] [inline-size:28%] rounded-vk-sm"></span>
                <span class="vk-ui-skeleton__line block [block-size:.9em] [inline-size:22%] rounded-vk-sm"></span>
            </span>
        }
        .into_any(),
        SkeletonShape::Circle | SkeletonShape::Pill | SkeletonShape::Rectangle => ().into_any(),
        SkeletonShape::Byline => person().into_any(),
        SkeletonShape::Ranked => view! {
            <span class="vk-ui-skeleton__line block [block-size:1em] [inline-size:1.5ch] rounded-vk-sm"></span>
            {person()}
            <span class="vk-ui-skeleton__line block [block-size:1em] [inline-size:3ch] rounded-vk-sm"></span>
        }
        .into_any(),
    };
    view! {
        <span
            class=match shape {
                SkeletonShape::Text { .. } => "vk-ui-skeleton vk-ui-skeleton--text grid gap-vk-3 p-0",
                SkeletonShape::Card => "vk-ui-skeleton vk-ui-skeleton--card grid gap-vk-3 py-vk-4 [padding-inline:clamp(16px,4vw,20px)]",
                SkeletonShape::WorkRow => "vk-ui-skeleton vk-ui-skeleton--work-row grid gap-vk-2",
                SkeletonShape::Byline => "vk-ui-skeleton vk-ui-skeleton--row flex items-center gap-vk-3 px-vk-3 py-vk-2 rounded-vk-md [min-block-size:4rem]",
                SkeletonShape::Ranked => "vk-ui-skeleton vk-ui-skeleton--row flex items-center gap-vk-3 px-vk-3 py-vk-2 rounded-vk-md [min-block-size:3.5rem]",
                SkeletonShape::Circle | SkeletonShape::Pill | SkeletonShape::Rectangle => "vk-ui-skeleton vk-ui-skeleton--block",
            }
            data-shape=shape.id()
            style:--vk-placeholder-size=size.dimension()
            style:inline-size=width.map(|px| format!("{px}px"))
            style:block-size=height.map(|px| format!("{px}px"))
            style:border-radius=radius.map(|r| r.var())
            aria-hidden="true"
            data-stationary=stationary.then_some("true")
            data-active=active_attr()
        >
            {body}
        </span>
    }
}

// Panels and notices ----------------------------------------------------------------------------

fn recover(on_recover: Option<Callback<RecoveryIntent>>, intent: RecoveryIntent) {
    if let Some(on_recover) = on_recover {
        on_recover.run(intent);
    }
}

/// Symbol → heading → explanation → primary recovery → secondary actions → code.
#[component]
pub fn StatePanel(
    #[prop(into)] content: Signal<PanelContent>,
    #[prop(optional)] heading: Option<HeadingLevel>,
    #[prop(optional, into)] on_recover: Option<Callback<RecoveryIntent>>,
    /// Caller-owned navigation or stateful controls, after the typed recovery actions.
    #[prop(optional)]
    children: Option<ChildrenFn>,
) -> impl IntoView {
    let heading = heading.unwrap_or(HeadingLevel::H2);
    move || {
        let c = content.get();
        let kind = match c.kind {
            PanelKind::Error(k) => format!("error:{}", k.id()),
            PanelKind::Cancelled => "cancelled".into(),
            PanelKind::Empty(e) => format!("empty:{}", e.id()),
        };
        let tone = c.tone().id();
        let icon = c.icon();
        let has_actions = !c.actions.is_empty() || children.is_some();
        let custom_actions = children.as_ref().map(|children| children());
        let actions = c
            .actions
            .clone()
            .into_iter()
            .enumerate()
            .map(|(i, action)| {
                let intent = action.intent;
                let variant = if i == 0 {
                    ButtonVariant::Filled
                } else {
                    ButtonVariant::Text
                };
                view! {
                    <span data-intent=intent.id()>
                        <Button variant=variant on_press=move |_| recover(on_recover, intent)>
                            {action.label}
                        </Button>
                    </span>
                }
            })
            .collect_view();
        view! {
            <div class="vk-ui-panel grid gap-vk-3 p-vk-6 rounded-vk-lg" data-tone=tone data-panel=kind>
                <span class="vk-ui-panel__symbol inline-grid place-items-center [inline-size:3rem] [block-size:3rem] rounded-vk-full">
                    <Icon name=icon />
                </span>
                <Heading level=heading>{c.title}</Heading>
                {(!c.message.is_empty()).then(|| view! {
                    <p class="vk-ui-panel__message m-0 wrap-break-word">{c.message}</p>
                })}
                {has_actions.then(|| view! { <div class="vk-ui-panel__actions flex flex-wrap items-center gap-y-vk-2 gap-x-vk-3">{actions}{custom_actions}</div> })}
                {c.code.map(|code| view! {
                    <p class="vk-ui-panel__code m-0">"Mã: "<code>{code.to_string()}</code></p>
                })}
            </div>
        }
    }
}

fn live_role(announce: Announce) -> Option<&'static str> {
    match announce {
        Announce::Off => None,
        Announce::Polite => Some("status"),
        Announce::Assertive => Some("alert"),
    }
}

fn notice_tone_classes(tone: Tone) -> &'static str {
    match tone {
        Tone::Neutral => "bg-vk-surface-container-high text-vk-on-surface",
        Tone::Error => "bg-vk-error-container text-vk-on-error-container",
        Tone::Warning => "bg-vk-warning-container text-vk-on-warning-container",
        Tone::Info => "bg-vk-info-container text-vk-on-info-container",
        Tone::Success => "bg-vk-success-container text-vk-on-success-container",
    }
}

#[component]
fn Notice(
    banner: bool,
    tone: Tone,
    message: TextProp,
    title: Option<TextProp>,
    action: Option<RecoveryAction>,
    action_label: Option<TextProp>,
    announce: Announce,
    on_recover: Option<Callback<RecoveryIntent>>,
    on_dismiss: Option<Callback<()>>,
) -> impl IntoView {
    let base_class = format!(
        "vk-ui-notice flex flex-wrap items-start gap-y-vk-2 gap-x-vk-3 py-vk-3 {}",
        notice_tone_classes(tone)
    );
    view! {
        <div
            class=base_class
            class:vk-ui-notice--banner=banner
            class:rounded-none=banner
            class:rounded-vk-md=!banner
            class:px-vk-6=banner
            class:px-vk-4=!banner
            data-tone=tone.id()
            role=live_role(announce)
        >
            <span class="vk-ui-notice__icon inline-grid flex-none pt-[0.125em]">
                <Icon name=tone.icon() />
            </span>
            <div class="vk-ui-notice__body grid flex-[1_1_14rem] gap-vk-1 min-w-0">
                {title.map(|t| view! { <p class="vk-ui-notice__title m-0 wrap-break-word font-vk-role-label">{move || t.get()}</p> })}
                <p class="vk-ui-notice__message m-0 wrap-break-word">{move || message.get()}</p>
            </div>
            {action.map(|a| {
                let intent = a.intent;
                let label = action_label.unwrap_or_else(|| a.label.into());
                view! {
                    <span class="vk-ui-notice__action" data-intent=intent.id()>
                        <Button variant=ButtonVariant::Text on_press=move |_| recover(on_recover, intent)>
                            {move || label.get()}
                        </Button>
                    </span>
                }
            })}
            {on_dismiss.map(|dismiss| view! {
                <IconButton icon=IconName::Close label="Đóng thông báo" on_press=move |_| dismiss.run(()) />
            })}
        </div>
    }
}

/// An inline notice beside the content it concerns: icon + text, never colour alone; the
/// message wraps instead of being cut.
#[component]
pub fn InlineNotice(
    #[prop(optional)] tone: Tone,
    #[prop(into)] message: TextProp,
    #[prop(optional, into)] title: Option<TextProp>,
    #[prop(optional)] action: Option<RecoveryAction>,
    #[prop(optional, into)] action_label: Option<TextProp>,
    #[prop(optional)] announce: Announce,
    #[prop(optional, into)] on_recover: Option<Callback<RecoveryIntent>>,
    #[prop(optional, into)] on_dismiss: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <Notice
            banner=false
            tone=tone
            message=message
            title=title
            action=action
            action_label=action_label
            announce=announce
            on_recover=on_recover
            on_dismiss=on_dismiss
        />
    }
}

/// A page- or region-wide notice at the top edge (for example a session that expired while
/// reading). It never covers controls.
#[component]
pub fn Banner(
    #[prop(optional)] tone: Tone,
    #[prop(into)] message: String,
    #[prop(optional, into)] title: Option<String>,
    #[prop(optional)] action: Option<RecoveryAction>,
    #[prop(optional)] announce: Announce,
    #[prop(optional, into)] on_recover: Option<Callback<RecoveryIntent>>,
    #[prop(optional, into)] on_dismiss: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <Notice
            banner=true
            tone=tone
            message=TextProp::from(message)
            title=title.map(TextProp::from)
            action=action
            action_label=None
            announce=announce
            on_recover=on_recover
            on_dismiss=on_dismiss
        />
    }
}

/// The phase of one action as icon + text; a polite status, so a change is read once.
#[component]
pub fn StatusBadge(
    #[prop(into)] phase: Signal<ActionPhase>,
    #[prop(into)] label: Signal<String>,
) -> impl IntoView {
    let symbol = move || match phase.get() {
        ActionPhase::Pending => view! { <LoadingView /> }.into_any(),
        ActionPhase::Idle => {
            view! { <Icon name=IconName::Check size=IconSize::Small /> }.into_any()
        }
        ActionPhase::Dirty => {
            view! { <Icon name=IconName::Edit size=IconSize::Small /> }.into_any()
        }
        ActionPhase::Cancelled => {
            view! { <Icon name=IconName::Close size=IconSize::Small /> }.into_any()
        }
        ActionPhase::Uncertain => {
            view! { <Icon name=IconName::Help size=IconSize::Small /> }.into_any()
        }
        other => view! { <Icon name=other.tone().icon() size=IconSize::Small /> }.into_any(),
    };
    view! {
        <span
            class="vk-ui-status inline-flex items-center gap-vk-2 max-w-full [font-family:var(--vk-type-label-font)] text-[length:var(--vk-type-label-size)] leading-[var(--vk-type-label-line-height)]"
            class:text-vk-on-surface=move || matches!(phase.get().tone(), Tone::Warning | Tone::Error)
            class:text-vk-on-surface-variant=move || !matches!(phase.get().tone(), Tone::Warning | Tone::Error)
            role="status"
            data-phase=move || phase.get().id()
            data-tone=move || phase.get().tone().id()
        >
            <span
                class="vk-ui-status__symbol inline-grid flex-none"
                class:text-vk-success=move || phase.get().tone() == Tone::Success
                class:text-vk-warning=move || phase.get().tone() == Tone::Warning
                class:text-vk-error=move || phase.get().tone() == Tone::Error
                class:text-vk-tertiary=move || phase.get().tone() == Tone::Info
            >
                {symbol}
            </span>
            <span class="vk-ui-status__label min-w-0 wrap-break-word">{move || label.get()}</span>
        </span>
    }
}

/// The end of a finite list: a quiet fact, not an action, not announced.
#[component]
pub fn ListEnd(#[prop(optional, into)] label: Option<String>) -> impl IntoView {
    view! {
        <p class="vk-ui-list-end flex items-center gap-vk-3 m-0 [font-family:var(--vk-type-caption-font)] text-[length:var(--vk-type-caption-size)] leading-[var(--vk-type-caption-line-height)] text-vk-on-surface-variant">
            <span>{label.unwrap_or_else(|| "Đã hết danh sách".into())}</span>
        </p>
    }
}

/// One short message that needs no decision, with at most one action. Controlled: the caller
/// clears `message`; [`use_snackbar_timeout`] does so for messages without an action.
#[component]
pub fn Snackbar(
    #[prop(into)] message: Signal<Option<SnackbarMessage>>,
    #[prop(optional, into)] on_action: Option<Callback<()>>,
    #[prop(into)] on_dismiss: Callback<()>,
) -> impl IntoView {
    view! {
        <div class="vk-ui-snackbar-host" role="status">
            {move || message.get().map(|m| {
                let dismiss = m.dismiss().id();
                view! {
                <div class="vk-ui-snackbar" data-dismiss=dismiss>
                    <p class="vk-ui-snackbar__text">{m.text}</p>
                    {m.action.map(|label| view! {
                        <button
                            type="button"
                            class="vk-ui-snackbar__action"
                            on:click=move |_| {
                                if let Some(on_action) = on_action {
                                    on_action.run(());
                                }
                            }
                        >
                            {label}
                        </button>
                    })}
                    <button
                        type="button"
                        class="vk-ui-snackbar__close"
                        aria-label="Đóng"
                        on:click=move |_| on_dismiss.run(())
                    >
                        <Icon name=IconName::Close size=IconSize::Small />
                    </button>
                </div>
                }
            })}
        </div>
    }
}

// Dialog -----------------------------------------------------------------------------------------

/// The container colour of a dialog's decorative icon. `Danger` marks a destructive decision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DialogIconTone {
    #[default]
    Neutral,
    Danger,
}

impl DialogIconTone {
    const fn attr(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Danger => "danger",
        }
    }
}

/// A controlled modal dialog on the native `<dialog>` with `showModal()`: the rest of the page is
/// inert and focus stays inside. Opening focuses an `[autofocus]` element, the title when the
/// content needs scrolling, or the first action (put the safe choice first for destructive
/// confirmations). It starts at the top; closing returns focus to the
/// element that had it. Escape and outside clicks report [`DismissReason`] only when the policy
/// allows them; the caller closes by setting `open` to false. One dialog at a time: the
/// app-wide overlay coordinator is UIS-04.
#[component]
pub fn Dialog(
    #[prop(into)] id: String,
    #[prop(into)] open: Signal<bool>,
    #[prop(into)] title: Signal<String>,
    #[prop(optional, into)] context: Option<Signal<String>>,
    #[prop(optional, into)] header_action: Option<ViewFn>,
    /// A decorative icon drawn above the title (Web only). It names nothing: the title and
    /// context stay the dialog's accessible name and description, and focus never lands on it.
    #[prop(optional, into)]
    icon: Option<IconName>,
    #[prop(optional)] icon_tone: DialogIconTone,
    #[prop(optional)] role: DialogRole,
    #[prop(optional)] focus_title: bool,
    /// A caller may pass the activation modality when a route transition separates the
    /// trigger from the dialog. None preserves the primitive's focus-visible fallback.
    #[prop(optional, into)]
    open_with_pointer: Option<Signal<Option<bool>>>,
    #[prop(optional)] kind: DialogKind,
    #[prop(optional)] dismiss: DismissPolicy,
    /// A pending action can temporarily hold all implicit dismiss gestures.
    #[prop(optional, into)]
    block_dismiss: Signal<bool>,
    #[prop(into)] on_dismiss: Callback<DismissReason>,
    #[prop(optional, into)] actions: ViewFn,
    #[prop(optional, into)] secondary_actions: Option<ViewFn>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = open_with_pointer;
    let node = NodeRef::<leptos::html::Dialog>::new();
    let open_modality = RwSignal::new(None::<&'static str>);
    let title_id = format!("{id}-title");
    let context_id = context.as_ref().map(|_| format!("{id}-context"));
    let (title_target, context_target) = (title_id.clone(), context_id.clone());
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::wasm_bindgen::JsCast;
        let returned = StoredValue::new_local(None::<leptos::web_sys::HtmlElement>);
        Effect::new(move |_| {
            let want = open.get();
            let Some(el) = node.get() else { return };
            if want && !el.open() {
                let active = document().active_element();
                let keyboard = opened_by_keyboard(
                    open_with_pointer.and_then(|value| value.get_untracked()),
                    || {
                        active
                            .as_ref()
                            .is_some_and(|e| e.matches(":focus-visible").unwrap_or(false))
                    },
                );
                open_modality.set(Some(if keyboard { "keyboard" } else { "pointer" }));
                returned.set_value(
                    active.and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok()),
                );
                if el.show_modal().is_ok() {
                    focus_initial(&el);
                }
            } else if !want && el.open() {
                open_modality.set(None);
                el.close();
                if let Some(target) = returned.try_update_value(Option::take).flatten()
                    && target.is_connected()
                {
                    let options = leptos::web_sys::FocusOptions::new();
                    options.set_prevent_scroll(true);
                    let _ = target.focus_with_options(&options);
                }
            }
        });
    }
    let cancel = move |ev: leptos::ev::Event| {
        // Escape: never let the browser close a controlled dialog by itself.
        ev.prevent_default();
        if !block_dismiss.get_untracked() && dismiss.allows(DismissReason::Escape) {
            on_dismiss.run(DismissReason::Escape);
        }
    };
    let backdrop = move |ev: leptos::ev::MouseEvent| {
        // A click whose target is the <dialog> itself landed on the backdrop, outside the panel.
        let on_backdrop = ev
            .target()
            .zip(node.get_untracked())
            .is_some_and(|(target, el)| {
                use leptos::wasm_bindgen::JsCast;
                target.dyn_ref::<leptos::web_sys::Element>() == Some(el.as_ref())
            });
        if on_backdrop && !block_dismiss.get_untracked() && dismiss.allows(DismissReason::Outside) {
            on_dismiss.run(DismissReason::Outside);
        }
    };
    let closed = move |_| {
        // `close` is queued. An earlier close can arrive after this dialog has reopened;
        // only a dialog which is closed now may dismiss the caller's current intent.
        if node.get_untracked().is_some_and(|el| el.open()) {
            return;
        }
        // Chrome may close a dialog after a repeated, un-activated Escape even though `cancel` was
        // prevented. Keep a required decision open; otherwise report it as an Escape.
        if !open.get_untracked() {
            return;
        }
        if !block_dismiss.get_untracked() && dismiss.allows(DismissReason::Escape) {
            on_dismiss.run(DismissReason::Escape);
        } else if let Some(el) = node.get_untracked()
            && el.show_modal().is_ok()
        {
            #[cfg(target_arch = "wasm32")]
            focus_initial(&el);
        }
    };
    view! {
        <dialog
            node_ref=node
            id=id
            class=match kind {
                DialogKind::Dialog => "vk-ui-dialog",
                DialogKind::Sheet => "vk-ui-dialog vk-ui-dialog--sheet",
                DialogKind::Large => "vk-ui-dialog vk-ui-dialog--large",
            }
            role=match role {
                DialogRole::Dialog => None,
                DialogRole::AlertDialog => Some("alertdialog"),
            }
            aria-modal="true"
            aria-labelledby=title_id.clone()
            aria-describedby=context_id.clone()
            data-dismiss=match dismiss {
                DismissPolicy::Explicit => "explicit",
                DismissPolicy::EscapeOnly => "escape",
                DismissPolicy::EscapeAndOutside => "escape-outside",
            }
            data-open-modality=move || open_modality.get()
            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                if open_modality.get_untracked() == Some("pointer") {
                    open_modality.set(None);
                }
                #[cfg(target_arch = "wasm32")]
                trap_dialog_tab(&event, node);
                #[cfg(not(target_arch = "wasm32"))]
                let _ = event;
            }
            on:cancel=cancel
            on:click=backdrop
            on:close=closed
        >
            <div class="vk-ui-dialog__panel">
                {icon.map(|name| view! {
                    <span class="vk-ui-dialog__icon" data-tone=icon_tone.attr() aria-hidden="true"><Icon name /></span>
                })}
                <h2 class="vk-ui-dialog__title" id=title_target tabindex="-1" autofocus=focus_title>{move || title.get()}</h2>
                {header_action.map(|action| view! { <div class="vk-ui-dialog__header-action">{action.run()}</div> })}
                {context.map(|text| view! { <p class="vk-ui-dialog__context" id=context_target>{move || text.get()}</p> })}
                {children.map(|children| view! { <div class="vk-ui-dialog__content">{children()}</div> })}
                <div class="vk-ui-dialog__actions">{actions.run()}</div>
                {secondary_actions.map(|secondary| view! { <div class="vk-ui-dialog__actions vk-ui-dialog__actions--secondary">{secondary.run()}</div> })}
            </div>
        </dialog>
    }
}

/// Whether a dialog opens as if from the keyboard. A caller's known activation wins (#1000):
/// `Some(true)` is a pointer press, `Some(false)` a keyboard one. `None` means the trigger is
/// unknown (deep link, reload, history), so the element that had focus decides: only a visible
/// focus ring there carries the keyboard ring onto the title.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn opened_by_keyboard(
    open_with_pointer: Option<bool>,
    focus_visible: impl FnOnce() -> bool,
) -> bool {
    open_with_pointer.map_or_else(focus_visible, |pointer| !pointer)
}

#[cfg(target_arch = "wasm32")]
fn trap_dialog_tab(event: &leptos::ev::KeyboardEvent, node: NodeRef<leptos::html::Dialog>) {
    use leptos::wasm_bindgen::JsCast;
    if event.key() != "Tab" || event.is_composing() {
        return;
    }
    let Some(dialog) = node.get_untracked().filter(|dialog| dialog.open()) else {
        return;
    };
    let Ok(nodes) = dialog.query_selector_all(
        "button:not(:disabled), input:not(:disabled):not([type=hidden]), select:not(:disabled), textarea:not(:disabled), a[href], summary, [tabindex]:not([tabindex='-1'])",
    ) else {
        return;
    };
    let stops: Vec<_> = (0..nodes.length())
        .filter_map(|i| {
            nodes
                .item(i)?
                .dyn_into::<leptos::web_sys::HtmlElement>()
                .ok()
        })
        .filter(|element| {
            let rect = element.get_bounding_client_rect();
            let visible = leptos::prelude::window()
                .get_computed_style(element)
                .ok()
                .flatten()
                .and_then(|style| style.get_property_value("visibility").ok())
                .is_none_or(|visibility| visibility != "hidden" && visibility != "collapse");
            element.tab_index() >= 0
                && !element.matches(":disabled").unwrap_or(true)
                && element
                    .closest("[hidden], [inert]")
                    .ok()
                    .flatten()
                    .is_none()
                && visible
                && rect.width() > 0.0
                && rect.height() > 0.0
        })
        .collect();
    if stops.is_empty() {
        event.prevent_default();
        if let Some(title) = dialog
            .query_selector(".vk-ui-dialog__title")
            .ok()
            .flatten()
            .and_then(|element| element.dyn_into::<leptos::web_sys::HtmlElement>().ok())
        {
            let _ = title.focus();
        }
        return;
    }
    let (Some(first), Some(last), Some(active)) = (
        stops.first(),
        stops.last(),
        leptos::prelude::document().active_element(),
    ) else {
        return;
    };
    let on_title = active.get_attribute("class").is_some_and(|classes| {
        classes
            .split_whitespace()
            .any(|class| class == "vk-ui-dialog__title")
    });
    let target = if event.shift_key() && (first.is_same_node(Some(&active)) || on_title) {
        Some(last)
    } else if !event.shift_key() && last.is_same_node(Some(&active)) {
        Some(first)
    } else {
        None
    };
    if let Some(target) = target {
        event.prevent_default();
        let _ = target.focus();
    }
}

#[cfg(target_arch = "wasm32")]
fn focus_initial(el: &leptos::web_sys::HtmlDialogElement) {
    use leptos::wasm_bindgen::JsCast;
    // showModal() already ran the browser's focusing steps and may have scrolled to an
    // action below the fold. Long content starts at its heading, never at an unseen button.
    // This also resets a retained scroll position when the same controlled dialog reopens.
    el.set_scroll_top(0);
    let title = el.query_selector(".vk-ui-dialog__title").ok().flatten();
    let target = el
        .query_selector("[autofocus]")
        .ok()
        .flatten()
        .or_else(|| {
            (el.scroll_height() > el.client_height())
                .then(|| title.clone())
                .flatten()
        })
        .or_else(|| {
            el.query_selector(".vk-ui-dialog__actions button")
                .ok()
                .flatten()
        })
        .or_else(|| el.query_selector("button").ok().flatten())
        .or(title);
    if let Some(target) = target.and_then(|t| t.dyn_into::<leptos::web_sys::HtmlElement>().ok()) {
        let options = leptos::web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = target.focus_with_options(&options);
    }
}

// Region ----------------------------------------------------------------------------------------

/// A region whose content loads: EdgeProgress? → notice? → body (skeleton | panel | content).
/// Content stays mounted while it refreshes or a refresh fails, so focus, scroll and selection
/// survive; one polite status names the state and changes only when its text does. An unlawful
/// state renders a visible diagnostic instead of guessing.
#[component]
pub fn ContentRegion(
    #[prop(into)] state: Signal<RegionState>,
    #[prop(into)] label: String,
    /// The caller's projection for an error panel or a refresh notice of the same kind.
    #[prop(optional, into)]
    problem: Signal<Option<Problem>>,
    /// Copy and actions for an empty panel.
    #[prop(optional, into)]
    empty: Signal<Option<PanelContent>>,
    #[prop(optional)] copy: Option<RegionCopy>,
    #[prop(optional)] skeleton: Option<SkeletonShape>,
    /// The region holds a list: repeat the skeleton this many times (see [`LoadingView`]).
    #[prop(optional)]
    rows: Option<u8>,
    /// From [`use_loading_gate`]; until it is true the skeleton keeps its space but stays hidden.
    #[prop(optional, into)]
    indicator_visible: Option<Signal<bool>>,
    #[prop(optional)] heading: Option<HeadingLevel>,
    #[prop(optional, into)] on_recover: Option<Callback<RecoveryIntent>>,
    children: ChildrenFn,
) -> impl IntoView {
    let on_recover = on_recover.unwrap_or_else(|| Callback::new(|_| {}));
    let copy = StoredValue::new(copy.unwrap_or_default());
    let shown = indicator_visible.unwrap_or(Signal::stored(true));
    let layout = Memo::new(move |_| state.get().layout());
    let body = Memo::new(move |_| layout.get().map(|l| l.body));
    let problem_for = move |kind| {
        problem
            .get()
            .filter(|p| p.kind == kind)
            .unwrap_or_else(|| Problem::fallback(kind))
    };
    let panel = move || -> Option<PanelContent> {
        match body.get() {
            Ok(Body::Panel(PanelKind::Error(kind))) => {
                Some(PanelContent::from_problem(&problem_for(kind)))
            }
            Ok(Body::Panel(PanelKind::Empty(kind))) => Some(empty.get().unwrap_or_else(|| {
                let (title, message) = match kind {
                    crate::state::EmptyKind::FirstUse => {
                        ("Chưa có gì ở đây", "Nội dung sẽ xuất hiện khi có.")
                    }
                    crate::state::EmptyKind::NoResults => {
                        ("Không có kết quả phù hợp", "Thử từ khóa hoặc bộ lọc khác.")
                    }
                };
                PanelContent::empty(kind, title, message, Vec::new()).expect("no actions")
            })),
            Ok(Body::Panel(PanelKind::Cancelled)) => {
                let c = copy.get_value();
                Some(PanelContent::cancelled(
                    c.cancelled_title,
                    c.cancelled_message,
                    Some(c.reload),
                ))
            }
            _ => None,
        }
    };
    let notice = move || {
        let notice = layout.get().ok()?.notice?;
        let c = copy.get_value();
        let retry = |p: &Problem| {
            p.actions
                .iter()
                .find(|a| a.intent == RecoveryIntent::Retry)
                .cloned()
        };
        Some(match notice {
            RegionNotice::Slow => (Tone::Info, None, c.slow, None),
            RegionNotice::LowContent => (Tone::Info, None, c.low_content, None),
            RegionNotice::Partial => {
                let action = problem.get().as_ref().and_then(retry);
                (Tone::Warning, None, c.partial, action)
            }
            RegionNotice::Refresh(kind) => {
                let p = problem_for(kind);
                let action = retry(&p);
                if p.message.is_empty() {
                    (kind.tone(), None, p.title, action)
                } else {
                    (kind.tone(), Some(p.title), p.message, action)
                }
            }
        })
    };
    let announcement = Memo::new(move |_| match layout.get() {
        Err(_) => String::new(),
        Ok(l) => {
            if let Some((_, title, message, _)) = notice() {
                title.unwrap_or(message)
            } else if let Some(p) = panel() {
                p.title
            } else if l.body == Body::Skeleton && shown.get() || l.progress {
                copy.get_value().loading
            } else {
                String::new()
            }
        }
    });
    let loading = move || {
        layout
            .get()
            .is_ok_and(|l| l.progress || l.body == Body::Skeleton)
    };
    let shape = skeleton.unwrap_or(SkeletonShape::Card);
    view! {
        <section
            class="vk-ui-region relative grid gap-vk-4"
            aria-label=label
            aria-busy=move || loading().then_some("true")
            data-layout=move || match layout.get() {
                Ok(l) => l.id(),
                Err(u) => format!("!{}", u.id()),
            }
        >
            <p class="vk-ui-visually-hidden" role="status">{move || announcement.get()}</p>
            {move || layout.get().is_ok_and(|l| l.progress).then(|| {
                let c = copy.get_value();
                view! { <div class="vk-ui-region__progress absolute [inset-block-start:0] [inset-inline:0]"><LoadingView variant=LoadingVariant::Edge label=c.loading /></div> }
            })}
            {move || notice().map(|(tone, title, message, action)| view! {
                <Notice
                    banner=false
                    tone=tone
                    title=title.map(TextProp::from)
                    message=TextProp::from(message)
                    action=action
                    action_label=None
                    announce=Announce::Off
                    on_recover=Some(on_recover)
                    on_dismiss=None
                />
            })}
            {move || match body.get() {
                Err(reason) => view! {
                    <p class="vk-ui-region__unlawful m-0 p-vk-3 rounded-vk-md" data-unlawful=reason.id()>
                        {format!("Trạng thái không hợp lệ: {}", reason.id())}
                    </p>
                }
                .into_any(),
                Ok(Body::Skeleton) => view! {
                    <div class="vk-ui-region__skeleton" data-shown=move || if shown.get() { "true" } else { "false" }>
                        <LoadingView variant=LoadingVariant::Shimmer(shape) rows=rows />
                    </div>
                }
                .into_any(),
                Ok(Body::Panel(_)) => view! {
                    <StatePanel content=Signal::derive(move || panel().expect("panel body")) heading=heading.unwrap_or(HeadingLevel::H3) on_recover=on_recover />
                }
                .into_any(),
                Ok(Body::Content) => ().into_any(),
            }}
            <Show when=move || body.get() == Ok(Body::Content)>
                <div class="vk-ui-region__content">{children()}</div>
            </Show>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Content, EmptyKind, Phase, ProblemKind};
    use crate::tests::render;

    #[test]
    fn loading_view_keeps_shapes_decorative_and_exposes_only_real_progress() {
        let html = render(|| {
            view! {
                <LoadingView size=LoadingSize::Xs />
                <LoadingView size=LoadingSize::Sm />
                <LoadingView />
                <LoadingView size=LoadingSize::Lg />
                <LoadingView size=LoadingSize::Xl label="Đang mở" />
                <LoadingView size=LoadingSize::Xxl />
                <LoadingView variant=LoadingVariant::Shimmer(SkeletonShape::Text { lines: 3 }) />
                <LoadingView variant=LoadingVariant::Shimmer(SkeletonShape::Circle) size=LoadingSize::Xxl />
                <LoadingView variant=LoadingVariant::Shimmer(SkeletonShape::Rectangle) width=88 height=120 />
                <LoadingView variant=LoadingVariant::Shimmer(SkeletonShape::Pill) width=96 />
                <LoadingView variant=LoadingVariant::Shimmer(SkeletonShape::Card) />
                <LoadingView variant=LoadingVariant::Shimmer(SkeletonShape::WorkRow) />
                <LoadingView variant=LoadingVariant::Shimmer(SkeletonShape::Ranked) />
                <LoadingView variant=LoadingVariant::Edge label="Đang làm mới" />
                <LoadingView variant=LoadingVariant::Edge label="Đang tải lên" progress=Progress::Determinate(0.42) />
            }
            .into_any()
        });
        assert_eq!(html.matches("role=\"progressbar\"").count(), 3);
        assert_eq!(html.matches("aria-valuenow").count(), 1);
        assert!(html.contains("aria-valuenow=\"42\""));
        assert_eq!(html.matches("data-shape=").count(), 7);
        assert!(
            html.contains("vk-ui-skeleton--work-row") && html.contains("data-shape=\"work-row\""),
            "{html}"
        );
        for size in ["xs", "sm", "md", "lg", "xl", "xxl"] {
            assert!(html.contains(&format!("var(--vk-size-loading-{size})")));
        }
        let buttons = render(|| {
            view! {
                <div><Button leading=IconName::Check>"Lưu"</Button></div>
                <div><Button leading=IconName::Check state=crate::ActionState::pending("Đang lưu")>"Lưu"</Button></div>
            }
            .into_any()
        });
        assert_eq!(buttons.matches("data-tone=\"on-primary\"").count(), 1);
        let text = html
            .split_once("data-shape=\"text\"")
            .unwrap()
            .1
            .split("data-shape=")
            .next()
            .unwrap();
        assert_eq!(text.matches("class=\"vk-ui-skeleton__line ").count(), 3);
        assert!(html.contains("inline-size:88px") && html.contains("block-size:120px"));
    }

    #[test]
    fn a_waiting_list_repeats_one_shape_as_a_single_decoration() {
        for shape in [
            SkeletonShape::Card,
            SkeletonShape::WorkRow,
            SkeletonShape::Byline,
            SkeletonShape::Ranked,
        ] {
            let html = render(move || {
                view! { <LoadingView variant=LoadingVariant::Shimmer(shape) rows=shape.list_rows() /> }
                    .into_any()
            });
            assert_eq!(html.matches("vk-ui-skeleton-list").count(), 1, "{html}");
            assert_eq!(
                html.matches(&format!("data-shape=\"{}\"", shape.id()))
                    .count(),
                usize::from(shape.list_rows()),
                "{html}"
            );
            assert!(!html.contains("role="), "the region names the wait: {html}");
        }
        // A list always shows a row, and one shape without `rows` stays a single block.
        let html = render(|| {
            view! {
                <LoadingView variant=LoadingVariant::Shimmer(SkeletonShape::Card) rows=0u8 />
                <LoadingView variant=LoadingVariant::Shimmer(SkeletonShape::Card) />
            }
            .into_any()
        });
        assert_eq!(html.matches("data-shape=\"card\"").count(), 2, "{html}");
        assert_eq!(html.matches("vk-ui-skeleton-list").count(), 1, "{html}");
        let html = render(|| {
            view! {
                <ContentRegion state=RegionState::new(Content::Absent, Phase::LOADING) label="Hàng chờ"
                    skeleton=SkeletonShape::Byline rows=4>
                    "Nội dung"
                </ContentRegion>
            }
            .into_any()
        });
        assert_eq!(html.matches("data-shape=\"byline\"").count(), 4, "{html}");
    }

    fn region(state: RegionState) -> String {
        render(move || {
            view! {
                <ContentRegion state=state label="Tác phẩm [Mẫu]">
                    <p class="probe">"Nội dung thật"</p>
                </ContentRegion>
            }
            .into_any()
        })
    }

    #[test]
    fn dialog_modality_follows_a_known_trigger_and_falls_back_when_unknown() {
        // Pointer press: no title ring, whatever had focus before.
        assert!(!opened_by_keyboard(Some(true), || true));
        // Keyboard press (Tab then Enter on the row): the title shows the ring.
        assert!(opened_by_keyboard(Some(false), || false));
        // Unknown (deep link, reload, history): the prior focus ring decides, and only then is
        // it consulted.
        assert!(!opened_by_keyboard(None, || false));
        assert!(opened_by_keyboard(None, || true));
        let mut consulted = false;
        let _ = opened_by_keyboard(Some(true), || {
            consulted = true;
            true
        });
        assert!(
            !consulted,
            "a known trigger never reads the focus heuristic"
        );
    }

    #[test]
    fn regions_render_their_layout_and_keep_content_while_refreshing() {
        let html = region(RegionState::new(Content::Absent, Phase::LOADING));
        assert!(
            html.contains("vk-ui-skeleton") && html.contains("aria-busy=\"true\""),
            "{html}"
        );
        assert!(!html.contains("probe"), "{html}");

        let html = region(RegionState::new(Content::PRESENT, Phase::LOADING));
        for needle in [
            "probe",
            "role=\"progressbar\"",
            "aria-busy=\"true\"",
            "data-layout=\"content|+|-\"",
        ] {
            assert!(html.contains(needle), "{needle} in {html}");
        }
        assert!(!html.contains("aria-valuenow"), "indeterminate: {html}");

        let html = region(RegionState::new(
            Content::PRESENT,
            Phase::Failed(ProblemKind::Network),
        ));
        assert!(
            html.contains("probe") && html.contains("data-tone=\"error\""),
            "{html}"
        );
        assert!(html.contains("Chưa kết nối được"), "fallback copy: {html}");

        let html = region(RegionState::new(
            Content::Empty(EmptyKind::NoResults),
            Phase::Idle,
        ));
        assert!(
            html.contains("data-panel=\"empty:no-results\"")
                && !html.contains("data-tone=\"error\""),
            "{html}"
        );

        let html = region(RegionState::new(Content::Absent, Phase::Cancelled));
        assert!(
            html.contains("data-panel=\"cancelled\"") && html.contains("data-tone=\"neutral\""),
            "{html}"
        );
        assert!(html.contains("data-intent=\"retry\""), "{html}");

        let html = region(RegionState::new(
            Content::PRESENT,
            Phase::Failed(ProblemKind::Forbidden),
        ));
        assert!(
            html.contains("data-unlawful=\"revoked\"") && !html.contains("probe"),
            "{html}"
        );
    }

    #[test]
    fn panels_offer_only_the_callers_lawful_actions_and_a_safe_code() {
        let problem = Problem::fallback(ProblemKind::Uncertain)
            .with_code("draft.create.uncertain")
            .with_action(RecoveryIntent::Reconcile, "Kiểm tra lại")
            .unwrap();
        let html = render(move || {
            let content = PanelContent::from_problem(&problem);
            view! { <StatePanel content=content /> }.into_any()
        });
        for needle in [
            "data-panel=\"error:uncertain\"",
            "data-tone=\"warning\"",
            "data-intent=\"reconcile\"",
            "Mã: <code>draft.create.uncertain</code>",
            "<h2",
        ] {
            assert!(html.contains(needle), "{needle} in {html}");
        }
        assert!(!html.contains("data-intent=\"retry\""), "{html}");
    }

    #[test]
    fn panel_action_slot_keeps_real_navigation_and_typed_recovery_in_the_panel() {
        let html = render(|| {
            let content = PanelContent::from_problem(
                &Problem::fallback(ProblemKind::Unavailable)
                    .with_action(RecoveryIntent::Retry, "Thử lại")
                    .unwrap(),
            );
            view! {
                <StatePanel content=content>
                    <crate::Link href="/ban-viet">"Về Bàn viết"</crate::Link>
                </StatePanel>
            }
            .into_any()
        });
        let actions = html.split("vk-ui-panel__actions").nth(1).unwrap();
        assert!(actions.contains("data-intent=\"retry\""), "{html}");
        assert!(actions.contains("href=\"/ban-viet\""), "{html}");
        assert!(actions.contains("Về Bàn viết"), "{html}");
        assert_eq!(html.matches("href=\"/ban-viet\"").count(), 1, "{html}");
    }

    #[test]
    fn notices_announce_only_as_asked() {
        let polite =
            render(|| view! { <InlineNotice tone=Tone::Info message="Đã lưu" /> }.into_any());
        assert!(polite.contains("role=\"status\""), "{polite}");
        let assertive = render(|| {
            view! { <Banner tone=Tone::Warning message="Phiên đã hết hạn" announce=Announce::Assertive /> }.into_any()
        });
        assert!(assertive.contains("role=\"alert\""), "{assertive}");
        let off = render(|| {
            view! { <InlineNotice tone=Tone::Error message="x" announce=Announce::Off /> }
                .into_any()
        });
        assert!(!off.contains("role="), "{off}");
        assert!(
            polite.contains("bg-vk-info-container") && polite.contains("rounded-vk-md"),
            "{polite}"
        );
        assert!(
            assertive.contains("vk-ui-notice--banner")
                && assertive.contains("rounded-none")
                && assertive.contains("px-vk-6"),
            "{assertive}"
        );

        let status = render(|| {
            view! { <StatusBadge phase=Signal::stored(ActionPhase::Failed(ProblemKind::Network)) label=Signal::stored("Lỗi".to_string()) /> }.into_any()
        });
        assert!(
            status.contains("vk-ui-status")
                && status.contains("text-vk-on-surface")
                && status.contains("text-vk-error"),
            "{status}"
        );

        let end = render(|| view! { <ListEnd /> }.into_any());
        assert!(
            end.contains("vk-ui-list-end")
                && end.contains("text-[length:var(--vk-type-caption-size)]"),
            "{end}"
        );
    }

    #[test]
    fn indicators_never_invent_progress_and_dialogs_start_closed() {
        let html = render(|| view! { <EdgeProgress label="Đang làm mới" /> }.into_any());
        assert!(
            html.contains("data-mode=\"indeterminate\"") && !html.contains("aria-valuenow"),
            "{html}"
        );
        let html = render(|| {
            view! { <EdgeProgress label="Đang tải lên" progress=Progress::Determinate(0.42) /> }
                .into_any()
        });
        assert!(html.contains("aria-valuenow=\"42\""), "{html}");
        let html = render(|| view! { <LoadingIndicator /> }.into_any());
        assert!(
            html.contains("aria-hidden=\"true\"") && !html.contains("progressbar"),
            "{html}"
        );
        let html = render(|| {
            view! {
                <Dialog id="d" open=false title="Xóa bản nháp?" role=DialogRole::AlertDialog on_dismiss=|_| {}>
                    "Nội dung"
                </Dialog>
            }
            .into_any()
        });
        assert!(
            html.contains("role=\"alertdialog\"") && !html.contains(" open"),
            "{html}"
        );
        assert!(html.contains("aria-labelledby=\"d-title\""), "{html}");
        assert!(
            !html.contains("vk-ui-dialog__icon"),
            "no icon unless asked: {html}"
        );
        let html = render(|| {
            view! {
                <Dialog id="del" open=false title="Xóa bộ?" role=DialogRole::AlertDialog
                    icon=IconName::DeleteOutline icon_tone=DialogIconTone::Danger on_dismiss=|_| {} />
            }
            .into_any()
        });
        let icon = html.find("vk-ui-dialog__icon").expect("icon tile");
        assert!(
            icon < html.find("vk-ui-dialog__title").expect("title")
                && html.contains("data-tone=\"danger\"")
                && html.contains("aria-labelledby=\"del-title\""),
            "a decorative tile above the title; the title still names the dialog: {html}"
        );
        let html = render(|| {
            let context = RwSignal::new("Bản nháp trên máy chủ đã đổi.".to_string());
            view! {
                <Dialog
                    id="leave"
                    open=false
                    title="Rời trang?"
                    context=context
                    on_dismiss=|_| {}
                    actions=|| view! { <crate::Button id="stay">"Ở lại"</crate::Button> }
                    secondary_actions=|| view! { <crate::Button id="discard" variant=crate::ButtonVariant::DangerText>"Rời"</crate::Button> }
                />
            }
            .into_any()
        });
        assert!(
            html.contains("aria-describedby=\"leave-context\"")
                && html.contains("id=\"leave-context\"")
                && html.contains("vk-ui-dialog__actions--secondary")
                && html.contains("vk-ui-button--danger-text"),
            "{html}"
        );
    }
}
