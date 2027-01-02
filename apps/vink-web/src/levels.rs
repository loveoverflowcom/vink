//! Owner-local check of top-level, public-read and discovery module levels in Product Web (#1493, #1494, #1495).
//!
//! - `contract` owns wire DTOs and `wire` codecs with zero edges into other Product Web modules.
//! - `public_list` and `search` are pure leaf modules with zero edges into other Product Web modules.
//! - `discovery` (including `discovery/branch`) owns URL/query identity, `FollowingAccess`, and
//!   Taxonomy V2 branch selection without Leptos, DOM, HTTP, `api`, `public_reads`, `ui` or `pages`.
//! - `freshness` owns policy, state machine and `LoadError` above `read_cache`/`read_lifecycle`.
//! - `public_snapshot` owns `PublicKey`, `Snapshot` and RAM budget accounting without Leptos/I/O.
//! - `public_transport` owns conditional HTTP fetching and wire refusal classification below
//!   `public_reads` and `api`.
//! - `public_persistence` sits below `public_reads` and depends only on `public_snapshot`,
//!   `contract` and `discovery`.
//! - `server` (SSR) sits below `api` and `public_reads` with no reverse edge to either.
//! - `public_reads` owns Khám phá/Reader resources and browser tab coordination without touching
//!   `api`, `ui` or `pages`; `api` never reaches `public_reads`, `public_persistence` or `public_snapshot`.
//! - `tag_state` owns draft-tag state and `TagFailure` without depending on `desk_state`;
//!   `desk_state` composes `tag_state` in `DraftSession` and maps `TagFailure` into `Failure`.
//!
//! The check follows production module declarations from `lib.rs`, including
//! `browser`-gated code that unit tests (`--features ssr`) do not otherwise compile.

use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Exact top-level modules each guarded owner may name. Update this table only with an explicit
/// design decision.
const GUARDED: &[(&str, &[&str])] = &[
    // Level 0: pure wire contracts, anchor/search leaves, snapshot retention cache, and read lifecycle primitives.
    ("contract", &[]),
    ("public_list", &[]),
    ("read_cache", &[]),
    ("read_lifecycle", &[]),
    ("search", &[]),
    // Level 1: pure freshness policy/state machine, canonical routes, and session standing.
    ("freshness", &["read_cache", "read_lifecycle"]),
    ("routes", &["author_works"]),
    ("session", &["contract"]),
    // Level 2: pure Khám phá query/mode/branch identity (zero UI, DOM, HTTP, api or public_reads).
    (
        "discovery",
        &["contract", "public_list", "routes", "session"],
    ),
    // Level 3: pure public-read model, HTTP transport, tab wake events, and SSR port.
    ("public_snapshot", &["contract", "discovery", "read_cache"]),
    ("public_transport", &["contract", "freshness"]),
    ("read_events", &["freshness", "read_lifecycle"]),
    ("server", &["contract", "discovery", "freshness"]),
    // Level 4: optional durable persistence (only depends on model + contract + discovery).
    (
        "public_persistence",
        &["contract", "discovery", "public_snapshot"],
    ),
    // Level 5: public-read resources and browser tab owner (never names `api`, `ui` or `pages`).
    (
        "public_reads",
        &[
            "contract",
            "discovery",
            "freshness",
            "public_persistence",
            "public_snapshot",
            "public_transport",
            "read_cache",
            "read_events",
            "server",
        ],
    ),
    // Pure Nét presentation rules, independent of Work projections.
    ("sketches", &["contract"]),
    // Editor state levels (#1493).
    ("tag_state", &["contract"]),
    ("desk_state", &["tag_state"]),
];

type Graph = BTreeMap<String, BTreeSet<String>>;

/// Follow module declarations from lib.rs, including all feature variants. Token trees
/// preserve inline module depth and macro input, but omit comments and keep literals opaque.
/// This is a source check, not macro expansion or general Rust name resolution.
fn graph() -> Graph {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut graph = Graph::new();
    scan(read(&root.join("lib.rs")), &root, "", 0, &mut graph);
    graph
}

fn read(path: &Path) -> TokenStream {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .parse()
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub(crate) fn punct(token: &TokenTree, ch: char) -> bool {
    matches!(token, TokenTree::Punct(p) if p.as_char() == ch)
}

fn test_only(attr: &Group) -> bool {
    let tokens = attr.stream().into_iter().collect::<Vec<_>>();
    match tokens.as_slice() {
        [TokenTree::Ident(id)] => id == "test",
        [TokenTree::Ident(id), TokenTree::Group(args)] if id == "cfg" => {
            let args = args.stream().into_iter().collect::<Vec<_>>();
            match args.as_slice() {
                [TokenTree::Ident(id)] => id == "test",
                [TokenTree::Ident(id), TokenTree::Group(all)] if id == "all" => all
                    .stream()
                    .into_iter()
                    .any(|t| matches!(t, TokenTree::Ident(id) if id == "test")),
                _ => false,
            }
        }
        _ => false,
    }
}

/// Skip just the attributed item. Any following production item, including
/// an inline module, still belongs to both the crate and page checks.
pub(crate) fn after_test_item(tokens: &[TokenTree]) -> Option<&[TokenTree]> {
    let [hash, TokenTree::Group(attr), after @ ..] = tokens else {
        return None;
    };
    if !punct(hash, '#') || attr.delimiter() != Delimiter::Bracket || !test_only(attr) {
        return None;
    }
    let end = after
        .iter()
        .position(|t| {
            punct(t, ';') || matches!(t, TokenTree::Group(g) if g.delimiter() == Delimiter::Brace)
        })
        .expect("test item must end in a body or semicolon");
    Some(&after[end + 1..])
}

fn scan(stream: TokenStream, dir: &Path, owner: &str, depth: usize, graph: &mut Graph) {
    let tokens: Vec<_> = stream.into_iter().collect();
    let mut rest = tokens.as_slice();
    while let Some((token, tail)) = rest.split_first() {
        if let Some(after) = after_test_item(rest) {
            rest = after;
            continue;
        }
        // Do not silently bypass the walk via an alternate module file or a root alias.
        if punct(token, '#')
            && let Some(TokenTree::Group(attr)) = tail.first()
        {
            assert!(
                !matches!(attr.stream().into_iter().next(), Some(TokenTree::Ident(id)) if id == "path"),
                "review module path override in {owner}"
            );
        }
        if matches!(token, TokenTree::Ident(id) if id == "crate")
            && matches!(tail.first(), Some(TokenTree::Ident(id)) if id == "self")
        {
            panic!("review extern crate self alias in {owner}");
        }
        if matches!(token, TokenTree::Ident(id) if id == "include")
            && let [bang, TokenTree::Group(args), ..] = tail
            && punct(bang, '!')
        {
            assert!(
                owner == "contract" && args.stream().to_string().starts_with("\"generated/"),
                "review included Rust source in {owner}"
            );
        }
        if matches!(token, TokenTree::Ident(id) if id == "mod")
            && let [TokenTree::Ident(name), body, after @ ..] = tail
        {
            let name = name.to_string();
            let name = name.trim_start_matches("r#");
            let child = dir.join(name);
            let source = match body {
                TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => g.stream(),
                t if punct(t, ';') => {
                    let file = child.with_extension("rs");
                    if file.is_file() {
                        read(&file)
                    } else {
                        read(&child.join("mod.rs"))
                    }
                }
                _ => panic!("unexpected module declaration: {name}"),
            };
            let top = if depth == 0 { name } else { owner };
            graph.entry(top.to_owned()).or_default();
            scan(source, &child, top, depth + 1, graph);
            rest = after;
            continue;
        }
        // Scan actual identifiers in every production item (including nested modules
        // and items following test-only helpers). Comments and literals stay opaque.
        if let TokenTree::Ident(id) = token {
            let name = id.to_string();
            let name = name.trim_start_matches("r#");
            let forbidden_pure_crate = matches!(
                name,
                "leptos"
                    | "leptos_router"
                    | "leptos_meta"
                    | "leptos_axum"
                    | "web_sys"
                    | "js_sys"
                    | "gloo_net"
                    | "wasm_bindgen"
                    | "wasm_bindgen_futures"
            );
            let strict_no_browser = matches!(
                owner,
                "public_list"
                    | "search"
                    | "public_snapshot"
                    | "freshness"
                    | "read_cache"
                    | "read_lifecycle"
                    | "public_reads::coordinator"
                    | "public_reads::driver"
            );
            if (strict_no_browser && (name == "browser" || forbidden_pure_crate))
                || (owner == "discovery" && forbidden_pure_crate)
            {
                graph.get_mut(owner).unwrap().insert(name.to_owned());
            }
        }
        if let TokenTree::Group(group) = token {
            scan(group.stream(), dir, owner, depth, graph);
        } else if depth > 0
            && matches!(token, TokenTree::Ident(id) if id == "crate" || id == "super")
        {
            // Consume each prefix once: a second 'super' belongs to this same path.
            rest = path(rest, depth, owner, graph.get_mut(owner).unwrap());
            continue;
        }
        rest = tail;
    }
}

/// Resolve the first name below the crate root, and one more level inside
/// public_reads when scanning its children separately. Keep unknown names:
/// a new root re-export, alias or wildcard must not hide a reverse edge.
fn path<'a>(
    mut rest: &'a [TokenTree],
    mut depth: usize,
    owner: &str,
    edges: &mut BTreeSet<String>,
) -> &'a [TokenTree] {
    while let Some((token, tail)) = rest.split_first() {
        if let TokenTree::Group(group) = token {
            if group.delimiter() == Delimiter::Brace {
                let nested: Vec<_> = group.stream().into_iter().collect();
                for branch in nested.split(|t| punct(t, ',')) {
                    path(branch, depth, owner, edges);
                }
                return tail;
            }
            break;
        }
        let child = owner.starts_with("public_reads::");
        let TokenTree::Ident(id) = token else {
            if child && depth == 1 && punct(token, '*') {
                edges.insert("public_reads::*".into());
            }
            if depth == 0 && punct(token, '*') {
                edges.insert("*".into());
            }
            break;
        };
        if child && depth == 1 && id != "super" && id != "crate" {
            let target = format!("public_reads::{}", id.to_string().trim_start_matches("r#"));
            if target != owner {
                edges.insert(target);
            }
            return tail;
        }
        if depth == 0 {
            let name = id.to_string();
            let name = name.trim_start_matches("r#");
            if child
                && name == "public_reads"
                && let [a, b, next @ ..] = tail
                && punct(a, ':')
                && punct(b, ':')
            {
                depth = 1;
                rest = next;
                continue;
            }
            if name != owner {
                edges.insert(name.to_owned());
            }
            return tail;
        }
        if id == "crate" {
            depth = 0;
        } else if id == "super" {
            depth -= 1;
        } else {
            break;
        }
        match tail {
            [a, b, next @ ..] if punct(a, ':') && punct(b, ':') => rest = next,
            _ => {
                if (depth == 0 || (child && depth == 1))
                    && matches!(tail.first(), Some(TokenTree::Ident(id)) if id == "as")
                {
                    edges.insert("root alias".into());
                }
                return tail;
            }
        }
    }
    rest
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
        assert!(!reaches(&graph, module, module), "cycle through {module}");
    }
    for (from, next) in &graph {
        if reaches(&graph, "tag_state", from) || reaches(&graph, "public_reads", from) {
            for target in next {
                assert!(
                    graph.contains_key(target),
                    "{from} -> {target}: name the owning module directly"
                );
            }
        }
    }
    // Downward edges stay real; reverse edges are gone even transitively.
    assert!(graph["account"].contains("contract"));
    assert!(!reaches(&graph, "contract", "account"));
    assert!(graph["desk_state"].contains("tag_state"));
    assert!(!reaches(&graph, "tag_state", "desk_state"));

    // Public-read levelization (#1494): no bidirectional knowledge between api, public_reads,
    // public_persistence, public_snapshot, public_transport, contract and server.
    assert!(graph["api"].contains("contract"));
    assert!(!reaches(&graph, "contract", "api"));
    assert!(graph["api"].contains("server"));
    assert!(!reaches(&graph, "server", "api"));
    assert!(graph["api"].contains("public_transport"));
    assert!(!reaches(&graph, "public_transport", "api"));
    assert!(!reaches(&graph, "api", "public_reads"));
    assert!(!reaches(&graph, "api", "public_persistence"));
    assert!(!reaches(&graph, "api", "public_snapshot"));
    assert!(!reaches(&graph, "public_reads", "api"));
    assert!(graph["public_reads"].contains("public_persistence"));
    assert!(!reaches(&graph, "public_persistence", "public_reads"));
    assert!(graph["public_persistence"].contains("public_snapshot"));
    assert!(!reaches(&graph, "public_snapshot", "public_persistence"));
    assert!(!reaches(&graph, "public_snapshot", "public_reads"));
    assert!(graph["public_reads"].contains("public_transport"));
    assert!(!reaches(&graph, "public_transport", "public_reads"));
    assert!(graph["public_reads"].contains("server"));
    assert!(!reaches(&graph, "server", "public_reads"));

    // Discovery boundaries (#1495): query/branch identity, search highlighting, transport and
    // public_reads stay strictly below UI and pages.
    assert!(graph["pages"].contains("discovery"));
    assert!(graph["ui"].contains("search"));
    assert!(!reaches(&graph, "discovery", "pages"));
    assert!(!reaches(&graph, "discovery", "ui"));
    assert!(!reaches(&graph, "discovery", "api"));
    assert!(!reaches(&graph, "discovery", "public_reads"));
    assert!(!reaches(&graph, "discovery", "public_transport"));
    assert!(!reaches(&graph, "public_reads", "pages"));
    assert!(!reaches(&graph, "public_reads", "ui"));
    assert!(!reaches(&graph, "public_transport", "pages"));
    assert!(!reaches(&graph, "public_transport", "ui"));
    assert!(!reaches(&graph, "search", "ui"));
    assert!(!reaches(&graph, "search", "pages"));
}

/// Submodules inside `public_reads/` keep strict internal layers: pure coordinator below driver,
/// driver below browser runtime, and zero `api` or `server` coupling in any of the three.
#[test]
fn public_reads_submodules_keep_strict_layers_and_ssr_isolation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/public_reads");
    let scan_file = |file: &str| -> BTreeSet<String> {
        let dir = file.trim_end_matches(".rs");
        let owner = format!("public_reads::{dir}");
        let mut g = Graph::from([(owner.clone(), BTreeSet::new())]);
        scan(read(&root.join(file)), &root.join(dir), &owner, 2, &mut g);
        g.remove(&owner).unwrap()
    };
    let expected = |names: &[&str]| -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    };

    assert_eq!(
        scan_file("coordinator.rs"),
        expected(&["freshness", "public_snapshot", "read_cache"]),
        "coordinator must stay pure (no Leptos, HTTP, storage, api or server)"
    );
    assert_eq!(
        scan_file("driver.rs"),
        expected(&[
            "freshness",
            "public_persistence",
            "public_reads::coordinator",
            "public_snapshot"
        ]),
        "driver must stay decoupled from transport implementation, api, server and read_events"
    );
    assert_eq!(
        scan_file("browser.rs"),
        expected(&[
            "contract",
            "freshness",
            "public_persistence",
            "public_reads::coordinator",
            "public_reads::driver",
            "public_snapshot",
            "public_transport",
            "read_events",
        ]),
        "browser runtime must never touch api or server"
    );
}

/// Re-introducing any pre-#1493 or pre-#1494 edge immediately closes its cycle.
#[test]
fn a_returning_edge_closes_a_cycle() {
    let base = graph();
    for (from, to, inject_in) in [
        ("contract", "account", "contract"),
        // Indirect injection through `contract` proves an unchanged immediate edge set on
        // `tag_state` still cannot hide a transitive cycle back to `desk_state`.
        ("tag_state", "desk_state", "contract"),
        ("contract", "api", "contract"),
        ("server", "api", "server"),
        ("public_persistence", "public_reads", "public_persistence"),
        // Indirect injection through `public_snapshot` closes `public_persistence <-> public_reads` too.
        ("public_snapshot", "public_reads", "public_snapshot"),
        ("public_transport", "public_reads", "public_transport"),
        // Returning edges around #1495 discovery query/search boundaries.
        ("discovery", "public_reads", "discovery"),
        ("discovery", "pages", "discovery"),
        ("public_list", "discovery", "public_list"),
        ("search", "ui", "search"),
    ] {
        let mut graph = base.clone();
        assert!(!reaches(&graph, from, to), "base graph has {from} -> {to}");
        assert!(reaches(&graph, to, from), "base graph lacks {to} -> {from}");
        let source = format!(
            "#[cfg(test)] mod tests; #[cfg(feature = \"browser\")] mod browser {{ pub(crate) use super::super::{to} as Up; }}"
        );
        scan(
            source.parse().unwrap(),
            Path::new(""),
            inject_in,
            1,
            &mut graph,
        );
        assert!(
            reaches(&graph, from, to) && reaches(&graph, to, from),
            "{from} <-> {to}"
        );
    }

    // Re-introducing both sides of the pre-#1494 `api <-> public_reads` cycle immediately closes it.
    let mut graph = base;
    assert!(!reaches(&graph, "api", "public_reads"));
    assert!(!reaches(&graph, "public_reads", "api"));
    scan(
        "async fn public() { let _ = crate::public_reads::load; }"
            .parse()
            .unwrap(),
        Path::new(""),
        "api",
        1,
        &mut graph,
    );
    scan(
        "async fn fetch() { let _ = crate::api::fetch_public_typed; }"
            .parse()
            .unwrap(),
        Path::new(""),
        "public_reads",
        1,
        &mut graph,
    );
    assert!(reaches(&graph, "api", "public_reads") && reaches(&graph, "public_reads", "api"));
}

/// Exact pre-#1493 import forms are caught, while look-alikes stay silent.
#[test]
fn the_check_sees_the_edges_it_forbids() {
    let found = |rel: &str, code: &str| -> Vec<String> {
        let owner = rel.split('/').next().unwrap().trim_end_matches(".rs");
        let depth = rel.trim_end_matches("/mod.rs").split('/').count();
        let mut graph = Graph::from([(owner.to_owned(), BTreeSet::new())]);
        scan(
            code.parse().unwrap(),
            Path::new(""),
            owner,
            depth,
            &mut graph,
        );
        graph.remove(owner).unwrap().into_iter().collect()
    };
    for (rel, code, target) in [
        (
            "contract.rs",
            r#"#[cfg(feature = "browser")] mod browser { use super::super::account::Session; }"#,
            "account",
        ),
        (
            "contract.rs",
            r#"fn f() { let _ = ("https://", crate::account::Session::current()); }"#,
            "account",
        ),
        (
            "contract.rs",
            "pub(crate) use crate:: /* owner */ r#account::Session as User;",
            "account",
        ),
        (
            "contract.rs",
            "macro_rules! f { () => { $crate::account::Session } }",
            "account",
        ),
        (
            "contract.rs",
            "pub use crate::AccountSession;",
            "AccountSession",
        ),
        (
            "tag_state.rs",
            "use super::{desk_state::{Failure as Reason}};",
            "desk_state",
        ),
        ("tag_state.rs", "use crate::*;", "*"),
        (
            "tag_state.rs",
            "use crate as root; use root::desk_state::Failure;",
            "root alias",
        ),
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
        (
            "public_persistence.rs",
            "use crate::public_reads::{PublicKey, Snapshot};",
            "public_reads",
        ),
        (
            "public_reads/browser.rs",
            "async fn f() { let _ = crate::api::fetch_public_typed; }",
            "api",
        ),
        (
            "api.rs",
            "#[cfg(feature = \"browser\")] async fn p() { crate::public_reads::load(k).await; }",
            "public_reads",
        ),
        ("server.rs", "use crate::api::LoadError;", "api"),
        (
            "contract/proto/auth.rs",
            "use crate::api::wire::WireDecode;",
            "api",
        ),
        (
            "discovery.rs",
            r#"#[cfg(test)] mod tests {} mod nested { use super::super::public_reads::works_resource; }"#,
            "public_reads",
        ),
        (
            "discovery/branch.rs",
            "use crate::api::tag_sheet_resource;",
            "api",
        ),
        (
            "discovery.rs",
            r#"#[cfg(test)] mod tests {} mod browser { use r#leptos::prelude::*; }"#,
            "leptos",
        ),
        (
            "public_reads/browser.rs",
            "use crate::pages::discovery::ExplorePage;",
            "pages",
        ),
        (
            "public_transport.rs",
            "use crate::ui::highlighted_text;",
            "ui",
        ),
    ] {
        assert!(
            found(rel, code).contains(&target.to_owned()),
            "{rel}: {code}"
        );
    }
    for (rel, code) in [
        (
            "contract.rs",
            r##"const DOC: &str = r#"crate::account::Session"#;"##,
        ),
        ("contract.rs", "/* crate::account::Session */"),
        (
            "contract.rs",
            "#[cfg(test)] pub(crate) mod aux { use crate::account::Session; }",
        ),
        ("contract.rs", "mod inner { use super::account::Local; }"),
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
        found("contract/proto/mod.rs", mixed),
        vec!["account".to_owned()]
    );
}

#[test]
fn public_read_layers_detect_sibling_imports_and_browser_dependencies_after_tests() {
    let edges = |source: &str| {
        let owner = "public_reads::coordinator";
        let mut g = Graph::from([(owner.to_owned(), BTreeSet::new())]);
        scan(source.parse().unwrap(), Path::new(""), owner, 2, &mut g);
        g.remove(owner).unwrap()
    };
    for code in [
        "use super::driver::TabHost;",
        "use crate::public_reads::driver as Up;",
        "mod nested { use super::super::{driver::TabHost}; }",
        "use crate::{public_reads::{driver::TabHost}};",
    ] {
        assert!(edges(code).contains("public_reads::driver"), "{code}");
    }
    assert!(edges("#[cfg(test)] mod tests {} fn f() { web_sys::window(); }").contains("web_sys"));
    assert!(edges("use super::browser::load;").contains("public_reads::browser"));
    assert!(edges("use crate::public_persistence::browser::read;").contains("browser"));
    assert!(edges("use super::*;").contains("public_reads::*"));
    assert!(
        edges(r#"#[cfg(test)] mod tests { use leptos::*; } const DOC: &str = "web_sys";"#)
            .is_empty()
    );
}
