//! Owner-local check of who may name whom inside `persistence`. [`super::error`] and
//! [`super::snapshot`] stay at the bottom, and a domain reaches into Discussion only for a fact
//! Discussion owns. A new edge is a design change: update the table with it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What each module takes from `persistence::discussion`: readers of stored comment columns and
/// the rule for a readable thread. Transactions and error reporting are not Discussion's.
const FROM_DISCUSSION: &[(&str, &[&str])] = &[
    ("endorsement", &["state"]),
    ("moderation", &["stored_format"]),
    ("notification_reads", &["stored_format"]),
    ("outbox", &["review_code", "state"]),
    ("post_review", &["state"]),
    ("reports", &["readable_thread_owner"]),
];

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

#[test]
fn error_and_snapshot_stay_below_every_domain() {
    for (module, code) in sources() {
        let allowed = match module.as_str() {
            "error" => BTreeSet::new(),
            "snapshot" => BTreeSet::from([edge("error", "classify")]),
            _ => continue,
        };
        assert_eq!(edges(&module, &code), allowed, "{module}");
    }
}

#[test]
fn a_domain_reaches_discussion_only_for_a_fact_discussion_owns() {
    let mut taken: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (module, code) in sources() {
        let top = module.split('/').next().unwrap().to_owned();
        for (target, item) in edges(&module, &code) {
            if target == "discussion" {
                taken.entry(top.clone()).or_default().insert(item);
            }
        }
    }
    let allowed: BTreeMap<String, BTreeSet<String>> = FROM_DISCUSSION
        .iter()
        .map(|(module, items)| {
            let items = items.iter().map(|item| (*item).to_owned()).collect();
            ((*module).to_owned(), items)
        })
        .collect();
    assert_eq!(taken, allowed);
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
