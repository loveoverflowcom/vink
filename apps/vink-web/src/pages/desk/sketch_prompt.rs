//! Public context for one new writing session, never part of the draft.
use leptos::prelude::*;

#[derive(Clone, PartialEq)]
pub(super) struct Prompt {
    pub(super) href: String,
    title: String,
    text: String,
}

pub(super) fn source_id(search: &str) -> Option<String> {
    vink_public_url::desk_sketch_id(search.strip_prefix('?').unwrap_or(search))
}

/// Snapshot the source on entry. The first save replaces /desk/new, but this
/// editor (including any composition in progress) stays mounted. A later visit
/// to a stored draft must neither request nor display a sketch.
pub(super) fn load(new: bool) -> Memo<Option<Prompt>> {
    let current = RwSignal::new(None);
    #[cfg(feature = "browser")]
    if new
        && let Some(id) = leptos_router::hooks::use_location()
            .search
            .with_untracked(|s| source_id(s))
    {
        // An optional read must not suspend the editor or its save controls.
        let flight = crate::read_events::ProjectionFlight::new();
        let refresh = move |force| {
            let Some(ticket) = flight.begin(force) else {
                return;
            };
            let id = id.clone();
            leptos::task::spawn_local(async move {
                let result = crate::api::sketches::detail(&id)
                    .await
                    .ok()
                    .filter(|d| !d.ending.text.trim().is_empty())
                    .map(|d| Prompt {
                        href: vink_public_url::sketch_href(&id, &d.link.slug),
                        title: d.link.title,
                        text: d.ending.text,
                    });
                if flight.finish(ticket) {
                    current.try_set(result);
                }
            });
        };
        refresh(false);
        crate::read_events::observe_projection(refresh);
    }
    #[cfg(not(feature = "browser"))]
    let _ = new;
    Memo::new(move |_| current.get())
}

pub(super) fn panel(prompt: Prompt) -> impl IntoView {
    view! {
        <details id="prompt" class="vk-writing-prompt" open>
            <summary class="vk-ui-type-label">"Đề bài"</summary>
            <p class="m-0 font-vk-reading whitespace-pre-wrap">{prompt.text}</p>
            <a href=prompt.href>{format!("Từ Nét “{}”", prompt.title)}</a>
        </details>
    }
}
