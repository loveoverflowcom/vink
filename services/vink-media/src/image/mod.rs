//! Admission of author still images: validate untrusted bytes, then produce the one WebP the
//! store may keep.
//!
//! Header facts are checked before any pixel buffer is allocated, untrusted bytes are decoded by
//! memory-safe Rust codecs, and every accepted output is parsed and fully decoded again before a
//! [`NormalizedImage`] exists. The policy for alpha, colour, metadata and re-encoding is in the
//! crate README.

mod color;
mod decode;
mod exif;
mod limits;
mod probe;
mod raster;
mod webp;
mod workers;

#[cfg(test)]
mod measure;
#[cfg(test)]
mod tests;

use std::fmt;

use crate::domain::{ContentDigest, MediaStore, ObjectKey, ObjectReceipt, StoreError};

pub use limits::ImageLimits;
pub use workers::{ImageTask, ImageWorkers, ImageWorkersConfig};

use limits::Control;
use probe::{Body, Probe};
use raster::Raster;

/// MIME type of every [`NormalizedImage`].
pub const NORMALIZED_MIME: &str = "image/webp";

/// Still formats an author may upload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceFormat {
    Jpeg,
    Png,
    Webp,
}

impl SourceFormat {
    /// Reads the client's declared type; it only ever narrows what the bytes must be.
    fn from_mime(declared: &str) -> Option<Self> {
        let essence = declared.split(';').next().unwrap_or_default().trim();
        [
            ("image/jpeg", Self::Jpeg),
            ("image/png", Self::Png),
            (NORMALIZED_MIME, Self::Webp),
        ]
        .into_iter()
        .find_map(|(mime, format)| essence.eq_ignore_ascii_case(mime).then_some(format))
    }
}

/// How the stored bytes were produced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Treatment {
    /// The source bitstream was kept byte for byte inside a new container without metadata.
    Repackaged,
    /// The pixels were encoded once as lossy WebP.
    Encoded,
}

/// Why the bytes are not an acceptable image. Sending the same bytes again gives the same answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageRejection {
    /// Neither the declaration nor the bytes are JPEG, PNG or WebP (SVG, GIF, HEIC, text…).
    UnsupportedType,
    /// The declared type names another supported format than the bytes.
    TypeMismatch {
        declared: SourceFormat,
        detected: SourceFormat,
    },
    /// APNG or animated WebP; no frame is picked on the author's behalf.
    Animated,
    /// More input bytes than allowed.
    TooManyBytes { limit: usize },
    /// An edge or the pixel count is above the limit.
    TooLarge { width: u32, height: u32 },
    /// Decoding would need more working memory than one job may use.
    TooMuchMemory { needed: u64, limit: u64 },
    /// The file ends before the image does.
    Truncated,
    /// The structure or bitstream is invalid.
    Corrupt,
    /// Valid pixels whose colours cannot be converted faithfully (CMYK, HDR, unreadable ICC).
    UnsupportedColor,
}

/// Outcome of an admission that produced no image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageError {
    /// The bytes themselves were refused.
    Rejected(ImageRejection),
    /// Every worker is occupied and the waiting line is full.
    Busy,
    /// The job ran out of time, waiting included.
    DeadlineExceeded,
    /// The caller dropped the task or the workers are stopping.
    Cancelled,
    /// A codec failed on input that had passed validation.
    Failed,
}

impl From<ImageRejection> for ImageError {
    fn from(rejection: ImageRejection) -> Self {
        Self::Rejected(rejection)
    }
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(rejection) => write!(f, "image rejected: {rejection:?}"),
            Self::Busy => f.write_str("image workers are busy"),
            Self::DeadlineExceeded => f.write_str("image processing exceeded its deadline"),
            Self::Cancelled => f.write_str("image processing was cancelled"),
            Self::Failed => f.write_str("image codec failed"),
        }
    }
}

impl std::error::Error for ImageError {}

/// A verified still WebP without private metadata. Only this module can build one.
///
/// Raw bytes are not a normalized image:
///
/// ```compile_fail
/// use vink_media::{MemoryMediaStore, ObjectKey, image::put_image};
///
/// let store = MemoryMediaStore::new();
/// let _ = put_image(&store, &ObjectKey::generate(), b"<svg/>");
/// ```
///
/// Lawful twin: store what the workers returned.
///
/// ```
/// use vink_media::{MemoryMediaStore, ObjectKey, ObjectReceipt, StoreError};
/// use vink_media::image::{NormalizedImage, put_image};
///
/// fn keep(store: &MemoryMediaStore, image: &NormalizedImage) -> Result<ObjectReceipt, StoreError> {
///     put_image(store, &ObjectKey::generate(), image)
/// }
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct NormalizedImage {
    bytes: Vec<u8>,
    digest: ContentDigest,
    width: u32,
    height: u32,
    has_alpha: bool,
    source: SourceFormat,
    treatment: Treatment,
}

impl NormalizedImage {
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// SHA-256 of [`Self::bytes`].
    #[must_use]
    pub fn digest(&self) -> ContentDigest {
        self.digest
    }

    /// Width in pixels, upright, read back from the output.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels, upright, read back from the output.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Whether at least one output pixel is not fully opaque.
    #[must_use]
    pub fn has_alpha(&self) -> bool {
        self.has_alpha
    }

    /// Format detected from the uploaded bytes.
    #[must_use]
    pub fn source(&self) -> SourceFormat {
        self.source
    }

    #[must_use]
    pub fn treatment(&self) -> Treatment {
        self.treatment
    }

    #[must_use]
    pub fn mime(&self) -> &'static str {
        NORMALIZED_MIME
    }
}

impl fmt::Debug for NormalizedImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NormalizedImage")
            .field("bytes", &self.bytes.len())
            .field("digest", &self.digest)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("has_alpha", &self.has_alpha)
            .field("source", &self.source)
            .field("treatment", &self.treatment)
            .finish()
    }
}

/// Publishes a verified image under an unused key. Rejected uploads have no value to pass here.
pub fn put_image(
    store: &dyn MediaStore,
    key: &ObjectKey,
    image: &NormalizedImage,
) -> Result<ObjectReceipt, StoreError> {
    let receipt = store.put_new(key, &image.bytes)?;
    if receipt.digest == image.digest {
        Ok(receipt)
    } else {
        Err(StoreError::Unavailable {
            detail: "the store acknowledged different bytes than the verified image".into(),
        })
    }
}

/// Validates and normalizes one upload on the current thread.
fn normalize(
    declared_mime: &str,
    bytes: &[u8],
    limits: &ImageLimits,
    control: &Control,
) -> Result<NormalizedImage, ImageError> {
    control.check()?;
    let probe = Probe::read(declared_mime, bytes, limits)?;
    let orientation = probe.orientation;
    let source = probe.format;

    if let Body::Webp(still) = &probe.body
        && orientation.is_upright()
        && limits.fits_output(probe.width, probe.height)
        && color::is_srgb(&probe.color)?
    {
        return repackage(still, control);
    }

    let (mut raster, color) = decode::decode(probe, control)?;
    raster.drop_opaque_alpha();
    control.check()?;
    let (width, height) = limits.fit_output(raster.width, raster.height);
    let mut raster = raster.resize(width, height)?;
    control.check()?;
    color::convert_to_srgb(&mut raster, &color, control)?;
    let raster = raster.orient(orientation);
    control.check()?;
    let encoded = webp::encode(&raster, webp::QUALITY)?;
    let expected = (raster.width, raster.height, raster.has_alpha());
    drop(raster);
    control.check()?;
    verified(encoded, expected, source, Treatment::Encoded)
}

/// Keeps the uploaded VP8/VP8L bitstream so an image the client already compressed is not
/// compressed again.
fn repackage(still: &webp::Still<'_>, control: &Control) -> Result<NormalizedImage, ImageError> {
    let mut pixels = still.decode()?;
    control.check()?;
    pixels.drop_opaque_alpha();
    let expected = (pixels.width, pixels.height, pixels.has_alpha());
    drop(pixels);
    let bare = still.repackage(expected.2);
    if !webp::Still::is_portable(&bare) {
        return Err(ImageRejection::Corrupt.into());
    }
    control.check()?;
    verified(bare, expected, SourceFormat::Webp, Treatment::Repackaged)
}

/// Reads the final bytes back; the stored facts come from here, never from the client.
fn verified(
    bytes: Vec<u8>,
    expected: (u32, u32, bool),
    source: SourceFormat,
    treatment: Treatment,
) -> Result<NormalizedImage, ImageError> {
    let still = webp::Still::parse(&bytes).map_err(|_| ImageError::Failed)?;
    if !still.is_bare() {
        return Err(ImageError::Failed);
    }
    let mut pixels: Raster = still.decode().map_err(|_| ImageError::Failed)?;
    pixels.drop_opaque_alpha();
    if (pixels.width, pixels.height, pixels.has_alpha()) != expected {
        return Err(ImageError::Failed);
    }
    Ok(NormalizedImage {
        digest: ContentDigest::of_bytes(&bytes),
        width: pixels.width,
        height: pixels.height,
        has_alpha: pixels.has_alpha(),
        source,
        treatment,
        bytes,
    })
}
