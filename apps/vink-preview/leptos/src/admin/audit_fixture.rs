//! Metadata authored for the Preview. The Staff audit contract does not expose free-form reasons.

use super::{backend::Failure, fixture::VIEWER_NAME};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label {
    pub key: &'static str,
    pub text: &'static str,
}

const fn label(key: &'static str, text: &'static str) -> Label {
    Label { key, text }
}

const ADMIN: Label = label(super::fixture::VIEWER_ID, VIEWER_NAME);
const SECOND_ADMIN: Label = label(
    "a1111111-1111-4111-8111-111111111111",
    "Quản trị viên thứ hai (mẫu)",
);
const UNKNOWN: Label = label("unknown", "Chưa rõ (bản ghi cũ)");

const CHANGE_MODE: Label = label("work_policy_changed", "Đổi chế độ duyệt tác phẩm");
const HIDE_COMMENT: Label = label("hide", "Ẩn nhận xét");
const RESTORE_COMMENT: Label = label("restore", "Khôi phục nhận xét");
const MODERATOR: Label = label("moderator_appointed", "Bổ nhiệm Moderator");
const UNPUBLISH: Label = label("unpublish", "Thu hồi bản công khai");
const APPEAL: Label = label("appeal_reversed", "Kết luận phản đối");
const SEAT: Label = label("seat_removed", "Thu hồi ghế Admin");

const AUTOMATION: Label = label("automation", "Cấu hình duyệt");
const COMMENT: Label = label("comment", "Nhận xét");
const WORK: Label = label("work_revision", "Tác phẩm");
const APPEAL_TARGET: Label = label("appeal", "Phản đối");
const GRANT: Label = label("grant", "Bổ nhiệm");
const SEAT_TARGET: Label = label("seat", "Ghế Admin");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuditEvent {
    // Preview key; the current API has no event ID.
    pub id: &'static str,
    pub at: &'static str,
    pub actor: Label,
    pub action: Label,
    pub subject: Label,
    pub target: &'static str,
    pub result: &'static str,
    pub reason: Option<&'static str>,
}

const EVENTS: &[AuditEvent] = &[
    AuditEvent {
        id: "06",
        at: "2026-12-04T04:00:00Z",
        actor: ADMIN,
        action: CHANGE_MODE,
        subject: AUTOMATION,
        target: "Kiểm duyệt tác phẩm",
        result: "Người duyệt",
        reason: Some("Chuyển ca mới cho người duyệt trong đợt rà soát mẫu."),
    },
    AuditEvent {
        id: "05",
        at: "2026-12-04T03:40:00Z",
        actor: SECOND_ADMIN,
        action: HIDE_COMMENT,
        subject: COMMENT,
        target: "Nhận xét C-006",
        result: "Đã ẩn",
        reason: Some("Hậu kiểm xác nhận vi phạm quy tắc thảo luận."),
    },
    AuditEvent {
        id: "04",
        at: "2026-12-03T09:00:00Z",
        actor: ADMIN,
        action: MODERATOR,
        subject: GRANT,
        target: "Thành viên M-002",
        result: "Đã bổ nhiệm",
        reason: Some("Bổ nhiệm Moderator toàn Vink theo lịch trực mẫu."),
    },
    AuditEvent {
        id: "03",
        at: "2026-12-03T07:00:00Z",
        actor: ADMIN,
        action: UNPUBLISH,
        subject: WORK,
        target: "Tác phẩm W-007",
        result: "Đã thu hồi bản công khai",
        reason: Some("Đã đối chiếu quyết định hậu kiểm của bản công khai mẫu."),
    },
    AuditEvent {
        id: "02",
        at: "2026-12-02T10:15:00Z",
        actor: ADMIN,
        action: APPEAL,
        subject: APPEAL_TARGET,
        target: "Ca phản đối A-015",
        result: "Đã sửa quyết định",
        reason: Some("Đối chiếu lại căn cứ và chấp nhận phản đối mẫu."),
    },
    AuditEvent {
        id: "01",
        at: "2026-11-30T08:00:00Z",
        actor: ADMIN,
        action: RESTORE_COMMENT,
        subject: COMMENT,
        target: "Nhận xét C-012",
        result: "Đã khôi phục",
        reason: Some("Kiểm tra lại phạm vi áp dụng quy tắc thảo luận."),
    },
    AuditEvent {
        id: "00",
        at: "2026-11-28T03:00:00Z",
        actor: UNKNOWN,
        action: SEAT,
        subject: SEAT_TARGET,
        target: "Thành viên M-010",
        result: "Đã thu hồi ghế",
        reason: None,
    },
];

pub const PAGE_SIZE: usize = 3;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuditFilters {
    pub actor: Option<String>,
    pub action: Option<String>,
    pub subject: Option<String>,
    pub from: String,
    pub through: String,
}

impl AuditFilters {
    pub fn dates_ordered(&self) -> bool {
        self.from.is_empty() || self.through.is_empty() || self.from <= self.through
    }

    fn includes(&self, event: &AuditEvent) -> bool {
        let day = &event.at[..10];
        self.actor
            .as_deref()
            .is_none_or(|key| key == event.actor.key)
            && self
                .action
                .as_deref()
                .is_none_or(|key| key == event.action.key)
            && self
                .subject
                .as_deref()
                .is_none_or(|key| key == event.subject.key)
            && (self.from.is_empty() || self.from.as_str() <= day)
            && (self.through.is_empty() || self.through.as_str() >= day)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor(&'static str);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditPage {
    pub events: Vec<AuditEvent>,
    pub next: Option<Cursor>,
}

pub fn choices(field: fn(&AuditEvent) -> Label) -> Vec<Label> {
    let mut labels = EVENTS.iter().map(field).collect::<Vec<_>>();
    labels.sort_by_key(|label| label.text);
    labels.dedup();
    labels
}

pub fn page(filters: &AuditFilters, cursor: Option<Cursor>) -> Result<AuditPage, Failure> {
    let rows = EVENTS
        .iter()
        .filter(|event| filters.includes(event))
        .copied()
        .collect::<Vec<_>>();
    let start = match cursor {
        None => 0,
        Some(Cursor(key)) => {
            rows.iter()
                .position(|event| event.id == key)
                .ok_or(Failure::Validation("cursor"))?
                + 1
        }
    };
    let end = (start + PAGE_SIZE).min(rows.len());
    Ok(AuditPage {
        events: rows[start..end].to_vec(),
        next: (end < rows.len()).then(|| Cursor(rows[end - 1].id)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtering_precedes_pagination_and_includes_both_utc_days() {
        let filters = AuditFilters {
            actor: Some(ADMIN.key.into()),
            from: "2026-11-30".into(),
            through: "2026-12-04".into(),
            ..AuditFilters::default()
        };
        let first = page(&filters, None).unwrap();
        assert_eq!(
            first.events.iter().map(|e| e.id).collect::<Vec<_>>(),
            ["06", "04", "03"]
        );
        let second = page(&filters, first.next).unwrap();
        assert_eq!(
            second.events.iter().map(|e| e.id).collect::<Vec<_>>(),
            ["02", "01"]
        );
        assert_ne!(second.events[0].subject, second.events[1].subject);
        assert_eq!(second.next, None);

        let filters = AuditFilters {
            action: Some(SEAT.key.into()),
            ..filters
        };
        assert_eq!(
            page(&filters, first.next),
            Err(Failure::Validation("cursor"))
        );
        assert!(page(&filters, None).unwrap().events.is_empty());
    }
}
