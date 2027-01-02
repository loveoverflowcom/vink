//! Adapters own API DTOs; Vink compositions own only view facts and intents.
pub mod adapters;
pub mod empty_state;
pub use vink_patterns as patterns;
pub mod search_dock;

mod pending_list;
pub(crate) use pending_list::PendingList;

use leptos::prelude::*;
use vink_ui::{Clock, LoadingSize, LoadingVariant, LoadingView, SkeletonShape, use_loading_gate};

/// A request-owned placeholder. Unmounting it immediately yields to the answer and cancels the gate.
#[component]
pub(crate) fn PendingRead(
    #[prop(into)] label: TextProp,
    #[prop(optional, into)] slow_label: Option<TextProp>,
    #[prop(optional, into)] lang: Option<Signal<&'static str>>,
    #[prop(default = LoadingSize::Lg)] size: LoadingSize,
    #[prop(optional)] shape: Option<SkeletonShape>,
) -> impl IntoView {
    let gate = use_loading_gate(Signal::stored(true), Clock::Browser);
    let slow_label = slow_label.unwrap_or_else(|| "Vẫn đang tải…".into());
    let slow_label = Signal::derive(move || slow_label.get());
    view! {
        <span data-nosnippet="" class="vk-pending-read" role="status" lang=move || lang.map(|lang| lang.get())>
            <span class="vk-ui-visually-hidden">{move || label.get()}</span>
            <Show when=move || gate.visible.get()>
                <LoadingView size variant=shape.map_or(LoadingVariant::Arc, LoadingVariant::Shimmer) />
            </Show>
            <Show when=move || gate.slow.get()>
                <span>{move || slow_label.get()}</span>
            </Show>
        </span>
    }
}

/// Render `text` with Vietnamese-aware folded query highlights without rewriting authored text.
pub(crate) fn highlighted_text(text: &str, query: &str) -> AnyView {
    crate::search::highlight_spans(text, query)
        .into_iter()
        .map(|(part, matched)| {
            if matched {
                view! { <mark class="vk-search-mark">{part}</mark> }.into_any()
            } else {
                part.into_any()
            }
        })
        .collect_view()
        .into_any()
}

/// Overlays the retained list; rows and their focus stay in normal flow.
#[component]
pub(crate) fn RefreshProgress(active: Signal<bool>) -> impl IntoView {
    let gate = use_loading_gate(active, Clock::Browser);
    view! {
        <Show when=move || gate.visible.get()>
            <div data-nosnippet="" class="vk-refresh-progress">
                <LoadingView variant=LoadingVariant::Edge label="Đang làm mới" />
                <Show when=move || gate.slow.get()><span role="status">"Vẫn đang làm mới…"</span></Show>
            </div>
        </Show>
    }
}
