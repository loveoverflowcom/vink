//! `/system/analytics` (#1030): the site-wide figures of `GET /staff/analytics/overview`.
//!
//! Layout: [LayoutSpec Thống kê](../../../../docs/domains/moderation/admin-layout-spec.md). One
//! column of blocks; inside a block the figures wrap as tiles. A tile writes a number only when
//! its state carries one ([`super::analytics`]); every other state is the dictionary's words.
//! The selected period lives in this page only: no URL parameter and no browser storage. The
//! numbers live in the signed-in shell, so ending the session or losing the seat removes them.

use leptos::prelude::*;
use vink_ui::{
    ActionState, Button, ButtonVariant, ChoiceOption, Heading, HeadingLevel, IconName,
    InlineNotice, Link, LinkTarget, LinkVariant, LoadingIndicator, RadioGroup, RadioVariant,
    RecoveryAction, RecoveryIntent, Stack, Surface, SurfaceTone, Text, TextTone, Tone, TypeRole,
};

use super::analytics::{
    MEMBERS_NOTES, Reader, SEARCH_NOTES, Settle, Shown, ZERO_SAMPLE, change_line, count_shown,
    coverage_line, day_cell, days_summary, group_cell, group_label, group_table_shown, percent,
    period_label, period_line, rate_sample, rate_shown_or, return_notes, search_notes,
    status_notes, top_cell, top_notes, top_table_shown, top_title, vietnam_day,
};
use crate::api::analytics::{self as wire, Count, Day, Overview, Period, Rate, SearchBlock, Table};
use crate::session::AdminSession;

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

    view! {
        <section id="analytics-page" class="vk-admin-page" aria-labelledby="admin-page-title">
            <header id="analytics-header" class="vk-admin-page__header">
                <vink_ui::BackLink href="/system" label="Hệ thống" attr:id="analytics-back" />
                <div id="analytics-heading" class="vk-admin-focus-anchor" tabindex="-1">
                    <Heading level=HeadingLevel::H1 id="admin-page-title">"Thống kê"</Heading>
                </div>
                <Text role=TypeRole::Body tone=TextTone::Muted>
                    "Số tổng hợp toàn site, không gắn với người đọc hay một bài. Ngày và giờ theo giờ Việt Nam (UTC+7)."
                </Text>
            </header>

            <div id="analytics-controls" class="vk-admin-analytics__controls">
                <RadioGroup
                    id="analytics-period"
                    legend="Kỳ"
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
                <div class="vk-admin-actions">
                    <Button id="analytics-read" variant=ButtonVariant::Outlined leading=IconName::Refresh
                        state=read_state on_press=move |_| read()>"Đọc lại"</Button>
                </div>
            </div>

            <div id="analytics-period-facts" class="vk-admin-analytics__facts" role="status" aria-live="polite"
                data-period=move || reader.with(|r| r.period().key())
                data-reading=move || if reading.get() { "true" } else { "false" }>
                {move || reader.with(|r| {
                    let label = period_label(r.period());
                    match (r.shown(), r.reading()) {
                        (None, true) => view! {
                            <p class="vk-admin-analytics__reading">
                                <LoadingIndicator />
                                <span class="vk-ui-visually-hidden">{format!("Đang đọc số liệu {label}…")}</span>
                            </p>
                        }.into_any(),
                        (Some(overview), reading) => view! {
                            <p id="analytics-period-line">{period_line(overview)}</p>
                            {reading.then(|| view! {
                                <p class="vk-ui-visually-hidden">{format!("Đang đọc lại số liệu {label}…")}</p>
                            })}
                        }.into_any(),
                        (None, false) => view! {
                            <p>{format!("Chưa có số liệu {label}.")}</p>
                        }.into_any(),
                    }
                })}
            </div>

            <div id="analytics-problem">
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

            {move || shown.get().map(|overview| view! { <Blocks overview /> })}
        </section>
    }
}

/// The five blocks of one overview, in the epic's order, plus the traffic link when configured.
#[component]
fn Blocks(overview: Overview) -> impl IntoView {
    let Overview {
        period,
        views,
        content,
        responses,
        members,
        search,
        traffic,
        ..
    } = overview;
    let traffic = traffic.https_url().map(str::to_owned);
    let site = views.site.shown();
    let coverage = coverage_line(&content.excluded_works);
    view! {
        <div id="analytics-blocks" class="vk-admin-analytics" data-period=period.key()>
            <Block id="analytics-views" title="Lượt xem">
                <dl class="vk-admin-metrics">
                    <CountTile id="analytics-views-site" name="Lượt xem toàn site" count=views.site unit="lượt xem" />
                </dl>
                <Days days=views.days />
                <GroupTable id="analytics-views-form" name="Theo thể loại" head="Thể loại" table=views.by_form
                    site=site empty="Chưa có nhóm nào có lượt xem"
                    note="Phân loại theo bản đang công khai của mỗi tác phẩm, áp cho cả các ngày trước đó." />
                <GroupTable id="analytics-views-theme" name="Theo chủ đề" head="Chủ đề" table=views.by_theme
                    site=None empty="Chưa tác phẩm nào có chủ đề"
                    note="Một tác phẩm có thể mang nhiều chủ đề, nên các dòng không cộng thành tổng." />
            </Block>
            <Block id="analytics-content" title="Nội dung">
                <dl class="vk-admin-metrics">
                    <CountTile id="analytics-content-new-works" name="Tác phẩm mới" count=content.new_works unit="tác phẩm"
                        extra=coverage />
                    <CountTile id="analytics-content-new-authors" name="Tác giả có tác phẩm mới" count=content.new_authors unit="tác giả" />
                    <CountTile id="analytics-content-old-works" name="Bài cũ còn được đọc" count=content.old_works_viewed unit="tác phẩm" />
                    <CountTile id="analytics-content-old-views" name="Lượt xem bài cũ" count=content.old_works_views unit="lượt xem" />
                </dl>
            </Block>
            <Block id="analytics-responses" title="Phản hồi">
                <TopTable id="analytics-responses-top-endorsed" name="Top Thấm hiện tại" head="Thấm"
                    unit="Thấm" table=responses.top_endorsed empty="Chưa tác phẩm nào có Thấm" />
                <TopTable id="analytics-responses-top-commented" name="Top nhận xét công khai" head="Nhận xét"
                    unit="nhận xét" table=responses.top_commented empty="Chưa tác phẩm nào có nhận xét công khai" />
                <dl class="vk-admin-metrics">
                    <CountTile id="analytics-responses-roots" name="Nhận xét gốc còn công khai" count=responses.root_comments unit="nhận xét" />
                    <CountTile id="analytics-responses-replies" name="Phản hồi còn công khai" count=responses.replies unit="phản hồi" />
                </dl>
            </Block>
            <Block id="analytics-members" title="Thành viên">
                <dl class="vk-admin-metrics">
                    <CountTile id="analytics-members-new-accounts" name="Tài khoản mới" count=members.new_accounts unit="tài khoản" />
                    <CountTile id="analytics-members-dau" name="Người đóng góp trong 1 ngày (DAU)" count=members.contributors_day unit="người" />
                    <CountTile id="analytics-members-wau" name="Người đóng góp trong 7 ngày (WAU)" count=members.contributors_week unit="người" />
                    <CountTile id="analytics-members-mau" name="Người đóng góp trong 30 ngày (MAU)" count=members.contributors_month unit="người" />
                    <RateTile id="analytics-members-return-1" name="Quay lại đóng góp sau 1 ngày"
                        notes=return_notes(period, &members.return_day_1) rate=members.return_day_1
                        unit="người-ngày" empty="Không có cohort trong kỳ" />
                    <RateTile id="analytics-members-return-7" name="Quay lại đóng góp sau 7 ngày"
                        notes=return_notes(period, &members.return_day_7) rate=members.return_day_7
                        unit="người-ngày" empty="Không có cohort trong kỳ" />
                    <RateTile id="analytics-members-return-30" name="Quay lại đóng góp sau 30 ngày"
                        notes=return_notes(period, &members.return_day_30) rate=members.return_day_30
                        unit="người-ngày" empty="Không có cohort trong kỳ" />
                </dl>
                {MEMBERS_NOTES.map(|note| view! {
                    <Text role=TypeRole::Body tone=TextTone::Muted>{note}</Text>
                })}
            </Block>
            <Block id="analytics-search" title="Tìm kiếm">
                <dl class="vk-admin-metrics">
                    <RateTile id="analytics-search-empty" name="Tìm tác phẩm không có kết quả"
                        notes=search_notes(&search.empty_results.status) rate=search.empty_results.clone() unit="lượt tìm" />
                    <CountTile id="analytics-search-dropped" name="Mẫu bị mất" count=search.dropped_samples.clone() unit="mẫu" />
                </dl>
                <SearchGroups search />
                {SEARCH_NOTES.map(|note| view! {
                    <Text role=TypeRole::Body tone=TextTone::Muted>{note}</Text>
                })}
            </Block>
            {traffic.map(|url| view! {
                <Block id="analytics-traffic" title="Traffic">
                    <p class="vk-admin-analytics__link">
                        <Link href=url target=LinkTarget::NewTab variant=LinkVariant::Standalone>"Mở dashboard traffic"</Link>
                    </p>
                    <Text role=TypeRole::Body tone=TextTone::Muted>
                        "Traffic thô của nhà cung cấp, không phải số độc giả."
                    </Text>
                </Block>
            })}
        </div>
    }
}

#[component]
fn Block(id: &'static str, title: &'static str, children: Children) -> impl IntoView {
    let heading = format!("{id}-title");
    let labelled_by = heading.clone();
    view! {
        <section id=id class="vk-admin-analytics__block" aria-labelledby=labelled_by>
            <Surface tone=SurfaceTone::Low padding=vink_ui::Space::S6 radius=vink_ui::Radius::Md>
                <Stack gap=vink_ui::Space::S4>
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title id=heading>{title}</Heading>
                    {children()}
                </Stack>
            </Surface>
        </section>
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

#[component]
fn CountTile(
    id: &'static str,
    name: &'static str,
    count: Count,
    unit: &'static str,
    /// One more note line under the number (the coverage of new works).
    #[prop(optional_no_strip)]
    extra: Option<String>,
) -> impl IntoView {
    let shown = count_shown(&count, unit);
    let change = change_line(&count, unit);
    view! {
        <div id=id class="vk-admin-metric" data-state=count.status.state.key()
            data-value=shown.value().map(|v| v.to_string())>
            <dt class="vk-admin-metric__name">{name}</dt>
            {value_line(&shown)}
            {change.map(|line| view! { <dd class="vk-admin-metric__change">{line}</dd> })}
            {extra.map(|line| view! { <dd class="vk-admin-metric__note" data-note="coverage">{line}</dd> })}
            {note_lines(status_notes(&count.status))}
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
    /// Notes in place of the status notes (a return rate's, #1033).
    #[prop(optional)]
    notes: Option<Vec<String>>,
) -> impl IntoView {
    let shown = rate_shown_or(&rate, empty);
    let sample = rate_sample(&rate, unit);
    let notes = notes.unwrap_or_else(|| status_notes(&rate.status));
    let (numerator, denominator) = rate.shown().unzip();
    view! {
        <div id=id class="vk-admin-metric" data-state=rate.status.state.key()
            data-numerator=numerator.map(|v| v.to_string())
            data-denominator=denominator.map(|v| v.to_string())>
            <dt class="vk-admin-metric__name">{name}</dt>
            {value_line(&shown)}
            {sample.map(|line| view! { <dd class="vk-admin-metric__change">{line}</dd> })}
            {note_lines(notes)}
        </div>
    }
}

/// A Top table (#1032): ranked rows while it has some, the state's words otherwise. The rows are
/// current at the source's watermark, whatever the period.
#[component]
fn TopTable(
    id: &'static str,
    name: &'static str,
    head: &'static str,
    unit: &'static str,
    table: Table,
    empty: &'static str,
) -> impl IntoView {
    let notes = top_notes(&table.status);
    let rows = table.shown_top().to_vec();
    if rows.is_empty() {
        let shown = top_table_shown(&table, empty);
        return view! {
            <dl class="vk-admin-metrics">
                <div id=id class="vk-admin-metric" data-state=table.status.state.key() data-rows="0">
                    <dt class="vk-admin-metric__name">{name}</dt>
                    {value_line(&shown)}
                    {note_lines(notes)}
                </div>
            </dl>
        }
        .into_any();
    }
    let count = rows.len().to_string();
    view! {
        <div class="vk-admin-analytics__group">
            <table id=id class="vk-admin-days" data-state=table.status.state.key() data-rows=count>
                <caption>{name}</caption>
                <thead>
                    <tr><th scope="col">"Hạng"</th><th scope="col">"Tác phẩm"</th><th scope="col">{head}</th></tr>
                </thead>
                <tbody>
                    {rows.into_iter().map(|row| {
                        let title = top_title(&row);
                        let cell = top_cell(&row, unit);
                        view! {
                            <tr data-work=row.work_id.clone() data-value=row.value.to_string()>
                                <td>{row.rank}</td>
                                <th scope="row">{title}</th>
                                <td>{cell}</td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
            {notes.into_iter().map(|line| view! { <p class="vk-admin-summary">{line}</p> }).collect_view()}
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
    note: &'static str,
) -> impl IntoView {
    if table.groups.is_empty() {
        let shown = group_table_shown(&table, empty);
        return view! {
            <dl class="vk-admin-metrics">
                <div id=id class="vk-admin-metric" data-state=table.status.state.key() data-rows="0">
                    <dt class="vk-admin-metric__name">{name}</dt>
                    {value_line(&shown)}
                    {note_lines(status_notes(&table.status))}
                </div>
            </dl>
        }
        .into_any();
    }
    let count = table.groups.len().to_string();
    let notes = status_notes(&table.status);
    view! {
        <div class="vk-admin-analytics__group">
            <table id=id class="vk-admin-days" data-state=table.status.state.key() data-rows=count>
                <caption>{name}</caption>
                <thead>
                    <tr><th scope="col">{head}</th><th scope="col">"Lượt xem"</th></tr>
                </thead>
                <tbody>
                    {table.groups.into_iter().map(|row| {
                        let label = group_label(&row);
                        let cell = group_cell(&row, site);
                        let change = change_line(&row.views, "lượt xem");
                        view! {
                            <tr data-kind=row.kind_key() data-state=row.views.status.state.key()
                                data-value=row.views.shown().map(|v| v.to_string())>
                                <th scope="row">{label}</th>
                                <td>
                                    {cell}
                                    {change.map(|line| view! { <br /><span class="vk-admin-metric__change">{line}</span> })}
                                </td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
            <p class="vk-admin-summary">{note}</p>
            {notes.into_iter().map(|line| view! { <p class="vk-admin-summary">{line}</p> }).collect_view()}
        </div>
    }
    .into_any()
}

/// The search groups with at least 20 samples (#1035): a table while the server sends some.
/// Nothing is drawn while the site's rate shows no value; its tile already says why.
#[component]
fn SearchGroups(search: SearchBlock) -> impl IntoView {
    let rows: Vec<(String, String, i64, i64)> = search
        .shown_groups()
        .into_iter()
        .map(|(group, (empty, requests))| {
            (group.tag_id.clone(), group.label.clone(), empty, requests)
        })
        .collect();
    if search.empty_results.shown().is_none() {
        return ().into_any();
    }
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
            <table id="analytics-search-groups" class="vk-admin-days" data-rows=count>
                <caption>"Theo nhóm đã lọc"</caption>
                <thead>
                    <tr><th scope="col">"Nhóm"</th><th scope="col">"Không có kết quả"</th></tr>
                </thead>
                <tbody>
                    {rows.into_iter().map(|(tag, label, empty, requests)| {
                        let share = percent(empty, requests).unwrap_or_default();
                        let sample = format!(
                            "{} trên {} lượt tìm",
                            vink_intl::format_vi_count(empty),
                            vink_intl::format_vi_count(requests)
                        );
                        view! {
                            <tr data-tag=tag data-numerator=empty.to_string() data-denominator=requests.to_string()>
                                <th scope="row">{label}</th>
                                <td>{share}<br /><span class="vk-admin-metric__change">{sample}</span></td>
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

/// The day series: a table while any day has a number, one sentence when none has.
#[component]
fn Days(days: Vec<Day>) -> impl IntoView {
    if days.is_empty() {
        return view! {
            <dl class="vk-admin-metrics">
                <div id="analytics-views-days" class="vk-admin-metric" data-state="unknown" data-days="0">
                    <dt class="vk-admin-metric__name">"Lượt xem theo ngày"</dt>
                    <dd class="vk-admin-metric__value" data-kind="label">"Máy chủ chưa gửi chuỗi ngày"</dd>
                </div>
            </dl>
        }
        .into_any();
    }
    let count = days.len().to_string();
    if let Some(summary) = days_summary(&days) {
        let state = days[0].views.status.state;
        return view! {
            <dl class="vk-admin-metrics">
                <div id="analytics-views-days" class="vk-admin-metric" data-state=state.key() data-days=count>
                    <dt class="vk-admin-metric__name">"Lượt xem theo ngày"</dt>
                    <dd class="vk-admin-metric__value" data-kind="label">{summary}</dd>
                </div>
            </dl>
        }
        .into_any();
    }
    view! {
        <table id="analytics-views-days" class="vk-admin-days" data-days=count>
            <caption>"Lượt xem theo ngày"</caption>
            <thead>
                <tr><th scope="col">"Ngày"</th><th scope="col">"Lượt xem"</th></tr>
            </thead>
            <tbody>
                {days.into_iter().map(|day| {
                    let cell = day_cell(&day);
                    // With 200% text on a phone the date may break, but only before the year.
                    let date = vietnam_day(&day.day);
                    let (head, year) = match date.rfind('/') {
                        Some(at) => (date[..=at].to_owned(), date[at + 1..].to_owned()),
                        None => (date, String::new()),
                    };
                    view! {
                        <tr data-day=day.day.clone() data-state=day.views.status.state.key()
                            data-value=day.views.shown().map(|v| v.to_string())>
                            <th scope="row">{head}<wbr />{year}</th>
                            <td>{cell}</td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
    .into_any()
}
