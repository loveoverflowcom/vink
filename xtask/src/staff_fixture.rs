//! A test-only CSR entry. Cargo owns compiler freshness. The small package is regenerated
//! under the workflow artifact lock, without consulting Product's release receipts.
use crate::{checks, doctor, process, tailwind, web_assets};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

pub const SITE: &str = "target/verify-staff/site";
const FILES: &[&str] = &[
    "index.html",
    "staff-fixture.js",
    "staff-fixture_bg.wasm",
    "staff-fixture.css",
];

pub fn build(root: &Path, release: bool) -> Result<(), String> {
    let bindgen = doctor::require_wasm_bindgen(root)?;
    let profile = if release { "wasm-release" } else { "dev" };
    let target = "wasm32-unknown-unknown";
    let mut cargo = process::cargo(root);
    cargo.args([
        "build",
        "--locked",
        "-p",
        "vink-staff-fixture",
        "--lib",
        "--features",
        "csr",
        "--target",
        target,
        "--profile",
        profile,
    ]);
    process::run(&mut cargo, "build Staff verification consumer")?;
    let output = root.join(SITE);
    let stage = output.with_file_name("pending");
    web_assets::require_local_path(root, &output)?;
    web_assets::require_local_path(root, &stage)?;
    if stage.exists() {
        fs::remove_dir_all(&stage).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let raw = root
        .join("target")
        .join(target)
        .join(if release { profile } else { "debug" })
        .join("vink_staff_fixture.wasm");
    process::run(
        Command::new("wasm-bindgen")
            .args([
                "--target",
                "web",
                "--no-typescript",
                "--out-name",
                "staff-fixture",
                "--out-dir",
            ])
            .arg(&stage)
            .arg(&raw),
        "bind Staff fixture WASM",
    )?;
    tailwind::compile(
        root,
        &root.join(tailwind::STAFF_ENTRY),
        &stage.join("staff-fixture.css"),
        release,
    )?;
    fs::copy(
        root.join("xtask/fixtures/staff-web/index.html"),
        stage.join("index.html"),
    )
    .map_err(|e| e.to_string())?;

    let mut assets = BTreeMap::new();
    for entry in fs::read_dir(&stage).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("invalid fixture filename")?;
        if !FILES.contains(&name) {
            return Err(format!("unexpected Staff fixture asset {name}"));
        }
        let data = fs::read(&path).map_err(|e| e.to_string())?;
        if data.is_empty() {
            return Err(format!("empty Staff fixture asset {name}"));
        }
        assets.insert(name.to_owned(), checks::sha256_hex(&data));
    }
    if assets.len() != FILES.len() {
        return Err("incomplete Staff fixture".into());
    }
    let receipt = serde_json::json!({"consumer":"vink-staff-fixture","profile":profile,
        "target":target,"wasm_bindgen":bindgen,"assets":assets});
    fs::write(
        stage.join("staff-fixture-manifest.json"),
        receipt.to_string(),
    )
    .map_err(|e| e.to_string())?;
    if output.exists() {
        let backup = output.with_file_name("previous");
        web_assets::require_local_path(root, &backup)?;
        web_assets::exchange_packages(&stage, &output, &backup)?;
        fs::remove_dir_all(stage).map_err(|e| e.to_string())
    } else {
        fs::rename(stage, output).map_err(|e| e.to_string())
    }
}
