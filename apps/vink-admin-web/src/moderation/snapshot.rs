//! Staff-only controls around the same closed Markdown rendering as Product.
//! URLs are derived from this case/appeal and its authorized manifest, never the manuscript.
use crate::api::{AppealDocument, ReviewImage};
use leptos::prelude::*;
use vink_patterns::markdown::{Markdown, StoredPicture};
use vink_ui::{ActionState, Button, ButtonVariant, Dialog, DialogKind, DismissReason};

pub(super) const HOLD: &str = "Chưa hỗ trợ đảo quyết định cho bản có ảnh.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Load {
    Waiting,
    Loaded,
    Failed,
}

#[derive(Clone, Copy)]
pub(super) struct Review {
    pictures: StoredValue<Vec<(StoredPicture, String)>>,
    complete_manifest: StoredValue<bool>,
    states: RwSignal<Vec<Load>>,
    source: RwSignal<bool>,
    viewer: RwSignal<Option<usize>>,
}

impl Review {
    pub(super) fn new() -> Self {
        Self {
            pictures: StoredValue::new(Vec::new()),
            complete_manifest: StoredValue::new(false),
            states: RwSignal::new(Vec::new()),
            source: RwSignal::new(false),
            viewer: RwSignal::new(None),
        }
    }

    fn picture(self, index: usize) -> (StoredPicture, String) {
        self.pictures.with_value(|all| all[index].clone())
    }

    fn set(self, index: usize, load: Load) {
        self.states.try_update(|states| states[index] = load);
    }

    fn step(self, delta: isize) {
        self.viewer.update(|current| {
            if let Some(index) = *current
                && let Some(next) = index.checked_add_signed(delta)
                && self.pictures.with_value(|all| next < all.len())
            {
                *current = Some(next);
            }
        });
    }

    pub(super) fn ready(self) -> bool {
        self.complete_manifest.get_value()
            && self
                .states
                .with(|all| !all.is_empty() && all.iter().all(|state| *state == Load::Loaded))
    }

    pub(super) fn readiness(self, hold: bool) -> impl IntoView {
        view! {
            <div id="image-readiness" class="vk-admin-summary">
                <p role="status">{move || self.states.with(|all| {
                    let count = all.iter().filter(|&&status| status == Load::Loaded).count();
                    format!("Đã tải {count}/{} ảnh", all.len())
                })}</p>
                {move || self.states.with(|all| all.iter().position(|s| *s != Load::Loaded)).map(|index| view! {
                    <p>"Cần tải đủ ảnh trước khi công khai."</p>
                    <Button variant=ButtonVariant::Text on_press=move |_| {
                        self.source.set(false);
                        #[cfg(target_arch="wasm32")]
                        request_animation_frame(move || {
                            use wasm_bindgen::JsCast;
                            if let Some(el) = document().get_element_by_id(&format!("review-image-{index}"))
                                .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok()) {
                                let _ = el.focus();
                                el.scroll_into_view();
                            }
                        });
                    }>{format!("Đến ảnh {}",index+1)}</Button>
                })}
                {hold.then(|| view! { <p>{HOLD}</p> })}
            </div>
        }
    }

    pub(super) fn render(
        self,
        doc: AppealDocument,
        title: &str,
        path: String,
        images: &[ReviewImage],
    ) -> AnyView {
        if images.is_empty() || doc.format != "markdown" {
            return view! {
                <p class="vk-admin-summary">{format!("Định dạng: {}", doc.format)}</p>
                <div class="vk-admin-poem">{doc.source}</div>
            }
            .into_any();
        }
        let pictures = images
            .iter()
            .map(|link| StoredPicture {
                asset: link.asset_id.clone(),
                url: format!(
                    "/api/v1/staff/moderation/{path}/images/{}/content",
                    link.asset_id
                ),
                width: link.image.width,
                height: link.image.height,
            })
            .collect::<Vec<_>>();
        let mut body = Markdown::parse(&doc.source);
        let placed = body.review_pictures(&pictures, move |index| {
            view! { <ReviewPicture review=self index /> }.into_any()
        });
        let count = placed.len();
        let complete = pictures.iter().all(|link| {
            placed
                .iter()
                .any(|(picture, _)| picture.asset == link.asset)
        });
        self.complete_manifest.set_value(complete);
        self.pictures.set_value(placed);
        self.states.set(vec![Load::Waiting; count]);
        view! {
            <div class="vk-review-switch" role="group" aria-label="Cách xem bản gửi">
                <Button id="review-as-reader" variant=ButtonVariant::Text pressed=Signal::derive(move || !self.source.get())
                    on_press=move |()| self.source.set(false)>"Bản đọc"</Button>
                <Button id="review-as-source" variant=ButtonVariant::Text pressed=Signal::derive(move || self.source.get())
                    on_press=move |()| self.source.set(true)>"Nguồn"</Button>
            </div>
            <div hidden=move || self.source.get() class="vk-admin-poem vk-review-reading">
                {(!complete).then_some("Không thể hiển thị ảnh của bản gửi. Hãy kiểm tra nguồn.")}
                {body.render(title)}
            </div>
            <div hidden=move || !self.source.get() class="vk-admin-poem">{doc.source}</div>
            <Viewer review=self count />
        }.into_any()
    }
}

#[component]
fn ReviewPicture(review: Review, index: usize) -> impl IntoView {
    let (picture, description) = review.picture(index);
    let number = index + 1;
    let total = review.pictures.with_value(Vec::len);
    let text = if description.trim().is_empty() {
        "Tác giả chưa viết mô tả".to_owned()
    } else {
        format!("Mô tả: {description}")
    };
    let loaded = move || review.states.with(|states| states[index] == Load::Loaded);
    let failed = move || review.states.with(|states| states[index] == Load::Failed);
    // Set the two dimensions through CSSOM. The Staff CSP refuses style attributes.
    let width = format!("{}px", picture.width);
    let ratio = format!("calc({} / {})", picture.width, picture.height);
    view! {
        <span class="vk-review-image" id=format!("review-image-{index}") tabindex="-1">
            <span class="vk-review-frame" style:--image-width=width style:--image-ratio=ratio>
                <Show when=move || !failed()>
                    <img src=picture.url.clone() width=picture.width height=picture.height alt=""
                        on:load=move |_| review.set(index,Load::Loaded)
                        on:error=move |_| review.set(index,Load::Failed) />
                </Show>
            </span>
            <span class="vk-admin-summary">{format!("Ảnh {number}/{total} · {text}")}</span>
            <Show when=failed>
                <span role="status">{format!("Chưa tải được ảnh {number}.")}</span>
                <Button variant=ButtonVariant::Tonal accessible_label=Signal::stored(format!("Thử lại ảnh {number}"))
                    on_press=move |_| review.set(index,Load::Waiting)>"Thử lại"</Button>
            </Show>
            <Show when=loaded>
                <Button variant=ButtonVariant::Text accessible_label=Signal::stored(format!("Xem lớn ảnh {number}"))
                    on_press=move |_| review.viewer.set(Some(index))>"Xem lớn"</Button>
            </Show>
        </span>
    }
}

/// A step that has nowhere left to go is disabled and keeps its focus.
fn edge(reached: impl Fn() -> bool + Send + Sync + 'static) -> Signal<ActionState> {
    Signal::derive(move || {
        if reached() {
            ActionState::Disabled { reason: None }
        } else {
            ActionState::Enabled
        }
    })
}

#[component]
fn Viewer(review: Review, count: usize) -> impl IntoView {
    let close = move || review.viewer.set(None);
    let current = move || review.viewer.get().unwrap_or(0);
    view! {
        <div on:keydown=move |event| {
            match event.key().as_str() {
                "ArrowLeft" => review.step(-1),
                "ArrowRight" => review.step(1),
                _ => return,
            }
            event.prevent_default();
        }>
            <Dialog id="review-viewer" open=Signal::derive(move || review.viewer.get().is_some())
                kind=DialogKind::Large title=Signal::derive(move || format!("Ảnh {}/{count}",current()+1))
                on_dismiss=move |_:DismissReason| close()
                actions=move || view! {
                    <Button variant=ButtonVariant::Text state=edge(move || current() == 0)
                        on_press=move |()| review.step(-1)>"Ảnh trước"</Button>
                    <Button variant=ButtonVariant::Text state=edge(move || current() + 1 >= count)
                        on_press=move |()| review.step(1)>"Ảnh sau"</Button>
                    <Button variant=ButtonVariant::Tonal on_press=move |_| close()>"Đóng"</Button>
                }>
                {move || review.viewer.get().map(|index| {
                    let (picture, alt) = review.picture(index);
                    let alt = if alt.trim().is_empty() { "Ảnh".into() } else {alt};
                    view! {
                        <Show when=move || review.states.with(|s| s[index] == Load::Loaded)
                            fallback=move || view! { <p>{format!("Chưa tải được ảnh {}.",index+1)}</p> }>
                            <img src=picture.url.clone() alt=alt.clone() on:error=move |_| review.set(index,Load::Failed) />
                        </Show>
                    }
                })}
            </Dialog>
        </div>
    }
}
