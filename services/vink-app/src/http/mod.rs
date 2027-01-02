//! HTTP adapter: API v1, health probes and the Leptos SSR host on one Axum router.

mod api;
mod appeals;
mod auth;
mod author_discovery;
mod author_works;
mod automation;
#[cfg(test)]
mod catalog_tests;
mod collections;
mod conditional;
pub mod contract;
mod documents;
mod drafts;
mod error;
mod feed;
mod follow;
mod handle;
mod health;
mod moderation;
mod moderation_history;
mod moderation_queue;
pub mod notifications;
mod profile;
pub mod proto;
#[cfg(test)]
mod proto_fixtures;
mod reports;
mod reputation;
mod saved_works;
mod sitemap;
mod sketches;
#[cfg(feature = "legacy-ssr")]
mod ssr;
mod staff_analytics;
mod staff_comment;
mod staff_emails;
mod staff_members;
mod staff_system;
mod taxonomy_playground;
pub mod wire;
pub mod work_images;
mod work_views;

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, header};
#[cfg(feature = "legacy-ssr")]
use leptos::config::LeptosOptions;
use sha2::{Digest, Sha256};
use tower_http::trace::TraceLayer;

pub use auth::staff::{StaffAdmin, StaffEntrance};
pub use auth::{AdmitFuture, SignInLimiter};
pub use error::ApiError;
pub use staff_analytics::StaffAnalytics;

use crate::application::Vink;
use crate::domain::abuse::{Network, TrustedProxies, client_address};
use crate::domain::ids::PrincipalId;
use crate::domain::work_view::ViewDigestKey;
use crate::identity::{IdentityClient, IdentityResolver, PrincipalDirectory};
use crate::persistence::PgStore;

/// Resolves the client network bucket from TCP peer and trusted `X-Forwarded-For` headers.
pub(super) fn client_network(
    state: &AppState,
    headers: &HeaderMap,
    peer: Option<SocketAddr>,
) -> Option<Network> {
    let peer = peer?.ip();
    let forwarded: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect();
    Some(Network::of(client_address(
        peer,
        &forwarded,
        &state.trusted_proxies,
    )))
}

pub(super) fn cookie(
    name: &str,
    value: &str,
    same_site: &str,
    max_age: i64,
) -> Option<HeaderValue> {
    HeaderValue::from_str(&format!(
        "{name}={value}; Path=/; Secure; HttpOnly; SameSite={same_site}; Max-Age={max_age}"
    ))
    .ok()
}

pub(super) fn single_cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = cookie_values(headers, name);
    let value = values.next()?;
    (values.next().is_none() && !value.is_empty()).then_some(value)
}

pub(super) fn cookie_values<'a>(
    headers: &'a HeaderMap,
    name: &str,
) -> impl Iterator<Item = &'a str> {
    headers
        .get_all(header::COOKIE)
        .into_iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter_map(move |(key, value)| (key == name).then_some(value))
}

#[derive(Clone)]
pub struct AppState {
    pub vink: Arc<Vink<PgStore>>,
    pub identity: Arc<dyn IdentityResolver>,
    /// The App's subject → principal bindings and suspensions, as read by sign-in (the same
    /// store the resolver reads; replaceable in tests).
    pub directory: Arc<dyn PrincipalDirectory>,
    /// Identity client for the sign-in routes; `None` answers `501 authority_not_configured`.
    pub sign_in: Option<IdentityClient>,
    /// Whether the sign-in routes may start new sessions (`VINK_AUTH_SIGN_IN`). Logout and the
    /// verification of existing sessions never depend on it.
    pub sign_in_enabled: bool,
    /// Whether Google OIDC sign-in routes may start or complete flows (`VINK_AUTH_GOOGLE`).
    /// Off by default everywhere; requires `sign_in_enabled` and Identity capability.
    pub google_enabled: bool,
    /// Only gates setup and confirmation. Identity always enforces an enrolled factor.
    pub two_factor_setup: bool,
    /// Whether bot tokens are accepted at all (`VINK_AUTOMATION`, #1280). Off by default
    /// everywhere; while off, a request carrying one is refused, never served as a guest.
    pub automation_enabled: bool,
    google_capabilities: Arc<auth::google::CapabilityCache>,
    recovery_fixture: bool,
    taxonomy_playground: bool,
    pub following_feed_enabled: bool,
    /// Presentation gate of the `/privacy` and `/terms` drafts (`VINK_LEGAL_DRAFT`).
    pub legal_draft: bool,
    pub reputation_reads: bool,
    /// Rate limits of the sign-in routes; by default the App database.
    pub limiter: Arc<dyn SignInLimiter>,
    /// Proxies whose `X-Forwarded-For` names the client network (`VINK_TRUSTED_PROXIES`).
    pub trusted_proxies: Arc<TrustedProxies>,
    /// The Identity process, probed by readiness (informational: public reading never waits on it).
    pub identity_probe: Option<IdentityClient>,
    /// Readiness refuses a database role that can change schema or roles (production profile).
    pub require_restricted_role: bool,
    readiness_pool: Option<sqlx::PgPool>,
    pub public_origin: Arc<str>,
    /// The Staff entrance (#744, `VINK_STAFF_ORIGIN`); `None` serves no Staff route.
    pub staff: Option<StaffEntrance>,
    /// The Staff analytics read (#1029): `VINK_STAFF_ANALYTICS`, the traffic link and its two
    /// read permits on the App pool.
    pub staff_analytics: StaffAnalytics,
    /// Search samples of `GET /api/v1/works` (#1035): off unless `vink-app serve` turns them on
    /// (`VINK_ANALYTICS_SEARCH`); recording never waits on the database.
    pub search_samples: crate::analytics_search::SearchSamples,
    #[cfg(feature = "legacy-ssr")]
    pub leptos: LeptosOptions,
    /// The Notification Service inbox (#348); `None` answers `503 dependency_unavailable`.
    pub notifications: Option<Arc<dyn crate::notification_inbox::NotificationInbox>>,
    pub(crate) push_socket: Option<crate::notification_inbox::SocketInbox>,
    pub(crate) push_environment: Option<Arc<str>>,
    push_canary: Option<Arc<std::collections::HashSet<PrincipalId>>>,
    /// Last verified badge counts, served as `stale` within their bound when a dependency fails.
    pub badges: Arc<notifications::BadgeCache>,
    /// Server key for HMAC work-view dedupe digests (`VINK_WORK_VIEW_DIGEST_KEY`); `None` in
    /// production without configuration fails view intake closed (`503 dependency_unavailable`).
    pub work_view_digest_key: Option<ViewDigestKey>,
    /// In-memory per-network view intake ceiling (`INGEST_LIMIT`, #343 CHOICE-06 A).
    pub work_view_limiter: Arc<work_views::IngestLimiter>,
    /// Private work images (`VINK_MEDIA_UPLOADS`, #1215); `None` (the default) answers `404`.
    pub media: Option<crate::media::MediaUploads>,
    /// Reading them back (`VINK_MEDIA_ROOT`, #1216); `None` (the default) answers `404`.
    pub image_files: Option<crate::media::ImageFiles>,
}

#[cfg(feature = "legacy-ssr")]
impl axum::extract::FromRef<AppState> for LeptosOptions {
    fn from_ref(state: &AppState) -> Self {
        state.leptos.clone()
    }
}

impl AppState {
    pub fn new(
        vink: Vink<PgStore>,
        identity: Arc<dyn IdentityResolver>,
        public_origin: &str,
        site_root: &Path,
    ) -> Self {
        #[cfg(not(feature = "legacy-ssr"))]
        let _ = site_root;
        #[cfg(feature = "legacy-ssr")]
        let leptos = LeptosOptions::builder()
            .output_name("vink")
            .site_root(site_root.to_string_lossy().into_owned())
            .site_pkg_dir("pkg")
            .build();
        let vink = Arc::new(vink);
        Self {
            directory: vink.clone(),
            limiter: vink.clone(),
            vink,
            identity,
            sign_in: None,
            sign_in_enabled: true,
            google_enabled: false,
            two_factor_setup: false,
            automation_enabled: false,
            google_capabilities: Arc::default(),
            recovery_fixture: false,
            taxonomy_playground: false,
            following_feed_enabled: true,
            legal_draft: true,
            reputation_reads: false,
            trusted_proxies: Arc::default(),
            identity_probe: None,
            require_restricted_role: false,
            readiness_pool: None,
            public_origin: Arc::from(public_origin),
            staff: None,
            staff_analytics: StaffAnalytics::default(),
            search_samples: crate::analytics_search::SearchSamples::off(),
            #[cfg(feature = "legacy-ssr")]
            leptos,
            notifications: None,
            push_socket: None,
            push_environment: None,
            push_canary: None,
            badges: Arc::default(),
            work_view_digest_key: None,
            work_view_limiter: Arc::default(),
            media: None,
            image_files: None,
        }
    }

    pub fn with_media_uploads(mut self, media: Option<crate::media::MediaUploads>) -> Self {
        self.media = media;
        self
    }

    pub fn with_image_files(mut self, files: Option<crate::media::ImageFiles>) -> Self {
        self.image_files = files;
        self
    }

    pub fn with_work_view_digest_key(mut self, key: Option<ViewDigestKey>) -> Self {
        self.work_view_digest_key = key;
        self
    }

    pub fn with_notification_inbox(
        mut self,
        inbox: Option<Arc<dyn crate::notification_inbox::NotificationInbox>>,
    ) -> Self {
        self.notifications = inbox;
        self
    }

    pub fn with_staff(mut self, staff: Option<StaffEntrance>) -> Self {
        self.staff = staff;
        self
    }

    pub fn with_sign_in(mut self, client: Option<IdentityClient>) -> Self {
        self.sign_in = client;
        self
    }

    #[cfg(any(test, feature = "recovery-fixture"))]
    pub fn for_password_recovery_fixture(mut self) -> Self {
        self.recovery_fixture = true;
        self
    }

    pub fn with_sign_in_enabled(mut self, enabled: bool) -> Self {
        self.sign_in_enabled = enabled;
        self
    }

    pub fn with_two_factor_setup(mut self, enabled: bool) -> Self {
        self.two_factor_setup = enabled;
        self
    }

    pub fn with_google_enabled(mut self, enabled: bool) -> Self {
        self.google_enabled = enabled;
        self
    }

    pub fn with_automation_enabled(mut self, enabled: bool) -> Self {
        self.automation_enabled = enabled;
        self
    }

    pub fn with_staff_analytics(mut self, analytics: StaffAnalytics) -> Self {
        self.staff_analytics = analytics;
        self
    }

    pub fn with_search_samples(mut self, samples: crate::analytics_search::SearchSamples) -> Self {
        self.search_samples = samples;
        self
    }

    pub fn with_reputation_reads(mut self, enabled: bool) -> Self {
        self.reputation_reads = enabled;
        self
    }

    pub fn with_legal_draft(mut self, enabled: bool) -> Self {
        self.legal_draft = enabled;
        self
    }

    pub fn with_following_feed_enabled(mut self, enabled: bool) -> Self {
        self.following_feed_enabled = enabled;
        self
    }

    pub fn with_limiter(mut self, limiter: Arc<dyn SignInLimiter>) -> Self {
        self.limiter = limiter;
        self
    }

    pub fn with_trusted_proxies(mut self, proxies: TrustedProxies) -> Self {
        self.trusted_proxies = Arc::new(proxies);
        self
    }

    pub fn with_directory(mut self, directory: Arc<dyn PrincipalDirectory>) -> Self {
        self.directory = directory;
        self
    }

    /// Connect the private Web Push channel. Production supplies an explicit canary cohort.
    pub fn with_web_push(
        mut self,
        environment: String,
        transport: crate::notification_inbox::InboxTransport,
        canary: Option<std::collections::HashSet<PrincipalId>>,
    ) -> Self {
        self.push_environment = Some(Arc::from(environment));
        self.push_socket = Some(crate::notification_inbox::SocketInbox::new(transport));
        self.push_canary = canary.map(Arc::new);
        self
    }

    fn push_admits(&self, actor: PrincipalId) -> bool {
        self.push_environment.is_some()
            && self
                .push_canary
                .as_ref()
                .is_none_or(|canary| canary.contains(&actor))
    }

    pub fn with_identity_probe(mut self, client: Option<IdentityClient>) -> Self {
        self.identity_probe = client;
        self
    }

    pub fn with_taxonomy_playground(
        mut self,
        config: &crate::config::Config,
        enabled: Option<&str>,
    ) -> Self {
        self.taxonomy_playground = config.taxonomy_playground(enabled);
        self
    }

    pub fn with_readiness_pool(mut self, pool: sqlx::PgPool) -> Self {
        self.readiness_pool = Some(pool);
        self
    }

    pub fn with_restricted_role_required(mut self, required: bool) -> Self {
        self.require_restricted_role = required;
        self
    }
}

/// The authenticated principal of a request, as decided by the server-side resolver. Only a
/// bound, unsuspended principal acts; an unbound subject or a suspended principal is `None` like
/// an anonymous request (`GET /api/v1/auth/session` tells them apart). When a dependency cannot
/// decide, the request fails with `dependency_unavailable` instead of being treated as anyone.
pub struct Actor(pub Option<PrincipalId>);

impl FromRequestParts<AppState> for Actor {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        // A bot was already verified, bound and admitted to this operation by the edge.
        if let Some(bot) = automation::actor(&parts.extensions) {
            return Ok(Self(Some(bot)));
        }
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|info| info.0);
        let resolution = state.identity.resolve(parts, peer).await;
        match resolution {
            crate::identity::Resolution::Unavailable => Err(ApiError::DependencyUnavailable),
            other => Ok(Self(other.principal())),
        }
    }
}

/// Own cursors belong to the authenticated credential, not just the resolved principal.
/// Only a domain-separated digest reaches private readers. It is never logged or serialized.
pub(super) struct PrivateSession {
    pub actor: PrincipalId,
    pub digest: [u8; 32],
}

impl PrivateSession {
    fn from_credential(actor: PrincipalId, credential: &str) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(b"vink-follow-own-session-v1");
        hasher.update(credential.as_bytes());
        Self {
            actor,
            digest: hasher.finalize().into(),
        }
    }
}

impl FromRequestParts<AppState> for PrivateSession {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let Actor(actor) = Actor::from_request_parts(parts, state).await?;
        let actor = actor.ok_or(ApiError::Unauthenticated)?;
        let credential =
            crate::identity::presented_credential(parts).ok_or(ApiError::Unauthenticated)?;
        Ok(Self::from_credential(actor, credential))
    }
}

/// Public API and health use exactly the same handlers and authorization in both modes.
fn routes(state: &AppState) -> Router<AppState> {
    let playground = if state.taxonomy_playground {
        {
            use tower_http::services::{ServeDir, ServeFile};
            let root = Path::new("target/ui-preview/leptos");
            Router::new()
                .route(
                    "/taxonomy-playground/",
                    axum::routing::get(async || {
                        axum::response::Html(include_str!("taxonomy_playground.html"))
                    }),
                )
                .route_service(
                    "/taxonomy-playground/vink-preview.css",
                    ServeFile::new(root.join("vink-preview.css")),
                )
                .nest_service("/taxonomy-playground/pkg", ServeDir::new(root.join("pkg")))
                .nest_service(
                    "/taxonomy-playground/fonts",
                    ServeDir::new(root.join("fonts")),
                )
        }
    } else {
        Router::new()
    };
    let mut api = api::routes(state.clone());
    if state.staff.is_some() {
        let staff_business = moderation::staff_routes()
            .merge(staff_members::routes())
            .merge(staff_system::routes())
            .merge(staff_analytics::routes())
            .merge(reports::staff_routes())
            .merge(appeals::staff_routes())
            .merge(moderation_history::staff_routes())
            .merge(staff_comment::routes())
            .route_layer(
                axum::middleware::from_extractor_with_state::<StaffAdmin, _>(state.clone()),
            );
        let staff = auth::staff::routes().merge(staff_business);
        api = api.nest("/staff", auth::staff::with_staff_policy(staff, state));
    }
    Router::new()
        .merge(playground)
        .merge(health::routes())
        .merge(sitemap::routes())
        .nest("/api/v1", api)
}

fn request_span<B>(request: &axum::http::Request<B>) -> tracing::Span {
    // Never log private query strings or the target of a private bookmark action.
    let path = request.uri().path();
    let path = if documents::candidate(path) {
        "/{public_document}"
    } else if path.starts_with("/api/v1/") && path.contains("/images") {
        "/api/v1/{private_image_route}"
    } else if path.starts_with("/api/v1/me/saved-works/") {
        "/api/v1/me/saved-works/{work_id}"
    } else if path.starts_with("/api/v1/moderation/reports/")
        || path.starts_with("/api/v1/staff/moderation/reports/")
        || path.starts_with("/api/v1/staff/feedback/")
    {
        "/api/v1/{report_route}"
    } else if path.contains("/collections") {
        "/api/v1/{collections_route}"
    } else {
        path
    };
    tracing::debug_span!("request", method = %request.method(), path)
}

pub use notifications::push_authority::start_push_authority;

pub fn api_router(state: AppState) -> Router {
    routes(&state)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            documents::probe,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            automation::guard,
        ))
        .layer(TraceLayer::new_for_http().make_span_with(request_span))
        .with_state(state)
}

#[cfg(not(feature = "legacy-ssr"))]
pub use api_router as router;

#[cfg(feature = "legacy-ssr")]
pub fn router(state: AppState) -> Router {
    routes(&state)
        .merge(ssr::routes(&state))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            documents::render,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            automation::guard,
        ))
        .layer(TraceLayer::new_for_http().make_span_with(request_span))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;
    use crate::identity::NoAuthority;
    use crate::persistence::lazy_pool;

    /// Nothing listens on port 1, so every database call fails like an outage.
    pub(super) fn outage_router() -> Router {
        let pool = lazy_pool("postgres://vink:unused@127.0.0.1:1/vink").unwrap();
        router(AppState::new(
            Vink::new(PgStore::new(pool)),
            Arc::new(NoAuthority),
            "http://127.0.0.1:3000",
            Path::new("target/site"),
        ))
    }

    async fn get(router: &Router, path: &str) -> (StatusCode, String) {
        let response = router
            .clone()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn api_composition_has_no_ssr_or_static_routes_and_keeps_private_guard() {
        let pool = lazy_pool("postgres://vink:unused@127.0.0.1:1/vink").unwrap();
        let router = api_router(AppState::new(
            Vink::new(PgStore::new(pool)),
            Arc::new(NoAuthority),
            "http://127.0.0.1:3000",
            Path::new("target/site"),
        ));
        for path in [
            "/",
            "/me",
            "/desk",
            "/settings",
            "/notifications",
            "/toi",
            "/ban-viet",
            "/pkg/vink.js",
            "/vink-service-worker.js",
        ] {
            assert_eq!(get(&router, path).await.0, StatusCode::NOT_FOUND, "{path}");
        }
        assert_eq!(get(&router, "/health/live").await.0, StatusCode::OK);
        assert_eq!(
            get(&router, "/api/v1/drafts").await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            get(&router, "/api/v1/works").await.0,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }

    #[cfg(feature = "legacy-ssr")]
    #[tokio::test]
    async fn ssr_router_matches_shared_canonical_url_fixture_for_get_head_and_post() {
        #[derive(serde::Deserialize)]
        struct Fixture {
            static_redirects: Vec<RedirectCase>,
        }
        #[derive(serde::Deserialize)]
        struct RedirectCase {
            id: String,
            input: String,
            status: u16,
            location: String,
            private: bool,
        }
        let data: Fixture = serde_json::from_str(include_str!(
            "../../../../docs/architecture/canonical-urls-fixtures.json"
        ))
        .expect("canonical URLs fixture parses");
        let router = outage_router();
        for case in &data.static_redirects {
            for method in [axum::http::Method::GET, axum::http::Method::HEAD] {
                let response = router
                    .clone()
                    .oneshot(
                        Request::builder()
                            .method(method.clone())
                            .uri(&case.input)
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(
                    response.status().as_u16(),
                    case.status,
                    "{} {} ({})",
                    method,
                    case.input,
                    case.id
                );
                assert_eq!(
                    response
                        .headers()
                        .get(header::LOCATION)
                        .and_then(|v| v.to_str().ok()),
                    Some(case.location.as_str()),
                    "{} {} ({})",
                    method,
                    case.input,
                    case.id
                );
                assert_eq!(
                    response
                        .headers()
                        .get(header::CACHE_CONTROL)
                        .and_then(|v| v.to_str().ok()),
                    Some("no-store"),
                    "{} {}",
                    method,
                    case.input
                );
                if case.private {
                    assert_eq!(
                        response
                            .headers()
                            .get("x-robots-tag")
                            .and_then(|v| v.to_str().ok()),
                        Some("noindex, nofollow"),
                        "{} {}",
                        method,
                        case.input
                    );
                }
                let body = response.into_body().collect().await.unwrap().to_bytes();
                assert!(
                    body.is_empty(),
                    "301 has empty body for {} {}",
                    method,
                    case.input
                );
            }
            let post = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method(axum::http::Method::POST)
                        .uri(&case.input)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                post.status(),
                StatusCode::METHOD_NOT_ALLOWED,
                "POST must not redirect {}",
                case.input
            );
            assert!(
                post.headers().get(header::LOCATION).is_none(),
                "POST must not set Location on {}",
                case.input
            );
        }

        // Canonical private routes serve 200 with noindex, nofollow and no-store (never redirect).
        for private_path in [
            "/me",
            "/me/saved",
            "/me/edit",
            "/settings",
            "/settings/account",
            "/settings/account/delete",
            "/settings/privacy",
            "/desk",
            "/desk/collections",
            "/desk/33333333-3333-4333-8333-333333333333/read",
            "/moderation",
            "/moderation/cases/33333333-3333-4333-8333-333333333333",
            "/notifications",
            "/notifications/comments/33333333-3333-4333-8333-333333333333/2",
            "/notifications/works/33333333-3333-4333-8333-333333333333/endorsers/44444444-4444-4444-8444-444444444444",
        ] {
            let response = router
                .clone()
                .oneshot(Request::get(private_path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{private_path}");
            assert!(
                response.headers().get(header::LOCATION).is_none(),
                "{private_path}"
            );
            assert_eq!(
                response
                    .headers()
                    .get("x-robots-tag")
                    .and_then(|v| v.to_str().ok()),
                Some("noindex, nofollow"),
                "{private_path}"
            );
            assert_eq!(
                response
                    .headers()
                    .get(header::CACHE_CONTROL)
                    .and_then(|v| v.to_str().ok()),
                Some("no-store"),
                "{private_path}"
            );
        }

        // /@handle/da-luu stays 404 + no-store + noindex, nofollow on SSR (never 301).
        let saved_legacy = router
            .clone()
            .oneshot(
                Request::get("/@an-nhien/da-luu")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(saved_legacy.status(), StatusCode::NOT_FOUND);
        assert!(saved_legacy.headers().get(header::LOCATION).is_none());
        assert_eq!(
            saved_legacy
                .headers()
                .get("x-robots-tag")
                .and_then(|v| v.to_str().ok()),
            Some("noindex, nofollow")
        );
        assert_eq!(
            saved_legacy
                .headers()
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-store")
        );
    }

    #[tokio::test]
    async fn database_outage_is_reported_not_hidden() {
        let router = outage_router();
        let (status, _) = get(&router, "/health/live").await;
        assert_eq!(status, StatusCode::OK);

        let (status, body) = get(&router, "/health/ready").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(body.contains(r#""database":"unavailable""#), "{body}");
        assert!(
            body.contains(r#""ai_moderation":"not_implemented""#),
            "{body}"
        );
        // Discussion is Vink-owned (03/11/2026); no external forum is a readiness integration.
        assert!(!body.contains("discourse"), "{body}");

        let (status, body) = get(&router, "/api/v1/works").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(body.contains("dependency_unavailable"), "{body}");

        // An unverifiable state is never guessed "not modified", and the error is not stored.
        for path in [
            "/api/v1/works",
            "/api/v1/works/33333333-3333-4333-8333-333333333333/publication",
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::get(path)
                        .header(header::IF_NONE_MATCH, "*")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE, "{path}");
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            assert!(response.headers().get(header::ETAG).is_none());
        }

        // #120 DISC-02/03: the public projection resolves no actor, so a database outage is its
        // only failure, and it is a 503, never an empty discussion. The private overlay refuses a
        // guest before touching storage.
        for path in [
            "/api/v1/works/33333333-3333-4333-8333-333333333333/discussion/public",
            "/api/v1/works/33333333-3333-4333-8333-333333333333/discussion/public/roots/0192f3a1-0000-7000-8000-000000000001/replies",
        ] {
            let response = router
                .clone()
                .oneshot(Request::get(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE, "{path}");
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            let body = String::from_utf8(bytes.to_vec()).unwrap();
            assert!(body.contains("dependency_unavailable"), "{body}");
            assert!(
                !body.contains("roots") && !body.contains("replies\""),
                "{body}"
            );
        }
        let (status, body) = get(
            &router,
            "/api/v1/works/33333333-3333-4333-8333-333333333333/discussion/me",
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(body.contains(r#""code":"unauthenticated""#), "{body}");

        let (status, body) = get(&router, "/?q=%C4%90%20%26%20100%25").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        let stream = body
            .split_once(r#"id="community-stream""#)
            .and_then(|(_, rest)| rest.split_once("</section>"))
            .map(|(region, _)| region)
            .expect("SSR renders the Explore results landmark");
        assert!(stream.contains(r#"data-testid="public-unavailable""#));
        assert!(stream.contains(r#"role="alert""#));
        assert!(stream.contains("Chưa tải được tác phẩm"));
        assert!(stream.contains(r#"href="/?q=%C4%90%20%26%20100%25""#));
        assert!(!stream.contains(r#"aria-busy="true""#));
        assert!(!stream.contains(r#"data-testid="public-no-results""#));
        assert!(body.contains("value=\"Đ &amp; 100%\""), "{body}");
        // #963: an unavailable read is noindex and publishes no canonical or share metadata;
        // those fields belong to a public projection that was actually read.
        let (head, _) = body
            .split_once("</head>")
            .expect("SSR renders a document head");
        assert!(head.contains("content=\"noindex\""), "{head}");
        assert!(!head.contains("rel=\"canonical\""), "{head}");
        assert!(!head.contains("property=\"og:"), "{head}");
        assert!(!body.contains("working_drafts"), "{body}");

        let (status, body) = get(&router, "/tac-pham/33333333-3333-4333-8333-333333333333").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(body.contains("Tạm thời chưa đọc được"), "{body}");
    }

    #[tokio::test]
    async fn private_routes_are_closed_without_an_auth_authority() {
        let router = outage_router();
        for path in ["/api/v1/drafts", "/api/v1/auth/session/account"] {
            let (status, body) = get(&router, path).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
            assert!(body.contains(r#""code":"unauthenticated""#), "{body}");
        }
    }

    async fn send(
        router: &Router,
        method: &str,
        path: &str,
        origin: Option<&str>,
        body: &str,
    ) -> (StatusCode, Option<String>, String) {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            // Forged identity headers never select an actor.
            .header("x-user-id", "22222222-2222-4222-8222-222222222222");
        if let Some(origin) = origin {
            request = request.header(header::ORIGIN, origin);
        }
        let response = router
            .clone()
            .oneshot(request.body(Body::from(body.to_owned())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let cache = response
            .headers()
            .get(header::CACHE_CONTROL)
            .map(|value| value.to_str().unwrap().to_owned());
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, cache, String::from_utf8_lossy(&body).into_owned())
    }

    /// LVE routes with no auth authority and the database down: nothing fabricates a principal,
    /// a success or a zero count.
    #[tokio::test]
    async fn endorsement_routes_fail_closed_and_report_outages() {
        let router = outage_router();
        let origin = Some("http://127.0.0.1:3000");
        let work = "/api/v1/works/33333333-3333-4333-8333-333333333333";
        let comment = format!(
            "{work}/discussion/comments/0192f3a1-0000-7000-8000-000000000001/endorsement/me"
        );
        let endorse = r#"{"expected_version":1,"endorsed":true,"observed_revision_id":"44444444-4444-4444-8444-444444444444"}"#;
        for (method, path, origin, body) in [
            ("GET", format!("{work}/endorsements/me"), None, ""),
            ("PUT", format!("{work}/endorsement/me"), origin, endorse),
            (
                "PUT",
                comment.clone(),
                origin,
                r#"{"expected_version":1,"endorsed":true}"#,
            ),
            // Authentication precedes body validation.
            (
                "PUT",
                format!("{work}/endorsement/me"),
                origin,
                r#"{"actor_id":"x"}"#,
            ),
        ] {
            let (status, cache, body) = send(&router, method, &path, origin, body).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}: {body}");
            assert!(body.contains(r#""code":"unauthenticated""#), "{body}");
            assert_eq!(cache.as_deref(), Some("no-store"), "{path}");
        }
        let (status, _, _) = send(&router, "PUT", &comment, None, "{}").await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "Origin is required for writes"
        );
        // Public summaries need no principal; an outage is 503 (never zero) and is not stored.
        let (status, cache, body) =
            send(&router, "GET", &format!("{work}/endorsements"), None, "").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
        assert!(body.contains("dependency_unavailable"), "{body}");
        assert!(!body.contains("count"), "{body}");
        assert_eq!(cache.as_deref(), Some("no-store"));
        // Input is validated before storage: these fail as 422/404 even while the database is down.
        let (status, _, body) = send(
            &router,
            "GET",
            &format!("{work}/endorsements?comment_ids=x"),
            None,
            "",
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(body.contains(r#""field":"comment_ids""#), "{body}");
        let (status, _, _) = send(
            &router,
            "GET",
            "/api/v1/works/not-a-work/endorsements",
            None,
            "",
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    /// Catalog reads (TAG-PR-03) need no actor: with the database down they say so (503, never an
    /// empty catalog), validate first, and are never stored. Private draft tags fail closed.
    #[tokio::test]
    async fn tag_routes_validate_report_outages_and_fail_closed() {
        let router = outage_router();
        let origin = Some("http://127.0.0.1:3000");
        for path in [
            "/api/v1/tags",
            "/api/v1/tags?facet=form",
            "/api/v1/tags/suggestions?q=h%E1%BB%93i&facet=theme&limit=5",
            "/api/v1/tags/slugs/k%C3%BD-%E1%BB%A9c",
        ] {
            let (status, cache, body) = send(&router, "GET", path, None, "").await;
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{path}: {body}");
            assert!(body.contains("dependency_unavailable"), "{body}");
            assert!(!body.contains(r#""tags""#) && !body.contains("suggestions"));
            assert_eq!(cache.as_deref(), Some("no-store"), "{path}");
        }
        for (path, field) in [
            ("/api/v1/tags?facet=genre", "facet"),
            ("/api/v1/tags?sort=label", "query"),
            ("/api/v1/tags/suggestions", "q"),
            ("/api/v1/tags/suggestions?q=%20-%20", "q"),
            ("/api/v1/tags/suggestions?q=ma&limit=11", "limit"),
            ("/api/v1/tags/suggestions?q=ma&limit=x", "query"),
            ("/api/v1/tags/suggestions?q=ma&facet=Theme", "facet"),
            ("/api/v1/tags/suggestions?q=ma&actor_id=1", "query"),
        ] {
            let (status, cache, body) = send(&router, "GET", path, None, "").await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path}: {body}");
            assert!(
                body.contains(&format!(r#""field":"{field}""#)),
                "{path}: {body}"
            );
            assert_eq!(cache.as_deref(), Some("no-store"));
        }
        // A malformed slug cannot name a tag.
        let (status, _, _) = send(
            &router,
            "GET",
            "/api/v1/tags/slugs/k%C3%BD--%E1%BB%A9c",
            None,
            "",
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        // There is no catalog write route, whatever the Origin or a forged identity header says.
        for (method, path) in [
            ("POST", "/api/v1/tags"),
            ("PUT", "/api/v1/tags/slugs/k%C3%BD-%E1%BB%A9c"),
            ("DELETE", "/api/v1/tags/slugs/k%C3%BD-%E1%BB%A9c"),
        ] {
            let (status, _, _) = send(&router, method, path, origin, r#"{"label":"Ký ức"}"#).await;
            assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{method} {path}");
        }
        let tags = "/api/v1/drafts/33333333-3333-4333-8333-333333333333/tags";
        let save = r#"{"expected_version":1,"form":null,"themes":[]}"#;
        for (method, body) in [
            ("GET", ""),
            ("PUT", save),
            // Authentication precedes body validation.
            (
                "PUT",
                r#"{"actor_id":"22222222-2222-4222-8222-222222222222"}"#,
            ),
        ] {
            let (status, cache, response) = send(&router, method, tags, origin, body).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method}: {response}");
            assert!(
                response.contains(r#""code":"unauthenticated""#),
                "{response}"
            );
            assert_eq!(cache.as_deref(), Some("no-store"));
        }
        let (status, _, _) = send(&router, "PUT", tags, None, save).await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "Origin is required for writes"
        );
    }

    /// Public search (TAG-PR-04): every malformed parameter is refused before the database is
    /// touched (the outage router would answer `503` otherwise), with the field to fix; a valid
    /// search during an outage is `503`, never an empty page, a validator or a stored error.
    #[tokio::test]
    async fn work_search_validates_before_reading_and_reports_outages() {
        let router = outage_router();
        let nine_tags = format!("/api/v1/works?{}", ["tag=a"; 9].join("&"));
        for (path, field) in [
            ("/api/v1/works?sort=newest", "query"),
            ("/api/v1/works?q=a&q=b", "query"),
            ("/api/v1/works?limit=3&limit=3", "query"),
            ("/api/v1/works?cursor=&cursor=", "query"),
            ("/api/v1/works?actor_id=1", "query"),
            ("/api/v1/works?q=%21%21%21", "q"),
            ("/api/v1/works?q=%25_", "q"),
            ("/api/v1/works?q=ma%00", "q"),
            ("/api/v1/works?tag=k%C3%BD--%E1%BB%A9c", "tag"),
            ("/api/v1/works?tag=%E2%80%A6", "tag"),
            ("/api/v1/works?tag=a&tag=b&tag=c&tag=d&tag=e", "tag"),
            (nine_tags.as_str(), "tag"),
            ("/api/v1/works?limit=0", "limit"),
            ("/api/v1/works?limit=25", "limit"),
            ("/api/v1/works?limit=x", "limit"),
            ("/api/v1/works?cursor=zz", "cursor"),
            // `q` is checked first, then `tag`, `limit` and `cursor`.
            ("/api/v1/works?cursor=zz&limit=0&tag=-&q=%21", "q"),
            ("/api/v1/works?cursor=zz&limit=0&tag=-", "tag"),
            ("/api/v1/works?cursor=zz&limit=0", "limit"),
        ] {
            let (status, cache, body) = send(&router, "GET", path, None, "").await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path}: {body}");
            assert!(
                body.contains(&format!(r#""field":"{field}""#)),
                "{path}: {body}"
            );
            assert_eq!(cache.as_deref(), Some("no-store"), "{path}");
        }
        for path in [
            "/api/v1/works?q=m%C6%B0a&tag=k%C3%BD-%E1%BB%A9c&tag=h%E1%BB%93i-%E1%BB%A9c&limit=24",
            // Blank values are absent, as an empty native form field submits them.
            "/api/v1/works?q=&tag=&limit=&cursor=",
            "/api/v1/works?q=+m%C6%B0a+",
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::get(path)
                        .header(header::IF_NONE_MATCH, "*")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE, "{path}");
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            assert!(response.headers().get(header::ETAG).is_none());
            let body = response.into_body().collect().await.unwrap().to_bytes();
            let body = String::from_utf8_lossy(&body);
            assert!(body.contains("dependency_unavailable"), "{body}");
            assert!(!body.contains(r#""works""#), "{body}");
        }
    }

    /// Catalog governance authority is constructed by the operator command only (#97 CHOICE-02
    /// A). No HTTP source may name it, so no route can change the catalog.
    #[test]
    fn http_never_holds_curator_authority() {
        // Spelled in pieces so that this test does not match itself.
        let authority = concat!("Curator", "Authority");
        let change = concat!("change_", "catalog");
        for (file, source) in [
            ("api.rs", include_str!("api.rs")),
            ("auth.rs", include_str!("auth.rs")),
            ("conditional.rs", include_str!("conditional.rs")),
            ("contract.rs", include_str!("contract.rs")),
            ("error.rs", include_str!("error.rs")),
            ("follow.rs", include_str!("follow.rs")),
            ("health.rs", include_str!("health.rs")),
            ("mod.rs", include_str!("mod.rs")),
            ("ssr.rs", include_str!("ssr.rs")),
            ("work_views.rs", include_str!("work_views.rs")),
        ] {
            assert!(!source.contains(authority), "{file} names {authority}");
            assert!(!source.contains(change), "{file} calls {change}");
        }
    }
}

/// The App against a fake Identity process on a real Unix socket: the production resolver,
/// client and router decide; only the server's answers are scripted.
#[cfg(test)]
mod identity_tests {
    mod two_factor;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use axum::body::Body;
    use axum::http::{HeaderMap, HeaderValue, Request, StatusCode, header};
    use axum::response::IntoResponse;
    use axum::routing::{get, post};
    use http_body_util::BodyExt;
    use prost::Message;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;
    use crate::application::ports::BoundPrincipal;
    use crate::domain::principal::{Standing, SubjectKey};
    use crate::identity::proto::rpc_pb;
    use crate::identity::{
        DirectoryFuture, DirectoryUnavailable, IdentityClient, IdentityService, PrincipalDirectory,
    };
    use crate::persistence::lazy_pool;

    fn fake_wants_pb(headers: &HeaderMap) -> bool {
        headers
            .get(header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("application/protobuf"))
    }

    fn fake_is_pb(headers: &HeaderMap) -> bool {
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("application/protobuf"))
    }

    fn fake_reply<P: Message>(
        pb_out: bool,
        status: StatusCode,
        json_val: Value,
        proto: P,
    ) -> axum::response::Response {
        let (ct, bytes) = if pb_out {
            ("application/protobuf", proto.encode_to_vec())
        } else {
            (
                "application/json",
                serde_json::to_vec(&json_val).unwrap_or_default(),
            )
        };
        let mut response = (status, Body::from(bytes)).into_response();
        response
            .headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static(ct));
        response
    }

    fn fake_err(pb_out: bool, status: StatusCode, code: &str) -> axum::response::Response {
        fake_reply(
            pb_out,
            status,
            json!({ "error": { "code": code, "message": "x" } }),
            rpc_pb::ErrorEnvelope {
                error: Some(rpc_pb::ErrorBody {
                    code: code.to_owned(),
                    message: "x".to_owned(),
                }),
            },
        )
    }

    const BOUND: &str = "22222222-2222-4222-8222-222222222222";
    const SUSPENDED: &str = "33333333-3333-4333-8333-333333333333";

    /// The App's binding table as the tests need it, keyed by subject id.
    struct Directory;

    impl PrincipalDirectory for Directory {
        fn lookup<'a>(&'a self, subject: &'a SubjectKey) -> DirectoryFuture<'a> {
            let principal = |raw| PrincipalId::parse(raw).unwrap();
            let answer = match subject.id() {
                "bound-subject" => Ok(Some(BoundPrincipal {
                    principal: principal(BOUND),
                    standing: Standing::Active,
                })),
                "suspended-subject" | SUSPENDED => Ok(Some(BoundPrincipal {
                    principal: principal(SUSPENDED),
                    standing: Standing::Suspended,
                })),
                "directory-down" => Err(DirectoryUnavailable),
                _ => Ok(None),
            };
            Box::pin(std::future::ready(answer))
        }
    }

    fn authenticated(subject: &str) -> Value {
        json!({
            "outcome": "authenticated",
            "subject": { "authority": "vink-identity", "id": subject },
            "authenticated_at": "2026-11-07T10:01:00Z",
            "session": { "id": "s", "expires_at": "2026-12-07T10:01:00Z" }
        })
    }

    static REVOKED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    /// Revocations of tests that must not race the exact assertions on [`REVOKED`].
    static REPLACED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    /// Staff revocations (#744), apart from the Product assertions.
    static STAFF_REVOKED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    async fn fake_challenge(
        headers: HeaderMap,
        bytes: axum::body::Bytes,
    ) -> axum::response::Response {
        let pb_out = fake_wants_pb(&headers);
        let email = if fake_is_pb(&headers) {
            rpc_pb::SignInChallengeRequest::decode(bytes)
                .ok()
                .and_then(|r| r.email)
                .unwrap_or_default()
        } else {
            serde_json::from_slice::<Value>(&bytes)
                .ok()
                .and_then(|v| v["email"].as_str().map(str::to_owned))
                .unwrap_or_default()
        };
        match email.as_str() {
            "invalid" => fake_err(pb_out, StatusCode::UNPROCESSABLE_ENTITY, "invalid_email"),
            "limited@vi-du.vn" => fake_err(pb_out, StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            "down@vi-du.vn" => (StatusCode::BAD_GATEWAY, "proxy").into_response(),
            _ => fake_reply(
                pb_out,
                StatusCode::ACCEPTED,
                json!({
                    "challenge": "vink_c1.handle-for-tests",
                    "expires_at": "2099-01-01T00:00:00Z"
                }),
                rpc_pb::ChallengeIssuedResponse {
                    challenge: "vink_c1.handle-for-tests".into(),
                    expires_at_rfc3339: "2099-01-01T00:00:00Z".into(),
                },
            ),
        }
    }

    /// The challenge cookie names the subject the fake authenticates; the code decides refusals.
    async fn fake_complete(
        headers: HeaderMap,
        bytes: axum::body::Bytes,
    ) -> axum::response::Response {
        let pb_out = fake_wants_pb(&headers);
        let (subject, code, purpose) = if fake_is_pb(&headers) {
            let pb = rpc_pb::SignInCompleteRequest::decode(bytes).unwrap_or_default();
            (
                pb.challenge.unwrap_or_default(),
                pb.code.unwrap_or_default(),
                pb.purpose.map(|p| {
                    if p == rpc_pb::SessionPurpose::Staff as i32 {
                        "staff".to_owned()
                    } else {
                        "product".to_owned()
                    }
                }),
            )
        } else {
            let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            (
                body["challenge"].as_str().unwrap_or_default().to_string(),
                body["code"].as_str().unwrap_or_default().to_string(),
                body.get("purpose")
                    .and_then(|p| p.as_str())
                    .map(str::to_owned),
            )
        };
        let rejected = |reason: &str, pb_reason: i32| {
            fake_reply(
                pb_out,
                StatusCode::OK,
                json!({ "outcome": "rejected", "reason": reason }),
                rpc_pb::SignInResponse {
                    outcome: Some(rpc_pb::sign_in_response::Outcome::Rejected(
                        rpc_pb::SignInRejected { reason: pb_reason },
                    )),
                },
            )
        };
        if let Some(purpose) = purpose {
            assert_eq!(purpose, "staff", "only Staff sends a purpose");
            let echo = (subject != "no-echo").then_some("staff");
            // #747 Q14: a current Identity names both factors; `no-factors` is an older one.
            let factors = if subject == "no-factors" {
                json!(null)
            } else {
                json!(["password", "email_code"])
            };
            let pb_factors = if subject == "no-factors" {
                vec![]
            } else {
                vec![
                    rpc_pb::AuthenticationFactor::Password as i32,
                    rpc_pb::AuthenticationFactor::EmailCode as i32,
                ]
            };
            let mut answer = json!({
                "outcome": "authenticated",
                "subject": { "authority": "vink-identity", "id": subject },
                "authenticated_at": "2026-11-07T10:01:00Z",
                "session": {
                    "id": "s",
                    "credential": format!("vink_t1_for-{subject}"),
                    "expires_at": "2099-01-01T00:00:00Z",
                    "purpose": echo
                }
            });
            if !factors.is_null() {
                answer["factors"] = factors;
            }
            let pb_purpose = if echo.is_some() {
                rpc_pb::SessionPurpose::Staff as i32
            } else {
                rpc_pb::SessionPurpose::Unspecified as i32
            };
            return fake_reply(
                pb_out,
                StatusCode::OK,
                answer,
                rpc_pb::SignInResponse {
                    outcome: Some(rpc_pb::sign_in_response::Outcome::Authenticated(
                        rpc_pb::SignInAuthenticated {
                            subject: Some(rpc_pb::Subject {
                                authority: "vink-identity".into(),
                                id: subject.clone(),
                            }),
                            authenticated_at_rfc3339: "2026-11-07T10:01:00Z".into(),
                            session: Some(rpc_pb::IssuedSession {
                                id: "s".into(),
                                credential: format!("vink_t1_for-{subject}"),
                                expires_at_rfc3339: "2099-01-01T00:00:00Z".into(),
                                purpose: pb_purpose,
                            }),
                            factors: pb_factors,
                        },
                    )),
                },
            );
        }
        match code.as_str() {
            "000000" => rejected(
                "invalid_code",
                rpc_pb::ChallengeRejection::InvalidCode as i32,
            ),
            "111111" => rejected(
                "challenge_closed",
                rpc_pb::ChallengeRejection::ChallengeClosed as i32,
            ),
            "222222" => rejected(
                "account_disabled",
                rpc_pb::ChallengeRejection::AccountDisabled as i32,
            ),
            "333333" => rejected("promoted_to_admin", 99),
            _ => fake_reply(
                pb_out,
                StatusCode::OK,
                json!({
                    "outcome": "authenticated",
                    "subject": { "authority": "vink-identity", "id": subject },
                    "authenticated_at": "2026-11-07T10:01:00Z",
                    "session": {
                        "id": "s",
                        "credential": format!("vink_s1_for-{subject}"),
                        "expires_at": "2099-01-01T00:00:00Z"
                    }
                }),
                rpc_pb::SignInResponse {
                    outcome: Some(rpc_pb::sign_in_response::Outcome::Authenticated(
                        rpc_pb::SignInAuthenticated {
                            subject: Some(rpc_pb::Subject {
                                authority: "vink-identity".into(),
                                id: subject.clone(),
                            }),
                            authenticated_at_rfc3339: "2026-11-07T10:01:00Z".into(),
                            session: Some(rpc_pb::IssuedSession {
                                id: "s".into(),
                                credential: format!("vink_s1_for-{subject}"),
                                expires_at_rfc3339: "2099-01-01T00:00:00Z".into(),
                                purpose: rpc_pb::SessionPurpose::Product as i32,
                            }),
                            factors: vec![],
                        },
                    )),
                },
            ),
        }
    }

    /// `password/sign-in`: Product answers a session; Staff (#747 Q14) answers the second-factor
    /// handle, except `old-identity`, which plays an Identity that predates Staff MFA.
    async fn fake_password(
        headers: HeaderMap,
        bytes: axum::body::Bytes,
    ) -> axum::response::Response {
        let pb_out = fake_wants_pb(&headers);
        let (username, staff) = if fake_is_pb(&headers) {
            let pb = rpc_pb::SignInPasswordRequest::decode(bytes).unwrap_or_default();
            (
                pb.username.unwrap_or_default(),
                pb.purpose == Some(rpc_pb::SessionPurpose::Staff as i32),
            )
        } else {
            let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            (
                body["username"].as_str().unwrap_or_default().to_string(),
                body.get("purpose")
                    .is_some_and(|purpose| purpose == "staff"),
            )
        };
        let rejected = |reason: &str, pb_reason: i32| {
            fake_reply(
                pb_out,
                StatusCode::OK,
                json!({ "outcome": "rejected", "reason": reason }),
                rpc_pb::SignInPasswordResponse {
                    outcome: Some(rpc_pb::sign_in_password_response::Outcome::Rejected(
                        rpc_pb::SignInPasswordRejected { reason: pb_reason },
                    )),
                },
            )
        };
        match username.as_str() {
            "wrong" => {
                return rejected(
                    "invalid_credentials",
                    rpc_pb::SignInPasswordRejection::InvalidCredentials as i32,
                );
            }
            "disabled" => {
                return rejected(
                    "account_disabled",
                    rpc_pb::SignInPasswordRejection::AccountDisabled as i32,
                );
            }
            "limited" => return fake_err(pb_out, StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            _ => {}
        }
        if staff && username != "old-identity" {
            return fake_reply(
                pb_out,
                StatusCode::OK,
                json!({
                    "outcome": "second_factor_required",
                    "challenge": format!("vink_c1.second-factor-for-{username}"),
                    "expires_at": "2099-01-01T00:00:00Z"
                }),
                rpc_pb::SignInPasswordResponse {
                    outcome: Some(
                        rpc_pb::sign_in_password_response::Outcome::SecondFactorRequired(
                            rpc_pb::SignInPasswordSecondFactorRequired {
                                challenge: format!("vink_c1.second-factor-for-{username}"),
                                expires_at_rfc3339: "2099-01-01T00:00:00Z".into(),
                            },
                        ),
                    ),
                },
            );
        }
        let (prefix, purpose, pb_purpose) = if staff {
            (
                "vink_t1_for-",
                json!("staff"),
                rpc_pb::SessionPurpose::Staff as i32,
            )
        } else {
            (
                "vink_s1_for-",
                json!(null),
                rpc_pb::SessionPurpose::Product as i32,
            )
        };
        fake_reply(
            pb_out,
            StatusCode::OK,
            json!({
                "outcome": "authenticated",
                "subject": { "authority": "vink-identity", "id": username },
                "authenticated_at": "2026-11-07T10:01:00Z",
                "session": {
                    "id": "s",
                    "credential": format!("{prefix}{username}"),
                    "expires_at": "2099-01-01T00:00:00Z",
                    "purpose": purpose
                }
            }),
            rpc_pb::SignInPasswordResponse {
                outcome: Some(rpc_pb::sign_in_password_response::Outcome::Authenticated(
                    rpc_pb::SignInPasswordAuthenticated {
                        subject: Some(rpc_pb::Subject {
                            authority: "vink-identity".into(),
                            id: username.clone(),
                        }),
                        authenticated_at_rfc3339: "2026-11-07T10:01:00Z".into(),
                        session: Some(rpc_pb::IssuedSession {
                            id: "s".into(),
                            credential: format!("{prefix}{username}"),
                            expires_at_rfc3339: "2099-01-01T00:00:00Z".into(),
                            purpose: pb_purpose,
                        }),
                    },
                )),
            },
        )
    }

    async fn fake_revoke(headers: HeaderMap, bytes: axum::body::Bytes) -> axum::response::Response {
        let pb_out = fake_wants_pb(&headers);
        let (credential, staff) = if fake_is_pb(&headers) {
            let pb = rpc_pb::RevokeSessionRequest::decode(bytes).unwrap_or_default();
            (
                pb.credential.unwrap_or_default(),
                pb.purpose == Some(rpc_pb::SessionPurpose::Staff as i32),
            )
        } else {
            let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            (
                body["credential"].as_str().unwrap_or_default().to_string(),
                body.get("purpose")
                    .is_some_and(|purpose| purpose == "staff"),
            )
        };
        if credential == "unavailable" {
            return fake_err(
                pb_out,
                StatusCode::SERVICE_UNAVAILABLE,
                "dependency_unavailable",
            );
        }
        if credential.starts_with("vink_t1_") != staff {
            return fake_reply(
                pb_out,
                StatusCode::OK,
                json!({ "revoked": false }),
                rpc_pb::RevokeSessionResponse { revoked: false },
            );
        }
        if credential.starts_with("vink_s1_isolated-") {
            REPLACED.lock().unwrap().push(credential);
        } else if credential.starts_with("vink_t1_") {
            STAFF_REVOKED.lock().unwrap().push(credential);
        } else {
            REVOKED.lock().unwrap().push(credential);
        }
        fake_reply(
            pb_out,
            StatusCode::OK,
            json!({ "revoked": true }),
            rpc_pb::RevokeSessionResponse { revoked: true },
        )
    }

    /// Answers by the presented credential, in the provider's wire format.
    async fn fake_verify(headers: HeaderMap, bytes: axum::body::Bytes) -> axum::response::Response {
        let pb_out = fake_wants_pb(&headers);
        let (credential, purpose) = if fake_is_pb(&headers) {
            let pb = rpc_pb::VerifyCredentialRequest::decode(bytes).unwrap_or_default();
            (
                pb.credential.unwrap_or_default(),
                pb.purpose.map(|p| {
                    if p == rpc_pb::SessionPurpose::Staff as i32 {
                        "staff".to_owned()
                    } else {
                        "product".to_owned()
                    }
                }),
            )
        } else {
            let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            (
                body["credential"].as_str().unwrap_or_default().to_string(),
                body.get("purpose")
                    .and_then(|p| p.as_str())
                    .map(str::to_owned),
            )
        };
        let pb_auth = |authority: &str,
                       subject: &str,
                       auth_at: &str,
                       session: Option<rpc_pb::SessionFacts>| {
            rpc_pb::VerifyCredentialResponse {
                outcome: Some(rpc_pb::verify_credential_response::Outcome::Authenticated(
                    rpc_pb::VerifyCredentialAuthenticated {
                        subject: Some(rpc_pb::Subject {
                            authority: authority.to_owned(),
                            id: subject.to_owned(),
                        }),
                        authenticated_at_rfc3339: auth_at.to_owned(),
                        session,
                    },
                )),
            }
        };
        let pb_rej = |reason: Option<i32>| rpc_pb::VerifyCredentialResponse {
            outcome: Some(rpc_pb::verify_credential_response::Outcome::Rejected(
                rpc_pb::VerifyCredentialRejected { reason },
            )),
        };
        match purpose.as_deref() {
            // Product keeps the pre-#744 wire: no purpose field (AC-10).
            None => {
                if credential.starts_with("vink_t1_") {
                    return fake_reply(
                        pb_out,
                        StatusCode::OK,
                        json!({ "outcome": "rejected", "reason": "wrong_purpose" }),
                        pb_rej(Some(rpc_pb::CredentialRejection::WrongPurpose as i32)),
                    );
                }
            }
            Some(purpose) => {
                assert_eq!(purpose, "staff", "only Staff sends a purpose");
                let staff = |subject: &str, echo: Option<&str>| {
                    let mut answer = authenticated(subject);
                    answer["session"]["purpose"] = json!(echo);
                    let pb_echo = echo.map(|e| {
                        if e == "staff" {
                            rpc_pb::SessionPurpose::Staff as i32
                        } else {
                            rpc_pb::SessionPurpose::Product as i32
                        }
                    });
                    fake_reply(
                        pb_out,
                        StatusCode::OK,
                        answer,
                        pb_auth(
                            "vink-identity",
                            subject,
                            "2026-11-07T10:01:00Z",
                            Some(rpc_pb::SessionFacts {
                                id: "s".into(),
                                expires_at_rfc3339: "2026-12-07T10:01:00Z".into(),
                                purpose: pb_echo,
                            }),
                        ),
                    )
                };
                return match credential.as_str() {
                    "staff-bound" => staff("bound-subject", Some("staff")),
                    "staff-suspended" => staff("suspended-subject", Some("staff")),
                    "staff-unbound" => staff("someone-new", Some("staff")),
                    "staff-directory-down" => staff("directory-down", Some("staff")),
                    "staff-no-echo" => staff("bound-subject", None),
                    "staff-product-echo" => staff("bound-subject", Some("product")),
                    // A pre-#744 provider rejects the unknown request field.
                    "staff-old-identity" => {
                        fake_err(pb_out, StatusCode::BAD_REQUEST, "malformed_request")
                    }
                    "unavailable" => fake_err(
                        pb_out,
                        StatusCode::SERVICE_UNAVAILABLE,
                        "dependency_unavailable",
                    ),
                    _ => fake_reply(
                        pb_out,
                        StatusCode::OK,
                        json!({ "outcome": "rejected", "reason": "wrong_purpose" }),
                        pb_rej(Some(rpc_pb::CredentialRejection::WrongPurpose as i32)),
                    ),
                };
            }
        }
        let pb_bound = |subject: &str| {
            pb_auth(
                "vink-identity",
                subject,
                "2026-11-07T10:01:00Z",
                Some(rpc_pb::SessionFacts {
                    id: "s".into(),
                    expires_at_rfc3339: "2026-12-07T10:01:00Z".into(),
                    purpose: None,
                }),
            )
        };
        match credential.as_str() {
            "rejected" => fake_reply(
                pb_out,
                StatusCode::OK,
                json!({ "outcome": "rejected" }),
                pb_rej(None),
            ),
            "revoked" => fake_reply(
                pb_out,
                StatusCode::OK,
                json!({ "outcome": "rejected", "reason": "revoked" }),
                pb_rej(Some(rpc_pb::CredentialRejection::Revoked as i32)),
            ),
            "authenticated" => fake_reply(
                pb_out,
                StatusCode::OK,
                json!({
                    "outcome": "authenticated",
                    "subject": { "authority": "test-fixture", "id": "fixture-subject-0001" },
                    "authenticated_at": "2026-11-02T00:00:00Z"
                }),
                pb_auth(
                    "test-fixture",
                    "fixture-subject-0001",
                    "2026-11-02T00:00:00Z",
                    None,
                ),
            ),
            "bound" => fake_reply(
                pb_out,
                StatusCode::OK,
                authenticated("bound-subject"),
                pb_bound("bound-subject"),
            ),
            "suspended" => fake_reply(
                pb_out,
                StatusCode::OK,
                authenticated("suspended-subject"),
                pb_bound("suspended-subject"),
            ),
            "directory-down" => fake_reply(
                pb_out,
                StatusCode::OK,
                authenticated("directory-down"),
                pb_bound("directory-down"),
            ),
            "bad-subject" => fake_reply(
                pb_out,
                StatusCode::OK,
                authenticated("has space"),
                pb_bound("has space"),
            ),
            "no-authority" => fake_err(
                pb_out,
                StatusCode::NOT_IMPLEMENTED,
                "authority_not_configured",
            ),
            "unavailable" => fake_err(
                pb_out,
                StatusCode::SERVICE_UNAVAILABLE,
                "dependency_unavailable",
            ),
            "caller" => fake_err(pb_out, StatusCode::UNAUTHORIZED, "caller_unauthenticated"),
            "malformed" => {
                if pb_out {
                    let mut resp =
                        (StatusCode::OK, Body::from(b"\xff\xff\xff".as_slice())).into_response();
                    resp.headers_mut().insert(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("application/protobuf"),
                    );
                    resp
                } else {
                    (StatusCode::OK, "{\"outcome\":").into_response()
                }
            }
            "unknown-outcome" => fake_reply(
                pb_out,
                StatusCode::OK,
                json!({ "outcome": "admin" }),
                rpc_pb::VerifyCredentialResponse { outcome: None },
            ),
            "slow" => {
                tokio::time::sleep(Duration::from_secs(3)).await;
                fake_reply(
                    pb_out,
                    StatusCode::OK,
                    json!({ "outcome": "rejected" }),
                    pb_rej(None),
                )
            }
            _ => fake_err(pb_out, StatusCode::BAD_REQUEST, "malformed_request"),
        }
    }

    struct Fake {
        dir: PathBuf,
        socket: PathBuf,
        uid: u32,
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    const EMAIL_SESSION: &str = "018f3c2e-0000-7000-8000-00000000a001";
    async fn fake_identity(name: &str) -> Fake {
        let dir = std::env::temp_dir().join(format!("vink-app-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let socket = dir.join("id.sock");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let app = Router::new()
            .route("/identity/v1/verify-credential", post(fake_verify))
            .route("/identity/v1/sign-in/challenges", post(fake_challenge))
            .route("/identity/v1/sign-in/complete", post(fake_complete))
            .route("/identity/v1/password/sign-in", post(fake_password))
            .route("/identity/v1/sessions/revoke", post(fake_revoke))
            .route(
                "/identity/v1/email/verified",
                post(|headers: HeaderMap, bytes: axum::body::Bytes| async move {
                    let pb_out = fake_wants_pb(&headers);
                    let credential = if fake_is_pb(&headers) {
                        rpc_pb::VerifyCredentialRequest::decode(bytes)
                            .unwrap()
                            .credential
                            .unwrap()
                    } else {
                        let body: Value = serde_json::from_slice(&bytes).unwrap();
                        body["credential"].as_str().unwrap().to_owned()
                    };
                    assert_eq!(credential, "bound");
                    fake_reply(
                        pb_out,
                        StatusCode::OK,
                        json!({
                            "session_id": EMAIL_SESSION,
                            "verified_email": "writer@example.test",
                        }),
                        rpc_pb::VerifiedEmailResponse {
                            session_id: EMAIL_SESSION.into(),
                            verified_email: "writer@example.test".into(),
                        },
                    )
                }),
            )
            .route(
                "/identity/v1/capabilities",
                get(|headers: HeaderMap| async move {
                    let pb_out = fake_wants_pb(&headers);
                    fake_reply(
                        pb_out,
                        StatusCode::OK,
                        json!({
                            "contract": "vink.identity.v1",
                            "authority": "not_configured",
                            "operations": { "verify_credential": "not_configured" }
                        }),
                        rpc_pb::CapabilitiesResponse {
                            contract: "vink.identity.v1".into(),
                            authority: rpc_pb::Availability::NotConfigured as i32,
                            operations: None,
                        },
                    )
                }),
            );
        tokio::spawn(async move { axum::serve(listener, app).await });
        let uid = std::fs::metadata(&dir).unwrap().uid();
        Fake { dir, socket, uid }
    }

    /// Admits everything; the PostgreSQL limiter is `tests/postgres/abuse.rs`.
    struct Unlimited;

    impl SignInLimiter for Unlimited {
        fn admit<'a>(
            &'a self,
            _: &'a crate::domain::abuse::RateLimit,
            _: crate::domain::abuse::Network,
        ) -> AdmitFuture<'a> {
            Box::pin(std::future::ready(Ok(
                crate::domain::abuse::Admission::Admitted,
            )))
        }

        fn admit_principal<'a>(
            &'a self,
            _: &'a crate::domain::abuse::RateLimit,
            _: PrincipalId,
        ) -> AdmitFuture<'a> {
            Box::pin(std::future::ready(Ok(
                crate::domain::abuse::Admission::Admitted,
            )))
        }
    }

    /// Refuses (`Some`) or cannot count (`None`), and records the networks it was asked about.
    struct Scripted {
        refuse: Option<u32>,
        seen: std::sync::Mutex<Vec<crate::domain::abuse::Network>>,
    }

    impl SignInLimiter for Scripted {
        fn admit<'a>(
            &'a self,
            _: &'a crate::domain::abuse::RateLimit,
            network: crate::domain::abuse::Network,
        ) -> AdmitFuture<'a> {
            self.seen.lock().unwrap().push(network);
            let answer = match self.refuse {
                Some(seconds) => Ok(crate::domain::abuse::Admission::Refused {
                    retry_after_seconds: seconds,
                }),
                None => Err(crate::application::ports::StoreError::Unavailable(
                    "counter down".into(),
                )),
            };
            Box::pin(std::future::ready(answer))
        }

        fn admit_principal<'a>(
            &'a self,
            _: &'a crate::domain::abuse::RateLimit,
            _: PrincipalId,
        ) -> AdmitFuture<'a> {
            unreachable!("sign-in counts networks only")
        }
    }

    const PEER: ([u8; 4], u16) = ([203, 0, 113, 9], 50_000);

    fn state(socket: &Path, server_uid: u32) -> AppState {
        let pool = lazy_pool("postgres://vink:unused@127.0.0.1:1/vink").unwrap();
        let client = IdentityClient::with_timeout(
            socket.to_path_buf(),
            server_uid,
            Duration::from_millis(400),
        );
        AppState::new(
            Vink::new(PgStore::new(pool)),
            Arc::new(IdentityService::new(client.clone(), Arc::new(Directory))),
            "http://127.0.0.1:3000",
            Path::new("target/site"),
        )
        .with_directory(Arc::new(Directory))
        .with_sign_in(Some(client.clone()))
        .with_identity_probe(Some(client))
        .with_limiter(Arc::new(Unlimited))
    }

    fn with_peer(state: AppState, peer: SocketAddr) -> Router {
        router(state).layer(axum::Extension(ConnectInfo(peer)))
    }

    fn app(socket: &Path, server_uid: u32) -> Router {
        with_peer(state(socket, server_uid), SocketAddr::from(PEER))
    }

    async fn call(
        router: &Router,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> (StatusCode, axum::http::HeaderMap, String) {
        let mut request = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = match body {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        }
        .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, headers, String::from_utf8_lossy(&body).into_owned())
    }

    fn set_cookies(headers: &axum::http::HeaderMap) -> Vec<String> {
        headers
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().to_string())
            .collect()
    }

    async fn call_wire(
        router: &Router,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<Vec<u8>>,
    ) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
        let mut request = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request
            .body(body.map_or_else(Body::empty, Body::from))
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, headers, body.to_vec())
    }

    /// Epic #884 PR 03: a negotiated Product route answers the representation `Accept` chose,
    /// with `Vary: Accept`, keeps its status/cookie/cache policy and refuses in the same codec;
    /// the JSON-only aliases of the rollback window stay JSON.
    #[tokio::test]
    async fn negotiated_auth_routes_answer_in_the_chosen_codec() {
        use crate::http::proto::{auth_pb, common_pb};
        let router = app(Path::new("/unused-negotiation.sock"), 1);
        const PROTO: (&str, &str) = ("accept", "application/protobuf, application/json;q=0.5");

        let (got, headers, body) =
            call_wire(&router, "GET", "/api/v1/auth/session", &[PROTO], None).await;
        assert_eq!(got, StatusCode::OK);
        assert_eq!(headers[header::CONTENT_TYPE], "application/protobuf");
        assert_eq!(headers[header::VARY], "Accept");
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        let session = auth_pb::SessionState::decode(body.as_slice()).unwrap();
        assert_eq!(session.state, auth_pb::SessionStateKind::Anonymous as i32);

        // An older caller without Accept, or asking for JSON, reads the same JSON as before.
        for accept in [None, Some(("accept", "application/json"))] {
            let headers: Vec<_> = accept.into_iter().collect();
            let (got, answer, body) =
                call_wire(&router, "GET", "/api/v1/auth/session", &headers, None).await;
            assert_eq!(got, StatusCode::OK);
            assert_eq!(answer[header::CONTENT_TYPE], "application/json");
            assert_eq!(answer[header::VARY], "Accept");
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                json!({"state": "anonymous"})
            );
        }

        let (got, headers, body) = call_wire(
            &router,
            "GET",
            "/api/v1/auth/session",
            &[("accept", "text/html")],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::NOT_ACCEPTABLE);
        assert_eq!(headers[header::CONTENT_TYPE], "application/json");
        assert!(String::from_utf8_lossy(&body).contains("not_acceptable"));

        // An extractor's refusal (no session) is an ErrorEnvelope in Protobuf.
        let (got, headers, body) = call_wire(
            &router,
            "GET",
            "/api/v1/auth/session/account",
            &[PROTO],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::UNAUTHORIZED);
        assert_eq!(headers[header::CONTENT_TYPE], "application/protobuf");
        let envelope = common_pb::ErrorEnvelope::decode(body.as_slice()).unwrap();
        assert_eq!(envelope.error.unwrap().code, "unauthenticated");

        // A Protobuf command without its credential fields is refused before Identity is called.
        let login = auth_pb::LoginRequest {
            username: None,
            password: Some("correct-horse-battery-staple".into()),
            email: None,
        }
        .encode_to_vec();
        let (got, headers, body) = call_wire(
            &router,
            "POST",
            "/api/v1/auth/login",
            &[ORIGIN, PROTO, ("content-type", "application/protobuf")],
            Some(login.clone()),
        )
        .await;
        assert_eq!(got, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(headers[header::CONTENT_TYPE], "application/protobuf");
        let error = common_pb::ErrorEnvelope::decode(body.as_slice())
            .unwrap()
            .error
            .unwrap();
        assert_eq!(
            (error.code.as_str(), error.field.as_deref()),
            ("validation_failed", Some("email"))
        );

        // Unsafe methods keep the Product Origin check ahead of any decoding.
        let (got, _, _) = call_wire(
            &router,
            "POST",
            "/api/v1/auth/login",
            &[
                ("origin", "https://other.example"),
                PROTO,
                ("content-type", "application/protobuf"),
            ],
            Some(login),
        )
        .await;
        assert_eq!(got, StatusCode::FORBIDDEN);

        let (got, headers, body) = call_wire(
            &router,
            "POST",
            "/api/v1/auth/login",
            &[
                ORIGIN,
                PROTO,
                ("content-type", "application/json"),
                ("content-type", "application/json"),
            ],
            Some(br#"{"username":"","password":""}"#.to_vec()),
        )
        .await;
        assert_eq!(got, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(headers[header::CONTENT_TYPE], "application/protobuf");
        let error = common_pb::ErrorEnvelope::decode(body.as_slice())
            .unwrap()
            .error
            .unwrap();
        assert_eq!(error.code, "unsupported_media_type");

        // The rollback alias stays JSON whatever the caller prefers.
        let (got, headers, _) = call_wire(
            &router,
            "POST",
            "/api/v1/auth/password/login",
            &[ORIGIN, PROTO, ("content-type", "application/json")],
            Some(br#"{"username":"","password":""}"#.to_vec()),
        )
        .await;
        assert_ne!(got, StatusCode::OK);
        assert_eq!(headers[header::CONTENT_TYPE], "application/json");
        assert!(!headers.contains_key(header::VARY));
    }

    #[tokio::test]
    async fn recovery_routes_fail_closed_and_bind_the_operation_to_the_browser_context() {
        let path = Path::new("/unused-recovery-fixture.sock");
        let closed = app(path, 1);
        let fixture = with_peer(
            state(path, 1).for_password_recovery_fixture(),
            SocketAddr::from(PEER),
        );
        let start = "/api/v1/auth/password/reset/challenges";
        let complete = "/api/v1/auth/password/reset/complete";
        let status = "/api/v1/auth/password/reset/status";
        for (method, path) in [("POST", start), ("POST", complete), ("GET", status)] {
            let (code, headers, _) = call(&closed, method, path, &[ORIGIN], Some("{}")).await;
            assert_eq!(code, StatusCode::NOT_IMPLEMENTED);
            assert_eq!(headers[header::CACHE_CONTROL], "no-store");
            assert!(!headers.contains_key(header::SET_COOKIE));
        }
        let (code, _, _) = call(
            &fixture,
            "POST",
            start,
            &[("origin", "https://other.example")],
            Some("{}"),
        )
        .await;
        assert_eq!(code, StatusCode::FORBIDDEN);
        let request_id = uuid::Uuid::now_v7();
        let operation = uuid::Uuid::now_v7();
        let other = uuid::Uuid::now_v7();
        let cookie = format!(
            "__Host-vink_reset=vink_c1.{}.{}",
            other.simple(),
            "a".repeat(43)
        );
        let resend =
            json!({"email":"fixture@example.test","previous_request_id":request_id}).to_string();
        let (code, _, _) = call(
            &fixture,
            "POST",
            start,
            &[ORIGIN, ("cookie", &cookie)],
            Some(&resend),
        )
        .await;
        assert_eq!(code, StatusCode::CONFLICT);
        let req=json!({"request_id":request_id,"operation_id":operation,"password":"fixture-password","code":"000000"}).to_string();
        let (code, _, body) = call(
            &fixture,
            "POST",
            complete,
            &[ORIGIN, ("cookie", &cookie)],
            Some(&req),
        )
        .await;
        assert_eq!(code, StatusCode::CONFLICT);
        assert!(body.contains("recovery_context_changed"));
        let (code, _, body) = call(
            &fixture,
            "GET",
            status,
            &[
                ("cookie", &cookie),
                ("x-vink-request-id", &request_id.to_string()),
                ("x-vink-operation-id", &operation.to_string()),
            ],
            None,
        )
        .await;
        assert_eq!(code, StatusCode::CONFLICT);
        assert!(body.contains("recovery_context_changed"));
    }

    const ORIGIN: (&str, &str) = ("origin", "http://127.0.0.1:3000");

    #[tokio::test]
    async fn verified_email_is_private_and_no_store() {
        let fake = fake_identity("verified-email").await;
        let router = app(&fake.socket, fake.uid);
        const STATUS: &str = "/api/v1/auth/email";
        let session = ("cookie", "__Host-vink_session=bound");
        for (headers, expected) in [
            (vec![], StatusCode::UNAUTHORIZED),
            (
                vec![("authorization", "Bearer bound")],
                StatusCode::UNAUTHORIZED,
            ),
            (
                vec![("cookie", "__Host-vink_session=authenticated")],
                StatusCode::FORBIDDEN,
            ),
            (
                vec![("cookie", "__Host-vink_session=suspended")],
                StatusCode::FORBIDDEN,
            ),
            (
                vec![(
                    "cookie",
                    "__Host-vink_session=bound; __Host-vink_session=bound",
                )],
                StatusCode::UNAUTHORIZED,
            ),
        ] {
            let (got, headers, _) = call(&router, "GET", STATUS, &headers, None).await;
            assert_eq!(got, expected);
            assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        }
        let (got, headers, body) = call(&router, "GET", STATUS, &[session], None).await;
        assert_eq!(got, StatusCode::OK);
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&body).unwrap(),
            json!({
                "principal_id": BOUND,
                "session_id": EMAIL_SESSION,

                "verified_email": "writer@example.test",
            })
        );
        for path in [
            "/api/v1/auth/email/attachment/challenges",
            "/api/v1/auth/email/attachment/complete",
        ] {
            assert_eq!(
                call(&router, "POST", path, &[ORIGIN, session], Some("{}"))
                    .await
                    .0,
                StatusCode::NOT_FOUND
            );
        }
    }

    #[tokio::test]
    async fn bindings_and_suspensions_decide_after_identity_authenticates() {
        let fake = fake_identity("bindings").await;
        let router = app(&fake.socket, fake.uid);
        for (credential, drafts_status, state) in [
            ("authenticated", 401, Some("needs_principal")),
            ("suspended", 401, Some("suspended")),
            ("revoked", 401, Some("anonymous")),
            ("directory-down", 503, None),
            ("bad-subject", 503, None),
        ] {
            for carrier in [
                (
                    header::AUTHORIZATION.as_str(),
                    format!("Bearer {credential}"),
                ),
                (
                    header::COOKIE.as_str(),
                    format!("__Host-vink_session={credential}"),
                ),
            ] {
                let headers = [(carrier.0, carrier.1.as_str())];
                let (got, body) = drafts(&router, &headers).await;
                assert_eq!(
                    got.as_u16(),
                    drafts_status,
                    "{credential} {}: {body}",
                    carrier.0
                );
                let (got, _, body) =
                    call(&router, "GET", "/api/v1/auth/session", &headers, None).await;
                match state {
                    Some(state) => {
                        assert_eq!(got, StatusCode::OK, "{credential}");
                        assert!(body.contains(&format!(r#""state":"{state}""#)), "{body}");
                    }
                    None => assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE, "{credential}"),
                }
            }
        }
        // A bound, active principal acts (the standing needs no App database). The account
        // that normally rides along (#492) is unreadable here, so it is left out.
        let (got, _, body) = call(
            &router,
            "GET",
            "/api/v1/auth/session",
            &[("cookie", "__Host-vink_session=bound")],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::OK);
        assert!(body.contains(BOUND) && !body.contains("account"), "{body}");
        // A suspended principal cannot provision itself a fresh principal.
        let (got, _, body) = call(
            &router,
            "POST",
            "/api/v1/auth/principal",
            &[ORIGIN, ("cookie", "__Host-vink_session=suspended")],
            Some(r#"{"pen_name":"Tên mới"}"#),
        )
        .await;
        assert_eq!(got, StatusCode::FORBIDDEN, "{body}");
        assert!(body.contains("principal_suspended"), "{body}");
        let (got, _, _) = call(
            &router,
            "POST",
            "/api/v1/auth/principal",
            &[ORIGIN],
            Some(r#"{"pen_name":"Tên mới"}"#),
        )
        .await;
        assert_eq!(got, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself() {
        let fake = fake_identity("sign-in").await;
        let router = app(&fake.socket, fake.uid);
        // Cross-site or origin-less unsafe requests are refused before Identity is asked.
        let (got, _, _) = call(
            &router,
            "POST",
            "/api/v1/auth/sign-in/challenges",
            &[],
            Some(r#"{"email":"a@vi-du.vn"}"#),
        )
        .await;
        assert_eq!(got, StatusCode::FORBIDDEN);

        let (got, headers, body) = call(
            &router,
            "POST",
            "/api/v1/auth/sign-in/challenges",
            &[ORIGIN],
            Some(r#"{"email":"a@vi-du.vn"}"#),
        )
        .await;
        assert_eq!(got, StatusCode::ACCEPTED, "{body}");
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        assert!(
            !body.contains("vink_c1"),
            "the handle never reaches page scripts: {body}"
        );
        let cookies = set_cookies(&headers);
        assert_eq!(cookies.len(), 1, "{cookies:?}");
        assert!(cookies[0].starts_with("__Host-vink_sign_in=vink_c1.handle-for-tests; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age="), "{cookies:?}");

        for (email, status, code) in [
            ("invalid", 422, "validation_failed"),
            ("limited@vi-du.vn", 429, "rate_limited"),
            ("down@vi-du.vn", 503, "dependency_unavailable"),
        ] {
            let (got, _, body) = call(
                &router,
                "POST",
                "/api/v1/auth/sign-in/challenges",
                &[ORIGIN],
                Some(&format!(r#"{{"email":"{email}"}}"#)),
            )
            .await;
            assert_eq!(got.as_u16(), status, "{email}: {body}");
            assert!(body.contains(code), "{body}");
        }
        // A forged subject in the body is refused.
        let (got, _, _) = call(
            &router,
            "POST",
            "/api/v1/auth/sign-in/complete",
            &[ORIGIN, ("cookie", "__Host-vink_sign_in=new-subject")],
            Some(r#"{"code":"123456","subject":"bound-subject"}"#),
        )
        .await;
        assert_eq!(got, StatusCode::UNPROCESSABLE_ENTITY);

        let complete = |cookie: &'static str, code: &'static str| {
            let router = router.clone();
            async move {
                call(
                    &router,
                    "POST",
                    "/api/v1/auth/sign-in/complete",
                    &[ORIGIN, ("cookie", cookie)],
                    Some(&format!(r#"{{"code":"{code}"}}"#)),
                )
                .await
            }
        };
        // New subject: a session cookie, no principal, the challenge cookie cleared.
        let (got, headers, body) = complete("__Host-vink_sign_in=new-subject", "123 456").await;
        assert_eq!(got, StatusCode::OK, "{body}");
        assert_eq!(body, r#"{"state":"needs_principal"}"#);
        let cookies = set_cookies(&headers);
        assert!(cookies.iter().any(|c| c.starts_with(
            "__Host-vink_session=vink_s1_for-new-subject; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age="
        )), "{cookies:?}");
        assert!(
            cookies
                .iter()
                .any(|c| c.starts_with("__Host-vink_sign_in=; ")),
            "{cookies:?}"
        );
        assert!(!body.contains("vink_s1"));
        // Existing, active principal.
        let (got, _, body) = complete("__Host-vink_sign_in=bound-subject", "123456").await;
        assert_eq!(got, StatusCode::OK);
        assert!(
            body.contains(r#""state":"active""#) && body.contains(BOUND),
            "{body}"
        );

        // Refusals keep their meaning; a wrong code keeps the challenge for another attempt.
        for (code, status, error, clears) in [
            ("000000", 422, "code_rejected", false),
            ("111111", 409, "challenge_closed", true),
            ("222222", 403, "account_disabled", true),
            ("333333", 503, "dependency_unavailable", false),
            ("12345", 422, "validation_failed", false),
        ] {
            let (got, headers, body) = complete("__Host-vink_sign_in=new-subject", code).await;
            assert_eq!(got.as_u16(), status, "{code}: {body}");
            assert!(body.contains(error), "{code}: {body}");
            let cookies = set_cookies(&headers);
            assert!(
                !cookies.iter().any(|c| c.starts_with("__Host-vink_session")),
                "{code}"
            );
            assert_eq!(!cookies.is_empty(), clears, "{code}: {cookies:?}");
        }
        // No challenge cookie: closed, Identity not asked for a session.
        let (got, _, _) = complete("theme=dark", "123456").await;
        assert_eq!(got, StatusCode::CONFLICT);

        // Suspended principal or an undecidable directory: the fresh session is revoked and
        // never delivered.
        REVOKED.lock().unwrap().clear();
        let (got, headers, body) =
            complete("__Host-vink_sign_in=suspended-subject", "123456").await;
        assert_eq!(got, StatusCode::FORBIDDEN, "{body}");
        assert!(body.contains("principal_suspended"));
        assert!(
            !set_cookies(&headers)
                .iter()
                .any(|c| c.starts_with("__Host-vink_session"))
        );
        let (got, headers, _) = complete("__Host-vink_sign_in=directory-down", "123456").await;
        assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE);
        assert!(
            !set_cookies(&headers)
                .iter()
                .any(|c| c.starts_with("__Host-vink_session"))
        );
        assert_eq!(
            REVOKED.lock().unwrap().as_slice(),
            [
                "vink_s1_for-suspended-subject",
                "vink_s1_for-directory-down"
            ]
        );
    }

    #[tokio::test]
    async fn logout_clears_the_cookie_only_after_identity_revoked() {
        let fake = fake_identity("logout").await;
        let router = app(&fake.socket, fake.uid);
        let (got, headers, _) = call(
            &router,
            "DELETE",
            "/api/v1/auth/session",
            &[ORIGIN, ("cookie", "__Host-vink_session=vink_s1_logout-me")],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::NO_CONTENT);
        assert_eq!(
            set_cookies(&headers),
            ["__Host-vink_session=; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=0"]
        );
        assert!(
            REVOKED
                .lock()
                .unwrap()
                .iter()
                .any(|c| c == "vink_s1_logout-me")
        );
        // Identity down: the cookie stays so logout can be retried.
        let (got, headers, _) = call(
            &router,
            "DELETE",
            "/api/v1/auth/session",
            &[ORIGIN, ("cookie", "__Host-vink_session=unavailable")],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE);
        assert!(set_cookies(&headers).is_empty());
        // Nothing presented: idempotent success. Cross-site: refused.
        let (got, _, _) = call(&router, "DELETE", "/api/v1/auth/session", &[ORIGIN], None).await;
        assert_eq!(got, StatusCode::NO_CONTENT);
        let (got, _, _) = call(
            &router,
            "DELETE",
            "/api/v1/auth/session",
            &[
                ("origin", "https://evil.example"),
                ("cookie", "__Host-vink_session=x"),
            ],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::FORBIDDEN);
    }

    /// D-05 abuse protection at the App edge: a refused, uncountable or unattributable request
    /// never reaches Identity (whose answers below would be 202/503 otherwise).
    #[tokio::test]
    async fn sign_in_is_counted_per_network_before_identity_and_fails_closed() {
        let fake = fake_identity("limits").await;
        let challenge = |router: Router| async move {
            call(
                &router,
                "POST",
                "/api/v1/auth/sign-in/challenges",
                &[ORIGIN],
                Some(r#"{"email":"down@vi-du.vn"}"#),
            )
            .await
        };
        let complete = |router: Router| async move {
            call(
                &router,
                "POST",
                "/api/v1/auth/sign-in/complete",
                &[ORIGIN, ("cookie", "__Host-vink_sign_in=new-subject")],
                Some(r#"{"code":"123456"}"#),
            )
            .await
        };
        let refusing = Arc::new(Scripted {
            refuse: Some(42),
            seen: Default::default(),
        });
        let router = with_peer(
            state(&fake.socket, fake.uid).with_limiter(refusing.clone()),
            SocketAddr::from(PEER),
        );
        for (got, headers, body) in [
            challenge(router.clone()).await,
            complete(router.clone()).await,
        ] {
            assert_eq!(got, StatusCode::TOO_MANY_REQUESTS, "{body}");
            assert!(body.contains(r#""code":"rate_limited""#), "{body}");
            assert_eq!(headers[header::RETRY_AFTER], "42");
            assert_eq!(headers[header::CACHE_CONTROL], "no-store");
            assert!(set_cookies(&headers).is_empty());
        }
        assert_eq!(refusing.seen.lock().unwrap().len(), 2);

        // The counter is down: 503, never an unlimited request.
        let down = Arc::new(Scripted {
            refuse: None,
            seen: Default::default(),
        });
        let router = with_peer(
            state(&fake.socket, fake.uid).with_limiter(down),
            SocketAddr::from(PEER),
        );
        for (got, _, body) in [
            challenge(router.clone()).await,
            complete(router.clone()).await,
        ] {
            assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE, "{body}");
            assert!(body.contains("dependency_unavailable"), "{body}");
        }
        // No peer address: cannot be attributed, refused.
        let (got, _, _) = challenge(super::router(state(&fake.socket, fake.uid))).await;
        assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE);
        // Identity's own ceiling (per address) passes through without a Retry-After guess.
        let (got, headers, body) = call(
            &app(&fake.socket, fake.uid),
            "POST",
            "/api/v1/auth/sign-in/challenges",
            &[ORIGIN],
            Some(r#"{"email":"limited@vi-du.vn"}"#),
        )
        .await;
        assert_eq!(got, StatusCode::TOO_MANY_REQUESTS, "{body}");
        assert!(headers.get(header::RETRY_AFTER).is_none());
    }

    /// A forged `X-Forwarded-For` cannot choose the bucket of a direct client; behind a trusted
    /// proxy the right-most untrusted hop is the client, whatever was prepended.
    #[tokio::test]
    async fn forwarded_for_selects_the_bucket_only_behind_a_trusted_proxy() {
        use crate::domain::abuse::{Network, TrustedProxies};
        let fake = fake_identity("proxies").await;
        let ask = |peer: SocketAddr, proxies: &str| {
            let recorder = Arc::new(Scripted {
                refuse: Some(1),
                seen: Default::default(),
            });
            let router = with_peer(
                state(&fake.socket, fake.uid)
                    .with_limiter(recorder.clone())
                    .with_trusted_proxies(TrustedProxies::parse(proxies).unwrap()),
                peer,
            );
            async move {
                call(
                    &router,
                    "POST",
                    "/api/v1/auth/sign-in/challenges",
                    &[ORIGIN, ("x-forwarded-for", "198.51.100.1, 192.0.2.66")],
                    Some(r#"{"email":"a@vi-du.vn"}"#),
                )
                .await;
                recorder.seen.lock().unwrap()[0]
            }
        };
        let ip = |raw: &str| raw.parse::<std::net::IpAddr>().unwrap();
        let direct = SocketAddr::from(PEER);
        assert_eq!(ask(direct, "").await, Network::of(ip("203.0.113.9")));
        assert_eq!(
            ask(direct, "10.0.0.0/8").await,
            Network::of(ip("203.0.113.9")),
            "an untrusted peer's header is ignored"
        );
        let proxy = SocketAddr::from(([10, 0, 0, 5], 40_000));
        assert_eq!(
            ask(proxy, "10.0.0.0/8").await,
            Network::of(ip("192.0.2.66"))
        );
    }

    /// Production activation stays explicit: with sign-in disabled no session can start, but an
    /// existing one is still verified and can log out. Signing in again revokes the session the
    /// browser held before.
    #[tokio::test]
    async fn disabled_sign_in_keeps_logout_and_a_new_sign_in_replaces_the_old_session() {
        let fake = fake_identity("activation").await;
        let closed = with_peer(
            state(&fake.socket, fake.uid).with_sign_in_enabled(false),
            SocketAddr::from(PEER),
        );
        for (path, body) in [
            (
                "/api/v1/auth/sign-in/challenges",
                r#"{"email":"a@vi-du.vn"}"#,
            ),
            ("/api/v1/auth/sign-in/complete", r#"{"code":"123456"}"#),
        ] {
            let (got, _, body) = call(&closed, "POST", path, &[ORIGIN], Some(body)).await;
            assert_eq!(got, StatusCode::NOT_IMPLEMENTED, "{path}: {body}");
            assert!(body.contains("authority_not_configured"), "{body}");
        }
        let (got, _, _) = call(
            &closed,
            "DELETE",
            "/api/v1/auth/session",
            &[
                ORIGIN,
                ("cookie", "__Host-vink_session=vink_s1_isolated-logout"),
            ],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::NO_CONTENT);
        let (got, _, body) = call(
            &closed,
            "GET",
            "/api/v1/auth/session",
            &[("cookie", "__Host-vink_session=bound")],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::OK);
        assert!(body.contains(r#""state":"active""#), "{body}");

        let (got, headers, _) = call(
            &app(&fake.socket, fake.uid),
            "POST",
            "/api/v1/auth/sign-in/complete",
            &[
                ORIGIN,
                (
                    "cookie",
                    "__Host-vink_sign_in=bound-subject; __Host-vink_session=vink_s1_isolated-old",
                ),
            ],
            Some(r#"{"code":"123456"}"#),
        )
        .await;
        assert_eq!(got, StatusCode::OK);
        assert!(
            set_cookies(&headers)
                .iter()
                .any(|c| c.starts_with("__Host-vink_session=vink_s1_for-bound-subject"))
        );
        let replaced = REPLACED.lock().unwrap().clone();
        assert!(
            replaced.contains(&"vink_s1_isolated-logout".to_string())
                && replaced.contains(&"vink_s1_isolated-old".to_string()),
            "{replaced:?}"
        );
    }

    #[tokio::test]
    async fn sign_in_is_closed_without_an_identity_service() {
        let pool = lazy_pool("postgres://vink:unused@127.0.0.1:1/vink").unwrap();
        let router = router(AppState::new(
            Vink::new(PgStore::new(pool)),
            Arc::new(crate::identity::NoAuthority),
            "http://127.0.0.1:3000",
            Path::new("target/site"),
        ));
        for (method, path, body) in [
            (
                "POST",
                "/api/v1/auth/sign-in/challenges",
                Some(r#"{"email":"a@vi-du.vn"}"#),
            ),
            (
                "POST",
                "/api/v1/auth/sign-in/complete",
                Some(r#"{"code":"123456"}"#),
            ),
        ] {
            let (got, _, body) = call(&router, method, path, &[ORIGIN], body).await;
            assert_eq!(got, StatusCode::NOT_IMPLEMENTED, "{path}: {body}");
            assert!(body.contains("authority_not_configured"));
        }
        let (got, _, body) = call(
            &router,
            "GET",
            "/api/v1/auth/session",
            &[("cookie", "__Host-vink_session=x")],
            None,
        )
        .await;
        assert_eq!(
            (got, body.as_str()),
            (StatusCode::OK, r#"{"state":"anonymous"}"#)
        );
    }

    async fn drafts(router: &Router, headers: &[(&str, &str)]) -> (StatusCode, String) {
        let mut request = Request::get("/api/v1/drafts");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = router
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn identity_answers_never_grant_and_outages_stay_distinct() {
        let fake = fake_identity("answers").await;
        let router = app(&fake.socket, fake.uid);
        for (credential, status, code) in [
            ("rejected", 401, "unauthenticated"),
            // No principal binding exists: an authenticated subject is still nobody.
            ("authenticated", 401, "unauthenticated"),
            ("suspended", 401, "unauthenticated"),
            ("no-authority", 401, "unauthenticated"),
            ("unavailable", 503, "dependency_unavailable"),
            ("caller", 503, "dependency_unavailable"),
            ("malformed", 503, "dependency_unavailable"),
            ("unknown-outcome", 503, "dependency_unavailable"),
            ("slow", 503, "dependency_unavailable"),
        ] {
            let bearer = format!("Bearer {credential}");
            let forged = [
                (header::AUTHORIZATION.as_str(), bearer.as_str()),
                ("x-user-id", "11111111-1111-4111-8111-111111111111"),
                ("x-vink-principal", "11111111-1111-4111-8111-111111111111"),
            ];
            let (got, body) = drafts(&router, &forged).await;
            assert_eq!(got.as_u16(), status, "{credential}: {body}");
            assert!(
                body.contains(&format!(r#""code":"{code}""#)),
                "{credential}: {body}"
            );
        }
        // Endorsement own state resolves the actor the same way: an authenticated subject
        // without a principal binding is nobody, and an undecidable credential is an outage.
        for (credential, status) in [
            ("authenticated", 401),
            ("rejected", 401),
            ("unavailable", 503),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::get(
                        "/api/v1/works/33333333-3333-4333-8333-333333333333/endorsements/me",
                    )
                    .header(header::AUTHORIZATION, format!("Bearer {credential}"))
                    .body(Body::empty())
                    .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status().as_u16(), status, "{credential}");
        }
        // No credential is anonymous, never an outage, and does not call Identity.
        let (got, body) = drafts(
            &router,
            &[("x-user-id", "11111111-1111-4111-8111-111111111111")],
        )
        .await;
        assert_eq!(got, StatusCode::UNAUTHORIZED, "{body}");
    }

    #[tokio::test]
    async fn a_socket_served_by_another_user_or_missing_is_unavailable() {
        let fake = fake_identity("server-uid").await;
        for router in [
            app(&fake.socket, fake.uid.wrapping_add(1)),
            app(&fake.dir.join("missing.sock"), fake.uid),
        ] {
            let (got, body) = drafts(&router, &[("authorization", "Bearer rejected")]).await;
            assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE, "{body}");
            let (got, _) = drafts(&router, &[]).await;
            assert_eq!(got, StatusCode::UNAUTHORIZED);
            let ready = router
                .clone()
                .oneshot(Request::get("/health/ready").body(Body::empty()).unwrap())
                .await
                .unwrap();
            let body = ready.into_body().collect().await.unwrap().to_bytes();
            assert!(
                String::from_utf8_lossy(&body).contains(r#""identity":"unavailable""#),
                "{}",
                String::from_utf8_lossy(&body)
            );
        }
    }

    #[tokio::test]
    async fn readiness_reports_identity_without_authority() {
        let fake = fake_identity("ready").await;
        let response = app(&fake.socket, fake.uid)
            .oneshot(Request::get("/health/ready").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["integrations"]["identity"], "no_authority");
        // Database outage: not ready, regardless of Identity.
        assert_eq!(body["checks"]["database"], "unavailable");
        assert_eq!(body["checks"]["role"], "unknown");
    }

    #[tokio::test]
    async fn follow_routes_fail_closed_with_no_store_on_auth_origin_validation_and_outage() {
        let router = super::tests::outage_router();

        // Missing Origin on unsafe PUT -> 403 no-store.
        let (got, headers, _) = call(
            &router,
            "PUT",
            "/api/v1/authors/an-may/relationship/me",
            &[],
            Some("{bad json"),
        )
        .await;
        assert_eq!(got, StatusCode::FORBIDDEN);
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");

        // Auth precedes body validation: valid Origin + malformed JSON + no session -> 401 no-store.
        let (got, headers, body) = call(
            &router,
            "PUT",
            "/api/v1/authors/an-may/relationship/me",
            &[ORIGIN],
            Some("{bad json"),
        )
        .await;
        assert_eq!(got, StatusCode::UNAUTHORIZED, "{body}");
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");

        // Auth precedes query validation on private follow routes.
        for path in [
            "/api/v1/authors/an-may/relationship/me",
            "/api/v1/me/follows/receipts/not-a-uuid",
            "/api/v1/me/follows/membership?handles=",
            "/api/v1/me/follows/membership?handles=BAD!",
            "/api/v1/me/relationships/followers?unknown=1",
            "/api/v1/me/relationships/following",
        ] {
            let (got, headers, body) = call(&router, "GET", path, &[], None).await;
            assert_eq!(got, StatusCode::UNAUTHORIZED, "{path}: {body}");
            assert_eq!(headers[header::CACHE_CONTROL], "no-store", "{path}");
        }

        // Authorization cannot be established during an outage, even for malformed public queries.
        for path in [
            "/api/v1/authors/an-may/followers?foo=1",
            "/api/v1/authors/an-may/following?cursor=a&cursor=b",
        ] {
            let (got, headers, body) = call(&router, "GET", path, &[], None).await;
            assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE, "{path}: {body}");
            assert_eq!(headers[header::CACHE_CONTROL], "no-store", "{path}");
        }

        // Valid query during DB outage returns 503 no-store, never empty list or 0 count.
        for path in [
            "/api/v1/authors/an-may/followers",
            "/api/v1/authors/an-may/following",
        ] {
            let (got, headers, body) = call(&router, "GET", path, &[], None).await;
            assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE, "{path}: {body}");
            assert_eq!(headers[header::CACHE_CONTROL], "no-store", "{path}");
        }
    }

    // ---- #744 Staff entrance ----------------------------------------------------------------

    const STAFF_ORIGIN: &str = "http://localhost:3001";
    const STAFF: (&str, &str) = ("origin", STAFF_ORIGIN);
    const STAFF_SESSION: &str = "/api/v1/staff/auth/session";

    fn staff_app(fake: &Fake, sign_in_enabled: bool) -> Router {
        let client =
            IdentityClient::with_timeout(fake.socket.clone(), fake.uid, Duration::from_millis(400));
        with_peer(
            state(&fake.socket, fake.uid).with_staff(Some(StaffEntrance::new(
                STAFF_ORIGIN,
                client,
                sign_in_enabled,
            ))),
            SocketAddr::from(PEER),
        )
    }

    fn staff_cookie(credential: &str) -> String {
        format!("__Host-vink_staff_session={credential}")
    }

    #[tokio::test]
    async fn staff_routes_exist_only_when_the_staff_origin_is_configured() {
        let fake = fake_identity("staff-closed").await;
        let closed = app(&fake.socket, fake.uid);
        for (method, path) in [
            ("GET", STAFF_SESSION),
            ("DELETE", STAFF_SESSION),
            ("POST", "/api/v1/staff/auth/login"),
            ("POST", "/api/v1/staff/auth/sign-in/complete"),
        ] {
            // No route: the API fallback answers (with the Product origin, so the Product
            // origin seam lets unsafe methods reach it).
            let (got, _, _) = call(&closed, method, path, &[ORIGIN], Some("{}")).await;
            assert_eq!(got, StatusCode::NOT_FOUND, "{method} {path}");
        }
        let open = staff_app(&fake, true);
        let (got, headers, body) = call(&open, "GET", STAFF_SESSION, &[], None).await;
        assert_eq!(got, StatusCode::OK);
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(body, r#"{"state":"anonymous"}"#);
        // Guest public reads are untouched by the Staff entrance.
        let (got, _, _) = call(&open, "GET", "/api/v1/auth/session", &[], None).await;
        assert_eq!(got, StatusCode::OK);
    }

    #[tokio::test]
    async fn every_surface_accepts_writes_only_from_its_own_origin() {
        let fake = fake_identity("staff-origin").await;
        let router = staff_app(&fake, true);
        let login = r#"{"username":"admin","password":"long enough password"}"#;
        for headers in [
            &[ORIGIN][..],
            &[][..],
            &[("origin", "https://evil.example")][..],
            &[STAFF, ORIGIN][..],
        ] {
            let (got, _, _) = call(
                &router,
                "POST",
                "/api/v1/staff/auth/login",
                headers,
                Some(login),
            )
            .await;
            assert_eq!(got, StatusCode::FORBIDDEN, "{headers:?}");
            let (got, _, _) = call(&router, "DELETE", STAFF_SESSION, headers, None).await;
            assert_eq!(got, StatusCode::FORBIDDEN, "{headers:?}");
        }
        // A read that names a foreign origin is refused too; one without Origin is not.
        let (got, _, _) = call(&router, "GET", STAFF_SESSION, &[ORIGIN], None).await;
        assert_eq!(got, StatusCode::FORBIDDEN);
        // The Product surface refuses the Staff origin.
        let (got, _, _) = call(&router, "DELETE", "/api/v1/auth/session", &[STAFF], None).await;
        assert_eq!(got, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn the_staff_gate_accepts_one_staff_cookie_and_nothing_else() {
        let fake = fake_identity("staff-carrier").await;
        let router = staff_app(&fake, true);
        let two = format!(
            "{}; {}",
            staff_cookie("staff-bound"),
            staff_cookie("staff-bound")
        );
        let mixed = staff_cookie("staff-suspended");
        for headers in [
            vec![("authorization", "Bearer staff-bound")],
            vec![
                ("authorization", "Bearer staff-bound"),
                ("cookie", mixed.as_str()),
            ],
            vec![("cookie", two.as_str())],
        ] {
            let (got, _, body) = call(&router, "GET", STAFF_SESSION, &headers, None).await;
            assert_eq!(got, StatusCode::UNPROCESSABLE_ENTITY, "{headers:?}");
            assert!(body.contains(r#""field":"session""#), "{body}");
            let mut write = headers.clone();
            write.push(STAFF);
            let (got, _, _) = call(&router, "DELETE", STAFF_SESSION, &write, None).await;
            assert_eq!(got, StatusCode::UNPROCESSABLE_ENTITY, "{headers:?}");
            let (got, _, _) = call(
                &router,
                "POST",
                "/api/v1/staff/auth/sign-in/complete",
                &write,
                Some(r#"{"code":"123456"}"#),
            )
            .await;
            assert_eq!(got, StatusCode::UNPROCESSABLE_ENTITY, "{headers:?}");
        }
        // A Product cookie is not a Staff credential, whatever it holds.
        let (got, _, body) = call(
            &router,
            "GET",
            STAFF_SESSION,
            &[("cookie", "__Host-vink_session=bound")],
            None,
        )
        .await;
        assert_eq!(
            (got, body.as_str()),
            (StatusCode::OK, r#"{"state":"anonymous"}"#)
        );
    }

    #[tokio::test]
    async fn staff_admission_follows_identity_and_app_state_now() {
        let fake = fake_identity("staff-admission").await;
        let router = staff_app(&fake, true);
        for (credential, status, body) in [
            ("rejected", StatusCode::OK, r#"{"state":"anonymous"}"#),
            (
                "vink_s1_product",
                StatusCode::OK,
                r#"{"state":"anonymous"}"#,
            ),
            (
                "staff-suspended",
                StatusCode::OK,
                r#"{"state":"ineligible"}"#,
            ),
            ("staff-unbound", StatusCode::OK, r#"{"state":"ineligible"}"#),
        ] {
            let cookie = staff_cookie(credential);
            let (got, _, text) =
                call(&router, "GET", STAFF_SESSION, &[("cookie", &cookie)], None).await;
            assert_eq!((got, text.as_str()), (status, body), "{credential}");
        }
        // Dependency failures are not refusals: Identity down, an Identity that does not echo the
        // purpose (an older build), the App directory down, or the admin-seat read down (this
        // harness has no database) all answer 503 and never `active`.
        for credential in [
            "unavailable",
            "staff-no-echo",
            "staff-product-echo",
            "staff-old-identity",
            "staff-directory-down",
            "staff-bound",
        ] {
            let cookie = staff_cookie(credential);
            let (got, _, body) =
                call(&router, "GET", STAFF_SESSION, &[("cookie", &cookie)], None).await;
            assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE, "{credential}: {body}");
            assert!(
                body.contains("dependency_unavailable"),
                "{credential}: {body}"
            );
        }
    }

    #[tokio::test]
    async fn staff_credentials_never_open_product_routes() {
        let fake = fake_identity("staff-on-product").await;
        let router = staff_app(&fake, true);
        let staff = staff_cookie("staff-bound");
        let (got, _, body) = call(
            &router,
            "GET",
            "/api/v1/auth/session",
            &[("authorization", "Bearer vink_t1_staff-credential")],
            None,
        )
        .await;
        assert_eq!(
            (got, body.as_str()),
            (StatusCode::OK, r#"{"state":"anonymous"}"#)
        );
        for headers in [
            vec![("authorization", "Bearer vink_t1_staff-credential")],
            vec![("cookie", staff.as_str())],
        ] {
            let (got, _, _) = call(
                &router,
                "GET",
                "/api/v1/auth/session/account",
                &headers,
                None,
            )
            .await;
            assert_eq!(got, StatusCode::UNAUTHORIZED, "{headers:?}");
        }
    }

    /// #1357: what an old and a new Web send, and exactly what Identity receives for it. A request
    /// that names nobody or two people never reaches Identity, so it spends no attempt.
    #[tokio::test]
    async fn password_proofs_reach_identity_with_exactly_one_identifier() {
        const ACCOUNT: &str = "018f3c2e-0000-7000-8000-00000000a001";
        /// Operation, email, username, expected account.
        type Seen = (&'static str, Option<String>, Option<String>, Option<String>);
        let seen: Arc<std::sync::Mutex<Vec<Seen>>> = Arc::default();
        let (signed_in, registered, deleted) = (seen.clone(), seen.clone(), seen.clone());

        let dir = std::env::temp_dir().join(format!("vink-app-{}-proofs", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let socket = dir.join("id.sock");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        // The client under test speaks Protobuf; every proof is refused after it is recorded.
        let identity = Router::new()
            .route(
                "/identity/v1/verify-credential",
                post(async |bytes: axum::body::Bytes| {
                    use rpc_pb::verify_credential_response::Outcome;
                    let request = rpc_pb::VerifyCredentialRequest::decode(bytes).unwrap();
                    let outcome = if request.credential.as_deref() == Some("vink_s1_mine") {
                        Outcome::Authenticated(rpc_pb::VerifyCredentialAuthenticated {
                            subject: Some(rpc_pb::Subject {
                                authority: "vink-identity".into(),
                                id: ACCOUNT.into(),
                            }),
                            authenticated_at_rfc3339: "2026-12-28T05:00:00Z".into(),
                            session: None,
                        })
                    } else {
                        Outcome::Rejected(rpc_pb::VerifyCredentialRejected { reason: None })
                    };
                    let answer = rpc_pb::VerifyCredentialResponse {
                        outcome: Some(outcome),
                    };
                    fake_reply(true, StatusCode::OK, Value::Null, answer)
                }),
            )
            .route(
                "/identity/v1/password/sign-in",
                post(async move |bytes: axum::body::Bytes| {
                    let request = rpc_pb::SignInPasswordRequest::decode(bytes).unwrap();
                    let entry = ("sign-in", request.email, request.username, None);
                    signed_in.lock().unwrap().push(entry);
                    let reason = rpc_pb::SignInPasswordRejection::InvalidCredentials as i32;
                    let answer = rpc_pb::SignInPasswordResponse {
                        outcome: Some(rpc_pb::sign_in_password_response::Outcome::Rejected(
                            rpc_pb::SignInPasswordRejected { reason },
                        )),
                    };
                    fake_reply(true, StatusCode::OK, Value::Null, answer)
                }),
            )
            .route(
                "/identity/v1/password/register",
                post(async move |bytes: axum::body::Bytes| {
                    let request = rpc_pb::RegisterPasswordRequest::decode(bytes).unwrap();
                    let entry = ("register", request.email, request.username, None);
                    registered.lock().unwrap().push(entry);
                    fake_err(true, StatusCode::UNPROCESSABLE_ENTITY, "invalid_password")
                }),
            )
            .route(
                "/identity/v1/account-deletion/confirm",
                post(async move |bytes: axum::body::Bytes| {
                    use rpc_pb::account_deletion_confirm_request::Method;
                    let request = rpc_pb::AccountDeletionConfirmRequest::decode(bytes).unwrap();
                    let Some(Method::Password(proof)) = request.method else {
                        panic!("a password proof");
                    };
                    let entry = ("delete", proof.email, proof.username, proof.expected);
                    deleted.lock().unwrap().push(entry);
                    fake_err(
                        true,
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "invalid_credentials",
                    )
                }),
            );
        tokio::spawn(async move { axum::serve(listener, identity).await });
        let uid = std::fs::metadata(&dir).unwrap().uid();
        let fake = Fake { dir, socket, uid };
        let router = with_peer(
            state(&fake.socket, fake.uid).with_sign_in_enabled(true),
            SocketAddr::from(PEER),
        );

        let longest = format!(
            "{}@{}.{}.{}.vn",
            "x".repeat(64),
            "a".repeat(62),
            "b".repeat(61),
            "c".repeat(61)
        );
        assert_eq!(longest.len(), 254);
        let too_long = format!("{longest}n");
        let some = |raw: &str| Some(raw.to_owned());
        const LOGIN: &str = "/api/v1/auth/login";
        const REGISTER: &str = "/api/v1/auth/password/register";
        const DELETE: &str = "/api/v1/auth/account-deletion/confirm";
        const MINE: &str = "__Host-vink_session=vink_s1_mine";
        const GONE: &str = "__Host-vink_session=vink_s1_revoked";
        const STAGE_3: &str = "__Host-vink_reg_session=vink_r1_x";
        let unauthorized = StatusCode::UNAUTHORIZED;
        let unprocessable = StatusCode::UNPROCESSABLE_ENTITY;
        for (path, cookie, fields, status, reached) in [
            (
                LOGIN,
                "",
                json!({"email": "  Tac.Gia@vi-du.vn "}),
                unauthorized,
                Some(("sign-in", some("Tac.Gia@vi-du.vn"), None, None)),
            ),
            (
                LOGIN,
                "",
                json!({"email": longest}),
                unauthorized,
                Some(("sign-in", some(&longest), None, None)),
            ),
            (
                LOGIN,
                "",
                json!({"username": " tac_gia "}),
                unauthorized,
                Some(("sign-in", None, some("tac_gia"), None)),
            ),
            (LOGIN, "", json!({"email": too_long}), unauthorized, None),
            (LOGIN, "", json!({"email": ""}), unauthorized, None),
            (LOGIN, "", json!({}), unprocessable, None),
            (
                LOGIN,
                "",
                json!({"email": "a@vi-du.vn", "username": "tac_gia"}),
                unprocessable,
                None,
            ),
            (
                REGISTER,
                STAGE_3,
                json!({}),
                unprocessable,
                Some(("register", None, None, None)),
            ),
            (
                REGISTER,
                STAGE_3,
                json!({"username": "tac_gia"}),
                unprocessable,
                Some(("register", None, some("tac_gia"), None)),
            ),
            // A signed-in browser names nobody; an identifier it still sends goes to Identity,
            // which checks it against the session's account.
            (
                DELETE,
                MINE,
                json!({}),
                unauthorized,
                Some(("delete", None, None, some(ACCOUNT))),
            ),
            (
                DELETE,
                MINE,
                json!({"username": "tac_gia"}),
                unauthorized,
                Some(("delete", None, some("tac_gia"), some(ACCOUNT))),
            ),
            (
                DELETE,
                MINE,
                json!({"email": "a@vi-du.vn", "username": "tac_gia"}),
                unprocessable,
                None,
            ),
            // A guest, or a browser whose session has ended, names one account.
            (
                DELETE,
                "",
                json!({"email": "a@vi-du.vn"}),
                unauthorized,
                Some(("delete", some("a@vi-du.vn"), None, None)),
            ),
            (DELETE, "", json!({}), unprocessable, None),
            (DELETE, GONE, json!({}), unprocessable, None),
            (DELETE, "", json!({"email": too_long}), unauthorized, None),
        ] {
            let mut body = fields;
            body["password"] = "correct-horse-battery-staple".into();
            if path == DELETE {
                body["method"] = "password".into();
                body["operation_id"] = "018f3c2e-0000-7000-8000-00000000d001".into();
            }
            let body = body.to_string();
            let headers = [ORIGIN, ("cookie", cookie)];
            let (got, _, answer) = call(&router, "POST", path, &headers, Some(&body)).await;
            assert_eq!(got, status, "{path} {body}: {answer}");
            let error = &serde_json::from_str::<Value>(&answer).unwrap()["error"];
            if got == unauthorized {
                assert_eq!(error["code"], "invalid_credentials", "{path} {body}");
                assert_eq!(error["message"], "invalid email or password");
            } else if path != REGISTER {
                assert_eq!(error["code"], "validation_failed", "{path} {body}");
                assert_eq!(error["field"], "email", "{path} {body}");
            }
            let recorded = std::mem::take(&mut *seen.lock().unwrap());
            assert_eq!(recorded, Vec::from_iter(reached), "{path} {cookie} {body}");
        }
    }

    #[tokio::test]
    async fn staff_sign_in_needs_both_factors_and_revokes_what_it_does_not_deliver() {
        let fake = fake_identity("staff-sign-in").await;
        let router = staff_app(&fake, true);
        let login = "/api/v1/staff/auth/login";
        let complete = "/api/v1/staff/auth/sign-in/complete";
        let code = Some(r#"{"code":"123456"}"#);
        let password = |username: &str| {
            format!(r#"{{"username":"{username}","password":"long enough password"}}"#)
        };
        // #747 Q14: the password is the first factor only. The answer is the code's expiry and
        // the challenge cookie, never a session.
        let (got, headers, body) =
            call(&router, "POST", login, &[STAFF], Some(&password("admin"))).await;
        assert_eq!(got, StatusCode::ACCEPTED, "{body}");
        assert!(body.contains("expires_at"), "{body}");
        let cookies = set_cookies(&headers);
        assert_eq!(cookies.len(), 1, "{cookies:?}");
        assert_eq!(
            cookies[0].split("; Max-Age").next().unwrap(),
            "__Host-vink_staff_sign_in=vink_c1.second-factor-for-admin; Path=/; Secure; \
             HttpOnly; SameSite=Strict"
        );
        for (username, status) in [
            ("wrong", StatusCode::UNAUTHORIZED),
            ("disabled", StatusCode::FORBIDDEN),
            ("limited", StatusCode::TOO_MANY_REQUESTS),
        ] {
            let (got, headers, _) =
                call(&router, "POST", login, &[STAFF], Some(&password(username))).await;
            assert_eq!(got, status, "{username}");
            assert!(set_cookies(&headers).is_empty(), "{username}");
        }
        // A named email and a legacy username both start exactly one challenge.
        let by_email = r#"{"email":"admin@vi-du.vn","password":"long enough password"}"#;
        let (got, _, _) = call(&router, "POST", login, &[STAFF], Some(by_email)).await;
        assert_eq!(got, StatusCode::ACCEPTED);
        for body in [
            r#"{"password":"long enough password"}"#,
            r#"{"password":"long enough password","username":"admin","email":"admin@vi-du.vn"}"#,
        ] {
            let (status, headers, _) = call(&router, "POST", login, &[STAFF], Some(body)).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert!(set_cookies(&headers).is_empty());
        }
        // An Identity that predates Staff MFA issues a session for the password alone: the App
        // revokes it, delivers nothing and answers a dependency error.
        let (got, headers, _) = call(
            &router,
            "POST",
            login,
            &[STAFF],
            Some(&password("old-identity")),
        )
        .await;
        assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE);
        assert!(set_cookies(&headers).is_empty());
        // The email-only Staff sign-in is gone: one factor never starts a Staff session.
        let (got, _, _) = call(
            &router,
            "POST",
            "/api/v1/staff/auth/sign-in/challenges",
            &[STAFF],
            Some(r#"{"email":"admin@vi-du.vn"}"#),
        )
        .await;
        assert_eq!(got, StatusCode::NOT_FOUND);
        // No challenge on this host: closed, without calling Identity.
        let (got, _, _) = call(&router, "POST", complete, &[STAFF], code).await;
        assert_eq!(got, StatusCode::CONFLICT);
        let challenge = |subject: &str| format!("__Host-vink_staff_sign_in={subject}");
        // A suspended principal proves both factors but never receives the session.
        let (got, headers, body) = call(
            &router,
            "POST",
            complete,
            &[STAFF, ("cookie", &challenge("suspended-subject"))],
            code,
        )
        .await;
        assert_eq!(got, StatusCode::FORBIDDEN, "{body}");
        assert!(body.contains("staff_ineligible"));
        assert!(
            set_cookies(&headers)
                .iter()
                .all(|c| c.starts_with("__Host-vink_staff_sign_in=;"))
        );
        // Older Identity at the second step (no purpose echo, or no factors): fail closed and
        // revoke what it issued.
        for subject in ["no-echo", "no-factors"] {
            let (got, headers, _) = call(
                &router,
                "POST",
                complete,
                &[STAFF, ("cookie", &challenge(subject))],
                code,
            )
            .await;
            assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE, "{subject}");
            assert!(
                !set_cookies(&headers)
                    .iter()
                    .any(|c| c.starts_with("__Host-vink_staff_session=vink")),
                "{subject}"
            );
        }
        let revoked = STAFF_REVOKED.lock().unwrap().clone();
        for credential in [
            "vink_t1_for-old-identity",
            "vink_t1_for-suspended-subject",
            "vink_t1_for-no-echo",
            "vink_t1_for-no-factors",
        ] {
            assert!(revoked.iter().any(|c| c == credential), "{credential}");
        }
        // Production default: new Staff sessions closed at both steps, logout still works.
        let closed = staff_app(&fake, false);
        let (got, _, _) = call(&closed, "POST", login, &[STAFF], Some(&password("admin"))).await;
        assert_eq!(got, StatusCode::NOT_IMPLEMENTED);
        let (got, _, _) = call(&closed, "POST", complete, &[STAFF], code).await;
        assert_eq!(got, StatusCode::NOT_IMPLEMENTED);
        let staff = staff_cookie("vink_t1_logout-me");
        let (got, _, _) = call(
            &closed,
            "DELETE",
            STAFF_SESSION,
            &[STAFF, ("cookie", &staff)],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn staff_logout_ends_only_the_staff_session() {
        let fake = fake_identity("staff-logout").await;
        let router = staff_app(&fake, true);
        let both = format!(
            "{}; __Host-vink_session=vink_s1_keep-me",
            staff_cookie("vink_t1_bye")
        );
        let (got, headers, _) = call(
            &router,
            "DELETE",
            STAFF_SESSION,
            &[STAFF, ("cookie", &both)],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::NO_CONTENT);
        assert_eq!(
            set_cookies(&headers),
            ["__Host-vink_staff_session=; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=0"]
        );
        assert!(
            STAFF_REVOKED
                .lock()
                .unwrap()
                .iter()
                .any(|c| c == "vink_t1_bye")
        );
        assert!(
            !REVOKED
                .lock()
                .unwrap()
                .iter()
                .any(|c| c == "vink_s1_keep-me")
        );
        // Identity down: the Staff cookie stays so logout can be retried.
        let staff = staff_cookie("unavailable");
        let (got, headers, _) = call(
            &router,
            "DELETE",
            STAFF_SESSION,
            &[STAFF, ("cookie", &staff)],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE);
        assert!(set_cookies(&headers).is_empty());
        // Product logout leaves the Staff cookie alone.
        let (got, headers, _) = call(
            &router,
            "DELETE",
            "/api/v1/auth/session",
            &[
                ORIGIN,
                ("cookie", "__Host-vink_session=vink_s1_product-bye"),
            ],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::NO_CONTENT);
        assert!(
            set_cookies(&headers)
                .iter()
                .all(|c| !c.contains("vink_staff"))
        );
    }

    #[tokio::test]
    async fn google_sign_in_routes_enforce_gate_callback_cookies_cancellation_and_staff_isolation()
    {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        #[derive(Default)]
        struct GoogleFake {
            cap_hits: AtomicUsize,
            cap_google_on: AtomicBool,
            cap_delay_ms: std::sync::atomic::AtomicU64,
            start_spoof: AtomicBool,
            start_hits: AtomicUsize,
            complete_hits: AtomicUsize,
            link_hits: AtomicUsize,
            cancelled: std::sync::Mutex<Vec<String>>,
            revoked: std::sync::Mutex<Vec<String>>,
        }

        let fake_state = Arc::new(GoogleFake::default());
        let dir = std::env::temp_dir().join(format!("vg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let socket = dir.join("id.sock");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let uid = std::fs::metadata(&dir).unwrap().uid();

        let fs = fake_state.clone();
        let fs_caps = fs.clone();
        let fs_start = fs.clone();
        let fs_complete = fs.clone();
        let fs_link = fs.clone();
        let fs_cancel = fs.clone();
        let fs_revoke = fs.clone();
        let fs_revoke_registration = fs.clone();
        let fake_router = Router::new()
            .route(
                "/identity/v1/capabilities",
                get(move |headers: HeaderMap| {
                    let fs = fs_caps.clone();
                    async move {
                        fs.cap_hits.fetch_add(1, Ordering::SeqCst);
                        let delay = fs.cap_delay_ms.load(Ordering::SeqCst);
                        if delay > 0 {
                            tokio::time::sleep(Duration::from_millis(delay)).await;
                        }
                        let on = fs.cap_google_on.load(Ordering::SeqCst);
                        let pb_out = fake_wants_pb(&headers);
                        let avail = if on {
                            rpc_pb::Availability::Available as i32
                        } else {
                            rpc_pb::Availability::NotConfigured as i32
                        };
                        fake_reply(
                            pb_out,
                            StatusCode::OK,
                            json!({
                                "contract": "vink.identity.v1",
                                "authority": "available",
                                "operations": {
                                    "verify_credential": "available",
                                    "sign_in": "available",
                                    "revoke_session": "available",
                                    "email_change": "available",
                                    "register_password": "available",
                                    "sign_in_password": "available",
                                    "google": if on { "available" } else { "not_configured" }
                                }
                            }),
                            rpc_pb::CapabilitiesResponse {
                                contract: "vink.identity.v1".into(),
                                authority: rpc_pb::Availability::Available as i32,
                                operations: Some(rpc_pb::Operations {
                                    verify_credential: rpc_pb::Availability::Available as i32,
                                    sign_in: rpc_pb::Availability::Available as i32,
                                    revoke_session: rpc_pb::Availability::Available as i32,
                                    email_change: rpc_pb::Availability::Available as i32,
                                    register_password: rpc_pb::Availability::Available as i32,
                                    sign_in_password: rpc_pb::Availability::Available as i32,
                                    google: avail,
                                }),
                            },
                        )
                    }
                }),
            )
            .route(
                "/identity/v1/google/start",
                post(move |headers: HeaderMap| {
                    let fs = fs_start.clone();
                    async move {
                        fs.start_hits.fetch_add(1, Ordering::SeqCst);
                        let url = if fs.start_spoof.load(Ordering::SeqCst) {
                            "https://evil.example/o/oauth2/v2/auth?state=s"
                        } else {
                            "https://accounts.google.com/o/oauth2/v2/auth?client_id=c&state=s"
                        };
                        let pb_out = fake_wants_pb(&headers);
                        fake_reply(
                            pb_out,
                            StatusCode::OK,
                            json!({
                                "authorize_url": url,
                                "handle": "vink_g1.handle-new",
                                "expires_at": "2099-01-01T00:05:00Z"
                            }),
                            rpc_pb::GoogleStartResponse {
                                authorize_url: url.into(),
                                handle: "vink_g1.handle-new".into(),
                                expires_at_rfc3339: "2099-01-01T00:05:00Z".into(),
                            },
                        )
                    }
                }),
            )
            .route(
                "/identity/v1/google/complete",
                post(move |headers: HeaderMap, bytes: axum::body::Bytes| {
                    let fs = fs_complete.clone();
                    async move {
                        fs.complete_hits.fetch_add(1, Ordering::SeqCst);
                        let pb_out = fake_wants_pb(&headers);
                        let (state, error) = if fake_is_pb(&headers) {
                            let req = rpc_pb::GoogleCompleteRequest::decode(bytes).unwrap();
                            let err = match req.result {
                                Some(rpc_pb::google_complete_request::Result::Error(e)) => Some(e),
                                _ => None,
                            };
                            (req.state.unwrap_or_default(), err)
                        } else {
                            let v: Value = serde_json::from_slice(&bytes).unwrap();
                            (
                                v["state"].as_str().unwrap_or_default().to_owned(),
                                v["error"].as_str().map(str::to_owned),
                            )
                        };
                        let rej = |label: &str, pb: rpc_pb::GoogleSignInRejection| {
                            fake_reply(
                                pb_out,
                                StatusCode::OK,
                                json!({ "outcome": "rejected", "reason": label }),
                                rpc_pb::GoogleCompleteResponse {
                                    outcome: Some(
                                        rpc_pb::google_complete_response::Outcome::Rejected(
                                            rpc_pb::GoogleCompleteRejected { reason: pb as i32 },
                                        ),
                                    ),
                                },
                            )
                        };
                        let auth = |subject: &str| {
                            let cred = format!("vink_s1_google-{subject}");
                            fake_reply(
                                pb_out,
                                StatusCode::OK,
                                json!({
                                    "outcome": "authenticated",
                                    "subject": { "authority": "vink-identity", "id": subject },
                                    "authenticated_at": "2026-12-23T05:00:00Z",
                                    "session": {
                                        "id": "sg",
                                        "credential": cred,
                                        "expires_at": "2099-01-01T00:00:00Z",
                                        "purpose": "product"
                                    }
                                }),
                                rpc_pb::GoogleCompleteResponse {
                                    outcome: Some(
                                        rpc_pb::google_complete_response::Outcome::Authenticated(
                                            rpc_pb::GoogleCompleteAuthenticated {
                                                subject: Some(rpc_pb::Subject {
                                                    authority: "vink-identity".into(),
                                                    id: subject.into(),
                                                }),
                                                authenticated_at_rfc3339: "2026-12-23T05:00:00Z"
                                                    .into(),
                                                session: Some(rpc_pb::IssuedSession {
                                                    id: "sg".into(),
                                                    credential: cred,
                                                    expires_at_rfc3339: "2099-01-01T00:00:00Z"
                                                        .into(),
                                                    purpose: rpc_pb::SessionPurpose::Product as i32,
                                                }),
                                            },
                                        ),
                                    ),
                                },
                            )
                        };
                        if let Some(err) = error.as_deref() {
                            return if err == "access_denied" {
                                rej("cancelled", rpc_pb::GoogleSignInRejection::Cancelled)
                            } else {
                                rej(
                                    "provider_unavailable",
                                    rpc_pb::GoogleSignInRejection::ProviderUnavailable,
                                )
                            };
                        }
                        match state.as_str() {
                            "ok" => auth("bound-subject"),
                            "suspended" => auth("suspended-subject"),
                            "dir-down" => auth("directory-down"),
                            "confirm" => fake_reply(
                                pb_out,
                                StatusCode::OK,
                                json!({
                                    "outcome": "confirm_required",
                                    "challenge": "vink_c1.google-confirm",
                                    "expires_at": "2099-01-01T00:05:00Z"
                                }),
                                rpc_pb::GoogleCompleteResponse {
                                    outcome: Some(
                                        rpc_pb::google_complete_response::Outcome::ConfirmRequired(
                                            rpc_pb::GoogleCompleteConfirmRequired {
                                                challenge: "vink_c1.google-confirm".into(),
                                                expires_at_rfc3339: "2099-01-01T00:05:00Z".into(),
                                            },
                                        ),
                                    ),
                                },
                            ),
                            "unverified" => rej(
                                "email_unverified",
                                rpc_pb::GoogleSignInRejection::EmailUnverified,
                            ),
                            "disabled" => rej(
                                "account_disabled",
                                rpc_pb::GoogleSignInRejection::AccountDisabled,
                            ),
                            "http-503" => fake_err(
                                pb_out,
                                StatusCode::SERVICE_UNAVAILABLE,
                                "dependency_unavailable",
                            ),
                            "limited" => fake_err(
                                pb_out,
                                StatusCode::TOO_MANY_REQUESTS,
                                "rate_limited",
                            ),
                            _ => rej("closed", rpc_pb::GoogleSignInRejection::Closed),
                        }
                    }
                }),
            )
            .route(
                "/identity/v1/google/link/complete",
                post(move |headers: HeaderMap, bytes: axum::body::Bytes| {
                    let fs = fs_link.clone();
                    async move {
                        fs.link_hits.fetch_add(1, Ordering::SeqCst);
                        let pb_out = fake_wants_pb(&headers);
                        let code = if fake_is_pb(&headers) {
                            rpc_pb::GoogleLinkCompleteRequest::decode(bytes)
                                .unwrap()
                                .code
                                .unwrap_or_default()
                        } else {
                            let v: Value = serde_json::from_slice(&bytes).unwrap();
                            v["code"].as_str().unwrap_or_default().to_owned()
                        };
                        let rej = |label: &str, pb: rpc_pb::GoogleLinkRejection| {
                            fake_reply(
                                pb_out,
                                StatusCode::OK,
                                json!({ "outcome": "rejected", "reason": label }),
                                rpc_pb::GoogleLinkCompleteResponse {
                                    outcome: Some(
                                        rpc_pb::google_link_complete_response::Outcome::Rejected(
                                            rpc_pb::GoogleLinkRejected { reason: pb as i32 },
                                        ),
                                    ),
                                },
                            )
                        };
                        match code.as_str() {
                            "000000" => rej("invalid_code", rpc_pb::GoogleLinkRejection::InvalidCode),
                            "111111" => {
                                rej("challenge_closed", rpc_pb::GoogleLinkRejection::ChallengeClosed)
                            }
                            "222222" => {
                                rej("already_linked", rpc_pb::GoogleLinkRejection::AlreadyLinked)
                            }
                            "333333" => {
                                rej("account_disabled", rpc_pb::GoogleLinkRejection::AccountDisabled)
                            }
                            other => {
                                let subject = match other {
                                    "444444" => "directory-down",
                                    "555555" => "suspended-subject",
                                    _ => "bound-subject",
                                };
                                fake_reply(
                                pb_out,
                                StatusCode::OK,
                                json!({
                                    "outcome": "authenticated",
                                    "subject": { "authority": "vink-identity", "id": subject },
                                    "authenticated_at": "2026-12-23T05:00:00Z",
                                    "session": {
                                        "id": "sl",
                                        "credential": "vink_s1_google-linked",
                                        "expires_at": "2099-01-01T00:00:00Z",
                                        "purpose": "product"
                                    }
                                }),
                                rpc_pb::GoogleLinkCompleteResponse {
                                    outcome: Some(
                                        rpc_pb::google_link_complete_response::Outcome::Authenticated(
                                            rpc_pb::GoogleCompleteAuthenticated {
                                                subject: Some(rpc_pb::Subject {
                                                    authority: "vink-identity".into(),
                                                    id: subject.into(),
                                                }),
                                                authenticated_at_rfc3339: "2026-12-23T05:00:00Z"
                                                    .into(),
                                                session: Some(rpc_pb::IssuedSession {
                                                    id: "sl".into(),
                                                    credential: "vink_s1_google-linked".into(),
                                                    expires_at_rfc3339: "2099-01-01T00:00:00Z"
                                                        .into(),
                                                    purpose: rpc_pb::SessionPurpose::Product as i32,
                                                }),
                                            },
                                        ),
                                    ),
                                },
                            )
                            }
                        }
                    }
                }),
            )
            .route(
                "/identity/v1/google/cancel",
                post(move |headers: HeaderMap, bytes: axum::body::Bytes| {
                    let fs = fs_cancel.clone();
                    async move {
                        let pb_out = fake_wants_pb(&headers);
                        let handle = if fake_is_pb(&headers) {
                            rpc_pb::GoogleCancelRequest::decode(bytes)
                                .unwrap()
                                .handle
                                .unwrap_or_default()
                        } else {
                            let v: Value = serde_json::from_slice(&bytes).unwrap();
                            v["handle"].as_str().unwrap_or_default().to_owned()
                        };
                        if handle == "vink_g1.cancel-fails" {
                            return fake_err(
                                pb_out,
                                StatusCode::SERVICE_UNAVAILABLE,
                                "dependency_unavailable",
                            );
                        }
                        fs.cancelled.lock().unwrap().push(handle);
                        fake_reply(
                            pb_out,
                            StatusCode::OK,
                            json!({ "cancelled": true }),
                            rpc_pb::GoogleCancelResponse { cancelled: true },
                        )
                    }
                }),
            )
            .route("/identity/v1/verify-credential", post(fake_verify))
            .route("/identity/v1/password/sign-in", post(fake_password))
            .route(
                "/identity/v1/sign-in/complete",
                post(async |headers: HeaderMap, bytes: axum::body::Bytes| {
                    // The client under test always speaks Protobuf.
                    let request = rpc_pb::SignInCompleteRequest::decode(bytes.clone()).unwrap();
                    if request.challenge.as_deref() != Some("new-mailbox") {
                        return fake_complete(headers, bytes).await;
                    }
                    fake_reply(
                        true,
                        StatusCode::OK,
                        Value::Null,
                        rpc_pb::SignInResponse {
                            outcome: Some(
                                rpc_pb::sign_in_response::Outcome::RegistrationRequired(
                                    rpc_pb::SignInRegistrationRequired {
                                        registration_token: "vink_r1_new-mailbox".into(),
                                        email: "moi@vi-du.vn".into(),
                                        expires_at_rfc3339: "2099-01-01T00:00:00Z".into(),
                                    },
                                ),
                            ),
                        },
                    )
                }),
            )
            .route(
                "/identity/v1/password/register",
                post(async || {
                    fake_reply(
                        true,
                        StatusCode::OK,
                        Value::Null,
                        rpc_pb::RegisterPasswordResponse {
                            outcome: Some(
                                rpc_pb::register_password_response::Outcome::Authenticated(
                                    rpc_pb::RegisterPasswordAuthenticated {
                                        subject: Some(rpc_pb::Subject {
                                            authority: "vink-identity".into(),
                                            id: "registered".into(),
                                        }),
                                        authenticated_at_rfc3339: "2026-12-23T05:00:00Z".into(),
                                        session: Some(rpc_pb::IssuedSession {
                                            id: "sr".into(),
                                            credential: "vink_s1_registered".into(),
                                            expires_at_rfc3339: "2099-01-01T00:00:00Z".into(),
                                            purpose: rpc_pb::SessionPurpose::Product as i32,
                                        }),
                                    },
                                ),
                            ),
                        },
                    )
                }),
            )
            .route(
                "/identity/v1/password/register/revoke",
                post(async move |bytes: axum::body::Bytes| {
                    let request = rpc_pb::RevokeRegistrationRequest::decode(bytes).unwrap();
                    let token = request.registration_token.unwrap_or_default();
                    fs_revoke_registration.revoked.lock().unwrap().push(token);
                    fake_reply(
                        true,
                        StatusCode::OK,
                        Value::Null,
                        rpc_pb::RevokeRegistrationResponse { revoked: true },
                    )
                }),
            )
            .route(
                "/identity/v1/sessions/revoke",
                post(move |headers: HeaderMap, bytes: axum::body::Bytes| {
                    let fs = fs_revoke.clone();
                    async move {
                        let pb_out = fake_wants_pb(&headers);
                        let cred = if fake_is_pb(&headers) {
                            rpc_pb::RevokeSessionRequest::decode(bytes)
                                .unwrap_or_default()
                                .credential
                                .unwrap_or_default()
                        } else {
                            serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null)
                                ["credential"]
                                .as_str()
                                .unwrap_or_default()
                                .to_owned()
                        };
                        fs.revoked.lock().unwrap().push(cred);
                        fake_reply(
                            pb_out,
                            StatusCode::OK,
                            json!({ "revoked": true }),
                            rpc_pb::RevokeSessionResponse { revoked: true },
                        )
                    }
                }),
            );
        let server = tokio::spawn(async move { axum::serve(listener, fake_router).await });

        let make_app = |google_enabled: bool, sign_in_enabled: bool| {
            let client =
                IdentityClient::with_timeout(socket.clone(), uid, Duration::from_millis(400));
            let st = state(&socket, uid)
                .with_google_enabled(google_enabled)
                .with_sign_in_enabled(sign_in_enabled)
                .with_staff(Some(StaffEntrance::new(
                    "https://staff.example",
                    client,
                    true,
                )));
            with_peer(st, SocketAddr::from(PEER))
        };

        // 1. Default gate off: zero capability RPCs, routes return 501 / redirect unavailable,
        //    DELETE /auth/google still cancels pending handle even without session cookie.
        let closed_app = make_app(false, true);
        let (got, _, body) = call(&closed_app, "GET", "/api/v1/auth/session", &[], None).await;
        assert_eq!(got, StatusCode::OK);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({ "state": "anonymous" })
        );
        assert_eq!(fake_state.cap_hits.load(Ordering::SeqCst), 0);

        let (got, headers, _) = call(
            &closed_app,
            "POST",
            "/api/v1/auth/google/start",
            &[ORIGIN],
            Some("{}"),
        )
        .await;
        assert_eq!(got, StatusCode::NOT_IMPLEMENTED);
        assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");

        let (got, headers, _) = call(
            &closed_app,
            "GET",
            "/api/v1/auth/google/callback?state=ok&code=c",
            &[("accept", "text/html")],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::SEE_OTHER);
        assert_eq!(headers[header::LOCATION], "/me?google=unavailable");
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");

        let (got, headers, _) = call(
            &closed_app,
            "DELETE",
            "/api/v1/auth/google",
            &[ORIGIN, ("cookie", "__Host-vink_google=vink_g1.off-cancel")],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::NO_CONTENT);
        assert!(
            set_cookies(&headers)
                .iter()
                .any(|c| c.starts_with("__Host-vink_google=; "))
        );
        assert_eq!(
            fake_state.cancelled.lock().unwrap().as_slice(),
            ["vink_g1.off-cancel"]
        );

        // Unconfirmed cancel keeps cookie.
        let (got, headers, _) = call(
            &closed_app,
            "DELETE",
            "/api/v1/auth/google",
            &[
                ORIGIN,
                ("cookie", "__Host-vink_google=vink_g1.cancel-fails"),
            ],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE);
        assert!(set_cookies(&headers).is_empty());

        // 2. Enabled app: capability advertised only when Identity says available.
        let open_app = make_app(true, true);
        let (got, _, body) = call(&open_app, "GET", "/api/v1/auth/session", &[], None).await;
        assert_eq!(got, StatusCode::OK);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({ "state": "anonymous" })
        );

        fake_state.cap_google_on.store(true, Ordering::SeqCst);
        let cap_app = make_app(true, true);
        let (got, _, body) = call(&cap_app, "GET", "/api/v1/auth/session", &[], None).await;
        assert_eq!(got, StatusCode::OK);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({ "state": "anonymous", "google_available": true })
        );
        // Second call uses cache (no extra RPC).
        let hits = fake_state.cap_hits.load(Ordering::SeqCst);
        let _ = call(&cap_app, "GET", "/api/v1/auth/session", &[], None).await;
        assert_eq!(fake_state.cap_hits.load(Ordering::SeqCst), hits);

        // A hung Identity hides the button within the call's own deadline and is not asked again by
        // the next guest; the answer that arrives later changes nothing.
        fake_state.cap_delay_ms.store(900, Ordering::SeqCst);
        let slow_app = make_app(true, true);
        let hits = fake_state.cap_hits.load(Ordering::SeqCst);
        let asked = std::time::Instant::now();
        for wait_ms in [0, 600] {
            tokio::time::sleep(Duration::from_millis(wait_ms)).await;
            let (got, _, body) = call(&slow_app, "GET", "/api/v1/auth/session", &[], None).await;
            assert_eq!(got, StatusCode::OK);
            assert_eq!(
                serde_json::from_str::<Value>(&body).unwrap(),
                json!({ "state": "anonymous" })
            );
        }
        assert!(asked.elapsed() < Duration::from_secs(3));
        assert_eq!(fake_state.cap_hits.load(Ordering::SeqCst), hits + 1);
        fake_state.cap_delay_ms.store(0, Ordering::SeqCst);

        // 3. Start: Origin guard, guest guard, cancels prior pending handle, validates next & URL.
        let foreign = ("origin", "https://staff.example");
        for origins in [&[foreign][..], &[ORIGIN, foreign], &[ORIGIN, ORIGIN]] {
            let (got, headers, _) = call(
                &cap_app,
                "POST",
                "/api/v1/auth/google/start",
                origins,
                Some("{}"),
            )
            .await;
            assert_eq!(got, StatusCode::FORBIDDEN);
            assert_eq!(headers[header::CACHE_CONTROL], "no-store");
            assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
            assert!(!headers.contains_key(header::SET_COOKIE));
        }
        let (got, _, _) = call(
            &cap_app,
            "POST",
            "/api/v1/auth/google/start",
            &[ORIGIN, ("cookie", "__Host-vink_session=bound")],
            Some("{}"),
        )
        .await;
        assert_eq!(got, StatusCode::CONFLICT);
        let (got, _, _) = call(
            &cap_app,
            "POST",
            "/api/v1/staff/auth/google/start",
            &[("origin", "https://staff.example")],
            Some("{}"),
        )
        .await;
        assert_eq!(got, StatusCode::NOT_FOUND);

        fake_state.cancelled.lock().unwrap().clear();
        let (got, headers, body) = call(
            &cap_app,
            "POST",
            "/api/v1/auth/google/start",
            &[ORIGIN, ("cookie", "__Host-vink_google=vink_g1.prev")],
            Some(r#"{"next":"/desk?tab=drafts"}"#),
        )
        .await;
        assert_eq!(got, StatusCode::OK, "{body}");
        assert_eq!(
            fake_state.cancelled.lock().unwrap().as_slice(),
            ["vink_g1.prev"]
        );
        let sc = set_cookies(&headers);
        let gcookie = sc
            .iter()
            .find(|c| c.starts_with("__Host-vink_google="))
            .unwrap();
        assert!(
            gcookie.contains("SameSite=Lax")
                && gcookie.contains("HttpOnly")
                && gcookie.contains("Secure")
        );
        let gpair = gcookie.split(';').next().unwrap().to_owned();

        // Spoofed authorize endpoint from Identity is refused.
        fake_state.start_spoof.store(true, Ordering::SeqCst);
        let (got, _, _) = call(
            &cap_app,
            "POST",
            "/api/v1/auth/google/start",
            &[ORIGIN],
            Some("{}"),
        )
        .await;
        assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE);
        fake_state.start_spoof.store(false, Ordering::SeqCst);

        // 4. Callback: HEAD rejected with zero side effects; malformed/mismatch keep cookie.
        let before = fake_state.complete_hits.load(Ordering::SeqCst);
        let (got, headers, _) = call(
            &cap_app,
            "HEAD",
            "/api/v1/auth/google/callback?state=ok&code=c",
            &[("cookie", &gpair), ("accept", "text/html")],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(headers[header::ALLOW], "GET");
        assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
        assert_eq!(fake_state.complete_hits.load(Ordering::SeqCst), before);

        for bad_q in [
            "state=ok&code=c&error=access_denied",
            "state=ok&state=other&code=c",
            "code=c",
            "state=ok&code=",
        ] {
            let (got, headers, _) = call(
                &cap_app,
                "GET",
                &format!("/api/v1/auth/google/callback?{bad_q}"),
                &[("cookie", &gpair), ("accept", "text/html")],
                None,
            )
            .await;
            assert_eq!(got, StatusCode::SEE_OTHER, "{bad_q}");
            assert_eq!(headers[header::LOCATION], "/me?google=closed", "{bad_q}");
            assert!(
                set_cookies(&headers).is_empty(),
                "must keep cookie on {bad_q}"
            );
        }
        assert_eq!(fake_state.complete_hits.load(Ordering::SeqCst), before);

        let (got, headers, _) = call(
            &cap_app,
            "GET",
            "/api/v1/auth/google/callback?state=wrong&code=c",
            &[("cookie", &gpair), ("accept", "text/html")],
            None,
        )
        .await;
        assert_eq!(headers[header::LOCATION], "/me?google=closed");
        assert_eq!(got, StatusCode::SEE_OTHER);
        assert!(
            set_cookies(&headers).is_empty(),
            "stale callback must not clear newer cookie"
        );

        // Error mappings: access_denied -> cancelled, server_error & 503 -> unavailable.
        for (q, expected_loc, clears) in [
            (
                "state=s&error=access_denied",
                "/me?google=cancelled&next=%2Fdesk%3Ftab%3Ddrafts",
                true,
            ),
            (
                "state=s&error=server_error",
                "/me?google=unavailable&next=%2Fdesk%3Ftab%3Ddrafts",
                true,
            ),
            (
                "state=unverified&code=c",
                "/me?google=unverified&next=%2Fdesk%3Ftab%3Ddrafts",
                true,
            ),
            (
                "state=disabled&code=c",
                "/me?google=disabled&next=%2Fdesk%3Ftab%3Ddrafts",
                true,
            ),
            (
                "state=http-503&code=c",
                "/me?google=unavailable&next=%2Fdesk%3Ftab%3Ddrafts",
                false,
            ),
            (
                "state=limited&code=c",
                "/me?google=limited&next=%2Fdesk%3Ftab%3Ddrafts",
                false,
            ),
        ] {
            let (got, headers, _) = call(
                &cap_app,
                "GET",
                &format!("/api/v1/auth/google/callback?{q}"),
                &[("cookie", &gpair), ("accept", "text/html")],
                None,
            )
            .await;
            assert_eq!(got, StatusCode::SEE_OTHER, "{q}");
            assert_eq!(headers[header::LOCATION], expected_loc, "{q}");
            assert_eq!(!set_cookies(&headers).is_empty(), clears, "{q}");
        }

        // Suspended and directory outage revoke fresh session and set no session cookie.
        fake_state.revoked.lock().unwrap().clear();
        for (st, loc) in [("suspended", "suspended"), ("dir-down", "unavailable")] {
            let (got, headers, _) = call(
                &cap_app,
                "GET",
                &format!("/api/v1/auth/google/callback?state={st}&code=c"),
                &[("cookie", &gpair), ("accept", "text/html")],
                None,
            )
            .await;
            assert_eq!(got, StatusCode::SEE_OTHER);
            assert_eq!(
                headers[header::LOCATION],
                format!("/me?google={loc}&next=%2Fdesk%3Ftab%3Ddrafts")
            );
            assert!(
                !set_cookies(&headers)
                    .iter()
                    .any(|c| c.starts_with("__Host-vink_session=vink_"))
            );
        }
        assert_eq!(
            fake_state.revoked.lock().unwrap().as_slice(),
            [
                "vink_s1_google-suspended-subject",
                "vink_s1_google-directory-down"
            ]
        );

        // Already signed in on another tab: closes Google attempt without touching session cookie.
        fake_state.cancelled.lock().unwrap().clear();
        let (got, headers, _) = call(
            &cap_app,
            "GET",
            "/api/v1/auth/google/callback?state=ok&code=c",
            &[("cookie", &format!("{gpair}; __Host-vink_session=bound"))],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::SEE_OTHER);
        assert_eq!(headers[header::LOCATION], "/me?google=closed");
        assert!(
            fake_state
                .cancelled
                .lock()
                .unwrap()
                .contains(&"vink_g1.handle-new".into())
        );
        assert!(
            !set_cookies(&headers)
                .iter()
                .any(|c| c.starts_with("__Host-vink_session"))
        );

        // Ok callback delivers session cookie and clears temporary Google cookies.
        let (got, headers, _) = call(
            &cap_app,
            "GET",
            "/api/v1/auth/google/callback?state=ok&code=c",
            &[("cookie", &gpair), ("accept", "text/html")],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::SEE_OTHER);
        assert_eq!(
            headers[header::LOCATION],
            "/me?google=ok&next=%2Fdesk%3Ftab%3Ddrafts"
        );
        let sc = set_cookies(&headers);
        assert!(
            sc.iter()
                .any(|c| c.starts_with("__Host-vink_session=vink_s1_google-bound-subject; "))
        );
        assert!(sc.iter().any(|c| c.starts_with("__Host-vink_google=; ")));

        // Confirm required keeps GOOGLE_COOKIE and sets Strict confirm cookie, then link/complete.
        let (got, headers, _) = call(
            &cap_app,
            "GET",
            "/api/v1/auth/google/callback?state=confirm&code=c",
            &[("cookie", &gpair), ("accept", "text/html")],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::SEE_OTHER);
        assert_eq!(
            headers[header::LOCATION],
            "/me?google=confirm&next=%2Fdesk%3Ftab%3Ddrafts"
        );
        let sc = set_cookies(&headers);
        let confirm = sc
            .iter()
            .find(|c| c.starts_with("__Host-vink_google_confirm="))
            .unwrap();
        assert!(confirm.contains("SameSite=Strict") && confirm.contains("HttpOnly"));
        assert!(!sc.iter().any(|c| c.starts_with("__Host-vink_google=; ")));
        let both = format!("{gpair}; {}", confirm.split(';').next().unwrap());

        for (code, status, err_code, clears) in [
            ("000000", 422, "code_rejected", false),
            ("111111", 409, "challenge_closed", true),
            ("222222", 409, "google_already_linked", true),
            ("333333", 403, "account_disabled", true),
            // The code is spent once Identity answers a session: the attempt ends with it.
            ("444444", 503, "dependency_unavailable", true),
            ("555555", 403, "principal_suspended", true),
        ] {
            let (got, headers, body) = call(
                &cap_app,
                "POST",
                "/api/v1/auth/google/link/complete",
                &[ORIGIN, ("cookie", &both)],
                Some(&format!(r#"{{"code":"{code}"}}"#)),
            )
            .await;
            assert_eq!(got.as_u16(), status, "{code}: {body}");
            assert!(body.contains(err_code), "{code}: {body}");
            assert_eq!(!set_cookies(&headers).is_empty(), clears, "{code}");
            assert!(
                !set_cookies(&headers)
                    .iter()
                    .any(|c| c.starts_with("__Host-vink_session")),
                "{code}"
            );
        }
        let (got, headers, _) = call(
            &cap_app,
            "POST",
            "/api/v1/auth/google/link/complete",
            &[
                ORIGIN,
                (
                    "cookie",
                    &format!("{both}; __Host-vink_session=authenticated"),
                ),
            ],
            Some(r#"{"code":"123456"}"#),
        )
        .await;
        assert_eq!(got, StatusCode::CONFLICT, "a session without a principal");
        assert!(set_cookies(&headers).is_empty());
        let (got, headers, body) = call(
            &cap_app,
            "POST",
            "/api/v1/auth/google/link/complete",
            &[ORIGIN, ("cookie", &both)],
            Some(r#"{"code":"123456"}"#),
        )
        .await;
        assert_eq!(got, StatusCode::OK, "{body}");
        assert!(
            set_cookies(&headers)
                .iter()
                .any(|c| c.starts_with("__Host-vink_session=vink_s1_google-linked; "))
        );

        // 5. Logout and password login cancel pending Google attempts; failure keeps session / revokes fresh session.
        fake_state.cancelled.lock().unwrap().clear();
        let (got, headers, _) = call(
            &cap_app,
            "DELETE",
            "/api/v1/auth/session",
            &[
                ORIGIN,
                (
                    "cookie",
                    "__Host-vink_session=vink_s1_x; __Host-vink_google=vink_g1.cancel-fails",
                ),
            ],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE);
        assert!(
            set_cookies(&headers).is_empty(),
            "must keep session and google cookies"
        );

        let (got, headers, _) = call(
            &cap_app,
            "DELETE",
            "/api/v1/auth/session",
            &[
                ORIGIN,
                ("cookie", "__Host-vink_google=vink_g1.guest-logout"),
            ],
            None,
        )
        .await;
        assert_eq!(got, StatusCode::NO_CONTENT);
        assert!(
            fake_state
                .cancelled
                .lock()
                .unwrap()
                .contains(&"vink_g1.guest-logout".into())
        );
        assert!(
            set_cookies(&headers)
                .iter()
                .any(|c| c.starts_with("__Host-vink_google=; "))
        );

        // Every other way in ends the pending attempt. An unconfirmed cancel takes back what was
        // just issued and delivers no cookie.
        let password = r#"{"username":"bound-subject","password":"correct-horse-battery-staple"}"#;
        let stage_3 = r#"{"username":"tac_gia","password":"correct-horse-battery-staple"}"#;
        let legacy = r#"{"email":"moi@vi-du.vn","code":"123456","username":"tac_gia","password":"correct-horse-battery-staple"}"#;
        for (path, cookie, body, issued) in [
            ("login", "", password, "vink_s1_for-bound-subject"),
            ("password/login", "", password, "vink_s1_for-bound-subject"),
            (
                "sign-in/complete",
                "__Host-vink_sign_in=bound-subject; ",
                r#"{"code":"123456"}"#,
                "vink_s1_for-bound-subject",
            ),
            (
                "sign-in/complete",
                "__Host-vink_sign_in=new-mailbox; ",
                r#"{"code":"123456"}"#,
                "vink_r1_new-mailbox",
            ),
            (
                "password/register",
                "__Host-vink_reg_session=vink_r1_x; ",
                stage_3,
                "vink_s1_registered",
            ),
            (
                "register",
                "__Host-vink_register=vink_c1.x; ",
                legacy,
                "vink_s1_registered",
            ),
        ] {
            let path = format!("/api/v1/auth/{path}");
            let other_way_in = async |google: &str| {
                let cookie = format!("{cookie}{google}");
                let headers = [ORIGIN, ("cookie", cookie.as_str())];
                fake_state.cancelled.lock().unwrap().clear();
                fake_state.revoked.lock().unwrap().clear();
                call(&cap_app, "POST", &path, &headers, Some(body)).await
            };
            let (got, headers, answer) =
                other_way_in("__Host-vink_google=vink_g1.cancel-fails").await;
            assert_eq!(got, StatusCode::SERVICE_UNAVAILABLE, "{path}: {answer}");
            assert!(set_cookies(&headers).is_empty(), "{path}");
            assert_eq!(*fake_state.revoked.lock().unwrap(), [issued], "{path}");

            let (got, headers, answer) =
                other_way_in("__Host-vink_google=vink_g1.replaced~%2Fdesk").await;
            assert_eq!(got, StatusCode::OK, "{path}: {answer}");
            assert_eq!(*fake_state.cancelled.lock().unwrap(), ["vink_g1.replaced"]);
            assert!(fake_state.revoked.lock().unwrap().is_empty(), "{path}");
            for name in ["__Host-vink_google=; ", "__Host-vink_google_confirm=; "] {
                assert!(
                    set_cookies(&headers).iter().any(|c| c.starts_with(name)),
                    "{path}"
                );
            }
        }

        // A value Identity never issued has nothing to cancel: it neither blocks sign-in nor traps
        // the person in a session. A repeated cookie is refused without guessing.
        for (method, path, body, status) in [
            ("POST", "/api/v1/auth/login", Some(password), StatusCode::OK),
            (
                "POST",
                "/api/v1/auth/google/start",
                Some("{}"),
                StatusCode::OK,
            ),
            (
                "DELETE",
                "/api/v1/auth/session",
                None,
                StatusCode::NO_CONTENT,
            ),
            (
                "DELETE",
                "/api/v1/auth/google",
                None,
                StatusCode::NO_CONTENT,
            ),
        ] {
            fake_state.cancelled.lock().unwrap().clear();
            let malformed = [ORIGIN, ("cookie", "__Host-vink_google=~edited")];
            let (got, headers, _) = call(&cap_app, method, path, &malformed, body).await;
            assert_eq!(got, status, "{path}");
            assert!(
                set_cookies(&headers)
                    .iter()
                    .any(|c| c.starts_with("__Host-vink_google=")),
                "{path}"
            );
            let twice = "__Host-vink_google=vink_g1.a; __Host-vink_google=vink_g1.b";
            let (got, headers, _) =
                call(&cap_app, method, path, &[ORIGIN, ("cookie", twice)], body).await;
            assert_eq!(got, StatusCode::UNPROCESSABLE_ENTITY, "{path}");
            assert!(set_cookies(&headers).is_empty(), "{path}");
            assert!(fake_state.cancelled.lock().unwrap().is_empty(), "{path}");
        }

        server.abort();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
