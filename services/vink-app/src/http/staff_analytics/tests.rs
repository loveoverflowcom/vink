//! The overview from given source facts: every state of the dictionary, disclosure of the days,
//! the change and the independence of the blocks. PostgreSQL, admission and the HTTP route are
//! `tests/postgres/staff_session/analytics.rs`.

use time::macros::{date, datetime};
use time::{Date, Duration, OffsetDateTime};

use super::views::{self, ViewsInput};
use super::*;
use crate::domain::analytics::period::PeriodKind;
use crate::persistence::analytics::{SourceState, ViewDay, ViewsRead};

/// 12:00 on 10/12/2026 in Vietnam.
const NOW: OffsetDateTime = datetime!(2026-12-10 05:00 UTC);
const TRAFFIC: &str = "https://stats.example/vink";

fn fresh() -> SourceState {
    SourceState {
        coverage_from: Some(datetime!(2026-11-01 00:00 UTC)),
        watermark: Some(NOW - Duration::minutes(4)),
        failure: None,
        job_disabled: false,
    }
}

/// Fourteen days (the previous 7-day period and this one) of 100 + n views, 6 works, 3 authors.
fn rows(first: Date, days: i64) -> Vec<ViewDay> {
    (0..days)
        .map(|n| ViewDay {
            day: first + Duration::days(n),
            views: 100 + n as u64,
            works: 6,
            authors: 3,
        })
        .collect()
}

fn read(source: SourceState, days: Vec<ViewDay>) -> ViewsInput {
    ViewsInput::Read(ViewsRead { source, days })
}

fn overview(period: PeriodDto, input: &ViewsInput) -> OverviewDto {
    let resolved = Period::resolve(period.kind(), NOW).unwrap();
    overview_dto(period, resolved, input, Some(TRAFFIC), NOW)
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
            .map(|row| ViewDay { works: 4, ..row })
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
    for block in ["content", "responses", "members", "search"] {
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
    assert_eq!(
        overview.content.new_works.change.unwrap().comparison,
        ComparisonDto::Unavailable
    );
    assert_eq!(overview.members.contributors_day.change, None);
    assert_eq!(
        json["views"]["by_form"]["status"]["state"],
        "not_implemented"
    );
    assert_eq!(
        json["views"]["by_theme"]["status"]["state"],
        "not_implemented"
    );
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
