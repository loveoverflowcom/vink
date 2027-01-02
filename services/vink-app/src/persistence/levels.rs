//! Owner-local check of who may name whom inside `persistence`. Reading stored facts, locking and
//! writing sit below the commands that decide, and a command reaches another one only for a fact
//! that other one owns. A new edge is a design change: update the table with it.
//!
//! The check reads paths. A call through a [`super::PgStore`] method names no module and stays
//! invisible here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The modules every domain may stand on, each with the only modules it may name itself.
const BELOW_COMMANDS: &[(&str, &[&str])] = &[
    ("error", &[]),
    ("moderation_directory", &["error"]),
    ("moderation_write", &["error", "notification", "principal"]),
    ("notification", &["error"]),
    ("people", &["error"]),
    ("principal", &["error", "notification"]),
    ("snapshot", &["error"]),
    // `postgres` holds the one reader of stored content, next to the drafts.
    ("work_state", &["error", "postgres"]),
];

/// A module and the items it takes; `""` is the module itself, named in a grouped import.
type Taken = (&'static str, &'static [&'static str]);

/// What each module takes from a module of commands. Locks, transactions, directory reads and
/// error reporting are not theirs to lend.
const FROM_COMMANDS: &[(&str, &[Taken])] = &[
    // An open appeal holds the decision it contests; the author's review page lists appeals.
    (
        "appeals",
        &[
            ("moderation", &["", "has_open"]),
            ("publication", &["AppealRecord", "self"]),
        ],
    ),
    (
        "discussion",
        &[
            ("endorsement", &["state"]),
            ("moderation", &["stored_format"]),
            ("notification_reads", &["stored_format"]),
            ("outbox", &["review_code", "state"]),
            ("post_review", &["state"]),
            ("reports", &["readable_thread_owner"]),
        ],
    ),
    ("evaluation", &[]),
    ("sketches", &[]),
    ("moderation", &[]),
    (
        "publication",
        &[
            (
                "account_deletion",
                &["erase_owned_work_content", "retire_owned_work"],
            ),
            ("profile", &["bot_submission_quota"]),
            ("recovery", &[""]),
        ],
    ),
];

/// The groups that still name each other. Each is one unit: taking it apart needs its own reason.
const CYCLES: &[&[&str]] = &[
    // The delivery transaction runs the post-review effect, which answers in the outbox's terms;
    // a submission enqueues its event in the comment's own transaction.
    &["discussion", "outbox", "post_review"],
    // `PgStore` and the draft rows share a file, and saving a draft links its images.
    &["drafts", "postgres", "work_images"],
    // Retiring a handle retires its follow edges in one transaction.
    &["follow", "handle"],
];

/// What `mod.rs` itself offers, beside the modules and what it re-exports from them.
const FACADE: &[&str] = &["MIGRATOR", "SchemaState", "schema_state"];

/// `(module path below persistence, source without tests)` of every file, this one excepted.
fn sources() -> Vec<(String, String)> {
    fn visit(root: &Path, dir: &Path, found: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(root, &path, found);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let name = path.strip_prefix(root).unwrap().with_extension("");
                let name = name.to_str().unwrap().trim_end_matches("/mod").to_owned();
                let text = std::fs::read_to_string(&path).unwrap();
                let code = text.split("\n#[cfg(test)]\nmod tests").next().unwrap();
                found.push((name, code.to_owned()));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/persistence");
    let mut found = Vec::new();
    visit(&root, &root, &mut found);
    // The facade declares and re-exports the modules; it has no level of its own.
    found.retain(|(name, _)| name != "mod" && name != "levels");
    assert!(found.len() > 50, "the walk reads the real module tree");
    found
}

/// Every `a::b::c` path of `code`, with nested `use` braces expanded.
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
        // `name as alias`: the alias is local, the edge is the name before it.
        let alias = at > 0 && tokens[at - 1] == "as" && tokens.get(at + 1) != Some(&"::");
        if *token == "as" || alias {
            continue;
        }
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

/// What `module` names inside `persistence` but outside its own top-level module, as
/// `(top-level name, item)`.
fn edges(module: &str, code: &str) -> BTreeSet<(String, String)> {
    let here: Vec<&str> = std::iter::once("persistence")
        .chain(module.split('/'))
        .collect();
    paths(code)
        .iter()
        .filter_map(|path| {
            let supers = path.iter().take_while(|part| *part == "super").count();
            let named = path[supers..].iter().map(String::as_str);
            let absolute: Vec<&str> = match path[0].as_str() {
                "crate" => named.skip(1).collect(),
                "super" => here[..here.len().checked_sub(supers)?]
                    .iter()
                    .copied()
                    .chain(named)
                    .collect(),
                _ => return None,
            };
            (absolute.first() == Some(&"persistence")
                && absolute.len() > 1
                && absolute[1] != here[1])
                .then(|| {
                    let item = absolute.get(2).copied().unwrap_or_default();
                    (absolute[1].to_owned(), item.to_owned())
                })
        })
        .collect()
}

fn edge(module: &str, item: &str) -> (String, String) {
    (module.to_owned(), item.to_owned())
}

/// Every edge between top-level modules, with what it takes. A name that `mod.rs` re-exports
/// counts as an edge to its owner, so the facade cannot hide one.
fn graph() -> BTreeMap<String, BTreeMap<String, BTreeSet<String>>> {
    let sources = sources();
    let top = |module: &str| module.split('/').next().unwrap().to_owned();
    let modules: BTreeSet<String> = sources.iter().map(|(name, _)| top(name)).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/persistence");
    let owners: BTreeMap<String, String> =
        paths(&std::fs::read_to_string(root.join("mod.rs")).unwrap())
            .into_iter()
            .filter(|path| path.len() > 1 && modules.contains(&path[0]))
            .map(|path| (path.last().unwrap().clone(), path[0].clone()))
            .collect();
    assert_eq!(owners["PgStore"], "postgres");
    let mut graph: BTreeMap<_, BTreeMap<_, BTreeSet<_>>> = modules
        .iter()
        .map(|module| (module.clone(), BTreeMap::new()))
        .collect();
    for (module, code) in &sources {
        for (name, item) in edges(module, code) {
            let (target, item) = match owners.get(&name) {
                _ if modules.contains(&name) => (name, item),
                Some(owner) => (owner.clone(), name),
                None if FACADE.contains(&name.as_str()) => continue,
                None => panic!("{module} names `{name}` of persistence: name its owner"),
            };
            if target != top(module) {
                let taken = graph.get_mut(&top(module)).unwrap();
                taken.entry(target).or_default().insert(item);
            }
        }
    }
    graph
}

/// The groups of modules that reach each other.
fn cycles(edges: &BTreeMap<String, BTreeSet<String>>) -> Vec<Vec<String>> {
    let reach: BTreeMap<&String, BTreeSet<&String>> = edges
        .keys()
        .map(|from| {
            let mut seen = BTreeSet::new();
            let mut next: Vec<&String> = edges[from].iter().collect();
            while let Some(module) = next.pop() {
                if seen.insert(module) {
                    next.extend(&edges[module]);
                }
            }
            (from, seen)
        })
        .collect();
    let groups: BTreeSet<Vec<String>> = reach
        .iter()
        .filter(|(module, seen)| seen.contains(*module))
        .map(|(module, seen)| {
            seen.iter()
                .filter(|other| reach[**other].contains(module))
                .map(|other| (**other).clone())
                .collect()
        })
        .collect();
    groups.into_iter().collect()
}

fn targets() -> BTreeMap<String, BTreeSet<String>> {
    graph()
        .into_iter()
        .map(|(module, taken)| (module, taken.into_keys().collect()))
        .collect()
}

fn owned(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn reads_locks_and_writes_stay_below_every_command() {
    let targets = targets();
    for (module, allowed) in BELOW_COMMANDS {
        assert_eq!(targets[*module], owned(allowed), "{module}");
    }
}

#[test]
fn sketches_only_uses_shared_storage_and_authority() {
    assert_eq!(
        targets()["sketches"],
        owned(&["error", "moderation_directory", "postgres", "principal"])
    );
}

#[test]
fn only_the_known_groups_name_each_other() {
    assert_eq!(cycles(&targets()), CYCLES);
}

/// Each edge below closed the 21-module cycle before #1488. Putting any of them back shows.
#[test]
fn a_returning_edge_closes_a_cycle() {
    for (module, target) in [
        ("appeals", "moderation"),
        ("discussion", "publication"),
        ("moderation_write", "moderation"),
        ("principal", "handle"),
        ("work_state", "publication"),
    ] {
        let mut targets = targets();
        targets.get_mut(module).unwrap().insert(target.to_owned());
        let grown = cycles(&targets);
        assert!(
            grown.iter().any(|group| [module, target]
                .iter()
                .all(|name| group.iter().any(|member| member == name))),
            "{module} -> {target}: {grown:?}"
        );
    }
}

#[test]
fn a_command_lends_only_the_facts_it_owns() {
    let graph = graph();
    for (owner, allowed) in FROM_COMMANDS {
        let taken: BTreeMap<String, BTreeSet<String>> = graph
            .iter()
            .filter_map(|(module, taken)| Some((module.clone(), taken.get(*owner)?.clone())))
            .collect();
        let allowed: BTreeMap<String, BTreeSet<String>> = allowed
            .iter()
            .map(|(module, items)| ((*module).to_owned(), owned(items)))
            .collect();
        assert_eq!(taken, allowed, "{owner}");
    }
}

/// A hand-built integrity error reaches the operator as a bare 500: nothing else logs it.
#[test]
fn only_the_error_module_builds_an_integrity_error() {
    let needle = concat!("StoreError::", "Integrity(");
    let builders: BTreeSet<String> = sources()
        .into_iter()
        .filter(|(_, code)| code.contains(needle))
        .map(|(module, _)| module)
        .collect();
    // `appoint_moderator` refuses an operator's past expiry date; no stored value is broken.
    let allowed = ["error", "moderation/appointments"].map(str::to_owned);
    assert_eq!(builders, BTreeSet::from(allowed));
}

/// The import forms that carried the old edges, and the look-alikes that are not edges.
#[test]
fn the_check_sees_every_form_of_an_edge() {
    let snapshot = BTreeSet::from([edge("discussion", "read_snapshot")]);
    for (module, code) in [
        ("follow", "use super::discussion::read_snapshot;"),
        (
            "follow",
            "use super::{\n    PgStore as _, discussion::{read_snapshot},\n};",
        ),
        (
            "taxonomy/query",
            "use super::super::discussion::read_snapshot;",
        ),
        (
            "moderation/comment",
            "use crate::persistence::discussion::read_snapshot;",
        ),
        (
            "appeals",
            "fn f() { super::discussion::read_snapshot(pool) }",
        ),
        (
            "collections/reads",
            "use crate::{domain::ids, persistence::{discussion::read_snapshot}};",
        ),
    ] {
        let mut seen = edges(module, code);
        seen.retain(|(target, _)| target != "PgStore");
        assert_eq!(seen, snapshot, "{module}: {code}");
    }
    assert_eq!(
        edges("feed", "use super::discussion;"),
        BTreeSet::from([edge("discussion", "")])
    );
    assert_eq!(
        edges("feed", "use super::discussion::*;"),
        BTreeSet::from([edge("discussion", "*")])
    );
    for code in [
        "use crate::domain::discussion::lifecycle::Review;",
        "use crate::application::{discussion::{RootPage, SubmitOutcome}};",
        "// use super::discussion::integrity;",
    ] {
        assert_eq!(edges("feed", code), BTreeSet::new(), "{code}");
    }
    assert_eq!(
        edges("discussion", "use super::discussion::integrity;"),
        BTreeSet::new(),
        "a module may name itself"
    );
}
