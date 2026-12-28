//! The desk's body editor: a CodeMirror 6 view behind a thin wasm-bindgen bridge.
//!
//! The runtime lives in `apps/vink-web/editor` (TypeScript, built by `cargo xtask build` into
//! `/pkg/vink-editor.js`) and is fetched only when an editor mounts. CodeMirror owns the live body
//! text; [`BodySource::snapshot`] is the one way save and the leave
//! guard read it. Save state stays with [`crate::desk_state::EditorSession`]. One view lives per open draft:
//! reactive updates around it (status, notices, dialogs, theme, format) never remount it.

use leptos::html;
use leptos::prelude::*;
use serde::Deserialize;

#[cfg(feature = "browser")]
pub(crate) fn uses_command_key() -> bool {
    let platform = js_sys::Reflect::get(&js_sys::global(), &"navigator".into())
        .ok()
        .and_then(|navigator| js_sys::Reflect::get(&navigator, &"platform".into()).ok())
        .and_then(|value| value.as_string())
        .unwrap_or_default();
    platform.contains("Mac") || platform.contains("iPhone") || platform.contains("iPad")
}

/// The surface controls editing capabilities independently of the persisted body's representation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorPreset {
    Document,
    Comment,
}

impl EditorPreset {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Comment => "comment",
        }
    }
}

/// Ids of the visible label and hint that name and describe the text box.
pub const BODY_LABEL_ID: &str = "editor-body-label";
pub const BODY_HINT_ID: &str = "editor-body-hint";
pub const BODY_TITLE_ERROR_ID: &str = "editor-body-title-error";

/// Hint on an empty Markdown body (#1008): Markdown has no title field, so the first H1 names
/// the work. The editor runtime shows it as an aria-hidden overlay beside the contenteditable; it
/// never enters the source, the saved draft, the title or the text box value, and `MissingTitle`
/// still refuses submission without a real H1.
pub const MARKDOWN_BODY_PLACEHOLDER: &str = "# Tiêu đề bài viết";

pub const FORMAT_BIT_BOLD: u8 = 1;
pub const FORMAT_BIT_ITALIC: u8 = 2;
pub const FORMAT_BIT_HEADING: u8 = 4;
pub const FORMAT_BIT_LINK: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyState {
    Loading,
    Ready,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineItem {
    pub level: u8,
    pub title: String,
    pub from: usize,
    pub is_title: bool,
    pub root: bool,
    pub words: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutlineStatus {
    #[default]
    Ready,
    Partial,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineSnapshot {
    pub status: OutlineStatus,
    pub generation: u64,
    pub items: Vec<OutlineItem>,
    pub title: String,
    pub active_from: Option<usize>,
    pub words: usize,
    pub safe: bool,
    pub line_level: u8,
    pub title_position: bool,
}

/// An image the App linked to the opened draft, at its private address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPicture {
    pub asset: String,
    pub url: String,
    pub width: u32,
    pub height: u32,
}

impl StoredPicture {
    /// Never borrow a draft URL, even if its ID happens to be present in both manifests.
    #[cfg(feature = "browser")]
    pub fn submitted(
        work: &str,
        revision: &str,
        images: &[crate::contract::DraftImage],
    ) -> Vec<Self> {
        images
            .iter()
            .filter_map(|linked| {
                let image = linked.image.as_ref()?;
                Some(Self {
                    asset: linked.asset_id.clone(),
                    url: crate::api::draft_images::submitted_path(work, revision, &linked.asset_id),
                    width: image.width,
                    height: image.height,
                })
            })
            .collect()
    }

    /// The images of one opened draft that can be drawn. A surface outside the browser draws none,
    /// so a private address never reaches server-rendered HTML.
    pub fn linked(work: &str, images: &[crate::contract::DraftImage]) -> Vec<Self> {
        #[cfg(feature = "browser")]
        {
            images
                .iter()
                .filter_map(|linked| {
                    let image = linked.image.as_ref()?;
                    Some(Self {
                        asset: linked.asset_id.clone(),
                        url: crate::api::draft_images::content_path(work, &linked.asset_id),
                        width: image.width,
                        height: image.height,
                    })
                })
                .collect()
        }
        #[cfg(not(feature = "browser"))]
        {
            let _ = (work, images);
            Vec::new()
        }
    }
}

/// The body text of one open draft: the mounted view once ready, the loaded text before that.
#[derive(Clone, Copy)]
pub struct BodySource {
    loaded: StoredValue<String>,
    #[cfg(feature = "browser")]
    pictures: StoredValue<Vec<StoredPicture>>,
    #[cfg(feature = "browser")]
    view: StoredValue<Option<bridge::EditorHandle>, LocalStorage>,
    pub state: RwSignal<BodyState>,
    pub outline: RwSignal<OutlineSnapshot>,
    pub format_state: RwSignal<u8>,
}

impl BodySource {
    pub fn new(loaded: String, pictures: Vec<StoredPicture>) -> Self {
        #[cfg(not(feature = "browser"))]
        let _ = pictures;
        Self {
            loaded: StoredValue::new(loaded),
            #[cfg(feature = "browser")]
            pictures: StoredValue::new(pictures),
            #[cfg(feature = "browser")]
            view: StoredValue::new_local(None),
            state: RwSignal::new(BodyState::Loading),
            outline: RwSignal::new(OutlineSnapshot::default()),
            format_state: RwSignal::new(0),
        }
    }

    pub fn is_bold(&self) -> bool {
        (self.format_state.get() & FORMAT_BIT_BOLD) != 0
    }

    pub fn is_italic(&self) -> bool {
        (self.format_state.get() & FORMAT_BIT_ITALIC) != 0
    }

    pub fn is_heading(&self) -> bool {
        (self.format_state.get() & FORMAT_BIT_HEADING) != 0
    }

    pub fn is_link(&self) -> bool {
        (self.format_state.get() & FORMAT_BIT_LINK) != 0
    }

    /// The text being written right now. Before the view mounts nothing can have changed it.
    pub fn snapshot(&self) -> String {
        #[cfg(feature = "browser")]
        if let Some(text) = self
            .view
            .try_with_value(|view| view.as_ref().map(bridge::EditorHandle::text))
            .flatten()
        {
            return text;
        }
        self.loaded.try_get_value().unwrap_or_default()
    }

    pub fn focus(&self) {
        #[cfg(feature = "browser")]
        self.view.try_with_value(|view| {
            if let Some(view) = view {
                view.focus();
            }
        });
    }

    /// True while an input method composes text that is not committed yet.
    pub fn is_composing(&self) -> bool {
        #[cfg(feature = "browser")]
        {
            self.view
                .try_with_value(|view| {
                    view.as_ref()
                        .is_some_and(bridge::EditorHandle::is_composing)
                })
                .unwrap_or(false)
        }
        #[cfg(not(feature = "browser"))]
        {
            false
        }
    }

    /// Opens the system's file dialog. The chosen pictures go where the caret is now.
    pub fn choose_images(&self) {
        #[cfg(feature = "browser")]
        self.view.try_with_value(|view| {
            if let Some(view) = view {
                view.choose_images();
            }
        });
    }

    /// The bytes to upload for picture `id`, the same for every attempt.
    #[cfg(feature = "browser")]
    pub async fn prepare_image(&self, id: u32) -> bridge::Prepared {
        let work = self
            .view
            .try_with_value(|view| view.as_ref().map(|view| view.prepare_image(id)))
            .flatten();
        match work {
            Some(work) => bridge::Prepared::read(work).await,
            None => bridge::Prepared::Cancelled,
        }
    }

    #[cfg(feature = "browser")]
    pub fn report_image(&self, id: u32, state: &str) {
        self.view.try_with_value(|view| {
            if let Some(view) = view {
                view.report_image(id, state);
            }
        });
    }

    /// Writes the reference of a stored image where its picture stands.
    #[cfg(feature = "browser")]
    pub fn land_image(&self, id: u32, asset: &str) {
        self.view.try_with_value(|view| {
            if let Some(view) = view {
                view.land_image(id, asset);
            }
        });
    }

    /// Marks the references the App would not save.
    pub fn refuse_images(&self, assets: &[String]) {
        #[cfg(feature = "browser")]
        self.view.try_with_value(|view| {
            if let Some(view) = view {
                view.refuse_images(assets);
            }
        });
        #[cfg(not(feature = "browser"))]
        let _ = assets;
    }

    /// Shows the first picture that needs the author. False when there is none.
    pub fn reveal_image(&self) -> bool {
        #[cfg(feature = "browser")]
        {
            self.view
                .try_with_value(|view| view.as_ref().is_some_and(|v| v.reveal_image()))
                .unwrap_or(false)
        }
        #[cfg(not(feature = "browser"))]
        {
            false
        }
    }

    pub fn open_search(&self) {
        #[cfg(feature = "browser")]
        self.view.try_with_value(|view| {
            if let Some(view) = view {
                view.open_search();
            }
        });
    }

    pub fn apply_heading(&self, level: u8) -> bool {
        #[cfg(feature = "browser")]
        {
            self.view
                .try_with_value(|view| view.as_ref().is_some_and(|v| v.apply_heading(level)))
                .unwrap_or(false)
        }
        #[cfg(not(feature = "browser"))]
        {
            let _ = level;
            false
        }
    }

    pub fn apply_inline_format(&self, kind: &str) -> bool {
        #[cfg(feature = "browser")]
        {
            self.view
                .try_with_value(|view| view.as_ref().is_some_and(|v| v.apply_inline_format(kind)))
                .unwrap_or(false)
        }
        #[cfg(not(feature = "browser"))]
        {
            let _ = kind;
            false
        }
    }

    pub fn edit_outline(&self, generation: u64, action: &str, from: usize, value: &str) -> bool {
        #[cfg(feature = "browser")]
        return self
            .view
            .try_with_value(|view| {
                view.as_ref()
                    .is_some_and(|v| v.edit_outline(generation, action, from, value))
            })
            .unwrap_or(false);
        #[cfg(not(feature = "browser"))]
        {
            let _ = (generation, action, from, value);
            false
        }
    }

    pub fn jump_to_heading(&self, from: usize, generation: u64) -> bool {
        #[cfg(feature = "browser")]
        {
            self.view
                .try_with_value(|view| {
                    view.as_ref()
                        .is_some_and(|v| v.jump_to_heading(from, generation))
                })
                .unwrap_or(false)
        }
        #[cfg(not(feature = "browser"))]
        {
            let _ = (from, generation);
            false
        }
    }
}

/// Host element of the CodeMirror view. `on_change` runs after every document change and
/// `on_ready` once the view is mounted. With `on_image` the surface accepts pictures and tells what
/// happened to each (`start`, `retry`, `replace`, `stop`, `landed:<asset>`) and how many are not
/// text yet (`waiting`). A load that finishes after the owner is gone, or
/// after another draft replaced it, creates nothing.
#[component]
pub fn BodyEditor(
    source: BodySource,
    on_change: Callback<()>,
    on_ready: Callback<()>,
    on_image: Option<Callback<(u32, String)>>,
) -> impl IntoView {
    let host = NodeRef::<html::Div>::new();
    #[cfg(feature = "browser")]
    {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        let alive = Arc::new(AtomicBool::new(true));
        let cleanup_alive = alive.clone();
        on_cleanup(move || {
            cleanup_alive.store(false, Ordering::Relaxed);
            // Destroys the view before its callback closures are released.
            source.view.try_update_value(|view| *view = None);
        });
        Effect::new(move |_| {
            let Some(host) = host.get() else {
                return;
            };
            if source.view.with_value(Option::is_some) {
                return;
            }
            let alive = alive.clone();
            leptos::task::spawn_local(async move {
                let loaded = bridge::EditorHandle::load().await;
                if !alive.load(Ordering::Relaxed) || !host.is_connected() {
                    return;
                }
                let outline_signal = source.outline;
                let format_state_signal = source.format_state;
                let mounted = loaded.and_then(|()| {
                    bridge::EditorHandle::mount(
                        &host,
                        bridge::MountOptions {
                            preset: EditorPreset::Document,
                            text: &source.loaded.get_value(),
                            labelled_by: BODY_LABEL_ID,
                            described_by: &format!(
                                "{BODY_HINT_ID} {BODY_TITLE_ERROR_ID} submission-body-errors"
                            ),
                            read_only: false,
                            markdown_placeholder: Some(MARKDOWN_BODY_PLACEHOLDER),
                            on_change: Box::new(move || on_change.run(())),
                            // The desk form observes composition from body and tag inputs.
                            on_composition: None,
                            on_outline: Some(Box::new(move |json: String| {
                                if let Ok(snapshot) = serde_json::from_str::<OutlineSnapshot>(&json)
                                {
                                    outline_signal.try_set(snapshot);
                                }
                            })),
                            on_format_state: Some(Box::new(move |bits: u8| {
                                format_state_signal.try_set(bits);
                            })),
                            on_image: on_image.map(|run| -> Box<dyn FnMut(u32, String)> {
                                Box::new(move |id, event| run.run((id, event)))
                            }),
                            pictures: Some(&source.pictures.get_value()),
                        },
                    )
                });
                match mounted {
                    Ok(view) => {
                        source.view.set_value(Some(view));
                        source.state.set(BodyState::Ready);
                        // The loading host is display:none until Leptos applies data-state.
                        // Focus only a live editor and leave deliberate keyboard moves alone.
                        request_animation_frame(move || {
                            if alive.load(Ordering::Relaxed)
                                && host.is_connected()
                                && document()
                                    .active_element()
                                    .is_none_or(|el| el.tag_name() == "BODY")
                            {
                                on_ready.run(());
                            }
                        });
                    }
                    Err(error) => {
                        leptos::logging::warn!("Vink editor did not load: {error:?}");
                        source.state.set(BodyState::Failed);
                    }
                }
            });
        });
    }
    #[cfg(not(feature = "browser"))]
    let _ = (on_change, on_ready, on_image);
    view! {
        <div
            class="vk-editor-body"
            data-testid="editor-body"
            data-state=move || match source.state.get() {
                BodyState::Loading => "loading",
                BodyState::Ready => "ready",
                BodyState::Failed => "failed",
            }
            node_ref=host
        ></div>
    }
}

#[cfg(feature = "browser")]
pub mod bridge {
    use js_sys::{Object, Reflect};
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::prelude::*;
    use web_sys::HtmlElement;

    use super::EditorPreset;

    #[wasm_bindgen(module = "/editor/bridge.js")]
    extern "C" {
        #[wasm_bindgen(js_name = loadEditorModule)]
        fn load_editor_module() -> js_sys::Promise;
        #[wasm_bindgen(catch, js_name = createEditor)]
        fn create_editor(host: &HtmlElement, options: &JsValue) -> Result<JsValue, JsValue>;
        #[wasm_bindgen(js_name = destroyEditor)]
        fn destroy_editor(handle: &JsValue);
        #[wasm_bindgen(js_name = getText)]
        fn get_text(handle: &JsValue) -> String;
        #[wasm_bindgen(js_name = focusEditor)]
        fn focus_editor(handle: &JsValue);
        #[wasm_bindgen(js_name = isComposing)]
        fn is_composing(handle: &JsValue) -> bool;
        #[wasm_bindgen(js_name = chooseImages)]
        fn choose_images(handle: &JsValue) -> bool;
        #[wasm_bindgen(js_name = prepareImage)]
        fn prepare_image(handle: &JsValue, id: u32) -> js_sys::Promise;
        #[wasm_bindgen(js_name = reportImage)]
        fn report_image(handle: &JsValue, id: u32, state: &str);
        #[wasm_bindgen(js_name = landImage)]
        fn land_image(handle: &JsValue, id: u32, asset: &str);
        #[wasm_bindgen(js_name = refuseImages)]
        fn refuse_images(handle: &JsValue, assets: &js_sys::Array);
        #[wasm_bindgen(js_name = revealImage)]
        fn reveal_image(handle: &JsValue) -> bool;
        #[wasm_bindgen(js_name = openDocumentSearch)]
        fn open_document_search(handle: &JsValue);
        #[wasm_bindgen(js_name = applyHeading)]
        fn apply_heading(handle: &JsValue, level: u8) -> bool;
        #[wasm_bindgen(js_name = applyInlineFormat)]
        fn apply_inline_format(handle: &JsValue, kind: &str) -> bool;
        #[wasm_bindgen(js_name = applyNativeCommentFormat)]
        fn apply_native_comment_format(field: &web_sys::HtmlTextAreaElement, kind: &str) -> bool;
        #[wasm_bindgen(js_name = getCommentFormatState)]
        fn get_comment_format_state(handle: &JsValue) -> u8;
        #[wasm_bindgen(js_name = getNativeCommentFormatState)]
        fn get_native_comment_format_state(field: &web_sys::HtmlTextAreaElement) -> u8;
        #[wasm_bindgen(js_name = editOutline)]
        fn edit_outline(
            handle: &JsValue,
            generation: f64,
            action: &str,
            from: f64,
            value: &str,
        ) -> bool;
        #[wasm_bindgen(js_name = jumpToHeading)]
        fn jump_to_heading(handle: &JsValue, from: f64, generation: f64) -> bool;
    }

    pub struct MountOptions<'a> {
        pub preset: EditorPreset,
        pub text: &'a str,
        pub labelled_by: &'a str,
        pub described_by: &'a str,
        pub read_only: bool,
        /// Placeholder of an empty Markdown document body; comments pass `None`.
        pub markdown_placeholder: Option<&'a str>,
        pub on_change: Box<dyn FnMut()>,
        pub on_composition: Option<Box<dyn FnMut(bool)>>,
        pub on_outline: Option<Box<dyn FnMut(String)>>,
        pub on_format_state: Option<Box<dyn FnMut(u8)>>,
        /// Accepts pictures in a writable document surface; every other surface passes `None`.
        pub on_image: Option<Box<dyn FnMut(u32, String)>>,
        /// Images the App linked to the draft on this surface; `None` for a surface that is not one.
        pub pictures: Option<&'a [super::StoredPicture]>,
    }

    /// What the Editor prepared from one inserted file.
    pub enum Prepared {
        Ready {
            blob: web_sys::Blob,
            facts: PreparedFacts,
        },
        /// The state its card shows.
        Failed(String),
        Cancelled,
    }

    /// Type, length and digest of exactly these bytes.
    pub struct PreparedFacts {
        pub mime: String,
        pub bytes: u64,
        pub sha256: String,
    }

    impl Prepared {
        pub(super) async fn read(work: js_sys::Promise) -> Self {
            let Ok(value) = wasm_bindgen_futures::JsFuture::from(work).await else {
                return Self::Cancelled;
            };
            let field = |name: &str| Reflect::get(&value, &name.into()).unwrap_or(JsValue::NULL);
            let text = |name: &str| field(name).as_string().unwrap_or_default();
            match text("status").as_str() {
                "ready" => match field("blob").dyn_into() {
                    Ok(blob) => Self::Ready {
                        blob,
                        facts: PreparedFacts {
                            mime: text("mime"),
                            bytes: field("bytes").as_f64().unwrap_or_default() as u64,
                            sha256: text("sha256"),
                        },
                    },
                    Err(_) => Self::Cancelled,
                },
                "failed" => Self::Failed(text("code")),
                _ => Self::Cancelled,
            }
        }
    }

    /// A mounted view. Dropping it destroys the view, then releases the callbacks.
    pub struct EditorHandle {
        handle: JsValue,
        _on_change: Closure<dyn FnMut()>,
        _on_outline: Option<Closure<dyn FnMut(String)>>,
        _on_composition: Option<Closure<dyn FnMut(bool)>>,
        _on_format_state: Option<Closure<dyn FnMut(u8)>>,
        _on_image: Option<Closure<dyn FnMut(u32, String)>>,
    }

    impl EditorHandle {
        pub fn apply_native_format(field: &web_sys::HtmlTextAreaElement, kind: &str) -> bool {
            apply_native_comment_format(field, kind)
        }
        pub fn comment_format_state(&self) -> u8 {
            get_comment_format_state(&self.handle)
        }

        pub fn native_comment_format_state(field: &web_sys::HtmlTextAreaElement) -> u8 {
            get_native_comment_format_state(field)
        }

        pub async fn load() -> Result<(), JsValue> {
            wasm_bindgen_futures::JsFuture::from(load_editor_module()).await?;
            Ok(())
        }

        pub fn mount(host: &HtmlElement, config: MountOptions<'_>) -> Result<Self, JsValue> {
            let on_change = Closure::wrap(config.on_change);
            let on_composition = config.on_composition.map(Closure::wrap);
            let on_outline = config
                .on_outline
                .filter(|_| config.preset == EditorPreset::Document)
                .map(Closure::wrap);
            let on_format_state = config
                .on_format_state
                .filter(|_| config.preset == EditorPreset::Document)
                .map(Closure::wrap);
            let on_image = config
                .on_image
                .filter(|_| config.preset == EditorPreset::Document)
                .map(Closure::wrap);
            let options = Object::new();
            for (key, value) in [
                ("text", config.text),
                ("preset", config.preset.as_str()),
                ("format", "markdown"),
                ("labelledBy", config.labelled_by),
                ("describedBy", config.described_by),
            ] {
                Reflect::set(&options, &key.into(), &value.into())?;
            }
            Reflect::set(&options, &"readOnly".into(), &config.read_only.into())?;
            if let Some(hint) = config.markdown_placeholder {
                let placeholders = Object::new();
                Reflect::set(&placeholders, &"markdown".into(), &hint.into())?;
                Reflect::set(&options, &"placeholders".into(), &placeholders)?;
            }
            Reflect::set(&options, &"onChange".into(), on_change.as_ref())?;
            if let Some(callback) = &on_outline {
                Reflect::set(&options, &"onOutline".into(), callback.as_ref())?;
            }
            if let Some(callback) = &on_composition {
                Reflect::set(&options, &"onComposition".into(), callback.as_ref())?;
            }
            if let Some(callback) = &on_format_state {
                Reflect::set(&options, &"onFormatState".into(), callback.as_ref())?;
            }
            if let Some(callback) = &on_image {
                Reflect::set(&options, &"onImage".into(), callback.as_ref())?;
            }
            if let Some(linked) = config.pictures {
                let pictures = js_sys::Array::new();
                for picture in linked {
                    let entry = Object::new();
                    for (key, value) in [
                        ("asset", JsValue::from(picture.asset.as_str())),
                        ("url", JsValue::from(picture.url.as_str())),
                        ("width", JsValue::from(picture.width)),
                        ("height", JsValue::from(picture.height)),
                    ] {
                        Reflect::set(&entry, &key.into(), &value)?;
                    }
                    pictures.push(&entry);
                }
                Reflect::set(&options, &"pictures".into(), &pictures)?;
            }
            let handle = create_editor(host, &options)?;
            Ok(Self {
                handle,
                _on_change: on_change,
                _on_outline: on_outline,
                _on_composition: on_composition,
                _on_format_state: on_format_state,
                _on_image: on_image,
            })
        }

        pub fn text(&self) -> String {
            get_text(&self.handle)
        }

        pub fn focus(&self) {
            focus_editor(&self.handle);
        }

        pub fn is_composing(&self) -> bool {
            is_composing(&self.handle)
        }

        pub fn choose_images(&self) -> bool {
            choose_images(&self.handle)
        }

        pub fn prepare_image(&self, id: u32) -> js_sys::Promise {
            prepare_image(&self.handle, id)
        }

        pub fn report_image(&self, id: u32, state: &str) {
            report_image(&self.handle, id, state);
        }

        pub fn land_image(&self, id: u32, asset: &str) {
            land_image(&self.handle, id, asset);
        }

        pub fn refuse_images(&self, assets: &[String]) {
            let list: js_sys::Array = assets.iter().map(|id| JsValue::from(id.as_str())).collect();
            refuse_images(&self.handle, &list);
        }

        pub fn reveal_image(&self) -> bool {
            reveal_image(&self.handle)
        }

        pub fn open_search(&self) {
            open_document_search(&self.handle);
        }

        pub fn apply_heading(&self, level: u8) -> bool {
            apply_heading(&self.handle, level)
        }

        pub fn apply_inline_format(&self, kind: &str) -> bool {
            apply_inline_format(&self.handle, kind)
        }

        pub fn edit_outline(
            &self,
            generation: u64,
            action: &str,
            from: usize,
            value: &str,
        ) -> bool {
            edit_outline(&self.handle, generation as f64, action, from as f64, value)
        }

        pub fn jump_to_heading(&self, from: usize, generation: u64) -> bool {
            jump_to_heading(&self.handle, from as f64, generation as f64)
        }
    }

    impl Drop for EditorHandle {
        fn drop(&mut self) {
            destroy_editor(&self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_state_helpers_decode_independent_bits() {
        Owner::new().with(|| {
            let body = BodySource::new(String::new(), Vec::new());
            assert!(!body.is_bold() && !body.is_italic() && !body.is_heading() && !body.is_link());
            body.format_state.set(FORMAT_BIT_BOLD | FORMAT_BIT_LINK);
            assert!(body.is_bold());
            assert!(!body.is_italic());
            assert!(!body.is_heading());
            assert!(body.is_link());
        });
    }
}
