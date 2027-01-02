//! Vink Notification Service (Notifications v1, #347; Epic #305 R3, K1–K5): a separate process
//! with its own PostgreSQL database that owns ingestion receipts, the write-time rollup of inbox
//! groups, the Seen watermark and Read marks, and their retention.
//!
//! - `envelope`: strict parsing of the contract §1.1 envelope and its canonical digest.
//! - `rollup`: pure rules of the rollup (group keys, P-02B/P-03A Thấm steps, preview, Read).
//! - `store`: the transactions (receipt + effect atomically, ACK commands, reads, purge).
//! - `http` + `server`: two private Unix sockets (T-07 CHOICE-21 A), one for the App relay
//!   (ingest) and one for the App Gateway (inbox), each answering only its configured peer user.
//!
//! The service never reads the App or Identity databases, owns no content and grants no
//! permission to see one: the App Gateway (#348) checks current visibility at every read (N4).

pub mod config;
pub mod envelope;
pub mod http;
pub mod persistence;
pub mod proto;
pub mod rollup;
pub mod runtime;
pub mod server;
pub mod store;
pub mod web_push;

/// Owner-local module boundary check (#1496): keeps `server`, `envelope`, `rollup`, `persistence`
/// and `config` free of upward edges and records the existing `store <-> web_push` pair so no new
/// cycle or cross-layer import slips in unnoticed.
#[cfg(test)]
mod levels {
    const ALLOWED: &[(&str, &[&str])] = &[
        ("config", &[]),
        ("envelope", &[]),
        ("persistence", &[]),
        ("server", &[]),
        ("rollup", &["envelope"]),
        ("runtime", &["config"]),
        // Existing out-of-scope cycle (`store` invokes Web Push epoch/signal hooks while
        // `web_push::bindings` borrows `store::error_class`); pinned explicitly until sliced.
        ("store", &["envelope", "rollup", "web_push"]),
        ("web_push", &["envelope", "rollup", "store"]),
        ("proto", &["rollup", "store"]),
        (
            "http",
            &[
                "persistence",
                "proto",
                "rollup",
                "server",
                "store",
                "web_push",
            ],
        ),
    ];

    fn sources() -> Vec<(String, String)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut pending = vec![root.clone()];
        let mut files = Vec::new();
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let rel = path.strip_prefix(&root).unwrap();
                if path.is_dir() {
                    if rel != std::path::Path::new("proto/generated") {
                        pending.push(path);
                    }
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let rel_str = rel
                        .iter()
                        .map(|p| p.to_str().unwrap())
                        .collect::<Vec<_>>()
                        .join("/");
                    if rel_str == "lib.rs" || rel_str == "main.rs" || rel_str.ends_with("/tests.rs")
                    {
                        continue;
                    }
                    let module = rel
                        .iter()
                        .next()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .trim_end_matches(".rs")
                        .to_owned();
                    files.push((module, std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
        files.sort();
        files
    }

    fn production_code(source: &str) -> impl Iterator<Item = &str> {
        let mut lines = source.lines().peekable();
        std::iter::from_fn(move || {
            loop {
                let line = lines.next()?;
                if line.trim() == "#[cfg(test)]"
                    && lines
                        .peek()
                        .is_some_and(|next| next.trim_start().starts_with("mod "))
                {
                    return None;
                }
                if !line.trim_start().starts_with("//") {
                    return Some(line);
                }
            }
        })
    }

    fn crate_references(line: &str) -> impl Iterator<Item = &str> {
        line.match_indices("crate::").map(move |(at, prefix)| {
            let rest = &line[at + prefix.len()..];
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            &rest[..end]
        })
    }

    #[test]
    fn every_module_depends_only_on_its_allowed_targets() {
        let sources = sources();
        let read: std::collections::BTreeSet<_> =
            sources.iter().map(|(module, _)| module.as_str()).collect();
        assert_eq!(read, ALLOWED.iter().map(|(module, _)| *module).collect());

        let mut violations = Vec::new();
        for (module, source) in &sources {
            let allowed = ALLOWED
                .iter()
                .find(|(name, _)| name == module)
                .map(|(_, allowed)| *allowed)
                .unwrap_or_else(|| panic!("module `{module}` has no row in ALLOWED"));
            for line in production_code(source) {
                for target in crate_references(line) {
                    if target != module && !allowed.contains(&target) {
                        violations.push(format!("{module} -> {target}: {}", line.trim()));
                    }
                }
            }
        }
        assert!(violations.is_empty(), "{violations:#?}");
    }

    #[test]
    fn pure_domain_and_socket_adapter_keep_their_boundaries() {
        for (module, source) in &sources() {
            if matches!(module.as_str(), "envelope" | "rollup") {
                for line in production_code(source) {
                    let lower = line.to_ascii_lowercase();
                    for forbidden in ["sqlx", "axum", "hyper", "vink_app", "vink_identity"] {
                        assert!(
                            !lower.contains(forbidden),
                            "{module} mentions `{forbidden}`: {}",
                            line.trim()
                        );
                    }
                }
            }
            if module == "server" {
                for line in production_code(source) {
                    let lower = line.to_ascii_lowercase();
                    for forbidden in ["sqlx", "vink_app", "vink_identity"] {
                        assert!(
                            !lower.contains(forbidden),
                            "server mentions `{forbidden}`: {}",
                            line.trim()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_check_sees_real_edges() {
        let http_edges: Vec<_> = production_code(include_str!("http.rs"))
            .flat_map(crate_references)
            .collect();
        assert!(http_edges.contains(&"server"));
        assert!(http_edges.contains(&"store"));
        assert!(crate_references("use crate::http::router;").eq(["http"]));
    }
}
