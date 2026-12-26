//! UIS-03 loading primitives (`shared/states.md`) and the activity that gates their loops: arc,
//! shimmer, edge progress. Loops are CSS animations gated by `data-active` and the motion scope,
//! so no child runs its own timer. The region around them owns the delay and the announcement.

use leptos::prelude::*;

use crate::layout::Radius;
use crate::state::{IndicatorSize, Progress, SkeletonShape};

// Activity --------------------------------------------------------------------------------------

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

// Primitives ------------------------------------------------------------------------------------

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
    #[prop(optional)] radius: Option<Radius>,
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
    radius: Option<Radius>,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::IconName;
    use crate::state::{Content, Phase, RegionState};
    use crate::tests::render;
    use crate::{Button, ContentRegion};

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
}
