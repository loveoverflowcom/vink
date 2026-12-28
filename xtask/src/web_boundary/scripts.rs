//! Product browser script admission. Roots come from Cargo's resolved Web normal graph.
use quote::ToTokens;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

const MODULES: &[&str] = &[
    "apps/vink-web/appearance.js",
    "apps/vink-web/editor/bridge.js",
    "apps/vink-web/editor/src/editor.ts",
    "apps/vink-web/editor/src/images.ts",
    "apps/vink-web/editor/src/images/container.ts",
    "apps/vink-web/editor/src/images/prepare.ts",
    "apps/vink-web/editor/src/images/slots.ts",
    "apps/vink-web/editor/src/images/worker.ts",
    "apps/vink-web/editor/src/markdown.ts",
    "apps/vink-web/editor/src/outline.ts",
    "apps/vink-web/editor/src/search.ts",
    "apps/vink-web/editor/src/structure.ts",
    "apps/vink-web/public-cache/indexeddb.js",
    "apps/vink-web/service-worker/vink-service-worker.js",
];

pub(super) fn roots(root: &Path, tree: &str, paths: &mut BTreeSet<PathBuf>) {
    for line in tree.lines() {
        if let Some((_, tail)) = line.split_once(" (")
            && let Some((dir, _)) = tail.split_once(')')
            && let Ok(path) = Path::new(dir).strip_prefix(root)
        {
            paths.insert(path.to_owned());
        }
    }
}

fn tooling(path: &Path) -> bool {
    path.iter()
        .any(|p| matches!(p.to_str(), Some("e2e" | "examples" | "tests" | "fixtures")))
        || matches!(
            path.to_str(),
            Some(
                "apps/vink-web/dev-server.mjs"
                    | "apps/vink-web/editor/scripts/build.mjs"
                    | "apps/vink-web/editor/scripts/test-images.mjs"
                    | "apps/vink-web/editor/scripts/test-markdown.mjs"
                    | "apps/vink-web/assets/empty/verify.mjs"
                    | "apps/vink-web/assets/empty/verify.test.mjs"
            )
        )
}

pub(super) fn check(root: &Path, owners: &BTreeSet<PathBuf>) -> Result<(), String> {
    if owners.is_empty() {
        return Err("cannot enumerate Product runtime sources".into());
    }
    let mut modules = BTreeSet::new();
    for owner in owners {
        walk(root, owner, &mut modules)?;
    }
    if modules != MODULES.iter().map(|s| s.to_string()).collect() {
        return Err("missing admitted Product script".into());
    }
    Ok(())
}

// Build contexts can omit .git. Inspect the files Cargo/packaging actually sees,
// including new sources in the working tree; never descend into a dependency cache.
fn walk(root: &Path, dir: &Path, modules: &mut BTreeSet<String>) -> Result<(), String> {
    for entry in std::fs::read_dir(root.join(dir)).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let file = entry.file_name();
        let path = dir.join(&file);
        if tooling(&path) || matches!(file.to_str(), Some("node_modules" | "target" | ".git")) {
            continue;
        }
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            walk(root, &path, modules)?;
            continue;
        }
        let name = path.to_str().ok_or("non-UTF8 Product source name")?;
        let ext = path.extension().and_then(|s| s.to_str());
        if !matches!(
            ext,
            Some("js" | "mjs" | "cjs" | "jsx" | "tsx" | "ts" | "html" | "rs")
        ) {
            continue;
        }
        if !kind.is_file() {
            return Err(format!("unexpected Product source type {name}"));
        }
        if matches!(ext, Some("rs" | "html")) {
            let source =
                std::fs::read_to_string(entry.path()).map_err(|e| format!("{name}: {e}"))?;
            inline(name, &source)?;
        } else {
            admit_module(name)?;
            modules.insert(name.to_owned());
        }
    }
    Ok(())
}

fn admit_module(name: &str) -> Result<(), String> {
    if MODULES.contains(&name) {
        Ok(())
    } else {
        Err(format!("unreviewed Product script {name}"))
    }
}

fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn inline(path: &str, source: &str) -> Result<(), String> {
    let raw = compact(source);
    if !raw.to_ascii_lowercase().contains("<script") && !raw.contains("inline_js") {
        return Ok(());
    }
    let code = if path.ends_with(".rs") {
        let file = syn::parse_file(source).map_err(|e| format!("{path}: {e}"))?;
        // Tokenization removes comments. Unit-test modules can contain escaped script markup
        // as input text; they never enter the browser package.
        let mut tokens = String::new();
        for item in file.items {
            if let syn::Item::Mod(module) = &item
                && module
                    .attrs
                    .iter()
                    .any(|a| compact(&a.meta.to_token_stream().to_string()) == "cfg(test)")
            {
                continue;
            }
            tokens.push_str(&item.to_token_stream().to_string());
        }
        compact(&tokens)
    } else {
        raw
    };
    let (tags, bindings) = match path {
        "apps/vink-web/src/lib.rs" => (vec!["<scriptinner_html=appearance::BOOTSTRAP>"], 0),
        "apps/vink-web/src/shell.rs" => (
            vec!["<scriptinner_html=rail_bootstrap(context.get_untracked())>"],
            0,
        ),
        "apps/vink-web/src/pages/metadata.rs" => {
            (vec!["<Scripttype_=\"application/ld+json\"/>"], 0)
        }
        "apps/vink-web/index.html" => (
            vec!["<script>{{APPEARANCE}}</script>", "<scripttype=\"module\">"],
            0,
        ),
        "packages/ui-system/patterns/leptos/src/timestamp.rs" => (vec![], 1),
        _ => (vec![], 0),
    };
    if code.to_ascii_lowercase().matches("<script").count() != tags.len()
        || code.matches("inline_js=").count() != bindings
        || tags.iter().any(|s| code.matches(s).count() != 1)
    {
        return Err(format!("unreviewed inline Product script in {path}"));
    }
    Ok(())
}

pub(super) fn shipped(name: &str) -> bool {
    let Some((_, suffix)) = name.split_once("snippets/") else {
        return true;
    };
    let Some((owner, file)) = suffix.split_once('/') else {
        return true;
    };
    !file.ends_with(".js")
        || (owner.starts_with("vink-web-")
            && matches!(file, "editor/bridge.js" | "public-cache/indexeddb.js"))
        || (owner.starts_with("vink-patterns-") && file == "inline0.js")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unlisted_runtime_and_inline_snippets_are_rejected() {
        assert!(admit_module("apps/vink-web/profile/extra.js").is_err());
        assert!(admit_module("apps/vink-web/public-cache/indexeddb.js").is_ok());
        assert!(!tooling(Path::new(
            "packages/ui-system/patterns/leptos/policy.ts"
        )));
        assert!(
            inline(
                "packages/other/src/lib.rs",
                r#"#[wasm_bindgen(inline_js = "foo()")] extern "C" {}"#
            )
            .is_err()
        );
        assert!(
            inline(
                "apps/vink-web/src/other.rs",
                "fn view(){view!{<script inner_html=OTHER></script>};}"
            )
            .is_err()
        );
        assert!(inline("apps/vink-web/new.html", "<SCRIPT>42</SCRIPT>").is_err());
        assert!(
            inline(
                "apps/vink-web/src/other.rs",
                r#"#[cfg(test)] mod tests{const INPUT:&str="<script>";}"#
            )
            .is_ok()
        );
        assert!(!shipped("snippets/vink-web-0/profile/navigation.js"));
        assert!(shipped("snippets/vink-web-0/editor/bridge.js"));
    }
}
