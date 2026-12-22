//! Corpus tests. libwebp decodes what the pipeline accepted, so the codec that judged an upload
//! never vouches for its own output.

use std::future::Future;
use std::num::NonZeroUsize;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use super::*;
use crate::MemoryMediaStore;

const JPEG: &str = "image/jpeg";
const PNG: &str = "image/png";
const WEBP: &str = "image/webp";

fn corpus(name: &str) -> Vec<u8> {
    let line = include_str!("../../fixtures/image-corpus.txt")
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
        .unwrap_or_else(|| panic!("no corpus entry {name}"));
    STANDARD.decode(line).unwrap()
}

fn mime_of(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        Some("jpg") => JPEG,
        Some("png") => PNG,
        _ => WEBP,
    }
}

const VALID: [&str; 13] = [
    "upright.png",
    "exif6-gps.jpg",
    "progressive.jpg",
    "gray.jpg",
    "alpha.png",
    "palette-trns.png",
    "gray-alpha.png",
    "lossless-alpha.webp",
    "lossy-metadata.webp",
    "exif6.webp",
    "chrome-opaque.webp",
    "chrome-alpha.webp",
    "chrome-p3.webp",
];

fn control(time: Duration) -> Control {
    let flag = || Arc::new(AtomicBool::new(false));
    Control::new(time, flag(), flag())
}

fn run_with(mime: &str, bytes: &[u8], limits: &ImageLimits) -> Result<NormalizedImage, ImageError> {
    normalize(mime, bytes, limits, &control(limits.deadline))
}

fn run(mime: &str, bytes: &[u8]) -> Result<NormalizedImage, ImageError> {
    run_with(mime, bytes, &ImageLimits::default())
}

fn accept(name: &str) -> NormalizedImage {
    run(mime_of(name), &corpus(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn rejection(mime: &str, bytes: &[u8]) -> ImageRejection {
    match run(mime, bytes) {
        Err(ImageError::Rejected(rejection)) => rejection,
        other => panic!("expected a rejection, got {other:?}"),
    }
}

/// Independent decode to RGBA with libwebp.
fn libwebp(bytes: &[u8]) -> (u32, u32, Vec<[u8; 4]>) {
    let image = ::webp::Decoder::new(bytes)
        .decode()
        .expect("libwebp reads the output");
    let pixels = if image.is_alpha() {
        image.as_chunks().0.to_vec()
    } else {
        let (rgb, _) = image.as_chunks();
        rgb.iter().map(|&[r, g, b]| [r, g, b, 255]).collect()
    };
    (image.width(), image.height(), pixels)
}

/// Reference pixels of a lossless PNG, read with the png crate alone.
fn png_pixels(bytes: &[u8]) -> Vec<[u8; 4]> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::EXPAND);
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut data).unwrap();
    match reader.output_color_type().0 {
        png::ColorType::Rgba => data.as_chunks().0.to_vec(),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks()
            .0
            .iter()
            .map(|&[g, a]| [g, g, g, a])
            .collect(),
        other => panic!("unexpected {other:?}"),
    }
}

fn make_png(
    width: u32,
    height: u32,
    color: png::ColorType,
    data: &[u8],
    icc: Option<Vec<u8>>,
) -> Vec<u8> {
    let mut info = png::Info::with_size(width, height);
    info.color_type = color;
    info.bit_depth = png::BitDepth::Eight;
    info.icc_profile = icc.map(Into::into);
    let mut out = Vec::new();
    let mut writer = png::Encoder::with_info(&mut out, info)
        .unwrap()
        .write_header()
        .unwrap();
    writer.write_image_data(data).unwrap();
    writer.finish().unwrap();
    out
}

/// Appends one chunk with a valid checksum right after `IHDR`.
fn with_png_chunk(png: &[u8], kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = (data.len() as u32).to_be_bytes().to_vec();
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(data);
    let mut crc = u32::MAX;
    for byte in &chunk[4..] {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = crc >> 1 ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    chunk.extend_from_slice(&(!crc).to_be_bytes());
    let mut out = png.to_vec();
    out.splice(33..33, chunk);
    out
}

fn chunk_names(webp: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    let mut at = 12;
    while at < webp.len() {
        names.push(String::from_utf8_lossy(&webp[at..at + 4]).into_owned());
        let len = u32::from_le_bytes(webp[at + 4..at + 8].try_into().unwrap()) as usize;
        at += 8 + len + len % 2;
    }
    names
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn psnr(left: &[[u8; 4]], right: &[[u8; 4]]) -> f64 {
    assert_eq!(left.len(), right.len());
    let squares: f64 = left
        .iter()
        .flatten()
        .zip(right.iter().flatten())
        .map(|(a, b)| f64::from(a.abs_diff(*b)).powi(2))
        .sum();
    10.0 * (255.0_f64.powi(2) / (squares / (left.len() * 4) as f64)).log10()
}

fn near(actual: [u8; 4], expected: [u8; 4], tolerance: u8) {
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(b) <= tolerance),
        "{actual:?} is not within {tolerance} of {expected:?}"
    );
}

// AC-01: upright, same ratio, never enlarged, facts from the output, private metadata gone.

#[test]
fn portrait_photo_is_upright_legible_and_carries_no_private_metadata() {
    let source = corpus("exif6-gps.jpg");
    for secret in [
        &b"Exif"[..],
        b"VinkTestCamera",
        b"PRIVATE-XMP",
        b"PRIVATE-COMMENT",
    ] {
        assert!(contains(&source, secret), "the fixture lost its metadata");
    }
    let image = accept("exif6-gps.jpg");
    assert_eq!((image.width(), image.height()), (120, 176));
    assert_eq!(
        (image.source(), image.treatment()),
        (SourceFormat::Jpeg, Treatment::Encoded)
    );
    assert_eq!(image.mime(), "image/webp");
    assert_eq!(image.digest(), ContentDigest::of_bytes(image.bytes()));
    assert_eq!(chunk_names(image.bytes()), ["VP8 "]);
    for secret in [
        &b"Exif"[..],
        b"EXIF",
        b"VinkTestCamera",
        b"PRIVATE",
        b"xmpmeta",
    ] {
        assert!(!contains(image.bytes(), secret));
    }
    let (width, height, pixels) = libwebp(image.bytes());
    assert_eq!((width, height), (120, 176));
    // The stored rotation or a mirrored page scores below 15 dB against the upright original.
    let fidelity = psnr(&pixels, &png_pixels(&corpus("upright.png")));
    assert!(fidelity > 28.0, "{fidelity:.1} dB");
}

#[test]
fn every_exif_orientation_moves_the_corners_where_the_standard_says() {
    let source = corpus("exif6-gps.jpg");
    let tag = [0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01, 0x00];
    let at = source
        .windows(tag.len())
        .position(|window| window == tag)
        .expect("big-endian orientation entry")
        + tag.len();
    let corners = |image: &NormalizedImage| {
        let (width, height, pixels) = libwebp(image.bytes());
        let (w, h) = (width as usize, height as usize);
        [(8, 8), (w - 9, 8), (8, h - 9), (w - 9, h - 9)].map(|(x, y)| pixels[y * w + x])
    };
    let stored = {
        let mut bytes = source.clone();
        bytes[at] = 1;
        corners(&run(JPEG, &bytes).unwrap())
    };
    // Stored corners (top-left, top-right, bottom-left, bottom-right) in display order.
    for (orientation, order) in [
        (1, [0, 1, 2, 3]),
        (2, [1, 0, 3, 2]),
        (3, [3, 2, 1, 0]),
        (4, [2, 3, 0, 1]),
        (5, [0, 2, 1, 3]),
        (6, [2, 0, 3, 1]),
        (7, [3, 1, 2, 0]),
        (8, [1, 3, 0, 2]),
        // Out of range is shown as stored.
        (9, [0, 1, 2, 3]),
    ] {
        let mut bytes = source.clone();
        bytes[at] = orientation;
        let image = run(JPEG, &bytes).unwrap();
        let swapped = (5..=8).contains(&orientation);
        assert_eq!(image.width() < image.height(), swapped, "{orientation}");
        for (actual, from) in corners(&image).into_iter().zip(order) {
            near(actual, stored[from], 12);
        }
    }
    let rotated = accept("exif6.webp");
    assert_eq!((rotated.width(), rotated.height()), (60, 88));
    assert_eq!(rotated.treatment(), Treatment::Encoded);
}

#[test]
fn output_keeps_the_ratio_fits_the_area_and_is_never_enlarged() {
    let limits = ImageLimits::default();
    for (width, height) in [(1, 1), (1_920, 1_920), (1_080, 2_400), (3_000, 1_000)] {
        assert_eq!(limits.fit_output(width, height), (width, height));
    }
    for (width, height) in [(5_712, 4_284), (4_032, 3_024), (1_080, 8_000), (8_192, 460)] {
        let (w, h) = limits.fit_output(width, height);
        assert!(u64::from(w) * u64::from(h) <= limits.max_output_pixels);
        assert!(w <= width && h <= height);
        // One pixel of rounding on the short edge is the most the ratio may move.
        let ideal = f64::from(w) * f64::from(height) / f64::from(width);
        assert!((ideal - f64::from(h)).abs() <= f64::from(height) / f64::from(width) + 1.0);
    }

    let small = ImageLimits {
        max_output_pixels: 60 * 88,
        ..limits
    };
    let image = run_with(PNG, &corpus("upright.png"), &small).unwrap();
    assert_eq!((image.width(), image.height()), (60, 88));
}

// AC-02: refused with a reason, from the header alone when size is the reason.

#[test]
fn unsupported_animated_and_mislabelled_files_are_refused_with_their_reason() {
    use ImageRejection::{Animated, TypeMismatch, UnsupportedColor, UnsupportedType};
    let svg = b"<svg xmlns='http://www.w3.org/2000/svg'><script/></svg>";
    for mime in ["image/svg+xml", PNG, JPEG, WEBP] {
        assert_eq!(rejection(mime, svg), UnsupportedType);
    }
    for gif in ["still.gif", "animated.gif"] {
        for mime in ["image/gif", PNG] {
            assert_eq!(rejection(mime, &corpus(gif)), UnsupportedType);
        }
    }
    assert_eq!(rejection(PNG, &corpus("animated.png")), Animated);
    assert_eq!(rejection(WEBP, &corpus("animated.webp")), Animated);
    assert_eq!(
        rejection(PNG, &corpus("gray.jpg")),
        TypeMismatch {
            declared: SourceFormat::Png,
            detected: SourceFormat::Jpeg
        }
    );
    for mime in ["", "image/*", "text/html", "application/octet-stream"] {
        assert_eq!(rejection(mime, &corpus("alpha.png")), UnsupportedType);
    }
    assert!(run("IMAGE/PNG; charset=binary", &corpus("alpha.png")).is_ok());
    assert_eq!(rejection(PNG, b""), UnsupportedType);
    assert_eq!(rejection(JPEG, &corpus("cmyk.jpg")), UnsupportedColor);
}

#[test]
fn every_cut_of_every_valid_file_is_refused() {
    for name in VALID {
        let bytes = corpus(name);
        for len in 0..bytes.len() {
            let refused = rejection(mime_of(name), &bytes[..len]);
            assert!(
                matches!(
                    refused,
                    ImageRejection::Truncated | ImageRejection::UnsupportedType
                ),
                "{name} cut at {len}: {refused:?}"
            );
        }
    }
}

#[test]
fn a_cut_scan_with_a_forged_end_marker_is_refused() {
    for name in ["exif6-gps.jpg", "progressive.jpg", "gray.jpg"] {
        let bytes = corpus(name);
        for tenths in 5..=9 {
            let mut forged = bytes[..bytes.len() * tenths / 10].to_vec();
            forged.extend_from_slice(&[0xff, 0xd9]);
            if (name, tenths) == ("progressive.jpg", 9) {
                // Inside the last refinement scan every pixel already exists; only the finest
                // bits of some are missing, and no decoder can tell.
                let (_, _, partial) = libwebp(run(JPEG, &forged).unwrap().bytes());
                let (_, _, whole) = libwebp(accept(name).bytes());
                assert!(psnr(&partial, &whole) > 30.0);
                continue;
            }
            let refused = rejection(JPEG, &forged);
            assert!(
                matches!(refused, ImageRejection::Truncated | ImageRejection::Corrupt),
                "{name} at {tenths}/10: {refused:?}"
            );
        }
    }
}

#[test]
fn damaged_bytes_never_panic_or_escape_verification() {
    for name in VALID {
        let bytes = corpus(name);
        for at in (0..bytes.len()).step_by(bytes.len() / 60 + 1) {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0x55;
            match run(mime_of(name), &damaged) {
                Ok(image) => {
                    let (width, height, _) = libwebp(image.bytes());
                    assert_eq!((width, height), (image.width(), image.height()));
                }
                Err(error) => assert!(matches!(error, ImageError::Rejected(_)), "{name}: {error}"),
            }
        }
    }
    let mut damaged = corpus("upright.png");
    let middle = damaged.len() / 2;
    damaged[middle] ^= 1;
    assert_eq!(rejection(PNG, &damaged), ImageRejection::Corrupt);
}

#[test]
fn hostile_sizes_are_refused_from_the_header_without_a_pixel_buffer() {
    let probe = |mime: &str, bytes: &[u8]| {
        Probe::read(mime, bytes, &ImageLimits::default()).map(|probe| (probe.width, probe.height))
    };
    let mut huge_png = corpus("alpha.png");
    huge_png[16..24].fill(0xff);
    assert_eq!(
        probe(PNG, &huge_png),
        Err(ImageRejection::TooLarge {
            width: u32::MAX,
            height: u32::MAX
        })
    );
    let jpeg = corpus("gray.jpg");
    let frame = jpeg
        .windows(2)
        .position(|pair| pair == [0xff, 0xc0])
        .unwrap();
    let mut huge_jpeg = jpeg.clone();
    huge_jpeg[frame + 5..frame + 9].fill(0xff);
    assert_eq!(
        probe(JPEG, &huge_jpeg),
        Err(ImageRejection::TooLarge {
            width: 65_535,
            height: 65_535
        })
    );
    let mut zero_jpeg = jpeg.clone();
    zero_jpeg[frame + 5..frame + 7].fill(0);
    assert_eq!(probe(JPEG, &zero_jpeg), Err(ImageRejection::Corrupt));
    // A second frame header could show the check one size and the decoder another.
    let mut twice = jpeg.clone();
    let header = jpeg[frame..frame + 13].to_vec();
    twice.splice(frame..frame, header);
    assert_eq!(probe(JPEG, &twice), Err(ImageRejection::Corrupt));

    let mut huge_webp = corpus("lossless-alpha.webp");
    huge_webp[21..25].copy_from_slice(&0x0fff_ffff_u32.to_le_bytes());
    assert_eq!(
        probe(WEBP, &huge_webp),
        Err(ImageRejection::TooLarge {
            width: 16_384,
            height: 16_384
        })
    );
    let mut lying_canvas = corpus("chrome-alpha.webp");
    lying_canvas[24..30].fill(0xff);
    assert_eq!(probe(WEBP, &lying_canvas), Err(ImageRejection::Corrupt));
    let mut lying_chunk = corpus("chrome-alpha.webp");
    lying_chunk[16..20].fill(0xff);
    assert_eq!(probe(WEBP, &lying_chunk), Err(ImageRejection::Truncated));
}

#[test]
fn byte_edge_pixel_and_memory_limits_each_refuse_at_the_first_excess() {
    let bytes = corpus("upright.png");
    let fits = ImageLimits {
        max_input_bytes: bytes.len(),
        max_edge: 176,
        max_pixels: 120 * 176,
        max_working_bytes: 120 * 176 * 36,
        ..ImageLimits::default()
    };
    assert!(run_with(PNG, &bytes, &fits).is_ok());
    let too_large = ImageRejection::TooLarge {
        width: 120,
        height: 176,
    };
    for (limits, expected) in [
        (
            ImageLimits {
                max_input_bytes: bytes.len() - 1,
                ..fits
            },
            ImageRejection::TooManyBytes {
                limit: bytes.len() - 1,
            },
        ),
        (
            ImageLimits {
                max_edge: 175,
                ..fits
            },
            too_large,
        ),
        (
            ImageLimits {
                max_pixels: 120 * 176 - 1,
                ..fits
            },
            too_large,
        ),
        (
            ImageLimits {
                max_working_bytes: 120 * 176 * 36 - 1,
                ..fits
            },
            ImageRejection::TooMuchMemory {
                needed: 120 * 176 * 36,
                limit: 120 * 176 * 36 - 1,
            },
        ),
    ] {
        assert_eq!(
            run_with(PNG, &bytes, &limits),
            Err(ImageError::Rejected(expected))
        );
    }
    // A progressive file holds its coefficients too, so the same size needs more.
    let budget = |name: &str| {
        let limits = ImageLimits {
            max_working_bytes: 0,
            ..ImageLimits::default()
        };
        match Probe::read(JPEG, &corpus(name), &limits) {
            Err(ImageRejection::TooMuchMemory { needed, .. }) => needed / (60 * 88),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!((budget("gray.jpg"), budget("progressive.jpg")), (35, 38));
}

// AC-03: transparency and colour follow the written policy.

#[test]
fn transparency_survives_every_source_that_has_it() {
    for name in ["alpha.png", "palette-trns.png", "gray-alpha.png"] {
        let source = png_pixels(&corpus(name));
        let image = accept(name);
        assert!(image.has_alpha(), "{name}");
        assert_eq!(chunk_names(image.bytes()), ["VP8X", "ALPH", "VP8 "]);
        let (_, _, pixels) = libwebp(image.bytes());
        assert!(source.iter().any(|pixel| pixel[3] == 0));
        for (before, after) in source.iter().zip(&pixels) {
            assert_eq!(before[3], after[3], "{name}: alpha is stored without loss");
        }
        // Well inside the opaque square and the half-transparent one.
        for at in [24 * 64 + 16, 40 * 64 + 50] {
            near(pixels[at], source[at], 24);
        }
    }
}

#[test]
fn shrinking_does_not_darken_the_edge_of_a_transparent_image() {
    let mut data = vec![0; 64 * 64 * 4];
    for (at, pixel) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if (at % 64) + (at / 64) < 64 {
            *pixel = [230, 230, 230, 255];
        }
    }
    let limits = ImageLimits {
        max_output_pixels: 24 * 24,
        ..ImageLimits::default()
    };
    let source = make_png(64, 64, png::ColorType::Rgba, &data, None);
    let (raster, _) = decode::decode(
        Probe::read(PNG, &source, &limits).unwrap(),
        &control(limits.deadline),
    )
    .unwrap();
    let small = raster.resize(24, 24).unwrap();
    let (pixels, _) = small.data.as_chunks::<4>();
    assert!(pixels.iter().any(|pixel| (32..224).contains(&pixel[3])));
    for pixel in pixels.iter().filter(|pixel| pixel[3] >= 32) {
        assert!(pixel[0] >= 220, "dark fringe {pixel:?}");
    }
    assert!(run_with(PNG, &source, &limits).unwrap().has_alpha());
}

#[test]
fn an_unused_alpha_channel_is_dropped() {
    let data = [90, 120, 200, 255].repeat(32 * 32);
    let image = run(PNG, &make_png(32, 32, png::ColorType::Rgba, &data, None)).unwrap();
    assert!(!image.has_alpha());
    assert_eq!(chunk_names(image.bytes()), ["VP8 "]);
}

/// CHOICE-01: an image the client already compressed keeps its exact pixels.
#[test]
fn a_webp_within_the_limits_is_repackaged_not_compressed_again() {
    for (name, chunks) in [
        ("lossy-metadata.webp", &["VP8 "][..]),
        ("chrome-opaque.webp", &["VP8 "]),
        ("chrome-alpha.webp", &["VP8X", "ALPH", "VP8 "]),
        ("lossless-alpha.webp", &["VP8L"]),
    ] {
        let source = corpus(name);
        let image = accept(name);
        assert_eq!(image.treatment(), Treatment::Repackaged, "{name}");
        assert_eq!(chunk_names(image.bytes()), chunks, "{name}");
        assert_eq!(libwebp(image.bytes()), libwebp(&source), "{name}");
        // Admitting the stored file again changes nothing.
        assert_eq!(run(WEBP, image.bytes()).unwrap().bytes(), image.bytes());
    }
    let metadata = accept("lossy-metadata.webp");
    assert!(contains(&corpus("lossy-metadata.webp"), b"PRIVATE-XMP"));
    assert!(!contains(metadata.bytes(), b"PRIVATE-XMP"));

    let shrunk = ImageLimits {
        max_output_pixels: 1_000,
        ..ImageLimits::default()
    };
    let image = run_with(WEBP, &corpus("chrome-opaque.webp"), &shrunk).unwrap();
    assert_eq!(image.treatment(), Treatment::Encoded);
}

#[test]
fn embedded_colour_is_converted_and_unreadable_colour_is_refused() {
    // Chrome painted `rgb(200, 40, 40)` and white on a Display P3 canvas.
    let (width, _, pixels) = libwebp(accept("chrome-p3.webp").bytes());
    assert_eq!(accept("chrome-p3.webp").treatment(), Treatment::Encoded);
    near(pixels[16 * width as usize + 16], [200, 40, 40, 255], 8);
    let (_, _, unconverted) = libwebp(&corpus("chrome-p3.webp"));
    assert!(unconverted[16 * width as usize + 16][0] < 190);

    // Linear mid-grey is much lighter once written as sRGB.
    let linear = moxcms::ColorProfile::new_gray_with_gamma(1.0)
        .encode()
        .unwrap();
    for (color, channels) in [
        (png::ColorType::Grayscale, &[128][..]),
        (png::ColorType::GrayscaleAlpha, &[128, 90]),
    ] {
        let source = make_png(16, 16, color, &channels.repeat(256), Some(linear.clone()));
        let (_, _, pixels) = libwebp(run(PNG, &source).unwrap().bytes());
        let alpha = channels.get(1).copied().unwrap_or(255);
        near(pixels[100], [188, 188, 188, alpha], 4);
    }

    let plain = make_png(16, 16, png::ColorType::Rgb, &[9; 768], None);
    let hdr = with_png_chunk(&plain, b"cICP", &[9, 16, 0, 1]);
    assert_eq!(rejection(PNG, &hdr), ImageRejection::UnsupportedColor);
    // The same red as an Apple screenshot states it, by code point instead of profile.
    let red = make_png(
        16,
        16,
        png::ColorType::Rgb,
        &[184, 54, 47].repeat(256),
        None,
    );
    let screenshot = with_png_chunk(&red, b"cICP", &[12, 13, 0, 1]);
    let (_, _, pixels) = libwebp(run(PNG, &screenshot).unwrap().bytes());
    near(pixels[100], [200, 40, 40, 255], 6);
    let garbage = make_png(16, 16, png::ColorType::Rgb, &[9; 768], Some(vec![7; 300]));
    assert_eq!(rejection(PNG, &garbage), ImageRejection::UnsupportedColor);
    let unreadable = with_png_chunk(&plain, b"iCCP", b"name\0\0not zlib");
    assert_eq!(
        rejection(PNG, &unreadable),
        ImageRejection::UnsupportedColor
    );
    // Code points outrank the profile, so the unreadable one no longer matters.
    assert!(run(PNG, &with_png_chunk(&unreadable, b"cICP", &[1, 13, 0, 1])).is_ok());
}

// Workers: isolated from the caller, bounded and cancellable.

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let waker = Waker::from(Arc::new(Unpark(thread::current())));
    loop {
        match future.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Ready(output) => return output,
            Poll::Pending => thread::park(),
        }
    }
}

fn workers(threads: usize, waiting: usize, limits: ImageLimits) -> ImageWorkers {
    ImageWorkers::start(ImageWorkersConfig {
        threads: NonZeroUsize::new(threads).unwrap(),
        waiting,
        limits,
    })
    .unwrap()
}

/// Slow enough in every build to still be running when the next line executes.
fn slow_png() -> Vec<u8> {
    let data: Vec<u8> = (0..1_500_u32 * 1_500 * 3)
        .map(|at| (at.wrapping_mul(at) / 7) as u8)
        .collect();
    make_png(1_500, 1_500, png::ColorType::Rgb, &data, None)
}

#[test]
fn only_verified_images_reach_the_store() {
    let workers = workers(2, 32, ImageLimits::default());
    let store = MemoryMediaStore::new();
    let names = VALID.into_iter().chain([
        "cmyk.jpg",
        "animated.png",
        "animated.webp",
        "animated.gif",
        "still.gif",
    ]);
    let tasks: Vec<_> = names
        .map(|name| (name, workers.submit(mime_of(name), corpus(name)).unwrap()))
        .collect();
    for (name, task) in tasks {
        let key = ObjectKey::generate();
        match block_on(task) {
            Ok(image) => {
                let receipt = put_image(&store, &key, &image).unwrap();
                assert_eq!(receipt.digest, image.digest());
                assert_eq!(store.read(&key).unwrap(), image.bytes());
                assert!(VALID.contains(&name));
            }
            Err(error) => {
                assert!(matches!(error, ImageError::Rejected(_)), "{name}: {error}");
                assert!(!VALID.contains(&name), "{name}: {error}");
                assert_eq!(store.read(&key), Err(StoreError::NotFound { key }));
            }
        }
    }
}

#[test]
fn a_full_pool_answers_busy_and_a_dropped_task_frees_it() {
    let workers = workers(1, 1, ImageLimits::default());
    let slow = slow_png();
    let mut accepted = Vec::new();
    let refused = loop {
        match workers.submit(PNG, slow.clone()) {
            Ok(task) => accepted.push(task),
            Err(error) => break error,
        }
        // One running, one waiting, and at most one more taken while the thread woke up.
        assert!(accepted.len() <= 3);
    };
    assert_eq!(refused, ImageError::Busy);
    drop(accepted);
    loop {
        match workers.submit(PNG, corpus("alpha.png")) {
            Ok(task) => break assert!(block_on(task).is_ok()),
            Err(error) => assert_eq!(error, ImageError::Busy),
        }
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn deadline_and_shutdown_are_answers_not_hangs() {
    let expired = ImageLimits {
        deadline: Duration::ZERO,
        ..ImageLimits::default()
    };
    let pool = workers(1, 1, expired);
    let task = pool.submit(PNG, corpus("alpha.png")).unwrap();
    assert_eq!(block_on(task), Err(ImageError::DeadlineExceeded));
    let oversized = vec![0; expired.max_input_bytes + 1];
    assert!(matches!(
        pool.submit(PNG, oversized),
        Err(ImageError::Rejected(ImageRejection::TooManyBytes { .. }))
    ));

    let pool = workers(1, 4, ImageLimits::default());
    let slow = slow_png();
    let tasks: Vec<_> = (0..4)
        .map(|_| pool.submit(PNG, slow.clone()).unwrap())
        .collect();
    drop(pool);
    let outcomes: Vec<_> = tasks.into_iter().map(block_on).collect();
    assert_eq!(outcomes.last(), Some(&Err(ImageError::Cancelled)));
    assert!(
        outcomes
            .iter()
            .all(|outcome| outcome.is_ok() || *outcome == Err(ImageError::Cancelled))
    );
}

/// The JPEG decoder polls the same signal between block rows.
#[test]
fn a_running_jpeg_decode_reports_why_it_stopped() {
    let bytes = corpus("exif6-gps.jpg");
    let probe = Probe::read(JPEG, &bytes, &ImageLimits::default()).unwrap();
    assert!(matches!(
        decode::decode(probe, &control(Duration::ZERO)),
        Err(ImageError::DeadlineExceeded)
    ));
}
