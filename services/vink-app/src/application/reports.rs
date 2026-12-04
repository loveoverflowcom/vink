use time::OffsetDateTime;
use uuid::Uuid;

use super::{Vink, moderation::ModerationActionError};
use crate::domain::{
    abuse::Network,
    ids::PrincipalId,
    reports::{ReportReviewer, Resolution, Submission},
};

pub(crate) struct ReportSummary {
    pub(crate) id: Uuid,
    pub(crate) kind: String,
    pub(crate) work_id: Option<Uuid>,
    pub(crate) revision_id: Option<Uuid>,
    pub(crate) comment_id: Option<Uuid>,
    pub(crate) observed_version: Option<i64>,
    pub(crate) reason: String,
    pub(crate) status: String,
    pub(crate) version: i64,
    pub(crate) created_at: OffsetDateTime,
}

pub(crate) struct ReportDetail {
    pub(crate) summary: ReportSummary,
    pub(crate) staff: Option<StaffReportDetail>,
}

pub(crate) struct StaffReportDetail {
    pub(crate) reporter_id: Uuid,
    pub(crate) details: Option<String>,
    pub(crate) history: Vec<ReportEvent>,
}

pub(crate) struct ReportEvent {
    pub(crate) version: i64,
    pub(crate) disposition: String,
    pub(crate) actor_id: Uuid,
    pub(crate) moderator_grant_id: Option<Uuid>,
    pub(crate) reason: String,
    pub(crate) related_decision_version: Option<i64>,
    pub(crate) created_at: OffsetDateTime,
}

pub(crate) trait ReportStore {
    async fn submit_report(
        &self,
        principal: PrincipalId,
        network: Network,
        submission: Submission,
    ) -> Result<Uuid, ModerationActionError>;

    async fn report_queue(
        &self,
        reviewer: ReportReviewer,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<ReportSummary>, ModerationActionError>;

    async fn report_detail(
        &self,
        reviewer: ReportReviewer,
        id: Uuid,
    ) -> Result<ReportDetail, ModerationActionError>;

    async fn resolve_report(
        &self,
        reviewer: ReportReviewer,
        id: Uuid,
        resolution: Resolution,
    ) -> Result<i64, ModerationActionError>;
}

impl<S> Vink<S> {
    pub(crate) async fn submit_report(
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

    pub(crate) async fn report_queue(
        &self,
        reviewer: ReportReviewer,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<ReportSummary>, ModerationActionError>
    where
        S: ReportStore,
    {
        self.store().report_queue(reviewer, after, limit).await
    }

    pub(crate) async fn report_detail(
        &self,
        reviewer: ReportReviewer,
        id: Uuid,
    ) -> Result<ReportDetail, ModerationActionError>
    where
        S: ReportStore,
    {
        self.store().report_detail(reviewer, id).await
    }

    pub(crate) async fn resolve_report(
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
