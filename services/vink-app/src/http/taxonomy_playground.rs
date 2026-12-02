//! Same-origin scratch API. Membership and standing are checked again by the write transaction.
use super::{Actor, ApiError, AppState};
use crate::application::classification::{ClassificationAuthority, OverrideError, OverrideTag};
use crate::domain::ids::PrincipalId;
use crate::domain::taxonomy::OverrideKind;
use crate::persistence::taxonomy_jobs::{self as jobs, Run, Snapshot};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::get,
};
use serde::Deserialize;
use uuid::Uuid;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/internal/taxonomy", get(fixtures))
        .route("/internal/taxonomy/{revision}", get(snapshot).post(run))
        .route(
            "/internal/taxonomy/{revision}/override",
            axum::routing::post(change),
        )
        .layer(axum::extract::DefaultBodyLimit::max(2048))
}
fn principal(actor: Actor) -> Result<PrincipalId, ApiError> {
    actor.0.ok_or(ApiError::Unauthenticated)
}
fn error(error: jobs::Error) -> ApiError {
    match error {
        jobs::Error::Denied => ApiError::Forbidden,
        jobs::Error::Storage => ApiError::DependencyUnavailable,
        jobs::Error::Conflict => ApiError::KeyReused,
        jobs::Error::Invalid => ApiError::Validation {
            field: "scenario",
            message: "invalid scenario or child list".into(),
        },
    }
}
async fn fixtures(State(s): State<AppState>, a: Actor) -> Result<Json<Vec<Uuid>>, ApiError> {
    Ok(Json(
        jobs::fixtures(s.vink.store().pool(), principal(a)?.as_uuid())
            .await
            .map_err(error)?,
    ))
}
async fn snapshot(
    State(s): State<AppState>,
    a: Actor,
    Path(rev): Path<Uuid>,
) -> Result<Json<Snapshot>, ApiError> {
    Ok(Json(
        jobs::snapshot(s.vink.store().pool(), rev, principal(a)?.as_uuid())
            .await
            .map_err(error)?,
    ))
}
async fn run(
    State(s): State<AppState>,
    a: Actor,
    Path(rev): Path<Uuid>,
    payload: Result<Json<Run>, axum::extract::rejection::JsonRejection>,
) -> Result<(StatusCode, Json<Uuid>), ApiError> {
    let Json(run) = payload.map_err(|_| ApiError::Validation {
        field: "payload",
        message: "invalid taxonomy request".into(),
    })?;
    Ok((
        StatusCode::ACCEPTED,
        Json(
            jobs::enqueue(s.vink.store().pool(), rev, principal(a)?.as_uuid(), run)
                .await
                .map_err(error)?,
        ),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    work: Uuid,
    expected_version: i64,
    kind: String,
    tag: Uuid,
    reason: String,
}
async fn change(
    State(s): State<AppState>,
    a: Actor,
    Path(rev): Path<Uuid>,
    payload: Result<Json<Change>, axum::extract::rejection::JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let actor = principal(a)?;
    let Json(change) = payload.map_err(|_| ApiError::Validation {
        field: "payload",
        message: "invalid override request".into(),
    })?;
    let kind = match change.kind.as_str() {
        "add" => OverrideKind::Add,
        "exclude" => OverrideKind::Exclude,
        "clear" => OverrideKind::Clear,
        _ => {
            return Err(ApiError::Validation {
                field: "kind",
                message: "invalid action".into(),
            });
        }
    };
    let req = OverrideTag {
        work: change.work.to_string(),
        revision: rev.to_string(),
        expected_version: change.expected_version,
        kind,
        tag: change.tag.to_string(),
        reason: change.reason,
    }
    .validate()
    .map_err(|e| ApiError::Validation {
        field: e.field(),
        message: e.to_string(),
    })?;
    s.vink
        .override_revision_tag(ClassificationAuthority::scratch(actor), req)
        .await
        .map_err(|e| match e {
            OverrideError::Conflict { current } => ApiError::VersionConflict {
                current_version: current.get(),
            },
            OverrideError::Rejected(_) => ApiError::Forbidden,
            _ => ApiError::DependencyUnavailable,
        })?;
    Ok(StatusCode::NO_CONTENT)
}
