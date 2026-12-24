//! Reader slots live only as long as this rendering of the pointed revision.
//! Neither Markdown destinations nor the public text cache supply image URLs.
use crate::contract::{DraftImageState, Publication};
use crate::document::ReadingDocument;
use crate::public_reads::Live;
use crate::routes::canonical_uuid;
use leptos::prelude::*;
use vink_patterns::markdown::StoredPicture;
use vink_ui::{Button, ButtonVariant};

pub(super) fn place(
    document: &mut ReadingDocument<'_>,
    publication: &Publication,
    live: &Live<Publication>,
) {
    if publication.images.is_empty() {
        return;
    }
    let (Some(work), Some(revision)) = (
        canonical_uuid(&publication.work_id),
        canonical_uuid(&publication.revision_id),
    ) else {
        return;
    };
    let pictures = publication
        .images
        .iter()
        .filter_map(|link| {
            let asset = canonical_uuid(&link.asset_id)?;
            let image = link.image.as_ref()?;
            (link.state == DraftImageState::Ready
                && image.width > 0
                && image.height > 0
                && image.mime == "image/webp")
                .then(|| StoredPicture {
                    url: format!("/api/v1/works/{work}/reader/{revision}/images/{asset}/content"),
                    asset,
                    width: image.width,
                    height: image.height,
                })
        })
        .collect::<Vec<_>>();
    if pictures.is_empty() {
        return;
    }
    let latest = live.data;
    let links = publication.images.clone();
    // Keep the reading buffer until the explicit update, but discard old images immediately.
    let current =
        Memo::new(move |_| latest.with(|p| p.revision_id == revision && p.images == links));
    let denied = RwSignal::new(false);
    let live = live.clone();
    let revoke = Callback::new(move |()| {
        if denied.try_get_untracked() == Some(false) && current.try_get_untracked() == Some(true) {
            denied.set(true);
            live.refresh();
        }
    });
    let visible = RwSignal::new(true);
    #[cfg(feature = "browser")]
    crate::read_events::observe_lifecycle(move |hint| {
        let awake = crate::read_events::visible();
        if visible.get_untracked() != awake || hint == crate::read_events::Hint::HistoryRestored {
            visible.set(awake);
        }
    });
    let slots = StoredValue::new(Vec::<(StoredPicture, String)>::new());
    let placed = document.reader_pictures(&pictures, move |index| {
        let (picture, alt) = slots.with_value(|all| all[index].clone());
        view! {
            <Show when=move || current.get() && !denied.get()>
                <ReaderPicture picture=picture.clone() alt=alt.clone() number=index+1 visible revoke />
            </Show>
        }.into_any()
    });
    slots.set_value(placed);
}

#[component]
fn ReaderPicture(
    picture: StoredPicture,
    alt: String,
    number: usize,
    visible: RwSignal<bool>,
    revoke: Callback<()>,
) -> impl IntoView {
    let frame = picture.frame_style();
    let alt = StoredValue::new(if alt.trim().is_empty() {
        "Ảnh".to_owned()
    } else {
        alt
    });
    let picture = StoredValue::new(picture);
    view! {
        <span class="vk-reader-picture" style=frame>
            <span class="vk-reader-picture__frame">
                {move || visible.get().then(|| view! {
                    <VisiblePicture picture alt number revoke />
                })}
            </span>
        </span>
    }
}

#[component]
fn VisiblePicture(
    picture: StoredValue<StoredPicture>,
    alt: StoredValue<String>,
    number: usize,
    revoke: Callback<()>,
) -> impl IntoView {
    let failed = RwSignal::new(false);
    let retry = move |_| failed.set(false);
    view! {
        <Show when=move || !failed.get() fallback=move || view! {
            <span class="vk-reader-picture__error">
                <span class="vk-markdown__image">{alt.get_value()}</span>
                <span role="status">"Chưa tải được ảnh này."</span>
                <Button variant=ButtonVariant::Tonal
                    accessible_label=Signal::stored(format!("Thử lại ảnh {number}"))
                    on_press=retry>"Thử lại"</Button>
            </span>
        }>
            <Attempt picture=picture.get_value() alt=alt.get_value() failed revoke />
        </Show>
    }
}

/// The browser may have finished an SSR request before hydration. On failure,
/// distinguish a revoked URL from an offline or undecodable image. The check
/// belongs to this attempt only, even on Back to the same revision.
#[component]
fn Attempt(
    picture: StoredPicture,
    alt: String,
    failed: RwSignal<bool>,
    revoke: Callback<()>,
) -> impl IntoView {
    let node = NodeRef::<leptos::html::Img>::new();
    #[cfg(feature = "browser")]
    let url = StoredValue::new(picture.url.clone());
    let checking = RwSignal::new(false);
    let error = move || {
        if checking.try_get_untracked() != Some(false) {
            return;
        }
        checking.set(true);
        #[cfg(feature = "browser")]
        {
            use gloo_net::http::{Method, Request};
            let request = Request::get(&url.get_value())
                .method(Method::HEAD)
                .cache(web_sys::RequestCache::NoStore);
            leptos::task::spawn_local(async move {
                let refused = request
                    .send()
                    .await
                    .is_ok_and(|r| matches!(r.status(), 401 | 403 | 404 | 410));
                if checking.is_disposed() {
                    return;
                }
                if refused {
                    revoke.run(());
                } else {
                    failed.try_set(true);
                }
            });
        }
        #[cfg(not(feature = "browser"))]
        let _ = (failed, revoke);
    };
    Effect::new(move |_| {
        if let Some(img) = node.get()
            && img.complete()
            && img.natural_width() == 0
        {
            error();
        }
    });
    view! {
        <img node_ref=node src=picture.url alt=alt width=picture.width height=picture.height
            loading="lazy" decoding="async" on:error=move |_| error() />
    }
}
