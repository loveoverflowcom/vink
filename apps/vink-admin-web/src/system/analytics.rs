//! Thống kê (`/he-thong/thong-ke`, #1030): what the page says for each number, and which answer
//! it may show. Pure, so the rules are tested without a browser.
//!
//! - A number is written only when its state shows one; every other state is a sentence, never 0.
//! - Days are Vietnam calendar days and instants are shown in Vietnam time (UTC+7, no daylight
//!   saving), whatever the device's zone, because the App cuts periods in `Asia/Ho_Chi_Minh`.
//! - [`Reader`] owns the selected period, the overview shown for it and the newest read ticket.
//!   An answer for another period, an older ticket or another session is dropped.

use time::UtcOffset;
use vink_intl::{absolute, format_vi_count, utc_instant};

use crate::api::Failure;
use crate::api::analytics::{
    Change, Comparison, Count, Day, GroupKind, GroupRow, Overview, Period, Rate, Reason, State,
    Status, Table, TopRow,
};

pub fn period_label(period: Period) -> &'static str {
    match period {
        Period::Last7Days => "7 ngày",
        Period::Last30Days => "30 ngày",
        Period::Today => "Hôm nay · tạm tính",
    }
}

/// The words in place of a number for a state that shows none (metric dictionary labels).
pub fn state_label(state: State) -> &'static str {
    match state {
        State::Observed | State::Partial | State::Stale => "Có số",
        State::NotCollected => "Chưa có dữ liệu",
        State::Suppressed => "Ẩn vì mẫu nhỏ",
        State::Unavailable => "Không đọc được nguồn",
        State::Disabled => "Đang tắt",
        State::NotImplemented => "Chưa có nguồn",
        State::Unknown => "Máy chủ báo trạng thái chưa hỗ trợ",
    }
}

pub fn reason_label(reason: Reason) -> &'static str {
    match reason {
        Reason::SourceTimeout => "Lượt tổng hợp gần nhất chạy quá thời gian cho phép.",
        Reason::SourceLock => "Lượt tổng hợp gần nhất không lấy được khóa kịp.",
        Reason::IdentityUnavailable => "Không đọc được số tài khoản từ Identity.",
        Reason::SourceStorage => "Lượt tổng hợp gần nhất không dùng được cơ sở dữ liệu.",
        Reason::ReadTimeout => "Lần đọc này quá thời gian cho phép.",
        Reason::ReadFailed => "Lần đọc này không dùng được cơ sở dữ liệu.",
        Reason::ReadCapacity => "Các lượt đọc Thống kê đang bận; đọc lại sau ít giây.",
        Reason::Inconsistent => "Dữ liệu tổng hợp mâu thuẫn nên khối này không được công bố.",
        Reason::ServingDisabled => "Máy chủ đang tắt phục vụ số Thống kê.",
        Reason::JobDisabled => "Job tổng hợp đang tắt.",
        Reason::NotComputed => "Lượt tổng hợp gần nhất chưa tính kỳ này.",
        Reason::CollectionDisabled => "Máy chủ đang tắt thu mẫu tìm kiếm.",
        Reason::Unknown => "Máy chủ báo một lý do chưa hỗ trợ.",
    }
}

const VIETNAM: UtcOffset = match UtcOffset::from_hms(7, 0, 0) {
    Ok(offset) => offset,
    Err(_) => panic!("UTC+7 is a valid offset"),
};

/// An RFC 3339 instant as `HH:MM, DD/MM/YYYY` in Vietnam time.
pub fn vietnam_time(instant: &str) -> Option<String> {
    Some(absolute(utc_instant(instant)?.checked_to_offset(VIETNAM)?))
}

/// A Vietnam day `YYYY-MM-DD` as `DD/MM/YYYY`; anything else is shown as received.
pub fn vietnam_day(day: &str) -> String {
    let parts: Vec<&str> = day.split('-').collect();
    match parts.as_slice() {
        [y, m, d]
            if y.len() == 4
                && m.len() == 2
                && d.len() == 2
                && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit())) =>
        {
            format!("{d}/{m}/{y}")
        }
        _ => day.to_owned(),
    }
}

fn instant_or_raw(instant: &str) -> String {
    vietnam_time(instant).unwrap_or_else(|| instant.to_owned())
}

/// `numerator / denominator` as a percentage with one decimal, half away from zero
/// (`-56/721` → `−7,8%`). `None` without a positive denominator.
pub fn percent(numerator: i64, denominator: i64) -> Option<String> {
    if denominator <= 0 {
        return None;
    }
    let scaled = i128::from(numerator) * 1000;
    let den = i128::from(denominator);
    let tenths = (2 * scaled + scaled.signum() * den) / (2 * den);
    let sign = if tenths < 0 { "−" } else { "" };
    let tenths = tenths.unsigned_abs();
    Some(format!("{sign}{},{}%", tenths / 10, tenths % 10))
}

fn signed_percent(numerator: i64, denominator: i64) -> Option<String> {
    let text = percent(numerator, denominator)?;
    Some(if numerator > 0 {
        format!("+{text}")
    } else {
        text
    })
}

/// What one number shows: digits only for a state that carries a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// `text` is the formatted number; `unit` follows it.
    Number {
        value: i64,
        text: String,
        unit: String,
    },
    Label(&'static str),
}

impl Shown {
    pub fn value(&self) -> Option<i64> {
        match self {
            Self::Number { value, .. } => Some(*value),
            Self::Label(_) => None,
        }
    }

    /// The single line a table cell or a screen reader reads.
    pub fn text(&self) -> String {
        match self {
            Self::Number { text, unit, .. } if unit.is_empty() => text.clone(),
            Self::Number { text, unit, .. } => format!("{text} {unit}"),
            Self::Label(label) => (*label).to_owned(),
        }
    }
}

fn label_for(state: State) -> &'static str {
    if state.shows_value() {
        // A state that shows a value but arrived without one.
        "Máy chủ chưa gửi số"
    } else {
        state_label(state)
    }
}

pub fn count_shown(count: &Count, unit: &str) -> Shown {
    match count.shown() {
        Some(value) => Shown::Number {
            value,
            text: format_vi_count(value),
            unit: unit.to_owned(),
        },
        None => Shown::Label(label_for(count.status.state)),
    }
}

/// The words of a rate whose sample is 0, unless its tile names them.
pub const ZERO_SAMPLE: &str = "Mẫu bằng 0, không có tỷ lệ";

/// A rate as a percentage, or `empty` when its sample is 0; its sample goes to [`rate_sample`].
pub fn rate_shown_or(rate: &Rate, empty: &'static str) -> Shown {
    match rate.shown() {
        Some((numerator, denominator)) => match percent(numerator, denominator) {
            Some(text) => Shown::Number {
                value: numerator,
                text,
                unit: String::new(),
            },
            None => Shown::Label(empty),
        },
        None => Shown::Label(label_for(rate.status.state)),
    }
}

/// What the members block counts (#1033; ANL-M-11/12, ANL-OD-02), under its tiles.
pub const MEMBERS_NOTES: [&str; 3] = [
    "Tài khoản mới tính theo ngày đăng ký ở Việt Nam, kể cả tài khoản về sau bị vô hiệu hóa, bị xóa hoặc được bổ nhiệm Staff. Một người có thể vừa đăng ký vừa đóng góp nên không cộng hai số này.",
    "Mỗi ngày, một người được tính một lần nếu có tác phẩm công khai lần đầu hoặc có nhận xét, \
     phản hồi viết trong ngày còn công khai. Lượt đọc, Thấm, lưu bài và thao tác Staff không tính \
     là đóng góp. Ở môi trường thử nghiệm, số liệu gồm cả đóng góp từ dữ liệu mẫu.",
    "Tỷ lệ quay lại sau n ngày tính những người đóng góp ngày D rồi đóng góp tiếp đúng ngày D + n. \
     Ngày quay lại D + n phải thuộc kỳ đã chọn và đã kết thúc. Mỗi người được tính một lần cho \
     mỗi ngày D (người-ngày).",
];

/// The notes under a return rate (#1033): today has no return day that has ended, then the
/// status notes as elsewhere.
pub fn return_notes(period: Period, rate: &Rate) -> Vec<String> {
    let mut notes = Vec::new();
    if period == Period::Today && rate.status.state == State::NotCollected {
        notes.push("Hôm nay chưa kết thúc, nên chưa có ngày quay lại nào để tính.".to_owned());
    }
    notes.extend(status_notes(&rate.status));
    notes
}

/// "5 trên 40 người": the numerator and the sample behind a rate.
pub fn rate_sample(rate: &Rate, unit: &str) -> Option<String> {
    let (numerator, denominator) = rate.shown()?;
    Some(format!(
        "Tử/mẫu: {} trên {} {unit}",
        format_vi_count(numerator),
        format_vi_count(denominator)
    ))
}

/// A Top table without rows to draw (#1032): the state's words, or `empty` when the state shows
/// values and no work has any.
pub fn top_table_shown(table: &Table, empty: &'static str) -> Shown {
    if table.status.state.shows_value() {
        Shown::Label(empty)
    } else {
        Shown::Label(state_label(table.status.state))
    }
}

/// The value cell of a Top row: the number and its unit; for public comments, its two parts.
pub fn top_cell(row: &TopRow, unit: &str) -> String {
    let total = format!("{} {unit}", format_vi_count(row.value));
    match (row.root_comments, row.replies) {
        (Some(roots), Some(replies)) => format!(
            "{total} ({} nhận xét gốc · {} phản hồi)",
            format_vi_count(roots),
            format_vi_count(replies)
        ),
        _ => total,
    }
}

/// The title cell of a Top row; a blank title still names the row.
pub fn top_title(row: &TopRow) -> String {
    let title = row.title.trim();
    if title.is_empty() {
        "Tác phẩm chưa có tên".to_owned()
    } else {
        title.to_owned()
    }
}

/// The notes under a Top table: current at the watermark, whatever the period; a partial table
/// says rows may be missing (it has no covered span), then the status notes as elsewhere.
pub fn top_notes(status: &Status) -> Vec<String> {
    let mut notes =
        vec!["Số hiện tại theo mốc cập nhật, không theo kỳ đã chọn và không so sánh.".to_owned()];
    if status.state == State::Partial {
        notes.push("Có thể thiếu dòng cho tới lượt tính kế tiếp.".to_owned());
        notes.extend(
            status_notes(status)
                .into_iter()
                .filter(|line| !line.starts_with("Thiếu một phần")),
        );
    } else {
        notes.extend(status_notes(status));
    }
    notes
}

/// What the search block counts (#1035; ANL-08, ANL-M-13), under its tiles.
pub const SEARCH_NOTES: [&str; 2] = [
    "Mỗi mẫu là một lần máy chủ trả trang đầu cho tìm tác phẩm có từ khóa; trang sau, bảng tin \
     mặc định, lỗi và tìm trong Bàn viết không tính. Không giữ từ khóa.",
    "Mẫu bị mất không được ngoại suy vào tỷ lệ.",
];

/// The notes of a search number: a gap in the period is samples lost in an unknown number.
pub fn search_notes(status: &Status) -> Vec<String> {
    let notes = status_notes(status);
    if status.state == State::Partial && status.covered_from.is_none() {
        let mut lines = vec![
            "Có khoảng máy chủ dừng trước khi ghi mẫu trong kỳ: thiếu một số mẫu, không rõ bao nhiêu."
                .to_owned(),
        ];
        lines.extend(
            notes
                .into_iter()
                .filter(|line| !line.starts_with("Thiếu một phần")),
        );
        return lines;
    }
    notes
}

/// A group table without rows (#1031): the state's words, or `empty` when the state shows values
/// and no group has any.
pub fn group_table_shown(table: &Table, empty: &'static str) -> Shown {
    if table.status.state.shows_value() {
        Shown::Label(empty)
    } else {
        Shown::Label(state_label(table.status.state))
    }
}

/// The first cell of a group row: the tag's label, or what the row stands for.
pub fn group_label(row: &GroupRow) -> String {
    match row.kind {
        GroupKind::Tag => row
            .label
            .clone()
            .filter(|label| !label.trim().is_empty())
            .unwrap_or_else(|| "Nhóm chưa có tên".to_owned()),
        GroupKind::Unclassified => "Chưa phân loại".to_owned(),
        GroupKind::Hidden => "Các thể loại ẩn vì mẫu nhỏ".to_owned(),
        GroupKind::Unknown => "Nhóm máy chủ chưa hỗ trợ".to_owned(),
    }
}

/// The views cell of a group row: the number and, for main groups, its share of the site's views
/// (`site`, when shown). Partial and stale numbers say so, like the day cells.
pub fn group_cell(row: &GroupRow, site: Option<i64>) -> String {
    let shown = count_shown(&row.views, "lượt xem");
    let share = shown
        .value()
        .zip(site)
        .and_then(|(value, site)| percent(value, site));
    let mut text = shown.text();
    if let Some(share) = share {
        text = format!("{text} · {share}");
    }
    match (shown.value(), row.views.status.state) {
        (Some(_), State::Partial) => format!("{text} · thiếu một phần"),
        (Some(_), State::Stale) => format!("{text} · số cũ"),
        _ => text,
    }
}

/// The coverage of new works (ANL-M-04): how many works the count leaves out because their first
/// publication time is not exact. Nothing when none is left out or the number is not shown.
pub fn coverage_line(excluded: &Count) -> Option<String> {
    let count = excluded.shown().filter(|count| *count > 0)?;
    Some(format!(
        "Không tính {} tác phẩm chưa rõ ngày công khai đầu",
        format_vi_count(count)
    ))
}

/// The comparison line, only for a number that is shown.
pub fn change_line(count: &Count, unit: &str) -> Option<String> {
    count.shown()?;
    let change: &Change = count.change.as_ref()?;
    let line = match change.comparison {
        Comparison::Delta => {
            let absolute = change.absolute?;
            let relative = change
                .relative_numerator
                .zip(change.relative_denominator)
                .and_then(|(n, d)| signed_percent(n, d));
            let amount = format_vi_count(absolute.abs());
            let head = match absolute.signum() {
                1 => format!("Tăng {amount} {unit}"),
                -1 => format!("Giảm {amount} {unit}"),
                _ => "Không đổi".to_owned(),
            };
            match relative {
                Some(relative) => format!("{head} ({relative}) so với kỳ trước"),
                None => format!("{head} so với kỳ trước"),
            }
        }
        Comparison::New => match change.absolute {
            Some(absolute) => format!(
                "Mới phát sinh: +{} {unit}, kỳ trước bằng 0",
                format_vi_count(absolute)
            ),
            None => "Mới phát sinh: kỳ trước bằng 0".to_owned(),
        },
        Comparison::Unchanged => "Không đổi: cả hai kỳ bằng 0".to_owned(),
        Comparison::Provisional => "Tạm tính, không so sánh".to_owned(),
        Comparison::Suppressed => "Không so sánh vì sẽ lộ số bị ẩn".to_owned(),
        Comparison::Unavailable => "Không so sánh: thiếu nguồn của kỳ trước".to_owned(),
        Comparison::CurrentIncomplete => "Không so sánh: kỳ này chưa trọn".to_owned(),
        Comparison::PreviousIncomplete => {
            "Không so sánh: kỳ trước chưa trọn hoặc chưa thu".to_owned()
        }
        Comparison::Unknown => return None,
    };
    Some(line)
}

/// Sample and freshness lines: coverage, watermark and reason, each one sentence.
pub fn status_notes(status: &Status) -> Vec<String> {
    let mut notes = Vec::new();
    match status.state {
        State::Partial => notes.push(
            match (
                status.covered_from.as_deref(),
                status.covered_until.as_deref(),
            ) {
                (Some(from), Some(until)) => format!(
                    "Thiếu một phần: chỉ phủ từ {} đến trước {} (giờ Việt Nam)",
                    instant_or_raw(from),
                    instant_or_raw(until)
                ),
                _ => "Thiếu một phần của kỳ".to_owned(),
            },
        ),
        State::NotCollected => {
            if let Some(from) = status.coverage_from.as_deref() {
                notes.push(format!(
                    "Bắt đầu thu từ {} (giờ Việt Nam)",
                    instant_or_raw(from)
                ));
            }
        }
        _ => {}
    }
    if let Some(as_of) = status.as_of.as_deref() {
        let at = instant_or_raw(as_of);
        notes.push(if status.state == State::Stale {
            format!("Số cũ, cập nhật lúc {at} (giờ Việt Nam)")
        } else {
            format!("Cập nhật lúc {at} (giờ Việt Nam)")
        });
    } else if status.state == State::Stale {
        notes.push("Số cũ".to_owned());
    }
    if let Some(reason) = status.reason {
        notes.push(reason_label(reason).to_owned());
    }
    notes
}

/// The period line: its days, the period compared with, and the time zone.
pub fn period_line(overview: &Overview) -> String {
    let first = vietnam_day(&overview.first_day);
    let last = vietnam_day(&overview.last_day);
    match overview.period {
        Period::Today => format!(
            "Hôm nay {first}, tạm tính tới mốc cập nhật của từng nguồn; không so sánh. Ngày giờ theo giờ Việt Nam."
        ),
        period => {
            let compared = match (
                overview.previous_first_day.as_deref(),
                overview.previous_last_day.as_deref(),
            ) {
                (Some(from), Some(to)) => {
                    format!(" So với {} – {}.", vietnam_day(from), vietnam_day(to))
                }
                _ => " Không có kỳ so sánh.".to_owned(),
            };
            format!(
                "{}: {first} – {last}.{compared} Ngày giờ theo giờ Việt Nam.",
                period_label(period)
            )
        }
    }
}

/// When no day of the series has a number and they all say the same thing, one sentence
/// replaces the table.
pub fn days_summary(days: &[Day]) -> Option<String> {
    let first = days.first()?;
    if days.iter().any(|day| day.views.shown().is_some()) {
        return None;
    }
    let label = label_for(first.views.status.state);
    if days
        .iter()
        .any(|day| label_for(day.views.status.state) != label)
    {
        return None;
    }
    Some(if days.len() == 1 {
        format!("{label} ({})", vietnam_day(&first.day))
    } else {
        format!("{label} ở cả {} ngày", days.len())
    })
}

/// A day cell: the number, marked when the day is partial or stale.
pub fn day_cell(day: &Day) -> String {
    let shown = count_shown(&day.views, "");
    match (shown.value(), day.views.status.state) {
        (Some(_), State::Partial) => format!("{} · thiếu một phần", shown.text()),
        (Some(_), State::Stale) => format!("{} · số cũ", shown.text()),
        _ => shown.text(),
    }
}

/// A read in flight: which reader, period and session it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ticket {
    serial: u64,
    pub period: Period,
    scope: String,
}

/// What a settled read asks of the page.
#[derive(Debug, PartialEq, Eq)]
pub enum Settle {
    /// Older ticket, another period or another session: nothing changed.
    Stale,
    Shown,
    Failed,
    /// The session may have ended; the shell must read it again (and the numbers go with it).
    EndsSession(Failure),
}

/// The selected period, the overview shown for it and the newest read.
#[derive(Clone, Debug, Default)]
pub struct Reader {
    serial: u64,
    period: Period,
    shown: Option<Overview>,
    reading: bool,
    failure: Option<Failure>,
}

impl Reader {
    pub fn period(&self) -> Period {
        self.period
    }

    pub fn shown(&self) -> Option<&Overview> {
        self.shown.as_ref()
    }

    pub fn reading(&self) -> bool {
        self.reading
    }

    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    /// Choosing another period removes the numbers of the old one at once.
    pub fn select(&mut self, period: Period) -> bool {
        if period == self.period {
            return false;
        }
        self.period = period;
        self.shown = None;
        self.failure = None;
        true
    }

    /// Starts a read of the selected period; every earlier ticket stops committing.
    pub fn begin(&mut self, scope: String) -> Ticket {
        self.serial += 1;
        self.reading = true;
        Ticket {
            serial: self.serial,
            period: self.period,
            scope,
        }
    }

    /// Whether `ticket` is still the newest read of the selected period in session `scope`.
    pub fn accepts(&self, ticket: &Ticket, scope: Option<&str>) -> bool {
        ticket.serial == self.serial
            && ticket.period == self.period
            && scope == Some(ticket.scope.as_str())
    }

    pub fn settle(
        &mut self,
        ticket: &Ticket,
        scope: Option<&str>,
        reply: Result<Overview, Failure>,
    ) -> Settle {
        if !self.accepts(ticket, scope) {
            return Settle::Stale;
        }
        self.reading = false;
        match reply {
            Ok(overview) if overview.period == ticket.period => {
                self.shown = Some(overview);
                self.failure = None;
                Settle::Shown
            }
            // The App answered another period than asked: never show it under this one.
            Ok(_) => {
                self.failure = Some(Failure::Unexpected { status: 200 });
                Settle::Failed
            }
            Err(failure) if failure.ends_session() => {
                self.shown = None;
                self.failure = None;
                Settle::EndsSession(failure)
            }
            Err(failure) => {
                self.failure = Some(failure);
                Settle::Failed
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::analytics::tests::overview;

    fn rate_shown(rate: &Rate) -> Shown {
        rate_shown_or(rate, ZERO_SAMPLE)
    }

    #[test]
    fn instants_are_vietnam_time_whatever_the_device_zone() {
        assert_eq!(
            vietnam_time("2026-12-10T04:56:00Z").as_deref(),
            Some("11:56, 10/12/2026")
        );
        // 17:30 UTC is already the next Vietnam day.
        assert_eq!(
            vietnam_time("2026-12-31T17:30:00Z").as_deref(),
            Some("00:30, 01/01/2027")
        );
        assert_eq!(
            vietnam_time("2026-12-10T04:56:00.123456+00:00").as_deref(),
            Some("11:56, 10/12/2026")
        );
        assert_eq!(vietnam_time("hôm qua"), None);
        assert_eq!(vietnam_day("2026-12-03"), "03/12/2026");
        assert_eq!(vietnam_day("12/2026"), "12/2026");
    }

    #[test]
    fn percentages_keep_one_decimal_and_round_half_away_from_zero() {
        assert_eq!(percent(-56, 721).as_deref(), Some("−7,8%"));
        assert_eq!(percent(1, 8).as_deref(), Some("12,5%"));
        assert_eq!(percent(1, 2000).as_deref(), Some("0,1%")); // 0,05 → 0,1
        assert_eq!(percent(-1, 2000).as_deref(), Some("−0,1%"));
        assert_eq!(percent(0, 7).as_deref(), Some("0,0%"));
        assert_eq!(percent(3, 3).as_deref(), Some("100,0%"));
        assert_eq!(percent(1, 0), None);
        assert_eq!(percent(1, -4), None);
        assert_eq!(
            percent(i64::MAX, 1).as_deref(),
            Some("922337203685477580700,0%")
        );
    }

    fn count(state: State, value: Option<i64>, change: Option<Change>) -> Count {
        serde_json::from_value(serde_json::json!({
            "status": { "state": state.key() },
            "value": value,
            "change": change.map(|c| serde_json::json!({
                "comparison": match c.comparison {
                    Comparison::Delta => "delta",
                    Comparison::New => "new",
                    Comparison::Unchanged => "unchanged",
                    Comparison::Provisional => "provisional",
                    Comparison::Suppressed => "suppressed",
                    Comparison::Unavailable => "unavailable",
                    Comparison::CurrentIncomplete => "current_incomplete",
                    Comparison::PreviousIncomplete => "previous_incomplete",
                    Comparison::Unknown => "later",
                },
                "absolute": c.absolute,
                "relative_numerator": c.relative_numerator,
                "relative_denominator": c.relative_denominator,
            })),
        }))
        .unwrap()
    }

    /// ANL-INV-02 on the page: digits only for observed, partial and stale; 0 stays a number.
    #[test]
    fn every_state_without_a_value_is_words_and_a_real_zero_is_a_number() {
        for state in [
            State::NotCollected,
            State::Suppressed,
            State::Unavailable,
            State::Disabled,
            State::NotImplemented,
            State::Unknown,
        ] {
            let shown = count_shown(&count(state, Some(0), None), "lượt xem");
            assert_eq!(shown.value(), None, "{state:?}");
            assert!(
                !shown.text().chars().any(|c| c.is_ascii_digit()),
                "{state:?}: {shown:?}"
            );
        }
        for state in [State::Observed, State::Partial, State::Stale] {
            let shown = count_shown(&count(state, Some(0), None), "lượt xem");
            assert_eq!(shown.text(), "0 lượt xem", "{state:?}");
        }
        assert_eq!(
            count_shown(&count(State::Observed, Some(12345), None), "lượt xem").text(),
            "12.345 lượt xem"
        );
        assert_eq!(
            count_shown(&count(State::Observed, None, None), "lượt xem"),
            Shown::Label("Máy chủ chưa gửi số")
        );
        assert_eq!(
            count_shown(&count(State::Suppressed, None, None), "x"),
            Shown::Label("Ẩn vì mẫu nhỏ")
        );
        assert_eq!(
            count_shown(&count(State::NotImplemented, None, None), "x"),
            Shown::Label("Chưa có nguồn")
        );
        assert_eq!(
            count_shown(&count(State::NotCollected, None, None), "x"),
            Shown::Label("Chưa có dữ liệu")
        );
        assert_eq!(
            count_shown(&count(State::Unavailable, None, None), "x"),
            Shown::Label("Không đọc được nguồn")
        );
        assert_eq!(
            count_shown(&count(State::Disabled, None, None), "x"),
            Shown::Label("Đang tắt")
        );
    }

    #[test]
    fn comparisons_read_as_words_and_only_beside_a_number() {
        let delta = |absolute, n, d| Change {
            comparison: Comparison::Delta,
            absolute: Some(absolute),
            relative_numerator: Some(n),
            relative_denominator: Some(d),
        };
        let line = |c: Change| change_line(&count(State::Observed, Some(5), Some(c)), "lượt xem");
        assert_eq!(
            line(delta(-56, -56, 721)).as_deref(),
            Some("Giảm 56 lượt xem (−7,8%) so với kỳ trước")
        );
        assert_eq!(
            line(delta(1200, 1200, 800)).as_deref(),
            Some("Tăng 1.200 lượt xem (+150,0%) so với kỳ trước")
        );
        assert_eq!(
            line(delta(0, 0, 40)).as_deref(),
            Some("Không đổi (0,0%) so với kỳ trước")
        );
        let plain = |comparison, absolute| Change {
            comparison,
            absolute,
            ..Change::default()
        };
        assert_eq!(
            line(plain(Comparison::New, Some(9))).as_deref(),
            Some("Mới phát sinh: +9 lượt xem, kỳ trước bằng 0")
        );
        assert_eq!(
            line(plain(Comparison::Unchanged, None)).as_deref(),
            Some("Không đổi: cả hai kỳ bằng 0")
        );
        assert_eq!(
            line(plain(Comparison::Provisional, None)).as_deref(),
            Some("Tạm tính, không so sánh")
        );
        assert_eq!(
            line(plain(Comparison::Suppressed, None)).as_deref(),
            Some("Không so sánh vì sẽ lộ số bị ẩn")
        );
        assert_eq!(line(plain(Comparison::Unknown, None)), None);
        // A hidden number has no comparison line, whatever the wire says.
        assert_eq!(
            change_line(
                &count(State::Suppressed, None, Some(delta(-56, -56, 721))),
                "lượt xem"
            ),
            None
        );
    }

    #[test]
    fn notes_name_coverage_freshness_and_reason() {
        let status = |json: serde_json::Value| -> Status { serde_json::from_value(json).unwrap() };
        assert_eq!(
            status_notes(&status(serde_json::json!({
                "state": "partial",
                "as_of": "2026-12-10T04:56:00Z",
                "covered_from": "2026-12-05T08:17:00Z",
                "covered_until": "2026-12-09T17:00:00Z",
            }))),
            [
                "Thiếu một phần: chỉ phủ từ 15:17, 05/12/2026 đến trước 00:00, 10/12/2026 (giờ Việt Nam)",
                "Cập nhật lúc 11:56, 10/12/2026 (giờ Việt Nam)",
            ]
        );
        assert_eq!(
            status_notes(&status(serde_json::json!({
                "state": "stale",
                "as_of": "2026-12-10T04:56:00Z",
                "reason": "source_lock",
            }))),
            [
                "Số cũ, cập nhật lúc 11:56, 10/12/2026 (giờ Việt Nam)",
                "Lượt tổng hợp gần nhất không lấy được khóa kịp.",
            ]
        );
        assert_eq!(
            status_notes(&status(serde_json::json!({
                "state": "not_collected",
                "coverage_from": "2026-12-11T01:00:00Z",
            }))),
            ["Bắt đầu thu từ 08:00, 11/12/2026 (giờ Việt Nam)"]
        );
        assert_eq!(
            status_notes(&status(serde_json::json!({
                "state": "disabled", "reason": "serving_disabled",
            }))),
            ["Máy chủ đang tắt phục vụ số Thống kê."]
        );
        assert_eq!(
            status_notes(&status(serde_json::json!({
                "state": "disabled", "reason": "job_disabled",
            }))),
            ["Job tổng hợp đang tắt."]
        );
        assert!(
            status_notes(&status(serde_json::json!({ "state": "not_implemented" }))).is_empty()
        );
    }

    #[test]
    fn the_fixture_reads_as_the_layout_spec_says() {
        let overview = overview();
        assert_eq!(
            period_line(&overview),
            "7 ngày: 03/12/2026 – 09/12/2026. So với 26/11/2026 – 02/12/2026. Ngày giờ theo giờ Việt Nam."
        );
        assert_eq!(
            count_shown(&overview.views.site, "lượt xem").text(),
            "665 lượt xem"
        );
        assert_eq!(
            change_line(&overview.views.site, "lượt xem").as_deref(),
            Some("Giảm 56 lượt xem (−7,8%) so với kỳ trước")
        );
        assert_eq!(
            days_summary(&overview.views.days).as_deref(),
            Some("Ẩn vì mẫu nhỏ ở cả 7 ngày")
        );
        // Main groups: Thơ, “Chưa phân loại” and the rest hidden for a small sample, with shares.
        let site = overview.views.site.shown();
        let rows: Vec<_> = overview
            .views
            .by_form
            .groups
            .iter()
            .map(|row| (group_label(row), group_cell(row, site)))
            .collect();
        assert_eq!(
            rows,
            [
                ("Thơ".to_owned(), "353 lượt xem · 53,1%".to_owned()),
                (
                    "Chưa phân loại".to_owned(),
                    "180 lượt xem · 27,1%".to_owned()
                ),
                (
                    "Các thể loại ẩn vì mẫu nhỏ".to_owned(),
                    "132 lượt xem · 19,8%".to_owned()
                ),
            ]
        );
        let theme = &overview.views.by_theme.groups;
        assert_eq!(theme.len(), 1);
        assert_eq!(
            (group_label(&theme[0]), group_cell(&theme[0], None)),
            ("Gia đình".to_owned(), "485 lượt xem".to_owned())
        );
        assert_eq!(
            coverage_line(&overview.content.excluded_works).as_deref(),
            Some("Không tính 3 tác phẩm chưa rõ ngày công khai đầu")
        );
        // #1033: D1 shown with its sample, D7 hidden for a small week, D30 cut by the kept days.
        let members = &overview.members;
        assert_eq!(
            count_shown(&members.contributors_week, "người").text(),
            "18 người"
        );
        assert_eq!(rate_shown(&members.return_day_1).text(), "30,0%");
        assert_eq!(
            rate_sample(&members.return_day_1, "người-ngày").as_deref(),
            Some("Tử/mẫu: 9 trên 30 người-ngày")
        );
        assert_eq!(
            rate_shown(&members.return_day_7),
            Shown::Label("Ẩn vì mẫu nhỏ")
        );
        assert_eq!(rate_sample(&members.return_day_7, "người-ngày"), None);
        assert_eq!(rate_shown(&members.return_day_30).text(), "15,0%");
        assert_eq!(
            return_notes(Period::Last7Days, &members.return_day_30)[0],
            "Thiếu một phần: chỉ phủ từ 00:00, 06/12/2026 đến trước 00:00, 10/12/2026 (giờ Việt Nam)"
        );
        assert_eq!(members.new_accounts.shown(), Some(14));
        // #1032: one Top row per table; the comments split into roots and replies.
        let commented = &overview.responses.top_commented.shown_top()[0];
        assert_eq!(
            (top_title(commented), top_cell(commented, "nhận xét")),
            (
                "[Mẫu] Mưa trên phố cũ".to_owned(),
                "13 nhận xét (4 nhận xét gốc · 9 phản hồi)".to_owned()
            )
        );
        let endorsed = &overview.responses.top_endorsed.shown_top()[0];
        assert_eq!(top_cell(endorsed, "Thấm"), "12 Thấm");
        assert_eq!(
            top_notes(&overview.responses.top_endorsed.status)[0],
            "Số hiện tại theo mốc cập nhật, không theo kỳ đã chọn và không so sánh."
        );
        assert_eq!(
            change_line(&overview.responses.replies, "phản hồi").as_deref(),
            Some("Tăng 49 phản hồi (+87,5%) so với kỳ trước")
        );
    }

    #[test]
    fn a_partial_top_table_says_rows_may_be_missing() {
        let table: Table = serde_json::from_value(serde_json::json!({
            "status": { "state": "partial", "as_of": "2026-12-10T04:56:00Z" },
            "top": [{ "rank": 1, "work_id": "w", "title": "  ", "value": 1234 }]
        }))
        .unwrap();
        assert_eq!(
            top_notes(&table.status),
            [
                "Số hiện tại theo mốc cập nhật, không theo kỳ đã chọn và không so sánh.",
                "Có thể thiếu dòng cho tới lượt tính kế tiếp.",
                "Cập nhật lúc 11:56, 10/12/2026 (giờ Việt Nam)",
            ]
        );
        let row = &table.shown_top()[0];
        assert_eq!(top_title(row), "Tác phẩm chưa có tên");
        assert_eq!(top_cell(row, "Thấm"), "1.234 Thấm");
        let empty: Table =
            serde_json::from_value(serde_json::json!({ "status": { "state": "observed" } }))
                .unwrap();
        assert_eq!(
            top_table_shown(&empty, "Chưa tác phẩm nào có Thấm"),
            Shown::Label("Chưa tác phẩm nào có Thấm")
        );
    }

    /// #1033: a return rate of today has no ended return day; an empty sample is "no cohort".
    #[test]
    fn a_return_rate_says_why_it_has_no_number() {
        let today: Rate = serde_json::from_value(serde_json::json!({
            "status": { "state": "not_collected", "as_of": "2026-12-10T04:56:00Z" }
        }))
        .unwrap();
        assert_eq!(
            return_notes(Period::Today, &today),
            [
                "Hôm nay chưa kết thúc, nên chưa có ngày quay lại nào để tính.",
                "Cập nhật lúc 11:56, 10/12/2026 (giờ Việt Nam)",
            ]
        );
        assert_eq!(
            return_notes(Period::Last7Days, &today),
            ["Cập nhật lúc 11:56, 10/12/2026 (giờ Việt Nam)"]
        );
        let empty: Rate = serde_json::from_value(serde_json::json!({
            "status": { "state": "observed" }, "numerator": 0, "denominator": 0,
        }))
        .unwrap();
        assert_eq!(
            rate_shown_or(&empty, "Không có cohort trong kỳ"),
            Shown::Label("Không có cohort trong kỳ")
        );
    }

    #[test]
    fn members_explain_exclusions_sample_data_and_the_return_period() {
        let [accounts, activity, returns] = MEMBERS_NOTES;
        assert!(accounts.contains("không cộng"));
        assert!(
            activity.contains("Lượt đọc, Thấm, lưu bài và thao tác Staff không tính là đóng góp")
        );
        assert!(activity.contains("gồm cả đóng góp từ dữ liệu mẫu"));
        assert!(returns.contains("Ngày quay lại D + n phải thuộc kỳ đã chọn và đã kết thúc"));
        assert!(MEMBERS_NOTES.iter().all(|note| !note.contains("  ")));
    }

    #[test]
    fn rates_show_their_sample() {
        let rate: Rate = serde_json::from_value(serde_json::json!({
            "status": { "state": "observed" }, "numerator": 5, "denominator": 40,
        }))
        .unwrap();
        assert_eq!(rate_shown(&rate).text(), "12,5%");
        assert_eq!(
            rate_sample(&rate, "người").as_deref(),
            Some("Tử/mẫu: 5 trên 40 người")
        );
        let empty: Rate = serde_json::from_value(serde_json::json!({
            "status": { "state": "observed" }, "numerator": 0, "denominator": 0,
        }))
        .unwrap();
        assert_eq!(
            rate_shown(&empty),
            Shown::Label("Mẫu bằng 0, không có tỷ lệ")
        );
    }

    #[test]
    fn days_with_numbers_stay_a_table() {
        let day = |state: State, value: Option<i64>| Day {
            day: "2026-12-09".into(),
            views: count(state, value, None),
        };
        assert_eq!(
            days_summary(&[day(State::Observed, Some(0)), day(State::Observed, Some(4))]),
            None
        );
        assert_eq!(
            days_summary(&[day(State::Suppressed, None), day(State::Unavailable, None)]),
            None
        );
        assert_eq!(
            days_summary(&[day(State::NotImplemented, None)]).as_deref(),
            Some("Chưa có nguồn (09/12/2026)")
        );
        assert_eq!(days_summary(&[]), None);
        assert_eq!(
            day_cell(&day(State::Partial, Some(1234))),
            "1.234 · thiếu một phần"
        );
        assert_eq!(day_cell(&day(State::Stale, Some(3))), "3 · số cũ");
        assert_eq!(day_cell(&day(State::Suppressed, Some(3))), "Ẩn vì mẫu nhỏ");
    }

    fn of(period: Period) -> Overview {
        Overview {
            period,
            ..overview()
        }
    }

    /// AC-04: an answer for an older ticket, another period or another session is dropped.
    #[test]
    fn a_late_answer_of_an_old_period_or_session_is_dropped() {
        let mut reader = Reader::default();
        assert_eq!(reader.period(), Period::Last7Days);
        let week = reader.begin("s1".into());
        assert!(reader.select(Period::Last30Days));
        let month = reader.begin("s1".into());
        // The 7-day answer arrives after the switch: nothing of it is shown.
        assert_eq!(
            reader.settle(&week, Some("s1"), Ok(of(Period::Last7Days))),
            Settle::Stale
        );
        assert!(reader.shown().is_none());
        assert!(reader.reading());
        assert_eq!(
            reader.settle(&month, Some("s1"), Ok(of(Period::Last30Days))),
            Settle::Shown
        );
        assert_eq!(reader.shown().map(|o| o.period), Some(Period::Last30Days));

        // A second read of the same period supersedes the first.
        let first = reader.begin("s1".into());
        let second = reader.begin("s1".into());
        assert_eq!(
            reader.settle(&first, Some("s1"), Err(Failure::Network)),
            Settle::Stale
        );
        assert!(reader.failure().is_none());
        // The session changed while the read was in flight.
        assert_eq!(
            reader.settle(&second, Some("s2"), Ok(of(Period::Last30Days))),
            Settle::Stale
        );
        assert_eq!(
            reader.settle(&second, None, Ok(of(Period::Last30Days))),
            Settle::Stale
        );
    }

    #[test]
    fn switching_period_removes_the_old_numbers_and_errors() {
        let mut reader = Reader::default();
        let ticket = reader.begin("s".into());
        reader.settle(&ticket, Some("s"), Ok(of(Period::Last7Days)));
        let ticket = reader.begin("s".into());
        assert_eq!(
            reader.settle(&ticket, Some("s"), Err(Failure::Unavailable)),
            Settle::Failed
        );
        // A failed re-read of the same period keeps the numbers it already shows.
        assert!(reader.shown().is_some());
        assert_eq!(reader.failure(), Some(&Failure::Unavailable));
        assert!(!reader.select(Period::Last7Days));
        assert!(reader.select(Period::Today));
        assert!(reader.shown().is_none());
        assert!(reader.failure().is_none());
    }

    #[test]
    fn an_answer_for_another_period_is_never_shown_and_refusals_end_the_session() {
        let mut reader = Reader::default();
        let ticket = reader.begin("s".into());
        assert_eq!(
            reader.settle(&ticket, Some("s"), Ok(of(Period::Today))),
            Settle::Failed
        );
        assert!(reader.shown().is_none());
        let ticket = reader.begin("s".into());
        reader.settle(&ticket, Some("s"), Ok(of(Period::Last7Days)));
        let ticket = reader.begin("s".into());
        assert_eq!(
            reader.settle(&ticket, Some("s"), Err(Failure::Ineligible)),
            Settle::EndsSession(Failure::Ineligible)
        );
        assert!(reader.shown().is_none(), "a lost seat removes the numbers");
    }

    fn row(kind: &str, label: Option<&str>, state: State, value: Option<i64>) -> GroupRow {
        serde_json::from_value(serde_json::json!({
            "kind": kind,
            "label": label,
            "views": { "status": { "state": state.key() }, "value": value },
        }))
        .unwrap()
    }

    #[test]
    fn group_rows_name_their_group_and_never_show_a_hidden_number() {
        let tag = row("tag", Some("Tản văn"), State::Observed, Some(20));
        assert_eq!(group_label(&tag), "Tản văn");
        assert_eq!(group_cell(&tag, Some(80)), "20 lượt xem · 25,0%");
        assert_eq!(group_cell(&tag, None), "20 lượt xem");
        assert_eq!(group_cell(&tag, Some(0)), "20 lượt xem");
        let blank = row("tag", Some("  "), State::Observed, Some(1));
        assert_eq!(group_label(&blank), "Nhóm chưa có tên");
        assert_eq!(
            group_label(&row("unclassified", None, State::Observed, Some(5))),
            "Chưa phân loại"
        );
        assert_eq!(
            group_label(&row("later", None, State::Observed, Some(5))),
            "Nhóm máy chủ chưa hỗ trợ"
        );
        assert_eq!(
            group_cell(&row("tag", Some("Thơ"), State::Partial, Some(7)), Some(70)),
            "7 lượt xem · 10,0% · thiếu một phần"
        );
        assert_eq!(
            group_cell(&row("tag", Some("Thơ"), State::Stale, Some(7)), None),
            "7 lượt xem · số cũ"
        );
        // A value beside a state that shows none is dropped, and so is its share.
        let suppressed = row("tag", Some("Thơ"), State::Suppressed, Some(7));
        assert_eq!(
            group_cell(&suppressed, Some(70)),
            state_label(State::Suppressed)
        );
    }

    #[test]
    fn a_table_without_rows_says_why() {
        let table = |state: State| -> Table {
            serde_json::from_value(serde_json::json!({ "status": { "state": state.key() } }))
                .unwrap()
        };
        assert_eq!(
            group_table_shown(&table(State::Observed), "Chưa có lượt xem"),
            Shown::Label("Chưa có lượt xem")
        );
        assert_eq!(
            group_table_shown(&table(State::NotImplemented), "Chưa có lượt xem"),
            Shown::Label("Chưa có nguồn")
        );
        assert_eq!(
            group_table_shown(&table(State::Suppressed), "Chưa có lượt xem"),
            Shown::Label(state_label(State::Suppressed))
        );
    }

    #[test]
    fn coverage_is_said_only_when_works_are_left_out() {
        assert_eq!(coverage_line(&count(State::Observed, Some(0), None)), None);
        assert_eq!(
            coverage_line(&count(State::Unavailable, Some(4), None)),
            None
        );
        assert_eq!(
            coverage_line(&count(State::Stale, Some(1234), None)).as_deref(),
            Some("Không tính 1.234 tác phẩm chưa rõ ngày công khai đầu")
        );
    }

    /// #1035: a gap is samples lost in an unknown number; sampling off says so; groups are drawn
    /// only beside a site rate with a value.
    #[test]
    fn search_numbers_say_when_samples_were_lost() {
        let block: crate::api::analytics::SearchBlock = serde_json::from_value(serde_json::json!({
            "empty_results": {
                "status": { "state": "partial", "as_of": "2026-12-10T04:56:00Z" },
                "numerator": 6, "denominator": 40
            },
            "groups": [
                { "tag_id": "t", "label": "Thơ", "empty_results": {
                    "status": { "state": "partial" }, "numerator": 2, "denominator": 20 } },
                { "tag_id": "u", "label": "Ký ức", "empty_results": {
                    "status": { "state": "suppressed" } } }
            ]
        }))
        .unwrap();
        assert_eq!(
            search_notes(&block.empty_results.status),
            [
                "Có khoảng máy chủ dừng trước khi ghi mẫu trong kỳ: thiếu một số mẫu, không rõ bao nhiêu.",
                "Cập nhật lúc 11:56, 10/12/2026 (giờ Việt Nam)",
            ]
        );
        let shown: Vec<_> = block
            .shown_groups()
            .into_iter()
            .map(|(group, rate)| (group.label.as_str(), rate))
            .collect();
        assert_eq!(shown, [("Thơ", (2, 20))]);

        let off: crate::api::analytics::SearchBlock = serde_json::from_value(serde_json::json!({
            "empty_results": { "status": { "state": "disabled", "reason": "collection_disabled" } },
            "groups": [{ "tag_id": "t", "label": "Thơ", "empty_results": {
                "status": { "state": "observed" }, "numerator": 1, "denominator": 20 } }]
        }))
        .unwrap();
        assert_eq!(
            search_notes(&off.empty_results.status),
            ["Máy chủ đang tắt thu mẫu tìm kiếm."]
        );
        assert!(off.shown_groups().is_empty());
    }
}
