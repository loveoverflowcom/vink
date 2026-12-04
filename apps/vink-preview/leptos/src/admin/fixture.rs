//! Fixed `[Mẫu]` facts for the Vink Admin draft: people, the viewer's session and the clock.
//! Shapes follow `staff.members.page.json`; nothing here is a real account.

use super::backend::{Member, Standing};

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
const GROUP: &str = "33333333-3333-4333-8333-333333333333";
const GRANT: &str = "44444444-4444-4444-8444-444444444444";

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

pub const fn days(n: i64) -> i64 {
    n * 86_400
}

fn uid(n: u32) -> String {
    format!("{n:08x}-0000-4000-8000-{n:012x}")
}

#[allow(clippy::too_many_arguments)]
fn person(
    id: String,
    name: &str,
    handle: Option<&str>,
    standing: Standing,
    seat: bool,
    appointment: Option<Option<i64>>,
    via_group: bool,
) -> Member {
    Member {
        principal_id: id,
        display_name: name.into(),
        handle: handle.map(Into::into),
        standing,
        admin_seat: seat,
        is_moderator: appointment.is_some() || via_group,
        appointment_id: appointment.map(|_| GRANT.into()),
        appointment_expires_at: appointment.flatten(),
        grant_ids: if appointment.is_some() || via_group {
            vec![GRANT.into()]
        } else {
            Vec::new()
        },
        group_ids: if via_group {
            vec![GROUP.into()]
        } else {
            Vec::new()
        },
    }
}

/// Fourteen people sorted by `principal_id`, as the App orders them. `sole_seat` leaves the
/// viewer as the only Admin seat holder (the last-seat case).
pub fn members(sole_seat: bool) -> Vec<Member> {
    use Standing::{Active, Deleted, Suspended};
    let mut all = vec![
        person(
            "11111111-1111-4111-8111-111111111111".into(),
            "Thành viên thử",
            Some("thanh-vien-thu"),
            Active,
            false,
            Some(None),
            false,
        ),
        person(
            VIEWER_ID.into(),
            VIEWER_NAME,
            Some("quan-tri-mau"),
            Active,
            true,
            None,
            false,
        ),
        person(
            uid(3),
            "Nguyễn Thị Ánh Tuyết",
            Some("anh-tuyet"),
            Active,
            !sole_seat,
            None,
            false,
        ),
        person(
            uid(4),
            "Trần Văn Bình",
            Some("binh-tran"),
            Active,
            false,
            Some(Some(NOW + days(26))),
            false,
        ),
        person(
            uid(5),
            "Lê Hoàng Yến",
            Some("hoang-yen"),
            Active,
            false,
            None,
            false,
        ),
        person(
            uid(6),
            "Phạm Đức Minh",
            Some("duc-minh"),
            Suspended,
            false,
            None,
            false,
        ),
        person(
            uid(7),
            "Đặng Thu Hà",
            Some("thu-ha-dang"),
            Active,
            false,
            None,
            true,
        ),
        person(
            uid(8),
            "Võ Quốc Khánh",
            Some("quoc-khanh"),
            Active,
            false,
            None,
            false,
        ),
        person(
            uid(9),
            "Bùi Mai Phương",
            Some("mai-phuong"),
            Active,
            false,
            Some(None),
            false,
        ),
        person(uid(10), "Hồ Thanh Tâm", None, Active, false, None, false),
        person(
            uid(11),
            "Ngô Gia Hân",
            Some("gia-han"),
            Active,
            false,
            None,
            false,
        ),
        person(
            uid(12),
            "Đỗ Nhật Nam",
            Some("nhat-nam"),
            Active,
            false,
            None,
            false,
        ),
        person(
            uid(13),
            "Dương Khánh Linh",
            Some("khanh-linh"),
            Active,
            false,
            None,
            false,
        ),
        person(
            uid(14),
            "Lý Bảo Châu",
            Some("bao-chau"),
            Deleted,
            false,
            None,
            false,
        ),
    ];
    all.sort_by(|a, b| a.principal_id.cmp(&b.principal_id));
    all
}

/// The group name the fixture's group grant comes from (`staff.moderation.groups.json`).
pub fn group_name(id: &str) -> &'static str {
    if id == GROUP {
        "Nhóm thử"
    } else {
        "Nhóm khác"
    }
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

    #[test]
    fn the_directory_is_sorted_and_has_unique_principals() {
        let all = members(false);
        let mut ids: Vec<_> = all.iter().map(|m| m.principal_id.clone()).collect();
        let sorted = ids.clone();
        ids.sort();
        ids.dedup();
        assert_eq!(ids, sorted);
        assert_eq!(all.len(), 14);
    }

    #[test]
    fn the_sole_seat_case_leaves_only_the_viewer_seated() {
        let seated = |sole| {
            members(sole)
                .into_iter()
                .filter(|m| m.admin_seat)
                .map(|m| m.principal_id)
                .collect::<Vec<_>>()
        };
        assert_eq!(seated(true), [VIEWER_ID]);
        assert_eq!(seated(false).len(), 2);
    }
}
