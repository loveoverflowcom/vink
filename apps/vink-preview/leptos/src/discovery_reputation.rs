//! R1 LayoutSpec fixtures. This preview does not use the application API.
use leptos::prelude::*;
use vink_patterns::{Author, AuthorIdentity, ProfileLink, WorkCard};
use vink_ui::{
    AvatarSize, Button, ButtonVariant, ExpressiveShape, Heading, HeadingLevel, Icon, IconName,
    LoadingSize, LoadingVariant, LoadingView, SearchField, SearchVariant, ShapeMark, SkeletonShape,
    TooltipIconButton, TypeRole,
};

const ENTRY: &str = "composition.discovery-reputation";

pub fn specimen(id: &str, scenario: &str) -> Option<AnyView> {
    (id == ENTRY).then(|| {
        let content = match scenario {
            "search" => view! { <SearchFixture /> }.into_any(),
            "board-states" => view! { <BoardStates /> }.into_any(),
            "profile" => view! { <ProfileFixture /> }.into_any(),
            _ => view! { <BoardFixture /> }.into_any(),
        };
        view! {
            <div class="vk-rep-preview" data-fixture="discovery-reputation-r1">
                <p class="vk-rep-preview__label">"Fixture minh họa · LayoutSpec R1"</p>
                {content}
            </div>
        }
        .into_any()
    })
}

fn author(name: &str, handle: &str) -> Author {
    Author {
        image: Default::default(),
        name: name.into(),
        profile: Some(ProfileLink {
            href: format!("#{ENTRY}/profile"),
            handle: handle.into(),
        }),
        key: Some(handle.into()),
        published_at: "2026-11-27T08:00:00Z".into(),
        neutral: false,
        is_moderator: false,
    }
}

#[component]
fn SearchFixture() -> impl IntoView {
    let scope = RwSignal::new("all");
    let q = RwSignal::new("mưa".to_owned());
    let author_error = RwSignal::new(true);
    view! {
        <h1 class="vk-ui-visually-hidden">"Tìm kiếm"</h1>
        <div class="vk-rep-preview__search">
            <SearchField id="rep-fixture-query" label="Tìm tác phẩm hoặc tác giả" name="q"
                variant=SearchVariant::Bar value=q on_input=move |input: vink_ui::TextInput| q.set(input.value)
                leading=|| view! { <span class="vk-ui-icon-button" aria-hidden="true"><Icon name=IconName::ArrowBack /></span> } />
        </div>
        <div class="vk-rep-preview__choices" role="group" aria-label="Phạm vi tìm kiếm">
            { [("all", "Tất cả"), ("works", "Tác phẩm"), ("authors", "Tác giả")].into_iter().map(|(id, label)| view! {
                <button type="button" class=ButtonVariant::Tonal.classes()
                    aria-pressed=move || (scope.get() == id).to_string()
                    on:click=move |_| scope.set(id)>{label}</button>
            }).collect_view() }
        </div>
        <Show when=move || scope.get() != "authors" && !q.with(|q| q.trim().is_empty())>
            <section class="vk-rep-preview__section" aria-label="Tác phẩm">
                <div class="vk-rep-preview__choices">
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Tác phẩm"</Heading>
                </div>
                <WorkCard title="Mưa tháng Mười một".into() author=author("Lục Bình", "luc-binh") href="#screen.reader/default" />
            </section>
        </Show>
        <Show when=move || scope.get() == "authors" || (scope.get() == "all" && !q.with(|q| q.trim().is_empty()))>
            <section class="vk-rep-preview__section" aria-label="Tác giả">
                <div class="vk-rep-preview__choices">
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title>
                        {move || if q.with(|q| q.trim().is_empty()) { "Tác giả đề xuất" } else { "Tác giả" }}
                    </Heading>
                </div>
                <Show when=move || !author_error.get() || q.with(|q| q.trim().is_empty())
                    fallback=move || view! {
                        <p role="alert">"Chưa tải được nhóm Tác giả."</p>
                        <Button variant=ButtonVariant::Tonal on_press=move |_| author_error.set(false)>"Thử lại"</Button>
                    }>
                    <div class="vk-rep-preview__choices">
                        <AuthorIdentity author=author("Vũ Mưa", "vu-mua") />
                        <Button variant=ButtonVariant::Tonal>"Theo dõi"</Button>
                    </div>
                    <p>"Chưa có tác phẩm công khai"</p>
                </Show>
            </section>
        </Show>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Board {
    Rating,
    Week,
    Month,
}

#[component]
fn BoardFixture() -> impl IntoView {
    let board = RwSignal::new(Board::Rating);
    view! {
        <Heading level=HeadingLevel::H1 role=TypeRole::Headline>"Xếp hạng tác giả"</Heading>
        <div class="vk-ranking-controls">
            <div class="vk-ranking-metrics" role="group" aria-label="Chỉ số xếp hạng">
                <vink_ui::PlainTooltip id="rep-fixture-growth-tooltip" text=Signal::stored("Theo tăng trưởng".to_owned()) compact=true prefer_above=true>
                    <button type="button" class="vk-ranking-choice" id="rep-fixture-growth" aria-describedby="rep-fixture-growth-tooltip"
                        aria-pressed=move || (board.get() != Board::Rating).to_string() on:click=move |_| board.set(Board::Week)>
                        <Icon name=IconName::TrendingUp /><span>"Đang lên"</span>
                    </button>
                </vink_ui::PlainTooltip>
                <vink_ui::PlainTooltip id="rep-fixture-rating-tooltip" text=Signal::stored("Theo Ấn hiện tại".to_owned()) compact=true>
                    <button type="button" class="vk-ranking-choice" id="rep-fixture-rating" aria-describedby="rep-fixture-rating-tooltip"
                        aria-pressed=move || (board.get() == Board::Rating).to_string() on:click=move |_| board.set(Board::Rating)>
                        <Icon name=IconName::MilitaryTech /><span>"Đánh giá cao"</span>
                    </button>
                </vink_ui::PlainTooltip>
            </div>
            <Show when=move || board.get() != Board::Rating>
                <div class="vk-ranking-period-row">
                    <div class="vk-ranking-period" role="group" id="rep-fixture-period" aria-label="Kỳ tăng trưởng">
                        { [(Board::Week, "Tuần này"), (Board::Month, "Tháng này")].into_iter().map(|(period, title)| view! {
                            <button type="button" class="vk-ranking-choice"
                                aria-pressed=move || (board.get() == period).to_string()
                                on:click=move |_| board.set(period)>{title}</button>
                        }).collect_view() }
                    </div>
                    <TooltipIconButton id="rep-fixture-growth-help" icon=IconName::InfoOutline
                        label="Giải thích điểm Tăng trưởng"
                        tooltip="Điểm ghi nhận từ Thấm và Ưng trong kỳ đang xem, không phải mức tăng của Ấn hay phần trăm."
                        touch_disclosure=true compact=true prefer_above=true fallback_dialog=true />
                </div>
            </Show>
        </div>
        {move || board_rows(board.get())}
    }
}

fn board_rows(board: Board) -> impl IntoView {
    let rows: Vec<(
        usize,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    )> = match board {
        Board::Rating => vec![
            (1, "Lục Bình", "luc-binh", "12.450", ""),
            (
                2,
                "Nguyễn Hoàng Thiên Phương Uyên Nhi Trường Giang",
                "nguyen-hoang-thien-phuong-uyen-nhi-truong-giang",
                "1.398",
                "",
            ),
            (100, "Sương Mai", "suong-mai-100", "980", ""),
        ],
        Board::Week => vec![
            (1, "Mây Tre", "may-tre", "12.450", "+8,0"),
            (2, "Lục Bình", "luc-binh", "980", "+0,8"),
        ],
        Board::Month => vec![
            (1, "Đông Hạ", "dong-ha", "1.402", "+15,2"),
            (
                2,
                "Nguyễn Hoàng Thiên Phương Uyên Nhi Trường Giang",
                "nguyen-hoang-thien-phuong-uyen-nhi-truong-giang",
                "12.450",
                "+124,8",
            ),
            (100, "Sương Mai", "suong-mai-100", "980", "+0,8"),
        ],
    };
    let growth_board = board != Board::Rating;
    view! {
        <div class="vk-rep-board" data-growth=growth_board.then_some("true")>
            <div class="vk-rep-board__header" aria-hidden="true">
                <span class="vk-rep-board__header-score">"Ấn"</span>
                {growth_board.then(|| view! { <span class="vk-rep-board__header-growth">"Tăng trưởng"</span> })}
            </div>
            <ol class="vk-rep-board__list" role="list" aria-label="Xếp hạng tác giả">
                {rows.into_iter().map(|(rank, name, handle, score, growth)| {
                    view! {
                        <li class="vk-rep-board__row">
                            <span class="vk-rep-board__rank"><span class="vk-ui-visually-hidden">"Hạng "</span>{rank}</span>
                            <AuthorIdentity author=author(name, handle) size=AvatarSize::Medium />
                            <dl class="vk-rep-board__values">
                                <div><dt>"Ấn"</dt><dd>{score}</dd></div>
                                {growth_board.then(|| view! {
                                    <div><dt>"Tăng trưởng"</dt><dd class="vk-rep-growth">{growth}</dd></div>
                                })}
                            </dl>
                        </li>
                    }
                }).collect_view()}
            </ol>
        </div>
    }
}

#[component]
fn BoardLoading() -> impl IntoView {
    view! {
        <span role="status" class="w-full">
            <span class="vk-ui-visually-hidden">"Đang tải bảng xếp hạng"</span>
            <LoadingView variant=LoadingVariant::Shimmer(SkeletonShape::ListItem) />
        </span>
    }
}

#[component]
fn BoardRetry(message: &'static str, #[prop(optional)] footer: bool) -> impl IntoView {
    let retrying = RwSignal::new(false);
    view! {
        <div class="vk-rep-board__state" data-footer=footer.then_some("true")>
            <Show when=move || retrying.get() fallback=move || view! {
                <p role="status">{message}</p>
                <Button variant=ButtonVariant::Tonal on_press=move |_| retrying.set(true)>"Thử lại"</Button>
            }>
                {if footer {
                    view! { <LoadingView size=LoadingSize::Lg label="Đang tải thêm tác giả" /> }.into_any()
                } else {
                    view! { <BoardLoading /> }.into_any()
                }}
            </Show>
        </div>
    }
}

#[component]
fn BoardStates() -> impl IntoView {
    view! {
        <Heading level=HeadingLevel::H1 role=TypeRole::Headline>"Trạng thái bảng tác giả"</Heading>
        <div class="vk-rep-board__state">
            <BoardLoading />
        </div>
        <div class="vk-rep-board__state"><p role="status">"Chưa có tác giả trong bảng hiện hành."</p></div>
        <BoardRetry message="Bảng kỳ này chưa đầy đủ." />
        <BoardRetry message="Bảng xếp hạng tạm chưa sẵn sàng." />
        <div class="vk-rep-board__state"><p role="status">"Xếp hạng chưa mở."</p></div>
        <div class="vk-rep-preview__section" aria-label="Trạng thái cuối bảng">
            {board_rows(Board::Week)}
            <BoardRetry message="Chưa tải thêm được tác giả." footer=true />
        </div>
        <div class="vk-rep-board__state" data-footer="true"><p role="status">"Đã hết bảng xếp hạng."</p></div>
    }
}

#[component]
fn ProfileFixture() -> impl IntoView {
    let score = RwSignal::new(None::<&'static str>);
    let terminal = RwSignal::new(false);
    view! {
        <Heading level=HeadingLevel::H1 role=TypeRole::Headline>"Hồ sơ tác giả"</Heading>
        <AuthorIdentity author=author("Lục Bình", "luc-binh") />
        <div class="vk-rep-preview__choices" role="group" aria-label="Trạng thái fixture hồ sơ">
            <Button variant=ButtonVariant::Tonal on_press=move |_| { score.set(None); terminal.set(false); }>"Lỗi tạm thời"</Button>
            <Button variant=ButtonVariant::Tonal on_press=move |_| terminal.set(true)>"Khối ẩn"</Button>
        </div>
        <Show when=move || !terminal.get()>
            <section class="vk-rep-preview__section" id="rep-fixture-score" aria-label="Ấn">
                <div class="vk-rep-preview__choices">
                    <ShapeMark shape=ExpressiveShape::Cookie icon=IconName::PenFlight glyph=true />
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Ấn"</Heading>
                    {move || score.get().map(|value| view! { <strong>{value}</strong> })}
                </div>
                <Show when=move || score.get().is_none()>
                    <p role="alert">"Chưa tải được điểm lúc này."</p>
                    <Button variant=ButtonVariant::Tonal on_press=move |_| score.set(Some("1.287"))>"Thử lại"</Button>
                </Show>
                <TooltipIconButton id="rep-fixture-an-help" icon=IconName::Info label="Giới thiệu về Ấn"
                    tooltip="Ấn từ Thấm và Ưng. Mốc đầu: 1.000."
                    touch_disclosure=true compact=true />
            </section>
        </Show>
        <section class="vk-rep-preview__section" aria-label="Tác phẩm công khai">
            <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Tác phẩm công khai"</Heading>
            <WorkCard title="Mưa tháng Mười một".into() author=author("Lục Bình", "luc-binh") href="#screen.reader/default" />
        </section>
    }
}
