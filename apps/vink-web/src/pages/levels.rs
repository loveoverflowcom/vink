//! Owner-local check of who may name whom around the editor (#1491). The editor composes owners
//! that do not know it or each other: saving sends, the panel lays out, the leave dialog words the
//! choice. A new edge is a design change: update the table with it.
//!
//! The check reads paths of this crate and of `vink_ui`. A callback names no module and stays
//! invisible here; what it carries is part of the owner's own interface.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Everything each module may name. `crate::x` is a module beside `pages`; the rest are pages.
const AROUND_THE_EDITOR: &[(&str, &[&str])] = &[
    ("desk/controls", &["crate::shell", "vink_ui"]),
    (
        "desk/images",
        &[
            "crate::api",
            "crate::contract",
            "crate::desk_state",
            "crate::editor",
            "crate::endorsement_state",
            "crate::image_upload",
            "desk/controls",
            "publication",
            "vink_ui",
        ],
    ),
    (
        "desk/leaving",
        &[
            "crate::desk_state",
            "crate::tag_state",
            "desk/controls",
            "save_status",
            "vink_ui",
        ],
    ),
    (
        "desk/outline",
        &["crate::editor", "desk/controls", "vink_ui"],
    ),
    // The layout never learns what a draft is.
    (
        "desk/panel",
        &[
            "crate::account",
            "crate::appearance",
            "desk/controls",
            "vink_ui",
        ],
    ),
    // Saving draws nothing: no `vink_ui`, no panel, no page.
    (
        "desk/saving",
        &[
            "crate::account",
            "crate::api",
            "crate::contract",
            "crate::desk_state",
            "crate::document",
            "crate::editor",
            "crate::routes",
            "crate::session",
            "crate::tag_state",
            "crate::ui",
            "save_status",
        ],
    ),
    (
        "desk_return",
        &["crate::author_works", "crate::draft_list", "crate::routes"],
    ),
    (
        "save_status",
        &[
            "crate::contract",
            "crate::desk_state",
            "crate::tag_state",
            "crate::ui",
        ],
    ),
    (
        "work_info",
        &[
            "crate::api",
            "crate::contract",
            "crate::desk_state",
            "crate::tag_state",
            "crate::ui",
            "save_status",
            "vink_ui",
        ],
    ),
];

/// The groups of pages that still name each other, as found; this list may only shrink. None holds
/// a module of the table above. The first closes through the collections page, which shows the
/// desk's sign-in states.
const CYCLES: &[&[&str]] = &[
    &[
        "author_discovery",
        "collections",
        "desk",
        "desk/works",
        "desk_review",
        "discovery",
        "follow",
        "handle",
        "submitted_revision",
    ],
    &["discussion", "endorsement", "saved_work"],
];

/// The requests that write a draft, each with its one caller.
const WRITES: &[&str] = &["create_draft", "save_draft", "save_draft_tags"];

type Graph = BTreeMap<String, BTreeSet<String>>;

/// `(module path below pages, source without tests)` of every file, this one excepted.
fn sources() -> Vec<(String, String)> {
    fn visit(root: &Path, dir: &Path, found: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(root, &path, found);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let name = path.strip_prefix(root).unwrap().with_extension("");
                let text = std::fs::read_to_string(&path).unwrap();
                let code = text.split("\n#[cfg(test)]\nmod ").next().unwrap();
                found.push((name.to_str().unwrap().to_owned(), code.to_owned()));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/pages");
    let mut found = Vec::new();
    visit(&root, &root, &mut found);
    // `mod.rs` declares and re-exports the pages; it has no level of its own.
    found.retain(|(name, _)| name != "mod" && name != "levels");
    assert!(found.len() > 40, "the walk reads the real module tree");
    found
}

/// Every `a::b::c` path of `code`, with nested `use` braces expanded. The module is test-only
/// already; the attribute says so to the navigation scan, which reads files one by one.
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
    // Prefixes of the braces that are open, innermost last; `None` is a block, not a `use` group.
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

struct Pages {
    /// Top-level pages, and the modules of `desk/` by themselves.
    nodes: BTreeSet<String>,
    /// The page behind each name `mod.rs` re-exports, so the facade hides no edge.
    owners: BTreeMap<String, String>,
}

impl Pages {
    fn read(sources: &[(String, String)]) -> Self {
        let nodes = sources.iter().map(|(name, _)| Self::node(name)).collect();
        let facade = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/pages/mod.rs");
        let mut pages = Self {
            nodes,
            owners: BTreeMap::new(),
        };
        pages.owners = paths(&std::fs::read_to_string(facade).unwrap())
            .into_iter()
            .filter(|path| path.len() == 2 && pages.nodes.contains(&path[0]))
            .map(|path| (path[1].clone(), path[0].clone()))
            .collect();
        pages
    }

    fn node(file: &str) -> String {
        let mut parts = file.split('/');
        match (parts.next().unwrap(), parts.next()) {
            ("desk", Some(part)) => format!("desk/{part}"),
            (page, _) => page.to_owned(),
        }
    }

    /// What `file` names outside its own node.
    fn edges(&self, file: &str, code: &str) -> BTreeSet<String> {
        let here: Vec<&str> = ["crate", "pages"]
            .into_iter()
            .chain(file.split('/'))
            .collect();
        let own = Self::node(file);
        paths(code)
            .iter()
            .filter_map(|path| {
                let supers = path.iter().take_while(|part| *part == "super").count();
                // `pub(super)` says who may look in; it names nothing.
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
                    "vink_ui" => return Some("vink_ui".to_owned()),
                    // A page names its own child without a prefix.
                    child if self.nodes.contains(&format!("{file}/{child}")) => {
                        here.iter().copied().chain(named).collect()
                    }
                    _ => return None,
                };
                match absolute.as_slice() {
                    ["crate", "pages", page, rest @ ..] => {
                        let inner = rest.first().map(|part| format!("{page}/{part}"));
                        inner
                            .filter(|inner| self.nodes.contains(inner))
                            .or_else(|| self.owners.get(*page).cloned())
                            .or_else(|| self.nodes.get(*page).cloned())
                    }
                    ["crate", module, ..] => Some(format!("crate::{module}")),
                    _ => None,
                }
            })
            .filter(|target| *target != own)
            .collect()
    }

    fn graph(&self, sources: &[(String, String)]) -> Graph {
        let mut graph: Graph = BTreeMap::new();
        for (file, code) in sources {
            let taken = graph.entry(Self::node(file)).or_default();
            taken.extend(self.edges(file, code));
        }
        graph
    }
}

fn graph() -> Graph {
    let sources = sources();
    Pages::read(&sources).graph(&sources)
}

/// The groups of pages that reach each other.
fn cycles(graph: &Graph) -> Vec<Vec<String>> {
    let reach: BTreeMap<&String, BTreeSet<&String>> = graph
        .keys()
        .map(|from| {
            let mut seen = BTreeSet::new();
            let mut next: Vec<&String> = graph[from].iter().collect();
            while let Some(page) = next.pop() {
                if graph.contains_key(page) && seen.insert(page) {
                    next.extend(&graph[page]);
                }
            }
            (from, seen)
        })
        .collect();
    let groups: BTreeSet<Vec<String>> = reach
        .iter()
        .filter(|(page, seen)| seen.contains(*page))
        .map(|(page, seen)| {
            seen.iter()
                .filter(|other| reach[**other].contains(page))
                .map(|other| (**other).clone())
                .collect()
        })
        .collect();
    groups.into_iter().collect()
}

#[test]
fn the_owners_around_the_editor_name_only_what_stands_below_them() {
    let graph = graph();
    for (module, allowed) in AROUND_THE_EDITOR {
        let allowed: BTreeSet<String> = allowed.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(graph[*module], allowed, "{module}");
    }
}

#[test]
fn only_the_known_groups_name_each_other() {
    assert_eq!(cycles(&graph()), CYCLES);
}

/// Each edge below closed a cycle before #1491, or would tie an owner to the page it serves.
#[test]
fn a_returning_edge_closes_a_cycle() {
    for (module, target) in [
        ("desk/images", "desk"),
        ("desk/leaving", "desk"),
        ("desk/outline", "desk"),
        ("desk/panel", "desk"),
        ("desk/saving", "desk"),
        ("publication", "desk"),
        ("publication", "desk_review"),
        ("save_status", "work_info"),
        ("work_info", "desk"),
    ] {
        let mut graph = graph();
        graph.get_mut(module).unwrap().insert(target.to_owned());
        let grown = cycles(&graph);
        assert!(
            grown.iter().any(|group| [module, target]
                .iter()
                .all(|name| group.iter().any(|member| member == name))),
            "{module} -> {target}: {grown:?}"
        );
    }
}

/// A second sender would hold its own tickets, and an answer could then settle the wrong one.
#[test]
fn one_module_sends_what_the_editor_saves() {
    let senders = |write: &str| -> BTreeSet<String> {
        sources()
            .into_iter()
            .filter(|(_, code)| {
                paths(code)
                    .iter()
                    .any(|path| path.ends_with(&["api".to_owned(), write.to_owned()]))
            })
            .map(|(file, _)| file)
            .collect()
    };
    for write in WRITES {
        assert_eq!(
            senders(write),
            BTreeSet::from(["desk/saving".to_owned()]),
            "{write}"
        );
    }
}

/// The import forms that carried the old edges, and the look-alikes that are not edges.
#[test]
fn the_check_sees_real_edges() {
    let pages = Pages {
        nodes: [
            "desk",
            "desk/images",
            "desk/saving",
            "publication",
            "work_info",
        ]
        .map(str::to_owned)
        .into(),
        owners: BTreeMap::from([("DeskIndex".to_owned(), "desk".to_owned())]),
    };
    let edges =
        |file: &str, code: &str| -> Vec<String> { pages.edges(file, code).into_iter().collect() };
    for (file, code, target) in [
        (
            "work_info",
            "title=super::desk::tag_status_label(x)",
            "desk",
        ),
        ("desk/images", "use super::{EditorIcon, blocked};", "desk"),
        ("desk/images", "use super::*;", "desk"),
        (
            "desk/images",
            "use crate::pages::{desk::saving::Host};",
            "desk/saving",
        ),
        (
            "desk/saving",
            "super::super::publication::entropy()",
            "publication",
        ),
        ("desk", "use saving::{DraftSaving, Host};", "desk/saving"),
        ("publication", "crate::pages::DeskIndex", "desk"),
        (
            "publication",
            "use crate::{api, routes::{self, Page}};",
            "crate::routes",
        ),
        ("desk/saving", "<vink_ui::Dialog />", "vink_ui"),
    ] {
        assert!(
            edges(file, code).contains(&target.to_owned()),
            "{file}: {code}"
        );
    }
    for (file, code) in [
        ("desk/images", "// see super::blocked"),
        ("desk/images", "pub(super) fn blocked() {}"),
        ("desk/images", "saving::Host"),
        ("work_info", "let desk = work_info::desk;"),
        ("desk", "crate::pages::desk::blocked(true)"),
    ] {
        assert_eq!(edges(file, code), Vec::<String>::new(), "{file}: {code}");
    }
}
