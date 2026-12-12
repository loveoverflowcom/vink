//! The overview's wire values, shared by the JSON and Protobuf codecs (`proto/staff_analytics.rs`).
//! Instants are RFC 3339 UTC strings and days `YYYY-MM-DD`, so both codecs carry the same text.

use serde::Serialize;
use time::{Date, OffsetDateTime};

use crate::domain::analytics::compare::{Change, NotComparable};
use crate::domain::analytics::period::PeriodKind;
use crate::domain::analytics::reading::{Cell, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) enum PeriodDto {
    #[serde(rename = "today")]
    Today,
    #[serde(rename = "7d")]
    Last7Days,
    #[serde(rename = "30d")]
    Last30Days,
}

impl PeriodDto {
    /// The query value allowlist (ANL-02); anything else is a validation error.
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw {
            "today" => Some(Self::Today),
            "7d" => Some(Self::Last7Days),
            "30d" => Some(Self::Last30Days),
            _ => None,
        }
    }

    pub(crate) const fn kind(self) -> PeriodKind {
        match self {
            Self::Today => PeriodKind::Today,
            Self::Last7Days => PeriodKind::Last7Days,
            Self::Last30Days => PeriodKind::Last30Days,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StateDto {
    Observed,
    Partial,
    Stale,
    NotCollected,
    Suppressed,
    Unavailable,
    Disabled,
    NotImplemented,
}

/// Why a number is missing, or what its source last reported. Finite; never a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReasonDto {
    SourceTimeout,
    SourceLock,
    SourceStorage,
    ReadTimeout,
    ReadFailed,
    ReadCapacity,
    Inconsistent,
    ServingDisabled,
    JobDisabled,
    NotComputed,
    /// The App runs with search sampling switched off (#1035).
    CollectionDisabled,
}

/// What the source reported, shared by every number of a block.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SourceFacts {
    pub(crate) as_of: Option<OffsetDateTime>,
    pub(crate) coverage_from: Option<OffsetDateTime>,
    pub(crate) reason: Option<ReasonDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct StatusDto {
    pub(crate) state: StateDto,
    pub(crate) as_of: Option<String>,
    pub(crate) coverage_from: Option<String>,
    pub(crate) covered_from: Option<String>,
    pub(crate) covered_until: Option<String>,
    pub(crate) reason: Option<ReasonDto>,
}

pub(crate) fn instant(at: OffsetDateTime) -> String {
    crate::http::proto::rfc3339(at.to_offset(time::UtcOffset::UTC))
}

pub(crate) fn day(day: Date) -> String {
    let (year, month, date) = (day.year(), u8::from(day.month()), day.day());
    format!("{year:04}-{month:02}-{date:02}")
}

impl StatusDto {
    /// A status with the facts of its source. A source's failure kind explains only a number it
    /// left missing or old; a fresh or hidden number carries no reason.
    pub(crate) fn new(status: Status, facts: SourceFacts) -> Self {
        let (state, covered) = match status {
            Status::Observed => (StateDto::Observed, None),
            Status::Partial { covered } => (StateDto::Partial, Some(covered)),
            // A Top table that may miss rows: partial without a span (#1032).
            Status::Incomplete => (StateDto::Partial, None),
            Status::Stale { .. } => (StateDto::Stale, None),
            Status::NotCollected { .. } => (StateDto::NotCollected, None),
            Status::Suppressed => (StateDto::Suppressed, None),
            Status::Unavailable => (StateDto::Unavailable, None),
            Status::Disabled => (StateDto::Disabled, None),
            Status::NotImplemented => (StateDto::NotImplemented, None),
        };
        let as_of = match status {
            Status::Stale { as_of } => Some(as_of),
            _ => facts.as_of,
        };
        let explains = matches!(
            state,
            StateDto::Stale | StateDto::Unavailable | StateDto::Disabled
        );
        Self {
            state,
            as_of: as_of.map(instant),
            coverage_from: facts.coverage_from.map(instant),
            covered_from: covered.map(|span| instant(span.start)),
            covered_until: covered.map(|span| instant(span.end)),
            reason: facts.reason.filter(|_| explains),
        }
    }

    pub(crate) fn not_implemented() -> Self {
        Self::new(Status::NotImplemented, SourceFacts::default())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ComparisonDto {
    Unchanged,
    New,
    Delta,
    Provisional,
    Suppressed,
    Unavailable,
    CurrentIncomplete,
    PreviousIncomplete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) struct ChangeDto {
    pub(crate) comparison: ComparisonDto,
    pub(crate) absolute: Option<i64>,
    pub(crate) relative_numerator: Option<i64>,
    pub(crate) relative_denominator: Option<i64>,
}

impl ChangeDto {
    const fn reason(comparison: ComparisonDto) -> Self {
        Self {
            comparison,
            absolute: None,
            relative_numerator: None,
            relative_denominator: None,
        }
    }

    /// `None` only when a value does not fit the wire's `int64`; the caller then publishes the
    /// number as unavailable.
    pub(crate) fn new(change: Result<Change, NotComparable>) -> Option<Self> {
        Some(match change {
            Ok(Change::Unchanged) => Self::reason(ComparisonDto::Unchanged),
            Ok(Change::New { absolute }) => Self {
                absolute: Some(i64::try_from(absolute).ok()?),
                ..Self::reason(ComparisonDto::New)
            },
            Ok(Change::Delta { absolute, relative }) => Self {
                comparison: ComparisonDto::Delta,
                absolute: Some(i64::try_from(absolute).ok()?),
                relative_numerator: Some(i64::try_from(relative.numerator()).ok()?),
                relative_denominator: Some(i64::try_from(relative.denominator()).ok()?),
            },
            Err(NotComparable::Provisional) => Self::reason(ComparisonDto::Provisional),
            Err(NotComparable::Suppressed) => Self::reason(ComparisonDto::Suppressed),
            Err(NotComparable::Unavailable) => Self::reason(ComparisonDto::Unavailable),
            Err(NotComparable::CurrentIncomplete) => Self::reason(ComparisonDto::CurrentIncomplete),
            Err(NotComparable::PreviousIncomplete) => {
                Self::reason(ComparisonDto::PreviousIncomplete)
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct CountDto {
    pub(crate) status: StatusDto,
    pub(crate) value: Option<i64>,
    pub(crate) change: Option<ChangeDto>,
}

impl CountDto {
    /// A published cell; `None` when its value does not fit `int64`.
    pub(crate) fn new(
        cell: &Cell<u64>,
        facts: SourceFacts,
        change: Option<ChangeDto>,
    ) -> Option<Self> {
        Some(Self {
            status: StatusDto::new(cell.status(), facts),
            value: match cell.value() {
                Some(&value) => Some(i64::try_from(value).ok()?),
                None => None,
            },
            change,
        })
    }

    /// A number without a value; a status that would show one becomes unavailable.
    pub(crate) fn missing(status: Status, facts: SourceFacts, change: Option<ChangeDto>) -> Self {
        let cell = Cell::<u64>::without_value(status);
        Self {
            status: StatusDto::new(cell.status(), facts),
            value: None,
            change,
        }
    }

    /// A number whose slice has not shipped. Compared numbers say why they are not compared.
    pub(crate) fn not_implemented(compared: Option<ComparisonDto>) -> Self {
        Self {
            status: StatusDto::not_implemented(),
            value: None,
            change: compared.map(ChangeDto::reason),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct RateDto {
    pub(crate) status: StatusDto,
    pub(crate) numerator: Option<i64>,
    pub(crate) denominator: Option<i64>,
}

impl RateDto {
    /// A published rate, `numerator` of `denominator`, kept only if `status` shows a value; `None`
    /// when a part does not fit `int64`.
    pub(crate) fn new(
        status: Status,
        facts: SourceFacts,
        numerator: u64,
        denominator: u64,
    ) -> Option<Self> {
        let cell = Cell::new(status, (numerator, denominator));
        let (numerator, denominator) = match cell.value() {
            Some(&(numerator, denominator)) => (
                Some(i64::try_from(numerator).ok()?),
                Some(i64::try_from(denominator).ok()?),
            ),
            None => (None, None),
        };
        Some(Self {
            status: StatusDto::new(cell.status(), facts),
            numerator,
            denominator,
        })
    }

    /// A rate without a value; a status that would show one becomes unavailable.
    pub(crate) fn missing(status: Status, facts: SourceFacts) -> Self {
        let cell = Cell::<u64>::without_value(status);
        Self {
            status: StatusDto::new(cell.status(), facts),
            numerator: None,
            denominator: None,
        }
    }
}

/// What a row of a group table counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GroupKindDto {
    /// A catalog tag: a form, or a root theme.
    Tag,
    /// The works without a form (“Chưa phân loại”).
    Unclassified,
    /// The main groups hidden by the disclosure rule, together.
    Hidden,
}

/// One row of a group table (#1031): its views in the period and, for a tag, the change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct GroupRowDto {
    pub(crate) kind: GroupKindDto,
    pub(crate) tag_id: Option<String>,
    pub(crate) label: Option<String>,
    pub(crate) views: CountDto,
}

/// One row of a Top table (#1032): a work, its current public title and the table's unit. No
/// view count, author, endorser or comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct TopRowDto {
    pub(crate) rank: i32,
    pub(crate) work_id: String,
    pub(crate) title: String,
    pub(crate) value: i64,
    /// `top_commented` only: the public root comments and replies that make up `value`.
    pub(crate) root_comments: Option<i64>,
    pub(crate) replies: Option<i64>,
}

/// A table: its state and, while it shows values, its rows: `groups` for a group table (#1031),
/// `top` for a Top table (#1032).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct TableDto {
    pub(crate) status: StatusDto,
    pub(crate) groups: Vec<GroupRowDto>,
    pub(crate) top: Vec<TopRowDto>,
}

impl TableDto {
    pub(crate) fn empty(status: StatusDto) -> Self {
        Self {
            status,
            groups: Vec::new(),
            top: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct DayDto {
    pub(crate) day: String,
    pub(crate) views: CountDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ViewsBlockDto {
    pub(crate) site: CountDto,
    pub(crate) days: Vec<DayDto>,
    pub(crate) by_form: TableDto,
    pub(crate) by_theme: TableDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ContentBlockDto {
    pub(crate) new_works: CountDto,
    pub(crate) new_authors: CountDto,
    pub(crate) old_works_viewed: CountDto,
    pub(crate) old_works_views: CountDto,
    pub(crate) excluded_works: CountDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ResponsesBlockDto {
    pub(crate) top_endorsed: TableDto,
    pub(crate) top_commented: TableDto,
    pub(crate) root_comments: CountDto,
    pub(crate) replies: CountDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct MembersBlockDto {
    pub(crate) new_accounts: CountDto,
    pub(crate) contributors_day: CountDto,
    pub(crate) contributors_week: CountDto,
    pub(crate) contributors_month: CountDto,
    pub(crate) return_day_1: RateDto,
    pub(crate) return_day_7: RateDto,
    pub(crate) return_day_30: RateDto,
}

/// One group of the search block (#1035): a tag's identity, its current label and its rate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SearchGroupDto {
    pub(crate) tag_id: String,
    pub(crate) label: String,
    pub(crate) empty_results: RateDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SearchBlockDto {
    pub(crate) empty_results: RateDto,
    pub(crate) dropped_samples: CountDto,
    pub(crate) groups: Vec<SearchGroupDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct TrafficLinkDto {
    pub(crate) dashboard_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct OverviewDto {
    pub(crate) period: PeriodDto,
    pub(crate) first_day: String,
    pub(crate) last_day: String,
    pub(crate) previous_first_day: Option<String>,
    pub(crate) previous_last_day: Option<String>,
    pub(crate) views: ViewsBlockDto,
    pub(crate) content: ContentBlockDto,
    pub(crate) responses: ResponsesBlockDto,
    pub(crate) members: MembersBlockDto,
    pub(crate) search: SearchBlockDto,
    pub(crate) traffic: TrafficLinkDto,
}
