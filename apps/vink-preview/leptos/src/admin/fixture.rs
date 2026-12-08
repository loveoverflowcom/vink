//! Fixed `[Mẫu]` facts for the Vink Admin draft: the viewer's session and the clock.
//! Nothing here is a real account.

/// Fixed fixture clock: 04/12/2026 04:00 UTC (11:00 UTC+7), as unix seconds.
pub const NOW: i64 = 1_796_356_800;
/// The Staff recent-sign-in window (VDR-STAFF-SECURITY, PENDING).
pub const RECENT_WINDOW: i64 = 300;
pub const PAGE_SIZE: usize = 5;
/// Fake email code every challenge in this fixture accepts.
pub const CODE: &str = "042917";
pub const CODE_HINT: &str = "042 917";

pub const VIEWER_ID: &str = "22222222-2222-4222-8222-222222222222";
pub const VIEWER_NAME: &str = "Quản trị viên mẫu";

/// `Instant` helpers: unix seconds ⇄ RFC 3339 UTC, without a date-time dependency.
pub fn rfc3339(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Days since 1970-01-01 → (year, month, day), proleptic Gregorian (H. Hinnant).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
const fn days(n: i64) -> i64 {
    n * 86_400
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_matches_known_instants() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(NOW), "2026-12-04T04:00:00Z");
        assert_eq!(rfc3339(NOW + days(26)), "2026-12-30T04:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    }
}
