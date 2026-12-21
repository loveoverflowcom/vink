//! Presentation of Vietnamese numbers, durations and explicit civil-time facts.
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

pub const INVALID: &str = "Thời gian không hợp lệ";

pub fn utc_instant(timestamp: &str) -> Option<OffsetDateTime> {
    let parsed = OffsetDateTime::parse(timestamp, &Rfc3339).ok()?;
    // HTML global dates require a positive year.
    if parsed.year() < 1 {
        return None;
    }
    parsed.checked_to_offset(UtcOffset::UTC)
}

pub fn updated_at_label(timestamp: &str) -> String {
    utc_instant(timestamp).map_or_else(|| INVALID.into(), utc_label)
}

pub fn utc_label(instant: OffsetDateTime) -> String {
    let Some(utc) = instant.checked_to_offset(UtcOffset::UTC) else {
        return INVALID.into();
    };
    format!(
        "{:02}/{:02}/{:04}, {:02}:{:02} UTC",
        utc.day(),
        utc.month() as u8,
        utc.year(),
        utc.hour(),
        utc.minute()
    )
}

pub fn date_at_offset(timestamp: &str, offset_seconds: i32) -> Option<String> {
    let instant = OffsetDateTime::parse(timestamp, &Rfc3339).ok()?;
    let local = instant.checked_to_offset(UtcOffset::from_whole_seconds(offset_seconds).ok()?)?;
    Some(format!(
        "{:02}/{:02}/{:04}",
        local.day(),
        local.month() as u8,
        local.year()
    ))
}

pub fn timestamp_millis(timestamp: &str) -> Option<i64> {
    let instant = utc_instant(timestamp)?;
    Some(instant.unix_timestamp_nanos().div_euclid(1_000_000) as i64)
}

pub fn absolute(at: OffsetDateTime) -> String {
    format!(
        "{:02}:{:02}, {:02}/{:02}/{:04}",
        at.hour(),
        at.minute(),
        at.day(),
        u8::from(at.month()),
        at.year()
    )
}

pub fn absolute_dot(at: OffsetDateTime) -> String {
    format!(
        "{:02}:{:02} · {:02}/{:02}/{:04}",
        at.hour(),
        at.minute(),
        at.day(),
        u8::from(at.month()),
        at.year()
    )
}

pub fn calendar_date(at: OffsetDateTime) -> String {
    format!("{}/{}/{}", at.day(), u8::from(at.month()), at.year())
}

pub fn social(at: OffsetDateTime, now_ms: i64, today: time::Date) -> String {
    let elapsed = i128::from(now_ms) * 1_000_000 - at.unix_timestamp_nanos();
    if elapsed < 0 {
        return absolute(at);
    }
    let seconds = elapsed / 1_000_000_000;
    if seconds < 60 {
        return "Vừa xong".into();
    }
    if seconds < 3600 {
        return format!("{} phút trước", seconds / 60);
    }
    match (today - at.date()).whole_days() {
        0 => format!("{} giờ trước", seconds / 3600),
        1 => "Hôm qua".into(),
        days @ 2..=6 => format!("{days} ngày trước"),
        _ if today.year() == at.year() => format!("{}/{}", at.day(), u8::from(at.month())),
        _ => calendar_date(at),
    }
}

pub fn exact_utc_label(instant: OffsetDateTime) -> String {
    let Some(at) = instant.checked_to_offset(UtcOffset::UTC) else {
        return INVALID.into();
    };
    format!(
        "{:02}:{:02}:{:02} UTC, {:02}/{:02}/{:04}",
        at.hour(),
        at.minute(),
        at.second(),
        at.day(),
        u8::from(at.month()),
        at.year()
    )
}

/// Group a signed integer with Vietnamese thousands separators.
/// A public card number (VIEW-07, `VDR-WORK-VIEWS@r6`): Vietnamese short form, rounded down so it
/// never shows more than the truth. Below 1.000 in full; N from 1.000, Tr from 1.000.000; one
/// decimal while the whole part is below 10, without a trailing “,0” (1.234 → “1,2 N”,
/// 12.500 → “12 N”, 1.234.567 → “1,2 Tr”). The full number belongs in the tooltip and the
/// accessible name ([`format_vi_count`]).
pub fn format_vi_compact(count: u64) -> String {
    let scaled = |unit: u64, suffix: &str| {
        let whole = count / unit;
        if whole >= 10 {
            return format!(
                "{} {suffix}",
                format_vi_count(i64::try_from(whole).unwrap_or(i64::MAX))
            );
        }
        match (count % unit) / (unit / 10) {
            0 => format!("{whole} {suffix}"),
            tenth => format!("{whole},{tenth} {suffix}"),
        }
    };
    match count {
        0..=999 => count.to_string(),
        1_000..=999_999 => scaled(1_000, "N"),
        _ => scaled(1_000_000, "Tr"),
    }
}

pub fn format_vi_count(count: i64) -> String {
    let negative = count < 0;
    let digits = count.unsigned_abs().to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3 + usize::from(negative));
    if negative {
        out.push('-');
    }
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// Format a duration supplied in milliseconds.
pub fn duration_label_vi(ms: u32) -> String {
    if ms < 1_000 {
        return format!("{ms} ms");
    }
    let (whole, rem) = (ms / 1_000, ms % 1_000);
    if rem == 0 {
        return format!("{whole} giây");
    }
    let frac = format!("{rem:03}");
    format!("{whole},{} giây", frac.trim_end_matches('0'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_precedence_boundaries_dst_and_future() {
        let parse = |s| OffsetDateTime::parse(s, &Rfc3339).unwrap();
        for (now, event, expected) in [
            (
                "2026-11-28T00:10:00+07:00",
                "2026-11-28T00:09:01+07:00",
                "Vừa xong",
            ),
            (
                "2026-11-28T00:10:00+07:00",
                "2026-11-28T00:09:00+07:00",
                "1 phút trước",
            ),
            (
                "2026-11-28T00:10:00+07:00",
                "2026-11-27T23:11:00+07:00",
                "59 phút trước",
            ),
            (
                "2026-11-28T00:10:00+07:00",
                "2026-11-27T23:10:00+07:00",
                "Hôm qua",
            ),
            (
                "2026-11-28T15:00:00+07:00",
                "2026-11-28T01:30:00+07:00",
                "13 giờ trước",
            ),
            (
                "2026-11-28T00:00:00-08:00",
                "2026-11-27T10:30:00-08:00",
                "Hôm qua",
            ),
            (
                "2026-03-09T00:01:00-07:00",
                "2026-03-08T00:02:00-08:00",
                "Hôm qua",
            ),
            (
                "2026-11-01T23:59:00-08:00",
                "2026-11-01T00:00:00-07:00",
                "24 giờ trước",
            ),
            (
                "2026-11-28T09:00:00Z",
                "2026-11-22T09:00:00Z",
                "6 ngày trước",
            ),
            ("2026-11-28T09:00:00Z", "2026-11-21T09:00:00Z", "21/11"),
            ("2027-01-01T09:00:00Z", "2026-12-31T09:00:00Z", "Hôm qua"),
            ("2027-01-01T09:00:00Z", "2020-12-31T09:00:00Z", "31/12/2020"),
            (
                "2024-03-01T10:00:00+09:00",
                "2024-02-29T22:00:00+09:00",
                "Hôm qua",
            ),
            (
                "2027-01-01T18:00:00+14:00",
                "2026-12-31T21:00:00+14:00",
                "Hôm qua",
            ),
            (
                "2026-11-28T09:00:00Z",
                "2026-11-28T09:00:00.000001Z",
                "09:00, 28/11/2026",
            ),
            (
                "2026-11-28T09:00:00Z",
                "2026-11-28T09:00:01Z",
                "09:00, 28/11/2026",
            ),
        ] {
            assert_eq!(
                social(
                    parse(event),
                    timestamp_millis(now).unwrap(),
                    parse(now).date()
                ),
                expected,
                "{event} at {now}"
            );
        }
        assert_eq!(
            date_at_offset("2026-11-27T18:30:00Z", 7 * 3600).as_deref(),
            Some("28/11/2026")
        );
    }

    #[test]
    fn utc_labels_and_millis_use_the_instant_across_epoch_and_offsets() {
        let local = OffsetDateTime::parse("1970-01-01T06:59:59.999999+07:00", &Rfc3339).unwrap();
        assert_eq!(utc_label(local), "31/12/1969, 23:59 UTC");
        assert_eq!(exact_utc_label(local), "23:59:59 UTC, 31/12/1969");
        assert_eq!(
            timestamp_millis("1970-01-01T06:59:59.999999+07:00"),
            Some(-1)
        );
        assert_eq!(timestamp_millis("invalid"), None);
        assert_eq!(
            date_at_offset("2026-11-30T17:00:00Z", -8 * 3600).as_deref(),
            Some("30/11/2026")
        );
    }

    #[test]
    fn utc_fallback_converts_offsets_and_rejects_invalid_dates() {
        for (source, expected) in [
            ("2026-11-01T08:30:00Z", "01/11/2026, 08:30 UTC"),
            ("2026-11-02T00:30:00+07:00", "01/11/2026, 17:30 UTC"),
            ("2026-11-01T23:30:00-08:00", "02/11/2026, 07:30 UTC"),
            ("2099-01-01T00:00:00Z", "01/01/2099, 00:00 UTC"),
            ("2026-02-30T08:30:00Z", INVALID),
            ("2026-11-01T25:30:00Z", INVALID),
            ("2026-11-01", INVALID),
            ("", INVALID),
            ("ỹỷữợ", INVALID),
        ] {
            assert_eq!(updated_at_label(source), expected, "{source}");
        }
    }

    #[test]
    fn date_at_offset_respects_the_supplied_offset() {
        for (source, expected) in [
            ("2026-12-01T01:00:00Z", Some("01/12/2026")),
            ("2026-11-30T17:00:00Z", Some("01/12/2026")),
            ("2026-11-30T16:59:59Z", Some("30/11/2026")),
            ("2026-01-01T00:00:00Z", Some("01/01/2026")),
            ("2026-12-31T17:00:00Z", Some("01/01/2027")),
            ("invalid", None),
            ("", None),
        ] {
            assert_eq!(
                date_at_offset(source, 7 * 3600).as_deref(),
                expected,
                "{source}"
            );
        }
    }
    #[test]
    fn format_vi_compact_rounds_down_to_the_card_short_form() {
        for (count, shown) in [
            (0, "0"),
            (310, "310"),
            (999, "999"),
            (1_000, "1 N"),
            (1_099, "1 N"),
            (1_234, "1,2 N"),
            (9_999, "9,9 N"),
            (12_500, "12 N"),
            (999_999, "999 N"),
            (1_000_000, "1 Tr"),
            (1_234_567, "1,2 Tr"),
            (1_250_000, "1,2 Tr"),
            (12_000_000, "12 Tr"),
            (1_234_000_000, "1.234 Tr"),
        ] {
            assert_eq!(format_vi_compact(count), shown, "{count}");
        }
    }

    #[test]
    fn format_vi_count_uses_vietnamese_dot_grouping() {
        assert_eq!(format_vi_count(i64::MIN), "-9.223.372.036.854.775.808");
        assert_eq!(format_vi_count(i64::MAX), "9.223.372.036.854.775.807");
        assert_eq!(format_vi_count(-1_234), "-1.234");
        assert_eq!(format_vi_count(0), "0");
        assert_eq!(format_vi_count(42), "42");
        assert_eq!(format_vi_count(999), "999");
        assert_eq!(format_vi_count(1_000), "1.000");
        assert_eq!(format_vi_count(1_234), "1.234");
        assert_eq!(format_vi_count(12_345), "12.345");
        assert_eq!(format_vi_count(123_456_789), "123.456.789");
    }

    #[test]
    fn threshold_label_formats_whole_fractional_and_subsecond_values() {
        assert_eq!(duration_label_vi(5_000), "5 giây");
        assert_eq!(duration_label_vi(1_500), "1,5 giây");
        assert_eq!(duration_label_vi(1_250), "1,25 giây");
        assert_eq!(duration_label_vi(250), "250 ms");
    }

    #[test]
    fn absolute_dot_formats_24h_time_with_middle_dot_separator() {
        let dt = OffsetDateTime::parse("2026-12-16T21:38:05+07:00", &Rfc3339).unwrap();
        assert_eq!(absolute_dot(dt), "21:38 · 16/12/2026");
        let early = OffsetDateTime::parse("2026-01-05T04:07:00Z", &Rfc3339).unwrap();
        assert_eq!(absolute_dot(early), "04:07 · 05/01/2026");
    }
}
