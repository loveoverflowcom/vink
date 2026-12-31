//! Vink Admin's adapter for provider-owned Staff schemas.

use prost::Message;
use serde::{Serialize, de::DeserializeOwned};

/// The generated files name each other by package path, so the modules follow the packages.
#[allow(clippy::all, dead_code)]
mod vink {
    pub mod product {
        pub mod common {
            pub mod v1 {
                include!("proto/generated/vink.product.common.v1.rs");
            }
        }
        pub mod moderation {
            pub mod v1 {
                include!("proto/generated/vink.product.moderation.v1.rs");
            }
        }
        pub mod writing {
            pub mod v1 {
                include!("proto/generated/vink.product.writing.v1.rs");
            }
        }
    }
    pub mod staff {
        pub mod analytics {
            pub mod v1 {
                include!("proto/generated/vink.staff.analytics.v1.rs");
            }
        }
        pub mod auth {
            pub mod v1 {
                include!("proto/generated/vink.staff.auth.v1.rs");
            }
        }
        pub mod common {
            pub mod v1 {
                include!("proto/generated/vink.staff.common.v1.rs");
            }
        }
        pub mod moderation {
            pub mod v1 {
                include!("proto/generated/vink.staff.moderation.v1.rs");
            }
        }
        pub mod reports {
            pub mod v1 {
                include!("proto/generated/vink.staff.reports.v1.rs");
            }
        }
    }
}

pub(crate) use vink::product as shared;
pub(super) use vink::staff::common::v1 as common;
pub(crate) use vink::staff::{
    analytics::v1 as analytics, auth::v1 as auth, moderation::v1 as moderation,
    reports::v1 as reports,
};

#[allow(dead_code)]
pub(crate) mod operations {
    include!("proto/generated/operations.rs");
}

pub(super) fn use_protobuf() -> bool {
    let override_value = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| {
            document
                .query_selector("meta[name='vink-api-codec']")
                .ok()
                .flatten()
        })
        .and_then(|element| element.get_attribute("content"));
    !override_value.is_some_and(|value| value.trim().eq_ignore_ascii_case("json"))
}

pub(crate) trait Encode: Serialize {
    fn encode(&self) -> Vec<u8>;
}

pub(crate) trait Decode: DeserializeOwned {
    fn decode(status: u16, bytes: &[u8]) -> Option<Self>;
}

impl Encode for () {
    fn encode(&self) -> Vec<u8> {
        Vec::new()
    }
}

impl Decode for () {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let _ = common::Empty::decode(bytes).ok()?;
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        analytics, common, moderation as staff, reports, shared::moderation::v1 as review,
    };
    use prost::Message;

    fn fixture<T: Message + Default>(name: &str) -> T {
        let bytes = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../services/vink-app/contracts/http/v1/fixtures")
                .join(format!("{name}.pb")),
        )
        .unwrap();
        let value = T::decode(bytes.as_slice()).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(value.encode_to_vec(), bytes, "{name}");
        value
    }

    #[test]
    fn receives_staff_directory_groups_and_seats() {
        let members = fixture::<staff::MemberPage>("staff.members.page");
        assert!(members.items[0].is_moderator);
        assert!(members.items[0].appointment_expires_at.is_none());
        let member = fixture::<staff::Member>("staff.member");
        assert_eq!(members.items, [member]);
        assert!(members.items[0].avatar.is_some());
        let deleted = fixture::<staff::Member>("staff.member.deleted");
        assert!(deleted.handle.is_none() && deleted.avatar.is_none());
        let group = fixture::<staff::Group>("staff.moderation.group");
        let groups = fixture::<staff::Groups>("staff.moderation.groups");
        assert_eq!(groups.items, [group]);
        assert!(
            !fixture::<staff::Seats>("staff.admin_seats")
                .items
                .is_empty()
        );
        assert!(
            !fixture::<staff::Grants>("staff.moderation.grants")
                .items
                .is_empty()
        );
        fixture::<staff::AppointmentTerm>("staff.moderator.term.request");
        fixture::<staff::AppointmentId>("staff.moderator.appointed");
        fixture::<staff::Reason>("staff.moderator.revoke.request");
        fixture::<staff::SeatAdd>("staff.seat.add.request");
        assert!(
            fixture::<staff::SeatRemove>("staff.seat.remove.request").confirm_last_seat_revocation
        );
        fixture::<staff::GroupName>("staff.moderation.group.create.request");
        fixture::<staff::GroupId>("staff.moderation.group.created");
        fixture::<staff::GroupMember>("staff.moderation.group.member.request");
    }

    #[test]
    fn receives_staff_moderation_and_editorial_resources() {
        fixture::<review::WorkPostReview>("moderation.work.post_review");
        fixture::<review::UnpublishWorkRequest>("moderation.unpublish.request");
        fixture::<review::UnpublishedWork>("moderation.unpublish.response");
        fixture::<review::CommentPostReview>("moderation.comment.post_review");
        for action in ["hide", "restore"] {
            fixture::<review::PostCommentReviewRequest>(&format!("moderation.{action}.request"));
            fixture::<review::ModerationDecision>(&format!("moderation.{action}.response"));
        }
        let queue = fixture::<review::WorkModerationQueue>("staff.moderation.works.queue");
        assert_eq!(queue.items[0].author_standing.as_deref(), Some("suspended"));
        fixture::<review::WorkModerationPage>("moderation.works.page");
        fixture::<review::CaseOpened>("moderation.work_case.opened");
        fixture::<review::CaseDetail>("moderation.work_case.detail");
        fixture::<review::CaseExpectedVersionRequest>(
            "moderation.work_case.expected_version.request",
        );
        fixture::<review::CaseStatus>("moderation.work_case.status");
        fixture::<review::AddCaseNoteRequest>("moderation.work_case.note.request");
        fixture::<review::ConcludeCaseRequest>("moderation.work_case.conclude.request");
        fixture::<review::ConcludeCaseOutcome>("moderation.work_case.conclude.response");
        fixture::<review::CommentModerationQueue>("moderation.queue");
        fixture::<review::ModerationDecisionRequest>("moderation.decision.request");
        fixture::<review::ModerationDecision>("moderation.decision.response");
        fixture::<staff::TakeoverRequest>("staff.moderation.takeover.request");
        fixture::<staff::CreateGrantRequest>("staff.moderation.grants.create.request");
        let expected =
            fixture::<common::ErrorEnvelope>("staff.error.moderator_appointment_required");
        assert_eq!(expected.error.unwrap().code, "validation_failed");
        fixture::<staff::Appeals>("moderation.appeals.queue");
        fixture::<staff::AppealPage>("moderation.appeals.page");
        fixture::<staff::AppealDetail>("moderation.appeal.detail");
        fixture::<staff::ConcludeAppeal>("moderation.appeal.conclude.request");
        fixture::<staff::Appeal>("moderation.appeal.conclude.response");
        for subject in ["work", "comment"] {
            let history = fixture::<staff::History>(&format!("moderation.history.{subject}"));
            assert!(!history.events.is_empty());
        }
        for state in ["hidden", "visible"] {
            let comment =
                fixture::<staff::StaffComment>(&format!("staff.moderation.comment.{state}"));
            assert_eq!(comment.state, state);
            assert!(comment.author.is_some() && comment.work_author.is_some());
        }
        fixture::<staff::CorrectWork>("moderation.correction.request");
        fixture::<staff::WorkCorrection>("moderation.correction.response");
    }

    #[test]
    fn receives_staff_only_reports_system_and_refusals() {
        for lane in ["feedback", "escalated"] {
            let prefix = format!("reports.staff.{lane}");
            let queue = fixture::<reports::ReportQueue>(&format!("{prefix}.page"));
            let detail = fixture::<reports::ReportDetail>(&format!("{prefix}.detail"));
            assert_eq!(detail.report.as_ref(), queue.items.first());
            if lane == "feedback" {
                assert!(queue.items[0].target.is_none());
                assert!(detail.report.as_ref().unwrap().target.is_none());
            } else {
                let target = queue.items[0].target.as_ref().unwrap();
                assert_eq!(target.work_title.as_deref(), Some("[Mẫu] Mưa trên phố cũ"));
                assert_eq!(target.work_title_matches_reported_revision, Some(true));
                assert!(target.work_author.is_some());
                assert_eq!(
                    target.work_state(),
                    reports::WorkTargetState::ReportedRevisionPublic
                );
                assert_eq!(
                    target.work_public_path.as_deref(),
                    Some("/w/33333333-3333-4333-8333-333333333333/mau-mua-tren-pho-cu")
                );
                assert!(target.comment_state.is_none());
                assert!(target.comment_author.is_none());
            }
            assert!(!detail.staff.unwrap().reporter_id.is_empty());
            let cmd =
                fixture::<reports::ResolveReportRequest>(&format!("{prefix}.resolve.request"));
            let settled =
                fixture::<reports::ReportResolution>(&format!("{prefix}.resolve.response"));
            assert_eq!(
                Some(settled.version),
                cmd.expected_version.map(|version| version + 1)
            );
        }
        fixture::<staff::AuditPage>("staff.system.audit");
        fixture::<staff::SystemStatus>("staff.system.status");
        fixture::<staff::AutomationState>("staff.automation.response");
        fixture::<staff::AutomationState>("staff.automation.paused");
        fixture::<staff::AutomationChange>("staff.automation.pause.request");
        fixture::<staff::AutomationChange>("staff.automation.policy.request");
        for code in [
            "invalid_credentials",
            "code_rejected",
            "staff_ineligible",
            "dependency_unavailable",
            "reauthentication_required",
            "unauthenticated",
            "not_found",
            "moderator_recused",
            "author_suspended",
            "report_version_stale",
            "report_decision_mismatch",
            "report_content_changed_ineligible",
            "last_seat_confirmation_required",
        ] {
            let refusal = fixture::<common::ErrorEnvelope>(&format!("staff.error.{code}"));
            assert_eq!(refusal.error.unwrap().code, code);
        }
    }

    /// #1029: the overview decodes from the provider's bytes; the page itself is #1030, the group
    /// rows and the content block #1031, the responses block and its Top rows #1032.
    #[test]
    fn receives_the_staff_analytics_overview() {
        let overview = fixture::<analytics::Overview>("staff.analytics.overview");
        assert_eq!(overview.period(), analytics::Period::Last7Days);
        let views = overview.views.unwrap();
        let site = views.site.unwrap();
        assert_eq!(site.status.unwrap().state(), analytics::State::Observed);
        assert_eq!(site.value, Some(665));
        let kinds: Vec<_> = views
            .by_form
            .unwrap()
            .groups
            .iter()
            .map(|row| (row.kind(), row.views.as_ref().and_then(|c| c.value)))
            .collect();
        assert_eq!(
            kinds,
            [
                (analytics::GroupKind::Tag, Some(353)),
                (analytics::GroupKind::Unclassified, Some(180)),
                (analytics::GroupKind::Hidden, Some(132)),
            ]
        );
        let content = overview.content.unwrap();
        assert_eq!(content.new_works.unwrap().value, Some(12));
        assert_eq!(content.excluded_works.unwrap().value, Some(3));
        let responses = overview.responses.unwrap();
        let roots = responses.root_comments.unwrap();
        assert_eq!(roots.status.unwrap().state(), analytics::State::Observed);
        assert_eq!(roots.value, Some(21));
        let top: Vec<_> = responses
            .top_commented
            .unwrap()
            .top
            .iter()
            .map(|row| (row.rank, row.value, row.root_comments, row.replies))
            .collect();
        assert_eq!(top, [(1, 13, Some(4), Some(9))]);
        let accounts = overview.members.unwrap().new_accounts.unwrap();
        assert_eq!(accounts.status.unwrap().state(), analytics::State::Observed);
        assert_eq!(accounts.value, Some(14));
        assert!(overview.traffic.unwrap().dashboard_url.is_some());
    }
}
