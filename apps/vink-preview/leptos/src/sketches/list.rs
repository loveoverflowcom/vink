//! `#sketches`: the three candidate layouts, the results of a tag and the sheet that lists tags.

use leptos::prelude::*;
use vink_ui::{
    ActionSurface, Button, ButtonVariant, Dialog, DialogKind, DismissPolicy, EmptyKind, Heading,
    HeadingLevel, Icon, IconButton, IconName, IconSize, Link, LinkButton, LinkVariant,
    PanelContent, Problem, ProblemKind, RecoveryAction, RecoveryIntent, Skeleton, SkeletonShape,
    StatePanel, TypeRole,
};

use super::Route;
use super::model::{
    Art, Layout, Load, Page, Pictures, Sketch, Tag, filter_helps, row_tags, tag_counts, tone,
    with_tag,
};
use super::reader::text;

pub const RESULTS: &str = "sketches-results";
pub const FILTER: &str = "sketches-filter";
const SHEET: &str = "sketches-tags";

/// A pair of container roles for one piece, the same on the list and on the reading page.
pub fn surface(id: &str) -> &'static str {
    match tone(id) {
        0 => "bg-vk-primary-container text-vk-on-primary-container",
        1 => "bg-vk-secondary-container text-vk-on-secondary-container",
        _ => "bg-vk-tertiary-container text-vk-on-tertiary-container",
    }
}

/// The picture a piece shows under the bench's choice; `None` lets its first words stand there.
pub fn picture(pictures: Pictures, place: usize, sketch: &Sketch) -> Option<Art> {
    match pictures {
        Pictures::None => None,
        Pictures::First if place > 0 => None,
        _ => sketch.art,
    }
}

/// A picture that gives its place to `instead` when it cannot load (NET-INV-07).
#[component]
pub fn Picture(
    art: Art,
    broken: bool,
    class: &'static str,
    #[prop(into)] instead: ViewFn,
) -> impl IntoView {
    let failed = RwSignal::new(false);
    let src = if broken {
        "fixtures/khong-co-anh.webp".to_owned()
    } else {
        let mut src = String::from("data:image/svg+xml,");
        for c in art.svg.chars() {
            match c {
                '#' => src.push_str("%23"),
                '<' => src.push_str("%3C"),
                '>' => src.push_str("%3E"),
                '"' => src.push('\''),
                c => src.push(c),
            }
        }
        src
    };
    move || {
        if failed.get() {
            instead.run()
        } else {
            view! {
                <img src=src.clone() alt=art.alt class=class on:error=move |_| failed.set(true) />
            }
            .into_any()
        }
    }
}

#[component]
pub fn List(tag: Option<String>) -> impl IntoView {
    let route = expect_context::<Route>();
    let open = RwSignal::new(false);
    let bench = route.bench();
    let list = bench.list();
    let offered = matches!(bench.load, Load::Ready) && filter_helps(list);
    let applied = tag.clone();
    let label = move |slug: &str| {
        list.iter()
            .flat_map(|s| s.tags)
            .find(|t| t.slug == slug)
            .map(|t| t.label)
    };
    let clear = Callback::new(move |intent: RecoveryIntent| {
        if intent == RecoveryIntent::Retry {
            route.show(|address| address.bench.load = Load::Ready);
            #[cfg(feature = "csr")]
            route.settle(None, false);
        }
    });
    view! {
        <div class="grid content-start gap-vk-8 mx-auto w-full max-w-[65rem]" data-region="sketches">
            <header class="vkp-sketch-head" data-region="head">
                <Heading level=HeadingLevel::H1 role=TypeRole::Headline>"Nét"</Heading>
                <p class="m-0 text-vk-body text-vk-on-surface-variant">"Chuyện văn chương do Vink biên tập"</p>
                {offered.then(|| view! {
                    <div>
                        <Button
                            id=FILTER
                            variant=ButtonVariant::Tonal
                            leading=IconName::FilterList
                            has_popup="dialog"
                            controls=SHEET
                            expanded=Signal::derive(move || open.get())
                            on_press=move |()| open.set(true)
                        >
                            "Lọc thẻ"
                        </Button>
                    </div>
                })}
            </header>
            {match (bench.load, tag) {
                (Load::Loading, _) => view! { <Loading /> }.into_any(),
                (Load::Failed, _) => {
                    let mut problem = Problem::new(
                        ProblemKind::Network,
                        "Chưa tải được danh sách Nét",
                        "Kiểm tra kết nối rồi thử lại. Văn đàn và Bàn viết vẫn dùng được.",
                    );
                    problem.actions = vec![RecoveryAction {
                        intent: RecoveryIntent::Retry,
                        label: "Thử lại".into(),
                    }];
                    view! {
                        <StatePanel content=PanelContent::from_problem(&problem) heading=HeadingLevel::H2 on_recover=clear />
                    }
                    .into_any()
                }
                (Load::Empty, _) => PanelContent::empty(
                    EmptyKind::FirstUse,
                    "Chưa có Nét nào",
                    "Bài đầu tiên đang được biên tập. Trong lúc chờ, bạn có thể đọc tác phẩm của thành viên.",
                    Vec::new(),
                )
                .ok()
                .map(|content| view! {
                    <StatePanel content=content heading=HeadingLevel::H2 first_use_icon=Some(IconName::ShortText)>
                        <LinkButton
                            variant=ButtonVariant::Tonal
                            href=route.href(Page::Outside { name: "Văn đàn".into() })
                        >
                            "Mở Văn đàn"
                        </LinkButton>
                    </StatePanel>
                })
                .into_any(),
                (Load::Ready, Some(slug)) => view! { <Results label=label(&slug) slug=slug list=list /> }.into_any(),
                (Load::Ready, None) => match bench.layout {
                    Layout::Index => view! { <Index list=list /> }.into_any(),
                    Layout::Grid => view! { <Grid list=list /> }.into_any(),
                    Layout::Lead => view! { <Lead list=list /> }.into_any(),
                },
            }}
            {move || open.get().then(|| view! { <TagSheet open=open list=list applied=applied.clone() /> })}
        </div>
    }
}

#[component]
fn Loading() -> impl IntoView {
    view! {
        <div role="status" class="grid gap-vk-8">
            <span class="vk-ui-visually-hidden">"Đang tải danh sách Nét"</span>
            <div class="vkp-sketch-wait" aria-hidden="true"><Skeleton shape=SkeletonShape::Rectangle /></div>
            <div class="vkp-sketch-rows" aria-hidden="true">
                <Skeleton shape=SkeletonShape::Text { lines: 3 } />
                <Skeleton shape=SkeletonShape::Text { lines: 3 } />
            </div>
        </div>
    }
}

/// Links of a row. They sit above the stretched link of the title.
#[component]
fn RowTags(
    sketch: Sketch,
    applied: Option<String>,
    #[prop(optional)] inherit: bool,
) -> impl IntoView {
    let route = expect_context::<Route>();
    let applied = applied.unwrap_or_default();
    view! {
        <div class="vkp-sketch-meta" class:is-inherited=inherit>
            {row_tags(&sketch, Some(&applied))
                .into_iter()
                .map(|tag| view! {
                    <Link variant=LinkVariant::Standalone href=route.href(Page::List { tag: Some(tag.slug.into()) })>
                        {tag.label}
                    </Link>
                })
                .collect_view()}
            <span class="text-vk-caption">{format!("{} khung", sketch.sheets())}</span>
        </div>
    }
}

fn title_link(route: Route, sketch: &Sketch) -> impl IntoView + use<> {
    let page = Page::Sketch {
        id: sketch.id.into(),
        linear: false,
    };
    view! {
        <a id=format!("net-{}", sketch.id) class="vkp-sketch-link" href=route.href(page)>
            {sketch.title}
        </a>
    }
}

/// One piece as words on the page: no surface, border or shadow.
#[component]
fn Entry(
    sketch: Sketch,
    place: usize,
    level: HeadingLevel,
    #[prop(optional_no_strip)] applied: Option<String>,
    #[prop(optional)] large: bool,
) -> impl IntoView {
    let route = expect_context::<Route>();
    let bench = route.bench();
    let role = if large {
        TypeRole::Headline
    } else {
        TypeRole::Title
    };
    let art = picture(bench.pictures, place, &sketch);
    view! {
        <article class="vkp-sketch-entry" data-sketch=sketch.id>
            <div class="grid content-start gap-vk-2 min-w-0">
                <Heading level=level role=role>{title_link(route, &sketch)}</Heading>
                <p class="m-0 text-vk-body text-vk-on-surface-variant">{sketch.description}</p>
                <RowTags sketch=sketch applied=applied />
            </div>
            {art.map(|art| view! {
                <Picture art=art broken=bench.pictures == Pictures::Broken class="vkp-sketch-thumb" instead=|| () />
            })}
        </article>
    }
}

/// A · Mục lục.
#[component]
fn Index(list: &'static [Sketch]) -> impl IntoView {
    view! {
        <ol class="vkp-sketch-index" data-layout="a">
            {list.iter().enumerate().map(|(place, sketch)| view! {
                <li><Entry sketch=*sketch place=place level=HeadingLevel::H2 large=true /></li>
            }).collect_view()}
        </ol>
    }
}

/// B · Lưới thẻ.
#[component]
fn Grid(list: &'static [Sketch]) -> impl IntoView {
    let route = expect_context::<Route>();
    let pictures = route.bench().pictures;
    view! {
        <ol class="vkp-sketch-grid" data-layout="b">
            {list.iter().enumerate().map(|(place, sketch)| {
                let art = picture(pictures, place, sketch);
                view! {
                    <li>
                        <article class=format!("vkp-sketch-tile {}", surface(sketch.id)) data-sketch=sketch.id>
                            {art.map(|art| view! {
                                <Picture art=art broken=pictures == Pictures::Broken class="vkp-sketch-tile__art" instead=|| () />
                            })}
                            <div class="vkp-sketch-tile__words">
                                <Heading level=HeadingLevel::H2 role=TypeRole::Title>{title_link(route, sketch)}</Heading>
                                <p class="m-0 text-vk-body">{sketch.description}</p>
                                <RowTags sketch=*sketch applied=None inherit=true />
                            </div>
                        </article>
                    </li>
                }
            }).collect_view()}
        </ol>
    }
}

/// C · Bài mở đầu: the newest piece on a sheet of paper, the rest as rows.
#[component]
fn Lead(list: &'static [Sketch]) -> impl IntoView {
    let route = expect_context::<Route>();
    let pictures = route.bench().pictures;
    let (first, rest) = list.split_first()?;
    let opening = first.opening();
    let words = move || {
        view! {
            <p class="vkp-sketch-opening">{text(opening)}</p>
        }
        .into_any()
    };
    let art = picture(pictures, 0, first);
    let edges = first.sheets().saturating_sub(1).min(3);
    Some(view! {
        <div class="grid gap-vk-12" data-layout="c">
            <div class="vkp-sketch-stack">
                <article class=format!("vkp-sketch-lead {}", surface(first.id)) data-sketch=first.id data-region="lead">
                    <div class="grid content-start gap-vk-3 min-w-0">
                        <Heading level=HeadingLevel::H2 role=TypeRole::Display>{title_link(route, first)}</Heading>
                        <p class="m-0 text-vk-excerpt font-vk-reading">{first.description}</p>
                        <RowTags sketch=*first applied=None inherit=true />
                    </div>
                    {match art {
                        Some(art) => view! {
                            <Picture art=art broken=pictures == Pictures::Broken class="vkp-sketch-lead__art" instead=words />
                        }
                        .into_any(),
                        None => words(),
                    }}
                </article>
                {(1..=edges).map(|n| view! {
                    <div class=format!("vkp-sketch-edge {}", surface(first.id)) style=format!("--vkp-edge: {n}") aria-hidden="true"></div>
                }).collect_view()}
            </div>
            {(!rest.is_empty()).then(|| view! {
                <ol class="vkp-sketch-rows" data-region="entries">
                    {rest.iter().enumerate().map(|(n, sketch)| view! {
                        <li><Entry sketch=*sketch place=n + 1 level=HeadingLevel::H2 /></li>
                    }).collect_view()}
                </ol>
            })}
        </div>
    })
}

#[component]
fn Results(label: Option<&'static str>, slug: String, list: &'static [Sketch]) -> impl IntoView {
    let route = expect_context::<Route>();
    let all = route.href(Page::List { tag: None });
    let found = with_tag(list, &slug);
    let Some(label) = label.filter(|_| !found.is_empty()) else {
        return PanelContent::empty(
            EmptyKind::NoResults,
            "Không có Nét nào mang thẻ này",
            "Thẻ có thể đã đổi, hoặc bài mang thẻ này không còn trên Vink.",
            Vec::new(),
        )
        .ok()
        .map(|content| {
            view! {
                <StatePanel content=content heading=HeadingLevel::H2>
                    <LinkButton variant=ButtonVariant::Tonal href=all.clone()>"Xem mọi Nét"</LinkButton>
                </StatePanel>
            }
        })
        .into_any();
    };
    let count = found.len();
    view! {
        <section class="grid gap-vk-6" aria-labelledby=RESULTS data-region="results">
            <div class="flex flex-wrap items-center gap-x-vk-4 gap-y-vk-1">
                <h2 id=RESULTS tabindex="-1" class="vk-ui-heading vk-ui-type-headline m-0">{label}</h2>
                <p class="m-0 text-vk-body text-vk-on-surface-variant" role="status">{format!("{count} bài")}</p>
                <LinkButton variant=ButtonVariant::Text leading=IconName::Close href=all>"Bỏ lọc"</LinkButton>
            </div>
            <ol class="vkp-sketch-rows">
                {found.into_iter().enumerate().map(|(place, sketch)| view! {
                    <li><Entry sketch=sketch place=place level=HeadingLevel::H3 applied=Some(slug.clone()) /></li>
                }).collect_view()}
            </ol>
        </section>
    }
    .into_any()
}

/// Every tag with a readable piece, as links; the address carries the choice.
#[component]
fn TagSheet(
    open: RwSignal<bool>,
    list: &'static [Sketch],
    applied: Option<String>,
) -> impl IntoView {
    let route = expect_context::<Route>();
    let close = move || open.set(false);
    let row = move |tag: Option<Tag>, count: usize| {
        let slug = tag.map(|t| t.slug.to_owned());
        let here = slug == applied;
        view! {
            <li>
                <a
                    class="vkp-sketch-tag"
                    href=route.href(Page::List { tag: slug })
                    aria-current=here.then_some("true")
                    on:click=move |_| close()
                >
                    <span class="min-w-0 [overflow-wrap:anywhere]">{tag.map_or("Tất cả", |t| t.label)}</span>
                    {here.then(|| view! { <Icon name=IconName::Check size=IconSize::Small /> })}
                    <span class="vkp-sketch-tag__count">{format!("{count} bài")}</span>
                </a>
            </li>
        }
    };
    view! {
        <Dialog
            id=SHEET
            open=Signal::derive(move || open.get())
            title="Lọc thẻ"
            kind=DialogKind::Sheet
            focus_title=true
            dismiss=DismissPolicy::EscapeAndOutside
            on_dismiss=move |_| close()
            header_action=move || view! {
                <IconButton icon=IconName::Close label="Đóng lọc thẻ" surface=ActionSurface::Tonal on_press=move |()| close() />
            }
        >
            <ul class="vkp-sketch-tags">
                {row(None, list.len())}
                {tag_counts(list).into_iter().map(|(tag, count)| row(Some(tag), count)).collect_view()}
            </ul>
        </Dialog>
    }
}
