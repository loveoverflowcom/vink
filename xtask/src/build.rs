//! Artifact adapters: no migrations, servers or tests.
use crate::plan::{Artifact, Operation};
use crate::process::cargo;
use crate::web_dag::WebArtifactId;
use crate::{checks, doctor, env, lifecycle, process, root, web_assets::Package};
use std::path::Path;
use std::time::Instant;

pub fn binary(artifact: Artifact, release: bool) -> Result<(), String> {
    process::run(
        &mut binary_command(artifact, release, false, asset_prefix().as_deref())?,
        &format!("build {artifact:?}"),
    )
}
fn binary_command(
    artifact: Artifact,
    release: bool,
    api_only: bool,
    prefix: Option<&str>,
) -> Result<std::process::Command, String> {
    let (package, bin) = match artifact {
        Artifact::App => ("vink-app", "vink-app"),
        Artifact::Notifications => ("vink-notifications", "vink-notifications"),
        Artifact::Worker => ("vink-worker", "vink-worker"),
        Artifact::Identity => ("vink-identity", "vink-identity"),
        _ => return Err("expected a server binary".into()),
    };
    let mut command = server_cargo();
    command.args(["build", "--locked", "-p", package, "--bin", bin]);
    let feature = match artifact {
        Artifact::App if api_only => Some("api"),
        Artifact::App => Some("legacy-ssr"),
        _ => None,
    };
    if let Some(feature) = feature {
        command.args(["--no-default-features", "--features", feature]);
    }
    if release {
        command.arg("--release");
    }
    // Only the SSR App links vink-web, whose HTML must name the same static URLs as vink.css.
    if artifact == Artifact::App && !api_only {
        if wasm_split(release)? {
            command.args(["--config", ERASE_VIEW_TYPES]);
        }
        embed_static_digests(&mut command, release_digests(prefix)?.as_deref());
    }
    Ok(command)
}

/// Release namespace of the versioned assets, e.g. `/_v/<sha>`. Development builds have none.
fn asset_prefix() -> Option<String> {
    std::env::var("VINK_ASSET_PREFIX").ok()
}

/// Release namespaces also address unchanged static groups by content (#491).
fn release_digests(prefix: Option<&str>) -> Result<Option<String>, String> {
    prefix.map(|_| static_digests(&root())).transpose()
}

/// Sets the map for one Cargo build of vink-web, or drops one inherited from the shell.
fn embed_static_digests(command: &mut std::process::Command, digests: Option<&str>) {
    match digests {
        Some(digests) => command.env(STATIC_DIGESTS_ENV, digests),
        None => command.env_remove(STATIC_DIGESTS_ENV),
    };
}

fn server_cargo() -> std::process::Command {
    let mut command = cargo(&root());
    // cargo run sets these for xtask. Leaking its package identity into nested Cargo
    // makes cc/ring invalidate the native dependencies shared with the next bootstrap.
    for key in [
        "CARGO_MANIFEST_DIR",
        "CARGO_PKG_NAME",
        "CARGO_PKG_VERSION_MAJOR",
        "CARGO_PKG_VERSION_MINOR",
        "CARGO_PKG_VERSION_PATCH",
        "CARGO_PKG_VERSION_PRE",
    ] {
        command.env_remove(key);
    }
    command
}

/// `vink-identity` built with `google-fixture`, kept beside the default binary.
pub const IDENTITY_GOOGLE_FIXTURE: &str = "vink-identity-google-fixture";

/// The fixture Identity under its own name and the issuer process it talks to. Cargo writes both
/// Identity builds to `target/debug/vink-identity`, so build the default binary after this.
pub fn identity_google_fixture() -> Result<(), String> {
    for target in [
        ["--bin", "vink-identity"],
        ["--example", "google-fixture-issuer"],
    ] {
        let mut command = server_cargo();
        command
            .args(["build", "--locked", "-p", "vink-identity"])
            .args(["--features", "google-fixture"])
            .args(target);
        process::run(
            &mut command,
            &format!("build {} (google-fixture)", target[1]),
        )?;
        if target[0] == "--bin" {
            let kept = lifecycle::binary(&root(), IDENTITY_GOOGLE_FIXTURE);
            let _ = std::fs::remove_file(&kept);
            std::fs::copy(lifecycle::binary(&root(), "vink-identity"), &kept)
                .map_err(|e| format!("keep {}: {e}", kept.display()))?;
        }
    }
    Ok(())
}

/// The password reset constructors are intentionally unreachable from either serve command.
pub fn reset_fixtures() -> Result<(), String> {
    for (package, example, features) in [
        ("vink-app", "app-reset-fixture", "api,recovery-fixture"),
        (
            "vink-identity",
            "identity-reset-fixture",
            "recovery-fixture",
        ),
    ] {
        let mut cmd = server_cargo();
        cmd.args([
            "build",
            "--locked",
            "-p",
            package,
            "--no-default-features",
            "--features",
            features,
            "--example",
            example,
        ]);
        process::run(&mut cmd, example)?;
    }
    Ok(())
}

pub fn bundle(release: bool, perf_probe: bool, operation: Operation) -> Result<(), String> {
    let site = root().join("target/site");
    let pkg = site.join("pkg");
    bundle_at(
        release,
        if perf_probe { "perf-probe" } else { "hydrate" },
        &pkg,
        None,
        release || operation == Operation::Verify,
        wasm_split(release)?,
    )?;
    if let Some(digests) = release_digests(asset_prefix().as_deref())? {
        link_static_namespaces(&site, &pkg, &digests)?;
    }
    link_avatar_namespaces(&site, &pkg)?;
    publish_service_worker(&site)
}

pub fn api(release: bool) -> Result<(), String> {
    let mut command = binary_command(Artifact::App, release, true, None)?;
    process::run(&mut command, "build API without SSR")
}

pub const SPA_SCRATCH_SITE: &str = "target/verify-spa";
pub const SPA_REFERENCE_SITE: &str = "target/verify-spa-monolith";

pub(crate) fn wasm_split(release: bool) -> Result<bool, String> {
    if !release {
        return Ok(false);
    }
    match std::env::var("VINK_WASM_SPLIT").as_deref() {
        Ok("1") | Err(std::env::VarError::NotPresent) => Ok(true),
        Ok("0") => Ok(false),
        _ => Err("VINK_WASM_SPLIT must be 0 or 1".into()),
    }
}

pub fn spa(release: bool, scratch: bool) -> Result<(), String> {
    let site = if scratch {
        SPA_SCRATCH_SITE
    } else {
        "target/spa"
    };
    spa_at(site, release, scratch, wasm_split(release)?)
}

pub(crate) fn spa_reference() -> Result<(), String> {
    spa_at(SPA_REFERENCE_SITE, true, true, false)
}

fn spa_feature_enabled(
    key: &str,
    value: Result<String, std::env::VarError>,
) -> Result<bool, String> {
    match value.as_deref() {
        Ok("enabled") => Ok(true),
        Ok("disabled") => Ok(false),
        Err(std::env::VarError::NotPresent) => Ok(key == "VINK_SPA_LEGAL_DRAFT"),
        _ => Err(format!("{key} must be enabled or disabled")),
    }
}

fn spa_at(site: &str, release: bool, scratch: bool, split: bool) -> Result<(), String> {
    let root = root();
    let site = root.join(site);
    let revision = match std::env::var("VINK_SPA_REVISION") {
        Ok(revision) => revision,
        Err(_) => {
            let out = std::process::Command::new("git")
                .current_dir(&root)
                .args(["rev-parse", "HEAD"])
                .output()
                .map_err(|e| e.to_string())?;
            String::from_utf8_lossy(&out.stdout).trim().to_owned()
        }
    };
    if revision.len() != 40
        || !revision
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err("VINK_SPA_REVISION requires a full lowercase Git SHA".into());
    }
    let prefix = format!("/_v/{revision}");
    let pkg = site.join("_v").join(&revision).join("pkg");
    // These public presentation hints never grant access. The API enforces its own flags.
    let mut features = String::new();
    // Only the isolated CSR verification host exercises the bilingual picker (#1161).
    if scratch {
        features.push_str(r#"<meta name="vink-reading-language" content="picker">"#);
    }
    for (key, name) in [
        ("VINK_SPA_SIGN_IN", "vink-sign-in"),
        ("VINK_SPA_FOLLOWING_FEED", "vink-following-feed"),
        ("VINK_SPA_LEGAL_DRAFT", "vink-legal-draft"),
        ("VINK_SPA_REPUTATION_READS", "vink-reputation-reads"),
    ] {
        // Only the sign-in and feed fixtures require forced availability.
        let value = if scratch && matches!(key, "VINK_SPA_SIGN_IN" | "VINK_SPA_FOLLOWING_FEED") {
            Ok("enabled".to_owned())
        } else {
            std::env::var(key)
        };
        if spa_feature_enabled(key, value)? {
            features.push_str(&format!(r#"<meta name="{name}" content="enabled">"#));
        }
    }
    let digests = static_digests(&root)?;
    let brand = digests
        .split_ascii_whitespace()
        .find_map(|pair| pair.strip_prefix("brand="))
        .ok_or("static brand digest missing")?;
    let index = include_str!("../../apps/vink-web/index.html")
        .replace("{{PREFIX}}", &prefix)
        .replace("{{BRAND}}", &format!("/_h/{brand}/brand"))
        .replace("{{FEATURES}}", &features)
        .replace(
            "{{APPEARANCE}}",
            include_str!("../../apps/vink-web/appearance.js"),
        );
    // The artifact lock serializes builders. A failed rebuild cannot leave a
    // publishable entry that refers to a partially replaced package.
    crate::web_assets::require_local_path(&root, &pkg)?;
    let entry = site.join("index.html");
    match std::fs::remove_file(&entry) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(format!("clear {}: {e}", entry.display())),
    }
    bundle_at(
        release,
        "csr",
        &pkg,
        Some(&prefix),
        release || scratch,
        split,
    )?;
    link_static_namespaces(&site, &pkg, &digests)?;
    link_avatar_namespaces(&site, &pkg)?;
    publish_service_worker(&site)?;
    let favicon = "quote-badge-96.png";
    let aliases = site.join("pkg/brand");
    crate::web_assets::require_local_path(&root, &aliases)?;
    std::fs::create_dir_all(&aliases).map_err(|e| e.to_string())?;
    let pending_icon = tempfile::NamedTempFile::new_in(&aliases).map_err(|e| e.to_string())?;
    std::fs::copy(pkg.join("brand").join(favicon), pending_icon.path())
        .map_err(|e| e.to_string())?;
    pending_icon
        .persist(aliases.join(favicon))
        .map_err(|e| e.to_string())?;
    let index_started = Instant::now();
    let pending = site.join("index.tmp");
    // Unlink a pending entry left by an interrupted run (including a symlink).
    match std::fs::remove_file(&pending) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(format!("clear {}: {e}", pending.display())),
    }
    use std::io::Write;
    std::fs::File::create_new(&pending)
        .and_then(|mut file| file.write_all(index.as_bytes()))
        .and_then(|()| std::fs::rename(pending, entry))
        .map_err(|e| e.to_string())?;
    let index_digest = checks::sha256_hex(index.as_bytes());
    println!(
        "==> {}: UPDATED ({} ms, sha256={})",
        WebArtifactId::SpaIndex.name(),
        index_started.elapsed().as_millis(),
        &index_digest[..12]
    );
    Ok(())
}

pub(crate) const SERVICE_WORKER: &str = "apps/vink-web/service-worker/vink-service-worker.js";

/// The Product registration (#940) lives at one stable origin-root URL with scope `/`, outside
/// the revisioned `pkg/` namespace, so a worker update or rollback replaces it in place.
/// Release rollout and the production asset inventory belong to #941.
fn publish_service_worker(site: &Path) -> Result<(), String> {
    let root = root();
    crate::web_assets::require_local_path(&root, site)?;
    std::fs::create_dir_all(site).map_err(|e| e.to_string())?;
    let pending = tempfile::NamedTempFile::new_in(site).map_err(|e| e.to_string())?;
    std::fs::copy(root.join(SERVICE_WORKER), pending.path())
        .map_err(|e| format!("{SERVICE_WORKER}: {e}"))?;
    pending
        .persist(site.join("vink-service-worker.js"))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Local hosts serve the site tree as is, so mirror each static group at its `/_h/` path.
/// Pages packaging derives the same paths from the release inventory instead.
fn link_static_namespaces(site: &Path, pkg: &Path, digests: &str) -> Result<(), String> {
    for pair in digests.split_ascii_whitespace() {
        let (group, digest) = pair.split_once('=').ok_or("invalid static digest")?;
        let source = pkg.join(group);
        let target = site.join("_h").join(digest).join(group);
        crate::web_assets::require_local_path(&root(), &target)?;
        if target.is_dir() {
            continue;
        }
        let pending = target.with_extension("tmp");
        let _ = std::fs::remove_dir_all(&pending);
        std::fs::create_dir_all(&pending).map_err(|e| e.to_string())?;
        for entry in std::fs::read_dir(&source).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            std::fs::copy(entry.path(), pending.join(entry.file_name()))
                .map_err(|e| e.to_string())?;
        }
        std::fs::rename(&pending, &target).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Share Leptos render code across closure and tuple types. Scope this Cargo option to the
/// split bundle and its SSR binary: both targets must agree on the DOM that gets hydrated.
const ERASE_VIEW_TYPES: &str = r#"target.'cfg(all())'.rustflags=["--cfg", "erase_components"]"#;

fn bundle_at(
    release: bool,
    feature: &str,
    pkg: &Path,
    prefix: Option<&str>,
    strip_names: bool,
    split: bool,
) -> Result<(), String> {
    let root = root();
    let rustc_version = doctor::toolchain(&root)?;
    let bindgen = doctor::require_wasm_bindgen(&root)?;
    let node_version = doctor::node_version()?;
    doctor::npm_version()?;
    let profile = if release { "wasm-release" } else { "dev" };
    let effective_prefix = prefix.map(str::to_owned).or_else(asset_prefix);
    let split_feature = format!("{feature},wasm-split");
    let feature = if split { &split_feature } else { feature };
    let mut package = Package::new(
        &root,
        pkg,
        profile,
        feature,
        effective_prefix.as_deref(),
        &rustc_version,
        &node_version,
        &bindgen,
    )?;

    package.tokens(&root)?;
    let boundary_started = Instant::now();
    crate::web_boundary::product(&root)?;
    package.record_step(
        WebArtifactId::WebBoundary,
        "VERIFIED",
        boundary_started.elapsed().as_millis() as u64,
        String::new(),
        "routes, resolved dependency graphs and runtime scripts checked".into(),
    );

    let static_digests = release_digests(effective_prefix.as_deref())?;
    let mut wasm = cargo(&root);
    if let Some(prefix) = prefix {
        wasm.env("VINK_ASSET_PREFIX", prefix);
    }
    embed_static_digests(&mut wasm, static_digests.as_deref());
    wasm.args([
        if split { "rustc" } else { "build" },
        "--locked",
        "-p",
        "vink-web",
        "--lib",
        "--target",
        "wasm32-unknown-unknown",
        "--features",
        feature,
        "--profile",
        profile,
        "--message-format=json-render-diagnostics",
    ]);
    if split {
        wasm.args(["--config", ERASE_VIEW_TYPES]);
        wasm.args(["--", "-C", "link-arg=--emit-relocs"]);
    }
    let label = format!("build browser bundle (vink-web, {feature}, {profile})");
    let mut compile = || process::run_cargo_json(&mut wasm, &label);
    let freshness = compile()?;
    let out_dir = if release { "wasm-release" } else { "debug" };
    let wasm_file = root
        .join("target/wasm32-unknown-unknown")
        .join(out_dir)
        .join("vink_web.wasm");
    let raw = package.record_rust_wasm(&root, &wasm_file, freshness, compile)?;
    package.bindgen(&wasm_file, raw, strip_names)?;
    // The CSR monolith is only a reference for measurements, so it has no ceiling.
    if split || (release && feature != "csr") {
        let started = Instant::now();
        let detail = if split {
            crate::web_split_budget::verify(&root, &package.stage(), feature)?;
            "manifest graph and Brotli q11 limits"
        } else {
            crate::web_split_budget::verify_hydrate(&root, &package.stage())?;
            "Brotli q11 limit of the hydrated bundle"
        };
        package.record_step(
            WebArtifactId::WasmSplitBudget,
            "VERIFIED",
            started.elapsed().as_millis() as u64,
            String::new(),
            detail.into(),
        );
    }
    package.editor_js(&root, &node_version)?;
    package.tailwind_css(&root, release, &node_version, static_digests.as_deref())?;

    let mut problems = Vec::new();
    checks::brand(&root, &mut problems);
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    check_empty_artwork(&root)?;
    for group in &STATIC_GROUPS {
        package.static_files(group.id, group.name, &root.join(group.dir), |path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(group.include)
        })?;
    }
    let avatars = avatar_files(&root)?;
    package.static_files(
        WebArtifactId::StaticAvatars,
        "avatars",
        &root.join(AVATAR_DIR),
        |path| {
            path.file_name()
                .is_some_and(|name| avatars.iter().any(|(file, _)| name == file.as_str()))
        },
    )?;
    package.publish()
}

pub(crate) const AVATAR_DIR: &str = "apps/vink-web/assets/avatars";
pub(crate) const AVATAR_MANIFEST: &str =
    "infra/cloudflare/production/avatar-catalogue/catalogue-r2.json";

#[derive(serde::Deserialize)]
struct AvatarCatalogue {
    sources: std::collections::BTreeMap<String, AvatarSource>,
    avatars: Vec<AvatarAsset>,
}

#[derive(serde::Deserialize)]
struct AvatarSource {
    reference: String,
    sha256: String,
    rights: String,
    author: String,
}

#[derive(serde::Deserialize)]
struct AvatarMaster {
    reference: String,
    sha256: String,
}

#[derive(serde::Deserialize)]
struct AvatarAsset {
    source: String,
    master: AvatarMaster,
    id: String,
    revision: u64,
    selectable: bool,
    retired: bool,
    variants: Vec<AvatarVariant>,
}

#[derive(serde::Deserialize)]
struct AvatarVariant {
    height: u16,
    width: u16,
    file: String,
    bytes: usize,
    sha256: String,
}

/// Resolve the public runtime files from the owner manifest, never from a folder glob alone.
pub(crate) fn avatar_files(root: &Path) -> Result<Vec<(String, String)>, String> {
    use std::{collections::BTreeSet, fs};
    let doc =
        fs::read(root.join(AVATAR_MANIFEST)).map_err(|e| format!("{AVATAR_MANIFEST}: {e}"))?;
    let doc: AvatarCatalogue = serde_json::from_slice(&doc).map_err(|e| e.to_string())?;
    let mut ids = BTreeSet::new();
    let mut declared = BTreeSet::new();
    let mut files = Vec::new();
    let digest = |s: &str| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    if doc.avatars.is_empty() {
        return Err("empty avatar catalogue".into());
    }
    for row in doc.avatars {
        if !doc.sources.get(&row.source).is_some_and(|source| {
            digest(&source.sha256)
                && !source.reference.trim().is_empty()
                && !source.rights.trim().is_empty()
                && !source.author.trim().is_empty()
        }) || row.master.reference.trim().is_empty()
            || !digest(&row.master.sha256)
        {
            return Err(format!("invalid avatar provenance: {}", row.id));
        }
        if row.id.len() > 64
            || !row.id.split('-').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            })
            || !ids.insert(row.id.clone())
            || (row.selectable && row.retired)
        {
            return Err(format!("invalid or duplicate avatar ID: {}", row.id));
        }
        declared.extend(row.variants.iter().map(|v| v.file.clone()));
        if !row.selectable && !row.retired {
            continue;
        }
        if row.variants.len() != 2
            || ![128, 256]
                .into_iter()
                .all(|width| row.variants.iter().any(|v| v.width == width))
        {
            return Err(format!("missing avatar variant: {}", row.id));
        }
        for variant in row.variants {
            let width = variant.width;
            if row.revision == 0
                || variant.file != format!("{}.r{}.{width}.webp", row.id, row.revision)
            {
                return Err(format!("invalid avatar derivative: {}", variant.file));
            }
            let path = root.join(AVATAR_DIR).join(&variant.file);
            let meta =
                fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if !meta.is_file() {
                return Err(format!("avatar must be a regular file: {}", path.display()));
            }
            let data = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if data.len() != variant.bytes || checks::sha256_hex(&data) != variant.sha256 {
                return Err(format!(
                    "avatar digest or byte count changed: {}",
                    path.display()
                ));
            }
            if variant.height != width
                || crate::ui_tokens::webp_dimensions(&data) != Some((width, width))
            {
                return Err(format!(
                    "expected opaque {width}px VP8 WebP: {}",
                    variant.file
                ));
            }
            files.push((
                variant.file,
                format!("_h/{}/avatars/{}-{width}.webp", variant.sha256, row.id),
            ));
        }
    }
    let dir = root.join(AVATAR_DIR);
    for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        if entry.path().extension().is_some_and(|ext| ext == "webp")
            && !declared.contains(name.to_string_lossy().as_ref())
        {
            return Err(format!("unlisted avatar: {}", entry.path().display()));
        }
    }
    Ok(files)
}

fn link_avatar_namespaces(site: &Path, pkg: &Path) -> Result<(), String> {
    use std::fs;
    for (name, relative_path) in avatar_files(&root())? {
        let source = pkg.join("avatars").join(name);
        let target = site.join(relative_path);
        let parent = target.parent().ok_or("avatar path has no directory")?;
        crate::web_assets::require_local_path(&root(), parent)?;
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        let pending = target.with_extension("tmp");
        // A previous build may have stopped before publishing this generated derivative.
        match fs::remove_file(&pending) {
            Ok(()) => (),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (),
            Err(err) => return Err(format!("{}: {err}", pending.display())),
        }
        fs::copy(&source, &pending)
            .and_then(|_| fs::rename(&pending, &target))
            .map_err(|e| format!("{} → {}: {e}", source.display(), target.display()))?;
    }
    Ok(())
}

/// Server binaries plus
/// `target/site/pkg/{vink.js, vink_bg.wasm, snippets/, vink-editor.js, vink-image-worker.js, vink.css, fonts/}`;
/// `vink.css` is compiled by the pinned Tailwind v4 CLI from `packages/ui-system/leptos/tailwind/web.css`
/// (layering generated `tailwind-theme.css` + `tokens.css`, legacy CSS, and allowlisted utilities).
pub fn legacy(env: &env::Env, release: bool) -> Result<(), String> {
    let _ = env;
    bundle(release, false, Operation::Build)?;
    for artifact in [Artifact::App, Artifact::Worker, Artifact::Identity] {
        binary(artifact, release)?;
    }
    Ok(())
}

/// Compile-time map `group=<sha256> …` read by `vink_web::asset_url`.
pub const STATIC_DIGESTS_ENV: &str = "VINK_STATIC_DIGESTS";

/// Public files that rarely change between releases. A release-prefixed build serves them at
/// `/_h/<group digest>/<group>/<file>`; the digest covers exactly the copied files, so an
/// unchanged group keeps its URL and browser cache across releases, and relative references
/// inside a group (Web manifest icons, the theme favicon swap) keep resolving.
pub struct StaticGroup {
    id: WebArtifactId,
    pub name: &'static str,
    dir: &'static str,
    include: fn(&str) -> bool,
}

pub const STATIC_GROUPS: [StaticGroup; 3] = [
    StaticGroup {
        id: WebArtifactId::StaticBrand,
        name: "brand",
        dir: checks::BRAND_DIR,
        include: |name| {
            [".png", ".svg", ".webmanifest"]
                .iter()
                .any(|ext| name.ends_with(ext))
        },
    },
    StaticGroup {
        id: WebArtifactId::StaticEmpty,
        name: "empty",
        dir: "apps/vink-web/assets/empty",
        include: |name| {
            matches!(
                name,
                "vink-empty-no-results.webp" | "vink-empty-first-draft.webp"
            )
        },
    },
    StaticGroup {
        id: WebArtifactId::StaticFonts,
        name: "fonts",
        dir: checks::FONTS_DIR,
        include: |name| name.ends_with(".woff2") || name.starts_with("OFL"),
    },
];

/// `brand=<sha256> empty=<sha256> fonts=<sha256>` for the current sources.
pub fn static_digests(root: &Path) -> Result<String, String> {
    let mut out = Vec::new();
    for group in &STATIC_GROUPS {
        let digest = crate::web_assets::group_digest(&root.join(group.dir), group.include)?;
        out.push(format!("{}={digest}", group.name));
    }
    Ok(out.join(" "))
}

/// Only verified runtime derivatives enter /pkg; sources, boards and scripts stay out.
pub(crate) fn check_empty_artwork(root: &Path) -> Result<(), String> {
    process::run(
        std::process::Command::new("node").arg(root.join("apps/vink-web/assets/empty/verify.mjs")),
        "empty artwork: WebP container, dimensions, SHA-256 and byte budget",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_legal_drafts_default_to_enabled_in_the_spa() {
        use std::env::VarError::NotPresent;
        let key = "VINK_SPA_LEGAL_DRAFT";
        assert!(spa_feature_enabled(key, Err(NotPresent)).unwrap());
        assert!(spa_feature_enabled(key, Ok("enabled".into())).unwrap());
        assert!(!spa_feature_enabled(key, Ok("disabled".into())).unwrap());
        assert!(spa_feature_enabled(key, Ok("true".into())).is_err());
        for other in [
            "VINK_SPA_SIGN_IN",
            "VINK_SPA_FOLLOWING_FEED",
            "VINK_SPA_REPUTATION_READS",
        ] {
            assert!(!spa_feature_enabled(other, Err(NotPresent)).unwrap());
        }
    }

    #[test]
    fn avatar_inventory_checks_provenance_and_actual_webp_even_after_rehash() {
        use std::fs;
        let fixture = tempfile::tempdir().unwrap();
        let dir = fixture.path().join(AVATAR_DIR);
        let manifest = fixture.path().join(AVATAR_MANIFEST);
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        let mut doc: serde_json::Value =
            serde_json::from_slice(&fs::read(root().join(AVATAR_MANIFEST)).unwrap()).unwrap();
        doc["avatars"].as_array_mut().unwrap().truncate(1);
        for v in doc["avatars"][0]["variants"].as_array().unwrap() {
            let file = v["file"].as_str().unwrap();
            fs::copy(root().join(AVATAR_DIR).join(file), dir.join(file)).unwrap();
        }
        let check = |doc: &serde_json::Value| {
            fs::write(&manifest, doc.to_string()).unwrap();
            avatar_files(fixture.path())
        };
        assert_eq!(check(&doc).unwrap().len(), 2);
        let mut changed = doc.clone();
        changed["avatars"][0]["source"] = "unknown".into();
        assert!(check(&changed).unwrap_err().contains("provenance"));
        fs::write(dir.join("extra.webp"), []).unwrap();
        assert!(check(&doc).unwrap_err().contains("unlisted"));
        fs::remove_file(dir.join("extra.webp")).unwrap();
        let v = &mut doc["avatars"][0]["variants"][0];
        let file = dir.join(v["file"].as_str().unwrap());
        let mut bytes = fs::read(&file).unwrap();
        bytes[26] ^= 1;
        v["sha256"] = checks::sha256_hex(&bytes).into();
        fs::write(file, bytes).unwrap();
        assert!(check(&doc).unwrap_err().contains("VP8"));
    }

    #[test]
    fn api_build_leaves_both_worker_and_ssr_off() {
        let cmd = binary_command(Artifact::App, true, true, None).unwrap();
        assert!(cmd.get_args().eq([
            "build",
            "--locked",
            "-p",
            "vink-app",
            "--bin",
            "vink-app",
            "--no-default-features",
            "--features",
            "api",
            "--release"
        ]));
    }

    #[test]
    fn builds_exactly_one_requested_binary_without_frontend_commands() {
        for (artifact, package, bin) in [
            (Artifact::App, "vink-app", "vink-app"),
            (Artifact::Worker, "vink-worker", "vink-worker"),
            (Artifact::Identity, "vink-identity", "vink-identity"),
        ] {
            let cmd = binary_command(artifact, false, false, None).unwrap();
            let args: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
            let mut expected = vec!["build", "--locked", "-p", package, "--bin", bin];
            if artifact == Artifact::App {
                expected.extend(["--no-default-features", "--features", "legacy-ssr"]);
            }
            assert_eq!(args, expected);
        }
    }

    #[test]
    fn only_the_ssr_binary_for_a_split_release_erases_view_types() {
        let erases = |artifact, release, api_only| {
            let cmd = binary_command(artifact, release, api_only, None).unwrap();
            cmd.get_args().any(|arg| arg == ERASE_VIEW_TYPES)
        };
        assert_eq!(
            erases(Artifact::App, true, false),
            wasm_split(true).unwrap()
        );
        assert!(!erases(Artifact::App, false, false));
        assert!(!erases(Artifact::App, true, true));
        assert!(!erases(Artifact::Worker, true, false));
        assert!(!erases(Artifact::Identity, true, false));
    }

    #[test]
    fn ssr_binary_embeds_the_static_digests_of_the_release_stylesheet() {
        // The OCI build reaches the App through `binary`. Without the map its HTML preloads
        // fonts from /_v/<sha>/pkg/ while vink.css loads them from /_h/<digest>/ (#491).
        let embedded = |api_only, prefix| {
            binary_command(Artifact::App, true, api_only, prefix)
                .unwrap()
                .get_envs()
                .find(|(key, _)| *key == STATIC_DIGESTS_ENV)
                .map(|(_, value)| value.map(|value| value.to_str().unwrap().to_owned()))
        };
        let release = Some("/_v/0123456789abcdef0123456789abcdef01234567");
        assert_eq!(
            embedded(false, release),
            Some(Some(static_digests(&root()).unwrap()))
        );
        // A development build must also drop a map inherited from the shell.
        assert_eq!(embedded(false, None), Some(None));
        // The API binary compiles without vink-web.
        assert_eq!(embedded(true, release), None);
    }
}
