//! Vink Identity: a separate process that owns authentication facts and credential/security state
//! (accounts, verified addresses, one-time challenges, sessions, the outbox of codes) in its own
//! database, serving a private contract on a Unix socket. Without configuration it answers
//! `authority_not_configured`. The native email-code authority (`authority`, `email_code`,
//! `accounts`) mails codes through a durable outbox and worker (`delivery`) over a transport
//! (`mail`: Resend HTTPS or a local outbox for development). D-05 is still Provisional: a working mail
//! path is not an accepted production authority (see `docs/domains/accounts/authentication-authority.md`).
//!
//! Identity grants no Vink permission (admin, editor, publish) and never reads App data. It issues
//! and verifies session credentials; the App owns principals, the subject → principal binding,
//! suspension, authorization and works. Neither crate imports the other.
//!
//! # Levels
//!
//! The table gives the intended source dependency direction. The `levels` tests check explicit
//! `crate::module` references in every library source except generated code. Review other path forms
//! when changing the module graph.
//!
//! | Level | Modules | Role |
//! | --- | --- | --- |
//! | 0 | `credential`, `password`, `persistence` | Shared session/challenge credentials and OS randomness; password policy; migrator and pools |
//! | 1 | `session_policy`, `email_code`, `automation`, `contract` | Pure session issuance policy; email-code policy & registration token; automation token policy; wire types |
//! | 2 | `identifier`, `proto`, `mail`, `external` | Password sign-in identifier; Protobuf codecs; mail transports; external identity policy |
//! | 3 | `google`, `outcome`, `delivery` | Google OIDC client; use-case outcomes; outbox and worker |
//! | 4 | `config`, `accounts` | Configuration; transactions over the Identity database |
//! | 5 | `authority` | Use cases: method gate and orchestration; the store stays inside |
//! | 6 | `http` | Contract transport: parse, call one use case, map the outcome |
//! | 7 | `server`, `runtime`, `main` | Socket, process lifecycle and composition |
//!
//! Every module is public because the `vink-identity` binary and the PostgreSQL integration tests
//! are separate crates; items that only this crate uses are `pub(crate)`.

pub mod accounts;
pub mod authority;
pub mod automation;
pub mod config;
pub mod contract;
pub mod credential;
pub mod delivery;
pub mod email_code;
pub mod external;
pub mod google;
pub mod http;
pub mod identifier;
pub mod mail;
pub mod outcome;
pub mod password;
pub mod persistence;
pub mod proto;
pub mod runtime;
pub mod server;
pub mod session_policy;

/// Owner-local levelization check: each module may name (`crate::…`, outside comments and its
/// `tests` module) only the modules listed for it. Adding an edge is a design change: update the
/// table and the level table above together.
#[cfg(test)]
mod levels {
    const LEVELS: &[(&str, u8)] = &[
        ("credential", 0),
        ("password", 0),
        ("persistence", 0),
        ("session_policy", 1),
        ("email_code", 1),
        ("automation", 1),
        ("contract", 1),
        ("identifier", 2),
        ("proto", 2),
        ("mail", 2),
        ("external", 2),
        ("google", 3),
        ("outcome", 3),
        ("delivery", 3),
        ("config", 4),
        ("accounts", 4),
        ("authority", 5),
        ("http", 6),
        ("server", 7),
        ("runtime", 7),
    ];

    const ALLOWED: &[(&str, &[&str])] = &[
        ("credential", &[]),
        ("password", &[]),
        ("persistence", &[]),
        ("session_policy", &["credential"]),
        ("email_code", &["credential"]),
        ("automation", &["credential"]),
        ("contract", &["credential", "password"]),
        ("identifier", &["email_code", "password"]),
        ("proto", &["contract"]),
        ("mail", &["email_code"]),
        ("external", &["credential", "email_code"]),
        ("google", &["email_code", "external"]),
        (
            "outcome",
            &["contract", "credential", "email_code", "external"],
        ),
        ("delivery", &["credential", "email_code", "mail"]),
        ("config", &["google", "mail"]),
        (
            "accounts",
            &[
                "automation",
                "contract",
                "credential",
                "delivery",
                "email_code",
                "external",
                "identifier",
                "mail",
                "outcome",
                "password",
                "session_policy",
            ],
        ),
        (
            "authority",
            &[
                "accounts",
                "automation",
                "contract",
                "credential",
                "email_code",
                "external",
                "google",
                "identifier",
                "outcome",
                "password",
            ],
        ),
        (
            "http",
            &[
                "authority",
                "contract",
                "credential",
                "delivery",
                "email_code",
                "external",
                "identifier",
                "outcome",
                "password",
                "persistence",
                "proto",
            ],
        ),
        ("server", &["http"]),
        ("runtime", &["config"]),
    ];

    /// Every handwritten module file as `(relative path, top-level module, source)`, read from
    /// the tree so that a new file cannot stay unchecked. Generated code is skipped.
    fn all_source_files() -> Vec<(String, String, String)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut pending = vec![root.clone()];
        let mut files = Vec::new();
        while let Some(directory) = pending.pop() {
            for entry in std::fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                let relative = path.strip_prefix(&root).unwrap();
                if path.is_dir() {
                    if relative != std::path::Path::new("proto/generated") {
                        pending.push(path);
                    }
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    let rel = relative
                        .iter()
                        .map(|part| part.to_str().unwrap())
                        .collect::<Vec<_>>()
                        .join("/");
                    let module = relative.iter().next().unwrap().to_str().unwrap();
                    let module = module.trim_end_matches(".rs").to_owned();
                    files.push((rel, module, std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        files
    }

    /// Library module files (excluding composition roots `lib.rs` and `main.rs`).
    fn sources() -> Vec<(String, String)> {
        all_source_files()
            .into_iter()
            .filter(|(rel, _, _)| rel != "lib.rs" && rel != "main.rs")
            .map(|(_, module, source)| (module, source))
            .collect()
    }

    /// Source lines before any `#[cfg(test)] mod ...`, without comment lines.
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

    fn mentions_sessions_insert(line: &str) -> bool {
        let normalized = line
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        for needle in ["insert into sessions", "insert into public.sessions"] {
            let mut search = normalized.as_str();
            while let Some(pos) = search.find(needle) {
                let after = &search[pos + needle.len()..];
                if after
                    .chars()
                    .next()
                    .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'))
                {
                    return true;
                }
                search = after;
            }
        }
        false
    }

    fn starts_fn_signature(line: &str) -> bool {
        let trimmed = line.trim_start();
        [
            "fn ",
            "pub fn ",
            "pub(crate) fn ",
            "pub(super) fn ",
            "async fn ",
            "pub async fn ",
            "pub(crate) async fn ",
            "pub(super) async fn ",
        ]
        .iter()
        .any(|prefix| trimmed.starts_with(prefix))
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
    fn every_module_depends_only_on_its_allowed_lower_levels() {
        let mut violations = Vec::new();
        for (module, source) in &sources() {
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
    fn the_wire_contract_and_use_case_outcomes_do_not_know_sql() {
        for (module, source) in &sources() {
            if ["contract", "outcome", "authority"].contains(&module.as_str()) {
                assert!(
                    !production_code(source).any(|line| line.contains("sqlx")),
                    "{module} names sqlx"
                );
            }
        }
    }

    #[test]
    fn the_check_reads_every_module() {
        let sources = sources();
        let read: std::collections::BTreeSet<_> =
            sources.iter().map(|(module, _)| module.as_str()).collect();
        assert_eq!(read, ALLOWED.iter().map(|(module, _)| *module).collect());
        let submodule = include_str!("accounts/recovery.rs");
        assert!(sources.iter().any(|(_, source)| source == submodule));
    }

    #[test]
    fn every_allowed_edge_points_strictly_downward() {
        let level_map: std::collections::BTreeMap<_, _> = LEVELS.iter().copied().collect();
        let allowed_modules: std::collections::BTreeSet<_> =
            ALLOWED.iter().map(|(module, _)| *module).collect();
        let level_modules: std::collections::BTreeSet<_> = level_map.keys().copied().collect();
        assert_eq!(level_modules, allowed_modules);
        for (module, deps) in ALLOWED {
            let module_level = level_map[module];
            for dep in *deps {
                let dep_level = level_map
                    .get(dep)
                    .unwrap_or_else(|| panic!("dependency `{dep}` has no row in LEVELS"));
                assert!(
                    *dep_level < module_level,
                    "{module} (level {module_level}) -> {dep} (level {dep_level}) is not strictly downward"
                );
            }
        }
    }

    #[test]
    fn automation_and_credential_boundaries_hold() {
        let credential = ALLOWED
            .iter()
            .find(|(module, _)| *module == "credential")
            .map(|(_, deps)| *deps)
            .expect("credential row");
        assert!(credential.is_empty());
        let automation = ALLOWED
            .iter()
            .find(|(module, _)| *module == "automation")
            .map(|(_, deps)| *deps)
            .expect("automation row");
        assert!(!automation.contains(&"email_code"));
    }

    #[test]
    fn session_policy_and_credential_stay_free_of_sql_http_and_app() {
        for (module, source) in &sources() {
            if ["credential", "session_policy"].contains(&module.as_str()) {
                for line in production_code(source) {
                    let lower = line.to_ascii_lowercase();
                    for forbidden in ["sqlx", "axum", "http", "vink_app"] {
                        assert!(
                            !lower.contains(forbidden),
                            "{module} mentions `{forbidden}`: {}",
                            line.trim()
                        );
                    }
                    assert!(
                        !line.contains("App"),
                        "{module} mentions `App`: {}",
                        line.trim()
                    );
                }
            }
        }
    }

    #[test]
    fn only_private_issue_session_with_session_grant_inserts_sessions() {
        let mut hits = Vec::new();
        for (rel, _, source) in all_source_files() {
            let mut current_sig = String::new();
            let mut collecting_sig = false;
            for line in production_code(&source) {
                if starts_fn_signature(line) {
                    current_sig = line.trim().to_owned();
                    collecting_sig = !line.contains('{');
                } else if collecting_sig {
                    current_sig.push(' ');
                    current_sig.push_str(line.trim());
                    if line.contains('{') {
                        collecting_sig = false;
                    }
                }
                if mentions_sessions_insert(line) {
                    hits.push((rel.clone(), current_sig.clone(), line.trim().to_owned()));
                }
            }
        }
        assert_eq!(
            hits.len(),
            2,
            "expected exactly two INSERT INTO sessions literals (product default + staff): {hits:#?}"
        );
        for (rel, sig, line) in hits {
            assert_eq!(rel, "accounts.rs", "unexpected insert in {rel}: {line}");
            let normalized_sig = sig.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(
                !normalized_sig.starts_with("pub"),
                "issue_session must stay private: {normalized_sig}"
            );
            assert!(
                normalized_sig.contains("async fn issue_session("),
                "unexpected function inserting into sessions: {normalized_sig}"
            );
            assert!(
                normalized_sig.contains("SessionGrant"),
                "issue_session must require SessionGrant: {normalized_sig}"
            );
            assert!(
                !normalized_sig.contains("SessionPurpose"),
                "issue_session must not accept SessionPurpose directly: {normalized_sig}"
            );
        }
    }

    #[test]
    fn the_sessions_insert_check_catches_sneaky_inserts() {
        for matched in [
            "INSERT INTO sessions (id, account_id)",
            "insert   into\tsessions(id)",
            "INSERT INTO public.sessions (id)",
            "INSERT INTO sessions",
        ] {
            assert!(mentions_sessions_insert(matched), "missed: {matched}");
        }
        for ignored in [
            "INSERT INTO registration_sessions (id)",
            "UPDATE sessions SET revoked_at = now()",
            "DELETE FROM sessions WHERE id = $1",
        ] {
            assert!(!mentions_sessions_insert(ignored), "matched: {ignored}");
        }
    }

    #[test]
    fn the_check_sees_real_edges() {
        let lines: Vec<_> = production_code(include_str!("http.rs")).collect();
        assert!(
            lines
                .iter()
                .flat_map(|line| crate_references(line))
                .any(|target| target == "authority")
        );
        assert!(crate_references("use crate::accounts::{AccountStore};").eq(["accounts"]));
    }
}
