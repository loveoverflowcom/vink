//! The overview from given source facts: every state of the dictionary, disclosure of the days,
//! the change and the independence of the blocks. PostgreSQL, admission and the HTTP route are
//! `tests/postgres/staff_session/analytics.rs`.

use time::macros::{date, datetime};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::content::ContentInput;
use super::views::{self, ViewsInput};
use super::*;
use crate::domain::analytics::period::PeriodKind;
use crate::domain::analytics::window::Window;
use crate::persistence::analytics::{
    AtomDay, ContentRead, ContentWindow, GroupDay, GroupKey, GroupLabel, SourceState, ViewDay,
    ViewsRead,
};

/// 12:00 on 10/12/2026 in Vietnam.
const NOW: OffsetDateTime = datetime!(2026-12-10 05:00 UTC);
const TRAFFIC: &str = "https://stats.example/vink";

/// Catalog tags of the fixture (the #1026 catalog's identities): three forms and two root themes.
const THO: Uuid = Uuid::from_u128(0xa1000000_0000_4000_8000_000000000001);
const TAN_VAN: Uuid = Uuid::from_u128(0xa1000000_0000_4000_8000_000000000002);
const TRUYEN: Uuid = Uuid::from_u128(0xa1000000_0000_4000_8000_000000000003);
const GIA_DINH: Uuid = Uuid::from_u128(0xa1000000_0000_4000_8000_000000000011);
const KY_UC: Uuid = Uuid::from_u128(0xa1000000_0000_4000_8000_000000000012);

fn fresh() -> SourceState {
    SourceState {
        coverage_from: Some(datetime!(2026-11-01 00:00 UTC)),
        watermark: Some(NOW - Duration::minutes(4)),
        failure: None,
        job_disabled: false,
    }
}

/// Fourteen days (the previous 7-day period and this one) of 100 + n views, 20 works, 8 authors.
fn rows(first: Date, days: i64) -> Vec<ViewDay> {
    (0..days)
        .map(|n| ViewDay {
            day: first + Duration::days(n),
            views: 100 + n as u64,
            works: 20,
            authors: 8,
        })
        .collect()
}

/// One cell of a fixture day: its group, the root themes its works carry, and its numbers.
type Part = (Option<Uuid>, &'static [Uuid], u64, u64, u64);

/// How a fixture day splits. A day of 20 works: Thơ (9 works, 5 authors, the rest of the views),
/// “Chưa phân loại” (5, 3, 30 views), Tản văn (5, 3, 20 views) and Truyện ngắn (1, 1, 2 views).
/// Gia đình covers Thơ, Tản văn and Truyện ngắn; Ký ức only Tản văn. Any other day is all Thơ
/// with Gia đình.
fn parts(row: &ViewDay) -> Vec<Part> {
    if row.works == 20 && row.authors == 8 && row.views > 60 {
        vec![
            (Some(THO), &[GIA_DINH], row.views - 52, 9, 5),
            (None, &[], 30, 5, 3),
            (Some(TAN_VAN), &[GIA_DINH, KY_UC], 20, 5, 3),
            (Some(TRUYEN), &[GIA_DINH], 2, 1, 1),
        ]
    } else {
        vec![(Some(THO), &[GIA_DINH], row.views, row.works, row.authors)]
    }
}

/// The group and atom rows the job writes for `days` in the same statement as their site rows.
fn grouped(days: &[ViewDay]) -> (Vec<GroupDay>, Vec<AtomDay>) {
    let mut groups = Vec::new();
    let mut atoms = Vec::new();
    for row in days.iter().filter(|row| row.views > 0) {
        let parts = parts(row);
        let mut themes: std::collections::BTreeMap<Uuid, (u64, u64)> = Default::default();
        for &(form, cells, views, works, authors) in &parts {
            groups.push(GroupDay {
                day: row.day,
                group: GroupKey::Form(form),
                views,
                works,
                authors,
            });
            atoms.push(AtomDay {
                day: row.day,
                form,
                themes: cells.to_vec(),
                views,
                works,
                authors,
            });
            for theme in cells {
                let entry = themes.entry(*theme).or_default();
                entry.0 += views;
                entry.1 += works;
            }
        }
        for (theme, (views, works)) in themes {
            // Distinct authors of a theme: those of the day for Gia đình, Tản văn's for Ký ức.
            let authors = if theme == GIA_DINH {
                row.authors.min(works)
            } else {
                3.min(works)
            };
            groups.push(GroupDay {
                day: row.day,
                group: GroupKey::Theme(theme),
                views,
                works,
                authors,
            });
        }
    }
    (groups, atoms)
}

fn labels() -> Vec<GroupLabel> {
    [
        (THO, "Thơ", "thơ"),
        (TAN_VAN, "Tản văn", "tản-văn"),
        (TRUYEN, "Truyện ngắn", "truyện-ngắn"),
        (GIA_DINH, "Gia đình", "gia-đình"),
        (KY_UC, "Ký ức", "ký-ức"),
    ]
    .into_iter()
    .map(|(tag, label, slug)| GroupLabel {
        tag,
        label: label.to_owned(),
        slug: slug.to_owned(),
    })
    .collect()
}

fn read(source: SourceState, days: Vec<ViewDay>) -> ViewsInput {
    let (groups, atoms) = grouped(&days);
    ViewsInput::Read(ViewsRead {
        source,
        days,
        groups,
        atoms,
        labels: labels(),
    })
}

/// A content window of the fixture: `new` works by `authors` authors; 20 works with 700 views
/// read, `old` of them older (3 authors) with `old_views`.
fn window(
    last: Date,
    days: i16,
    new: u64,
    authors: u64,
    old: u64,
    old_views: u64,
) -> ContentWindow {
    ContentWindow {
        window: Window::new(last, days).unwrap(),
        new_works: new,
        new_authors: authors,
        inexact_works: 3,
        viewed_works: 20,
        viewed_views: 700,
        viewed_authors: 8,
        old_works: old,
        old_views,
        old_authors: 3.min(old),
        other_authors: 6,
    }
}

/// The content windows of the fixture's 7-day period, the one before and today.
fn content_read(source: SourceState) -> ContentInput {
    ContentInput::Read(ContentRead {
        source,
        windows: vec![
            window(date!(2026 - 12 - 09), 7, 12, 9, 6, 150),
            window(date!(2026 - 12 - 02), 7, 10, 8, 5, 120),
            window(date!(2026 - 12 - 10), 1, 2, 2, 4, 30),
        ],
    })
}

fn overview_with(period: PeriodDto, input: &ViewsInput, content: &ContentInput) -> OverviewDto {
    let resolved = Period::resolve(period.kind(), NOW).unwrap();
    overview_dto(period, resolved, input, content, Some(TRAFFIC), NOW)
}

fn overview(period: PeriodDto, input: &ViewsInput) -> OverviewDto {
    overview_with(period, input, &content_read(fresh()))
}

fn week(input: &ViewsInput) -> OverviewDto {
    overview(PeriodDto::Last7Days, input)
}

fn states(block: &ViewsBlockDto) -> Vec<StateDto> {
    block
        .days
        .iter()
        .map(|day| day.views.status.state)
        .collect()
}

/// The fixture: a fresh 7-day period whose 05/12 has too few works and authors. The total is
/// shown; every day is hidden, so 05/12 cannot be recovered from this or another period.
fn fixture_overview() -> OverviewDto {
    let mut days = rows(date!(2026 - 11 - 26), 14);
    days[9] = ViewDay {
        day: date!(2026 - 12 - 05),
        views: 4,
        works: 2,
        authors: 1,
    };
    week(&read(fresh(), days))
}

#[test]
fn the_period_query_is_an_allowlist() {
    assert_eq!(PeriodDto::parse("today"), Some(PeriodDto::Today));
    assert_eq!(PeriodDto::parse("7d"), Some(PeriodDto::Last7Days));
    assert_eq!(PeriodDto::parse("30d"), Some(PeriodDto::Last30Days));
    for raw in ["", "1d", "7", "90d", "TODAY", "7d ", "yesterday", "all"] {
        assert_eq!(PeriodDto::parse(raw), None, "{raw:?}");
    }
    assert_eq!(PeriodDto::Last30Days.kind(), PeriodKind::Last30Days);
}

#[test]
fn the_overview_fixture_pairs_both_codecs() {
    let overview = fixture_overview();
    crate::http::proto_fixtures::assert_pair(
        "staff.analytics.overview.json",
        "staff.analytics.overview.pb",
        &overview,
    );
}

#[test]
fn fresh_views_are_observed_with_the_change_and_a_small_day_hides_the_series() {
    let overview = fixture_overview();
    assert_eq!(overview.period, PeriodDto::Last7Days);
    assert_eq!(
        (overview.first_day.as_str(), overview.last_day.as_str()),
        ("2026-12-03", "2026-12-09")
    );
    assert_eq!(overview.previous_first_day.as_deref(), Some("2026-11-26"));
    assert_eq!(overview.previous_last_day.as_deref(), Some("2026-12-02"));
    let views = &overview.views;
    // 107 + 108 + 4 + 110 + 111 + 112 + 113 now, 100..=106 before.
    assert_eq!(views.site.status.state, StateDto::Observed);
    assert_eq!(views.site.value, Some(665));
    assert_eq!(
        views.site.change,
        Some(ChangeDto {
            comparison: ComparisonDto::Delta,
            absolute: Some(-56),
            relative_numerator: Some(-56),
            relative_denominator: Some(721),
        })
    );
    assert_eq!(views.site.status.reason, None);
    assert!(views.site.status.as_of.is_some());
    assert!(states(views).iter().all(|s| *s == StateDto::Suppressed));
    assert!(views.days.iter().all(|day| day.views.value.is_none()));
    assert_eq!(views.days[0].day, "2026-12-03");
    assert!(views.days.iter().all(|day| day.views.change.is_none()));

    // Without a small day, every day is shown and they add up to the total.
    let overview = week(&read(fresh(), rows(date!(2026 - 11 - 26), 14)));
    let views = &overview.views;
    assert!(states(views).iter().all(|s| *s == StateDto::Observed));
    let shown: Vec<_> = views
        .days
        .iter()
        .filter_map(|day| day.views.value)
        .collect();
    assert_eq!(shown, [107, 108, 109, 110, 111, 112, 113]);
    assert_eq!(views.site.value, Some(shown.iter().sum()));
}

/// A day hidden in one period is hidden in every period of the same request clock, so the
/// small day cannot be recovered by combining the 7- and 30-day responses.
#[test]
fn a_small_day_stays_hidden_in_every_period_that_contains_it() {
    let mut days = rows(date!(2026 - 10 - 11), 60);
    let small = days
        .iter()
        .position(|row| row.day == date!(2026 - 12 - 05))
        .unwrap();
    days[small] = ViewDay {
        views: 4,
        works: 2,
        authors: 1,
        ..days[small]
    };
    // A large neighbour changes which day a per-period complement would pick.
    days[small - 2].views = 1_000;
    let input = read(fresh(), days);
    for period in [PeriodDto::Last7Days, PeriodDto::Last30Days] {
        let overview = overview(period, &input);
        let views = &overview.views;
        assert_eq!(views.site.status.state, StateDto::Observed, "{period:?}");
        assert!(
            views.days.iter().all(|day| day.views.value.is_none()),
            "{period:?}: a shown day would let the small day follow from the total"
        );
    }
    // A period without the small day still shows its days.
    let today = overview(
        PeriodDto::Today,
        &read(fresh(), rows(date!(2026 - 12 - 10), 1)),
    );
    assert!(today.views.days.iter().all(|day| day.views.value.is_some()));
}

#[test]
fn a_period_below_the_sample_is_suppressed_without_its_change() {
    let small = |first, days| {
        rows(first, days)
            .into_iter()
            .map(|row| ViewDay {
                works: 4,
                authors: 3,
                ..row
            })
            .collect::<Vec<_>>()
    };
    let overview = week(&read(fresh(), small(date!(2026 - 11 - 26), 14)));
    let site = &overview.views.site;
    assert_eq!(
        (site.status.state, site.value),
        (StateDto::Suppressed, None)
    );
    assert_eq!(
        site.change.unwrap().comparison,
        ComparisonDto::Suppressed,
        "the change would reveal the hidden total"
    );
    assert!(
        states(&overview.views)
            .iter()
            .all(|s| *s == StateDto::Suppressed)
    );

    // This period passes, the previous one does not: no change either.
    let mut days = small(date!(2026 - 11 - 26), 7);
    days.extend(rows(date!(2026 - 12 - 03), 7));
    let site = week(&read(fresh(), days)).views.site;
    assert_eq!(site.status.state, StateDto::Observed);
    assert_eq!(site.change.unwrap().comparison, ComparisonDto::Suppressed);
}

#[test]
fn counting_that_starts_inside_the_period_is_partial_and_not_compared() {
    // 10:00 on 05/12 in Vietnam.
    let from = datetime!(2026-12-05 03:00 UTC);
    let source = SourceState {
        coverage_from: Some(from),
        ..fresh()
    };
    let overview = week(&read(source, rows(date!(2026 - 12 - 05), 5)));
    let site = &overview.views.site;
    assert_eq!(site.status.state, StateDto::Partial);
    assert_eq!(site.value, Some(100 + 101 + 102 + 103 + 104));
    assert_eq!(
        site.status.covered_from.as_deref(),
        Some("2026-12-05T03:00:00Z")
    );
    assert_eq!(
        site.status.covered_until.as_deref(),
        Some("2026-12-09T17:00:00Z")
    );
    assert_eq!(
        site.status.coverage_from.as_deref(),
        Some("2026-12-05T03:00:00Z")
    );
    assert_eq!(
        site.change.unwrap().comparison,
        ComparisonDto::CurrentIncomplete
    );
    use StateDto::{NotCollected as N, Observed as O, Partial as P};
    assert_eq!(states(&overview.views), [N, N, P, O, O, O, O]);
    assert_eq!(overview.views.days[0].views.value, None);

    // A period wholly before counting is not collected, never 0.
    let source = SourceState {
        coverage_from: Some(datetime!(2026-12-10 01:00 UTC)),
        ..fresh()
    };
    let site = week(&read(source, Vec::new())).views.site;
    assert_eq!(
        (site.status.state, site.value),
        (StateDto::NotCollected, None)
    );
    assert_eq!(
        site.status.coverage_from.as_deref(),
        Some("2026-12-10T01:00:00Z")
    );
    assert_eq!(
        site.change.unwrap().comparison,
        ComparisonDto::CurrentIncomplete
    );
}

#[test]
fn an_old_watermark_is_stale_and_says_why_when_a_pass_failed() {
    let source = SourceState {
        watermark: Some(NOW - Duration::hours(1)),
        failure: Some(Failure::Lock),
        ..fresh()
    };
    let site = week(&read(source, rows(date!(2026 - 11 - 26), 14)))
        .views
        .site;
    assert_eq!(site.status.state, StateDto::Stale);
    assert_eq!(site.value, Some((107..=113).sum()));
    assert_eq!(site.status.as_of.as_deref(), Some("2026-12-10T04:00:00Z"));
    assert_eq!(site.status.reason, Some(ReasonDto::SourceLock));
    assert_eq!(site.change.unwrap().comparison, ComparisonDto::Delta);

    // A fresh number keeps no failure reason: the next pass already succeeded or will.
    let source = SourceState {
        failure: Some(Failure::Timeout),
        ..fresh()
    };
    let site = week(&read(source, rows(date!(2026 - 11 - 26), 14)))
        .views
        .site;
    assert_eq!(
        (site.status.state, site.status.reason),
        (StateDto::Observed, None)
    );
}

#[test]
fn missing_sources_carry_their_state_and_reason_never_a_value() {
    let cases = [
        (
            read(
                SourceState {
                    watermark: None,
                    coverage_from: None,
                    failure: Some(Failure::Timeout),
                    job_disabled: false,
                },
                Vec::new(),
            ),
            StateDto::Unavailable,
            Some(ReasonDto::SourceTimeout),
        ),
        (
            read(
                SourceState {
                    job_disabled: true,
                    ..fresh()
                },
                rows(date!(2026 - 11 - 26), 14),
            ),
            StateDto::Disabled,
            Some(ReasonDto::JobDisabled),
        ),
        (
            ViewsInput::Off,
            StateDto::Disabled,
            Some(ReasonDto::ServingDisabled),
        ),
        (
            ViewsInput::Failed(ReasonDto::ReadTimeout),
            StateDto::Unavailable,
            Some(ReasonDto::ReadTimeout),
        ),
        (
            ViewsInput::Failed(ReasonDto::ReadCapacity),
            StateDto::Unavailable,
            Some(ReasonDto::ReadCapacity),
        ),
        (
            // A covered day without a row: the rollup contradicts its watermark.
            read(fresh(), rows(date!(2026 - 11 - 26), 13)),
            StateDto::Unavailable,
            Some(ReasonDto::Inconsistent),
        ),
        (
            read(
                SourceState {
                    coverage_from: None,
                    watermark: None,
                    failure: None,
                    job_disabled: false,
                },
                Vec::new(),
            ),
            StateDto::NotCollected,
            None,
        ),
    ];
    for (input, state, reason) in cases {
        let overview = week(&input);
        let views = &overview.views;
        assert_eq!(views.site.status.state, state, "{input:?}");
        assert_eq!(views.site.status.reason, reason, "{input:?}");
        assert_eq!(views.site.value, None, "{input:?}");
        assert_eq!(views.days.len(), 7);
        assert!(
            views
                .days
                .iter()
                .all(|day| day.views.value.is_none() && day.views.status.state == state),
            "{input:?}"
        );
        assert_ne!(
            views.site.change.unwrap().comparison,
            ComparisonDto::Delta,
            "{input:?}"
        );
        // A failing views source changes only its own block.
        assert_eq!(overview.content, week(&read(fresh(), Vec::new())).content);
        assert_eq!(overview.traffic.dashboard_url.as_deref(), Some(TRAFFIC));
    }
}

#[test]
fn today_is_provisional_up_to_the_watermark_and_never_compared() {
    let source = fresh();
    let today = vec![ViewDay {
        day: date!(2026 - 12 - 10),
        views: 40,
        works: 9,
        authors: 4,
    }];
    let overview = overview(PeriodDto::Today, &read(source, today));
    assert_eq!(overview.first_day, "2026-12-10");
    assert_eq!(overview.last_day, "2026-12-10");
    assert_eq!(overview.previous_first_day, None);
    let site = &overview.views.site;
    assert_eq!(
        (site.status.state, site.value),
        (StateDto::Observed, Some(40))
    );
    assert_eq!(site.change.unwrap().comparison, ComparisonDto::Provisional);
    assert_eq!(overview.views.days.len(), 1);
    assert_eq!(overview.views.days[0].views.value, Some(40));
    assert_eq!(
        overview.content.new_works.change.unwrap().comparison,
        ComparisonDto::Provisional
    );
}

#[test]
fn a_thirty_day_period_reads_sixty_days() {
    let period = Period::resolve(PeriodKind::Last30Days, NOW).unwrap();
    let range = views::read_range(period).unwrap();
    assert_eq!(
        (range.first(), range.last()),
        (date!(2026 - 10 - 11), date!(2026 - 12 - 09))
    );
    let today = Period::resolve(PeriodKind::Today, NOW).unwrap();
    let range = views::read_range(today).unwrap();
    assert_eq!(
        (range.first(), range.last()),
        (date!(2026 - 12 - 10), date!(2026 - 12 - 10))
    );
}

#[test]
fn unshipped_blocks_are_not_implemented_and_never_zero() {
    let overview = fixture_overview();
    let json = serde_json::to_value(&overview).unwrap();
    for block in ["responses", "members", "search"] {
        let mut stack = vec![&json[block]];
        let mut cells = 0;
        while let Some(value) = stack.pop() {
            let Some(object) = value.as_object() else {
                continue;
            };
            if let Some(status) = object.get("status") {
                cells += 1;
                assert_eq!(status["state"], "not_implemented", "{block}: {value}");
                for key in ["value", "numerator", "denominator"] {
                    assert!(
                        object.get(key).is_none_or(|v| v.is_null()),
                        "{block}: {value}"
                    );
                }
            }
            stack.extend(object.values());
        }
        assert!(cells > 0, "{block}");
    }
    assert_eq!(overview.members.contributors_day.change, None);
    assert_eq!(
        overview.responses.root_comments.change.unwrap().comparison,
        ComparisonDto::Unavailable
    );
    for table in ["top_endorsed", "top_commented"] {
        assert_eq!(
            json["responses"][table]["groups"],
            serde_json::json!([]),
            "{table}"
        );
    }
}

#[test]
fn zero_is_a_value_and_a_missing_number_is_not() {
    use crate::domain::analytics::reading::Cell;
    let zero = CountDto::new(
        &Cell::new(Status::Observed, 0),
        SourceFacts::default(),
        None,
    )
    .unwrap();
    let missing = CountDto::missing(
        Status::NotCollected {
            collecting_from: None,
        },
        SourceFacts::default(),
        None,
    );
    assert_eq!(serde_json::to_value(&zero).unwrap()["value"], 0);
    assert!(serde_json::to_value(&missing).unwrap()["value"].is_null());
    use crate::http::wire::ToProto;
    let encode = |count: &CountDto| {
        let mut overview = fixture_overview();
        overview.views.site = count.clone();
        overview.to_proto().views.unwrap().site.unwrap()
    };
    assert_eq!(encode(&zero).value, Some(0));
    assert_eq!(encode(&missing).value, None);
    // A status that would show a value cannot travel without one.
    let shown_without = CountDto::missing(Status::Observed, SourceFacts::default(), None);
    assert_eq!(shown_without.status.state, StateDto::Unavailable);
}

#[test]
fn days_and_instants_use_the_wire_formats() {
    assert_eq!(day(date!(2026 - 02 - 03)), "2026-02-03");
    assert_eq!(
        instant(datetime!(2026-12-10 12:00 +7)),
        "2026-12-10T05:00:00Z"
    );
}

fn table_rows(table: &TableDto) -> Vec<(GroupKindDto, Option<&str>, Option<i64>)> {
    table
        .groups
        .iter()
        .map(|row| (row.kind, row.label.as_deref(), row.views.value))
        .collect()
}

/// AC-01/AC-02: the main groups and the hidden rest add up to the site total; “Truyện ngắn” (one
/// work) is hidden together with the next smallest group, so neither follows from the total or
/// the other rows. Themes have no share and no rest row: “Ký ức” is withdrawn because, beside
/// “Gia đình”, it would isolate the single “Truyện ngắn” work in the hidden rest.
#[test]
fn main_groups_partition_the_total_and_small_groups_hide_together() {
    let overview = week(&read(fresh(), rows(date!(2026 - 11 - 26), 14)));
    let views = &overview.views;
    // 107..=113 now: Thơ 770 − 7 × 52, “Chưa phân loại” 7 × 30, the rest 7 × (20 + 2).
    assert_eq!(views.site.value, Some(770));
    assert_eq!(views.by_form.status.state, StateDto::Observed);
    assert_eq!(
        table_rows(&views.by_form),
        [
            (GroupKindDto::Tag, Some("Thơ"), Some(406)),
            (GroupKindDto::Unclassified, None, Some(210)),
            (GroupKindDto::Hidden, None, Some(154)),
        ]
    );
    let sum: i64 = views
        .by_form
        .groups
        .iter()
        .filter_map(|r| r.views.value)
        .sum();
    assert_eq!(Some(sum), views.site.value);
    // Visible in both periods: compared; the hidden rest never.
    let changes: Vec<_> = views
        .by_form
        .groups
        .iter()
        .map(|row| row.views.change.map(|c| (c.comparison, c.absolute)))
        .collect();
    assert_eq!(
        changes,
        [
            Some((ComparisonDto::Delta, Some(49))),
            Some((ComparisonDto::Delta, Some(0))),
            None,
        ]
    );
    assert_eq!(
        views.by_form.groups[0].tag_id.as_deref(),
        Some(THO.to_string().as_str())
    );

    assert_eq!(views.by_theme.status.state, StateDto::Observed);
    assert_eq!(
        table_rows(&views.by_theme),
        [(GroupKindDto::Tag, Some("Gia đình"), Some(560))]
    );
    assert_eq!(
        views.by_theme.groups[0].views.change.map(|c| c.absolute),
        Some(Some(49))
    );
}

/// A group visible now but hidden in the previous period shows its value without a change that
/// would give the hidden value back.
#[test]
fn a_group_hidden_in_the_previous_period_is_not_compared() {
    let mut days = rows(date!(2026 - 11 - 26), 14);
    // The previous week is all Thơ: “Chưa phân loại” has no views there.
    for day in &mut days[..7] {
        day.works = 19;
    }
    let overview = week(&read(fresh(), days));
    let unclassified = overview
        .views
        .by_form
        .groups
        .iter()
        .find(|row| row.kind == GroupKindDto::Unclassified)
        .unwrap();
    assert_eq!(unclassified.views.value, Some(210));
    let change = unclassified.views.change.unwrap();
    assert_ne!(change.comparison, ComparisonDto::Delta);
    assert_eq!(change.absolute, None);
}

/// One main group equal to the total reveals nothing more: its row is the total.
#[test]
fn a_single_main_group_is_the_total() {
    let mut days = rows(date!(2026 - 11 - 26), 14);
    for day in &mut days {
        day.works = 19;
    }
    let views = week(&read(fresh(), days)).views;
    assert_eq!(
        table_rows(&views.by_form),
        [(GroupKindDto::Tag, Some("Thơ"), Some(770))]
    );
    assert_eq!(
        table_rows(&views.by_theme),
        [(GroupKindDto::Tag, Some("Gia đình"), Some(770))]
    );
}

/// Group rows that do not add up to the site rows (an upgrade before the next pass, or a
/// contradiction) make both tables unavailable; the site number stays.
#[test]
fn groups_that_contradict_the_site_rows_are_unavailable() {
    let ViewsInput::Read(mut read) = read(fresh(), rows(date!(2026 - 11 - 26), 14)) else {
        unreachable!()
    };
    for missing in [true, false] {
        let mut broken = read.clone();
        if missing {
            broken.groups.clear();
            broken.atoms.clear();
        } else {
            // A main group of a day in the current period.
            let row = broken
                .groups
                .iter_mut()
                .find(|g| g.day == date!(2026 - 12 - 05) && matches!(g.group, GroupKey::Form(_)))
                .unwrap();
            row.views += 1;
        }
        let views = week(&ViewsInput::Read(broken)).views;
        assert_eq!(views.site.value, Some(770));
        for table in [&views.by_form, &views.by_theme] {
            assert_eq!(table.status.state, StateDto::Unavailable, "{missing}");
            assert_eq!(table.status.reason, Some(ReasonDto::Inconsistent));
            assert!(table.groups.is_empty());
        }
    }
    // A label missing from the read is a contradiction too, never an unnamed row.
    read.labels.retain(|label| label.tag != THO);
    let views = week(&ViewsInput::Read(read)).views;
    assert_eq!(views.by_form.status.state, StateDto::Unavailable);
}

/// Below the sample, the tables are suppressed with the total; without a source, they carry its
/// state; today they are never compared.
#[test]
fn tables_follow_the_site_state() {
    let mut days = rows(date!(2026 - 11 - 26), 14);
    for day in &mut days {
        day.works = 4;
        day.authors = 3;
    }
    let views = week(&read(fresh(), days)).views;
    assert_eq!(views.site.status.state, StateDto::Suppressed);
    for table in [&views.by_form, &views.by_theme] {
        assert_eq!(table.status.state, StateDto::Suppressed);
        assert!(table.groups.is_empty());
    }

    let views = week(&ViewsInput::Off).views;
    assert_eq!(views.by_form.status.state, StateDto::Disabled);

    let overview = overview(
        PeriodDto::Today,
        &read(fresh(), rows(date!(2026 - 12 - 03), 8)),
    );
    let views = &overview.views;
    assert_eq!(views.by_form.status.state, StateDto::Observed);
    assert!(!views.by_form.groups.is_empty());
    for row in views.by_form.groups.iter().chain(&views.by_theme.groups) {
        match row.kind {
            GroupKindDto::Hidden => assert_eq!(row.views.change, None),
            _ => {
                let change = row.views.change.unwrap();
                assert_eq!(
                    (change.comparison, change.absolute),
                    (ComparisonDto::Provisional, None)
                );
            }
        }
    }
}

/// ANL-M-04..06: new works and their authors are shown and compared; older works still read are
/// shown when both they and the other viewed works pass the sample; coverage counts the works
/// left out. Each block is independent of the views block.
#[test]
fn content_counts_new_and_older_works_with_their_coverage() {
    let content = week(&read(fresh(), rows(date!(2026 - 11 - 26), 14))).content;
    assert_eq!(content.new_works.status.state, StateDto::Observed);
    assert_eq!(content.new_works.value, Some(12));
    assert_eq!(content.new_works.change.unwrap().absolute, Some(2));
    assert_eq!(content.new_authors.value, Some(9));
    assert_eq!(content.old_works_viewed.value, Some(6));
    assert_eq!(content.old_works_viewed.change.unwrap().absolute, Some(1));
    assert_eq!(content.old_works_views.value, Some(150));
    assert_eq!(content.excluded_works.value, Some(3));
    assert_eq!(content.excluded_works.change, None);
    // New works cover every retained day up to the watermark, not only counted views.
    assert!(content.new_works.status.coverage_from.is_some());

    // The views block failing leaves the content block alone.
    let failed = week(&ViewsInput::Failed(ReasonDto::ReadCapacity));
    assert_eq!(failed.views.site.status.state, StateDto::Unavailable);
    assert_eq!(failed.content.new_works.value, Some(12));
}

#[test]
fn older_works_hide_when_either_part_is_small() {
    let input = |old: u64, old_views: u64| {
        let mut current = window(date!(2026 - 12 - 09), 7, 12, 9, old, old_views);
        if old == 0 {
            // Every viewed work is in the rest, with every viewed author.
            current.other_authors = current.viewed_authors;
        }
        ContentInput::Read(ContentRead {
            source: fresh(),
            windows: vec![current, window(date!(2026 - 12 - 02), 7, 10, 8, 5, 120)],
        })
    };
    let days = read(fresh(), rows(date!(2026 - 11 - 26), 14));
    // Four older works: below the sample, and the rest would give them back.
    let content = overview_with(PeriodDto::Last7Days, &days, &input(4, 100)).content;
    assert_eq!(content.old_works_viewed.status.state, StateDto::Suppressed);
    assert_eq!(content.old_works_views.value, None);
    assert_eq!(content.old_works_views.change.unwrap().absolute, None);
    // Seventeen of twenty: the other three works are below the sample.
    let content = overview_with(PeriodDto::Last7Days, &days, &input(17, 600)).content;
    assert_eq!(content.old_works_viewed.status.state, StateDto::Suppressed);
    // None: a value, since it reveals nothing beyond the viewed total.
    let content = overview_with(PeriodDto::Last7Days, &days, &input(0, 0)).content;
    assert_eq!(content.old_works_viewed.value, Some(0));
    assert_eq!(content.old_works_views.value, Some(0));
}

/// A window the last pass did not compute is `unavailable` (`not_computed`), never 0.
#[test]
fn a_window_no_pass_computed_is_not_zero() {
    let days = read(fresh(), rows(date!(2026 - 11 - 26), 14));
    let empty = ContentInput::Read(ContentRead {
        source: fresh(),
        windows: Vec::new(),
    });
    let content = overview_with(PeriodDto::Last7Days, &days, &empty).content;
    for count in [
        &content.new_works,
        &content.new_authors,
        &content.old_works_viewed,
        &content.old_works_views,
        &content.excluded_works,
    ] {
        assert_eq!(count.status.state, StateDto::Unavailable);
        assert_eq!(count.status.reason, Some(ReasonDto::NotComputed));
        assert_eq!(count.value, None);
    }
    let failed = overview_with(
        PeriodDto::Last7Days,
        &days,
        &ContentInput::Failed(ReasonDto::ReadCapacity),
    );
    assert_eq!(
        failed.content.new_works.status.reason,
        Some(ReasonDto::ReadCapacity)
    );
    assert_eq!(failed.views.site.value, Some(770));
}
