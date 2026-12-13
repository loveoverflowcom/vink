//! Explicit projection of the Staff analytics overview (#1029) onto `vink.staff.analytics.v1`.

use super::vink::staff::analytics::v1 as pb;
use crate::http::staff_analytics::{
    ChangeDto, ComparisonDto, ContentBlockDto, CountDto, GroupKindDto, GroupRowDto,
    MembersBlockDto, OverviewDto, PeriodDto, RateDto, ReasonDto, ResponsesBlockDto, SearchBlockDto,
    StateDto, StatusDto, TableDto, TopRowDto, ViewsBlockDto,
};
use crate::http::wire::ToProto;

impl From<PeriodDto> for pb::Period {
    fn from(period: PeriodDto) -> Self {
        match period {
            PeriodDto::Today => Self::Today,
            PeriodDto::Last7Days => Self::Last7Days,
            PeriodDto::Last30Days => Self::Last30Days,
        }
    }
}

impl From<StateDto> for pb::State {
    fn from(state: StateDto) -> Self {
        match state {
            StateDto::Observed => Self::Observed,
            StateDto::Partial => Self::Partial,
            StateDto::Stale => Self::Stale,
            StateDto::NotCollected => Self::NotCollected,
            StateDto::Suppressed => Self::Suppressed,
            StateDto::Unavailable => Self::Unavailable,
            StateDto::Disabled => Self::Disabled,
            StateDto::NotImplemented => Self::NotImplemented,
        }
    }
}

impl From<ReasonDto> for pb::Reason {
    fn from(reason: ReasonDto) -> Self {
        match reason {
            ReasonDto::SourceTimeout => Self::SourceTimeout,
            ReasonDto::SourceLock => Self::SourceLock,
            ReasonDto::IdentityUnavailable => Self::IdentityUnavailable,
            ReasonDto::SourceStorage => Self::SourceStorage,
            ReasonDto::ReadTimeout => Self::ReadTimeout,
            ReasonDto::ReadFailed => Self::ReadFailed,
            ReasonDto::ReadCapacity => Self::ReadCapacity,
            ReasonDto::Inconsistent => Self::Inconsistent,
            ReasonDto::ServingDisabled => Self::ServingDisabled,
            ReasonDto::JobDisabled => Self::JobDisabled,
            ReasonDto::NotComputed => Self::NotComputed,
            ReasonDto::CollectionDisabled => Self::CollectionDisabled,
        }
    }
}

impl From<ComparisonDto> for pb::Comparison {
    fn from(comparison: ComparisonDto) -> Self {
        match comparison {
            ComparisonDto::Unchanged => Self::Unchanged,
            ComparisonDto::New => Self::New,
            ComparisonDto::Delta => Self::Delta,
            ComparisonDto::Provisional => Self::Provisional,
            ComparisonDto::Suppressed => Self::Suppressed,
            ComparisonDto::Unavailable => Self::Unavailable,
            ComparisonDto::CurrentIncomplete => Self::CurrentIncomplete,
            ComparisonDto::PreviousIncomplete => Self::PreviousIncomplete,
        }
    }
}

fn status(value: &StatusDto) -> pb::Status {
    pb::Status {
        state: pb::State::from(value.state).into(),
        as_of: value.as_of.clone(),
        coverage_from: value.coverage_from.clone(),
        covered_from: value.covered_from.clone(),
        covered_until: value.covered_until.clone(),
        reason: value.reason.map(|reason| pb::Reason::from(reason).into()),
    }
}

fn change(value: &ChangeDto) -> pb::Change {
    pb::Change {
        comparison: pb::Comparison::from(value.comparison).into(),
        absolute: value.absolute,
        relative_numerator: value.relative_numerator,
        relative_denominator: value.relative_denominator,
    }
}

fn count(value: &CountDto) -> pb::Count {
    pb::Count {
        status: Some(status(&value.status)),
        value: value.value,
        change: value.change.as_ref().map(change),
    }
}

fn rate(value: &RateDto) -> pb::Rate {
    pb::Rate {
        status: Some(status(&value.status)),
        numerator: value.numerator,
        denominator: value.denominator,
    }
}

impl From<GroupKindDto> for pb::GroupKind {
    fn from(kind: GroupKindDto) -> Self {
        match kind {
            GroupKindDto::Tag => Self::Tag,
            GroupKindDto::Unclassified => Self::Unclassified,
            GroupKindDto::Hidden => Self::Hidden,
        }
    }
}

fn group(value: &GroupRowDto) -> pb::GroupRow {
    pb::GroupRow {
        kind: pb::GroupKind::from(value.kind).into(),
        tag_id: value.tag_id.clone(),
        label: value.label.clone(),
        views: Some(count(&value.views)),
    }
}

fn top_row(value: &TopRowDto) -> pb::TopRow {
    pb::TopRow {
        rank: value.rank,
        work_id: value.work_id.clone(),
        title: value.title.clone(),
        value: value.value,
        root_comments: value.root_comments,
        replies: value.replies,
    }
}

fn table(value: &TableDto) -> pb::Table {
    pb::Table {
        status: Some(status(&value.status)),
        groups: value.groups.iter().map(group).collect(),
        top: value.top.iter().map(top_row).collect(),
    }
}

fn views(value: &ViewsBlockDto) -> pb::ViewsBlock {
    pb::ViewsBlock {
        site: Some(count(&value.site)),
        days: value
            .days
            .iter()
            .map(|day| pb::Day {
                day: day.day.clone(),
                views: Some(count(&day.views)),
            })
            .collect(),
        by_form: Some(table(&value.by_form)),
        by_theme: Some(table(&value.by_theme)),
    }
}

fn content(value: &ContentBlockDto) -> pb::ContentBlock {
    pb::ContentBlock {
        new_works: Some(count(&value.new_works)),
        new_authors: Some(count(&value.new_authors)),
        old_works_viewed: Some(count(&value.old_works_viewed)),
        old_works_views: Some(count(&value.old_works_views)),
        excluded_works: Some(count(&value.excluded_works)),
    }
}

fn responses(value: &ResponsesBlockDto) -> pb::ResponsesBlock {
    pb::ResponsesBlock {
        top_endorsed: Some(table(&value.top_endorsed)),
        top_commented: Some(table(&value.top_commented)),
        root_comments: Some(count(&value.root_comments)),
        replies: Some(count(&value.replies)),
    }
}

fn members(value: &MembersBlockDto) -> pb::MembersBlock {
    pb::MembersBlock {
        new_accounts: Some(count(&value.new_accounts)),
        contributors_day: Some(count(&value.contributors_day)),
        contributors_week: Some(count(&value.contributors_week)),
        contributors_month: Some(count(&value.contributors_month)),
        return_day_1: Some(rate(&value.return_day_1)),
        return_day_7: Some(rate(&value.return_day_7)),
        return_day_30: Some(rate(&value.return_day_30)),
    }
}

fn search(value: &SearchBlockDto) -> pb::SearchBlock {
    pb::SearchBlock {
        empty_results: Some(rate(&value.empty_results)),
        dropped_samples: Some(count(&value.dropped_samples)),
        groups: value
            .groups
            .iter()
            .map(|group| pb::SearchGroup {
                tag_id: group.tag_id.clone(),
                label: group.label.clone(),
                empty_results: Some(rate(&group.empty_results)),
            })
            .collect(),
    }
}

impl ToProto for OverviewDto {
    type Proto = pb::Overview;

    fn to_proto(&self) -> Self::Proto {
        pb::Overview {
            period: pb::Period::from(self.period).into(),
            first_day: self.first_day.clone(),
            last_day: self.last_day.clone(),
            previous_first_day: self.previous_first_day.clone(),
            previous_last_day: self.previous_last_day.clone(),
            views: Some(views(&self.views)),
            content: Some(content(&self.content)),
            responses: Some(responses(&self.responses)),
            members: Some(members(&self.members)),
            search: Some(search(&self.search)),
            traffic: Some(pb::TrafficLink {
                dashboard_url: self.traffic.dashboard_url.clone(),
            }),
        }
    }
}
