//! Owner-local check of top-level module levels in Product Web (#1493).
//!
//! `contract` owns wire DTOs and codecs without depending on `account` forms.
//! `tag_state` owns draft-tag state and `TagFailure` without depending on `desk_state`.
//! `desk_state` composes `tag_state` in `DraftSession` and maps `TagFailure` into `Failure`.
//!
//! The check follows production module declarations from `lib.rs`, including
//! `browser`-gated code that unit tests (`--features ssr`) do not otherwise compile.

use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};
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

fn punct(token: &TokenTree, ch: char) -> bool {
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

fn scan(stream: TokenStream, dir: &Path, owner: &str, depth: usize, graph: &mut Graph) {
    let tokens: Vec<_> = stream.into_iter().collect();
    let mut rest = tokens.as_slice();
    while let Some((token, tail)) = rest.split_first() {
        if punct(token, '#')
            && let [TokenTree::Group(attr), after @ ..] = tail
            && attr.delimiter() == Delimiter::Bracket
            && test_only(attr)
        {
            // A test module may have extra attributes and visibility. Its body is one group.
            let end = after
                .iter()
                .position(|t| {
                    punct(t, ';')
                        || matches!(t, TokenTree::Group(g) if g.delimiter() == Delimiter::Brace)
                })
                .expect("test item must end in a body or semicolon");
            rest = &after[end + 1..];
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

/// Resolve only as far as the first name below the crate root. Keep unknown names:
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
        let TokenTree::Ident(id) = token else {
            if depth == 0 && punct(token, '*') {
                edges.insert("*".into());
            }
            break;
        };
        if depth == 0 {
            let name = id.to_string();
            let name = name.trim_start_matches("r#");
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
                if depth == 0 && matches!(tail.first(), Some(TokenTree::Ident(id)) if id == "as") {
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
    }
    for (from, next) in &graph {
        if reaches(&graph, "tag_state", from) {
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
}

/// Re-introducing either pre-#1493 edge immediately closes its cycle.
#[test]
fn a_returning_edge_closes_a_cycle() {
    let mut graph = graph();
    for (from, to) in [("contract", "account"), ("tag_state", "desk_state")] {
        assert!(!reaches(&graph, from, to), "base graph has {from} -> {to}");
        assert!(reaches(&graph, to, from), "base graph lacks {to} -> {from}");
        let source = format!(
            "#[cfg(test)] mod tests; #[cfg(feature = \"browser\")] mod browser {{ pub(crate) use super::super::{to} as Up; }}"
        );
        // Inject through api so even an unchanged immediate edge set cannot hide the cycle.
        scan(source.parse().unwrap(), Path::new(""), "api", 1, &mut graph);
        assert!(
            reaches(&graph, from, to) && reaches(&graph, to, from),
            "{from} <-> {to}"
        );
        graph.get_mut("api").unwrap().remove(to);
    }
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
