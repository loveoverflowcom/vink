//! Fixed `[Mẫu]` reports for the Admin "Phản hồi" draft. Shapes follow
//! `reports.staff.feedback.{page,detail}.json` and `reports.staff.escalated.{page,detail}.json`;
//! the first feedback row and the first escalated row reuse their IDs. Nothing here is a real
//! account, report or Moderator.
//!
//! Assumptions are numbered in `docs/domains/moderation/admin-layout-spec.md` (A-16…A-20).

use super::backend::Id;
use super::fb_model::{FbHistoryEntry, FbKind, FbReport, FbStatus};
use super::fixture::{NOW, VIEWER_ID, VIEWER_NAME, rfc3339};
use super::mod_fixture::{MOD_GRANT_ID, OTHER_ADMIN_ID};

pub const OTHER_ADMIN_NAME: &str = "Admin khác (mẫu)";
pub const MODERATOR_NAME: &str = "Moderator mẫu";
const MODERATOR_ID: &str = "66666666-6666-4666-8666-666666666666";

/// IDs the fixture tests and `e2e/admin-feedback.mjs` open; `ESCALATED_WORK_ID` is also the
/// `feedback-detail` scenario's start.
#[cfg(test)]
pub const FEEDBACK_PRIVACY_ID: &str = "a0000000-0000-7000-8000-000000000002";
pub const ESCALATED_WORK_ID: &str = "a0000000-0000-7000-8000-000000000001";
#[cfg(test)]
pub const ESCALATED_COMMENT_ID: &str = "a0000000-0000-7000-8000-000000000007";

/// A stored report plus what the App knows and the detail read does not return: the decision
/// versions already recorded on the reported object (`recorded_action`).
#[derive(Clone, Debug)]
pub struct FbRecord {
    pub report: FbReport,
    pub recorded_decisions: Vec<i64>,
}

fn uid(n: u32) -> Id {
    format!("{n:08x}-0000-4000-8000-{n:012x}")
}

fn report_id(n: u32) -> Id {
    format!("a0000000-0000-7000-8000-{n:012}")
}

fn ago(secs: i64) -> String {
    rfc3339(NOW - secs)
}

const MIN: i64 = 60;
const HOUR: i64 = 3_600;
const DAY: i64 = 86_400;

#[allow(clippy::too_many_arguments)]
fn record(
    n: u32,
    kind: FbKind,
    reason: &'static str,
    status: FbStatus,
    version: i64,
    age: i64,
    details: &str,
    history: Vec<FbHistoryEntry>,
    recorded_decisions: Vec<i64>,
) -> FbRecord {
    let target = match kind {
        FbKind::AccountPrivacyTech => (None, None, None, None),
        FbKind::ContentWork => (
            Some(uid(0x3333_3300 + n)),
            Some(uid(0x4444_4400 + n)),
            None,
            Some(2),
        ),
        FbKind::ContentComment => (
            Some(uid(0x3333_3300 + n)),
            None,
            Some(uid(0x5555_5500 + n)),
            Some(version.max(2)),
        ),
    };
    FbRecord {
        report: FbReport {
            report_id: report_id(n),
            kind,
            work_id: target.0,
            revision_id: target.1,
            comment_id: target.2,
            observed_version: target.3,
            reason,
            status,
            version,
            created_at: ago(age),
            reporter_id: uid(0x2000 + n),
            details: Some(details.to_owned()).filter(|d| !d.is_empty()),
            history,
        },
        recorded_decisions,
    }
}

fn escalated_by_moderator(version: i64, age: i64, reason: Option<&str>) -> FbHistoryEntry {
    FbHistoryEntry {
        version,
        disposition: FbStatus::Escalated,
        actor_id: MODERATOR_ID.into(),
        actor_label: MODERATOR_NAME.into(),
        moderator_grant_id: Some(MOD_GRANT_ID.into()),
        reason: reason.map(str::to_owned),
        related_decision_version: None,
        created_at: ago(age),
    }
}

pub fn admin_entry(
    version: i64,
    disposition: FbStatus,
    by_viewer: bool,
    age: i64,
    reason: &str,
    related: Option<i64>,
) -> FbHistoryEntry {
    FbHistoryEntry {
        version,
        disposition,
        actor_id: if by_viewer { VIEWER_ID } else { OTHER_ADMIN_ID }.into(),
        actor_label: if by_viewer {
            VIEWER_NAME
        } else {
            OTHER_ADMIN_NAME
        }
        .into(),
        moderator_grant_id: None,
        reason: Some(reason.to_owned()),
        related_decision_version: related,
        created_at: ago(age),
    }
}

/// Nine reports, newest first: five feedback (three waiting), two escalated works, two
/// escalated comments. With five rows a page the inbox has two pages.
pub fn records() -> Vec<FbRecord> {
    vec![
        record(
            9,
            FbKind::AccountPrivacyTech,
            "technical",
            FbStatus::Open,
            1,
            30 * MIN,
            "Trang Nhận xét bị treo khi bấm Gửi trên điện thoại. Đã thử tải lại hai lần, vẫn như vậy.",
            vec![],
            vec![],
        ),
        record(
            8,
            FbKind::AccountPrivacyTech,
            "account",
            FbStatus::Open,
            1,
            55 * MIN,
            "Tôi đổi email nhưng thư xác nhận không tới hộp thư mới.",
            vec![],
            vec![],
        ),
        record(
            7,
            FbKind::ContentComment,
            "harassment",
            FbStatus::Escalated,
            2,
            80 * MIN,
            "Người này liên tục viết nhận xét châm chọc dưới mọi bài của tôi.",
            vec![escalated_by_moderator(
                2,
                70 * MIN,
                Some("Nhận xét nhắm vào một cá nhân cụ thể, cần Admin xem lại quy định."),
            )],
            vec![3],
        ),
        record(
            1,
            FbKind::ContentWork,
            "spam",
            FbStatus::Escalated,
            2,
            2 * HOUR,
            "Thông tin bổ sung",
            vec![escalated_by_moderator(
                2,
                HOUR + 50 * MIN,
                Some("Cần Staff xem thêm"),
            )],
            vec![3],
        ),
        record(
            2,
            FbKind::AccountPrivacyTech,
            "privacy",
            FbStatus::Open,
            1,
            2 * HOUR + 45 * MIN,
            "Xin kiểm tra quyền riêng tư",
            vec![],
            vec![],
        ),
        record(
            6,
            FbKind::ContentWork,
            "policy_violation",
            FbStatus::Escalated,
            2,
            3 * HOUR + 10 * MIN,
            "Bài đăng lại nguyên văn tác phẩm của người khác mà không ghi nguồn.",
            vec![escalated_by_moderator(2, 3 * HOUR, None)],
            vec![2, 4],
        ),
        record(
            5,
            FbKind::AccountPrivacyTech,
            "account",
            FbStatus::Actioned,
            2,
            DAY,
            "Tôi quên mật khẩu và không nhận được thư đặt lại.",
            vec![admin_entry(
                2,
                FbStatus::Actioned,
                true,
                DAY - 2 * HOUR,
                "Đã hướng dẫn đặt lại mật khẩu qua email đã xác minh.",
                None,
            )],
            vec![],
        ),
        record(
            4,
            FbKind::ContentComment,
            "spam",
            FbStatus::Dismissed,
            3,
            DAY + 5 * HOUR,
            "Nhận xét chèn liên kết quảng cáo.",
            vec![
                escalated_by_moderator(
                    2,
                    DAY + 4 * HOUR,
                    Some("Không chắc đây là quảng cáo hay giới thiệu tác phẩm liên quan."),
                ),
                admin_entry(
                    3,
                    FbStatus::Dismissed,
                    false,
                    DAY + 2 * HOUR,
                    "Liên kết dẫn tới tác phẩm cùng tác giả, không phải quảng cáo.",
                    None,
                ),
            ],
            vec![],
        ),
        record(
            3,
            FbKind::AccountPrivacyTech,
            "technical",
            FbStatus::Dismissed,
            2,
            2 * DAY,
            "Ảnh bìa tải lên bị lỗi màu.",
            vec![admin_entry(
                2,
                FbStatus::Dismissed,
                true,
                2 * DAY - HOUR,
                "Không tái hiện được; đã trả lời người gửi để xin thêm ảnh gốc.",
                None,
            )],
            vec![],
        ),
    ]
}
