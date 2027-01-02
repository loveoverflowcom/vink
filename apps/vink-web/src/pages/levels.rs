//! Owner-local check of who may name whom around the editor (#1491) and Khám phá (#1495).
//! The editor and Khám phá compose owners that do not know them or each other: saving sends,
//! the panel lays out, the leave dialog words the choice; Khám phá separates URL/mode navigation,
//! pure paging/rebuild state, return-position tracking, filter sheet, work-card row, public results,
//! private following feed, and search coordination. A new edge is a design change: update the table
//! with it.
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

/// Everything each Khám phá module and demoted leaf may name (#1495). None may name a higher peer
/// or close a cycle back through `discovery`.
const AROUND_DISCOVERY: &[(&str, &[&str])] = &[
    // Demoted leaf shared by Reader and submitted_revision without touching discovery.
    ("public_tags", &["crate::contract", "crate::routes"]),
    // Author search uses crate::ui::highlighted_text instead of borrowing from discovery.
    (
        "author_discovery",
        &[
            "crate::account",
            "crate::api",
            "crate::canonical_url",
            "crate::contract",
            "crate::discovery",
            "crate::follow_state",
            "crate::profile_return",
            "crate::read_events",
            "crate::read_lifecycle",
            "crate::session",
            "crate::split_routes",
            "crate::ui",
            "follow",
            "metadata",
            "profile",
            "vink_ui",
        ],
    ),
    // Level 0 inside discovery/: pure URL/mode/dock navigation planners.
    ("discovery/navigation", &["crate::discovery"]),
    // Level 0 inside discovery/: pure append/rebuild/fence/redaction state machine (no UI/I/O).
    (
        "discovery/paging",
        &[
            "crate::contract",
            "crate::discovery",
            "crate::freshness",
            "crate::public_snapshot",
            "crate::read_lifecycle",
        ],
    ),
    // Level 0 inside discovery/: feed/public scroll & focus restoration.
    (
        "discovery/return_position",
        &[
            "crate::discovery",
            "crate::profile_return",
            "crate::read_lifecycle",
        ],
    ),
    // Level 0 inside discovery/: tag filter sheet, branch selection and applied-tag chips.
    (
        "discovery/filters",
        &[
            "crate::api",
            "crate::contract",
            "crate::discovery",
            "crate::navigation",
            "crate::ui",
            "vink_ui",
        ],
    ),
    // Level 1 inside discovery/: shared work card row used by public results and following feed.
    (
        "discovery/work_row",
        &[
            "crate::contract",
            "crate::discovery",
            "crate::public_list",
            "crate::ui",
            "discovery/return_position",
        ],
    ),
    // Level 2 inside discovery/: public works results, header metadata, pagination & recovery.
    (
        "discovery/results",
        &[
            "author_discovery",
            "crate::canonical_url",
            "crate::contract",
            "crate::discovery",
            "crate::freshness",
            "crate::public_list",
            "crate::public_reads",
            "crate::read_events",
            "crate::routes",
            "crate::ui",
            "discovery/filters",
            "discovery/navigation",
            "discovery/paging",
            "discovery/return_position",
            "discovery/work_row",
            "list_position",
            "metadata",
            "vink_ui",
        ],
    ),
    // Level 2 inside discovery/: private Following feed (never names discovery.rs).
    (
        "discovery/feed",
        &[
            "crate::account",
            "crate::api",
            "crate::contract",
            "crate::discovery",
            "crate::profile_return",
            "crate::read_events",
            "crate::read_lifecycle",
            "crate::routes",
            "crate::ui",
            "discovery/return_position",
            "discovery/work_row",
            "follow",
            "list_position",
            "profile",
            "vink_ui",
        ],
    ),
    // Level 3 inside discovery/: same-scope search panel keeping prior results while pending.
    (
        "discovery/search",
        &[
            "author_discovery",
            "crate::account",
            "crate::canonical_url",
            "crate::contract",
            "crate::discovery",
            "crate::freshness",
            "crate::public_reads",
            "crate::ui",
            "crate::work_view",
            "discovery/results",
            "metadata",
        ],
    ),
    // Level 4: top-level Khám phá route & shell composition (declares its child submodules).
    (
        "discovery",
        &[
            "crate::account",
            "crate::api",
            "crate::canonical_url",
            "crate::discovery",
            "crate::navigation",
            "crate::split_routes",
            "crate::ui",
            "discovery/feed",
            "discovery/filters",
            "discovery/navigation",
            "discovery/paging",
            "discovery/results",
            "discovery/return_position",
            "discovery/search",
            "discovery/work_row",
            "legal",
            "metadata",
            "reputation",
            "vink_ui",
        ],
    ),
];

/// The groups of pages that still name each other, as found; this list may only shrink. None holds
/// a module of the tables above.
const CYCLES: &[&[&str]] = &[
    &["collections", "follow", "handle"],
    &["desk", "desk/works"],
    &["desk_review", "submitted_revision"],
    &["discussion", "endorsement", "saved_work"],
];

/// The requests that write a draft, each with its one caller.
const WRITES: &[&str] = &["create_draft", "save_draft", "save_draft_tags"];

/// Public discovery work reads and tag-sheet reads, each with its single page owner (#1495).
const DISCOVERY_WORK_READS: &[&str] = &["works_resource", "follow_works", "continuation"];
const DISCOVERY_TAG_READS: &[&str] = &["tag_sheet_resource"];

type Graph = BTreeMap<String, BTreeSet<String>>;

/// Strip trailing test modules (`#[cfg(test)] mod ...` or `#[cfg(all(test, feature = "ssr"))] mod ...`).
fn production_prefix(text: &str) -> &str {
    let mut end = text.len();
    for marker in [
        "\n#[cfg(test)]\nmod ",
        "\n#[cfg(all(test, feature = \"ssr\"))]\nmod ",
    ] {
        if let Some(pos) = text.find(marker) {
            end = end.min(pos);
        }
    }
    &text[..end]
}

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
                let code = production_prefix(&text);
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
            ("discovery", Some(part)) => format!("discovery/{part}"),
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
fn the_owners_around_discovery_name_only_what_stands_below_them() {
    let graph = graph();
    let cycle_members: BTreeSet<String> = cycles(&graph).into_iter().flatten().collect();
    for (module, allowed) in AROUND_DISCOVERY {
        let allowed: BTreeSet<String> = allowed.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(graph[*module], allowed, "{module}");
        assert!(
            !cycle_members.contains(*module),
            "{module} must stay outside every cycle"
        );
    }
}

/// Pure discovery pagination/rebuild state never mentions Leptos, DOM, UI or transport crates.
#[test]
fn discovery_paging_stays_pure_without_leptos_dom_or_transport() {
    let forbidden = |code: &str| -> BTreeSet<String> {
        paths(code)
            .into_iter()
            .filter_map(|path| {
                let head = path.first()?.as_str();
                if matches!(
                    head,
                    "leptos"
                        | "leptos_router"
                        | "leptos_meta"
                        | "web_sys"
                        | "js_sys"
                        | "gloo_net"
                        | "wasm_bindgen"
                        | "vink_ui"
                ) {
                    return Some(head.to_owned());
                }
                if path.len() >= 2
                    && head == "crate"
                    && matches!(
                        path[1].as_str(),
                        "api" | "public_reads" | "public_transport"
                    )
                {
                    return Some(format!("crate::{}", path[1]));
                }
                None
            })
            .collect()
    };
    let paging = sources()
        .into_iter()
        .find(|(file, _)| file == "discovery/paging")
        .expect("discovery/paging exists")
        .1;
    assert_eq!(
        forbidden(&paging),
        BTreeSet::new(),
        "discovery/paging must stay pure"
    );
    // Negative control: the same check flags UI/DOM/transport imports immediately.
    assert_eq!(
        forbidden(
            "use leptos::prelude::*; use crate::public_reads::continuation; fn f() { web_sys::window(); }"
        ),
        BTreeSet::from([
            "crate::public_reads".to_owned(),
            "leptos".to_owned(),
            "web_sys".to_owned(),
        ])
    );
}

#[test]
fn only_the_known_groups_name_each_other() {
    assert_eq!(cycles(&graph()), CYCLES);
}

/// Each edge below closed a cycle before #1491/#1495, or would tie an owner to the page it serves.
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
        // Returning edges around Khám phá (#1495).
        ("public_tags", "submitted_revision"),
        ("author_discovery", "discovery"),
        ("author_discovery", "discovery/results"),
        ("discovery/navigation", "discovery"),
        ("discovery/navigation", "discovery/results"),
        ("discovery/paging", "discovery/results"),
        ("discovery/return_position", "discovery/work_row"),
        ("discovery/return_position", "discovery/results"),
        ("discovery/return_position", "discovery/feed"),
        ("discovery/filters", "discovery/results"),
        ("discovery/filters", "discovery"),
        ("discovery/work_row", "discovery/results"),
        ("discovery/work_row", "discovery/feed"),
        ("discovery/results", "discovery/search"),
        ("discovery/results", "discovery"),
        ("discovery/feed", "discovery"),
        ("discovery/search", "discovery"),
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

/// One page module owns public Khám phá work-list reads (`discovery/results`) and one owns
/// tag-sheet reads (`discovery/filters`).
#[test]
fn one_module_owns_discovery_work_reads_and_tag_sheet_reads() {
    let callers = |owner: &str, call: &str| -> BTreeSet<String> {
        sources()
            .into_iter()
            .filter(|(_, code)| {
                paths(code)
                    .iter()
                    .any(|path| path.ends_with(&[owner.to_owned(), call.to_owned()]))
            })
            .map(|(file, _)| file)
            .collect()
    };
    for read in DISCOVERY_WORK_READS {
        assert_eq!(
            callers("public_reads", read),
            BTreeSet::from(["discovery/results".to_owned()]),
            "public_reads::{read}"
        );
    }
    for read in DISCOVERY_TAG_READS {
        assert_eq!(
            callers("api", read),
            BTreeSet::from(["discovery/filters".to_owned()]),
            "api::{read}"
        );
    }
}

/// The import forms that carried the old edges, and the look-alikes that are not edges.
#[test]
fn the_check_sees_real_edges() {
    let pages = Pages {
        nodes: [
            "author_discovery",
            "desk",
            "desk/images",
            "desk/saving",
            "discovery",
            "discovery/feed",
            "discovery/results",
            "discovery/search",
            "discovery/work_row",
            "publication",
            "submitted_revision",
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
        // Pre-#1495 upward and cyclic edges around Khám phá.
        ("discovery/search", "use super::*;", "discovery"),
        (
            "discovery/feed/browser",
            "use super::super::WorkCardRow;",
            "discovery",
        ),
        (
            "author_discovery",
            "super::discovery::highlighted_text(a, b)",
            "discovery",
        ),
        (
            "submitted_revision",
            "super::discovery::PublicTags",
            "discovery",
        ),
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
