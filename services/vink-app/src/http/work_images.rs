//! Private image upload into a saved draft (WR-08, #1215): reserve with a small Protobuf or JSON
//! command, then send the raw bytes to the reserved asset. Session, `Origin`, ownership and quota
//! are settled before the first image byte is read.

use axum::Router;
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::routing::{post, put};
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use tower_http::set_header::SetResponseHeaderLayer;

use super::wire::{FromProto, ToProto, WireBody, WireBodyRejection, Wired, required};
use super::{Actor, ApiError, AppState, api, proto::writing_pb};
use crate::application::work_images::{
    ImageReceipt, ImageReceiver, ReceivedImage, ReserveImage, WorkImageError,
};
use crate::domain::ids::AssetId;
use crate::domain::work_image::{DeclaredImage, ImageFacts, Refusal, Rejection};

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

/// The receipt. It carries no storage key, URL, digest or file name.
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
        Self {
            asset_id: asset.to_string(),
            state: if ready.is_some() {
                "ready"
            } else {
                "awaiting_bytes"
            },
            image: ready.map(|facts| StoredImage {
                mime: vink_media::image::NORMALIZED_MIME,
                width: facts.width,
                height: facts.height,
                bytes: facts.bytes,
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

pub(super) fn routes(enabled: bool) -> Router<AppState> {
    // When disabled, neither resolve Identity nor extract the reservation body.
    let (reserve_route, receive_route) = if enabled {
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
    Router::new()
        .route("/drafts/{work_id}/images", reserve_route)
        .route("/drafts/{work_id}/images/{asset_id}/content", receive_route)
        .route_layer(middleware::from_fn(super::wire::negotiate))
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
        for (method, path) in [("POST", RESERVE), ("PUT", CONTENT)] {
            for (media, signed_in, origin, expected) in [
                // The write path is off until an operator turns it on.
                (false, true, ORIGIN, 404),
                (true, false, ORIGIN, 401),
                (true, true, "https://la.example", 403),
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

    async fn status(
        media_enabled: bool,
        signed_in: bool,
        origin: &str,
        method: &str,
        path: &str,
    ) -> u16 {
        // Nothing listens on port 1: reaching the database answers `503`.
        let pool =
            crate::persistence::lazy_pool("postgres://vink:unused@127.0.0.1:1/vink").unwrap();
        let identity: std::sync::Arc<dyn crate::identity::IdentityResolver> = if signed_in {
            std::sync::Arc::new(Author)
        } else {
            std::sync::Arc::new(crate::identity::NoAuthority)
        };
        let media = media_enabled.then(|| {
            crate::media::MediaUploads::with_store(
                std::sync::Arc::new(vink_media::MemoryMediaStore::new()),
                UploadLimits::TRIAL,
            )
            .unwrap()
        });
        let router = crate::http::router(
            AppState::new(
                crate::application::Vink::new(crate::persistence::PgStore::new(pool)),
                identity,
                ORIGIN,
                std::path::Path::new("target/site"),
            )
            .with_media_uploads(media),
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
