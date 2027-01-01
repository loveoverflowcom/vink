//! `/system/analytics` (#1030): the site-wide figures of `GET /staff/analytics/overview`.
//!
//! Layout: [LayoutSpec Thống kê](../../../../docs/domains/moderation/admin-layout-spec.md). Three
//! tabs over one overview; only the chosen tab's blocks are built. A number is written only when
//! its state carries one ([`super::analytics`]); every other state is the dictionary's words.
//! The period and the tab live in this page only: no URL parameter and no browser storage. The
//! numbers live in the signed-in shell, so ending the session or losing the seat removes them.

use leptos::prelude::*;
use vink_ui::{
    ActionState, ChoiceOption, Heading, HeadingLevel, Icon, IconButton, IconName, IconSize,
    InlineNotice, Link, LinkTarget, LinkVariant, LoadingView, RadioGroup, RadioVariant,
    RecoveryAction, RecoveryIntent, Stack, Surface, SurfaceTone, TabItem, Tabs, Text, TextTone,
    Tone, TypeRole,
};

use super::analytics::{
    AnalyticsTab, BlockNotes, Cell, ChangeLine, MEMBERS_NOTES, Reader, SEARCH_NOTES, Settle, Shown,
    SwitchedOff, TOP_NOTE, ZERO_SAMPLE, change_line, content_statuses, count_shown, coverage_line,
    day_cell, days_summary, group_cell, group_label, group_table_shown, members_statuses, percent,
    period_label, period_line, rate_sample, rate_shown_or, responses_statuses, return_notes,
    search_notes, search_statuses, top_cell, top_notes, top_table_shown, top_title, vietnam_day,
    views_statuses,
};
use crate::api::analytics::{
    self as wire, ContentBlock, Count, Day, MembersBlock, Overview, Period, Rate, ResponsesBlock,
    SearchBlock, State, Status, Table, TrafficLink, ViewsBlock,
};
use crate::session::AdminSession;

/// A day series this short is open from the start; a longer one waits for the reader.
const OPEN_DAYS: usize = 7;

#[component]
pub fn AnalyticsPage() -> impl IntoView {
    let session = AdminSession::get();
    let reader = RwSignal::new(Reader::default());

    let read = move || {
        let Some(scope) = session.scope() else {
            return;
        };
        let mut ticket = None;
        reader.update(|r| ticket = Some(r.begin(scope)));
        let Some(ticket) = ticket else { return };
        leptos::task::spawn_local(async move {
            let reply = wire::read_overview(ticket.period).await;
            if reader.is_disposed() {
                return;
            }
            let scope = session.scope();
            if !reader.with_untracked(|r| r.accepts(&ticket, scope.as_deref())) {
                return;
            }
            let mut settled = Settle::Stale;
            reader.update(|r| settled = r.settle(&ticket, scope.as_deref(), reply));
            if let Settle::EndsSession(failure) = settled {
                session.refused(&failure);
            }
        });
    };
    read();

    let options = Period::ALL
        .into_iter()
        .map(|period| ChoiceOption::new(period.key(), period_label(period)))
        .collect::<Vec<_>>();
    let selected = Signal::derive(move || Some(reader.with(|r| r.period().key().to_owned())));
    let reading = Signal::derive(move || reader.with(Reader::reading));
    // The blocks are rebuilt only when the overview shown changes, not when a read starts or
    // fails, so a re-read keeps the figures (and focus on the traffic link) in place.
    let shown = Memo::new(move |_| reader.with(|r| r.shown().cloned()));
    let read_state = Signal::derive(move || {
        if reading.get() {
            ActionState::pending("Đang đọc")
        } else {
            ActionState::Enabled
        }
    });
    let tab = RwSignal::new(AnalyticsTab::default());
    // While another period is read nothing is shown yet; the tabs keep the place they had.
    let off = Memo::new(move |before: Option<&Option<SwitchedOff>>| {
        shown.with(|overview| match overview {
            Some(overview) => SwitchedOff::whole(overview),
            None => before.cloned().flatten(),
        })
    });
    // No tabs over nothing: neither when one notice replaces every number, nor after a first read
    // that failed.
    let tabbed = Memo::new(move |_| {
        off.with(Option::is_none) && reader.with(|r| r.shown().is_some() || r.reading())
    });
    let tabs = AnalyticsTab::ALL
        .map(|tab| TabItem::new(tab, tab.id(), "analytics-panel", tab.label()).icon(tab.icon()))
        .to_vec();

    view! {
        <section id="analytics-page" class="vk-admin-page" aria-labelledby="admin-page-title">
            <header id="analytics-header" class="vk-admin-page__header">
                <vink_ui::BackLink href="/system" label="Hệ thống" attr:id="analytics-back" />
                <div class="vk-admin-page__header vk-admin-page__header--action">
                    <div id="analytics-heading" class="vk-admin-focus-anchor" tabindex="-1">
                        <Heading level=HeadingLevel::H1 id="admin-page-title">"Thống kê"</Heading>
                    </div>
                    <IconButton
                        id="analytics-read"
                        icon=IconName::Refresh
                        label="Đọc lại số liệu"
                        state=read_state
                        on_press=move |()| read()
                    />
                </div>
                <Text role=TypeRole::Body tone=TextTone::Muted>
                    "Số tổng hợp toàn site, không gắn với người đọc hay một bài. Giờ Việt Nam (UTC+7)."
                </Text>
            </header>

            <div id="analytics-controls" class="vk-admin-analytics__controls">
                <RadioGroup
                    id="analytics-period"
                    legend="Kỳ"
                    legend_hidden=true
                    options=options
                    value=selected
                    variant=RadioVariant::Segmented
                    on_change=Callback::new(move |raw: String| {
                        let Some(period) = Period::parse(&raw) else { return };
                        let mut changed = false;
                        reader.update(|r| changed = r.select(period));
                        if changed {
                            read();
                        }
                    })
                />
                <div id="analytics-period-facts" class="vk-admin-analytics__facts" role="status" aria-live="polite"
                    data-period=move || reader.with(|r| r.period().key())
                    data-reading=move || if reading.get() { "true" } else { "false" }>
                    {move || reader.with(|r| {
                        let label = period_label(r.period());
                        match (r.shown(), r.reading()) {
                            (None, true) => view! {
                                <p class="vk-admin-analytics__reading">
                                    <LoadingView />
                                    <span class="vk-ui-visually-hidden">{format!("Đang đọc số liệu {label}…")}</span>
                                </p>
                            }.into_any(),
                            (Some(overview), reading) => {
                                let line = period_line(overview);
                                view! {
                                    <p id="analytics-period-days" class="vk-admin-analytics__days">
                                        <span class="vk-ui-visually-hidden">{format!("{label}: ")}</span>
                                        {line.days}
                                    </p>
                                    <p id="analytics-period-compared" class="vk-admin-analytics__compared">{line.compared}</p>
                                    {reading.then(|| view! {
                                        <p class="vk-ui-visually-hidden">{format!("Đang đọc lại số liệu {label}…")}</p>
                                    })}
                                }.into_any()
                            }
                            (None, false) => view! {
                                <p>{format!("Chưa có số liệu {label}.")}</p>
                            }.into_any(),
                        }
                    })}
                </div>
            </div>

            <div id="analytics-problem" class="vk-admin-analytics__problem">
                {move || reader.with(|r| r.failure().map(|failure| {
                    let kept = if r.shown().is_some() {
                        " Số bên dưới là của lần đọc trước."
                    } else {
                        ""
                    };
                    view! {
                        <InlineNotice tone=Tone::Error
                            title="Chưa đọc được số liệu Thống kê"
                            message=format!("{}{kept}", failure.message())
                            action=RecoveryAction { intent: RecoveryIntent::Retry, label: "Thử lại".into() }
                            on_recover=Callback::new(move |_| read()) />
                    }
                }))}
            </div>

            <Show when=move || tabbed.get()>
                <Tabs
                    id="analytics-tabs"
                    class="vk-admin-tabs"
                    label="Nhóm số liệu"
                    items=tabs.clone()
                    selected=tab
                    on_select=move |chosen| tab.set(chosen)
                />
            </Show>
            <div id="analytics-panel"
                role=move || tabbed.get().then_some("tabpanel")
                aria-labelledby=move || tabbed.get().then(|| tab.get().id())>
                {move || shown.get().map(|overview| view! { <Blocks overview tab=tab.get() /> })}
            </div>
        </section>
    }
}

/// The blocks of one tab, or one notice when every number of the tab is switched off for one reason.
#[component]
fn Blocks(overview: Overview, tab: AnalyticsTab) -> impl IntoView {
    // Without tabs the page is off as a whole, whichever tab was open before.
    let whole = SwitchedOff::whole(&overview);
    let traffic_here = whole.is_some() || tab == AnalyticsTab::Works;
    let off = whole.or_else(|| SwitchedOff::tab(&overview, tab));
    let Overview {
        period,
        last_day,
        views,
        content,
        responses,
        members,
        search,
        traffic,
        ..
    } = overview;
    let blocks = match (off, tab) {
        (Some(off), _) => view! {
            <div id="analytics-off" data-reason=off.reason_key()>
                <InlineNotice tone=Tone::Warning title=off.title() message=off.message() />
            </div>
            {traffic_here.then(|| view! { <Traffic traffic /> })}
        }
        .into_any(),
        (None, AnalyticsTab::Works) => view! {
            <ViewsSection last_day=last_day.clone() block=views />
            <ContentSection last_day block=content />
            <Traffic traffic />
        }
        .into_any(),
        (None, AnalyticsTab::Community) => view! {
            <ResponsesSection last_day=last_day.clone() block=responses />
            <MembersSection period last_day block=members />
        }
        .into_any(),
        (None, AnalyticsTab::Search) => {
            view! { <SearchSection last_day block=search /> }.into_any()
        }
    };
    view! {
        <div id="analytics-blocks" class="vk-admin-analytics" data-period=period.key()>{blocks}</div>
    }
}

#[component]
fn ViewsSection(last_day: String, block: ViewsBlock) -> impl IntoView {
    let off = SwitchedOff::of(views_statuses(&block));
    let notes = BlockNotes::new(
        &last_day,
        [
            &block.site.status,
            &block.by_form.status,
            &block.by_theme.status,
        ],
    );
    let site = block.site.shown();
    let site_state = block.site.status.state;
    let shared = notes.shared().to_vec();
    view! {
        <Block id="analytics-views" title="Lượt xem" shared off>
            <dl class="vk-admin-metrics">
                <CountTile id="analytics-views-site" name="Lượt xem toàn site" count=block.site unit="lượt"
                    notes=notes.clone() hero=true />
            </dl>
            <div class="vk-admin-analytics__pair">
                <GroupTable id="analytics-views-form" name="Theo thể loại" head="Thể loại" table=block.by_form
                    site=site empty="Chưa có nhóm nào có lượt xem" notes=notes.clone() />
                <GroupTable id="analytics-views-theme" name="Theo chủ đề" head="Chủ đề" table=block.by_theme
                    site=None empty="Chưa tác phẩm nào có chủ đề" notes
                    note="Một tác phẩm có thể mang nhiều chủ đề, nên các dòng không cộng thành tổng." />
            </div>
            <div class="vk-admin-analytics__folds">
                <Days days=block.days site=site_state />
                <Method id="analytics-views-method">
                    <p>"Phân loại theo bản đang công khai của mỗi tác phẩm, áp cho cả các ngày trước đó."</p>
                </Method>
            </div>
        </Block>
    }
}

#[component]
fn ContentSection(last_day: String, block: ContentBlock) -> impl IntoView {
    let statuses = content_statuses(&block);
    let off = SwitchedOff::of(statuses.iter().copied());
    let notes = BlockNotes::new(&last_day, statuses);
    let coverage = coverage_line(&block.excluded_works);
    let shared = notes.shared().to_vec();
    view! {
        <Block id="analytics-content" title="Nội dung" shared off>
            <dl class="vk-admin-metrics">
                <CountTile id="analytics-content-new-works" name="Tác phẩm mới" count=block.new_works
                    notes=notes.clone() extra=coverage />
                <CountTile id="analytics-content-new-authors" name="Tác giả có tác phẩm mới" count=block.new_authors
                    notes=notes.clone() />
                <CountTile id="analytics-content-old-works" name="Bài cũ còn được đọc" count=block.old_works_viewed
                    unit="bài" notes=notes.clone() />
                <CountTile id="analytics-content-old-views" name="Lượt xem bài cũ" count=block.old_works_views
                    unit="lượt" notes />
            </dl>
        </Block>
    }
}

#[component]
fn ResponsesSection(last_day: String, block: ResponsesBlock) -> impl IntoView {
    let statuses = responses_statuses(&block);
    let off = SwitchedOff::of(statuses.iter().copied());
    let notes = BlockNotes::new(&last_day, statuses);
    let shared = notes.shared().to_vec();
    view! {
        <Block id="analytics-responses" title="Phản hồi" shared off>
            <dl class="vk-admin-metrics">
                <CountTile id="analytics-responses-roots" name="Nhận xét gốc còn công khai"
                    count=block.root_comments notes=notes.clone() />
                <CountTile id="analytics-responses-replies" name="Phản hồi còn công khai"
                    count=block.replies notes=notes.clone() />
            </dl>
            <div class="vk-admin-analytics__current">
                <p class="vk-admin-summary">{TOP_NOTE}</p>
                <div class="vk-admin-analytics__pair">
                    <TopTable id="analytics-responses-top-endorsed" name="Top Thấm" head="Thấm"
                        table=block.top_endorsed empty="Chưa tác phẩm nào có Thấm" notes=notes.clone() />
                    <TopTable id="analytics-responses-top-commented" name="Top nhận xét công khai" head="Nhận xét"
                        table=block.top_commented empty="Chưa tác phẩm nào có nhận xét công khai" notes />
                </div>
            </div>
        </Block>
    }
}

#[component]
fn MembersSection(period: Period, last_day: String, block: MembersBlock) -> impl IntoView {
    let statuses = members_statuses(&block);
    let off = SwitchedOff::of(statuses.iter().copied());
    let notes = BlockNotes::new(&last_day, statuses);
    let shared = notes.shared().to_vec();
    let returns = [
        ("analytics-members-return-1", "1 ngày", block.return_day_1),
        ("analytics-members-return-7", "7 ngày", block.return_day_7),
        ("analytics-members-return-30", "30 ngày", block.return_day_30),
    ]
    .map(|(id, name, rate)| {
        let lines = return_notes(period, &rate, &notes);
        view! { <RateTile id name rate unit="người-ngày" empty="Không có cohort trong kỳ" notes=lines /> }
    })
    .collect_view();
    let contributors = [
        ("analytics-members-dau", "1 ngày", block.contributors_day),
        ("analytics-members-wau", "7 ngày", block.contributors_week),
        ("analytics-members-mau", "30 ngày", block.contributors_month),
    ]
    .map(|(id, name, count)| view! { <CountTile id name count unit="người" notes=notes.clone() /> })
    .collect_view();
    view! {
        <Block id="analytics-members" title="Thành viên" shared off>
            <div class="vk-admin-analytics__rows">
                <MetricRow id="analytics-members-accounts-row" title="Tài khoản mới">
                    <CountTile id="analytics-members-new-accounts" name="Trong kỳ" count=block.new_accounts notes />
                </MetricRow>
                <MetricRow id="analytics-members-contributors-row" title="Người đóng góp trong">{contributors}</MetricRow>
                <MetricRow id="analytics-members-returns-row" title="Quay lại đóng góp sau">{returns}</MetricRow>
            </div>
            <div class="vk-admin-analytics__folds">
                <Method id="analytics-members-method">
                    {MEMBERS_NOTES.map(|note| view! { <p>{note}</p> })}
                </Method>
            </div>
        </Block>
    }
}

/// One named row of numbers that read on from its title (“Người đóng góp trong” “7 ngày”).
#[component]
fn MetricRow(id: &'static str, title: &'static str, children: Children) -> impl IntoView {
    view! {
        <div class="vk-admin-analytics__row">
            <Heading level=HeadingLevel::H3 id=id>{title}</Heading>
            <dl class="vk-admin-metrics" aria-labelledby=id>{children()}</dl>
        </div>
    }
}

#[component]
fn SearchSection(last_day: String, block: SearchBlock) -> impl IntoView {
    let statuses = search_statuses(&block);
    let off = SwitchedOff::of(statuses.iter().copied());
    let notes = BlockNotes::new(&last_day, statuses);
    let lines = search_notes(&block.empty_results.status, &notes);
    let shared = notes.shared().to_vec();
    view! {
        <Block id="analytics-search" title="Tìm kiếm" shared off>
            <div class="vk-admin-analytics__pair">
                <dl class="vk-admin-metrics">
                    <RateTile id="analytics-search-empty" name="Không có kết quả" rate=block.empty_results.clone()
                        unit="lượt tìm" notes=lines />
                    <CountTile id="analytics-search-dropped" name="Mẫu bị mất" count=block.dropped_samples.clone()
                        unit="mẫu" notes />
                </dl>
                <SearchGroups search=block />
            </div>
            <div class="vk-admin-analytics__folds">
                <Method id="analytics-search-method">
                    {SEARCH_NOTES.map(|note| view! { <p>{note}</p> })}
                </Method>
            </div>
        </Block>
    }
}

/// Q09: the way to the provider's dashboard, only when the server names one.
#[component]
fn Traffic(traffic: TrafficLink) -> impl IntoView {
    traffic.https_url().map(str::to_owned).map(|url| view! {
        <section id="analytics-traffic" aria-labelledby="analytics-traffic-title">
            <Surface tone=SurfaceTone::Low padding=vink_ui::Space::S6 radius=vink_ui::Radius::Lg>
                <div class="vk-admin-analytics__traffic">
                    <div>
                        <Heading level=HeadingLevel::H2 role=TypeRole::Title id="analytics-traffic-title">"Traffic"</Heading>
                        <p class="vk-admin-summary">"Traffic thô của nhà cung cấp, không phải số độc giả."</p>
                    </div>
                    <Link href=url target=LinkTarget::NewTab variant=LinkVariant::Standalone>"Mở dashboard traffic"</Link>
                </div>
            </Surface>
        </section>
    })
}

/// A titled card. The freshness its numbers share sits beside the title. When all of them are
/// switched off for one reason, that reason replaces them.
#[component]
fn Block(
    id: &'static str,
    title: &'static str,
    shared: Vec<String>,
    off: Option<SwitchedOff>,
    children: Children,
) -> impl IntoView {
    let heading = format!("{id}-title");
    let labelled_by = heading.clone();
    let reason = off.as_ref().map(SwitchedOff::reason_key);
    view! {
        <section id=id class="vk-admin-analytics__block" aria-labelledby=labelled_by
            data-off=reason>
            <Surface tone=SurfaceTone::Low padding=vink_ui::Space::S6 radius=vink_ui::Radius::Lg>
                <Stack gap=vink_ui::Space::S6>
                    <div class="vk-admin-analytics__head">
                        <Heading level=HeadingLevel::H2 role=TypeRole::Title id=heading>{title}</Heading>
                        {(off.is_none() && !shared.is_empty()).then(|| view! {
                            <div class="vk-admin-analytics__fresh">
                                {shared.into_iter().map(|line| view! { <p class="vk-admin-summary">{line}</p> }).collect_view()}
                            </div>
                        })}
                    </div>
                    {match off {
                        Some(off) => view! {
                            <div class="vk-admin-analytics__off">
                                <p class="vk-admin-metric__value" data-kind="label">{off.title()}</p>
                                <p class="vk-admin-summary">{off.message()}</p>
                            </div>
                        }.into_any(),
                        None => children().into_any(),
                    }}
                </Stack>
            </Surface>
        </section>
    }
}

/// A disclosure at the foot of a block, drawn like “Thông tin đối chiếu”.
#[component]
fn Fold(
    id: &'static str,
    title: &'static str,
    #[prop(optional)] open: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <details id=id class="vk-admin-ref" open=open>
            <summary class="vk-admin-ref__summary">
                <span>{title}</span>
                <Icon name=IconName::ExpandMore />
            </summary>
            {children()}
        </details>
    }
}

/// How the numbers of a block are counted.
#[component]
fn Method(id: &'static str, children: Children) -> impl IntoView {
    view! {
        <Fold id title="Cách tính">
            <div class="vk-admin-analytics__method">{children()}</div>
        </Fold>
    }
}

/// The value line of a tile: digits and unit, or the state's words in the number's place.
fn value_line(shown: &Shown) -> AnyView {
    match shown {
        Shown::Number { text, unit, .. } => view! {
            <dd class="vk-admin-metric__value" data-kind="number">
                <span class="vk-admin-metric__number">{text.clone()}</span>
                {(!unit.is_empty()).then(|| view! { " "<span class="vk-admin-metric__unit">{unit.clone()}</span> })}
            </dd>
        }
        .into_any(),
        Shown::Label(label) => view! {
            <dd class="vk-admin-metric__value" data-kind="label">{*label}</dd>
        }
        .into_any(),
    }
}

fn note_lines(lines: Vec<String>) -> impl IntoView {
    lines
        .into_iter()
        .map(|line| view! { <dd class="vk-admin-metric__note">{line}</dd> })
        .collect_view()
}

fn change_view(line: ChangeLine) -> impl IntoView {
    view! {
        <dd class="vk-admin-metric__change">
            {line.direction.map(|way| view! { <Icon name=way.icon() size=IconSize::Small /> })}
            <span>{line.text}</span>
        </dd>
    }
}

#[component]
fn CountTile(
    id: &'static str,
    name: &'static str,
    count: Count,
    /// Empty when the name already says what is counted.
    #[prop(default = "")]
    unit: &'static str,
    notes: BlockNotes,
    /// The page's main number: larger, and its change names what it is compared with.
    #[prop(optional)]
    hero: bool,
    /// One more note line under the number (the coverage of new works).
    #[prop(optional_no_strip)]
    extra: Option<String>,
) -> impl IntoView {
    let shown = count_shown(&count, unit);
    let change = change_line(&count, hero);
    view! {
        <div id=id class="vk-admin-metric" data-state=count.status.state.key()
            data-hero=hero.then_some("true")
            data-value=shown.value().map(|v| v.to_string())>
            <dt class="vk-admin-metric__name">{name}</dt>
            {value_line(&shown)}
            {change.map(change_view)}
            {extra.map(|line| view! { <dd class="vk-admin-metric__note" data-note="coverage">{line}</dd> })}
            {note_lines(notes.of(&count.status))}
        </div>
    }
}

#[component]
fn RateTile(
    id: &'static str,
    name: &'static str,
    rate: Rate,
    unit: &'static str,
    /// The words in the number's place when the sample is 0.
    #[prop(default = ZERO_SAMPLE)]
    empty: &'static str,
    notes: Vec<String>,
) -> impl IntoView {
    let shown = rate_shown_or(&rate, empty);
    let sample = rate_sample(&rate, unit);
    let (numerator, denominator) = rate.shown().unzip();
    view! {
        <div id=id class="vk-admin-metric" data-state=rate.status.state.key()
            data-numerator=numerator.map(|v| v.to_string())
            data-denominator=denominator.map(|v| v.to_string())>
            <dt class="vk-admin-metric__name">{name}</dt>
            {value_line(&shown)}
            {sample.map(|line| view! { <dd class="vk-admin-metric__note" data-note="sample">{line}</dd> })}
            {note_lines(notes)}
        </div>
    }
}

/// A table without rows to draw: its name over the state's words, like any other number.
fn empty_table(
    id: &'static str,
    name: &'static str,
    status: &Status,
    shown: &Shown,
    notes: Vec<String>,
) -> AnyView {
    view! {
        <dl class="vk-admin-metrics">
            <div id=id class="vk-admin-metric" data-state=status.state.key() data-rows="0">
                <dt class="vk-admin-metric__name">{name}</dt>
                {value_line(shown)}
                {note_lines(notes)}
            </div>
        </dl>
    }
    .into_any()
}

fn number_cell(cell: Cell) -> impl IntoView {
    view! {
        <td class="vk-admin-table__number">
            {cell.value}
            {cell.detail.map(|detail| view! { <span class="vk-admin-table__detail">{detail}</span> })}
        </td>
    }
}

fn table_notes(notes: Vec<String>) -> impl IntoView {
    notes
        .into_iter()
        .map(|line| view! { <p class="vk-admin-summary">{line}</p> })
        .collect_view()
}

/// A Top table (#1032): ranked rows while it has some, the state's words otherwise. The rows are
/// current at the source's watermark, whatever the period.
#[component]
fn TopTable(
    id: &'static str,
    name: &'static str,
    head: &'static str,
    table: Table,
    empty: &'static str,
    notes: BlockNotes,
) -> impl IntoView {
    let lines = top_notes(&table.status, &notes);
    let rows = table.shown_top().to_vec();
    if rows.is_empty() {
        let shown = top_table_shown(&table, empty);
        return empty_table(id, name, &table.status, &shown, lines);
    }
    let count = rows.len().to_string();
    view! {
        <div class="vk-admin-analytics__group">
            <table id=id class="vk-admin-table" data-state=table.status.state.key() data-rows=count>
                <caption>{name}</caption>
                <thead>
                    <tr>
                        <th scope="col" class="vk-admin-table__rank">"Hạng"</th>
                        <th scope="col">"Tác phẩm"</th>
                        <th scope="col" class="vk-admin-table__number">{head}</th>
                    </tr>
                </thead>
                <tbody>
                    {rows.into_iter().map(|row| view! {
                        <tr data-work=row.work_id.clone() data-value=row.value.to_string()>
                            <td class="vk-admin-table__rank">{row.rank}</td>
                            <th scope="row" class="vk-admin-table__work">{top_title(&row)}</th>
                            {number_cell(top_cell(&row))}
                        </tr>
                    }).collect_view()}
                </tbody>
            </table>
            {table_notes(lines)}
        </div>
    }
    .into_any()
}

/// A group table (#1031): a two-column table while it has rows, the state's words otherwise.
#[component]
fn GroupTable(
    id: &'static str,
    name: &'static str,
    head: &'static str,
    table: Table,
    /// The site's views, for the share of each main group; `None` for themes, which overlap.
    site: Option<i64>,
    empty: &'static str,
    notes: BlockNotes,
    /// How the rows relate, where adding them up would mislead.
    #[prop(optional)]
    note: Option<&'static str>,
) -> impl IntoView {
    let lines = notes.of(&table.status);
    if table.groups.is_empty() {
        let shown = group_table_shown(&table, empty);
        return empty_table(id, name, &table.status, &shown, lines);
    }
    let count = table.groups.len().to_string();
    let state = table.status.state;
    view! {
        <div class="vk-admin-analytics__group">
            <table id=id class="vk-admin-table" data-state=table.status.state.key() data-rows=count>
                <caption>{name}</caption>
                <thead>
                    <tr>
                        <th scope="col">{head}</th>
                        <th scope="col" class="vk-admin-table__number">"Lượt xem"</th>
                    </tr>
                </thead>
                <tbody>
                    {table.groups.into_iter().map(|row| view! {
                        <tr data-kind=row.kind_key() data-state=row.views.status.state.key()
                            data-value=row.views.shown().map(|v| v.to_string())>
                            <th scope="row">{group_label(&row)}</th>
                            {number_cell(group_cell(&row, state, site))}
                        </tr>
                    }).collect_view()}
                </tbody>
            </table>
            {note.map(|note| view! { <p class="vk-admin-summary">{note}</p> })}
            {table_notes(lines)}
        </div>
    }
    .into_any()
}

/// The search groups with at least 20 samples (#1035): a table while the server sends some.
/// Nothing is drawn while the site's rate shows no value; its tile already says why.
#[component]
fn SearchGroups(search: SearchBlock) -> impl IntoView {
    if search.empty_results.shown().is_none() {
        return ().into_any();
    }
    let rows: Vec<(String, String, i64, i64)> = search
        .shown_groups()
        .into_iter()
        .map(|(group, (empty, requests))| {
            (group.tag_id.clone(), group.label.clone(), empty, requests)
        })
        .collect();
    if rows.is_empty() {
        return view! {
            <p id="analytics-search-groups" class="vk-admin-summary" data-rows="0">
                "Chưa nhóm nào có từ 20 lượt tìm trong kỳ."
            </p>
        }
        .into_any();
    }
    let count = rows.len().to_string();
    view! {
        <div class="vk-admin-analytics__group">
            <table id="analytics-search-groups" class="vk-admin-table" data-rows=count>
                <caption>"Không có kết quả, theo nhóm đã lọc"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Nhóm"</th>
                        <th scope="col" class="vk-admin-table__number">"Tỷ lệ"</th>
                    </tr>
                </thead>
                <tbody>
                    {rows.into_iter().map(|(tag, label, empty, requests)| {
                        let cell = Cell {
                            value: percent(empty, requests).unwrap_or_default(),
                            detail: Some(format!(
                                "{} trên {} lượt tìm",
                                vink_intl::format_vi_count(empty),
                                vink_intl::format_vi_count(requests)
                            )),
                        };
                        view! {
                            <tr data-tag=tag data-numerator=empty.to_string() data-denominator=requests.to_string()>
                                <th scope="row">{label}</th>
                                {number_cell(cell)}
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
            <p class="vk-admin-summary">
                "Chỉ hiện nhóm có từ 20 lượt tìm. Một lượt tìm lọc nhiều nhóm được tính ở mỗi nhóm, nên các dòng không cộng thành tổng."
            </p>
        </div>
    }
    .into_any()
}

/// The day series behind a disclosure: a table while any day has a number, one sentence when
/// none has.
#[component]
fn Days(days: Vec<Day>, site: State) -> impl IntoView {
    let count = days.len();
    let summary = if days.is_empty() {
        Some(("unknown", "Máy chủ chưa gửi chuỗi ngày".to_owned()))
    } else {
        days_summary(&days).map(|summary| (days[0].views.status.state.key(), summary))
    };
    view! {
        <Fold id="analytics-views-series" title="Lượt xem theo ngày" open=count <= OPEN_DAYS>
            {match summary {
                Some((state, summary)) => view! {
                    <p id="analytics-views-days" class="vk-admin-analytics__method" data-state=state
                        data-days=count.to_string()>{summary}</p>
                }.into_any(),
                None => view! { <DayTable days site /> }.into_any(),
            }}
        </Fold>
    }
}

/// A date that may continue on the next line, but only before its year.
fn day_label(day: &str) -> impl IntoView + use<> {
    let text = vietnam_day(day);
    let (date, year) = match text.rfind('/') {
        Some(slash) => text.split_at(slash + 1),
        None => (text.as_str(), ""),
    };
    view! { {date.to_owned()}<wbr />{year.to_owned()} }
}

#[component]
fn DayTable(days: Vec<Day>, site: State) -> impl IntoView {
    let count = days.len().to_string();
    view! {
        <table id="analytics-views-days" class="vk-admin-table" data-days=count
            aria-label="Lượt xem theo ngày">
            <thead>
                <tr>
                    <th scope="col">"Ngày"</th>
                    <th scope="col" class="vk-admin-table__number">"Lượt xem"</th>
                </tr>
            </thead>
            <tbody>
                {days.into_iter().rev().map(|day| {
                    let shown = day.views.shown();
                    let cell = day_cell(&day, site);
                    view! {
                        <tr data-day=day.day.clone() data-state=day.views.status.state.key()
                            data-value=shown.map(|v| v.to_string())>
                            <th scope="row">{day_label(&day.day)}</th>
                            <td class="vk-admin-table__number" data-kind=shown.is_none().then_some("label")>
                                {cell.detail.map(|mark| view! {
                                    <span class="vk-admin-table__mark">{format!("{mark} · ")}</span>
                                })}
                                {cell.value}
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}
