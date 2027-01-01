use time::OffsetDateTime;
use uuid::Uuid;

use super::{
    Vink,
    moderation::{ModerationActionError, StaffPerson},
};
use crate::domain::{
    abuse::Network,
    ids::PrincipalId,
    reports::{
        AllowedStaffDisposition, CommentTargetState, ReportReviewer, Resolution, Submission,
        WorkTargetState,
    },
};

pub struct ReportTarget {
    pub work_title: Option<String>,
    pub work_title_matches_reported_revision: Option<bool>,
    pub work_author: Option<StaffPerson>,
    pub comment_author: Option<StaffPerson>,
    pub work_state: Option<WorkTargetState>,
    pub comment_state: Option<CommentTargetState>,
    pub public_work_is_readable: bool,
    pub public_work_title: Option<String>,
}

pub struct ReportSummary {
    pub id: Uuid,
    pub kind: String,
    pub work_id: Option<Uuid>,
    pub revision_id: Option<Uuid>,
    pub comment_id: Option<Uuid>,
    pub observed_version: Option<i64>,
    pub reason: String,
    pub status: String,
    pub version: i64,
    pub created_at: OffsetDateTime,
    pub target: Option<ReportTarget>,
}

pub struct ReportDetail {
    pub summary: ReportSummary,
    pub staff: Option<StaffReportDetail>,
}

pub struct EligibleDecision {
    pub decision_version: i64,
    pub action: String,
    pub actor_id: Option<Uuid>,
    pub actor: Option<StaffPerson>,
    pub actor_role: Option<String>,
    pub occurred_at: OffsetDateTime,
}

pub struct ReportResolutionOptions {
    pub allowed_dispositions: Vec<AllowedStaffDisposition>,
    pub eligible_decisions: Vec<EligibleDecision>,
}

/// Exact stored state in the escalated lane. A pending report has already left Product.
#[derive(Clone, Copy)]
pub enum EscalatedStatus {
    Escalated,
    Actioned,
    Dismissed,
    ContentChanged,
}

pub struct StaffReportDetail {
    pub new_revision_published_at: Option<OffsetDateTime>,
    pub reporter_id: Uuid,
    pub reporter: Option<StaffPerson>,
    pub details: Option<String>,
    pub history: Vec<ReportEvent>,
    pub resolution_options: ReportResolutionOptions,
}

pub struct ReportEvent {
    pub version: i64,
    pub disposition: String,
    pub actor_id: Uuid,
    pub actor: Option<StaffPerson>,
    pub moderator_grant_id: Option<Uuid>,
    pub reason: String,
    pub related_decision_version: Option<i64>,
    pub created_at: OffsetDateTime,
}

pub trait ReportStore: Send + Sync {
    fn submit_report(
        &self,
        principal: PrincipalId,
        network: Network,
        submission: Submission,
    ) -> impl std::future::Future<Output = Result<Uuid, ModerationActionError>> + Send;

    fn report_queue(
        &self,
        reviewer: ReportReviewer,
        status: Option<EscalatedStatus>,
        after: Option<Uuid>,
        limit: i64,
    ) -> impl std::future::Future<Output = Result<Vec<ReportSummary>, ModerationActionError>> + Send;

    fn report_detail(
        &self,
        reviewer: ReportReviewer,
        id: Uuid,
    ) -> impl std::future::Future<Output = Result<ReportDetail, ModerationActionError>> + Send;

    fn resolve_report(
        &self,
        reviewer: ReportReviewer,
        id: Uuid,
        resolution: Resolution,
    ) -> impl std::future::Future<Output = Result<i64, ModerationActionError>> + Send;
}

impl<S> Vink<S> {
    pub async fn submit_report(
        &self,
        principal: PrincipalId,
        network: Network,
        submission: Submission,
    ) -> Result<Uuid, ModerationActionError>
    where
        S: ReportStore,
    {
        self.store()
            .submit_report(principal, network, submission)
            .await
    }

    pub async fn report_queue(
        &self,
        reviewer: ReportReviewer,
        status: Option<EscalatedStatus>,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<ReportSummary>, ModerationActionError>
    where
        S: ReportStore,
    {
        self.store()
            .report_queue(reviewer, status, after, limit)
            .await
    }

    pub async fn report_detail(
        &self,
        reviewer: ReportReviewer,
        id: Uuid,
    ) -> Result<ReportDetail, ModerationActionError>
    where
        S: ReportStore,
    {
        self.store().report_detail(reviewer, id).await
    }

    pub async fn resolve_report(
        &self,
        reviewer: ReportReviewer,
        id: Uuid,
        resolution: Resolution,
    ) -> Result<i64, ModerationActionError>
    where
        S: ReportStore,
    {
        if resolution.expected_version < 1 {
            return Err(ModerationActionError::ValidationFailed("expected_version"));
        }
        self.store().resolve_report(reviewer, id, resolution).await
    }
}
