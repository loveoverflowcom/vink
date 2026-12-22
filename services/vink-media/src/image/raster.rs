//! Interleaved 8-bit pixels and the geometric steps applied to them.

use fast_image_resize::images::Image;
use fast_image_resize::{MulDiv, PixelType, ResizeOptions, Resizer};

use super::ImageError;
use super::exif::Orientation;

/// RGB or RGBA pixels, rows top to bottom without padding.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Raster {
    pub(super) width: u32,
    pub(super) height: u32,
    channels: usize,
    pub(super) data: Vec<u8>,
}

impl Raster {
    /// The channel count follows from the length; any other length is refused.
    pub(super) fn new(width: u32, height: u32, data: Vec<u8>) -> Option<Self> {
        let pixels = (width as usize).checked_mul(height as usize)?;
        let channels = [3, 4]
            .into_iter()
            .find(|channels| pixels.checked_mul(*channels) == Some(data.len()))?;
        (pixels > 0).then_some(Self {
            width,
            height,
            channels,
            data,
        })
    }

    pub(super) fn has_alpha(&self) -> bool {
        self.channels == 4
    }

    pub(super) fn channels(&self) -> usize {
        self.channels
    }

    /// Fully opaque RGBA becomes RGB in place, so `has_alpha` states what the pixels show.
    pub(super) fn drop_opaque_alpha(&mut self) {
        if !self.has_alpha() || self.data.as_chunks().0.iter().any(|&[_, _, _, a]| a != 255) {
            return;
        }
        let pixels = self.data.len() / 4;
        for pixel in 0..pixels {
            self.data.copy_within(pixel * 4..pixel * 4 + 3, pixel * 3);
        }
        self.data.truncate(pixels * 3);
        self.channels = 3;
    }

    /// Lanczos on premultiplied colour, so hidden colour under transparent pixels cannot darken
    /// the edges.
    pub(super) fn resize(self, width: u32, height: u32) -> Result<Self, ImageError> {
        if (width, height) == (self.width, self.height) {
            return Ok(self);
        }
        let kind = if self.has_alpha() {
            PixelType::U8x4
        } else {
            PixelType::U8x3
        };
        let has_alpha = self.has_alpha();
        let mut source = Image::from_vec_u8(self.width, self.height, self.data, kind)
            .map_err(|_| ImageError::Failed)?;
        let mut target = Image::new(width, height, kind);
        let alpha = MulDiv::new();
        if has_alpha {
            alpha
                .multiply_alpha_inplace(&mut source)
                .map_err(|_| ImageError::Failed)?;
        }
        Resizer::new()
            .resize(&source, &mut target, &ResizeOptions::new().use_alpha(false))
            .map_err(|_| ImageError::Failed)?;
        drop(source);
        if has_alpha {
            alpha
                .divide_alpha_inplace(&mut target)
                .map_err(|_| ImageError::Failed)?;
        }
        Self::new(width, height, target.into_vec()).ok_or(ImageError::Failed)
    }

    /// Bakes the EXIF orientation into the pixels.
    pub(super) fn orient(self, orientation: Orientation) -> Self {
        if orientation.is_upright() {
            return self;
        }
        let (stored_width, stored_height) = (self.width as usize, self.height as usize);
        let (width, height) = if orientation.swaps_axes() {
            (stored_height, stored_width)
        } else {
            (stored_width, stored_height)
        };
        let mut data = Vec::with_capacity(self.data.len());
        for y in 0..height {
            for x in 0..width {
                let (from_x, from_y) = orientation.source(x, y, stored_width, stored_height);
                let at = (from_y * stored_width + from_x) * self.channels;
                data.extend_from_slice(&self.data[at..at + self.channels]);
            }
        }
        Self {
            width: width as u32,
            height: height as u32,
            channels: self.channels,
            data,
        }
    }
}
