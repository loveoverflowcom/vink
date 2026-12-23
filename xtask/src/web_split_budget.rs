//! Admission checks on the staged standalone release, including receipt hits.
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Seek, Write},
    path::{Path, PathBuf},
    process::Command,
};

const DOMAINS: &[&str] = &[
    "account",
    "author",
    "collection",
    "collections",
    "desk",
    "editor",
    "legal",
    "moderation",
    "notifications",
    "profile",
    "ranking",
    "search",
];
const CORE: &str = "vink_bg.wasm";
const LOADER: &str = "__wasm_split.js";
const ENTRY: &str = "vink.js";
const CORE_MAX: u64 = 1_180_000;
const STARTUP_MAX: u64 = 1_240_000;
const ALL_WASM_MAX: u64 = 2_200_000;

#[derive(Deserialize)]
struct Manifest {
    schema: u32,
    routes: BTreeMap<String, Vec<String>>,
    files: BTreeMap<String, String>,
}

fn graph(manifest: &Manifest) -> Result<BTreeSet<String>, String> {
    let expected: BTreeSet<_> = DOMAINS.iter().copied().collect();
    if manifest.schema != 1
        || manifest
            .routes
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
            != expected
    {
        return Err("WASM split manifest differs from the standalone domain inventory".into());
    }
    let mut wasm = BTreeSet::from([CORE.to_owned()]);
    for (route, deps) in &manifest.routes {
        let own = format!("split_{route}");
        let names: BTreeSet<_> = deps.iter().collect();
        if !names.contains(&own)
            || names.len() != deps.len()
            || deps.iter().any(|dep| {
                let shared = dep.strip_prefix("chunk_").is_some_and(|id| {
                    !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())
                });
                *dep != own && !shared
            })
        {
            return Err(format!("invalid WASM split edges for {route}"));
        }
        wasm.extend(deps.iter().map(|dep| format!("{dep}.wasm")));
    }
    let addressed: BTreeSet<_> = manifest.files.keys().cloned().collect();
    let mut expected = wasm.clone();
    expected.extend([ENTRY.to_owned(), LOADER.to_owned()]);
    if addressed != expected {
        return Err("WASM split manifest files differ from its graph".into());
    }
    Ok(wasm)
}

fn enforce(core: u64, startup: u64, all_wasm: u64) -> Result<(), String> {
    for (name, bytes, max) in [
        ("core WASM", core, CORE_MAX),
        ("startup JS + core", startup, STARTUP_MAX),
        ("all WASM", all_wasm, ALL_WASM_MAX),
    ] {
        if bytes > max {
            return Err(format!(
                "WASM split Brotli budget: {name} is {bytes} B, limit {max} B"
            ));
        }
    }
    Ok(())
}

fn snippets(dir: &Path, outputs: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            snippets(&entry.path(), outputs)?;
        } else if kind.is_file() && entry.path().extension().is_some_and(|ext| ext == "js") {
            outputs.push(entry.path());
        }
    }
    Ok(())
}

pub(crate) fn verify(root: &Path, stage: &Path) -> Result<(), String> {
    use crate::checks::sha256_hex;

    let data = fs::read(stage.join("vink-split.json")).map_err(|e| e.to_string())?;
    let manifest: Manifest = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    let wasm = graph(&manifest)?;
    let actual_wasm = fs::read_dir(stage)
        .map_err(|e| e.to_string())?
        .map(|entry| entry.map(|file| file.file_name().to_string_lossy().into_owned()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|name| name.ends_with(".wasm"))
        .collect::<BTreeSet<_>>();
    if actual_wasm != wasm {
        return Err("staged WASM differs from the split graph".into());
    }
    let mut paths = manifest
        .files
        .keys()
        .map(|name| stage.join(name))
        .collect::<Vec<_>>();
    snippets(&stage.join("snippets"), &mut paths)?;

    let mut jobs = BTreeMap::new();
    let mut assets = BTreeMap::new();
    for path in paths {
        let name = path.strip_prefix(stage).map_err(|e| e.to_string())?;
        let name = name.to_str().ok_or("invalid split asset filename")?;
        let data = fs::read(&path).map_err(|e| format!("{name}: {e}"))?;
        let digest = sha256_hex(&data);
        if manifest
            .files
            .get(name)
            .is_some_and(|expected| *expected != digest)
        {
            return Err(format!("WASM split digest differs for {name}"));
        }
        assets.insert(name.to_owned(), (digest.clone(), data.len() as u64));
        jobs.insert(digest, path);
    }

    // Use the production packager's q11 settings and round-trip verification.
    let mut input = tempfile::tempfile().map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut input, &jobs).map_err(|e| e.to_string())?;
    input
        .flush()
        .and_then(|()| input.rewind())
        .map_err(|e| e.to_string())?;
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let output = Command::new("node")
        .current_dir(root)
        .arg("infra/cloudflare/production/precompress.mjs")
        .arg(scratch.path())
        .stdin(input)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "measure split Brotli: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    #[derive(Deserialize)]
    struct Variant {
        bytes: u64,
    }
    let variants: BTreeMap<String, Variant> =
        serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    let size = |(digest, raw): &(String, u64)| variants.get(digest).map_or(*raw, |br| br.bytes);
    let core = size(&assets[CORE]);
    let startup = core
        + assets
            .iter()
            .filter(|(name, _)| name.ends_with(".js"))
            .map(|(_, asset)| size(asset))
            .sum::<u64>();
    let all_wasm = wasm.iter().map(|name| size(&assets[name])).sum();
    println!(
        "==> WASM split Brotli q11: core {core} B, startup {startup} B, all WASM {all_wasm} B"
    );
    enforce(core, startup, all_wasm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_gate_rejects_each_overage() {
        assert!(enforce(CORE_MAX, STARTUP_MAX, ALL_WASM_MAX).is_ok());
        for (core, startup, all_wasm, area) in [
            (CORE_MAX + 1, STARTUP_MAX, ALL_WASM_MAX, "core WASM"),
            (CORE_MAX, STARTUP_MAX + 1, ALL_WASM_MAX, "startup JS + core"),
            (CORE_MAX, STARTUP_MAX, ALL_WASM_MAX + 1, "all WASM"),
        ] {
            assert!(enforce(core, startup, all_wasm).unwrap_err().contains(area));
        }
    }

    #[test]
    fn graph_rejects_missing_domains_and_cross_domain_edges() {
        let mut routes = BTreeMap::new();
        let mut files = BTreeMap::from([
            (CORE.into(), String::new()),
            (ENTRY.into(), String::new()),
            (LOADER.into(), String::new()),
        ]);
        for name in DOMAINS {
            routes.insert((*name).to_owned(), vec![format!("split_{name}")]);
            files.insert(format!("split_{name}.wasm"), String::new());
        }
        let mut manifest = Manifest {
            schema: 1,
            routes,
            files,
        };
        assert!(graph(&manifest).is_ok());

        let desk = manifest.routes.get_mut("desk").unwrap();
        desk.push("split_editor".into());
        assert!(graph(&manifest).unwrap_err().contains("edges for desk"));
        manifest.routes.remove("desk");
        assert!(graph(&manifest).unwrap_err().contains("domain inventory"));
    }
}
