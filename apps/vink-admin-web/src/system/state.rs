//! Pure projections for the Staff system pages. No DOM, no HTTP: the App decides every value
//! shown here.

use time::{Date, OffsetDateTime, UtcOffset};

use crate::api::{EvaluatorReadiness, PersonRef, SystemAuditEvent, encode_query_component};
use crate::automation::{parse_policy, policy_label};

/// Rows per Nhật ký page (the App accepts 1–100, default 50).
pub const AUDIT_PAGE_SIZE: u8 = 25;

pub const ACTIONS: &[(&str, &str)] = &[
    ("automation_paused", "Dừng tự động duyệt"),
    ("automation_resumed", "Bật lại tự động duyệt"),
    ("work_policy_changed", "Đổi chế độ duyệt tác phẩm"),
    ("work_approved", "Duyệt tác phẩm"),
    ("work_rejected", "Từ chối tác phẩm"),
    ("work_escalated", "Chuyển cấp ca tác phẩm"),
    ("unpublish", "Rút bản công khai"),
    ("correction", "Sửa sai chủ động"),
    ("appeal_filed", "Gửi phản đối"),
    ("appeal_closed", "Đóng phản đối"),
    ("appeal_upheld", "Giữ quyết định sau phản đối"),
    ("appeal_reversed", "Đảo quyết định sau phản đối"),
    ("comment_approved", "Duyệt nhận xét"),
    ("comment_rejected", "Từ chối nhận xét"),
    ("comment_removed", "Gỡ nhận xét"),
    ("hide", "Ẩn nhận xét"),
    ("restore", "Khôi phục nhận xét"),
    ("report_escalated", "Chuyển báo cáo lên Admin"),
    ("report_dismissed", "Bỏ qua báo cáo"),
    ("report_actioned", "Đã xử lý báo cáo"),
    (
        "report_content_changed",
        "Đóng báo cáo do nội dung đã thay đổi",
    ),
    ("moderator_appointed", "Bổ nhiệm Moderator"),
    ("moderator_renewed", "Gia hạn Moderator"),
    ("moderator_revoked", "Thu hồi Moderator"),
    ("grant_created", "Cấp quyền kiểm duyệt"),
    ("grant_revoked", "Thu hồi quyền kiểm duyệt"),
    ("group_created", "Tạo nhóm kiểm duyệt"),
    ("group_member_added", "Thêm thành viên nhóm"),
    ("group_member_removed", "Bớt thành viên nhóm"),
    ("seat_added", "Cấp ghế Admin"),
    ("seat_removed", "Thu hồi ghế Admin"),
];

pub const TARGETS: &[(&str, &str)] = &[
    ("automation", "Tự động duyệt"),
    ("work_revision", "Phiên bản tác phẩm"),
    ("appeal", "Phản đối"),
    ("comment", "Nhận xét"),
    ("report", "Báo cáo"),
    ("grant", "Quyền kiểm duyệt"),
    ("group", "Nhóm kiểm duyệt"),
    ("seat", "Ghế Admin"),
];

/// A label for a value the App sent; an unknown value (a newer App) shows as it is.
fn label(table: &[(&str, &'static str)], raw: &str) -> String {
    table
        .iter()
        .find(|(key, _)| *key == raw)
        .map_or_else(|| raw.to_owned(), |(_, label)| (*label).to_owned())
}

pub fn action_label(raw: &str) -> String {
    label(ACTIONS, raw)
}

pub fn target_label(raw: &str) -> String {
    label(TARGETS, raw)
}

pub fn result_label(raw: &str) -> String {
    match parse_policy(raw) {
        Some(policy) => format!("Chế độ {}", policy_label(policy)),
        None => match raw {
            "paused" => "Đã dừng".into(),
            "enabled" => "Đã bật".into(),
            "approved" => "Được duyệt".into(),
            "rejected" => "Bị từ chối".into(),
            "upheld" => "Giữ nguyên".into(),
            "reversed" => "Đảo ngược".into(),
            "dismissed" => "Bỏ qua".into(),
            "actioned" => "Đã xử lý".into(),
            "content_changed" => "Nội dung đã thay đổi".into(),
            "escalated" => "Chuyển lên".into(),
            "needs_admin" => "Chuyển Admin".into(),
            "open" => "Đang mở".into(),
            "closed" => "Đã đóng".into(),
            other => other.to_owned(),
        },
    }
}

/// Tone of a result chip; the words carry the meaning.
pub fn result_tone(raw: &str) -> &'static str {
    match raw {
        "approved" | "reversed" | "enabled" | "actioned" => "ok",
        "rejected" => "danger",
        "paused" | "escalated" | "needs_admin" => "warn",
        _ => "neutral",
    }
}

/// The role the source row recorded for the actor.
pub fn actor_role_label(raw: &str) -> &str {
    match raw {
        "admin" => "Admin",
        "moderator" => "Moderator",
        "author" => "Tác giả",
        other => other,
    }
}

/// Where the target of a row opens in Vink Admin, if it can. A work revision opens the page of
/// its work, which the row names as the related item.
pub fn target_href(event: &SystemAuditEvent) -> Option<String> {
    let encoded = |id: &Option<String>| id.as_deref().map(encode_query_component);
    match event.target_type.as_str() {
        "appeal" => encoded(&event.target_id).map(|id| format!("/moderation/appeals/{id}")),
        "comment" => encoded(&event.target_id).map(|id| format!("/moderation/comments/{id}")),
        "work_revision" => encoded(&event.related_id).map(|id| format!("/moderation/works/{id}")),
        _ => None,
    }
}

/// The evaluator as one word an Admin can act on: the App saying it has none is “Không có”,
/// an App that did not say is “Chưa đọc được”.
pub fn evaluator_fact(readiness: Option<EvaluatorReadiness>) -> &'static str {
    match readiness {
        Some(EvaluatorReadiness::NotConfigured) => "Không có",
        Some(EvaluatorReadiness::Mock536) => "Kịch bản mẫu, không phải AI thật",
        Some(EvaluatorReadiness::OpenAiUnqualified) => "OpenAI, chưa qua bộ đánh giá tiếng Việt",
        Some(EvaluatorReadiness::Qualified182) => "Đã đủ điều kiện",
        None => UNREAD,
    }
}

/// A value the App did not give. Never “Không có” and never 0.
pub const UNREAD: &str = "Chưa đọc được";

/// A stretch of days that ends today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecentDays {
    Today,
    Week,
    Month,
}

impl RecentDays {
    pub const ALL: [Self; 3] = [Self::Today, Self::Week, Self::Month];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Today => "today",
            Self::Week => "week",
            Self::Month => "month",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Today => "Hôm nay",
            Self::Week => "7 ngày qua",
            Self::Month => "30 ngày qua",
        }
    }

    /// The first day; today is one of the days counted.
    fn first(self, today: Date) -> Date {
        let before = match self {
            Self::Today => 0,
            Self::Week => 6,
            Self::Month => 29,
        };
        today.saturating_sub(time::Duration::days(before))
    }
}

/// The days the audit is asked for, on the viewer's calendar. Both ends are included.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DayFilter {
    #[default]
    Any,
    Recent(RecentDays),
    Between {
        from: Option<Date>,
        until: Option<Date>,
    },
}

impl DayFilter {
    pub fn bounds(self, today: Date) -> (Option<Date>, Option<Date>) {
        match self {
            Self::Any => (None, None),
            Self::Recent(days) => (Some(days.first(today)), Some(today)),
            Self::Between { from, until } => (from, until),
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Any
            | Self::Between {
                from: None,
                until: None,
            } => "Mọi ngày".into(),
            Self::Recent(days) => days.label().into(),
            Self::Between {
                from: Some(from),
                until: Some(until),
            } if from == until => typed_day(from),
            Self::Between {
                from: Some(from),
                until: Some(until),
            } => format!("{} – {}", typed_day(from), typed_day(until)),
            Self::Between {
                from: Some(from), ..
            } => format!("Từ {}", typed_day(from)),
            Self::Between {
                until: Some(until), ..
            } => format!("Đến {}", typed_day(until)),
        }
    }

    /// The two day fields as typed. An empty field leaves that end open.
    pub fn parse(from: &str, until: &str) -> Result<Self, DayErrors> {
        let mut errors = DayErrors::default();
        let from = parse_day(from.trim(), &mut errors.from);
        let until = parse_day(until.trim(), &mut errors.until);
        if let (Some(from), Some(until)) = (from, until)
            && until < from
        {
            errors.until = Some("Ngày kết thúc phải từ ngày bắt đầu trở đi.");
        }
        if errors != DayErrors::default() {
            return Err(errors);
        }
        Ok(match (from, until) {
            (None, None) => Self::Any,
            (from, until) => Self::Between { from, until },
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DayErrors {
    pub from: Option<&'static str>,
    pub until: Option<&'static str>,
}

/// The day as the list, the filter and its fields write it: `26/12/2026`.
pub fn typed_day(day: Date) -> String {
    format!(
        "{:02}/{:02}/{:04}",
        day.day(),
        u8::from(day.month()),
        day.year()
    )
}

fn parse_day(raw: &str, error: &mut Option<&'static str>) -> Option<Date> {
    if raw.is_empty() {
        return None;
    }
    let day = read_day(raw);
    if day.is_none() {
        *error = Some("Viết theo dạng 26/12/2026.");
    }
    day
}

/// `26/12/2026`, where the day and the month may have one digit. The year always has four, so a
/// year still being typed is not a day yet.
fn read_day(raw: &str) -> Option<Date> {
    let number = |part: &str, digits: std::ops::RangeInclusive<usize>| -> Option<u16> {
        (digits.contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse().ok())
            .flatten()
    };
    let mut parts = raw.split('/');
    let day = number(parts.next()?, 1..=2)?;
    let month = number(parts.next()?, 1..=2)?;
    let year = number(parts.next()?, 4..=4)?;
    if parts.next().is_some() {
        return None;
    }
    if !(1970..=9998).contains(&year) {
        return None;
    }
    let month = time::Month::try_from(u8::try_from(month).ok()?).ok()?;
    Date::from_calendar_date(i32::from(year), month, u8::try_from(day).ok()?).ok()
}

/// What the filter fields show. Every value here can be sent, except a name still being typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditFilter {
    /// The person chosen from the list; only their ID is sent.
    pub actor: Option<PersonRef>,
    /// Typed into the picker and not chosen yet.
    pub actor_text: String,
    pub action_kind: Option<String>,
    pub target_type: Option<String>,
    pub days: DayFilter,
}

/// The query the App receives (without cursor).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditQuery {
    pairs: Vec<(&'static str, String)>,
}

impl AuditQuery {
    pub fn is_filtered(&self) -> bool {
        !self.pairs.is_empty()
    }

    /// `?…&limit=…[&cursor=…]`. Every page of one query carries the same filter, because the
    /// App binds its cursor to the filter.
    pub fn path_query(&self, cursor: Option<&str>) -> String {
        let mut parts: Vec<String> = self
            .pairs
            .iter()
            .map(|(key, value)| format!("{key}={}", encode_query_component(value)))
            .collect();
        parts.push(format!("limit={AUDIT_PAGE_SIZE}"));
        if let Some(cursor) = cursor {
            parts.push(format!("cursor={}", encode_query_component(cursor)));
        }
        format!("?{}", parts.join("&"))
    }
}

impl AuditFilter {
    /// `start` gives the instant at which a day begins for the viewer.
    pub fn query(&self, today: Date, start: impl Fn(Date) -> OffsetDateTime) -> AuditQuery {
        let known = |table: &[(&str, &str)], value: &Option<String>| {
            value
                .clone()
                .filter(|value| table.iter().any(|(key, _)| key == value))
        };
        // Whole seconds in UTC; no zone starts a day between two seconds.
        let instant = |day| {
            let at = start(day).to_offset(UtcOffset::UTC);
            Some(format!(
                "{}T{:02}:{:02}:{:02}Z",
                at.date(),
                at.hour(),
                at.minute(),
                at.second()
            ))
        };
        let (from, until) = self.days.bounds(today);
        let pairs = [
            ("actor", self.actor.as_ref().map(|p| p.principal_id.clone())),
            ("action_kind", known(ACTIONS, &self.action_kind)),
            ("target_type", known(TARGETS, &self.target_type)),
            ("from", from.and_then(instant)),
            // The App's `until` is exclusive; the filter includes its last day.
            ("until", until.and_then(Date::next_day).and_then(instant)),
        ];
        AuditQuery {
            pairs: pairs
                .into_iter()
                .filter_map(|(key, value)| Some((key, value?)))
                .collect(),
        }
    }
}

pub(super) fn is_uuid(raw: &str) -> bool {
    raw.len() == 36
        && raw.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// One loaded row. Audit events carry no identifier, so each row is keyed by its place in the
/// list (the cursor guarantees pages never overlap).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRow {
    pub key: String,
    pub event: SystemAuditEvent,
}

/// Staff returns a sorted cursor page but no unique event ID. Two real events can share
/// every projected field. Deduplicate replies by read ticket, never by timestamp or content.
pub fn audit_rows(offset: usize, events: Vec<SystemAuditEvent>) -> Vec<AuditRow> {
    events
        .into_iter()
        .enumerate()
        .map(|(i, event)| AuditRow {
            key: format!("audit-{}", offset + i),
            event,
        })
        .collect()
}

/// The loaded rows of one day, under the name of that day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditDay {
    pub heading: String,
    pub rows: Vec<AuditRow>,
}

impl AuditDay {
    /// Stays the same while later pages add rows to this day.
    pub fn key(&self) -> String {
        let first = self.rows.first().map_or("", |row| row.key.as_str());
        format!("{first}-{}", self.heading)
    }
}

/// Groups neighbours only, so the App's order never changes.
pub fn audit_days(rows: &[AuditRow], heading: impl Fn(&str) -> String) -> Vec<AuditDay> {
    let mut days: Vec<AuditDay> = Vec::new();
    for row in rows {
        let heading = heading(&row.event.occurred_at);
        match days.last_mut() {
            Some(day) if day.heading == heading => day.rows.push(row.clone()),
            _ => days.push(AuditDay {
                heading,
                rows: vec![row.clone()],
            }),
        }
    }
    days
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(raw: &str) -> Date {
        read_day(raw).unwrap()
    }

    /// Midnight in Vietnam.
    fn start(day: Date) -> OffsetDateTime {
        day.midnight()
            .assume_offset(UtcOffset::from_hms(7, 0, 0).unwrap())
            .to_offset(UtcOffset::UTC)
    }

    #[test]
    fn audit_filter_builds_the_app_query_with_inclusive_viewer_days() {
        let today = day("30/12/2026");
        let filter = AuditFilter {
            actor: Some(PersonRef {
                principal_id: "44444444-4444-4444-8444-44444444444a".into(),
                display_name: "Bùi Đăng Khoa".into(),
                handle: Some("khoa".into()),
                avatar: None,
                // An account deleted after it was chosen still filters by its ID.
                standing: "deleted".into(),
            }),
            actor_text: "Bùi".into(),
            action_kind: Some("work_policy_changed".into()),
            target_type: Some("automation".into()),
            days: DayFilter::parse("30/11/2026", " 31/12/2026 ").unwrap(),
        };
        assert_eq!(
            filter.query(today, start).path_query(Some("ab")),
            "?actor=44444444-4444-4444-8444-44444444444a&action_kind=work_policy_changed\
             &target_type=automation&from=2026-11-29T17%3A00%3A00Z\
             &until=2026-12-31T17%3A00%3A00Z&limit=25&cursor=ab"
        );
        // A name nobody was chosen for, and an unknown action or target, are never sent.
        let nothing = AuditFilter {
            actor_text: "Quản trị viên".into(),
            action_kind: Some("drop table".into()),
            target_type: Some("x".into()),
            ..AuditFilter::default()
        };
        assert!(!nothing.query(today, start).is_filtered());
        assert_eq!(nothing.query(today, start).path_query(None), "?limit=25");
    }

    #[test]
    fn recent_days_count_today_and_follow_the_calendar() {
        let today = day("01/03/2028");
        for (recent, first) in [
            (RecentDays::Today, "01/03/2028"),
            (RecentDays::Week, "24/02/2028"),
            (RecentDays::Month, "01/02/2028"),
        ] {
            assert_eq!(
                DayFilter::Recent(recent).bounds(today),
                (Some(day(first)), Some(today))
            );
        }
        let query = AuditFilter {
            days: DayFilter::Recent(RecentDays::Today),
            ..AuditFilter::default()
        }
        .query(today, start)
        .path_query(None);
        assert_eq!(
            query,
            "?from=2028-02-29T17%3A00%3A00Z&until=2028-03-01T17%3A00%3A00Z&limit=25"
        );
    }

    #[test]
    fn typed_days_are_refused_in_place_and_open_ends_are_named() {
        let errors = DayFilter::parse("29/02/2027", "01/13/2026").unwrap_err();
        assert!(errors.from.is_some() && errors.until.is_some());
        let reversed = DayFilter::parse("04/12/2026", "03/12/2026").unwrap_err();
        assert!(reversed.from.is_none() && reversed.until.is_some());
        for wrong in [
            "2026-12-26",
            "26/12/20",
            "26/12/2026/1",
            "26/+2/2026",
            "/12/2026",
        ] {
            assert!(DayFilter::parse(wrong, "").is_err(), "{wrong}");
        }
        assert_eq!(
            DayFilter::parse("3/2/2026", ""),
            DayFilter::parse("03/02/2026", "")
        );
        assert_eq!(DayFilter::parse(" ", ""), Ok(DayFilter::Any));
        for (from, until, label) in [
            ("", "", "Mọi ngày"),
            ("20/12/2026", "", "Từ 20/12/2026"),
            ("", "26/12/2026", "Đến 26/12/2026"),
            ("26/12/2026", "26/12/2026", "26/12/2026"),
            ("20/12/2026", "26/12/2026", "20/12/2026 – 26/12/2026"),
        ] {
            assert_eq!(DayFilter::parse(from, until).unwrap().label(), label);
        }
        assert_eq!(typed_day(day("03/02/2026")), "03/02/2026");
    }

    #[test]
    fn rows_group_by_day_and_a_later_page_extends_the_last_day() {
        let event = |at: &str| SystemAuditEvent {
            occurred_at: at.into(),
            actor_id: None,
            action_kind: "seat_added".into(),
            target_type: "seat".into(),
            target_id: None,
            related_id: None,
            result: None,
            actor: None,
            actor_role: None,
            target_person: None,
        };
        let heading = |at: &str| at[..10].to_owned();
        let mut rows = audit_rows(
            0,
            vec![event("2026-12-30T08:00:00Z"), event("2026-12-29T09:00:00Z")],
        );
        let before = audit_days(&rows, heading);
        rows.extend(audit_rows(2, vec![event("2026-12-29T08:00:00Z")]));
        let after = audit_days(&rows, heading);
        assert_eq!((before.len(), after.len()), (2, 2));
        assert_eq!(before[1].key(), after[1].key());
        assert_eq!(after[1].rows.len(), 2);
        assert!(audit_days(&[], heading).is_empty());
    }

    #[test]
    fn labels_keep_unknown_and_missing_values_readable() {
        assert_eq!(action_label("automation_paused"), "Dừng tự động duyệt");
        assert_eq!(action_label("future_kind"), "future_kind");
        assert_eq!(target_label("work_revision"), "Phiên bản tác phẩm");
        assert_eq!(result_label("human"), "Chế độ Thủ công");
        assert_eq!(result_label("weird"), "weird");
        assert_eq!(actor_role_label("author"), "Tác giả");
        assert_eq!(
            evaluator_fact(Some(EvaluatorReadiness::NotConfigured)),
            "Không có"
        );
        assert_eq!(evaluator_fact(None), "Chưa đọc được");
        let rows = audit_rows(
            25,
            vec![SystemAuditEvent {
                occurred_at: "2020-01-01T00:00:00Z".into(),
                actor_id: None,
                action_kind: "appeal_filed".into(),
                target_type: "appeal".into(),
                target_id: Some("a/b".into()),
                related_id: None,
                result: None,
                actor: None,
                actor_role: None,
                target_person: None,
            }],
        );
        assert_eq!(rows[0].key, "audit-25");
        assert_eq!(
            target_href(&rows[0].event).as_deref(),
            Some("/moderation/appeals/a%2Fb")
        );
        let revision = SystemAuditEvent {
            target_type: "work_revision".into(),
            related_id: Some("w1".into()),
            ..rows[0].event.clone()
        };
        assert_eq!(
            target_href(&revision).as_deref(),
            Some("/moderation/works/w1")
        );
    }

    #[test]
    fn audit_keeps_tied_events_but_never_appends_a_page_twice() {
        use crate::queue::{QueuePageData, QueueTabState, ReadOutcome};

        let page = |offset, cursor: Option<&str>| QueuePageData {
            items: audit_rows(
                offset,
                vec![SystemAuditEvent {
                    occurred_at: "2026-12-08T08:44:00Z".into(),
                    actor_id: None,
                    action_kind: "seat_added".into(),
                    target_type: "seat".into(),
                    target_id: None,
                    related_id: None,
                    result: None,
                    actor: None,
                    actor_role: None,
                    target_person: None,
                }],
            ),
            next_cursor: cursor.map(str::to_owned),
            authority_key: None,
            pending_total: None,
        };
        let mut list = QueueTabState::<AuditRow>::default();
        let first = list.begin_refresh();
        list.complete_page(&first, Ok(page(0, Some("page2"))), |r| &r.key);
        let next = list.begin_more().unwrap();
        assert!(list.begin_more().is_none());
        list.complete_page(&next, Err(crate::api::Failure::Network), |r| &r.key);
        let retry = list.retry().unwrap();
        assert_eq!(retry.cursor.as_deref(), Some("page2"));
        list.complete_page(&retry, Ok(page(1, Some("page3"))), |r| &r.key);
        assert_eq!(
            list.complete_page(&retry, Ok(page(2, None)), |r| &r.key),
            ReadOutcome::Stale
        );
        assert_eq!(list.items.len(), 2);
        assert_ne!(list.items[0].key, list.items[1].key);
        let pending = list.begin_more().unwrap();
        let changed_filter = list.begin_refresh();
        assert_eq!(changed_filter.cursor, None);
        assert_eq!(
            list.complete_page(&pending, Ok(page(2, None)), |r| &r.key),
            ReadOutcome::Stale
        );
        assert!(list.items.is_empty());
    }

    #[test]
    fn every_app_action_and_target_has_a_label() {
        // Mirrors ACTIONS/TARGETS in services/vink-app/src/domain/moderation/system_audit.rs.
        let source =
            include_str!("../../../../services/vink-app/src/domain/moderation/system_audit.rs");
        for (key, _) in ACTIONS.iter().chain(TARGETS) {
            assert!(source.contains(&format!("\"{key}\"")), "{key}");
        }
        assert_eq!(ACTIONS.len(), 31);
        assert_eq!(TARGETS.len(), 8);
        assert_eq!(
            action_label("report_content_changed"),
            "Đóng báo cáo do nội dung đã thay đổi"
        );
        assert_eq!(result_label("content_changed"), "Nội dung đã thay đổi");
    }
}
