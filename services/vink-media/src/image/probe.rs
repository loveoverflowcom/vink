//! Header walk for the three containers. It decides format, size, animation and completeness from
//! bytes already in memory, so a refusal costs no pixel allocation.

use super::color::ColorSource;
use super::exif::Orientation;
use super::limits::ImageLimits;
use super::webp::Still;
use super::{ImageRejection, SourceFormat};

/// A normal progressive file has about ten scans; each one is a pass over the whole image.
const MAX_JPEG_SCANS: usize = 64;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_EXIF: &[u8] = b"Exif\0\0";
const JPEG_ICC: &[u8] = b"ICC_PROFILE\0";

/// Header facts of an acceptable upload.
#[derive(Debug)]
pub(super) struct Probe<'a> {
    pub(super) format: SourceFormat,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) orientation: Orientation,
    pub(super) color: ColorSource,
    pub(super) body: Body<'a>,
}

/// The bytes to decode, without anything that follows the image.
#[derive(Debug)]
pub(super) enum Body<'a> {
    Jpeg(&'a [u8]),
    Png {
        bytes: &'a [u8],
        /// The colour space is a compressed profile that only the decoder can read.
        reads_icc: bool,
    },
    Webp(Still<'a>),
}

impl<'a> Probe<'a> {
    pub(super) fn read(
        declared_mime: &str,
        bytes: &'a [u8],
        limits: &ImageLimits,
    ) -> Result<Self, ImageRejection> {
        limits.check_input_bytes(bytes.len())?;
        let declared =
            SourceFormat::from_mime(declared_mime).ok_or(ImageRejection::UnsupportedType)?;
        let detected = detect(bytes).ok_or(ImageRejection::UnsupportedType)?;
        if declared != detected {
            return Err(ImageRejection::TypeMismatch { declared, detected });
        }
        match detected {
            SourceFormat::Jpeg => jpeg(bytes, limits),
            SourceFormat::Png => png(bytes, limits),
            SourceFormat::Webp => webp(bytes, limits),
        }
    }
}

fn detect(bytes: &[u8]) -> Option<SourceFormat> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(SourceFormat::Jpeg)
    } else if bytes.starts_with(PNG_SIGNATURE) {
        Some(SourceFormat::Png)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(SourceFormat::Webp)
    } else {
        None
    }
}

/// Splits `len` bytes off the front; running out means the file was cut short.
pub(super) fn take<'a>(rest: &mut &'a [u8], len: usize) -> Result<&'a [u8], ImageRejection> {
    let (head, tail) = rest
        .split_at_checked(len)
        .ok_or(ImageRejection::Truncated)?;
    *rest = tail;
    Ok(head)
}

fn be16(bytes: &[u8]) -> u32 {
    u32::from(bytes[0]) << 8 | u32::from(bytes[1])
}

fn jpeg<'a>(bytes: &'a [u8], limits: &ImageLimits) -> Result<Probe<'a>, ImageRejection> {
    let mut rest = &bytes[2..];
    let mut frame: Option<JpegFrame> = None;
    let mut orientation = None;
    let mut icc = IccParts::default();
    let mut scans = 0;
    loop {
        if take(&mut rest, 1)?[0] != 0xff {
            return Err(ImageRejection::Corrupt);
        }
        // Any number of 0xff fill bytes may precede a marker code.
        let marker = loop {
            match take(&mut rest, 1)?[0] {
                0xff => {}
                code => break code,
            }
        };
        match marker {
            0xd9 => break,
            0x01 | 0xd0..=0xd7 => continue,
            0x00 | 0xd8 => return Err(ImageRejection::Corrupt),
            _ => {}
        }
        let len = be16(take(&mut rest, 2)?) as usize;
        let segment = take(
            &mut rest,
            len.checked_sub(2).ok_or(ImageRejection::Corrupt)?,
        )?;
        match marker {
            // Baseline, extended and progressive Huffman frames.
            0xc0..=0xc2 => {
                // Two frame headers would let the check and the decoder read different sizes.
                if frame
                    .replace(JpegFrame::read(marker, segment, limits)?)
                    .is_some()
                {
                    return Err(ImageRejection::Corrupt);
                }
            }
            // Lossless, hierarchical and arithmetic frames; browsers do not show them either.
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                return Err(ImageRejection::UnsupportedType);
            }
            0xe1 if orientation.is_none() => {
                orientation = segment.strip_prefix(JPEG_EXIF).map(Orientation::from_tiff);
            }
            0xe2 => {
                if let Some(part) = segment.strip_prefix(JPEG_ICC) {
                    icc.push(part)?;
                }
            }
            0xda => {
                scans += 1;
                if scans > MAX_JPEG_SCANS {
                    return Err(ImageRejection::Corrupt);
                }
                frame
                    .as_mut()
                    .ok_or(ImageRejection::Corrupt)?
                    .scan(segment)?;
                rest = after_scan(rest)?;
            }
            _ => {}
        }
    }
    let frame = frame.ok_or(ImageRejection::Corrupt)?;
    if !frame.is_complete() {
        return Err(ImageRejection::Truncated);
    }
    Ok(Probe {
        format: SourceFormat::Jpeg,
        width: frame.width,
        height: frame.height,
        orientation: orientation.unwrap_or(Orientation::UPRIGHT),
        color: ColorSource::from_icc(icc.join()?),
        // Phones append previews and video after the image; they never reach the decoder.
        body: Body::Jpeg(&bytes[..bytes.len() - rest.len()]),
    })
}

/// Frame facts plus what its scans still owe. A file cut between scans and closed with an end
/// marker decodes to a blurred or colourless image without an error, so the debt is counted here.
struct JpegFrame {
    width: u32,
    height: u32,
    /// Component id and, per coefficient, the low bits not delivered yet.
    components: Vec<(u8, [u8; 64])>,
}

impl JpegFrame {
    fn read(marker: u8, segment: &[u8], limits: &ImageLimits) -> Result<Self, ImageRejection> {
        let mut rest = segment;
        let fixed = take(&mut rest, 6).map_err(|_| ImageRejection::Corrupt)?;
        let (precision, height, width) = (fixed[0], be16(&fixed[1..]), be16(&fixed[3..]));
        let count = usize::from(fixed[5]);
        match count {
            1 | 3 => {}
            4 => return Err(ImageRejection::UnsupportedColor),
            _ => return Err(ImageRejection::Corrupt),
        }
        if precision != 8 {
            return Err(ImageRejection::UnsupportedColor);
        }
        let table = take(&mut rest, count * 3).map_err(|_| ImageRejection::Corrupt)?;
        let mut components = Vec::with_capacity(count);
        let mut samples = 0;
        let mut largest = (0, 0);
        for &[id, sampling, _] in table.as_chunks().0 {
            let (h, v) = (u64::from(sampling >> 4), u64::from(sampling & 15));
            if !(1..=4).contains(&h) || !(1..=4).contains(&v) {
                return Err(ImageRejection::Corrupt);
            }
            samples += h * v;
            largest = (h.max(largest.0), v.max(largest.1));
            components.push((id, [u8::MAX; 64]));
        }
        // RGB output, plus every 16-bit coefficient at once when the file is progressive.
        let coefficients = if marker == 0xc2 {
            (samples * 2).div_ceil(largest.0 * largest.1)
        } else {
            0
        };
        limits.check_dimensions(width, height, 3 + coefficients)?;
        Ok(Self {
            width,
            height,
            components,
        })
    }

    /// Records which coefficients a scan header delivers and to which precision.
    fn scan(&mut self, segment: &[u8]) -> Result<(), ImageRejection> {
        let [count, rest @ ..] = segment else {
            return Err(ImageRejection::Corrupt);
        };
        let (selectors, tail) = rest
            .split_at_checked(usize::from(*count) * 2)
            .ok_or(ImageRejection::Corrupt)?;
        let &[start, end, approximation] = tail else {
            return Err(ImageRejection::Corrupt);
        };
        for &[id, _] in selectors.as_chunks().0 {
            self.components
                .iter_mut()
                .find(|(known, _)| *known == id)
                .and_then(|(_, owed)| owed.get_mut(usize::from(start)..=usize::from(end)))
                .ok_or(ImageRejection::Corrupt)?
                .fill(approximation & 15);
        }
        Ok(())
    }

    fn is_complete(&self) -> bool {
        self.components
            .iter()
            .all(|(_, owed)| owed.iter().all(|bits| *bits == 0))
    }
}

/// Skips entropy-coded data up to the next real marker.
fn after_scan(data: &[u8]) -> Result<&[u8], ImageRejection> {
    data.windows(2)
        .position(|pair| pair[0] == 0xff && !matches!(pair[1], 0x00 | 0xd0..=0xd7 | 0xff))
        .map(|at| &data[at..])
        .ok_or(ImageRejection::Truncated)
}

/// JPEG splits a profile into numbered segments that may arrive in any order.
#[derive(Default)]
struct IccParts<'a> {
    parts: Vec<(u8, &'a [u8])>,
    total: u8,
}

impl<'a> IccParts<'a> {
    fn push(&mut self, part: &'a [u8]) -> Result<(), ImageRejection> {
        let [number, total, data @ ..] = part else {
            return Err(ImageRejection::UnsupportedColor);
        };
        self.total = *total;
        self.parts.push((*number, data));
        Ok(())
    }

    fn join(mut self) -> Result<Option<Vec<u8>>, ImageRejection> {
        if self.parts.is_empty() {
            return Ok(None);
        }
        self.parts.sort_by_key(|(number, _)| *number);
        let complete = self.parts.len() == usize::from(self.total)
            && self
                .parts
                .iter()
                .zip(1..)
                .all(|((number, _), wanted)| *number == wanted);
        if !complete {
            return Err(ImageRejection::UnsupportedColor);
        }
        Ok(Some(
            self.parts
                .iter()
                .flat_map(|(_, data)| *data)
                .copied()
                .collect(),
        ))
    }
}

fn png<'a>(bytes: &'a [u8], limits: &ImageLimits) -> Result<Probe<'a>, ImageRejection> {
    let mut rest = &bytes[PNG_SIGNATURE.len()..];
    let mut size = None;
    let mut orientation = Orientation::UPRIGHT;
    let mut has_icc = false;
    let mut coded = None;
    let mut has_data = false;
    loop {
        let len = take(&mut rest, 4)?;
        let len = (be16(len) << 16 | be16(&len[2..])) as usize;
        let kind = take(&mut rest, 4)?;
        let data = take(&mut rest, len)?;
        // The decoder verifies the checksum itself.
        take(&mut rest, 4)?;
        match (kind, size) {
            (b"IHDR", None) => size = Some(png_header(data, limits)?),
            (b"IHDR", Some(_)) | (_, None) => return Err(ImageRejection::Corrupt),
            (b"acTL" | b"fcTL" | b"fdAT", _) => return Err(ImageRejection::Animated),
            // Primaries, transfer (13 is sRGB), matrix, full range. HDR and BT.2020 are refused.
            (b"cICP", _) => {
                coded = Some(match data {
                    [1, 13, 0, 1] => ColorSource::Srgb,
                    [12, 13, 0, 1] => ColorSource::DisplayP3,
                    _ => return Err(ImageRejection::UnsupportedColor),
                });
            }
            (b"iCCP", _) => has_icc = true,
            (b"eXIf", _) => orientation = Orientation::from_tiff(data),
            (b"IDAT", _) => has_data = true,
            (b"IEND", _) => break,
            _ => {}
        }
    }
    let (Some((width, height)), true) = (size, has_data) else {
        return Err(ImageRejection::Corrupt);
    };
    Ok(Probe {
        format: SourceFormat::Png,
        width,
        height,
        orientation,
        // The PNG standard ranks code points above an embedded profile.
        body: Body::Png {
            bytes: &bytes[..bytes.len() - rest.len()],
            reads_icc: has_icc && coded.is_none(),
        },
        color: coded.unwrap_or(ColorSource::Srgb),
    })
}

fn png_header(data: &[u8], limits: &ImageLimits) -> Result<(u32, u32), ImageRejection> {
    let [
        w0,
        w1,
        w2,
        w3,
        h0,
        h1,
        h2,
        h3,
        _depth,
        _color,
        _,
        _,
        interlace,
    ] = *data
    else {
        return Err(ImageRejection::Corrupt);
    };
    let width = u32::from_be_bytes([w0, w1, w2, w3]);
    let height = u32::from_be_bytes([h0, h1, h2, h3]);
    // Every pixel becomes RGBA; an interlaced file also needs its own full-size buffer.
    limits.check_dimensions(width, height, if interlace == 0 { 4 } else { 8 })?;
    Ok((width, height))
}

fn webp<'a>(bytes: &'a [u8], limits: &ImageLimits) -> Result<Probe<'a>, ImageRejection> {
    let still = Still::parse(bytes)?;
    // RGBA plus the decoder's own ARGB or YUV planes.
    limits.check_dimensions(still.width, still.height, 8)?;
    Ok(Probe {
        format: SourceFormat::Webp,
        width: still.width,
        height: still.height,
        orientation: still.exif.map_or(Orientation::UPRIGHT, |exif| {
            Orientation::from_tiff(exif.strip_prefix(JPEG_EXIF).unwrap_or(exif))
        }),
        color: ColorSource::from_icc(still.icc.map(<[u8]>::to_vec)),
        body: Body::Webp(still),
    })
}
