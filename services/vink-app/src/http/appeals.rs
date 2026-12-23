//! HTTP contract for work appeals. All responses are private/no-store, including refusals.
use super::contract::AppealDto;
use axum::{
    Router,
    extract::{Path, RawQuery, State},
    http::{HeaderValue, header},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use tower_http::set_header::SetResponseHeaderLayer;

use super::auth::staff::{SensitiveOperation, StaffAdmin};
use super::proto::{OwnAppeals, publication_pb, rfc3339, vink::staff::moderation::v1 as staff_pb};
use super::wire::{FromProto, ToProto, WireBody, WireBodyRejection, Wired, required};
use super::{Actor, ApiError, AppState};
use crate::domain::document::DocumentData;
use crate::domain::ids::{AppealId, RevisionId, WorkId};
use crate::domain::moderation::appeal::AppealVerdict;
use crate::domain::moderation::{DecisionReason, DecisionVersion};
use crate::persistence::appeals::{self, AppealRecord};

impl From<AppealRecord> for AppealDto {
    fn from(a: AppealRecord) -> Self {
        Self {
            id: a.id.to_string(),
            work_id: a.work_id.to_string(),
            revision_id: a.revision_id.to_string(),
            decision_version: a.decision_version,
            state: a.state,
            notice: "not_sent",
            resolution_reason: a.resolution_reason,
            author_reason: a.author_reason,
            resulting_decision_version: a.resulting_decision_version,
            created_at: a.created_at,
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileRequest {
    expected_decision_version: i64,
    author_reason: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConcludeRequest {
    expected_decision_version: i64,
    verdict: String,
    reason: String,
}
#[derive(Serialize)]
struct FiledDto {
    appeal: AppealDto,
    replayed: bool,
}

impl FromProto for FileRequest {
    type Proto = publication_pb::FileAppealRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            expected_decision_version: required(
                pb.expected_decision_version,
                "expected_decision_version",
            )?,
            author_reason: pb.author_reason,
        })
    }
}

impl ToProto for FiledDto {
    type Proto = publication_pb::FiledAppeal;
    fn to_proto(&self) -> Self::Proto {
        publication_pb::FiledAppeal {
            appeal: Some((&self.appeal).into()),
            replayed: self.replayed,
        }
    }
}
#[derive(Serialize)]
struct DetailDto {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    images: Vec<super::work_images::DraftImage>,
    appeal: AppealDto,
    title: String,
    document: DocumentData,
}

fn version(n: i64) -> Result<DecisionVersion, ApiError> {
    DecisionVersion::new(n).ok_or(ApiError::Validation {
        field: "expected_decision_version",
        message: "must be positive".into(),
    })
}
fn invalid_json() -> ApiError {
    ApiError::Validation {
        field: "body",
        message: "invalid JSON request".into(),
    }
}
fn body<T>(body: Result<WireBody<T>, WireBodyRejection>) -> Result<T, ApiError> {
    match body {
        Ok(WireBody(value)) => Ok(value),
        Err(WireBodyRejection::Json(_)) => Err(invalid_json()),
        Err(WireBodyRejection::Api(error)) => Err(error),
    }
}
pub(super) fn product_routes() -> Router<AppState> {
    Router::new()
        .route("/works/{work}/revisions/{revision}/appeals", post(file))
        .route("/works/{work}/appeals", get(own))
        .route_layer(axum::middleware::from_fn(super::wire::negotiate))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

pub(super) fn staff_routes() -> Router<AppState> {
    Router::new()
        .route("/moderation/appeals", get(queue))
        .route("/moderation/appeals/page", get(queue_page))
        .route("/moderation/appeals/{id}", get(detail))
        .route(
            "/moderation/appeals/{id}/images/{asset_id}/content",
            get(appeal_image),
        )
        .route("/moderation/appeals/{id}/conclude", post(conclude))
}
async fn file(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path((work, revision)): Path<(String, String)>,
    request: Result<WireBody<FileRequest>, WireBodyRejection>,
) -> Result<Wired<FiledDto>, ApiError> {
    let actor = actor.ok_or(ApiError::Unauthenticated)?;
    let request = match request {
        Ok(WireBody(request)) => request,
        // The historical JSON refusal; a Protobuf refusal names its own field.
        Err(WireBodyRejection::Json(_)) => return Err(invalid_json()),
        Err(WireBodyRejection::Api(error)) => return Err(error),
    };
    let (appeal, replayed) = appeals::file(
        state.vink.store().pool(),
        actor,
        WorkId::parse(&work).ok_or(ApiError::NotFound)?,
        RevisionId::parse(&revision).ok_or(ApiError::NotFound)?,
        version(request.expected_decision_version)?,
        request.author_reason.as_deref(),
    )
    .await?;
    Ok(Wired(FiledDto {
        appeal: appeal.into(),
        replayed,
    }))
}
async fn own(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(work): Path<String>,
) -> Result<Wired<OwnAppeals>, ApiError> {
    let records = appeals::list_own(
        state.vink.store().pool(),
        actor.ok_or(ApiError::Unauthenticated)?,
        WorkId::parse(&work).ok_or(ApiError::NotFound)?,
    )
    .await?;
    Ok(Wired(OwnAppeals(
        records.into_iter().map(Into::into).collect(),
    )))
}
async fn queue(
    State(state): State<AppState>,
    StaffAdmin {
        principal: actor, ..
    }: StaffAdmin,
    raw: RawQuery,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let q = super::moderation_queue::query(
        actor,
        crate::domain::moderation_queue::QueueKind::Appeals,
        raw,
    )?;
    let size = q.size();
    let page = load_page(&state, actor, &q).await?;
    let headers = super::moderation_queue::legacy_link_headers(
        page.next_cursor.as_deref(),
        "/api/v1/staff/moderation/appeals",
        size,
    );
    Ok((headers, Wired(page.items)))
}
async fn queue_page(
    State(state): State<AppState>,
    StaffAdmin {
        principal: actor, ..
    }: StaffAdmin,
    raw: RawQuery,
) -> Result<Wired<super::moderation_queue::QueuePage<AppealDto>>, ApiError> {
    let q = super::moderation_queue::query(
        actor,
        crate::domain::moderation_queue::QueueKind::Appeals,
        raw,
    )?;
    Ok(Wired(load_page(&state, actor, &q).await?))
}
async fn load_page(
    state: &AppState,
    actor: crate::domain::ids::PrincipalId,
    q: &crate::domain::moderation_queue::QueueQuery,
) -> Result<super::moderation_queue::QueuePage<AppealDto>, ApiError> {
    let mut rows = appeals::list_open(state.vink.store().pool(), actor, q).await?;
    let more = rows.len() > q.size();
    rows.truncate(q.size());
    let next_cursor = more
        .then(|| rows.last().map(|a| q.cursor_after(a.created_at, a.id)))
        .flatten();
    Ok(super::moderation_queue::QueuePage {
        authority_key: q.authority_key(true, &[]),
        items: rows.into_iter().map(Into::into).collect(),
        next_cursor,
    })
}

async fn appeal_image(
    State(state): State<AppState>,
    admin: StaffAdmin,
    Path((id, asset)): Path<(String, String)>,
    request: axum::extract::Request,
) -> Result<axum::response::Response, ApiError> {
    super::work_images::ReadScope::Appeal(
        admin.principal,
        AppealId::parse(&id).ok_or(ApiError::NotFound)?,
    )
    .read(state, &asset, request)
    .await
}

async fn detail(
    State(state): State<AppState>,
    StaffAdmin {
        principal: actor, ..
    }: StaffAdmin,
    Path(raw): Path<String>,
) -> Result<Wired<DetailDto>, ApiError> {
    let (appeal, title, document, images) = appeals::detail(
        state.vink.store().pool(),
        actor,
        AppealId::parse(&raw).ok_or(ApiError::NotFound)?,
    )
    .await?;
    Ok(Wired(DetailDto {
        images: images.links().map(Into::into).collect(),
        appeal: appeal.into(),
        title,
        document,
    }))
}
async fn conclude(
    State(state): State<AppState>,
    admin @ StaffAdmin {
        principal: actor, ..
    }: StaffAdmin,
    Path(raw): Path<String>,
    request: Result<WireBody<ConcludeRequest>, WireBodyRejection>,
) -> Result<Wired<AppealDto>, ApiError> {
    admin.require_recent_authentication(
        SensitiveOperation::AppealConclusion,
        time::OffsetDateTime::now_utc(),
    )?;
    let request = body(request)?;
    let verdict = match request.verdict.as_str() {
        "uphold" => AppealVerdict::Uphold,
        "reverse" => AppealVerdict::Reverse,
        _ => {
            return Err(ApiError::Validation {
                field: "verdict",
                message: "expected uphold or reverse".into(),
            });
        }
    };
    let reason = DecisionReason::parse(&request.reason).map_err(|e| ApiError::Validation {
        field: "reason",
        message: e.to_string(),
    })?;
    Ok(Wired(
        appeals::conclude(
            state.vink.store().pool(),
            actor,
            AppealId::parse(&raw).ok_or(ApiError::NotFound)?,
            version(request.expected_decision_version)?,
            verdict,
            reason,
        )
        .await?
        .into(),
    ))
}

impl FromProto for ConcludeRequest {
    type Proto = staff_pb::ConcludeAppeal;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        let verdict = match staff_pb::AppealVerdict::try_from(value.verdict) {
            Ok(staff_pb::AppealVerdict::Uphold) => "uphold",
            Ok(staff_pb::AppealVerdict::Reverse) => "reverse",
            _ => {
                return Err(ApiError::Validation {
                    field: "verdict",
                    message: "expected uphold or reverse".into(),
                });
            }
        };
        Ok(Self {
            expected_decision_version: required(
                value.expected_decision_version,
                "expected_decision_version",
            )?,
            verdict: verdict.into(),
            reason: required(value.reason, "reason")?,
        })
    }
}

impl ToProto for AppealDto {
    type Proto = staff_pb::Appeal;

    fn to_proto(&self) -> Self::Proto {
        staff_pb::Appeal {
            id: self.id.clone(),
            work_id: self.work_id.clone(),
            revision_id: self.revision_id.clone(),
            decision_version: self.decision_version,
            state: self.state.clone(),
            notice: self.notice.into(),
            resolution_reason: self.resolution_reason.clone(),
            author_reason: self.author_reason.clone(),
            resulting_decision_version: self.resulting_decision_version,
            created_at: rfc3339(self.created_at),
        }
    }
}

impl ToProto for Vec<AppealDto> {
    type Proto = staff_pb::Appeals;

    fn to_proto(&self) -> Self::Proto {
        staff_pb::Appeals {
            items: self.iter().map(ToProto::to_proto).collect(),
        }
    }
}

impl ToProto for super::moderation_queue::QueuePage<AppealDto> {
    type Proto = staff_pb::AppealPage;

    fn to_proto(&self) -> Self::Proto {
        staff_pb::AppealPage {
            authority_key: self.authority_key.clone(),
            items: self.items.iter().map(ToProto::to_proto).collect(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

impl ToProto for DetailDto {
    type Proto = staff_pb::AppealDetail;

    fn to_proto(&self) -> Self::Proto {
        staff_pb::AppealDetail {
            images: self
                .images
                .iter()
                .filter_map(|linked| {
                    let image = linked.image.as_ref()?;
                    Some(staff_pb::EditorialImage {
                        asset_id: linked.asset_id.clone(),
                        width: image.width,
                        height: image.height,
                    })
                })
                .collect(),
            appeal: Some(self.appeal.to_proto()),
            title: self.title.clone(),
            document: Some(staff_pb::EditorialDocument {
                format: self.document.format.clone(),
                source: self.document.source.clone(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, from_str, to_value};
    use time::macros::datetime;

    fn sample_appeal() -> AppealDto {
        AppealDto {
            id: "0192f400-0000-7000-8000-000000000099".into(),
            work_id: "0192f400-0000-7000-8000-000000000010".into(),
            revision_id: "0192f400-0000-7000-8000-000000000011".into(),
            decision_version: 2,
            state: "open".into(),
            notice: "not_sent",
            resolution_reason: None,
            author_reason: None,
            resulting_decision_version: None,
            created_at: datetime!(2026-11-12 00:00 UTC),
        }
    }

    #[test]
    fn staff_appeal_resources_match_admin_fixtures() {
        let queue = to_value([sample_appeal()]).unwrap();
        let expected: Value = from_str(include_str!(
            "../../contracts/http/v1/fixtures/moderation.appeals.queue.json"
        ))
        .unwrap();
        assert_eq!(queue, expected);

        let paged = super::super::moderation_queue::QueuePage {
            items: vec![sample_appeal()],
            next_cursor: None,
            authority_key: "c4f9059bf0769b555dc612165be844550f91e70aab018bb210eb42c946da05e0"
                .into(),
        };
        let expected: Value = from_str(include_str!(
            "../../contracts/http/v1/fixtures/moderation.appeals.page.json"
        ))
        .unwrap();
        assert_eq!(to_value(paged).unwrap(), expected);

        let mut appeal = sample_appeal();
        appeal.author_reason = Some("Xin đọc lại đoạn đã gửi.".into());
        let detail = DetailDto {
            images: vec![],
            appeal,
            title: "Bản gửi duyệt".into(),
            document: DocumentData {
                format: "default".into(),
                source: "Nội dung bản gửi duyệt.".into(),
            },
        };
        let expected: Value = from_str(include_str!(
            "../../contracts/http/v1/fixtures/moderation.appeal.detail.json"
        ))
        .unwrap();
        assert_eq!(to_value(&detail).unwrap(), expected);

        let request: ConcludeRequest = from_str(include_str!(
            "../../contracts/http/v1/fixtures/moderation.appeal.conclude.request.json"
        ))
        .unwrap();
        assert_eq!(request.verdict, "reverse");
        let mut concluded = detail.appeal;
        assert_eq!(
            concluded.decision_version,
            request.expected_decision_version
        );
        concluded.state = "reversed".into();
        concluded.resolution_reason = Some(request.reason);
        concluded.resulting_decision_version = Some(request.expected_decision_version + 1);
        let expected: Value = from_str(include_str!(
            "../../contracts/http/v1/fixtures/moderation.appeal.conclude.response.json"
        ))
        .unwrap();
        assert_eq!(to_value(concluded).unwrap(), expected);
    }
}

#[cfg(test)]
mod proto_tests {
    use super::*;

    /// Epic #884 PR 04: the filing receipt in Protobuf carries the appeal the JSON fixture names.
    #[test]
    fn filed_appeal_has_a_protobuf_fixture() {
        let json = crate::http::proto_fixtures::json_fixture("appeal.open.json");
        let appeal = AppealDto {
            id: "0192f400-0000-7000-8000-000000000099".into(),
            work_id: "0192f400-0000-7000-8000-000000000010".into(),
            revision_id: "0192f400-0000-7000-8000-000000000011".into(),
            decision_version: 2,
            state: "open".into(),
            notice: "not_sent",
            resolution_reason: None,
            author_reason: None,
            resulting_decision_version: None,
            created_at: time::macros::datetime!(2026-11-12 00:00 UTC),
        };
        assert_eq!(serde_json::to_value(&appeal).unwrap(), json);
        crate::http::proto_fixtures::assert_pb(
            "appeal.filed.pb",
            &FiledDto {
                appeal,
                replayed: false,
            },
        );
        let request = crate::http::wire::decode_proto::<FileRequest>(
            &std::fs::read(crate::http::proto_fixtures::dir().join("appeal.file.request.pb"))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(request.expected_decision_version, 2);
        assert_eq!(
            request.author_reason.as_deref(),
            Some("Xin xem lại đoạn đã gửi.")
        );
    }
}
