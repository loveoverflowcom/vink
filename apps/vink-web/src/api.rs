//! Data access for views. Public reads resolve in-process on the server (through
//! [`crate::server::PublicReads`]) and over `/api/v1` in the browser; both yield the same
//! contract types. Desk calls exist only in the browser.

pub(crate) mod collections;
#[cfg_attr(not(any(test, feature = "browser")), allow(dead_code))]
pub(crate) mod wire;

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "browser")]
use crate::contract::{ApiError, Draft, DraftList, SaveDraftRequest, SavedDraft};
use crate::contract::{EndorsementSummaries, Publication, WorkList};

const DISCUSSION_ID: percent_encoding::AsciiSet =
    percent_encoding::NON_ALPHANUMERIC.remove(b'-').remove(b'_');

pub fn local_discussion_fixture_scope() -> Option<String> {
    #[cfg(feature = "ssr")]
    {
        use_context::<crate::server::LocalDiscussionFixture>().map(|scope| scope.0)
    }
    #[cfg(all(feature = "browser", not(feature = "ssr")))]
    {
        web_sys::window()?
            .document()?
            .query_selector("meta[name='vink-local-discussion-fixture']")
            .ok()??
            .get_attribute("content")
    }
    #[cfg(not(any(feature = "ssr", feature = "browser")))]
    {
        None
    }
}

/// Whether the server said this deployment may start new sessions. A hint for which controls to
/// render; each sign-in request is still decided by the server (`501` when closed).
pub fn sign_in_open() -> bool {
    #[cfg(feature = "ssr")]
    {
        use_context::<crate::server::SignInOpen>().is_some_and(|open| open.0)
    }
    #[cfg(all(feature = "browser", not(feature = "ssr")))]
    {
        web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| {
                document
                    .query_selector("meta[name='vink-sign-in']")
                    .ok()
                    .flatten()
            })
            .is_some()
    }
    #[cfg(not(any(feature = "ssr", feature = "browser")))]
    {
        false
    }
}

/// Presentation hint only; both server owners enforce the O-11 gate.
pub(crate) fn password_recovery_open() -> bool {
    #[cfg(feature = "ssr")]
    {
        use_context::<crate::server::PasswordRecoveryOpen>().is_some_and(|open| open.0)
    }
    #[cfg(all(feature = "browser", not(feature = "ssr")))]
    {
        document()
            .query_selector("meta[name='vink-password-recovery'][content='open']")
            .ok()
            .flatten()
            .is_some()
    }
    #[cfg(not(any(feature = "ssr", feature = "browser")))]
    {
        false
    }
}

pub(crate) fn following_feed_enabled() -> bool {
    #[cfg(feature = "ssr")]
    {
        use_context::<crate::server::FollowingFeedEnabled>().is_some_and(|flag| flag.0)
    }
    #[cfg(all(feature = "browser", not(feature = "ssr")))]
    {
        document()
            .query_selector("meta[name='vink-following-feed']")
            .ok()
            .flatten()
            .is_some()
    }
    #[cfg(not(any(feature = "ssr", feature = "browser")))]
    {
        false
    }
}

pub(crate) fn reputation_reads_enabled() -> bool {
    #[cfg(feature = "ssr")]
    {
        use_context::<crate::server::ReputationReadsEnabled>().is_some_and(|flag| flag.0)
    }
    #[cfg(all(feature = "browser", not(feature = "ssr")))]
    {
        document()
            .query_selector("meta[name='vink-reputation-reads'][content='enabled']")
            .ok()
            .flatten()
            .is_some()
    }
    #[cfg(not(any(feature = "ssr", feature = "browser")))]
    {
        false
    }
}

#[cfg(feature = "browser")]
/// The codec of every migrated Product call, chosen before sending: Protobuf unless the page
/// carries `<meta name="vink-api-codec" content="json">` (rollback switch, Epic #884).
pub(crate) fn api_codec() -> wire::WireCodec {
    let raw = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| {
            document
                .query_selector("meta[name='vink-api-codec']")
                .ok()
                .flatten()
        })
        .and_then(|el| el.get_attribute("content"));
    wire::parse_codec_override(raw.as_deref(), wire::WireCodec::Protobuf)
}

/// A migrated Product read in the codec chosen before sending (Epic #884 PR 03).
#[cfg(feature = "browser")]
async fn product_get<T: wire::WireDecode>(
    meta: &'static crate::contract::proto::operations::OperationMeta,
    path: &str,
) -> Result<T, ApiError> {
    http::typed_get::<T, T::Proto>(wire::TypedCall::new(meta, api_codec()), path).await
}

/// A migrated Product command. An unreadable success is `Network` (reconcile, never resend).
#[cfg(feature = "browser")]
async fn product_send<B: wire::WireEncode, T: wire::WireDecode>(
    meta: &'static crate::contract::proto::operations::OperationMeta,
    path: &str,
    body: &B,
) -> Result<T, ApiError> {
    http::typed_send::<B, B::Proto, T, T::Proto>(
        wire::TypedCall::new(meta, api_codec()),
        path,
        body,
        |body| body.to_proto(),
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn load_following_feed(
    query: &str,
    return_scope: Option<&str>,
) -> Result<(crate::contract::FeedResponse, Option<String>), ApiError> {
    http::following_feed(&format!("/api/v1/me/following-feed{query}"), return_scope).await
}

#[cfg(feature = "browser")]
pub(crate) async fn request_sign_in_code(
    email: String,
) -> Result<crate::contract::ChallengeSent, crate::session::AuthError> {
    http::auth(
        "POST",
        "/api/v1/auth/sign-in/challenges",
        &[202],
        Some(&crate::contract::StartSignInRequest { email }),
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn complete_sign_in(
    code: String,
) -> Result<crate::contract::SessionState, crate::session::AuthError> {
    http::auth(
        "POST",
        "/api/v1/auth/sign-in/complete",
        &[200],
        Some(&crate::contract::CompleteSignInRequest { code }),
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn register_password(
    credentials: crate::contract::Registration,
) -> Result<crate::contract::SessionState, crate::session::AuthError> {
    http::auth(
        "POST",
        "/api/v1/auth/password/register",
        &[200],
        Some(&credentials),
    )
    .await
}

#[cfg(feature = "browser")]
#[derive(serde::Deserialize)]
pub(crate) struct RecoveryChallenge {
    pub request_id: String,
    pub expires_at: String,
}

#[cfg(feature = "browser")]
#[derive(serde::Deserialize)]
pub(crate) struct RecoveryReceipt {
    pub completed: bool,
}

#[cfg(feature = "browser")]
pub(crate) async fn recovery_post<T: serde::de::DeserializeOwned>(
    suffix: &str,
    body: serde_json::Value,
    expected: u16,
) -> Result<T, crate::session::AuthError> {
    http::auth(
        "POST",
        &format!("/api/v1/auth/password/reset/{suffix}"),
        &[expected],
        Some(&body),
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn recovery_status(
    request: &str,
    operation: &str,
) -> Result<RecoveryReceipt, crate::session::AuthError> {
    http::auth_with_headers(
        "GET",
        "/api/v1/auth/password/reset/status",
        &[200],
        None::<&()>,
        &[
            ("x-vink-request-id", request),
            ("x-vink-operation-id", operation),
        ],
    )
    .await
}

#[cfg(feature = "browser")]
#[derive(serde::Deserialize)]
pub(crate) struct DeletionChallenge {
    pub challenge_id: String,
}

#[cfg(feature = "browser")]
#[derive(serde::Deserialize)]
pub(crate) struct DeletionReceipt {
    pub state: crate::account::DeletionStage,
}

#[cfg(feature = "browser")]
pub(crate) async fn account_deletion<T: serde::de::DeserializeOwned>(
    suffix: &str,
    proof: serde_json::Value,
    status: &[u16],
) -> Result<T, crate::session::AuthError> {
    http::auth(
        "POST",
        &format!("/api/v1/auth/account-deletion/{suffix}"),
        status,
        Some(&proof),
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn verified_email()
-> Result<crate::contract::VerifiedEmail, crate::session::AuthError> {
    http::auth::<(), _>("GET", "/api/v1/auth/email", &[200], None).await
}

#[cfg(feature = "browser")]
pub(crate) async fn registration_code(
    email: String,
) -> Result<crate::contract::ChallengeSent, crate::session::AuthError> {
    http::auth(
        "POST",
        "/api/v1/auth/password/register/challenges",
        &[202],
        Some(&crate::contract::StartSignInRequest { email }),
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn provision_principal(
    pen_name: String,
) -> Result<crate::contract::ProvisionedPrincipal, crate::session::AuthError> {
    http::auth(
        "POST",
        "/api/v1/auth/principal",
        &[200, 201],
        Some(&crate::contract::ProvisionPrincipalRequest { pen_name }),
    )
    .await
}

/// The anonymous discussion page and the public endorsement summaries (LVE #73) of its public
/// comments, read one after the other so SSR and hydration render the same counts. A failed
/// summary read never hides the discussion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscussionLoad {
    pub page: crate::contract::PublicDiscussionPage,
    pub endorsements: Result<EndorsementSummaries, LoadError>,
}

fn first_batch(page: &crate::contract::PublicDiscussionPage) -> Vec<String> {
    // A first page has at most 20 roots with 3 preview replies each (80 < 100); later pages
    // are read in batches by the browser adapter.
    crate::endorsement_state::page_targets(&page.clone().into())
        .into_iter()
        .filter_map(|target| match target {
            crate::endorsement_state::TargetKey::Comment { comment_id } => Some(comment_id),
            crate::endorsement_state::TargetKey::Work { .. } => None,
        })
        .take(crate::endorsement_state::MAX_BATCH)
        .collect()
}

pub fn discussion_resource(work_id: String) -> Resource<Result<DiscussionLoad, LoadError>> {
    #[cfg(feature = "ssr")]
    {
        let port = use_context::<crate::server::SharedPublicReads>();
        Resource::new(
            move || work_id.clone(),
            move |id| {
                let port = port.clone();
                async move {
                    let Some(port) = port else {
                        return Err(LoadError::Unavailable);
                    };
                    let page = port.discussion(id.clone()).await?;
                    let endorsements = port.endorsement_summaries(id, first_batch(&page)).await;
                    Ok(DiscussionLoad { page, endorsements })
                }
            },
        )
    }
    #[cfg(not(feature = "ssr"))]
    {
        Resource::new(
            move || work_id.clone(),
            |id| browser(async move { browser_discussion_load(&id).await }),
        )
    }
}

#[cfg(any(feature = "browser", not(feature = "ssr")))]
pub(crate) async fn browser_discussion_load(work: &str) -> Result<DiscussionLoad, LoadError> {
    let page: crate::contract::PublicDiscussionPage =
        public_get(public_discussion_path(work, None, None)).await?;
    let endorsements = public_get(endorsements_path(work, false, &first_batch(&page))).await;
    Ok(DiscussionLoad { page, endorsements })
}

/// Public endorsement summary of the work's current revision (no comments), for the reader.
pub fn work_endorsement_resource(
    work_id: String,
) -> Resource<Result<EndorsementSummaries, LoadError>> {
    #[cfg(feature = "ssr")]
    {
        let port = use_context::<crate::server::SharedPublicReads>();
        Resource::new(
            move || work_id.clone(),
            move |id| {
                let port = port.clone();
                async move {
                    match port {
                        Some(port) => port.endorsement_summaries(id, Vec::new()).await,
                        None => Err(LoadError::Unavailable),
                    }
                }
            },
        )
    }
    #[cfg(not(feature = "ssr"))]
    {
        Resource::new(
            move || work_id.clone(),
            |id| browser(public_get(endorsements_path(&id, false, &[]))),
        )
    }
}

/// `GET …/endorsements[/me]?comment_ids=` with each ID encoded; commas separate them.
pub fn endorsements_path(work: &str, own: bool, comment_ids: &[String]) -> String {
    use percent_encoding::utf8_percent_encode;
    let mut path = format!(
        "/api/v1/works/{}/endorsements{}",
        utf8_percent_encode(work, &DISCUSSION_ID),
        if own { "/me" } else { "" }
    );
    if !comment_ids.is_empty() {
        let ids: Vec<String> = comment_ids
            .iter()
            .map(|id| utf8_percent_encode(id, &DISCUSSION_ID).to_string())
            .collect();
        path.push_str("?comment_ids=");
        path.push_str(&ids.join(","));
    }
    path
}

/// `PUT` path of one endorsement target.
pub fn endorsement_path(work: &str, comment: Option<&str>) -> String {
    use percent_encoding::utf8_percent_encode;
    match comment {
        None => format!(
            "/api/v1/works/{}/endorsement/me",
            utf8_percent_encode(work, &DISCUSSION_ID)
        ),
        Some(comment) => format!(
            "{}/comments/{}/endorsement/me",
            discussion_path(work, None, None),
            utf8_percent_encode(comment, &DISCUSSION_ID)
        ),
    }
}

#[cfg(feature = "browser")]
pub async fn load_endorsement_summaries(
    work: &str,
    comment_ids: &[String],
) -> Result<EndorsementSummaries, ApiError> {
    http::get(&endorsements_path(work, false, comment_ids)).await
}

#[cfg(feature = "browser")]
pub async fn load_own_endorsements(
    work: &str,
    comment_ids: &[String],
) -> Result<crate::contract::OwnEndorsements, ApiError> {
    http::get(&endorsements_path(work, true, comment_ids)).await
}

#[cfg(feature = "browser")]
pub async fn set_endorsement(
    work: &str,
    request: &crate::endorsement_state::Request,
) -> Result<crate::contract::EndorsementWrite, ApiError> {
    use crate::endorsement_state::Request;
    match request {
        Request::Work(body) => http::send("PUT", &endorsement_path(work, None), Some(body)).await,
        Request::Comment { comment_id, body } => {
            http::send("PUT", &endorsement_path(work, Some(comment_id)), Some(body)).await
        }
    }
}

/// Cursors are opaque. Encode rather than concatenate provider text into a query string.
pub fn discussion_path(work: &str, root: Option<&str>, cursor: Option<&str>) -> String {
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    let work = utf8_percent_encode(work, &DISCUSSION_ID);
    let mut path = format!("/api/v1/works/{work}/discussion");
    if let Some(root) = root {
        path.push_str(&format!(
            "/roots/{}/replies",
            utf8_percent_encode(root, &DISCUSSION_ID)
        ));
    }
    if let Some(cursor) = cursor {
        path.push_str(&format!(
            "?cursor={}",
            utf8_percent_encode(cursor, NON_ALPHANUMERIC)
        ));
    }
    path
}

/// Separate public/own cursor namespaces; writes keep their existing composed base path.
pub fn public_discussion_path(work: &str, root: Option<&str>, cursor: Option<&str>) -> String {
    discussion_path(work, root, cursor).replacen("/discussion", "/discussion/public", 1)
}
pub fn own_comments_path(work: &str, cursor: Option<&str>, ids: Option<&[String]>) -> String {
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    let mut path = format!("{}/me", discussion_path(work, None, None));
    if let Some(ids) = ids {
        path.push_str("?ids=");
        path.push_str(
            &ids.iter()
                .map(|id| utf8_percent_encode(id, NON_ALPHANUMERIC).to_string())
                .collect::<Vec<_>>()
                .join(","),
        );
    } else if let Some(cursor) = cursor {
        path.push_str(&format!(
            "?cursor={}",
            utf8_percent_encode(cursor, NON_ALPHANUMERIC)
        ));
    }
    path
}
#[cfg(feature = "browser")]
pub async fn load_own_comments(
    work: &str,
    cursor: Option<&str>,
    ids: Option<&[String]>,
) -> Result<crate::contract::OwnCommentList, ApiError> {
    http::get(&own_comments_path(work, cursor, ids)).await
}
#[cfg(feature = "browser")]
pub async fn load_discussion_capability(
    work: &str,
) -> Result<crate::contract::DiscussionCapability, ApiError> {
    http::get(&format!("{}?limit=1", discussion_path(work, None, None))).await
}

#[cfg(feature = "browser")]
pub async fn load_discussion(
    work: &str,
    cursor: Option<&str>,
) -> Result<crate::contract::DiscussionPage, ApiError> {
    http::get::<crate::contract::PublicDiscussionPage>(&public_discussion_path(work, None, cursor))
        .await
        .map(Into::into)
}

#[cfg(feature = "browser")]
pub async fn load_replies(
    work: &str,
    root: &str,
    cursor: Option<&str>,
) -> Result<crate::contract::ReplyList, ApiError> {
    http::get::<crate::contract::PublicReplyList>(&public_discussion_path(work, Some(root), cursor))
        .await
        .map(Into::into)
}

#[cfg(feature = "browser")]
pub async fn submit_comment(
    work: &str,
    request: &crate::contract::SubmitCommentRequest,
) -> Result<crate::contract::SubmittedComment, ApiError> {
    http::send(
        "POST",
        &format!("{}/comments", discussion_path(work, None, None)),
        Some(request),
    )
    .await
}

#[cfg(feature = "browser")]
pub async fn remove_comment(
    work: &str,
    comment: &str,
) -> Result<crate::contract::RemovedComment, ApiError> {
    use percent_encoding::utf8_percent_encode;
    http::send::<(), _>(
        "DELETE",
        &format!(
            "{}/comments/{}",
            discussion_path(work, None, None),
            utf8_percent_encode(comment, &DISCUSSION_ID)
        ),
        None,
    )
    .await
}

#[cfg(feature = "browser")]
pub async fn set_comments_mode(
    work: &str,
    request: &crate::contract::CommentsSettingsRequest,
) -> Result<crate::contract::CommentsSettings, ApiError> {
    http::send(
        "PUT",
        &format!("{}/settings", discussion_path(work, None, None)),
        Some(request),
    )
    .await
}

pub use crate::freshness::{InputField as InvalidInputField, Rejection as InvalidRead};

/// Public read failures; serialized into the hydration payload with the page data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoadError {
    NotFound,
    Invalid(InvalidRead),
    Unavailable,
}

impl LoadError {
    pub const fn is_invalid(&self) -> bool {
        matches!(self, Self::Invalid(_))
    }
}

pub(crate) fn author_search_resource(
    q: StoredValue<String>,
    cursor: RwSignal<Option<String>>,
    generation: RwSignal<u64>,
) -> Resource<(u64, Result<crate::contract::PublicAuthorPage, LoadError>)> {
    let source = move || (generation.get(), cursor.get());
    #[cfg(feature = "ssr")]
    {
        let port = use_context::<crate::server::SharedPublicReads>();
        Resource::new(source, move |(stamp, cursor)| {
            let port = port.clone();
            let q = q.get_value();
            async move {
                let page = match port {
                    Some(port) => port.authors(q, cursor).await,
                    None => Err(LoadError::Unavailable),
                };
                (stamp, page)
            }
        })
    }
    #[cfg(not(feature = "ssr"))]
    {
        Resource::new(source, move |(stamp, cursor)| {
            let q = q.get_value();
            browser(async move { (stamp, load_author_search(&q, cursor.as_deref()).await) })
        })
    }
}

#[cfg(not(feature = "ssr"))]
pub(crate) async fn load_author_search(
    query: &str,
    cursor: Option<&str>,
) -> Result<crate::contract::PublicAuthorPage, LoadError> {
    let mut path = format!("/api/v1/authors?q={}", crate::discovery::encode(query));
    if let Some(cursor) = cursor {
        path.push_str("&cursor=");
        path.push_str(&crate::discovery::encode(cursor));
    }
    public_get(path).await
}

#[cfg(feature = "browser")]
pub(crate) async fn load_follow_membership(
    handles: &[String],
) -> Result<crate::contract::follow::MembershipBatch, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_FOLLOW_MEMBERSHIP,
        &follow_membership_path(handles),
    )
    .await
}

pub fn works_resource(
    query: Memo<crate::discovery::ExploreQuery>,
) -> Resource<(crate::discovery::ExploreQuery, Result<WorkList, LoadError>)> {
    #[cfg(feature = "ssr")]
    {
        let port = use_context::<crate::server::SharedPublicReads>();
        Resource::new(
            move || query.get(),
            move |query| {
                let port = port.clone();
                async move {
                    let result = match port {
                        Some(port) => port.works(query.clone()).await,
                        None => Err(LoadError::Unavailable),
                    };
                    (query, result)
                }
            },
        )
    }
    #[cfg(not(feature = "ssr"))]
    {
        Resource::new(
            move || query.get(),
            |query| {
                browser(async move {
                    let result =
                        match public(crate::public_reads::PublicKey::Works(query.clone())).await {
                            Ok(crate::public_reads::Snapshot::Works(list)) => Ok(list),
                            Ok(
                                crate::public_reads::Snapshot::Publication(_)
                                | crate::public_reads::Snapshot::Control(_),
                            ) => Err(LoadError::Unavailable),
                            Err(error) => Err(error),
                        };
                    (query, result)
                })
            },
        )
    }
}

/// `GET /api/v1/tags?parent=`: the first page of one active root's children (Taxonomy V2 #738).
pub fn tag_branch_path(parent: &str) -> String {
    format!("/api/v1/tags?parent={}", crate::discovery::encode(parent))
}

/// `GET /api/v1/tags/slugs/{slug}`.
pub fn tag_slug_path(slug: &str) -> String {
    format!("/api/v1/tags/slugs/{}", crate::discovery::encode(slug))
}

/// The URL tags a branch read answers, and the selected root with its first child page.
pub type BranchPage = (
    Vec<String>,
    Option<(
        crate::contract::TagRefDto,
        Result<crate::contract::TagList, LoadError>,
    )>,
);

/// Everything the Khám phá “Lọc thẻ” sheet needs for one URL, read in one resource so SSR,
/// hydration and CSR see the same facts (Taxonomy V2 #738):
/// - the root catalog page (forms and roots, at most 200);
/// - one slug resolution for each URL tag that page does not list (a deep-linked child, an
///   alias, a retired or unknown slug), so a child opens its branch beyond the first page; a
///   failed resolution leaves the tag unknown and the URL is kept whole;
/// - the first page of the selected branch, only while the URL selects one (AC-05: opening the
///   page never lists every branch or the whole catalog).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TagSheetRead {
    pub catalog: Result<crate::contract::TagList, LoadError>,
    pub facts: Vec<(String, crate::contract::TagDto)>,
    pub branch: BranchPage,
}

#[cfg(not(feature = "ssr"))]
impl TagSheetRead {
    fn cached_branch(&self) -> Option<(&crate::contract::TagRefDto, &crate::contract::TagList)> {
        let (root, page) = self.branch.1.as_ref()?;
        Some((root, page.as_ref().ok()?))
    }

    fn cached_child(&self, slug: &str) -> Option<crate::contract::TagDto> {
        let (root, page) = self.cached_branch()?;
        let slug = crate::discovery::requested_slug(slug);
        page.tags
            .iter()
            .chain(self.facts.iter().map(|(_, tag)| tag))
            .find(|tag| {
                tag.status == "active"
                    && tag.parent.as_ref() == Some(root)
                    && crate::discovery::requested_slug(&tag.slug) == slug
            })
            .cloned()
    }
}

/// The browser reuses the last usable sheet snapshot until a reopen or retry clears it.
/// Its catalog, active children and one branch page are UI facts. Work and Reader read live.
pub fn tag_sheet_resource(
    tags: Memo<Vec<String>>,
    previous_read: StoredValue<Option<TagSheetRead>>,
) -> Resource<TagSheetRead> {
    #[cfg(feature = "ssr")]
    let port = use_context::<crate::server::SharedPublicReads>();
    #[cfg(feature = "ssr")]
    let _ = previous_read;
    Resource::new(
        move || tags.get(),
        move |tags| {
            #[cfg(feature = "ssr")]
            let port = port.clone();
            #[cfg(not(feature = "ssr"))]
            let cached = previous_read.get_value();
            either_side(async move {
                #[cfg(feature = "ssr")]
                let read = match &port {
                    Some(port) => port.catalog().await,
                    None => Err(LoadError::Unavailable),
                };
                #[cfg(not(feature = "ssr"))]
                let read = match cached.as_ref().and_then(|read| read.catalog.as_ref().ok()) {
                    Some(list) if !list.tags.is_empty() => Ok(list.clone()),
                    _ => {
                        public_typed_get(
                            &crate::contract::proto::operations::PRODUCT_TAGS_LIST_TAGS,
                            "/api/v1/tags".into(),
                        )
                        .await
                    }
                };
                // Without a usable catalog the sheet shows its own error or empty state; no
                // lookups run for a sheet that cannot offer a choice.
                let listed = match &read {
                    Ok(list) if !list.tags.is_empty() => &list.tags,
                    _ => {
                        return TagSheetRead {
                            catalog: read,
                            facts: Vec::new(),
                            branch: (tags, None),
                        };
                    }
                };
                let (mut facts, unknown) = crate::discovery::branch::listed_facts(&tags, listed);
                #[cfg(not(feature = "ssr"))]
                let mut looked_up_slug = false;
                for slug in unknown {
                    #[cfg(not(feature = "ssr"))]
                    if let Some(tag) = cached.as_ref().and_then(|read| read.cached_child(&slug)) {
                        facts.push((slug, tag));
                        continue;
                    }
                    #[cfg(feature = "ssr")]
                    let resolved = match &port {
                        Some(port) => port.resolve_tag(slug.clone()).await,
                        None => Err(LoadError::Unavailable),
                    };
                    #[cfg(not(feature = "ssr"))]
                    let resolved: Result<
                        crate::contract::TagResolution,
                        LoadError,
                    > = {
                        looked_up_slug = true;
                        public_typed_get(
                            &crate::contract::proto::operations::PRODUCT_TAGS_RESOLVE_TAG,
                            tag_slug_path(&slug),
                        )
                        .await
                    };
                    if let Ok(resolution) = resolved {
                        facts.push((slug, resolution.tag));
                    }
                }
                let root = crate::discovery::branch::Selection::from_facts(&tags, &facts)
                    .branch()
                    .map(|branch| branch.root);
                let branch = match root {
                    None => None,
                    Some(root) => {
                        #[cfg(feature = "ssr")]
                        let page = match &port {
                            Some(port) => port.tag_branch(root.slug.clone()).await,
                            None => Err(LoadError::Unavailable),
                        };
                        #[cfg(not(feature = "ssr"))]
                        let page = match cached.as_ref().and_then(TagSheetRead::cached_branch) {
                            Some((cached_root, page))
                                if !looked_up_slug && cached_root == &root =>
                            {
                                Ok(page.clone())
                            }
                            _ => {
                                public_typed_get(
                                    &crate::contract::proto::operations::PRODUCT_TAGS_LIST_TAGS,
                                    tag_branch_path(&root.slug),
                                )
                                .await
                            }
                        };
                        Some((root, page))
                    }
                };
                TagSheetRead {
                    catalog: read,
                    facts,
                    branch: (tags, branch),
                }
            })
        },
    )
}

pub fn publication_resource(work_id: Memo<String>) -> Resource<Result<Publication, LoadError>> {
    #[cfg(feature = "ssr")]
    {
        let port = use_context::<crate::server::SharedPublicReads>();
        Resource::new(
            move || work_id.get(),
            move |id| {
                let port = port.clone();
                async move {
                    match port {
                        Some(port) => port.publication(id).await,
                        None => Err(LoadError::Unavailable),
                    }
                }
            },
        )
    }
    #[cfg(not(feature = "ssr"))]
    {
        Resource::new(
            move || work_id.get(),
            |id| {
                browser(async move {
                    match public(crate::public_reads::PublicKey::Reader(id)).await? {
                        crate::public_reads::Snapshot::Publication(p) => Ok(p),
                        crate::public_reads::Snapshot::Works(_)
                        | crate::public_reads::Snapshot::Control(_) => Err(LoadError::Unavailable),
                    }
                })
            },
        )
    }
}

pub fn reader_resource(
    work_id: Memo<String>,
) -> Resource<Result<crate::contract::ReaderResponse, LoadError>> {
    #[cfg(feature = "ssr")]
    {
        let port = use_context::<crate::server::SharedPublicReads>();
        Resource::new(
            move || work_id.get(),
            move |id| {
                let port = port.clone();
                async move {
                    match port {
                        Some(port) => port.reader(id).await,
                        None => Err(LoadError::Unavailable),
                    }
                }
            },
        )
    }
    #[cfg(not(feature = "ssr"))]
    {
        Resource::new(
            move || work_id.get(),
            |id| {
                browser(async move {
                    match public(crate::public_reads::PublicKey::Reader(id)).await? {
                        crate::public_reads::Snapshot::Publication(p) => {
                            Ok(crate::contract::ReaderResponse::Published(p))
                        }
                        crate::public_reads::Snapshot::Control(control) => Ok(control),
                        _ => Err(LoadError::Unavailable),
                    }
                })
            },
        )
    }
}

/// Wraps a browser-only (`!Send`) future for `Resource`, which requires `Send` futures.
#[cfg(not(feature = "ssr"))]
fn browser<F: std::future::Future + 'static>(
    future: F,
) -> impl std::future::Future<Output = F::Output> + Send {
    #[cfg(feature = "browser")]
    {
        send_wrapper::SendWrapper::new(future)
    }
    #[cfg(not(feature = "browser"))]
    {
        // Neither ssr nor hydrate: a library build for tooling only.
        drop(future);
        std::future::pending()
    }
}

/// A read that runs in-process during SSR and through the browser elsewhere.
#[cfg(feature = "ssr")]
fn either_side<F: std::future::Future + Send + 'static>(future: F) -> F {
    future
}

#[cfg(not(feature = "ssr"))]
fn either_side<F: std::future::Future + 'static>(
    future: F,
) -> impl std::future::Future<Output = F::Output> + Send {
    browser(future)
}

#[cfg(feature = "browser")]
fn public_load_error(error: ApiError) -> LoadError {
    match error {
        ApiError::NotFound => LoadError::NotFound,
        ApiError::Invalid { field } => LoadError::Invalid(crate::freshness::classify_rejection(
            422,
            Some("validation_failed"),
            field.as_deref(),
        )),
        ApiError::Unexpected {
            status: 400 | 414 | 422,
        } => LoadError::Invalid(InvalidRead::Fallback),
        _ => LoadError::Unavailable,
    }
}

/// Discussion stays `no-store` and outside the READ-02 store.
#[cfg(not(feature = "ssr"))]
async fn public_get<T: serde::de::DeserializeOwned>(path: String) -> Result<T, LoadError> {
    #[cfg(feature = "browser")]
    {
        http::get(&path).await.map_err(public_load_error)
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = path;
        Err(LoadError::Unavailable)
    }
}

/// A public `no-store` read of a negotiated operation, with [`public_get`]'s refusal mapping.
#[cfg(not(feature = "ssr"))]
async fn public_typed_get<T: wire::WireDecode>(
    meta: &'static crate::contract::proto::operations::OperationMeta,
    path: String,
) -> Result<T, LoadError> {
    #[cfg(feature = "browser")]
    {
        product_get(meta, &path).await.map_err(public_load_error)
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = (meta, path);
        Err(LoadError::Unavailable)
    }
}

/// Browser public reads go through the tab's READ-02 owner (cache-first, single-flight).
#[cfg(not(feature = "ssr"))]
async fn public(
    key: crate::public_reads::PublicKey,
) -> Result<crate::public_reads::Snapshot, LoadError> {
    #[cfg(feature = "browser")]
    {
        crate::public_reads::load(key).await
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = key;
        Err(LoadError::Unavailable)
    }
}

/// One public read for the READ-02 owner, revalidated through the browser HTTP cache.
#[cfg(feature = "browser")]
pub(crate) async fn fetch_public<T: serde::de::DeserializeOwned>(
    path: &str,
) -> crate::freshness::Outcome<T> {
    http::public(path).await
}

/// [`fetch_public`] of a negotiated operation (the Reader, Epic #884 PR 04), in the codec chosen
/// before sending.
#[cfg(feature = "browser")]
pub(crate) async fn fetch_public_typed<T: wire::WireDecode>(
    path: &str,
) -> crate::freshness::Outcome<T> {
    http::typed_public(path, api_codec()).await
}

#[cfg(feature = "browser")]
pub async fn list_drafts() -> Result<DraftList, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_DRAFTS_LIST_DRAFTS,
        "/api/v1/drafts",
    )
    .await
}

/// Private summary search. Each value is encoded separately; it cannot add query parameters.
pub fn drafts_path(
    q: &str,
    sort: crate::draft_list::DraftSort,
    limit: usize,
    cursor: Option<&str>,
) -> String {
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    let sort = match sort {
        crate::draft_list::DraftSort::Recent => "recent",
        crate::draft_list::DraftSort::Title => "title",
    };
    let mut path = format!(
        "/api/v1/drafts?q={}&sort={sort}&limit={limit}",
        utf8_percent_encode(q, NON_ALPHANUMERIC)
    );
    if let Some(cursor) = cursor {
        path.push_str("&cursor=");
        path.push_str(&utf8_percent_encode(cursor, NON_ALPHANUMERIC).to_string());
    }
    path
}

#[cfg(feature = "browser")]
pub async fn search_author_works(
    q: &str,
    sort: crate::draft_list::DraftSort,
    limit: usize,
    cursor: Option<&str>,
) -> Result<crate::contract::author_works::AuthorWorkList, ApiError> {
    let path =
        drafts_path(q, sort, limit, cursor).replacen("/api/v1/drafts?", "/api/v1/author/works?", 1);
    product_get(
        &crate::contract::proto::operations::PRODUCT_DRAFTS_LIST_AUTHOR_WORKS,
        &path,
    )
    .await
}

#[cfg(feature = "browser")]
pub async fn search_drafts(
    q: &str,
    sort: crate::draft_list::DraftSort,
    limit: usize,
    cursor: Option<&str>,
) -> Result<DraftList, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_DRAFTS_LIST_DRAFTS,
        &drafts_path(q, sort, limit, cursor),
    )
    .await
}

#[cfg(test)]
mod private_draft_paths {
    #[test]
    fn query_and_cursor_cannot_add_an_owner_or_change_the_page_size() {
        assert_eq!(
            super::drafts_path(
                "Đ &owner=x",
                crate::draft_list::DraftSort::Title,
                24,
                Some("c&limit=100")
            ),
            "/api/v1/drafts?q=%C4%90%20%26owner%3Dx&sort=title&limit=24&cursor=c%26limit%3D100"
        );
    }
}

#[cfg(feature = "browser")]
pub async fn create_draft() -> Result<Draft, ApiError> {
    create_draft_with_format(crate::contract::DocumentFormatDto::Default).await
}

#[cfg(feature = "browser")]
pub async fn create_draft_with_format(
    format: crate::contract::DocumentFormatDto,
) -> Result<Draft, ApiError> {
    // `default` is the empty message (an empty Protobuf body, `{}` in JSON).
    let body = crate::contract::CreateDraftRequest {
        format: (format != crate::contract::DocumentFormatDto::Default).then_some(format),
    };
    product_send(
        &crate::contract::proto::operations::PRODUCT_DRAFTS_CREATE_DRAFT,
        "/api/v1/drafts",
        &body,
    )
    .await
}

#[cfg(feature = "browser")]
pub async fn load_draft(work_id: String) -> Result<Draft, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_DRAFTS_GET_DRAFT,
        &format!("/api/v1/drafts/{work_id}"),
    )
    .await
}

#[cfg(feature = "browser")]
pub async fn save_draft(
    work_id: String,
    request: SaveDraftRequest,
) -> Result<SavedDraft, ApiError> {
    product_send(
        &crate::contract::proto::operations::PRODUCT_DRAFTS_SAVE_DRAFT,
        &format!("/api/v1/drafts/{work_id}"),
        &request,
    )
    .await
}

/// `GET /api/v1/drafts/{id}/tags` (and its `PUT`), with the work ID encoded as one segment.
pub fn draft_tags_path(work_id: &str) -> String {
    use percent_encoding::utf8_percent_encode;
    format!(
        "/api/v1/drafts/{}/tags",
        utf8_percent_encode(work_id, &DISCUSSION_ID)
    )
}

/// `GET /api/v1/tags/suggestions?q=…&facet=…`: the query is the author's raw text, encoded so
/// it can never add a parameter.
pub fn tag_suggestions_path(q: &str, facet: &str) -> String {
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    format!(
        "/api/v1/tags/suggestions?q={}&facet={}",
        utf8_percent_encode(q, NON_ALPHANUMERIC),
        utf8_percent_encode(facet, NON_ALPHANUMERIC)
    )
}

/// The active catalog (forms first, at most 200, `truncated` beyond). Public, no actor.
#[cfg(feature = "browser")]
pub async fn load_tag_catalog() -> Result<crate::contract::TagList, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_TAGS_LIST_TAGS,
        "/api/v1/tags",
    )
    .await
}

#[cfg(feature = "browser")]
pub async fn suggest_tags(
    q: &str,
    facet: &str,
) -> Result<crate::contract::TagSuggestions, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_TAGS_SUGGEST_TAGS,
        &tag_suggestions_path(q, facet),
    )
    .await
}

#[cfg(feature = "browser")]
pub async fn load_draft_tags(work_id: &str) -> Result<crate::contract::DraftTags, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_TAGS_GET_DRAFT_TAGS,
        &draft_tags_path(work_id),
    )
    .await
}

#[cfg(feature = "browser")]
pub async fn save_draft_tags(
    work_id: &str,
    request: &crate::contract::SaveDraftTagsRequest,
) -> Result<crate::contract::SavedDraftTags, ApiError> {
    product_send(
        &crate::contract::proto::operations::PRODUCT_TAGS_SAVE_DRAFT_TAGS,
        &draft_tags_path(work_id),
        request,
    )
    .await
}

/// `GET /api/v1/works/{id}/publication/state` (and the author's three commands below): the work
/// ID is one encoded segment, so it can never add a path part or a query.
fn author_work_path(work_id: &str, tail: &str) -> String {
    use percent_encoding::utf8_percent_encode;
    format!(
        "/api/v1/works/{}/{tail}",
        utf8_percent_encode(work_id, &DISCUSSION_ID)
    )
}

pub fn publication_state_path(work_id: &str) -> String {
    author_work_path(work_id, "publication/state")
}

#[cfg(any(feature = "browser", test))]
pub(crate) fn author_work_review_path(work_id: &str) -> String {
    author_work_path(work_id, "publication/review")
}

#[cfg(any(feature = "browser", test))]
pub(crate) fn file_appeal_path(work_id: &str, revision_id: &str) -> String {
    use percent_encoding::utf8_percent_encode;
    author_work_path(
        work_id,
        &format!(
            "revisions/{}/appeals",
            utf8_percent_encode(revision_id, &DISCUSSION_ID)
        ),
    )
}

pub fn snapshots_path(work_id: &str) -> String {
    author_work_path(work_id, "snapshots")
}

pub fn request_public_path(work_id: &str) -> String {
    author_work_path(work_id, "publication/request-public")
}

pub fn set_private_path(work_id: &str) -> String {
    author_work_path(work_id, "publication/set-private")
}

pub fn delete_work_path(work_id: &str) -> String {
    author_work_path(work_id, "delete")
}

/// The author's own publication state. Private (`no-store`) and read only in the browser.
#[cfg(feature = "browser")]
pub async fn load_publication_state(
    work_id: &str,
) -> Result<crate::contract::publication::AuthorPublicationState, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_PUBLICATION_STATE,
        &publication_state_path(work_id),
    )
    .await
}

/// The author's review of one work: state, decisions and appeals from one snapshot.
#[cfg(feature = "browser")]
pub(crate) async fn load_author_work_review(
    work_id: &str,
) -> Result<crate::contract::moderation::AuthorWorkReview, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_PUBLICATION_REVIEW,
        &author_work_review_path(work_id),
    )
    .await
}

/// Files one appeal; a replay with the same decision version answers the first receipt.
#[cfg(feature = "browser")]
pub(crate) async fn file_appeal(
    work_id: &str,
    revision_id: &str,
    request: &crate::contract::moderation::FileAppealRequest,
) -> Result<crate::contract::moderation::Filed, ApiError> {
    product_send(
        &crate::contract::proto::operations::PRODUCT_PUBLICATION_FILE_APPEAL,
        &file_appeal_path(work_id, revision_id),
        request,
    )
    .await
}

/// Freezes the saved draft and tags. Every call carries a `command_key`; a replay with the same
/// key and versions returns the first revision and writes nothing.
#[cfg(feature = "browser")]
pub async fn capture_snapshot(
    work_id: &str,
    request: &crate::contract::publication::CaptureSnapshotRequest,
) -> Result<crate::contract::publication::CapturedSnapshot, ApiError> {
    product_send(
        &crate::contract::proto::operations::PRODUCT_PUBLICATION_CAPTURE,
        &snapshots_path(work_id),
        request,
    )
    .await
}

#[cfg(feature = "browser")]
pub async fn request_public(
    work_id: &str,
    request: &crate::contract::publication::RequestPublicRequest,
) -> Result<crate::contract::publication::RequestPublicReceipt, ApiError> {
    product_send(
        &crate::contract::proto::operations::PRODUCT_PUBLICATION_REQUEST_PUBLIC,
        &request_public_path(work_id),
        request,
    )
    .await
}

#[cfg(feature = "browser")]
pub async fn set_private(
    work_id: &str,
    request: &crate::contract::publication::SetPrivateRequest,
) -> Result<crate::contract::publication::SetPrivateReceipt, ApiError> {
    product_send(
        &crate::contract::proto::operations::PRODUCT_PUBLICATION_SET_PRIVATE,
        &set_private_path(work_id),
        request,
    )
    .await
}

#[cfg(feature = "browser")]
pub async fn delete_work(
    work_id: &str,
    request: &crate::contract::publication::SetPrivateRequest,
) -> Result<crate::contract::publication::SetPrivateReceipt, ApiError> {
    product_send(
        &crate::contract::proto::operations::PRODUCT_PUBLICATION_DELETE,
        &delete_work_path(work_id),
        request,
    )
    .await
}

/// Calls that end after 30 s: a lost answer to a write is then uncertain, never a rejection.
/// Aborting a request proves nothing about the server, which may have committed it.
#[cfg_attr(not(any(test, feature = "browser")), allow(dead_code))]
fn bounded(path: &str) -> bool {
    let publication_command = path.ends_with("/snapshots")
        || path.ends_with("/publication/request-public")
        || path.ends_with("/publication/set-private")
        || (path.starts_with("/api/v1/works/") && path.ends_with("/delete"));
    publication_command
        || path.ends_with("/publication/review")
        || path.contains("/appeals")
        || path.contains("/publication/state")
        || path.contains("/discussion")
        || path.contains("/endorsement")
        || path.contains("/endorsers")
        || path.starts_with("/api/v1/author/works")
        || path.starts_with("/api/v1/me/following-feed")
        || path == "/api/v1/me/profile"
        || path == "/api/v1/me/handle"
        || path.starts_with("/api/v1/me/handle/receipts/")
        || path.starts_with("/api/v1/me/follows/")
        || path.starts_with("/api/v1/me/saved-works/")
        || path.starts_with("/api/v1/me/relationships/")
        || path.starts_with("/api/v1/authors/")
        || path.starts_with("/api/v1/authors?")
        || path.contains("/tags")
        || path.starts_with("/api/v1/auth/")
}

#[cfg(feature = "browser")]
pub(crate) fn notification_request<B: wire::WireEncode, T: wire::WireDecode>(
    path: &str,
    scope: &str,
    body: Option<&B>,
) -> impl std::future::Future<Output = Result<T, ApiError>> + use<B, T> {
    http::notification(path, scope, body, api_codec())
}

#[cfg(feature = "browser")]
pub(crate) async fn linked_public_comment(
    work: &str,
    comment: &str,
) -> Result<crate::contract::PublicRootThread, ApiError> {
    http::get(&format!(
        "/api/v1/works/{}/discussion/public/comments/{}",
        encode_segment(work),
        encode_segment(comment)
    ))
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn endorser_request<T: wire::WireDecode>(path: &str) -> Result<T, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_NOTIFICATIONS_ENDORSERS,
        path,
    )
    .await
}

/// The viewer's own membership for one work (#387). Never a public read.
#[cfg_attr(not(any(test, feature = "browser")), allow(dead_code))]
fn saved_work_path(work_id: &str) -> String {
    format!("/api/v1/me/saved-works/{}", encode_segment(work_id))
}

#[cfg(feature = "browser")]
pub(crate) async fn load_saved_work(
    work_id: &str,
) -> Result<crate::contract::SavedWorkState, ApiError> {
    saved_work_call(
        &crate::contract::proto::operations::PRODUCT_SAVED_WORKS_STATE,
        &saved_work_path(work_id),
        None,
    )
    .await
}

/// A bounded, no-store saved-work call in the negotiated codec, optionally bound to the
/// principal that started the intent (the server still authenticates the actor).
#[cfg(feature = "browser")]
async fn saved_work_call<T: wire::WireDecode>(
    meta: &'static crate::contract::proto::operations::OperationMeta,
    path: &str,
    principal: Option<&str>,
) -> Result<T, ApiError> {
    let header = principal.map(|principal| ("x-vink-expected-principal", principal));
    // `PUT` carries the empty message; `GET` and `DELETE` carry no body.
    let body = (meta.method == "PUT").then_some(&());
    http::typed_no_store(
        wire::TypedCall::new(meta, api_codec()),
        path,
        body,
        header.as_slice(),
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn load_saved_works(
    cursor: Option<&str>,
    principal: &str,
) -> Result<crate::contract::SavedWorksPage, ApiError> {
    let path = "/api/v1/me/saved-works";
    let path = match cursor {
        Some(cursor) => format!("{path}?cursor={}", encode_segment(cursor)),
        None => path.to_owned(),
    };
    saved_work_call(
        &crate::contract::proto::operations::PRODUCT_SAVED_WORKS_LIST,
        &path,
        Some(principal),
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn reconcile_saved_work(
    work_id: &str,
    principal: &str,
) -> Result<crate::contract::SavedWorkState, ApiError> {
    saved_work_call(
        &crate::contract::proto::operations::PRODUCT_SAVED_WORKS_STATE,
        &saved_work_path(work_id),
        Some(principal),
    )
    .await
}

/// A notification may name a removed row only after a fresh, public Reader projection.
#[cfg(feature = "browser")]
pub(crate) async fn readable_saved_title(work_id: &str) -> Option<String> {
    use crate::contract::ReaderResponse;
    let path = format!("/api/v1/works/{}/reader", encode_segment(work_id));
    let reader = http::typed_no_store::<(), ReaderResponse>(
        wire::TypedCall::new(
            &crate::contract::proto::operations::PRODUCT_PUBLICATION_READER,
            api_codec(),
        ),
        &path,
        None,
        &[],
    );
    match reader.await.ok()? {
        ReaderResponse::Published(work) if work.work_id == work_id => Some(work.title),
        _ => None,
    }
}

/// `PUT` saves, `DELETE` unsaves, both with the generation the viewer last confirmed and the
/// principal that started the intent; the server still authenticates the actor.
#[cfg(feature = "browser")]
pub(crate) async fn set_saved_work(
    work_id: &str,
    saved: bool,
    expected_generation: i64,
    principal: &str,
) -> Result<crate::contract::SavedWorkState, ApiError> {
    let path = format!(
        "{}?expected_generation={expected_generation}",
        saved_work_path(work_id)
    );
    let meta = if saved {
        &crate::contract::proto::operations::PRODUCT_SAVED_WORKS_SET_PUT
    } else {
        &crate::contract::proto::operations::PRODUCT_SAVED_WORKS_SET_DELETE
    };
    saved_work_call(meta, &path, Some(principal)).await
}

#[cfg(feature = "browser")]
pub(crate) use http::reputation_get;

#[cfg(feature = "browser")]
mod http {
    use gloo_net::http::{Request, Response};
    use serde::Serialize;
    use serde::de::DeserializeOwned;

    use crate::contract::{ApiError, ErrorEnvelope};
    use crate::session::AuthError;
    use wasm_bindgen::JsCast;

    /// One timer per physical HTTP attempt (the auth package's primitive). Dropping it clears
    /// its timer and aborts fetch; an expired/aborted write is Network (uncertain).
    struct Deadline(vink_web_auth::browser::Deadline);

    impl Deadline {
        fn new() -> Result<Self, ApiError> {
            vink_web_auth::browser::Deadline::new()
                .map(Self)
                .ok_or(ApiError::Network)
        }
    }

    fn is_auth(path: &str) -> bool {
        path.starts_with("/api/v1/auth/")
    }

    use super::bounded;

    fn request(
        method: &str,
        path: &str,
        signal: Option<&web_sys::AbortSignal>,
    ) -> Option<gloo_net::http::RequestBuilder> {
        Some(
            match method {
                "GET" => Request::get(path),
                "POST" => Request::post(path),
                "PUT" => Request::put(path),
                "DELETE" => Request::delete(path),
                _ => return None,
            }
            .abort_signal(signal)
            .header("accept", "application/json"),
        )
    }

    /// One `/auth` request of a Product account flow through the auth package's client:
    /// same-origin, no-store, bounded, and classified as [`AuthError`].
    pub async fn auth<B: Serialize, T: DeserializeOwned>(
        method: &str,
        path: &str,
        expected: &[u16],
        body: Option<&B>,
    ) -> Result<T, AuthError> {
        vink_web_auth::browser::request(method, path, expected, body, &[]).await
    }

    /// `/auth` requests with headers go straight to the auth package's client.
    pub(super) use vink_web_auth::browser::request as auth_with_headers;

    pub(super) fn notification<B: super::wire::WireEncode, T: super::wire::WireDecode>(
        path: &str,
        scope: &str,
        body: Option<&B>,
        codec: super::wire::WireCodec,
    ) -> impl std::future::Future<Output = Result<T, ApiError>> + use<B, T> {
        // Read starts fetch in the click handler. The future owns only the response and
        // deadline, so navigation can take place immediately after the request starts.
        let started = (|| {
            let deadline = Deadline::new()?;
            let signal = deadline.0.signal();
            let builder = if body.is_some() {
                Request::post(path)
            } else {
                Request::get(path)
            }
            .abort_signal(Some(&signal))
            .cache(web_sys::RequestCache::NoStore)
            .header("accept", codec.accept_header())
            .header("x-vink-notification-scope", scope);
            let request = match body {
                Some(body) => {
                    let bytes = super::wire::encode_body(codec, body)?;
                    builder
                        .header("content-type", codec.content_type())
                        .body(js_sys::Uint8Array::from(bytes.as_slice()))
                }
                None => builder.build(),
            }
            .map_err(|_| ApiError::Network)?;
            let window = web_sys::window().ok_or(ApiError::Network)?;
            let response = window.fetch_with_request(&request.into());
            Ok::<_, ApiError>((deadline, response, path.to_owned()))
        })();
        async move {
            let (_deadline, response, path) = started?;
            let response = wasm_bindgen_futures::JsFuture::from(response)
                .await
                .map_err(|_| ApiError::Network)?
                .dyn_into::<web_sys::Response>()
                .map_err(|_| ApiError::Network)?;
            decode_typed::<T, T::Proto>(codec, &path, Response::from(response)).await
        }
    }

    pub(super) async fn post_no_content<B: Serialize>(
        path: &str,
        body: &B,
    ) -> super::ViewSendOutcome {
        let Ok(deadline) = Deadline::new() else {
            return super::ViewSendOutcome::Retry;
        };
        let signal = deadline.0.signal();
        let Some(builder) = request("POST", path, Some(&signal)) else {
            return super::ViewSendOutcome::Stop;
        };
        let Ok(built) = builder.cache(web_sys::RequestCache::NoStore).json(body) else {
            return super::ViewSendOutcome::Stop;
        };
        match built.send().await {
            Ok(resp) => super::classify_view_status(resp.status()),
            Err(_) => super::ViewSendOutcome::Retry,
        }
    }

    pub(crate) async fn reputation_get<T: DeserializeOwned>(
        path: &str,
    ) -> Result<T, crate::contract::reputation::Fault> {
        use crate::contract::reputation::Fault;
        #[derive(serde::Deserialize)]
        struct Withheld {
            state: String,
        }

        let deadline = Deadline::new().map_err(|_| Fault::Network)?;
        let response = Request::get(path)
            .abort_signal(Some(&deadline.0.signal()))
            .cache(web_sys::RequestCache::NoStore)
            .header("accept", "application/json")
            .send()
            .await
            .map_err(|_| Fault::Network)?;
        if response.status() == 200 {
            return response.json().await.map_err(|_| Fault::Unavailable);
        }
        let status = response.status();
        let body = response.json::<Withheld>().await.ok();
        Err(Fault::from_response(
            status,
            body.as_ref().map_or("", |body| &body.state),
        ))
    }

    pub async fn get<T: DeserializeOwned>(path: &str) -> Result<T, ApiError> {
        let deadline = bounded(path).then(Deadline::new).transpose()?;
        let signal = deadline.as_ref().map(|deadline| deadline.0.signal());
        let response = Request::get(path)
            .abort_signal(signal.as_ref())
            .header("accept", "application/json")
            .send()
            .await
            .map_err(|_| ApiError::Network)?;
        decode(path, response).await
    }

    pub(super) async fn following_feed(
        path: &str,
        return_scope: Option<&str>,
    ) -> Result<(crate::contract::FeedResponse, Option<String>), ApiError> {
        const RETURN_SCOPE: &str = "x-vink-feed-return-scope";
        let deadline = Deadline::new()?;
        let signal = deadline.0.signal();
        let mut request = Request::get(path)
            .cache(web_sys::RequestCache::NoStore)
            .abort_signal(Some(&signal))
            .header("accept", "application/json");
        if let Some(scope) = return_scope {
            request = request.header(RETURN_SCOPE, scope);
        }
        let response = request.send().await.map_err(|_| ApiError::Network)?;
        let scope = response.headers().get(RETURN_SCOPE);
        Ok((decode(path, response).await?, scope))
    }

    pub async fn send<B: Serialize, T: DeserializeOwned>(
        method: &str,
        path: &str,
        body: Option<&B>,
    ) -> Result<T, ApiError> {
        let deadline = bounded(path).then(Deadline::new).transpose()?;
        let signal = deadline.as_ref().map(|deadline| deadline.0.signal());
        let builder = request(method, path, signal.as_ref())
            .filter(|_| method != "GET")
            .ok_or(ApiError::Unexpected { status: 0 })?;
        let request = match body {
            Some(body) => builder
                .json(body)
                .map_err(|_| ApiError::Unexpected { status: 0 })?,
            None => builder
                .build()
                .map_err(|_| ApiError::Unexpected { status: 0 })?,
        };
        let response = request.send().await.map_err(|_| ApiError::Network)?;
        decode(path, response).await
    }

    /// A public read. `no-cache` makes the browser revalidate any stored representation with
    /// its validator (READ-01 ETag) before use, so a merged 304 is a real origin confirmation and
    /// never a fresh-cache hit dated "now". The app sends no validator itself; should a raw 304
    /// still arrive, one unconditional `reload` request replaces it (never an empty JSON parse).
    pub async fn public<T: DeserializeOwned>(path: &str) -> crate::freshness::Outcome<T> {
        use crate::freshness::{Outcome, PublicStatus, public_status};
        use web_sys::RequestCache;

        let temporary = Outcome::Temporary { retry_after: None };
        for cache in [RequestCache::NoCache, RequestCache::Reload] {
            let Ok(deadline) = Deadline::new() else {
                return temporary;
            };
            let signal = deadline.0.signal();
            let Ok(response) = Request::get(path)
                .cache(cache)
                .abort_signal(Some(&signal))
                .header("accept", "application/json")
                .send()
                .await
            else {
                return temporary;
            };
            let status = response.status();
            match public_status(status) {
                PublicStatus::Body => {
                    return response.json::<T>().await.map_or(temporary, Outcome::Fresh);
                }
                PublicStatus::Unconditional => continue,
                PublicStatus::Removed => return Outcome::Removed,
                PublicStatus::Rejected => {
                    let body = response.text().await.ok();
                    let rejection = crate::contract::classify_public_read_bytes(
                        status,
                        body.as_deref().map(str::as_bytes),
                    );
                    return Outcome::Rejected(rejection);
                }
                PublicStatus::Temporary => {
                    let retry_after = response
                        .headers()
                        .get("retry-after")
                        .and_then(|value| crate::freshness::retry_after_ms(&value));
                    return Outcome::Temporary { retry_after };
                }
            }
        }
        temporary
    }

    /// An empty success body (`204`) decodes as a unit answer instead of failing the JSON parse.
    async fn decode<T: DeserializeOwned>(path: &str, response: Response) -> Result<T, ApiError> {
        let status = response.status();
        if (200..300).contains(&status) {
            let text = response.text().await.map_err(|_| ApiError::Network)?;
            return crate::contract::decode_success(&text).ok_or(ApiError::Unexpected { status });
        }
        let envelope = response.json::<ErrorEnvelope>().await.ok();
        // Refresh only authority refusals, not an ordinary forbidden operation (e.g. self
        // endorsement). The existing tab owner remains the sole session reader.
        if !is_auth(path) && !path.starts_with("/api/v1/me/notifications") {
            vink_web_auth::browser::report_refusal(
                status,
                envelope.as_ref().map(|e| e.error.code.as_str()),
            );
        }
        Err(ApiError::from_response(status, envelope))
    }

    pub(super) async fn typed_get<T, P>(
        call: super::wire::TypedCall,
        path: &str,
    ) -> Result<T, ApiError>
    where
        T: DeserializeOwned,
        P: prost::Message + Default + TryInto<T>,
    {
        let deadline = bounded(path).then(Deadline::new).transpose()?;
        let signal = deadline.as_ref().map(|deadline| deadline.0.signal());
        let response = Request::get(path)
            .abort_signal(signal.as_ref())
            .header("accept", call.codec.accept_header())
            .send()
            .await
            .map_err(|_| ApiError::Network)?;
        decode_typed::<T, P>(call.codec, path, response).await
    }

    /// A bounded, `no-store` typed request with extra headers (expected principal, idempotency
    /// key) in the codec of `call`, for any method of the catalog. `body` is encoded only when
    /// present; a read sends none.
    pub(super) async fn typed_no_store<B, T>(
        call: super::wire::TypedCall,
        path: &str,
        body: Option<&B>,
        headers: &[(&str, &str)],
    ) -> Result<T, ApiError>
    where
        B: super::wire::WireEncode,
        T: super::wire::WireDecode,
    {
        let deadline = Deadline::new()?;
        let signal = deadline.0.signal();
        let builder = request(call.meta.method, path, Some(&signal))
            .ok_or(ApiError::Unexpected { status: 0 })?
            .cache(web_sys::RequestCache::NoStore)
            .header("accept", call.codec.accept_header());
        let builder = headers.iter().fold(builder, |builder, (name, value)| {
            builder.header(name, value)
        });
        let request = match body {
            Some(body) => {
                let (content_type, payload) =
                    super::wire::encode_request(call, body, |body| body.to_proto())?;
                builder
                    .header("content-type", content_type)
                    .body(js_sys::Uint8Array::from(payload.as_slice()))
            }
            None => builder.build(),
        }
        .map_err(|_| ApiError::Unexpected { status: 0 })?;
        let response = request.send().await.map_err(|_| ApiError::Network)?;
        decode_typed::<T, T::Proto>(call.codec, path, response).await
    }

    /// [`public`] in the negotiated codec: the browser cache keeps one representation per
    /// `Accept` (`Vary: Accept`), and the answer decodes by its actual `Content-Type`.
    pub async fn typed_public<T: super::wire::WireDecode>(
        path: &str,
        codec: super::wire::WireCodec,
    ) -> crate::freshness::Outcome<T> {
        use crate::freshness::{Outcome, PublicStatus, public_status};
        use web_sys::RequestCache;

        let temporary = Outcome::Temporary { retry_after: None };
        for cache in [RequestCache::NoCache, RequestCache::Reload] {
            let Ok(deadline) = Deadline::new() else {
                return temporary;
            };
            let signal = deadline.0.signal();
            let Ok(response) = Request::get(path)
                .cache(cache)
                .abort_signal(Some(&signal))
                .header("accept", codec.accept_header())
                .send()
                .await
            else {
                return temporary;
            };
            let status = response.status();
            match public_status(status) {
                PublicStatus::Body => {
                    let content_type = response.headers().get("content-type");
                    let Ok(bytes) = response.binary().await else {
                        return temporary;
                    };
                    return super::wire::decode_response::<T, T::Proto>(
                        codec,
                        status,
                        content_type.as_deref(),
                        &bytes,
                    )
                    .map_or(temporary, Outcome::Fresh);
                }
                PublicStatus::Unconditional => continue,
                PublicStatus::Removed => return Outcome::Removed,
                PublicStatus::Rejected => {
                    let content_type = response.headers().get("content-type");
                    let body = response.binary().await.ok();
                    let rejection = crate::contract::classify_public_read_wire(
                        status,
                        content_type.as_deref(),
                        body.as_deref(),
                    );
                    return Outcome::Rejected(rejection);
                }
                PublicStatus::Temporary => {
                    let retry_after = response
                        .headers()
                        .get("retry-after")
                        .and_then(|value| crate::freshness::retry_after_ms(&value));
                    return Outcome::Temporary { retry_after };
                }
            }
        }
        temporary
    }

    pub(super) async fn typed_send<B, BP, T, TP>(
        call: super::wire::TypedCall,
        path: &str,
        body: &B,
        to_proto: impl FnOnce(&B) -> BP,
    ) -> Result<T, ApiError>
    where
        B: Serialize,
        BP: prost::Message,
        T: DeserializeOwned,
        TP: prost::Message + Default + TryInto<T>,
    {
        let (content_type, payload) = super::wire::encode_request(call, body, to_proto)?;
        let deadline = bounded(path).then(Deadline::new).transpose()?;
        let signal = deadline.as_ref().map(|deadline| deadline.0.signal());
        let builder = match call.meta.method {
            "POST" => Request::post(path),
            "PUT" => Request::put(path),
            "PATCH" => Request::patch(path),
            _ => return Err(ApiError::Unexpected { status: 0 }),
        }
        .abort_signal(signal.as_ref())
        .header("accept", call.codec.accept_header())
        .header("content-type", content_type);
        let built = builder
            .body(js_sys::Uint8Array::from(payload.as_slice()))
            .map_err(|_| ApiError::Unexpected { status: 0 })?;
        let response = built.send().await.map_err(|_| ApiError::Network)?;
        decode_typed::<T, TP>(call.codec, path, response).await
    }

    async fn decode_typed<T, P>(
        requested: super::wire::WireCodec,
        path: &str,
        response: Response,
    ) -> Result<T, ApiError>
    where
        T: DeserializeOwned,
        P: prost::Message + Default + TryInto<T>,
    {
        let status = response.status();
        let content_type = response.headers().get("content-type");
        let bytes = response.binary().await.map_err(|_| ApiError::Network)?;
        match super::wire::decode_response_with_error_code::<T, P>(
            requested,
            status,
            content_type.as_deref(),
            &bytes,
        ) {
            Ok(value) => Ok(value),
            Err((err, code)) => {
                if !(200..300).contains(&status)
                    && !is_auth(path)
                    && !path.starts_with("/api/v1/me/notifications")
                {
                    vink_web_auth::browser::report_refusal(status, code.as_deref());
                }
                Err(err)
            }
        }
    }
}

#[cfg(test)]
mod tag_path_tests {
    #[test]
    fn tag_paths_keep_the_raw_query_and_the_work_in_their_own_parameter() {
        assert_eq!(
            super::draft_tags_path("33333333-3333-4333-8333-333333333333"),
            "/api/v1/drafts/33333333-3333-4333-8333-333333333333/tags"
        );
        assert_eq!(
            super::draft_tags_path("../x?y"),
            "/api/v1/drafts/%2E%2E%2Fx%3Fy/tags"
        );
        assert_eq!(
            super::tag_suggestions_path("hồi & x=1#", "theme"),
            "/api/v1/tags/suggestions?q=h%E1%BB%93i%20%26%20x%3D1%23&facet=theme"
        );
    }
}

#[cfg(test)]
mod saved_work_path_tests {
    #[test]
    fn the_saved_work_path_is_private_and_encodes_one_segment() {
        assert_eq!(
            super::saved_work_path("33333333-3333-4333-8333-333333333333"),
            "/api/v1/me/saved-works/33333333-3333-4333-8333-333333333333"
        );
        assert_eq!(
            super::saved_work_path("../x?y"),
            "/api/v1/me/saved-works/%2E%2E%2Fx%3Fy"
        );
        assert!(super::bounded(
            "/api/v1/me/saved-works/w?expected_generation=1"
        ));
    }
}

#[cfg(test)]
mod publication_path_tests {
    const WORK: &str = "33333333-3333-4333-8333-333333333333";

    #[test]
    fn the_work_id_is_one_encoded_segment_in_every_publication_path() {
        assert_eq!(
            super::publication_state_path(WORK),
            format!("/api/v1/works/{WORK}/publication/state")
        );
        assert_eq!(
            super::snapshots_path(WORK),
            format!("/api/v1/works/{WORK}/snapshots")
        );
        assert_eq!(
            super::request_public_path(WORK),
            format!("/api/v1/works/{WORK}/publication/request-public")
        );
        assert_eq!(
            super::set_private_path(WORK),
            format!("/api/v1/works/{WORK}/publication/set-private")
        );
        assert_eq!(
            super::delete_work_path(WORK),
            format!("/api/v1/works/{WORK}/delete")
        );
        for hostile in ["../x?y=1#z", "a/b", "a b", "%2e%2e", "ế?"] {
            for path in [
                super::publication_state_path(hostile),
                super::snapshots_path(hostile),
                super::request_public_path(hostile),
                super::set_private_path(hostile),
                super::delete_work_path(hostile),
            ] {
                let parts = path.trim_start_matches("/api/v1/works/");
                let (id, _) = parts.split_once('/').expect("a segment then the tail");
                assert!(
                    id.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'%' || b == b'-' || b == b'_'),
                    "{hostile} -> {path}"
                );
                assert!(!path.contains(['?', '#', ' ']), "{path}");
            }
        }
    }

    /// Publication/appeal commands and the private reads that reconcile their outcomes are bounded.
    #[test]
    fn every_publication_call_ends_by_deadline() {
        for path in [
            super::publication_state_path(WORK),
            super::author_work_review_path(WORK),
            super::file_appeal_path(WORK, "r"),
            super::snapshots_path(WORK),
            super::request_public_path(WORK),
            super::set_private_path(WORK),
            super::delete_work_path(WORK),
        ] {
            assert!(super::bounded(&path), "{path} has no deadline");
        }
        // The hostile ID cannot move a command out of its class.
        assert!(super::bounded(&super::snapshots_path("x/snapshots?a")));
        // Public reads keep their own owner (READ-02) and are not bounded here.
        assert!(!super::bounded(&format!(
            "/api/v1/works/{WORK}/publication"
        )));
        assert!(!super::bounded("/api/v1/drafts"));
    }
}

#[cfg(test)]
mod discussion_tests {
    #[test]
    fn opaque_cursors_and_identifiers_cannot_change_query_or_scope() {
        assert_eq!(
            super::discussion_path("work-a", Some("root-b"), None),
            "/api/v1/works/work-a/discussion/roots/root-b/replies"
        );
        assert_eq!(
            super::discussion_path("work", Some("root"), Some("c1.a+b&limit=50?")),
            "/api/v1/works/work/discussion/roots/root/replies?cursor=c1%2Ea%2Bb%26limit%3D50%3F"
        );
        assert_eq!(
            super::discussion_path("../other", None, None),
            "/api/v1/works/%2E%2E%2Fother/discussion"
        );
    }

    #[test]
    fn endorsement_paths_encode_each_identifier_and_keep_the_batch_shape() {
        assert_eq!(
            super::endorsements_path("work", false, &[]),
            "/api/v1/works/work/endorsements"
        );
        assert_eq!(
            super::endorsements_path("work", true, &["a-1".into(), "b,2&x=1".into()]),
            "/api/v1/works/work/endorsements/me?comment_ids=a-1,b%2C2%26x%3D1"
        );
        assert_eq!(
            super::endorsement_path("../w", None),
            "/api/v1/works/%2E%2E%2Fw/endorsement/me"
        );
        assert_eq!(
            super::endorsement_path("w", Some("c/1")),
            "/api/v1/works/w/discussion/comments/c%2F1/endorsement/me"
        );
    }
}

#[cfg(test)]
mod separated_discussion_paths {
    #[test]
    fn public_and_own_cursor_queries_cannot_inject_each_other_or_exceed_a_batch() {
        assert_eq!(
            super::public_discussion_path("../work", Some("r/1"), Some("c1.+&ids=x")),
            "/api/v1/works/%2E%2E%2Fwork/discussion/public/roots/r%2F1/replies?cursor=c1%2E%2B%26ids%3Dx"
        );
        assert_eq!(
            super::own_comments_path("w", Some("o1.+&limit=50"), None),
            "/api/v1/works/w/discussion/me?cursor=o1%2E%2B%26limit%3D50"
        );
        assert_eq!(
            super::own_comments_path("w", None, Some(&["a,b".into(), "c&cursor=x".into()])),
            "/api/v1/works/w/discussion/me?ids=a%2Cb,c%26cursor%3Dx"
        );
    }
}

pub(crate) fn author_resource(
    name: String,
    cursor: Option<String>,
    version: ReadSignal<u64>,
) -> Resource<(u64, Result<crate::contract::AuthorResolution, LoadError>)> {
    #[cfg(feature = "ssr")]
    {
        let port = use_context::<crate::server::SharedPublicReads>();
        Resource::new(
            move || version.get(),
            move |generation| {
                let port = port.clone();
                let name = name.clone();
                let cursor = cursor.clone();
                async move {
                    let result = match port {
                        Some(port) => port.author(name, cursor).await,
                        None => Err(LoadError::Unavailable),
                    };
                    (generation, result)
                }
            },
        )
    }
    #[cfg(not(feature = "ssr"))]
    {
        let mut path = format!(
            "/api/v1/authors/{}",
            percent_encoding::utf8_percent_encode(&name, &DISCUSSION_ID)
        );
        if let Some(cursor) = cursor {
            path.push_str("?cursor=");
            path.push_str(
                &percent_encoding::utf8_percent_encode(&cursor, &DISCUSSION_ID).to_string(),
            );
        }
        Resource::new(
            move || version.get(),
            move |generation| {
                let path = path.clone();
                browser(async move { (generation, author_get(path).await) })
            },
        )
    }
}

/// `GET /authors/{name}` in the negotiated codec, with [`public_get`]'s refusal mapping.
#[cfg(not(feature = "ssr"))]
async fn author_get(path: String) -> Result<crate::contract::AuthorResolution, LoadError> {
    #[cfg(feature = "browser")]
    {
        product_get(
            &crate::contract::proto::operations::PRODUCT_PROFILE_RESOLVE,
            &path,
        )
        .await
        .map_err(public_load_error)
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = path;
        Err(LoadError::Unavailable)
    }
}

#[cfg(feature = "browser")]
pub(crate) async fn load_own_profile() -> Result<crate::contract::profile::OwnProfile, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_PROFILE_OWN,
        "/api/v1/me/profile",
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn save_profile(
    request: &crate::contract::profile::SaveProfile,
) -> Result<crate::contract::profile::OwnProfile, ApiError> {
    product_send(
        &crate::contract::proto::operations::PRODUCT_PROFILE_SAVE,
        "/api/v1/me/profile",
        request,
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn load_avatar_catalogue()
-> Result<Vec<crate::contract::profile::AvatarChoice>, ApiError> {
    product_get::<crate::contract::proto::AvatarCatalogue>(
        &crate::contract::proto::operations::PRODUCT_PROFILE_CATALOGUE,
        "/api/v1/me/profile/avatar/catalogue",
    )
    .await
    .map(|catalogue| catalogue.0)
}

#[cfg(feature = "browser")]
pub(crate) async fn save_avatar(
    command: &crate::contract::profile::SaveAvatar,
) -> Result<crate::contract::profile::AvatarReceipt, ApiError> {
    product_send(
        &crate::contract::proto::operations::PRODUCT_PROFILE_WRITE_AVATAR,
        "/api/v1/me/profile/avatar",
        command,
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn load_avatar_receipt(
    command_id: &str,
) -> Result<crate::contract::profile::AvatarReceipt, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_PROFILE_RECEIPT,
        &format!(
            "/api/v1/me/profile/avatar/receipts/{}",
            encode_segment(command_id)
        ),
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn load_own_handle() -> Result<crate::contract::profile::OwnHandle, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_HANDLE_OWN,
        "/api/v1/me/handle",
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn save_handle(
    command: &crate::contract::profile::HandleCommand,
) -> Result<crate::contract::profile::HandleReceipt, ApiError> {
    product_send(
        &crate::contract::proto::operations::PRODUCT_HANDLE_WRITE,
        "/api/v1/me/handle",
        command,
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn load_handle_receipt(
    command_id: &str,
) -> Result<crate::contract::profile::HandleReceipt, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_HANDLE_RECEIPT,
        &format!("/api/v1/me/handle/receipts/{}", encode_segment(command_id)),
    )
    .await
}

fn encode_segment(value: &str) -> String {
    percent_encoding::utf8_percent_encode(value, &DISCUSSION_ID).to_string()
}

pub fn author_relationships_path(
    handle: &str,
    direction: crate::contract::follow::FollowDirection,
    cursor: Option<&str>,
) -> String {
    let mut path = format!(
        "/api/v1/authors/{}/{}",
        encode_segment(handle),
        direction.api_segment()
    );
    if let Some(cursor) = cursor {
        path.push_str("?cursor=");
        path.push_str(&encode_segment(cursor));
    }
    path
}

pub fn viewer_relationship_path(handle: &str) -> String {
    format!("/api/v1/authors/{}/relationship/me", encode_segment(handle))
}

pub fn follow_receipt_path(command_id: &str) -> String {
    format!("/api/v1/me/follows/receipts/{}", encode_segment(command_id))
}

pub fn own_relationships_path(
    direction: crate::contract::follow::FollowDirection,
    cursor: Option<&str>,
) -> String {
    let mut path = format!("/api/v1/me/relationships/{}", direction.api_segment());
    if let Some(cursor) = cursor {
        path.push_str("?cursor=");
        path.push_str(&encode_segment(cursor));
    }
    path
}

pub fn follow_membership_path(handles: &[String]) -> String {
    let encoded: Vec<String> = handles.iter().map(|h| encode_segment(h)).collect();
    format!(
        "/api/v1/me/follows/membership?handles={}",
        encoded.join(",")
    )
}

pub(crate) fn author_relationships_resource(
    name: String,
    direction: crate::contract::follow::FollowDirection,
    cursor: Option<String>,
    version: ReadSignal<u64>,
) -> Resource<(
    u64,
    Result<crate::contract::follow::AuthorRelationshipsLoad, LoadError>,
)> {
    #[cfg(feature = "ssr")]
    {
        let port = use_context::<crate::server::SharedPublicReads>();
        Resource::new(
            move || version.get(),
            move |generation| {
                let port = port.clone();
                let name = name.clone();
                let cursor = cursor.clone();
                async move {
                    let result = match port {
                        Some(port) => port.author_relationships(name, direction, cursor).await,
                        None => Err(LoadError::Unavailable),
                    };
                    (generation, result)
                }
            },
        )
    }
    #[cfg(not(feature = "ssr"))]
    {
        let path = if direction == crate::contract::follow::FollowDirection::Followers {
            let encoded_handle = encode_segment(&name);
            let query = cursor
                .as_deref()
                .map(|c| format!("cursor={}", encode_segment(c)));
            wire::TypedCall::new(
                &crate::contract::proto::operations::PRODUCT_FOLLOW_PUBLIC_FOLLOWERS,
                wire::WireCodec::Protobuf,
            )
            .build_path(&[("name", &encoded_handle)], query.as_deref())
        } else {
            author_relationships_path(&name, direction, cursor.as_deref())
        };
        Resource::new(
            move || version.get(),
            move |generation| {
                let path = path.clone();
                browser(async move {
                    #[cfg(feature = "browser")]
                    {
                        let result = match if direction
                            == crate::contract::follow::FollowDirection::Followers
                        {
                            let call = wire::TypedCall::new(
                                &crate::contract::proto::operations::PRODUCT_FOLLOW_PUBLIC_FOLLOWERS,
                                api_codec(),
                            );
                            http::typed_get::<
                                crate::contract::follow::PublicRelationshipList,
                                crate::contract::proto::follow_pb::PublicRelationshipListResponse,
                            >(call, &path)
                            .await
                        } else {
                            product_get::<crate::contract::follow::PublicRelationshipList>(
                                &crate::contract::proto::operations::PRODUCT_FOLLOW_PUBLIC_FOLLOWING,
                                &path,
                            )
                            .await
                        } {
                            Ok(list) => Ok(list.into()),
                            Err(ApiError::RelationshipListPrivate) => {
                                Ok(crate::contract::follow::AuthorRelationshipsLoad::Private)
                            }
                            Err(ApiError::ProfileGone) => {
                                Ok(crate::contract::follow::AuthorRelationshipsLoad::Gone)
                            }
                            Err(ApiError::NotFound) => {
                                Ok(crate::contract::follow::AuthorRelationshipsLoad::Missing)
                            }
                            Err(ApiError::Invalid { field }) => {
                                Err(LoadError::Invalid(crate::freshness::classify_rejection(
                                    422,
                                    Some("validation_failed"),
                                    field.as_deref(),
                                )))
                            }
                            Err(_) => Err(LoadError::Unavailable),
                        };
                        (generation, result)
                    }
                    #[cfg(not(feature = "browser"))]
                    {
                        let _ = &path;
                        (generation, Err(LoadError::Unavailable))
                    }
                })
            },
        )
    }
}

#[cfg(feature = "browser")]
pub(crate) async fn load_viewer_relationship(
    handle: &str,
) -> Result<crate::contract::follow::ViewerRelationship, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_FOLLOW_VIEWER_RELATIONSHIP,
        &viewer_relationship_path(handle),
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn set_follow(
    handle: &str,
    request: &crate::contract::follow::SetFollowRequest,
) -> Result<crate::contract::follow::SetFollowResponse, ApiError> {
    let call = wire::TypedCall::new(
        &crate::contract::proto::operations::PRODUCT_FOLLOW_SET_FOLLOW,
        api_codec(),
    );
    let encoded_handle = encode_segment(handle);
    let path = call.build_path(&[("name", &encoded_handle)], None);
    http::typed_send::<
        crate::contract::follow::SetFollowRequest,
        crate::contract::proto::follow_pb::SetFollowRequest,
        crate::contract::follow::SetFollowResponse,
        crate::contract::proto::follow_pb::SetFollowResponse,
    >(call, &path, request, |r| {
        crate::contract::proto::follow_pb::SetFollowRequest::from(r)
    })
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn load_follow_receipt(
    command_id: &str,
) -> Result<crate::contract::follow::FollowReceipt, ApiError> {
    product_get(
        &crate::contract::proto::operations::PRODUCT_FOLLOW_RECEIPT,
        &follow_receipt_path(command_id),
    )
    .await
}

#[cfg(feature = "browser")]
pub(crate) async fn load_public_relationships(
    handle: &str,
    direction: crate::contract::follow::FollowDirection,
    cursor: Option<&str>,
) -> Result<crate::contract::follow::PublicRelationshipList, ApiError> {
    if direction == crate::contract::follow::FollowDirection::Followers {
        let call = wire::TypedCall::new(
            &crate::contract::proto::operations::PRODUCT_FOLLOW_PUBLIC_FOLLOWERS,
            api_codec(),
        );
        let encoded_handle = encode_segment(handle);
        let query = cursor.map(|c| format!("cursor={}", encode_segment(c)));
        let path = call.build_path(&[("name", &encoded_handle)], query.as_deref());
        http::typed_get::<
            crate::contract::follow::PublicRelationshipList,
            crate::contract::proto::follow_pb::PublicRelationshipListResponse,
        >(call, &path)
        .await
    } else {
        product_get(
            &crate::contract::proto::operations::PRODUCT_FOLLOW_PUBLIC_FOLLOWING,
            &author_relationships_path(handle, direction, cursor),
        )
        .await
    }
}

#[cfg(feature = "browser")]
pub(crate) async fn load_own_relationships(
    direction: crate::contract::follow::FollowDirection,
    cursor: Option<&str>,
) -> Result<crate::contract::follow::OwnRelationshipList, ApiError> {
    let meta = if direction == crate::contract::follow::FollowDirection::Followers {
        &crate::contract::proto::operations::PRODUCT_FOLLOW_OWN_FOLLOWERS
    } else {
        &crate::contract::proto::operations::PRODUCT_FOLLOW_OWN_FOLLOWING
    };
    product_get(meta, &own_relationships_path(direction, cursor)).await
}

#[cfg(feature = "browser")]
pub(crate) async fn load_author_relationships_summary(
    handle: &str,
) -> Result<crate::contract::follow::PublicRelationships, ApiError> {
    let path = format!("/api/v1/authors/{}", encode_segment(handle));
    match product_get::<crate::contract::AuthorResolution>(
        &crate::contract::proto::operations::PRODUCT_PROFILE_RESOLVE,
        &path,
    )
    .await?
    {
        crate::contract::AuthorResolution::Current {
            author,
            relationships,
            ..
        } if author.handle == handle && author.valid_href().is_some() => Ok(*relationships),
        crate::contract::AuthorResolution::Gone => Err(ApiError::ProfileGone),
        crate::contract::AuthorResolution::Missing
        | crate::contract::AuthorResolution::Current { .. }
        | crate::contract::AuthorResolution::Alias { .. } => Err(ApiError::NotFound),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewSendOutcome {
    Done,
    Stop,
    Retry,
}

pub fn classify_view_status(status: u16) -> ViewSendOutcome {
    match status {
        200..=299 => ViewSendOutcome::Done,
        400..=499 => ViewSendOutcome::Stop,
        _ => ViewSendOutcome::Retry,
    }
}

pub fn work_view_path(work_id: &str) -> String {
    format!("/api/v1/works/{}/views", encode_segment(work_id))
}

#[cfg(feature = "browser")]
#[derive(Serialize)]
struct RecordWorkViewBody<'a> {
    event_id: &'a str,
}

#[cfg(feature = "browser")]
pub(crate) async fn record_work_view(work_id: &str, event_id: &str) -> ViewSendOutcome {
    http::post_no_content(&work_view_path(work_id), &RecordWorkViewBody { event_id }).await
}

#[cfg(test)]
mod follow_path_tests {
    use super::*;
    use crate::contract::follow::FollowDirection;

    #[test]
    fn follow_paths_encode_segments_and_cursors() {
        assert_eq!(
            author_relationships_path("an-may", FollowDirection::Followers, None),
            "/api/v1/authors/an-may/followers"
        );
        assert_eq!(
            author_relationships_path("../x", FollowDirection::Following, Some("c+1&a=b")),
            "/api/v1/authors/%2E%2E%2Fx/following?cursor=c%2B1%26a%3Db"
        );
        assert_eq!(
            viewer_relationship_path("an-may"),
            "/api/v1/authors/an-may/relationship/me"
        );
        assert_eq!(
            follow_receipt_path("0192f3a1-0000-7000-8000-000000000294"),
            "/api/v1/me/follows/receipts/0192f3a1-0000-7000-8000-000000000294"
        );
        assert_eq!(
            own_relationships_path(FollowDirection::Followers, Some("next")),
            "/api/v1/me/relationships/followers?cursor=next"
        );
        assert_eq!(
            follow_membership_path(&["an-may".into(), "binh-yen".into()]),
            "/api/v1/me/follows/membership?handles=an-may,binh-yen"
        );
    }
}
