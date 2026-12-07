//! Own profile is session-only. The public handler resolves policy before its validator.
use axum::{
    Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, HeaderValue, header},
    response::{IntoResponse, Response},
    routing::{get, put},
};
use serde::Deserialize;
use tower_http::set_header::SetResponseHeaderLayer;
use uuid::Uuid;

use super::proto::AvatarCatalogue;
use super::wire::{self, WireBody, WireBodyRejection, Wired};
use super::{Actor, ApiError, AppState, conditional};
use crate::application::handle::Resolution;
use crate::application::profile::{
    AvatarReceipt, OwnProfile, ProfileError, SaveAvatar, SaveProfile, avatar_choices,
};

/// Also `max_request_bytes` of `product.profile.save` and `product.profile.write_avatar`.
pub(super) const PROFILE_BODY_LIMIT: usize = 8192;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/me/profile", get(own).put(save))
        .route("/me/profile/avatar", put(write_avatar))
        .route("/me/profile/avatar/catalogue", get(catalogue))
        .route("/me/profile/avatar/receipts/{command_id}", get(receipt))
        .route("/authors/{name}", get(resolve))
        .route_layer(axum::middleware::from_fn(wire::negotiate))
        .layer(DefaultBodyLimit::max(PROFILE_BODY_LIMIT))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

impl From<ProfileError> for ApiError {
    fn from(error: ProfileError) -> Self {
        match error {
            ProfileError::Store(error) => Self::from(error),
            ProfileError::Missing => Self::NotFound,
            ProfileError::WrongOwner => Self::Forbidden,
            ProfileError::Invalid(field) => Self::Validation {
                field,
                message: format!("invalid profile field: {field}"),
            },
            ProfileError::DisclosurePending => Self::Validation {
                field: "policies",
                message: "profile disclosure requires a supported confirmation".into(),
            },
            ProfileError::Stale(current_version) => Self::VersionConflict { current_version },
            ProfileError::KeyReused => Self::KeyReused,
        }
    }
}

async fn own(
    State(s): State<AppState>,
    Actor(actor): Actor,
) -> Result<Wired<OwnProfile>, ApiError> {
    Ok(Wired(
        s.vink
            .store()
            .own_profile(actor.ok_or(ApiError::Unauthenticated)?)
            .await?,
    ))
}

async fn save(
    State(s): State<AppState>,
    Actor(actor): Actor,
    body: Result<WireBody<SaveProfile>, WireBodyRejection>,
) -> Result<Wired<OwnProfile>, ApiError> {
    // Session first: an anonymous request learns nothing about body validation. Malformed or
    // unknown fields (such as `date_of_birth`) use the contract's `validation_failed` shape.
    let actor = actor.ok_or(ApiError::Unauthenticated)?;
    let WireBody(command) = body.map_err(WireBodyRejection::into_api)?;
    Ok(Wired(s.vink.store().save_profile(actor, command).await?))
}

async fn catalogue(Actor(actor): Actor) -> Result<Wired<AvatarCatalogue>, ApiError> {
    actor.ok_or(ApiError::Unauthenticated)?;
    Ok(Wired(AvatarCatalogue(avatar_choices())))
}

async fn write_avatar(
    State(s): State<AppState>,
    Actor(actor): Actor,
    body: Result<WireBody<SaveAvatar>, WireBodyRejection>,
) -> Result<Wired<AvatarReceipt>, ApiError> {
    let actor = actor.ok_or(ApiError::Unauthenticated)?;
    let WireBody(command) = body.map_err(WireBodyRejection::into_api)?;
    Ok(Wired(s.vink.store().save_avatar(actor, command).await?))
}

async fn receipt(
    State(s): State<AppState>,
    Actor(actor): Actor,
    Path(command_id): Path<Uuid>,
) -> Result<Wired<AvatarReceipt>, ApiError> {
    let actor = actor.ok_or(ApiError::Unauthenticated)?;
    Ok(Wired(
        s.vink
            .store()
            .load_avatar_receipt(actor, command_id)
            .await?,
    ))
}

#[derive(Deserialize)]
struct ProfileQuery {
    cursor: Option<String>,
}

async fn resolve(
    State(s): State<AppState>,
    Path(name): Path<String>,
    Query(query): Query<ProfileQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let result = s
        .vink
        .store()
        .resolve_handle(&name, query.cursor.as_deref())
        .await?;
    match result {
        Resolution::Current { .. } => conditional::respond_wired(&headers, &result),
        _ => Ok(Wired(result).into_response()),
    }
}
