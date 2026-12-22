//! Resource ceilings for one job, checked with arithmetic that cannot wrap.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use zune_jpeg::CancelCheck;

use super::{ImageError, ImageRejection};

/// Working bytes per output pixel while resizing, converting and encoding. Lossless alpha is the
/// expensive case.
const OUTPUT_WORKING_BYTES_PER_PIXEL: u64 = 32;

/// Ceilings for one image. The defaults are trial parameters for #1212, not a product promise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageLimits {
    /// Largest accepted upload.
    pub max_input_bytes: usize,
    /// Longest accepted source edge.
    pub max_edge: u32,
    /// Most source pixels; 25 million admits a 24-megapixel phone photo.
    pub max_pixels: u64,
    /// Most working memory one job may need, estimated from the header before decoding.
    pub max_working_bytes: u64,
    /// Most output pixels. A larger image is scaled down with its ratio kept; a smaller one is
    /// never enlarged. An area keeps a long page of text legible where an edge cap would not.
    pub max_output_pixels: u64,
    /// Time from submission to result, waiting included.
    pub deadline: Duration,
}

impl Default for ImageLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 12 * 1024 * 1024,
            max_edge: 8_192,
            max_pixels: 25_000_000,
            max_working_bytes: 224 * 1024 * 1024,
            max_output_pixels: 1_920 * 1_920,
            deadline: Duration::from_secs(10),
        }
    }
}

impl ImageLimits {
    pub(super) fn check_input_bytes(&self, len: usize) -> Result<(), ImageRejection> {
        if len > self.max_input_bytes {
            return Err(ImageRejection::TooManyBytes {
                limit: self.max_input_bytes,
            });
        }
        Ok(())
    }

    /// Runs on header facts alone, before a pixel buffer exists. `decode_bytes_per_pixel` is what
    /// the format's decoder holds at its peak.
    pub(super) fn check_dimensions(
        &self,
        width: u32,
        height: u32,
        decode_bytes_per_pixel: u64,
    ) -> Result<(), ImageRejection> {
        if width == 0 || height == 0 {
            return Err(ImageRejection::Corrupt);
        }
        let pixels = pixels(width, height);
        if width > self.max_edge || height > self.max_edge || pixels > self.max_pixels {
            return Err(ImageRejection::TooLarge { width, height });
        }
        let needed = pixels
            .saturating_mul(decode_bytes_per_pixel)
            .saturating_add(
                pixels
                    .min(self.max_output_pixels)
                    .saturating_mul(OUTPUT_WORKING_BYTES_PER_PIXEL),
            );
        if needed > self.max_working_bytes {
            return Err(ImageRejection::TooMuchMemory {
                needed,
                limit: self.max_working_bytes,
            });
        }
        Ok(())
    }

    pub(super) fn fits_output(&self, width: u32, height: u32) -> bool {
        pixels(width, height) <= self.max_output_pixels
    }

    /// Largest size with the source ratio that fits the output, never above the source.
    pub(super) fn fit_output(&self, width: u32, height: u32) -> (u32, u32) {
        if self.fits_output(width, height) {
            return (width, height);
        }
        let scale = (self.max_output_pixels as f64 / pixels(width, height) as f64).sqrt();
        let edge = |source: u32| ((f64::from(source) * scale).floor() as u32).clamp(1, source);
        (edge(width), edge(height))
    }
}

/// Two `u32` factors cannot overflow a `u64`.
fn pixels(width: u32, height: u32) -> u64 {
    u64::from(width) * u64::from(height)
}

/// Cooperative stop signal. Codec stages without a hook run to their end, so a stop takes effect
/// at the next check and the worker stays occupied until then.
#[derive(Clone, Debug)]
pub(super) struct Control {
    deadline: Option<Instant>,
    dropped: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
}

impl Control {
    pub(super) fn new(time: Duration, dropped: Arc<AtomicBool>, stopping: Arc<AtomicBool>) -> Self {
        Self {
            // A duration past the end of the clock means no deadline.
            deadline: Instant::now().checked_add(time),
            dropped,
            stopping,
        }
    }

    pub(super) fn check(&self) -> Result<(), ImageError> {
        if self.dropped.load(Ordering::Relaxed) || self.stopping.load(Ordering::Relaxed) {
            return Err(ImageError::Cancelled);
        }
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err(ImageError::DeadlineExceeded);
        }
        Ok(())
    }
}

impl CancelCheck for Control {
    fn is_cancelled(&self) -> bool {
        self.check().is_err()
    }
}
