//! Owner-local check of top-level module levels in Product Web (#1493).
//!
//! `contract` owns wire DTOs and codecs without depending on `account` forms.
//! `tag_state` owns draft-tag state and `TagFailure` without depending on `desk_state`.
//! `desk_state` composes `tag_state` in `DraftSession` and maps `TagFailure` into `Failure`.
//!
//! The check reads module paths from every hand-written source file under `src/`, including
//! `browser`-gated code that unit tests (`--features ssr`) do not otherwise compile.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Exact top-level modules each guarded owner may name. Update this table only with an explicit
/// design decision.
const GUARDED: &[(&str, &[&str])] = &[
    // `api` (wire traits/codec) and `freshness` (public-read rejection helper) stay outside #1493
    // and are tracked beside PR 08 (#1494); `account` must never return here.
    ("contract", &["api", "freshness"]),
    ("tag_state", &["contract"]),
    ("desk_state", &["tag_state"]),
];

type Graph = BTreeMap<String, BTreeSet<String>>;

fn top_level_modules(root: &Path) -> BTreeSet<String> {
    let mut modules = BTreeSet::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                modules.insert(name.to_owned());
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            let stem = path.file_stem().unwrap().to_str().unwrap();
            if stem != "lib" && stem != "levels" {
                modules.insert(stem.to_owned());
            }
        }
    }
    modules
}

#[cfg(test)]
fn is_test_only_file(rel: &str) -> bool {
    let file_name = rel.rsplit('/').next().unwrap_or(rel);
    rel == "levels.rs"
        || rel == "pages/levels.rs"
        || file_name == "tests.rs"
        || file_name.ends_with("_tests.rs")
}

/// Removes `#[cfg(test)] mod ...;` declarations and `#[cfg(test)] mod ... { ... }` blocks while
/// preserving production items that follow them in the same file (for example `contract/proto/mod.rs`
/// and `api.rs`).
#[cfg(test)]
fn strip_cfg_test_mods(text: &str) -> String {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0;

    fn skip_non_code(bytes: &[u8], mut i: usize) -> Option<usize> {
        let len = bytes.len();
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            return Some(i);
        }
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1usize;
            while i + 1 < len && depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            return Some(i);
        }
        // Raw strings `r"..."`, `r#"..."#`, `br#"..."#`, `cr#"..."#`.
        let raw_start = if bytes[i] == b'r' {
            Some(i + 1)
        } else if i + 1 < len && matches!(bytes[i], b'b' | b'c') && bytes[i + 1] == b'r' {
            Some(i + 2)
        } else {
            None
        };
        if let Some(mut j) = raw_start {
            let prev_is_ident =
                i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            if !prev_is_ident {
                let mut hashes = 0usize;
                while j < len && bytes[j] == b'#' {
                    hashes += 1;
                    j += 1;
                }
                if j < len && bytes[j] == b'"' {
                    j += 1;
                    while j < len {
                        if bytes[j] == b'"' {
                            let mut k = j + 1;
                            let mut seen = 0;
                            while k < len && seen < hashes && bytes[k] == b'#' {
                                seen += 1;
                                k += 1;
                            }
                            if seen == hashes {
                                return Some(k);
                            }
                        }
                        j += 1;
                    }
                    return Some(len);
                }
            }
        }
        // Normal strings `"..."` (including `b"..."` / `c"..."` after their prefix).
        if bytes[i] == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                } else if bytes[i] == b'"' {
                    return Some(i + 1);
                } else {
                    i += 1;
                }
            }
            return Some(len);
        }
        // Char literals (`'{'`, `'}'`, `'\\'`, `'\''`) without confusing lifetimes (`'a`).
        if bytes[i] == b'\'' {
            if i + 2 < len && bytes[i + 1] != b'\\' && bytes[i + 2] == b'\'' {
                return Some(i + 3);
            }
            if i + 3 < len && bytes[i + 1] == b'\\' && bytes[i + 3] == b'\'' {
                return Some(i + 4);
            }
        }
        None
    }

    fn skip_ws_and_comments(bytes: &[u8], mut i: usize) -> usize {
        while i < bytes.len() {
            if bytes[i].is_ascii_whitespace() {
                i += 1;
            } else if i + 1 < bytes.len() && bytes[i] == b'/' && matches!(bytes[i + 1], b'/' | b'*')
            {
                i = skip_non_code(bytes, i).unwrap_or(i + 1);
            } else {
                break;
            }
        }
        i
    }

    fn skip_outer_attr(bytes: &[u8], mut i: usize) -> Option<usize> {
        if i + 1 >= bytes.len() || bytes[i] != b'#' || bytes[i + 1] != b'[' {
            return None;
        }
        i += 2;
        let mut depth = 1usize;
        while i < bytes.len() && depth > 0 {
            if let Some(next) = skip_non_code(bytes, i) {
                i = next;
                continue;
            }
            match bytes[i] {
                b'[' => depth += 1,
                b']' => depth -= 1,
                _ => {}
            }
            i += 1;
        }
        Some(i)
    }

    while i < len {
        if let Some(next) = skip_non_code(bytes, i) {
            out.push_str(&text[i..next]);
            i = next;
            continue;
        }
        if bytes[i..].starts_with(b"#[cfg(test)]") {
            let mut j = i + b"#[cfg(test)]".len();
            loop {
                j = skip_ws_and_comments(bytes, j);
                if let Some(after_attr) = skip_outer_attr(bytes, j) {
                    j = after_attr;
                } else {
                    break;
                }
            }
            let is_mod = bytes[j..].starts_with(b"mod")
                && bytes.get(j + 3).is_some_and(|b| b.is_ascii_whitespace());
            if is_mod {
                j += 3;
                while j < len {
                    if let Some(next) = skip_non_code(bytes, j) {
                        j = next;
                        continue;
                    }
                    match bytes[j] {
                        b';' => {
                            j += 1;
                            break;
                        }
                        b'{' => {
                            let mut depth = 1usize;
                            j += 1;
                            while j < len && depth > 0 {
                                if let Some(next) = skip_non_code(bytes, j) {
                                    j = next;
                                    continue;
                                }
                                match bytes[j] {
                                    b'{' => depth += 1,
                                    b'}' => depth -= 1,
                                    _ => {}
                                }
                                j += 1;
                            }
                            break;
                        }
                        _ => j += 1,
                    }
                }
                out.push('\n');
                i = j;
                continue;
            }
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// `(path below src, production source without #[cfg(test)] mod items)`.
fn sources() -> Vec<(String, String)> {
    fn visit(root: &Path, dir: &Path, found: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if path.file_name().is_some_and(|name| name != "generated") {
                    visit(root, &path, found);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                let rel = path.strip_prefix(root).unwrap().to_str().unwrap();
                if rel == "lib.rs" || is_test_only_file(rel) {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                found.push((rel.to_owned(), strip_cfg_test_mods(&text)));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    visit(&root, &root, &mut found);
    assert!(found.len() > 80, "the walk reads the real module tree");
    found
}

fn module_of(rel: &str) -> String {
    rel.split('/')
        .next()
        .unwrap()
        .trim_end_matches(".rs")
        .to_owned()
}

/// Every `a::b::c` path of `code`, with nested `use` braces expanded. The module is test-only
/// already; the attribute says so to the navigation scan of `xtask`, which reads files one by one.
#[cfg(test)]
fn paths(code: &str) -> Vec<Vec<String>> {
    let code: String = code
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    let mut tokens = Vec::new();
    let mut rest = code.as_str();
    while let Some(first) = rest.chars().next() {
        let word = rest
            .find(|c: char| !c.is_alphanumeric() && c != '_')
            .unwrap_or(rest.len());
        let length = match first {
            _ if word > 0 => word,
            ':' if rest.starts_with("::") => 2,
            _ => first.len_utf8(),
        };
        if !first.is_whitespace() {
            tokens.push(&rest[..length]);
        }
        rest = &rest[length..];
    }
    let is_word = |token: &str| token.starts_with(|c: char| c.is_alphabetic() || c == '_');
    let mut found = Vec::new();
    let mut open: Vec<Option<Vec<String>>> = Vec::new();
    let mut path: Vec<String> = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let joined = at > 0 && tokens[at - 1] == "::";
        if is_word(token) || *token == "*" && joined {
            if !joined {
                path = open.last().cloned().flatten().unwrap_or_default();
            }
            path.push((*token).to_owned());
            if tokens.get(at + 1) != Some(&"::") {
                found.push(path.clone());
            }
        } else if *token == "{" {
            open.push(joined.then(|| path.clone()));
        } else if *token == "}" {
            open.pop();
        }
    }
    found
}

/// Top-level sibling modules named by `rel` through `crate::` or `super::` paths.
#[cfg(test)]
fn edges(rel: &str, code: &str, known: &BTreeSet<String>) -> BTreeSet<String> {
    let stripped = rel.trim_end_matches(".rs").trim_end_matches("/mod");
    let here: Vec<&str> = std::iter::once("crate")
        .chain(stripped.split('/'))
        .collect();
    let own = module_of(rel);
    paths(code)
        .iter()
        .filter_map(|path| {
            let supers = path.iter().take_while(|part| *part == "super").count();
            // `pub(super)` names no sibling module.
            if supers == path.len() {
                return None;
            }
            let named = path[supers..].iter().map(String::as_str);
            let absolute: Vec<&str> = match path[0].as_str() {
                "crate" => named.collect(),
                "super" => here[..here.len().checked_sub(supers)?]
                    .iter()
                    .copied()
                    .chain(named)
                    .collect(),
                _ => return None,
            };
            match absolute.as_slice() {
                ["crate", target, ..] if *target != own && known.contains(*target) => {
                    Some((*target).to_owned())
                }
                _ => None,
            }
        })
        .collect()
}

fn graph() -> Graph {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let known = top_level_modules(&root);
    let mut graph: Graph = known
        .iter()
        .map(|name| (name.clone(), BTreeSet::new()))
        .collect();
    for (rel, code) in sources() {
        let own = module_of(&rel);
        graph
            .entry(own)
            .or_default()
            .extend(edges(&rel, &code, &known));
    }
    graph
}

fn reaches(graph: &Graph, start: &str, target: &str) -> bool {
    let mut seen = BTreeSet::new();
    let mut stack: Vec<&str> = graph
        .get(start)
        .into_iter()
        .flat_map(|next| next.iter().map(String::as_str))
        .collect();
    while let Some(node) = stack.pop() {
        if node == target {
            return true;
        }
        if seen.insert(node)
            && let Some(next) = graph.get(node)
        {
            stack.extend(next.iter().map(String::as_str));
        }
    }
    false
}

#[test]
fn contract_and_state_modules_stay_below_their_callers() {
    let graph = graph();
    for (module, allowed) in GUARDED {
        let expected: BTreeSet<String> = allowed.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(graph[*module], expected, "{module}");
    }
    // Downward edges stay real; reverse edges are gone even transitively.
    assert!(graph["account"].contains("contract"));
    assert!(!reaches(&graph, "contract", "account"));
    assert!(graph["desk_state"].contains("tag_state"));
    assert!(!reaches(&graph, "tag_state", "desk_state"));
}

/// Re-introducing either pre-#1493 edge immediately closes its cycle.
#[test]
fn a_returning_edge_closes_a_cycle() {
    for (from, to) in [("contract", "account"), ("tag_state", "desk_state")] {
        let mut graph = graph();
        assert!(!reaches(&graph, from, to), "base graph has {from} -> {to}");
        assert!(reaches(&graph, to, from), "base graph lacks {to} -> {from}");
        graph.get_mut(from).unwrap().insert(to.to_owned());
        assert!(
            reaches(&graph, from, to) && reaches(&graph, to, from),
            "{from} <-> {to}"
        );
    }
}

/// Exact pre-#1493 import forms are caught, while look-alikes stay silent.
#[test]
fn the_check_sees_the_edges_it_forbids() {
    let known: BTreeSet<String> = ["account", "contract", "desk_state", "tag_state"]
        .map(str::to_owned)
        .into();
    let found =
        |rel: &str, code: &str| -> Vec<String> { edges(rel, code, &known).into_iter().collect() };
    for (rel, code, target) in [
        (
            "contract.rs",
            "pub state: crate::account::DeletionStage,",
            "account",
        ),
        (
            "contract/proto/auth.rs",
            "use crate::account::DeletionStage;",
            "account",
        ),
        (
            "contract/proto/auth.rs",
            "use super::super::super::account::DeletionStage;",
            "account",
        ),
        (
            "tag_state.rs",
            "use crate::desk_state::Failure;",
            "desk_state",
        ),
        (
            "tag_state.rs",
            "use crate::{contract::TagRefusal, desk_state::Failure};",
            "desk_state",
        ),
        (
            "tag_state.rs",
            "use super::desk_state::Failure;",
            "desk_state",
        ),
    ] {
        assert!(
            found(rel, code).contains(&target.to_owned()),
            "{rel}: {code}"
        );
    }
    for (rel, code) in [
        ("contract.rs", "// use crate::account::DeletionStage;"),
        ("contract.rs", "pub(crate) enum DeletionStage { Accepted }"),
        (
            "contract/proto/auth.rs",
            "use super::super::DeletionReceipt;",
        ),
        ("tag_state.rs", "pub(super) struct Local;"),
        ("tag_state.rs", "let _ = other_crate::desk_state::Failure;"),
    ] {
        assert_eq!(found(rel, code), Vec::<String>::new(), "{rel}: {code}");
    }

    // Production code following `#[cfg(test)] mod ...;` or `#[cfg(test)] mod ... { ... }`
    // (even when tests contain unbalanced braces in raw strings) is still scanned.
    let mixed = r##"
#[cfg(test)]
mod community_tests;
#[cfg(test)]
mod inline_tests {
    use crate::desk_state::Failure;
    const RAW: &str = r#"{"#;
    const CH: char = '{';
}
pub fn prod_after_tests(_: crate::account::DeletionStage) {}
"##;
    assert_eq!(
        found("contract/proto/mod.rs", &strip_cfg_test_mods(mixed)),
        vec!["account".to_owned()]
    );
}
