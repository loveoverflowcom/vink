//! The public index and its one-tag projection share a single snapshot per visit.
use crate::{
    contract::sketches::{Summary, Tag},
    sketches::{offer_filter, row_tags, tag_counts, tag_href},
};
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_query_map;
use vink_ui::{
    ActionSurface, Button, ButtonVariant, Dialog, DialogKind, DismissPolicy, Heading, HeadingLevel,
    IconButton, IconName, LinkButton, TypeRole,
};

const SUBTITLE: &str = "Chuyện văn chương do Vink biên tập";
const FILTER: &str = "sketch-filter";
const SHEET: &str = "sketch-sheet";
const RESULTS: &str = "sketch-results";

#[component]
pub(crate) fn SketchList() -> impl IntoView {
    let status = super::ResponseStatus::capture();
    status.set_no_store();
    let query = use_query_map();
    let tag = Memo::new(move |_| {
        query
            .read()
            .get_all("tag")
            .map(|values| match values.as_slice() {
                [slug] => slug.clone(),
                _ => String::new(),
            })
    });
    let read = crate::api::sketches::list_resource();
    let current = Memo::new(move |_| read.get());
    let enhanced = RwSignal::new(false);
    let open = RwSignal::new(false);
    let can_filter = move || {
        enhanced.get()
            && current.with(|result| {
                matches!(result, Some(Ok(list))
                if offer_filter(&tag_counts(&list.sketches), list.sketches.len()))
            })
    };
    #[cfg(feature = "browser")]
    {
        crate::read_events::observe_projection(move |_| read.refetch());
        Effect::new(move |_| enhanced.set(true));
        browser::settle(
            tag,
            Memo::new(move |_| current.with(|v| matches!(v, Some(Ok(_))))),
            open,
        );
    }
    view! {
        <div class="vk-sketches">
            <Title text="Nét — Vink" />
            <super::PublicHead title="Nét".to_owned() description=SUBTITLE.to_owned()
                canonical=crate::canonical_url("/sketches") />
            {move || tag.with(Option::is_some).then(|| view! { <Meta name="robots" content="noindex" /> })}
            <header class="vk-sketch-head">
                <Heading level=HeadingLevel::H1 role=TypeRole::Headline>"Nét"</Heading>
                <p class="m-0 text-vk-body text-vk-on-surface-variant">{SUBTITLE}</p>
                <Show when=can_filter>
                    <div>
                        <Button id=FILTER variant=ButtonVariant::Tonal leading=IconName::FilterList
                            has_popup="dialog" controls=SHEET expanded=Signal::derive(move || open.get())
                            on_press=move |()| open.set(true)>"Lọc thẻ"</Button>
                    </div>
                </Show>
            </header>
            <Suspense fallback=|| view! {
                <crate::ui::PendingRead label="Đang tải danh sách Nét…" shape=vink_ui::SkeletonShape::Card />
            }>
                {move || match current.get()? {
                    Err(_) => {
                        status.set(503);
                        let href = tag.get().map_or_else(|| "/sketches".to_string(), |slug| tag_href(&slug));
                        Some(view! {
                            <div role="alert">
                                <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Chưa tải được danh sách Nét"</Heading>
                                <a class="vk-sketch-action" href=href on:click=move |_event| {
                                    #[cfg(feature = "browser")]
                                    if super::is_primary_link_click(&_event) {
                                        _event.prevent_default();
                                        read.refetch();
                                    }
                                }>"Thử lại"</a>
                            </div>
                        }.into_any())
                    },
                    Ok(list) => {
                        status.set(200);
                        let total = list.sketches.len();
                        let counts = tag_counts(&list.sketches);
                        let content = entries(list.sketches, tag.get().as_deref());
                        Some(view! {
                            {content}
                            {move || open.get().then(|| view! {
                                <TagSheet open counts=counts.clone() total applied=tag.get() />
                            })}
                        }.into_any())
                    }
                }}
            </Suspense>
        </div>
    }
}

#[component]
fn TagSheet(
    open: RwSignal<bool>,
    counts: Vec<(Tag, usize)>,
    total: usize,
    applied: Option<String>,
) -> impl IntoView {
    #[cfg(feature = "browser")]
    let tag_is_applied = applied.is_some();
    let rows = std::iter::once((None, total))
        .chain(counts.into_iter().map(|(tag, count)| (Some(tag), count)))
        .map(|(tag, count)| {
            let selected = tag.as_ref().map(|t| &t.slug) == applied.as_ref();
            let (href, label) = tag.map_or_else(
                || ("/sketches".to_owned(), "Tất cả".to_owned()),
                |t| (tag_href(&t.slug), t.label),
            );
            view! {
                <li>
                    <a class="vk-sketch-choice" href=href aria-current=selected.then_some("true")
                        on:click=move |_ev| {
                            #[cfg(feature = "browser")]
                            if super::is_primary_link_click(&_ev) {
                                open.set(false);
                                if selected {
                                    _ev.prevent_default();
                                    browser::focus_selected(tag_is_applied);
                                }
                            }
                        }>
                        <span>{label}</span><span>{format!("{count} bài")}</span>
                    </a>
                </li>
            }
        })
        .collect_view();
    view! {
        <Dialog id=SHEET open title="Lọc thẻ" kind=DialogKind::Sheet focus_title=true dismiss=DismissPolicy::EscapeAndOutside
            on_dismiss=move |_|open.set(false)
            header_action=move || view! { <IconButton id="close-sketch-sheet" label="Đóng lọc thẻ" icon=IconName::Close
                surface=ActionSurface::Tonal on_press=move |_|open.set(false) /> }>
            <ul class="vk-sketch-choices">{rows}</ul>
        </Dialog>
    }
}

fn entries(list: Vec<Summary>, tag: Option<&str>) -> AnyView {
    if let Some(slug) = tag {
        let mut label = None;
        let found = list
            .into_iter()
            .filter(|s| {
                if let Some(t) = s.tags.iter().find(|t| t.slug == slug) {
                    label = Some(t.label.clone());
                    true
                } else {
                    false
                }
            })
            .collect::<Vec<_>>();
        let count = found.len();
        let title = label.unwrap_or_else(|| "Không có Nét nào mang thẻ này".into());
        return view! {
            <section aria-labelledby=RESULTS class="grid gap-vk-6">
                <div class="flex flex-wrap items-center gap-x-vk-4 gap-y-vk-1">
                    <h2 id=RESULTS tabindex="-1" aria-describedby="sketch-count" class="vk-ui-heading vk-ui-type-headline m-0">{title}</h2>
                    <p class="m-0 text-vk-body text-vk-on-surface-variant" id="sketch-count" role="status">{format!("{count} bài")}</p>
                    <LinkButton variant=ButtonVariant::Text leading=IconName::Close href="/sketches">{if count == 0 { "Xem mọi Nét" } else { "Bỏ lọc" }}</LinkButton>
                </div>
                {rows(found, tag)}
            </section>
        }.into_any();
    }
    let mut items = list.into_iter();
    let Some(first) = items.next() else {
        return view! {
            <div role="status">
                <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Chưa có Nét nào"</Heading>
                <LinkButton variant=ButtonVariant::Tonal href="/">"Mở Văn đàn"</LinkButton>
            </div>
        }
        .into_any();
    };
    let surface = match first.link.id.bytes().map(usize::from).sum::<usize>() % 3 {
        0 => "bg-vk-primary-container text-vk-on-primary-container",
        1 => "bg-vk-secondary-container text-vk-on-secondary-container",
        _ => "bg-vk-tertiary-container text-vk-on-tertiary-container",
    };
    let edges = (first.frame_count - 1).clamp(0, 3);
    let heading = title(&first);
    view!{
        <div class="vk-sketch-stack">
            <article class=format!("vk-sketch-lead {surface}") lang=first.lang>
                <div class="grid content-start gap-vk-3 min-w-0">
                    <Heading level=HeadingLevel::H2 role=TypeRole::Display>{heading}</Heading>
                    <p class="m-0 text-vk-excerpt font-vk-reading">{first.description}</p>
                    {meta(first.tags, first.frame_count, None)}
                </div>
                <p class="vk-sketch-opening">{first.opening}</p>
            </article>
            {(1..=edges).map(|n| view! {
                <div aria-hidden="true" class=format!("vk-sketch-edge {surface}") style=format!("--edge: {n}")></div>
            }).collect_view()}
        </div>
        {rows(items.collect(), None)}
    }.into_any()
}

fn rows(list: Vec<Summary>, tag: Option<&str>) -> Option<impl IntoView + use<>> {
    if list.is_empty() {
        return None;
    }
    let level = if tag.is_some() {
        HeadingLevel::H3
    } else {
        HeadingLevel::H2
    };
    let children = list
        .into_iter()
        .map(|s| {
            let heading = title(&s);
            view! {
                <li><article class="vk-sketch-entry" lang=s.lang>
                    <Heading level role=TypeRole::Title>{heading}</Heading>
                    <p class="m-0 text-vk-body text-vk-on-surface-variant">{s.description}</p>
                    {meta(s.tags, s.frame_count, tag)}
                </article></li>
            }
        })
        .collect_view();
    Some(view! {<ol class="vk-sketch-rows">{children}</ol>})
}

fn title(entry: &Summary) -> impl IntoView + use<> {
    let id = format!("net-{}", entry.link.id);
    let href = vink_public_url::sketch_href(&entry.link.id, &entry.link.slug);
    #[cfg(feature = "browser")]
    let visit = browser::visit(id.clone(), href.clone());
    view! {<a class="vk-sketch-link" id=id href=href on:click=move |_ev|{
        #[cfg(feature="browser")]
        visit(_ev);
    }>{entry.link.title.clone()}</a>}
}

fn meta(tags: Vec<Tag>, count: i32, applied: Option<&str>) -> impl IntoView + use<> {
    let links = row_tags(tags, applied)
        .into_iter()
        .map(|t| {
            view! {
                <a href=tag_href(&t.slug)>{t.label}</a>
            }
        })
        .collect_view();
    view! {<div lang="vi" class="vk-sketch-meta">{links}<span class="text-vk-caption">{format!("{count} khung")}</span></div>}
}

#[cfg(feature = "browser")]
mod browser;
