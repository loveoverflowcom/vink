//! Moderator calls for submitted works (#1298). A lost answer is `Network`: the page reads the
//! case again and never resends by itself.
use super::{ApiError, DISCUSSION_ID, product_get, product_send};
use crate::contract::proto::operations as op;
use crate::contract::work_cases::{
    AddWorkCaseNote, ConcludeWorkCase, WorkCaseDetail, WorkCaseOutcome, WorkCasePage,
    WorkCaseStatus, WorkCaseVersion,
};
use percent_encoding::utf8_percent_encode;

fn case_path(id: &str) -> String {
    format!(
        "/api/v1/moderation/works/cases/{}",
        utf8_percent_encode(id, &DISCUSSION_ID)
    )
}

/// The bytes of one image linked to the exact submitted revision of this case.
pub(crate) fn image_path(id: &str, asset: &str) -> String {
    format!(
        "{}/images/{}/content",
        case_path(id),
        utf8_percent_encode(asset, &DISCUSSION_ID)
    )
}

pub(crate) async fn page(cursor: Option<&str>) -> Result<WorkCasePage, ApiError> {
    let mut path = "/api/v1/moderation/works/queue/page".to_owned();
    if let Some(cursor) = cursor {
        path.push_str("?cursor=");
        path.push_str(&utf8_percent_encode(cursor, &DISCUSSION_ID).to_string());
    }
    product_get(&op::PRODUCT_MODERATION_LIST_WORK_MODERATION_PAGE, &path).await
}

pub(crate) async fn detail(id: &str) -> Result<WorkCaseDetail, ApiError> {
    product_get(
        &op::PRODUCT_MODERATION_GET_WORK_MODERATION_CASE,
        &case_path(id),
    )
    .await
}

pub(crate) async fn claim(id: &str, version: i64) -> Result<WorkCaseStatus, ApiError> {
    let body = WorkCaseVersion {
        expected_version: version,
    };
    let path = format!("{}/claim", case_path(id));
    product_send(
        &op::PRODUCT_MODERATION_CLAIM_WORK_MODERATION_CASE,
        &path,
        &body,
    )
    .await
}

pub(crate) async fn release(id: &str, version: i64) -> Result<WorkCaseStatus, ApiError> {
    let body = WorkCaseVersion {
        expected_version: version,
    };
    let path = format!("{}/release", case_path(id));
    product_send(
        &op::PRODUCT_MODERATION_RELEASE_WORK_MODERATION_CASE,
        &path,
        &body,
    )
    .await
}

pub(crate) async fn escalate(id: &str, version: i64) -> Result<WorkCaseStatus, ApiError> {
    let body = WorkCaseVersion {
        expected_version: version,
    };
    let path = format!("{}/escalate", case_path(id));
    product_send(
        &op::PRODUCT_MODERATION_ESCALATE_WORK_MODERATION_CASE,
        &path,
        &body,
    )
    .await
}

pub(crate) async fn note(id: &str, body: &AddWorkCaseNote) -> Result<WorkCaseStatus, ApiError> {
    let path = format!("{}/note", case_path(id));
    product_send(
        &op::PRODUCT_MODERATION_ADD_WORK_MODERATION_CASE_NOTE,
        &path,
        body,
    )
    .await
}

pub(crate) async fn conclude(
    id: &str,
    body: &ConcludeWorkCase,
) -> Result<WorkCaseOutcome, ApiError> {
    let path = format!("{}/conclude", case_path(id));
    product_send(
        &op::PRODUCT_MODERATION_CONCLUDE_WORK_MODERATION_CASE,
        &path,
        body,
    )
    .await
}
