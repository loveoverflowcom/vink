//! The side panel of the editor and its three shapes (#1435): a docked column, a rail or a sheet
//! over the page. It owns the layout, the resize and keyboard listeners and the author's
//! remembered choice. The page hands it what the tabs show; nothing here knows what a draft is.

use leptos::html;
use leptos::prelude::*;
use vink_ui::{Button, ButtonVariant, IconName, PlainTooltip, TabItem, Tabs};

use super::controls::{EditorIcon, focus_element_by_id, render_editor_icon};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EditorPanelTab {
    Options,
    Outline,
}

impl EditorPanelTab {
    #[cfg(feature = "browser")]
    const fn as_str(self) -> &'static str {
        match self {
            Self::Options => "options",
            Self::Outline => "outline",
        }
    }

    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    fn parse(value: &str) -> Self {
        match value {
            "outline" => Self::Outline,
            _ => Self::Options,
        }
    }

    /// The tab itself, where the focus goes when its content opens.
    const fn id(self) -> &'static str {
        match self {
            Self::Options => "editor-tab-options",
            Self::Outline => "editor-tab-outline",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorViewport {
    Desktop,
    Tablet,
    Mobile,
}

impl EditorViewport {
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    fn from_width(width: f64) -> Self {
        if width >= 1024.0 {
            Self::Desktop
        } else if width >= 768.0 {
            Self::Tablet
        } else {
            Self::Mobile
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Tablet => "tablet",
            Self::Mobile => "mobile",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EditorLayoutState {
    panel_expanded: bool,
    panel_tab: EditorPanelTab,
    writing_focus: bool,
}

impl EditorLayoutState {
    fn desktop_default() -> Self {
        Self {
            panel_expanded: true,
            panel_tab: EditorPanelTab::Options,
            writing_focus: false,
        }
    }

    fn toggle_focus(&mut self) {
        self.writing_focus = !self.writing_focus;
    }

    fn toggle_panel(&mut self) {
        if self.writing_focus {
            self.writing_focus = false;
            self.panel_expanded = true;
        } else {
            self.panel_expanded = !self.panel_expanded;
        }
    }

    fn open_tab(&mut self, tab: EditorPanelTab) {
        self.writing_focus = false;
        self.panel_tab = tab;
        self.panel_expanded = true;
    }

    /// The panel is on the page, whatever its tab.
    const fn is_shown(self) -> bool {
        self.panel_expanded && !self.writing_focus
    }

    const fn effective_panel_state(self, viewport: EditorViewport) -> &'static str {
        if self.writing_focus {
            "hidden"
        } else if self.panel_expanded {
            "expanded"
        } else if matches!(viewport, EditorViewport::Mobile) {
            "hidden"
        } else {
            "rail"
        }
    }

    /// The control that folds the panel, or the one that brings it back.
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    const fn toggle_control(self, viewport: EditorViewport) -> &'static str {
        if self.panel_expanded {
            "work-options-toggle"
        } else if matches!(viewport, EditorViewport::Mobile) {
            "editor-mobile-panel-toggle"
        } else {
            "editor-rail-expand"
        }
    }

    /// Where the options are reached from while their tab is not on the page.
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    fn options_control(self, viewport: EditorViewport) -> Option<&'static str> {
        if self.panel_expanded && self.panel_tab == EditorPanelTab::Options {
            None
        } else if viewport == EditorViewport::Mobile {
            Some("editor-mobile-panel-toggle")
        } else {
            Some("editor-rail-options")
        }
    }
}

/// A sheet never opens by itself. A docked panel is open unless this page, or else this account,
/// folded it.
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
fn opens_expanded(viewport: EditorViewport, session: Option<bool>, account: bool) -> bool {
    viewport == EditorViewport::Desktop && !session.unwrap_or(account)
}

/// The layout of one open editor. Copy: the page, its shortcuts and the panel share its signals.
#[derive(Clone, Copy)]
pub(super) struct EditorPanel {
    layout: RwSignal<EditorLayoutState>,
    viewport: RwSignal<EditorViewport>,
    /// Under 760 px the menu of the work is a sheet as well.
    pub compact: RwSignal<bool>,
    drawer: NodeRef<html::Dialog>,
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    author: crate::account::Session,
    pub writing_focus: Signal<bool>,
    pub expanded: Signal<bool>,
}

impl EditorPanel {
    pub(super) fn new() -> Self {
        let layout = RwSignal::new(EditorLayoutState::desktop_default());
        let panel = Self {
            layout,
            viewport: RwSignal::new(EditorViewport::Desktop),
            compact: RwSignal::new(false),
            drawer: NodeRef::new(),
            author: crate::account::Session::current(),
            writing_focus: Signal::derive(move || layout.with(|l| l.writing_focus)),
            expanded: Signal::derive(move || layout.with(|l| l.panel_expanded)),
        };
        #[cfg(feature = "browser")]
        {
            panel.follow_layout();
            panel.follow_window();
        }
        panel
    }

    // What the page shows.

    fn docked(self) -> bool {
        self.viewport.get() == EditorViewport::Desktop
    }

    fn is_docked(self) -> bool {
        self.viewport.get_untracked() == EditorViewport::Desktop
    }

    /// Tokens for the styles and the browser checks.
    pub(super) fn state(self) -> &'static str {
        self.layout
            .with(|l| l.effective_panel_state(self.viewport.get()))
    }

    pub(super) fn viewport(self) -> &'static str {
        self.viewport.get().as_str()
    }

    pub(super) fn shows_options(self) -> bool {
        self.layout
            .with(|l| l.is_shown() && l.panel_tab == EditorPanelTab::Options)
    }

    /// The panel covers the page now.
    pub(super) fn is_sheet_open(self) -> bool {
        !self.is_docked() && self.layout.with_untracked(|l| l.is_shown())
    }

    /// See [`EditorLayoutState::options_control`].
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    pub(super) fn options_control(self) -> Option<&'static str> {
        self.layout
            .get_untracked()
            .options_control(self.viewport.get_untracked())
    }

    // What the author asks for.

    pub(super) fn toggle(self) {
        self.layout.update(EditorLayoutState::toggle_panel);
    }

    pub(super) fn toggle_focus(self) {
        self.layout.update(EditorLayoutState::toggle_focus);
    }

    /// Ctrl/⌘ + \ keeps the focus where it is, unless it was in the panel that folds.
    pub(super) fn toggle_by_key(self) {
        #[cfg(feature = "browser")]
        let in_panel = focus_is_in("#work-options");
        self.toggle();
        #[cfg(feature = "browser")]
        if in_panel {
            self.focus_toggle_control();
        }
        self.remember();
    }

    /// Options on the page for a problem they explain. Not the author's own choice of panel.
    #[cfg(feature = "browser")]
    pub(super) fn open_options(self) {
        self.layout.update(|l| l.open_tab(EditorPanelTab::Options));
    }

    pub(super) fn close(self) {
        self.layout.update(|l| l.panel_expanded = false);
        self.focus_toggle_control();
    }

    /// A sheet leaves so the paper under it can be seen; a docked panel stays.
    pub(super) fn uncover_paper(self) {
        if self.is_docked() {
            return;
        }
        #[cfg(feature = "browser")]
        if let Some(panel) = self.drawer.get_untracked() {
            panel.close();
        }
        self.layout.update(|l| l.panel_expanded = false);
    }

    fn select(self, tab: EditorPanelTab) {
        self.layout.update(|l| l.panel_tab = tab);
        self.remember();
    }

    /// From the rail. A sheet takes the focus when it opens; a docked column is given it.
    fn open_from_rail(self, tab: EditorPanelTab, focus: &'static str) {
        self.layout.update(|l| l.open_tab(tab));
        self.remember();
        if self.is_docked() {
            request_animation_frame(move || focus_element_by_id(focus));
        }
    }

    fn collapse(self) {
        self.close();
        self.remember();
    }

    fn focus_toggle_control(self) {
        #[cfg(feature = "browser")]
        {
            let control = self
                .layout
                .get_untracked()
                .toggle_control(self.viewport.get_untracked());
            request_animation_frame(move || focus_element_by_id(control));
        }
    }

    /// Only a docked panel has a folded state to come back to.
    fn remember(self) {
        #[cfg(feature = "browser")]
        {
            use crate::appearance::editor_options;
            let principal = self.author.appearance_principal.get_untracked();
            let (collapsed, tab) = self
                .layout
                .with_untracked(|l| (!l.panel_expanded, l.panel_tab));
            if self.is_docked() {
                editor_options::remember_session_collapsed(principal.as_deref(), collapsed);
                if let Some(principal) = &principal {
                    editor_options::remember(principal, collapsed);
                }
            }
            editor_options::remember_session_tab(principal.as_deref(), tab.as_str());
        }
    }
}

#[cfg(feature = "browser")]
impl EditorPanel {
    /// Opens and closes the real dialog, and keeps a sheet above the on-screen keyboard.
    fn follow_layout(self) {
        Effect::new(move |_| {
            let Some(panel) = self.drawer.get() else {
                return;
            };
            let visible = self.layout.with(|l| l.is_shown());
            let modal = !self.docked();
            if panel.open() && (!visible || panel.matches(":modal").unwrap_or(false) != modal) {
                panel.close();
            }
            if visible && !panel.open() {
                if modal {
                    let _ = panel.show_modal();
                    focus_element_by_id(self.layout.with_untracked(|l| l.panel_tab).id());
                } else {
                    // Docked content must never take focus from a newly mounted editor.
                    panel.set_open(true);
                }
            }
        });
        // On a phone the options are a sheet. Keep it, and the field being typed in, above the
        // on-screen keyboard (#1435).
        keep_sheet_above_keyboard(
            self.drawer,
            Signal::derive(move || !self.docked() && self.layout.with(|l| l.is_shown())),
        );
    }

    /// Restores the remembered choice for the account, and again when the width changes its shape.
    fn follow_window(self) {
        use crate::appearance::editor_options;
        let opens = |viewport, principal: Option<&str>| {
            opens_expanded(
                viewport,
                editor_options::session_collapsed(principal),
                principal.is_some_and(editor_options::collapsed),
            )
        };
        Effect::new(move |_| {
            let principal = self.author.appearance_principal.get();
            let width = window_width();
            let viewport = EditorViewport::from_width(width);
            self.viewport.set(viewport);
            self.compact.set(width < 760.0);
            let tab = editor_options::session_tab(principal.as_deref())
                .map(EditorPanelTab::parse)
                .unwrap_or(EditorPanelTab::Options);
            let expanded = opens(viewport, principal.as_deref());
            self.layout.update(|l| {
                l.panel_tab = tab;
                l.panel_expanded = expanded;
            });
        });
        let resized = window_event_listener(leptos::ev::resize, move |_| {
            let width = window_width();
            let compact = width < 760.0;
            if self.compact.get_untracked() != compact {
                self.compact.set(compact);
            }
            let viewport = EditorViewport::from_width(width);
            if viewport == self.viewport.get_untracked() {
                return;
            }
            let restore = focus_is_in("#work-options, #editor-mobile-panel-toggle");
            self.viewport.set(viewport);
            let principal = self.author.appearance_principal.get_untracked();
            let expanded = opens(viewport, principal.as_deref());
            self.layout.update(|l| l.panel_expanded = expanded);
            if restore {
                self.focus_toggle_control();
            }
        });
        on_cleanup(move || resized.remove());
    }
}

#[cfg(feature = "browser")]
fn window_width() -> f64 {
    window()
        .inner_width()
        .ok()
        .and_then(|width| width.as_f64())
        .unwrap_or(1280.0)
}

#[cfg(feature = "browser")]
fn focus_is_in(selector: &str) -> bool {
    document()
        .active_element()
        .is_some_and(|active| active.closest(selector).ok().flatten().is_some())
}

/// The rail and the panel. `options` and `outline` stay mounted while their tab is hidden.
#[component]
pub(super) fn SidePanel(
    panel: EditorPanel,
    #[prop(into)] is_mac: Signal<bool>,
    options: AnyView,
    outline: AnyView,
) -> impl IntoView {
    let tab = Signal::derive(move || panel.layout.with(|l| l.panel_tab));
    view! {
        <aside
            id="work-options"
            class="vk-editor-panel"
            data-panel-state=move || panel.state()
            data-viewport=move || panel.viewport()
            aria-label="Tùy chọn và mục lục bài viết"
        >
            <div
                class="vk-editor-rail"
                hidden=move || panel.state() != "rail"
            >
                <PlainTooltip id="rail-expand-tooltip" text=Signal::derive(move || format!("Hiện bảng bên ({}+\\)", if is_mac.get() { "⌘" } else { "Ctrl" }))>
                    <Button
                        id="editor-rail-expand"
                        variant=ButtonVariant::Tonal
                        expanded=Signal::stored(false)
                        controls="editor-panel-content".to_owned()
                        described_by="rail-expand-tooltip"
                        accessible_label=Signal::stored("Mở rộng bảng".to_owned())
                        on_press=move |_| panel.open_from_rail(
                            panel.layout.with_untracked(|l| l.panel_tab),
                            "work-options-toggle",
                        )
                    >
                        {render_editor_icon(EditorIcon::PanelRight)}
                    </Button>
                </PlainTooltip>
                <PlainTooltip id="rail-options-tooltip" text=Signal::stored("Xem thông tin bài viết và tùy chọn xuất bản".to_owned())>
                    <Button
                        id="editor-rail-options"
                        variant=ButtonVariant::Tonal
                        described_by="rail-options-tooltip"
                        accessible_label=Signal::stored("Mở tùy chọn bài viết".to_owned())
                        on_press=move |_| panel.open_from_rail(EditorPanelTab::Options, EditorPanelTab::Options.id())
                    >
                        {render_editor_icon(EditorIcon::Sliders)}
                    </Button>
                </PlainTooltip>
                <PlainTooltip id="rail-outline-tooltip" text=Signal::stored("Xem các tiêu đề trong bài".to_owned())>
                    <Button
                        id="editor-rail-outline"
                        variant=ButtonVariant::Tonal
                        described_by="rail-outline-tooltip"
                        accessible_label=Signal::stored("Mở mục lục bài viết".to_owned())
                        on_press=move |_| panel.open_from_rail(EditorPanelTab::Outline, EditorPanelTab::Outline.id())
                    >
                        {render_editor_icon(EditorIcon::OutlineList)}
                    </Button>
                </PlainTooltip>
            </div>
            <dialog
                node_ref=panel.drawer
                id="editor-panel-content"
                class="vk-editor-panel__drawer"
                aria-label="Tùy chọn và mục lục bài viết"
                role=move || panel.docked().then_some("group")
                on:cancel=move |ev: leptos::ev::Event| {
                    ev.prevent_default();
                    panel.close();
                }
                on:click=move |ev: leptos::ev::MouseEvent| {
                    #[cfg(feature = "browser")]
                    if let Some(drawer) = panel.drawer.get_untracked()
                        && !panel.is_docked()
                        && ev.target().as_ref() == Some(drawer.as_ref())
                    {
                        let r = drawer.get_bounding_client_rect();
                        let (x, y) = (f64::from(ev.client_x()), f64::from(ev.client_y()));
                        if x < r.left() || x >= r.right() || y < r.top() || y >= r.bottom() {
                            panel.close();
                        }
                    }
                    #[cfg(not(feature = "browser"))]
                    let _ = ev;
                }
            >
                <div class="vk-editor-panel__header">
                    <Tabs
                        class="vk-editor-tabs"
                        label="Mục bảng bài viết"
                        items=vec![
                            TabItem::new(EditorPanelTab::Options, EditorPanelTab::Options.id(), "editor-panel-options", "Tùy chọn"),
                            TabItem::new(EditorPanelTab::Outline, EditorPanelTab::Outline.id(), "editor-panel-outline", "Mục lục"),
                        ]
                        selected=tab
                        on_select=move |tab| panel.select(tab)
                    />
                    <PlainTooltip id="panel-collapse-tooltip" text=Signal::derive(move || if panel.docked() {
                        format!("Ẩn bảng bên ({}+\\)", if is_mac.get() { "⌘" } else { "Ctrl" })
                    } else {
                        "Đóng bảng".to_owned()
                    })>
                        <Button
                            id="work-options-toggle"
                            variant=ButtonVariant::Tonal
                            expanded=panel.expanded
                            controls="editor-panel-content".to_owned()
                            described_by="panel-collapse-tooltip"
                            accessible_label=Signal::derive(move || if panel.docked() { "Ẩn bảng bên" } else { "Đóng bảng" }.to_owned())
                            on_press=move |_| panel.collapse()
                        >
                            // A docked panel folds; a sheet over the page closes.
                            {move || if panel.docked() {
                                render_editor_icon(EditorIcon::PanelRight)
                            } else {
                                view! { <vink_ui::Icon name=IconName::Close /> }.into_any()
                            }}
                        </Button>
                    </PlainTooltip>
                </div>
                <div class="vk-editor-panel__body">
                    <div
                        id="editor-panel-options"
                        class="vk-work-options__body gap-vk-6 min-w-0"
                        role="tabpanel"
                        aria-labelledby="editor-tab-options"
                        hidden=move || tab.get() != EditorPanelTab::Options
                    >
                        {options}
                    </div>
                    <div
                        id="editor-panel-outline"
                        class="vk-editor-outline"
                        role="tabpanel"
                        aria-labelledby="editor-tab-outline"
                        hidden=move || tab.get() != EditorPanelTab::Outline
                    >
                        {outline}
                    </div>
                </div>
            </dialog>
        </aside>
    }
}

/// The keyboard shrinks the visual viewport only, so a sheet fixed to the layout viewport would
/// stay behind it. Publishes the visible box as `--vk-sheet-height` and `--vk-sheet-bottom`, and
/// brings the focused field, with room for what opens under it, into that box.
#[cfg(feature = "browser")]
fn keep_sheet_above_keyboard(sheet: NodeRef<html::Dialog>, open: Signal<bool>) {
    use wasm_bindgen::{JsCast, closure::Closure};
    Effect::new(move |_| {
        if !open.get() {
            return;
        }
        let (Some(sheet), Some(viewport)) = (sheet.get(), window().visual_viewport()) else {
            return;
        };
        let sync = {
            let (sheet, viewport) = (sheet.clone(), viewport.clone());
            move || {
                let layout = window()
                    .inner_height()
                    .ok()
                    .and_then(|height| height.as_f64())
                    .unwrap_or_default();
                let covered = (layout - viewport.offset_top() - viewport.height()).max(0.0);
                let style = web_sys::HtmlElement::style(&sheet);
                let _ =
                    style.set_property("--vk-sheet-height", &format!("{}px", viewport.height()));
                let _ = style.set_property("--vk-sheet-bottom", &format!("{covered}px"));
                if covered > 0.0
                    && let Some(field) = document().active_element().and_then(|active| {
                        active
                            .closest(".vk-tag-combobox, .vk-editor-outline__footer")
                            .ok()
                            .flatten()
                    })
                    && sheet.contains(Some(&field))
                {
                    field.scroll_into_view_with_bool(true);
                }
            }
        };
        sync();
        let listener = Closure::<dyn FnMut()>::new(sync);
        for event in ["resize", "scroll"] {
            let _ =
                viewport.add_event_listener_with_callback(event, listener.as_ref().unchecked_ref());
        }
        let held = send_wrapper::SendWrapper::new((viewport, listener));
        on_cleanup(move || {
            let (viewport, listener) = held.take();
            for event in ["resize", "scroll"] {
                let _ = viewport
                    .remove_event_listener_with_callback(event, listener.as_ref().unchecked_ref());
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_layout_state_preserves_panel_state_across_focus_mode() {
        let mut state = EditorLayoutState::desktop_default();
        assert_eq!(
            state.effective_panel_state(EditorViewport::Desktop),
            "expanded"
        );

        // Collapse to rail, enter focus, exit focus -> rail is restored.
        state.toggle_panel();
        assert!(!state.panel_expanded);
        assert_eq!(state.effective_panel_state(EditorViewport::Desktop), "rail");

        state.toggle_focus();
        assert!(state.writing_focus);
        assert_eq!(
            state.effective_panel_state(EditorViewport::Desktop),
            "hidden"
        );

        state.toggle_focus();
        assert!(!state.writing_focus);
        assert!(!state.panel_expanded);
        assert_eq!(state.effective_panel_state(EditorViewport::Desktop), "rail");

        // Open Outline tab directly from rail.
        state.open_tab(EditorPanelTab::Outline);
        assert!(state.panel_expanded);
        assert_eq!(state.panel_tab, EditorPanelTab::Outline);
        assert_eq!(
            state.effective_panel_state(EditorViewport::Desktop),
            "expanded"
        );

        // Mobile hides rail when collapsed.
        state.toggle_panel();
        assert_eq!(
            state.effective_panel_state(EditorViewport::Mobile),
            "hidden"
        );
        assert_eq!(state.effective_panel_state(EditorViewport::Tablet), "rail");

        assert_eq!(EditorPanelTab::parse("outline"), EditorPanelTab::Outline);
        assert_eq!(EditorPanelTab::parse("other"), EditorPanelTab::Options);
        assert_eq!(EditorViewport::from_width(1280.0), EditorViewport::Desktop);
        assert_eq!(EditorViewport::from_width(800.0), EditorViewport::Tablet);
        assert_eq!(EditorViewport::from_width(480.0), EditorViewport::Mobile);
    }

    #[test]
    fn a_sheet_never_opens_by_itself_and_this_page_outranks_the_account() {
        use EditorViewport::{Desktop, Mobile, Tablet};
        for narrow in [Tablet, Mobile] {
            for session in [None, Some(false), Some(true)] {
                assert!(!opens_expanded(narrow, session, false));
            }
        }
        assert!(opens_expanded(Desktop, None, false), "first visit");
        assert!(
            !opens_expanded(Desktop, None, true),
            "folded on another visit"
        );
        assert!(
            opens_expanded(Desktop, Some(false), true),
            "opened again here"
        );
        assert!(!opens_expanded(Desktop, Some(true), false), "folded here");
    }

    #[test]
    fn the_focus_goes_to_a_control_that_is_on_the_page() {
        use EditorViewport::{Desktop, Mobile, Tablet};
        let mut layout = EditorLayoutState::desktop_default();
        assert_eq!(layout.toggle_control(Desktop), "work-options-toggle");
        assert_eq!(layout.options_control(Desktop), None);
        layout.panel_tab = EditorPanelTab::Outline;
        assert_eq!(layout.options_control(Desktop), Some("editor-rail-options"));
        layout.toggle_panel();
        for (viewport, toggle, options) in [
            (Desktop, "editor-rail-expand", "editor-rail-options"),
            (Tablet, "editor-rail-expand", "editor-rail-options"),
            (
                Mobile,
                "editor-mobile-panel-toggle",
                "editor-mobile-panel-toggle",
            ),
        ] {
            assert_eq!(layout.toggle_control(viewport), toggle);
            assert_eq!(layout.options_control(viewport), Some(options));
            let rail = layout.effective_panel_state(viewport) == "rail";
            assert_eq!(
                rail,
                viewport != Mobile,
                "the rail holds the control it names"
            );
        }
    }
}
