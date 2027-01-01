//! Image codec and store of the API host (WR-08, #1215). Only this composition root links
//! `vink-media`; the rules and the database side live in `vink-app-core`, which the Worker shares
//! without the codecs.
//!
//! Reading ([`ImageFiles`]) and writing ([`MediaUploads`]) are switched separately: an operator can
//! stop taking new images while existing, authorized reads keep working.

use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::Semaphore;
use uuid::Uuid;
use vink_media::image::{
    ImageError, ImageRejection, ImageWorkers, ImageWorkersConfig, NormalizedImage, put_image,
};
use vink_media::{ContentDigest, LocalFsConfig, LocalFsStore, MediaStore, ObjectKey, StoreError};

use crate::application::work_images::{
    ImageReadError, ImageVault, ImageVerifier, KeepError, ReadableImage, ReceivedImage,
};
use crate::domain::ids::PrincipalId;
use crate::domain::work_image::{ImageFacts, Rejection, Sha256Digest, UploadLimits};

/// Bodies held in memory at once by a single author.
const OWNER_BODIES: usize = 2;

/// Longest time one body may take to arrive.
const BODY_DEADLINE: Duration = Duration::from_secs(60);

/// Opens the private directory `root`, which must stay apart from the static `site_root`.
pub fn open_store(root: &Path, site_root: &Path) -> Result<Arc<dyn MediaStore>, String> {
    let site_root = std::path::absolute(site_root)
        .map_err(|error| format!("cannot resolve VINK_SITE_ROOT: {error}"))?;
    let store = LocalFsStore::open(LocalFsConfig::new(root).with_forbidden_prefix(site_root))
        .map_err(|error| error.to_string())?;
    Ok(Arc::new(store))
}

/// Images read from disk and hashed at once. More readers wait for their turn.
const CONCURRENT_READS: usize = 4;

/// The read path of authorized work images. An App without it answers `404` on that route.
#[derive(Clone)]
pub struct ImageFiles {
    store: Arc<dyn MediaStore>,
    turns: Arc<Semaphore>,
}

impl fmt::Debug for ImageFiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageFiles").finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadError {
    /// The store cannot answer now; retrying later may succeed.
    Unavailable,
    /// The object is gone or is not the recorded image. No other bytes are served in its place.
    Lost,
}

impl ImageFiles {
    pub fn new(store: Arc<dyn MediaStore>) -> Self {
        Self {
            store,
            turns: Arc::new(Semaphore::new(CONCURRENT_READS)),
        }
    }

    /// Reads the bytes of an image the caller may read, and checks them against the recorded
    /// facts.
    pub async fn load(&self, image: ReadableImage) -> Result<Vec<u8>, LoadError> {
        let turn = Arc::clone(&self.turns)
            .acquire_owned()
            .await
            .map_err(|_| LoadError::Unavailable)?;
        let store = Arc::clone(&self.store);
        tokio::task::spawn_blocking(move || {
            let _turn = turn;
            load_exact(&*store, &image)
        })
        .await
        .map_err(|_| {
            tracing::error!("media store task failed");
            LoadError::Unavailable
        })?
    }
}

impl ImageVerifier for ImageFiles {
    async fn verify_image(&self, image: ReadableImage) -> Result<(), ImageReadError> {
        self.load(image)
            .await
            .map(|_| ())
            .map_err(|error| match error {
                LoadError::Unavailable => ImageReadError::Unavailable,
                LoadError::Lost => ImageReadError::Lost,
            })
    }
}

fn load_exact(store: &dyn MediaStore, image: &ReadableImage) -> Result<Vec<u8>, LoadError> {
    let bytes = store
        .read(&ObjectKey::from_uuid(image.object))
        .map_err(|error| {
            tracing::error!(
                reason = reason(&error),
                "media store could not read an object"
            );
            match error {
                StoreError::NotFound { .. } => LoadError::Lost,
                _ => LoadError::Unavailable,
            }
        })?;
    if ContentDigest::of_bytes(&bytes).as_bytes() != &image.facts.digest.0 {
        tracing::error!("media object differs from its recorded digest");
        return Err(LoadError::Lost);
    }
    Ok(bytes)
}

/// The write path of private work images. An App without it answers `404` on those routes.
#[derive(Clone)]
pub struct MediaUploads {
    workers: Arc<ImageWorkers>,
    store: Arc<dyn MediaStore>,
    bodies: Arc<Bodies>,
    pub limits: UploadLimits,
    pub body_deadline: Duration,
}

impl fmt::Debug for MediaUploads {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MediaUploads")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

impl MediaUploads {
    pub fn with_store(
        store: Arc<dyn MediaStore>,
        limits: UploadLimits,
    ) -> Result<Self, std::io::Error> {
        let config = ImageWorkersConfig::default();
        Ok(Self {
            workers: Arc::new(ImageWorkers::start(config)?),
            store,
            bodies: Arc::new(Bodies {
                total: config.threads.get() + config.waiting,
                open: Mutex::default(),
            }),
            limits,
            body_deadline: BODY_DEADLINE,
        })
    }

    /// Takes a place to receive one body. It is held until the bytes are stored or dropped, even
    /// when the client disconnects while the store is still writing.
    pub fn enter(&self, owner: PrincipalId) -> Option<Seat> {
        let mut open = self.bodies.open();
        let total: usize = open.values().sum();
        let own = open.get(&owner).copied().unwrap_or(0);
        if total >= self.bodies.total || own >= OWNER_BODIES {
            return None;
        }
        open.insert(owner, own + 1);
        Some(Seat {
            workers: Arc::clone(&self.workers),
            store: Arc::clone(&self.store),
            place: Arc::new(Place {
                bodies: Arc::clone(&self.bodies),
                owner,
            }),
        })
    }
}

struct Bodies {
    total: usize,
    open: Mutex<HashMap<PrincipalId, usize>>,
}

impl Bodies {
    fn open(&self) -> std::sync::MutexGuard<'_, HashMap<PrincipalId, usize>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Place {
    bodies: Arc<Bodies>,
    owner: PrincipalId,
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut open = self.bodies.open();
        if let Some(count) = open.get_mut(&self.owner) {
            *count -= 1;
            if *count == 0 {
                open.remove(&self.owner);
            }
        }
    }
}

/// One admitted body on its way to the store.
pub struct Seat {
    workers: Arc<ImageWorkers>,
    store: Arc<dyn MediaStore>,
    place: Arc<Place>,
}

impl ImageVault for Seat {
    async fn keep(&self, object: Uuid, image: ReceivedImage) -> Result<ImageFacts, KeepError> {
        let (mime, bytes) = image.into_parts();
        let normalized = self
            .workers
            .submit_with_guard(mime.as_str(), bytes, Arc::clone(&self.place))
            .map_err(refused)?
            .await
            .map_err(refused)?;
        let (store, place) = (Arc::clone(&self.store), Arc::clone(&self.place));
        // Blocking I/O leaves the async threads; the place travels with it.
        tokio::task::spawn_blocking(move || {
            let _place = place;
            keep_once(&*store, &ObjectKey::from_uuid(object), &normalized)
        })
        .await
        .map_err(|_| {
            tracing::error!("media store task failed");
            KeepError::Unavailable
        })?
    }
}

fn keep_once(
    store: &dyn MediaStore,
    key: &ObjectKey,
    image: &NormalizedImage,
) -> Result<ImageFacts, KeepError> {
    let facts = ImageFacts {
        bytes: image.bytes().len() as u64,
        width: image.width(),
        height: image.height(),
        digest: Sha256Digest(*image.digest().as_bytes()),
    };
    match put_image(store, key, image) {
        Ok(_) => Ok(facts),
        // An earlier attempt of this command stored it and lost its answer.
        Err(StoreError::AlreadyExists { .. }) => match store.read(key) {
            Ok(bytes) if ContentDigest::of_bytes(&bytes) == image.digest() => Ok(facts),
            Ok(_) => {
                tracing::error!("media object differs from its upload command");
                Err(KeepError::Conflict)
            }
            Err(error) => Err(unavailable(&error)),
        },
        Err(error) => Err(unavailable(&error)),
    }
}

fn unavailable(error: &StoreError) -> KeepError {
    tracing::error!(reason = reason(error), "media store refused an object");
    KeepError::Unavailable
}

/// The storage adapter's Display may contain object keys and filesystem details.
fn reason(error: &StoreError) -> &'static str {
    match error {
        StoreError::AlreadyExists { .. } => "already_exists",
        StoreError::NotFound { .. } => "not_found",
        StoreError::UnsafePath { .. } => "unsafe_path",
        StoreError::QuotaOrNoSpace { .. } => "no_space",
        StoreError::Unavailable { .. } => "unavailable",
    }
}

fn refused(error: ImageError) -> KeepError {
    match error {
        ImageError::Rejected(rejection) => KeepError::Rejected(match rejection {
            ImageRejection::UnsupportedType
            | ImageRejection::TypeMismatch { .. }
            | ImageRejection::Animated
            | ImageRejection::UnsupportedColor => Rejection::UnsupportedType,
            ImageRejection::TooManyBytes { .. }
            | ImageRejection::TooLarge { .. }
            | ImageRejection::TooMuchMemory { .. } => Rejection::TooLarge,
            ImageRejection::Truncated | ImageRejection::Corrupt => Rejection::Unreadable,
        }),
        ImageError::Busy | ImageError::DeadlineExceeded => KeepError::Busy,
        ImageError::Cancelled | ImageError::Failed => {
            tracing::error!(%error, "image codec did not finish");
            KeepError::Unavailable
        }
    }
}

#[cfg(test)]
mod tests {
    use vink_media::MemoryMediaStore;
    use vink_media::image::ImageLimits;

    use super::*;

    fn uploads() -> MediaUploads {
        MediaUploads::with_store(Arc::new(MemoryMediaStore::new()), UploadLimits::TRIAL).unwrap()
    }

    #[test]
    fn a_reservation_never_admits_more_than_the_codec_reads() {
        assert_eq!(
            UploadLimits::TRIAL.image_bytes,
            ImageLimits::default().max_input_bytes as u64
        );
    }

    #[test]
    fn places_are_bounded_per_author_and_in_total_and_come_back() {
        let uploads = uploads();
        let author = |n| PrincipalId::from_uuid(Uuid::from_u128(n));
        let first = uploads.enter(author(1)).unwrap();
        let _second = uploads.enter(author(1)).unwrap();
        assert!(uploads.enter(author(1)).is_none(), "one author, two bodies");
        let others: Vec<_> = (2..=4).map(|n| uploads.enter(author(n)).unwrap()).collect();
        assert!(uploads.enter(author(9)).is_none(), "five bodies in total");

        // A store write that outlives its request keeps the place.
        let writing = Arc::clone(&first.place);
        drop(first);
        assert!(uploads.enter(author(9)).is_none());
        drop(writing);
        assert!(uploads.enter(author(1)).is_some());
        drop(others);
    }

    #[test]
    fn a_store_inside_the_webroot_is_refused() {
        let dir = std::env::temp_dir().join(format!("vink-media-{}", Uuid::now_v7()));
        let site = std::fs::canonicalize(std::env::temp_dir()).unwrap();
        let root = site.join(dir.file_name().unwrap());
        assert!(open_store(&root, &site).is_err());
        assert!(!root.exists());
        assert!(open_store(Path::new("relative/media"), &site).is_err());
    }

    #[tokio::test]
    async fn only_the_recorded_bytes_are_ever_read_back() {
        let store = Arc::new(MemoryMediaStore::new());
        let files = ImageFiles::new(store.clone());
        let image = |object: u128, bytes: &[u8]| ReadableImage {
            object: Uuid::from_u128(object),
            facts: ImageFacts {
                bytes: bytes.len() as u64,
                width: 1,
                height: 1,
                digest: Sha256Digest(*ContentDigest::of_bytes(bytes).as_bytes()),
            },
        };
        let key = ObjectKey::from_uuid(Uuid::from_u128(1));
        store.put_new(&key, b"anh").unwrap();
        assert_eq!(files.load(image(1, b"anh")).await, Ok(b"anh".to_vec()));
        assert_eq!(files.load(image(1, b"khac")).await, Err(LoadError::Lost));
        assert_eq!(files.load(image(2, b"anh")).await, Err(LoadError::Lost));
        store.set_unavailable(Some("scripted".into()));
        assert_eq!(
            files.load(image(1, b"anh")).await,
            Err(LoadError::Unavailable)
        );
    }
}
