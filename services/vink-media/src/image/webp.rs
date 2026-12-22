//! Still WebP: strict container parsing, metadata-free repackaging and the lossy encoder.

use std::io::Cursor;

use super::probe::take;
use super::raster::Raster;
use super::{ImageError, ImageRejection};

/// Quality of the single lossy pass; compared with other settings in the crate README.
pub(super) const QUALITY: f32 = 82.0;

const ALPHA_FLAG: u8 = 0x10;
const ANIMATION_FLAG: u8 = 0x02;

/// One still frame and the chunks around it.
#[derive(Debug)]
pub(super) struct Still<'a> {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) icc: Option<&'a [u8]>,
    pub(super) exif: Option<&'a [u8]>,
    frame: Frame<'a>,
    /// Chunks other than the frame, its alpha and the extended header.
    extras: usize,
}

#[derive(Clone, Copy, Debug)]
enum Frame<'a> {
    Lossy {
        data: &'a [u8],
        alpha: Option<&'a [u8]>,
    },
    Lossless(&'a [u8]),
}

impl<'a> Still<'a> {
    pub(super) fn parse(bytes: &'a [u8]) -> Result<Self, ImageRejection> {
        let mut rest = bytes;
        let header = take(&mut rest, 12)?;
        let riff_len = le32(&header[4..]);
        // The declared length counts the `WEBP` tag already taken; later bytes are not the image.
        let mut rest = take(
            &mut rest,
            riff_len.checked_sub(4).ok_or(ImageRejection::Corrupt)?,
        )?;

        let mut canvas = None;
        let (mut icc, mut exif, mut alpha, mut frame) = (None, None, None, None);
        let mut extras = 0;
        while !rest.is_empty() {
            let head = take(&mut rest, 8)?;
            let len = le32(&head[4..]);
            let data = take(&mut rest, len)?;
            if len % 2 == 1 {
                take(&mut rest, 1)?;
            }
            let first = canvas.is_none() && frame.is_none() && extras == 0;
            match &head[..4] {
                b"VP8X" if first && len == 10 => {
                    if data[0] & ANIMATION_FLAG != 0 {
                        return Err(ImageRejection::Animated);
                    }
                    canvas = Some((1 + le24(&data[4..]), 1 + le24(&data[7..])));
                }
                b"ANIM" | b"ANMF" => return Err(ImageRejection::Animated),
                b"ALPH" if canvas.is_some() && alpha.is_none() && frame.is_none() => {
                    alpha = Some(data);
                }
                b"VP8 " if frame.is_none() => {
                    frame = Some((lossy_size(data)?, Frame::Lossy { data, alpha }));
                }
                b"VP8L" if frame.is_none() && alpha.is_none() => {
                    frame = Some((lossless_size(data)?, Frame::Lossless(data)));
                }
                b"VP8X" | b"ALPH" | b"VP8 " | b"VP8L" => return Err(ImageRejection::Corrupt),
                other => {
                    extras += 1;
                    match other {
                        b"ICCP" if icc.is_none() => icc = Some(data),
                        b"EXIF" if exif.is_none() => exif = Some(data),
                        _ => {}
                    }
                }
            }
        }
        let ((width, height), frame) = frame.ok_or(ImageRejection::Truncated)?;
        if canvas.is_some_and(|size| size != (width, height)) {
            return Err(ImageRejection::Corrupt);
        }
        Ok(Self {
            width,
            height,
            icc,
            exif,
            frame,
            extras,
        })
    }

    /// Whether the file holds the image and nothing else.
    pub(super) fn is_bare(&self) -> bool {
        self.extras == 0
    }

    /// Decodes the frame alone: it goes through [`Self::repackage`] first, so chunks this parser
    /// skipped cannot influence the decoder.
    pub(super) fn decode(&self) -> Result<Raster, ImageError> {
        let bare = self.repackage(true);
        let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bare.as_slice()))
            .map_err(|_| ImageRejection::Corrupt)?;
        if decoder.dimensions() != (self.width, self.height) || decoder.is_animated() {
            return Err(ImageRejection::Corrupt.into());
        }
        let len = decoder.output_buffer_size().ok_or(ImageError::Failed)?;
        let mut data = vec![0; len];
        decoder
            .read_image(&mut data)
            .map_err(|_| ImageRejection::Corrupt)?;
        Raster::new(self.width, self.height, data).ok_or(ImageError::Failed)
    }

    /// Whether libwebp, the decoder inside browsers, also reads the bare image. The Rust decoder
    /// forgives a frame that runs a few bits past its end; browsers show a broken image for it.
    /// This is the only place C code reads uploaded bytes, and only after the memory-safe decoder
    /// accepted the same frame.
    pub(super) fn is_portable(bare: &[u8]) -> bool {
        webp::Decoder::new(bare).decode().is_some()
    }

    /// Writes the unchanged bitstream into a new container that has no other chunk.
    pub(super) fn repackage(&self, keep_alpha: bool) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WEBP".to_vec();
        match self.frame {
            Frame::Lossless(data) => push_chunk(&mut out, b"VP8L", data),
            Frame::Lossy { data, alpha } => {
                if let Some(alpha) = alpha.filter(|_| keep_alpha) {
                    let mut canvas = [0; 10];
                    canvas[0] = ALPHA_FLAG;
                    canvas[4..7].copy_from_slice(&(self.width - 1).to_le_bytes()[..3]);
                    canvas[7..].copy_from_slice(&(self.height - 1).to_le_bytes()[..3]);
                    push_chunk(&mut out, b"VP8X", &canvas);
                    push_chunk(&mut out, b"ALPH", alpha);
                }
                push_chunk(&mut out, b"VP8 ", data);
            }
        }
        let riff_len = (out.len() - 8) as u32;
        out[4..8].copy_from_slice(&riff_len.to_le_bytes());
        out
    }
}

fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(kind);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
}

fn lossy_size(data: &[u8]) -> Result<(u32, u32), ImageRejection> {
    let mut rest = data;
    let head = take(&mut rest, 10)?;
    let tag = le24(head);
    let is_shown_key_frame = tag & 1 == 0 && tag >> 4 & 1 == 1;
    if !is_shown_key_frame || head[3..6] != [0x9d, 0x01, 0x2a] {
        return Err(ImageRejection::Corrupt);
    }
    // The first partition's length is explicit; the rest of the chunk belongs to the others.
    if (tag >> 5) as usize > rest.len() {
        return Err(ImageRejection::Truncated);
    }
    let edge = |at: usize| u32::from(u16::from_le_bytes([head[at], head[at + 1]])) & 0x3fff;
    Ok((edge(6), edge(8)))
}

fn lossless_size(data: &[u8]) -> Result<(u32, u32), ImageRejection> {
    let head = take(&mut &*data, 5)?;
    let bits = le32(&head[1..]) as u32;
    if head[0] != 0x2f || bits >> 29 != 0 {
        return Err(ImageRejection::Corrupt);
    }
    Ok((1 + (bits & 0x3fff), 1 + (bits >> 14 & 0x3fff)))
}

fn le24(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0])
}

fn le32(bytes: &[u8]) -> usize {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize
}

/// Encodes once as lossy WebP. Alpha, when present, is stored without loss.
pub(super) fn encode(raster: &Raster, quality: f32) -> Result<Vec<u8>, ImageError> {
    let mut config = webp::WebPConfig::new().map_err(|()| ImageError::Failed)?;
    config.quality = quality;
    config.method = 4;
    config.alpha_compression = 1;
    config.alpha_quality = 100;
    let encoder = if raster.has_alpha() {
        webp::Encoder::from_rgba(&raster.data, raster.width, raster.height)
    } else {
        webp::Encoder::from_rgb(&raster.data, raster.width, raster.height)
    };
    encoder
        .encode_advanced(&config)
        .map(|memory| memory.to_vec())
        .map_err(|_| ImageError::Failed)
}
