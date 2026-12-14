//! Adapters own API DTOs; Vink compositions own only view facts and intents.
pub mod adapters;
pub mod empty_state;
pub use vink_patterns as patterns;
pub mod search_dock;

use leptos::prelude::*;
use vink_ui::{Clock, LoadingSize, LoadingVariant, LoadingView, SkeletonShape, use_loading_gate};

/// A request-owned placeholder. Unmounting it immediately yields to the answer and cancels the gate.
#[component]
pub(crate) fn PendingRead(
    label: &'static str,
    #[prop(default = LoadingSize::Lg)] size: LoadingSize,
    #[prop(optional)] shape: Option<SkeletonShape>,
) -> impl IntoView {
    let gate = use_loading_gate(Signal::stored(true), Clock::Browser);
    view! {
        <span data-nosnippet="" class="vk-pending-read" role="status">
            <span class="vk-ui-visually-hidden">{label}</span>
            <Show when=move || gate.visible.get()>
                <LoadingView size variant=shape.map_or(LoadingVariant::Arc, LoadingVariant::Shimmer) />
            </Show>
            <Show when=move || gate.slow.get()>
                <span>"Vẫn đang tải…"</span>
            </Show>
        </span>
    }
}

/// Overlays the retained list; rows and their focus stay in normal flow.
#[component]
pub(crate) fn RefreshProgress(active: Signal<bool>) -> impl IntoView {
    let gate = use_loading_gate(active, Clock::Browser);
    view! {
        <Show when=move || gate.visible.get()>
            <div class="vk-refresh-progress">
                <LoadingView variant=LoadingVariant::Edge label="Đang làm mới" />
                <Show when=move || gate.slow.get()><span role="status">"Vẫn đang làm mới…"</span></Show>
            </div>
        </Show>
    }
}
