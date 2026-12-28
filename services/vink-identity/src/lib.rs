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
//! | 0 | `email_code`, `password`, `persistence` | Pure credential policy (incl. session purpose), migrator and pools |
//! | 1 | `automation`, `contract`, `identifier`, `mail`, `external`, `google` | Automation token policy; wire types; password sign-in identifier; mail transports; external identity policy; Google OIDC client |
//! | 2 | `outcome`, `delivery`, `config` | Use-case outcomes; outbox and worker; configuration |
//! | 3 | `accounts` | Transactions over the Identity database |
//! | 4 | `authority` | Use cases: method gate and orchestration; the store stays inside |
//! | 5 | `http` | Contract transport: parse, call one use case, map the outcome |
//! | 6 | `server`, `runtime`, `main` | Socket, process lifecycle and composition |
//!
//! Every module is public because the `vink-identity` binary and the PostgreSQL integration tests
//! are separate crates; items that only this crate uses are `pub(crate)`.

pub mod accounts;
pub mod authority;
pub mod automation;
pub mod config;
pub mod contract;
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

/// Owner-local levelization check: each module may name (`crate::…`, outside comments and its
/// `tests` module) only the modules listed for it. Adding an edge is a design change: update the
/// table and the level table above together.
#[cfg(test)]
mod levels {
    const ALLOWED: &[(&str, &[&str])] = &[
        ("email_code", &[]),
        ("password", &[]),
        ("persistence", &[]),
        ("automation", &["email_code"]),
        ("contract", &["email_code", "password"]),
        ("identifier", &["email_code", "password"]),
        ("proto", &["contract"]),
        ("mail", &["email_code"]),
        ("external", &["email_code"]),
        ("google", &["email_code", "external"]),
        ("outcome", &["contract", "email_code", "external"]),
        ("delivery", &["email_code", "mail"]),
        ("config", &["google", "mail"]),
        (
            "accounts",
            &[
                "automation",
                "contract",
                "delivery",
                "email_code",
                "external",
                "identifier",
                "mail",
                "outcome",
                "password",
            ],
        ),
        (
            "authority",
            &[
                "accounts",
                "automation",
                "contract",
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
                "delivery",
                "email_code",
                "external",
                "google",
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

    /// Every handwritten module file as `(top-level module, source)`, read from the tree so that a
    /// new file cannot stay unchecked. The composition roots and generated code have no level.
    fn sources() -> Vec<(String, String)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut pending = vec![root.clone()];
        let mut sources = Vec::new();
        while let Some(directory) = pending.pop() {
            for entry in std::fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                let relative = path.strip_prefix(&root).unwrap();
                if path.is_dir() {
                    if relative != std::path::Path::new("proto/generated") {
                        pending.push(path);
                    }
                } else if path.extension().is_some_and(|extension| extension == "rs")
                    && !["lib.rs", "main.rs"]
                        .map(std::path::Path::new)
                        .contains(&relative)
                {
                    let module = relative.iter().next().unwrap().to_str().unwrap();
                    let module = module.trim_end_matches(".rs").to_owned();
                    sources.push((module, std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
        sources
    }

    /// Source lines before the unit-test module, without comment lines.
    fn production_code(source: &str) -> impl Iterator<Item = &str> {
        let mut lines = source.lines().peekable();
        std::iter::from_fn(move || {
            loop {
                let line = lines.next()?;
                if line.trim() == "#[cfg(test)]"
                    && lines
                        .peek()
                        .is_some_and(|next| next.starts_with("mod tests"))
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
