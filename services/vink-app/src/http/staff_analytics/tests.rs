//! The overview from given source facts: every state of the dictionary, disclosure of the days,
//! the change and the independence of the blocks. PostgreSQL, admission and the HTTP route are
//! `tests/postgres/staff_session/analytics.rs`.

use std::collections::BTreeSet;

use time::macros::{date, datetime};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::content::ContentInput;
use super::members::ContributorsInput;
use super::responses::ResponsesInput;
use super::search::SearchInput;
use super::views::{self, ViewsInput};
use super::*;
use crate::domain::analytics::contributors::{Cohorts, Partition, oldest_kept};
use crate::domain::analytics::period::{PeriodKind, Span, day_start};
use crate::domain::analytics::window::Window;
use crate::persistence::analytics::contributors::{
    ContributorWindow, ContributorsRead, ReturnSample,
};
use crate::persistence::analytics::responses::{Board, CommentDay, ResponsesRead, TopCandidate};
use crate::persistence::analytics::search::{
    DayCounts, GroupCounts, SearchDay, SearchGroup, SearchRead,
};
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

/// Works of the Top fixture, in ascending id order.
const WORK_A: Uuid = Uuid::from_u128(0xb1000000_0000_4000_8000_000000000001);
const WORK_B: Uuid = Uuid::from_u128(0xb1000000_0000_4000_8000_000000000002);
const WORK_C: Uuid = Uuid::from_u128(0xb1000000_0000_4000_8000_000000000003);
const WORK_D: Uuid = Uuid::from_u128(0xb1000000_0000_4000_8000_000000000004);

/// Fifteen comment days from 26/11 to today: 3 roots and 5 + n replies on day n.
fn comment_days() -> Vec<CommentDay> {
    (0..15)
        .map(|n| CommentDay {
            day: date!(2026 - 11 - 26) + Duration::days(n),
            roots: 3,
            replies: 5 + n as u64,
        })
        .collect()
}

fn candidate(
    board: Board,
    rank: u16,
    work: Uuid,
    value: u64,
    split: Option<(u64, u64)>,
    title: Option<&str>,
) -> TopCandidate {
    TopCandidate {
        board,
        rank,
        work,
        value,
        split,
        title: title.map(str::to_owned),
    }
}

/// The Top fixture as the job stored it and the read checked it: B and A tie on Thấm (A ranks
/// first by id), C left the public catalog since the pass; A and D lead the comments.
fn candidates() -> Vec<TopCandidate> {
    vec![
        candidate(
            Board::Commented,
            1,
            WORK_A,
            13,
            Some((4, 9)),
            Some("Mùa thu Hà Nội"),
        ),
        candidate(
            Board::Commented,
            2,
            WORK_D,
            3,
            Some((2, 1)),
            Some("Thư gửi mẹ"),
        ),
        candidate(Board::Endorsed, 1, WORK_A, 12, None, Some("Mùa thu Hà Nội")),
        candidate(Board::Endorsed, 2, WORK_B, 12, None, Some("Bến sông quê")),
        candidate(Board::Endorsed, 3, WORK_C, 7, None, None),
    ]
}

/// The candidates behind `staff.analytics.overview.json`, which the PostgreSQL contract test
/// reproduces: the seed's public sample work leads both tables; C, second by Thấm at the pass,
/// is no longer readable.
fn golden_candidates() -> Vec<TopCandidate> {
    let title = Some(crate::dev_seed::SAMPLE_TITLE);
    let sample = crate::dev_seed::SAMPLE_WORK;
    vec![
        candidate(Board::Commented, 1, sample, 13, Some((4, 9)), title),
        candidate(Board::Endorsed, 1, sample, 12, None, title),
        candidate(Board::Endorsed, 2, WORK_C, 7, None, None),
    ]
}

fn responses_read(source: SourceState) -> ResponsesInput {
    ResponsesInput::Read(ResponsesRead {
        source,
        days: comment_days(),
        candidates: golden_candidates(),
    })
}

fn with_candidates(candidates: Vec<TopCandidate>) -> ResponsesInput {
    ResponsesInput::Read(ResponsesRead {
        source: fresh(),
        days: comment_days(),
        candidates,
    })
}

/// The contributors source of the fixture: the 35 days kept on 10/12 and a pass 4 minutes ago.
fn contributors_source() -> SourceState {
    SourceState {
        coverage_from: Some(day_start(oldest_kept(date!(2026 - 12 - 10)).unwrap())),
        ..fresh()
    }
}

/// DAU/WAU/MAU ending 09/12 (6, 18, 40) and today so far (3, 17, 41).
fn contributor_windows() -> Vec<ContributorWindow> {
    [
        (date!(2026 - 12 - 09), 1, 6),
        (date!(2026 - 12 - 09), 7, 18),
        (date!(2026 - 12 - 09), 30, 40),
        (date!(2026 - 12 - 10), 1, 3),
        (date!(2026 - 12 - 10), 7, 17),
        (date!(2026 - 12 - 10), 30, 41),
    ]
    .into_iter()
    .map(|(last, days, contributors)| ContributorWindow {
        window: Window::new(last, days).unwrap(),
        contributors,
    })
    .collect()
}

fn sample(cohorts: Cohorts, people: u64, size: u64, returned: u64) -> ReturnSample {
    ReturnSample {
        cohorts,
        people,
        size,
        returned,
    }
}

/// The cohort samples of the periods ending 09/12, as `(people, size, returned)` of the week, the
/// rest and the month of each lag. D1: both parts pass ANL-07. D7: the week has 8 people, so it
/// and the rest are hidden and only the month is shown. D30: the kept days cut the month to the
/// week (06/11..09/11, returns from 06/12), partial.
fn contributor_returns() -> Vec<ReturnSample> {
    let last = date!(2026 - 12 - 09);
    let oldest = oldest_kept(date!(2026 - 12 - 10)).unwrap();
    let parts = |lag| Partition::of(last, oldest, lag);
    let d1 = parts(1);
    let d7 = parts(7);
    let d30 = parts(30);
    vec![
        sample(d1.week.unwrap(), 12, 30, 9),
        sample(d1.rest.unwrap(), 25, 80, 20),
        sample(d1.month.unwrap(), 30, 110, 29),
        sample(d7.week.unwrap(), 8, 20, 3),
        sample(d7.rest.unwrap(), 20, 60, 10),
        sample(d7.month.unwrap(), 24, 80, 13),
        sample(d30.month.unwrap(), 15, 40, 6),
    ]
}

/// The search source of the fixture: sampling since 20/11, flushed 30 seconds ago.
fn search_source() -> SourceState {
    SourceState {
        coverage_from: Some(datetime!(2026-11-20 03:00 UTC)),
        watermark: Some(NOW - Duration::seconds(30)),
        failure: None,
        job_disabled: false,
    }
}

/// The search samples of the fixture's 7-day period (03/12–09/12): 500 observed, 60 empty, 3
/// dropped on 05/12. Thơ has 120 samples, Truyện ngắn 26, Tản văn exactly 20 and Ký ức 19 (hidden).
fn search_read(source: SourceState) -> SearchInput {
    let requests = [70, 64, 80, 75, 66, 71, 74];
    let empty = [9, 8, 10, 7, 9, 8, 9];
    let days = (0..7)
        .map(|n| SearchDay {
            day: date!(2026 - 12 - 03) + Duration::days(n as i64),
            counts: DayCounts {
                requests: requests[n],
                empty: empty[n],
                dropped: if n == 2 { 3 } else { 0 },
            },
        })
        .collect();
    let groups = [
        (THO, 120, 18),
        (TRUYEN, 26, 9),
        (TAN_VAN, 20, 0),
        (KY_UC, 19, 7),
    ]
    .into_iter()
    .map(|(tag, requests, empty)| SearchGroup {
        tag,
        counts: GroupCounts { requests, empty },
    })
    .collect();
    SearchInput::Read(SearchRead {
        source,
        disabled: false,
        days,
        groups,
        gaps: Vec::new(),
        labels: labels(),
    })
}

fn contributors_read(source: SourceState) -> ContributorsInput {
    ContributorsInput::Read(ContributorsRead {
        source,
        windows: contributor_windows(),
        returns: contributor_returns(),
    })
}

fn overview_every(
    period: PeriodDto,
    input: &ViewsInput,
    content: &ContentInput,
    responses: &ResponsesInput,
    contributors: &ContributorsInput,
) -> OverviewDto {
    let search = search_read(search_source());
    overview_searched(period, input, content, responses, contributors, &search)
}

fn overview_searched(
    period: PeriodDto,
    input: &ViewsInput,
    content: &ContentInput,
    responses: &ResponsesInput,
    contributors: &ContributorsInput,
    search: &SearchInput,
) -> OverviewDto {
    let resolved = Period::resolve(period.kind(), NOW).unwrap();
    let inputs = Inputs {
        views: input,
        content,
        responses,
        contributors,
        search,
    };
    overview_dto(period, resolved, inputs, Some(TRAFFIC), NOW)
}

fn overview_all(
    period: PeriodDto,
    input: &ViewsInput,
    content: &ContentInput,
    responses: &ResponsesInput,
) -> OverviewDto {
    let contributors = contributors_read(contributors_source());
    overview_every(period, input, content, responses, &contributors)
}

fn overview_with(period: PeriodDto, input: &ViewsInput, content: &ContentInput) -> OverviewDto {
    overview_all(period, input, content, &responses_read(fresh()))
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
        assert_eq!(
            overview.responses,
            week(&read(fresh(), Vec::new())).responses
        );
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
    for (block, value) in [("members", &json["members"]["new_accounts"])] {
        let mut stack = vec![value];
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
        overview.members.new_accounts.change.unwrap().comparison,
        ComparisonDto::Unavailable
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

fn responses_of(period: PeriodDto, responses: &ResponsesInput) -> ResponsesBlockDto {
    let days = read(fresh(), rows(date!(2026 - 11 - 26), 14));
    overview_all(period, &days, &content_read(fresh()), responses).responses
}

/// `(rank, work, title, value, roots, replies)` of a Top row.
type Row<'a> = (i32, Uuid, &'a str, i64, Option<i64>, Option<i64>);

fn top_rows(table: &TableDto) -> Vec<Row<'_>> {
    table
        .top
        .iter()
        .map(|row| {
            (
                row.rank,
                Uuid::parse_str(&row.work_id).unwrap(),
                row.title.as_str(),
                row.value,
                row.root_comments,
                row.replies,
            )
        })
        .collect()
}

/// #1032 AC-01: the read ranks the candidates still eligible, ties by work id; a candidate that
/// left the catalog since the pass is gone; the tables are current, the same for every period,
/// and never compared.
#[test]
fn top_tables_rank_the_eligible_candidates_by_value_then_work() {
    let block = responses_of(PeriodDto::Last7Days, &with_candidates(candidates()));
    assert_eq!(block.top_endorsed.status.state, StateDto::Observed);
    assert_eq!(
        top_rows(&block.top_endorsed),
        [
            (1, WORK_A, "Mùa thu Hà Nội", 12, None, None),
            (2, WORK_B, "Bến sông quê", 12, None, None),
        ]
    );
    assert_eq!(
        top_rows(&block.top_commented),
        [
            (1, WORK_A, "Mùa thu Hà Nội", 13, Some(4), Some(9)),
            (2, WORK_D, "Thư gửi mẹ", 3, Some(2), Some(1)),
        ]
    );
    assert!(block.top_endorsed.groups.is_empty());
    for period in [PeriodDto::Today, PeriodDto::Last30Days] {
        let other = responses_of(period, &with_candidates(candidates()));
        assert_eq!(other.top_endorsed, block.top_endorsed);
        assert_eq!(other.top_commented, block.top_commented);
    }

    // Stored in another order, the same facts give the same table.
    let mut shuffled = candidates();
    shuffled.reverse();
    let input = with_candidates(shuffled);
    assert_eq!(
        responses_of(PeriodDto::Last7Days, &input).top_endorsed,
        block.top_endorsed
    );

    // No candidate at all is a real empty table, not a missing one.
    let empty = responses_of(PeriodDto::Last7Days, &with_candidates(Vec::new()));
    assert_eq!(empty.top_endorsed.status.state, StateDto::Observed);
    assert!(empty.top_endorsed.top.is_empty());
}

/// ANL-M-07: when the job kept K candidates and fewer than ten are still eligible, works beyond
/// the list may belong in the table: `partial`, without a span, rows kept.
#[test]
fn a_top_table_whose_candidates_ran_out_is_partial() {
    use crate::domain::analytics::top::TOP_CANDIDATES;
    let list = |stored: usize, eligible: usize| {
        let candidates = (0..stored)
            .map(|n| {
                let work = Uuid::from_u128(0xc100_0000_0000_4000_8000_0000_0000_0000 + n as u128);
                let title = (n < eligible).then_some("Tác phẩm");
                candidate(
                    Board::Endorsed,
                    n as u16 + 1,
                    work,
                    100 - n as u64,
                    None,
                    title,
                )
            })
            .collect();
        with_candidates(candidates)
    };
    let table =
        |stored, eligible| responses_of(PeriodDto::Last7Days, &list(stored, eligible)).top_endorsed;

    let short = table(TOP_CANDIDATES, 9);
    assert_eq!(short.status.state, StateDto::Partial);
    assert_eq!(
        (
            short.status.covered_from.as_deref(),
            short.status.covered_until.as_deref()
        ),
        (None, None)
    );
    assert_eq!(short.top.len(), 9);
    let enough = table(TOP_CANDIDATES, 10);
    assert_eq!(enough.status.state, StateDto::Observed);
    assert_eq!(enough.top.len(), 10);
    assert_eq!(enough.top[9].value, 91);
    // The job kept every work with a value: three survivors are the whole table.
    let all = table(TOP_CANDIDATES - 1, 3);
    assert_eq!(all.status.state, StateDto::Observed);
    assert_eq!(all.top.len(), 3);
}

/// #1032 AC-04 (DTO): a Top row names a work, its public title and the table's unit only.
#[test]
fn top_rows_carry_no_view_count_and_no_person() {
    let block = responses_of(PeriodDto::Last7Days, &responses_read(fresh()));
    let json = serde_json::to_value(&block).unwrap();
    for table in ["top_endorsed", "top_commented"] {
        for row in json[table]["top"].as_array().unwrap() {
            let keys: BTreeSet<&str> = row
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            let expected = [
                "rank",
                "work_id",
                "title",
                "value",
                "root_comments",
                "replies",
            ];
            assert_eq!(keys, BTreeSet::from(expected), "{table}");
        }
    }
}

/// ANL-M-09: the comments of the period still public, roots and replies apart, compared with
/// the previous period; today is provisional.
#[test]
fn public_comments_of_the_period_are_summed_and_compared() {
    let block = responses_of(PeriodDto::Last7Days, &responses_read(fresh()));
    // 03/12..09/12 are days 7..13: 7·3 roots; replies 12 + .. + 18.
    assert_eq!(block.root_comments.status.state, StateDto::Observed);
    assert_eq!(block.root_comments.value, Some(21));
    assert_eq!(block.replies.value, Some(105));
    let roots = block.root_comments.change.unwrap();
    assert_eq!(
        (roots.comparison, roots.absolute),
        (ComparisonDto::Delta, Some(0))
    );
    let replies = block.replies.change.unwrap();
    // 26/11..02/12: replies 5 + .. + 11 = 56.
    assert_eq!(
        (
            replies.comparison,
            replies.absolute,
            replies.relative_numerator,
            replies.relative_denominator
        ),
        (ComparisonDto::Delta, Some(49), Some(49), Some(56))
    );

    let today = responses_of(PeriodDto::Today, &responses_read(fresh()));
    assert_eq!(today.root_comments.value, Some(3));
    assert_eq!(today.replies.value, Some(19));
    assert_eq!(
        today.replies.change.unwrap().comparison,
        ComparisonDto::Provisional
    );

    // A covered day without a row: the counts are unavailable, the Top tables stay.
    let mut days = comment_days();
    days.remove(10);
    let input = ResponsesInput::Read(ResponsesRead {
        source: fresh(),
        days,
        candidates: candidates(),
    });
    let broken = responses_of(PeriodDto::Last7Days, &input);
    assert_eq!(broken.root_comments.status.state, StateDto::Unavailable);
    assert_eq!(
        broken.root_comments.status.reason,
        Some(ReasonDto::Inconsistent)
    );
    assert_eq!(broken.replies.value, None);
    assert_eq!(broken.top_endorsed.top.len(), 2);
}

/// The responses source's own states: each reaches every number of the block and no other block.
#[test]
fn the_responses_source_keeps_its_state_in_its_block() {
    let stale = SourceState {
        watermark: Some(NOW - Duration::minutes(40)),
        failure: Some(Failure::Lock),
        ..fresh()
    };
    let cases = [
        (
            responses_read(stale),
            StateDto::Stale,
            Some(ReasonDto::SourceLock),
        ),
        (
            responses_read(SourceState {
                job_disabled: true,
                ..fresh()
            }),
            StateDto::Disabled,
            Some(ReasonDto::JobDisabled),
        ),
        (
            ResponsesInput::Read(ResponsesRead {
                source: SourceState::default(),
                ..ResponsesRead::default()
            }),
            StateDto::NotCollected,
            None,
        ),
        (
            ResponsesInput::Read(ResponsesRead {
                source: SourceState {
                    failure: Some(Failure::Timeout),
                    ..SourceState::default()
                },
                ..ResponsesRead::default()
            }),
            StateDto::Unavailable,
            Some(ReasonDto::SourceTimeout),
        ),
        (
            ResponsesInput::Off,
            StateDto::Disabled,
            Some(ReasonDto::ServingDisabled),
        ),
        (
            ResponsesInput::Failed(ReasonDto::ReadCapacity),
            StateDto::Unavailable,
            Some(ReasonDto::ReadCapacity),
        ),
    ];
    let days = read(fresh(), rows(date!(2026 - 11 - 26), 14));
    let reference = overview_all(
        PeriodDto::Last7Days,
        &days,
        &content_read(fresh()),
        &responses_read(fresh()),
    );
    for (input, state, reason) in cases {
        let overview = overview_all(PeriodDto::Last7Days, &days, &content_read(fresh()), &input);
        let block = &overview.responses;
        for status in [
            &block.top_endorsed.status,
            &block.top_commented.status,
            &block.root_comments.status,
            &block.replies.status,
        ] {
            assert_eq!((status.state, status.reason), (state, reason), "{input:?}");
        }
        let shows = state == StateDto::Stale;
        assert_eq!(block.top_endorsed.top.is_empty(), !shows, "{input:?}");
        assert_eq!(block.root_comments.value.is_some(), shows, "{input:?}");
        if !shows {
            assert_ne!(
                block.replies.change.unwrap().comparison,
                ComparisonDto::Delta
            );
        }
        assert_eq!(overview.views, reference.views);
        assert_eq!(overview.content, reference.content);
    }
}

/// Rows that contradict each other (a split that does not add up, a work twice) publish nothing.
#[test]
fn contradicting_candidates_make_the_table_unavailable() {
    let check = |candidates: Vec<TopCandidate>, board: fn(&ResponsesBlockDto) -> &TableDto| {
        let block = responses_of(PeriodDto::Last7Days, &with_candidates(candidates));
        let table = board(&block);
        assert_eq!(table.status.state, StateDto::Unavailable);
        assert_eq!(table.status.reason, Some(ReasonDto::Inconsistent));
        assert!(table.top.is_empty());
    };
    let mut split = candidates();
    split[0].split = Some((4, 8));
    check(split, |block| &block.top_commented);
    let mut twice = candidates();
    twice[3].work = WORK_A;
    check(twice, |block| &block.top_endorsed);
}

// ---- contributors and their return (#1033) -------------------------------------------------

fn members_of(period: PeriodDto, contributors: &ContributorsInput) -> MembersBlockDto {
    let days = read(fresh(), rows(date!(2026 - 11 - 26), 14));
    overview_every(
        period,
        &days,
        &content_read(fresh()),
        &responses_read(fresh()),
        contributors,
    )
    .members
}

fn rate_of(rate: &RateDto) -> (StateDto, Option<i64>, Option<i64>) {
    (rate.status.state, rate.numerator, rate.denominator)
}

fn with_returns(edit: impl FnOnce(&mut Vec<ReturnSample>)) -> ContributorsInput {
    let mut returns = contributor_returns();
    edit(&mut returns);
    ContributorsInput::Read(ContributorsRead {
        source: contributors_source(),
        windows: contributor_windows(),
        returns,
    })
}

/// AC-01 (DTO): DAU/WAU/MAU are the windows ending at the period's last day, each one stored
/// number (distinct over the window, never a sum of days), not hidden and not compared.
#[test]
fn contributors_are_the_windows_of_the_last_day_and_never_compared() {
    let input = contributors_read(contributors_source());
    for (period, expected) in [
        (PeriodDto::Last7Days, [6, 18, 40]),
        (PeriodDto::Last30Days, [6, 18, 40]),
        (PeriodDto::Today, [3, 17, 41]),
    ] {
        let block = members_of(period, &input);
        let counts = [
            &block.contributors_day,
            &block.contributors_week,
            &block.contributors_month,
        ];
        for (count, value) in counts.into_iter().zip(expected) {
            assert_eq!(count.status.state, StateDto::Observed, "{period:?}");
            assert_eq!(count.value, Some(value), "{period:?}");
            assert_eq!(count.change, None, "{period:?}");
        }
        assert_eq!(block.new_accounts.status.state, StateDto::NotImplemented);
    }
    // A window the pass did not compute is not 0.
    let mut windows = contributor_windows();
    windows.retain(|row| row.window.days() != 7);
    let missing = ContributorsInput::Read(ContributorsRead {
        source: contributors_source(),
        windows,
        returns: contributor_returns(),
    });
    let block = members_of(PeriodDto::Last7Days, &missing);
    assert_eq!(block.contributors_week.status.state, StateDto::Unavailable);
    assert_eq!(
        block.contributors_week.status.reason,
        Some(ReasonDto::NotComputed)
    );
    assert_eq!(block.contributors_week.value, None);
    assert_eq!(block.contributors_day.value, Some(6));
}

/// AC-02/AC-03 (DTO): a rate sums the cohorts whose return day is in the period, shows numerator
/// and denominator, is hidden below 10 people with the part that would give it back, and is
/// partial where the kept days cut its cohorts. Today has no return day that has ended.
#[test]
fn a_return_rate_reads_the_cohorts_that_return_in_the_period() {
    let input = contributors_read(contributors_source());
    let week = members_of(PeriodDto::Last7Days, &input);
    assert_eq!(
        rate_of(&week.return_day_1),
        (StateDto::Observed, Some(9), Some(30))
    );
    assert_eq!(
        rate_of(&week.return_day_7),
        (StateDto::Suppressed, None, None)
    );
    assert_eq!(
        rate_of(&week.return_day_30),
        (StateDto::Partial, Some(6), Some(40))
    );
    let covered = &week.return_day_30.status;
    assert_eq!(
        (
            covered.covered_from.as_deref(),
            covered.covered_until.as_deref()
        ),
        (Some("2026-12-05T17:00:00Z"), Some("2026-12-09T17:00:00Z"))
    );

    let month = members_of(PeriodDto::Last30Days, &input);
    assert_eq!(
        rate_of(&month.return_day_1),
        (StateDto::Observed, Some(29), Some(110))
    );
    // D7 of 30 days: the cohorts before 06/11 are not kept, so the returns from 13/11 only.
    assert_eq!(
        rate_of(&month.return_day_7),
        (StateDto::Partial, Some(13), Some(80))
    );
    assert_eq!(
        month.return_day_7.status.covered_from.as_deref(),
        Some("2026-11-12T17:00:00Z")
    );
    assert_eq!(
        rate_of(&month.return_day_30),
        (StateDto::Partial, Some(6), Some(40))
    );

    let today = members_of(PeriodDto::Today, &input);
    for rate in [
        &today.return_day_1,
        &today.return_day_7,
        &today.return_day_30,
    ] {
        assert_eq!(rate_of(rate), (StateDto::NotCollected, None, None));
    }
}

/// ANL-07 beside the other period: a week that passes alone is hidden when the rest of the month
/// does not, since the month minus the week would give the rest back.
#[test]
fn a_week_is_hidden_when_the_rest_of_the_month_would_follow_from_it() {
    let last = date!(2026 - 12 - 09);
    let oldest = oldest_kept(date!(2026 - 12 - 10)).unwrap();
    let d1 = Partition::of(last, oldest, 1);
    let small_rest = with_returns(|returns| {
        for row in returns.iter_mut() {
            if Some(row.cohorts) == d1.rest {
                *row = sample(row.cohorts, 5, 80, 20);
            }
        }
    });
    let week = members_of(PeriodDto::Last7Days, &small_rest);
    assert_eq!(
        rate_of(&week.return_day_1),
        (StateDto::Suppressed, None, None)
    );
    let month = members_of(PeriodDto::Last30Days, &small_rest);
    assert_eq!(
        rate_of(&month.return_day_1),
        (StateDto::Observed, Some(29), Some(110))
    );
    // A month below 10 people hides every rate of its lag.
    let small_month = with_returns(|returns| {
        returns.retain(|row| row.cohorts.lag() != 1);
        let week = d1.week.unwrap();
        let rest = d1.rest.unwrap();
        let month = d1.month.unwrap();
        returns.extend([
            sample(week, 4, 6, 1),
            sample(rest, 5, 9, 2),
            sample(month, 9, 15, 3),
        ]);
    });
    for period in [PeriodDto::Last7Days, PeriodDto::Last30Days] {
        let block = members_of(period, &small_month);
        assert_eq!(
            rate_of(&block.return_day_1),
            (StateDto::Suppressed, None, None)
        );
    }
}

/// "Mẫu 0 → không có cohort": an empty sample is 0 of 0, never hidden and never a missing number.
#[test]
fn an_empty_sample_is_zero_of_zero() {
    let last = date!(2026 - 12 - 09);
    let oldest = oldest_kept(date!(2026 - 12 - 10)).unwrap();
    let d1 = Partition::of(last, oldest, 1);
    let empty_week = with_returns(|returns| {
        returns.retain(|row| row.cohorts.lag() != 1);
        returns.extend([
            sample(d1.week.unwrap(), 0, 0, 0),
            sample(d1.rest.unwrap(), 25, 80, 20),
            sample(d1.month.unwrap(), 25, 80, 20),
        ]);
    });
    let week = members_of(PeriodDto::Last7Days, &empty_week);
    assert_eq!(
        rate_of(&week.return_day_1),
        (StateDto::Observed, Some(0), Some(0))
    );
    let month = members_of(PeriodDto::Last30Days, &empty_week);
    assert_eq!(
        rate_of(&month.return_day_1),
        (StateDto::Observed, Some(20), Some(80))
    );
}

/// A range the pass did not compute is `not_computed`; ranges that contradict each other are
/// `inconsistent`. Neither is 0, and neither changes another lag.
#[test]
fn a_missing_or_contradicting_range_makes_the_rate_unavailable() {
    let last = date!(2026 - 12 - 09);
    let oldest = oldest_kept(date!(2026 - 12 - 10)).unwrap();
    let d1 = Partition::of(last, oldest, 1);
    let missing = with_returns(|returns| returns.retain(|row| Some(row.cohorts) != d1.rest));
    let week = members_of(PeriodDto::Last7Days, &missing);
    assert_eq!(
        rate_of(&week.return_day_1),
        (StateDto::Unavailable, None, None)
    );
    assert_eq!(
        week.return_day_1.status.reason,
        Some(ReasonDto::NotComputed)
    );
    assert_eq!(
        rate_of(&week.return_day_30),
        (StateDto::Partial, Some(6), Some(40))
    );
    let contradicting = with_returns(|returns| {
        for row in returns.iter_mut() {
            if Some(row.cohorts) == d1.week {
                *row = sample(row.cohorts, 12, 31, 9);
            }
        }
    });
    let week = members_of(PeriodDto::Last7Days, &contradicting);
    assert_eq!(
        rate_of(&week.return_day_1),
        (StateDto::Unavailable, None, None)
    );
    assert_eq!(
        week.return_day_1.status.reason,
        Some(ReasonDto::Inconsistent)
    );
    assert_eq!(week.contributors_week.value, Some(18));
}

/// The contributors source's own states reach every contributor number and no other block; new
/// accounts stay not implemented.
#[test]
fn the_contributors_source_keeps_its_state_in_its_block() {
    let never = SourceState {
        coverage_from: None,
        watermark: None,
        ..fresh()
    };
    let stale = SourceState {
        watermark: Some(NOW - Duration::minutes(40)),
        failure: Some(Failure::Timeout),
        ..contributors_source()
    };
    let job_off = SourceState {
        job_disabled: true,
        ..contributors_source()
    };
    let cases = [
        (
            ContributorsInput::Off,
            StateDto::Disabled,
            Some(ReasonDto::ServingDisabled),
        ),
        (
            ContributorsInput::Failed(ReasonDto::ReadTimeout),
            StateDto::Unavailable,
            Some(ReasonDto::ReadTimeout),
        ),
        (contributors_read(never), StateDto::NotCollected, None),
        (
            contributors_read(job_off),
            StateDto::Disabled,
            Some(ReasonDto::JobDisabled),
        ),
        (
            contributors_read(stale),
            StateDto::Stale,
            Some(ReasonDto::SourceTimeout),
        ),
    ];
    let days = read(fresh(), rows(date!(2026 - 11 - 26), 14));
    let reference = overview_all(
        PeriodDto::Last7Days,
        &days,
        &content_read(fresh()),
        &responses_read(fresh()),
    );
    for (input, state, reason) in cases {
        let overview = overview_every(
            PeriodDto::Last7Days,
            &days,
            &content_read(fresh()),
            &responses_read(fresh()),
            &input,
        );
        let block = &overview.members;
        for status in [
            &block.contributors_day.status,
            &block.contributors_week.status,
            &block.contributors_month.status,
        ] {
            assert_eq!((status.state, status.reason), (state, reason), "{input:?}");
        }
        let shows = state == StateDto::Stale;
        assert_eq!(block.contributors_day.value.is_some(), shows, "{input:?}");
        assert_eq!(block.return_day_1.numerator.is_some(), shows, "{input:?}");
        if !shows {
            assert_eq!(block.return_day_1.status.state, state, "{input:?}");
        }
        assert_eq!(block.new_accounts, reference.members.new_accounts);
        assert_eq!(overview.views, reference.views);
        assert_eq!(overview.responses, reference.responses);
    }
}

fn searched(period: PeriodDto, search: &SearchInput) -> SearchBlockDto {
    let contributors = contributors_read(contributors_source());
    overview_searched(
        period,
        &read(fresh(), rows(date!(2026 - 11 - 26), 14)),
        &content_read(fresh()),
        &responses_read(fresh()),
        &contributors,
        search,
    )
    .search
}

fn with_search(source: SourceState, change: impl FnOnce(&mut SearchRead)) -> SearchInput {
    let SearchInput::Read(mut read) = search_read(source) else {
        unreachable!()
    };
    change(&mut read);
    SearchInput::Read(read)
}

#[test]
fn search_shows_the_rate_the_dropped_samples_and_groups_of_twenty() {
    let block = fixture_overview().search;
    assert_eq!(block.empty_results.status.state, StateDto::Observed);
    assert_eq!(
        (
            block.empty_results.numerator,
            block.empty_results.denominator
        ),
        (Some(60), Some(500))
    );
    assert_eq!(block.dropped_samples.status.state, StateDto::Observed);
    assert_eq!(block.dropped_samples.value, Some(3));
    assert_eq!(
        block.dropped_samples.change, None,
        "search is never compared"
    );
    let rows: Vec<_> = block
        .groups
        .iter()
        .map(|group| {
            (
                group.label.as_str(),
                group.empty_results.numerator,
                group.empty_results.denominator,
            )
        })
        .collect();
    // Most samples first; Tản văn has exactly 20, Ký ức 19 is not shown.
    assert_eq!(
        rows,
        [
            ("Thơ", Some(18), Some(120)),
            ("Truyện ngắn", Some(9), Some(26)),
            ("Tản văn", Some(0), Some(20)),
        ]
    );
    assert_eq!(block.groups[0].tag_id, THO.to_string());
    assert!(
        block
            .groups
            .iter()
            .all(|g| g.empty_results.status.state == StateDto::Observed)
    );
}

#[test]
fn a_gap_in_the_covered_period_makes_search_partial_without_a_span() {
    // A process stopped before its flush on 06/12: samples were lost, how many is unknown.
    let gap = Span {
        start: datetime!(2026-12-06 02:00 UTC),
        end: datetime!(2026-12-06 02:07 UTC),
    };
    let block = searched(
        PeriodDto::Last7Days,
        &with_search(search_source(), |read| read.gaps = vec![gap]),
    );
    let status = &block.empty_results.status;
    assert_eq!(status.state, StateDto::Partial);
    assert_eq!(
        (status.covered_from.as_ref(), status.covered_until.as_ref()),
        (None, None)
    );
    assert_eq!(block.empty_results.denominator, Some(500));
    assert_eq!(block.dropped_samples.status.state, StateDto::Partial);
    assert!(
        block
            .groups
            .iter()
            .all(|g| g.empty_results.status.state == StateDto::Partial)
    );

    // A gap outside the period, or before the source's coverage, changes nothing.
    let before = Span {
        start: datetime!(2026-11-25 02:00 UTC),
        end: datetime!(2026-11-25 03:00 UTC),
    };
    let block = searched(
        PeriodDto::Last7Days,
        &with_search(search_source(), |read| read.gaps = vec![before]),
    );
    assert_eq!(block.empty_results.status.state, StateDto::Observed);
}

#[test]
fn search_states_follow_the_source() {
    // Sampling off at the App: disabled with its own reason, no number.
    let block = searched(
        PeriodDto::Last7Days,
        &with_search(search_source(), |read| read.disabled = true),
    );
    assert_eq!(block.empty_results.status.state, StateDto::Disabled);
    assert_eq!(
        block.empty_results.status.reason,
        Some(ReasonDto::CollectionDisabled)
    );
    assert_eq!(block.empty_results.numerator, None);
    assert_eq!(block.dropped_samples.value, None);
    assert!(block.groups.is_empty());

    // The serving switch and a failed read.
    let block = searched(PeriodDto::Last7Days, &SearchInput::Off);
    assert_eq!(block.empty_results.status.state, StateDto::Disabled);
    assert_eq!(
        block.empty_results.status.reason,
        Some(ReasonDto::ServingDisabled)
    );
    let block = searched(
        PeriodDto::Last7Days,
        &SearchInput::Failed(ReasonDto::ReadTimeout),
    );
    assert_eq!(block.empty_results.status.state, StateDto::Unavailable);
    assert_eq!(
        block.dropped_samples.status.reason,
        Some(ReasonDto::ReadTimeout)
    );

    // Never sampled: not collected, never 0.
    let never = SourceState {
        coverage_from: None,
        watermark: None,
        ..search_source()
    };
    let block = searched(
        PeriodDto::Last7Days,
        &with_search(never, |read| {
            read.days.clear();
            read.groups.clear();
        }),
    );
    assert_eq!(block.empty_results.status.state, StateDto::NotCollected);
    assert_eq!(block.empty_results.denominator, None);

    // Sampling began on 06/12 at noon: partial from there.
    let late = SourceState {
        coverage_from: Some(datetime!(2026-12-06 05:00 UTC)),
        ..search_source()
    };
    let block = searched(PeriodDto::Last7Days, &search_read(late));
    let status = &block.empty_results.status;
    assert_eq!(status.state, StateDto::Partial);
    assert_eq!(status.covered_from.as_deref(), Some("2026-12-06T05:00:00Z"));
    assert_eq!(
        status.covered_until.as_deref(),
        Some("2026-12-09T17:00:00Z")
    );

    // No flush for 20 minutes: the numbers are old, and say why when a flush failed.
    let stale = SourceState {
        watermark: Some(NOW - Duration::minutes(20)),
        failure: Some(Failure::Lock),
        ..search_source()
    };
    let block = searched(PeriodDto::Last7Days, &search_read(stale));
    assert_eq!(block.empty_results.status.state, StateDto::Stale);
    assert_eq!(
        block.empty_results.status.reason,
        Some(ReasonDto::SourceLock)
    );
    assert_eq!(block.empty_results.denominator, Some(500));
}

#[test]
fn search_today_is_provisional_up_to_the_last_flush() {
    let today = with_search(search_source(), |read| {
        read.days = vec![SearchDay {
            day: date!(2026 - 12 - 10),
            counts: DayCounts {
                requests: 12,
                empty: 5,
                dropped: 0,
            },
        }];
        read.groups = vec![SearchGroup {
            tag: THO,
            counts: GroupCounts {
                requests: 12,
                empty: 5,
            },
        }];
    });
    let block = searched(PeriodDto::Today, &today);
    assert_eq!(block.empty_results.status.state, StateDto::Observed);
    assert_eq!(
        (
            block.empty_results.numerator,
            block.empty_results.denominator
        ),
        (Some(5), Some(12))
    );
    assert!(block.groups.is_empty(), "12 samples are below 20");
}

#[test]
fn contradictory_search_rows_publish_nothing() {
    for change in [
        (|read: &mut SearchRead| read.days[0].counts.empty = 71) as fn(&mut SearchRead),
        |read| read.groups[0].counts.requests = 501,
        |read| read.groups[0].counts.empty = 121,
    ] {
        let block = searched(PeriodDto::Last7Days, &with_search(search_source(), change));
        assert_eq!(block.empty_results.status.state, StateDto::Unavailable);
        assert_eq!(
            block.empty_results.status.reason,
            Some(ReasonDto::Inconsistent)
        );
        assert!(block.groups.is_empty());
    }
    // A group whose tag left the catalog keeps its samples in the total only.
    let block = searched(
        PeriodDto::Last7Days,
        &with_search(search_source(), |read| {
            read.labels.retain(|label| label.tag != THO)
        }),
    );
    assert_eq!(block.empty_results.denominator, Some(500));
    assert_eq!(block.groups.len(), 2);
}
