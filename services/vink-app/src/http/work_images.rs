//! Private image upload into a saved draft (WR-08, #1215): reserve with a small Protobuf or JSON
//! command, then send the raw bytes to the reserved asset. Session, `Origin`, ownership and quota
//! are settled before the first image byte is read.
//!
//! The author reads an image back from the same address (#1216) while the draft links it. Every
//! request decides that right anew, before a `304` as much as before a byte.

use axum::Router;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, FromRequestParts, Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use tower_http::set_header::SetResponseHeaderLayer;

use super::auth::staff::StaffAdmin;
use super::wire::{FromProto, ToProto, WireBody, WireBodyRejection, Wired, required};
use super::{Actor, ApiError, AppState, api, proto::writing_pb};
use crate::application::work_images::{
    ImageReceipt, ImageReceiver, ReceivedImage, ReserveImage, WorkImageError,
};
use crate::domain::ids::{AppealId, AssetId, CaseId, PrincipalId, RevisionId, WorkId};
use crate::domain::moderation::authority::ReviewActor;
use crate::domain::work_image::{DeclaredImage, ImageFacts, LinkedImage, Refusal, Rejection};
use crate::media::LoadError;

/// The reservation carries no image: a key, a type, a length and a digest.
pub const MAX_RESERVE_BODY_BYTES: usize = 4096;

/// When to try again after the App had no room for another image.
const BUSY_RETRY_SECONDS: u32 = 2;

/// Refusals of an image upload. Clients branch on `code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageRefusal {
    TypeUnsupported,
    TooLarge,
    Unreadable,
    ContentMismatch,
    KeyReused,
    QuotaExceeded,
    Closed,
    Busy,
    TimedOut,
}

impl ImageRefusal {
    pub const fn status(self) -> StatusCode {
        match self {
            Self::TypeUnsupported => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::Unreadable | Self::ContentMismatch | Self::KeyReused => {
                StatusCode::UNPROCESSABLE_ENTITY
            }
            Self::QuotaExceeded | Self::Closed => StatusCode::CONFLICT,
            Self::Busy => StatusCode::SERVICE_UNAVAILABLE,
            Self::TimedOut => StatusCode::REQUEST_TIMEOUT,
        }
    }

    /// `(code, message, field)`.
    pub const fn describe(self) -> (&'static str, &'static str, Option<&'static str>) {
        match self {
            Self::TypeUnsupported => (
                "image_type_unsupported",
                "only still JPEG, PNG and WebP images are accepted",
                Some("mime"),
            ),
            Self::TooLarge => (
                "image_too_large",
                "the image is over the size limit",
                Some("bytes"),
            ),
            Self::Unreadable => (
                "image_unreadable",
                "the image is damaged or incomplete",
                None,
            ),
            Self::ContentMismatch => (
                "image_content_mismatch",
                "the body is not the declared image; nothing was stored",
                Some("body"),
            ),
            Self::KeyReused => (
                "idempotency_key_reused",
                "command_key was already used for a different image; nothing was written",
                Some("command_key"),
            ),
            Self::QuotaExceeded => (
                "image_quota_exceeded",
                "the author or the work has no room for this image",
                None,
            ),
            Self::Closed => (
                "image_upload_closed",
                "this upload no longer accepts bytes; reserve it again",
                None,
            ),
            Self::Busy => (
                "image_upload_busy",
                "too many images are being uploaded; try again later",
                None,
            ),
            Self::TimedOut => (
                "image_upload_timeout",
                "the image did not arrive in time; nothing was stored",
                None,
            ),
        }
    }

    pub const fn retry_after_seconds(self) -> Option<u32> {
        match self {
            Self::Busy => Some(BUSY_RETRY_SECONDS),
            _ => None,
        }
    }
}

impl From<Refusal> for ImageRefusal {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::KeyReused => Self::KeyReused,
            Refusal::ImageTooLarge | Refusal::Rejected(Rejection::TooLarge) => Self::TooLarge,
            Refusal::Rejected(Rejection::UnsupportedType) => Self::TypeUnsupported,
            Refusal::Rejected(Rejection::Unreadable) => Self::Unreadable,
            Refusal::QuotaExceeded => Self::QuotaExceeded,
            Refusal::TooManyInFlight => Self::Busy,
            Refusal::Closed => Self::Closed,
        }
    }
}

impl From<WorkImageError> for ApiError {
    fn from(error: WorkImageError) -> Self {
        match error {
            WorkImageError::Unauthenticated => Self::Unauthenticated,
            WorkImageError::Suspended => Self::PrincipalSuspended,
            WorkImageError::NotFound => Self::NotFound,
            WorkImageError::Invalid { field, message } => Self::Validation {
                field,
                message: message.into(),
            },
            WorkImageError::Refused(refusal) => Self::Image(refusal.into()),
            WorkImageError::TooManyBytes => Self::PayloadTooLarge,
            WorkImageError::ContentMismatch => Self::Image(ImageRefusal::ContentMismatch),
            WorkImageError::Busy => Self::Image(ImageRefusal::Busy),
            WorkImageError::Unavailable => Self::DependencyUnavailable,
            WorkImageError::Internal => Self::Internal,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveImageRequest {
    pub command_key: String,
    pub mime: String,
    pub bytes: u64,
    pub sha256: String,
}

impl FromProto for ReserveImageRequest {
    type Proto = writing_pb::ReserveDraftImageRequest;
    fn from_proto(pb: Self::Proto) -> Result<Self, ApiError> {
        Ok(Self {
            command_key: required(pb.command_key, "command_key")?,
            mime: required(pb.mime, "mime")?,
            bytes: required(pb.bytes, "bytes")?,
            sha256: required(pb.sha256, "sha256")?,
        })
    }
}

/// The receipt, and one linked image of a draft. It carries no storage key, URL, digest or file
/// name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DraftImage {
    pub asset_id: String,
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<StoredImage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StoredImage {
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

impl DraftImage {
    fn new(asset: AssetId, ready: Option<ImageFacts>) -> Self {
        match ready {
            Some(facts) => Self::from(&LinkedImage {
                asset,
                bytes: facts.bytes,
                width: facts.width,
                height: facts.height,
            }),
            None => Self {
                asset_id: asset.to_string(),
                state: "awaiting_bytes",
                image: None,
            },
        }
    }
}

impl From<&LinkedImage> for DraftImage {
    fn from(image: &LinkedImage) -> Self {
        Self {
            asset_id: image.asset.to_string(),
            state: "ready",
            image: Some(StoredImage {
                mime: vink_media::image::NORMALIZED_MIME,
                width: image.width,
                height: image.height,
                bytes: image.bytes,
            }),
        }
    }
}

impl From<ImageReceipt> for DraftImage {
    fn from(receipt: ImageReceipt) -> Self {
        Self::new(receipt.asset, Some(receipt.facts))
    }
}

impl ToProto for DraftImage {
    type Proto = writing_pb::DraftImage;
    fn to_proto(&self) -> Self::Proto {
        writing_pb::DraftImage {
            asset_id: self.asset_id.clone(),
            state: self.state.into(),
            image: self.image.as_ref().map(|image| writing_pb::StoredImage {
                mime: image.mime.into(),
                width: image.width,
                height: image.height,
                bytes: image.bytes,
            }),
        }
    }
}

pub(super) fn routes(uploads: bool, reads: bool) -> Router<AppState> {
    // When disabled, neither resolve Identity nor extract the reservation body.
    let (reserve_route, receive_route) = if uploads {
        (
            post(reserve).layer(DefaultBodyLimit::max(MAX_RESERVE_BODY_BYTES)),
            put(receive),
        )
    } else {
        (
            post(|| async { ApiError::NotFound }),
            put(|| async { ApiError::NotFound }),
        )
    };
    let read_route = if reads {
        get(read_image)
    } else {
        get(|| async { ApiError::NotFound })
    };
    let negotiated = || middleware::from_fn(super::wire::negotiate);
    Router::new()
        .route(
            "/works/{work_id}/reader/{revision_id}/images/{asset_id}/content",
            get(reader_image).route_layer(middleware::from_fn(super::wire::negotiate_refusals)),
        )
        .route(
            "/works/{work_id}/revisions/{revision_id}/images/{asset_id}/content",
            get(submitted_image).route_layer(middleware::from_fn(super::wire::negotiate_refusals)),
        )
        .route(
            "/drafts/{work_id}/images",
            reserve_route.route_layer(negotiated()),
        )
        .route(
            "/drafts/{work_id}/images/{asset_id}/content",
            receive_route.route_layer(negotiated()).merge(
                read_route.route_layer(middleware::from_fn(super::wire::negotiate_refusals)),
            ),
        )
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        ))
}

async fn reserve(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(raw): Path<String>,
    body: Result<WireBody<ReserveImageRequest>, WireBodyRejection>,
) -> Result<(StatusCode, Wired<DraftImage>), ApiError> {
    let media = state.media.as_ref().ok_or(ApiError::NotFound)?;
    let owner = actor.ok_or(ApiError::Unauthenticated)?;
    let work = api::work_id(&raw)?;
    let request = api::wire_body(body)?;
    let reservation = state
        .vink
        .reserve_work_image(
            Some(owner),
            work,
            ReserveImage {
                command_key: request.command_key,
                mime: request.mime,
                bytes: request.bytes,
                sha256: request.sha256,
            },
            &media.limits,
        )
        .await?;
    let status = if reservation.created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((
        status,
        Wired(DraftImage::new(reservation.asset, reservation.ready)),
    ))
}

async fn receive(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path((work, asset)): Path<(String, String)>,
    request: Request,
) -> Result<Wired<DraftImage>, ApiError> {
    let media = state.media.as_ref().ok_or(ApiError::NotFound)?;
    let owner = actor.ok_or(ApiError::Unauthenticated)?;
    let work = api::work_id(&work)?;
    let asset = AssetId::parse(&asset).ok_or(ApiError::NotFound)?;
    let upload = state.vink.open_work_image(Some(owner), work, asset).await?;
    let declared = upload.declared();
    check_framing(request.headers(), &declared)?;
    let seat = media
        .enter(owner)
        .ok_or(ApiError::Image(ImageRefusal::Busy))?;
    let image = tokio::time::timeout(media.body_deadline, read(request, declared))
        .await
        .map_err(|_| ApiError::Image(ImageRefusal::TimedOut))??;
    let receipt = state
        .vink
        .finish_work_image(upload, image, &seat, &media.limits)
        .await?;
    Ok(Wired(receipt.into()))
}

/// Each entrance has its own credentials and the same scope as its text projection.
/// In particular, a case id is never a capability or a way to read an arbitrary revision.
#[derive(Clone, Copy)]
pub(super) enum ReadScope {
    Author(PrincipalId, WorkId, RevisionId),
    Case(ReviewActor, CaseId),
    Appeal(PrincipalId, AppealId),
}

impl ReadScope {
    async fn target(
        self,
        state: &AppState,
    ) -> Result<crate::application::work_images::RevisionImages, ApiError> {
        let store = state.vink.store();
        match self {
            Self::Author(owner, work, revision) => Ok(store
                .author_submitted_revision(owner, work, revision)
                .await?
                .ok_or(ApiError::NotFound)?
                .images),
            Self::Case(actor, id) => {
                let (case, _) =
                    crate::persistence::moderation::get_case_detail(store.pool(), actor, id)
                        .await?;
                Ok(case.images)
            }
            Self::Appeal(actor, id) => {
                let (_, _, _, images) =
                    crate::persistence::appeals::detail(store.pool(), actor, id).await?;
                Ok(images)
            }
        }
    }

    pub(super) async fn read(
        self,
        state: AppState,
        raw: &str,
        request: Request,
    ) -> Result<Response, ApiError> {
        let files = state.image_files.as_ref().ok_or(ApiError::NotFound)?;
        let asset = AssetId::parse(raw).ok_or(ApiError::NotFound)?;
        let target = self.target(&state).await?;
        let image = target.image(asset).ok_or(ApiError::NotFound)?;
        let (mut parts, _) = request.into_parts();
        // Do not hold a database lock across storage I/O. Refresh both the credential
        // and the exact target afterwards. Never return 304 for a private snapshot.
        let bytes = files.load(image).await.map_err(|error| match error {
            LoadError::Unavailable => ApiError::DependencyUnavailable,
            LoadError::Lost => ApiError::Internal,
        })?;
        match self {
            Self::Author(actor, ..) | Self::Case(ReviewActor::Moderator(actor), _) => {
                if Actor::from_request_parts(&mut parts, &state).await?.0 != Some(actor) {
                    return Err(ApiError::Unauthenticated);
                }
            }
            Self::Appeal(actor, _) | Self::Case(ReviewActor::Admin(actor), _) => {
                parts.extensions.remove::<StaffAdmin>();
                if StaffAdmin::from_request_parts(&mut parts, &state)
                    .await?
                    .principal
                    != actor
                {
                    return Err(ApiError::StaffIneligible);
                }
            }
        }
        if self.target(&state).await? != target {
            return Err(ApiError::NotFound);
        }
        Ok((
            [
                (header::CONTENT_TYPE, vink_media::image::NORMALIZED_MIME),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                (
                    header::HeaderName::from_static("cross-origin-resource-policy"),
                    "same-origin",
                ),
            ],
            Body::from(bytes),
        )
            .into_response())
    }
}

/// No credentials. GET, HEAD and conditional reads all go through the current
/// public pointer. Keep this under the same private, no-store layer as the other images.
async fn reader_image(
    State(state): State<AppState>,
    Path((work, revision, asset)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let files = state.image_files.as_ref().ok_or(ApiError::NotFound)?;
    let work = api::work_id(&work)?;
    let revision = RevisionId::parse(&revision).ok_or(ApiError::NotFound)?;
    let asset = AssetId::parse(&asset).ok_or(ApiError::NotFound)?;
    let store = state.vink.store();
    let image = store
        .reader_image(work, revision, asset)
        .await?
        .ok_or(ApiError::NotFound)?;
    let tag = format!("{revision}-{asset}");
    let mut response = if super::conditional::holds(&headers, &tag) {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        // The store may be slow. Recheck after I/O, without holding any SQL locks.
        let bytes = files.load(image).await;
        if store.reader_image(work, revision, asset).await? != Some(image) {
            return Err(ApiError::NotFound);
        }
        let bytes = bytes.map_err(|_| ApiError::DependencyUnavailable)?;
        (
            [(header::CONTENT_TYPE, vink_media::image::NORMALIZED_MIME)],
            Body::from(bytes),
        )
            .into_response()
    };
    let headers = response.headers_mut();
    headers.insert(
        header::ETAG,
        HeaderValue::try_from(format!(r#""{tag}""#)).map_err(|_| ApiError::Internal)?,
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    Ok(response)
}

async fn submitted_image(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path((work, revision, asset)): Path<(String, String, String)>,
    request: Request,
) -> Result<Response, ApiError> {
    ReadScope::Author(
        actor.ok_or(ApiError::Unauthenticated)?,
        api::work_id(&work)?,
        RevisionId::parse(&revision).ok_or(ApiError::NotFound)?,
    )
    .read(state, &asset, request)
    .await
}

/// The bytes of one linked image, for the author of the draft only. Nothing here is a shared or
/// lasting address: the answer is never stored, and the same URL is refused as soon as the image
/// leaves the draft.
async fn read_image(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path((work, asset)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let files = state.image_files.as_ref().ok_or(ApiError::NotFound)?;
    let owner = actor.ok_or(ApiError::Unauthenticated)?;
    let work = api::work_id(&work)?;
    let asset = AssetId::parse(&asset).ok_or(ApiError::NotFound)?;
    let image = state.vink.draft_image(Some(owner), work, asset).await?;
    // An asset is one immutable image, so its public ID is its validator. The digest stays inside.
    let tag = asset.to_string();
    let etag = HeaderValue::try_from(format!("\"{tag}\"")).map_err(|_| ApiError::Internal)?;
    let mut response = if super::conditional::holds(&headers, &tag) {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let bytes = files.load(image).await.map_err(|error| match error {
            LoadError::Unavailable => ApiError::DependencyUnavailable,
            LoadError::Lost => ApiError::Internal,
        })?;
        let mut response = Body::from(bytes).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(vink_media::image::NORMALIZED_MIME),
        );
        response
    };
    let headers = response.headers_mut();
    headers.insert(header::ETAG, etag);
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    // Another site can neither embed nor probe a private image with the author's cookie.
    headers.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    Ok(response)
}

/// What the headers already contradict is refused without reading the body. A body without
/// `Content-Length` is bounded while it is read.
fn check_framing(headers: &HeaderMap, declared: &DeclaredImage) -> Result<(), ApiError> {
    let mut types = headers.get_all(header::CONTENT_TYPE).iter();
    let typed = types.next().is_some_and(|value| {
        value
            .as_bytes()
            .eq_ignore_ascii_case(declared.mime.as_str().as_bytes())
    });
    if !typed || types.next().is_some() {
        return Err(ApiError::UnsupportedMediaType);
    }
    let Some(length) = headers.get(header::CONTENT_LENGTH) else {
        return Ok(());
    };
    match length.to_str().ok().and_then(|raw| raw.parse::<u64>().ok()) {
        Some(length) if length == declared.bytes => Ok(()),
        Some(length) if length > declared.bytes => Err(ApiError::PayloadTooLarge),
        _ => Err(ApiError::Image(ImageRefusal::ContentMismatch)),
    }
}

async fn read(request: Request, declared: DeclaredImage) -> Result<ReceivedImage, ApiError> {
    let mut body = request.into_body();
    let mut receiver = ImageReceiver::new(declared);
    while let Some(frame) = body.frame().await {
        // The connection broke: the client retries with the same reservation.
        let frame = frame.map_err(|_| ApiError::Image(ImageRefusal::ContentMismatch))?;
        if let Some(chunk) = frame.data_ref() {
            receiver.push(chunk)?;
        }
    }
    Ok(receiver.finish()?)
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    use super::*;
    use crate::domain::ids::PrincipalId;
    use crate::domain::work_image::{Sha256Digest, SourceMime, UploadLimits};
    use crate::http::proto_fixtures::{assert_error, assert_pair, json_fixture, request};

    const ORIGIN: &str = "http://127.0.0.1:3000";
    const AUTHOR: &str = "11111111-1111-4111-8111-111111111111";
    const CONTENT: &str = "/api/v1/drafts/33333333-3333-4333-8333-333333333333/images/019b8000-0000-7000-8000-000000000001/content";
    const RESERVE: &str = "/api/v1/drafts/33333333-3333-4333-8333-333333333333/images";

    #[test]
    fn both_codecs_share_the_image_contract() {
        let asset = AssetId::parse("019b8000-0000-7000-8000-000000000001").unwrap();
        assert_pair(
            "draft.image.awaiting.json",
            "draft.image.awaiting.pb",
            &DraftImage::new(asset, None),
        );
        let ready = DraftImage::from(ImageReceipt {
            asset,
            facts: ImageFacts {
                bytes: 100_452,
                width: 1240,
                height: 1754,
                digest: Sha256Digest([7; 32]),
            },
        });
        assert_pair("draft.image.ready.json", "draft.image.ready.pb", &ready);

        let json: ReserveImageRequest =
            serde_json::from_value(json_fixture("draft.image.reserve.request.json")).unwrap();
        let proto: ReserveImageRequest = request(
            "draft.image.reserve.request.pb",
            writing_pb::ReserveDraftImageRequest {
                command_key: Some(json.command_key.clone()),
                mime: Some(json.mime.clone()),
                bytes: Some(json.bytes),
                sha256: Some(json.sha256.clone()),
            },
        );
        assert_eq!(proto, json);
        let missing = ReserveImageRequest::from_proto(writing_pb::ReserveDraftImageRequest {
            bytes: None,
            command_key: Some(json.command_key),
            mime: Some(json.mime),
            sha256: Some(json.sha256),
        });
        assert!(matches!(
            missing,
            Err(ApiError::Validation { field: "bytes", .. })
        ));
        // A file name or any other extra fact has no place in the command.
        let mut named = json_fixture("draft.image.reserve.request.json");
        named["file_name"] = "Ảnh nhà.png".into();
        assert!(serde_json::from_value::<ReserveImageRequest>(named).is_err());
    }

    #[test]
    fn every_refusal_has_one_fixture_and_status() {
        for (name, refusal, status) in [
            ("image_type_unsupported", ImageRefusal::TypeUnsupported, 415),
            ("image_too_large", ImageRefusal::TooLarge, 413),
            ("image_unreadable", ImageRefusal::Unreadable, 422),
            ("image_content_mismatch", ImageRefusal::ContentMismatch, 422),
            ("image_key_reused", ImageRefusal::KeyReused, 422),
            ("image_quota_exceeded", ImageRefusal::QuotaExceeded, 409),
            ("image_upload_closed", ImageRefusal::Closed, 409),
            ("image_upload_busy", ImageRefusal::Busy, 503),
            ("image_upload_timeout", ImageRefusal::TimedOut, 408),
        ] {
            let error = ApiError::Image(refusal);
            assert_eq!(error.status().as_u16(), status, "{name}");
            assert_eq!(
                error.retry_after_seconds().is_some(),
                refusal == ImageRefusal::Busy,
                "{name}"
            );
            assert_error(&format!("error.{name}.pb"), error);
        }
        let asset = AssetId::parse("019b8000-0000-7000-8000-000000000002").unwrap();
        for (name, error) in [
            (
                "image_reference_unusable",
                ApiError::ImageReferenceUnusable {
                    assets: vec![asset],
                },
            ),
            ("images_not_reviewable", ApiError::ImagesNotReviewable),
        ] {
            assert_eq!(error.status().as_u16(), 422, "{name}");
            assert_error(&format!("error.{name}.pb"), error);
        }
    }

    #[test]
    fn contradicting_headers_are_refused_before_the_body() {
        let declared = DeclaredImage {
            mime: SourceMime::Png,
            bytes: 10,
            digest: Sha256Digest([0; 32]),
        };
        let check = |pairs: &[(header::HeaderName, &str)]| {
            let mut headers = HeaderMap::new();
            for (name, value) in pairs {
                headers.append(name.clone(), value.parse().unwrap());
            }
            check_framing(&headers, &declared)
        };
        let png = (header::CONTENT_TYPE, "image/png");
        assert_eq!(check(std::slice::from_ref(&png)), Ok(()), "chunked");
        assert_eq!(
            check(&[png.clone(), (header::CONTENT_LENGTH, "10")]),
            Ok(())
        );
        assert_eq!(
            check(&[png.clone(), (header::CONTENT_LENGTH, "11")]),
            Err(ApiError::PayloadTooLarge)
        );
        assert_eq!(
            check(&[png.clone(), (header::CONTENT_LENGTH, "9")]),
            Err(ApiError::Image(ImageRefusal::ContentMismatch))
        );
        for types in [
            vec![],
            vec![(header::CONTENT_TYPE, "image/webp")],
            vec![png.clone(), png],
        ] {
            assert_eq!(check(&types), Err(ApiError::UnsupportedMediaType));
        }
    }

    /// Reading any image byte in these cases is the failure.
    struct Untouched;

    impl axum::body::HttpBody for Untouched {
        type Data = axum::body::Bytes;
        type Error = std::convert::Infallible;
        fn poll_frame(
            self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Result<hyper::body::Frame<Self::Data>, Self::Error>>> {
            panic!("the image body was read before the request was admitted")
        }
    }

    #[tokio::test]
    async fn admission_is_settled_before_any_image_byte() {
        for (method, path) in [("POST", RESERVE), ("PUT", CONTENT), ("GET", CONTENT)] {
            for (media, signed_in, origin, expected) in [
                // Each path is off until an operator turns it on.
                (false, true, ORIGIN, 404),
                (true, false, ORIGIN, 401),
                // Only a write needs the Product `Origin`; a read answers no other site anyway.
                (
                    true,
                    true,
                    "https://la.example",
                    if method == "GET" { 503 } else { 403 },
                ),
                // Admitted this far, the draft cannot be checked: no answer is guessed.
                (true, true, ORIGIN, 503),
            ] {
                assert_eq!(
                    status(media, signed_in, origin, method, path).await,
                    expected,
                    "{method} media={media} signed_in={signed_in} {origin}"
                );
            }
        }
    }

    struct Author;

    impl crate::identity::IdentityResolver for Author {
        fn resolve<'a>(
            &'a self,
            _: &'a axum::http::request::Parts,
            _: Option<std::net::SocketAddr>,
        ) -> crate::identity::ResolveFuture<'a> {
            let author = PrincipalId::parse(AUTHOR).unwrap();
            Box::pin(std::future::ready(crate::identity::Resolution::Principal(
                author,
            )))
        }
    }

    fn app(signed_in: bool, uploads: bool, reads: bool) -> axum::Router {
        // Nothing listens on port 1: reaching the database answers `503`.
        let pool =
            crate::persistence::lazy_pool("postgres://vink:unused@127.0.0.1:1/vink").unwrap();
        let identity: std::sync::Arc<dyn crate::identity::IdentityResolver> = if signed_in {
            std::sync::Arc::new(Author)
        } else {
            std::sync::Arc::new(crate::identity::NoAuthority)
        };
        let store = std::sync::Arc::new(vink_media::MemoryMediaStore::new());
        let files = reads.then(|| crate::media::ImageFiles::new(store.clone()));
        let media = uploads
            .then(|| crate::media::MediaUploads::with_store(store, UploadLimits::TRIAL).unwrap());
        crate::http::router(
            AppState::new(
                crate::application::Vink::new(crate::persistence::PgStore::new(pool)),
                identity,
                ORIGIN,
                std::path::Path::new("target/site"),
            )
            .with_media_uploads(media)
            .with_image_files(files),
        )
    }

    /// The Editor offers pictures exactly where this App takes them (#1219). Reading stored ones
    /// is not enough.
    #[cfg(feature = "legacy-ssr")]
    #[tokio::test]
    async fn the_desk_page_names_the_trial_only_when_uploads_are_on() {
        use http_body_util::BodyExt as _;
        for (uploads, reads) in [(false, false), (false, true), (true, true)] {
            let request = Request::builder()
                .uri("/desk/new")
                .body(Body::empty())
                .unwrap();
            let response = app(true, uploads, reads).oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let page = response.into_body().collect().await.unwrap().to_bytes();
            let page = String::from_utf8(page.to_vec()).unwrap();
            assert_eq!(
                page.contains(r#"<meta name="vink-work-images" content="enabled""#),
                uploads,
                "uploads {uploads}, reads {reads}"
            );
        }
    }

    async fn status(
        media_enabled: bool,
        signed_in: bool,
        origin: &str,
        method: &str,
        path: &str,
    ) -> u16 {
        // Reads and uploads are switched apart; this request must not lean on the other switch.
        let router = app(
            signed_in,
            media_enabled == (method != "GET"),
            media_enabled == (method == "GET"),
        );
        let body = if media_enabled && method == "POST" {
            Body::from(json_fixture("draft.image.reserve.request.json").to_string())
        } else {
            Body::new(Untouched)
        };
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::ORIGIN, origin)
            // What an `<img>` sends: a refusal is still an answer, not a `406`.
            .header(
                header::ACCEPT,
                if method == "GET" { "image/webp" } else { "*/*" },
            )
            .header(header::IF_NONE_MATCH, "*")
            .header(
                header::CONTENT_TYPE,
                if method == "POST" {
                    "application/json"
                } else {
                    "image/png"
                },
            )
            .body(body)
            .unwrap();
        let response = router.oneshot(request).await.unwrap();
        assert!(
            response.headers()[header::CACHE_CONTROL]
                .to_str()
                .unwrap()
                .contains("no-store")
        );
        response.status().as_u16()
    }
}
