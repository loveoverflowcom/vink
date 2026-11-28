//! Product browser script admission. Roots come from Cargo's resolved Web normal graph.
use quote::ToTokens;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::Command,
};

const MODULES: &[&str] = &[
    "apps/vink-web/appearance.js",
    "apps/vink-web/editor/bridge.js",
    "apps/vink-web/editor/src/editor.ts",
    "apps/vink-web/editor/src/markdown.ts",
    "apps/vink-web/editor/src/outline.ts",
    "apps/vink-web/public-cache/indexeddb.js",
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
                    | "apps/vink-web/editor/scripts/test-markdown.mjs"
                    | "apps/vink-web/assets/empty/verify.mjs"
                    | "apps/vink-web/assets/empty/verify.test.mjs"
            )
        )
}

pub(super) fn check(root: &Path, owners: &BTreeSet<PathBuf>) -> Result<(), String> {
    let listed = Command::new("git")
        .current_dir(root)
        .args([
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
            "--",
        ])
        .args(owners)
        .output()
        .map_err(|e| e.to_string())?;
    if !listed.status.success() || owners.is_empty() {
        return Err("cannot enumerate Product runtime sources".into());
    }
    let mut modules = BTreeSet::new();
    for name in std::str::from_utf8(&listed.stdout)
        .map_err(|e| e.to_string())?
        .split('\0')
        .filter(|s| !s.is_empty())
    {
        let path = Path::new(name);
        if tooling(path) || !root.join(path).exists() {
            continue;
        }
        match path.extension().and_then(|x| x.to_str()) {
            Some("js" | "ts" | "mjs" | "cjs" | "tsx" | "jsx") => {
                if !MODULES.contains(&name) {
                    return Err(format!("unreviewed Product script {name}"));
                }
                modules.insert(name);
            }
            Some("html" | "rs") => {
                let source =
                    std::fs::read_to_string(root.join(path)).map_err(|e| format!("{name}: {e}"))?;
                inline(name, &source)?;
            }
            _ => {}
        }
    }
    if modules != MODULES.iter().copied().collect() {
        return Err("missing admitted Product script".into());
    }
    Ok(())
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
        "apps/vink-web/index.html" => (
            vec!["<script>{{APPEARANCE}}</script>", "<scripttype=\"module\">"],
            0,
        ),
        "packages/vink-patterns/leptos/src/timestamp.rs" => (vec![], 1),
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
        assert!(!MODULES.contains(&"apps/vink-web/profile/extra.js"));
        assert!(!tooling(Path::new(
            "packages/vink-patterns/leptos/policy.ts"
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
