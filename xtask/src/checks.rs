//! Cheap repository checks: skill metadata, relative Markdown links, layer boundaries, the
//! served font assets against their provenance record, the editor runtime's pinned packages and
//! the safety lints every crate inherits.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

mod css_vars;
mod instructions;
mod markdown;
mod mobile;
mod search_scope;
mod status_labels;
#[cfg(test)]
use markdown::{broken, check_markdown_links};
use saphyr::{LoadableYamlNode, MarkedYaml};
use sha2::{Digest, Sha256};

/// Self-hosted font faces, their OFL licenses and `provenance.json`.
pub const FONTS_DIR: &str = "apps/vink-web/assets/fonts";
const DESKTOP_FONTS_DIR: &str = "apps/vink-preview/cmp/fonts";
pub const BRAND_DIR: &str = "apps/vink-web/assets/brand";
/// Digests of the six runtime SVGs from vink-logo-pack and their reviewed Web derivatives.
const BRAND_SOURCE_MANIFEST: &str = "apps/vink-web/assets/brand/source-manifest.json";
const BRAND_SOURCE_MANIFEST_SHA256: &str =
    "7b16e3be26c6140f9c3515aa10fb6e3a2aeaf08bbb6ffd603af495109c72e09d";
/// The approved ZIP itself stays in the design archive; only its identity is pinned here.
const BRAND_REFERENCE_SHA256: &str =
    "86f61900198e7601e15c4534d904c4d70e3cd3953f8b0a9bad9a460a2d9dd3b8";

pub fn run(root: &Path) -> Result<(), String> {
    let mut problems = Vec::new();
    docs_problems(root, &mut problems);
    boundaries(root, &mut problems);
    fonts(root, &mut problems);
    brand(root, &mut problems);
    editor_packages(root, &mut problems);
    crate::tailwind::check(root, &mut problems);
    crate::ui_qualification::check(root, &mut problems);
    if let Err(problem) = css_vars::check(root, &mut problems) {
        problems.push(problem);
    }
    if let Err(error) = crate::web_boundary::check(root) {
        problems.push(error);
    }
    let files = tracked_files(root)?;
    search_scope::check(root, &files, &mut problems)?;
    secrets(root, &files, &mut problems);
    hygiene(root, &files, &mut problems);
    safety(root, &mut problems);
    finish("repository", problems)
}

pub fn docs(root: &Path) -> Result<(), String> {
    let mut problems = Vec::new();
    docs_problems(root, &mut problems);
    finish("documentation", problems)
}

fn docs_problems(root: &Path, problems: &mut Vec<String>) {
    skills(root, problems);
    if let Err(problem) = crate::decision::check(root) {
        problems.push(problem);
    }
    if let Err(problem) = crate::api_reference::run(root, true) {
        problems.push(problem);
    }
    let files = markdown::files(root);
    instructions::check(root, &files, problems);
    status_labels::check(root, &files, problems);
    markdown::links(root, &files, problems);
}

fn finish(label: &str, problems: Vec<String>) -> Result<(), String> {
    if problems.is_empty() {
        println!("==> {label} checks: ok");
        Ok(())
    } else {
        for problem in &problems {
            eprintln!("  - {problem}");
        }
        Err(format!("{} {label} problem(s)", problems.len()))
    }
}

fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

enum BrandOrigin {
    Source(String),
    Derivative,
}

fn brand_inventory() -> BTreeMap<String, BrandOrigin> {
    let mut files = BTreeMap::new();
    files.insert(
        "ink-ring-favicon.svg".into(),
        BrandOrigin::Source("svg/vink-logo-badge-adaptive.svg".into()),
    );
    files.insert(
        "ink-ring-mark-mono.svg".into(),
        BrandOrigin::Source("svg/vink-logo-nobg-currentColor.svg".into()),
    );
    for theme in ["light", "dark"] {
        files.insert(
            format!("ink-ring-mark-{theme}.svg"),
            BrandOrigin::Source(format!("svg/vink-logo-nobg-{theme}.svg")),
        );
        files.insert(
            format!("ink-ring-badge-{theme}.svg"),
            BrandOrigin::Source(format!("svg/vink-logo-badge-{theme}.svg")),
        );
        files.insert(
            format!("ink-ring-manifest-{theme}.webmanifest"),
            BrandOrigin::Derivative,
        );
        for size in [24, 32, 48, 96, 192, 512] {
            files.insert(
                format!("ink-ring-badge-{theme}-{size}.png"),
                BrandOrigin::Derivative,
            );
        }
    }
    files
}

/// Preserve the approved vink-logo-pack source and reject stale/unrecorded served artwork.
pub(crate) fn brand(root: &Path, problems: &mut Vec<String>) {
    let dir = root.join(BRAND_DIR);
    let record = read(&dir.join("provenance.json"))
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    let Some(record) = record else {
        problems.push(format!("{BRAND_DIR}/provenance.json: invalid record"));
        return;
    };
    let Some(files) = record["files"].as_object() else {
        problems.push(format!("{BRAND_DIR}/provenance.json: missing files"));
        return;
    };
    // The ZIP contains no manifest. Pin both the archive and the independently
    // recorded source/derivative digests so a runtime checksum edit cannot bless new art.
    if record["reference_sha256"].as_str() != Some(BRAND_REFERENCE_SHA256) {
        problems.push(format!(
            "{BRAND_DIR}: reference_sha256 differs from approved vink-logo-pack"
        ));
    }
    if let Some(zip) = std::env::var_os("VINK_BRAND_REFERENCE_ZIP") {
        // Optional offline re-check of the archived ZIP; never required by build or CI.
        if std::fs::read(&zip).map(|b| sha256_hex(&b)).ok().as_deref()
            != Some(BRAND_REFERENCE_SHA256)
        {
            problems.push(format!(
                "VINK_BRAND_REFERENCE_ZIP={}: differs from approved vink-logo-pack",
                Path::new(&zip).display()
            ));
        }
    }
    let manifest_path = record["source_manifest_path"].as_str();
    if manifest_path != Some(BRAND_SOURCE_MANIFEST)
        || record["source_manifest_sha256"].as_str() != Some(BRAND_SOURCE_MANIFEST_SHA256)
        || std::fs::read(root.join(BRAND_SOURCE_MANIFEST))
            .map(|b| sha256_hex(&b))
            .ok()
            .as_deref()
            != Some(BRAND_SOURCE_MANIFEST_SHA256)
    {
        problems.push(format!(
            "{BRAND_DIR}: source_manifest_path differs from approved vink-logo-pack"
        ));
    }
    let source = record["source_manifest_path"]
        .as_str()
        .and_then(|path| read(&root.join(path)))
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .unwrap_or_default();
    let inventory = brand_inventory();
    for name in files.keys().filter(|name| !inventory.contains_key(*name)) {
        problems.push(format!("{BRAND_DIR}/{name}: unexpected provenance entry"));
    }
    for (name, origin) in &inventory {
        let Some(entry) = files.get(name) else {
            problems.push(format!("{BRAND_DIR}/{name}: not recorded"));
            continue;
        };
        match std::fs::read(dir.join(name)) {
            Ok(bytes)
                if entry["sha256"].as_str() == Some(sha256_hex(&bytes).as_str())
                    && entry["bytes"].as_u64() == Some(bytes.len() as u64) => {}
            _ => problems.push(format!(
                "{BRAND_DIR}/{name}: missing or bytes/SHA-256 differs"
            )),
        }
        match origin {
            BrandOrigin::Source(path) => {
                let original = &source["assets"][path];
                if entry["source_path"].as_str() != Some(path.as_str())
                    || original["sha256"] != entry["sha256"]
                    || original["bytes"] != entry["bytes"]
                {
                    problems.push(format!(
                        "{BRAND_DIR}/{name}: differs from approved source {path}"
                    ));
                }
            }
            BrandOrigin::Derivative
                if entry["sha256"] != source["derivatives"][name]["sha256"]
                    || entry["bytes"] != source["derivatives"][name]["bytes"]
                    || entry.get("source_path").is_some() =>
            {
                problems.push(format!(
                    "{BRAND_DIR}/{name}: differs from reviewed Web derivative"
                ));
            }
            BrandOrigin::Derivative => {}
        }
    }
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("svg" | "png" | "webmanifest")
            ) && !inventory.contains_key(
                path.file_name()
                    .unwrap_or_default()
                    .to_str()
                    .unwrap_or_default(),
            ) {
                problems.push(format!(
                    "{}: unexpected served brand asset",
                    rel(root, &path)
                ));
            }
        }
    }
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn skills(root: &Path, problems: &mut Vec<String>) {
    let dir = root.join(".agents/skills");
    let index = read(&dir.join("README.md")).unwrap_or_default();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        problems.push(".agents/skills is missing".into());
        return;
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let discovery = root.join(".claude/skills");
    if let Ok(entries) = std::fs::read_dir(&discovery) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !names.contains(&name) {
                problems.push(format!(".claude/skills/{name} has no canonical owner"));
            }
        }
    }
    for name in names {
        if dir.join(&name).is_symlink() {
            problems.push(format!("{name}: canonical skill directory is a symlink"));
        }
        let skill = dir.join(&name).join("SKILL.md");
        let Some(text) = read(&skill) else {
            problems.push(format!("{name}: SKILL.md missing"));
            continue;
        };
        problems.extend(skill_frontmatter(&name, &text));
        let yaml = read(&dir.join(&name).join("agents/openai.yaml")).unwrap_or_default();
        if let Err(problem) = skill_interface(&name, &yaml) {
            problems.push(format!("{name}: agents/openai.yaml: {problem}"));
        }
        let expected = Path::new("../../.agents/skills").join(&name);
        if std::fs::read_link(discovery.join(&name)).ok().as_deref() != Some(expected.as_path()) {
            problems.push(format!(
                "{name}: Claude Code cannot load it; add symlink .claude/skills/{name} -> ../../.agents/skills/{name}"
            ));
        }
        if !index.contains(&format!("]({name}/SKILL.md)")) {
            problems.push(format!("{name}: not listed in .agents/skills/README.md"));
        }
    }
}

fn skill_interface(name: &str, yaml: &str) -> Result<(), String> {
    let documents = MarkedYaml::load_from_str(yaml).map_err(|error| error.to_string())?;
    let [document] = documents.as_slice() else {
        return Err("expected one YAML document".into());
    };
    let interface = document
        .data
        .as_mapping()
        .and_then(|mapping| mapping.get(&MarkedYaml::value_from_str("interface")))
        .and_then(|node| node.data.as_mapping())
        .ok_or("missing interface mapping")?;
    let invocation = format!("${name}");
    for key in ["display_name", "short_description", "default_prompt"] {
        let value = interface
            .get(&MarkedYaml::value_from_str(key))
            .and_then(|node| node.data.as_str())
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| format!("missing or empty interface.{key}"))?;
        if key == "default_prompt"
            && !value
                .split(|c: char| !(c.is_alphanumeric() || matches!(c, '$' | '-' | '_')))
                .any(|word| word == invocation)
        {
            return Err(format!("default_prompt must invoke `{invocation}`"));
        }
    }
    Ok(())
}

fn skill_sections(text: &str) -> Result<(&str, &str), &'static str> {
    let mut lines = text.split_inclusive('\n');
    let Some(open) = lines
        .next()
        .filter(|line| line.trim_end_matches(['\r', '\n']) == "---")
    else {
        return Err("SKILL.md must start with YAML frontmatter");
    };
    let mut offset = open.len();
    for line in lines {
        if line.trim_end_matches(['\r', '\n']) == "---" {
            return Ok((&text[open.len()..offset], &text[offset + line.len()..]));
        }
        offset += line.len();
    }
    Err("missing closing frontmatter delimiter")
}

fn skill_frontmatter(name: &str, text: &str) -> Vec<String> {
    let (header, _) = match skill_sections(text) {
        Ok(sections) => sections,
        Err(error) => return vec![format!("{name}: {error}")],
    };
    let documents = match MarkedYaml::load_from_str(header) {
        Ok(documents) => documents,
        Err(error) => return vec![format!("{name}: invalid frontmatter YAML: {error}")],
    };
    let [document] = documents.as_slice() else {
        return vec![format!("{name}: expected one frontmatter mapping")];
    };
    let Some(fields) = document.data.as_mapping() else {
        return vec![format!("{name}: expected a frontmatter mapping")];
    };
    let mut problems = Vec::new();
    let declared_name = fields.get(&MarkedYaml::value_from_str("name"));
    if declared_name.and_then(|node| node.data.as_str()) != Some(name) {
        problems.push(format!("{name}: frontmatter `name` must be `{name}`"));
    }
    // A folded scalar may decode to one line even though discovery requires it on the key's line.
    let description = fields.get_key_value(&MarkedYaml::value_from_str("description"));
    let has_inline_text = description.is_some_and(|(key, value)| {
        key.span.start.line() == value.span.end.line()
            && value.data.as_str().is_some_and(|description| {
                !description.trim().is_empty() && !description.contains(['\r', '\n'])
            })
    });
    if !has_inline_text {
        problems.push(format!(
            "{name}: frontmatter `description` must be a non-empty single-line string"
        ));
    }
    problems
}

fn tracked_files(root: &Path) -> Result<Vec<String>, String> {
    let listed = std::process::Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !listed.status.success() {
        return Err(format!(
            "git ls-files: {}",
            String::from_utf8_lossy(&listed.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&listed.stdout)
        .split_terminator('\0')
        .map(str::to_owned)
        .collect())
}

/// Tracked files carry no private key and no PostgreSQL URL with a real-looking password. Allowed
/// passwords are the documented throwaway values (`*-only`), short test placeholders and
/// templates. A lint, not a scanner: it cannot recognise every secret.
fn secrets(root: &Path, files: &[String], problems: &mut Vec<String>) {
    for name in files {
        let file = Path::new(name);
        let base = file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if base == ".env" || base.ends_with(".env") {
            problems.push(format!(
                "{name}: an environment file is tracked; commit a .example instead"
            ));
        }
        let Some(text) = read(&root.join(file)) else {
            continue;
        };
        // Built at run time so this file does not match itself.
        if text.contains(&["PRIVATE", " KEY-----"].concat()) {
            problems.push(format!("{name}: contains a private key"));
        }
        for (index, _) in text.match_indices("postgres") {
            let rest = &text[index..];
            let Some(after) = rest
                .strip_prefix("postgresql://")
                .or_else(|| rest.strip_prefix("postgres://"))
            else {
                continue;
            };
            let token: String = after
                .chars()
                .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '`' | ')' | '\''))
                .collect();
            let Some((userinfo, _)) = token.split_once('@') else {
                continue;
            };
            let Some((_, password)) = userinfo.split_once(':') else {
                continue;
            };
            let placeholder = password.len() <= 6
                || password.ends_with("-only")
                || password.contains(['{', '$', '<', '*', '…']);
            if !placeholder {
                problems.push(format!(
                    "{name}: a PostgreSQL URL carries a password that is not a documented placeholder"
                ));
            }
        }
    }
}

/// Largest tracked file. Raw outputs belong in CI artifacts, artwork and captures on Drive.
const MAX_TRACKED_BYTES: u64 = 1024 * 1024;
/// Directory names that only ever held reproducible or historical material
/// (docs/README.md#quy-ước-lưu-trữ). Git history keeps what was removed.
const FORBIDDEN_DIRS: [&str; 4] = ["evidence", "archive", "screenshots", "captures"];
/// Binary, archive and raw-output kinds that need an owner with a provenance record.
const HEAVY_EXTENSIONS: [&str; 34] = [
    "svg", "png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "tif", "tiff", "ico", "heic", "psd",
    "zip", "gz", "tgz", "tar", "xz", "bz2", "7z", "rar", "log", "har", "trace", "mp4", "mov",
    "webm", "pdf", "ttf", "otf", "woff", "woff2", "lottie", "wasm",
];
/// Runtime and build inputs allowed to carry those kinds, each with the record that pins it.
const HEAVY_OWNERS: [(&str, &[&str]); 6] = [
    ("apps/vink-web/assets/brand/", &["png", "svg"]),
    ("apps/vink-web/assets/fonts/", &["woff2"]),
    ("apps/vink-web/assets/empty/", &["webp"]),
    ("apps/vink-web/assets/avatars/", &["webp"]),
    ("apps/vink-preview/cmp/fonts/", &["ttf"]),
    ("packages/expressions/assets/", &["svg"]),
];

/// Keep generated evidence, archives and oversized files out of Git.
fn hygiene(root: &Path, paths: &[String], problems: &mut Vec<String>) {
    let files: Vec<(String, u64)> = paths
        .iter()
        // A tracked path deleted in the working tree is about to leave the index.
        .filter_map(|name| {
            std::fs::symlink_metadata(root.join(name))
                .ok()
                .map(|meta| (name.to_string(), meta.len()))
        })
        .collect();
    problems.extend(hygiene_problems(&files));
}

pub(crate) fn retired_documentation_root(path: &str) -> bool {
    matches!(path.split('/').next(), Some("prd" | "decisions"))
}

fn hygiene_problems(files: &[(String, u64)]) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, bytes) in files {
        let path = Path::new(name);
        if retired_documentation_root(name) {
            problems.push(format!("{name}: move shared documentation to docs/"));
        }
        if *bytes > MAX_TRACKED_BYTES {
            problems.push(format!(
                "{name}: {bytes} bytes exceeds {MAX_TRACKED_BYTES}; keep raw output in CI artifacts and artwork on Drive"
            ));
        }
        let dirs = path.parent().into_iter().flat_map(Path::components);
        if let Some(dir) = dirs
            .filter_map(|c| c.as_os_str().to_str())
            .find(|c| FORBIDDEN_DIRS.contains(&c.to_ascii_lowercase().as_str()))
        {
            problems.push(format!(
                "{name}: `{dir}/` directories are not kept in Git; summarise in the owner registry"
            ));
        }
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if HEAVY_EXTENSIONS.contains(&extension.as_str())
            && !HEAVY_OWNERS.iter().any(|(owner, formats)| {
                name.strip_prefix(owner).is_some_and(|file| {
                    !file.contains('/')
                        && formats.contains(&extension.as_str())
                        && path
                            .extension()
                            .is_some_and(|ext| ext == extension.as_str())
                })
            })
        {
            problems.push(format!(
                "{name}: `.{extension}` files need a runtime/build owner with provenance (xtask HEAVY_OWNERS)"
            ));
        }
    }
    problems
}

/// Layer rules from AGENTS.md, checked by imports.
fn boundaries(root: &Path, problems: &mut Vec<String>) {
    let rules: [(&str, &[&str]); 2] = [
        (
            "services/vink-app/src/domain",
            &[
                "axum",
                "sqlx",
                "leptos",
                "tower",
                "tokio",
                "vink_web",
                "prost",
                "crate::http",
                "crate::persistence",
                "crate::application",
            ],
        ),
        (
            "services/vink-app/src/application",
            &[
                "axum",
                "sqlx",
                "leptos",
                "tower",
                "vink_web",
                "prost",
                "crate::http",
                "crate::persistence",
            ],
        ),
    ];
    for (dir, forbidden) in rules {
        let mut files = Vec::new();
        rust_files(&root.join(dir), &mut files);
        for file in files {
            let Some(text) = read(&file) else { continue };
            for (number, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                for name in forbidden {
                    let uses = code.contains(&format!("{name}::"))
                        || code.contains(&format!("use {name}"));
                    if uses {
                        problems.push(format!(
                            "{}:{}: `{name}` is not allowed in {dir}",
                            rel(root, &file),
                            number + 1
                        ));
                    }
                }
            }
        }
    }
    // Shared infrastructure packages (`packages/<name>/Cargo.toml`) sit below every service: no
    // service, web or HTTP framework dependency. The UI system renderer has its own rule below.
    if let Ok(entries) = std::fs::read_dir(root.join("packages")) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path().join("Cargo.toml");
            let manifest = read(&path).unwrap_or_default();
            for line in manifest.lines().map(str::trim_start) {
                let forbidden = [
                    "vink-app",
                    "vink-web",
                    "vink-identity",
                    "vink-notifications",
                    "axum",
                    "leptos",
                ]
                .into_iter()
                .find(|name| line.starts_with(name))
                .or_else(|| line.contains("../../services/").then_some("a service path"));
                if let Some(name) = forbidden {
                    problems.push(format!(
                        "{}: a shared package must not depend on `{name}`",
                        rel(root, &path)
                    ));
                }
            }
        }
    }
    ui_system(root, problems);
    mobile::check(root, problems);
    // Service dependency ownership is checked from the typed architecture specification in docs_problems.
    // Identity's and Notifications' code and migrations never touch another owner's tables. A
    // lint only: database roles that cannot connect across owners are the actual guard
    // (`verify postgres`).
    let mut foreign = Vec::new();
    for owner in ["vink-identity", "vink-notifications"] {
        let mut files = Vec::new();
        rust_files(&root.join(format!("services/{owner}/src")), &mut files);
        if let Ok(entries) = std::fs::read_dir(root.join(format!("services/{owner}/migrations"))) {
            files.extend(entries.filter_map(Result::ok).map(|e| e.path()));
        }
        let mut tables = vec![
            "working_drafts",
            "works",
            "principals",
            "revisions",
            "publications",
        ];
        if owner == "vink-notifications" {
            // App discussion/endorsement/outbox and Identity tables are not the service's.
            tables.extend([
                "comments",
                "work_endorsements",
                "notification_events",
                "notification_deliveries",
                "accounts",
                "sessions",
            ]);
        }
        foreign.extend(files.into_iter().map(|file| (owner, file, tables.clone())));
    }
    for (owner, file, tables) in foreign {
        // Quotes and escapes dropped, whitespace collapsed: `FROM\n  public."works"` still counts.
        let lowered = read(&file)
            .unwrap_or_default()
            .to_lowercase()
            .replace(['"', '\\'], "");
        let text = lowered
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace("public.", "");
        for table in tables {
            for verb in ["from", "join", "into", "update", "table"] {
                if text.contains(&format!("{verb} {table}")) {
                    problems.push(format!(
                        "{}: {owner} must not use another owner's table `{table}`",
                        rel(root, &file)
                    ));
                }
            }
        }
    }
    check_frontend_manifests(root, problems);
}

fn check_frontend_manifests(root: &Path, problems: &mut Vec<String>) {
    for manifest_rel in ["apps/vink-web/Cargo.toml", "apps/vink-admin-web/Cargo.toml"] {
        let manifest = read(&root.join(manifest_rel)).unwrap_or_default();
        for forbidden in [
            "vink-app",
            "vink-identity",
            "vink-notifications",
            "sqlx",
            "tokio-postgres",
            "prost-build",
            "protox",
            "tonic",
        ] {
            if manifest.lines().any(|l| {
                let t = l.trim_start();
                t.starts_with(forbidden)
                    || t.contains(&format!("/{forbidden}\""))
                    || t.contains(&format!("/{forbidden}'"))
            }) {
                problems.push(format!(
                    "{manifest_rel}: the browser-facing crate must not depend on `{forbidden}`"
                ));
            }
        }
    }
}

/// The UI system renders facts and dispatches intents: its Rust crates name no service, web app,
/// transport, router or database, read no browser storage and fetch nothing; its Kotlin common
/// source uses no JVM, Android or Apple platform API, so every target compiles the same code.
fn ui_system(root: &Path, problems: &mut Vec<String>) {
    const FORBIDDEN_CRATES: [&str; 10] = [
        "vink-app",
        "vink-web",
        "vink-identity",
        "vink-store-postgres",
        "axum",
        "sqlx",
        "tokio",
        "leptos_router",
        "leptos_axum",
        "gloo-net",
    ];
    for manifest in [
        "packages/ui-system/leptos/Cargo.toml",
        "packages/ui-system/patterns/leptos/Cargo.toml",
        "apps/vink-preview/leptos/Cargo.toml",
    ] {
        let text = read(&root.join(manifest)).unwrap_or_default();
        for line in text.lines().map(str::trim_start) {
            if let Some(name) = FORBIDDEN_CRATES.iter().find(|name| line.starts_with(*name)) {
                problems.push(format!(
                    "{manifest}: the UI system must not depend on `{name}`"
                ));
            }
        }
    }
    let mut sources = Vec::new();
    rust_files(&root.join("packages/ui-system/leptos/src"), &mut sources);
    rust_files(
        &root.join("packages/ui-system/patterns/leptos/src"),
        &mut sources,
    );
    rust_files(&root.join("apps/vink-preview/leptos/src"), &mut sources);
    for file in sources {
        let Some(text) = read(&file) else { continue };
        for (number, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            for name in [
                "local_storage",
                "session_storage",
                "localStorage",
                "fetch(",
                "Request::",
            ] {
                if code.contains(name) {
                    problems.push(format!(
                        "{}:{}: `{name}` is not allowed in the UI system (callers own storage and I/O)",
                        rel(root, &file),
                        number + 1
                    ));
                }
            }
        }
    }
    let mut common = Vec::new();
    kotlin_files(
        &root.join("packages/ui-system/cmp/ui/src/commonMain"),
        &mut common,
    );
    kotlin_files(
        &root.join("packages/ui-system/cmp/diagnostics/src/commonMain"),
        &mut common,
    );
    kotlin_files(
        &root.join("packages/ui-system/cmp/patterns/src/commonMain"),
        &mut common,
    );
    for file in common {
        let Some(text) = read(&file) else { continue };
        for (number, line) in text.lines().enumerate() {
            let line = line.trim_start();
            for prefix in [
                "import java.",
                "import javax.",
                "import android.",
                "import platform.",
                "import kotlinx.coroutines.swing",
            ] {
                if line.starts_with(prefix) {
                    problems.push(format!(
                        "{}:{}: `{}` is platform-specific; commonMain must compile for every target",
                        rel(root, &file),
                        number + 1,
                        prefix.trim_start_matches("import ")
                    ));
                }
            }
        }
    }
}

fn kotlin_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            kotlin_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "kt") {
            out.push(path);
        }
    }
}

/// Every served face and license matches `provenance.json` byte for byte, every face on disk is
/// recorded, and every font URL the stylesheet or the shell requests names a recorded face.
fn fonts(root: &Path, problems: &mut Vec<String>) {
    let dir = root.join(FONTS_DIR);
    let record: serde_json::Value =
        match read(&dir.join("provenance.json")).map(|t| serde_json::from_str(&t)) {
            Some(Ok(record)) => record,
            Some(Err(error)) => {
                problems.push(format!("{FONTS_DIR}/provenance.json: {error}"));
                return;
            }
            None => {
                problems.push(format!("{FONTS_DIR}/provenance.json is missing"));
                return;
            }
        };
    let files = record["files"].as_object();
    let recorded = |name: &str| files.is_some_and(|files| files.contains_key(name));
    let faces = files
        .into_iter()
        .flatten()
        .map(|(name, entry)| (name.as_str(), &entry["sha256"]));
    let licenses = record["families"]
        .as_object()
        .into_iter()
        .flat_map(|families| families.values())
        .map(|family| {
            (
                family["license_file"].as_str().unwrap_or_default(),
                &family["license_sha256"],
            )
        });
    for (name, sha256) in faces.chain(licenses) {
        match std::fs::read(dir.join(name)) {
            Ok(bytes) if sha256.as_str() == Some(sha256_hex(&bytes).as_str()) => {}
            Ok(_) => problems.push(format!(
                "{FONTS_DIR}/{name}: SHA-256 differs from provenance.json"
            )),
            Err(_) => problems.push(format!(
                "{FONTS_DIR}/{name}: listed in provenance.json but missing"
            )),
        }
    }
    for entry in std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".woff2") && !recorded(&name) {
            problems.push(format!(
                "{FONTS_DIR}/{name}: not recorded in provenance.json"
            ));
        }
    }
    desktop_fonts(root, &record, problems);
    let consumers = [
        ("apps/vink-web/style/vink.css", "url(\"fonts/"),
        ("packages/ui-system/leptos/style/tokens.css", "url(\"fonts/"),
        ("apps/vink-web/src/lib.rs", "\"/pkg/fonts/"),
    ];
    let mut referenced = std::collections::BTreeSet::new();
    for (file, prefix) in consumers {
        let text = read(&root.join(file)).unwrap_or_default();
        for (number, line) in text.lines().enumerate() {
            let Some(start) = line.find(prefix) else {
                continue;
            };
            let name = line[start + prefix.len()..]
                .split(['"', ')'])
                .next()
                .unwrap_or_default();
            referenced.insert(name.to_owned());
            if !recorded(name) {
                problems.push(format!(
                    "{file}:{}: font `{name}` is not a recorded asset",
                    number + 1
                ));
            }
        }
    }
    for name in files.into_iter().flat_map(|map| map.keys()) {
        if !referenced.contains(name) {
            eprintln!("warning: {FONTS_DIR}/{name}: no font URL found in Web CSS or shell");
        }
    }
}

/// The Desktop adapter follows the web face list; derivatives have one provenance owner.
fn desktop_fonts(root: &Path, record: &serde_json::Value, problems: &mut Vec<String>) {
    let dir = root.join(DESKTOP_FONTS_DIR);
    if record["desktop"]["directory"].as_str() != Some(DESKTOP_FONTS_DIR) {
        problems.push(format!(
            "{FONTS_DIR}/provenance.json: invalid Desktop directory"
        ));
    }
    let mut recorded = std::collections::BTreeSet::new();
    for (source, entry) in record["files"].as_object().into_iter().flatten() {
        let expected = format!("{}.ttf", source.trim_end_matches(".woff2"));
        let derivative = &entry["desktop"];
        if derivative["file"].as_str() != Some(expected.as_str()) {
            problems.push(format!(
                "{source}: missing or mismatched Desktop derivative"
            ));
            continue;
        }
        recorded.insert(expected.clone());
        match std::fs::read(dir.join(&expected)) {
            Ok(bytes) => {
                if derivative["sha256"].as_str() != Some(sha256_hex(&bytes).as_str())
                    || derivative["bytes"].as_u64() != Some(bytes.len() as u64)
                    || !bytes.starts_with(&[0, 1, 0, 0])
                {
                    problems.push(format!("{DESKTOP_FONTS_DIR}/{expected}: format/length/SHA-256 differs from provenance.json"));
                }
            }
            Err(_) => problems.push(format!(
                "{DESKTOP_FONTS_DIR}/{expected}: listed but missing"
            )),
        }
    }
    for entry in std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".ttf") && !recorded.contains(&name) {
            problems.push(format!(
                "{DESKTOP_FONTS_DIR}/{name}: not recorded in provenance.json"
            ));
        }
    }
}

/// The editor runtime pins exact package versions, and its lockfile was produced from the same
/// manifest, so `npm ci` installs what was reviewed.
pub(crate) fn editor_packages(root: &Path, problems: &mut Vec<String>) {
    const DIR: &str = "apps/vink-web/editor";
    let mut parse = |name: &str| -> Option<serde_json::Value> {
        match read(&root.join(DIR).join(name)).map(|t| serde_json::from_str(&t)) {
            Some(Ok(value)) => Some(value),
            Some(Err(error)) => {
                problems.push(format!("{DIR}/{name}: {error}"));
                None
            }
            None => {
                problems.push(format!("{DIR}/{name} is missing"));
                None
            }
        }
    };
    let (Some(manifest), Some(lock)) = (parse("package.json"), parse("package-lock.json")) else {
        return;
    };
    for section in ["dependencies", "devDependencies"] {
        let declared = manifest[section].as_object().cloned().unwrap_or_default();
        for (name, version) in &declared {
            let version = version.as_str().unwrap_or_default();
            let exact = version.split('.').count() == 3
                && version.split('.').all(|part| part.parse::<u32>().is_ok());
            if !exact {
                problems.push(format!(
                    "{DIR}/package.json: {name} must pin an exact version, not `{version}`"
                ));
            }
        }
        if lock["packages"][""][section] != manifest[section] {
            problems.push(format!(
                "{DIR}/package-lock.json: {section} differ from package.json; run `npm install` there"
            ));
        }
    }
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Every member inherits the workspace forbid. The external split macro FFI is reviewed
/// separately (web-preview-boundary.md). Every owner-local Kani manifest,
/// which compiles production sources outside the workspace, repeats the forbid. A `compile_fail`
/// doctest needs a lawful twin with the same setup: stable rustdoc ignores its error code, so a
/// broken import or a renamed constructor would also "fail to compile" and pass.
fn safety(root: &Path, problems: &mut Vec<String>) {
    let workspace = read(&root.join("Cargo.toml")).unwrap_or_default();
    if !table(&workspace, "workspace.lints.rust")
        .into_iter()
        .any(forbids_unsafe)
    {
        problems
            .push("Cargo.toml: [workspace.lints.rust] must set unsafe_code = \"forbid\"".into());
    }
    let members = workspace_members(&workspace);
    if members.is_empty() {
        problems.push("Cargo.toml: no [workspace] members found".into());
    }
    for member in members {
        let path = format!("{member}/Cargo.toml");
        let manifest = read(&root.join(&path)).unwrap_or_default();
        if let Some(problem) = member_lints(&manifest) {
            problems.push(format!("{path}: {problem}"));
        }
        let mut files = Vec::new();
        rust_files(&root.join(&member).join("src"), &mut files);
        for file in files {
            let text = read(&file).unwrap_or_default();
            if text.contains("```compile_fail") && !text.contains("Lawful twin") {
                problems.push(format!(
                    "{}: a compile_fail doctest needs a \"Lawful twin\" doctest with the same setup",
                    rel(root, &file)
                ));
            }
        }
    }
    for (manifest, _) in crate::kani::MANIFESTS {
        let text = read(&root.join(manifest)).unwrap_or_default();
        if !table(&text, "lints.rust").into_iter().any(forbids_unsafe) {
            problems.push(format!(
                "{manifest}: [lints.rust] must repeat unsafe_code = \"forbid\""
            ));
        }
    }
}

fn forbids_unsafe(line: &str) -> bool {
    line.replace(' ', "") == "unsafe_code=\"forbid\""
}

fn member_lints(manifest: &str) -> Option<&'static str> {
    let inherits = table(manifest, "lints")
        .into_iter()
        .any(|line| line.replace(' ', "") == "workspace=true");
    let overrides = manifest
        .lines()
        .any(|line| line.trim_start().starts_with("[lints."));
    (!inherits || overrides).then_some(
        "must inherit the workspace lints: `[lints] workspace = true`, no [lints.*] table",
    )
}

/// Settings of the TOML table `[name]` up to the next header, without blanks and comments.
fn table<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let header = format!("[{name}]");
    text.lines()
        .map(str::trim)
        .skip_while(|line| *line != header)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

fn workspace_members(workspace: &str) -> Vec<String> {
    let Some((_, rest)) = workspace.split_once("members = [") else {
        return Vec::new();
    };
    rest.split(']')
        .next()
        .unwrap_or_default()
        .split(',')
        .map(|entry| entry.trim().trim_matches('"').to_string())
        .filter(|entry| !entry.is_empty())
        .collect()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_must_inherit_the_workspace_lints_unchanged() {
        let ok = "[package]\nname = \"a\"\n\n[lints]\nworkspace = true\n\n[dependencies]\n";
        assert_eq!(member_lints(ok), None);
        assert!(member_lints("[package]\nname = \"a\"\n").is_some());
        assert!(member_lints("[lints]\nworkspace = false\n").is_some());
        let overridden = "[lints]\nworkspace = true\n[lints.rust]\nunsafe_code = \"allow\"\n";
        assert!(member_lints(overridden).is_some());
        // A setting under another table is not the lints opt-in.
        assert!(member_lints("[package]\nworkspace = true\n[lints]\n").is_some());
    }

    #[test]
    fn the_workspace_member_list_and_forbid_are_read_from_their_tables() {
        let workspace = "[workspace]\nmembers = [\n    \"apps/a\",\n    \"xtask\",\n]\n\n\
            [workspace.lints.rust]\n# no crate needs it\nunsafe_code = \"forbid\"\n[x]\n";
        assert_eq!(workspace_members(workspace), ["apps/a", "xtask"]);
        assert!(
            table(workspace, "workspace.lints.rust")
                .into_iter()
                .any(forbids_unsafe)
        );
        assert!(!table(workspace, "x").into_iter().any(forbids_unsafe));
        assert!(!forbids_unsafe("unsafe_code = \"deny\""));
    }

    #[test]
    fn markdown_checks_links_and_images_at_their_source_lines() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let text = "See [source](src/main.rs) and [a](<y z.md#top>), `[example](literal)`.\n\
            ![image](missing.png) and [guide][ref].\n\n[ref]: missing.md\n";
        let mut problems = Vec::new();
        check_markdown_links(root, &root.join("notes.md"), text, &mut problems);
        assert_eq!(
            problems,
            [
                "notes.md:1: broken link `y z.md#top`",
                "notes.md:2: broken link `missing.png`",
                "notes.md:2: broken link `missing.md`",
            ]
        );
    }

    #[test]
    fn frontmatter_requires_matching_name_and_description() {
        for description in [
            "Does x. # example: text",
            r#""Giữ: dấu" # comment"#,
            "'Uses the author''s text: unchanged.'",
        ] {
            let skill = format!("---\r\nname: vink-x\r\ndescription: {description}\r\n---\r\n");
            assert!(
                skill_frontmatter("vink-x", &skill).is_empty(),
                "{description}"
            );
        }
        for description in [
            "Does x: y.",
            r#""unterminated"#,
            "''",
            "# comment only",
            "[one, two]",
            "|-\n  x",
            ">+\n  x",
            "starts here\n  continues here",
            "\n  on another line",
        ] {
            let skill = format!("---\nname: vink-x\ndescription: {description}\n---\n");
            assert!(
                !skill_frontmatter("vink-x", &skill).is_empty(),
                "{description:?}"
            );
        }
        let bad = "---\nname: other\ndescription: >-\n---\n";
        assert_eq!(skill_frontmatter("vink-x", bad).len(), 2);
        let unclosed = "---\nname: vink-x\ndescription: Does x.\n# Body\n";
        assert!(!skill_frontmatter("vink-x", unclosed).is_empty());
    }

    #[test]
    fn skill_links_are_checked_only_in_the_markdown_body() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let text = "---\n\nname: vink-x\ndescription: '[$vink-y](other)'\n---\n\n\
            See [vink-y](Cargo.toml). Literal: `[$vink-y](other)`.\n\
            ```md\n[$vink-y](other)\n```\n\n\
            ---\nSee [$vink-y][ref].\n---\n\n[ref]: Cargo.toml\n";
        let mut problems = Vec::new();
        check_markdown_links(root, &root.join("SKILL.md"), text, &mut problems);
        assert_eq!(
            problems,
            ["SKILL.md:13: use a runtime-neutral skill link label"]
        );
    }

    #[test]
    fn discovery_rejects_missing_metadata_and_a_wrong_claude_link() {
        let path = std::env::temp_dir().join(format!("vink-discovery-{}", std::process::id()));
        let canonical = path.join(".agents/skills/vink-a");
        std::fs::create_dir_all(canonical.join("agents")).unwrap();
        std::fs::create_dir_all(path.join(".claude/skills")).unwrap();
        std::fs::write(
            canonical.join("SKILL.md"),
            "---\nname: vink-a\ndescription: A\n---\n",
        )
        .unwrap();
        std::fs::write(path.join("AGENTS.md"), "Rules").unwrap();
        std::fs::write(path.join("CLAUDE.md"), "@AGENTS.md").unwrap();
        std::fs::write(
            path.join(".agents/skills/README.md"),
            "[A](vink-a/SKILL.md)",
        )
        .unwrap();
        // A mirrored file is readable by Claude but lacks a link to its canonical owner.
        let mirror = path.join(".claude/skills/vink-a");
        std::fs::create_dir_all(&mirror).unwrap();
        std::fs::copy(canonical.join("SKILL.md"), mirror.join("SKILL.md")).unwrap();
        let mut problems = Vec::new();
        skills(&path, &mut problems);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("openai.yaml")));
        assert!(problems.iter().any(|p| p.contains("symlink")));
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn metadata_checks_the_invocation_in_its_field() {
        let yaml = "interface:\n  display_name: $vink-a\n  short_description: A\n  default_prompt: Use $vink-ab";
        assert!(skill_interface("vink-a", yaml).is_err());
        assert!(skill_interface("vink-a", &yaml.replace("Use $vink-ab", "Use $vink-a.")).is_ok());
    }

    #[test]
    fn external_anchor_and_line_links_are_handled() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert_eq!(
            broken(&mut Default::default(), &file, "https://example.com/x"),
            None
        );
        assert_eq!(broken(&mut Default::default(), &file, "#section"), None);
        assert_eq!(
            broken(&mut Default::default(), &file, "src/main.rs:12"),
            None
        );
        assert_eq!(
            broken(&mut Default::default(), &file, "missing.md"),
            Some("missing.md".into())
        );
    }

    #[test]
    fn asset_owners_only_accept_their_runtime_formats() {
        for path in [
            "brand/mark.webp",
            "empty/art.png",
            "avatars/a.svg",
            "fonts/other.ttf",
            "empty/sub/art.webp",
            "avatars/a.WEBP",
            "other.svg",
        ] {
            assert_eq!(
                hygiene_problems(&[(format!("apps/vink-web/assets/{path}"), 42)]).len(),
                1
            );
        }
    }

    #[test]
    fn hygiene_rejects_evidence_archives_heavy_kinds_and_oversized_files() {
        let files = |list: &[(&str, u64)]| -> Vec<(String, u64)> {
            list.iter().map(|(n, b)| (n.to_string(), *b)).collect()
        };
        let lawful = files(&[
            (
                "apps/vink-web/assets/brand/ink-ring-badge-dark-24.png",
                1_042,
            ),
            (
                "apps/vink-web/assets/fonts/literata-variable.woff2",
                256_620,
            ),
            ("apps/vink-web/e2e/visual-evidence.mjs", 40_000),
            (".agents/skills/vink-ui-evidence-drive/SKILL.md", 4_000),
            ("docs/archive-policy.md", 100),
        ]);
        assert!(hygiene_problems(&lawful).is_empty());
        let problems = hygiene_problems(&files(&[
            ("prd/requirements.md", 10),
            ("decisions/record.toml", 10),
            ("docs/engineering/evidence/run-1/README.md", 10),
            ("docs/Archive/old.md", 10),
            ("docs/design-system/board.PNG", 10),
            ("apps/vink-web/assets/brandx/logo.png", 10),
            ("target-copy/run.log", 10),
            ("apps/vink-web/e2e/huge.mjs", MAX_TRACKED_BYTES + 1),
        ]));
        for expected in [
            "prd/requirements.md: move shared documentation",
            "decisions/record.toml: move shared documentation",
            "docs/engineering/evidence/run-1/README.md: `evidence/`",
            "docs/Archive/old.md: `Archive/`",
            "docs/design-system/board.PNG: `.png`",
            "apps/vink-web/assets/brandx/logo.png: `.png`",
            "target-copy/run.log: `.log`",
            "apps/vink-web/e2e/huge.mjs: 1048577 bytes",
        ] {
            assert!(
                problems.iter().any(|p| p.starts_with(expected)),
                "{expected}: {problems:?}"
            );
        }
        assert_eq!(problems.len(), 8, "{problems:?}");
    }

    #[test]
    fn brand_cmp_uses_the_same_paths_and_fills_as_the_web_marks() {
        let root = crate::root();
        let artwork =
            read(&root.join(
                "packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui/VinkBrandArtwork.kt",
            ))
            .unwrap();
        // Compose wraps the long path between commands for readability.
        let path: String = artwork
            .split("\"\"\"")
            .nth(1)
            .unwrap()
            .lines()
            .map(str::trim)
            .collect();
        for theme in ["light", "dark"] {
            let mark = read(
                &root
                    .join(BRAND_DIR)
                    .join(format!("ink-ring-mark-{theme}.svg")),
            )
            .unwrap();
            let fill = mark
                .split("fill=\"#")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap();
            assert!(artwork.contains(&format!("BRAND_MARK_{} = 0xFF{fill}", theme.to_uppercase())));
            assert!(
                mark.contains(&format!("d=\"{path}\"")),
                "CMP path differs from {theme} SVG"
            );
        }
    }

    #[test]
    fn brand_rejects_theme_swaps_legacy_urls_and_rehashed_favicon() {
        let root = std::env::temp_dir().join(format!("vink-brand-check-{}", std::process::id()));
        let dir = root.join(BRAND_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        let source_root = crate::root();
        let mut record: serde_json::Value = serde_json::from_str(
            &read(&source_root.join(BRAND_DIR).join("provenance.json")).unwrap(),
        )
        .unwrap();
        std::fs::copy(
            source_root.join(BRAND_SOURCE_MANIFEST),
            root.join(BRAND_SOURCE_MANIFEST),
        )
        .unwrap();
        for name in record["files"].as_object().unwrap().keys() {
            std::fs::copy(source_root.join(BRAND_DIR).join(name), dir.join(name)).unwrap();
        }
        let write_record = |record: &serde_json::Value| {
            std::fs::write(dir.join("provenance.json"), record.to_string()).unwrap();
        };
        write_record(&record);
        let mut problems = Vec::new();
        brand(&root, &mut problems);
        assert!(problems.is_empty(), "{problems:?}");

        // A valid approved file cannot stand in for another theme or use a legacy URL.
        let dark = "ink-ring-mark-dark.svg";
        for name in ["ink-ring-mark-light.svg", "vink-mark-light.svg"] {
            std::fs::copy(dir.join(dark), dir.join(name)).unwrap();
            record["files"][name] = record["files"][dark].clone();
        }
        // Rehashing the fallback must not bless replacement artwork.
        let favicon = "ink-ring-favicon.svg";
        let replacement = b"<svg xmlns='http://www.w3.org/2000/svg'><circle r='1'/></svg>";
        std::fs::write(dir.join(favicon), replacement).unwrap();
        record["files"][favicon]["sha256"] = sha256_hex(replacement).into();
        record["files"][favicon]["bytes"] = replacement.len().into();
        let png = "ink-ring-badge-light-96.png";
        let other = "ink-ring-badge-dark-96.png";
        std::fs::copy(dir.join(other), dir.join(png)).unwrap();
        record["files"][png] = record["files"][other].clone();
        write_record(&record);
        brand(&root, &mut problems);
        for expected in [
            "ink-ring-mark-light.svg: differs from approved source svg/vink-logo-nobg-light.svg",
            "vink-mark-light.svg: unexpected served brand asset",
            "ink-ring-favicon.svg: differs from approved source svg/vink-logo-badge-adaptive.svg",
            "ink-ring-badge-light-96.png: differs from reviewed Web derivative",
        ] {
            assert!(
                problems.iter().any(|p| p.ends_with(expected)),
                "{problems:?}"
            );
        }
        problems.clear();
        // Neither the archived ZIP identity nor the committed source manifest can be re-pinned.
        record["reference_sha256"] = sha256_hex(b"other zip").into();
        std::fs::write(root.join(BRAND_SOURCE_MANIFEST), b"{}").unwrap();
        record["source_manifest_sha256"] = sha256_hex(b"{}").into();
        write_record(&record);
        brand(&root, &mut problems);
        std::fs::remove_dir_all(root).unwrap();
        for expected in [
            "reference_sha256 differs from approved vink-logo-pack",
            "source_manifest_path differs from approved vink-logo-pack",
        ] {
            assert!(
                problems.iter().any(|p| p.ends_with(expected)),
                "{problems:?}"
            );
        }
    }

    #[test]
    fn font_assets_must_match_their_provenance() {
        let root = std::env::temp_dir().join(format!("vink-fonts-check-{}", std::process::id()));
        let dir = root.join(FONTS_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(root.join("apps/vink-web/src")).unwrap();
        std::fs::create_dir_all(root.join("apps/vink-web/style")).unwrap();
        std::fs::write(dir.join("a.woff2"), b"face").unwrap();
        std::fs::write(dir.join("stray.woff2"), b"x").unwrap();
        std::fs::write(dir.join("OFL.txt"), b"license").unwrap();
        let desktop_dir = root.join(DESKTOP_FONTS_DIR);
        std::fs::create_dir_all(&desktop_dir).unwrap();
        let desktop_bytes = [0, 1, 0, 0, 7];
        std::fs::write(desktop_dir.join("a.ttf"), desktop_bytes).unwrap();
        let record = format!(
            r#"{{"desktop": {{"directory": "{DESKTOP_FONTS_DIR}"}},
                "files": {{"a.woff2": {{"sha256": "{}", "desktop": {{"file": "a.ttf", "bytes": 5, "sha256": "{}"}}}}}},
                "families": {{"A": {{"license_file": "OFL.txt", "license_sha256": "0"}}}}}}"#,
            sha256_hex(b"face"),
            sha256_hex(&desktop_bytes),
        );
        std::fs::write(dir.join("provenance.json"), record).unwrap();
        std::fs::write(
            root.join("apps/vink-web/style/vink.css"),
            "src: url(\"fonts/a.woff2\");\nsrc: url(\"fonts/b.woff2\");\n",
        )
        .unwrap();
        std::fs::write(
            root.join("apps/vink-web/src/lib.rs"),
            "href=\"/pkg/fonts/a.woff2\"\n",
        )
        .unwrap();
        let mut problems = Vec::new();
        fonts(&root, &mut problems);
        std::fs::remove_dir_all(&root).unwrap();
        problems.sort();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[0].ends_with("OFL.txt: SHA-256 differs from provenance.json"));
        assert!(problems[1].ends_with("stray.woff2: not recorded in provenance.json"));
        assert!(problems[2].contains("vink.css:2: font `b.woff2`"));
    }

    #[test]
    fn desktop_font_derivative_checks_detect_corruption_and_unowned_files() {
        let root =
            std::env::temp_dir().join(format!("vink-desktop-fonts-check-{}", std::process::id()));
        let dir = root.join(DESKTOP_FONTS_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        let bytes = [0, 1, 0, 0, 7];
        let record = serde_json::json!({
            "desktop": {"directory": DESKTOP_FONTS_DIR},
            "files": {"a.woff2": {"desktop": {"file": "a.ttf", "bytes": bytes.len(), "sha256": sha256_hex(&bytes)}}}
        });
        std::fs::write(dir.join("a.ttf"), bytes).unwrap();
        let mut problems = Vec::new();
        desktop_fonts(&root, &record, &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        // Valid header and unchanged byte count: only the pinned hash detects this mutation.
        std::fs::write(dir.join("a.ttf"), [0, 1, 0, 0, 8]).unwrap();
        std::fs::write(dir.join("stray.ttf"), bytes).unwrap();
        desktop_fonts(&root, &record, &mut problems);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("a.ttf: format/length/SHA-256"));
        assert!(problems[1].contains("stray.ttf: not recorded"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ui_system_rejects_services_storage_and_platform_imports() {
        let root = std::env::temp_dir().join(format!("vink-ui-check-{}", std::process::id()));
        let src = root.join("packages/ui-system/leptos/src");
        let patterns = root.join("packages/ui-system/patterns/leptos");
        std::fs::create_dir_all(patterns.join("src")).unwrap();
        std::fs::write(
            patterns.join("Cargo.toml"),
            "[dependencies]\nvink-app = \"0.1\"\n",
        )
        .unwrap();
        std::fs::write(patterns.join("src/item.rs"), "fn read() { fetch(); }").unwrap();
        let common = root.join("packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&common).unwrap();
        std::fs::write(
            root.join("packages/ui-system/leptos/Cargo.toml"),
            "[dependencies]\nleptos.workspace = true\nleptos_router = \"0.8\"\n",
        )
        .unwrap();
        std::fs::write(
            src.join("lib.rs"),
            "let s = window().local_storage(); // local_storage ok here\n",
        )
        .unwrap();
        std::fs::write(
            common.join("A.kt"),
            "import androidx.compose.ui.unit.dp\nimport java.io.File\n",
        )
        .unwrap();
        let mut problems = Vec::new();
        ui_system(&root, &mut problems);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(problems.len(), 5, "{problems:?}");
        for expected in [
            "must not depend on `leptos_router`",
            "must not depend on `vink-app`",
            "lib.rs:1: `local_storage`",
            "patterns/leptos/src/item.rs:1: `fetch(`",
            "A.kt:2: `java.`",
        ] {
            assert!(
                problems.iter().any(|p| p.contains(expected)),
                "{problems:?}"
            );
        }
    }

    #[test]
    fn editor_packages_are_pinned_and_locked() {
        let root = std::env::temp_dir().join(format!("vink-editor-check-{}", std::process::id()));
        let dir = root.join("apps/vink-web/editor");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("package.json"),
            r#"{"dependencies": {"a": "1.2.3", "b": "^2.0.0"}, "devDependencies": {"c": "3.0.0"}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("package-lock.json"),
            r#"{"packages": {"": {"dependencies": {"a": "1.2.3", "b": "^2.0.0"},
                "devDependencies": {"c": "3.0.1"}}}}"#,
        )
        .unwrap();
        let mut problems = Vec::new();
        editor_packages(&root, &mut problems);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("b must pin an exact version, not `^2.0.0`"));
        assert!(problems[1].contains("devDependencies differ from package.json"));
    }

    #[test]
    fn frontend_manifests_reject_service_and_proto_tooling_dependencies() {
        let root = std::env::temp_dir().join(format!("vink-frontend-deps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("apps/vink-web")).unwrap();
        std::fs::create_dir_all(root.join("apps/vink-admin-web")).unwrap();
        std::fs::write(
            root.join("apps/vink-web/Cargo.toml"),
            "[dependencies]\nvink-app = { path = \"../../services/vink-app\" }\nprotox = \"0.10.0\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("apps/vink-admin-web/Cargo.toml"),
            "[dependencies]\nvink-identity = { path = \"../../services/vink-identity\" }\ntonic = \"0.14\"\n",
        )
        .unwrap();
        let mut problems = Vec::new();
        check_frontend_manifests(&root, &mut problems);
        let _ = std::fs::remove_dir_all(&root);
        assert!(problems.iter().any(|p| p.contains("vink-app")));
        assert!(problems.iter().any(|p| p.contains("protox")));
        assert!(problems.iter().any(|p| p.contains("vink-identity")));
        assert!(problems.iter().any(|p| p.contains("tonic")));
    }
}
