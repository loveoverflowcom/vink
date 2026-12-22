//! Colour policy: output is untagged sRGB, so an embedded profile is converted, never discarded
//! blindly.

use moxcms::{ColorProfile, DataColorSpace, Layout, Transform8BitExecutor, TransformOptions};
use std::sync::Arc;

use super::limits::Control;
use super::raster::Raster;
use super::{ImageError, ImageRejection};

/// What the stored numbers mean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ColorSource {
    /// Stated or, like browsers do for untagged images, assumed.
    Srgb,
    /// Stated by code point; what Apple devices write for screenshots.
    DisplayP3,
    /// Embedded ICC profile.
    Icc(Vec<u8>),
}

impl ColorSource {
    pub(super) fn from_icc(icc: Option<Vec<u8>>) -> Self {
        icc.map_or(Self::Srgb, Self::Icc)
    }

    fn profile(&self) -> Result<Option<ColorProfile>, ImageRejection> {
        match self {
            Self::Srgb => Ok(None),
            Self::DisplayP3 => Ok(Some(ColorProfile::new_display_p3())),
            Self::Icc(icc) => parse(icc).map(Some),
        }
    }
}

/// Largest per-channel difference still treated as sRGB. Canvas exports embed an sRGB profile
/// that rounds this much apart from the reference one.
const SRGB_TOLERANCE: u8 = 2;

/// Whether pixels under this profile can be kept as they are once the profile is gone.
pub(super) fn is_srgb(source: &ColorSource) -> Result<bool, ImageError> {
    source
        .profile()?
        .map_or(Ok(true), |profile| acts_as_srgb(&profile))
}

fn acts_as_srgb(profile: &ColorProfile) -> Result<bool, ImageError> {
    if profile.color_space != DataColorSpace::Rgb {
        return Ok(false);
    }
    // An even grid over the RGB cube judges the profile by its effect, not by its name.
    let levels = || (0..=8u16).map(|step| (step * 255 / 8) as u8);
    let grid: Vec<u8> = levels()
        .flat_map(|r| levels().flat_map(move |g| levels().flat_map(move |b| [r, g, b])))
        .collect();
    let mut converted = vec![0; grid.len()];
    transform(profile, Layout::Rgb, Layout::Rgb)?
        .transform(&grid, &mut converted)
        .map_err(|_| ImageRejection::UnsupportedColor)?;
    Ok(grid
        .iter()
        .zip(&converted)
        .all(|(before, after)| before.abs_diff(*after) <= SRGB_TOLERANCE))
}

pub(super) fn convert_to_srgb(
    raster: &mut Raster,
    source: &ColorSource,
    control: &Control,
) -> Result<(), ImageError> {
    let Some(profile) = source.profile()? else {
        return Ok(());
    };
    if acts_as_srgb(&profile)? {
        return Ok(());
    }
    let channels = raster.channels();
    let layout = if raster.has_alpha() {
        Layout::Rgba
    } else {
        Layout::Rgb
    };
    let is_gray = profile.color_space == DataColorSpace::Gray;
    let transform = transform(
        &profile,
        if is_gray { Layout::Gray } else { layout },
        // Gray sources carry no alpha through the conversion; it stays in place below.
        if is_gray { Layout::Rgb } else { layout },
    )?;
    let width = raster.width as usize;
    let mut converted = vec![0; width * if is_gray { 3 } else { channels }];
    for row in raster.data.chunks_exact_mut(width * channels) {
        control.check()?;
        if is_gray {
            let gray: Vec<u8> = row.chunks_exact(channels).map(|pixel| pixel[0]).collect();
            transform
                .transform(&gray, &mut converted)
                .map_err(|_| ImageRejection::UnsupportedColor)?;
            for (pixel, rgb) in row
                .chunks_exact_mut(channels)
                .zip(converted.as_chunks::<3>().0)
            {
                pixel[..3].copy_from_slice(rgb);
            }
        } else {
            transform
                .transform(row, &mut converted)
                .map_err(|_| ImageRejection::UnsupportedColor)?;
            row.copy_from_slice(&converted);
        }
    }
    Ok(())
}

fn parse(icc: &[u8]) -> Result<ColorProfile, ImageRejection> {
    ColorProfile::new_from_slice(icc)
        .ok()
        .filter(|profile| {
            matches!(
                profile.color_space,
                DataColorSpace::Rgb | DataColorSpace::Gray
            )
        })
        .ok_or(ImageRejection::UnsupportedColor)
}

fn transform(
    profile: &ColorProfile,
    from: Layout,
    to: Layout,
) -> Result<Arc<Transform8BitExecutor>, ImageRejection> {
    profile
        .create_transform_8bit(
            from,
            &ColorProfile::new_srgb(),
            to,
            TransformOptions::default(),
        )
        .map_err(|_| ImageRejection::UnsupportedColor)
}
