//! The one placeholder every list page shows while it has no rows yet (LIST-WAIT).
use leptos::prelude::*;
use vink_ui::{Clock, LoadingVariant, LoadingView, SkeletonShape, use_loading_gate};

/// How long after one waiting list leaves the next one still counts as the same wait.
#[cfg(feature = "browser")]
const HANDOFF_MS: u64 = 100;

/// The waiting rows painted last and when they left the document.
#[cfg(feature = "browser")]
struct Painted {
    rows: web_sys::Element,
    left: Option<u64>,
    watch: Option<web_sys::MutationObserver>,
    _seen: wasm_bindgen::closure::Closure<dyn Fn()>,
}

#[cfg(feature = "browser")]
thread_local! {
    static PAINTED: std::cell::RefCell<Option<Painted>> = const { std::cell::RefCell::new(None) };
}

#[cfg(feature = "browser")]
impl Painted {
    /// Watches the document rather than the component: a `Suspense` fallback outlives its time on
    /// screen, and a keyed parent removes its nodes before their cleanup runs.
    fn watch(rows: web_sys::Element, pending: Option<Memo<bool>>) {
        use wasm_bindgen::JsCast as _;
        let seen = wasm_bindgen::closure::Closure::<dyn Fn()>::new(move || {
            PAINTED.with_borrow_mut(|slot| {
                if let Some(last) = slot
                    && last.left.is_none()
                    && !last.rows.is_connected()
                {
                    last.stop();
                    // A settled owner ends the wait even if the next list opens immediately.
                    // A disposed keyed owner can still hand its painted rows to its successor.
                    if pending.is_some_and(|p| p.try_get_untracked() == Some(false)) {
                        *slot = None;
                    } else {
                        last.left = Some(Clock::Browser.now());
                    }
                }
            });
        });
        let watch = web_sys::MutationObserver::new(seen.as_ref().unchecked_ref()).ok();
        if let (Some(watch), Some(body)) = (&watch, document().body()) {
            let options = web_sys::MutationObserverInit::new();
            options.set_child_list(true);
            options.set_subtree(true);
            let _ = watch.observe_with_options(&body, &options);
        }
        let before = PAINTED.replace(Some(Self {
            rows,
            left: None,
            watch,
            _seen: seen,
        }));
        if let Some(before) = before {
            before.stop();
        }
    }

    fn stop(&self) {
        if let Some(watch) = &self.watch {
            watch.disconnect();
        }
    }

    /// Rows still on screen, or removed so recently that the observer has not reported it yet.
    fn just_now() -> bool {
        PAINTED.with_borrow(|last| {
            last.as_ref().is_some_and(|last| {
                last.left
                    .is_none_or(|at| Clock::Browser.now().saturating_sub(at) <= HANDOFF_MS)
            })
        })
    }
}

/// Keeps the rows on screen when one waiting list replaces another (session check → first read,
/// one tab → the next) instead of starting a second delay with an empty page.
fn continued_wait(
    rows: NodeRef<leptos::html::Div>,
    visible: Signal<bool>,
    pending: Option<Memo<bool>>,
) -> bool {
    #[cfg(feature = "browser")]
    {
        let continued = Painted::just_now();
        Effect::new(move |_| {
            if (visible.get() || continued)
                && let Some(rows) = rows.get()
                && rows.is_connected()
            {
                Painted::watch(rows.into(), pending);
            }
        });
        continued
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = (rows, visible, pending);
        false
    }
}

/// A list that has no content yet. Position, width, row count and timing live here so every list
/// page waits the same way; the space is reserved before the gate paints the rows.
#[component]
pub(crate) fn PendingList(
    #[prop(into)] label: TextProp,
    #[prop(optional, into)] slow_label: Option<TextProp>,
    shape: SkeletonShape,
    #[prop(optional)] rows: Option<u8>,
    /// The owner's condition for displaying this list, when it can distinguish completion from teardown.
    #[prop(optional)]
    pending: Option<Memo<bool>>,
) -> impl IntoView {
    let gate = use_loading_gate(Signal::stored(true), Clock::Browser);
    let painted = NodeRef::<leptos::html::Div>::new();
    let continued = continued_wait(painted, gate.visible, pending);
    let slow_label = slow_label.unwrap_or_else(|| "Vẫn đang tải…".into());
    let slow_label = Signal::derive(move || slow_label.get());
    view! {
        <div data-nosnippet="" class="vk-pending-list" role="status">
            <span class="vk-ui-visually-hidden">{move || label.get()}</span>
            <div node_ref=painted class="vk-pending-list__rows" data-shown=move || (continued || gate.visible.get()).to_string()>
                <LoadingView variant=LoadingVariant::Shimmer(shape) rows=rows.unwrap_or(shape.list_rows()) />
            </div>
            <Show when=move || gate.slow.get()>
                <span class="vk-pending-list__slow">{move || slow_label.get()}</span>
            </Show>
        </div>
    }
}
