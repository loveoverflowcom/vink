//! The one EXIF fact the pipeline needs. Everything else in EXIF is dropped unread.

const ORIENTATION_TAG: u16 = 0x0112;
const TYPE_SHORT: u16 = 3;

/// EXIF orientation 1–8: how stored pixels map to the upright image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Orientation(u8);

impl Orientation {
    pub(super) const UPRIGHT: Self = Self(1);

    /// Reads IFD0 of a TIFF block. Browsers show an image with unreadable or out-of-range
    /// orientation as stored, so that is the answer here too.
    pub(super) fn from_tiff(tiff: &[u8]) -> Self {
        read(tiff).map_or(Self::UPRIGHT, Self)
    }

    pub(super) fn is_upright(self) -> bool {
        self == Self::UPRIGHT
    }

    pub(super) fn swaps_axes(self) -> bool {
        self.0 >= 5
    }

    /// Stored position of upright pixel `(x, y)` in an image stored as `width` × `height`.
    pub(super) fn source(self, x: usize, y: usize, width: usize, height: usize) -> (usize, usize) {
        match self.0 {
            2 => (width - 1 - x, y),
            3 => (width - 1 - x, height - 1 - y),
            4 => (x, height - 1 - y),
            5 => (y, x),
            6 => (y, height - 1 - x),
            7 => (width - 1 - y, height - 1 - x),
            8 => (width - 1 - y, x),
            _ => (x, y),
        }
    }
}

fn read(tiff: &[u8]) -> Option<u8> {
    let little = match tiff.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let bytes = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    };
    let offset: [u8; 4] = tiff.get(4..8)?.try_into().ok()?;
    let ifd = usize::try_from(if little {
        u32::from_le_bytes(offset)
    } else {
        u32::from_be_bytes(offset)
    })
    .ok()?;
    let entries = ifd.checked_add(2)?;
    (0..usize::from(u16_at(ifd)?)).find_map(|index| {
        let entry = entries.checked_add(index * 12)?;
        let is_orientation =
            u16_at(entry)? == ORIENTATION_TAG && u16_at(entry.checked_add(2)?)? == TYPE_SHORT;
        let value = u8::try_from(u16_at(entry.checked_add(8)?)?).ok()?;
        (is_orientation && (1..=8).contains(&value)).then_some(value)
    })
}
