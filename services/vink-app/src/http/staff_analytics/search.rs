//! ANL-M-13 (#1035): searches without results, the samples lost, and the groups with enough
//! samples, from the search source ([`crate::persistence::analytics::search`]).
//!
//! The rate is the empty first pages over the observed samples of the period; the dropped samples
//! are shown beside it and never folded into it (no extrapolation). Days without a row had no
//! sample, so they count 0 inside what the source covers. A coverage gap that meets the covered
//! part of the period (a serving process stopped before its last flush, or sampling was off) makes
//! every number `partial` without a span: samples were lost there, how many is unknown.
//!
//! A group row is shown when it has at least 20 observed samples in the period (ANL-08; against
//! noise: privacy comes from keeping no text). Rows overlap and are not a partition, so a hidden
//! group cannot be recovered from the others. Search is never compared with the previous period.

use time::OffsetDateTime;

use super::dto::{CountDto, RateDto, ReasonDto, SearchBlockDto, SearchGroupDto, SourceFacts};
use super::views::source_of;
use crate::domain::analytics::disclosure::search_group_visible;
use crate::domain::analytics::period::{Period, Span};
use crate::domain::analytics::reading::{self, Cell, Coverage, Source, Status};
use crate::persistence::analytics::search::SearchRead;

/// What the handler obtained for the search source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SearchInput {
    /// The server does not serve analytics numbers; nothing was read.
    Off,
    /// This read did not complete.
    Failed(ReasonDto),
    Read(SearchRead),
}

pub(super) fn block(period: Period, input: &SearchInput, now: OffsetDateTime) -> SearchBlockDto {
    let read = match input {
        SearchInput::Off => {
            return missing(Status::Disabled, reason(ReasonDto::ServingDisabled));
        }
        SearchInput::Failed(why) => return missing(Status::Unavailable, reason(*why)),
        SearchInput::Read(read) => read,
    };
    let (source, facts) = source_of(&read.source);
    let (source, facts) = if read.disabled {
        let facts = SourceFacts {
            reason: Some(ReasonDto::CollectionDisabled),
            ..facts
        };
        (Source::Disabled, facts)
    } else {
        (source, facts)
    };
    let mut status = reading::assess(period, source, now);
    if status.shows_value() && gap_meets(period, source, &read.gaps) {
        status = Status::Incomplete;
    }
    if !status.shows_value() {
        return missing(status, facts);
    }
    let inconsistent = || missing(Status::Unavailable, with(facts, ReasonDto::Inconsistent));
    let (mut requests, mut empty, mut dropped) = (0_u64, 0_u64, 0_u64);
    for day in &read.days {
        if day.counts.empty > day.counts.requests {
            return inconsistent();
        }
        requests = requests.saturating_add(day.counts.requests);
        empty = empty.saturating_add(day.counts.empty);
        dropped = dropped.saturating_add(day.counts.dropped);
    }
    let mut groups = Vec::new();
    for group in &read.groups {
        let counts = group.counts;
        if counts.empty > counts.requests || counts.requests > requests {
            return inconsistent();
        }
        if !search_group_visible(counts.requests) {
            continue;
        }
        // A tag no longer in the catalog has no label to show; its samples stay in the total.
        let Some(label) = read.labels.iter().find(|label| label.tag == group.tag) else {
            continue;
        };
        let Some(rate) = RateDto::new(status, facts, counts.empty, counts.requests) else {
            return inconsistent();
        };
        groups.push((counts.requests, group.tag, label.label.clone(), rate));
    }
    groups.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let (Some(empty_results), Some(dropped_samples)) = (
        RateDto::new(status, facts, empty, requests),
        CountDto::new(&Cell::new(status, dropped), facts, None),
    ) else {
        return inconsistent();
    };
    SearchBlockDto {
        empty_results,
        dropped_samples,
        groups: groups
            .into_iter()
            .map(|(_, tag, label, empty_results)| SearchGroupDto {
                tag_id: tag.to_string(),
                label,
                empty_results,
            })
            .collect(),
    }
}

/// Whether a gap meets the part of the period the source covers.
fn gap_meets(period: Period, source: Source, gaps: &[Span]) -> bool {
    let Source::Serving(Coverage {
        from: Some(from),
        watermark: Some(watermark),
    }) = source
    else {
        return false;
    };
    let Some(target) = period.target(watermark) else {
        return false;
    };
    let covered = target.intersect(Span {
        start: from,
        end: watermark,
    });
    gaps.iter().any(|gap| !covered.intersect(*gap).is_empty())
}

fn reason(why: ReasonDto) -> SourceFacts {
    SourceFacts {
        reason: Some(why),
        ..SourceFacts::default()
    }
}

fn with(facts: SourceFacts, why: ReasonDto) -> SourceFacts {
    SourceFacts {
        reason: Some(why),
        ..facts
    }
}

/// Every number of the block without a value, with one status.
fn missing(status: Status, facts: SourceFacts) -> SearchBlockDto {
    SearchBlockDto {
        empty_results: RateDto::missing(status, facts),
        dropped_samples: CountDto::missing(status, facts, None),
        groups: Vec::new(),
    }
}
