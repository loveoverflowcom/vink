//! Images of the exact submitted revision. Approval needs every one of them on screen.
use crate::contract::{DraftImage, DraftImageState};
use crate::document::ReadingDocument;
use leptos::prelude::*;
use vink_patterns::markdown::StoredPicture;
use vink_ui::{Button, ButtonVariant, Dialog, DialogKind, DismissReason, IconName};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Load {
    Waiting,
    Loaded,
    Failed,
}

/// Why the pictures do not allow approval yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Missing {
    Waiting,
    Failed(usize),
    /// An image of the revision has no place in the text, so nobody can look at it.
    Unplaced,
}

#[derive(Clone, Copy)]
pub(super) struct Pictures {
    placed: StoredValue<Vec<(StoredPicture, String)>>,
    whole: RwSignal<bool>,
    states: RwSignal<Vec<Load>>,
    shown: RwSignal<Option<usize>>,
}

impl Pictures {
    pub(super) fn new() -> Self {
        Self {
            placed: StoredValue::new(Vec::new()),
            whole: RwSignal::new(true),
            states: RwSignal::new(Vec::new()),
            shown: RwSignal::new(None),
        }
    }

    /// Puts the images of this revision into its text. URLs come from the case, never the text.
    pub(super) fn place(
        self,
        reading: &mut ReadingDocument<'_>,
        case: &str,
        images: &[DraftImage],
    ) {
        let ready = images
            .iter()
            .filter(|link| link.state == DraftImageState::Ready)
            .filter_map(|link| {
                let image = link.image.as_ref()?;
                Some(StoredPicture {
                    asset: link.asset_id.clone(),
                    url: crate::api::work_cases::image_path(case, &link.asset_id),
                    width: image.width,
                    height: image.height,
                })
            })
            .collect::<Vec<_>>();
        let placed = if ready.is_empty() {
            Vec::new()
        } else {
            reading.reader_pictures(&ready, move |index| {
                view! { <Picture pictures=self index /> }.into_any()
            })
        };
        let whole = images
            .iter()
            .all(|link| placed.iter().any(|(at, _)| at.asset == link.asset_id));
        self.states.set(vec![Load::Waiting; placed.len()]);
        self.placed.set_value(placed);
        self.whole.set(whole);
        self.shown.set(None);
    }

    pub(super) fn missing(self) -> Option<Missing> {
        if !self.whole.get() {
            return Some(Missing::Unplaced);
        }
        self.states.with(|states| {
            states
                .iter()
                .position(|state| *state == Load::Failed)
                .map(Missing::Failed)
                .or_else(|| states.contains(&Load::Waiting).then_some(Missing::Waiting))
        })
    }

    fn set(self, index: usize, load: Load) {
        self.states.try_update(|states| {
            if let Some(state) = states.get_mut(index) {
                *state = load;
            }
        });
    }

    fn is(self, index: usize, load: Load) -> bool {
        self.states.with(|states| states.get(index) == Some(&load))
    }

    fn step(self, delta: isize) {
        let count = self.placed.with_value(Vec::len);
        self.shown.update(|shown| {
            if let Some(next) = shown.and_then(|at| at.checked_add_signed(delta))
                && next < count
            {
                *shown = Some(next);
            }
        });
    }
}

pub(super) fn picture_id(index: usize) -> String {
    format!("mod-image-{index}")
}

#[component]
fn Picture(pictures: Pictures, index: usize) -> impl IntoView {
    let (picture, description) = pictures.placed.with_value(|all| all[index].clone());
    let total = pictures.placed.with_value(Vec::len);
    let number = index + 1;
    let described = if description.trim().is_empty() {
        "Chưa có mô tả".to_owned()
    } else {
        description
    };
    let caption = format!("Ảnh {number}/{total} · {described}");
    let frame = picture.frame_style();
    let picture = StoredValue::new(picture);
    view! {
        <span class="vk-reader-picture vk-mod-picture" id=picture_id(index) tabindex="-1" style=frame>
            <span class="vk-reader-picture__frame">
                <Show when=move || !pictures.is(index, Load::Failed) fallback=move || view! {
                    <span class="vk-reader-picture__error">
                        <span role="status">{format!("Chưa tải được ảnh {number}.")}</span>
                        <Button variant=ButtonVariant::Tonal leading=IconName::Refresh
                            on_press=move |_| pictures.set(index, Load::Waiting)>{format!("Thử lại ảnh {number}")}</Button>
                    </span>
                }>
                    // Loaded eagerly: the decision depends on every image. The caption names it.
                    {picture.with_value(|picture| view! {
                        <img src=picture.url.clone() width=picture.width height=picture.height alt="" decoding="async"
                            on:load=move |_| pictures.set(index, Load::Loaded)
                            on:error=move |_| pictures.set(index, Load::Failed) />
                    })}
                </Show>
            </span>
            <span class="vk-mod-picture__foot">
                <span class="wrap-anywhere">{caption}</span>
                <Show when=move || pictures.is(index, Load::Loaded)>
                    <Button variant=ButtonVariant::Text has_popup="dialog"
                        accessible_label=Signal::stored(format!("Xem lớn ảnh {number}"))
                        on_press=move |_| pictures.shown.set(Some(index))>"Xem lớn"</Button>
                </Show>
            </span>
        </span>
    }
}

#[component]
pub(super) fn PictureViewer(pictures: Pictures) -> impl IntoView {
    let close = move || pictures.shown.set(None);
    let title = Signal::derive(move || {
        let total = pictures.states.with(Vec::len);
        format!("Ảnh {}/{total}", pictures.shown.get().unwrap_or(0) + 1)
    });
    let at_end = move || pictures.shown.get().unwrap_or(0) + 1 >= pictures.states.with(Vec::len);
    let at_start = move || pictures.shown.get().unwrap_or(0) == 0;
    let step = move |off: bool| {
        if off {
            vink_ui::ActionState::Disabled { reason: None }
        } else {
            vink_ui::ActionState::Enabled
        }
    };
    view! {
        <div on:keydown=move |event| {
            let delta = match event.key().as_str() {
                "ArrowLeft" => -1,
                "ArrowRight" => 1,
                _ => return,
            };
            event.prevent_default();
            pictures.step(delta);
        }>
            <Dialog id="mod-image-viewer" open=Signal::derive(move || pictures.shown.get().is_some())
                kind=DialogKind::Large title on_dismiss=move |_: DismissReason| close()
                actions=move || view! {
                    <Button variant=ButtonVariant::Text state=Signal::derive(move || step(at_start()))
                        on_press=move |_| pictures.step(-1)>"Ảnh trước"</Button>
                    <Button variant=ButtonVariant::Text state=Signal::derive(move || step(at_end()))
                        on_press=move |_| pictures.step(1)>"Ảnh sau"</Button>
                    <Button variant=ButtonVariant::Tonal on_press=move |_| close()>"Đóng"</Button>
                }>
                <div class="vk-mod-viewer">
                    {move || pictures.shown.get().and_then(|index| {
                        pictures.placed.with_value(|all| all.get(index).cloned())
                    }).map(|(picture, alt)| view! {
                        <img src=picture.url width=picture.width height=picture.height
                            alt=if alt.trim().is_empty() { "Ảnh trong bài".to_owned() } else { alt } />
                    })}
                </div>
            </Dialog>
        </div>
    }
}
