//! The linear reader. Its only content is the active public revision.
use crate::{
    api::LoadError,
    contract::sketches::{Block, Page, Source},
};
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_params_map;
use vink_public_url::sketch_href;
use vink_ui::{BackLink, Heading, HeadingLevel, IconName, Link, LinkButton, LinkVariant, TypeRole};

#[component]
pub(crate) fn SketchPage() -> impl IntoView {
    let params = use_params_map();
    view! {
        <For each=move || vec![params.read().get("id").unwrap_or_default()] key=Clone::clone
            children=|id| view! {<Reading id />} />
    }
}

#[component]
fn Reading(id: String) -> impl IntoView {
    let status = super::ResponseStatus::capture();
    status.set_no_store();
    let read = crate::api::sketches::resource(id);
    // Preserve keyboard focus and text selection on an unchanged wake read.
    let current = Memo::new(move |_| read.get());
    #[cfg(feature = "browser")]
    crate::read_events::observe_projection(move |_| read.refetch());
    view! {
        <div class="vk-sketch">
            <BackLink href="/sketches".to_string() label="Nét" attr:id="sketch-back"
                on:click=move |_event| {
                    #[cfg(feature="browser")]
                    if super::is_primary_link_click(&_event) && let Ok(history)=window().history()
                        && history.state().ok().and_then(|s|s.as_string()).as_deref()==Some("vink-sketch-list")
                        && history.back().is_ok() { _event.prevent_default(); }
                } />
            <Suspense fallback=|| view! { <crate::ui::PendingRead label="Đang mở Nét…" shape=vink_ui::SkeletonShape::Card /> }>
                {move || match current.get()? {
                    Ok(page) => {
                        status.set(200);
                        Some(article(page))
                    }
                    Err(LoadError::NotFound) => {
                        status.set(404);
                        Some(view! {
                            <Title text="Không tìm thấy Nét này · Vink" />
                            <Meta name="robots" content="noindex" />
                            <Heading level=HeadingLevel::H1 role=TypeRole::Headline>"Không tìm thấy Nét này"</Heading>
                            <p>"Bài có thể đã được rút, hoặc đường dẫn chưa đúng."</p>
                        }.into_any())
                    }
                    Err(_) => {
                        status.set(503);
                        Some(view! {
                            <Title text="Chưa mở được Nét này · Vink" />
                            <Meta name="robots" content="noindex" />
                            <crate::ui::empty_state::ReadFailure message="Chưa mở được Nét này"
                                retry=Callback::new(move |()| read.refetch()) />
                        }.into_any())
                    }
                }}
            </Suspense>
        </div>
    }
}

fn words(block: Block, sources: &[Source]) -> AnyView {
    let text = if block.verse {
        block
            .text
            .split_inclusive('\n')
            .map(|line| {
                view! {
                    <span class="vk-sketch-line">{line.to_owned()}</span>
                }
            })
            .collect_view()
            .into_any()
    } else {
        block.text.into_any()
    };
    if block.voice == "work" {
        let credit = sources
            .iter()
            .find(|s| Some(&s.id) == block.source.as_ref())
            .map(|s| s.credit.clone());
        view! {
            <figure class="m-0 grid gap-vk-3">
                <blockquote class="vk-sketch-text">{text}</blockquote>
                <figcaption class="text-vk-caption">{credit}</figcaption>
            </figure>
        }
        .into_any()
    } else {
        view! {<p class="vk-sketch-text">{text}</p>}.into_any()
    }
}

fn source(s: Source) -> AnyView {
    if let Some(url) = s.url.filter(|url| url.starts_with("https://")) {
        view! {<Link variant=LinkVariant::Standalone href=url>{s.credit}</Link>}.into_any()
    } else {
        view! {<span>{s.credit}</span>}.into_any()
    }
}

fn article((detail, others): Page) -> AnyView {
    let path = sketch_href(&detail.link.id, &detail.link.slug);
    let canonical = crate::canonical_url(&path);
    let report = crate::sketches::report_href(&detail.link.title, &canonical);
    let blocks = detail
        .frames
        .into_iter()
        .flat_map(|f| f.blocks)
        .map(|b| words(b, &detail.sources))
        .collect_view();
    let ai = if detail.ai_assistance == "none" {
        "Không".into()
    } else {
        detail.ai_assistance
    };
    let sources = if detail.sources.is_empty() {
        "Ban biên tập Vink tự soạn".into_any()
    } else {
        detail
            .sources
            .into_iter()
            .map(source)
            .collect_view()
            .into_any()
    };
    view! {
        <Title text=format!("{} · Nét — Vink", detail.link.title) />
        <super::PublicHead title=detail.link.title.clone() description=detail.description.clone() canonical kind="article" />
        <article aria-labelledby="sketch-title" lang=detail.lang>
            <header class="grid gap-vk-3">
                <Heading id="sketch-title" level=HeadingLevel::H1 role=TypeRole::Headline>{detail.link.title}</Heading>
                <p class="m-0 text-vk-excerpt font-vk-reading text-vk-on-surface-variant">{detail.description}</p>
            </header>
            {blocks}
            <section class="vk-sketch-ending" lang="vi">
                <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Đến lượt bạn"</Heading>
                <p class="vk-sketch-text">{detail.ending.text}</p>
                <div><LinkButton href=vink_public_url::sketch_write_href(&detail.link.id)
                    .unwrap_or_else(|| crate::routes::DESK_NEW_PATH.to_owned()) leading=IconName::Edit>"Viết thử"</LinkButton></div>
            </section>
        </article>
        <footer>
            <dl class="text-vk-label m-0 grid gap-vk-2">
                <div><dt>"Nguồn"</dt><dd>{sources}</dd></div>
                <div><dt>"Biên tập"</dt><dd>"Ban biên tập Vink"</dd></div>
                <div><dt>"AI hỗ trợ"</dt><dd>{ai}</dd></div>
                {detail.corrected_on.map(|date|view! {<div><dt>"Đính chính"</dt><dd>{date}</dd></div>})}
            </dl>
            <div><Link href=report variant=LinkVariant::Standalone>"Báo sai sót"</Link></div>
            <section aria-labelledby="sketch-tags">
                <Heading id="sketch-tags" level=HeadingLevel::H2 role=TypeRole::Label>"Đọc tiếp theo thẻ"</Heading>
                <ul class="m-0 p-0 list-none flex flex-wrap gap-vk-3">
                    {detail.tags.into_iter().map(|t|view!{<li><Link variant=LinkVariant::Standalone href=crate::sketches::tag_href(&t.slug)>{t.label}</Link></li>}).collect_view()}
                </ul>
            </section>
            {(!others.is_empty()).then(|| view! {
                <nav aria-labelledby="sketch-more">
                    <Heading id="sketch-more" level=HeadingLevel::H2 role=TypeRole::Label>"Nét khác"</Heading>
                    <ul class="m-0 p-0 list-none grid gap-vk-2">
                        {others.into_iter().map(|s|view! {
                            <li><Link variant=LinkVariant::Standalone href=sketch_href(&s.id,&s.slug)>{s.title}</Link></li>
                        }).collect_view()}
                    </ul>
                </nav>
            })}
        </footer>
    }.into_any()
}
