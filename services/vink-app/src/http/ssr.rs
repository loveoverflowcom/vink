//! Leptos SSR host. Server rendering reads through the same application facade and the same
//! v1 wire representation as the API, in-process and without an HTTP round trip.

use std::sync::{Arc, OnceLock};

use axum::{
    Router,
    extract::Request,
    http::{HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use leptos::prelude::{provide_context, with_context};
use leptos_axum::{
    AxumRouteListing, LeptosRoutes, file_and_error_handler_with_context, generate_route_list,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use vink_web::api::LoadError;
use vink_web::contract as web;
use vink_web::server::{
    FollowingFeedEnabled, LocalDiscussionFixture, PortFuture, PublicReads, SharedPublicReads,
    SignInOpen, SiteOrigin,
};
use vink_web::{App, shell};

use super::AppState;
use super::contract::{Publication, WorkList};
use super::documents::DocumentUnavailable;
use crate::application::author_discovery::DiscoverAuthors;
use crate::application::discovery::{DiscoverWorks, DiscoveryError, DiscoveryInput};
use crate::application::{ReadError, Vink};
use crate::domain::ids::WorkId;
use crate::persistence::PgStore;

struct PublicReadsAdapter {
    vink: Arc<Vink<PgStore>>,
}

/// Converts the provider's wire type into the web app's own type through JSON, so SSR and
/// browser fetches see exactly the representation the API serves.
fn to_web<P: Serialize, W: DeserializeOwned>(value: &P) -> Result<W, LoadError> {
    serde_json::to_value(value)
        .and_then(serde_json::from_value)
        .map_err(|error| {
            tracing::error!(%error, "SSR contract conversion failed");
            LoadError::Unavailable
        })
}

fn load_error(error: ReadError) -> LoadError {
    match error {
        ReadError::NotFound => LoadError::NotFound,
        ReadError::Unavailable | ReadError::Internal => LoadError::Unavailable,
    }
}

fn discovery_load_error(error: DiscoveryError) -> LoadError {
    use vink_web::api::{InvalidInputField, InvalidRead};
    match error {
        DiscoveryError::Invalid(input) => LoadError::Invalid(match input {
            DiscoveryInput::Cursor(_) | DiscoveryInput::CursorScope => InvalidRead::RestartCursor,
            DiscoveryInput::Query(_) => InvalidRead::InvalidInput(InvalidInputField::Query),
            DiscoveryInput::Tag(_) => InvalidRead::InvalidInput(InvalidInputField::Tag),
            DiscoveryInput::Limit(_) => InvalidRead::InvalidInput(InvalidInputField::Limit),
        }),
        DiscoveryError::Unavailable | DiscoveryError::Internal => LoadError::Unavailable,
    }
}

/// A branch or slug that names no active root/tag is `NotFound`; everything else is an outage
/// for the page (the client never turns it into an empty branch).
fn catalog_load_error(error: crate::application::catalog::CatalogReadError) -> LoadError {
    match error {
        crate::application::catalog::CatalogReadError::NotFound => LoadError::NotFound,
        _ => LoadError::Unavailable,
    }
}

fn collection_load_error(error: crate::application::collections::CollectionError) -> LoadError {
    use crate::application::collections::CollectionError;
    use crate::domain::collections::Error;
    match error {
        CollectionError::Domain(Error::NotFound) => LoadError::NotFound,
        CollectionError::InvalidCursor => {
            LoadError::Invalid(vink_web::api::InvalidRead::RestartCursor)
        }
        _ => LoadError::Unavailable,
    }
}

impl PublicReads for PublicReadsAdapter {
    fn collections(
        &self,
        read: web::collections::PublicRead,
        cursor: Option<String>,
    ) -> PortFuture<Result<web::collections::PublicProjection, LoadError>> {
        use super::contract::collections as wire;
        use crate::application::collections::{CollectionRepository, PublicScope};
        use crate::domain::ids::CollectionId;
        use web::collections::{PublicProjection, PublicRead};

        let vink = self.vink.clone();
        Box::pin(async move {
            let store = vink.store();
            let scope = match read {
                PublicRead::Detail(id) => {
                    let id = CollectionId::parse(&id)
                        .filter(|id| !id.as_uuid().is_nil())
                        .ok_or(LoadError::NotFound)?;
                    let detail = store
                        .public_collection(id, cursor.as_deref())
                        .await
                        .map_err(collection_load_error)?;
                    return to_web(&wire::PublicCollection::from(detail))
                        .map(PublicProjection::Detail);
                }
                PublicRead::Author(ref handle) => PublicScope::Author(handle),
                PublicRead::Reader {
                    ref work,
                    ref selected,
                } => {
                    let work = WorkId::parse(work).ok_or(LoadError::NotFound)?;
                    if let Some(id) = selected
                        .as_deref()
                        .and_then(CollectionId::parse)
                        .filter(|id| !id.as_uuid().is_nil())
                        && let Ok(Some(context)) = store.collection_context(id, work).await
                    {
                        return to_web(&wire::ReadingContext::from(context))
                            .map(PublicProjection::Context);
                    }
                    PublicScope::Work(work)
                }
            };
            let page = store
                .public_collections(scope, cursor.as_deref())
                .await
                .map_err(collection_load_error)?;
            to_web(&wire::Page::<wire::PublicListing>::from(page)).map(PublicProjection::List)
        })
    }

    fn author(
        &self,
        handle: String,
        cursor: Option<String>,
    ) -> PortFuture<Result<web::AuthorResolution, LoadError>> {
        let vink = self.vink.clone();
        Box::pin(async move {
            to_web(
                &vink
                    .store()
                    .resolve_handle(&handle, cursor.as_deref())
                    .await
                    .map_err(|_| LoadError::Unavailable)?,
            )
        })
    }
    fn discussion(
        &self,
        work_id: String,
    ) -> PortFuture<Result<web::PublicDiscussionPage, LoadError>> {
        let vink = self.vink.clone();
        Box::pin(async move {
            let id = WorkId::parse(&work_id).ok_or(LoadError::NotFound)?;
            // Deliberately no request actor here, including with the development fixture.
            let page =
                vink.public_discussion(id, None, None)
                    .await
                    .map_err(|error| match error {
                        crate::application::discussion::DiscussionError::NotFound => {
                            LoadError::NotFound
                        }
                        _ => LoadError::Unavailable,
                    })?;
            to_web(&super::contract::PublicDiscussionPage::new(id, &page))
        })
    }
    fn endorsement_summaries(
        &self,
        work_id: String,
        comment_ids: Vec<String>,
    ) -> PortFuture<Result<web::EndorsementSummaries, LoadError>> {
        let vink = self.vink.clone();
        Box::pin(async move {
            let id = WorkId::parse(&work_id).ok_or(LoadError::NotFound)?;
            // Public counts only: no actor is resolved, as for `GET …/endorsements`.
            let ids = (!comment_ids.is_empty()).then(|| comment_ids.join(","));
            let summaries = vink
                .endorsement_summaries(id, ids.as_deref())
                .await
                .map_err(|error| match error {
                    crate::application::endorsement::EndorsementError::NotFound => {
                        LoadError::NotFound
                    }
                    _ => LoadError::Unavailable,
                })?;
            to_web(&super::contract::EndorsementSummaryList::from(&summaries))
        })
    }
    fn catalog(&self) -> PortFuture<Result<web::TagList, LoadError>> {
        let vink = self.vink.clone();
        Box::pin(async move {
            let page = vink
                .catalog_tags(Default::default())
                .await
                .map_err(|_| LoadError::Unavailable)?;
            to_web(&super::contract::TagList::from(&page))
        })
    }

    fn tag_branch(&self, parent: String) -> PortFuture<Result<web::TagList, LoadError>> {
        let vink = self.vink.clone();
        Box::pin(async move {
            let page = vink
                .catalog_tags(crate::application::catalog::ListTags {
                    parent: Some(parent),
                    ..Default::default()
                })
                .await
                .map_err(catalog_load_error)?;
            to_web(&super::contract::TagList::from(&page))
        })
    }

    fn resolve_tag(&self, slug: String) -> PortFuture<Result<web::TagResolution, LoadError>> {
        let vink = self.vink.clone();
        Box::pin(async move {
            let resolved = vink.resolve_tag(&slug).await.map_err(catalog_load_error)?;
            to_web(&super::contract::TagResolutionView::from(&resolved))
        })
    }

    fn authors(
        &self,
        q: String,
        cursor: Option<String>,
    ) -> PortFuture<Result<web::PublicAuthorPage, LoadError>> {
        let vink = self.vink.clone();
        Box::pin(async move {
            let page = vink
                .store()
                .discover_authors(DiscoverAuthors {
                    q: Some(q),
                    cursor,
                    limit: None,
                })
                .await
                .map_err(discovery_load_error)?;
            to_web(&page)
        })
    }

    fn works(
        &self,
        query: vink_web::discovery::ExploreQuery,
    ) -> PortFuture<Result<web::WorkList, LoadError>> {
        let vink = self.vink.clone();
        Box::pin(async move {
            // The home page is the first page of the unfiltered public search (ED-01: finite).
            let page = vink
                .discover_works(DiscoverWorks {
                    query: Some(query.q),
                    tags: query.tags,
                    cursor: query.cursor,
                    limit: None,
                })
                .await
                .map_err(discovery_load_error)?;
            to_web(&WorkList::from(&page))
        })
    }

    fn publication(&self, work_id: String) -> PortFuture<Result<web::Publication, LoadError>> {
        let vink = self.vink.clone();
        Box::pin(async move {
            let id = WorkId::parse(&work_id).ok_or(LoadError::NotFound)?;
            let work = vink.publication(id).await.map_err(load_error)?;
            to_web(&Publication::from(&work))
        })
    }

    fn reader(&self, work_id: String) -> PortFuture<Result<web::ReaderResponse, LoadError>> {
        let vink = self.vink.clone();
        Box::pin(async move {
            let id = WorkId::parse(&work_id).ok_or(LoadError::NotFound)?;
            let reader_work = vink.reader_work(id).await.map_err(load_error)?;
            let resp = super::contract::ReaderResponse::from(reader_work);
            to_web(&resp)
        })
    }

    fn author_relationships(
        &self,
        handle: String,
        direction: web::follow::FollowDirection,
        cursor: Option<String>,
    ) -> PortFuture<Result<web::follow::AuthorRelationshipsLoad, LoadError>> {
        let vink = self.vink.clone();
        Box::pin(async move {
            let domain_dir = match direction {
                web::follow::FollowDirection::Followers => {
                    crate::domain::follow::FollowDirection::Followers
                }
                web::follow::FollowDirection::Following => {
                    crate::domain::follow::FollowDirection::Following
                }
            };
            match vink
                .store()
                .public_relationships(&handle, domain_dir, Ok(cursor))
                .await
            {
                Ok(list) => {
                    let wire: web::follow::PublicRelationshipList = to_web(&list)?;
                    Ok(wire.into())
                }
                Err(crate::application::follow::FollowError::ListPrivate) => {
                    Ok(web::follow::AuthorRelationshipsLoad::Private)
                }
                Err(crate::application::follow::FollowError::Gone) => {
                    Ok(web::follow::AuthorRelationshipsLoad::Gone)
                }
                Err(crate::application::follow::FollowError::NotFound) => {
                    Ok(web::follow::AuthorRelationshipsLoad::Missing)
                }
                Err(_) => Err(LoadError::Unavailable),
            }
        })
    }
}

/// The App's route listing, generated once per process. Leptos generates it by rendering `App`
/// while a process-wide flag (`leptos_server::SuppressResourceLoad`) parks every Resource that
/// starts loading, on any thread. A page rendering meanwhile never resolves its Suspense, so
/// building a second router while the first serves stalled requests forever (#1042). The listing
/// depends only on `App`'s route tree, never on the state passed to [`routes`].
fn route_list() -> Vec<AxumRouteListing> {
    static ROUTES: OnceLock<Vec<AxumRouteListing>> = OnceLock::new();
    ROUTES.get_or_init(|| generate_route_list(App)).clone()
}

fn is_non_document_path(path: &str) -> bool {
    path.starts_with("/api/")
        || path == "/api"
        || path.starts_with("/health/")
        || path == "/health"
        || path.starts_with("/pkg/")
        || path.starts_with("/_v/")
        || path.starts_with("/_h/")
        || path.starts_with("/_z/")
        || path == "/robots.txt"
        || path == "/vink-service-worker.js"
        || (path.starts_with("/sitemap") && path.ends_with(".xml"))
}

async fn canonical_url_middleware(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let query = request.uri().query().unwrap_or("").to_owned();

    if !is_non_document_path(&path) {
        let is_read = matches!(method, Method::GET | Method::HEAD);
        if is_read {
            if let Some(location) = vink_web::routes::resolve_static_redirect(&path, &query)
                && let Ok(value) = HeaderValue::from_str(&location)
            {
                let mut response = StatusCode::MOVED_PERMANENTLY.into_response();
                let headers = response.headers_mut();
                headers.insert(header::LOCATION, value);
                headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                headers.insert(
                    HeaderName::from_static("x-robots-tag"),
                    HeaderValue::from_static(vink_web::routes::PRIVATE_ROBOTS_CONTENT),
                );
                headers.insert(
                    header::X_CONTENT_TYPE_OPTIONS,
                    HeaderValue::from_static("nosniff"),
                );
                return response;
            }
        } else if vink_web::routes::is_read_only_html_path(&path) {
            let mut response = StatusCode::METHOD_NOT_ALLOWED.into_response();
            let headers = response.headers_mut();
            headers.insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            headers.insert(
                HeaderName::from_static("x-robots-tag"),
                HeaderValue::from_static(vink_web::routes::PRIVATE_ROBOTS_CONTENT),
            );
            headers.insert(
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            );
            return response;
        }
    }

    let mut response = next.run(request).await;
    if !is_non_document_path(&path) && vink_web::routes::is_private_document(&path, &query) {
        let headers = response.headers_mut();
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        headers.insert(
            HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static(vink_web::routes::PRIVATE_ROBOTS_CONTENT),
        );
    }
    response
}

pub fn routes(state: &AppState) -> Router<AppState> {
    let reads: SharedPublicReads = Arc::new(PublicReadsAdapter {
        vink: state.vink.clone(),
    });
    let origin = SiteOrigin(state.public_origin.to_string());
    let fixture = state.identity.local_discussion_fixture_scope();
    let feed = FollowingFeedEnabled(state.following_feed_enabled);
    let legal = vink_web::server::LegalDraft(state.legal_draft);
    let reputation = vink_web::server::ReputationReadsEnabled(state.reputation_reads);
    let images = vink_web::server::WorkImagesEnabled(state.media.is_some());
    let recovery = vink_web::server::PasswordRecoveryOpen(
        state.recovery_fixture && state.sign_in_enabled && state.sign_in.is_some(),
    );
    let sign_in = SignInOpen(state.sign_in.is_some() && state.sign_in_enabled);
    let context = move || {
        // Author and relationship resources project a missing port as
        // LoadError::Unavailable, including in the serialized hydration seed.
        let unavailable = with_context(|parts: &axum::http::request::Parts| {
            parts.extensions.get::<DocumentUnavailable>().is_some()
        });
        if unavailable != Some(true) {
            provide_context(reads.clone());
        }
        // Reuse the authorized document read. A second lookup could disagree
        // with the redirect, status or metadata after concurrent withdrawal.
        if let Some(Some(read)) = with_context(|parts: &axum::http::request::Parts| {
            parts
                .extensions
                .get::<super::documents::SketchRead>()
                .cloned()
        }) {
            use super::documents::SketchRead;
            match read {
                SketchRead::List(list) => {
                    provide_context(vink_web::server::SketchListSeed(to_web(&*list)))
                }
                SketchRead::Detail(detail, others) => {
                    provide_context(vink_web::server::SketchSeed(to_web(&(&*detail, &*others))))
                }
            }
        } else if unavailable == Some(true) {
            provide_context(vink_web::server::SketchSeed(Err(LoadError::Unavailable)));
        }
        provide_context(origin.clone());
        provide_context(sign_in);
        provide_context(recovery);
        provide_context(feed);
        provide_context(legal);
        provide_context(reputation);
        provide_context(images);
        if let Some(scope) = &fixture {
            provide_context(LocalDiscussionFixture(scope.clone()));
        }
    };
    let options = state.leptos.clone();
    let content_root = std::path::Path::new(options.site_root.as_ref()).join("_h");
    let content_assets = Router::new()
        .nest_service("/_h", tower_http::services::ServeDir::new(content_root))
        .layer(middleware::map_response(
            |mut response: Response| async move {
                let cache = if response.status().is_success()
                    || response.status() == StatusCode::NOT_MODIFIED
                {
                    "public, max-age=31536000, immutable"
                } else {
                    "no-store"
                };
                response
                    .headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
                response
            },
        ));
    // The Product Web Push registration (#940) needs its worker at the origin root. The SSR
    // route list ends in a catch-all page, so a site file there would never reach the fallback.
    let service_worker = Router::new()
        .route_service(
            "/vink-service-worker.js",
            tower_http::services::ServeFile::new(
                std::path::Path::new(options.site_root.as_ref()).join("vink-service-worker.js"),
            ),
        )
        .layer(middleware::map_response(
            |mut response: Response| async move {
                response
                    .headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
                response
            },
        ));
    Router::new()
        .merge(content_assets)
        .merge(service_worker)
        .leptos_routes_with_context(state, route_list(), context.clone(), move || {
            shell(options.clone())
        })
        // Serves `site_root` files (the built `pkg/`), otherwise renders the not-found page.
        .fallback(file_and_error_handler_with_context::<AppState, _>(
            context, shell,
        ))
        .layer(middleware::from_fn(canonical_url_middleware))
}
