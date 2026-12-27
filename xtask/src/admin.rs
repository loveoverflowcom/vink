//! Vink Admin's CSR package (`cargo xtask build admin`), the artifact behind `admin.vink.forum`.
//! Cargo owns compiler freshness; the package is regenerated from scratch under the workflow
//! artifact lock into its own directory, without consulting Product's release receipts. Product
//! packaging refuses every file named here (`web_boundary`, Pages `artifacts.py`).
use crate::{build, checks, doctor, process, tailwind, web_assets};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

pub const SITE: &str = "target/admin/site";
/// Entry, bootstrap, bindgen output and stylesheet at the root of the package.
const ROOT_FILES: &[&str] = &[
    "index.html",
    "vink-admin-web-boot.js",
    "vink-admin-web.js",
    "vink-admin-web_bg.wasm",
    "vink-admin-web.css",
    "vink-admin-web-brand-light.svg",
    "vink-admin-web-brand-dark.svg",
];
/// Directories whose files are inventoried individually: bindgen snippets (the Intl adapter of
/// the shared timestamp pattern), the UI System fonts that `vink-admin-web.css` references and
/// the avatar catalogue at the content-addressed paths (`/_h/…/avatars/…`) the Staff API returns.
const DIRS: &[&str] = &["snippets", "fonts", "_h"];

pub fn build(root: &Path, release: bool) -> Result<(), String> {
    let bindgen = doctor::require_wasm_bindgen(root)?;
    let profile = if release { "wasm-release" } else { "dev" };
    let target = "wasm32-unknown-unknown";
    let mut cargo = process::cargo(root);
    cargo.args([
        "build",
        "--locked",
        "-p",
        "vink-admin-web",
        "--lib",
        "--features",
        "csr",
        "--target",
        target,
        "--profile",
        profile,
    ]);
    process::run(&mut cargo, "build Vink Admin")?;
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
        .join("vink_admin_web.wasm");
    let mut bind = Command::new("wasm-bindgen");
    bind.args([
        "--target",
        "web",
        "--no-typescript",
        "--out-name",
        "vink-admin-web",
        "--out-dir",
    ])
    .arg(&stage)
    .arg(&raw);
    if release {
        bind.arg("--remove-name-section");
    }
    process::run(&mut bind, "bind Vink Admin WASM")?;
    tailwind::compile(
        root,
        &root.join(tailwind::ADMIN_ENTRY),
        &stage.join("vink-admin-web.css"),
        release,
    )?;
    for name in ["index.html", "vink-admin-web-boot.js"] {
        fs::copy(
            root.join("apps/vink-admin-web").join(name),
            stage.join(name),
        )
        .map_err(|e| format!("copy {name}: {e}"))?;
    }
    // The D0 artboards use the provenance-pinned Vink mark from the brand catalog.
    for theme in ["light", "dark"] {
        fs::copy(
            root.join("apps/vink-web/assets/brand")
                .join(format!("quote-mark-{theme}.svg")),
            stage.join(format!("vink-admin-web-brand-{theme}.svg")),
        )
        .map_err(|e| format!("copy Admin mark ({theme}): {e}"))?;
    }
    let fonts = stage.join("fonts");
    fs::create_dir_all(&fonts).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(root.join(checks::FONTS_DIR)).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.ends_with(".woff2") || name.starts_with("OFL") {
            fs::copy(&path, fonts.join(name)).map_err(|e| format!("copy font {name}: {e}"))?;
        }
    }
    for (name, relative_path) in build::avatar_files(root)? {
        let target = stage.join(relative_path);
        let parent = target.parent().ok_or("avatar path has no directory")?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        fs::copy(root.join(build::AVATAR_DIR).join(&name), &target)
            .map_err(|e| format!("copy avatar {name}: {e}"))?;
    }

    let receipt = serde_json::json!({"app":"vink-admin-web","profile":profile,"target":target,
        "wasm_bindgen":bindgen,"assets":inventory(&stage)?});
    fs::write(
        stage.join("vink-admin-web-manifest.json"),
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

/// SHA-256 of every file, keyed by its path in the package. Anything outside the declared
/// root files and directories, an empty file or a symlink stops the build.
fn inventory(stage: &Path) -> Result<BTreeMap<String, String>, String> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, String>) -> Result<(), String> {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            let name = path
                .strip_prefix(base)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            if kind.is_symlink() {
                return Err(format!("symlink in Vink Admin package: {name}"));
            }
            let in_dir = |name: &str| {
                DIRS.iter()
                    .any(|dir| name == *dir || name.starts_with(&format!("{dir}/")))
            };
            if kind.is_dir() {
                if !in_dir(&name) {
                    return Err(format!("unexpected Vink Admin directory {name}"));
                }
                walk(base, &path, out)?;
                continue;
            }
            if !ROOT_FILES.contains(&name.as_str()) && !in_dir(&name) {
                return Err(format!("unexpected Vink Admin asset {name}"));
            }
            let data = fs::read(&path).map_err(|e| e.to_string())?;
            if data.is_empty() {
                return Err(format!("empty Vink Admin asset {name}"));
            }
            if name == "index.html"
                && !String::from_utf8_lossy(&data)
                    .split_once("</head>")
                    .is_some_and(|(head, _)| {
                        head.contains(r#"<meta name="robots" content="noindex, nofollow">"#)
                    })
            {
                return Err("missing Admin robots noindex meta in index.html head".into());
            }
            out.insert(name, checks::sha256_hex(&data));
        }
        Ok(())
    }
    let mut assets = BTreeMap::new();
    walk(stage, stage, &mut assets)?;
    for name in ROOT_FILES {
        if !assets.contains_key(*name) {
            return Err(format!("incomplete Vink Admin package: missing {name}"));
        }
    }
    if !assets.keys().any(|name| name.starts_with("fonts/")) {
        return Err("incomplete Vink Admin package: no fonts".into());
    }
    Ok(assets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inventory_accepts_only_declared_files() {
        let dir =
            std::env::temp_dir().join(format!("vink-admin-web-inventory-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("fonts")).unwrap();
        fs::create_dir_all(dir.join("snippets/vink-patterns-x")).unwrap();
        for name in ROOT_FILES {
            fs::write(dir.join(name), b"x").unwrap();
        }
        fs::write(dir.join("fonts/be-vietnam-pro-400.woff2"), b"f").unwrap();
        fs::write(dir.join("snippets/vink-patterns-x/inline0.js"), b"s").unwrap();
        fs::create_dir_all(dir.join("_h/0a/avatars")).unwrap();
        fs::write(dir.join("_h/0a/avatars/mau-128.webp"), b"a").unwrap();
        assert!(inventory(&dir).unwrap_err().contains("robots noindex"));
        fs::write(
            dir.join("index.html"),
            include_str!("../../apps/vink-admin-web/index.html"),
        )
        .unwrap();
        let assets = inventory(&dir).unwrap();
        assert_eq!(assets.len(), ROOT_FILES.len() + 3);
        fs::write(dir.join("vink.css"), b"product").unwrap();
        assert!(inventory(&dir).unwrap_err().contains("unexpected"));
        fs::remove_file(dir.join("vink.css")).unwrap();
        fs::write(dir.join("vink-admin-web.css"), b"").unwrap();
        assert!(inventory(&dir).unwrap_err().contains("empty"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
