//! Generate a complete revision-local CSR module graph inside the atomic bindgen stage.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::Path, process::Command};
use wasm_encoder::{Module, RawSection};
use wasmparser::{Parser, Payload};

fn strip_names(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut module = Module::new();
    for payload in Parser::new(0).parse_all(bytes) {
        let payload = payload.map_err(|e| e.to_string())?;
        if matches!(&payload, Payload::CustomSection(section) if section.name() == "name") {
            continue;
        }
        if let Some((id, range)) = payload.as_section() {
            module.section(&RawSection {
                id,
                data: &bytes[range.start as usize..range.end as usize],
            });
        }
    }
    Ok(module.finish())
}

pub(crate) fn generate(wasm: &Path, stage: &Path, mut bindgen: Command) -> Result<(), String> {
    let raw = fs::read(wasm).map_err(|e| e.to_string())?;
    let scratch = tempfile::tempdir_in(stage).map_err(|e| e.to_string())?;
    let core = scratch.path().join("core.wasm");
    let mut opts = wasm_split_cli_support::Options::new(&raw);
    opts.output_dir = stage;
    opts.main_module = "./vink.js";
    opts.main_out_path = &core;
    opts.emit_dwarf = false;
    let graph =
        wasm_split_cli_support::transform(opts).map_err(|e| format!("WASM split: {e:#}"))?;
    crate::process::run(bindgen.arg(core), "wasm-bindgen split core")?;
    let loader_path = stage.join("__wasm_split.js");
    let mut loader = fs::read_to_string(&loader_path).map_err(|e| e.to_string())?;
    let mut files = BTreeMap::new();
    for chunk in graph.split_modules {
        let name = chunk
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("invalid chunk name")?;
        let bytes = strip_names(&fs::read(&chunk).map_err(|e| e.to_string())?)?;
        let digest = Sha256::digest(&bytes);
        let integrity = STANDARD.encode(digest);
        let url = format!(r#"new URL("./{name}", import.meta.url)"#);
        let original = format!("fetch({url})");
        if loader.matches(&original).count() != 1 {
            return Err(format!("unreviewed split loader template for {name}"));
        }
        loader = loader.replace(&original, &format!(r#"fetch({url}, {{credentials: "omit", integrity: "sha256-{integrity}", signal: AbortSignal.timeout(15000)}})"#));
        fs::write(&chunk, &bytes).map_err(|e| e.to_string())?;
        files.insert(name.to_string(), crate::checks::sha256_hex(&bytes));
    }
    fs::write(loader_path, loader).map_err(|e| e.to_string())?;
    let routes = graph.prefetch_map.into_iter().collect::<BTreeMap<_, _>>();
    for name in ["vink.js", "vink_bg.wasm", "__wasm_split.js"] {
        files.insert(
            name.into(),
            crate::checks::sha256_hex(&fs::read(stage.join(name)).map_err(|e| e.to_string())?),
        );
    }
    let manifest = json!({"schema": 1, "routes": routes, "files": files});
    fs::write(stage.join("vink-split.json"), manifest.to_string()).map_err(|e| e.to_string())
}
