use std::collections::BTreeSet;

use proptest::prelude::*;
use time::macros::{date, datetime};
use time::{Date, Duration, OffsetDateTime};

use super::compare::{Change, NotComparable, Ratio, change, compare};
use super::contributors::{Cohorts, KEPT_DAYS, LAGS, Partition, cohorts_to_compute, oldest_kept};
use super::disclosure::{
    Atom, CohortCell, Disclosure, DisclosureError, MIN_AUTHORS, MIN_COHORT, MIN_SEARCH_REQUESTS,
    MIN_WORKS, ViewsCell, disclose_cohorts, disclose_overlapping, disclose_views,
    search_group_visible,
};
use super::period::{
    DAY_OFFSET, DayRange, Period, PeriodKind, RETAINED_DAYS, Span, day_of, day_start,
    oldest_retained, retained,
};
use super::reading::{Cell, Coverage, STALE_AFTER, Source, Status, assess, assess_current};
use super::top::{DuplicateKey, TOP_CANDIDATES, TOP_ROWS, TopUnit, exact, rank};
use super::window::{OLD_AFTER_DAYS, Window};

fn whole(first: Date, last: Date) -> Period {
    Period::Whole(DayRange::new(first, last).unwrap())
}

fn serving(from: OffsetDateTime, watermark: OffsetDateTime) -> Source {
    Source::Serving(Coverage {
        from: Some(from),
        watermark: Some(watermark),
    })
}

// ---- periods -------------------------------------------------------------------------------

#[test]
fn a_vietnam_day_turns_at_17_utc() {
    assert_eq!(
        day_of(datetime!(2026-12-09 16:59:59.999 UTC)),
        date!(2026 - 12 - 09)
    );
    assert_eq!(
        day_of(datetime!(2026-12-09 17:00:00 UTC)),
        date!(2026 - 12 - 10)
    );
    assert_eq!(
        day_start(date!(2026 - 12 - 10)),
        datetime!(2026-12-09 17:00:00 UTC)
    );
    assert_eq!(DAY_OFFSET.whole_hours(), 7);
}

#[test]
fn whole_periods_end_at_the_last_ended_day_and_never_include_today() {
    let now = datetime!(2026-12-10 05:00 UTC); // 12:00 on 10/12 in Vietnam
    assert_eq!(
        Period::resolve(PeriodKind::Last7Days, now),
        Some(whole(date!(2026 - 12 - 03), date!(2026 - 12 - 09)))
    );
    assert_eq!(
        Period::resolve(PeriodKind::Last30Days, now),
        Some(whole(date!(2026 - 11 - 10), date!(2026 - 12 - 09)))
    );
    assert_eq!(
        Period::resolve(PeriodKind::Today, now),
        Some(Period::Today(date!(2026 - 12 - 10)))
    );
    // One instant after midnight in Vietnam the day that just ended joins the period.
    let after_midnight = datetime!(2026-12-10 17:00 UTC);
    assert_eq!(
        Period::resolve(PeriodKind::Last7Days, after_midnight),
        Some(whole(date!(2026 - 12 - 04), date!(2026 - 12 - 10)))
    );
}

#[test]
fn the_previous_period_is_adjacent_and_as_long() {
    let current = whole(date!(2026 - 12 - 03), date!(2026 - 12 - 09));
    assert_eq!(
        current.previous(),
        Some(whole(date!(2026 - 11 - 26), date!(2026 - 12 - 02)))
    );
    assert_eq!(Period::Today(date!(2026 - 12 - 10)).previous(), None);
}

#[test]
fn periods_cross_months_years_and_leap_days() {
    let new_year = Period::resolve(PeriodKind::Last30Days, datetime!(2027-01-05 05:00 UTC));
    assert_eq!(
        new_year,
        Some(whole(date!(2026 - 12 - 06), date!(2027 - 01 - 04)))
    );

    let Some(Period::Whole(leap)) =
        Period::resolve(PeriodKind::Last30Days, datetime!(2028-03-02 05:00 UTC))
    else {
        panic!("a whole period");
    };
    assert_eq!(
        (leap.first(), leap.last()),
        (date!(2028 - 02 - 01), date!(2028 - 03 - 01))
    );
    assert!(leap.contains(date!(2028 - 02 - 29)));
    assert_eq!(leap.days(), 30);
    assert_eq!(leap.iter().count(), 30);
    let span = leap.span().unwrap();
    assert_eq!(span.end - span.start, Duration::days(30));

    let Some(Period::Whole(plain)) =
        Period::resolve(PeriodKind::Last30Days, datetime!(2027-03-02 05:00 UTC))
    else {
        panic!("a whole period");
    };
    assert_eq!(plain.first(), date!(2027 - 01 - 31));
    assert_eq!(plain.days(), 30);
}

#[test]
fn the_ends_of_the_calendar_resolve_to_nothing_instead_of_overflowing() {
    let first_instant = Date::MIN.midnight().assume_offset(DAY_OFFSET);
    assert_eq!(Period::resolve(PeriodKind::Last7Days, first_instant), None);
    assert_eq!(DayRange::new(Date::MAX, Date::MAX).unwrap().span(), None);
    assert_eq!(
        DayRange::new(Date::MIN, Date::MIN).unwrap().previous(),
        None
    );
    assert_eq!(
        DayRange::new(date!(2026 - 12 - 02), date!(2026 - 12 - 01)),
        None
    );
}

// ---- statuses ------------------------------------------------------------------------------

#[test]
fn the_rollup_keeps_90_days_from_the_day_collection_started() {
    let now = datetime!(2026-12-10 05:00 UTC);
    assert_eq!(oldest_retained(now), date!(2026 - 09 - 12));
    let long_ago = retained(now, datetime!(2026-01-01 00:00 UTC)).unwrap();
    assert_eq!(
        (long_ago.first(), long_ago.last()),
        (date!(2026 - 09 - 12), date!(2026 - 12 - 10))
    );
    assert_eq!(long_ago.days(), RETAINED_DAYS);
    // Collection began part-way through 08/12 (Vietnam): that day is recomputed too.
    let recent = retained(now, datetime!(2026-12-08 08:17 UTC)).unwrap();
    assert_eq!(
        (recent.first(), recent.last()),
        (date!(2026 - 12 - 08), date!(2026 - 12 - 10))
    );
    // 23:30 on 10/12 in Vietnam is still 10/12 there; a start after today gives nothing.
    assert_eq!(
        retained(now, datetime!(2026-12-10 16:30 UTC)).map(|r| r.days()),
        Some(1)
    );
    assert_eq!(retained(now, datetime!(2026-12-10 17:00 UTC)), None);
}

#[test]
fn chunks_cover_the_range_newest_first_without_gaps() {
    let range = DayRange::new(date!(2026 - 09 - 12), date!(2026 - 12 - 10)).unwrap();
    let chunks = range.chunks_newest_first(30);
    assert_eq!(chunks.len(), 3);
    assert_eq!(chunks[0].last(), range.last());
    assert_eq!(chunks[2].first(), range.first());
    for pair in chunks.windows(2) {
        assert_eq!(pair[1].last().next_day(), Some(pair[0].first()));
    }
    assert!(chunks.iter().all(|c| c.days() <= 30));
    let short = DayRange::new(date!(2026 - 12 - 09), date!(2026 - 12 - 10)).unwrap();
    assert_eq!(short.chunks_newest_first(30), vec![short]);
    assert_eq!(
        short.chunks_newest_first(0).len(),
        2,
        "a chunk is at least one day"
    );
    let at_start = DayRange::new(Date::MIN, Date::MIN.next_day().unwrap()).unwrap();
    assert_eq!(at_start.chunks_newest_first(1).len(), 2);
}

#[test]
fn retention_matches_the_dictionary() {
    let dictionary = include_str!("../../../../../docs/domains/analytics/metric-dictionary.md");
    let retention = format!("Rollup ≤ {RETAINED_DAYS} ngày");
    assert!(dictionary.contains(&retention), "{retention}");
}

#[test]
fn a_fresh_complete_period_is_observed_even_when_zero() {
    let period = whole(date!(2026 - 12 - 03), date!(2026 - 12 - 09));
    let now = datetime!(2026-12-10 05:00 UTC);
    let status = assess(period, serving(datetime!(2026-11-01 00:00 UTC), now), now);
    assert_eq!(status, Status::Observed);
    let zero = Cell::new(status, 0u64);
    assert_eq!(zero.value(), Some(&0));
}

#[test]
fn a_period_cut_by_the_start_of_collection_is_partial_not_zero() {
    let period = whole(date!(2026 - 12 - 03), date!(2026 - 12 - 09));
    let now = datetime!(2026-12-10 05:00 UTC);
    let started = datetime!(2026-12-05 08:30 UTC);
    assert_eq!(
        assess(period, serving(started, now), now),
        Status::Partial {
            covered: Span {
                start: started,
                end: day_start(date!(2026 - 12 - 10)),
            }
        }
    );
}

#[test]
fn a_period_wholly_before_collection_is_not_collected() {
    let period = whole(date!(2026 - 11 - 26), date!(2026 - 12 - 02));
    let now = datetime!(2026-12-10 05:00 UTC);
    let started = datetime!(2026-12-05 08:30 UTC);
    assert_eq!(
        assess(period, serving(started, now), now),
        Status::NotCollected {
            collecting_from: Some(started)
        }
    );
    let never = Source::Serving(Coverage {
        from: None,
        watermark: None,
    });
    assert_eq!(
        assess(period, never, now),
        Status::NotCollected {
            collecting_from: None
        }
    );
    let cell = Cell::new(assess(period, never, now), 0u64);
    assert_eq!(cell.value(), None, "not collected is never shown as 0");
}

#[test]
fn a_watermark_inside_a_whole_period_makes_it_partial() {
    let period = whole(date!(2026 - 12 - 03), date!(2026 - 12 - 09));
    let now = datetime!(2026-12-10 05:00 UTC);
    let watermark = datetime!(2026-12-08 10:00 UTC);
    assert_eq!(
        assess(
            period,
            serving(datetime!(2026-11-01 00:00 UTC), watermark),
            now
        ),
        Status::Partial {
            covered: Span {
                start: day_start(date!(2026 - 12 - 03)),
                end: watermark,
            }
        }
    );
}

#[test]
fn an_old_watermark_after_the_period_is_stale_past_the_bound() {
    let period = whole(date!(2026 - 12 - 03), date!(2026 - 12 - 09));
    let watermark = datetime!(2026-12-10 05:00 UTC);
    let from = datetime!(2026-11-01 00:00 UTC);
    assert_eq!(
        assess(period, serving(from, watermark), watermark + STALE_AFTER),
        Status::Observed
    );
    let late = watermark + STALE_AFTER + Duration::SECOND;
    assert_eq!(
        assess(period, serving(from, watermark), late),
        Status::Stale { as_of: watermark }
    );
    assert!(
        Cell::new(Status::Stale { as_of: watermark }, 3u64)
            .value()
            .is_some()
    );
}

#[test]
fn today_runs_from_midnight_to_the_watermark() {
    let today = Period::Today(date!(2026 - 12 - 10));
    let from = datetime!(2026-11-01 00:00 UTC);
    let watermark = datetime!(2026-12-10 03:00 UTC); // 10:00 in Vietnam
    let now = watermark + Duration::minutes(5);
    assert_eq!(
        assess(today, serving(from, watermark), now),
        Status::Observed
    );
    assert_eq!(
        today.target(watermark),
        Some(Span {
            start: day_start(date!(2026 - 12 - 10)),
            end: watermark,
        })
    );
    // Collection started this morning: today is partial.
    let started = datetime!(2026-12-10 01:00 UTC);
    assert_eq!(
        assess(today, serving(started, watermark), now),
        Status::Partial {
            covered: Span {
                start: started,
                end: watermark,
            }
        }
    );
    // Nothing of today is reflected yet: no number, not 0.
    let yesterday_late = datetime!(2026-12-09 16:55 UTC);
    assert_eq!(
        assess(today, serving(from, yesterday_late), now),
        Status::NotCollected {
            collecting_from: None
        }
    );
}

#[test]
fn source_conditions_win_over_coverage() {
    let period = Period::Today(date!(2026 - 12 - 10));
    let now = datetime!(2026-12-10 03:00 UTC);
    assert_eq!(
        assess(period, Source::Unavailable, now),
        Status::Unavailable
    );
    assert_eq!(assess(period, Source::Disabled, now), Status::Disabled);
    assert_eq!(
        assess(period, Source::NotImplemented, now),
        Status::NotImplemented
    );
}

#[test]
fn a_cell_carries_a_value_only_when_its_status_shows_one() {
    let hidden = [
        Status::Suppressed,
        Status::Unavailable,
        Status::Disabled,
        Status::NotImplemented,
        Status::NotCollected {
            collecting_from: None,
        },
    ];
    for status in hidden {
        assert_eq!(Cell::new(status, 7u64).value(), None, "{status:?}");
    }
    assert_eq!(
        Cell::<u64>::without_value(Status::Observed).status(),
        Status::Unavailable
    );
    assert_eq!(
        Cell::new(Status::Observed, 7u64).suppress().status(),
        Status::Suppressed
    );
    let not_collected = Status::NotCollected {
        collecting_from: None,
    };
    assert_eq!(
        Cell::new(not_collected, 7u64).suppress().status(),
        not_collected,
        "a reason that already explains the gap stays"
    );
}

// ---- comparison ----------------------------------------------------------------------------

#[test]
fn changes_keep_absolute_and_relative_with_numerator_and_denominator() {
    assert_eq!(change(5, 0), Change::New { absolute: 5 });
    assert_eq!(change(0, 0), Change::Unchanged);
    assert_eq!(
        change(15, 10),
        Change::Delta {
            absolute: 5,
            relative: Ratio::new(5, 10).unwrap()
        }
    );
    assert_eq!(
        change(0, 10),
        Change::Delta {
            absolute: -10,
            relative: Ratio::new(-10, 10).unwrap()
        }
    );
    assert_eq!(
        change(10, 10),
        Change::Delta {
            absolute: 0,
            relative: Ratio::new(0, 10).unwrap()
        }
    );
    // No overflow at the ends of u64.
    assert_eq!(
        change(0, u64::MAX),
        Change::Delta {
            absolute: -i128::from(u64::MAX),
            relative: Ratio::new(-i128::from(u64::MAX), u64::MAX).unwrap()
        }
    );
    assert_eq!(change(u64::MAX, 0), Change::New { absolute: u64::MAX });
}

#[test]
fn a_rate_over_an_empty_sample_has_no_value() {
    assert_eq!(Ratio::new(1, 0), None);
    assert_eq!(Ratio::share(0, 0), None);
    assert_eq!(Ratio::share(3, 2), None);
    let share = Ratio::share(3, 12).unwrap();
    assert_eq!((share.numerator(), share.denominator()), (3, 12));
}

#[test]
fn only_complete_visible_numbers_are_compared() {
    let period = whole(date!(2026 - 12 - 03), date!(2026 - 12 - 09));
    let observed = |v: u64| Cell::new(Status::Observed, v);
    let stale = Cell::new(
        Status::Stale {
            as_of: datetime!(2026-12-10 00:00 UTC),
        },
        4u64,
    );
    assert_eq!(compare(period, &observed(6), &stale), Ok(change(6, 4)));
    assert_eq!(
        compare(
            Period::Today(date!(2026 - 12 - 10)),
            &observed(6),
            &observed(4)
        ),
        Err(NotComparable::Provisional)
    );
    let missing_previous = Cell::new(
        Status::NotCollected {
            collecting_from: Some(datetime!(2026-12-05 00:00 UTC)),
        },
        0u64,
    );
    assert_eq!(
        compare(period, &observed(6), &missing_previous),
        Err(NotComparable::PreviousIncomplete)
    );
    let partial = Cell::new(
        Status::Partial {
            covered: Span {
                start: datetime!(2026-12-05 00:00 UTC),
                end: datetime!(2026-12-09 17:00 UTC),
            },
        },
        6u64,
    );
    assert_eq!(
        compare(period, &partial, &observed(4)),
        Err(NotComparable::CurrentIncomplete)
    );
    assert_eq!(
        compare(period, &observed(6), &observed(4).suppress()),
        Err(NotComparable::Suppressed),
        "the change would give the hidden number back"
    );
    assert_eq!(
        compare(period, &Cell::without_value(Status::Disabled), &observed(4)),
        Err(NotComparable::Unavailable)
    );
}

// ---- disclosure ----------------------------------------------------------------------------

fn views(views: u64, works: u64, authors: u64) -> ViewsCell {
    ViewsCell {
        views,
        works,
        authors,
    }
}

// The caller has already removed bot works. A group that would pass only
// with those works must also be protected from subtraction.
#[test]
fn member_only_cells_keep_complementary_suppression_at_both_boundaries() {
    for small in [views(28, 4, 3), views(35, 5, 2)] {
        let groups = [(1, small), (2, views(40, 5, 3)), (3, views(60, 5, 3))];
        let total = views(small.views + 100, small.works + 10, 3);
        let disclosed = disclose_views(total, &groups).unwrap();
        assert!(disclosed.total_visible() && disclosed.group_visible(&3));
        let visible: u64 = groups
            .iter()
            .filter(|(key, _)| disclosed.group_visible(key))
            .map(|(_, cell)| cell.views)
            .sum();
        assert_eq!(total.views - visible, small.views + 40);
    }
}

#[test]
fn thresholds_match_the_dictionary() {
    let dictionary = include_str!("../../../../../docs/domains/analytics/metric-dictionary.md");
    let thresholds = format!(
        "ANL-03 ({MIN_WORKS} tác phẩm hoặc {MIN_AUTHORS} tác giả), ANL-07 ({MIN_COHORT} người), ANL-08 ({MIN_SEARCH_REQUESTS} request)"
    );
    assert!(dictionary.contains(&thresholds), "{thresholds}");
    let freshness = format!("ba nhịp job ({} phút)", STALE_AFTER.whole_minutes());
    assert!(dictionary.contains(&freshness), "{freshness}");
}

#[test]
fn a_small_total_hides_everything() {
    let groups = [("a", views(9, 4, 3))];
    assert_eq!(
        disclose_views(views(9, 4, 3), &groups),
        Ok(Disclosure::Hidden)
    );
    assert_eq!(
        disclose_views::<&str>(views(30, 6, 2), &[]),
        Ok(Disclosure::Hidden)
    );
}

#[test]
fn large_groups_are_all_visible() {
    let groups = [("tho", views(40, 6, 4)), ("truyen", views(25, 5, 3))];
    assert_eq!(
        disclose_views(views(65, 11, 6), &groups),
        Ok(Disclosure::Groups {
            hidden: BTreeSet::new()
        })
    );
}

#[test]
fn one_small_group_hides_the_smallest_safe_partner_too() {
    let groups = [
        ("tho", views(40, 6, 4)),
        ("truyen", views(25, 5, 3)),
        ("tuy-but", views(70, 9, 5)),
        ("chua-phan-loai", views(3, 2, 1)),
    ];
    let disclosure = disclose_views(views(138, 22, 10), &groups).unwrap();
    assert_eq!(
        disclosure,
        Disclosure::Groups {
            hidden: BTreeSet::from(["chua-phan-loai", "truyen"])
        }
    );
    assert!(disclosure.group_visible(&"tho"));
    assert!(!disclosure.group_visible(&"chua-phan-loai"));
    assert!(disclosure.total_visible());
}

#[test]
fn without_two_independent_groups_only_the_total_is_published() {
    let groups = [("tho", views(40, 6, 4)), ("truyen", views(3, 2, 1))];
    assert_eq!(
        disclose_views(views(43, 8, 5), &groups),
        Ok(Disclosure::TotalOnly)
    );
}

#[test]
fn a_daily_series_is_a_partition_with_overlapping_works() {
    // The same works are read on several days: the total's distinct works are fewer than the
    // sum of the days'. Day 3 is small, day 2 is the smallest partner that makes it safe.
    let days = [
        (date!(2026 - 12 - 01), views(30, 6, 3)),
        (date!(2026 - 12 - 02), views(20, 5, 3)),
        (date!(2026 - 12 - 03), views(2, 1, 1)),
    ];
    assert_eq!(
        disclose_views(views(52, 7, 3), &days),
        Ok(Disclosure::Groups {
            hidden: BTreeSet::from([date!(2026 - 12 - 02), date!(2026 - 12 - 03)])
        })
    );
}

#[test]
fn input_that_no_source_produces_is_refused() {
    assert_eq!(
        disclose_views(
            views(10, 5, 3),
            &[("a", views(4, 2, 1)), ("b", views(5, 3, 2))]
        ),
        Err(DisclosureError::Inconsistent),
        "groups must add up to the total"
    );
    assert_eq!(
        disclose_views(
            views(10, 6, 3),
            &[("a", views(5, 3, 2)), ("a", views(5, 3, 2))]
        ),
        Err(DisclosureError::DuplicateGroup)
    );
    assert_eq!(
        disclose_views(
            views(u64::MAX, 10, 6),
            &[("a", views(u64::MAX, 5, 3)), ("b", views(1, 1, 1))]
        ),
        Err(DisclosureError::Overflow)
    );
    assert_eq!(
        disclose_views(views(10, 5, 3), &[("a", views(9, 5, 3))]),
        Err(DisclosureError::Inconsistent),
        "a single group is the total"
    );
    assert_eq!(
        disclose_views::<&str>(views(3, 5, 3), &[]),
        Err(DisclosureError::Inconsistent),
        "every contributing work has a view"
    );
}

fn cohort(size: u64, returned: u64) -> CohortCell {
    CohortCell {
        people: size,
        size,
        returned,
    }
}

#[test]
fn cohorts_below_ten_people_are_hidden_with_a_neighbour() {
    let total = CohortCell {
        people: 30,
        size: 44,
        returned: 17,
    };
    let days = [
        (1u8, cohort(12, 5)),
        (2, cohort(4, 2)),
        (3, cohort(15, 6)),
        (4, cohort(13, 4)),
    ];
    assert_eq!(
        disclose_cohorts(total, &days),
        Ok(Disclosure::Groups {
            hidden: BTreeSet::from([1, 2])
        })
    );
    let small = CohortCell {
        people: 9,
        size: 9,
        returned: 3,
    };
    assert_eq!(
        disclose_cohorts(small, &[(1u8, small)]),
        Ok(Disclosure::Hidden)
    );
}

#[test]
fn a_hidden_remainder_where_everyone_or_no_one_returned_is_widened() {
    // Day 2 (4 people, none back) plus day 1 (12, none back) would say both had no return.
    let total = CohortCell {
        people: 30,
        size: 31,
        returned: 6,
    };
    let days = [(1u8, cohort(12, 0)), (2, cohort(4, 0)), (3, cohort(15, 6))];
    assert_eq!(disclose_cohorts(total, &days), Ok(Disclosure::TotalOnly));
}

#[test]
fn search_groups_need_twenty_requests() {
    assert!(!search_group_visible(MIN_SEARCH_REQUESTS - 1));
    assert!(search_group_visible(MIN_SEARCH_REQUESTS));
}

/// The published facts of a partition are its total and its visible groups. A hidden group is
/// recovered when every dataset that publishes the same facts gives it the same value. Build two
/// such datasets that differ on hidden group `i`, if they exist: one where `i` holds the whole
/// remainder, one where another hidden group does.
fn witnesses(values: &[u64], hidden: &[bool], total: u64, i: usize) -> bool {
    let visible: u64 = values
        .iter()
        .zip(hidden)
        .filter(|(_, h)| !**h)
        .map(|(v, _)| v)
        .sum();
    let Some(remainder) = total.checked_sub(visible) else {
        return false;
    };
    let Some(j) = (0..values.len()).find(|&j| j != i && hidden[j]) else {
        return false;
    };
    let dataset = |holder: usize| -> Vec<u64> {
        (0..values.len())
            .map(|k| match (hidden[k], k == holder) {
                (false, _) => values[k],
                (true, true) => remainder,
                (true, false) => 0,
            })
            .collect()
    };
    let publishes_same = |d: &[u64]| {
        d.iter().sum::<u64>() == total && (0..values.len()).all(|k| hidden[k] || d[k] == values[k])
    };
    let (a, b) = (dataset(i), dataset(j));
    publishes_same(&a) && publishes_same(&b) && a[i] != b[i]
}

fn none_recovered(values: &[u64], hidden: &[bool], total: u64) -> bool {
    (0..values.len())
        .filter(|&i| hidden[i])
        .all(|i| witnesses(values, hidden, total, i))
}

#[test]
fn the_witnesses_detect_recovery() {
    assert!(
        !witnesses(&[4, 7], &[false, true], 11, 1),
        "one hidden group is the remainder"
    );
    assert!(
        !witnesses(&[4, 0, 0], &[false, true, true], 4, 1),
        "a zero remainder fixes them"
    );
    assert!(witnesses(&[4, 1, 2], &[false, true, true], 7, 1));
}

fn views_cell() -> impl Strategy<Value = ViewsCell> {
    (0u64..10, 1u64..5, 0u64..30).prop_map(|(works, authors, extra)| {
        let authors = if works == 0 { 0 } else { authors.min(works) };
        views(works + extra * u64::from(works > 0), works, authors)
    })
}

fn views_partition() -> impl Strategy<Value = (ViewsCell, Vec<(u8, ViewsCell)>)> {
    (
        prop::collection::vec(views_cell(), 2..6),
        any::<bool>(),
        0u64..6,
    )
        .prop_map(|(cells, disjoint, author_overlap)| {
            let sum = |f: fn(&ViewsCell) -> u64| cells.iter().map(f).sum::<u64>();
            let max = |f: fn(&ViewsCell) -> u64| cells.iter().map(f).max().unwrap_or(0);
            // Taxonomy groups have disjoint works; days of a series share them.
            let works = if disjoint {
                sum(|c| c.works)
            } else {
                max(|c| c.works)
            };
            let authors = (max(|c| c.authors) + author_overlap)
                .min(sum(|c| c.authors))
                .min(works);
            let total = views(sum(|c| c.views), works, authors);
            let groups = cells
                .into_iter()
                .enumerate()
                .map(|(i, c)| (i as u8, c))
                .collect();
            (total, groups)
        })
}

proptest! {
    /// AC-02: no subtraction from the total, the visible groups or the series recovers a hidden
    /// views number, and every hidden remainder is itself a safe sample.
    #[test]
    fn no_hidden_views_number_can_be_recovered((total, groups) in views_partition()) {
        let disclosure = disclose_views(total, &groups).unwrap();
        prop_assert_eq!(matches!(disclosure, Disclosure::Hidden), !total.passes());
        let values: Vec<u64> = groups.iter().map(|(_, c)| c.views).collect();
        let hidden: Vec<bool> = groups.iter().map(|(k, _)| match &disclosure {
            Disclosure::Groups { hidden } => hidden.contains(k),
            _ => true,
        }).collect();
        if disclosure.total_visible() {
            prop_assert!(none_recovered(&values, &hidden, total.views));
        }
        if let Disclosure::Groups { .. } = &disclosure {
            let shown = groups.iter().zip(&hidden).filter(|(_, h)| !**h);
            prop_assert!(shown.map(|((_, c), _)| c).all(ViewsCell::passes));
            let held: Vec<&ViewsCell> =
                groups.iter().zip(&hidden).filter(|(_, h)| **h).map(|((_, c), _)| c).collect();
            if !held.is_empty() {
                prop_assert!(held.iter().any(|c| c.works >= MIN_WORKS));
                prop_assert!(held.iter().any(|c| c.authors >= MIN_AUTHORS));
            }
        }
    }

    /// AC-02 for cohorts: neither a hidden sample's size nor its returns can be recovered, and
    /// the hidden remainder is mixed, so no hidden rate follows from it.
    #[test]
    fn no_hidden_cohort_can_be_recovered(
        cells in prop::collection::vec((0u64..16, 0u64..16), 2..6),
        extra_people in 0u64..10,
    ) {
        let groups: Vec<(u8, CohortCell)> = cells
            .into_iter()
            .enumerate()
            .map(|(i, (size, back))| (i as u8, cohort(size, back.min(size))))
            .collect();
        let size: u64 = groups.iter().map(|(_, c)| c.size).sum();
        let returned: u64 = groups.iter().map(|(_, c)| c.returned).sum();
        let largest = groups.iter().map(|(_, c)| c.people).max().unwrap_or(0);
        let total = CohortCell { people: (largest + extra_people).min(size), size, returned };
        let disclosure = disclose_cohorts(total, &groups).unwrap();
        prop_assert_eq!(matches!(disclosure, Disclosure::Hidden), !total.passes());
        if let Disclosure::Groups { hidden } = &disclosure {
            let mask: Vec<bool> = groups.iter().map(|(k, _)| hidden.contains(k)).collect();
            let sizes: Vec<u64> = groups.iter().map(|(_, c)| c.size).collect();
            let backs: Vec<u64> = groups.iter().map(|(_, c)| c.returned).collect();
            prop_assert!(groups.iter().zip(&mask).filter(|(_, h)| !**h).all(|((_, c), _)| c.passes()));
            if mask.contains(&true) {
                prop_assert!(none_recovered(&sizes, &mask, total.size));
                prop_assert!(none_recovered(&backs, &mask, total.returned));
                let held: Vec<&CohortCell> =
                    groups.iter().zip(&mask).filter(|(_, h)| **h).map(|((_, c), _)| c).collect();
                let held_size: u64 = held.iter().map(|c| c.size).sum();
                let held_back: u64 = held.iter().map(|c| c.returned).sum();
                prop_assert!(0 < held_back && held_back < held_size);
                prop_assert!(held.iter().any(|c| c.people >= MIN_COHORT));
            }
        }
    }
}

// ---- ranked tables -------------------------------------------------------------------------

/// #1032: a current number is fresh, stale or not yet collected by its watermark alone; no
/// coverage start applies.
#[test]
fn a_current_number_follows_the_watermark_only() {
    let watermark = datetime!(2026-12-10 05:00 UTC);
    let source = Source::Serving(Coverage {
        from: None,
        watermark: Some(watermark),
    });
    assert_eq!(
        assess_current(source, watermark + STALE_AFTER),
        Status::Observed
    );
    assert_eq!(
        assess_current(source, watermark + STALE_AFTER + Duration::SECOND),
        Status::Stale { as_of: watermark }
    );
    let never = Source::Serving(Coverage {
        from: Some(watermark),
        watermark: None,
    });
    assert_eq!(
        assess_current(never, watermark),
        Status::NotCollected {
            collecting_from: None
        }
    );
    for (source, status) in [
        (Source::Unavailable, Status::Unavailable),
        (Source::Disabled, Status::Disabled),
        (Source::NotImplemented, Status::NotImplemented),
    ] {
        assert_eq!(assess_current(source, watermark), status);
    }
    // An incomplete table shows its rows, is not complete and is never compared.
    assert!(Status::Incomplete.shows_value());
    assert!(!Status::Incomplete.is_complete());
    let table = Cell::new(Status::Incomplete, 3_u64);
    assert_eq!(table.value(), Some(&3));
    let week = whole(date!(2026 - 12 - 03), date!(2026 - 12 - 09));
    assert_eq!(
        compare(week, &table, &Cell::new(Status::Observed, 3)),
        Err(NotComparable::CurrentIncomplete)
    );
}

/// #1032: a table ranked from the candidates still eligible is exact when the job kept every work
/// with a value, or when ten survive; otherwise rows may be missing.
#[test]
fn a_candidate_table_is_exact_while_the_list_was_whole_or_ten_survive() {
    assert!(exact(TOP_CANDIDATES - 1, 0));
    assert!(exact(TOP_CANDIDATES, TOP_ROWS));
    assert!(exact(TOP_CANDIDATES, TOP_CANDIDATES));
    assert!(!exact(TOP_CANDIDATES, TOP_ROWS - 1));
    const { assert!(TOP_ROWS < TOP_CANDIDATES) };
}

#[test]
fn ranked_tables_order_by_value_then_key_and_drop_zeros() {
    let table = rank(
        TopUnit::Endorsements,
        [(3u32, 5u64), (1, 9), (2, 5), (4, 0), (5, 1)],
        3,
    )
    .unwrap();
    assert_eq!(table.unit(), TopUnit::Endorsements);
    let rows: Vec<_> = table
        .rows()
        .iter()
        .map(|r| (r.rank, r.key, r.value))
        .collect();
    assert_eq!(rows, [(1, 1, 9), (2, 2, 5), (3, 3, 5)]);
    let empty = rank(TopUnit::PublicComments, [(1u32, 0u64)], TOP_ROWS).unwrap();
    assert!(
        empty.rows().is_empty(),
        "no candidate: an observed empty table"
    );
    assert_eq!(
        rank(TopUnit::PublicComments, [(1u32, 2u64), (1, 3)], TOP_ROWS),
        Err(DuplicateKey)
    );
}

proptest! {
    #[test]
    fn ranking_does_not_depend_on_input_order(mut items in prop::collection::btree_map(0u32..50, 0u64..6, 0..30)
        .prop_map(|m| m.into_iter().collect::<Vec<_>>()), seed in any::<u64>()) {
        let first = rank(TopUnit::Endorsements, items.clone(), TOP_ROWS).unwrap();
        let n = items.len().max(1);
        items.rotate_left(usize::try_from(seed % n as u64).unwrap());
        items.reverse();
        prop_assert_eq!(first, rank(TopUnit::Endorsements, items, TOP_ROWS).unwrap());
    }
}

// ---- boundaries ----------------------------------------------------------------------------

#[test]
fn the_rules_read_no_clock() {
    let sources = [
        include_str!("period.rs"),
        include_str!("reading.rs"),
        include_str!("compare.rs"),
        include_str!("disclosure.rs"),
        include_str!("top.rs"),
        include_str!("window.rs"),
        include_str!("contributors.rs"),
        include_str!("../analytics.rs"),
    ];
    for source in sources {
        for clock in [
            "now_utc",
            "SystemTime",
            "Instant::now",
            "Utc::now",
            "now_local",
        ] {
            assert!(!source.contains(clock), "{clock}");
        }
    }
}

// ---- content windows (#1031) ---------------------------------------------------------------

#[test]
fn a_window_is_the_whole_days_of_its_period() {
    let now = datetime!(2026-12-10 05:00 UTC);
    let week = Window::of(Period::resolve(PeriodKind::Last7Days, now).unwrap()).unwrap();
    assert_eq!(
        (week.first(), week.last(), week.days()),
        (date!(2026 - 12 - 03), date!(2026 - 12 - 09), 7)
    );
    assert_eq!(week.start(), datetime!(2026-12-02 17:00 UTC));
    assert_eq!(week.end(), datetime!(2026-12-09 17:00 UTC));
    let before = week.previous().unwrap();
    assert_eq!(
        (before.first(), before.last()),
        (date!(2026 - 11 - 26), date!(2026 - 12 - 02))
    );
    let month = Window::of(Period::resolve(PeriodKind::Last30Days, now).unwrap()).unwrap();
    assert_eq!((month.first(), month.days()), (date!(2026 - 11 - 10), 30));
    let today = Window::of(Period::resolve(PeriodKind::Today, now).unwrap()).unwrap();
    assert_eq!(
        (today.first(), today.last()),
        (date!(2026 - 12 - 10), date!(2026 - 12 - 10))
    );
    // ANL-M-06: proven at least 90 days before the first day.
    assert_eq!(
        week.old_until(),
        week.start() - Duration::days(OLD_AFTER_DAYS)
    );
    assert_eq!(OLD_AFTER_DAYS, 90);
    for days in [0, 2, 8, 31, 90] {
        assert_eq!(Window::new(date!(2026 - 12 - 09), days), None, "{days}");
    }
    assert_eq!(Window::new(Date::MIN, 7), None);
}

// ---- overlapping cells (#1031) -------------------------------------------------------------

fn atom(class: u8, cells: &[u8], v: u64, works: u64, authors: u64) -> Atom<u8, u8> {
    Atom {
        class,
        cells: cells.iter().copied().collect(),
        views: views(v, works, authors),
    }
}

#[test]
fn a_theme_whose_difference_isolates_few_works_is_withdrawn() {
    // Class 0 (a visible main group) of 10 works; class 1 (the hidden rest) of 6 works, one of
    // them without theme A. Theme B is the five themed works of class 1 only.
    let atoms = [
        atom(0, &[0], 100, 10, 4),
        atom(1, &[0, 1], 50, 5, 3),
        atom(1, &[], 3, 1, 1),
    ];
    let total = views(153, 16, 6);
    let cells = [(0u8, views(150, 15, 6)), (1u8, views(50, 5, 3))];
    // Shown, A and B would give rest − B = the lone work: both go (B first: fewer views).
    assert_eq!(
        disclose_overlapping(total, &cells, &atoms).unwrap(),
        BTreeSet::new()
    );

    // When the lone work also carries A, A stays and B goes (A − class 0 would be B otherwise).
    let atoms = [
        atom(0, &[0], 100, 10, 4),
        atom(1, &[0, 1], 50, 5, 3),
        atom(1, &[0], 3, 1, 1),
    ];
    let cells = [(0u8, views(153, 16, 6)), (1u8, views(50, 5, 3))];
    assert_eq!(
        disclose_overlapping(total, &cells, &atoms).unwrap(),
        BTreeSet::from([0])
    );

    // Every atom large enough: every theme is shown, overlapping or not.
    let atoms = [
        atom(0, &[0], 100, 10, 4),
        atom(1, &[0, 1], 50, 5, 3),
        atom(1, &[1], 30, 6, 3),
    ];
    let total = views(180, 21, 7);
    let cells = [(0u8, views(150, 15, 6)), (1u8, views(80, 11, 5))];
    assert_eq!(
        disclose_overlapping(total, &cells, &atoms).unwrap(),
        BTreeSet::from([0, 1])
    );
    // A small total hides every theme.
    assert_eq!(
        disclose_overlapping(
            views(4, 2, 1),
            &[(0u8, views(4, 2, 1))],
            &[atom(0, &[0], 4, 2, 1)]
        )
        .unwrap(),
        BTreeSet::new()
    );
}

#[test]
fn overlapping_input_that_no_source_produces_is_refused() {
    let total = views(150, 15, 6);
    let atoms = [atom(0, &[0], 150, 15, 6)];
    // A cell that its atoms do not add up to.
    assert_eq!(
        disclose_overlapping(total, &[(0u8, views(149, 15, 6))], &atoms),
        Err(DisclosureError::Inconsistent)
    );
    // Atoms that do not add up to the total.
    assert_eq!(
        disclose_overlapping(views(151, 15, 6), &[(0u8, views(150, 15, 6))], &atoms),
        Err(DisclosureError::Inconsistent)
    );
    // An atom naming an unknown cell, and a cell given twice.
    assert_eq!(
        disclose_overlapping(total, &[(1u8, views(0, 0, 0))], &atoms),
        Err(DisclosureError::Inconsistent)
    );
    assert_eq!(
        disclose_overlapping(
            total,
            &[(0u8, views(150, 15, 6)), (0u8, views(150, 15, 6))],
            &atoms
        ),
        Err(DisclosureError::DuplicateGroup)
    );
}

/// One work of a generated corpus: its main group, its themes, its author and its views.
#[derive(Debug, Clone)]
struct Work {
    form: u8,
    themes: BTreeSet<u8>,
    author: u8,
    views: u64,
}

fn corpus() -> impl Strategy<Value = Vec<Work>> {
    prop::collection::vec(
        (
            0u8..4,
            prop::collection::btree_set(0u8..4, 0..3),
            0u8..7,
            1u64..20,
        )
            .prop_map(|(form, themes, author, views)| Work {
                form,
                themes,
                author,
                views,
            }),
        0..40,
    )
}

fn cell_of<'a>(works: impl Iterator<Item = &'a Work>) -> ViewsCell {
    let mut views = 0;
    let mut ids = 0;
    let mut authors = BTreeSet::new();
    for work in works {
        views += work.views;
        ids += 1;
        authors.insert(work.author);
    }
    ViewsCell {
        views,
        works: ids,
        authors: authors.len() as u64,
    }
}

proptest! {
    /// AC-02 for overlapping cells: from the total, the visible main groups and the shown themes,
    /// every set of works whose views follow by adding and subtracting is a union of atoms of the
    /// published sets; each such atom, counted exactly from the works, passes ANL-03.
    #[test]
    fn no_small_set_follows_from_the_published_themes(works in corpus()) {
        let total = cell_of(works.iter());
        let forms: Vec<(u8, ViewsCell)> = (0u8..4)
            .map(|f| (f, cell_of(works.iter().filter(|w| w.form == f))))
            .filter(|(_, c)| c.views > 0)
            .collect();
        let disclosure = disclose_views(total, &forms).unwrap();
        let class = |form: u8| disclosure.group_visible(&form).then_some(form);
        let themes: Vec<(u8, ViewsCell)> = (0u8..4)
            .map(|t| (t, cell_of(works.iter().filter(|w| w.themes.contains(&t)))))
            .filter(|(_, c)| c.views > 0)
            .collect();
        let mut fine: std::collections::BTreeMap<(Option<u8>, Vec<u8>), Vec<&Work>> = Default::default();
        for work in &works {
            fine.entry((class(work.form), work.themes.iter().copied().collect()))
                .or_default()
                .push(work);
        }
        let atoms: Vec<Atom<Option<u8>, u8>> = fine
            .iter()
            .map(|((class, cells), members)| Atom {
                class: *class,
                cells: cells.iter().copied().collect(),
                views: cell_of(members.iter().copied()),
            })
            .collect();
        let shown = disclose_overlapping(total, &themes, &atoms).unwrap();
        if !total.passes() {
            prop_assert!(shown.is_empty());
        }
        for theme in &shown {
            prop_assert!(themes.iter().any(|(t, c)| t == theme && c.passes()));
        }
        if !shown.is_empty() {
            let mut published: std::collections::BTreeMap<(Option<u8>, Vec<u8>), Vec<&Work>> =
                Default::default();
            for work in &works {
                let cells: Vec<u8> = work.themes.iter().copied().filter(|t| shown.contains(t)).collect();
                published.entry((class(work.form), cells)).or_default().push(work);
            }
            for members in published.values() {
                prop_assert!(cell_of(members.iter().copied()).passes());
            }
        }
    }
}

// ---- contributors and their return (#1033) -------------------------------------------------

#[test]
fn kept_days_and_lags_match_the_dictionary() {
    let dictionary = include_str!("../../../../../docs/domains/analytics/metric-dictionary.md");
    let kept = format!("trung gian theo người ≤ {KEPT_DAYS} ngày");
    assert!(dictionary.contains(&kept), "{kept}");
    assert!(dictionary.contains("n ∈ {1, 7, 30}"));
    assert_eq!(LAGS, [1, 7, 30]);
    assert_eq!(
        oldest_kept(date!(2026 - 12 - 10)),
        Some(date!(2026 - 11 - 06))
    );
}

#[test]
fn a_cohort_range_is_never_empty_and_only_for_a_defined_lag() {
    let day = date!(2026 - 12 - 01);
    assert!(Cohorts::new(day, day, 1).is_some());
    assert!(Cohorts::new(day, day.previous_day().unwrap(), 1).is_none());
    for lag in [0, 2, 14, 31, -1] {
        assert!(Cohorts::new(day, day, lag).is_none(), "{lag}");
    }
    let range = Cohorts::new(day, date!(2026 - 12 - 03), 7).unwrap();
    assert_eq!(range.first_return(), Some(date!(2026 - 12 - 08)));
}

/// ANL-07: a period counts the cohorts whose return day is one of its days; the week's cohorts
/// are a part of the month's and the rest is the month minus the week.
#[test]
fn a_period_reads_the_cohorts_that_return_inside_it() {
    let last = date!(2026 - 12 - 09);
    let oldest = date!(2026 - 10 - 01);
    let range = |first, end, lag| Some(Cohorts::new(first, end, lag).unwrap());
    let d1 = Partition::of(last, oldest, 1);
    assert_eq!(
        d1.week,
        range(date!(2026 - 12 - 02), date!(2026 - 12 - 08), 1)
    );
    assert_eq!(
        d1.month,
        range(date!(2026 - 11 - 09), date!(2026 - 12 - 08), 1)
    );
    assert_eq!(
        d1.rest,
        range(date!(2026 - 11 - 09), date!(2026 - 12 - 01), 1)
    );
    let d7 = Partition::of(last, oldest, 7);
    assert_eq!(
        d7.week,
        range(date!(2026 - 11 - 26), date!(2026 - 12 - 02), 7)
    );
    assert_eq!(d7.of_period(7), d7.week);
    assert_eq!(d7.of_period(30), d7.month);
    let d30 = Partition::of(last, oldest, 30);
    assert_eq!(
        d30.month,
        range(date!(2026 - 10 - 11), date!(2026 - 11 - 09), 30)
    );
    // Every return day of a range is a day of its period, and each lag splits the month in two.
    for lag in LAGS {
        let parts = Partition::of(last, oldest, lag);
        let (week, month, rest) = (
            parts.week.unwrap(),
            parts.month.unwrap(),
            parts.rest.unwrap(),
        );
        let back = |range: Cohorts| range.last() + Duration::days(i64::from(lag));
        assert_eq!(back(week), last);
        assert_eq!(back(month), last);
        assert_eq!(week.first_return(), Some(date!(2026 - 12 - 03)));
        assert_eq!(month.first_return(), Some(date!(2026 - 11 - 10)));
        assert_eq!(rest.first(), month.first());
        assert_eq!(rest.last().next_day(), Some(week.first()));
    }
}

/// ANL-11: no cohort older than the oldest kept day. A range is cut there, and a part with no day
/// left is absent.
#[test]
fn a_cohort_range_starts_no_earlier_than_the_oldest_kept_day() {
    let today = date!(2026 - 12 - 10);
    let oldest = oldest_kept(today).unwrap();
    let last = today.previous_day().unwrap();
    let d30 = Partition::of(last, oldest, 30);
    let month = d30.month.unwrap();
    assert_eq!(
        (month.first(), month.last()),
        (oldest, date!(2026 - 11 - 09))
    );
    assert_eq!(month.first_return(), Some(date!(2026 - 12 - 06)));
    let week = d30.week.unwrap();
    assert_eq!((week.first(), week.last()), (oldest, date!(2026 - 11 - 09)));
    assert_eq!(
        d30.rest, None,
        "the rest of the month is older than the kept days"
    );
    assert_eq!(d30.ranges(), vec![month]);
    // D1 and D7 fit in the kept days.
    let d7 = Partition::of(last, oldest, 7).month.unwrap();
    assert_eq!(d7.first(), date!(2026 - 11 - 03).max(oldest));
}

#[test]
fn a_pass_computes_the_ranges_of_yesterday_and_today() {
    let today = date!(2026 - 12 - 10);
    let oldest = oldest_kept(today).unwrap();
    let ranges = cohorts_to_compute(today);
    for last in [today.previous_day().unwrap(), today] {
        for lag in LAGS {
            for range in Partition::of(last, oldest, lag).ranges() {
                assert!(ranges.contains(&range), "{range:?}");
            }
        }
    }
    assert!(ranges.iter().all(|range| range.first() >= oldest));
    let mut unique = ranges.clone();
    unique.dedup();
    assert_eq!(unique, ranges);
}
