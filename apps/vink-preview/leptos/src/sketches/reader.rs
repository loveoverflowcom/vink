//! `#sketch`: one piece, frame by frame or as one column, from the same blocks.
//!
//! Turning here uses buttons and arrow keys. Double tap, the tilted swipe and the paper's motion
//! are on the design canvas and belong to #1520.

use leptos::ev::KeyboardEvent;
use leptos::prelude::*;
use vink_ui::{
    ActionState, BackLink, Button, ButtonVariant, Heading, HeadingLevel, IconName, Link,
    LinkButton, LinkVariant, PanelContent, Problem, ProblemKind, StatePanel, TypeRole,
};

use super::Route;
use super::list::{Picture, picture, surface};
use super::model::{Block, Frame, Page, Pictures, Sketch, Voice, others};

const READER: &str = "sketch-reader";

#[component]
pub fn Reader(id: String) -> impl IntoView {
    let route = expect_context::<Route>();
    let back = route.href(route.list_page());
    let list = route.bench().list();
    let Some(sketch) = list.iter().find(|s| s.id == id).copied() else {
        let problem = Problem::new(
            ProblemKind::NotFound,
            "Không tìm thấy Nét này",
            "Bài có thể đã được rút, hoặc đường dẫn chưa đúng.",
        );
        return view! {
            <StatePanel content=PanelContent::from_problem(&problem) heading=HeadingLevel::H1>
                <LinkButton href=back.clone()>"Về Nét"</LinkButton>
            </StatePanel>
        }
        .into_any();
    };
    let linear = Memo::new(move |_| matches!(route.page(), Page::Sketch { linear: true, .. }));
    let place = RwSignal::new(0usize);
    let last = sketch.sheets() - 1;
    let turn = move |step: isize| {
        place.update(|at| *at = at.saturating_add_signed(step).min(last));
    };
    let keys = move |event: KeyboardEvent| {
        if event.alt_key() || event.ctrl_key() || event.meta_key() || event.shift_key() {
            return;
        }
        match event.key().as_str() {
            "ArrowRight" => turn(1),
            "ArrowLeft" => turn(-1),
            _ => return,
        }
        event.prevent_default();
    };
    let switch = move |()| {
        route.show(|address| {
            if let Page::Sketch { linear, .. } = &mut address.page {
                *linear = !*linear;
            }
        });
    };
    view! {
        <div class="vkp-sketch-page" class:is-linear=move || linear.get()>
            <div class="flex flex-wrap items-center justify-between gap-vk-2" data-region="top">
                <BackLink href=back label="Nét" />
                <Button variant=ButtonVariant::Text on_press=switch>
                    {move || if linear.get() { "Đọc từng khung" } else { "Đọc liền" }}
                </Button>
            </div>
            {move || if linear.get() {
                view! { <Linear sketch=sketch /> }.into_any()
            } else {
                view! {
                    <section
                        id=READER
                        class="grid gap-vk-4 outline-offset-4"
                        tabindex="0"
                        aria-roledescription="Bài đọc từng khung"
                        aria-label=sketch.title
                        on:keydown=keys
                    >
                        <Sheet sketch=sketch place=place />
                        <div class="vkp-sketch-turn" data-region="turn">
                            <Turn label="Trước" icon=IconName::ArrowBack off=Signal::derive(move || place.get() == 0) on_press=move |()| turn(-1) />
                            <p class="m-0 text-vk-label text-vk-on-surface-variant">
                                <span aria-hidden="true">{move || format!("{} / {}", place.get() + 1, last + 1)}</span>
                                <span class="vk-ui-visually-hidden" role="status">
                                    {move || format!("Khung {} trên {}", place.get() + 1, last + 1)}
                                </span>
                            </p>
                            <Turn label="Tiếp" icon=IconName::ArrowForward filled=true off=Signal::derive(move || place.get() == last) on_press=move |()| turn(1) />
                        </div>
                    </section>
                }
                .into_any()
            }}
            <Show when=move || linear.get() || place.get() == last>
                <After sketch=sketch list=list />
            </Show>
        </div>
    }
    .into_any()
}

/// A turn that reached its end stays focusable; “5 / 5” between the buttons says why.
#[component]
fn Turn(
    label: &'static str,
    icon: IconName,
    #[prop(optional)] filled: bool,
    off: Signal<bool>,
    #[prop(into)] on_press: Callback<()>,
) -> impl IntoView {
    let variant = if filled {
        ButtonVariant::Filled
    } else {
        ButtonVariant::Tonal
    };
    let state = Signal::derive(move || {
        if off.get() {
            ActionState::Disabled { reason: None }
        } else {
            ActionState::Enabled
        }
    });
    view! {
        <div class="vkp-sketch-turn__slot">
            <Button variant=variant leading=icon state=state on_press=on_press>
                {label}
            </Button>
        </div>
    }
}

/// Each authored line is its own box, so a long one wraps with a hanging indent.
pub fn text(block: &Block) -> AnyView {
    if block.verse {
        block
            .text
            .split_inclusive('\n')
            .map(|line| view! { <span class="vkp-verse-line">{line}</span> })
            .collect_view()
            .into_any()
    } else {
        block.text.into_any()
    }
}

fn words(block: &Block, class: &'static str) -> AnyView {
    match block.voice {
        Voice::Work { source } => view! {
            <figure class="vkp-sketch-quote">
                <blockquote class=class>{text(block)}</blockquote>
                <figcaption>{source}</figcaption>
            </figure>
        }
        .into_any(),
        Voice::Editor => view! { <p class=class class:is-editor=true>{text(block)}</p> }.into_any(),
    }
}

#[component]
fn Sheet(sketch: Sketch, place: RwSignal<usize>) -> impl IntoView {
    let route = expect_context::<Route>();
    let pictures = route.bench().pictures;
    let order = route
        .bench()
        .list()
        .iter()
        .position(|s| s.id == sketch.id)
        .unwrap_or_default();
    let last = sketch.sheets() - 1;
    let body = move |at: usize| {
        match sketch.frames.get(at) {
        Some(frame) if at == 0 => {
            let art = picture(pictures, order, &sketch);
            view! {
                <div class=format!("vkp-sketch-sheet is-opening {}", surface(sketch.id)) class:has-art=art.is_some()>
                    {art.map(|art| view! {
                        <Picture art=art broken=pictures == Pictures::Broken class="vkp-sketch-sheet__art" instead=|| () />
                    })}
                    <div class="vkp-sketch-sheet__words">
                        <Heading level=HeadingLevel::H1 role=TypeRole::Headline>{sketch.title}</Heading>
                        {frame.blocks.iter().map(|b| words(b, "vkp-sketch-say")).collect_view()}
                    </div>
                </div>
            }
            .into_any()
        }
        Some(frame) => {
            let quoted = frame.blocks.iter().any(|b| b.voice != Voice::Editor);
            let tone = if quoted {
                surface(sketch.id)
            } else {
                "bg-vk-bg-content text-vk-on-surface"
            };
            view! {
                <div class=format!("vkp-sketch-sheet {tone}")>
                    <p class="vkp-sketch-sheet__name">{sketch.title}</p>
                    <div class="vkp-sketch-sheet__words">
                        {frame.blocks.iter().map(|b| words(b, "vkp-sketch-say")).collect_view()}
                    </div>
                </div>
            }
            .into_any()
        }
        None => view! {
            <div class="vkp-sketch-sheet is-ending bg-vk-tertiary-container text-vk-on-tertiary-container">
                <p class="vkp-sketch-sheet__name">{sketch.title}</p>
                <div class="vkp-sketch-sheet__words"><Ending prompt=sketch.prompt /></div>
            </div>
        }
        .into_any(),
    }
    };
    view! {
        <div class="vkp-sketch-stack">
            {move || body(place.get())}
            {move || {
                let left = (last - place.get()).min(3);
                (1..=left).map(|n| view! {
                    <div class=format!("vkp-sketch-edge {}", surface(sketch.id)) style=format!("--vkp-edge: {n}") aria-hidden="true"></div>
                }).collect_view()
            }}
        </div>
    }
}

/// The closing action. The trial has one kind; another kind is another arm, never a tag.
#[component]
fn Ending(prompt: &'static str) -> impl IntoView {
    let route = expect_context::<Route>();
    let desk = route.href(Page::Outside {
        name: "Bàn viết".into(),
    });
    view! {
        <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Đến lượt bạn"</Heading>
        <p class="vkp-sketch-say is-editor">{prompt}</p>
        <div><LinkButton href=desk leading=IconName::Edit>"Viết thử"</LinkButton></div>
    }
}

fn paragraphs(frame: &Frame) -> impl IntoView + use<> {
    frame
        .blocks
        .iter()
        .map(|b| words(b, "vkp-sketch-read"))
        .collect_view()
}

#[component]
fn Linear(sketch: Sketch) -> impl IntoView {
    let route = expect_context::<Route>();
    let pictures = route.bench().pictures;
    let order = route
        .bench()
        .list()
        .iter()
        .position(|s| s.id == sketch.id)
        .unwrap_or_default();
    view! {
        <article class="vkp-sketch-linear" aria-labelledby="sketch-title">
            <header class="grid gap-vk-3">
                <Heading level=HeadingLevel::H1 role=TypeRole::Display id="sketch-title">{sketch.title}</Heading>
                <p class="m-0 text-vk-excerpt font-vk-reading text-vk-on-surface-variant">{sketch.description}</p>
            </header>
            {picture(pictures, order, &sketch).map(|art| view! {
                <Picture art=art broken=pictures == Pictures::Broken class="vkp-sketch-linear__art" instead=|| () />
            })}
            {sketch.frames.iter().map(paragraphs).collect_view()}
            <section class="vkp-sketch-prompt"><Ending prompt=sketch.prompt /></section>
        </article>
    }
}

/// Everything that is not the piece itself comes after its end: credits, tags, other pieces.
#[component]
fn After(sketch: Sketch, list: &'static [Sketch]) -> impl IntoView {
    let route = expect_context::<Route>();
    let mut sources: Vec<&str> = sketch
        .frames
        .iter()
        .flat_map(|f| f.blocks)
        .filter_map(|b| match b.voice {
            Voice::Work { source } => Some(source),
            Voice::Editor => None,
        })
        .collect();
    sources.dedup();
    let sources = if sources.is_empty() {
        "Ban biên tập Vink tự soạn".to_owned()
    } else {
        sources.join(". ")
    };
    let report = route.href(Page::Outside {
        name: "Báo sai sót".into(),
    });
    let more = others(list, &sketch);
    view! {
        <footer class="vkp-sketch-after">
            <dl class="vkp-sketch-credits" data-region="credits">
                <div><dt>"Nguồn"</dt><dd>{sources}</dd></div>
                <div><dt>"Biên tập"</dt><dd>"Ban biên tập Vink"</dd></div>
                <div><dt>"AI hỗ trợ"</dt><dd>"Bản nháp mẫu do AI soạn, chưa qua biên tập"</dd></div>
            </dl>
            <Link variant=LinkVariant::Standalone href=report>"Báo sai sót"</Link>
            <nav aria-labelledby="sketch-tags-title" data-region="tags">
                <h2 id="sketch-tags-title" class="vk-ui-heading vk-ui-type-label m-0">"Đọc tiếp theo thẻ"</h2>
                <ul class="vkp-sketch-inline">
                    {sketch.tags.iter().map(|tag| view! {
                        <li><Link variant=LinkVariant::Standalone href=route.href(Page::List { tag: Some(tag.slug.into()) })>{tag.label}</Link></li>
                    }).collect_view()}
                </ul>
            </nav>
            {(!more.is_empty()).then(|| view! {
                <nav aria-labelledby="sketch-more-title" data-region="more">
                    <h2 id="sketch-more-title" class="vk-ui-heading vk-ui-type-label m-0">"Nét khác"</h2>
                    <ul class="vkp-sketch-more">
                        {more.into_iter().map(|other| view! {
                            <li>
                                <a class="vkp-sketch-link vk-ui-type-title" href=route.href(Page::Sketch { id: other.id.into(), linear: false })>{other.title}</a>
                            </li>
                        }).collect_view()}
                    </ul>
                </nav>
            })}
        </footer>
    }
}
