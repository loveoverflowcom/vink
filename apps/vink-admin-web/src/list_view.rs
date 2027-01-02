//! What every list of Vink Admin shows around its rows: waiting for the first page, and a next page
//! that did not come.

use leptos::prelude::*;

/// The list region has no rows yet and waits for its first read.
pub fn awaiting_rows(region: Signal<vink_ui::RegionState>) -> bool {
    region
        .get()
        .layout()
        .is_ok_and(|layout| layout.body == vink_ui::Body::Skeleton)
}

/// ContentRegion already announces loading, empty and failed panels. Only the row
/// count belongs to the summary. Audit uses PageState instead and keeps its own status.
pub fn has_list_rows(region: Signal<vink_ui::RegionState>) -> bool {
    region
        .get()
        .layout()
        .is_ok_and(|layout| layout.body == vink_ui::Body::Content)
}

/// When a list region may paint its waiting rows: the same delay and minimum as Product.
pub fn waiting_rows_visible(region: Signal<vink_ui::RegionState>) -> Signal<bool> {
    let waiting = Signal::derive(move || awaiting_rows(region));
    vink_ui::use_loading_gate(waiting, vink_ui::Clock::Browser).visible
}

/// The next page of a list did not come. It stands over “Tải thêm”, which asks again and keeps
/// the focus it had.
#[component]
pub fn MoreFailed(#[prop(into)] failed: Signal<bool>) -> impl IntoView {
    // The line pushes the button down; keep it on screen for a person who is still on it.
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        if failed.get() {
            request_animation_frame(|| {
                if let Some(button) = document().active_element()
                    && matches!(button.closest(".vk-admin-more"), Ok(Some(_)))
                {
                    let options = web_sys::ScrollIntoViewOptions::new();
                    options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                    button.scroll_into_view_with_scroll_into_view_options(&options);
                }
            });
        }
    });
    const MESSAGE: &str = "Chưa tải thêm được. Bấm “Tải thêm” để thử lại.";
    view! {
        // Always mounted: a status that arrives together with its text may not be read.
        <p class="vk-ui-visually-hidden" role="status">{move || failed.get().then_some(MESSAGE)}</p>
        <Show when=move || failed.get()>
            <vink_ui::InlineNotice
                tone=vink_ui::Tone::Error
                message=MESSAGE
                announce=vink_ui::Announce::Off
            />
        </Show>
    }
}
