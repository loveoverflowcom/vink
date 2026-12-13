//! `GET /api/v1/staff/analytics/overview` (#1029, read by the Thống kê page of #1030).
//!
//! The overview of one period as the App publishes it. Every number carries exactly one
//! [`State`]. Its value is read through [`Count::shown`] / [`Rate::shown`], which return it only
//! when that state shows a value (`observed`, `partial`, `stale`), so a hidden, missing or failed
//! number never reaches the page as 0, whatever the wire carried (ANL-INV-02). A number the wire
//! leaves out, or a state, reason or comparison this build does not know, decodes as `Unknown`:
//! the page names it and shows no number.

use prost::Message;
use serde::Deserialize;

use super::proto::{self, analytics as wire};
use super::{ANALYTICS_OVERVIEW, Failure};

/// The periods the page offers (ANL-02), in the order of the picker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
pub enum Period {
    /// Seven whole Vietnam days ending yesterday; the default.
    #[default]
    #[serde(rename = "7d")]
    Last7Days,
    #[serde(rename = "30d")]
    Last30Days,
    /// "Hôm nay · tạm tính": from 00:00 today to each source's watermark; never compared.
    #[serde(rename = "today")]
    Today,
}

impl Period {
    pub const ALL: [Self; 3] = [Self::Last7Days, Self::Last30Days, Self::Today];

    /// The `period` query value, also the picker's option value.
    pub fn key(self) -> &'static str {
        match self {
            Self::Last7Days => "7d",
            Self::Last30Days => "30d",
            Self::Today => "today",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|period| period.key() == key)
    }

    fn from_wire(value: i32) -> Option<Self> {
        match wire::Period::try_from(value).ok()? {
            wire::Period::Today => Some(Self::Today),
            wire::Period::Last7Days => Some(Self::Last7Days),
            wire::Period::Last30Days => Some(Self::Last30Days),
            wire::Period::Unspecified => None,
        }
    }
}

/// "Trạng thái dữ liệu" of the metric dictionary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Observed,
    Partial,
    Stale,
    NotCollected,
    Suppressed,
    Unavailable,
    Disabled,
    NotImplemented,
    /// Absent from the wire, unspecified, or a state this build does not know.
    #[default]
    #[serde(other)]
    Unknown,
}

impl State {
    /// Only these states carry a number.
    pub fn shows_value(self) -> bool {
        matches!(self, Self::Observed | Self::Partial | Self::Stale)
    }

    /// The wire name, for `data-state`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::Partial => "partial",
            Self::Stale => "stale",
            Self::NotCollected => "not_collected",
            Self::Suppressed => "suppressed",
            Self::Unavailable => "unavailable",
            Self::Disabled => "disabled",
            Self::NotImplemented => "not_implemented",
            Self::Unknown => "unknown",
        }
    }

    fn from_wire(value: i32) -> Self {
        match wire::State::try_from(value) {
            Ok(wire::State::Observed) => Self::Observed,
            Ok(wire::State::Partial) => Self::Partial,
            Ok(wire::State::Stale) => Self::Stale,
            Ok(wire::State::NotCollected) => Self::NotCollected,
            Ok(wire::State::Suppressed) => Self::Suppressed,
            Ok(wire::State::Unavailable) => Self::Unavailable,
            Ok(wire::State::Disabled) => Self::Disabled,
            Ok(wire::State::NotImplemented) => Self::NotImplemented,
            Ok(wire::State::Unspecified) | Err(_) => Self::Unknown,
        }
    }
}

/// Why a number is missing or what its source last reported; a finite set, never a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    SourceTimeout,
    SourceLock,
    SourceStorage,
    IdentityUnavailable,
    ReadTimeout,
    ReadFailed,
    ReadCapacity,
    Inconsistent,
    ServingDisabled,
    JobDisabled,
    NotComputed,
    /// The App runs with search sampling switched off (#1035).
    CollectionDisabled,
    #[serde(other)]
    Unknown,
}

impl Reason {
    pub fn key(self) -> &'static str {
        match self {
            Self::SourceTimeout => "source_timeout",
            Self::SourceLock => "source_lock",
            Self::IdentityUnavailable => "identity_unavailable",
            Self::SourceStorage => "source_storage",
            Self::ReadTimeout => "read_timeout",
            Self::ReadFailed => "read_failed",
            Self::ReadCapacity => "read_capacity",
            Self::Inconsistent => "inconsistent",
            Self::ServingDisabled => "serving_disabled",
            Self::JobDisabled => "job_disabled",
            Self::NotComputed => "not_computed",
            Self::CollectionDisabled => "collection_disabled",
            Self::Unknown => "unknown",
        }
    }

    fn from_wire(value: i32) -> Self {
        match wire::Reason::try_from(value) {
            Ok(wire::Reason::SourceTimeout) => Self::SourceTimeout,
            Ok(wire::Reason::SourceLock) => Self::SourceLock,
            Ok(wire::Reason::IdentityUnavailable) => Self::IdentityUnavailable,
            Ok(wire::Reason::SourceStorage) => Self::SourceStorage,
            Ok(wire::Reason::ReadTimeout) => Self::ReadTimeout,
            Ok(wire::Reason::ReadFailed) => Self::ReadFailed,
            Ok(wire::Reason::ReadCapacity) => Self::ReadCapacity,
            Ok(wire::Reason::Inconsistent) => Self::Inconsistent,
            Ok(wire::Reason::ServingDisabled) => Self::ServingDisabled,
            Ok(wire::Reason::JobDisabled) => Self::JobDisabled,
            Ok(wire::Reason::NotComputed) => Self::NotComputed,
            Ok(wire::Reason::CollectionDisabled) => Self::CollectionDisabled,
            Ok(wire::Reason::Unspecified) | Err(_) => Self::Unknown,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Status {
    #[serde(default)]
    pub state: State,
    /// The source's watermark (RFC 3339 UTC), when it has one.
    pub as_of: Option<String>,
    /// The earliest instant from which the source has complete data.
    pub coverage_from: Option<String>,
    /// A `partial` value covers `[covered_from, covered_until)`.
    pub covered_from: Option<String>,
    pub covered_until: Option<String>,
    pub reason: Option<Reason>,
}

impl Status {
    fn from_wire(value: Option<wire::Status>) -> Self {
        let Some(value) = value else {
            return Self::default();
        };
        Self {
            state: State::from_wire(value.state),
            as_of: value.as_of,
            coverage_from: value.coverage_from,
            covered_from: value.covered_from,
            covered_until: value.covered_until,
            reason: value.reason.map(Reason::from_wire),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Comparison {
    Unchanged,
    New,
    Delta,
    Provisional,
    Suppressed,
    Unavailable,
    CurrentIncomplete,
    PreviousIncomplete,
    #[default]
    #[serde(other)]
    Unknown,
}

impl Comparison {
    fn from_wire(value: i32) -> Self {
        match wire::Comparison::try_from(value) {
            Ok(wire::Comparison::Unchanged) => Self::Unchanged,
            Ok(wire::Comparison::New) => Self::New,
            Ok(wire::Comparison::Delta) => Self::Delta,
            Ok(wire::Comparison::Provisional) => Self::Provisional,
            Ok(wire::Comparison::Suppressed) => Self::Suppressed,
            Ok(wire::Comparison::Unavailable) => Self::Unavailable,
            Ok(wire::Comparison::CurrentIncomplete) => Self::CurrentIncomplete,
            Ok(wire::Comparison::PreviousIncomplete) => Self::PreviousIncomplete,
            Ok(wire::Comparison::Unspecified) | Err(_) => Self::Unknown,
        }
    }
}

/// The change from the previous period; the relative change stays a numerator/denominator.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Change {
    #[serde(default)]
    pub comparison: Comparison,
    pub absolute: Option<i64>,
    pub relative_numerator: Option<i64>,
    pub relative_denominator: Option<i64>,
}

impl From<wire::Change> for Change {
    fn from(value: wire::Change) -> Self {
        Self {
            comparison: Comparison::from_wire(value.comparison),
            absolute: value.absolute,
            relative_numerator: value.relative_numerator,
            relative_denominator: value.relative_denominator,
        }
    }
}

/// One published number.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Count {
    #[serde(default)]
    pub status: Status,
    value: Option<i64>,
    /// Present on numbers compared with the previous period.
    pub change: Option<Change>,
}

impl Count {
    /// The number, only when the state shows one (ANL-INV-02).
    pub fn shown(&self) -> Option<i64> {
        self.value.filter(|_| self.status.state.shows_value())
    }

    fn from_wire(value: Option<wire::Count>) -> Self {
        let Some(value) = value else {
            return Self::default();
        };
        Self {
            status: Status::from_wire(value.status),
            value: value.value,
            change: value.change.map(Change::from),
        }
    }
}

/// A rate kept as numerator and denominator.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Rate {
    #[serde(default)]
    pub status: Status,
    numerator: Option<i64>,
    denominator: Option<i64>,
}

impl Rate {
    /// `(numerator, denominator)`, only when the state shows a value and both are present.
    pub fn shown(&self) -> Option<(i64, i64)> {
        if !self.status.state.shows_value() {
            return None;
        }
        self.numerator.zip(self.denominator)
    }

    fn from_wire(value: Option<wire::Rate>) -> Self {
        let Some(value) = value else {
            return Self::default();
        };
        Self {
            status: Status::from_wire(value.status),
            numerator: value.numerator,
            denominator: value.denominator,
        }
    }
}

/// What a row of a group table counts (#1031).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupKind {
    /// A form or a root theme of the catalog, named by its label.
    Tag,
    /// “Chưa phân loại”: works without a form.
    Unclassified,
    /// The main groups the disclosure rule hides, together.
    Hidden,
    #[default]
    #[serde(other)]
    Unknown,
}

impl GroupKind {
    fn from_wire(value: i32) -> Self {
        match wire::GroupKind::try_from(value) {
            Ok(wire::GroupKind::Tag) => Self::Tag,
            Ok(wire::GroupKind::Unclassified) => Self::Unclassified,
            Ok(wire::GroupKind::Hidden) => Self::Hidden,
            Ok(wire::GroupKind::Unspecified) | Err(_) => Self::Unknown,
        }
    }
}

/// One row of a group table: the group's views in the period.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct GroupRow {
    #[serde(default)]
    pub kind: GroupKind,
    /// The catalog label of a [`GroupKind::Tag`] row.
    pub label: Option<String>,
    #[serde(default)]
    pub views: Count,
}

impl GroupRow {
    /// The kind as the page's `data-kind` attribute.
    pub fn kind_key(&self) -> &'static str {
        match self.kind {
            GroupKind::Tag => "tag",
            GroupKind::Unclassified => "unclassified",
            GroupKind::Hidden => "hidden",
            GroupKind::Unknown => "unknown",
        }
    }

    fn from_wire(value: wire::GroupRow) -> Self {
        Self {
            kind: GroupKind::from_wire(value.kind),
            label: value.label,
            views: Count::from_wire(value.views),
        }
    }
}

/// One row of a Top table (#1032): a work, its current public title and the table's unit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct TopRow {
    pub rank: i32,
    pub work_id: String,
    pub title: String,
    /// Thấm, or public root comments plus replies.
    pub value: i64,
    /// `top_commented` only: the two parts of `value`.
    pub root_comments: Option<i64>,
    pub replies: Option<i64>,
}

impl TopRow {
    fn from_wire(value: wire::TopRow) -> Self {
        Self {
            rank: value.rank,
            work_id: value.work_id,
            title: value.title,
            value: value.value,
            root_comments: value.root_comments,
            replies: value.replies,
        }
    }
}

/// A table: its state and, while it shows values, its rows: `groups` for a group table (#1031),
/// `top` for a Top table (#1032).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Table {
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub groups: Vec<GroupRow>,
    #[serde(default)]
    pub top: Vec<TopRow>,
}

impl Table {
    fn from_wire(value: Option<wire::Table>) -> Self {
        let Some(value) = value else {
            return Self::default();
        };
        Self {
            status: Status::from_wire(value.status),
            groups: value.groups.into_iter().map(GroupRow::from_wire).collect(),
            top: value.top.into_iter().map(TopRow::from_wire).collect(),
        }
    }

    /// The Top rows, only while the table's state shows values: rows sent beside a state that
    /// shows none are never drawn.
    pub fn shown_top(&self) -> &[TopRow] {
        if self.status.state.shows_value() {
            &self.top
        } else {
            &[]
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Day {
    /// Vietnam day `YYYY-MM-DD`.
    pub day: String,
    #[serde(default)]
    pub views: Count,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ViewsBlock {
    pub site: Count,
    /// Every day of the period, oldest first.
    pub days: Vec<Day>,
    pub by_form: Table,
    pub by_theme: Table,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ContentBlock {
    pub new_works: Count,
    pub new_authors: Count,
    pub old_works_viewed: Count,
    pub old_works_views: Count,
    /// Coverage of `new_works`: works left out because their first publication time is not exact.
    pub excluded_works: Count,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ResponsesBlock {
    pub top_endorsed: Table,
    pub top_commented: Table,
    pub root_comments: Count,
    pub replies: Count,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct MembersBlock {
    pub new_accounts: Count,
    pub contributors_day: Count,
    pub contributors_week: Count,
    pub contributors_month: Count,
    pub return_day_1: Rate,
    pub return_day_7: Rate,
    pub return_day_30: Rate,
}

/// One group of the search block (#1035): searches filtered by a tag of the group, shown from
/// 20 samples. Groups overlap; they never add up to the site's rate.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct SearchGroup {
    pub tag_id: String,
    pub label: String,
    pub empty_results: Rate,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct SearchBlock {
    pub empty_results: Rate,
    pub dropped_samples: Count,
    /// Most samples first; empty while `empty_results` shows no value.
    pub groups: Vec<SearchGroup>,
}

impl SearchBlock {
    /// The group rows that may be drawn: those whose own rate shows a value, and only while the
    /// site's rate shows one.
    pub fn shown_groups(&self) -> Vec<(&SearchGroup, (i64, i64))> {
        if self.empty_results.shown().is_none() {
            return Vec::new();
        }
        self.groups
            .iter()
            .filter_map(|group| Some((group, group.empty_results.shown()?)))
            .collect()
    }
}

/// Q09: the server-configured link to the external traffic dashboard; it carries no number.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct TrafficLink {
    dashboard_url: Option<String>,
}

impl TrafficLink {
    /// The link, only as an absolute `https://` URL without spaces or controls. The App already
    /// validates its configuration; the page still never renders another scheme.
    pub fn https_url(&self) -> Option<&str> {
        let url = self.dashboard_url.as_deref()?;
        let scheme = url.get(..8)?;
        (scheme.eq_ignore_ascii_case("https://")
            && url.len() > 8
            && !url.chars().any(|c| c.is_whitespace() || c.is_control()))
        .then_some(url)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Overview {
    pub period: Period,
    /// Vietnam days `YYYY-MM-DD`; equal for today.
    pub first_day: String,
    pub last_day: String,
    /// The previous period it is compared with; absent for today.
    pub previous_first_day: Option<String>,
    pub previous_last_day: Option<String>,
    #[serde(default)]
    pub views: ViewsBlock,
    #[serde(default)]
    pub content: ContentBlock,
    #[serde(default)]
    pub responses: ResponsesBlock,
    #[serde(default)]
    pub members: MembersBlock,
    #[serde(default)]
    pub search: SearchBlock,
    #[serde(default)]
    pub traffic: TrafficLink,
}

impl proto::Decode for Overview {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let value = wire::Overview::decode(bytes).ok()?;
        let views = value.views.unwrap_or_default();
        let content = value.content.unwrap_or_default();
        let responses = value.responses.unwrap_or_default();
        let members = value.members.unwrap_or_default();
        let search = value.search.unwrap_or_default();
        Some(Self {
            period: Period::from_wire(value.period)?,
            first_day: value.first_day,
            last_day: value.last_day,
            previous_first_day: value.previous_first_day,
            previous_last_day: value.previous_last_day,
            views: ViewsBlock {
                site: Count::from_wire(views.site),
                days: views
                    .days
                    .into_iter()
                    .map(|day| Day {
                        day: day.day,
                        views: Count::from_wire(day.views),
                    })
                    .collect(),
                by_form: Table::from_wire(views.by_form),
                by_theme: Table::from_wire(views.by_theme),
            },
            content: ContentBlock {
                new_works: Count::from_wire(content.new_works),
                new_authors: Count::from_wire(content.new_authors),
                old_works_viewed: Count::from_wire(content.old_works_viewed),
                old_works_views: Count::from_wire(content.old_works_views),
                excluded_works: Count::from_wire(content.excluded_works),
            },
            responses: ResponsesBlock {
                top_endorsed: Table::from_wire(responses.top_endorsed),
                top_commented: Table::from_wire(responses.top_commented),
                root_comments: Count::from_wire(responses.root_comments),
                replies: Count::from_wire(responses.replies),
            },
            members: MembersBlock {
                new_accounts: Count::from_wire(members.new_accounts),
                contributors_day: Count::from_wire(members.contributors_day),
                contributors_week: Count::from_wire(members.contributors_week),
                contributors_month: Count::from_wire(members.contributors_month),
                return_day_1: Rate::from_wire(members.return_day_1),
                return_day_7: Rate::from_wire(members.return_day_7),
                return_day_30: Rate::from_wire(members.return_day_30),
            },
            search: SearchBlock {
                empty_results: Rate::from_wire(search.empty_results),
                dropped_samples: Count::from_wire(search.dropped_samples),
                groups: search
                    .groups
                    .into_iter()
                    .map(|group| SearchGroup {
                        tag_id: group.tag_id,
                        label: group.label,
                        empty_results: Rate::from_wire(group.empty_results),
                    })
                    .collect(),
            },
            traffic: TrafficLink {
                dashboard_url: value.traffic.and_then(|traffic| traffic.dashboard_url),
            },
        })
    }
}

/// One read of the overview for `period`. Permission is decided by the App on every request.
pub async fn read_overview(period: Period) -> Result<Overview, Failure> {
    let path = format!("{ANALYTICS_OVERVIEW}?period={}", period.key());
    super::request_typed_path::<(), _>(&proto::operations::STAFF_ANALYTICS_OVERVIEW, &path, None)
        .await
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::api::proto::Decode;

    fn fixture(extension: &str) -> Vec<u8> {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../services/vink-app/contracts/http/v1/fixtures")
                .join(format!("staff.analytics.overview.{extension}")),
        )
        .unwrap()
    }

    /// The provider's fixture, as the page receives it over Protobuf.
    pub(crate) fn overview() -> Overview {
        Overview::decode(200, &fixture("pb")).expect("the .pb fixture decodes")
    }

    #[test]
    fn protobuf_and_rollback_json_decode_to_the_same_overview() {
        let json: Overview = serde_json::from_slice(&fixture("json")).unwrap();
        assert_eq!(overview(), json);
        assert_eq!(json.period, Period::Last7Days);
        assert_eq!(json.views.site.shown(), Some(665));
        assert_eq!(json.views.days.len(), 7);
        assert!(
            json.views
                .days
                .iter()
                .all(|day| day.views.shown().is_none()
                    && day.views.status.state == State::Suppressed)
        );
        assert_eq!(json.content.new_works.shown(), Some(12));
        assert_eq!(json.content.excluded_works.shown(), Some(3));
        // #1032: the Top tables and the comments of the period.
        assert_eq!(json.responses.root_comments.shown(), Some(21));
        assert_eq!(json.responses.replies.shown(), Some(105));
        let top: Vec<_> = json
            .responses
            .top_commented
            .shown_top()
            .iter()
            .map(|row| (row.rank, row.value, row.root_comments, row.replies))
            .collect();
        assert_eq!(top, [(1, 13, Some(4), Some(9))]);
        let endorsed = json.responses.top_endorsed.shown_top();
        assert_eq!(endorsed.len(), 1);
        assert_eq!(endorsed[0].title, "[Mẫu] Mưa trên phố cũ");
        assert_eq!((endorsed[0].value, endorsed[0].replies), (12, None));
        assert_eq!(json.members.new_accounts.shown(), Some(14));
        let groups: Vec<_> = json
            .views
            .by_form
            .groups
            .iter()
            .map(|row| (row.kind, row.label.as_deref(), row.views.shown()))
            .collect();
        assert_eq!(
            groups,
            [
                (GroupKind::Tag, Some("Thơ"), Some(353)),
                (GroupKind::Unclassified, None, Some(180)),
                (GroupKind::Hidden, None, Some(132)),
            ]
        );
        assert_eq!(json.views.by_theme.groups.len(), 1);
        assert_eq!(json.members.contributors_day.change, None);
        assert_eq!(
            json.views.site.change.as_ref().map(|c| c.comparison),
            Some(Comparison::Delta)
        );
        assert_eq!(json.traffic.https_url(), Some("https://stats.example/vink"));
        // #1035: the search rate, the samples lost and the groups of at least 20 samples.
        assert_eq!(json.search.empty_results.shown(), Some((60, 500)));
        assert_eq!(json.search.dropped_samples.shown(), Some(3));
        assert_eq!(json.search.dropped_samples.change, None);
        let groups: Vec<_> = json
            .search
            .shown_groups()
            .into_iter()
            .map(|(group, rate)| (group.label.as_str(), rate))
            .collect();
        assert_eq!(
            groups,
            [
                ("Thơ", (18, 120)),
                ("Truyện ngắn", (9, 26)),
                ("Tản văn", (0, 20))
            ]
        );
    }

    #[test]
    fn top_rows_beside_a_state_without_values_are_never_drawn() {
        let table = |state: &str| -> Table {
            serde_json::from_value(serde_json::json!({
                "status": { "state": state },
                "top": [{ "rank": 1, "work_id": "w", "title": "Mùa thu", "value": 4 }]
            }))
            .unwrap()
        };
        assert_eq!(table("observed").shown_top().len(), 1);
        assert_eq!(table("partial").shown_top().len(), 1);
        for state in [
            "suppressed",
            "unavailable",
            "not_collected",
            "disabled",
            "whatever",
        ] {
            assert!(table(state).shown_top().is_empty(), "{state}");
        }
    }

    #[test]
    fn a_group_kind_from_a_newer_server_is_unknown() {
        let row = GroupRow::from_wire(wire::GroupRow {
            kind: 42,
            tag_id: None,
            label: Some("Thơ".into()),
            views: None,
        });
        assert_eq!(row.kind, GroupKind::Unknown);
        assert_eq!(row.kind_key(), "unknown");
        assert_eq!(row.views.status.state, State::Unknown);
        let json: GroupRow =
            serde_json::from_value(serde_json::json!({ "kind": "later" })).unwrap();
        assert_eq!(json.kind, GroupKind::Unknown);
    }

    /// ANL-INV-02: a value the wire carries beside a state that shows none never reaches the page.
    #[test]
    fn a_value_beside_a_state_without_one_is_never_shown() {
        for state in [
            wire::State::NotCollected,
            wire::State::Suppressed,
            wire::State::Unavailable,
            wire::State::Disabled,
            wire::State::NotImplemented,
            wire::State::Unspecified,
        ] {
            let count = Count::from_wire(Some(wire::Count {
                status: Some(wire::Status {
                    state: state as i32,
                    ..Default::default()
                }),
                value: Some(0),
                change: None,
            }));
            assert_eq!(count.shown(), None, "{state:?}");
            let rate = Rate::from_wire(Some(wire::Rate {
                status: Some(wire::Status {
                    state: state as i32,
                    ..Default::default()
                }),
                numerator: Some(0),
                denominator: Some(10),
            }));
            assert_eq!(rate.shown(), None, "{state:?}");
        }
        for state in [
            wire::State::Observed,
            wire::State::Partial,
            wire::State::Stale,
        ] {
            let count = Count::from_wire(Some(wire::Count {
                status: Some(wire::Status {
                    state: state as i32,
                    ..Default::default()
                }),
                value: Some(0),
                change: None,
            }));
            assert_eq!(count.shown(), Some(0), "a real 0 stays 0 under {state:?}");
        }
    }

    #[test]
    fn an_absent_or_unknown_number_decodes_as_unknown_not_zero() {
        assert_eq!(Count::from_wire(None).status.state, State::Unknown);
        assert_eq!(Count::from_wire(None).shown(), None);
        let future = Count::from_wire(Some(wire::Count {
            status: Some(wire::Status {
                state: 42,
                reason: Some(99),
                ..Default::default()
            }),
            value: Some(7),
            change: Some(wire::Change {
                comparison: 42,
                ..Default::default()
            }),
        }));
        assert_eq!(future.status.state, State::Unknown);
        assert_eq!(future.status.reason, Some(Reason::Unknown));
        assert_eq!(
            future.change.as_ref().map(|c| c.comparison),
            Some(Comparison::Unknown)
        );
        assert_eq!(future.shown(), None);
        let json: Count = serde_json::from_str(
            r#"{"status":{"state":"from_a_later_slice","reason":"later"},"value":3}"#,
        )
        .unwrap();
        assert_eq!(json.status.state, State::Unknown);
        assert_eq!(json.status.reason, Some(Reason::Unknown));
        assert_eq!(json.shown(), None);
    }

    #[test]
    fn an_unknown_period_is_not_an_overview() {
        let bytes = wire::Overview {
            period: 0,
            ..Default::default()
        }
        .encode_to_vec();
        assert_eq!(Overview::decode(200, &bytes), None);
        assert!(
            serde_json::from_str::<Overview>(r#"{"period":"90d","first_day":"","last_day":""}"#)
                .is_err()
        );
    }

    #[test]
    fn only_an_https_dashboard_link_is_rendered() {
        let link = |url: &str| TrafficLink {
            dashboard_url: Some(url.to_owned()),
        };
        assert_eq!(
            link("https://dash.example/x").https_url(),
            Some("https://dash.example/x")
        );
        assert_eq!(
            link("HTTPS://dash.example").https_url(),
            Some("HTTPS://dash.example")
        );
        for refused in [
            "http://dash.example",
            "javascript:alert(1)",
            "https://",
            "https://dash.example/a b",
            "https://dash.example/\n",
            "//dash.example",
            "",
        ] {
            assert_eq!(link(refused).https_url(), None, "{refused:?}");
        }
        assert_eq!(TrafficLink::default().https_url(), None);
    }

    #[test]
    fn periods_round_trip_through_their_query_keys() {
        for period in Period::ALL {
            assert_eq!(Period::parse(period.key()), Some(period));
        }
        assert_eq!(Period::parse("90d"), None);
        assert_eq!(Period::default(), Period::Last7Days);
    }
}
