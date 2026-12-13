//! Actor-free public reads. The exposure switch is independent of producer activation.
use super::AppState;
use super::wire::Wired;
use crate::{
    application::reputation::{BoardPage, CurrentScore, ReadError},
    domain::reputation::board::Board,
    domain::reputation::{board::PAGE_DEFAULT, calendar::Calendar},
};
use axum::{
    Router,
    extract::{OriginalUri, Path, Query, RawQuery, State},
    http::{HeaderValue, StatusCode, header},
    middleware,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use tower_http::set_header::SetResponseHeaderLayer;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/reputation/authors/{handle}", get(score))
        .route("/reputation/boards/{board}/{calendar}", get(board_page))
        .route_layer(middleware::from_fn(super::wire::negotiate))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}
#[derive(Serialize)]
pub(super) struct Withheld {
    pub state: &'static str,
}
struct ReadFailure(ReadError);

impl From<ReadError> for ReadFailure {
    fn from(error: ReadError) -> Self {
        Self(error)
    }
}

impl IntoResponse for ReadFailure {
    fn into_response(self) -> Response {
        let (code, state) = match self.0 {
            ReadError::Store(_) | ReadError::Unavailable => {
                (StatusCode::SERVICE_UNAVAILABLE, "unavailable")
            }
            ReadError::Disabled => (StatusCode::SERVICE_UNAVAILABLE, "disabled"),
            ReadError::Incomplete => (StatusCode::CONFLICT, "incomplete"),
            ReadError::Expired => (StatusCode::GONE, "expired"),
            ReadError::Deleted => (StatusCode::GONE, "deleted"),
            ReadError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            ReadError::Missing => (StatusCode::NOT_FOUND, "not_found"),
            ReadError::Invalid => (StatusCode::BAD_REQUEST, "invalid_query"),
            ReadError::StaleCursor => (StatusCode::CONFLICT, "stale_cursor"),
        };
        (code, Wired(Withheld { state })).into_response()
    }
}
async fn score(
    State(s): State<AppState>,
    Path(handle): Path<String>,
    RawQuery(query): RawQuery,
) -> Result<Wired<CurrentScore>, ReadFailure> {
    if !s.reputation_reads {
        return Err(ReadError::Disabled.into());
    }
    if query.as_ref().is_some_and(|s| !s.is_empty()) {
        return Err(ReadError::Invalid.into());
    }
    if !crate::domain::handle::valid(&handle) {
        return Err(ReadError::Missing.into());
    }
    Ok(Wired(s.vink.store().reputation_score(&handle).await?))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageQuery {
    period: Option<i64>,
    limit: Option<usize>,
    cursor: Option<String>,
}
async fn board_page(
    State(s): State<AppState>,
    Path((board, cal)): Path<(String, String)>,
    OriginalUri(uri): OriginalUri,
) -> Result<Wired<BoardPage>, ReadFailure> {
    if !s.reputation_reads {
        return Err(ReadError::Disabled.into());
    }
    if uri.query().is_some_and(|s| s.len() > 512) {
        return Err(ReadError::Invalid.into());
    }
    let Query(q) = Query::<PageQuery>::try_from_uri(&uri).map_err(|_| ReadError::Invalid)?;
    if q.cursor.as_ref().is_some_and(|s| s.len() > 192) {
        return Err(ReadError::Invalid.into());
    }
    let board = Board::parse(&board).ok_or(ReadError::Invalid)?;
    let calendar = Calendar::parse(&cal).ok_or(ReadError::Invalid)?;
    Ok(Wired(
        s.vink
            .store()
            .reputation_board(
                board,
                calendar,
                q.period,
                q.limit.unwrap_or(PAGE_DEFAULT),
                q.cursor.as_deref(),
            )
            .await?,
    ))
}
