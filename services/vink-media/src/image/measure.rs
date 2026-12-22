//! Local measurement for AC-04 of #1214, run on demand. The README has the commands and results.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::*;

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("jpg") => "image/jpeg",
        Some("png") => "image/png",
        _ => "image/webp",
    }
}

fn control() -> Control {
    let flag = || Arc::new(AtomicBool::new(false));
    Control::new(Duration::from_secs(60), flag(), flag())
}

/// `VINK_IMAGE_SAMPLES` lists files; with one file, the process peak belongs to that file.
/// `VINK_IMAGE_THREADS` runs them side by side, `VINK_IMAGE_REENCODE` compresses a second time.
#[test]
#[ignore = "measurement: needs VINK_IMAGE_SAMPLES and a release build"]
fn report() {
    let samples: Vec<PathBuf> = std::env::var("VINK_IMAGE_SAMPLES")
        .expect("VINK_IMAGE_SAMPLES")
        .split(':')
        .map(PathBuf::from)
        .collect();
    let out = std::env::var_os("VINK_IMAGE_OUT").map(PathBuf::from);
    let reencode = std::env::var("VINK_IMAGE_REENCODE").ok();
    let threads: usize = std::env::var("VINK_IMAGE_THREADS").map_or(1, |n| n.parse().unwrap());
    let next = AtomicUsize::new(0);
    let limits = ImageLimits::default();
    let started = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(path) = samples.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let bytes = std::fs::read(path).unwrap();
                    let name = path.file_stem().unwrap().to_string_lossy();
                    let start = Instant::now();
                    let (label, output) = if let Some(quality) = &reencode {
                        let probe = Probe::read(mime(path), &bytes, &limits).unwrap();
                        let (mut raster, _) = decode::decode(probe, &control()).unwrap();
                        raster.drop_opaque_alpha();
                        let (width, height) = limits.fit_output(raster.width, raster.height);
                        let raster = raster.resize(width, height).unwrap();
                        let encoded = webp::encode(&raster, quality.parse().unwrap()).unwrap();
                        (format!("q{quality}"), encoded)
                    } else {
                        match normalize(mime(path), &bytes, &limits, &control()) {
                            Ok(image) => (format!("{:?}", image.treatment()), image.bytes),
                            Err(error) => (error.to_string(), Vec::new()),
                        }
                    };
                    let elapsed = start.elapsed().as_millis();
                    println!(
                        "| {name} | {} | {label} | {} | {elapsed} ms |",
                        bytes.len(),
                        output.len()
                    );
                    if let Some(out) = &out {
                        std::fs::write(out.join(format!("{name}.{label}.webp")), output).unwrap();
                    }
                }
            });
        }
    });
    println!(
        "wall {} ms, {threads} threads",
        started.elapsed().as_millis()
    );
}
