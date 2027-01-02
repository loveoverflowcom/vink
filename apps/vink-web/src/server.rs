//! Server-side seam (feature `ssr`). The composition root (`vink-app`) implements
//! [`PublicReads`] over its application layer and provides it through Leptos context, so SSR
//! reads in-process without an HTTP round trip and this crate never imports the service.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::contract::{EndorsementSummaries, PublicDiscussionPage, Publication, WorkList};
use crate::freshness::LoadError;

pub type PortFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Public reads available to server rendering. There is deliberately no draft method:
/// private desk data is only fetched by the browser through the authenticated API.
pub trait PublicReads: Send + Sync + 'static {
    fn collections(
        &self,
        _read: crate::contract::collections::PublicRead,
        _cursor: Option<String>,
    ) -> PortFuture<Result<crate::contract::collections::PublicProjection, LoadError>> {
        Box::pin(std::future::ready(Err(LoadError::Unavailable)))
    }

    fn author(
        &self,
        _handle: String,
        _cursor: Option<String>,
    ) -> PortFuture<Result<crate::contract::AuthorResolution, LoadError>> {
        Box::pin(std::future::ready(Err(LoadError::Unavailable)))
    }
    /// Actor-free relationship list resolution (#294): enforces target list/count policies.
    fn author_relationships(
        &self,
        _handle: String,
        _direction: crate::contract::follow::FollowDirection,
        _cursor: Option<String>,
    ) -> PortFuture<Result<crate::contract::follow::AuthorRelationshipsLoad, LoadError>> {
        Box::pin(std::future::ready(Err(LoadError::Unavailable)))
    }
    fn authors(
        &self,
        _q: String,
        _cursor: Option<String>,
    ) -> PortFuture<Result<crate::contract::PublicAuthorPage, LoadError>> {
        Box::pin(std::future::ready(Err(LoadError::Unavailable)))
    }
    fn works(
        &self,
        query: crate::discovery::ExploreQuery,
    ) -> PortFuture<Result<WorkList, LoadError>>;
    fn catalog(&self) -> PortFuture<Result<crate::contract::TagList, LoadError>>;
    /// First page of one active root's children (`GET /api/v1/tags?parent=`), so a selected
    /// branch renders its child links without JavaScript. Never the whole catalog.
    fn tag_branch(
        &self,
        _parent: String,
    ) -> PortFuture<Result<crate::contract::TagList, LoadError>> {
        Box::pin(std::future::ready(Err(LoadError::Unavailable)))
    }
    /// What one tag URL slug names (`GET /api/v1/tags/slugs/{slug}`), with a child's root.
    fn resolve_tag(
        &self,
        _slug: String,
    ) -> PortFuture<Result<crate::contract::TagResolution, LoadError>> {
        Box::pin(std::future::ready(Err(LoadError::Unavailable)))
    }
    fn publication(&self, work_id: String) -> PortFuture<Result<Publication, LoadError>>;
    fn reader(
        &self,
        _work_id: String,
    ) -> PortFuture<Result<crate::contract::ReaderResponse, LoadError>> {
        Box::pin(std::future::ready(Err(LoadError::Unavailable)))
    }
    /// Always anonymous: viewer-private comments never enter public HTML/hydration payloads.
    fn discussion(&self, _work_id: String) -> PortFuture<Result<PublicDiscussionPage, LoadError>> {
        Box::pin(std::future::ready(Err(LoadError::Unavailable)))
    }
    /// Public endorsement summaries (LVE #73) of the current revision and of `comment_ids`
    /// (at most 100): one snapshot, no viewer state, the same representation as the API.
    fn endorsement_summaries(
        &self,
        _work_id: String,
        _comment_ids: Vec<String>,
    ) -> PortFuture<Result<EndorsementSummaries, LoadError>> {
        Box::pin(std::future::ready(Err(LoadError::Unavailable)))
    }
}

pub type SharedPublicReads = Arc<dyn PublicReads>;

/// Public origin (scheme://host[:port]) for canonical URLs rendered on the server.
#[derive(Debug, Clone)]
pub struct SiteOrigin(pub String);

/// Opaque, non-authoritative marker supplied only by the existing local identity fixture.
/// Not a credential, principal ID, production session or permission.
#[derive(Debug, Clone)]
pub struct LocalDiscussionFixture(pub String);

/// Whether this deployment may start new sessions (an Identity client and `VINK_AUTH_SIGN_IN`).
/// A rendering hint only: the sign-in routes decide again on every request.
#[derive(Debug, Clone, Copy)]
pub struct SignInOpen(pub bool);

#[derive(Clone, Copy)]
pub struct PasswordRecoveryOpen(pub bool);

/// Deployment flag shared by the Explore shell and its private endpoint.
#[derive(Clone, Copy)]
pub struct FollowingFeedEnabled(pub bool);

/// Presentation gate of the unapproved `/privacy` and `/terms` drafts and of every link to them.
#[derive(Clone, Copy)]
pub struct LegalDraft(pub bool);

/// Presentation gate of pictures in the Editor (WR-08). True only where the App accepts uploads.
#[derive(Clone, Copy)]
pub struct WorkImagesEnabled(pub bool);

/// Presentation gate for the author ranking navigation. The API owns enforcement.
#[derive(Clone, Copy)]
pub struct ReputationReadsEnabled(pub bool);

/// Public result of this request's visibility check. Never shared between requests.
#[derive(Clone)]
pub struct SketchSeed(pub Result<crate::contract::sketches::Page, LoadError>);

#[derive(Clone)]
pub struct SketchListSeed(pub Result<crate::contract::sketches::List, LoadError>);
