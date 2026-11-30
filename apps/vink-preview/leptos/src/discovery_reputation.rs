//! R1 LayoutSpec fixtures. This preview does not use the application API.
use leptos::prelude::*;
use vink_patterns::{Author, AuthorIdentity, ProfileLink, WorkCard};
use vink_ui::{
    AvatarSize, Button, ButtonVariant, ExpressiveShape, Heading, HeadingLevel, Icon, IconName,
    LoadingIndicator, SearchField, SearchVariant, ShapeMark, SupportingDetails, TooltipIconButton,
    TypeRole,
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
        name: name.into(),
        profile: Some(ProfileLink {
            href: format!("#{ENTRY}/profile"),
            handle: handle.into(),
        }),
        key: Some(handle.into()),
        published_at: "2026-11-27T08:00:00Z".into(),
        neutral: false,
    }
}

#[component]
fn SearchFixture() -> impl IntoView {
    let scope = RwSignal::new("all");
    let q = RwSignal::new("mưa".to_owned());
    let author_error = RwSignal::new(true);
    view! {
        <Heading level=HeadingLevel::H1 role=TypeRole::Headline>"Khám phá"</Heading>
        <SearchField id="rep-fixture-query" label="Tìm tác phẩm hoặc tác giả" name="q"
            variant=SearchVariant::Bar value=q on_input=move |input: vink_ui::TextInput| q.set(input.value) />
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
                    <Show when=move || scope.get() == "all">
                        <Button variant=ButtonVariant::Text on_press=move |_| scope.set("works")>"Xem tất cả"</Button>
                    </Show>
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
                    <Show when=move || scope.get() == "all">
                        <Button variant=ButtonVariant::Text on_press=move |_| scope.set("authors")>"Xem tất cả"</Button>
                    </Show>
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
            <div class="vk-ranking-primary">
                <div class="vk-ranking-metrics" role="group" aria-label="Chỉ số xếp hạng">
                    <button type="button" class="vk-ranking-choice" id="rep-fixture-rating"
                        aria-pressed=move || (board.get() == Board::Rating).to_string() on:click=move |_| board.set(Board::Rating)>
                        <Icon name=IconName::MilitaryTech /><span>"Đánh giá cao"</span>
                    </button>
                    <button type="button" class="vk-ranking-choice" id="rep-fixture-growth"
                        aria-pressed=move || (board.get() != Board::Rating).to_string() on:click=move |_| board.set(Board::Week)>
                        <Icon name=IconName::TrendingUp /><span>"Đang lên"</span>
                    </button>
                </div>
                <TooltipIconButton id="rep-fixture-help" label="Xếp hạng theo điểm được cộng đồng ghi nhận"
                    icon=IconName::Info />
            </div>
            <Show when=move || board.get() != Board::Rating>
                <div class="vk-ranking-period" role="group" id="rep-fixture-period" aria-label="Kỳ tăng trưởng">
                    { [(Board::Week, "Tuần này"), (Board::Month, "Tháng này")].into_iter().map(|(period, title)| view! {
                        <button type="button" class="vk-ranking-choice"
                            aria-pressed=move || (board.get() == period).to_string()
                            on:click=move |_| board.set(period)>{title}</button>
                    }).collect_view() }
                </div>
            </Show>
        </div>
        {move || board_rows(board.get())}
    }
}

fn board_rows(board: Board) -> impl IntoView {
    let rows = match board {
        Board::Rating => [
            ("Lục Bình", "luc-binh", "1.412", ""),
            (
                "Nguyễn Hoàng Thiên Phương Uyên Nhi",
                "nguyen-hoang-thien-phuong-uyen-nhi",
                "1.398",
                "",
            ),
        ],
        Board::Week => [
            ("Mây Tre", "may-tre", "1.377", "+8,0"),
            ("Lục Bình", "luc-binh", "1.412", "+4,8"),
        ],
        Board::Month => [
            ("Đông Hạ", "dong-ha", "1.402", "+15,2"),
            (
                "Nguyễn Hoàng Thiên Phương Uyên Nhi",
                "nguyen-hoang-thien-phuong-uyen-nhi",
                "1.398",
                "+13,6",
            ),
        ],
    };
    let growth_board = board != Board::Rating;
    view! {
        <div class="vk-rep-board" data-growth=growth_board.then_some("true")>
            <div class="vk-rep-board__header" aria-hidden="true">
                <span>"Hạng · Tác giả"</span>
                <span>"Điểm Vink"</span>
                {growth_board.then(|| view! { <span>"Tăng trưởng"</span> })}
            </div>
            <ol class="vk-rep-board__list" role="list" aria-label="Xếp hạng tác giả">
                {rows.into_iter().enumerate().map(|(index, (name, handle, score, growth))| {
                    view! {
                        <li class="vk-rep-board__row">
                            <span class="vk-rep-board__rank"><span class="vk-ui-visually-hidden">"Hạng "</span>{index+1}</span>
                            <AuthorIdentity author=author(name, handle) size=AvatarSize::Medium />
                            <dl class="vk-rep-board__values">
                                <div><dt>"Điểm Vink"</dt><dd>{score}</dd></div>
                                {growth_board.then(|| view! {
                                    <div><dt>"Tăng trưởng"</dt><dd class="vk-rep-growth"><Icon name=IconName::TrendingUp />{growth}</dd></div>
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
fn BoardStates() -> impl IntoView {
    let retrying = RwSignal::new(false);
    view! {
        <Heading level=HeadingLevel::H1 role=TypeRole::Headline>"Trạng thái bảng tác giả"</Heading>
        <div class="vk-rep-preview__section" role="status" aria-label="Đang tải bảng">
            <LoadingIndicator label="Đang tải bảng xếp hạng" />
        </div>
        <p role="status">"Chưa có tác giả trong bảng hiện hành."</p>
        <p role="alert">"Bảng kỳ này chưa đầy đủ."</p>
        <p role="alert">"Bảng xếp hạng tạm chưa sẵn sàng."</p>
        <p role="status">"Xếp hạng chưa mở."</p>
        <p role="alert">"Danh sách đã thay đổi. Vui lòng tải lại từ đầu."</p>
        <div class="vk-rep-preview__section" aria-label="Trạng thái cuối bảng">
            {board_rows(Board::Week)}
            <Show when=move || retrying.get() fallback=move || view! {
                <p role="alert">"Chưa tải thêm được tác giả."</p>
                <Button variant=ButtonVariant::Tonal on_press=move |_| retrying.set(true)>"Thử lại"</Button>
            }>
                <LoadingIndicator label="Đang tải thêm tác giả" />
            </Show>
        </div>
        <p role="status">"Đã hết bảng xếp hạng."</p>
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
            <section class="vk-rep-preview__section" id="rep-fixture-score" aria-label="Điểm Vink">
                <div class="vk-rep-preview__choices">
                    <ShapeMark shape=ExpressiveShape::Cookie icon=IconName::PenFlight glyph=true />
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Điểm Vink"</Heading>
                    {move || score.get().map(|value| view! { <strong>{value}</strong> })}
                </div>
                <Show when=move || score.get().is_none()>
                    <p role="alert">"Chưa tải được điểm lúc này."</p>
                    <Button variant=ButtonVariant::Tonal on_press=move |_| score.set(Some("1.287"))>"Thử lại"</Button>
                </Show>
                <SupportingDetails id="rep-fixture-score-details" summary="Điểm Vink là gì">
                    "Điểm ghi nhận của cộng đồng dành cho tác giả, bắt đầu từ 1.000."
                </SupportingDetails>
            </section>
        </Show>
        <section class="vk-rep-preview__section" aria-label="Tác phẩm công khai">
            <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Tác phẩm công khai"</Heading>
            <WorkCard title="Mưa tháng Mười một".into() author=author("Lục Bình", "luc-binh") href="#screen.reader/default" />
        </section>
    }
}
