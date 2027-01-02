//! Physical levels of Vink Admin (#1492): a module names only modules on lower levels. The five
//! features stand side by side and meet where pages are put together, so one can change without the
//! others. A new edge is a design change: update the table with it.
//!
//! Only paths are read here. A callback or a signal names no module; what it carries is part of its
//! owner's own interface.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What the person works with. Each owns its routes, its Staff endpoints and its own rules.
const FEATURES: [&str; 5] = ["automation", "feedback", "members", "moderation", "system"];

/// The one feature that pages of others show: the automation panel, its banner and its dialog.
const SHOWN_BY_OTHERS: &str = "automation";

/// `(module, modules it may name)`, from the ground up. Every row names only rows above it. The
/// crate root mounts the routes and is named by nobody.
const ALLOWED: &[(&str, &[&str])] = &[
    ("ask", &[]),
    ("list_view", &[]),
    ("notice", &[]),
    ("page_nav", &[]),
    ("api", &["ask"]),
    ("report_return", &["api"]),
    ("session", &["api"]),
    ("drafts", &["ask", "session"]),
    ("identity", &["api", "session"]),
    ("queue", &["api", "session"]),
    ("subject", &["api", "session"]),
    ("ask_dialog", &["ask", "drafts"]),
    ("sign_in", &["api", "identity", "page_nav", "session"]),
    ("reauth", &["session", "sign_in"]),
    (
        "automation",
        &["api", "ask", "ask_dialog", "drafts", "reauth", "session"],
    ),
    ("pages", &["api", "automation", "session"]),
    (
        "feedback",
        &[
            "api",
            "ask",
            "drafts",
            "identity",
            "list_view",
            "notice",
            "page_nav",
            "queue",
            "report_return",
            "session",
            "subject",
        ],
    ),
    (
        "members",
        &[
            "api",
            "ask",
            "ask_dialog",
            "drafts",
            "identity",
            "list_view",
            "notice",
            "page_nav",
            "reauth",
            "session",
            "subject",
        ],
    ),
    (
        "moderation",
        &[
            "api",
            "ask",
            "ask_dialog",
            "automation",
            "drafts",
            "identity",
            "list_view",
            "notice",
            "page_nav",
            "queue",
            "reauth",
            "report_return",
            "session",
            "subject",
        ],
    ),
    (
        "system",
        &[
            "api",
            "automation",
            "identity",
            "list_view",
            "notice",
            "page_nav",
            "queue",
            "reauth",
            "session",
        ],
    ),
];

/// `(path below src, text)` of every hand-written file. The root is read by nobody and this file
/// only names modules in words.
fn sources() -> Vec<(String, String)> {
    fn visit(root: &Path, dir: &Path, found: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if path.file_name().is_some_and(|name| name != "generated") {
                    visit(root, &path, found);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                let name = path.strip_prefix(root).unwrap().to_str().unwrap();
                found.push((name.to_owned(), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    visit(&root, &root, &mut found);
    found.retain(|(name, _)| name != "lib.rs" && name != "levels.rs");
    found
}

fn module(file: &str) -> &str {
    file.split('/').next().unwrap().trim_end_matches(".rs")
}

/// What `text` names at the crate root, unit tests and comments left out: `crate::x`, every `x` of
/// `crate::{x, y::z}`, and `super::x` where that many `super` leave the file's own module. The
/// module is test-only already; the attribute says so to the navigation scan of `xtask`, which reads
/// files one by one.
#[cfg(test)]
fn edges(file: &str, text: &str) -> BTreeSet<String> {
    let code = text.split("\n#[cfg(test)]\nmod tests").next().unwrap();
    let code: String = code
        .lines()
        .map(|line| line.split("//").next().unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    // `a.rs` and `a/mod.rs` are one step below the root, `a/b.rs` two.
    let steps = file.trim_end_matches(".rs").trim_end_matches("/mod");
    let out = "super::".repeat(steps.split('/').count());
    let word = |rest: &str| -> String {
        rest.trim_start()
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect()
    };
    let mut found = BTreeSet::new();
    for root in ["crate::", out.as_str()] {
        for (at, _) in code.match_indices(root) {
            // `xcrate::` and a longer chain of `super` are other paths.
            if code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == ':') {
                continue;
            }
            let rest = &code[at + root.len()..];
            let Some(group) = rest.strip_prefix('{') else {
                found.insert(word(rest));
                continue;
            };
            let (mut depth, mut item) = (0_usize, 0_usize);
            for (end, c) in group.char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' if depth > 0 => depth -= 1,
                    ',' | '}' if depth == 0 => {
                        found.insert(word(&group[item..end]));
                        item = end + 1;
                        if c == '}' {
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    found.remove("");
    found.remove(module(file));
    found
}

fn graph() -> BTreeMap<String, BTreeSet<String>> {
    let mut graph = BTreeMap::<String, BTreeSet<String>>::new();
    for (file, text) in sources() {
        graph
            .entry(module(&file).to_owned())
            .or_default()
            .extend(edges(&file, &text));
    }
    graph
}

/// The rows say what is true, so an edge that went away leaves the table too.
#[test]
fn every_module_names_what_its_row_says() {
    let allowed: BTreeMap<String, BTreeSet<String>> = ALLOWED
        .iter()
        .map(|(module, lower)| {
            let lower = lower.iter().map(|name| (*name).to_owned()).collect();
            ((*module).to_owned(), lower)
        })
        .collect();
    assert_eq!(graph(), allowed);
}

#[test]
fn no_module_reaches_up_and_no_feature_reaches_across() {
    let mut below = BTreeSet::new();
    for (module, lower) in ALLOWED {
        for name in *lower {
            assert!(below.contains(name), "{module} names {name}, not below it");
            assert!(
                !FEATURES.contains(name) || *name == SHOWN_BY_OTHERS,
                "{module} names the feature {name}"
            );
        }
        below.insert(module);
    }
    for feature in FEATURES {
        assert!(below.contains(&feature), "{feature}");
    }
}

/// Each form that carried an edge before #1492, and the look-alikes that are not edges.
#[test]
fn the_check_sees_the_edges_it_forbids() {
    let found = |file: &str, text: &str| -> Vec<String> { edges(file, text).into_iter().collect() };
    for (file, text, target) in [
        (
            "feedback/mod.rs",
            "use crate::moderation::state::{QueuePageData, QueueTabState};",
            "moderation",
        ),
        (
            "moderation/mod.rs",
            "fn back(fb: crate::feedback::FeedbackStore) {}",
            "feedback",
        ),
        (
            "moderation/mod.rs",
            "use crate::members::{browser_back, read_window_scroll_y};",
            "members",
        ),
        (
            "moderation/hub_page.rs",
            "view! { <crate::system::AutomationPanel desk /> }",
            "system",
        ),
        (
            "system/mod.rs",
            "use crate::{api, moderation::state::{QueueTabState}, session};",
            "moderation",
        ),
        ("queue.rs", "use super::moderation;", "moderation"),
        (
            "members/state.rs",
            "super::super::system::AuditStore",
            "system",
        ),
        // The root composes; a helper kept there would tie a feature to all the others.
        ("members/mod.rs", "crate::focus_target(id)", "focus_target"),
    ] {
        assert!(
            found(file, text).contains(&target.to_owned()),
            "{file}: {text} -> {:?}",
            found(file, text)
        );
    }
    for (file, text) in [
        ("queue.rs", "// like crate::moderation\nfn f() {}"),
        ("moderation/state.rs", "use super::shared::AskDialog;"),
        ("moderation/work_case_page/bot.rs", "super::super::state::x"),
        (
            "moderation/mod.rs",
            "use crate::moderation::state::QueueTab;",
        ),
        (
            "system/state.rs",
            "fn f() {}\n\n#[cfg(test)]\nmod tests { use crate::feedback; }",
        ),
    ] {
        assert_eq!(found(file, text), Vec::<String>::new(), "{file}: {text}");
    }
}
