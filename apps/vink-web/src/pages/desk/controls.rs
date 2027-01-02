//! Small pieces the controls of Bàn viết share: drawn icons, the disabled state and focus by ID.

use leptos::prelude::*;
use vink_ui::ActionState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EditorIcon {
    FocusExpand,
    FocusCollapse,
    Link,
    Image,
    PanelRight,
    Sliders,
    OutlineList,
    CloudCheck,
    Cloud,
    CloudAlert,
    Tag,
    Keyboard,
}

pub(super) fn render_editor_icon(icon: EditorIcon) -> AnyView {
    let paths: &[&str] = match icon {
        EditorIcon::FocusExpand => &["M15 3h6v6", "M9 21H3v-6", "m21 3-7 7", "m3 21 7-7"],
        EditorIcon::FocusCollapse => &["M4 14h6v6", "M20 10h-6V4", "m14 10 7-7", "m3 21 7-7"],
        EditorIcon::Link => &[
            "M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71",
            "M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71",
        ],
        EditorIcon::Image => &[
            "M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
            "M11 9a2 2 0 1 1-4 0 2 2 0 0 1 4 0z",
            "m21 15-3.1-3.1a2 2 0 0 0-2.8 0L6 21",
        ],
        EditorIcon::PanelRight => &[
            "M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
            "M15 3v18",
        ],
        EditorIcon::Sliders => &[
            "M21 4h-7",
            "M10 4H3",
            "M21 12h-9",
            "M8 12H3",
            "M21 20h-5",
            "M12 20H3",
            "M14 2v4",
            "M8 10v4",
            "M16 18v4",
        ],
        EditorIcon::OutlineList => &[
            "M8 6h13",
            "M8 12h13",
            "M8 18h13",
            "M3 6h.01",
            "M3 12h.01",
            "M3 18h.01",
        ],
        EditorIcon::CloudCheck => &[
            "M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242",
            "m9 17 2 2 4-4",
        ],
        EditorIcon::Cloud => &["M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"],
        EditorIcon::CloudAlert => &[
            "M12 12v4",
            "M12 20h.01",
            "M17 18h.5a1 1 0 0 0 0-9h-1.79A7 7 0 1 0 7 17.708",
        ],
        EditorIcon::Tag => &[
            "M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z",
            "M7.5 7.5h.01",
        ],
        EditorIcon::Keyboard => &[
            "M10 8h.01",
            "M12 12h.01",
            "M14 8h.01",
            "M16 12h.01",
            "M18 8h.01",
            "M6 8h.01",
            "M7 16h10",
            "M8 12h.01",
            "M2 6h20v12H2z",
        ],
    };
    view! {
        <svg
            class="vk-editor-glyph"
            width="20"
            height="20"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="1.9"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
            focusable="false"
        >
            {paths.iter().map(|d| view! { <path d=*d /> }).collect_view()}
        </svg>
    }
    .into_any()
}

/// The primitive uses aria-disabled and retains focus; the application still guards effects.
pub(super) fn blocked(disabled: bool) -> ActionState {
    if disabled {
        ActionState::Disabled { reason: None }
    } else {
        ActionState::Enabled
    }
}

pub(super) fn focus_element_by_id(id: &str) {
    #[cfg(feature = "browser")]
    crate::shell::focus_without_scroll(document().get_element_by_id(id));
    #[cfg(not(feature = "browser"))]
    let _ = id;
}
