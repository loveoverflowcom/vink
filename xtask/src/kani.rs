//! Owner-local Kani harnesses. xtask never installs the verifier or its bundled toolchain; CI
//! installs the pinned release first. Each manifest compiles production sources in place. The
//! lane requires every `#[kani::proof]` in the manifest's registered harness files to be
//! verified, so a harness module that is compiled out, an unregistered harness file or a
//! manifest that finds nothing cannot pass silently.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::Stdio;

use crate::process::{Report, cargo};

pub const VERSION: &str = "0.68.0";

/// Each owner-local manifest and every file holding harnesses it compiles. A manifest verifies
/// all harnesses in its crate, so a new proof file must be registered here or the count fails.
pub const MANIFESTS: [(&str, &[&str]); 2] = [
    (
        "packages/expressions/kani/Cargo.toml",
        &["packages/expressions/src/proofs.rs"],
    ),
    (
        "services/vink-app/kani/Cargo.toml",
        &[
            "services/vink-app/src/domain/discussion/proofs.rs",
            "services/vink-app/src/domain/endorsement/proofs.rs",
            "services/vink-app/src/domain/reputation/proofs.rs",
            "services/vink-app/src/domain/taxonomy/proofs.rs",
        ],
    ),
];

pub fn verify(report: &mut Report) -> bool {
    let root = crate::root();
    if !report.step(&format!("kani: cargo-kani {VERSION}"), || version(&root)) {
        return false;
    }
    for (manifest, files) in MANIFESTS {
        let name = format!("kani: {manifest}");
        if !report.step(&name, || run(&root, manifest, files)) {
            return false;
        }
    }
    true
}

fn matches_version(printed: &str, expected: &str) -> bool {
    let first_line = printed.trim().lines().next().unwrap_or("");
    first_line == format!("cargo-kani {expected}")
        || first_line == format!("Kani Rust Verifier {expected} (cargo plugin)")
}

fn version(root: &Path) -> Result<(), String> {
    let output = cargo(root)
        .args(["kani", "--version"])
        .output()
        .map_err(|e| format!("cannot start cargo: {e}"))?;
    let printed = String::from_utf8_lossy(&output.stdout);
    let found = printed.trim();
    let install =
        format!("cargo install --locked kani-verifier --version {VERSION} && cargo kani setup");
    if output.status.success() && matches_version(found, VERSION) {
        Ok(())
    } else if output.status.success() {
        Err(format!(
            "found `{found}`, the pin is {VERSION}; reinstall with `{install}`"
        ))
    } else {
        Err(format!("cargo-kani is not installed; run `{install}`"))
    }
}

/// Streams Kani's output and requires its own summary to count exactly the harnesses in the
/// registered source files, all verified.
fn run(root: &Path, manifest: &str, files: &[&str]) -> Result<(), String> {
    let mut expected = 0;
    for file in files {
        let source = std::fs::read_to_string(root.join(file))
            .map_err(|e| format!("cannot read {file}: {e}"))?;
        let declared = source.matches("#[kani::proof]").count();
        if declared == 0 {
            return Err(format!("{file} declares no #[kani::proof] harness"));
        }
        expected += declared;
    }
    if expected == 0 {
        return Err(format!("{manifest} registers no proof files"));
    }
    println!("==> cargo kani --manifest-path {manifest} ({expected} harnesses)");
    let mut command = cargo(root);
    if crate::process::locally_managed() {
        // Kani 0.67 appends "kani" to Cargo's target directory and looks for its
        // intermediate metadata there too. Keep both sets of files in this checkout.
        command.env("CARGO_BUILD_BUILD_DIR", root.join("target/kani"));
    }
    let mut child = command
        .args(["kani", "--manifest-path", manifest])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start cargo kani: {e}"))?;
    let stdout = child.stdout.take().expect("Kani stdout was piped");
    let summary = check_summary(BufReader::new(stdout), expected);
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("cargo kani exited with {status}"));
    }
    summary
}

fn check_summary(output: impl BufRead, expected: usize) -> Result<(), String> {
    let wanted = format!(
        "Complete - {expected} successfully verified harnesses, 0 failures, {expected} total."
    );
    // Drain the pipe to EOF even after a violation: returning early would leave Kani
    // blocked on a full pipe while the caller waits for it to exit.
    let mut summary = None;
    let mut violation = None;
    for line in output.split(b'\n') {
        let line = match line {
            Ok(line) => line,
            Err(e) => return Err(format!("cannot read Kani output: {e}")),
        };
        let Ok(line) = String::from_utf8(line) else {
            violation.get_or_insert_with(|| "Kani output is not UTF-8".to_string());
            continue;
        };
        println!("{line}");
        if line.starts_with("Complete - ") && summary.replace(line).is_some() {
            violation.get_or_insert_with(|| {
                "Kani reported multiple summaries for one manifest".to_string()
            });
        }
    }
    if let Some(violation) = violation {
        return Err(violation);
    }
    match summary {
        Some(line) if line == wanted => Ok(()),
        Some(line) => Err(format!("expected `{wanted}`, Kani reported `{line}`")),
        None => Err(format!(
            "missing Kani summary for {expected} registered harnesses"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_manifest_requires_one_complete_readable_summary() {
        let ok = "Complete - 3 successfully verified harnesses, 0 failures, 3 total.\n";
        assert!(check_summary(ok.as_bytes(), 3).is_ok());
        for output in [
            "".as_bytes(),
            b"Checking harness partial...",
            b"Complete - 0 successfully verified harnesses, 0 failures, 0 total.",
            b"Complete - 2 successfully verified harnesses, 1 failures, 3 total.",
            b"Complete - 3 successfully verified harnesses, 0 failures,",
            format!("{ok}{ok}").as_bytes(),
            &[ok.as_bytes(), &[0xff]].concat(),
        ] {
            assert!(check_summary(output, 3).is_err());
        }
        assert!(check_summary(ok.as_bytes(), 4).is_err());
    }

    #[test]
    fn matches_both_legacy_and_068_version_formats() {
        assert!(matches_version("cargo-kani 0.67.0\n", "0.67.0"));
        assert!(matches_version(
            "Kani Rust Verifier 0.68.0 (cargo plugin)\nCBMC 6.11.0\n",
            "0.68.0"
        ));
        assert!(!matches_version(
            "Kani Rust Verifier 0.67.0 (cargo plugin)\n",
            "0.68.0"
        ));
    }

    #[test]
    fn every_manifest_and_harness_file_exists() {
        let root = crate::root();
        for (manifest, files) in MANIFESTS {
            assert!(root.join(manifest).is_file(), "{manifest}");
            for file in files {
                let source = std::fs::read_to_string(root.join(file)).unwrap();
                assert!(source.contains("#[kani::proof]"), "{file}");
            }
        }
    }
}
