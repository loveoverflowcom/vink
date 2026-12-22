//! Full decode of JPEG and PNG with strict codecs. The probe has already bounded the pixel count.

use std::io::Cursor;

use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;
use zune_jpeg::errors::DecodeErrors;

use super::color::ColorSource;
use super::limits::Control;
use super::probe::{Body, Probe};
use super::raster::Raster;
use super::{ImageError, ImageRejection};

/// Covers row buffers and one decompressed colour profile.
const PNG_SIDE_BYTES: usize = 8 * 1024 * 1024;

/// Returns the stored pixels and the colour space they are expressed in.
pub(super) fn decode(
    probe: Probe<'_>,
    control: &Control,
) -> Result<(Raster, ColorSource), ImageError> {
    let raster = match &probe.body {
        Body::Jpeg(bytes) => jpeg(&probe, bytes, control)?,
        Body::Png { bytes, reads_icc } => return png(&probe, bytes, *reads_icc, control),
        Body::Webp(still) => still.decode()?,
    };
    Ok((raster, probe.color))
}

fn jpeg(probe: &Probe<'_>, bytes: &[u8], control: &Control) -> Result<Raster, ImageError> {
    let options = DecoderOptions::default()
        .set_strict_mode(true)
        .set_max_width(probe.width as usize)
        .set_max_height(probe.height as usize)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.set_cancel(control.clone());
    let data = decoder.decode().map_err(|error| match error {
        DecodeErrors::Cancelled => control.check().err().unwrap_or(ImageError::Failed),
        error if error.is_recoverable_eof() => ImageRejection::Truncated.into(),
        _ => ImageRejection::Corrupt.into(),
    })?;
    Raster::new(probe.width, probe.height, data)
        .filter(|raster| !raster.has_alpha())
        .ok_or(ImageRejection::Corrupt.into())
}

fn png(
    probe: &Probe<'_>,
    bytes: &[u8],
    reads_icc: bool,
    control: &Control,
) -> Result<(Raster, ColorSource), ImageError> {
    let limits = png::Limits {
        bytes: PNG_SIDE_BYTES,
    };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits);
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(!reads_icc);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(png_error)?;
    let info = reader.info();
    if (info.width, info.height) != (probe.width, probe.height) {
        return Err(ImageRejection::Corrupt.into());
    }
    let interlaced = info.interlaced;
    let color = if reads_icc {
        // The decoder skips a profile it cannot read; showing its colours as sRGB would be a guess.
        let icc = info.icc_profile.as_ref();
        ColorSource::Icc(icc.ok_or(ImageRejection::UnsupportedColor)?.to_vec())
    } else {
        probe.color.clone()
    };

    let (layout, _) = reader.output_color_type();
    let to_pixels: fn(&[u8], &mut Vec<u8>) = match layout {
        png::ColorType::Rgb | png::ColorType::Rgba => |row, out| out.extend_from_slice(row),
        png::ColorType::Grayscale => |row, out| out.extend(row.iter().flat_map(|&g| [g; 3])),
        png::ColorType::GrayscaleAlpha => {
            |row, out| out.extend(row.as_chunks().0.iter().flat_map(|&[g, a]| [g, g, g, a]))
        }
        png::ColorType::Indexed => return Err(ImageError::Failed),
    };
    let channels = if matches!(
        layout,
        png::ColorType::Rgba | png::ColorType::GrayscaleAlpha
    ) {
        4
    } else {
        3
    };
    let mut data = Vec::with_capacity(probe.width as usize * probe.height as usize * channels);
    if interlaced {
        // Passes interleave rows, so the whole image is needed before the first one is complete.
        let mut whole = vec![0; reader.output_buffer_size().ok_or(ImageError::Failed)?];
        reader.next_frame(&mut whole).map_err(png_error)?;
        to_pixels(&whole, &mut data);
    } else {
        while let Some(row) = reader.next_row().map_err(png_error)? {
            to_pixels(row.data(), &mut data);
            control.check()?;
        }
    }
    reader.finish().map_err(png_error)?;
    let raster = Raster::new(probe.width, probe.height, data).ok_or(ImageRejection::Corrupt)?;
    Ok((raster, color))
}

fn png_error(error: png::DecodingError) -> ImageError {
    match error {
        png::DecodingError::IoError(_) => ImageRejection::Truncated.into(),
        png::DecodingError::Format(_) | png::DecodingError::LimitsExceeded => {
            ImageRejection::Corrupt.into()
        }
        png::DecodingError::Parameter(_) => ImageError::Failed,
    }
}
