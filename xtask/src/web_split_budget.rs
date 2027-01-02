//! Admission checks on staged release bundles, including receipt hits: the split graph and size of
//! the standalone and hydrated apps, and the size of an unsplit hydrated bundle (#490).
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
    "moderator_review",
    "notifications",
    "profile",
    "ranking",
    "search",
    "sketches",
];
const CORE: &str = "vink_bg.wasm";
const LOADER: &str = "__wasm_split.js";
const ENTRY: &str = "vink.js";

/// Brotli q11 ceilings of one split bundle, and the groups it keeps in its core.
struct Budget {
    name: &'static str,
    in_core: &'static [&'static str],
    core: u64,
    startup: u64,
    all_wasm: u64,
}

const STANDALONE: Budget = Budget {
    name: "standalone split",
    in_core: &[],
    core: 1_180_000,
    startup: 1_240_000,
    all_wasm: 2_200_000,
};
/// Production's bundle. The server renders `ranking` and `search` inside core routes.
const HYDRATE: Budget = Budget {
    name: "hydrate split",
    in_core: &["ranking", "search"],
    core: 1_850_000,
    startup: 1_900_000,
    all_wasm: 3_450_000,
};
/// Everything a first visit downloads before an unsplit bundle (`VINK_WASM_SPLIT=0`) hydrates.
const HYDRATE_STARTUP_MAX: u64 = 2_850_000;

#[derive(Deserialize)]
struct Manifest {
    schema: u32,
    routes: BTreeMap<String, Vec<String>>,
    files: BTreeMap<String, String>,
}

fn graph(manifest: &Manifest, budget: &Budget) -> Result<BTreeSet<String>, String> {
    let expected: BTreeSet<_> = DOMAINS
        .iter()
        .copied()
        .filter(|name| !budget.in_core.contains(name))
        .collect();
    if manifest.schema != 1
        || manifest
            .routes
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
            != expected
    {
        return Err(format!(
            "WASM split manifest differs from the {} domain inventory",
            budget.name
        ));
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

fn enforce(budget: &Budget, core: u64, startup: u64, all_wasm: u64) -> Result<(), String> {
    limit(budget.name, "core WASM", core, budget.core)?;
    limit(budget.name, "startup JS + core", startup, budget.startup)?;
    limit(budget.name, "all WASM", all_wasm, budget.all_wasm)
}

fn limit(bundle: &str, name: &str, bytes: u64, max: u64) -> Result<(), String> {
    if bytes > max {
        return Err(format!(
            "{bundle} Brotli budget: {name} is {bytes} B, limit {max} B"
        ));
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

/// `feature` is the Cargo feature list of the staged split bundle.
pub(crate) fn verify(root: &Path, stage: &Path, feature: &str) -> Result<(), String> {
    use crate::checks::sha256_hex;

    let budget = if feature.starts_with("csr,") {
        &STANDALONE
    } else {
        &HYDRATE
    };

    let data = fs::read(stage.join("vink-split.json")).map_err(|e| e.to_string())?;
    let manifest: Manifest = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    let wasm = graph(&manifest, budget)?;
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

    let variants = brotli(root, &jobs)?;
    let size = |(digest, raw): &(String, u64)| variants.get(digest).copied().unwrap_or(*raw);
    let core = size(&assets[CORE]);
    let startup = core
        + assets
            .iter()
            .filter(|(name, _)| name.ends_with(".js"))
            .map(|(_, asset)| size(asset))
            .sum::<u64>();
    let all_wasm = wasm.iter().map(|name| size(&assets[name])).sum();
    println!(
        "==> {} Brotli q11: core {core} B, startup {startup} B, all WASM {all_wasm} B",
        budget.name
    );
    enforce(budget, core, startup, all_wasm)
}

/// Without a split, the hydrated release's module, entry script and snippets all load at startup.
pub(crate) fn verify_hydrate(root: &Path, stage: &Path) -> Result<(), String> {
    let mut paths = vec![stage.join(CORE), stage.join(ENTRY)];
    snippets(&stage.join("snippets"), &mut paths)?;
    let mut jobs = BTreeMap::new();
    let mut assets = Vec::new();
    for path in paths {
        let data = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let digest = crate::checks::sha256_hex(&data);
        assets.push((digest.clone(), data.len() as u64));
        jobs.insert(digest, path);
    }
    let variants = brotli(root, &jobs)?;
    let startup = assets
        .iter()
        .map(|(digest, raw)| variants.get(digest).copied().unwrap_or(*raw))
        .sum();
    println!(
        "==> hydrate Brotli q11: startup JS + WASM {startup} B, limit {HYDRATE_STARTUP_MAX} B"
    );
    limit("hydrate", "startup JS + WASM", startup, HYDRATE_STARTUP_MAX)
}

/// Brotli sizes by SHA-256, from the production packager's q11 settings and round-trip check.
/// A file that does not shrink has no entry.
fn brotli(root: &Path, jobs: &BTreeMap<String, PathBuf>) -> Result<BTreeMap<String, u64>, String> {
    let mut input = tempfile::tempfile().map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut input, jobs).map_err(|e| e.to_string())?;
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
            "measure bundle Brotli: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    #[derive(Deserialize)]
    struct Variant {
        bytes: u64,
    }
    let variants: BTreeMap<String, Variant> =
        serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    Ok(variants
        .into_iter()
        .map(|(digest, variant)| (digest, variant.bytes))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_gate_rejects_each_overage() {
        for budget in [&STANDALONE, &HYDRATE] {
            let (core, startup, all) = (budget.core, budget.startup, budget.all_wasm);
            assert!(enforce(budget, core, startup, all).is_ok());
            for (core, startup, all, area) in [
                (core + 1, startup, all, "core WASM"),
                (core, startup + 1, all, "startup JS + core"),
                (core, startup, all + 1, "all WASM"),
            ] {
                let error = enforce(budget, core, startup, all).unwrap_err();
                assert!(error.contains(area) && error.contains(budget.name));
            }
        }
    }

    #[test]
    fn the_pages_packager_admits_every_split_domain() {
        let packager = include_str!("../../infra/cloudflare/production/artifacts.py");
        let listed: BTreeSet<_> = packager
            .lines()
            .find_map(|line| line.strip_prefix("SPLIT_DOMAINS = ("))
            .and_then(|list| list.strip_suffix(')'))
            .expect("one-line SPLIT_DOMAINS tuple")
            .split(',')
            .map(|name| name.trim().trim_matches('\''))
            .collect();
        assert_eq!(listed, DOMAINS.iter().copied().collect());
    }

    #[test]
    fn hydrate_gate_measures_the_whole_startup_and_rejects_an_overage() {
        let root = crate::root();
        let stage = tempfile::tempdir().unwrap();
        let snippet = stage.path().join("snippets/vink-web-0");
        fs::create_dir_all(&snippet).unwrap();
        // A chain of digests does not compress, so each file counts close to its raw size.
        let noise = |mut seed: String, bytes: usize| {
            let mut out = Vec::new();
            while out.len() < bytes {
                seed = crate::checks::sha256_hex(seed.as_bytes());
                out.extend(
                    (0..64)
                        .step_by(2)
                        .map(|i| u8::from_str_radix(&seed[i..i + 2], 16).unwrap()),
                );
            }
            out
        };
        let write = |path: PathBuf, bytes| {
            fs::write(&path, noise(path.display().to_string(), bytes)).unwrap();
        };
        let max = HYDRATE_STARTUP_MAX as usize;
        write(stage.path().join(CORE), max - 200_000);
        write(stage.path().join(ENTRY), 100_000);
        verify_hydrate(&root, stage.path()).unwrap();
        write(snippet.join("bridge.js"), 150_000);
        let error = verify_hydrate(&root, stage.path()).unwrap_err();
        assert!(error.contains("hydrate Brotli budget"), "{error}");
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
        assert!(graph(&manifest, &STANDALONE).is_ok());
        let hydrate = Manifest {
            schema: 1,
            routes: manifest.routes.clone(),
            files: manifest.files.clone(),
        };
        assert!(graph(&hydrate, &HYDRATE).is_err());
        let hydrate = HYDRATE.in_core.iter().fold(hydrate, |mut manifest, name| {
            manifest.routes.remove(*name);
            manifest.files.remove(&format!("split_{name}.wasm"));
            manifest
        });
        assert!(graph(&hydrate, &HYDRATE).is_ok());

        let desk = manifest.routes.get_mut("desk").unwrap();
        desk.push("split_editor".into());
        assert!(
            graph(&manifest, &STANDALONE)
                .unwrap_err()
                .contains("edges for desk")
        );
        manifest.routes.remove("desk");
        assert!(
            graph(&manifest, &STANDALONE)
                .unwrap_err()
                .contains("domain inventory")
        );
    }
}
