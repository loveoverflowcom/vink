use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, FromRequest, Path, Query, RawQuery, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use tower_http::set_header::SetResponseHeaderLayer;

use super::conditional::{self, PUBLIC_ERROR_CACHE_CONTROL};
use super::contract::{
    AppealDto, AuthorPublicationState, AuthorRevisionView, AuthorWorkDecisionView,
    AuthorWorkReviewView, CaptureSnapshotRequest, CapturedSnapshotResponse,
    CommentEndorsementRequest, CommentsSettings, CommentsSettingsRequest, CreateDraftRequest,
    DiscussionPage, Draft, DraftCard, DraftList, DraftTags, EndorsementQuery,
    EndorsementSummaryList, EndorsementWriteResponse, OpenTicketView, OwnCommentList,
    OwnCommentsParams, OwnEndorsementList, PageQuery, PublicDiscussionPage, PublicPointerView,
    PublicReplyList, Publication, PublishIntentView, ReaderResponse, RemovedCommentResponse,
    ReplyList, RequestPublicRequest, RequestPublicResponse, SaveDraftRequest, SaveDraftTagsRequest,
    SavedDraftResponse, SavedDraftTagsResponse, SetPrivateRequest, SetPrivateResponse,
    SubmitCommentRequest, SubmittedCommentResponse, SubmittedRevisionView, TagList, TagListQuery,
    TagResolutionView, TagSuggestionList, TagSuggestionQuery, WorkEndorsementRequest, WorkList,
};
use super::wire::{WireBody, WireBodyRejection, Wired};
use super::{Actor, ApiError, AppState};
use crate::analytics_search::SearchSample;
use crate::application::SaveDraft;
use crate::application::catalog::{ListTags, SearchTags};
use crate::application::discovery::DiscoverWorks;
use crate::application::discussion::{SetCommentsMode, SubmitComment};
use crate::application::endorsement::{SetCommentEndorsement, SetWorkEndorsement};
use crate::application::ports::AuthorPublicationStateFacts;
use crate::application::taxonomy::SaveWorkTags;
use crate::domain::discovery::MAX_FILTER_REFS;
use crate::domain::discussion::settings::CommentsMode;
use crate::domain::ids::{CommentId, PrincipalId, RevisionId, WorkId};

pub fn routes(state: AppState) -> Router<AppState> {
    let drafts = Router::new()
        .route(
            "/drafts",
            get(list_drafts).merge(post(create_draft).layer(DefaultBodyLimit::max(
                super::contract::MAX_SAVE_DRAFT_BODY_BYTES,
            ))),
        )
        .route("/author/works", get(list_author_works))
        .route(
            "/drafts/{work_id}",
            get(get_draft).merge(put(save_draft).layer(DefaultBodyLimit::max(
                super::contract::MAX_SAVE_DRAFT_BODY_BYTES,
            ))),
        )
        // Draft tags (TAG-PR-03): a resource of its own with its own version (#96 CHOICE-02 B),
        // so a text save never carries, needs or clears tags.
        .route(
            "/drafts/{work_id}/tags",
            get(get_draft_tags).put(save_draft_tags),
        )
        // Epic #884 PR 04: drafts, author works and draft tags answer the `Accept` codec.
        .route_layer(middleware::from_fn(super::wire::negotiate))
        // Account-scoped responses must never enter a shared cache.
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));
    // Vink-owned discussion (D2T-02b). Responses carry viewer-specific state (own pending
    // comments, `can_remove`), so none may enter a shared cache. The public projection (#120
    // DISC-02/03) resolves no actor, but has no validator yet: `no-store` like the rest, errors
    // included, so a 404/503 or an earlier body never outlives recovery or revocation.
    let discussion = Router::new()
        .route("/works/{work_id}/discussion", get(get_discussion))
        .route(
            "/works/{work_id}/discussion/public",
            get(get_public_discussion),
        )
        .route(
            "/works/{work_id}/discussion/public/comments/{comment_id}",
            get(get_linked_public_comment),
        )
        .route(
            "/works/{work_id}/discussion/public/roots/{root_id}/replies",
            get(get_public_replies),
        )
        .route("/works/{work_id}/discussion/me", get(get_own_comments))
        .route(
            "/works/{work_id}/discussion/roots/{root_id}/replies",
            get(get_replies),
        )
        .route("/works/{work_id}/discussion/comments", post(submit_comment))
        .route(
            "/works/{work_id}/discussion/comments/{comment_id}",
            delete(remove_comment),
        )
        .route("/works/{work_id}/discussion/settings", put(set_settings))
        .route_layer(middleware::from_fn(super::wire::negotiate))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));
    // Literary endorsement (LVE #73). Own state is account-scoped and summaries are volatile
    // projections without a validator, so no response may be stored by any cache. Summaries do
    // not resolve the actor: an identity outage never hides public counts.
    let endorsement = Router::new()
        .route(
            "/works/{work_id}/endorsements",
            get(get_endorsement_summaries),
        )
        .route(
            "/works/{work_id}/endorsements/me",
            get(get_own_endorsements),
        )
        .route("/works/{work_id}/endorsement/me", put(set_work_endorsement))
        .route(
            "/works/{work_id}/discussion/comments/{comment_id}/endorsement/me",
            put(set_comment_endorsement),
        )
        .route_layer(middleware::from_fn(super::wire::negotiate))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));
    // Curated catalog (TAG-PR-03). Public: no actor is resolved, so an Identity outage never
    // hides the catalog. No validator yet, so nothing may be stored by a cache. There is no
    // write route: catalog governance is the operator command `vink-app tag …`.
    let catalog = Router::new()
        .route("/tags", get(list_tags))
        .route("/tags/suggestions", get(suggest_tags))
        .route("/tags/slugs/{slug}", get(resolve_tag))
        .route_layer(middleware::from_fn(super::wire::negotiate))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));
    // Public reads (READ-01): a success sets its own validator and `private, no-cache`; errors
    // carry `no-store` so a 404/503 never outlives recovery in a cache. All public reads
    // negotiate Protobuf/JSON with per-representation validators and `Vary: Accept`.
    let public = Router::new()
        .route("/sketches", get(super::sketches::list))
        .route("/sketches/{id}", get(super::sketches::detail))
        .route("/works", get(list_works))
        .route("/works/{work_id}/publication", get(get_publication))
        .route("/works/{work_id}/reader", get(get_reader))
        .route_layer(middleware::from_fn(super::wire::negotiate))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static(PUBLIC_ERROR_CACHE_CONTROL),
        ));
    // Author publication commands and state read (PUB-RUNTIME-01, #158).
    // Private/author responses must never enter a shared cache.
    let publication_author = Router::new()
        .route("/works/{work_id}/snapshots", post(capture_snapshot))
        .route(
            "/works/{work_id}/publication/request-public",
            post(request_public),
        )
        .route("/works/{work_id}/delete", post(delete_work))
        .route(
            "/works/{work_id}/publication/set-private",
            post(set_private),
        )
        .route(
            "/works/{work_id}/publication/state",
            get(get_author_publication_state),
        )
        .route(
            "/works/{work_id}/publication/review",
            get(get_author_work_review),
        )
        .route(
            "/works/{work_id}/revisions/{revision_id}",
            get(get_submitted_revision),
        )
        .route_layer(middleware::from_fn(super::wire::negotiate))
        // Compatibility alias of a Web bundle within the rollback window (#824): it keeps its
        // JSON-only contract and is never negotiated.
        .route("/works/{work_id}/publication/submit", post(submit_legacy))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));
    let same_origin = middleware::from_fn_with_state(state.clone(), require_same_origin);
    let playground = if state.taxonomy_playground {
        super::taxonomy_playground::routes()
    } else {
        Router::new()
    };
    let playground =
        playground
            .layer(same_origin.clone())
            .layer(SetResponseHeaderLayer::overriding(
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, no-store"),
            ));
    Router::new()
        .merge(public)
        .merge(super::author_discovery::routes())
        .merge(drafts)
        .merge(super::work_images::routes(
            state.media.is_some(),
            state.image_files.is_some(),
        ))
        .merge(super::handle::routes())
        .merge(super::profile::routes())
        .merge(super::reputation::routes())
        .merge(super::follow::routes())
        .merge(super::notifications::routes())
        .merge(super::feed::routes(state.following_feed_enabled))
        .merge(
            Router::new()
                .route(
                    "/works/{work_id}/views",
                    post(super::work_views::record_work_view),
                )
                .route_layer(middleware::from_fn(super::wire::negotiate))
                .layer(SetResponseHeaderLayer::overriding(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("no-store"),
                )),
        )
        .merge(publication_author)
        .merge(super::moderation::community_routes())
        .merge(super::appeals::product_routes())
        .merge(super::reports::product_routes())
        .merge(discussion)
        .merge(endorsement)
        .merge(catalog)
        .merge(super::auth::routes())
        .fallback(|| async { ApiError::NotFound })
        .layer(same_origin.clone())
        // The Origin guard can return 403 before any route handler runs.
        // Keep Google's referrer policy outside that guard, including on rejections.
        .merge(
            super::auth::google_routes()
                .layer(same_origin.clone())
                .layer(SetResponseHeaderLayer::overriding(
                    header::REFERRER_POLICY,
                    HeaderValue::from_static("no-referrer"),
                )),
        )
        .merge(playground)
        .merge(super::collections::routes().layer(same_origin.clone()))
        .merge(super::saved_works::routes().layer(same_origin).layer(
            SetResponseHeaderLayer::overriding(
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, no-store"),
            ),
        ))
}

/// CSRF/Origin seam for unsafe methods: browsers always send `Origin` on PUT/POST, so a missing
/// or foreign origin is refused before any use case runs. Only a bot that Identity confirmed for
/// `automation` in this request may omit `Origin` (#1280): it sends no cookie, so there is no
/// ambient credential to forge a request with. An `Origin` it does send must still match.
async fn require_same_origin(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    if matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    ) {
        return next.run(request).await;
    }
    // A single Product Origin must be unambiguous across proxies and the App.
    let mut origins = request.headers().get_all(header::ORIGIN).iter();
    let allowed = origins.next().and_then(|value| value.to_str().ok())
        == Some(&*state.public_origin)
        && origins.next().is_none();
    let program = super::automation::actor(request.extensions()).is_some()
        && !request.headers().contains_key(header::ORIGIN);
    if allowed || program {
        next.run(request).await
    } else {
        (
            [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
            ApiError::Forbidden,
        )
            .into_response()
    }
}

pub(super) fn work_id(raw: &str) -> Result<WorkId, ApiError> {
    // A malformed identifier cannot name an existing work.
    WorkId::parse(raw).ok_or(ApiError::NotFound)
}

pub(super) fn comment_id(raw: &str) -> Result<CommentId, ApiError> {
    CommentId::parse(raw).ok_or(ApiError::NotFound)
}

pub(super) fn page_query(
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<PageQuery, ApiError> {
    query
        .map(|Query(query)| query)
        .map_err(|rejection| ApiError::Validation {
            field: "query",
            message: rejection.body_text(),
        })
}

fn endorsement_query(
    query: Result<Query<EndorsementQuery>, QueryRejection>,
) -> Result<EndorsementQuery, ApiError> {
    query
        .map(|Query(query)| query)
        .map_err(|rejection| ApiError::Validation {
            field: "query",
            message: rejection.body_text(),
        })
}

fn query_params<T>(query: Result<Query<T>, QueryRejection>) -> Result<T, ApiError> {
    query
        .map(|Query(query)| query)
        .map_err(|rejection| ApiError::Validation {
            field: "query",
            message: rejection.body_text(),
        })
}

/// The negotiated twin of [`json_body`]: the JSON refusal keeps its historical message.
pub(super) fn wire_body<T>(body: Result<WireBody<T>, WireBodyRejection>) -> Result<T, ApiError> {
    body.map(|WireBody(body)| body)
        .map_err(WireBodyRejection::into_api)
}

pub(super) fn json_body<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, ApiError> {
    body.map(|Json(body)| body)
        .map_err(|rejection| ApiError::Validation {
            field: "body",
            message: rejection.body_text(),
        })
}

/// `?q=&tag=&tag=&limit=&cursor=` as untrusted strings. `tag` repeats, as a native GET form
/// with several tag fields submits it; the others appear at most once; anything else is refused,
/// so a misspelled parameter never silently widens a search. Values are percent-decoded here
/// and validated only by the use case.
fn works_query(raw: Option<&str>) -> Result<DiscoverWorks, ApiError> {
    let mut search = DiscoverWorks::default();
    let invalid = |message: String| ApiError::Validation {
        field: "query",
        message,
    };
    for (key, value) in form_urlencoded::parse(raw.unwrap_or_default().as_bytes()) {
        let once = |slot: &mut Option<String>| {
            if slot.replace(value.clone().into_owned()).is_some() {
                Err(invalid(format!("{key} appears more than once")))
            } else {
                Ok(())
            }
        };
        match &*key {
            "q" => once(&mut search.query)?,
            "limit" => once(&mut search.limit)?,
            "cursor" => once(&mut search.cursor)?,
            "tag" => {
                // Bounded before anything is kept; the use case reports the same limit.
                if search.tags.len() > MAX_FILTER_REFS {
                    return Err(ApiError::Validation {
                        field: "tag",
                        message: "too many tag parameters".into(),
                    });
                }
                search.tags.push(value.into_owned());
            }
            _ => return Err(invalid(format!("unknown query parameter `{key}`"))),
        }
    }
    Ok(search)
}

/// Visibility and every error are decided by the use case first; only an existing representation
/// is evaluated against `If-None-Match` (GET and HEAD share this handler).
async fn list_works(
    State(state): State<AppState>,
    method: Method,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let search = works_query(raw.as_deref())?;
    // The use case treats a blank cursor as absent: that is a first page too.
    let first_page = search.cursor.as_deref().is_none_or(|c| c.trim().is_empty());
    let page = state.vink.discover_works(search).await?;
    // ANL-08 (#1035): only a successful first page of a query, asked by a client that means it.
    // `record` is synchronous and touches no I/O; the query text is not passed on.
    if first_page
        && method == Method::GET
        && !speculative(&headers)
        && let Some(sample) = SearchSample::of_first_page(&page)
    {
        state.search_samples.record(&sample);
    }
    conditional::respond_wired(&headers, &WorkList::from(&page))
}

/// A prefetch or prerender the browser announced (`Sec-Purpose`, `Purpose`, `X-Purpose`,
/// `X-Moz: prefetch`): nobody has searched yet.
fn speculative(headers: &HeaderMap) -> bool {
    ["sec-purpose", "purpose", "x-purpose"]
        .iter()
        .any(|name| headers.contains_key(*name))
        || headers
            .get("x-moz")
            .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"prefetch"))
}

async fn get_publication(
    State(state): State<AppState>,
    Path(raw): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let work = state.vink.publication(work_id(&raw)?).await?;
    conditional::respond_wired(&headers, &Publication::from(&work))
}

async fn get_reader(
    State(state): State<AppState>,
    Path(raw): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let work = state.vink.reader_work(work_id(&raw)?).await?;
    let resp = ReaderResponse::from(work);
    match &resp {
        ReaderResponse::Published(_) => conditional::respond_wired(&headers, &resp),
        ReaderResponse::ReviewWithdrawn { .. }
        | ReaderResponse::Hidden { .. }
        | ReaderResponse::AuthorDeleted { .. } => {
            let mut response = Wired(resp).into_response();
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            Ok(response)
        }
    }
}

async fn list_author_works(
    State(state): State<AppState>,
    Actor(actor): Actor,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
) -> Result<Wired<super::author_works::AuthorWorkList>, ApiError> {
    let owner = actor.ok_or(ApiError::Unauthenticated)?;
    super::collections::check_read_principal(&headers, owner)?;
    let page = state
        .vink
        .search_author_works(Some(owner), super::drafts::query(raw.as_deref())?)
        .await?;
    Ok(Wired(page.into()))
}

async fn list_drafts(
    State(state): State<AppState>,
    Actor(actor): Actor,
    RawQuery(raw): RawQuery,
) -> Result<Wired<DraftList>, ApiError> {
    let owner = actor.ok_or(ApiError::Unauthenticated)?;
    let page = state
        .vink
        .search_drafts(Some(owner), super::drafts::query(raw.as_deref())?)
        .await?;
    Ok(Wired(DraftList {
        drafts: page.drafts.iter().map(DraftCard::from).collect(),
        next_cursor: page.next_cursor,
    }))
}

async fn create_draft(
    State(state): State<AppState>,
    Actor(actor): Actor,
    request: Request,
) -> Result<(StatusCode, Wired<Draft>), ApiError> {
    let owner = actor.ok_or(ApiError::Unauthenticated)?;
    let body = wire_body(WireBody::<CreateDraftRequest>::from_request(request, &state).await)?;
    if body
        .expected_author
        .as_deref()
        .is_some_and(|id| PrincipalId::parse(id) != Some(owner))
    {
        return Err(ApiError::Forbidden);
    }
    let id = WorkId::parse(&body.work_id)
        .filter(|id| !id.as_uuid().is_nil())
        .ok_or_else(|| ApiError::Validation {
            field: "work_id",
            message: "expected UUID".into(),
        })?;
    let draft = state
        .vink
        .create_draft(Some(owner), id, body.document)
        .await?;
    Ok((StatusCode::CREATED, Wired(Draft::from(&draft))))
}

async fn get_draft(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
) -> Result<Wired<Draft>, ApiError> {
    let draft = state.vink.load_draft(actor, work_id(&raw)?).await?;
    Ok(Wired(Draft::from(&draft)))
}

async fn capture_snapshot(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
    body: Result<WireBody<CaptureSnapshotRequest>, WireBodyRejection>,
) -> Result<(StatusCode, Wired<CapturedSnapshotResponse>), ApiError> {
    let work = work_id(&raw)?;
    let request = wire_body(body)?;
    let capture = state
        .vink
        .capture_snapshot(
            actor,
            work,
            &request.command_key,
            request.expected_draft_version,
            request.expected_metadata_version,
        )
        .await?;
    let status = if capture.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((
        status,
        Wired(CapturedSnapshotResponse {
            outcome: "saved",
            revision_id: capture.revision_id.to_string(),
            content_hash: capture.content_hash.to_string(),
            metadata_snapshot_id: capture.metadata_snapshot_id.map(|id| id.to_string()),
            draft_version: capture.draft_version.get(),
            metadata_version: capture.metadata_version.get(),
            replayed: capture.replayed,
        }),
    ))
}

async fn request_public(
    State(state): State<AppState>,
    automation: Option<axum::Extension<super::automation::AutomationActor>>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
    body: Result<WireBody<RequestPublicRequest>, WireBodyRejection>,
) -> Result<Wired<RequestPublicResponse>, ApiError> {
    let work = work_id(&raw)?;
    let request = wire_body(body)?;
    if request.review_level.is_some() && automation.is_none() && actor.is_some() {
        return Err(ApiError::Forbidden);
    }
    request_public_for(&state, actor, work, request)
        .await
        .map(Wired)
}

async fn submit_legacy(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
    body: Result<Json<RequestPublicRequest>, JsonRejection>,
) -> Result<Json<RequestPublicResponse>, ApiError> {
    let work = work_id(&raw)?;
    let request = json_body(body)?;
    if request.review_level.is_some() && actor.is_some() {
        return Err(ApiError::Forbidden);
    }
    request_public_for(&state, actor, work, request)
        .await
        .map(Json)
}

async fn request_public_for(
    state: &AppState,
    actor: Option<PrincipalId>,
    work: WorkId,
    request: RequestPublicRequest,
) -> Result<RequestPublicResponse, ApiError> {
    let rev = RevisionId::parse(&request.revision_id).ok_or(ApiError::Validation {
        field: "revision_id",
        message: "revision_id must be a valid UUID".into(),
    })?;
    let level = request
        .review_level
        .as_deref()
        .map(|raw| {
            crate::domain::moderation::ReviewLevel::parse(raw)
                .filter(|level| level.requires_human())
                .ok_or(ApiError::Validation {
                    field: "review_level",
                    message: "review_level must be moderator or admin".into(),
                })
        })
        .transpose()?;
    let key = &request.command_key;
    let generation = request.expected_generation;
    let outcome = match level {
        Some(level) => {
            state
                .vink
                .request_public_with_level(actor, work, key, rev, generation, level)
                .await?
        }
        None => {
            state
                .vink
                .request_public(actor, work, key, rev, generation)
                .await?
        }
    };
    Ok(RequestPublicResponse {
        review_level: outcome.review_level.map(|level| level.as_str()),
        outcome: outcome.outcome.as_str(),
        revision_id: request.revision_id,
        generation: outcome.generation.get(),
        ticket_id: outcome.ticket.map(|t| t.id.to_string()),
        replayed: outcome.replayed,
    })
}

async fn set_private(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
    body: Result<WireBody<SetPrivateRequest>, WireBodyRejection>,
) -> Result<Wired<SetPrivateResponse>, ApiError> {
    let work = work_id(&raw)?;
    let request = wire_body(body)?;
    if request.draft_version.is_some() {
        return Err(ApiError::Validation {
            field: "draft_version",
            message: "delete only".into(),
        });
    }
    let outcome = state
        .vink
        .set_private(
            actor,
            work,
            &request.command_key,
            request.expected_generation,
        )
        .await?;
    Ok(Wired(SetPrivateResponse {
        outcome: outcome.outcome.as_str(),
        generation: outcome.generation.get(),
        replayed: outcome.replayed,
    }))
}

async fn delete_work(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
    body: Result<WireBody<SetPrivateRequest>, WireBodyRejection>,
) -> Result<Wired<SetPrivateResponse>, ApiError> {
    let actor = actor.ok_or(ApiError::Unauthenticated)?;
    let work = work_id(&raw)?;
    let request = wire_body(body)?;
    let outcome = if let Some(raw) = request.draft_version {
        let version =
            crate::domain::draft::DraftVersion::new(raw).ok_or_else(|| ApiError::Validation {
                field: "draft_version",
                message: "expected positive version".into(),
            })?;
        state
            .vink
            .delete_draft(
                Some(actor),
                work,
                &request.command_key,
                request.expected_generation,
                version,
            )
            .await?
    } else {
        state
            .vink
            .delete_work(
                Some(actor),
                work,
                &request.command_key,
                request.expected_generation,
            )
            .await?
    };
    Ok(Wired(SetPrivateResponse {
        outcome: outcome.outcome.as_str(),
        generation: outcome.generation.get(),
        replayed: outcome.replayed,
    }))
}

async fn get_author_work_review(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
) -> Result<Wired<AuthorWorkReviewView>, ApiError> {
    let actor = actor.ok_or(ApiError::Unauthenticated)?;
    let work = work_id(&raw)?;
    let review = state
        .vink
        .store()
        .author_work_review(actor, work)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Wired(AuthorWorkReviewView {
        state: author_publication_state_view(work, review.state)?,
        decisions: review
            .decisions
            .into_iter()
            .map(|decision| {
                let (decided_by, reviewer) = AuthorWorkDecisionView::source(decision.source);
                AuthorWorkDecisionView {
                    revision_id: decision.revision_id,
                    decision_version: decision.decision_version,
                    outcome: decision.detail.outcome,
                    is_current: decision.detail.is_current,
                    action_required: decision.detail.action_required,
                    can_appeal: decision.detail.can_appeal,
                    reason_kind: decision.reason_kind,
                    reason_message: decision.detail.reason_message.clone(),
                    reason_code: decision.detail.reason_code.clone(),
                    reason: decision
                        .detail
                        .reason_message
                        .or(decision.detail.reason_code),
                    decided_at: decision.detail.decided_at,
                    decided_by,
                    reviewer,
                }
            })
            .collect(),
        appeals: review.appeals.into_iter().map(AppealDto::from).collect(),
    }))
}

/// PUB-SUBMITTED-READ-01 (#1001): every refusal past authentication is the same 404, so neither
/// the status nor the body tells a foreign work from an unsubmitted snapshot.
async fn get_submitted_revision(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path((raw_work, raw_revision)): Path<(String, String)>,
) -> Result<Wired<SubmittedRevisionView>, ApiError> {
    let actor = actor.ok_or(ApiError::Unauthenticated)?;
    let work = work_id(&raw_work)?;
    let revision = RevisionId::parse(&raw_revision).ok_or(ApiError::NotFound)?;
    let read = state
        .vink
        .store()
        .author_submitted_revision(actor, work, revision)
        .await?
        .ok_or(ApiError::NotFound)?;
    let tags = crate::application::discovery::shown_tags(read.snapshot.as_ref(), &read.catalog)?;
    let mut view = SubmittedRevisionView::new(
        read.work_id,
        read.revision_id,
        &read.content,
        &tags,
        read.created_at,
    );
    view.images = read.images.links().map(Into::into).collect();
    Ok(Wired(view))
}

async fn get_author_publication_state(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
) -> Result<Wired<AuthorPublicationState>, ApiError> {
    let work = work_id(&raw)?;
    let facts = state
        .vink
        .load_author_publication_state(actor, work)
        .await?;
    author_publication_state_view(work, facts).map(Wired)
}

fn author_publication_state_view(
    work: WorkId,
    facts: AuthorPublicationStateFacts,
) -> Result<AuthorPublicationState, ApiError> {
    let pub_facts = facts.publication.facts();
    let mod_facts = facts.moderation.facts();

    let audience = match pub_facts.audience {
        crate::domain::publication::Audience::Private => "private",
        crate::domain::publication::Audience::Public => "public",
    };

    let lifecycle = match pub_facts.lifecycle {
        crate::domain::publication::Lifecycle::Active => "active",
        crate::domain::publication::Lifecycle::AuthorDeleted(_) => "author_deleted",
        crate::domain::publication::Lifecycle::Removed => "removed",
    };

    let intent = pub_facts.intent.map(|i| PublishIntentView {
        revision_id: i.revision.to_string(),
        generation: i.generation.get(),
    });

    let pointer = pub_facts.pointer.map(|p| PublicPointerView {
        revision_id: p.revision.to_string(),
        intent_generation: p.intent_generation.get(),
    });

    let mut revisions = Vec::with_capacity(pub_facts.revisions.len());
    for rev in &pub_facts.revisions {
        let meta = facts
            .revision_metadata
            .iter()
            .find(|(id, ..)| *id == rev.snapshot.revision);
        let (_, title, meta_snapshot_id, created_at) = meta.ok_or(ApiError::Internal)?;
        let (title, meta_snapshot_id, created_at) = (
            title.clone(),
            meta_snapshot_id.map(|id| id.to_string()),
            *created_at,
        );

        let mod_decision = mod_facts
            .revisions
            .iter()
            .find(|r| r.revision == rev.snapshot.revision);

        let moderation = match rev.moderation {
            crate::domain::publication::Moderation::Unsubmitted => "unsubmitted",
            crate::domain::publication::Moderation::Pending => "pending",
            crate::domain::publication::Moderation::Approved => "approved",
            crate::domain::publication::Moderation::Rejected => "rejected",
            crate::domain::publication::Moderation::NeedsAdmin => "needs_admin",
        };

        let can_appeal = facts.owner_kind == crate::domain::principal::PrincipalKind::Member
            && pub_facts.audience == crate::domain::publication::Audience::Public
            && pub_facts.lifecycle.is_active()
            && rev.moderation == crate::domain::publication::Moderation::Rejected
            && mod_decision
                .and_then(|d| d.provenance.as_ref())
                .is_some_and(|p| {
                    matches!(
                        p,
                        crate::domain::moderation::DecisionProvenance::AiRejected(_)
                            | crate::domain::moderation::DecisionProvenance::Moderator { .. }
                    )
                });
        use crate::domain::moderation::DecisionProvenance;
        let provenance = mod_decision.and_then(|d| d.provenance.as_ref());
        let reason_code = match provenance {
            Some(DecisionProvenance::AiRejected(code)) => Some(code.as_str().to_owned()),
            _ => None,
        };
        let reason_message = match provenance {
            Some(
                DecisionProvenance::Moderator { reason, .. }
                | DecisionProvenance::Admin { reason, .. },
            ) => Some(reason.as_str().to_owned()),
            Some(DecisionProvenance::AiApproved | DecisionProvenance::AiRejected(_)) => {
                mod_decision.and_then(|d| {
                    facts
                        .evaluator_messages
                        .get(&(d.revision.as_uuid(), d.version.get()))
                        .cloned()
                })
            }
            _ => None,
        };
        revisions.push(AuthorRevisionView {
            can_appeal,
            reason_kind: match provenance {
                Some(
                    DecisionProvenance::Moderator { reason, .. }
                    | DecisionProvenance::Admin { reason, .. },
                ) => reason.kind(),
                _ => None,
            },
            decision_reason: reason_message.clone().or_else(|| reason_code.clone()),
            reason_message,
            reason_code,
            revision_id: rev.snapshot.revision.to_string(),
            title,
            content_hash: rev.snapshot.content.to_string(),
            moderation,
            decision_version: mod_decision.map(|d| d.version.get()),
            metadata_snapshot_id: meta_snapshot_id,
            created_at,
        });
    }

    let open_ticket = mod_facts
        .jobs
        .iter()
        .find(|j| j.state == crate::domain::moderation::JobState::Open)
        .map(|j| OpenTicketView {
            evaluation_id: j.id.to_string(),
            revision_id: j.target.revision().to_string(),
            policy_version: j.policy.get(),
        });

    Ok(AuthorPublicationState {
        review_level: mod_facts
            .min_review_level
            .author_review_level(facts.owner_kind)
            .map(|level| level.as_str()),
        work_id: work.to_string(),
        audience,
        lifecycle,
        generation: pub_facts.generation.get(),
        intent,
        pointer,
        revisions,
        open_ticket,
    })
}

async fn save_draft(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
    request: Request,
) -> Result<Wired<SavedDraftResponse>, ApiError> {
    if actor.is_none() {
        return Err(ApiError::Unauthenticated);
    }
    // Read the bounded document only after the principal is known.
    let body = wire_body(WireBody::<SaveDraftRequest>::from_request(request, &state).await)?;
    let saved = state
        .vink
        .save_draft(
            actor,
            SaveDraft {
                work_id: work_id(&raw)?,
                expected_version: body.expected_version,
                title: body.title,
                document: body.document,
            },
        )
        .await?;
    Ok(Wired(SavedDraftResponse::from(&saved)))
}

async fn get_discussion(
    State(state): State<AppState>,
    Actor(viewer): Actor,
    Path(raw): Path<String>,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Wired<DiscussionPage>, ApiError> {
    let work_id = work_id(&raw)?;
    let query = page_query(query)?;
    let page = state
        .vink
        .discussion(viewer, work_id, query.cursor.as_deref(), query.limit)
        .await?;
    Ok(Wired(DiscussionPage::new(work_id, &page, viewer)))
}

/// No `Actor`: an Identity outage or a stale session cookie never hides the public discussion.
async fn get_public_discussion(
    State(state): State<AppState>,
    Path(raw): Path<String>,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Wired<PublicDiscussionPage>, ApiError> {
    let work_id = work_id(&raw)?;
    let query = page_query(query)?;
    let page = state
        .vink
        .public_discussion(work_id, query.cursor.as_deref(), query.limit)
        .await?;
    Ok(Wired(PublicDiscussionPage::new(work_id, &page)))
}

async fn get_linked_public_comment(
    State(state): State<AppState>,
    Path((raw_work, raw_comment)): Path<(String, String)>,
) -> Result<Wired<super::contract::PublicRootThread>, ApiError> {
    let root = state
        .vink
        .store()
        .linked_public_comment(work_id(&raw_work)?, comment_id(&raw_comment)?)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Wired((&root).into()))
}

async fn get_public_replies(
    State(state): State<AppState>,
    Path((raw_work, raw_root)): Path<(String, String)>,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Wired<PublicReplyList>, ApiError> {
    let work_id = work_id(&raw_work)?;
    let root_id = comment_id(&raw_root)?;
    let query = page_query(query)?;
    let page = state
        .vink
        .public_replies(work_id, root_id, query.cursor.as_deref(), query.limit)
        .await?;
    Ok(Wired(PublicReplyList::from(&page)))
}

/// The viewer's private overlay: `401` for guests, `503` while Identity cannot answer, never an
/// empty list in place of either.
async fn get_own_comments(
    State(state): State<AppState>,
    Actor(viewer): Actor,
    Path(raw): Path<String>,
    query: Result<Query<OwnCommentsParams>, QueryRejection>,
) -> Result<Wired<OwnCommentList>, ApiError> {
    // Authentication first: a guest learns nothing about the work or the query's validity.
    if viewer.is_none() {
        return Err(ApiError::Unauthenticated);
    }
    let work_id = work_id(&raw)?;
    let params = query_params(query)?;
    let page = state
        .vink
        .own_comments(viewer, work_id, &params.into())
        .await?;
    Ok(Wired(OwnCommentList::new(work_id, &page)))
}

async fn get_replies(
    State(state): State<AppState>,
    Actor(viewer): Actor,
    Path((raw_work, raw_root)): Path<(String, String)>,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Wired<ReplyList>, ApiError> {
    let work_id = work_id(&raw_work)?;
    let root_id = comment_id(&raw_root)?;
    let query = page_query(query)?;
    let page = state
        .vink
        .replies(
            viewer,
            work_id,
            root_id,
            query.cursor.as_deref(),
            query.limit,
        )
        .await?;
    Ok(Wired(ReplyList::new(&page, viewer)))
}

async fn submit_comment(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
    body: Result<WireBody<SubmitCommentRequest>, WireBodyRejection>,
) -> Result<(StatusCode, Wired<SubmittedCommentResponse>), ApiError> {
    // Authentication is decided before the body is inspected.
    if actor.is_none() {
        return Err(ApiError::Unauthenticated);
    }
    let work_id = work_id(&raw)?;
    let body = wire_body(body)?;
    let target = body
        .target_id
        .as_deref()
        .map(|raw| {
            CommentId::parse(raw).ok_or_else(|| ApiError::Validation {
                field: "target_id",
                message: "target_id must be a comment ID or null".to_string(),
            })
        })
        .transpose()?;
    let submitted = state
        .vink
        .submit_comment(
            actor,
            SubmitComment {
                work_id,
                target,
                body_format: body.body_format,
                body: body.body,
                command_key: body.command_key,
            },
        )
        .await?;
    // A replay reports the earlier commit; only a new comment is `201 Created`.
    let status = if submitted.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, Wired(SubmittedCommentResponse::from(&submitted))))
}

async fn remove_comment(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path((raw_work, raw_comment)): Path<(String, String)>,
) -> Result<Wired<RemovedCommentResponse>, ApiError> {
    if actor.is_none() {
        return Err(ApiError::Unauthenticated);
    }
    let comment_id = comment_id(&raw_comment)?;
    let status = state
        .vink
        .remove_own_comment(actor, work_id(&raw_work)?, comment_id)
        .await?;
    Ok(Wired(RemovedCommentResponse::new(comment_id, status)))
}

async fn set_settings(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
    body: Result<WireBody<CommentsSettingsRequest>, WireBodyRejection>,
) -> Result<Wired<CommentsSettings>, ApiError> {
    if actor.is_none() {
        return Err(ApiError::Unauthenticated);
    }
    let work_id = work_id(&raw)?;
    let body = wire_body(body)?;
    let settings = state
        .vink
        .set_comments_mode(
            actor,
            SetCommentsMode {
                work_id,
                expected_generation: body.expected_generation,
                mode: if body.comments_open {
                    CommentsMode::Open
                } else {
                    CommentsMode::Closed
                },
            },
        )
        .await?;
    Ok(Wired(CommentsSettings::from(settings)))
}

async fn get_endorsement_summaries(
    State(state): State<AppState>,
    Path(raw): Path<String>,
    query: Result<Query<EndorsementQuery>, QueryRejection>,
) -> Result<Wired<EndorsementSummaryList>, ApiError> {
    let work_id = work_id(&raw)?;
    let query = endorsement_query(query)?;
    let summaries = state
        .vink
        .endorsement_summaries(work_id, query.comment_ids.as_deref())
        .await?;
    Ok(Wired(EndorsementSummaryList::from(&summaries)))
}

async fn get_own_endorsements(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
    query: Result<Query<EndorsementQuery>, QueryRejection>,
) -> Result<Wired<OwnEndorsementList>, ApiError> {
    // A guest is unauthenticated, never an actor who has not endorsed.
    if actor.is_none() {
        return Err(ApiError::Unauthenticated);
    }
    let work_id = work_id(&raw)?;
    let query = endorsement_query(query)?;
    let own = state
        .vink
        .own_endorsements(actor, work_id, query.comment_ids.as_deref())
        .await?;
    Ok(Wired(OwnEndorsementList::from(&own)))
}

async fn set_work_endorsement(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
    body: Result<WireBody<WorkEndorsementRequest>, WireBodyRejection>,
) -> Result<Wired<EndorsementWriteResponse>, ApiError> {
    // Authentication is decided before the body is inspected.
    if actor.is_none() {
        return Err(ApiError::Unauthenticated);
    }
    let work_id = work_id(&raw)?;
    let body = wire_body(body)?;
    let outcome = state
        .vink
        .set_work_endorsement(
            actor,
            SetWorkEndorsement {
                work_id,
                revision: body.revision_id,
                command_key: body.command_key,
                expected_order: body.expected_order,
                endorsed: body.endorsed,
            },
        )
        .await?;
    Ok(Wired(EndorsementWriteResponse::from(&outcome)))
}

async fn set_comment_endorsement(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path((raw_work, raw_comment)): Path<(String, String)>,
    body: Result<WireBody<CommentEndorsementRequest>, WireBodyRejection>,
) -> Result<Wired<EndorsementWriteResponse>, ApiError> {
    if actor.is_none() {
        return Err(ApiError::Unauthenticated);
    }
    let work_id = work_id(&raw_work)?;
    let comment_id = comment_id(&raw_comment)?;
    let body = wire_body(body)?;
    let outcome = state
        .vink
        .set_comment_endorsement(
            actor,
            SetCommentEndorsement {
                work_id,
                comment_id,
                command_key: body.command_key,
                expected_order: body.expected_order,
                endorsed: body.endorsed,
            },
        )
        .await?;
    Ok(Wired(EndorsementWriteResponse::from(&outcome)))
}

async fn list_tags(
    State(state): State<AppState>,
    query: Result<Query<TagListQuery>, QueryRejection>,
) -> Result<Wired<TagList>, ApiError> {
    let query = query_params(query)?;
    let page = state
        .vink
        .catalog_tags(ListTags {
            facet: query.facet,
            parent: query.parent,
            cursor: query.cursor,
        })
        .await?;
    Ok(Wired(TagList::from(&page)))
}

async fn suggest_tags(
    State(state): State<AppState>,
    query: Result<Query<TagSuggestionQuery>, QueryRejection>,
) -> Result<Wired<TagSuggestionList>, ApiError> {
    let query = query_params(query)?;
    let echoed = query.q.clone().unwrap_or_default();
    let suggestions = state
        .vink
        .search_tags(SearchTags {
            query: query.q,
            facet: query.facet,
            limit: query.limit,
            parent: query.parent,
        })
        .await?;
    Ok(Wired(TagSuggestionList::new(echoed, &suggestions)))
}

async fn resolve_tag(
    State(state): State<AppState>,
    Path(raw): Path<String>,
) -> Result<Wired<TagResolutionView>, ApiError> {
    let resolution = state.vink.resolve_tag(&raw).await?;
    Ok(Wired(TagResolutionView::from(&resolution)))
}

async fn get_draft_tags(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
) -> Result<Wired<DraftTags>, ApiError> {
    if actor.is_none() {
        return Err(ApiError::Unauthenticated);
    }
    let tags = state.vink.work_tags(actor, work_id(&raw)?).await?;
    Ok(Wired(DraftTags::from(&tags)))
}

async fn save_draft_tags(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
    body: Result<WireBody<SaveDraftTagsRequest>, WireBodyRejection>,
) -> Result<Wired<SavedDraftTagsResponse>, ApiError> {
    // Authentication is decided before the body is inspected.
    if actor.is_none() {
        return Err(ApiError::Unauthenticated);
    }
    let work_id = work_id(&raw)?;
    let body = wire_body(body)?;
    let saved = state
        .vink
        .save_work_tags(
            actor,
            SaveWorkTags {
                work_id,
                expected_version: body.expected_version,
                form: body.form,
                themes: body.themes,
            },
        )
        .await?;
    Ok(Wired(SavedDraftTagsResponse::from(&saved)))
}
